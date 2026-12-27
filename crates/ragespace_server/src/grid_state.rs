//! Laufzeit-Grid-Zuordnung pro Client (Stufe 6, Prompt 6.4a, v0.1.6.6).
//!
//! Überträgt die reine Zuordnungs-Mathematik aus
//! [`ragespace_shared::grid`] (`resolve_grid`) in den Server-Tick:
//! [`crate::net`] pflegt pro Tick die Grid-Zuordnung jedes Physik-
//! Schiffs ([`GridState::update_tick`]) und filtert den
//! `WorldSnapshot`-Broadcast damit grid-basiert statt zoniert
//! ([`is_visible_to`]).
//!
//! ## Anker
//! Die Anker eines Systems sind die [`SpaceObject`]-Objekte des
//! [`GameCatalog`] mit `grid_radius_m > 0` (Gürtel, Stationen,
//! Sprungtore, Planeten, Monde — Sterne haben `grid_radius_m == 0.0`
//! und sind ausgeschlossen). [`system_anchors`] borrt sie direkt aus
//! dem Katalog (kein Klonen); unbekannte Systeme ergeben eine leere
//! Liste (DeepSpace-Fallback).
//!
//! ## Hysterese & Zwei-Ebenen-Regel
//! [`GridState::update_tick`] rechnet mit `f64`-Metern (Welt-
//! koordinaten); die `f32`-Position aus [`ShipPhysicsState`] wird per
//! [`DVec3::from`] explizit konvertiert (Floating-Origin-Transformation
//! beim Aufrufer). Die Hysterese gegen Grenz-Flapping trägt
//! [`ragespace_shared::grid::GRID_HYSTERESIS_M`] und wird über das
//! Vor-Tick-Grid (`self.grids`) behaftet — nach einem Warp evaluiert
//! die Hysterese die Anker des neuen Systems aus der neuen Position
//! neu (unbekanntes `current_grid` => frische Auflösung).

use std::collections::HashMap;

use glam::DVec3;

use ragespace_shared::space::DEEP_SPACE_GRID_RADIUS_M;
use ragespace_shared::{
    resolve_grid, space::SpaceObject, EntityId, GameCatalog, ShipPhysicsState, DEEP_SPACE_GRID_ID,
};

use crate::combat::{CombatWorld, DEFAULT_SYSTEM_ID};

/// Liefert die Grid-Anker eines Sternsystems: alle [`SpaceObject`]-
/// Objekte mit `system_id == system_id` und `grid_radius_m > 0`
/// (Sterne ausgeschlossen). Die Referenzen borren direkt aus dem
/// [`GameCatalog`] (kein Klonen); ein unbekanntes System ergibt eine
/// leere Liste (jede Position fällt damit in `deepspace`).
#[must_use]
pub fn system_anchors<'a>(catalog: &'a GameCatalog, system_id: &str) -> Vec<&'a SpaceObject> {
    catalog
        .systems
        .get(system_id)
        .map(|system| {
            system
                .space_objects
                .iter()
                .filter(|object| object.grid_radius_m > 0.0)
                .collect()
        })
        .unwrap_or_default()
}

/// Löst das Grid einer Spawn-/Zerstörungsposition frisch auf (ohne
/// Hysterese-Kontext): Anker sind die Objekte des Systems `system_id`
/// mit `grid_radius_m > 0`; kein Anker in Reichweite ⇒
/// [`DEEP_SPACE_GRID_ID`]. Grundlage der `grid_id`-Zuordnung von
/// Asteroiden und Wracks ([`crate::combat`]).
#[must_use]
pub fn resolve_spawn_grid(pos_m: DVec3, system_id: &str, catalog: &GameCatalog) -> String {
    resolve_grid(pos_m, &system_anchors(catalog, system_id), None).grid_id
}

/// Sichtbarkeitsprüfung (AOI-Basis, Prompt 6.4a): Eine Entität ist für
/// den Beobachter sichtbar, wenn
///
/// 1. beide im **DeepSpace-Grid** [`DEEP_SPACE_GRID_ID`] sind und sich
///    höchstens [`DEEP_SPACE_GRID_RADIUS_M`] weit entfernt befinden
///    (Grenze inklusiv) — DeepSpace hat keinen Anker-Radius und wird
///    daher über diese Distanz begrenzt; oder
/// 2. beide im **selben Anker-Grid** sind (beliebige Distanz — die
///    räumliche Begrenzung trägt die Anker-Radius-Zuordnung).
///
/// Verschiedene Anker-Grids sind nie gegenseitig sichtbar; DeepSpace
/// gegen Anker-Grid ebensowenig (der DeepSpace-Radius gilt nur
/// deepspace-intern).
#[must_use]
pub fn is_visible_to(
    observer_grid: &str,
    observer_pos_m: DVec3,
    entity_grid: &str,
    entity_pos_m: DVec3,
) -> bool {
    // DeepSpace zuerst: ohne diese Sonderregel lieferte der
    // Gleichheits-Check unten beliebig weite DeepSpace-Paare durch.
    if observer_grid == DEEP_SPACE_GRID_ID && entity_grid == DEEP_SPACE_GRID_ID {
        return (observer_pos_m - entity_pos_m).length() <= DEEP_SPACE_GRID_RADIUS_M;
    }
    // Gleiches (Anker-)Grid: beliebige Distanz; verschiedene Grids
    // (auch DeepSpace gegen Anker-Grid): nie sichtbar.
    observer_grid == entity_grid
}

