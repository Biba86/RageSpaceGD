//! Wire-Snapshot-Bausteine (`build_ship_snapshots`, `asteroid_snapshots`
//! und `…_visible_to`-Varianten, `wreck_snapshots` und `…_visible_to`).
//!
//! Rein mechanisch ausgegliedert aus `combat.rs` (Prompt v0.1.6.54,
//! Phase 3 — Muster analog `warp_runtime/`): kein Verhaltenswechsel,
//! Wire-Format byte-identisch.

use std::collections::HashMap;

use glam::DVec3;

use ragespace_shared::{
    AsteroidSnapshot, EntityId, ShipPhysicsState, ShipSnapshot, ShipTemplate, WreckSnapshot,
};

use crate::grid_state::is_visible_to;

use super::cloak::cloak_remaining_ms_u32;
use super::{CombatWorld, ZoneLocation};

impl CombatWorld {
    /// Baut die [`ShipSnapshot`]-Liste für den Welt-Snapshot: ein Eintrag
    /// pro in `ship_states` vorhandenem UND in der Kampfschaden-Welt
    /// registriertem Schiff, mit der HP-Kaskade aus [`ShipCombat::damage`]
    /// und den Maximalwerten aus `base_template` (v0.4.1: ein
    /// Schiffstyp — alle Schiffe nutzen die Startschiff-Vorlage).
    /// Deterministisch: aufsteigend sortiert nach [`EntityId`].
    /// v0.5.0 (Prompt 5.1): Ungefiltert — der zonenbewusste Broadcast
    /// in `crate::net` nutzt [`Self::build_ship_snapshots_in_zone`].
    #[must_use]
    pub fn build_ship_snapshots(
        &self,
        ship_states: &HashMap<EntityId, ShipPhysicsState>,
        base_template: &ShipTemplate,
    ) -> Vec<ShipSnapshot> {
        self.ship_snapshots_inner(ship_states, base_template, None)
    }

    /// v0.5.0 (Prompt 5.1, Teil B): Wie [`Self::build_ship_snapshots`],
    /// aber auf Schiffe beschränkt, deren [`ZoneLocation`] nach `zone`
    /// zeigt (Grundlage des zonen-gefilterten `WorldSnapshot`-
    /// Broadcasts in `crate::net`).
    #[must_use]
    pub fn build_ship_snapshots_in_zone(
        &self,
        ship_states: &HashMap<EntityId, ShipPhysicsState>,
        base_template: &ShipTemplate,
        zone: &ZoneLocation,
    ) -> Vec<ShipSnapshot> {
        self.ship_snapshots_inner(ship_states, base_template, Some(zone))
    }

    /// Gemeinsame Implementierung der Ship-Snapshot-Bausteine:
    /// `zone = Some(z)` liefert nur Schiffe mit passendem
    /// [`ZoneLocation`]-Aufenthalt, `None` alle registrierten Schiffe.
    fn ship_snapshots_inner(
        &self,
        ship_states: &HashMap<EntityId, ShipPhysicsState>,
        base_template: &ShipTemplate,
        zone: Option<&ZoneLocation>,
    ) -> Vec<ShipSnapshot> {
        let mut snapshots: Vec<ShipSnapshot> = ship_states
            .iter()
            .filter_map(|(entity_id, state)| {
                let combat = self.ships.get(entity_id)?;
                // v0.5.0 (Prompt 5.1): Zonen-Filter (falls gesetzt).
                if zone.is_some_and(|z| combat.zone != *z) {
                    return None;
                }
                Some(ShipSnapshot {
                    entity_id: *entity_id,
                    ship_template_id: base_template.id.clone(),
                    // v0.1.6.36 (Prompt 6.8i): f32-Physik-Zustand ->
                    // f64-Wire-Feld (absolute Weltkoordinaten; die
                    // Floating-Origin-Relativierung passiert clientseitig,
                    // siehe `ShipSnapshot::position_m_f64`).
                    // v0.1.6.42 (Roadmap 6.8o): Position ist seit dem
                    // f64-Physik-Umstieg direkt f64.
                    position_m_f64: [state.position.x, state.position.y, state.position.z],
                    rotation: state.rotation,
                    velocity: state.velocity,
                    shield_hp: combat.damage.shield_hp,
                    max_shield_hp: base_template.max_shield_hp,
                    armor_hp: combat.damage.armor_hp,
                    max_armor_hp: base_template.max_armor_hp,
                    hull_hp: combat.damage.hull_hp,
                    max_hull_hp: base_template.max_hull_hp,
                    cruise_state: combat.cruise.phase().as_u8(),
                    // v0.1.6.51 (Roadmap 6.9b): Rest-Gate-Cloak-Zeit
                    // (gesättigt bei `u32::MAX`; 0 = nicht gecloakt).
                    cloak_remaining_ms: cloak_remaining_ms_u32(combat.cloak_until_ms),
                })
            })
            .collect();
        snapshots.sort_by_key(|ship| ship.entity_id);
        snapshots
    }

