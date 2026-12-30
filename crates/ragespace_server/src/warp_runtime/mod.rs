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
//!
//! Modul-Schnitt (Refactoring vor 6.8c — rein mechanisch, kein
//! Verhaltenswechsel): `seed` traegt den deterministischen PRNG
//! (SplitMix64/FNV-1a-64), den Ziel-Seed und die Dropout-Streuung; `tick`
//! die Phasen-Ticks; `telemetry` das ~5-Hz-Telemetrie-Gate; `cost` die
//! Eintritts-Kosten. Diese Datei fuehrt die oeffentliche API
//! ([`WarpRuntime`], [`WarpRuntimePhase`], [`WarpAim`],
//! [`resolve_object_target`]) plus alle Re-Exports, sodass bestehende
//! Importe ueber `crate::warp_runtime::...` (siehe `crate::net`)
//! unveraendert funktionieren.

mod cost;
mod seed;
mod telemetry;
mod tick;

use glam::DVec3;
use ragespace_shared::messages::WarpTelemetryPhase;
use ragespace_shared::space::{SpaceObject, TargetRef, MIN_WARP_DISTANCE_M};
use ragespace_shared::warp::{WarpPhase, WarpPlan, WarpProfile};

pub use cost::{
    check_entry_cost, default_warp_profile, validate_warp_range, WarpRuntimeError, MAX_WARP_RANGE_M,
};
pub use seed::{
    dropout_position, fnv1a64, position_seed, ranged_dropout_position, target_seed, SplitMix64,
    DROPOUT_SCATTER_RADIUS_M,
};
pub use telemetry::{WarpTelemetrySnapshot, TELEMETRY_INTERVAL_S};
pub use tick::{WarpShipState, WarpTickOutcome, DROPOUT_WINDOW_S};

// =====================================================================
// 6.8b (Prompt 6.8, Increment 2/3): serverautoritative Warp-Runtime.
// =====================================================================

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
    /// mappt verlustfrei auf dasselbenanntes [`WarpTelemetryPhase`]; die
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

