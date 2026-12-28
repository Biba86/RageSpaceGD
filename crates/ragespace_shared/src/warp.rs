//! EVE-Warp-Mathematik (Stufe 6, Prompt 6.0b, v0.1.5.9) als reines,
//! deterministisches `f64`-Modul — ohne Server-/Katalog-Kopplung.
//!
//! ## Modell
//! [`WarpPlan::new`] leitet aus [`WarpProfile`] und der Ziel-Distanz
//! (strikt `f64`-Meter, nie f32) einen kompletten Warp-Plan ab:
//!
//! - **Accelerating:** `v(t) = v_max_mps·(1 − e^(−k_accel·t))`,
//!   Strecke `d_accel(t) = v_max_mps·(t − (1 − e^(−k_accel·t))/k_accel)`.
//! - **Cruising** (nur Langstrecken-Plan): konstant `v_peak_mps`.
//! - **Decelerating:** Invariante `v(r) = k_decel_per_s·r` mit
//!   `r(t_d) = r_decel_start_m·e^(−k_decel·t_d)` bis `exit_radius_m`.
//!
//! Abgeleitete Raten (Einheiten explizit): `v_max_mps = warp_speed_au_s·AU_M`
//! [m/s]; `k_accel_per_s = warp_speed_au_s` [1/s];
//! `k_decel_per_s = (warp_speed_au_s/3).min(2.0)` [1/s];
//! `v_dropout_mps = (max_subwarp_speed_mps·0.5).min(MAX_WARP_DROPOUT_MPS)`
//! [m/s]; `exit_radius_m = (v_dropout_mps/k_decel_per_s).max(min_exit_radius_m)`
//! [m].
//!
//! ## Regime-Entscheidung
//! Volllast-Schwelle `v_full_mps = FULL_SPEED_FRACTION·v_max_mps`; benötigte
//! Gesamtstrecke `d_full_m = d_accel_of_v(v_full_mps) + v_full_mps/k_decel_per_s`.
//! Ab `distance_m >= d_full_m` gibt es eine `Cruising`-Phase; darunter löst
//! eine 64-Schritt-Bisektion über die streng monotone Funktion
//! `f(v) = d_accel_of_v(v) + v/k_decel_per_s − distance_m` das Peak-Tempo
//! `v_peak_mps ∈ (v_dropout_mps, v_full_mps]`.
//!
//! ## Eigentum
//! Nur der Server berechnet [`WarpPlan`] (und sendet künftig `WarpState`);
//! der Client interpoliert ausschließlich HUD/Visuals. Dieses Modul ist
//! bewusst reine Mathematik — keine Zeit-, IO- oder Katalog-Abhängigkeit.
//!
//! ## Kantendegradation
//! Für pathologisch langsame Warp-Profile (`warp_speed_au_s` so klein, dass
//! `v_dropout_mps/k_decel_per_s > distance_m`) enthält `f` keine Nullstelle
//! im Intervall; die Bisektion konvergiert dann gegen die untere Schranke
//! `v_dropout_mps` (dokumentiertes Verhalten — kein Panic, kein Fehler).

use serde::{Deserialize, Serialize};

use crate::space::{AU_M, MIN_WARP_DISTANCE_M};

/// Maximale Warp-Dropout-Geschwindigkeit in m/s (EVE-Leitlinie Stufe 6).
pub const MAX_WARP_DROPOUT_MPS: f64 = 100.0;
/// Standard-Minimal-Austrittsradius in Metern.
pub const DEFAULT_MIN_EXIT_RADIUS_M: f64 = 100.0;
/// Anteil von `v_max_mps`, der als Volllast-Cruise-Tempo gilt.
pub const FULL_SPEED_FRACTION: f64 = 0.999;

/// Phase eines [`WarpPlan`] zum Zeitpunkt `elapsed_s`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WarpPhase {
    /// Exponentielle Annäherung an das Peak-Tempo.
    Accelerating,
    /// Konstantes Volllast-Tempo (nur Langstrecken-Plan).
    Cruising,
    /// Abbremsung unter der Decel-Invariante bis `exit_radius_m`.
    Decelerating,
    /// Plan abgeschlossen (Restdistanz = `exit_radius_m`).
    Done,
}

