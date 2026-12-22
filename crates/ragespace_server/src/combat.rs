//! Serverautoritative Kampfschaden-Welt (Prompt 4.2, v0.4.1).
//!
//! Die [`CombatWorld`] ist die **einzige Damage-Autorität** des Servers:
//! Jedes Schiff trägt einen [`ShipCombatState`] (Kaskade Schild ->
//! Panzerung -> Rumpf; Schaden ausschließlich über [`apply_damage`] aus
//! `ragespace_shared::combat`), das deterministische Asteroiden-Startfeld
//! wird pro Tick berggebaut, und bei Zerstörung/Erschöpfung spawnt ein
//! [`Wreck`] (Loot-Container).
//!
//! # Verantwortungen
//! - **Leben & Zerstörung:** [`CombatWorld::ensure_ship`] legt bei
//!   Verbindung volle HP aus der Schiffsvorlage an;
//!   [`CombatWorld::fire_weapons`] rechnet eine Salve montierter
//!   Waffen-Module auf das gesperrte Ziel ab — sinkt der Rumpf auf 0,
//!   verschwindet das Schiff und sein Wrack droppt die IDs der
//!   geborgenen Modul-Slots.
//! - **Bergbau:** [`CombatWorld::start_mining`] /
//!   [`CombatWorld::stop_mining`] schalten den pro Tick wirkenden Abbau
//!   ([`CombatWorld::tick`]); erschöpfte Asteroiden verschwinden und
//!   dropen einen Erz-Container (`contents: ["ore"]`).
//! - **Snapshot-Bausteine:** [`CombatWorld::build_ship_snapshots`],
//!   [`CombatWorld::asteroid_snapshots`] und
//!   [`CombatWorld::wreck_snapshots`] speisen den
//!   `ServerMessage::WorldSnapshot` des Server-Tick-Loops
//!   (`crate::net`).
//!
//! # Determinismus & Entity-IDs
//! Das Asteroiden-Startfeld ist deterministisch (fester Ring um den
//! Nullort, feste Trefferpunkte, IDs aufsteigend). Server-generierte
//! [`EntityId`]s (Asteroiden, Wracks) beginnen bei
//! [`SERVER_ENTITY_ID_BASE`] + 1; renet-Client-IDs sind Millisekunden-
//! Zeitstempel (≈ 1,7 · 10¹²) und kollidieren daher nie damit.
//!
//! # Bewusste v0.4.1-Vereinfachungen (dokumentiert)
//! - Waffen treffen **nur Schiffe** (Asteroiden werden berggebaut);
//!   Bergbau-Laser bauen **nur Asteroiden** ab.
//! - Eine Salve ist ein gleichzeitiger Vernichtungs-Check: alle Waffen
//!   mitreichweite öffnen zusammen; die Zerstörung wird über
//!   [`apply_damage`] genau einmal ausgelöst (das Schiff wird danach
//!   aus der Welt entfernt).
//! - Ein Bergbau-Laser verbraucht seine `capacitor_cost_gj` **einmal
//!   pro Aktivierung** ([`CombatWorld::start_mining`]); der laufende
//!   Betrieb ist bis zur Erschöpfung oder zum Reichweitenverlust
//!   kostenlos.
//! - Zerstörte Schiffe respawnen nicht (kein Inventar/Respawn vor
//!   Prompt 5.2); der Client bleibt verbunden, verliert aber sein
//!   Schiffswelt-Objekt (das Wrack steht als statisches Welt-Objekt —
//!   Einsammeln folgt mit Prompt 5.2).

use std::collections::HashMap;
use std::fmt;

use glam::Vec3;

use ragespace_shared::{
    apply_damage, AsteroidSnapshot, EntityId, GameCatalog, ModuleKind, ModuleTemplate,
    ShipCombatState, ShipFitting, ShipPhysicsState, ShipSnapshot, ShipTemplate, WreckSnapshot,
};

/// Anzahl Asteroiden im deterministischen Startfeld (Prompt 4.2).
pub const DEFAULT_ASTEROID_COUNT: usize = 6;

/// Radius des Asteroiden-Rings in Metern (Startfeld um den Nullort,
/// Ringebene XZ, `y = 0`).
pub const DEFAULT_ASTEROID_RADIUS_M: f32 = 500.0;

/// Maximale Trefferpunkte jedes Asteroiden im Startfeld. Ein
/// `mining_laser_01` (10 Schaden/s) baut einen einzelnen Asteroiden in
/// 6 Sekunden ab.
pub const DEFAULT_ASTEROID_HP: f32 = 60.0;

/// Capacitor-Aufladung pro Sekunde in GJ. Bewusst einfach balanciert:
/// Die 40-GJ-Fregatte lädt in 40 s voll; eine Salve aus drei Lasern
/// (3 × 1,0 GJ) darf damit dauerhaft alle 3 Sekunden öffnen.
pub const CAPACITOR_RECHARGE_GJ_PER_S: f32 = 1.0;

/// Basis für server-generierte [`EntityId`]s (Asteroiden, Wracks).
/// renet-Client-IDs sind Millisekunden-Zeitstempel (≈ 1,7 · 10¹²) —
/// Kollisionen mit dieser aufsteigenden Zählung sind ausgeschlossen.
const SERVER_ENTITY_ID_BASE: EntityId = 1_000_000;

/// Ablehnungsgrund eines Kampf-/Bergbau-Befehls (Prompt 4.2).
///
/// Wird als menschenlesbarer [`fmt::Display`]-Text im `error`-Feld von
/// `ServerMessage::CombatResult` an den Client übermittelt (gleiches
/// Muster wie `ragespace_shared::FittingError`: das Wire-Format trägt
/// keine strukturierten Fehlerdaten).
#[derive(Debug, Clone, PartialEq)]
pub enum CombatError {
    /// Das ausführende Schiff existiert nicht (mehr) — verbindunglos
    /// oder bereits zerstört.
    UnknownShip {
        /// Die Entity-ID des nichtexistenten Schiffes.
        entity_id: EntityId,
    },
    /// Das Ziel existiert nicht (mehr) — zerstört, abgebaut oder
    /// niemals existiert.
    UnknownTarget {
        /// Die Entity-ID des nichtexistenten Zieles.
        entity_id: EntityId,
    },
    /// Das eigene Schiff kann nicht als Ziel erfasst werden.
    SelfLock,
    /// Kein Ziel erfasst — zuvor `ClientMessage::LockTarget` senden.
    NoLock,
    /// Waffen treffen nur Schiffe — das gesperrte Ziel ist ein
    /// Asteroid (der wird mit `StartMining` berggebaut).
    TargetNotShip,
    /// Bergbau braucht ein Asteroid-Ziel — das gesperrte Ziel ist ein
    /// Schiff.
    TargetNotAsteroid,
    /// Im Fitting sind keine Waffen-Module montiert.
    NoWeapons,
    /// Im Fitting ist kein Bergbau-Laser montiert.
    NoMiningLasers,
    /// Ziel außer Reichweite aller passenden Module.
    OutOfRange {
        /// Tatsächliche Entfernung in Metern.
        distance_m: f32,
        /// Größte Reichweite der montierten (passenden) Module in Metern.
        range_m: f32,
    },
    /// Die Capacitor-Restladung reicht nicht für die Salve.
    CapacitorEmpty {
        /// Für die Salve benötigte Ladung in GJ.
        needed_gj: f32,
        /// Tatsächlich verfügbare Ladung in GJ.
        available_gj: f32,
    },
}