/// Auf geloestes Warp-Ziel: Welt-Position + Exklusionsradius (f64-Meter).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WarpAim {
    /// Ziel-Position in Welt-Metern.
    pub target_position_m: DVec3,
    /// Exklusions-Radius: der Dropout-Punkt wird herausgeschoben, sobald er
    /// naeher als dieser Radius ans Ziel liegt (`0.0` = kein Clamp).
    pub exclusion_radius_m: f64,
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
    /// v0.1.6.29 (Prompt 6.8d): Gewuenschte Ankunftsdistanz (Reichweite,
    /// Range) in Metern. v0.1.6.63 (Prompt 6.63): sie bestimmt jetzt den
    /// ENDPUKT des Sichtflugs — die Warping-Bahn endet am Standoff
    /// `Ziel − Richtung × range_m` (der Plan deckt nur die Anflugstrecke
    /// `Distanz − range_m` ab); erst von dort streut der Dropout weiter
    /// (Streu-Punkt mindestens so weit vom Ziel, siehe
    /// `warp_runtime::ranged_dropout_position`). `0.0` = Bestandsverhalten
    /// (Standoff = Zentrum, der Exklusions-Clamp allein entscheidet).
    range_m: f64,
    approach_dir: DVec3,
    warp_start_s: Option<f64>,
    dropout_start_s: Option<f64>,
    dropout_position_m: Option<DVec3>,
    /// v0.1.6.33 (Roadmap 6.8g): Weltzeit des letzten `tick` — Basis für das
    /// Autopilot-Delta `dt_s` im `Aligning` (der Server-Autopilot dreht den
    /// Bug zum Ansteuerungsvektor und Schubt). `None` = noch kein Tick seit
    /// `start`/`cancel` (erster Tick manövrieret nicht, nur Pruefung).
    last_tick_s: Option<f64>,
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
            range_m: 0.0,
            approach_dir: DVec3::X,
            warp_start_s: None,
            dropout_start_s: None,
            dropout_position_m: None,
            last_tick_s: None,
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
    /// `seed` bestimmt den deterministischen Dropout-Streu-Punkt (frueher
    /// intern aus dem [`TargetRef`] abgeleitet — v0.1.6.29/6.8d vom Caller
    /// uebergeben, damit auch reine Positions-Warps streuen koennen).
    /// `range_m` (v0.1.6.29) ist die gewuenschte Ankunftsdistanz in Metern
    /// (siehe [`validate_warp_range`]).
    ///
    /// Prueft zuerst die Reichweite, dann die ANFLUGSTRECKE
    /// (Ziel-Distanz − `range_m`, v0.1.6.63) gegen
    /// [`MIN_WARP_DISTANCE_M`] und — falls `auto_warp` — die
    /// Eintrittskosten gegen `capacitor_gj`. Der eigentliche Abzug erfolgt
    /// beim Gate-Pass (siehe [`Self::tick`]), nicht hier.
    // 6.8d fügte `seed` + `range_m` hinzu (8 Args inkl. `self`); ein
    // Param-Bundle ist ein eigener Refactor-Task, hier nur unterdrueckt.
    #[allow(clippy::too_many_arguments)]
    pub fn start(
        &mut self,
        profile: WarpProfile,
        seed: u64,
        aim: WarpAim,
        range_m: f64,
        ship_position_m: DVec3,
        capacitor_gj: f64,
        auto_warp: bool,
    ) -> Result<(), WarpRuntimeError> {
        // Command-Valideitaet (v0.1.6.29): Reichweite zuerst pruefen —
        // unabhaengig von Ziel/Distanz/Energie.
        validate_warp_range(range_m)?;
        let delta = aim.target_position_m - ship_position_m;
        let distance_m = delta.length();
        // v0.1.6.63 (Prompt 6.63 — Standoff-Fix): Der Plan uebernimmt nur
        // die ANFLUGSTRECKE `distance_m − range_m`, damit die sichtbare
        // Bahn am Standoff-Punkt `Ziel − Richtung × range_m` endet und
        // nicht im Zielzentrum (6.10-Befund: "Schiff fliegt durch das
        // Objekt"). Der MIN-Guard gilt deshalb gegen die Anflugstrecke:
        // ein Ziel mit Zentrum-Distanz > MIN, aber Anflugstrecke < MIN
        // ( grosses range_m) wird abgelehnt — die Fehlermeldung nennt die
        // Anflugstrecke. `max(0.0)` faengt range_m >= distance_m ab;
        // NaN/Infinity faellt ueber den Finite-Check durch.
        let approach_distance_m = (distance_m - range_m).max(0.0);
        if !distance_m.is_finite() || approach_distance_m < MIN_WARP_DISTANCE_M {
            return Err(WarpRuntimeError::TargetTooClose {
                distance_m: approach_distance_m,
                min_m: MIN_WARP_DISTANCE_M,
            });
        }
        let plan = WarpPlan::new(&profile, approach_distance_m).map_err(|_| {
            WarpRuntimeError::TargetTooClose {
                distance_m: approach_distance_m,
                min_m: MIN_WARP_DISTANCE_M,
            }
        })?;
        if auto_warp {
            check_entry_cost(capacitor_gj, &profile)?;
        }
        self.phase = WarpRuntimePhase::Aligning;
        self.profile = profile;
        self.plan = Some(plan);
        self.aim = Some(aim);
        self.seed = seed;
        self.range_m = range_m;
        self.approach_dir = delta / distance_m;
        self.warp_start_s = None;
        self.dropout_start_s = None;
        self.dropout_position_m = None;
        self.last_tick_s = None;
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
        self.last_tick_s = None;
        self.charged = false;
    }
}

impl Default for WarpRuntime {
    fn default() -> Self {
        Self::new()
    }
}

/// Loest [`TargetRef::Object`] in einen [`WarpAim`] auf (Position +
/// Exklusions-Radius = [`SpaceObject::min_standoff_m`]).
///
/// Fuer `TargetRef::Entity` und `TargetRef::Position` (v0.1.6.61) wird
/// `None` zurueckgegeben — die dynamische Ziel-Position (Schiff) bzw. die
/// reine Position stellt der Aufrufer (net.rs) bereit und baut den
/// [`WarpAim`] dann selbst.
pub fn resolve_object_target(objects: &[SpaceObject], target: &TargetRef) -> Option<WarpAim> {
    let id = match target {
        TargetRef::Object(id) => id,
        TargetRef::Entity(_) => return None,
        // v0.1.6.61: reine Positionen werden nicht ueber den Katalog
        // aufgeloesst (der Aufrufer `resolve_warp_aim` behandelt sie
        // direkt); defensiv `None`.
        TargetRef::Position(_) => return None,
    };
    let obj = objects.iter().find(|candidate| candidate.id == *id)?;
    Some(WarpAim {
        target_position_m: obj.position_vec(),
        exclusion_radius_m: obj.min_standoff_m(),
    })
}

#[cfg(test)]
pub(crate) mod testutil {
    use ragespace_shared::warp::WarpProfile;

