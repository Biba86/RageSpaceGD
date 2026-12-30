//! Zustand + Lebenszyklus der `CombatWorld` (Schiffe, Asteroiden,
//! Wracks, Fitting, Capacitor, Zone, Cruise-Engine).
//!
//! Rein mechanisch ausgegliedert aus `combat.rs` (Prompt v0.1.6.54,
//! Phase 3 — Muster analog `warp_runtime/`): kein Verhaltenswechsel.

use std::collections::HashMap;

use glam::DVec3;

use ragespace_shared::{
    CruiseController, CruisePhase, EntityId, GameCatalog, ShipCombatState, ShipFitting,
    ShipTemplate,
};

use crate::grid_state::resolve_spawn_grid;

use super::cloak::epoch_ms_now;
use super::{
    Asteroid, CombatError, CombatWorld, ShipCombat, Wreck, ZoneLocation, DEFAULT_ASTEROID_COUNT,
    DEFAULT_ASTEROID_HP, DEFAULT_ASTEROID_RADIUS_M, SERVER_ENTITY_ID_BASE,
};

impl CombatWorld {
    /// Erzeugt eine LEERE Kampfschaden-Welt (keine Asteroiden, keine
    /// Schiffe, keine Wracks) — für Tests und Einheiten ohne Startfeld.
    #[must_use]
    pub fn new() -> Self {
        Self {
            ships: HashMap::new(),
            asteroids: Vec::new(),
            wrecks: Vec::new(),
            pending_removals: Vec::new(),
            // Die erste server-generierte ID ist Basis + 1 — die Basis
            // selbst (1_000_000) bleibt als Marker reserviert.
            next_server_entity: SERVER_ENTITY_ID_BASE + 1,
            // v0.5.0 (Prompt 5.1): neue Schiffe und das Startfeld
            // landen in der Server-Startzone.
            default_zone: ZoneLocation::start_zone(),
        }
    }

    /// Wie [`CombatWorld::new`], aber mit dem deterministischen
    /// Default-Asteroidenfeld: [`DEFAULT_ASTEROID_COUNT`] Asteroiden in
    /// einem Ring um den Nullort (Radius [`DEFAULT_ASTEROID_RADIUS_M`],
    /// XZ-Ebene, Start bei +X, gleichmäßige Winkelschritte, `y = 0`),
    /// alle mit [`DEFAULT_ASTEROID_HP`] Trefferpunkten. v0.5.0:
    /// alle Asteroiden tragen die Server-Startzone
    /// ([`DEFAULT_SYSTEM_ID`] / [`DEFAULT_ZONE_ID`]). v0.1.6.6
    /// (Prompt 6.4a): `catalog` liefert die Objekt-Anker für die
    /// objekt-abgeleitete Grid-Zuordnung der Asteroiden. Nutzt
    /// `crate::net::run` beim Serverstart.
    #[must_use]
    pub fn with_default_asteroid_field(catalog: &GameCatalog) -> Self {
        let mut world = Self::new();
        let count = DEFAULT_ASTEROID_COUNT as f32;
        for index in 0..DEFAULT_ASTEROID_COUNT {
            // Deterministische Ring-Position: gleichmäßige Winkelschritte,
            // Start bei +X-Achse (Winkel 0), Y-Ebene = 0.
            let angle = index as f32 * (std::f32::consts::TAU / count);
            let position = DVec3::new(
                f64::from(DEFAULT_ASTEROID_RADIUS_M) * f64::from(angle.cos()),
                0.0,
                f64::from(DEFAULT_ASTEROID_RADIUS_M) * f64::from(angle.sin()),
            );
            world.spawn_asteroid(position, DEFAULT_ASTEROID_HP, catalog);
        }
        world
    }