/// Die Laufzeit-Grid-Zuordnung aller aktiven Clients
/// (serverseitig, ein Eintrag pro Physik-Schiff).
///
/// Gepflegt von [`crate::net`]: [`Self::update_tick`] löst pro Tick
/// das Grid jedes Schiffs in `ship_states` neu auf (Hysterese über
/// das Vor-Tick-Grid, Anker aus [`GameCatalog`]); [`Self::remove`]
/// verwirft getrennte Clients; unbekannte Clients fallen im Broadcast
/// auf [`DEEP_SPACE_GRID_ID`] zurück (z. B. Zuschauer ohne Schiff).
#[derive(Debug, Default)]
pub struct GridState {
    /// Client-ID → Grid-ID (Anker-Objekt-ID oder `deepspace`).
    grids: HashMap<EntityId, String>,
}

impl GridState {
    /// Leerer Zustand — alle Clients lösen im ersten Tick ihr Grid auf.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Aktuelles Grid von `client_id`; `None` = noch nicht zugeordnet
    /// (z. B. Zuschauer ohne Schiff — der Broadcast nutzt dann
    /// [`DEEP_SPACE_GRID_ID`] als Fallback).
    #[must_use]
    pub fn grid_of(&self, client_id: EntityId) -> Option<&str> {
        self.grids.get(&client_id).map(String::as_str)
    }

    /// Entfernt die Zuordnung von `client_id` (Disconnect). Unbekannte
    /// IDs sind ein No-op; die Tick-Retention in [`Self::update_tick`]
    /// fängt zerstoene/vergessene Eintraege ohnehin auf.
    pub fn remove(&mut self, client_id: EntityId) {
        self.grids.remove(&client_id);
    }

