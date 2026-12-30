//! Tick- und Phasen-Logik der Warp-Runtime: Aligning-Gate-Pass,
//! Plan-Abtastung (Warping), Dropout-Drift sowie die Datentypen
//! `WarpShipState`/`WarpTickOutcome` und `DROPOUT_WINDOW_S`.
//!
//! Rein mechanisch aus `warp_runtime.rs` ausgegliedert (Refactoring vor
//! 6.8c, kein Verhaltenswechsel); die oeffentliche API bleibt ueber die
//! Re-Exports in `crate::warp_runtime` identisch.

use glam::{DQuat, DVec3};
use ragespace_shared::messages::WarpTelemetryPhase;
use ragespace_shared::warp::WarpPhase;

use super::{
    ranged_dropout_position, WarpAim, WarpRuntime, WarpRuntimePhase, WarpTelemetrySnapshot,
};

/// Dauer des Dropout-Auslauf-Fensters (Sekunden).
///
/// Nach dem Scatter bleibt das Schiff fuer diese Zeit in Phase `Dropout`
/// (Telemetrie); danach endet der Warp und die normale Physik uebernimmt.
pub const DROPOUT_WINDOW_S: f64 = 1.0;

/// Server-Autopilot-Rotationsrate beim `Aligning` (Grad pro Sekunde).
///
/// Deterministisch (kein `rand`): das Schiff dreht seine Bug-Achse mit
/// konstanter Rate zum Ansteuerungsvektor, bis die Hard-Start-Bedingung
/// erfuellt ist.
const ALIGN_ROTATION_RATE_DEG_S: f64 = 90.0;

/// Server-Autopilot-Schub beim `Aligning` (m/s^2) entlang des
/// Ansteuerungsvektors — beschleunigt das Schiff auf das Gate-Tempo
/// (`align_speed_frac · max_subwarp_speed_mps`) zuzüglich
/// [`ALIGN_GATE_MARGIN_MPS`], auf das Subwarp-Maximum begrenzt.
const ALIGN_THRUST_ACCEL_MPS2: f64 = 50.0;

/// Ueberhöhung-Marge (m/s) fuer den Autopilot-Schub beim `Aligning`
/// (v0.1.6.34, Roadmap 6.8g-Followup): net.rs schreibt die Outcome-
/// Velocity jeden Tick als f32 zurueck in den Physik-Zustand; ohne
/// Marge pendelt sich das Tempo durch Vektor-Akkumulation + f32-Rundung
/// bei generischen Ansteuerungsvektoren knapp UNTER das Gate-Tempo ein
/// (187.49999359 < 187.5 fuer immer — Tick-Replay-belegter Deadlock),
/// und das harte `>=`-Gate in `is_aligned` schnappt nie zu. Der Schub
/// cappt deshalb auf `Gate-Tempo + Marge` (begrenzt auf das Subwarp-
/// Maximum); `is_aligned` selbst BLEIBT streng bei `>= min_speed` — die
/// Gate-Semantik aendert sich nicht.
const ALIGN_GATE_MARGIN_MPS: f64 = 1.0;

/// Winkel-Epsilon (Rad): darunter gilt die Bug-Achse als bereits auf den
/// Ansteuerungsvektor ausgerichtet (vermeidet Division durch ~0 im
/// rate-begrenzten slerp-Schritt).
const ALIGN_ANGLED_EPSILON_RAD: f64 = 1e-9;

/// Schiffszustand, den das Runtime pro Tick braucht (f64, aus der Physik).
#[derive(Debug, Clone, Copy)]
pub struct WarpShipState {
    /// Aktuelle Welt-Position in Metern.
    pub position_m: DVec3,
    /// Aktueller Geschwindigkeitsvektor in m/s.
    pub velocity_mps: DVec3,
    /// Normalisierte Bug-Richtung (Align-Winkel-Pruefung).
    pub forward: DVec3,
    /// Aktuelle Schiff-Rotation als Einheits-Quaternion (f64). Wird vom
    /// Server-Autopiloten waehrend `Aligning` fortgeschrieben (Bug-Richtung
    /// zum Ansteuerungsvektor); net.rs leitet `forward` daraus ab.
    pub rotation: DQuat,
}