impl fmt::Display for CombatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownShip { entity_id } => {
                write!(f, "Schiff {entity_id} existiert nicht (mehr)")
            }
            Self::UnknownTarget { entity_id } => {
                write!(f, "Ziel {entity_id} existiert nicht (mehr)")
            }
            Self::SelfLock => write!(f, "Das eigene Schiff kann nicht als Ziel erfasst werden"),
            Self::NoLock => write!(f, "Kein Ziel erfasst — zuerst LockTarget senden"),
            Self::TargetNotShip => write!(
                f,
                "Waffen treffen nur Schiffe — Asteroiden werden mit StartMining abgebaut"
            ),
            Self::TargetNotAsteroid => write!(
                f,
                "StartMining braucht ein Asteroid-Ziel — das gesperrte Ziel ist ein Schiff"
            ),
            Self::NoWeapons => write!(f, "Keine Waffen-Module montiert"),
            Self::NoMiningLasers => write!(f, "Kein Bergbau-Laser montiert"),
            Self::OutOfRange { distance_m, range_m } => {
                write!(f, "Ziel außer Reichweite ({distance_m:.0} m > {range_m:.0} m)")
            }
            Self::CapacitorEmpty {
                needed_gj,
                available_gj,
            } => write!(
                f,
                "Capacitor-Restladung zu gering ({needed_gj:.1} GJ nötig, \
                 {available_gj:.1} GJ verfügbar)"
            ),
        }
    }
}
/// Gefechts-Zustand eines Schiffes (Prompt 4.2).
///
/// Trägt den [`ShipCombatState`] (HP-Kaskade), den aktuellen
/// Ziel-Lock (`ClientMessage::LockTarget`), das Bergbau-Flag
/// (`ClientMessage::StartMining`; wirkt pro Tick über
/// [`CombatWorld::tick`]), das effektive Fitting (Waffen-/Bergbau-Module
/// werden per ID im Katalog nachgeschlagen) sowie den aufladbaren
/// Capacitor.
#[derive(Debug, Clone)]
pub struct ShipCombat {
    /// HP-Kaskade (Schild -> Panzerung -> Rumpf); Schaden ausschließlich
    /// über [`apply_damage`].
    pub damage: ShipCombatState,
    /// Derzeit gesperrtes Ziel (Schiff oder Asteroid); `None` = kein Lock.
    pub target: Option<EntityId>,
    /// Bergbau aktiv: [`CombatWorld::tick`] schadet pro Sekunde am
    /// gesperrten Asteroiden. Stoppt automatisch bei Erschöpfung oder
    /// Reichweitenverlust.
    pub mining: bool,
    /// Effektives Fitting (Modul-IDs je Slot); Waffen und Bergbau-Laser
    /// werden per ID im [`GameCatalog`] nachgeschlagen.
    pub fitting: ShipFitting,
    /// Aktuelle Capacitor-Ladung in GJ.
    pub capacitor_gj: f32,
    /// Maximale Capacitor-Ladung in GJ — Obergrenze der Aufladung.
    pub capacitor_max_gj: f32,
}

/// Ein Asteroid des deterministischen Startfelds (Prompt 4.2).
#[derive(Debug, Clone)]
pub struct Asteroid {
    /// Server-generierte Entity-ID (ab `SERVER_ENTITY_ID_BASE` + 1).
    pub entity_id: EntityId,
    /// Welt-Position in Metern.
    pub position: Vec3,
    /// Aktuelle Trefferpunkte; bei `<= 0.0` erschöpft.
    pub hp: f32,
    /// Maximale Trefferpunkte (Snapshot-Feld für die Client-HP-Anzeige).
    pub max_hp: f32,
}

/// Wrack-/Loot-Container (Prompt 4.2) — statisches Welt-Objekt.
///
/// Ein zerstörtes Schiff droppt seine montierten Modul-IDs, ein
/// erschöpfter Asteroid `"ore"`. Das Einsammeln folgt mit Prompt 5.2.
#[derive(Debug, Clone)]
pub struct Wreck {
    /// Server-generierte Entity-ID (ab `SERVER_ENTITY_ID_BASE` + 1).
    pub entity_id: EntityId,
    /// Welt-Position der Zerstörung/Erschöpfung in Metern.
    pub position: Vec3,
    /// Beute-Inhalt: Modul-IDs (Schiff) oder `"ore"` (Asteroid).
    pub contents: Vec<String>,
}

/// Erfolgsbericht von [`CombatWorld::fire_weapons`] (Prompt 4.2).
#[derive(Debug, Clone, PartialEq)]
pub struct FireReport {
    /// Gesamtschaden der Salve (alle drei Schichten gezählt).
    pub total_damage: f32,
    /// Entity-ID des zerstörten Ziels — `None`, wenn es überlebte.
    pub destroyed: Option<EntityId>,
}

/// Tick-Bericht von [`CombatWorld::tick`] (Prompt 4.2) — reine
/// Telemetrie fürs Logging; das Wire-Format trägt ihn nicht.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TickReport {
    /// In diesem Tick erschöpfte Asteroiden (Entity-IDs, in
    /// Verarbeitungsreihenfolge).
    pub depleted_asteroids: Vec<EntityId>,
    /// Anzahl neu gespawnter Wracks (Schiffs- oder Erz-Container).
    pub wrecks_spawned: u32,
}

