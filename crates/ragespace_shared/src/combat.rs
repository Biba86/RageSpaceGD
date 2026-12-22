//! Kampfschaden: Strukturelle Trefferpunkte und Schadens-Kaskade
//! Schild -> Panzerung -> Rumpf (Prompt 4.2, v0.4.1).
//!
//! Reine, deterministische Logik ohne Sockets oder Timer — gleiches
//! Muster wie [`crate::physics`] und [`crate::fitting`]: die
//! serverseitige `CombatWorld` (in `ragespace_server`) nutzt
//! [`apply_damage`] als einzige Autorität für alle Treffer.
//!
//! ## Kaskade (feste Reihenfolge)
//!
//! Schaden trifft zuerst den **Schild**; was der Schild nicht
//! aufnimmt, fließt in die **Panzerung**, Restüberlauf in den
//! **Rumpf**. Erreicht der Rumpf 0, ist das Schiff **zerstört**
//! (der Server spawnet dann einen Loot-Container/ drops ein Wrack).
//!
//! Alle drei Schichten werden nach jedem Treffer auf `>= 0` geklemmt:
//! Überkill „rieselt" durch alle Schichten bis zum Rumpf, aber nie
//! darunter. `amount <= 0` ist ein No-op (Schutz gegen manipulierte
//! Client-Werte).

/// Aktuelle Trefferpunkte eines Schiffes: die drei Schichten der
/// Schadens-Kaskade (Prompt 4.2, v0.4.1).
///
/// Wird serverseitig aus den Maximalwerten der [`ShipTemplate`]-Vorlage
/// erzeugt ([`ShipCombatState::from_template`]) und ausschließlich
/// durch [`apply_damage`] verändert — die einzige Damage-Autorität.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ShipCombatState {
    /// Aktuelle Schild-Trefferpunkte (1. Schicht; nimmt zuerst Treffer auf).
    pub shield_hp: f32,
    /// Aktuelle Panzerungs-Trefferpunkte (2. Schicht).
    pub armor_hp: f32,
    /// Aktuelle Rumpf-Trefferpunkte (3. Schicht); bei `<= 0.0` ist das
    /// Schiff zerstört ([`ShipCombatState::is_destroyed`]).
    pub hull_hp: f32,
}

impl ShipCombatState {
    /// Erzeugt einen vollgefüllten Zustand aus den Maximalwerten der drei
    /// Schichten (negative Werte werden defensiv auf 0 geklemmt).
    pub fn new(max_shield_hp: f32, max_armor_hp: f32, max_hull_hp: f32) -> Self {
        Self {
            shield_hp: max_shield_hp.max(0.0),
            armor_hp: max_armor_hp.max(0.0),
            hull_hp: max_hull_hp.max(0.0),
        }
    }

    /// Erzeugt einen vollgefüllten Zustand aus den Maximalwerten einer
    /// [`ShipTemplate`] (Prompt 4.2: `max_shield_hp`/`max_armor_hp`/
    /// `max_hull_hp`).
    pub fn from_template(template: &crate::templates::ShipTemplate) -> Self {
        Self::new(
            template.max_shield_hp,
            template.max_armor_hp,
            template.max_hull_hp,
        )
    }

    /// `true`, wenn der Rumpf keine Trefferpunkte mehr hat — das Schiff
    /// ist zerstört (Prompt 4.2).
    pub fn is_destroyed(&self) -> bool {
        self.hull_hp <= 0.0
    }
}

/// Ergebnis eines einzelnen Treffers (Prompt 4.2): wie viel Schaden die
/// drei Schichten absorbieren und ob das Schiff zerstört wurde.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DamageOutcome {
    /// Vom Schild aufgenommener Schaden.
    pub shield_damage: f32,
    /// In die Panzerung geflossener Schaden (nach dem Schild).
    pub armor_damage: f32,
    /// In den Rumpf geflossener Schaden (nach Schild und Panzerung).
    pub hull_damage: f32,
    /// `true`, wenn der Rumpf nach dem Treffer bei `<= 0.0` steht — das
    /// Schiff ist zerstört.
    ///
    /// **Hinweis:** Der Wert beschreibt den Zustand NACH dem Treffer.
    /// Aufrufer (serverseitige `CombatWorld`) dürfen Schaden nur an
    /// lebenden Schiffen (`hull_hp > 0` VOR dem Treffer) anwenden, damit
    /// `true` genau einmal den Zerstörungs-Übergang markiert.
    pub destroyed: bool,
}