    /// Wie [`CombatWorld::new`], aber mit dem Landmarken-Feld aus
    /// [`crate::start_world`] (Motion Cues, v0.1.6.40 / Roadmap 6.8m):
    /// [`start_world::START_LANDMARK_COUNT`] Asteroiden in zwei
    /// deterministischen Schalen (800 m / 3 km, 3D-verteilt) um die
    /// Start-Position (`start_world::spawn_position_m` — seit 6.8o nahe
    /// der Raumstation, nicht mehr um den Nullort), alle mit
    /// [`DEFAULT_ASTEROID_HP`] Trefferpunkten.
    /// WHY: seit 6.8i ist die Szene schiff-zentriert und die Starfield-
    /// Schale klebt im selben Frame (6.8l) — ohne Welt-Objekte in
    /// Reichweite gibt es beim Fliegen keinen visuellen Bezugspunkt;
    /// die relativierten Landmarken-Positionen (6.8i) strömen sichtbar
    /// vorbei. Produktion nutzt die Variante seit v0.1.6.47
    /// (Roadmap 6.8s) nicht mehr als Default (`Empty` — die
    /// Stationswelt trägt die Bezugspunkte); sie bleibt Option.
    #[must_use]
    pub fn with_start_landmarks(catalog: &GameCatalog) -> Self {
        let mut world = Self::new();
        // v0.1.6.42 (Roadmap 6.8o): Landmarken um die Start-Position
        // verankern (sonst lägen sie ~3e10 m vom Spawn entfernt im
        // DeepSpace-Grid und wären unsichtbar). Ohne Stations-Anker im
        // Katalog bleibt der Nullort der Anker.
        let anchor = crate::start_world::spawn_position_m(catalog).unwrap_or_default();
        for position in crate::start_world::landmark_positions() {
            world.spawn_asteroid(anchor + DVec3::from(position), DEFAULT_ASTEROID_HP, catalog);
        }
        world
    }

    /// Spawnt einen Asteroiden mit `max_hp` Trefferpunkten an `position`
    /// und gibt die server-generierte Entity-ID zurück (aufsteigend ab
    /// [`SERVER_ENTITY_ID_BASE`] + 1 — deterministisch und kollisionsfrei
    /// zu renet-Client-IDs). v0.1.6.6 (Prompt 6.4a): `catalog` liefert
    /// die Objekt-Anker; das Grid des Asteroiden ergibt sich aus
    /// [`resolve_spawn_grid`] an der Spawn-Position.
    pub fn spawn_asteroid(
        &mut self,
        position: DVec3,
        max_hp: f32,
        catalog: &GameCatalog,
    ) -> EntityId {
        let entity_id = self.next_server_entity;
        self.next_server_entity += 1;
        let zone = self.default_zone.clone();
        let grid_id = resolve_spawn_grid(position, &zone.system_id, catalog);
        self.asteroids.push(Asteroid {
            entity_id,
            position,
            hp: max_hp.max(0.0),
            max_hp: max_hp.max(0.0),
            // v0.5.0 (Prompt 5.1): v1 spawnt alles in die
            // Server-Startzone (Per-Zonen-Generierung aus dem
            // `ZoneKind`-Template folgt mit einem späteren Prompt).
            zone,
            grid_id,
        });
        entity_id
    }

    /// Anzahl aktuell existierender Asteroiden.
    #[must_use]
    pub fn asteroid_count(&self) -> usize {
        self.asteroids.len()
    }

    /// Anzahl aktuell existierender Wracks/Loot-Container.
    #[must_use]
    pub fn wreck_count(&self) -> usize {
        self.wrecks.len()
    }

    /// Anzahl aktuell registrierter (lebender) Schiffe.
    #[must_use]
    pub fn ship_count(&self) -> usize {
        self.ships.len()
    }

    /// Nimmt die zerstörten Schiffe entgegen, deren Weltenobjekt
    /// `crate::net` noch entfernen muss (Physik-/Vorlagen-Zustand), und
    /// leert die interne Liste dafür.
    pub fn take_destroyed_ships(&mut self) -> Vec<EntityId> {
        std::mem::take(&mut self.pending_removals)
    }

    /// Registriert ein Schiff idempotent mit vollen HP aus seiner
    /// Vorlage (Schild/Panzerung/Rumpf via
    /// [`ShipCombatState::from_template`]), ohne Ziel-Lock, ohne
    /// Bergbau, mit vollem Capacitor und (v0.5.0) in der
    /// Server-Startzone ([`ZoneLocation::start_zone`]); die Cruise-
    /// Engine startet ausgeschaltet (v0.1.5.6, [`CruisePhase::Off`]).
    /// Ein bestehender Eintrag bleibt **unverändert** (Reconnect = neue
    /// renet-Client-ID; ein zerstörtes Schiff wird erst nach einem
    /// Respawn neu registriert).
    pub fn ensure_ship(&mut self, entity_id: EntityId, template: &ShipTemplate) {
        // v0.5.0 (Prompt 5.1): Vorab geklont — die Closure darf `self`
        // nicht zusätzlich zum mutablen `ships`-Borrow anfassen.
        let start_zone = self.default_zone.clone();
        self.ships.entry(entity_id).or_insert_with(|| ShipCombat {
            damage: ShipCombatState::from_template(template),
            target: None,
            mining: false,
            // Leeres Fitting: der Client meldet seine Module erst per
            // `UpdateFitting` (Prompt 4.1) — bis dahin fitting-frei.
            fitting: ShipFitting::default(),
            capacitor_gj: template.capacitor_gj,
            capacitor_max_gj: template.capacitor_gj,
            zone: start_zone,
            // v0.1.5.6 (Prompt 5.7): Cruise-Engine startet ausgeschaltet.
            cruise: CruiseController::new(),
            // v0.1.6.51 (Roadmap 6.9b): kein Cloak, kein Weapon-Timer.
            cloak_until_ms: 0,
            last_aggression_ms: 0,
        });
    }