/// Die serverautoritative Kampfschaden-Welt (Prompt 4.2, v0.4.1).
///
/// Verwaltet pro Schiff den [`ShipCombat`]-Zustand (HP-Kaskade,
/// Ziel-Lock, Bergbau-Flag, Fitting, Capacitor), die Asteroiden des
/// deterministischen Startfelds und die gespawnten Wracks/Loot-Container.
/// Alle Änderungen laufen ausschließlich über diese Methoden —
/// `crate::net` ist die einzige Stelle, die sie aufruft.
///
/// ## Determinismus & Entity-IDs
/// Server-generierte IDs (Asteroiden, Wracks) zählen aufsteigend ab
/// [`SERVER_ENTITY_ID_BASE`] + 1; renet-Client-IDs sind Millisekunden-
/// Zeitstempel (≈ 1,7 · 10¹²) — eine Kollision ist praktisch
/// ausgeschlossen. Die Listen bewahren die Spawn-Reihenfolge
/// (= ID-Reihenfolge); die Snapshot-Bausteine sortieren zusätzlich.
#[derive(Debug, Clone)]
pub struct CombatWorld {
    /// Kampfstände pro Schiff (Schlüssel: Entity-ID = renet-Client-ID).
    ships: HashMap<EntityId, ShipCombat>,
    /// Alle existierenden Asteroiden (Spawn-Reihenfolge = ID-Reihenfolge).
    asteroids: Vec<Asteroid>,
    /// Alle existierenden Wracks/Loot-Container (Spawn-Reihenfolge).
    wrecks: Vec<Wreck>,
    /// Zerstörte Schiffe, deren Weltenobjekt `crate::net` noch
    /// entfernen muss (Physik-/Vorlagen-Zustand); wird von
    /// [`CombatWorld::take_destroyed_ships`] geleert.
    pending_removals: Vec<EntityId>,
    /// Zähler für server-generierte Entity-IDs (aufsteigend ab
    /// [`SERVER_ENTITY_ID_BASE`] + 1).
    next_server_entity: EntityId,
}

