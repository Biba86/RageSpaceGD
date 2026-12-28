//! Server-authoritative Warp-Runtime (v0.1.6.26, Prompt 6.8, Increment 1/A2).
//!
//! Traegt die serverautoritative 4-Phasen-Warp-State-Maschine (Aligning ->
//! Accelerating -> Cruising -> Decelerating/Dropout). Dieses Inkrement
//! liefert das Skeleton: das serverlokale Phasen-Enum, einen
//! deterministischen Ziel-Streu-Seed (FNV-1a-64 + SplitMix64, bewusst ohne
//! `rand`) und die Warp-Eintritts-Kosten-Pruefung. Phasen-Ticking,
//! Telemetrie-Broadcast und der eigentliche Energie-Abbuchung folgen in
//! A3/A4.
//!
//! Determinismus ist gewollt: Der Streu-Seed ist eine reine Funktion der
//! Ziel-Identitaet, damit Server und (spaeter) Client denselben
//! Austrittspunkt reproduzierbar berechnen koennen, ohne Zufall zuzulassen.

use ragespace_shared::messages::WarpTelemetryPhase;
use ragespace_shared::space::TargetRef;
use ragespace_shared::warp::{WarpPhase, WarpProfile};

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
}
