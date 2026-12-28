//! Server-authoritative Warp-Runtime (v0.1.6.26, Prompt 6.8; verdrahtet
//! v0.1.6.27, Prompt 6.8b).
//!
//! Traegt die serverautoritative 4-Phasen-Warp-State-Maschine (Idle ->
//! Aligning -> Warping[Accelerating/Cruising/Decelerating] -> Dropout) auf
//! Basis von `WarpPlan` (`ragespace_shared::warp`): Phasen-Ticking,
//! Telemetrie-Snapshots, deterministischer Ziel-Streu-Seed (FNV-1a-64 +
//! SplitMix64, bewusst ohne `rand`), Warp-Eintritts-Kosten-Pruefung und
//! Gate-Energie-Abbuchung. Die Verdrahtung in den Server-Tick-Loop
//! (Registry pro Client, Flug-Ueberschreibung, Telemetrie-Broadcast)
//! lebt in `crate::net`.
//!
//! Determinismus ist gewollt: Der Streu-Seed ist eine reine Funktion der
//! Ziel-Identitaet, damit Server und (spaeter) Client denselben
//! Austrittspunkt reproduzierbar berechnen koennen, ohne Zufall zuzulassen.

use glam::DVec3;
use ragespace_shared::messages::WarpTelemetryPhase;
use ragespace_shared::space::{
    clamp_outside_exclusion, SpaceObject, TargetRef, MIN_WARP_DISTANCE_M,
};
use ragespace_shared::warp::{WarpPhase, WarpPlan, WarpProfile};

/// Serverlokale Warp-Phase (feingranularer als das Wire-[`WarpPhase`]).
///
/// [`WarpPhase`] kennt nur die vier Flug-Phasen; die Runtime benoetigt
/// zusaetzlich `Idle` (kein Warp aktiv) und `Aligning` (Peilung vor dem
/// Warp-Start). Das Mapping auf das Wire-Enum erfolgt ueber
/// [`WarpRuntimePhase::wire_phase`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WarpRuntimePhase {
    /// Kein Warp aktiv.
    Idle,
    /// Peilung/Align-Manoever vor dem Warp-Start.
    Aligning,
    /// Aktiver Warp; die innere Phase ist das Wire-[`WarpPhase`].
    Warping(WarpPhase),
    /// Auslauf-Fenster nach dem Warp (Dropout).
    Dropout,
}

impl WarpRuntimePhase {
    /// Mappt die Runtime-Phase verlustfrei auf das Wire-Enum
    /// [`WarpTelemetryPhase`].
    ///
    /// `Idle -> Idle`, `Aligning -> Aligning`, `Warping(p) -> p` (über
    /// `From<WarpPhase>`), `Dropout -> Dropout`. Jedes [`WarpPhase`]
    /// mappt verlustfrei auf dasselbebenanntes [`WarpTelemetryPhase`]; die
    /// Runtime-Zustände `Idle`/`Aligning`/`Dropout` haben eigene
    /// Wire-Varianten und werden nicht mehr überladen.
    pub fn wire_phase(&self) -> WarpTelemetryPhase {
        match self {
            WarpRuntimePhase::Idle => WarpTelemetryPhase::Idle,
            WarpRuntimePhase::Aligning => WarpTelemetryPhase::Aligning,
            WarpRuntimePhase::Warping(p) => WarpTelemetryPhase::from(*p),
            WarpRuntimePhase::Dropout => WarpTelemetryPhase::Dropout,
        }
    }
}

/// Deterministischer PRNG (SplitMix64) ohne externe Abhaengigkeit.
///
/// NICHT kryptografisch — bewusst stabil und reproduzierbar ueber Versionen
/// und Plattformen hinweg (SipHash ist es nicht semver-stabil, `rand` ist
/// nicht deterministisch).
#[derive(Debug, Clone)]
pub struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    /// Erzeugt einen Generator mit dem Start-`seed`.
    pub fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// Naechster 64-Bit-Wert (SplitMix64-Mix, wrapping-Arithmetik).
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }

    /// Naechster f64 in `[0, 1)` (oberer 53 Bit, wie beim `rand`-Koenigsweg).
    pub fn next_f64(&mut self) -> f64 {
        let mantisse = self.next_u64() >> 11;
        (mantisse as f64) / ((1u64 << 53) as f64)
    }
}