impl Default for CombatWorld {
    fn default() -> Self {
        Self::new()
    }
}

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
        }
    }

    /// Wie [`CombatWorld::new`], aber mit dem deterministischen
    /// Default-Asteroidenfeld: [`DEFAULT_ASTEROID_COUNT`] Asteroiden in
    /// einem Ring um den Nullort (Radius [`DEFAULT_ASTEROID_RADIUS_M`],
    /// XZ-Ebene, Start bei +X, gleichmäßige Winkelschritte, `y = 0`),
    /// alle mit [`DEFAULT_ASTEROID_HP`] Trefferpunkten. Nutzt
    /// `crate::net::run` beim Serverstart.
    #[must_use]
    pub fn with_default_asteroid_field() -> Self {
        let mut world = Self::new();
        let count = DEFAULT_ASTEROID_COUNT as f32;
        for index in 0..DEFAULT_ASTEROID_COUNT {
            // Deterministische Ring-Position: gleichmäßige Winkelschritte,
            // Start bei +X-Achse (Winkel 0), Y-Ebene = 0.
            let angle = index as f32 * (std::f32::consts::TAU / count);
            let position = Vec3::new(
                DEFAULT_ASTEROID_RADIUS_M * angle.cos(),
                0.0,
                DEFAULT_ASTEROID_RADIUS_M * angle.sin(),
            );
            world.spawn_asteroid(position, DEFAULT_ASTEROID_HP);
        }
        world
    }

    /// Spawnt einen Asteroiden mit `max_hp` Trefferpunkten an `position`
    /// und gibt die server-generierte Entity-ID zurück (aufsteigend ab
    /// [`SERVER_ENTITY_ID_BASE`] + 1 — deterministisch und kollisionsfrei
    /// zu renet-Client-IDs).
    pub fn spawn_asteroid(&mut self, position: Vec3, max_hp: f32) -> EntityId {
        let entity_id = self.next_server_entity;
        self.next_server_entity += 1;
        self.asteroids.push(Asteroid {
            entity_id,
            position,
            hp: max_hp.max(0.0),
            max_hp: max_hp.max(0.0),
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
    /// Bergbau und mit vollem Capacitor. Ein bestehender Eintrag bleibt
    /// **unverändert** (Reconnect = neue renet-Client-ID; ein zerstörtes
    /// Schiff wird erst nach einem Respawn neu registriert).
    pub fn ensure_ship(&mut self, entity_id: EntityId, template: &ShipTemplate) {
        self.ships.entry(entity_id).or_insert_with(|| ShipCombat {
            damage: ShipCombatState::from_template(template),
            target: None,
            mining: false,
            // Leeres Fitting: der Client meldet seine Module erst per
            // `UpdateFitting` (Prompt 4.1) — bis dahin fitting-frei.
            fitting: ShipFitting::default(),
            capacitor_gj: template.capacitor_gj,
            capacitor_max_gj: template.capacitor_gj,
        });
    }

    /// Entfernt ein Schiff komplett (Disconnect in `crate::net`):
    /// Kampfstand, Ziel-Lock und Bergbau-Flag verschwinden. Unbekannte
    /// IDs sind ein No-op (Wracks bleiben als Welt-Objekte stehen).
    pub fn remove_ship(&mut self, entity_id: EntityId) {
        self.ships.remove(&entity_id);
    }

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
    /// Hilfsfunktion; IDs aufsteigend ab [`SERVER_ENTITY_ID_BASE`] + 1).
    fn spawn_wreck(&mut self, position: Vec3, contents: Vec<String>) -> EntityId {
        let entity_id = self.next_server_entity;
        self.next_server_entity += 1;
        self.wrecks.push(Wreck {
            entity_id,
            position,
            contents,
        });
        entity_id
    }

    /// Feuert eine Salve: alle montierten [`ModuleKind::Weapon`]-Module
    /// schießen gleichzeitig auf das gesperrte Ziel.
    ///
    /// Prüfreihenfolge (deterministisch, dokumentiert):
    /// 1. ausführendes Schiff existiert (sonst
    ///    [`CombatError::UnknownShip`]),
    /// 2. Ziel-Lock vorhanden (sonst [`CombatError::NoLock`]),
    /// 3. Ziel ist ein existierendes, LEBENDES Schiff — ein Asteroid
    ///    liefert [`CombatError::TargetNotShip`], ein fehlendes/toodes
    ///    Ziel [`CombatError::UnknownTarget`],
    /// 4. Waffen-Module montiert (sonst [`CombatError::NoWeapons`]),
    /// 5. Reichweite: nur Module mit `distance <= range_m` feuern;
    ///    trifft es Keins, gibt es [`CombatError::OutOfRange`] (mit der
    ///    größten montierten Reichweite im Fehler),
    /// 6. Capacitor: die Summe der `capacitor_cost_gj` der FEUERNDEN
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
        positions: &HashMap<EntityId, Vec3>,
        catalog: &GameCatalog,
    ) -> Result<FireReport, CombatError> {
        // 1) Ausführendes Schiff muss existieren.
        if !self.ships.contains_key(&shooter) {
            return Err(CombatError::UnknownShip { entity_id: shooter });
        }
        // 2) Ziel-Lock vorhanden?
        let target = self
            .ships
            .get(&shooter)
            .and_then(|ship| ship.target)
            .ok_or(CombatError::NoLock)?;
        // 3) Ziel-Kategorie: Waffen treffen ausschließlich Schiffe.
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
        // 4) Waffen-Module in deterministischer Slot-Reihenfolge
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
        // 5) Reichweite: Zielentfernung (Positionen aus dem letzten
        //    Physik-Schritt) gegen die Reichweite jedes Moduls.
        let shooter_pos = positions.get(&shooter).copied().unwrap_or(Vec3::ZERO);
        let target_pos = positions.get(&target).copied().unwrap_or(Vec3::ZERO);
        let distance_m = (target_pos - shooter_pos).length();
        let max_range_m = weapons
            .iter()
            .map(|module| module.range_m)
            .fold(f32::MIN, f32::max);
        let firing: Vec<&ModuleTemplate> = weapons
            .iter()
            .copied()
            .filter(|module| distance_m <= module.range_m)
            .collect();
        if firing.is_empty() {
            return Err(CombatError::OutOfRange {
                distance_m,
                range_m: max_range_m,
            });
        }
        let total_damage: f32 = firing.iter().map(|module| module.damage).sum();
        let capacitor_cost_gj: f32 = firing
            .iter()
            .map(|module| module.capacitor_cost_gj)
            .sum();
        // 6) Capacitor-Restladung (einmalige Abbuchung pro Aktivierung).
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
            let wreck_position = positions.get(&target).copied().unwrap_or(Vec3::ZERO);
            let contents = self
                .ships
                .get(&target)
                .map(|ship| fitting_module_ids(&ship.fitting))
                .unwrap_or_default();
            self.spawn_wreck(wreck_position, contents);
            self.ships.remove(&target);
            self.pending_removals.push(target);
        }
        Ok(FireReport {
            total_damage,
            destroyed: destroyed.then_some(target),
        })
    }

    /// Startet den Bergbau auf das gesperrte Asteroid-Ziel
    /// (`ClientMessage::StartMining`).
    ///
    /// Prüfreihenfolge (deterministisch):
    /// 1. ausführendes Schiff existiert (sonst
    ///    [`CombatError::UnknownShip`]),
    /// 2. Ziel-Lock vorhanden (sonst [`CombatError::NoLock`]),
    /// 3. gesperrtes Ziel ist ein Asteroid (ein Schiff liefert
    ///    [`CombatError::TargetNotAsteroid`], ein fehlendes Ziel
    ///    [`CombatError::UnknownTarget`]),
    /// 4. Bergbau-Laser montiert (sonst [`CombatError::NoMiningLasers`]),
    /// 5. Reichweite (sonst [`CombatError::OutOfRange`]),
    /// 6. Capacitor-Restladung für die einmalige Aktivierungs-Kosten-
    ///    summe (sonst [`CombatError::CapacitorEmpty`]).
    ///
    /// Bei Erfolg wird das `mining`-Flag gesetzt; [`CombatWorld::tick`]
    /// baut pro Tick mit der Summe der `damage`-Werte ab, bis der
    /// Asteroid erschöpft ist (dann spawnt er einen Erz-Container) oder
    /// die Reichweite verloren geht (beides: Auto-Stop, Lock bleibt).
    pub fn start_mining(
        &mut self,
        shooter: EntityId,
        positions: &HashMap<EntityId, Vec3>,
        catalog: &GameCatalog,
    ) -> Result<(), CombatError> {
        // 1) Ausführendes Schiff muss existieren.
        if !self.ships.contains_key(&shooter) {
            return Err(CombatError::UnknownShip { entity_id: shooter });
        }
        // 2) Ziel-Lock vorhanden?
        let target = self
            .ships
            .get(&shooter)
            .and_then(|ship| ship.target)
            .ok_or(CombatError::NoLock)?;
        // 3) Ziel muss ein existierender Asteroid sein.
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
        // 4) Bergbau-Laser in deterministischer Slot-Reihenfolge.
        let lasers: Vec<&ModuleTemplate> = {
            let Some(ship) = self.ships.get(&shooter) else {
                return Err(CombatError::UnknownShip { entity_id: shooter });
            };
            fitted_modules(&ship.fitting, catalog, ModuleKind::Mining)
        };
        if lasers.is_empty() {
            return Err(CombatError::NoMiningLasers);
        }
        // 5) Reichweite: Distanz Schiff -> Asteroid gegen die größte
        //    montierte Reichweite.
        let shooter_pos = positions.get(&shooter).copied().unwrap_or(Vec3::ZERO);
        let distance_m = (asteroid_position - shooter_pos).length();
        let max_range_m = lasers
            .iter()
            .map(|module| module.range_m)
            .fold(f32::MIN, f32::max);
        if distance_m > max_range_m {
            return Err(CombatError::OutOfRange {
                distance_m,
                range_m: max_range_m,
            });
        }
        // 6) Capacitor: einmalige Aktivierungs-Kosten (Summe der
        //    capacitor_cost_gj aller Bergbau-Laser).
        let activation_cost_gj: f32 = lasers
            .iter()
            .map(|module| module.capacitor_cost_gj)
            .sum();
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

    /// Tickt die Kampfschaden-Welt um `dt` Sekunden weiter — aufrufbar
    /// pro Server-Tick aus `crate::net` (Schritt 4c):
    ///
    /// 1. **Capacitor-Aufladung:** jedes Schiff lädt mit
    ///    [`CAPACITOR_RECHARGE_GJ_PER_S`] GJ/s, gedeckelt bei
    ///    `capacitor_max_gj`.
    /// 2. **Bergbau:** jedes Schiff mit aktivem `mining`-Flag und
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
        positions: &HashMap<EntityId, Vec3>,
        catalog: &GameCatalog,
    ) -> TickReport {
        let mut report = TickReport::default();
        // Defensiv: leere/negative Deltas ändern nichts.
        if dt <= 0.0 {
            return report;
        }

        // 1) Capacitor-Aufladung aller Schiffe (gedeckelt).
        for ship in self.ships.values_mut() {
            ship.capacitor_gj = (ship.capacitor_gj + CAPACITOR_RECHARGE_GJ_PER_S * dt)
                .min(ship.capacitor_max_gj);
        }

        // 2a) Abbau-Plan deterministisch sammeln (Miner aufsteigend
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
            let shooter_pos = positions.get(&miner_id).copied().unwrap_or(Vec3::ZERO);
            let distance_m = (asteroid.position - shooter_pos).length();
            if lasers.is_empty() || distance_m > max_range_m {
                // Keine Laser mehr montiert oder Reichweite verloren.
                auto_stop.push(miner_id);
                continue;
            }
            let mining_dps: f32 = lasers.iter().map(|module| module.damage).sum();
            mining_plan.push((target, mining_dps));
        }

        // 2b) Abbau-Schaden anwenden (Plan-Reihenfolge = Miner-ID-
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

        // 2c) Auto-Stops anwenden.
        for miner_id in auto_stop {
            if let Some(ship) = self.ships.get_mut(&miner_id) {
                ship.mining = false;
            }
        }

        // 2d) Erschöpfte Asteroiden entfernen + Erz-Container spawnen.
        let depleted: Vec<(EntityId, Vec3)> = self
            .asteroids
            .iter()
            .filter(|asteroid| asteroid.hp <= 0.0)
            .map(|asteroid| (asteroid.entity_id, asteroid.position))
            .collect();
        if !depleted.is_empty() {
            self.asteroids.retain(|asteroid| asteroid.hp > 0.0);
            for &(asteroid_id, position) in &depleted {
                self.spawn_wreck(position, vec!["ore".to_string()]);
                report.depleted_asteroids.push(asteroid_id);
                report.wrecks_spawned += 1;
            }
            // Miner, deren Ziel erschöpft ist: Auto-Stop (Lock bleibt).
            for ship in self.ships.values_mut() {
                if ship.mining
                    && ship
                        .target
                        .is_some_and(|target| depleted.iter().any(|&(id, _)| id == target))
                {
                    ship.mining = false;
                }
            }
        }
        report
    }

    /// Baut die [`ShipSnapshot`]-Liste für den Welt-Snapshot: ein Eintrag
    /// pro in `ship_states` vorhandenem UND in der Kampfschaden-Welt
    /// registriertem Schiff, mit der HP-Kaskade aus [`ShipCombat::damage`]
    /// und den Maximalwerten aus `base_template` (v0.4.1: ein
    /// Schiffstyp — alle Schiffe nutzen die Startschiff-Vorlage).
    /// Deterministisch: aufsteigend sortiert nach [`EntityId`].
    #[must_use]
    pub fn build_ship_snapshots(
        &self,
        ship_states: &HashMap<EntityId, ShipPhysicsState>,
        base_template: &ShipTemplate,
    ) -> Vec<ShipSnapshot> {
        let mut snapshots: Vec<ShipSnapshot> = ship_states
            .iter()
            .filter_map(|(entity_id, state)| {
                let combat = self.ships.get(entity_id)?;
                Some(ShipSnapshot {
                    entity_id: *entity_id,
                    ship_template_id: base_template.id.clone(),
                    position: state.position,
                    rotation: state.rotation,
                    velocity: state.velocity,
                    shield_hp: combat.damage.shield_hp,
                    max_shield_hp: base_template.max_shield_hp,
                    armor_hp: combat.damage.armor_hp,
                    max_armor_hp: base_template.max_armor_hp,
                    hull_hp: combat.damage.hull_hp,
                    max_hull_hp: base_template.max_hull_hp,
                })
            })
            .collect();
        snapshots.sort_by_key(|ship| ship.entity_id);
        snapshots
    }

    /// Baut die [`AsteroidSnapshot`]-Liste (deterministisch: Spawn-
    /// Reihenfolge = ID-Reihenfolge; defensiv noch einmal nach
    /// [`EntityId`] sortiert).
    #[must_use]
    pub fn asteroid_snapshots(&self) -> Vec<AsteroidSnapshot> {
        let mut snapshots: Vec<AsteroidSnapshot> = self
            .asteroids
            .iter()
            .map(|asteroid| AsteroidSnapshot {
                entity_id: asteroid.entity_id,
                position: asteroid.position,
                hp: asteroid.hp,
                max_hp: asteroid.max_hp,
            })
            .collect();
        snapshots.sort_by_key(|asteroid| asteroid.entity_id);
        snapshots
    }

    /// Baut die [`WreckSnapshot`]-Liste (deterministisch: aufsteigend
    /// sortiert nach [`EntityId`]).
    #[must_use]
    pub fn wreck_snapshots(&self) -> Vec<WreckSnapshot> {
        let mut snapshots: Vec<WreckSnapshot> = self
            .wrecks
            .iter()
            .map(|wreck| WreckSnapshot {
                entity_id: wreck.entity_id,
                position: wreck.position,
                contents: wreck.contents.clone(),
            })
            .collect();
        snapshots.sort_by_key(|wreck| wreck.entity_id);
        snapshots
    }
}

