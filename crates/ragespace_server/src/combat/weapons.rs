//! Waffensalven (`fire_weapons`), Kollisionsschaden
//! (`apply_collision_damage`) und Wrack-Loot (`fitting_module_ids`).
//!
//! Rein mechanisch ausgegliedert aus `combat.rs` (Prompt v0.1.6.54,
//! Phase 3 — Muster analog `warp_runtime/`): kein Verhaltenswechsel.

use std::collections::HashMap;

use glam::DVec3;

use ragespace_shared::{
    apply_damage, EntityId, GameCatalog, ModuleKind, ModuleTemplate, ShipFitting,
};

use super::cloak::epoch_ms_now;
use super::{fitted_modules, CombatError, CombatWorld, FireReport, ZoneLocation};

impl CombatWorld {
    /// v0.1.6.47 (Roadmap 6.8s): Wendet Kollisions-Schaden eines
    /// Welt-Objekts an (`damage` aus [`resolve_ship_collisions`],
    /// bereits pro Schiff aggregiert; aufgerufen in Schritt 4b-ter von
    /// `crate::net`). Unbekannte oder bereits zerstörte Schiffe und
    /// `damage <= 0.0` sind No-ops. Sinkt der Rumpf auf 0, wird das
    /// Schiff GENAU wie bei [`CombatWorld::fire_weapons`] zerstört:
    /// ein Wrack spawnt an `position` (der Kollisionsort nach
    /// Push-out), das Schiff verlässt die Kampfschaden-Welt und seine
    /// ID wird über [`CombatWorld::take_destroyed_ships`] an
    /// `crate::net` gemeldet (dort räumt die 4c-Drain-Physik auf).
    pub fn apply_collision_damage(
        &mut self,
        entity_id: EntityId,
        damage: f32,
        position: DVec3,
        catalog: &GameCatalog,
    ) {
        if damage <= 0.0 {
            return;
        }
        // v0.1.6.51 (Roadmap 6.9b): gecloakte Schiffe ignorieren ALLEN
        // Kollisionsschaden (Defense-in-Depth; `crate::net` überspringt
        // sie bereits VOR `resolve_ship_collisions`, damit kein Bump).
        if self
            .ships
            .get(&entity_id)
            .is_some_and(|ship| epoch_ms_now() < ship.cloak_until_ms)
        {
            return;
        }
        let alive = self
            .ships
            .get(&entity_id)
            .is_some_and(|ship| !ship.damage.is_destroyed());
        if !alive {
            return;
        }
        let destroyed = {
            let Some(ship) = self.ships.get_mut(&entity_id) else {
                return;
            };
            apply_damage(&mut ship.damage, damage).destroyed
        };
        if destroyed {
            // Wrack mit den IDs aller montierten Module als Loot
            // spawnen; das Schiff verlässt die Kampfschaden-Welt und
            // wird über take_destroyed_ships an crate::net gemeldet.
            let (contents, wreck_zone) = match self.ships.get(&entity_id) {
                Some(ship) => (fitting_module_ids(&ship.fitting), ship.zone.clone()),
                None => (Vec::new(), ZoneLocation::start_zone()),
            };
            self.spawn_wreck(position, contents, wreck_zone, catalog);
            self.ships.remove(&entity_id);
            self.pending_removals.push(entity_id);
        }
    }
}