    /// Entfernt ein Schiff komplett (Disconnect in `crate::net`):
    /// Kampfstand, Ziel-Lock und Bergbau-Flag verschwinden. Unbekannte
    /// IDs sind ein No-op (Wracks bleiben als Welt-Objekte stehen).
    pub fn remove_ship(&mut self, entity_id: EntityId) {
        self.ships.remove(&entity_id);
    }
}

impl CombatWorld {
    /// Setzt das Fitting eines Schiffes — aufrufbar nach gültiger
    /// serverautoritativer Validierung in `crate::net` (Prompt 4.1).
    /// Unbekannte IDs sind ein No-op; der Capacitor bleibt unangetastet.
    pub fn set_fitting(&mut self, entity_id: EntityId, fitting: ShipFitting) {
        if let Some(ship) = self.ships.get_mut(&entity_id) {
            ship.fitting = fitting;
        }
    }

    /// Zielerfassung (`ClientMessage::LockTarget`): validiert, dass
    /// `target` ein existierendes Ziel ist (lebendes Schiff ODER
    /// Asteroid) und nicht das ausführende Schiff selbst, und setzt den
    /// Lock serverautoritär. Die Ziel-KATEGORIE-Prüfung (Waffen vs.
    /// Bergbau) erfolgt bewusst erst bei [`CombatWorld::fire_weapons`]
    /// bzw. [`CombatWorld::start_mining`].
    pub fn lock_target(&mut self, shooter: EntityId, target: EntityId) -> Result<(), CombatError> {
        if !self.ships.contains_key(&shooter) {
            return Err(CombatError::UnknownShip { entity_id: shooter });
        }
        if target == shooter {
            return Err(CombatError::SelfLock);
        }
        let target_is_ship = self
            .ships
            .get(&target)
            .is_some_and(|ship| !ship.damage.is_destroyed());
        let target_is_asteroid = self.asteroids.iter().any(|a| a.entity_id == target);
        if !target_is_ship && !target_is_asteroid {
            return Err(CombatError::UnknownTarget { entity_id: target });
        }
        if let Some(ship) = self.ships.get_mut(&shooter) {
            ship.target = Some(target);
        }
        Ok(())
    }

    /// Spawnt ein Wrack mit server-generierter Entity-ID (interne
    /// Hilfsfunktion; IDs aufsteigend ab [`SERVER_ENTITY_ID_BASE`] +
    /// 1). v0.5.0 (Prompt 5.1): Das Wrack wird in `zone` abgelegt —
    /// der Zone des Zerstörungs-/Erschörungsorts. v0.1.6.6
    /// (Prompt 6.4a): `catalog` liefert die Objekt-Anker; das Grid
    /// des Wracks ergibt sich aus [`resolve_spawn_grid`] an der
    /// Wrack-Position.
    pub(super) fn spawn_wreck(
        &mut self,
        position: DVec3,
        contents: Vec<String>,
        zone: ZoneLocation,
        catalog: &GameCatalog,
    ) -> EntityId {
        let entity_id = self.next_server_entity;
        self.next_server_entity += 1;
        let grid_id = resolve_spawn_grid(position, &zone.system_id, catalog);
        self.wrecks.push(Wreck {
            entity_id,
            position,
            contents,
            zone,
            grid_id,
        });
        entity_id
    }
}