/// FNV-1a-64 String-Hash (deterministisch, ohne `rand`/SipHash).
///
/// NICHT kryptografisch — bewusst stabil ueber Versionen hinweg. Basis fuer
/// den deterministischen Streu-Seed.
pub fn fnv1a64(bytes: &[u8]) -> u64 {
    const OFFSET: u64 = 0xcbf29ce484222325;
    const PRIME: u64 = 0x100000001b3;
    let mut hash = OFFSET;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(PRIME);
    }
    hash
}

/// Deterministischer Streu-Seed fuer ein [`TargetRef`].
///
/// Gleiche Ziel-Referenz ergibt denselben Seed (reproduzierbar ueber
/// Lade-grenzen und Plattformen hinweg).
pub fn target_seed(target: &TargetRef) -> u64 {
    let key = match target {
        TargetRef::Object(name) => format!("obj:{name}"),
        TargetRef::Entity(id) => format!("ent:{id}"),
    };
    fnv1a64(key.as_bytes())
}

/// Default-Warp-Profil (Fregatten-Klasse, v0.1.6.27 / Prompt 6.8b).
///
/// Fixe Konstanten — deterministisch und ohne Katalog-Abhängigkeit —,
/// verwendet von [`WarpRuntime::new`] und der Kommando-Verdrahtung in
/// `crate::net`. Ein schiffsvorlagen-getriebenes Profil folgt in einem
/// späteren Prompt.
pub fn default_warp_profile() -> WarpProfile {
    WarpProfile {
        warp_speed_au_s: 3.0,
        max_subwarp_speed_mps: 250.0,
        min_exit_radius_m: 100.0,
        align_angle_deg: 5.0,
        align_speed_frac: 0.75,
        warp_entry_cost_gj: 10.0,
    }
}

/// Ablehnungsgruende fuer einen Warp-Start (serverautoritaer).
#[derive(Debug, Clone, PartialEq)]
pub enum WarpRuntimeError {
    /// Capacitor reicht fuer den Warp-Eintritt nicht aus.
    InsufficientEnergy {
        /// Benoetigte Energie in GJ.
        required_gj: f64,
        /// Vorhandene Energie in GJ.
        available_gj: f64,
    },
    /// Ziel zu nah (unterhalb der Mindest-Warprdistanz).
    TargetTooClose {
        /// Distanz zum Ziel in Metern.
        distance_m: f64,
        /// Untergrenze in Metern.
        min_m: f64,
    },
    /// Peilung zum Ziel ausserhalb des Align-Winkels.
    NotAligned {
        /// Aktueller Winkel zum Ziel in Grad.
        angle_deg: f64,
        /// Maximal erlaubter Winkel in Grad.
        max_deg: f64,
    },
}

impl WarpRuntimeError {
    /// Menschlich lesbare Meldung (kein `Display`/`thiserror`).
    pub fn message(&self) -> String {
        match self {
            WarpRuntimeError::InsufficientEnergy {
                required_gj,
                available_gj,
            } => format!(
                "Energie unzureichend: {required_gj:.3} GJ noetig, {available_gj:.3} GJ verfuegbar"
            ),
            WarpRuntimeError::TargetTooClose { distance_m, min_m } => {
                format!("Ziel zu nah: {distance_m:.1} m < {min_m:.1} m Mindest-Warprdistanz")
            }
            WarpRuntimeError::NotAligned { angle_deg, max_deg } => format!(
                "Nicht ausgerichtet: {angle_deg:.3} Grad > {max_deg:.3} Grad Align-Schwelle"
            ),
        }
    }
}