    /// Tick-Pflege (vor dem `WorldSnapshot`-Broadcast in `crate::net`):
    /// löst das Grid jedes Schiffs aus `ship_states` neu auf —
    /// Hysterese über das Vor-Tick-Grid ([`resolve_grid`]), Anker aus
    /// `catalog` (System der Zone des Schiffs, Fallback
    /// [`DEFAULT_SYSTEM_ID`]). Neue Clients (noch kein Eintrag) erhalten
    /// hier ihre Erst-Zuordnung; Schiffe, die nicht (mehr) in
    /// `ship_states` stehen (zerstoert/getrennt), werden verworfen
    /// (Retain). Die Position wird `f32` -> `f64` explizit konvertiert
    /// (Zwei-Ebenen-Regel).
    pub fn update_tick(
        &mut self,
        ship_states: &HashMap<EntityId, ShipPhysicsState>,
        combat: &CombatWorld,
        catalog: &GameCatalog,
    ) {
        // Anker-Cache pro System: Schiffe im selben System teilen sich
        // die (aus dem Katalog geborrte) Anker-Liste — keine Wieder-
        // hol-Allokation pro Schiff.
        let mut anchor_cache: HashMap<&str, Vec<&SpaceObject>> = HashMap::new();
        // 1) Jedes Schiff in `ship_states` zuordnen: bestehende Einträge
        //    auffrischen (Hysterese über das Vor-Tick-Grid), neue Clients
        //    (Erst-Verbindung) einsetzen.
        for (client_id, state) in ship_states {
            let system_id = combat
                .ship_zone(*client_id)
                .map_or(DEFAULT_SYSTEM_ID, |zone| zone.system_id.as_str());
            let anchors = anchor_cache
                .entry(system_id)
                .or_insert_with(|| system_anchors(catalog, system_id));
            // f32 -> f64: explizite Floating-Origin-Konversion.
            let current_grid = self.grids.get(client_id).map(String::as_str);
            let assignment = resolve_grid(DVec3::from(state.position), anchors, current_grid);
            self.grids.insert(*client_id, assignment.grid_id);
        }
        // 2) Retention: zerstoere oder getrennte Clients (nicht mehr in
        //    `ship_states`) verlieren ihre Zuordnung.
        self.grids
            .retain(|client_id, _| ship_states.contains_key(client_id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    const TEST_ENTITY_A: EntityId = 101;
    const TEST_ENTITY_B: EntityId = 102;

    /// Echtes Startschiff aus `assets_data/` (CWD-unabhaengig ueber
    /// `CARGO_MANIFEST_DIR`) — gleiches Muster wie in `crate::combat`.
    fn test_ship_template() -> ragespace_shared::ShipTemplate {
        ragespace_shared::ShipTemplate::load_from_file(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets_data/ships/frigate_01.ron"
        ))
        .expect("assets_data/ships/frigate_01.ron muss parsebar sein")
    }

    /// Echter Katalog aus `assets_data/` — gleiches Muster wie in
    /// `crate::combat` (sol_alpha traegt 18 SpaceObjects: 17 Anker
    /// + 1 Stern ohne Grid).
    fn test_catalog() -> GameCatalog {
        GameCatalog::load_from_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets_data"))
            .expect("assets_data/ muss parsebar sein")
    }

    /// Physik-Zustand mit fester Welt-Position (Reste = Ruhezustand).
    fn physics_at(position: Vec3) -> ShipPhysicsState {
        let mut state = ShipPhysicsState::new();
        state.position = position;
        state
    }

    #[test]
    fn is_visible_to_gleiches_grid_ist_immer_sichtbar() {
        // Gleiches Grid: keine Distanzgrenze (auch weit auseinander).
        assert!(is_visible_to(
            "sol_alpha_belt_2",
            DVec3::ZERO,
            "sol_alpha_belt_2",
            DVec3::new(1.0e12, 0.0, 0.0)
        ));
        // Verschiedene Anker-Grids: nie sichtbar (auch bei Distanz 0).
        assert!(!is_visible_to(
            "sol_alpha_belt_1",
            DVec3::ZERO,
            "sol_alpha_belt_2",
            DVec3::ZERO
        ));
    }

    #[test]
    fn is_visible_to_deep_space_nur_innerhalb_des_radius() {
        // Beide DeepSpace, nah beieinander: sichtbar.
        assert!(is_visible_to(
            DEEP_SPACE_GRID_ID,
            DVec3::ZERO,
            DEEP_SPACE_GRID_ID,
            DVec3::X * (DEEP_SPACE_GRID_RADIUS_M * 0.5)
        ));
        // Exakt auf dem Radius (Grenze inklusiv): sichtbar.
        assert!(is_visible_to(
            DEEP_SPACE_GRID_ID,
            DVec3::ZERO,
            DEEP_SPACE_GRID_ID,
            DVec3::X * DEEP_SPACE_GRID_RADIUS_M
        ));
        // Ein Meter darueber: nicht mehr sichtbar.
        assert!(!is_visible_to(
            DEEP_SPACE_GRID_ID,
            DVec3::ZERO,
            DEEP_SPACE_GRID_ID,
            DVec3::X * (DEEP_SPACE_GRID_RADIUS_M + 1.0)
        ));
        // DeepSpace gegen Anker-Grid: nie sichtbar (der Radius gilt nur
        // deepspace-intern), auch nicht bei Distanz 0.
        assert!(!is_visible_to(
            DEEP_SPACE_GRID_ID,
            DVec3::ZERO,
            "sol_alpha_belt_2",
            DVec3::ZERO
        ));
        assert!(!is_visible_to(
            "sol_alpha_belt_2",
            DVec3::ZERO,
            DEEP_SPACE_GRID_ID,
            DVec3::ZERO
        ));
    }

    #[test]
    fn system_anchors_filtert_system_und_schliesst_sterne_aus() {
        let catalog = test_catalog();
        // sol_alpha: 18 SpaceObjects, davon 17 Anker (der Stern hat
        // grid_radius_m == 0.0).
        let anchors = system_anchors(&catalog, "sol_alpha");
        assert_eq!(anchors.len(), 17);
        assert!(anchors
            .iter()
            .all(|object| object.system_id == "sol_alpha" && object.grid_radius_m > 0.0));
        assert!(anchors.iter().any(|object| object.id == "sol_alpha_belt_2"));
        assert!(anchors.iter().all(|object| object.id != "sol_alpha_star"));
        // Unbekanntes System: leere Liste (kein Panic).
        assert!(system_anchors(&catalog, "gibt_es_nicht").is_empty());
    }

    #[test]
    fn resolve_spawn_grid_am_anker_und_im_deep_space() {
        let catalog = test_catalog();
        // Nullort: naechster Anker (sol_alpha_belt_1) ist ~11,9 Mrd. m
        // entfernt => DeepSpace-Fallback.
        assert_eq!(
            resolve_spawn_grid(DVec3::ZERO, "sol_alpha", &catalog),
            DEEP_SPACE_GRID_ID
        );
        // Zentrum des dichten Guertels sol_alpha_belt_2 (Grid-Radius
        // 50_000; Centered-Anker => Grid-Zentrum = Kernposition).
        let belt_2 = DVec3::new(-21_000_000_000.0, 608_000_000.0, 25_009_000_000.0);
        assert_eq!(
            resolve_spawn_grid(belt_2, "sol_alpha", &catalog),
            "sol_alpha_belt_2"
        );
        // Sprungtor sol_alpha_gate_tau_ceti (Grid-Radius 5_000).
        let gate = DVec3::new(80_000_000_000.0, 1_900_000_000.0, -79_000_000_000.0);
        assert_eq!(
            resolve_spawn_grid(gate, "sol_alpha", &catalog),
            "sol_alpha_gate_tau_ceti"
        );
        // Unbekanntes System: keine Anker => DeepSpace.
        assert_eq!(
            resolve_spawn_grid(DVec3::ZERO, "gibt_es_nicht", &catalog),
            DEEP_SPACE_GRID_ID
        );
    }

    #[test]
    fn update_tick_weist_deep_space_und_guertel_zu_und_raeumt_auf() {
        let catalog = test_catalog();
        let template = test_ship_template();
        let mut combat = CombatWorld::new();
        combat.ensure_ship(TEST_ENTITY_A, &template);
        let mut ship_states = HashMap::new();
        let mut grid_state = GridState::new();

        // Unbekannter Client: keine Zuordnung (Broadcast-Fallback).
        assert_eq!(grid_state.grid_of(TEST_ENTITY_B), None);

        // 1) Nullort in der Startzone: kein Anker in Reichweite =>
        //    DeepSpace.
        ship_states.insert(TEST_ENTITY_A, physics_at(Vec3::ZERO));
        grid_state.update_tick(&ship_states, &combat, &catalog);
        assert_eq!(grid_state.grid_of(TEST_ENTITY_A), Some(DEEP_SPACE_GRID_ID));

        // 2) Im dichten Guertel sol_alpha_belt_2: das Guertel-Grid
        //    gewinnt (Zentrum = Kernposition, Distanz ~0).
        ship_states.insert(
            TEST_ENTITY_A,
            physics_at(Vec3::new(
                -21_000_000_000.0,
                608_000_000.0,
                25_009_000_000.0,
            )),
        );
        grid_state.update_tick(&ship_states, &combat, &catalog);
        assert_eq!(grid_state.grid_of(TEST_ENTITY_A), Some("sol_alpha_belt_2"));

        // 3) Hysterese: knapp aus dem Grid heraus (51_000 m; die
        //    f32-Granularitaet von ~1,5 km bei 21 Mrd. m Restfehler
        //    bleibt unter dem 2_500-m-Puffer bis 52_500 m) => das Grid
        //    wird gehalten. (Greift stattdessen die frische Aufloesung,
        //    ergaebe sich derselbe Wert — die Hysterese-Mathematik
        //    selbst ist in ragespace_shared::grid unit-getestet.)
        ship_states.insert(
            TEST_ENTITY_A,
            physics_at(Vec3::new(
                -21_000_000_000.0 + 51_000.0,
                608_000_000.0,
                25_009_000_000.0,
            )),
        );
        grid_state.update_tick(&ship_states, &combat, &catalog);
        assert_eq!(grid_state.grid_of(TEST_ENTITY_A), Some("sol_alpha_belt_2"));

        // 4) Deutlich heraus (110_000 m > Radius + Puffer): frische
        //    Aufloesung findet keinen Anker => DeepSpace.
        ship_states.insert(
            TEST_ENTITY_A,
            physics_at(Vec3::new(
                -21_000_000_000.0 + 110_000.0,
                608_000_000.0,
                25_009_000_000.0,
            )),
        );
        grid_state.update_tick(&ship_states, &combat, &catalog);
        assert_eq!(grid_state.grid_of(TEST_ENTITY_A), Some(DEEP_SPACE_GRID_ID));

        // 5) Schiff zerstoert (nicht mehr in ship_states): die
        //    Retention wirft die Zuordnung weg.
        ship_states.remove(&TEST_ENTITY_A);
        grid_state.update_tick(&ship_states, &combat, &catalog);
        assert_eq!(grid_state.grid_of(TEST_ENTITY_A), None);

        // 6) Explizites Entfernen (Disconnect): unbekannt => None.
        grid_state.remove(TEST_ENTITY_A);
        assert_eq!(grid_state.grid_of(TEST_ENTITY_A), None);
    }
}
