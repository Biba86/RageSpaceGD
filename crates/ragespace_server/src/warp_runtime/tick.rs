//! Tick- und Phasen-Logik der Warp-Runtime: Aligning-Gate-Pass,
//! Plan-Abtastung (Warping), Dropout-Drift sowie die Datentypen
//! `WarpShipState`/`WarpTickOutcome` und `DROPOUT_WINDOW_S`.
//!
//! Rein mechanisch aus `warp_runtime.rs` ausgegliedert (Refactoring vor
//! 6.8c, kein Verhaltenswechsel); die oeffentliche API bleibt ueber die
//! Re-Exports in `crate::warp_runtime` identisch.

use glam::DVec3;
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

/// Schiffszustand, den das Runtime pro Tick braucht (f64, aus der Physik).
#[derive(Debug, Clone, Copy)]
pub struct WarpShipState {
    /// Aktuelle Welt-Position in Metern.
    pub position_m: DVec3,
    /// Aktueller Geschwindigkeitsvektor in m/s.
    pub velocity_mps: DVec3,
    /// Normalisierte Bug-Richtung (Align-Winkel-Pruefung).
    pub forward: DVec3,
}

/// Ergebnis eines Runtime-Ticks — net.rs wendet es auf Physik/Telemetrie an.
#[derive(Debug, Clone, PartialEq)]
pub struct WarpTickOutcome {
    /// Zu sendende Telemetrie; `None` = in diesem Tick nicht senden (~5-Hz-Gate
    /// + Phasenwechsel-Logik steckt im Runtime).
    pub telemetry: Option<WarpTelemetrySnapshot>,
    /// Neue Welt-Position, wenn der Warp den Flug steuert (Warping/Dropout);
    /// `None` = Physik laeuft normal weiter (Aligning/Idle).
    pub position_m: Option<DVec3>,
    /// Neuer Geschwindigkeitsvektor im Warp-Fall; `None` wie oben.
    pub velocity_mps: Option<DVec3>,
    /// `true` = Warp abgeschlossen; net.rs entfernt die Runtime.
    pub finished: bool,
    /// Energie in GJ, die in diesem Tick vom Capacitor abgebucht werden soll
    /// (Warp-Eintritt beim Gate-Pass Aligning -> Warping); `None` = keine.
    pub charge_gj: Option<f64>,
}
impl WarpRuntime {
    /// Ein Tick der State-Maschine zur Weltzeit `now_s` (Sekunden).
    pub fn tick(&mut self, ship: &WarpShipState, now_s: f64) -> WarpTickOutcome {
        match self.phase {
            WarpRuntimePhase::Idle => WarpTickOutcome {
                telemetry: None,
                position_m: None,
                velocity_mps: None,
                finished: false,
                charge_gj: None,
            },
            WarpRuntimePhase::Aligning => self.tick_aligning(ship, now_s),
            WarpRuntimePhase::Warping(_) => self.tick_warping(now_s),
            WarpRuntimePhase::Dropout => self.tick_dropout(now_s),
        }
    }
}

impl WarpRuntime {
    /// Aligning-Phase: prueft die Hard-Start-Bedingung (Peilwinkel + Tempo);
    /// bei `auto_warp` und ausrichtet wird Energie fuer den Gate-Pass
    /// reserviert (`charge_gj`) und in `Warping(Accelerating)` gewechselt.
    fn tick_aligning(&mut self, ship: &WarpShipState, now_s: f64) -> WarpTickOutcome {
        let Some(aim) = self.aim else {
            return self.noop_outcome();
        };
        let mut charge_gj = None;
        if self.auto_warp && !self.charged && self.is_aligned(ship, aim) {
            charge_gj = Some(self.profile.warp_entry_cost_gj);
            self.charged = true;
            self.warp_start_s = Some(now_s);
            self.phase = WarpRuntimePhase::Warping(WarpPhase::Accelerating);
        }
        let remaining_m = (aim.target_position_m - ship.position_m).length();
        let snap = WarpTelemetrySnapshot {
            phase: self.phase.wire_phase(),
            speed_mps: ship.velocity_mps.length(),
            remaining_m,
            progress: 0.0,
        };
        WarpTickOutcome {
            telemetry: self.emit_telemetry(now_s, snap),
            position_m: None,
            velocity_mps: None,
            finished: false,
            charge_gj,
        }
    }

    /// Warping-Phase: tastet den Plan ab und berechnet Flug-Position und
    /// -Geschwindigkeit deterministisch; bei `Done` wird gestreut und in
    /// `Dropout` gewechselt.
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
                finished: false,
                charge_gj: None,
            };
        }
        self.phase = WarpRuntimePhase::Warping(sample.phase);
        let position_m = aim.target_position_m - self.approach_dir * sample.rest_m;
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
}