/// Eingabeprofil für [`WarpPlan::new`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WarpProfile {
    /// Warp-Geschwindigkeit in AU/s (bestimmt auch `k_accel_per_s` in [1/s]).
    pub warp_speed_au_s: f64,
    /// Maximalsubwarp-Geschwindigkeit in m/s (Basis für `v_dropout_mps`).
    pub max_subwarp_speed_mps: f64,
    /// Minimaler Austrittsradius in Metern.
    pub min_exit_radius_m: f64,
    /// Align-Schwellenwinkel in Grad: ein Warp startet erst, wenn die
    /// Peilung zum Ziel innerhalb dieses Winkels liegt.
    #[serde(default = "default_align_angle_deg")]
    pub align_angle_deg: f64,
    /// Anteil von `v_max_mps`, der für das Align-Manöver erreicht sein muss.
    #[serde(default = "default_align_speed_frac")]
    pub align_speed_frac: f64,
    /// Energiekosten des Warp-Eintritts in GJ (Capacitor-Abzug serverseitig).
    #[serde(default = "default_warp_entry_cost_gj")]
    pub warp_entry_cost_gj: f64,
}

/// Default für [`WarpProfile::align_angle_deg`] (Grad).
fn default_align_angle_deg() -> f64 {
    5.0
}

/// Default für [`WarpProfile::align_speed_frac`] (Anteil von `v_max_mps`).
fn default_align_speed_frac() -> f64 {
    0.75
}

/// Default für [`WarpProfile::warp_entry_cost_gj`] (GJ).
fn default_warp_entry_cost_gj() -> f64 {
    10.0
}

/// Momentaufnahme eines [`WarpPlan`] zur Zeit `elapsed_s`
/// (siehe [`WarpPlan::sample`]).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WarpSample {
    /// Restdistanz zum Ziel in Metern.
    pub rest_m: f64,
    /// Aktuelle Geschwindigkeit in m/s.
    pub v_mps: f64,
    /// Aktuelle Phase.
    pub phase: WarpPhase,
}