    /// Baut die [`AsteroidSnapshot`]-Liste (deterministisch: Spawn-
    /// Reihenfolge = ID-Reihenfolge; defensiv noch einmal nach
    /// [`EntityId`] sortiert). v0.5.0: Ungefiltert — der zonen-
    /// bewusste Broadcast nutzt [`Self::asteroid_snapshots_in_zone`].
    #[must_use]
    pub fn asteroid_snapshots(&self) -> Vec<AsteroidSnapshot> {
        self.asteroid_snapshots_inner(None)
    }

    /// v0.5.0 (Prompt 5.1, Teil B): Wie [`Self::asteroid_snapshots`],
    /// aber auf Asteroiden in `zone` beschränkt.
    #[must_use]
    pub fn asteroid_snapshots_in_zone(&self, zone: &ZoneLocation) -> Vec<AsteroidSnapshot> {
        self.asteroid_snapshots_inner(Some(zone))
    }

    /// v0.1.6.6 (Prompt 6.4a): Wie [`Self::asteroid_snapshots`], aber
    /// beschränkt auf Asteroiden des Systems `system_id`, deren
    /// objekt-abgeleitetes Grid für den Beobachter (`viewer_grid` +
    /// `viewer_pos_m`) sichtbar ist ([`is_visible_to`]); AOI-Basis des
    /// grid-gefilterten `WorldSnapshot`-Broadcasts in `crate::net`.
    #[must_use]
    pub fn asteroid_snapshots_visible_to(
        &self,
        system_id: &str,
        viewer_grid: &str,
        viewer_pos_m: DVec3,
    ) -> Vec<AsteroidSnapshot> {
        let mut snapshots: Vec<AsteroidSnapshot> = self
            .asteroids
            .iter()
            .filter(|asteroid| asteroid.zone.system_id == system_id)
            .filter(|asteroid| {
                is_visible_to(
                    viewer_grid,
                    viewer_pos_m,
                    &asteroid.grid_id,
                    asteroid.position,
                )
            })
            .map(|asteroid| AsteroidSnapshot {
                entity_id: asteroid.entity_id,
                // v0.1.6.36 (Prompt 6.8i): f64-Wire-Feld (siehe
                // `ShipSnapshot::position_m_f64`); v0.1.6.42: die
                // Welt-Position selbst ist f64.
                position_m_f64: [
                    asteroid.position.x,
                    asteroid.position.y,
                    asteroid.position.z,
                ],
                hp: asteroid.hp,
                max_hp: asteroid.max_hp,
            })
            .collect();
        snapshots.sort_by_key(|asteroid| asteroid.entity_id);
        snapshots
    }