impl CombatWorld {
    /// v0.1.5.6 (Prompt 5.7): Roher Cruise-Tasten-Zustand vom Client
    /// (`ClientMessage::ToggleCruise`).
    ///
    /// * `active = true`: startet bzw. hält den Lade-Vorgang,
    /// * `active = false`: löst das Entladen aus (bricht das Laden ab).
    ///
    /// Sobald die Cruise-Engine engagiert ist (Phase lädt oder aktiv),
    /// wird ein laufender Bergbau sofort gestoppt (`mining = false`;
    /// der Ziel-Lock bleibt bestehen) — die Sperrwirkung von
    /// [`CombatWorld::fire_weapons`] / [`CombatWorld::start_mining`]
    /// (`CombatError::CruiseActive`) greift damit konsistent.
    /// Unbekannte IDs sind ein No-op. Die Phasen-Timer treibt
    /// [`CombatWorld::tick`] über [`CruiseController::update`] weiter;
    /// die Boost-Wirkung läuft über `crate::net` in das
    /// Geschwindigkeitslimit von `step_ship_physics`.
    pub fn toggle_cruise(&mut self, entity_id: EntityId, active: bool) {
        if let Some(ship) = self.ships.get_mut(&entity_id) {
            ship.cruise.request(active);
            if ship.cruise.is_engaged() {
                ship.mining = false;
            }
        }
    }

    /// v0.1.5.6 (Prompt 5.7): Aktuelle Cruise-Phase eines Schiffes für
    /// Snapshot/HUD; `None` für unbekannte/zerstörte Schiffe.
    #[must_use]
    pub fn cruise_phase(&self, entity_id: EntityId) -> Option<CruisePhase> {
        self.ships.get(&entity_id).map(|ship| ship.cruise.phase())
    }

    /// v0.1.5.6 (Prompt 5.7): Limit-Multiplikator der Cruise-Engine für
    /// `crate::net` (Schritt 4b Physik). Unbekannte/zerstörte Schiffe
    /// liefern defensiv `1.0`.
    #[must_use]
    pub fn cruise_speed_multiplier(&self, entity_id: EntityId) -> f32 {
        self.ships
            .get(&entity_id)
            .map_or(1.0, |ship| ship.cruise.speed_multiplier())
    }

    /// v0.5.0 (Prompt 5.1): Aktuelle Zone eines Schiffes — Grundlage
    /// des zonen-gefilterten Snapshot-Broadcasts (`crate::net`).
    /// `None` für unbekannte/zerstörte Schiffe.
    #[must_use]
    pub fn ship_zone(&self, entity_id: EntityId) -> Option<&ZoneLocation> {
        self.ships.get(&entity_id).map(|ship| &ship.zone)
    }

    /// v0.1.6.51 (Roadmap 6.9b): Ist ein Schiff gerade gate-getarnt
    /// (Cloak nach Sprungtor-Sprung, noch nicht abgelaufen)? Grundlage:
    /// `crate::net` überspringt gecloakte Schiffe VOR
    /// `resolve_ship_collisions` (kein Bump/Push-out + kein
    /// Kollisionsschaden); [`CombatWorld::fire_weapons`] verweigert
    /// Beschuss gecloakter Ziele (`CombatError::Cloaked`). Unbekannte/
    /// zerstoerene Schiffe: `false`.
    #[must_use]
    pub fn is_cloaked(&self, entity_id: EntityId) -> bool {
        self.ships
            .get(&entity_id)
            .is_some_and(|ship| epoch_ms_now() < ship.cloak_until_ms)
    }

    /// v0.1.6.27 (Prompt 6.8): Aktuelle Capacitor-Ladung eines
    /// Schiffes in GJ - Grundlage der Warp-Eintritts-Kostenpruefung
    /// (`crate::warp_runtime`). `None` fuer unbekannte/zerstoerte Schiffe.
    #[must_use]
    pub fn capacitor_gj(&self, entity_id: EntityId) -> Option<f32> {
        self.ships.get(&entity_id).map(|ship| ship.capacitor_gj)
    }

    /// v0.1.6.27 (Prompt 6.8): Buucht `amount_gj` GJ serverautoritaet vom
    /// Capacitor ab (Warp-Eintritts-Abbuchung beim Gate-Pass, ROADMAP 6.8a).
    /// `false`, wenn das Schiff unbekannt ist oder die Ladung nicht
    /// ausreicht - in diesem Fall wird nichts abgebucht (kein Teil-Abzug).
    pub fn spend_capacitor_gj(&mut self, entity_id: EntityId, amount_gj: f32) -> bool {
        match self.ships.get_mut(&entity_id) {
            Some(ship) if ship.capacitor_gj >= amount_gj => {
                ship.capacitor_gj -= amount_gj;
                true
            }
            _ => false,
        }
    }
}