impl CombatWorld {
    /// Feuert eine Salve: alle montierten [`ModuleKind::Weapon`]-Module
    /// schießen gleichzeitig auf das gesperrte Ziel.
    ///
    /// Prüfreihenfolge (deterministisch, dokumentiert):
    /// 1. ausführendes Schiff existiert (sonst
    ///    [`CombatError::UnknownShip`]),
    /// 2. Cruise-Engine nicht geladen/aktiv (v0.1.5.6, Prompt 5.7;
    ///    sonst [`CombatError::CruiseActive`]),
    /// 3. Ziel-Lock vorhanden (sonst [`CombatError::NoLock`]),
    /// 4. Ziel ist ein existierendes, LEBENDES Schiff — ein Asteroid
    ///    liefert [`CombatError::TargetNotShip`], ein fehlendes/toodes
    ///    Ziel [`CombatError::UnknownTarget`],
    /// 5. Waffen-Module montiert (sonst [`CombatError::NoWeapons`]),
    /// 6. Reichweite: nur Module mit `distance <= range_m` feuern;
    ///    trifft es Keins, gibt es [`CombatError::OutOfRange`] (mit der
    ///    größten montierten Reichweite im Fehler),
    /// 7. Capacitor: die Summe der `capacitor_cost_gj` der FEUERNDEN
    ///    Module wird einmalig pro Aktivierung abgebucht (sonst
    ///    [`CombatError::CapacitorEmpty`]).
    ///
    /// Der Gesamtschaden (Summe der `damage`-Werte der feuenden Module)
    /// wird über [`apply_damage`] auf das Ziel angewendet. Sinkt der
    /// Rumpf auf `<= 0`, verschwindet das Schiff, es spawnt ein Wrack
    /// an seiner Position mit den IDs aller montierten Module als Loot
    /// (`contents`), und die ID wird über
    /// [`CombatWorld::take_destroyed_ships`] an `crate::net` gemeldet.
    /// Der Ziel-Lock des Schützen bleibt bestehen (der nächste Schuss
    /// auf das tote Ziel liefert dann [`CombatError::UnknownTarget`],
    /// bis der Client neu visiert).
    pub fn fire_weapons(
        &mut self,
        shooter: EntityId,
        positions: &HashMap<EntityId, DVec3>,
        catalog: &GameCatalog,
    ) -> Result<FireReport, CombatError> {
        // 1) Ausführendes Schiff muss existieren.
        if !self.ships.contains_key(&shooter) {
            return Err(CombatError::UnknownShip { entity_id: shooter });
        }
        // 2) v0.1.5.6 (Prompt 5.7): Cruise-Engine gesperrt? Solange sie
        //    lädt oder aktiv ist, ist Feuern verboten.
        if self
            .ships
            .get(&shooter)
            .is_some_and(|ship| ship.cruise.is_engaged())
        {
            return Err(CombatError::CruiseActive);
        }
        // 3) Ziel-Lock vorhanden?
        let target = self
            .ships
            .get(&shooter)
            .and_then(|ship| ship.target)
            .ok_or(CombatError::NoLock)?;
        // 4) Ziel-Kategorie: Waffen treffen ausschließlich Schiffe.
        if self.asteroids.iter().any(|a| a.entity_id == target) {
            return Err(CombatError::TargetNotShip);
        }
        let target_alive = self
            .ships
            .get(&target)
            .is_some_and(|ship| !ship.damage.is_destroyed());
        if !target_alive {
            return Err(CombatError::UnknownTarget { entity_id: target });
        }
        // v0.1.6.51 (Roadmap 6.9b): gecloaktes Ziel ist unverwundbar
        // (EVE absolute Invulnerability) — kein Beschuss, CombatError::Cloaked.
        if self
            .ships
            .get(&target)
            .is_some_and(|ship| epoch_ms_now() < ship.cloak_until_ms)
        {
            return Err(CombatError::Cloaked { entity_id: target });
        }
        // 5) Waffen-Module in deterministischer Slot-Reihenfolge
        //    (High, Mid, Low) sammeln.
        let weapons: Vec<&ModuleTemplate> = {
            let Some(ship) = self.ships.get(&shooter) else {
                return Err(CombatError::UnknownShip { entity_id: shooter });
            };
            fitted_modules(&ship.fitting, catalog, ModuleKind::Weapon)
        };
        if weapons.is_empty() {
            return Err(CombatError::NoWeapons);
        }
        // 6) Reichweite: Zielentfernung (Positionen aus dem letzten
        //    Physik-Schritt) gegen die Reichweite jedes Moduls.
        let shooter_pos = positions.get(&shooter).copied().unwrap_or_default();
        let target_pos = positions.get(&target).copied().unwrap_or_default();
        let distance_m = (target_pos - shooter_pos).length();
        let max_range_m = weapons
            .iter()
            .map(|module| module.range_m)
            .fold(f32::MIN, f32::max);
        let firing: Vec<&ModuleTemplate> = weapons
            .iter()
            .copied()
            .filter(|module| distance_m <= f64::from(module.range_m))
            .collect();
        if firing.is_empty() {
            return Err(CombatError::OutOfRange {
                distance_m: distance_m as f32,
                range_m: max_range_m,
            });
        }
        let total_damage: f32 = firing.iter().map(|module| module.damage).sum();
        let capacitor_cost_gj: f32 = firing.iter().map(|module| module.capacitor_cost_gj).sum();
        // 7) Capacitor-Restladung (einmalige Abbuchung pro Aktivierung).
        let ship = self
            .ships
            .get_mut(&shooter)
            .ok_or(CombatError::UnknownShip { entity_id: shooter })?;
        if ship.capacitor_gj < capacitor_cost_gj {
            return Err(CombatError::CapacitorEmpty {
                needed_gj: capacitor_cost_gj,
                available_gj: ship.capacitor_gj,
            });
        }
        ship.capacitor_gj -= capacitor_cost_gj;
        // Schaden anwenden (einzige Autorität: apply_damage). Nur
        // lebende Ziele — so markiert `destroyed` genau einmal den
        // Zerstörungs-Übergang.
        let destroyed = {
            let Some(target_ship) = self.ships.get_mut(&target) else {
                return Err(CombatError::UnknownTarget { entity_id: target });
            };
            apply_damage(&mut target_ship.damage, total_damage).destroyed
        };
        if destroyed {
            // Wrack mit den IDs aller montierten Module als Loot
            // spawnen; das Schiff verlässt die Kampfschaden-Welt und
            // wird über take_destroyed_ships an crate::net gemeldet.
            let wreck_position = positions.get(&target).copied().unwrap_or_default();
            // v0.5.0 (Prompt 5.1): Das Wrack erbt die Zone des
            // zerstörten Schiffes (Zerstörungsort).
            let (contents, wreck_zone) = match self.ships.get(&target) {
                Some(ship) => (fitting_module_ids(&ship.fitting), ship.zone.clone()),
                None => (Vec::new(), ZoneLocation::start_zone()),
            };
            self.spawn_wreck(wreck_position, contents, wreck_zone, catalog);
            self.ships.remove(&target);
            self.pending_removals.push(target);
        }
        // v0.1.6.51 (Roadmap 6.9b): eigenes Feuer bricht den eigenen
        // Gate-Cloak (EVE "as long as you take no actions") und setzt/
        // erneuert den Weapon-Timer. Das Ziel ist per Guard 4 zwangsläufig
        // ein ANDERES Schiff (PvP) — Bergbau/NPC-Treffer laufen nie hier.
        if let Some(shooter_ship) = self.ships.get_mut(&shooter) {
            shooter_ship.cloak_until_ms = 0;
            shooter_ship.last_aggression_ms = epoch_ms_now();
        }
        Ok(FireReport {
            total_damage,
            destroyed: destroyed.then_some(target),
        })
    }
}

/// Alle belegten Modul-IDs eines Fittings in deterministischer
/// Reihenfolge (High, Mid, Low; pro Kategorie aufsteigend) —
/// Grundlage der Wrack-Loot-Inhalte bei Schiffszerstörung (Prompt 4.2).
fn fitting_module_ids(fitting: &ShipFitting) -> Vec<String> {
    fitting
        .high
        .iter()
        .chain(fitting.mid.iter())
        .chain(fitting.low.iter())
        .filter_map(|slot| slot.as_deref())
        .map(String::from)
        .collect()
}