    /// Minimal-Profil fuer die Tests (alle Felder explizit).
    pub fn test_profil() -> WarpProfile {
        WarpProfile {
            warp_speed_au_s: 3.0,
            max_subwarp_speed_mps: 250.0,
            min_exit_radius_m: 100.0,
            align_angle_deg: 5.0,
            align_speed_frac: 0.75,
            warp_entry_cost_gj: 10.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testutil::test_profil;
    use super::*;

    /// Minimaler Test-Seed (Determinismus wird separat in `seed.rs` getestet).
    const TEST_SEED: u64 = 42;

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
                TEST_SEED,
                aim,
                0.0,
                DVec3::ZERO,
                1000.0,
                false,
            )
            .expect_err("zu nahes Ziel muss ablehnen");
        assert!(matches!(err, WarpRuntimeError::TargetTooClose { .. }));
    }

    #[test]
    fn start_prueft_min_distanz_gegen_anflugstrecke() {
        // v0.1.6.63 (Prompt 6.63 — Standoff-Fix): Der MIN-Guard gilt gegen
        // die ANFLUGSTRECKE (Ziel-Distanz − range_m), nicht gegen die
        // Zentrum-Distanz: distance_m > MIN, aber Anflugstrecke < MIN
        // ( grosses range_m) => TargetTooClose; die Meldung nennt die
        // Anflugstrecke.
        let distance_m = MIN_WARP_DISTANCE_M + 50_000.0; // Zentrum: > MIN
        let range_m = 60_000.0; // Anflug = 140 km < MIN (150 km)
        let aim = WarpAim {
            target_position_m: DVec3::new(distance_m, 0.0, 0.0),
            exclusion_radius_m: 0.0,
        };
        let mut rt = WarpRuntime::new();
        let err = rt
            .start(
                test_profil(),
                TEST_SEED,
                aim,
                range_m,
                DVec3::ZERO,
                1000.0,
                true,
            )
            .expect_err("Anflugstrecke unter MIN muss ablehnen");
        assert!(
            matches!(err, WarpRuntimeError::TargetTooClose { .. }),
            "muss TargetTooClose liefern"
        );
        // Gemeldet wird die Anflugstrecke (nicht die Zentrum-Distanz).
        let WarpRuntimeError::TargetTooClose {
            distance_m: gemeldet,
            min_m,
        } = err
        else {
            panic!("muss TargetTooClose sein");
        };
        assert!(
            (gemeldet - (distance_m - range_m)).abs() < 1e-9,
            "gemeldet wird die Anflugstrecke ({gemeldet}), nicht {distance_m}"
        );
        assert_eq!(min_m, MIN_WARP_DISTANCE_M);

        // Grenzwert (dokumentiert): Anflugstrecke == MIN ist noch gueltig
        // — WarpPlan::new akzeptiert exakt MIN_WARP_DISTANCE_M.
        let aim_grenz = WarpAim {
            target_position_m: DVec3::new(MIN_WARP_DISTANCE_M + range_m, 0.0, 0.0),
            exclusion_radius_m: 0.0,
        };
        let mut rt_grenz = WarpRuntime::new();
        rt_grenz
            .start(
                test_profil(),
                TEST_SEED,
                aim_grenz,
                range_m,
                DVec3::ZERO,
                1000.0,
                true,
            )
            .expect("Anflugstrecke == MIN muss gelten");
        assert!(rt_grenz.is_active());
    }

    #[test]
    fn start_lehnt_zu_wenig_energie_ab() {
        let aim = WarpAim {
            target_position_m: DVec3::new(1.5e11, 0.0, 0.0),
            exclusion_radius_m: 0.0,
        };
        let mut rt = WarpRuntime::new();
        let err = rt
            .start(test_profil(), TEST_SEED, aim, 0.0, DVec3::ZERO, 5.0, true)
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
            TEST_SEED,
            aim,
            0.0,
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
    fn start_lehnt_ungueltige_reichweite_ab() {
        // v0.1.6.29 (Prompt 6.8d): negative/NaN/unendliche/ueber hoehlte
        // Reichweiten werden abgelehnt (RangeTooLarge), bevor Distanz/
        // Energie geprueft werden.
        let aim = WarpAim {
            target_position_m: DVec3::new(1.5e11, 0.0, 0.0),
            exclusion_radius_m: 0.0,
        };
        let mut rt = WarpRuntime::new();
        for range_m in [-1.0, f64::NAN, f64::INFINITY, MAX_WARP_RANGE_M + 1.0] {
            let err = rt
                .start(
                    test_profil(),
                    TEST_SEED,
                    aim,
                    range_m,
                    DVec3::ZERO,
                    1000.0,
                    true,
                )
                .expect_err("ungueltige Reichweite muss ablehnen");
            assert!(
                matches!(err, WarpRuntimeError::RangeTooLarge { .. }),
                "range_m={range_m} muss RangeTooLarge liefern"
            );
        }
    }
}