/// Prueft, ob der Warp-Eintritt kostenmaeßig bezahlt werden kann.
///
/// Reine Funktion (kein IO): Vergleich `capacitor_gj` gegen
/// `profile.warp_entry_cost_gj`. Der eigentliche Abbuchung erfolgt in A4.
pub fn check_entry_cost(capacitor_gj: f64, profile: &WarpProfile) -> Result<(), WarpRuntimeError> {
    let required = profile.warp_entry_cost_gj;
    if capacitor_gj.is_finite() && capacitor_gj >= required {
        Ok(())
    } else {
        Err(WarpRuntimeError::InsufficientEnergy {
            required_gj: required,
            available_gj: capacitor_gj,
        })
    }
}

// =====================================================================
// 6.8b (Prompt 6.8, Increment 2/3): serverautoritative Warp-Runtime.
// =====================================================================

/// Radius der deterministischen Dropout-Streu-Kugel um das Ziel (Meter).
///
/// Beim Uebergang aus [`WarpPhase::Done`] nach Dropout wird das Schiff via
/// [`target_seed`] + [`SplitMix64`] (bewusst ohne `rand`) deterministisch in
/// dieser Kugel gestreut, damit Server und Client denselben Austrittspunkt
/// reproduzieren koennen.
pub const DROPOUT_SCATTER_RADIUS_M: f64 = 2_500.0;

/// Dauer des Dropout-Auslauf-Fensters (Sekunden).
///
/// Nach dem Scatter bleibt das Schiff fuer diese Zeit in Phase `Dropout`
/// (Telemetrie); danach endet der Warp und die normale Physik uebernimmt.
pub const DROPOUT_WINDOW_S: f64 = 1.0;

/// Minimaler Abstand zwischen zwei Warp-Telemetrie-Paketen (Sekunden, ~5 Hz).
///
/// net.rs sendet zusaetzlich sofort bei jeder Phasenanderung; das Runtime
/// merkt sich letzten Sendezeit + -phase und liefert [`WarpTickOutcome::telemetry`]
/// nur bei Faelligkeit oder Wechsel.
pub const TELEMETRY_INTERVAL_S: f64 = 0.2;

/// Auf geloestes Warp-Ziel: Welt-Position + Exklusionsradius (f64-Meter).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WarpAim {
    /// Ziel-Position in Welt-Metern.
    pub target_position_m: DVec3,
    /// Exklusions-Radius: der Dropout-Punkt wird herausgeschoben, sobald er
    /// naeher als dieser Radius ans Ziel liegt (`0.0` = kein Clamp).
    pub exclusion_radius_m: f64,
}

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

/// Telemetrie-Schnappschuss eines Ticks; net.rs baut daraus die
/// `ServerMessage::WarpTelemetry`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WarpTelemetrySnapshot {
    /// Wire-Phase (siehe [`WarpRuntimePhase::wire_phase`]).
    pub phase: WarpTelemetryPhase,
    /// Aktuelle Geschwindigkeit in m/s.
    pub speed_mps: f64,
    /// Restdistanz zum Ziel in Metern.
    pub remaining_m: f64,
    /// Fortschritt 0.0..=1.0.
    pub progress: f64,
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

/// Serverlokale Warp-Runtime eines Schiffs (Pro Client).
///
/// Treibt die 4-Phasen-State-Maschine ueber [`WarpPlan::sample`]:
/// Aligning -> Warping(Accelerating -> Cruising -> Decelerating) -> Dropout.
/// Der Flug wird deterministisch aus dem Plan berechnet (nicht aus der
/// Physik); net.rs setzt die zurueckgegebenen Position/Geschwindigkeit auf.
/// Die Energie wird beim Gate-Pass abgebucht (als [`WarpTickOutcome::charge_gj`]
/// zurueckgegeben, von net.rs via `CombatWorld::spend_capacitor_gj` gebucht).
#[derive(Debug, Clone)]
pub struct WarpRuntime {
    phase: WarpRuntimePhase,
    profile: WarpProfile,
    plan: Option<WarpPlan>,
    aim: Option<WarpAim>,
    target: TargetRef,
    approach_dir: DVec3,
    warp_start_s: Option<f64>,
    dropout_start_s: Option<f64>,
    dropout_position_m: Option<DVec3>,
    auto_warp: bool,
    charged: bool,
    seed: u64,
    last_telemetry_s: f64,
    last_telemetry_phase: WarpTelemetryPhase,
}

