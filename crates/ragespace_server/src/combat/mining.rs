//! Bergbau (`start_mining` / `stop_mining`) und der
//! serverautoritative Welt-Tick (`tick`).
//!
//! Rein mechanisch ausgegliedert aus `combat.rs` (Prompt v0.1.6.54,
//! Phase 3 — Muster analog `warp_runtime/`): kein Verhaltenswechsel.

use std::collections::HashMap;

use glam::DVec3;

use ragespace_shared::{EntityId, GameCatalog, ModuleKind, ModuleTemplate};

use super::{
    fitted_modules, CombatError, CombatWorld, TickReport, ZoneLocation, CAPACITOR_RECHARGE_GJ_PER_S,
};

impl CombatWorld {
    /// Startet den Bergbau auf das gesperrte Asteroid-Ziel
    /// (`ClientMessage::StartMining`).
    ///
    /// Prüfreihenfolge (deterministisch):
    /// 1. ausführendes Schiff existiert (sonst
    ///    [`CombatError::UnknownShip`]),
    /// 2. Cruise-Engine nicht geladen/aktiv (v0.1.5.6, Prompt 5.7;
    ///    sonst [`CombatError::CruiseActive`]),
    /// 3. Ziel-Lock vorhanden (sonst [`CombatError::NoLock`]),
    /// 4. gesperrtes Ziel ist ein Asteroid (ein Schiff liefert
    ///    [`CombatError::TargetNotAsteroid`], ein fehlendes Ziel
    ///    [`CombatError::UnknownTarget`]),
    /// 5. Bergbau-Laser montiert (sonst [`CombatError::NoMiningLasers`]),
    /// 6. Reichweite (sonst [`CombatError::OutOfRange`]),
    /// 7. Capacitor-Restladung für die einmalige Aktivierungs-Kosten-
    ///    summe (sonst [`CombatError::CapacitorEmpty`]).
    ///
    /// Bei Erfolg wird das `mining`-Flag gesetzt; [`CombatWorld::tick`]
    /// baut pro Tick mit der Summe der `damage`-Werte ab, bis der
    /// Asteroid erschöpft ist (dann spawnt er einen Erz-Container) oder
    /// die Reichweite verloren geht (beides: Auto-Stop, Lock bleibt).
    pub fn start_mining(
        &mut self,
        shooter: EntityId,
        positions: &HashMap<EntityId, DVec3>,
        catalog: &GameCatalog,
    ) -> Result<(), CombatError> {
        // 1) Ausführendes Schiff muss existieren.
        if !self.ships.contains_key(&shooter) {
            return Err(CombatError::UnknownShip { entity_id: shooter });
        }
        // 2) v0.1.5.6 (Prompt 5.7): Cruise-Engine gesperrt? Solange sie
        //    lädt oder aktiv ist, ist Bergbau verboten.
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
        // 4) Ziel muss ein existierender Asteroid sein.
        if self.ships.contains_key(&target) {
            return Err(CombatError::TargetNotAsteroid);
        }
        let Some(asteroid_position) = self
            .asteroids
            .iter()
            .find(|a| a.entity_id == target)
            .map(|asteroid| asteroid.position)
        else {
            return Err(CombatError::UnknownTarget { entity_id: target });
        };
        // 5) Bergbau-Laser in deterministischer Slot-Reihenfolge.
        let lasers: Vec<&ModuleTemplate> = {
            let Some(ship) = self.ships.get(&shooter) else {
                return Err(CombatError::UnknownShip { entity_id: shooter });
            };
            fitted_modules(&ship.fitting, catalog, ModuleKind::Mining)
        };
        if lasers.is_empty() {
            return Err(CombatError::NoMiningLasers);
        }
        // 6) Reichweite: Distanz Schiff -> Asteroid gegen die größte
        //    montierte Reichweite.
        let shooter_pos = positions.get(&shooter).copied().unwrap_or_default();
        let distance_m = (asteroid_position - shooter_pos).length();
        let max_range_m = lasers
            .iter()
            .map(|module| module.range_m)
            .fold(f32::MIN, f32::max);
        if distance_m > f64::from(max_range_m) {
            return Err(CombatError::OutOfRange {
                distance_m: distance_m as f32,
                range_m: max_range_m,
            });
        }
        // 7) Capacitor: einmalige Aktivierungs-Kosten (Summe der
        //    capacitor_cost_gj aller Bergbau-Laser).
        let activation_cost_gj: f32 = lasers.iter().map(|module| module.capacitor_cost_gj).sum();
        let ship = self
            .ships
            .get_mut(&shooter)
            .ok_or(CombatError::UnknownShip { entity_id: shooter })?;
        if ship.capacitor_gj < activation_cost_gj {
            return Err(CombatError::CapacitorEmpty {
                needed_gj: activation_cost_gj,
                available_gj: ship.capacitor_gj,
            });
        }
        ship.capacitor_gj -= activation_cost_gj;
        ship.mining = true;
        Ok(())
    }

