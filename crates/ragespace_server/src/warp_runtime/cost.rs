//! Eintritts-Kosten des Warps: Default-Profil (Fregatten-Klasse),
//! serverautoritaere Ablehnungsgruende und der reine Kosten-Check gegen
//! den Capacitor.
//!
//! Rein mechanisch aus `warp_runtime.rs` ausgegliedert (Refactoring vor
//! 6.8c, kein Verhaltenswechsel); die oeffentliche API bleibt ueber die
//! Re-Exports in `crate::warp_runtime` identisch.

use ragespace_shared::warp::WarpProfile;

/// Default-Warp-Profil (Fregatten-Klasse, v0.1.6.27 / Prompt 6.8b).
///
/// Fixe Konstanten — deterministisch und ohne Katalog-Abhängigkeit —,
/// verwendet von [`super::WarpRuntime::new`] und der Kommando-Verdrahtung in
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
    /// Ziel zu nah (Anflugstrecke unterhalb der Mindest-Warprdistanz).
    ///
    /// v0.1.6.63 (Prompt 6.63 — Standoff-Fix): `distance_m` nennt die
    /// ANFLUGSTRECKE (Ziel-Distanz − `range_m`), gegen die der MIN-Guard
    /// gilt — die Bahn endet am Standoff-Punkt, nicht im Zielzentrum.
    TargetTooClose {
        /// Anflugstrecke in Metern (Ziel-Distanz − Reichweite).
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
    /// Gewuenschte Warp-Reichweite ungueltig (v0.1.6.29, Prompt 6.8d).
    ///
    /// `range_m` ist entweder nicht endlich, negativ oder oberhalb
    /// [`MAX_WARP_RANGE_M`]; serverautoritaet abgelehnt, bevor Distance/
    /// Energie geprueft werden.
    RangeTooLarge {
        /// Angeforderte Reichweite in Metern.
        range_m: f64,
        /// Maximal erlaubte Reichweite in Metern.
        max_m: f64,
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
                format!(
                    "Ziel zu nah: Anflugstrecke {distance_m:.1} m < {min_m:.1} m Mindest-Warprdistanz"
                )
            }
            WarpRuntimeError::NotAligned { angle_deg, max_deg } => format!(
                "Nicht ausgerichtet: {angle_deg:.3} Grad > {max_deg:.3} Grad Align-Schwelle"
            ),
            WarpRuntimeError::RangeTooLarge { range_m, max_m } => {
                format!("Warp-Reichweite ungueltig: {range_m} m ausserhalb [0, {max_m:.0}] m")
            }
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

/// Maximale gueltige Warp-Reichweite in Metern (v0.1.6.29, Prompt 6.8d).
///
/// Obergrenze gegen Missbrauchs-Skalierung: Reichweiten ueber diesem Wert
/// werden serverautoritaet abgelehnt (siehe [`validate_warp_range`]).
pub const MAX_WARP_RANGE_M: f64 = 1_000_000.0;

/// Prueft die gewuenschte Warp-Reichweite (v0.1.6.29, Prompt 6.8d).
///
/// Gueltig ist `range_m`, wenn es **endlich**, `>= 0.0` und `<=
/// [`MAX_WARP_RANGE_M`]` ist. `0.0` bedeutet "Ankunft direkt am Ziel bzw.
/// am Standoff-Clamp" (Bestandsverhalten vor 6.8d). Verstoesse liefern
/// [`WarpRuntimeError::RangeTooLarge`].
///
/// Reine Funktion (kein IO) — aufgerufen von [`super::WarpRuntime::start`]
/// (Timed-Pfad) und der Kommando-Verdrahtung in `crate::net` (bedeckt
/// damit auch der Instant-Pfad).
pub fn validate_warp_range(range_m: f64) -> Result<(), WarpRuntimeError> {
    if range_m.is_finite() && (0.0..=MAX_WARP_RANGE_M).contains(&range_m) {
        Ok(())
    } else {
        Err(WarpRuntimeError::RangeTooLarge {
            range_m,
            max_m: MAX_WARP_RANGE_M,
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::warp_runtime::testutil::test_profil;

    use super::*;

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

    #[test]
    fn validate_warp_range_grenzen() {
        // v0.1.6.29 (Prompt 6.8d): gueltige Reichweiten.
        assert!(validate_warp_range(0.0).is_ok());
        assert!(validate_warp_range(MAX_WARP_RANGE_M / 2.0).is_ok());
        assert!(validate_warp_range(MAX_WARP_RANGE_M).is_ok());
        // Ungueltige Reichweiten: negativ, NaN, unendlich, ueber Obergrenze.
        for range_m in [-1.0, f64::NAN, f64::INFINITY, MAX_WARP_RANGE_M + 1.0] {
            let err = validate_warp_range(range_m).expect_err("muss ablehnen");
            assert!(
                matches!(err, WarpRuntimeError::RangeTooLarge { .. }),
                "range_m={range_m} muss RangeTooLarge liefern"
            );
        }
        assert!(validate_warp_range(-5.0)
            .expect_err("muss ablehnen")
            .message()
            .contains("Reichweite"));
    }
}