impl WarpRuntime {
    /// Neue, inaktive Runtime — nutzt das Default-Profil (Fregatten-Klasse,
    /// siehe [`default_warp_profile`]).
    pub fn new() -> Self {
        Self {
            phase: WarpRuntimePhase::Idle,
            profile: default_warp_profile(),
            plan: None,
            aim: None,
            target: TargetRef::Entity(u64::MAX),
            approach_dir: DVec3::X,
            warp_start_s: None,
            dropout_start_s: None,
            dropout_position_m: None,
            auto_warp: false,
            charged: false,
            seed: 0,
            last_telemetry_s: f64::NEG_INFINITY,
            last_telemetry_phase: WarpTelemetryPhase::Idle,
        }
    }

    /// Aktuelle Phase.
    pub fn phase(&self) -> WarpRuntimePhase {
        self.phase
    }

    /// True, wenn ein Warp aktiv ist.
    pub fn is_active(&self) -> bool {
        !matches!(self.phase, WarpRuntimePhase::Idle)
    }

    /// Startet einen Warp (oder Align-Manöver ohne `auto_warp`).
    ///
    /// Prueft Distanz (>= [`MIN_WARP_DISTANCE_M`]) und — falls `auto_warp` —
    /// die Eintrittskosten gegen `capacitor_gj`. Der eigentliche Abzug
    /// erfolgt beim Gate-Pass (siehe [`Self::tick`]), nicht hier.
    pub fn start(
        &mut self,
        profile: WarpProfile,
        target: TargetRef,
        aim: WarpAim,
        ship_position_m: DVec3,
        capacitor_gj: f64,
        auto_warp: bool,
    ) -> Result<(), WarpRuntimeError> {
        let delta = aim.target_position_m - ship_position_m;
        let distance_m = delta.length();
        if !distance_m.is_finite() || distance_m < MIN_WARP_DISTANCE_M {
            return Err(WarpRuntimeError::TargetTooClose {
                distance_m,
                min_m: MIN_WARP_DISTANCE_M,
            });
        }
        let plan =
            WarpPlan::new(&profile, distance_m).map_err(|_| WarpRuntimeError::TargetTooClose {
                distance_m,
                min_m: MIN_WARP_DISTANCE_M,
            })?;
        if auto_warp {
            check_entry_cost(capacitor_gj, &profile)?;
        }
        self.phase = WarpRuntimePhase::Aligning;
        self.profile = profile;
        self.plan = Some(plan);
        self.aim = Some(aim);
        self.seed = target_seed(&target);
        self.target = target;
        self.approach_dir = delta / distance_m;
        self.warp_start_s = None;
        self.dropout_start_s = None;
        self.dropout_position_m = None;
        self.auto_warp = auto_warp;
        self.charged = false;
        self.last_telemetry_s = f64::NEG_INFINITY;
        self.last_telemetry_phase = WarpTelemetryPhase::Aligning;
        Ok(())
    }