/// Ergebnis eines Runtime-Ticks — net.rs wendet es auf Physik/Telemetrie an.
#[derive(Debug, Clone, PartialEq)]
pub struct WarpTickOutcome {
    /// Zu sendende Telemetrie; `None` = in diesem Tick nicht senden (~5-Hz-Gate
    /// + Phasenwechsel-Logik steckt im Runtime).
    pub telemetry: Option<WarpTelemetrySnapshot>,
    /// Neue Welt-Position, wenn der Flug gesteuert wird (Aligning-Autopilot/
    /// Warping/Dropout); `None` = Physik laeuft normal weiter (Idle).
    pub position_m: Option<DVec3>,
    /// Neuer Geschwindigkeitsvektor, wenn der Flug gesteuert wird; `None` wie oben.
    pub velocity_mps: Option<DVec3>,
    /// Neue Schiff-Rotation (f64), wenn der Server-Autopilot waehrend
    /// `Aligning` zum Ansteuerungsvektor bugt; `None` = Rotation unveraendert
    /// (Warping/Dropout/Idle). net.rs wandelt f64 -> f32 (Zwei-Ebenen-Regel).
    pub rotation: Option<DQuat>,
    /// `true` = Warp abgeschlossen; net.rs entfernt die Runtime.
    pub finished: bool,
    /// Energie in GJ, die in diesem Tick vom Capacitor abgebucht werden soll
    /// (Warp-Eintritt beim Gate-Pass Aligning -> Warping); `None` = keine.
    pub charge_gj: Option<f64>,
}
impl WarpRuntime {
    /// Ein Tick der State-Maschine zur Weltzeit `now_s` (Sekunden).
    pub fn tick(&mut self, ship: &WarpShipState, now_s: f64) -> WarpTickOutcome {
        // Autopilot-Delta (Sekunden): Differenz zum letzten Tick. Der erste
        // Tick nach `start` hat kein Vorbild -> dt = 0 (das Schiff wird an
        // diesem Tick nur geprueft/telemetriert, noch nicht manoeuvriert).
        let dt_s = self.last_tick_s.map_or(0.0, |last| (now_s - last).max(0.0));
        self.last_tick_s = Some(now_s);

        match self.phase {
            WarpRuntimePhase::Idle => WarpTickOutcome {
                telemetry: None,
                position_m: None,
                velocity_mps: None,
                rotation: None,
                finished: false,
                charge_gj: None,
            },
            WarpRuntimePhase::Aligning => self.tick_aligning(ship, now_s, dt_s),
            WarpRuntimePhase::Warping(_) => self.tick_warping(now_s),
            WarpRuntimePhase::Dropout => self.tick_dropout(now_s),
        }
    }
}

impl WarpRuntime {
    /// Aligning-Phase: Server-Autopilot (v0.1.6.33 / Roadmap 6.8g) dreht die
    /// Bug-Achse mit **konstanter Rate** zum Ansteuerungsvektor und Schubt
    /// entlang desselben, bis die Hard-Start-Bedingung (Peilwinkel + Tempo)
    /// erfuellt ist. Danach:
    /// - `auto_warp = true` (Timed-Warp): Energie reservieren (`charge_gj`)
    ///   und in `Warping(Accelerating)` wechseln.
    /// - `auto_warp = false` (Align-Manoever ohne Warp, `AlignToCommand`): das
    ///   Manoevr ist beendet (`finished = true`); net.rs sendet `Done` und
    ///   verwirft die Runtime (kein `charge_gj`, kein Warping-Wechsel) — sonst
    ///   bliebe die Client-Warp-HUD/FX fuer immer in `Aligning` haengen.
    ///
    /// Der Autopilot manoeuvriert nur, wenn seit dem letzten Tick Zeit
    /// vergangen ist (`dt_s > 0`); der erste Tick nach `start`/`cancel`
    /// (dt_s = 0) prueft/telemetriert nur.
    fn tick_aligning(&mut self, ship: &WarpShipState, now_s: f64, dt_s: f64) -> WarpTickOutcome {
        let Some(aim) = self.aim else {
            return self.noop_outcome();
        };

        // Ansteuerungsvektor (Unit; in `start` aus delta/distance_m gesetzt)
        // und das Gate-Tempo (Anteil der Subwarp-Maximalgeschwindigkeit).
        let approach = self.approach_dir;
        let gate_speed = self.profile.align_speed_frac * self.profile.max_subwarp_speed_mps;

        // --- Server-Autopilot: Rotation + Schub (nur bei dt_s > 0). ---
        let mut new_rotation = ship.rotation;
        let mut new_velocity = ship.velocity_mps;
        if dt_s > 0.0 {
            // Aktuelle Bug-Richtung aus der Rotation ableiten (deckt sich mit
            // `ship.forward`; net.rs leitet `forward = rotation * NEG_Z` ab).
            let cur_forward = ship.rotation.mul_vec3(DVec3::NEG_Z);
            let cur_len = cur_forward.length();
            if cur_len > 1e-9 {
                let cur_forward = cur_forward / cur_len;
                let cos_angle = cur_forward.dot(approach).clamp(-1.0, 1.0);
                let angle = cos_angle.acos();
                if angle > ALIGN_ANGLED_EPSILON_RAD {
                    // Konstante Rate: Schritt = min(Zielwinkel, rate * dt).
                    // bewusst Axis-Angle statt slerp — slerp mit festem Faktor
                    // gaebe eine ABKLINGENDE Rate (und braeuchte ~11 s).
                    let rate_step = ALIGN_ROTATION_RATE_DEG_S.to_radians() * dt_s;
                    let step = (angle.min(rate_step) / angle).clamp(0.0, 1.0);
                    // Rotationsachse = cur_forward x approach (degeneriert bei
                    // parallels/antiparallelem Vektor — dann nicht drehen).
                    let axis = cur_forward.cross(approach);
                    let axis_len = axis.length();
                    if axis_len > 1e-9 {
                        let axis = axis / axis_len;
                        new_rotation = (DQuat::from_axis_angle(axis, angle * step) * ship.rotation)
                            .normalize();
                    }
                }
            }
            // Schub entlang des Ansteuerungsvektors, auf das Gate-Tempo PLUS
            // Marge begrenzt — bremst ein bereits schnelleres Schiff nicht.
            // v0.1.6.34: Die Marge ist Pflicht — net.rs schreibt die
            // Outcome-Velocity jeden Tick als f32 zurueck in den Physik-
            // Zustand; ohne Marge pendelt sich das Tempo durch Vektor-
            // Akkumulation + f32-Rundung knapp UNTER das Gate-Tempo ein und
            // das harte `>=`-Gate in `is_aligned` schnappt nie zu
            // (Autopilot-Deadlock). `is_aligned` selbst bleibt streng.
            let target_speed =
                (gate_speed + ALIGN_GATE_MARGIN_MPS).min(self.profile.max_subwarp_speed_mps);
            let cur_speed = new_velocity.length();
            if cur_speed < target_speed {
                let accel = (target_speed - cur_speed).min(ALIGN_THRUST_ACCEL_MPS2 * dt_s);
                new_velocity += approach * accel;
            }
        }
        let new_position = ship.position_m + new_velocity * dt_s;

        // --- Hard-Start-Gate (Peilung + Tempo), gegen den Input-Zustand. ---
        let mut charge_gj = None;
        let mut finished = false;
        if self.is_aligned(ship, aim) {
            if self.auto_warp && !self.charged {
                charge_gj = Some(self.profile.warp_entry_cost_gj);
                self.charged = true;
                self.warp_start_s = Some(now_s);
                self.phase = WarpRuntimePhase::Warping(WarpPhase::Accelerating);
            } else if !self.auto_warp {
                // Align-Manoevr ohne Warp abgeschlossen:finished=true ->
                // net.rs sendet `Done` + verwirft die Runtime (HUD/FX aus).
                finished = true;
                self.phase = WarpRuntimePhase::Idle;
            }
        }

        // Telemetrie-Phase: nach dem Gate-Pass zeigt die Runtime schon die
        // neue Warp-Phase (Accelerating); sonst bleibt sie beim Aligning.
        let snap_phase = match self.phase {
            WarpRuntimePhase::Warping(_) => self.phase.wire_phase(),
            _ => WarpTelemetryPhase::Aligning,
        };
        let remaining_m = (aim.target_position_m - ship.position_m).length();
        let snap = WarpTelemetrySnapshot {
            phase: snap_phase,
            speed_mps: new_velocity.length(),
            remaining_m,
            progress: 0.0,
        };
        WarpTickOutcome {
            telemetry: self.emit_telemetry(now_s, snap),
            position_m: Some(new_position),
            velocity_mps: Some(new_velocity),
            rotation: Some(new_rotation),
            finished,
            charge_gj,
        }
    }