/// Wendet `amount` Schaden nach der Kaskade **Schild -> Panzerung ->
/// Rumpf** auf `state` an (Prompt 4.2) — rein, deterministisch, keine
/// Seiteneffekte; die serverseitige Damage-Autorität.
///
/// Regeln (dokumentierte Reihenfolge):
/// 1. `amount <= 0.0` (einschließlich `NaN`) ist ein No-op: der Zustand
///    bleibt unverändert (Schutz gegen manipulierte Client-Werte).
/// 2. Der Schild absorbiert zuerst; Restschaden fließt in die Panzerung,
///    Restüberlauf in den Rumpf (feste Reihenfolge, Überkill „rieselt"
///    durch alle Schichten).
/// 3. Keine Schicht wird je negativ: alle Werte werden auf `>= 0`
///    geklemmt; Überkill endet bei `hull_hp == 0.0` und
///    [`DamageOutcome::destroyed`] = `true`.
pub fn apply_damage(state: &mut ShipCombatState, amount: f32) -> DamageOutcome {
    let mut outcome = DamageOutcome::default();
    if amount > 0.0 {
        let mut remaining = amount;

        // 1) Schild absorbiert zuerst (Abwesen defensiv geklemmt).
        let shield_hp = state.shield_hp.max(0.0);
        let shield_damage = remaining.min(shield_hp);
        state.shield_hp = shield_hp - shield_damage;
        remaining -= shield_damage;
        outcome.shield_damage = shield_damage;

        // 2) Restschaden fließt in die Panzerung.
        let armor_hp = state.armor_hp.max(0.0);
        let armor_damage = remaining.min(armor_hp);
        state.armor_hp = armor_hp - armor_damage;
        remaining -= armor_damage;
        outcome.armor_damage = armor_damage;

        // 3) Restüberlauf in den Rumpf.
        let hull_hp = state.hull_hp.max(0.0);
        let hull_damage = remaining.min(hull_hp);
        state.hull_hp = hull_hp - hull_damage;
        outcome.hull_damage = hull_damage;
    }
    outcome.destroyed = state.is_destroyed();
    outcome
}
#[cfg(test)]
mod tests {
    use super::*;

    /// Hilfs-State: Schild 10, Panzerung 20, Rumpf 30 (typische
    /// Kaskaden-Werte für die Tests).
    fn state_10_20_30() -> ShipCombatState {
        ShipCombatState::new(10.0, 20.0, 30.0)
    }

    #[test]
    fn schaden_trifft_zuerst_nur_den_schild() {
        let mut state = state_10_20_30();
        let outcome = apply_damage(&mut state, 4.0);
        assert_eq!(outcome.shield_damage, 4.0);
        assert_eq!(outcome.armor_damage, 0.0);
        assert_eq!(outcome.hull_damage, 0.0);
        assert!(!outcome.destroyed);
        assert_eq!(state, ShipCombatState::new(6.0, 20.0, 30.0));
    }

    #[test]
    fn ueberkill_rieselt_durch_alle_drei_schichten() {
        let mut state = state_10_20_30();
        // 45 Schaden: Schild 10 + Panzerung 20 + Rumpf 15 von 30.
        let outcome = apply_damage(&mut state, 45.0);
        assert_eq!(outcome.shield_damage, 10.0);
        assert_eq!(outcome.armor_damage, 20.0);
        assert_eq!(outcome.hull_damage, 15.0);
        assert!(!outcome.destroyed);
        assert_eq!(state, ShipCombatState::new(0.0, 0.0, 15.0));
    }

    #[test]
    fn rumpf_bei_null_ist_schiff_zerstuert() {
        let mut state = state_10_20_30();
        // 100 Schaden (Überkill): alles bis auf den Null-Rumpf.
        let outcome = apply_damage(&mut state, 100.0);
        assert_eq!(outcome.shield_damage, 10.0);
        assert_eq!(outcome.armor_damage, 20.0);
        assert_eq!(outcome.hull_damage, 30.0);
        assert!(outcome.destroyed);
        assert!(state.is_destroyed());
        // Keine Schicht wird negativ (Clamping auf >= 0).
        assert_eq!(state, ShipCombatState::new(0.0, 0.0, 0.0));
    }

    #[test]
    fn genau_genug_schaden_zerstoert_genau_dann() {
        let mut state = state_10_20_30();
        // exakt 60 = volle Kaskade, Rumpf landet auf genau 0.0.
        let outcome = apply_damage(&mut state, 60.0);
        assert!(outcome.destroyed);
        assert_eq!(state.hull_hp, 0.0);
    }

    #[test]
    fn amount_bis_null_ist_ein_noop() {
        let mut state = state_10_20_30();
        for amount in [0.0, -5.0, f32::NAN, -0.0] {
            let outcome = apply_damage(&mut state, amount);
            assert_eq!(
                outcome,
                DamageOutcome::default(),
                "amount {amount} darf den Zustand nicht mutieren"
            );
            assert_eq!(
                state,
                state_10_20_30(),
                "amount {amount} hat den Zustand verändert"
            );
        }
    }

    #[test]
    fn from_template_uebernimmt_maximalwerte_als_volle_hp() {
        use crate::templates::{ShipSlots, ShipTemplate};
        let template = ShipTemplate {
            id: "test_kämpfer".to_string(),
            name: "Test Kämpfer".to_string(),
            mass_kg: 1000.0,
            max_thrust_n: 100.0,
            angular_accel_rad_s2: 1.0,
            max_speed_m_s: 100.0,
            inertia_damping: 0.9,
            powergrid_mw: 10.0,
            cpu_tf: 1.0,
            capacitor_gj: 10.0,
            max_shield_hp: 100.0,
            max_armor_hp: 200.0,
            max_hull_hp: 300.0,
            // v0.5.2 (Prompt 5.3): Kampftest ohne Frachtraum.
            cargo_capacity_kg: 0.0,
            slots: ShipSlots {
                high: 1,
                mid: 1,
                low: 1,
            },
        };
        let state = ShipCombatState::from_template(&template);
        assert_eq!(state, ShipCombatState::new(100.0, 200.0, 300.0));
        assert!(!state.is_destroyed());
    }

    #[test]
    fn is_destroyed_nur_bei_rumpf_null_oder_negativ() {
        let mut state = state_10_20_30();
        assert!(!state.is_destroyed());
        apply_damage(&mut state, 59.999);
        assert!(!state.is_destroyed());
        assert!((state.hull_hp - 0.001).abs() < 1e-4);
        apply_damage(&mut state, 1.0);
        assert!(state.is_destroyed());
    }
}