    /// Beendet den Bergbau (`ClientMessage::StopMining`); der Ziel-Lock
    /// bleibt bestehen. Idempotent: unbekanntes Schiff oder inaktiver
    /// Bergbau sind wirkungslose No-ops (der Server antwortet in jedem
    /// Fall mit `CombatResult { ok: true }`).
    pub fn stop_mining(&mut self, entity_id: EntityId) {
        if let Some(ship) = self.ships.get_mut(&entity_id) {
            ship.mining = false;
        }
    }
}

impl CombatWorld {
    /// Tickt die Kampfschaden-Welt um `dt` Sekunden weiter — aufrufbar
    /// pro Server-Tick aus `crate::net` (Schritt 4c):
    ///
    /// 1. **Cruise-Engine (v0.1.5.6, Prompt 5.7):** treibt die
    ///    Phasen-Zustandsmaschine jedes Schiffes um `dt` weiter
    ///    ([`CruiseController::update`]): Laden → Aktiv (1,5 s),
    ///    Entladen → Aus (2,0 s).
    /// 2. **Capacitor-Aufladung:** jedes Schiff lädt mit
    ///    [`CAPACITOR_RECHARGE_GJ_PER_S`] GJ/s, gedeckelt bei
    ///    `capacitor_max_gj`.
    /// 3. **Bergbau:** jedes Schiff mit aktivem `mining`-Flag und
    ///    gültigem Asteroid-Ziel-Lock senkt den Asteroiden um
    ///    `Summe(damage) * dt` (Reichweite: größte montierte
    ///    Bergbau-Reichweite; Positionen wie bei
    ///    [`CombatWorld::fire_weapons`]). Erschöpft der Asteroid
    ///    (`hp <= 0`), verschwindet er, spawnt an seiner Position ein
    ///    Erz-Container (`contents: ["ore"]`) und das `mining`-Flag
    ///    stoppt automatisch. Verliert das Schiff die Reichweite (oder
    ///    die Laser), stoppt der Abbau ebenfalls automatisch — der Lock
    ///    bleibt in beiden Fällen bestehen.
    ///
    /// Determinismus: Miner werden in Entity-ID-Reihenfolge abgearbeitet
    /// (HashMap-Iteration wäre nicht deterministisch); `dt <= 0.0` ist
    /// ein No-op.
    pub fn tick(
        &mut self,
        dt: f32,
        positions: &HashMap<EntityId, DVec3>,
        catalog: &GameCatalog,
    ) -> TickReport {
        let mut report = TickReport::default();
        // Defensiv: leere/negative Deltas ändern nichts.
        if dt <= 0.0 {
            return report;
        }

        // 1) Cruise-Phasen aller Schiffe um dt weiter (v0.1.5.6,
        //    Prompt 5.7): Laden → Aktiv (1,5 s), Entladen → Aus
        //    (2,0 s); der Boost-Wirkungsgrad läuft als
        //    Geschwindigkeitslimit über crate::net.
        for ship in self.ships.values_mut() {
            ship.cruise.update(dt);
        }

        // 2) Capacitor-Aufladung aller Schiffe (gedeckelt).
        for ship in self.ships.values_mut() {
            ship.capacitor_gj =
                (ship.capacitor_gj + CAPACITOR_RECHARGE_GJ_PER_S * dt).min(ship.capacitor_max_gj);
        }

        // 3a) Abbau-Plan deterministisch sammeln (Miner aufsteigend
        //     nach Entity-ID). Pro Miner: Ziels-Asteroid + Abauerate
        //     (Trefferpunkte/Sekunde) — oder Auto-Stop-Grund.
        let mut miner_ids: Vec<EntityId> = self.ships.keys().copied().collect();
        miner_ids.sort_unstable();
        let mut mining_plan: Vec<(EntityId, f32)> = Vec::new();
        let mut auto_stop: Vec<EntityId> = Vec::new();
        for miner_id in miner_ids {
            let Some(ship) = self.ships.get(&miner_id) else {
                continue;
            };
            if !ship.mining {
                continue;
            }
            let Some(target) = ship.target else {
                auto_stop.push(miner_id);
                continue;
            };
            let Some(asteroid) = self.asteroids.iter().find(|a| a.entity_id == target) else {
                // Ziel verschwunden (erschöpft/abgebaut): Auto-Stop.
                auto_stop.push(miner_id);
                continue;
            };
            let lasers = fitted_modules(&ship.fitting, catalog, ModuleKind::Mining);
            let max_range_m = lasers
                .iter()
                .map(|module| module.range_m)
                .fold(f32::MIN, f32::max);
            let shooter_pos = positions.get(&miner_id).copied().unwrap_or_default();
            let distance_m = (asteroid.position - shooter_pos).length();
            if lasers.is_empty() || distance_m > f64::from(max_range_m) {
                // Keine Laser mehr montiert oder Reichweite verloren.
                auto_stop.push(miner_id);
                continue;
            }
            let mining_dps: f32 = lasers.iter().map(|module| module.damage).sum();
            mining_plan.push((target, mining_dps));
        }

        // 3b) Abbau-Schaden anwenden (Plan-Reihenfolge = Miner-ID-
        //     Reihenfolge; mehrere Miner am selben Asteroiden
        //     summieren sich).
        for (asteroid_id, mining_dps) in mining_plan {
            if let Some(asteroid) = self
                .asteroids
                .iter_mut()
                .find(|candidate| candidate.entity_id == asteroid_id)
            {
                asteroid.hp -= mining_dps * dt;
            }
        }

        // 3c) Auto-Stops anwenden.
        for miner_id in auto_stop {
            if let Some(ship) = self.ships.get_mut(&miner_id) {
                ship.mining = false;
            }
        }

        // 3d) Erschöpfte Asteroiden entfernen + Erz-Container spawnen.
        //     v0.5.0 (Prompt 5.1): Das Wrack erbt die Zone des
        //     Asteroiden (Erschörungsort).
        let depleted: Vec<(EntityId, DVec3, ZoneLocation)> = self
            .asteroids
            .iter()
            .filter(|asteroid| asteroid.hp <= 0.0)
            .map(|asteroid| (asteroid.entity_id, asteroid.position, asteroid.zone.clone()))
            .collect();
        if !depleted.is_empty() {
            self.asteroids.retain(|asteroid| asteroid.hp > 0.0);
            for (asteroid_id, position, zone) in &depleted {
                self.spawn_wreck(*position, vec!["ore".to_string()], zone.clone(), catalog);
                report.depleted_asteroids.push(*asteroid_id);
                report.wrecks_spawned += 1;
            }
            // Miner, deren Ziel erschöpft ist: Auto-Stop (Lock bleibt).
            for ship in self.ships.values_mut() {
                if ship.mining
                    && ship
                        .target
                        .is_some_and(|target| depleted.iter().any(|&(id, _, _)| id == target))
                {
                    ship.mining = false;
                }
            }
        }
        report
    }
}