    /// Warping-Phase: tastet den Plan ab und berechnet Flug-Position und
    /// -Geschwindigkeit deterministisch; bei `Done` wird gestreut und in
    /// `Dropout` gewechselt.
    ///
    /// v0.1.6.63 (Prompt 6.63 — Standoff-Fix): Der Plan deckt nur die
    /// Anflugstrecke (`Ziel-Distanz − range_m`) ab; die Position wird um
    /// `range_m` auf den Standoff-Punkt versetzt, damit die sichtbare Bahn
    /// dort endet und nicht im Zielzentrum.
    fn tick_warping(&mut self, now_s: f64) -> WarpTickOutcome {
        let (Some(plan), Some(aim)) = (self.plan, self.aim) else {
            return self.noop_outcome();
        };
        let warp_start_s = self.warp_start_s.unwrap_or(now_s);
        let sample = plan.sample(now_s - warp_start_s);
        if sample.phase == WarpPhase::Done {
            let scatter = ranged_dropout_position(
                self.seed,
                aim.target_position_m,
                aim.exclusion_radius_m,
                self.range_m,
            );
            self.dropout_position_m = Some(scatter);
            self.dropout_start_s = Some(now_s);
            self.phase = WarpRuntimePhase::Dropout;
            let snap = WarpTelemetrySnapshot {
                phase: WarpTelemetryPhase::Dropout,
                speed_mps: sample.v_mps,
                remaining_m: sample.rest_m,
                progress: 1.0,
            };
            return WarpTickOutcome {
                telemetry: self.emit_telemetry(now_s, snap),
                position_m: None,
                velocity_mps: Some(self.approach_dir * sample.v_mps),
                rotation: None,
                finished: false,
                charge_gj: None,
            };
        }
        self.phase = WarpRuntimePhase::Warping(sample.phase);
        // v0.1.6.63 (Prompt 6.63 — Standoff-Fix): `+ self.range_m` verschiebt
        // die sichtbare Position auf den Standoff-Punkt `Ziel − Richtung ×
        // range_m` — die Bahn endet dort statt im Zentrum (6.10-Befund
        // "Schiff fliegt durch das Objekt"). Erster Warping-Tick: rest_m =
        // plan.distance_m (Anflugstrecke) => Position = alte Startposition;
        // bei range_m = 0 unveraendert das alte Verhalten. `progress` und
        // `remaining_m` messen damit die Restdistanz bis zum Standoff-Punkt
        // (HUD-Distanz stimmt zur Sicht-Distanz).
        let position_m = aim.target_position_m - self.approach_dir * (sample.rest_m + self.range_m);
        let velocity_mps = self.approach_dir * sample.v_mps;
        let progress = (1.0 - sample.rest_m / plan.distance_m).clamp(0.0, 1.0);
        let snap = WarpTelemetrySnapshot {
            phase: self.phase.wire_phase(),
            speed_mps: sample.v_mps,
            remaining_m: sample.rest_m,
            progress,
        };
        WarpTickOutcome {
            telemetry: self.emit_telemetry(now_s, snap),
            position_m: Some(position_m),
            velocity_mps: Some(velocity_mps),
            rotation: None,
            finished: false,
            charge_gj: None,
        }
    }
}
impl WarpRuntime {
    /// Dropout-Phase: driftet vom Streu-Punkt fort; nach [`DROPOUT_WINDOW_S`]
    /// endet der Warp (`finished = true`).
    fn tick_dropout(&mut self, now_s: f64) -> WarpTickOutcome {
        let Some(scatter) = self.dropout_position_m else {
            return self.noop_outcome();
        };
        let dropout_start_s = self.dropout_start_s.unwrap_or(now_s);
        let elapsed_s = (now_s - dropout_start_s).max(0.0);
        let speed_mps = self.plan.map_or(0.0, |plan| plan.v_dropout_mps);
        let velocity_mps = self.approach_dir * speed_mps;
        let position_m = scatter + velocity_mps * elapsed_s;
        let finished = elapsed_s >= DROPOUT_WINDOW_S;
        if finished {
            self.phase = WarpRuntimePhase::Idle;
        }
        let snap = WarpTelemetrySnapshot {
            phase: WarpTelemetryPhase::Dropout,
            speed_mps,
            remaining_m: 0.0,
            progress: 1.0,
        };
        WarpTickOutcome {
            telemetry: self.emit_telemetry(now_s, snap),
            position_m: Some(position_m),
            velocity_mps: Some(velocity_mps),
            rotation: None,
            finished,
            charge_gj: None,
        }
    }