/// Fehler einer [`WarpPlan`]-Berechnung.
#[derive(Debug, Clone, PartialEq)]
pub enum WarpPlanError {
    /// Profil ungültig (Feld ≤ 0 oder nicht finite); statischer Hinweis.
    InvalidProfile(&'static str),
    /// Distanz unterhalb [`MIN_WARP_DISTANCE_M`] (oder nicht finite).
    DistanceBelowMin {
        /// Angeforderte Distanz in Metern.
        distance_m: f64,
        /// Untergrenze in Metern (= [`MIN_WARP_DISTANCE_M`]).
        min_m: f64,
    },
}
/// Vollständiger Warp-Plan: abgeleitete Raten, Peak-Tempo und Phasendauern.
///
/// Erzeugung ausschließlich über [`WarpPlan::new`] (validiert + löst das
/// Kurzstrecken-Regime); Abtastung über [`WarpPlan::sample`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WarpPlan {
    /// Start-Distanz zum Ziel in Metern.
    pub distance_m: f64,
    /// Maximale Warp-Geschwindigkeit `warp_speed_au_s·AU_M` in m/s.
    pub v_max_mps: f64,
    /// Beschleunigungs-Rate `k_accel_per_s` in [1/s].
    pub k_accel_per_s: f64,
    /// Brems-Rate `k_decel_per_s` in [1/s].
    pub k_decel_per_s: f64,
    /// Dropout-Geschwindigkeit `v_dropout_mps` in m/s.
    pub v_dropout_mps: f64,
    /// Austrittsradius in Metern (Restdistanz bei [`WarpPhase::Done`]).
    pub exit_radius_m: f64,
    /// Peak-Tempo (Volllast oder Bisektions-Lösung) in m/s.
    pub v_peak_mps: f64,
    /// Start-Abbrems-Radius `v_peak_mps/k_decel_per_s` in Metern.
    pub r_decel_start_m: f64,
    /// Ob der Plan eine [`WarpPhase::Cruising`]-Phase enthält.
    pub has_cruise: bool,
    /// Cruise-Strecke in Metern (0.0 ohne Cruise).
    pub d_cruise_m: f64,
    /// Dauer der Beschleunigungsphase in Sekunden.
    pub t_accel_s: f64,
    /// Dauer der Cruise-Phase in Sekunden (0.0 ohne Cruise).
    pub t_cruise_s: f64,
    /// Gesamtdauer `t_accel_s + t_cruise_s + t_decel_s` in Sekunden.
    pub total_duration_s: f64,
}
impl WarpPlan {
    /// Berechnet den Warp-Plan für `profile` über die Distanz `distance_m`.
    ///
    /// Validiert das Profil (Drive-Felder endlich und `> 0.0`, Align-Winkel
    /// und Kosten `>= 0.0`, Align-Anteil in `0.0 ..= 1.0`) sowie
    /// `distance_m >= MIN_WARP_DISTANCE_M` (finite), entscheidet dann das
    /// Regime (Cruise vs. Kurzstrecke mit 64-Schritt-Bisektion über
    /// `v_peak_mps`) und leitet alle Phasendauern ab.
    pub fn new(profile: &WarpProfile, distance_m: f64) -> Result<Self, WarpPlanError> {
        if !profile.warp_speed_au_s.is_finite() || profile.warp_speed_au_s <= 0.0 {
            return Err(WarpPlanError::InvalidProfile(
                "warp_speed_au_s muss endlich und > 0 sein",
            ));
        }
        if !profile.max_subwarp_speed_mps.is_finite() || profile.max_subwarp_speed_mps <= 0.0 {
            return Err(WarpPlanError::InvalidProfile(
                "max_subwarp_speed_mps muss endlich und > 0 sein",
            ));
        }
        if !profile.min_exit_radius_m.is_finite() || profile.min_exit_radius_m <= 0.0 {
            return Err(WarpPlanError::InvalidProfile(
                "min_exit_radius_m muss endlich und > 0 sein",
            ));
        }
        if !profile.align_angle_deg.is_finite() || profile.align_angle_deg < 0.0 {
            return Err(WarpPlanError::InvalidProfile(
                "align_angle_deg muss endlich und >= 0 sein",
            ));
        }
        if !profile.align_speed_frac.is_finite()
            || profile.align_speed_frac <= 0.0
            || profile.align_speed_frac > 1.0
        {
            return Err(WarpPlanError::InvalidProfile(
                "align_speed_frac muss endlich und in (0, 1] sein",
            ));
        }
        if !profile.warp_entry_cost_gj.is_finite() || profile.warp_entry_cost_gj < 0.0 {
            return Err(WarpPlanError::InvalidProfile(
                "warp_entry_cost_gj muss endlich und >= 0 sein",
            ));
        }
        if !distance_m.is_finite() || distance_m < MIN_WARP_DISTANCE_M {
            return Err(WarpPlanError::DistanceBelowMin {
                distance_m,
                min_m: MIN_WARP_DISTANCE_M,
            });
        }

        let v_max_mps = profile.warp_speed_au_s * AU_M;
        let k_accel_per_s = profile.warp_speed_au_s;
        let k_decel_per_s = (profile.warp_speed_au_s / 3.0).min(2.0);
        let v_dropout_mps = (profile.max_subwarp_speed_mps * 0.5).min(MAX_WARP_DROPOUT_MPS);
        let exit_radius_m = (v_dropout_mps / k_decel_per_s).max(profile.min_exit_radius_m);

        let v_full_mps = v_max_mps * FULL_SPEED_FRACTION;
        let d_full_m =
            d_accel_of_v(v_full_mps, v_max_mps, k_accel_per_s) + v_full_mps / k_decel_per_s;

        let (has_cruise, v_peak_mps, d_cruise_m, t_cruise_s) = if distance_m >= d_full_m {
            let d_cruise_m = distance_m - d_full_m;
            let t_cruise_s = d_cruise_m / v_full_mps;
            (true, v_full_mps, d_cruise_m, t_cruise_s)
        } else {
            // Kurzstrecke: streng monotones f(v) = d_accel_of_v(v) + v/k_decel
            //   − distance_m per 64-Schritt-Bisektion auf (v_dropout, v_full]
            //   nullstellen (f(v_full) = d_full − distance_m > 0 garantiert).
            let mut lo = v_dropout_mps;
            let mut hi = v_full_mps;
            for _ in 0..64 {
                let mid = 0.5 * (lo + hi);
                let f_mid =
                    d_accel_of_v(mid, v_max_mps, k_accel_per_s) + mid / k_decel_per_s - distance_m;
                if f_mid < 0.0 {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            let v_peak_mps = 0.5 * (lo + hi);
            (false, v_peak_mps, 0.0, 0.0)
        };

        let r_decel_start_m = v_peak_mps / k_decel_per_s;
        let t_accel_s = -(1.0 - v_peak_mps / v_max_mps).ln() / k_accel_per_s;
        let t_decel_s = (r_decel_start_m / exit_radius_m).ln() / k_decel_per_s;
        let total_duration_s = t_accel_s + t_cruise_s + t_decel_s;

        Ok(Self {
            distance_m,
            v_max_mps,
            k_accel_per_s,
            k_decel_per_s,
            v_dropout_mps,
            exit_radius_m,
            v_peak_mps,
            r_decel_start_m,
            has_cruise,
            d_cruise_m,
            t_accel_s,
            t_cruise_s,
            total_duration_s,
        })
    }
    /// Momentaufnahme des Plans zur verstrichenen Zeit `elapsed_s`.
    ///
    /// `elapsed_s <= 0` liefert den Startzustand (Restdistanz =
    /// [`Self::distance_m`], [`WarpPhase::Accelerating`]); `elapsed_s >=
    /// total_duration_s` den Endzustand bei [`Self::exit_radius_m`] mit
    /// `v = k_decel_per_s·exit_radius_m` ([`WarpPhase::Done`]).
    pub fn sample(&self, elapsed_s: f64) -> WarpSample {
        if elapsed_s <= 0.0 {
            return WarpSample {
                rest_m: self.distance_m,
                v_mps: 0.0,
                phase: WarpPhase::Accelerating,
            };
        }
        if elapsed_s >= self.total_duration_s {
            return WarpSample {
                rest_m: self.exit_radius_m,
                v_mps: self.k_decel_per_s * self.exit_radius_m,
                phase: WarpPhase::Done,
            };
        }
        if elapsed_s < self.t_accel_s {
            return WarpSample {
                rest_m: self.distance_m - d_accel(elapsed_s, self.v_max_mps, self.k_accel_per_s),
                v_mps: self.v_max_mps * (1.0 - (-self.k_accel_per_s * elapsed_s).exp()),
                phase: WarpPhase::Accelerating,
            };
        }
        if self.has_cruise && elapsed_s < self.t_accel_s + self.t_cruise_s {
            let dt = elapsed_s - self.t_accel_s;
            return WarpSample {
                rest_m: self.r_decel_start_m + (self.d_cruise_m - self.v_peak_mps * dt),
                v_mps: self.v_peak_mps,
                phase: WarpPhase::Cruising,
            };
        }
        let dt = elapsed_s - (self.t_accel_s + self.t_cruise_s);
        let rest_m = self.r_decel_start_m * (-self.k_decel_per_s * dt).exp();
        WarpSample {
            rest_m,
            v_mps: self.k_decel_per_s * rest_m,
            phase: WarpPhase::Decelerating,
        }
    }
}

/// Zurückgelegte Strecke (Meter) während `t` Sekunden [`WarpPhase::Accelerating`].
fn d_accel(t: f64, v_max_mps: f64, k_accel_per_s: f64) -> f64 {
    v_max_mps * (t - (1.0 - (-k_accel_per_s * t).exp()) / k_accel_per_s)
}

/// Umgekehrte Beschleunigungs-Strecke (Meter): Strecke bis das Tempo `v`
/// (m/s) erreicht ist — `t = −ln(1 − v/v_max)/k_accel` in [`d_accel`] eingesetzt.
fn d_accel_of_v(v: f64, v_max_mps: f64, k_accel_per_s: f64) -> f64 {
    let t = -(1.0 - v / v_max_mps).ln() / k_accel_per_s;
    d_accel(t, v_max_mps, k_accel_per_s)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fregatten-Profil der Golden Values (Prompt 6.0b): 3.0 AU/s,
    /// 250 m/s Subwarp, 100 m Minimal-Austrittsradius.
    fn fregatte() -> WarpProfile {
        WarpProfile {
            warp_speed_au_s: 3.0,
            max_subwarp_speed_mps: 250.0,
            min_exit_radius_m: DEFAULT_MIN_EXIT_RADIUS_M,
            align_angle_deg: 5.0,
            align_speed_frac: 0.75,
            warp_entry_cost_gj: 10.0,
        }
    }

    #[test]
    fn warp_profile_serde_defaults_fuer_alt_profile() {
        // v0.1.6.26 (Prompt 6.8): Ein Altdatensatz ohne die drei neuen Felder
        // muss dank #[serde(default = "...")] weiterladbar bleiben.
        let alt = r#"{"warp_speed_au_s": 3.0, "max_subwarp_speed_mps": 250.0, "min_exit_radius_m": 100.0}"#;
        let profil: WarpProfile = serde_json::from_str(alt).expect("serde-Defaults gelten");
        assert_rel_eq(
            profil.align_angle_deg,
            5.0,
            1e-12,
            "align_angle_deg-Default",
        );
        assert_rel_eq(
            profil.align_speed_frac,
            0.75,
            1e-12,
            "align_speed_frac-Default",
        );
        assert_rel_eq(
            profil.warp_entry_cost_gj,
            10.0,
            1e-12,
            "warp_entry_cost_gj-Default",
        );
        let voll = serde_json::to_string(&fregatte()).expect("Serialisierung");
        let zurueck: WarpProfile = serde_json::from_str(&voll).expect("Roundtrip");
        assert_eq!(zurueck, fregatte());
    }

    /// Relative Gleichheitsprüfung für f64-Golden-Values.
    fn assert_rel_eq(ist: f64, soll: f64, rel_tol: f64, was: &str) {
        let differenz = (ist - soll).abs();
        let massstab = soll.abs().max(ist.abs()).max(f64::EPSILON);
        assert!(
            differenz <= rel_tol * massstab,
            "{was}: {ist} vs {soll} (Differenz {differenz})"
        );
    }

    /// Abgeleitete Bremsdauer eines Plans (aus den Planfeldern nachrechnen).
    fn t_decel_vom_plan(plan: &WarpPlan) -> f64 {
        (plan.r_decel_start_m / plan.exit_radius_m).ln() / plan.k_decel_per_s
    }
    #[test]
    fn kurzstrecke_hat_keine_cruise_phase() {
        // 150_000.0 m = exakt MIN_WARP_DISTANCE_M (Grenzfall, gültig).
        let plan = WarpPlan::new(&fregatte(), 150_000.0).expect("Mindestdistanz ist gültig");
        assert!(!plan.has_cruise);
        assert_eq!(plan.t_cruise_s, 0.0);
        assert_eq!(plan.d_cruise_m, 0.0);
        // Peak-Tempo strikt innerhalb (v_dropout, v_full] und löst die
        // Definitions-Gleichung d_accel_of_v(v) + v/k_decel = distance.
        let v_full = plan.v_max_mps * FULL_SPEED_FRACTION;
        assert!(plan.v_peak_mps > plan.v_dropout_mps);
        assert!(plan.v_peak_mps <= v_full);
        let residuum = d_accel_of_v(plan.v_peak_mps, plan.v_max_mps, plan.k_accel_per_s)
            + plan.v_peak_mps / plan.k_decel_per_s
            - plan.distance_m;
        assert!(
            residuum.abs() < 1e-3,
            "Fixpunkt-Residuum zu groß: {residuum}"
        );
        // Exakt auf t_accel_s greift der Bremszweig (dt = 0):
        // rest == r_decel_start und v == v_peak (Decel-Invariante).
        let stichprobe = plan.sample(plan.t_accel_s);
        assert_eq!(stichprobe.phase, WarpPhase::Decelerating);
        assert_rel_eq(
            stichprobe.rest_m,
            plan.r_decel_start_m,
            1e-12,
            "rest am Bremsstart",
        );
        assert_rel_eq(stichprobe.v_mps, plan.v_peak_mps, 1e-12, "v am Bremsstart");
    }

    #[test]
    fn langstrecke_hat_alle_phasen() {
        let plan = WarpPlan::new(&fregatte(), 10.0 * AU_M).expect("10 AU ist Langstrecke");
        assert!(plan.has_cruise);
        assert!(plan.t_cruise_s > 0.0);
        let t_brems_start = plan.t_accel_s + plan.t_cruise_s;
        let t_decel = t_decel_vom_plan(&plan);
        assert_eq!(plan.sample(-1.0).phase, WarpPhase::Accelerating);
        assert_eq!(
            plan.sample(plan.t_accel_s * 0.5).phase,
            WarpPhase::Accelerating
        );
        assert_eq!(
            plan.sample(plan.t_accel_s + plan.t_cruise_s * 0.5).phase,
            WarpPhase::Cruising
        );
        assert_eq!(
            plan.sample(t_brems_start + t_decel * 0.5).phase,
            WarpPhase::Decelerating
        );
        assert_eq!(plan.sample(plan.total_duration_s).phase, WarpPhase::Done);
    }

    #[test]
    fn phasendauern_ergeben_gesamtdauer() {
        for distanz in [150_000.0, 1.0 * AU_M, 10.0 * AU_M] {
            let plan = WarpPlan::new(&fregatte(), distanz).expect("Distanz muss gelten");
            let summe = plan.t_accel_s + plan.t_cruise_s + t_decel_vom_plan(&plan);
            assert!(
                (summe - plan.total_duration_s).abs() < 1e-9,
                "Phasensumme {summe} != Gesamtdauer {} für {distanz} m",
                plan.total_duration_s
            );
        }
    }
    #[test]
    fn restdistanz_monoton_fallend_bis_exit_radius() {
        let plan = WarpPlan::new(&fregatte(), 10.0 * AU_M).expect("10 AU");
        let samples: Vec<WarpSample> = (0..100)
            .map(|i| plan.sample(plan.total_duration_s * f64::from(i) / 99.0))
            .collect();
        for fenster in samples.windows(2) {
            let her = fenster[0].rest_m;
            let hier = fenster[1].rest_m;
            assert!(
                hier <= her + 1e-9 * her.max(1.0),
                "Restdistanz wächst: {her} -> {hier}"
            );
        }
        // Start ist der Ausgangszustand, Ende liegt auf exit_radius_m.
        assert!((samples[0].rest_m - plan.distance_m).abs() < 1e-9);
        let letzte = samples.last().expect("100 Samples");
        assert_eq!(letzte.phase, WarpPhase::Done);
        assert!((letzte.rest_m - plan.exit_radius_m).abs() < 1e-9);
    }

    #[test]
    fn decel_invariante_gilt_im_bremsbereich() {
        let plan = WarpPlan::new(&fregatte(), 10.0 * AU_M).expect("10 AU");
        let t_brems_start = plan.t_accel_s + plan.t_cruise_s;
        let t_decel = plan.total_duration_s - t_brems_start;
        for i in 0..5 {
            let dt = t_decel * (f64::from(i) + 0.5) / 5.0;
            let stichprobe = plan.sample(t_brems_start + dt);
            assert_eq!(stichprobe.phase, WarpPhase::Decelerating);
            // Invariante v(r) = k_decel·r.
            let differenz = (stichprobe.v_mps - plan.k_decel_per_s * stichprobe.rest_m).abs();
            assert!(
                differenz < 1e-9 * stichprobe.v_mps,
                "Decel-Invariante verletzt: {stichprobe:?}"
            );
            // Analytischer Gegencheck: r(t_d) = r_decel_start·e^(−k_decel·t_d).
            let erwartet = plan.r_decel_start_m * (-plan.k_decel_per_s * dt).exp();
            assert_rel_eq(stichprobe.rest_m, erwartet, 1e-12, "rest im Bremsbereich");
        }
    }

    #[test]
    fn stetigkeit_an_phasengrenzen() {
        let plan = WarpPlan::new(&fregatte(), 10.0 * AU_M).expect("10 AU");
        // epsilon so klein, dass der erste Ordnungseffekt (k·epsilon) unter
        // der Toleranz bleibt, aber deutlich über der f64-Ulp liegt.
        let epsilon = plan.total_duration_s * 1e-12;
        // Grenze Accelerating -> Cruising bei t_accel_s.
        let links = plan.sample(plan.t_accel_s - epsilon);
        let rechts = plan.sample(plan.t_accel_s);
        assert_eq!(links.phase, WarpPhase::Accelerating);
        assert_eq!(rechts.phase, WarpPhase::Cruising);
        assert_rel_eq(links.v_mps, rechts.v_mps, 1e-9, "v bei t_accel_s");
        assert_rel_eq(links.rest_m, rechts.rest_m, 1e-9, "rest bei t_accel_s");
        // Grenze Cruising -> Decelerating bei t_accel_s + t_cruise_s.
        let t_brems = plan.t_accel_s + plan.t_cruise_s;
        let links = plan.sample(t_brems - epsilon);
        let rechts = plan.sample(t_brems);
        assert_eq!(links.phase, WarpPhase::Cruising);
        assert_eq!(rechts.phase, WarpPhase::Decelerating);
        assert_rel_eq(
            links.v_mps,
            rechts.v_mps,
            1e-9,
            "v bei t_accel_s + t_cruise_s",
        );
        assert_rel_eq(
            links.rest_m,
            rechts.rest_m,
            1e-9,
            "rest bei t_accel_s + t_cruise_s",
        );
    }
    #[test]
    fn selbst_abgeleitete_golden_values_fregatte() {
        // Herleitung (Profil: 3.0 AU/s, 250 m/s Subwarp, min_exit_radius_m = 100):
        //   v_max       = 3.0·AU_M          = 448_793_612_100.0 m/s
        //   k_accel     = 3.0 [1/s]; k_decel = min(3.0/3, 2.0) = 1.0 [1/s]
        //   v_dropout   = min(250·0.5, 100) = 100.0 m/s
        //   exit_radius = max(100/1, 100)   = 100.0 m
        //   v_full      = 0.999·v_max       = 448_344_818_487.9 m/s
        //   d_full      = d_accel_of_v(v_full) + v_full/k_decel
        //               = 1_332_282_026_711.0122 m = 8.905755278982138 AU
        // => 10 AU >= d_full: Cruise-Regime (alle Werte geschlossen);
        //    1 AU und 150 km: Kurzstrecke — v_peak ist transzendent
        //    (64-Schritt-Bisektion), Referenzwerte aus einer unabhängigen
        //    Sonnensonde mit identischem Modell und Rechenfolge.
        let profil = fregatte();

        // --- 150_000.0 m (Kurzstrecke, exakt MIN_WARP_DISTANCE_M) ---
        let plan = WarpPlan::new(&profil, 150_000.0).expect("Mindestdistanz");
        assert!(!plan.has_cruise);
        assert_rel_eq(
            plan.v_peak_mps,
            149_999.99164426496,
            1e-9,
            "v_peak (150 km)",
        );
        assert_rel_eq(
            plan.t_accel_s,
            1.1140979779810653e-7,
            1e-9,
            "t_accel (150 km)",
        );
        assert_rel_eq(
            plan.total_duration_s,
            7.313220442795197,
            1e-9,
            "total (150 km)",
        );

        // --- 1.0·AU (Kurzstrecke, da 1 AU < d_full ≈ 8.906 AU) ---
        let plan = WarpPlan::new(&profil, 1.0 * AU_M).expect("1 AU");
        assert!(!plan.has_cruise);
        assert_rel_eq(
            plan.v_peak_mps,
            140_287_827_890.008_8,
            1e-9,
            "v_peak (1 AU)",
        );
        assert_rel_eq(plan.t_accel_s, 0.12494084272787444, 1e-9, "t_accel (1 AU)");
        assert_rel_eq(
            plan.total_duration_s,
            21.186732719297574,
            1e-9,
            "total (1 AU)",
        );

        // --- 10.0·AU (Cruise-Regime): alle Werte in geschlossener Form ---
        let plan = WarpPlan::new(&profil, 10.0 * AU_M).expect("10 AU");
        assert!(plan.has_cruise);
        let v_max = 3.0 * AU_M;
        let v_full = v_max * FULL_SPEED_FRACTION;
        let t_accel = -(1.0 - FULL_SPEED_FRACTION).ln() / 3.0;
        // d_accel_of_v(v_full) = v_max·t_accel − v_full/k_accel (Identität
        // (1 − e^(−k·t))/k = v/(k·v_max)); hier k_accel = 3, k_decel = 1.
        let d_full = (v_max * t_accel - v_full / 3.0) + v_full / 1.0;
        let d_cruise = 10.0 * AU_M - d_full;
        let t_cruise = d_cruise / v_full;
        let t_decel = (v_full / 100.0).ln() / 1.0;
        assert_rel_eq(plan.v_peak_mps, v_full, 1e-9, "v_peak (10 AU)");
        assert_rel_eq(plan.t_accel_s, t_accel, 1e-9, "t_accel (10 AU)");
        assert_rel_eq(plan.r_decel_start_m, v_full, 1e-9, "r_decel_start (10 AU)");
        assert_rel_eq(plan.d_cruise_m, d_cruise, 1e-9, "d_cruise (10 AU)");
        assert_rel_eq(plan.t_cruise_s, t_cruise, 1e-9, "t_cruise (10 AU)");
        assert_rel_eq(
            plan.total_duration_s,
            t_accel + t_cruise + t_decel,
            1e-9,
            "total (10 AU, geschlossen)",
        );
        // Hardcodierte Sonden-Referenz (Dokumentation der Ableitung).
        assert_rel_eq(
            plan.total_duration_s,
            24.891356718130186,
            1e-9,
            "total (10 AU, Sonde)",
        );
        // Endzustand: v = k_decel·exit_radius = 100 m/s (= v_dropout).
        let ende = plan.sample(plan.total_duration_s);
        assert_eq!(ende.phase, WarpPhase::Done);
        assert_rel_eq(ende.v_mps, 100.0, 1e-12, "Endgeschwindigkeit");
    }
    #[test]
    fn sample_nach_ende_ist_done_und_unter_minimum_abgelehnt() {
        let profil = fregatte();
        let plan = WarpPlan::new(&profil, 10.0 * AU_M).expect("10 AU");
        for nachlauf in [0.0, 1.0, 1e6] {
            let stichprobe = plan.sample(plan.total_duration_s + nachlauf);
            assert_eq!(stichprobe.phase, WarpPhase::Done);
            assert_rel_eq(
                stichprobe.rest_m,
                plan.exit_radius_m,
                1e-12,
                "rest nach Ende",
            );
            assert_rel_eq(
                stichprobe.v_mps,
                plan.k_decel_per_s * plan.exit_radius_m,
                1e-12,
                "v nach Ende",
            );
        }
        // Unter MIN_WARP_DISTANCE_M (inkl. NaN): DistanceBelowMin.
        for distanz in [MIN_WARP_DISTANCE_M - 1.0, 0.0, f64::NAN] {
            assert!(matches!(
                WarpPlan::new(&profil, distanz),
                Err(WarpPlanError::DistanceBelowMin { .. })
            ));
        }
        // Ungültige Profile (jeweils ein defektes Feld): InvalidProfile.
        let mut kaputt = profil;
        kaputt.warp_speed_au_s = 0.0;
        assert!(matches!(
            WarpPlan::new(&kaputt, 10.0 * AU_M),
            Err(WarpPlanError::InvalidProfile(_))
        ));
        kaputt = profil;
        kaputt.max_subwarp_speed_mps = f64::NAN;
        assert!(matches!(
            WarpPlan::new(&kaputt, 10.0 * AU_M),
            Err(WarpPlanError::InvalidProfile(_))
        ));
        kaputt = profil;
        kaputt.min_exit_radius_m = -1.0;
        assert!(matches!(
            WarpPlan::new(&kaputt, 10.0 * AU_M),
            Err(WarpPlanError::InvalidProfile(_))
        ));
    }
}