    /// Gemeinsame Implementierung: `zone = Some(z)` liefert nur
    /// Asteroiden mit passendem [`ZoneLocation`].
    fn asteroid_snapshots_inner(&self, zone: Option<&ZoneLocation>) -> Vec<AsteroidSnapshot> {
        let mut snapshots: Vec<AsteroidSnapshot> = self
            .asteroids
            .iter()
            .filter(|asteroid| !zone.is_some_and(|z| asteroid.zone != *z))
            .map(|asteroid| AsteroidSnapshot {
                entity_id: asteroid.entity_id,
                // v0.1.6.36 (Prompt 6.8i): f64-Wire-Feld (siehe
                // `ShipSnapshot::position_m_f64`); v0.1.6.42: die
                // Welt-Position selbst ist f64.
                position_m_f64: [
                    asteroid.position.x,
                    asteroid.position.y,
                    asteroid.position.z,
                ],
                hp: asteroid.hp,
                max_hp: asteroid.max_hp,
            })
            .collect();
        snapshots.sort_by_key(|asteroid| asteroid.entity_id);
        snapshots
    }

    /// Baut die [`WreckSnapshot`]-Liste (deterministisch: aufsteigend
    /// sortiert nach [`EntityId`]). v0.5.0: Ungefiltert — der zonen-
    /// bewusste Broadcast nutzt [`Self::wreck_snapshots_in_zone`].
    #[must_use]
    pub fn wreck_snapshots(&self) -> Vec<WreckSnapshot> {
        self.wreck_snapshots_inner(None)
    }

    /// v0.5.0 (Prompt 5.1, Teil B): Wie [`Self::wreck_snapshots`],
    /// aber auf Wracks in `zone` beschränkt.
    #[must_use]
    pub fn wreck_snapshots_in_zone(&self, zone: &ZoneLocation) -> Vec<WreckSnapshot> {
        self.wreck_snapshots_inner(Some(zone))
    }

    /// v0.1.6.6 (Prompt 6.4a): Wie [`Self::wreck_snapshots`], aber
    /// beschränkt auf Wracks des Systems `system_id`, deren
    /// objekt-abgeleitetes Grid für den Beobachter (`viewer_grid` +
    /// `viewer_pos_m`) sichtbar ist ([`is_visible_to`]).
    #[must_use]
    pub fn wreck_snapshots_visible_to(
        &self,
        system_id: &str,
        viewer_grid: &str,
        viewer_pos_m: DVec3,
    ) -> Vec<WreckSnapshot> {
        let mut snapshots: Vec<WreckSnapshot> = self
            .wrecks
            .iter()
            .filter(|wreck| wreck.zone.system_id == system_id)
            .filter(|wreck| {
                is_visible_to(viewer_grid, viewer_pos_m, &wreck.grid_id, wreck.position)
            })
            .map(|wreck| WreckSnapshot {
                entity_id: wreck.entity_id,
                // v0.1.6.36 (Prompt 6.8i): f64-Wire-Feld (siehe
                // `ShipSnapshot::position_m_f64`); v0.1.6.42: die
                // Welt-Position selbst ist f64.
                position_m_f64: [wreck.position.x, wreck.position.y, wreck.position.z],
                contents: wreck.contents.clone(),
            })
            .collect();
        snapshots.sort_by_key(|wreck| wreck.entity_id);
        snapshots
    }

    /// Gemeinsame Implementierung: `zone = Some(z)` liefert nur
    /// Wracks mit passendem [`ZoneLocation`].
    fn wreck_snapshots_inner(&self, zone: Option<&ZoneLocation>) -> Vec<WreckSnapshot> {
        let mut snapshots: Vec<WreckSnapshot> = self
            .wrecks
            .iter()
            .filter(|wreck| !zone.is_some_and(|z| wreck.zone != *z))
            .map(|wreck| WreckSnapshot {
                entity_id: wreck.entity_id,
                // v0.1.6.36 (Prompt 6.8i): f64-Wire-Feld (siehe
                // `ShipSnapshot::position_m_f64`); v0.1.6.42: die
                // Welt-Position selbst ist f64.
                position_m_f64: [wreck.position.x, wreck.position.y, wreck.position.z],
                contents: wreck.contents.clone(),
            })
            .collect();
        snapshots.sort_by_key(|wreck| wreck.entity_id);
        snapshots
    }
}