    /// Hard-Start-Bedingung: Peilung innerhalb
    /// [`ragespace_shared::warp::WarpProfile::align_angle_deg`]
    /// des Bugs UND Tempo mindestens `align_speed_frac · max_subwarp_speed_mps`.
    ///
    /// Hinweis: [`ragespace_shared::warp::WarpProfile::align_speed_frac`] ist
    /// in der Feld-Doku als Anteil von `v_max_mps` (Warp-Tempo) dokumentiert;
    /// im Aligning ist das Schiff jedoch noch subwarp, weshalb der Anteil hier
    /// gegen die Subwarp-Maximalgeschwindigkeit interpretiert wird (sonst
    /// unerreichbar).
    fn is_aligned(&self, ship: &WarpShipState, aim: WarpAim) -> bool {
        let to_target = aim.target_position_m - ship.position_m;
        let dist = to_target.length();
        let fwd_len = ship.forward.length();
        if dist < 1e-9 || fwd_len < 1e-9 {
            return false;
        }
        let cos_angle = (ship.forward / fwd_len)
            .dot(to_target / dist)
            .clamp(-1.0, 1.0);
        let angle_deg = cos_angle.acos().to_degrees();
        let min_speed = self.profile.align_speed_frac * self.profile.max_subwarp_speed_mps;
        angle_deg <= self.profile.align_angle_deg && ship.velocity_mps.length() >= min_speed
    }