/// Sammelt die Modul-Vorlagen aller belegten Slots in
/// deterministischer Reihenfolge (High, Mid, Low; pro Kategorie
/// aufsteigender Slot-Index) und filtert nach `kind`. Unbekannte
/// Modul-IDs werden defensiv übersprungen (Fittings werden beim
/// Update serverautoritär validiert, siehe Prompt 4.1).
fn fitted_modules<'a>(
    fitting: &ShipFitting,
    catalog: &'a GameCatalog,
    kind: ModuleKind,
) -> Vec<&'a ModuleTemplate> {
    fitting
        .high
        .iter()
        .chain(fitting.mid.iter())
        .chain(fitting.low.iter())
        .filter_map(|slot| slot.as_deref())
        .filter_map(|module_id| catalog.module(module_id))
        .filter(|module| module.module_kind == kind)
        .collect()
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Echtes Startschiff aus `assets_data/` (CWD-unabhängig über
    /// `CARGO_MANIFEST_DIR`) — gleicher Pfad wie in `crate::net`.
    fn test_ship_template() -> ShipTemplate {
        ShipTemplate::load_from_file(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets_data/ships/frigate_01.ron"
        ))
        .expect("assets_data/ships/frigate_01.ron muss parsebar sein")
    }

    /// Echter Katalog aus `assets_data/` (frigate_01 + laser_01 +
    /// mining_laser_01) — CWD-unabhängig, gleicher Pfad wie in
    /// `crate::net`.
    fn test_catalog() -> GameCatalog {
        GameCatalog::load_from_dir(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets_data"
        ))
        .expect("assets_data/ muss parsebar sein")
    }

    /// Fitting mit drei Lasern (`laser_01`: 25 Schaden, 3000 m,
    /// 1,0 GJ) in den High-Slots.
    fn drei_laser() -> ShipFitting {
        ShipFitting {
            high: vec![
                Some("laser_01".to_string()),
                Some("laser_01".to_string()),
                Some("laser_01".to_string()),
            ],
            ..Default::default()
        }
    }

    /// Fitting mit einem Bergbau-Laser (`mining_laser_01`: 10
    /// Schaden/s, 1500 m, 0,5 GJ) in einen Mid-Slot.
    fn ein_mining_laser() -> ShipFitting {
        ShipFitting {
            mid: vec![Some("mining_laser_01".to_string())],
            ..Default::default()
        }
    }

    /// Zwei testinterne Schiff-IDs (renet-Client-IDs sind
    /// Millisekunden-Zeitstempel; die konkreten Werte sind egal).
    const SCHUTZE: EntityId = 1_700_000_000_001;
    const ZIEL: EntityId = 1_700_000_000_002;

    #[test]
    fn default_asteroid_field_ist_deterministisch() {
        let world = CombatWorld::with_default_asteroid_field();
        assert_eq!(world.asteroid_count(), DEFAULT_ASTEROID_COUNT);
        let snapshots = world.asteroid_snapshots();
        // IDs aufsteigend ab SERVER_ENTITY_ID_BASE + 1 …
        let ids: Vec<EntityId> = snapshots.iter().map(|a| a.entity_id).collect();
        let mut sorted = ids.clone();
        sorted.sort_unstable();
        assert_eq!(ids, sorted);
        assert_eq!(ids.first(), Some(&(SERVER_ENTITY_ID_BASE + 1)));
        // … alle mit vollen HP …
        for asteroid in &snapshots {
            assert_eq!(asteroid.hp, DEFAULT_ASTEROID_HP);
            assert_eq!(asteroid.max_hp, DEFAULT_ASTEROID_HP);
            // … und im Ring (Radius, Y-Ebene = 0).
            let radius = (asteroid.position.x * asteroid.position.x
                + asteroid.position.z * asteroid.position.z)
                .sqrt();
            assert!((radius - DEFAULT_ASTEROID_RADIUS_M).abs() < 1e-2);
            assert_eq!(asteroid.position.y, 0.0);
        }
        // Determinismus: ein zweiter Aufbau liefert identische Listen.
        let world2 = CombatWorld::with_default_asteroid_field();
        assert_eq!(world.asteroid_snapshots(), world2.asteroid_snapshots());
    }

    #[test]
    fn ensure_ship_legt_volle_hp_an_und_ist_idempotent() {
        let template = test_ship_template();
        let mut world = CombatWorld::new();
        world.ensure_ship(SCHUTZE, &template);
        let states: HashMap<EntityId, ShipPhysicsState> =
            HashMap::from([(SCHUTZE, ShipPhysicsState::new())]);
        let snapshots = world.build_ship_snapshots(&states, &template);
        assert_eq!(snapshots.len(), 1);
        let ship = &snapshots[0];
        assert_eq!(ship.shield_hp, template.max_shield_hp);
        assert_eq!(ship.armor_hp, template.max_armor_hp);
        assert_eq!(ship.hull_hp, template.max_hull_hp);
        // Idempotent: ein zweiter ensure_ship ändert nichts.
        world.ensure_ship(SCHUTZE, &template);
        assert_eq!(world.ship_count(), 1);
        // remove_ship entfernt den Kampfstand komplett (No-op danach).
        world.remove_ship(SCHUTZE);
        assert_eq!(world.ship_count(), 0);
        world.remove_ship(SCHUTZE);
    }

    #[test]
    fn lock_target_validiert_existenz_und_selbstlock() {
        let template = test_ship_template();
        let mut world = CombatWorld::with_default_asteroid_field();
        world.ensure_ship(SCHUTZE, &template);
        world.ensure_ship(ZIEL, &template);
        // Selbst-Lock abgelehnt …
        assert_eq!(
            world.lock_target(SCHUTZE, SCHUTZE),
            Err(CombatError::SelfLock)
        );
        // Unbekanntes Ziel abgelehnt …
        assert_eq!(
            world.lock_target(SCHUTZE, 999),
            Err(CombatError::UnknownTarget { entity_id: 999 })
        );
        // Unbekanntes ausführendes Schiff abgelehnt …
        assert_eq!(
            world.lock_target(42, ZIEL),
            Err(CombatError::UnknownShip { entity_id: 42 })
        );
        // Gültige Locks: Schiff UND Asteroid …
        assert_eq!(world.lock_target(SCHUTZE, ZIEL), Ok(()));
        let asteroid_id = world.asteroid_snapshots()[0].entity_id;
        assert_eq!(world.lock_target(SCHUTZE, asteroid_id), Ok(()));
    }

    /// ROADMAP-Szenario (Prompt 4.2): „Schiff A zerstört Schiff B —
    /// Wrack spawnt". Drei `laser_01` (3 × 25 Schaden, 3 GJ Salve)
    /// feuern wiederholt auf eine Fregatte (400/600/800 HP = 1800
    /// Gesamthp): nach 24 Salven (1800 Schaden; Capacitor 40 GJ +
    /// Nachladen via `tick`) ist B zerstört — Wrack mit B's 3
    /// Modul-IDs, B verschwindet aus der Welt, `take_destroyed_ships`
    /// meldet die ID.
    #[test]
    fn schiff_zerstoerung_spawnt_wrack_mit_modul_loot() {
        let template = test_ship_template();
        let catalog = test_catalog();
        let positions = HashMap::from([
            (SCHUTZE, Vec3::ZERO),
            (ZIEL, Vec3::new(100.0, 0.0, 0.0)),
        ]);
        let mut world = CombatWorld::new();
        world.ensure_ship(SCHUTZE, &template);
        world.ensure_ship(ZIEL, &template);
        // Schütze UND Ziel tragen je 3 Laser: der Schütze feuert sie,
        // die Module des ZIELS werden als Wrack-Loot erwartet.
        world.set_fitting(SCHUTZE, drei_laser());
        world.set_fitting(ZIEL, drei_laser());
        assert_eq!(world.lock_target(SCHUTZE, ZIEL), Ok(()));

        // Gesamtschaden 3 × 25 = 75 pro Salve; 1800 Gesamthp =>
        // genau 24 Salven. Der 40-GJ-Capacitor reicht für 13 Salven
        // am Stück; danach 3 s aufladen (1 GJ/s => 3 GJ) und weiter.
        let mut salvos = 0_u32;
        let report = loop {
            match world.fire_weapons(SCHUTZE, &positions, &catalog) {
                Ok(report) => {
                    salvos += 1;
                    assert_eq!(report.total_damage, 75.0);
                    if report.destroyed.is_some() {
                        break report;
                    }
                }
                Err(CombatError::CapacitorEmpty { .. }) => {
                    world.tick(3.0, &positions, &catalog);
                }
                Err(other) => panic!("Unerwarteter Fehler: {other:?}"),
            }
            assert!(salvos < 100, "Zerstörung darf nicht ewig dauern");
        };
        assert_eq!(report.destroyed, Some(ZIEL));
        assert_eq!(salvos, 24);

        // Wrack: genau 1 Stück an Ziel-Position, Inhalt = die 3 am
        // ZIEL montierten Modul-IDs (Loot-Platzhalter bis Prompt 5.2).
        assert_eq!(world.wreck_count(), 1);
        let wrecks = world.wreck_snapshots();
        assert_eq!(wrecks.len(), 1);
        assert_eq!(wrecks[0].position, Vec3::new(100.0, 0.0, 0.0));
        assert_eq!(
            wrecks[0].contents,
            vec!["laser_01".to_string(); 3]
        );

        // Zerstörtes Schiff verlässt die Kampfschaden-Welt …
        assert_eq!(world.ship_count(), 1); // nur noch der Schütze
        let ship_states: HashMap<EntityId, ShipPhysicsState> = HashMap::from([
            (SCHUTZE, ShipPhysicsState::new()),
            (ZIEL, ShipPhysicsState::new()),
        ]);
        let remaining = world.build_ship_snapshots(&ship_states, &template);
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].entity_id, SCHUTZE);
        // … und wird an crate::net gemeldet (einmalig).
        assert_eq!(world.take_destroyed_ships(), vec![ZIEL]);
        assert!(world.take_destroyed_ships().is_empty());
    }

    #[test]
    fn schadens_kaskade_schild_panzerung_rumpf() {
        let template = test_ship_template();
        let catalog = test_catalog();
        let positions = HashMap::from([
            (SCHUTZE, Vec3::ZERO),
            (ZIEL, Vec3::new(50.0, 0.0, 0.0)),
        ]);
        let mut world = CombatWorld::new();
        world.ensure_ship(SCHUTZE, &template);
        world.ensure_ship(ZIEL, &template);
        world.set_fitting(SCHUTZE, drei_laser());
        world.lock_target(SCHUTZE, ZIEL).expect("Lock muss gelingen");

        let report = world
            .fire_weapons(SCHUTZE, &positions, &catalog)
            .expect("Salve muss feuern");
        assert_eq!(report.total_damage, 75.0);
        assert_eq!(report.destroyed, None);
        // 75 Schaden trifft nur den Schild (400 HP): 400 -> 325.
        let ziel = &world.ships[&ZIEL];
        assert_eq!(ziel.damage.shield_hp, template.max_shield_hp - 75.0);
        assert_eq!(ziel.damage.armor_hp, template.max_armor_hp);
        assert_eq!(ziel.damage.hull_hp, template.max_hull_hp);
        // Capacitor: 3 × 1,0 GJ einmalig abgebucht.
        assert_eq!(
            world.ships[&SCHUTZE].capacitor_gj,
            template.capacitor_gj - 3.0
        );
    }

    #[test]
    fn zerstoerung_feuert_genau_einmal() {
        // Ziel mit leerem Schild/Panzerung und 50 Rumpf-HP: eine
        // Salve (75 Schaden) zerstört — Überkill „rieselt" bis zum
        // Null-Rumpf (Clamping, siehe ragespace_shared::combat).
        let template = test_ship_template();
        let catalog = test_catalog();
        let positions = HashMap::from([(SCHUTZE, Vec3::ZERO), (ZIEL, Vec3::X * 10.0)]);
        let mut world = CombatWorld::new();
        world.ensure_ship(SCHUTZE, &template);
        world.ensure_ship(ZIEL, &template);
        world.set_fitting(SCHUTZE, drei_laser());
        world.lock_target(SCHUTZE, ZIEL).expect("Lock muss gelingen");
        {
            let ziel = world.ships.get_mut(&ZIEL).expect("Ziel muss existieren");
            ziel.damage.shield_hp = 0.0;
            ziel.damage.armor_hp = 0.0;
            ziel.damage.hull_hp = 50.0;
        }
        let report = world
            .fire_weapons(SCHUTZE, &positions, &catalog)
            .expect("Salve muss feuern");
        assert_eq!(report.destroyed, Some(ZIEL));
        assert_eq!(world.wreck_count(), 1);
        // Zweite Salve auf denselben (jetzt toten) Lock: das Ziel
        // existiert nicht mehr -> UnknownTarget, kein Doppel-Drop.
        assert_eq!(
            world.fire_weapons(SCHUTZE, &positions, &catalog),
            Err(CombatError::UnknownTarget { entity_id: ZIEL })
        );
        assert_eq!(world.wreck_count(), 1); // kein zweites Wrack
    }

    #[test]
    fn fire_weapons_fehlerpfade() {
        let template = test_ship_template();
        let catalog = test_catalog();
        let mut world = CombatWorld::with_default_asteroid_field();
        world.ensure_ship(SCHUTZE, &template);
        world.ensure_ship(ZIEL, &template);
        world.set_fitting(SCHUTZE, drei_laser());

        // Unbekanntes ausführendes Schiff.
        assert_eq!(
            world.fire_weapons(42, &HashMap::new(), &catalog),
            Err(CombatError::UnknownShip { entity_id: 42 })
        );
        // Kein Ziel-Lock.
        assert_eq!(
            world.fire_weapons(SCHUTZE, &HashMap::new(), &catalog),
            Err(CombatError::NoLock)
        );
        // Lock auf einen Asteroiden: Waffen treffen nur Schiffe.
        let asteroid_id = world.asteroid_snapshots()[0].entity_id;
        world
            .lock_target(SCHUTZE, asteroid_id)
            .expect("Asteroid-Lock muss gelingen");
        assert_eq!(
            world.fire_weapons(SCHUTZE, &HashMap::new(), &catalog),
            Err(CombatError::TargetNotShip)
        );
        // Ziel außer Reichweite (5000 m > 3000 m).
        let positions = HashMap::from([
            (SCHUTZE, Vec3::ZERO),
            (ZIEL, Vec3::new(5000.0, 0.0, 0.0)),
        ]);
        world
            .lock_target(SCHUTZE, ZIEL)
            .expect("Schiff-Lock muss gelingen");
        assert_eq!(
            world.fire_weapons(SCHUTZE, &positions, &catalog),
            Err(CombatError::OutOfRange {
                distance_m: 5000.0,
                range_m: 3000.0
            })
        );
        // Im Reichweite, aber Capacitor leer.
        let positions = HashMap::from([
            (SCHUTZE, Vec3::ZERO),
            (ZIEL, Vec3::new(100.0, 0.0, 0.0)),
        ]);
        world
            .ships
            .get_mut(&SCHUTZE)
            .expect("Schütze muss existieren")
            .capacitor_gj = 0.0;
        assert_eq!(
            world.fire_weapons(SCHUTZE, &positions, &catalog),
            Err(CombatError::CapacitorEmpty {
                needed_gj: 3.0,
                available_gj: 0.0
            })
        );
        // Keine Waffen montiert (leeres Fitting).
        let mut leer = CombatWorld::new();
        leer.ensure_ship(SCHUTZE, &template);
        // ZIEL muss in der leeren Welt existieren, damit der Lock
        // greift; die NoWeapons-Prüfung von fire_weapons kommt erst
        // nach der Lock-/Ziel-Kategorie-Validierung.
        leer.ensure_ship(ZIEL, &template);
        leer.lock_target(SCHUTZE, ZIEL)
            .expect("Schiff-Lock muss gelingen");
        assert_eq!(
            leer.fire_weapons(SCHUTZE, &positions, &catalog),
            Err(CombatError::NoWeapons)
        );
    }

    #[test]
    fn bergbau_baut_asteroiden_ab_und_spawnt_erz_container() {
        let template = test_ship_template();
        let catalog = test_catalog();
        let mut world = CombatWorld::with_default_asteroid_field();
        world.ensure_ship(SCHUTZE, &template);
        world.set_fitting(SCHUTZE, ein_mining_laser());
        // Asteroid 0 liegt bei (500, 0, 0) — für den Nullort-Schiff
        // 500 m entfernt, also innerhalb der 1500-m-Reichweite.
        let asteroid_id = world.asteroid_snapshots()[0].entity_id;
        let positions = HashMap::from([(SCHUTZE, Vec3::ZERO)]);
        assert_eq!(world.lock_target(SCHUTZE, asteroid_id), Ok(()));

        // Aktivierung: 0,5 GJ einmalig abgebucht, mining-Flag an.
        world
            .start_mining(SCHUTZE, &positions, &catalog)
            .expect("Bergbau muss starten");
        assert!(world.ships[&SCHUTZE].mining);
        assert_eq!(
            world.ships[&SCHUTZE].capacitor_gj,
            template.capacitor_gj - 0.5
        );

        // 5 × 1 s ticken: 10 Schaden/s -> nach 5 s 50 von 60 HP weg.
        for _ in 0..5 {
            let report = world.tick(1.0, &positions, &catalog);
            assert!(report.depleted_asteroids.is_empty());
        }
        let asteroid = world
            .asteroid_snapshots()
            .into_iter()
            .find(|a| a.entity_id == asteroid_id)
            .expect("Asteroid muss noch existieren");
        assert_eq!(asteroid.hp, DEFAULT_ASTEROID_HP - 50.0);

        // 6. Tick: erschöpft -> Asteroid weg, Erz-Container, Auto-Stop.
        let report = world.tick(1.0, &positions, &catalog);
        assert_eq!(report.depleted_asteroids, vec![asteroid_id]);
        assert_eq!(report.wrecks_spawned, 1);
        assert_eq!(world.asteroid_count(), DEFAULT_ASTEROID_COUNT - 1);
        assert!(!world.ships[&SCHUTZE].mining, "Bergbau stoppt automatisch");
        let wrecks = world.wreck_snapshots();
        assert_eq!(wrecks.len(), 1);
        assert_eq!(wrecks[0].contents, vec!["ore".to_string()]);
        assert_eq!(
            wrecks[0].position,
            Vec3::new(DEFAULT_ASTEROID_RADIUS_M, 0.0, 0.0)
        );
    }

    #[test]
    fn start_mining_fehlerpfade() {
        let template = test_ship_template();
        let catalog = test_catalog();
        let positions = HashMap::from([(SCHUTZE, Vec3::ZERO)]);
        let mut world = CombatWorld::with_default_asteroid_field();
        world.ensure_ship(SCHUTZE, &template);
        let asteroid_id = world.asteroid_snapshots()[0].entity_id;

        // Kein Bergbau-Laser montiert.
        world
            .lock_target(SCHUTZE, asteroid_id)
            .expect("Asteroid-Lock muss gelingen");
        assert_eq!(
            world.start_mining(SCHUTZE, &positions, &catalog),
            Err(CombatError::NoMiningLasers)
        );
        // Laser montiert, aber das Ziel ist ein Schiff.
        world.ensure_ship(ZIEL, &template);
        world.set_fitting(SCHUTZE, ein_mining_laser());
        world
            .lock_target(SCHUTZE, ZIEL)
            .expect("Schiff-Lock muss gelingen");
        assert_eq!(
            world.start_mining(SCHUTZE, &positions, &catalog),
            Err(CombatError::TargetNotAsteroid)
        );
        // Außer Reichweite (5000 m > 1500 m).
        let ferner_asteroid =
            world.spawn_asteroid(Vec3::new(5000.0, 0.0, 0.0), DEFAULT_ASTEROID_HP);
        world
            .lock_target(SCHUTZE, ferner_asteroid)
            .expect("Asteroid-Lock muss gelingen");
        assert_eq!(
            world.start_mining(SCHUTZE, &positions, &catalog),
            Err(CombatError::OutOfRange {
                distance_m: 5000.0,
                range_m: 1500.0
            })
        );
        // Im Reichweite, aber Capacitor leer.
        world
            .lock_target(SCHUTZE, asteroid_id)
            .expect("Asteroid-Lock muss gelingen");
        world
            .ships
            .get_mut(&SCHUTZE)
            .expect("Schütze muss existieren")
            .capacitor_gj = 0.0;
        assert_eq!(
            world.start_mining(SCHUTZE, &positions, &catalog),
            Err(CombatError::CapacitorEmpty {
                needed_gj: 0.5,
                available_gj: 0.0
            })
        );
    }

    #[test]
    fn capacitor_laedt_im_tick_auf_und_stop_mining_ist_idempotent() {
        let template = test_ship_template();
        let catalog = test_catalog();
        let positions = HashMap::from([(SCHUTZE, Vec3::ZERO)]);
        let mut world = CombatWorld::new();
        world.ensure_ship(SCHUTZE, &template);
        world.set_fitting(SCHUTZE, ein_mining_laser());
        world
            .ships
            .get_mut(&SCHUTZE)
            .expect("Schiff muss existieren")
            .capacitor_gj = 0.0;

        // 10 s ticken: 10 × 1 GJ/s = 10 GJ.
        for _ in 0..10 {
            world.tick(1.0, &positions, &catalog);
        }
        assert_eq!(world.ships[&SCHUTZE].capacitor_gj, 10.0);
        // Obergrenze: weiter ticken lädt nicht über max hinaus.
        for _ in 0..60 {
            world.tick(1.0, &positions, &catalog);
        }
        assert_eq!(world.ships[&SCHUTZE].capacitor_gj, template.capacitor_gj);

        // stop_mining ist idempotent (auch ohne aktiven Bergbau oder
        // unbekanntes Schiff: No-op).
        world.stop_mining(SCHUTZE);
        world.stop_mining(SCHUTZE);
        world.stop_mining(999);
        assert!(!world.ships[&SCHUTZE].mining);
    }

    #[test]
    fn snapshots_sind_sortiert_und_tragen_hp_kaskade() {
        let template = test_ship_template();
        let mut world = CombatWorld::with_default_asteroid_field();
        // Zwei Schiffe, IDs absichtlich „unsortiert" eingefügt.
        world.ensure_ship(ZIEL, &template);
        world.ensure_ship(SCHUTZE, &template);
        let ship_states: HashMap<EntityId, ShipPhysicsState> = HashMap::from([
            (SCHUTZE, ShipPhysicsState::new()),
            (ZIEL, ShipPhysicsState::new()),
        ]);
        let snapshots = world.build_ship_snapshots(&ship_states, &template);
        assert_eq!(snapshots.len(), 2);
        let ids: Vec<EntityId> = snapshots.iter().map(|s| s.entity_id).collect();
        let mut sorted = ids.clone();
        sorted.sort_unstable();
        assert_eq!(
            ids, sorted,
            "Ship-Snapshots müssen nach EntityId sortiert sein"
        );
        for ship in &snapshots {
            assert_eq!(ship.shield_hp, template.max_shield_hp);
            assert_eq!(ship.max_shield_hp, template.max_shield_hp);
            assert_eq!(ship.hull_hp, template.max_hull_hp);
            assert_eq!(ship.max_hull_hp, template.max_hull_hp);
            assert_eq!(ship.ship_template_id, template.id);
        }
        // Asteroiden-Werte kommen unverändert aus dem Startfeld …
        assert_eq!(world.asteroid_snapshots().len(), DEFAULT_ASTEROID_COUNT);
        // … und es gibt noch keine Wracks.
        assert!(world.wreck_snapshots().is_empty());
    }
}