    /// Bricht einen aktiven Warp ab (Zurueck nach Idle).
    pub fn cancel(&mut self) {
        self.phase = WarpRuntimePhase::Idle;
        self.plan = None;
        self.aim = None;
        self.warp_start_s = None;
        self.dropout_start_s = None;
        self.dropout_position_m = None;
        self.charged = false;
    }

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

impl Default for WarpRuntime {
    fn default() -> Self {
        Self::new()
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
            let scatter =
                dropout_position(self.seed, aim.target_position_m, aim.exclusion_radius_m);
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

    /// Hard-Start-Bedingung: Peilung innerhalb [`WarpProfile::align_angle_deg`]
    /// des Bugs UND Tempo mindestens `align_speed_frac · max_subwarp_speed_mps`.
    ///
    /// Hinweis: [`WarpProfile::align_speed_frac`] ist in der Feld-Doku als
    /// Anteil von `v_max_mps` (Warp-Tempo) dokumentiert; im Aligning ist das
    /// Schiff jedoch noch subwarp, weshalb der Anteil hier gegen die
    /// Subwarp-Maximalgeschwindigkeit interpretiert wird (sonst unerreichbar).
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

    /// ~5-Hz-Telemetrie-Gate: liefert den Schnappschuss nur bei Phasenwechsel
    /// oder wenn [`TELEMETRY_INTERVAL_S`] seit dem letzten Senden vergangen ist.
    fn emit_telemetry(
        &mut self,
        now_s: f64,
        snap: WarpTelemetrySnapshot,
    ) -> Option<WarpTelemetrySnapshot> {
        let phase_changed = snap.phase != self.last_telemetry_phase;
        let interval_ok = now_s - self.last_telemetry_s >= TELEMETRY_INTERVAL_S;
        if phase_changed || interval_ok {
            self.last_telemetry_s = now_s;
            self.last_telemetry_phase = snap.phase;
            Some(snap)
        } else {
            None
        }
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

/// Deterministischer Dropout-Streu-Punkt: gleichmaessig in einer Kugel vom
/// Radius [`DROPOUT_SCATTER_RADIUS_M`] um `target_position_m`, danach aus der
/// Exklusions-Sphaere (`exclusion_radius_m`, siehe [`clamp_outside_exclusion`])
/// herausgeschoben.
///
/// Reine Funktion von (Seed, Ziel-Position, Exklusions-Radius) — kein `rand`,
/// reproduzierbar ueber Server/Client und Lade-Grenzen hinweg.
pub fn dropout_position(seed: u64, target_position_m: DVec3, exclusion_radius_m: f64) -> DVec3 {
    let mut rng = SplitMix64::new(seed);
    // Gleichmaessige Richtung auf der Einheitskugel: z ~ U[-1, 1], phi ~ U[0, 2pi).
    let z = 2.0 * rng.next_f64() - 1.0;
    let phi = std::f64::consts::TAU * rng.next_f64();
    // Gleichmaessig im Volumen: r = R * cbrt(u).
    let radius_m = DROPOUT_SCATTER_RADIUS_M * rng.next_f64().cbrt();
    let sin_theta = (1.0 - z * z).max(0.0).sqrt();
    let dir = DVec3::new(sin_theta * phi.cos(), sin_theta * phi.sin(), z);
    let raw = target_position_m + dir * radius_m;
    clamp_outside_exclusion(raw, target_position_m, exclusion_radius_m)
}

/// Loest [`TargetRef::Object`] in einen [`WarpAim`] auf (Position +
/// Exklusions-Radius = [`SpaceObject::min_standoff_m`]).
///
/// Fuer `TargetRef::Entity` wird `None` zurueckgegeben — die dynamische
/// Ziel-Position (Schiff) stellt der Aufrufer (net.rs) bereit und baut den
/// [`WarpAim`] dann selbst.
pub fn resolve_object_target(objects: &[SpaceObject], target: &TargetRef) -> Option<WarpAim> {
    let id = match target {
        TargetRef::Object(id) => id,
        TargetRef::Entity(_) => return None,
    };
    let obj = objects.iter().find(|candidate| candidate.id == *id)?;
    Some(WarpAim {
        target_position_m: obj.position_vec(),
        exclusion_radius_m: obj.min_standoff_m(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splitmix64_ist_deterministisch() {
        let mut a = SplitMix64::new(42);
        let mut b = SplitMix64::new(42);
        for _ in 0..1000 {
            assert_eq!(a.next_u64(), b.next_u64());
        }
        // Verschiedene Seeds erzeugen verschiedene Erstwerte (Sanity).
        let c = SplitMix64::new(0).next_u64();
        let d = SplitMix64::new(1).next_u64();
        assert_ne!(c, d);
    }

    #[test]
    fn splitmix64_next_f64_ist_in_null_eins() {
        let mut g = SplitMix64::new(7);
        for _ in 0..10_000 {
            let v = g.next_f64();
            assert!((0.0..1.0).contains(&v), "Wert ausserhalb [0,1): {v}");
        }
    }

    #[test]
    fn fnv1a64_kanonvektoren() {
        // Offizielle FNV-1a-64-Kanonvektoren.
        assert_eq!(fnv1a64(b""), 0xcbf29ce484222325);
        assert_eq!(fnv1a64(b"a"), 0xaf63dc4c8601ec8c);
        assert_eq!(fnv1a64(b"foobar"), 0x85944171f73967e8);
    }

    #[test]
    fn target_seed_ist_deterministisch_und_unterschiedlich() {
        let t1 = TargetRef::Object("Station Omega".into());
        let t2 = TargetRef::Object("Station Omega".into());
        let t3 = TargetRef::Object("Station Alpha".into());
        let e1 = TargetRef::Entity(99);
        assert_eq!(target_seed(&t1), target_seed(&t2));
        assert_ne!(target_seed(&t1), target_seed(&t3));
        assert_ne!(target_seed(&t1), target_seed(&e1));
    }

    #[test]
    fn wire_phase_mappt_runtime_auf_wire() {
        // Verlustfrei: jeder Runtime-Zustand landet auf die gleichnamige
        // Wire-Variante (`Warping(p)` über `From<WarpPhase>`).
        assert_eq!(
            WarpRuntimePhase::Idle.wire_phase(),
            WarpTelemetryPhase::Idle
        );
        assert_eq!(
            WarpRuntimePhase::Aligning.wire_phase(),
            WarpTelemetryPhase::Aligning
        );
        assert_eq!(
            WarpRuntimePhase::Warping(WarpPhase::Cruising).wire_phase(),
            WarpTelemetryPhase::Cruising
        );
        assert_eq!(
            WarpRuntimePhase::Dropout.wire_phase(),
            WarpTelemetryPhase::Dropout
        );
    }

    #[test]
    fn check_entry_cost_ok_bei_genug_energie() {
        let profil = test_profil();
        assert!(check_entry_cost(10.0, &profil).is_ok());
        assert!(check_entry_cost(999.0, &profil).is_ok());
    }

    #[test]
    fn check_entry_cost_lehnt_zu_wenig_energie_ab() {
        let profil = test_profil();
        let err = check_entry_cost(5.0, &profil).expect_err("muss ablehnen");
        assert_eq!(
            err,
            WarpRuntimeError::InsufficientEnergy {
                required_gj: 10.0,
                available_gj: 5.0,
            }
        );
        assert!(err.message().contains("Energie"));
    }

    /// Minimal-Profil fuer die Kosten-Tests (alle Felder explizit).
    fn test_profil() -> WarpProfile {
        WarpProfile {
            warp_speed_au_s: 3.0,
            max_subwarp_speed_mps: 250.0,
            min_exit_radius_m: 100.0,
            align_angle_deg: 5.0,
            align_speed_frac: 0.75,
            warp_entry_cost_gj: 10.0,
        }
    }

    #[test]
    fn start_lehnt_zu_nahes_ziel_ab() {
        let aim = WarpAim {
            target_position_m: DVec3::new(1000.0, 0.0, 0.0),
            exclusion_radius_m: 0.0,
        };
        let mut rt = WarpRuntime::new();
        let err = rt
            .start(
                test_profil(),
                TargetRef::Object("X".into()),
                aim,
                DVec3::ZERO,
                1000.0,
                false,
            )
            .expect_err("zu nahes Ziel muss ablehnen");
        assert!(matches!(err, WarpRuntimeError::TargetTooClose { .. }));
    }

    #[test]
    fn start_lehnt_zu_wenig_energie_ab() {
        let aim = WarpAim {
            target_position_m: DVec3::new(1.5e11, 0.0, 0.0),
            exclusion_radius_m: 0.0,
        };
        let mut rt = WarpRuntime::new();
        let err = rt
            .start(
                test_profil(),
                TargetRef::Object("X".into()),
                aim,
                DVec3::ZERO,
                5.0,
                true,
            )
            .expect_err("zu wenig Energie muss ablehnen");
        assert!(matches!(err, WarpRuntimeError::InsufficientEnergy { .. }));
    }

    #[test]
    fn cancel_setzt_zurueck_auf_idle() {
        let aim = WarpAim {
            target_position_m: DVec3::new(1.5e11, 0.0, 0.0),
            exclusion_radius_m: 0.0,
        };
        let mut rt = WarpRuntime::new();
        rt.start(
            test_profil(),
            TargetRef::Object("X".into()),
            aim,
            DVec3::ZERO,
            1000.0,
            true,
        )
        .expect("Start");
        assert!(rt.is_active());
        rt.cancel();
        assert!(!rt.is_active());
        assert!(matches!(rt.phase(), WarpRuntimePhase::Idle));
    }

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
        rt.start(
            profil,
            TargetRef::Object("Test".into()),
            aim,
            DVec3::ZERO,
            1000.0,
            true,
        )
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
    fn dropout_position_ist_deterministisch() {
        let ziel = DVec3::new(1.0, 2.0, 3.0);
        let p1 = dropout_position(123, ziel, 0.0);
        assert_eq!(
            p1,
            dropout_position(123, ziel, 0.0),
            "gleicher Seed -> gleicher Punkt"
        );
        assert_ne!(
            p1,
            dropout_position(124, ziel, 0.0),
            "andere Seeds -> anderer Punkt"
        );
        assert!(
            (p1 - ziel).length() <= DROPOUT_SCATTER_RADIUS_M + 1e-6,
            "Punkt muss in der Streu-Kugel liegen"
        );
    }

    #[test]
    fn dropout_position_respektiert_exklusion() {
        let ziel = DVec3::ZERO;
        for seed in 0..100 {
            let p = dropout_position(seed, ziel, 1_000.0);
            assert!(
                (p - ziel).length() >= 1_000.0 - 1e-6,
                "Seed {seed} liegt in der Exklusions-Sphaere"
            );
        }
    }

    #[test]
    fn resolve_object_target_loest_objekt_auf() {
        use ragespace_shared::space::{GridAnchorMode, SpaceObjectKind};
        let obj = SpaceObject {
            id: "station_a".into(),
            name: "Station A".into(),
            system_id: "sys".into(),
            position_m: [1000.0, 2000.0, 3000.0],
            radius_m: 500.0,
            grid_radius_m: 10_000.0,
            anchor_mode: GridAnchorMode::Centered,
            kind: SpaceObjectKind::Station,
        };
        let objekte = [obj];
        let aim = resolve_object_target(&objekte, &TargetRef::Object("station_a".into()))
            .expect("Objekt muss sich aufloesen");
        assert_eq!(aim.target_position_m, DVec3::new(1000.0, 2000.0, 3000.0));
        assert_eq!(aim.exclusion_radius_m, 500.0 + 2_500.0);
        assert!(
            resolve_object_target(&objekte, &TargetRef::Object("gibts_nicht".into())).is_none()
        );
        assert!(resolve_object_target(&objekte, &TargetRef::Entity(1)).is_none());
    }

    #[test]
    fn telemetrie_gat_ist_5hz() {
        let mut rt = WarpRuntime::new();
        let snap = |phase| WarpTelemetrySnapshot {
            phase,
            speed_mps: 1.0,
            remaining_m: 0.0,
            progress: 0.0,
        };
        // Phasenwechsel (Idle -> Accelerating): sendet sofort.
        assert!(rt
            .emit_telemetry(0.0, snap(WarpTelemetryPhase::Accelerating))
            .is_some());
        // Gleiche Phase innerhalb 0.2 s: sendet nicht.
        assert!(rt
            .emit_telemetry(0.1, snap(WarpTelemetryPhase::Accelerating))
            .is_none());
        // >= 0.2 s seit letztem Senden (letztes war 0.0): sendet wieder.
        assert!(rt
            .emit_telemetry(0.25, snap(WarpTelemetryPhase::Accelerating))
            .is_some());
    }
}