    /// No-Op-Ergebnis (defensiv: z. B. Warping ohne Plan — eine Invariante,
    /// die im Normalbetrieb nicht eintreten kann).
    fn noop_outcome(&self) -> WarpTickOutcome {
        WarpTickOutcome {
            telemetry: None,
            position_m: None,
            velocity_mps: None,
            rotation: None,
            finished: false,
            charge_gj: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use ragespace_shared::warp::WarpPlan;

    use crate::warp_runtime::{testutil::test_profil, DROPOUT_SCATTER_RADIUS_M};

    use super::*;

    #[test]
    fn phase_durchnlauf_aligning_warping_dropout() {
        let profil = test_profil();
        let cost = profil.warp_entry_cost_gj;
        let distance_m = 1.5e11;
        let plan = WarpPlan::new(&profil, distance_m).expect("Plan");
        let total = plan.total_duration_s;
        let aim = WarpAim {
            target_position_m: DVec3::new(distance_m, 0.0, 0.0),
            exclusion_radius_m: 0.0,
        };
        let mut rt = WarpRuntime::new();
        rt.start(profil, 42, aim, 0.0, DVec3::ZERO, 1000.0, true)
            .expect("Start");
        let ship = WarpShipState {
            position_m: DVec3::ZERO,
            velocity_mps: DVec3::X * 250.0,
            forward: DVec3::X,
            // forward = rotation * NEG_Z => Rotation dreht -Z um -90 Grad auf +X.
            rotation: DQuat::from_axis_angle(DVec3::Y, -std::f64::consts::FRAC_PI_2),
        };
        // Tick 1: Aligning -> Gate-Pass -> Warping(Accelerating) + Abbuchung.
        let out1 = rt.tick(&ship, 0.0);
        assert_eq!(out1.charge_gj, Some(cost));
        assert!(matches!(
            rt.phase(),
            WarpRuntimePhase::Warping(WarpPhase::Accelerating)
        ));
        assert!(out1.telemetry.is_some(), "Phasenwechsel sendet Telemetrie");
        // Tick mitten im Warp: Position wird zum Ziel getrieben.
        let midway = rt.tick(&ship, plan.t_accel_s * 0.5);
        let pos = midway.position_m.expect("Warping liefert Position");
        assert!(pos.x > 0.0 && pos.x < distance_m, "zwischen Start und Ziel");
        // Tick hinter der Gesamtdauer: Done -> Dropout (Streuung).
        let out_done = rt.tick(&ship, total + 1.0);
        assert!(matches!(rt.phase(), WarpRuntimePhase::Dropout));
        assert!(out_done.telemetry.is_some());
        // Tick nach dem Dropout-Fenster: vorbei -> Idle, finished.
        let out_end = rt.tick(&ship, total + 1.0 + DROPOUT_WINDOW_S);
        assert!(out_end.finished, "Dropout endet nach dem Fenster");
        assert!(matches!(rt.phase(), WarpRuntimePhase::Idle));
        assert!(!rt.is_active());
    }

    #[test]
    fn dropout_respektiert_warp_range() {
        // v0.1.6.29 (Prompt 6.8d): Mit range_m > 0 landet der Dropout-Punkt
        // mindestens `range_m` vom Ziel entfernt (Streuung obendrauf, bis
        // +DROPOUT_SCATTER_RADIUS_M). Exklusion 0 => kein Clamp nach oben.
        let profil = test_profil();
        let distance_m = 1.5e11;
        let plan = WarpPlan::new(&profil, distance_m).expect("Plan");
        let total = plan.total_duration_s;
        let range_m = 10_000.0;
        let aim = WarpAim {
            target_position_m: DVec3::new(distance_m, 0.0, 0.0),
            exclusion_radius_m: 0.0,
        };
        let mut rt = WarpRuntime::new();
        rt.start(profil, 42, aim, range_m, DVec3::ZERO, 1000.0, true)
            .expect("Start");
        let ship = WarpShipState {
            position_m: DVec3::ZERO,
            velocity_mps: DVec3::X * 250.0,
            forward: DVec3::X,
            // forward = rotation * NEG_Z => Rotation dreht -Z um -90 Grad auf +X.
            rotation: DQuat::from_axis_angle(DVec3::Y, -std::f64::consts::FRAC_PI_2),
        };
        // Gate-Pass -> Warping (Streuung spaeter mit range_m).
        rt.tick(&ship, 0.0);
        // Done -> Dropout; Streu-Punkt wird mit self.range_m berechnet.
        let done_t = total + 1.0;
        rt.tick(&ship, done_t);
        // Erster Dropout-Tick (elapsed 0): Position == Streu-Punkt.
        let out = rt.tick(&ship, done_t);
        let scatter = out.position_m.expect("Dropout liefert Position");
        let d = (scatter - aim.target_position_m).length();
        assert!(
            d >= range_m - 1e-6 && d <= range_m + DROPOUT_SCATTER_RADIUS_M + 1e-6,
            "Ankunftsdistanz {d} ausserhalb [{range_m}, {}]",
            range_m + DROPOUT_SCATTER_RADIUS_M
        );
    }

    #[test]
    fn warping_bahn_endet_am_standoff_nicht_im_zentrum() {
        // v0.1.6.63 (Prompt 6.63 — Standoff-Fix): Die sichtbare Warping-
        // Bahn endet am Standoff-Punkt (~range_m vom Ziel), nicht im
        // Zentrum (Root-Cause des 6.10-Befunds "Schiff fliegt durch das
        // Objekt"). Erste Warping-Position == Startposition.
        let profil = test_profil();
        let range_m = 10_000.0;
        let distance_m = 1.5e11;
        let approach_distance_m = distance_m - range_m;
        let plan = WarpPlan::new(&profil, approach_distance_m).expect("Plan");
        let total = plan.total_duration_s;
        let aim = WarpAim {
            target_position_m: DVec3::new(distance_m, 0.0, 0.0),
            exclusion_radius_m: 0.0,
        };
        let mut rt = WarpRuntime::new();
        rt.start(profil, 42, aim, range_m, DVec3::ZERO, 1000.0, true)
            .expect("Start");
        let ship = WarpShipState {
            position_m: DVec3::ZERO,
            velocity_mps: DVec3::X * 250.0,
            forward: DVec3::X,
            // forward = rotation * NEG_Z => Rotation dreht -Z um -90 Grad auf +X.
            rotation: DQuat::from_axis_angle(DVec3::Y, -std::f64::consts::FRAC_PI_2),
        };
        // Tick 1 (t = 0): Aligning -> Gate-Pass -> Warping(Accelerating).
        rt.tick(&ship, 0.0);
        // Erster Warping-Tick (elapsed ~0): rest_m = Anflugstrecke =>
        // Position = Ziel − Richtung × (Anflugstrecke + range_m) =
        // Startposition (Toleranz faengt nur f64-Ulp-Fehler des
        // Vektor-Normalisierens ein).
        let out_start = rt.tick(&ship, 0.0);
        let start_pos = out_start.position_m.expect("Warping liefert Position");
        assert!(
            start_pos.length() < 1e-2,
            "erste Warping-Position ist die Startposition, ist aber {start_pos:?}"
        );
        // Letzter Warping-Tick (knapp vor Done): Position liegt am Standoff.
        let out_last = rt.tick(&ship, total - 1e-6);
        let last_pos = out_last.position_m.expect("Warping liefert Position");
        assert!(matches!(
            rt.phase(),
            WarpRuntimePhase::Warping(WarpPhase::Decelerating)
        ));
        let d_ziel = last_pos.distance(aim.target_position_m);
        assert!(
            d_ziel >= range_m - 1e-3 && d_ziel <= range_m + plan.exit_radius_m + 1.0,
            "Landung auf Standoff-Distanz {d_ziel}, erwartet ~[{range_m}, {}]",
            range_m + plan.exit_radius_m + 1.0
        );
    }

    /// Minimaler Nachbau des net.rs-Tick-Loops (Schritt 4b-bis): baut pro
    /// Tick den [`WarpShipState`] aus dem lokalen Schiffszustand, tickt die
    /// Runtime und wendet das Ergebnis (Position/Geschwindigkeit/Rotation)
    /// wieder an. So testet der Autopilot deterministisch, was der Server im
    /// Live-Betrieb tut (inkl. der Ein-Tick-Verzoegerung von `forward`).
    struct TestShip {
        position_m: DVec3,
        velocity_mps: DVec3,
        rotation: DQuat,
    }

    impl TestShip {
        fn warp_ship_state(&self) -> WarpShipState {
            WarpShipState {
                position_m: self.position_m,
                velocity_mps: self.velocity_mps,
                forward: self.rotation.mul_vec3(DVec3::NEG_Z),
                rotation: self.rotation,
            }
        }

        /// Wendet das Outcome an — emuliert den net.rs-Writeback (v0.1.6.34):
        /// net.rs schreibt Position/Velocity/Rotation jeden Tick als f32 in
        /// den Physik-Zustand (`as f32`-Cast, Zwei-Ebenen-Regel) und liest
        /// sie im naechsten Tick wieder als f64. Der Helper jagt die Werte
        /// pro Tick explizit durch f32 (f64 -> f32 -> f64) — sonst testet
        /// er eine Praezision, die der Server live nie hat (v0.1.6.33 war
        /// gruen, weil `TestShip` in reinem f64 rechnete, wo
        /// `cur + (187.5 - cur) == 187.5` exakt ist; erst der f32-Writeback
        /// kippt die Gleichheit -> Autopilot-Deadlock).
        fn apply(&mut self, outcome: &WarpTickOutcome) {
            if let Some(p) = outcome.position_m {
                self.position_m =
                    DVec3::new(p.x as f32 as f64, p.y as f32 as f64, p.z as f32 as f64);
            }
            if let Some(v) = outcome.velocity_mps {
                self.velocity_mps =
                    DVec3::new(v.x as f32 as f64, v.y as f32 as f64, v.z as f32 as f64);
            }
            if let Some(r) = outcome.rotation {
                self.rotation = DQuat::from_xyzw(
                    r.x as f32 as f64,
                    r.y as f32 as f64,
                    r.z as f32 as f64,
                    r.w as f32 as f64,
                );
            }
        }
    }

    #[test]
    fn autopilot_rotiert_bug_zum_ziel_dann_gate_pass() {
        // v0.1.6.33 (Roadmap 6.8g): Vorher hing der Timed-Warp fuer immer in
        // Aligning — es gab keinen Server-Autopiloten und der Bug zeigte
        // seitlich weg vom Ziel, also wurde die Hard-Start-Bedingung (Peilung
        // + Tempo) nie erfuellt. Jetzt dreht der Autopilot den Bug zum
        // Ansteuerungsvektor; das Schiff coastet hier schon mit Gate-Tempo
        // (+X >= 187.5 m/s), nur die Peilung fehlt. Nach dem Drehe wechselt
        // auto_warp=true in Warping(Accelerating) und bucht die Gate-Energie.
        let profil = test_profil();
        let cost = profil.warp_entry_cost_gj;
        let distance_m = 1.5e11;
        let aim = WarpAim {
            target_position_m: DVec3::new(distance_m, 0.0, 0.0),
            exclusion_radius_m: 0.0,
        };
        let mut rt = WarpRuntime::new();
        rt.start(profil, 42, aim, 0.0, DVec3::ZERO, 1000.0, true)
            .expect("Start");
        // Coastet mit +X (>= Gate-Tempo), Bug zeigt aber seitlich (-Z).
        let mut ship = TestShip {
            position_m: DVec3::ZERO,
            velocity_mps: DVec3::X * 250.0,
            rotation: DQuat::from_xyzw(0.0, 0.0, 0.0, 1.0),
        };
        let dt = 1.0 / 30.0;
        let mut now_s = 0.0;
        let mut charged_at_s = f64::NEG_INFINITY;
        let mut aligned_deg = 180.0;
        for _ in 0..300 {
            let outcome = rt.tick(&ship.warp_ship_state(), now_s);
            if outcome.charge_gj == Some(cost) {
                charged_at_s = now_s;
            }
            ship.apply(&outcome);
            now_s += dt;
            if matches!(rt.phase(), WarpRuntimePhase::Warping(_)) {
                let fwd = ship.rotation.mul_vec3(DVec3::NEG_Z);
                aligned_deg = fwd.dot(DVec3::X).clamp(-1.0, 1.0).acos().to_degrees();
                break;
            }
        }
        assert!(
            matches!(rt.phase(), WarpRuntimePhase::Warping(_)),
            "Timed-Warp muss aus Aligning in Warping wechseln (kein Haengen)"
        );
        assert!(charged_at_s.is_finite(), "Gate-Pass bucht Gate-Energie");
        assert!(
            charged_at_s < 2.0,
            "Aligning darf nicht haengen (90 Grad bei 90 Grad/s)"
        );
        assert!(
            aligned_deg <= profil.align_angle_deg,
            "Bug muss zum Ziel zeigen"
        );
    }

    #[test]
    fn align_manoevr_ohne_auto_warp_endet_mit_done() {
        // v0.1.6.33 (Roadmap 6.8g): AlignToCommand (auto_warp=false)
        // manoeuvriert nur auf das Ziel, loest aber KEINEN Warp aus. Vorher
        // blieb die Runtime nach dem Ausrichten fuer immer in Aligning — die
        // Client-Warp-HUD/FX liefen dann ewig weiter (der gemeldete Haenged,
        // main.gd treat jede Phase ausser idle/done als FX-aktiv). Jetzt endet
        // das Manoevr mit finished=true: net.rs sendet Done und verwirft die
        // Runtime (HUD/FX aus).
        let profil = test_profil();
        let distance_m = 1.5e11;
        let aim = WarpAim {
            target_position_m: DVec3::new(distance_m, 0.0, 0.0),
            exclusion_radius_m: 0.0,
        };
        let mut rt = WarpRuntime::new();
        rt.start(profil, 42, aim, 0.0, DVec3::ZERO, 1000.0, false)
            .expect("Start");
        assert!(matches!(rt.phase(), WarpRuntimePhase::Aligning));
        // Coastet mit Gate-Tempo zum Ziel (+X), Bug zeigt seitlich (-Z):
        // der Autopilot dreht; sobald die Peilung passt, ist das Manoevr
        // beendet (kein Warp, keine Abbuchung).
        let mut ship = TestShip {
            position_m: DVec3::ZERO,
            velocity_mps: DVec3::X * 250.0,
            rotation: DQuat::from_xyzw(0.0, 0.0, 0.0, 1.0),
        };
        let dt = 1.0 / 30.0;
        let mut now_s = 0.0;
        let mut finished = false;
        let mut saw_warping = false;
        let mut saw_charge = false;
        for _ in 0..300 {
            let outcome = rt.tick(&ship.warp_ship_state(), now_s);
            if matches!(rt.phase(), WarpRuntimePhase::Warping(_)) {
                saw_warping = true;
            }
            if outcome.charge_gj.is_some() {
                saw_charge = true;
            }
            ship.apply(&outcome);
            now_s += dt;
            if outcome.finished {
                finished = true;
                break;
            }
        }
        assert!(
            finished,
            "Align-Manoevr muss enden (sonst haengt die Client-HUD in Aligning)"
        );
        assert!(matches!(rt.phase(), WarpRuntimePhase::Idle));
        assert!(
            !saw_warping,
            "Align-Manoevr ohne Warp darf nie Warping werden"
        );
        assert!(
            !saw_charge,
            "Align-Manoevr ohne Warp bucht keine Gate-Energie"
        );
    }

    #[test]
    fn cancel_waehrend_aligning_setzt_idle() {
        // v0.1.6.33 (Roadmap 6.8g): Ein CancelWarpCommand (oder Abbruch)
        // waehrend des Aligning muss die Runtime sauber auf Idle zurueck —
        // kein haengender Aligning-Zustand; ein Folgetick ist ein No-op.
        let profil = test_profil();
        let distance_m = 1.5e11;
        let aim = WarpAim {
            target_position_m: DVec3::new(distance_m, 0.0, 0.0),
            exclusion_radius_m: 0.0,
        };
        let mut rt = WarpRuntime::new();
        rt.start(profil, 42, aim, 0.0, DVec3::ZERO, 1000.0, true)
            .expect("Start");
        assert!(matches!(rt.phase(), WarpRuntimePhase::Aligning));
        // Ein Autopilot-Tick (Bug dreht etwas), dann abbrechen.
        let ship = TestShip {
            position_m: DVec3::ZERO,
            velocity_mps: DVec3::ZERO,
            rotation: DQuat::from_xyzw(0.0, 0.0, 0.0, 1.0),
        };
        let _ = rt.tick(&ship.warp_ship_state(), 0.0);
        rt.cancel();
        assert!(matches!(rt.phase(), WarpRuntimePhase::Idle));
        assert!(!rt.is_active());
        // Nach cancel: ein weiterer Tick ist ein No-op (Idle) — kein Panik,
        // keine Telemetrie, nicht finished, keine Rotation.
        let out = rt.tick(&ship.warp_ship_state(), 1.0);
        assert!(!out.finished);
        assert!(out.telemetry.is_none());
        assert!(out.rotation.is_none());
    }

    #[test]
    fn autopilot_schub_beschleunigt_entlang_ansteuerung() {
        // v0.1.6.33 (Roadmap 6.8g): Steht das SchiffStill (Tempo < Gate-Tempo),
        // Schubt der Autopilot entlang des Ansteuerungsvektors. Der Bug zeigt
        // hier schon zum Ziel (+X), nur das Tempo fehlt — nach ~2 s (50 m/s^2)
        // muss die Geschwindigkeit ~98 m/s betragen und die Phase noch
        // Aligning sein (das Gate-Tempo 187.5 m/s ist noch nicht erreicht).
        let profil = test_profil();
        let distance_m = 1.5e11;
        let aim = WarpAim {
            target_position_m: DVec3::new(distance_m, 0.0, 0.0),
            exclusion_radius_m: 0.0,
        };
        let mut rt = WarpRuntime::new();
        rt.start(profil, 42, aim, 0.0, DVec3::ZERO, 1000.0, true)
            .expect("Start");
        // Stillstand, Bug zum Ziel (+X): nur der Schub fehlt.
        let mut ship = TestShip {
            position_m: DVec3::ZERO,
            velocity_mps: DVec3::ZERO,
            rotation: DQuat::from_axis_angle(DVec3::Y, -std::f64::consts::FRAC_PI_2),
        };
        let dt = 1.0 / 30.0;
        let mut now_s = 0.0;
        for _ in 0..60 {
            // 60 Ticks * (1/30) s = 2 s (erster Tick dt=0, dann 59 Schub-Ticks).
            let outcome = rt.tick(&ship.warp_ship_state(), now_s);
            ship.apply(&outcome);
            now_s += dt;
        }
        assert!(
            matches!(rt.phase(), WarpRuntimePhase::Aligning),
            "Phase bleibt Aligning, bis das Gate-Tempo erreicht ist"
        );
        let v = ship.velocity_mps;
        assert!(
            v.dot(DVec3::X) > 90.0,
            "Schub beschleunigt zum Ziel (+X): {v:?}"
        );
        assert!(
            v.length() < 110.0,
            "Schub bleibt unter dem Gate-Tempo (nach 2 s < 110 m/s): {v:?}"
        );
    }

    #[test]
    fn autopilot_gate_passyiert_mit_f32_physik_writeback() {
        // v0.1.6.34 (Roadmap 6.8g-Followup): REGRESSIONSTEST fuer den
        // Autopilot-Deadlock. Der Schub von v0.1.6.33 cappte auf GENAU das
        // Gate-Tempo (187.5 m/s); net.rs schreibt die Outcome-Velocity jeden
        // Tick als f32 zurueck in den Physik-Zustand. Durch Vektor-
        // Akkumulation + f32-Rundung pendelt sich das Tempo bei generischen
        // (nicht achsigen) Ansteuerungsvektoren bei ~187.49999 m/s ein —
        // das harte `>=`-Gate in `is_aligned` schnappt NIE zu und die Phase
        // haengt endlos in Aligning (Tick-Replay der exakten Logik bei 30 Hz:
        // Winkel ~1e-6 Grad = OK, Tempo 187.49999359 < 187.5 fuer immer).
        // Warum die 6.8g-Tests gruen waren: `TestShip` rechnete in reinem
        // f64 OHNE f32-Round-Trip — dort ist `cur + (187.5 - cur) == 187.5`
        // exakt und das Gate passiert. Der Helper emuliert den Round-Trip
        // jetzt (siehe `TestShip::apply`).
        //
        // Setup: STILLSTAND, Bug zeigt WEG vom Ziel, Ziel in ~0,22 AU in
        // Richtung (1,1,0)/sqrt(2) — bewusst NICHT auf einer Achse: auf der
        // X-Achse allein ist 187.5 f32-exakt und der Deadlock fiel nicht auf.
        // Erwartung (nach dem Marge-Fix): Wechsel nach Warping(Accelerating)
        // innerhalb von <= 120 Simulationssekunden.
        let profil = test_profil();
        let cost = profil.warp_entry_cost_gj;
        let distance_m = 0.22 * 1.496e11; // ~0,22 AU (f64-Weltkoordinaten)
        let dir = DVec3::new(1.0, 1.0, 0.0).normalize();
        let aim = WarpAim {
            target_position_m: dir * distance_m,
            exclusion_radius_m: 0.0,
        };
        let mut rt = WarpRuntime::new();
        rt.start(profil, 42, aim, 0.0, DVec3::ZERO, 1000.0, true)
            .expect("Start");
        // Stillstand; Bug zeigt 180 Grad vom Ziel weg (dreht mit 90 Grad/s
        // zurueck; auch die Rotation wird pro Tick f32 zurueckgeschrieben).
        let away = -dir;
        let rot_axis = DVec3::NEG_Z.cross(away).normalize();
        let rot_angle = DVec3::NEG_Z.dot(away).acos();
        let mut ship = TestShip {
            position_m: DVec3::ZERO,
            velocity_mps: DVec3::ZERO,
            rotation: DQuat::from_axis_angle(rot_axis, rot_angle),
        };
        let dt = 1.0 / 30.0;
        let mut now_s = 0.0;
        let mut charged_at_s = f64::NEG_INFINITY;
        // <= 120 Simulationssekunden bei 30 Hz = 3600 Ticks.
        for _ in 0..3600 {
            let outcome = rt.tick(&ship.warp_ship_state(), now_s);
            if outcome.charge_gj == Some(cost) {
                charged_at_s = now_s;
            }
            ship.apply(&outcome);
            now_s += dt;
            if matches!(rt.phase(), WarpRuntimePhase::Warping(_)) {
                break;
            }
        }
        assert!(
            matches!(
                rt.phase(),
                WarpRuntimePhase::Warping(WarpPhase::Accelerating)
            ),
            "Timed-Warp muss innerhalb von 120 s nach Warping(Accelerating) \
             wechseln — sonst Deadlock (Phase haengt in {:?}: der f32-Writeback \
             verweigert das exakte Gate-Tempo 187.5 m/s)",
            rt.phase()
        );
        assert!(
            charged_at_s.is_finite(),
            "Gate-Pass bucht Gate-Energie (kein Haengen in Aligning)"
        );
    }
}
