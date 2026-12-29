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
//!
//! # Sternsysteme & Zonen (v0.5.0, Prompt 5.1)
//! Jede Welt-Entität (Schiff, Asteroid, Wrack) trägt eine
//! [`ZoneLocation`] (System-ID + Zonen-ID). Der Welt-Zustand ist
//! damit nach Zonen filterbar: `crate::net` sendet jedem Client nur
//! die Entities seiner aktuellen Zone (zone-gefilterter
//! `WorldSnapshot`), und [`CombatWorld::warp_to_zone`] /
//! [`CombatWorld::activate_stargate`] (Befehle `WarpToZone` /
//! `ActivateStargate`) wechseln Schiffe zwischen Zonen — innerhalb
//! des eigenen Systems per Warp, systemübergreifend per Sprungtor.
//! Die Server-Startzone ist [`DEFAULT_SYSTEM_ID`] /
//! [`DEFAULT_ZONE_ID`].
//!
//! # Objekt-abgeleitete Grids (v0.1.6.6, Prompt 6.4a)
//! Jedes Welt-Objekt (Asteroid, Wrack) trägt neben seiner
//! [`ZoneLocation`] das objekt-abgeleitete `grid_id`
//! ([`resolve_spawn_grid`] an der Spawn-Position; Anker aus dem
//! [`GameCatalog`]). Schiffe erhalten ihr Grid zur Laufzeit aus
//! [`crate::grid_state::GridState`] (Hysterese + DeepSpace-Fallback).
//! Der grid-gefilterte `WorldSnapshot`-Broadcast in `crate::net`
//! nutzt [`CombatWorld::asteroid_snapshots_visible_to`] /
//! [`CombatWorld::wreck_snapshots_visible_to`]; die Zone bleibt
//! System-/Sicht-Kontext.
//!
//! # Cruise-Engine (v0.1.5.6, Prompt 5.7)
//! [`CruiseController`] modelliert den serverautoriteten Boost-Zustand
//! pro Schiff (aus → lädt → aktiv → entlädt → aus). Solange die Phase
//! [`CruisePhase::Charging`] oder [`CruisePhase::Active`] ist, sperren
//! [`CombatWorld::fire_weapons`] und [`CombatWorld::start_mining`] mit
//! [`CombatError::CruiseActive`]; der Schub-Limit-Boost
//! ([`CruiseController::speed_multiplier`]) wird von `crate::net` pro
//! Tick in die Physik eingespeist. Die Phase läuft dem Client über
//! [`ShipSnapshot::cruise_state`] zurück.

use std::collections::HashMap;
use std::fmt;

use glam::DVec3;

use crate::grid_state::{is_visible_to, resolve_spawn_grid};
use ragespace_shared::{
    apply_damage, AsteroidSnapshot, CruiseController, CruisePhase, EntityId, GameCatalog,
    ModuleKind, ModuleTemplate, ShipCombatState, ShipFitting, ShipPhysicsState, ShipSnapshot,
    ShipTemplate, SpaceObject, SpaceObjectKind, WreckSnapshot,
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

/// v0.5.0 (Prompt 5.1): Start-Sternsystem des Servers — neue Schiffe
/// ([`CombatWorld::ensure_ship`]) und das deterministische Startfeld
/// ([`CombatWorld::with_default_asteroid_field`]) landen in dieser
/// Zone; `crate::net::run` validiert sie fail-fast gegen den
/// [`GameCatalog`].
pub const DEFAULT_SYSTEM_ID: &str = "sol_alpha";

/// v0.5.0 (Prompt 5.1): Start-Zone des Servers (Asteroidengürtel in
/// [`DEFAULT_SYSTEM_ID`], siehe `assets_data/systems/sol_alpha.ron`).
pub const DEFAULT_ZONE_ID: &str = "sol_alpha_belt";

/// v0.1.6.50 (Roadmap 6.9a): Jump-Proximity eines Sprungtors in Metern
/// — [`CombatWorld::activate_stargate`] verlangt, dass das Schiff
/// höchstens [`STARGATE_JUMP_PROXIMITY_M`] weit vom aktiven Tor entfernt
/// steht (sonst [`CombatError::GateOutOfRange`]).
///
/// WHY: EVE-University „Stargates" — in EVE springt man erst innerhalb
/// von 2500 m an ein Tor (darüber: Annähern/Hand hab). Der Wert ist
/// f64, weil Tor-Weltkoordinaten f64-Meter sind (Zwei-Ebenen-Regel);
/// der bestehende [`CombatError::OutOfRange`] bleibt f32 (Waffen-
/// Reichweiten sind Sublight-Skala).
pub const STARGATE_JUMP_PROXIMITY_M: f64 = 2_500.0;

/// v0.1.6.51 (Roadmap 6.9b): Gate-Cloak-Dauer nach einem Sprungtor-Sprung
/// in Millisekunden (EVE-Jump-Installation: 60 s absolute Invulnerability
/// + Unsichtbarkeit; Ende früher bei eigenem Waffenfeuer).
const GATE_CLOAK_MS: u64 = 60_000;

/// v0.1.6.51 (Roadmap 6.9b): Weapon-Timer / Sprungtor-Sperre nach eigenem
/// PvP-Feuer in Millisekunden (EVE: 60 s; wird pro Schiffstreffer erneuert,
/// Bergbau/NPC-Treffer setzen ihn nicht).
const WEAPON_TIMER_MS: u64 = 60_000;

/// v0.1.6.51 (Roadmap 6.9b): Wanduhr in Epochen-ms — gleiches Muster wie
/// `crate::persistence` (`SystemTime`/`UNIX_EPOCH`, `map_or(0, …)` statt
/// `expect`). WHY `0`: eine Uhr vor 1970 ist unmöglich; `0` bedeutet „sehr
/// weit in der Vergangenheit" => Cloak/Weapon-Timer werden als abgelaufen
/// gewertet (sichere Seite: keine Invulnerability-/Sperre durch kaputte Uhr).
fn epoch_ms_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// v0.1.6.51 (Roadmap 6.9b): Rest-Cloak-Zeit in ms, gesättigt bei
/// `u32::MAX` (das Wire-Feld ist `u32`; Sättigung statt Wraparound —
/// ROADMAP-Restriktion). `0` = nicht gecloakt / abgelaufen.
fn cloak_remaining_ms_u32(cloak_until_ms: u64) -> u32 {
    u32::try_from(cloak_until_ms.saturating_sub(epoch_ms_now())).unwrap_or(u32::MAX)
}

/// Physischer Aufenthalt eines Welt-Objekts (v0.5.0, Prompt 5.1).
///
/// Kombination aus Sternsystem- und Zonen-ID: Alle Entities einer
/// Zone leben lokal um deren Ursprung (0, 0, 0). Grundlage des
/// zone-gefilterten `WorldSnapshot`-Broadcasts (`crate::net`) und der
/// Warp-/Sprungtor-Wechsel ([`CombatWorld::warp_to_zone`] /
/// [`CombatWorld::activate_stargate`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZoneLocation {
    /// ID des Sternsystems (z. B. `"sol_alpha"` — katalogweiter
    /// Schlüssel, siehe [`GameCatalog::system`]).
    pub system_id: String,
    /// ID der Zone (z. B. `"sol_alpha_belt"` — katalogweit eindeutig,
    /// siehe [`GameCatalog::zone`]).
    pub zone_id: String,
}

impl ZoneLocation {
    /// Die Server-Startzone: Aufenthalt neuer Schiffe und des
    /// deterministischen Startfelds ([`DEFAULT_SYSTEM_ID`] /
    /// [`DEFAULT_ZONE_ID`]).
    #[must_use]
    pub fn start_zone() -> Self {
        Self {
            system_id: DEFAULT_SYSTEM_ID.to_string(),
            zone_id: DEFAULT_ZONE_ID.to_string(),
        }
    }
}

/// Ablehnungsgrund eines Kampf-/Bergbau-/Warp-Befehls (ab v0.5.0
/// inkl. Sprungtor).
///
/// Wird als menschenlesbarer [`fmt::Display`]-Text im `error`-Feld
/// von `ServerMessage::CombatResult` bzw. `ServerMessage::WarpResult`
/// an den Client übermittelt (gleiches Muster wie
/// `ragespace_shared::FittingError`: das Wire-Format trägt keine
/// strukturierten Fehlerdaten).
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
    /// v0.5.0 (Prompt 5.1): Unbekannte Ziel-Zone — die ID existiert
    /// nicht im Sternsystem-Katalog.
    UnknownZone {
        /// Die ID der nichtexistenten Zone.
        zone_id: String,
    },
    /// v0.5.0 (Prompt 5.1): Die Ziel-Zone liegt in einem anderen
    /// Sternsystem — innerhalb eines Systems nur per `WarpToZone`,
    /// systemübergreifend nur per Sprungtor (`ActivateStargate`).
    ZoneInOtherSystem {
        /// Die ID der angefragten Zone.
        zone_id: String,
    },
    /// v0.5.0 (Prompt 5.1): Unbekanntes Sprungtor — die ID existiert
    /// nicht im Sternsystem-Katalog.
    UnknownGate {
        /// Die ID des nichtexistenten Sprungtors.
        gate_id: String,
    },
    /// v0.5.0 (Prompt 5.1): Das Sprungtor liegt nicht in der aktuellen
    /// Zone des Schiffes — aktivierbar nur aus der Zone heraus, in der
    /// das Tor liegt (v0.1.6.50: Welt-Position und Jump-Proximity
    /// prüft [`CombatWorld::activate_stargate`] gegen das
    /// Katalog-Welt-Objekt des Tores).
    GateNotInCurrentZone {
        /// Die ID des Sprungtors.
        gate_id: String,
    },
    /// v0.1.6.50 (Roadmap 6.9a): Das Ziel-Tupel des Sprungtors löst
    /// nicht auf — die referenzierte Ziel-Objekt-ID existiert nicht im
    /// Sternsystem-Katalog. Komplette Ablehnung (kein halber
    /// Zonenwechsel). WHY defensiv: [`GameCatalog::validate_space_objects`]
    /// prüft die Tupel fail-fast beim Katalog-Laden — im Produktions-
    /// pfad unerreichbar, hier trotzdem explizit (Ausbaustoff für
    /// 6.9b/6.9c).
    GateTargetUnresolved {
        /// Die ID des Sprungtors.
        gate_id: String,
        /// Die nichtexistent referenzierte Ziel-Objekt-ID.
        target_object_id: String,
    },
    /// v0.1.6.50 (Roadmap 6.9a): Das Schiff steht weiter als
    /// [`STARGATE_JUMP_PROXIMITY_M`] (2500 m, EVE-Jump-Proximity) vom
    /// aktiven Sprungtor entfernt — Sprünge verlangt Nähe (in EVE
    /// sonst Annähern).
    GateOutOfRange {
        /// Die ID des Sprungtors.
        gate_id: String,
        /// Tatsächliche Entfernung Schiff ↔ Tor in Metern (f64 —
        /// Weltkoordinaten-Skala; abweichend vom f32-`OutOfRange`).
        distance_m: f64,
    },
    /// v0.1.5.6 (Prompt 5.7): Die Cruise-Engine lädt oder ist aktiv —
    /// Waffen und Bergbau sind in diesen Phasen serverseitig gesperrt.
    CruiseActive,
    /// v0.1.6.51 (Roadmap 6.9b): Das Ziel ist gate-getarnt (Cloak nach
    /// Sprungtor-Sprung) — absolute Invulnerability, kein Beschuss möglich.
    Cloaked {
        /// Die ID des gecloakten Zielschiffs.
        entity_id: EntityId,
    },
    /// v0.1.6.51 (Roadmap 6.9b): Sprungtor durch den Weapon-Timer gesperrt
    /// (das Schiff hat in den letzten 60 s eigenes PvP-Feuer abgefeuert).
    WeaponTimerActive,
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
            Self::OutOfRange {
                distance_m,
                range_m,
            } => {
                write!(
                    f,
                    "Ziel außer Reichweite ({distance_m:.0} m > {range_m:.0} m)"
                )
            }
            Self::CapacitorEmpty {
                needed_gj,
                available_gj,
            } => write!(
                f,
                "Capacitor-Restladung zu gering ({needed_gj:.1} GJ nötig, \
                 {available_gj:.1} GJ verfügbar)"
            ),
            Self::UnknownZone { zone_id } => {
                write!(f, "Zone {zone_id} existiert nicht im Sternsystem-Katalog")
            }
            Self::ZoneInOtherSystem { zone_id } => write!(
                f,
                "Zone {zone_id} liegt in einem anderen System — Systemwechsel nur per Sprungtor"
            ),
            Self::UnknownGate { gate_id } => {
                write!(
                    f,
                    "Sprungtor {gate_id} existiert nicht im Sternsystem-Katalog"
                )
            }
            Self::GateNotInCurrentZone { gate_id } => {
                write!(f, "Sprungtor {gate_id} liegt nicht in der aktuellen Zone")
            }
            Self::GateTargetUnresolved {
                gate_id,
                target_object_id,
            } => write!(
                f,
                "Ziel-Objekt {target_object_id} von Sprungtor {gate_id} existiert nicht \
                 im Sternsystem-Katalog"
            ),
            Self::GateOutOfRange {
                gate_id,
                distance_m,
            } => write!(
                f,
                "Sprungtor {gate_id} außer Reichweite ({distance_m:.0} m > {max_m:.0} m)",
                max_m = STARGATE_JUMP_PROXIMITY_M
            ),
            Self::CruiseActive => write!(
                f,
                "Cruise-Engine lädt/aktiv — Waffen und Bergbau sind gesperrt"
            ),
            Self::Cloaked { entity_id } => {
                write!(f, "Ziel {entity_id} ist gate-getarnt (unverwundbar)")
            }
            Self::WeaponTimerActive => write!(
                f,
                "Sprungtor durch Weapon-Timer gesperrt (nach letztem PvP-Feuer)"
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
/// werden per ID im Katalog nachgeschlagen), den aufladbaren
/// Capacitor, (v0.5.0) den [`ZoneLocation`]-Aufenthalt sowie
/// (v0.1.5.6) die Cruise-Engine ([`CruiseController`]).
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
    /// v0.5.0 (Prompt 5.1): Physischer Aufenthalt (System + Zone);
    /// Wechsel per [`CombatWorld::warp_to_zone`] /
    /// [`CombatWorld::activate_stargate`].
    pub zone: ZoneLocation,
    /// v0.1.5.6 (Prompt 5.7): Serverautoritater Cruise-Engine-Zustand
    /// (Lade-/Boost-/Entlade-Phasen). Solange die Phase lädt oder aktiv
    /// ist, sperren [`CombatWorld::fire_weapons`] und
    /// [`CombatWorld::start_mining`] (`CombatError::CruiseActive`);
    /// [`CombatWorld::tick`] treibt die Phasen weiter, `crate::net`
    /// liest den Limit-Multiplikator über
    /// [`CombatWorld::cruise_speed_multiplier`].
    pub cruise: CruiseController,
    /// v0.1.6.51 (Roadmap 6.9b): Epochen-ms, bis das Schiff nach einem
    /// Sprungtor-Sprung gate-getarnt ist (`0` = nie/abgelaufen). Solange
    /// `epoch_ms_now() < cloak_until_ms`: unverwundbar (Waffen +
    /// Kollisionsschaden ignoriert) und client-seitig unsichtbar.
    pub cloak_until_ms: u64,
    /// v0.1.6.51 (Roadmap 6.9b): Epochen-ms des letzten own PvP-Schusses
    /// (`0` = nie/abgelaufen). Sperrt [`CombatWorld::activate_stargate`]
    /// für [`WEAPON_TIMER_MS`]; Bergbau/NPC-Treffer setzen ihn nicht.
    pub last_aggression_ms: u64,
}

/// Ein Asteroid des deterministischen Startfelds (Prompt 4.2).
#[derive(Debug, Clone)]
pub struct Asteroid {
    /// Server-generierte Entity-ID (ab `SERVER_ENTITY_ID_BASE` + 1).
    pub entity_id: EntityId,
    /// Welt-Position in Metern — f64 (v0.1.6.42, Roadmap 6.8o: mit
    /// f32 wären Positionen in Anker-Nähe ~2 km quantisiert;
    /// die 800-m-Landmarkenschale würde dabei kollabieren).
    pub position: DVec3,
    /// Aktuelle Trefferpunkte; bei `<= 0.0` erschöpft.
    pub hp: f32,
    /// Maximale Trefferpunkte (Snapshot-Feld für die Client-HP-Anzeige).
    pub max_hp: f32,
    /// v0.5.0 (Prompt 5.1): Zone des Asteroiden (das Startfeld =>
    /// [`DEFAULT_ZONE_ID`]); Grundlage des zone-gefilterten Snapshots.
    pub zone: ZoneLocation,
    /// v0.1.6.6 (Prompt 6.4a): Objekt-abgeleitetes Grid des
    /// Asteroiden ([`resolve_spawn_grid`] an der Spawn-Position);
    /// Grundlage des grid-gefilterten Snapshots.
    pub grid_id: String,
}

/// Wrack-/Loot-Container (Prompt 4.2) — statisches Welt-Objekt.
///
/// Ein zerstörtes Schiff droppt seine montierten Modul-IDs, ein
/// erschöpfter Asteroid `"ore"`. Das Einsammeln folgt mit Prompt 5.2.
#[derive(Debug, Clone)]
pub struct Wreck {
    /// Server-generierte Entity-ID (ab `SERVER_ENTITY_ID_BASE` + 1).
    pub entity_id: EntityId,
    /// Welt-Position der Zerstörung/Erschöpfung in Metern — f64
    /// (siehe [`Asteroid::position`]).
    pub position: DVec3,
    /// Beute-Inhalt: Modul-IDs (Schiff) oder `"ore"` (Asteroid).
    pub contents: Vec<String>,
    /// v0.5.0 (Prompt 5.1): Zone, in der das Wrack entstanden ist
    /// (Zone des Zerstörungs-/Erschörungsorts).
    pub zone: ZoneLocation,
    /// v0.1.6.6 (Prompt 6.4a): Objekt-abgeleitetes Grid des
    /// Zerstörungs-/Erschörungsorts ([`resolve_spawn_grid`] an der
    /// Wrack-Position); Grundlage des grid-gefilterten Snapshots.
    pub grid_id: String,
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

/// Die serverautoritative Kampfschaden-Welt (Prompt 4.2, v0.4.1;
/// v0.5.0: Sternsysteme & Zonen).
///
/// Verwaltet pro Schiff den [`ShipCombat`]-Zustand (HP-Kaskade,
/// Ziel-Lock, Bergbau-Flag, Fitting, Capacitor, [`ZoneLocation`]),
/// die Asteroiden des deterministischen Startfelds und die
/// gespawnten Wracks/Loot-Container.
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
    /// v0.5.0 (Prompt 5.1): Default-Aufenthalt für neu registrierte
    /// Schiffe und das Startfeld (Server-Startzone).
    default_zone: ZoneLocation,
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
    fn spawn_wreck(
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

    /// v0.5.0 (Prompt 5.1): Warpt ein Schiff in eine Zone **im
    /// eigenen System** (`ClientMessage::WarpToZone`). Server-
    /// autoritative Prüfung gegen den [`GameCatalog`]:
    ///
    /// 1. Das ausführende Schiff muss bekannt sein (`UnknownShip`),
    /// 2. die Ziel-Zone muss im Katalog existieren (`UnknownZone`),
    /// 3. die Ziel-Zone muss im System des Schiffes liegen
    ///    (`ZoneInOtherSystem` — Systemwechsel nur per
    ///    [`Self::activate_stargate`]).
    ///
    /// Bei Erfolg: Der [`ZoneLocation`]-Aufenthalt des Schiffes
    /// wechselt, Ziel-Lock und Bergbau-Flag werden aufgehoben (ein
    /// gewarptes Schiff zieht seine alten Gefechte nicht mit). Das
    /// Zurücksetzen des Physik-Zustands (Ruhe im Zonen-Ursprung)
    /// erledigt `crate::net`.
    ///
    /// v0.1.5.6 (Prompt 5.7): Die Cruise-Engine behält ihren Zustand —
    /// ein Warp während eines Boosts ist ausdrücklich erlaubt.
    ///
    /// # Errors
    /// Liefert einen Fehler, wenn Schiff/Zone unbekannt ist oder die
    /// Ziel-Zone zu einem anderen System gehört.
    pub fn warp_to_zone(
        &mut self,
        entity_id: EntityId,
        zone_id: &str,
        catalog: &GameCatalog,
    ) -> Result<ZoneLocation, CombatError> {
        let ship = self
            .ships
            .get_mut(&entity_id)
            .ok_or(CombatError::UnknownShip { entity_id })?;
        let target_zone = catalog
            .zone(zone_id)
            .ok_or_else(|| CombatError::UnknownZone {
                zone_id: zone_id.to_string(),
            })?;
        if target_zone.system_id != ship.zone.system_id {
            return Err(CombatError::ZoneInOtherSystem {
                zone_id: zone_id.to_string(),
            });
        }
        // Erfolg: Zone tauschen, Lock + Bergbau-Flag aufheben.
        ship.zone = ZoneLocation {
            system_id: target_zone.system_id.clone(),
            zone_id: target_zone.id.clone(),
        };
        ship.target = None;
        ship.mining = false;
        Ok(ship.zone.clone())
    }

    /// v0.1.6.50 (Roadmap 6.9a): Aktiviert ein Sprungtor
    /// (`ClientMessage::ActivateStargate`) — systemübergreifender
    /// Zonenwechsel mit EVE-skalierter Ziel-Nähe. Der Server prüft
    /// **alle** Bedingungen VOR jedem Zonen-Wechsel (totale Ablehnung —
    /// kein halber Wechsel):
    ///
    /// 1. Das ausführende Schiff muss bekannt sein (`UnknownShip`),
    /// 2. das Sprungtor muss im Katalog existieren (`UnknownGate`) —
    ///    Template UND Zwilling-Welt-Objekt (ein Tor ohne Welt-Position
    ///    kann nicht gesprungen werden),
    /// 3. das Sprungtor muss in der **aktuellen** Zone des Schiffes
    ///    liegen (`GateNotInCurrentZone` — man springt nur aus der
    ///    Zone heraus, in der das Tor liegt),
    /// 4. das Ziel-Tupel des Tores muss im Katalog auflösen
    ///    (`GateTargetUnresolved` — der Ziel-Spawn am Ziel-Tor
    ///    (`crate::net`) braucht die Welt-Position des Ziel-Objekts),
    /// 5. das Schiff muss höchstens [`STARGATE_JUMP_PROXIMITY_M`]
    ///    (2500 m, EVE-Jump-Proximity) vom Tor entfernt stehen
    ///    (`GateOutOfRange`), und
    /// 6. der Weapon-Timer muss abgelaufen sein — wer in den letzten
    ///    [`WEAPON_TIMER_MS`] (60 s) eigenes PvP-Feuer abgefeuert hat,
    ///    kann nicht springen (`WeaponTimerActive`; v0.1.6.51, 6.9b).
    ///
    /// Bei Erfolg: Der [`ZoneLocation`]-Aufenthalt des Schiffes wird
    /// auf die Zielzone des Tors getauscht (ein anderes System ist so
    /// möglich), Ziel-Lock und Bergbau-Flag werden aufgehoben, und das
    /// Schiff wird für [`GATE_CLOAK_MS`] (60 s) gate-getarnt
    /// (unverwundbar + unsichtbar; v0.1.6.51, Roadmap 6.9b). Den
    /// Physik-Zustand setzt `crate::net` auf den 12-km-Drop-out am
    /// **Ziel-Tor** (v0.1.6.50 — nicht mehr auf den Zonen-Ursprung).
    ///
    /// v0.1.5.6 (Prompt 5.7): Die Cruise-Engine behält ihren Zustand —
    /// ein Stargate-Sprung während eines Boosts ist ausdrücklich
    /// erlaubt.
    ///
    /// # Errors
    /// Liefert einen Fehler, wenn Schiff/Sprungtor unbekannt ist, das
    /// Sprungtor nicht in der aktuellen Zone liegt, das Ziel-Tupel
    /// nicht auflöst, die Jump-Proximity (2500 m) verletzt ist oder
    /// der Weapon-Timer (60 s nach eigenem PvP-Feuer) aktiv ist.
    pub fn activate_stargate(
        &mut self,
        entity_id: EntityId,
        gate_id: &str,
        ship_position_m: DVec3,
        catalog: &GameCatalog,
    ) -> Result<ZoneLocation, CombatError> {
        let ship = self
            .ships
            .get_mut(&entity_id)
            .ok_or(CombatError::UnknownShip { entity_id })?;
        let gate = catalog
            .stargate(gate_id)
            .ok_or_else(|| CombatError::UnknownGate {
                gate_id: gate_id.to_string(),
            })?;
        if gate.zone_id != ship.zone.zone_id {
            return Err(CombatError::GateNotInCurrentZone {
                gate_id: gate_id.to_string(),
            });
        }
        // v0.1.6.50 (Roadmap 6.9a): Das Tor muss als Welt-Objekt mit
        // aufloesendem Ziel-Tupel existieren — Proximitaets-Pruefung und
        // Ziel-Spawn (`crate::net`) brauchen seine Welt-Position. WHY
        // auch hier `UnknownGate`: Ein Tor-Template ohne zwillinghaftes
        // Welt-Objekt hat keine Welt-Position und kann nicht gesprungen
        // werden (defensiv — alle Template-Tore der Shipping-Kataloge
        // haben ein Zwilling-Objekt; `validate_space_objects` prüft die
        // Ziel-Tupel fail-fast beim Laden).
        let gate_object =
            find_space_object(catalog, gate_id).ok_or_else(|| CombatError::UnknownGate {
                gate_id: gate_id.to_string(),
            })?;
        let target_object_id = match &gate_object.kind {
            SpaceObjectKind::Stargate {
                target_object_id, ..
            } => target_object_id.clone(),
            // Defensiv wie oben: Die ID verweist auf ein kein-Stargate-
            // Welt-Objekt — kein gueltiges Sprungtor.
            _ => {
                return Err(CombatError::UnknownGate {
                    gate_id: gate_id.to_string(),
                })
            }
        };
        if find_space_object(catalog, &target_object_id).is_none() {
            return Err(CombatError::GateTargetUnresolved {
                gate_id: gate_id.to_string(),
                target_object_id,
            });
        }
        // v0.1.6.50 (Roadmap 6.9a): Jump-Proximity — EVE-Wert 2500 m
        // (EVE-University „Stargates": sofortiger Sprung innerhalb
        // 2500 m, sonst Annäherung).
        let distance_m = (ship_position_m - gate_object.position_vec()).length();
        if distance_m > STARGATE_JUMP_PROXIMITY_M {
            return Err(CombatError::GateOutOfRange {
                gate_id: gate_id.to_string(),
                distance_m,
            });
        }
        // v0.1.6.51 (Roadmap 6.9b): Weapon-Timer — wer in den letzten
        // 60 s eigenes PvP-Feuer abgefeuert hat, kann nicht springen.
        // `0` = nie gefeuert (Sentinel) => explizit übersprungen (robust
        // gegen eine degenerate Uhr; s. `epoch_ms_now`).
        let now_ms = epoch_ms_now();
        if ship.last_aggression_ms != 0
            && now_ms.saturating_sub(ship.last_aggression_ms) < WEAPON_TIMER_MS
        {
            return Err(CombatError::WeaponTimerActive);
        }
        // Erfolg: Zone auf die Zielzone des Tors tauschen (kann ein
        // anderes System sein), Lock + Bergbau-Flag aufheben, und den
        // Gate-Cloak gewähren (v0.1.6.51, Roadmap 6.9b).
        ship.zone = ZoneLocation {
            system_id: gate.target_system_id.clone(),
            zone_id: gate.target_zone_id.clone(),
        };
        ship.target = None;
        ship.mining = false;
        ship.cloak_until_ms = now_ms + GATE_CLOAK_MS;
        Ok(ship.zone.clone())
    }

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

/// v0.1.6.50 (Roadmap 6.9a): Sucht ein Welt-Objekt (Himmelskörper,
/// Station, Sprungtor, …) katalogweit per ID. Iteriert die
/// `BTreeMap`-Systeme deterministisch; Sprungtor-Templates
/// ([`GameCatalog::stargate`]) und ihre Zwilling-Welt-Objekte teilen
/// sich die ID (z. B. `sol_alpha_gate_tau_ceti`).
fn find_space_object<'a>(catalog: &'a GameCatalog, object_id: &str) -> Option<&'a SpaceObject> {
    catalog.systems.values().find_map(|system| {
        system
            .space_objects
            .iter()
            .find(|object| object.id == object_id)
    })
}

/// v0.1.6.50 (Roadmap 6.9a): Löst ein Sprungtor als Welt-Objekt auf —
/// Voraussetzung von Jump-Proximity-Prüfung
/// ([`CombatWorld::activate_stargate`]) und Ziel-Spawn
/// (`crate::net::stargate_spawn_state`). Liefert `None`, wenn die
/// Tor-ID kein [`SpaceObjectKind::Stargate`]-Welt-Objekt ist.
pub fn resolve_stargate_target<'a>(
    catalog: &'a GameCatalog,
    gate_id: &str,
) -> Option<&'a SpaceObject> {
    find_space_object(catalog, gate_id)
        .filter(|object| matches!(object.kind, SpaceObjectKind::Stargate { .. }))
}

/// v0.1.6.50 (Roadmap 6.9a): Welt-Position des **Ziel**-Tors (Zwilling)
/// eines Sprungtors — Grundlage des Ziel-Spawns in [`crate::net`].
///
/// Löst das Ziel-Tupel (`target_object_id`) des Tors `gate_id` auf und
/// liefert die Welt-Position (f64-Meter) des Zieltor-Welt-Objekts.
/// `None`, wenn `gate_id` kein [`SpaceObjectKind::Stargate`]-Welt-Objekt
/// ist oder sein Ziel-Tupel nicht auflösbar ist (defensiv —
/// [`CombatWorld::activate_stargate`] prüft dasselbe Ziel-Tupel bereits
/// fail-fast vor dem Zonenwechsel).
pub fn stargate_target_position(catalog: &GameCatalog, gate_id: &str) -> Option<DVec3> {
    let gate = resolve_stargate_target(catalog, gate_id)?;
    let target_object_id = match &gate.kind {
        SpaceObjectKind::Stargate {
            target_object_id, ..
        } => target_object_id,
        _ => return None,
    };
    find_space_object(catalog, target_object_id).map(|object| object.position_vec())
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
        GameCatalog::load_from_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets_data"))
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

    /// v0.1.6.50 (Roadmap 6.9a): Welt-Position eines Katalog-Welt-
    /// Objekts in Metern (f64); `DVec3::ZERO`, wenn das Objekt nicht
    /// existiert. Nutzt das privatere [`find_space_object`] (das
    /// Test-Modul ist ein Kind-Modul von `crate::combat`).
    fn space_object_position(catalog: &GameCatalog, object_id: &str) -> DVec3 {
        find_space_object(catalog, object_id).map_or(DVec3::ZERO, |object| object.position_vec())
    }

    /// Zwei testinterne Schiff-IDs (renet-Client-IDs sind
    /// Millisekunden-Zeitstempel; die konkreten Werte sind egal).
    const SCHUTZE: EntityId = 1_700_000_000_001;
    const ZIEL: EntityId = 1_700_000_000_002;

    #[test]
    fn default_asteroid_field_ist_deterministisch() {
        let catalog = test_catalog();
        let world = CombatWorld::with_default_asteroid_field(&catalog);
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
            // … und im Ring (Radius, Y-Ebene = 0). v0.1.6.36 (Prompt
            // 6.8i): die Position kommt als f64-Wire-Feld am Snapshot an.
            let radius = (asteroid.position_m_f64[0] * asteroid.position_m_f64[0]
                + asteroid.position_m_f64[2] * asteroid.position_m_f64[2])
                .sqrt();
            assert!((radius - f64::from(DEFAULT_ASTEROID_RADIUS_M)).abs() < 1e-2);
            assert_eq!(asteroid.position_m_f64[1], 0.0);
        }
        // Determinismus: ein zweiter Aufbau liefert identische Listen.
        let world2 = CombatWorld::with_default_asteroid_field(&catalog);
        assert_eq!(world.asteroid_snapshots(), world2.asteroid_snapshots());
    }

    #[test]
    fn start_landmarken_feld_ist_deterministisch_und_aus_dem_nullort_sichtbar() {
        // v0.1.6.40 (Roadmap 6.8m): Motion-Cue-Landmarken.
        let catalog = test_catalog();
        let world = CombatWorld::with_start_landmarks(&catalog);
        assert_eq!(
            world.asteroid_count(),
            crate::start_world::START_LANDMARK_COUNT
        );
        for asteroid in &world.asteroid_snapshots() {
            assert_eq!(asteroid.hp, DEFAULT_ASTEROID_HP);
            assert_eq!(asteroid.max_hp, DEFAULT_ASTEROID_HP);
        }
        // AOI (v0.1.6.42, Roadmap 6.8o): Das eigene Schiff startet ~3 km
        // neben der Raumstation — Landmarken und Startschiff liegen im
        // Stations-Grid; alle Landmarken müssen für genau diesen
        // Beobachter sichtbar sein.
        let spawn_m = crate::start_world::spawn_position_m(&catalog)
            .expect("test_catalog hat eine Station mit Anker-Grid");
        let station = catalog
            .systems
            .get(DEFAULT_SYSTEM_ID)
            .expect("Startsystem im Test-Katalog")
            .space_objects
            .iter()
            .find(|object| {
                matches!(object.kind, ragespace_shared::SpaceObjectKind::Station)
                    && object.grid_radius_m > 0.0
            })
            .expect("Station mit Anker-Grid");
        let visible = world.asteroid_snapshots_visible_to(DEFAULT_SYSTEM_ID, &station.id, spawn_m);
        assert_eq!(
            visible.len(),
            crate::start_world::START_LANDMARK_COUNT,
            "Landmarken müssen aus der Start-Position (Stations-Grid) AOI-sichtbar sein"
        );
        // Determinismus: ein zweiter Aufbau liefert identische Listen.
        let world2 = CombatWorld::with_start_landmarks(&catalog);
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
        let catalog = test_catalog();
        let mut world = CombatWorld::with_default_asteroid_field(&catalog);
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

    /// v0.1.6.47 (Roadmap 6.8s): Kollisions-Schaden zerstört das
    /// Schiff — Wrack spawnt am Kollisionsort (nach Push-out), die
    /// Modul-IDs werden als Loot abgelegt und `take_destroyed_ships`
    /// meldet die ID (derselbe Aufräum-Pfad wie
    /// [`CombatWorld::fire_weapons`]).
    #[test]
    fn kollisions_schaden_zerstoert_schiff_und_spawnnt_wrack() {
        let template = test_ship_template();
        let catalog = test_catalog();
        let mut world = CombatWorld::new();
        world.ensure_ship(SCHUTZE, &template);
        world.set_fitting(SCHUTZE, drei_laser());
        // Volllast-Treffer: 250 m/s Anpressen × 2 Schaden/(m/s) = 500 —
        // reicht nicht an die 1800 EHP der Fregatte heran.
        world.apply_collision_damage(SCHUTZE, 500.0, DVec3::new(10.0, 0.0, 0.0), &catalog);
        assert_eq!(world.ship_count(), 1);
        assert_eq!(world.wreck_count(), 0);
        // Tödlicher Treffer: der Rumpf-Kollaps zerstört — Wrack am
        // Kollisionsort, Modul-Loot, Entfernungs-Meldung.
        world.apply_collision_damage(SCHUTZE, 10_000.0, DVec3::new(10.0, 0.0, 0.0), &catalog);
        assert_eq!(world.ship_count(), 0);
        assert_eq!(world.take_destroyed_ships(), vec![SCHUTZE]);
        assert_eq!(world.wreck_count(), 1);
        let wrecks = world.wreck_snapshots();
        assert_eq!(wrecks[0].position_m_f64, [10.0, 0.0, 0.0]);
        assert_eq!(wrecks[0].contents, vec!["laser_01".to_string(); 3]);
    }

    /// v0.1.6.47 (Roadmap 6.8s): No-op-Fälle — `damage <= 0.0` und
    /// unbekannte Schiffe ändern nichts (kein Wrack, keine Meldung).
    #[test]
    fn kollisions_schaden_no_ops() {
        let template = test_ship_template();
        let catalog = test_catalog();
        let mut world = CombatWorld::new();
        world.ensure_ship(SCHUTZE, &template);
        world.apply_collision_damage(SCHUTZE, 0.0, DVec3::ZERO, &catalog);
        world.apply_collision_damage(SCHUTZE, -5.0, DVec3::ZERO, &catalog);
        world.apply_collision_damage(999, 500.0, DVec3::ZERO, &catalog);
        assert_eq!(world.ship_count(), 1);
        assert_eq!(world.wreck_count(), 0);
        assert!(world.take_destroyed_ships().is_empty());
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
        let positions =
            HashMap::from([(SCHUTZE, DVec3::ZERO), (ZIEL, DVec3::new(100.0, 0.0, 0.0))]);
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
        assert_eq!(wrecks[0].position_m_f64, [100.0, 0.0, 0.0]);
        assert_eq!(wrecks[0].contents, vec!["laser_01".to_string(); 3]);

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
        let positions = HashMap::from([(SCHUTZE, DVec3::ZERO), (ZIEL, DVec3::new(50.0, 0.0, 0.0))]);
        let mut world = CombatWorld::new();
        world.ensure_ship(SCHUTZE, &template);
        world.ensure_ship(ZIEL, &template);
        world.set_fitting(SCHUTZE, drei_laser());
        world
            .lock_target(SCHUTZE, ZIEL)
            .expect("Lock muss gelingen");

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
        let positions = HashMap::from([(SCHUTZE, DVec3::ZERO), (ZIEL, DVec3::X * 10.0)]);
        let mut world = CombatWorld::new();
        world.ensure_ship(SCHUTZE, &template);
        world.ensure_ship(ZIEL, &template);
        world.set_fitting(SCHUTZE, drei_laser());
        world
            .lock_target(SCHUTZE, ZIEL)
            .expect("Lock muss gelingen");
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
        let mut world = CombatWorld::with_default_asteroid_field(&catalog);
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
        let positions =
            HashMap::from([(SCHUTZE, DVec3::ZERO), (ZIEL, DVec3::new(5000.0, 0.0, 0.0))]);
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
        let positions =
            HashMap::from([(SCHUTZE, DVec3::ZERO), (ZIEL, DVec3::new(100.0, 0.0, 0.0))]);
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
        let mut world = CombatWorld::with_default_asteroid_field(&catalog);
        world.ensure_ship(SCHUTZE, &template);
        world.set_fitting(SCHUTZE, ein_mining_laser());
        // Asteroid 0 liegt bei (500, 0, 0) — für den Nullort-Schiff
        // 500 m entfernt, also innerhalb der 1500-m-Reichweite.
        let asteroid_id = world.asteroid_snapshots()[0].entity_id;
        let positions = HashMap::from([(SCHUTZE, DVec3::ZERO)]);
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
            wrecks[0].position_m_f64,
            [f64::from(DEFAULT_ASTEROID_RADIUS_M), 0.0, 0.0]
        );
    }

    #[test]
    fn start_mining_fehlerpfade() {
        let template = test_ship_template();
        let catalog = test_catalog();
        let positions = HashMap::from([(SCHUTZE, DVec3::ZERO)]);
        let mut world = CombatWorld::with_default_asteroid_field(&catalog);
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
            world.spawn_asteroid(DVec3::new(5000.0, 0.0, 0.0), DEFAULT_ASTEROID_HP, &catalog);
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
        let positions = HashMap::from([(SCHUTZE, DVec3::ZERO)]);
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
        let catalog = test_catalog();
        let mut world = CombatWorld::with_default_asteroid_field(&catalog);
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

    /// v0.5.0 (Prompt 5.1): Die Server-Startzone muss im echten
    /// Katalog auflösen — und das Sprungtor-Netz (Sol Alpha <->
    /// Tau Ceti) ist konsistent verdrahtet.
    #[test]
    fn startzone_und_sprungtor_netz_loesen_im_katalog_auf() {
        let catalog = test_catalog();
        let system = catalog
            .system(DEFAULT_SYSTEM_ID)
            .expect("Startsystem sol_alpha muss im Katalog stehen");
        assert_eq!(system.id, DEFAULT_SYSTEM_ID);
        let zone = catalog
            .zone(DEFAULT_ZONE_ID)
            .expect("Startzone sol_alpha_belt muss im Katalog stehen");
        assert_eq!(zone.system_id, DEFAULT_SYSTEM_ID);
        // Sprungtor der Startzone -> Tau Ceti (und zurück).
        let gate = catalog
            .stargate("sol_alpha_gate_tau_ceti")
            .expect("Sprungtor sol_alpha_gate_tau_ceti muss existieren");
        assert_eq!(gate.zone_id, DEFAULT_ZONE_ID);
        assert_eq!(gate.target_system_id, "tau_ceti");
        assert_eq!(gate.target_zone_id, "tau_ceti_belt");
        let rueckweg = catalog
            .stargate("tau_ceti_gate_sol_alpha")
            .expect("Gegenstück-Tor tau_ceti_gate_sol_alpha muss existieren");
        assert_eq!(rueckweg.zone_id, "tau_ceti_belt");
        assert_eq!(rueckweg.target_system_id, DEFAULT_SYSTEM_ID);
        assert_eq!(rueckweg.target_zone_id, DEFAULT_ZONE_ID);
    }

    /// v0.5.0 (Prompt 5.1): Startzone-Tagging — neue Schiffe und das
    /// gesamte deterministische Startfeld landen in der Server-
    /// Startzone; die Zone-Filterung der Snapshots zeigt sonst nichts.
    #[test]
    fn startzone_taggt_schiffe_und_startfeld() {
        let template = test_ship_template();
        let catalog = test_catalog();
        let mut world = CombatWorld::with_default_asteroid_field(&catalog);
        world.ensure_ship(SCHUTZE, &template);
        // Neue Schiffe landen in der Server-Startzone …
        assert_eq!(world.ship_zone(SCHUTZE), Some(&ZoneLocation::start_zone()));
        // … und das gesamte Startfeld (alle Asteroiden) ebenfalls.
        let start = ZoneLocation::start_zone();
        assert_eq!(
            world.asteroid_snapshots_in_zone(&start).len(),
            DEFAULT_ASTEROID_COUNT
        );
        // Eine fremde Zone (tau_ceti_belt) kennt weder Schiffe noch
        // Asteroiden.
        let tau_ceti = ZoneLocation {
            system_id: "tau_ceti".to_string(),
            zone_id: "tau_ceti_belt".to_string(),
        };
        assert!(world.asteroid_snapshots_in_zone(&tau_ceti).is_empty());
        let ship_states: HashMap<EntityId, ShipPhysicsState> =
            HashMap::from([(SCHUTZE, ShipPhysicsState::new())]);
        assert!(world
            .build_ship_snapshots_in_zone(&ship_states, &template, &tau_ceti)
            .is_empty());
    }

    /// v0.5.0 (Prompt 5.1): `warp_to_zone` — Prüfreihenfolge
    /// (unbekanntes Schiff / unbekannte Zone / fremdes System) und
    /// Erfolgsfall (Zone getauscht, Lock + Bergbau-Flag aufgehoben).
    #[test]
    fn warp_to_zone_validiert_und_hebt_kampfauftraege_auf() {
        let template = test_ship_template();
        let catalog = test_catalog();
        let mut world = CombatWorld::with_default_asteroid_field(&catalog);
        world.ensure_ship(SCHUTZE, &template);
        // Lock auf einen Asteroiden der Startzone + aktiver Bergbau.
        let asteroid_id = world.asteroid_snapshots()[0].entity_id;
        let positions = HashMap::from([(SCHUTZE, DVec3::ZERO)]);
        world.set_fitting(SCHUTZE, ein_mining_laser());
        assert_eq!(world.lock_target(SCHUTZE, asteroid_id), Ok(()));
        world
            .start_mining(SCHUTZE, &positions, &catalog)
            .expect("Bergbau muss starten");
        // Unbekanntes ausführendes Schiff abgelehnt …
        assert_eq!(
            world.warp_to_zone(42, DEFAULT_ZONE_ID, &catalog),
            Err(CombatError::UnknownShip { entity_id: 42 })
        );
        // Unbekannte Ziel-Zone abgelehnt …
        assert_eq!(
            world.warp_to_zone(SCHUTZE, "gibt_es_nicht", &catalog),
            Err(CombatError::UnknownZone {
                zone_id: "gibt_es_nicht".to_string()
            })
        );
        // tau_ceti_belt liegt in einem fremden System (nur per
        // Sprungtor erreichbar) — Zone/Flag bleiben unverändert.
        assert_eq!(
            world.warp_to_zone(SCHUTZE, "tau_ceti_belt", &catalog),
            Err(CombatError::ZoneInOtherSystem {
                zone_id: "tau_ceti_belt".to_string()
            })
        );
        assert_eq!(world.ship_zone(SCHUTZE), Some(&ZoneLocation::start_zone()));
        assert_eq!(world.ships[&SCHUTZE].target, Some(asteroid_id));
        assert!(world.ships[&SCHUTZE].mining);
        // Erfolg: sol_alpha hat nur DIESE Zone — der Warp in die
        // eigene Zone hebt Lock und Bergbau-Flag auf.
        assert_eq!(
            world.warp_to_zone(SCHUTZE, DEFAULT_ZONE_ID, &catalog),
            Ok(ZoneLocation::start_zone())
        );
        assert_eq!(world.ships[&SCHUTZE].target, None, "Warp hebt den Lock auf");
        assert!(!world.ships[&SCHUTZE].mining, "Warp stoppt den Bergbau");
    }

    /// v0.5.0 (Prompt 5.1): `activate_stargate` — systemübergreifender
    /// Wechsel Sol Alpha -> Tau Ceti und zurück; das Tor liegt nicht
    /// mehr in der aktuellen Zone, sobald man gesprungen hat.
    /// v0.1.6.50 (Roadmap 6.9a): Die Erfolgsfälle verlangen die
    /// Jump-Proximity (Schiff max. 2500 m vom Tor) — simuliert durch
    /// Übergabe der Tor-Weltposition; die Ablehnungsfälle prüfen Tor/
    /// Zone vor der Distanz, jede Position ist dort vertretbar.
    #[test]
    fn activate_stargate_wechselt_systemuebergreifend_hin_und_zurueck() {
        let template = test_ship_template();
        let catalog = test_catalog();
        let mut world = CombatWorld::with_default_asteroid_field(&catalog);
        world.ensure_ship(SCHUTZE, &template);
        let gate_pos = space_object_position(&catalog, "sol_alpha_gate_tau_ceti");
        let rueckweg_pos = space_object_position(&catalog, "tau_ceti_gate_sol_alpha");
        // Unbekanntes ausführendes Schiff abgelehnt …
        assert_eq!(
            world.activate_stargate(42, "sol_alpha_gate_tau_ceti", gate_pos, &catalog),
            Err(CombatError::UnknownShip { entity_id: 42 })
        );
        // Unbekanntes Tor abgelehnt …
        assert_eq!(
            world.activate_stargate(SCHUTZE, "tor_gibt_es_nicht", gate_pos, &catalog),
            Err(CombatError::UnknownGate {
                gate_id: "tor_gibt_es_nicht".to_string()
            })
        );
        // Erfolg: Das Tor liegt in der Startzone -> Ziel tau_ceti
        // (6.9a: Schiff steht am Tor, Jump-Proximity erfüllt).
        let tau_ceti = world
            .activate_stargate(SCHUTZE, "sol_alpha_gate_tau_ceti", gate_pos, &catalog)
            .expect("Sprungtor muss aus der Startzone aktivierbar sein");
        assert_eq!(tau_ceti.system_id, "tau_ceti");
        assert_eq!(tau_ceti.zone_id, "tau_ceti_belt");
        assert_eq!(world.ship_zone(SCHUTZE), Some(&tau_ceti));
        // Dasselbe Tor liegt jetzt NICHT mehr in der aktuellen Zone.
        assert_eq!(
            world.activate_stargate(SCHUTZE, "sol_alpha_gate_tau_ceti", gate_pos, &catalog),
            Err(CombatError::GateNotInCurrentZone {
                gate_id: "sol_alpha_gate_tau_ceti".to_string()
            })
        );
        // Rückweg über das Tau-Ceti-Tor -> zurück in die Startzone
        // (6.9a: Schiff steht am Gegenstück-Tor in tau_ceti_belt).
        let zurueck = world
            .activate_stargate(SCHUTZE, "tau_ceti_gate_sol_alpha", rueckweg_pos, &catalog)
            .expect("Gegenstück-Tor muss in tau_ceti_belt aktivierbar sein");
        assert_eq!(zurueck, ZoneLocation::start_zone());
    }

    /// v0.1.6.50 (Roadmap 6.9a): Jump-Proximity — `activate_stargate`
    /// verlangt, dass das Schiff höchstens [`STARGATE_JUMP_PROXIMITY_M`]
    /// (2500 m, EVE-Wert) vom aktiven Tor entfernt steht. Der Grenzwert
    /// ist inklusiv (2500 m gerade noch okay); 3000 m werden mit
    /// `GateOutOfRange` abgelehnt und die Zone bleibt unverändert
    /// (totale Ablehnung).
    #[test]
    fn activate_stargate_ohne_jump_proximity_wird_abgelehnt() {
        let template = test_ship_template();
        let catalog = test_catalog();
        let mut world = CombatWorld::with_default_asteroid_field(&catalog);
        world.ensure_ship(SCHUTZE, &template);
        let gate_pos = space_object_position(&catalog, "sol_alpha_gate_tau_ceti");
        // Grenzwert 2500 m (inklusiv): exakt am Limit -> Erfolg. Die
        // Tor-Koordinaten sind ganzzahlige Meter (< 2^53), die
        // Rückrechnung auf exakt 2500 m ist damit f64-exakt.
        let an_grenze = gate_pos + DVec3::X * STARGATE_JUMP_PROXIMITY_M;
        assert!(world
            .activate_stargate(SCHUTZE, "sol_alpha_gate_tau_ceti", an_grenze, &catalog)
            .is_ok());
        // Zurück in die Startzone (das Tor liegt dann wieder in der
        // aktuellen Zone); dafür steht das Schiff am Gegenstück-Tor.
        let rueckweg_pos = space_object_position(&catalog, "tau_ceti_gate_sol_alpha");
        world
            .activate_stargate(SCHUTZE, "tau_ceti_gate_sol_alpha", rueckweg_pos, &catalog)
            .expect("Rückweg muss gelingen");
        // 3000 m > 2500 m: abgelehnt, Zone unverändert.
        assert_eq!(
            world.activate_stargate(
                SCHUTZE,
                "sol_alpha_gate_tau_ceti",
                gate_pos + DVec3::X * 3_000.0,
                &catalog
            ),
            Err(CombatError::GateOutOfRange {
                gate_id: "sol_alpha_gate_tau_ceti".to_string(),
                distance_m: 3_000.0,
            })
        );
        assert_eq!(world.ship_zone(SCHUTZE), Some(&ZoneLocation::start_zone()));
    }

    /// v0.1.6.50 (Roadmap 6.9a): Löst das Ziel-Tupel des Tores nicht
    /// auf (defektiertes `target_object_id`), lehnt `activate_stargate`
    /// mit `GateTargetUnresolved` ab — der Zonen-Wechsel passiert nicht
    /// (totale Ablehnung). WHY Manipulation: Ein über `load_from_dir`
    /// geladener Katalog ist fail-fast validiert
    /// (`validate_space_objects`) — der Fehlerpfad ist defensiv und
    /// wird hier durch direkte Katalog-Manipulation erreicht.
    #[test]
    fn activate_stargate_mit_ungueltigem_ziel_tupel_wird_abgelehnt() {
        let template = test_ship_template();
        let mut catalog = test_catalog();
        let mut world = CombatWorld::with_default_asteroid_field(&catalog);
        world.ensure_ship(SCHUTZE, &template);
        let gate_pos = space_object_position(&catalog, "sol_alpha_gate_tau_ceti");
        // Ziel-Objekt-Referenz des Tores absichtlich ungültig machen.
        let system = catalog
            .systems
            .get_mut("sol_alpha")
            .expect("sol_alpha muss im Testkatalog existieren");
        for object in &mut system.space_objects {
            if object.id != "sol_alpha_gate_tau_ceti" {
                continue;
            }
            if let SpaceObjectKind::Stargate {
                target_object_id, ..
            } = &mut object.kind
            {
                *target_object_id = "tor_gibt_es_nicht".to_string();
            }
        }
        assert_eq!(
            world.activate_stargate(SCHUTZE, "sol_alpha_gate_tau_ceti", gate_pos, &catalog),
            Err(CombatError::GateTargetUnresolved {
                gate_id: "sol_alpha_gate_tau_ceti".to_string(),
                target_object_id: "tor_gibt_es_nicht".to_string(),
            })
        );
        // Zone unverändert (totale Ablehnung — kein halber Wechsel).
        assert_eq!(world.ship_zone(SCHUTZE), Some(&ZoneLocation::start_zone()));
    }

    /// v0.5.0 (Prompt 5.1): Der zone-gefilterte Snapshot-Bau zeigt
    /// pro Zone nur die eigenen Entities — Schiffe wandern mit dem
    /// Sprungtor, das Asteroidenfeld bleibt in seiner Zone.
    #[test]
    fn zonen_filterte_snapshots_show_nur_eigene_entities() {
        let template = test_ship_template();
        let catalog = test_catalog();
        let mut world = CombatWorld::with_default_asteroid_field(&catalog);
        world.ensure_ship(SCHUTZE, &template);
        world.ensure_ship(ZIEL, &template);
        let ship_states: HashMap<EntityId, ShipPhysicsState> = HashMap::from([
            (SCHUTZE, ShipPhysicsState::new()),
            (ZIEL, ShipPhysicsState::new()),
        ]);
        let start = ZoneLocation::start_zone();
        let tau_ceti = ZoneLocation {
            system_id: "tau_ceti".to_string(),
            zone_id: "tau_ceti_belt".to_string(),
        };
        // Vor dem Sprung: beide Schiffe + das ganze Feld in der
        // Startzone, in tau_ceti nichts.
        assert_eq!(
            world
                .build_ship_snapshots_in_zone(&ship_states, &template, &start)
                .len(),
            2
        );
        assert_eq!(
            world.asteroid_snapshots_in_zone(&start).len(),
            DEFAULT_ASTEROID_COUNT
        );
        assert!(world
            .build_ship_snapshots_in_zone(&ship_states, &template, &tau_ceti)
            .is_empty());
        assert!(world.asteroid_snapshots_in_zone(&tau_ceti).is_empty());
        assert!(world.wreck_snapshots_in_zone(&tau_ceti).is_empty());
        // ZIEL aktiviert das Sprungtor -> tau_ceti (6.9a: Schiff steht
        // am Tor, Jump-Proximity erfüllt).
        let gate_pos = space_object_position(&catalog, "sol_alpha_gate_tau_ceti");
        world
            .activate_stargate(ZIEL, "sol_alpha_gate_tau_ceti", gate_pos, &catalog)
            .expect("Sprungtor muss aktivierbar sein");
        // Ab jetzt zeigt der Startzone-Snapshot nur noch SCHUTZE …
        let start_snapshots = world.build_ship_snapshots_in_zone(&ship_states, &template, &start);
        assert_eq!(start_snapshots.len(), 1);
        assert_eq!(start_snapshots[0].entity_id, SCHUTZE);
        // … der tau_ceti-Snapshot nur noch ZIEL.
        let tau_snapshots = world.build_ship_snapshots_in_zone(&ship_states, &template, &tau_ceti);
        assert_eq!(tau_snapshots.len(), 1);
        assert_eq!(tau_snapshots[0].entity_id, ZIEL);
        // Das Asteroidenfeld wandelt nicht mit (v1: Startfeld bleibt
        // in der Startzone), ungefiltert bleiben beide Schiffe sichtbar.
        assert_eq!(
            world.asteroid_snapshots_in_zone(&start).len(),
            DEFAULT_ASTEROID_COUNT
        );
        assert!(world.asteroid_snapshots_in_zone(&tau_ceti).is_empty());
        assert_eq!(world.build_ship_snapshots(&ship_states, &template).len(), 2);
    }

    /// v0.5.0 (Prompt 5.1): Das Erz-Wrack erbt die Zone des
    /// erschöpften Asteroiden (Startzone) — der zone-gefilterte
    /// Snapshot zeigt es nur dort.
    #[test]
    fn wrack_erbt_die_zone_seines_asteroiden() {
        let template = test_ship_template();
        let catalog = test_catalog();
        let mut world = CombatWorld::with_default_asteroid_field(&catalog);
        world.ensure_ship(SCHUTZE, &template);
        world.set_fitting(SCHUTZE, ein_mining_laser());
        let asteroid_id = world.asteroid_snapshots()[0].entity_id;
        let positions = HashMap::from([(SCHUTZE, DVec3::ZERO)]);
        assert_eq!(world.lock_target(SCHUTZE, asteroid_id), Ok(()));
        world
            .start_mining(SCHUTZE, &positions, &catalog)
            .expect("Bergbau muss starten");
        // 6 × 1 s à 10 Schaden/s: nach 6 s sind 60 von 60 HP weg.
        for _ in 0..5 {
            world.tick(1.0, &positions, &catalog);
        }
        let report = world.tick(1.0, &positions, &catalog);
        assert_eq!(report.depleted_asteroids, vec![asteroid_id]);
        assert_eq!(world.wreck_snapshots().len(), 1);
        let start = ZoneLocation::start_zone();
        let fremde_zone = ZoneLocation {
            system_id: "tau_ceti".to_string(),
            zone_id: "tau_ceti_belt".to_string(),
        };
        assert_eq!(world.wreck_snapshots_in_zone(&start).len(), 1);
        assert!(world.wreck_snapshots_in_zone(&fremde_zone).is_empty());
    }

    /// v0.1.5.6 (Prompt 5.7, Schritt C.1): Der Cruise-Zustandsbaum
    /// durchläuft nach 1,5 s Laden die Phase `Active` mit vollem
    /// Multiplikator; nach Loslassen entlädt er und ist nach 2,0 s
    /// wieder `Off`. Ein laufender Bergbau stoppt beim Einschalten der
    /// Cruise-Engine sofort (Ziel-Lock bleibt).
    #[test]
    fn cruise_engine_durchnimmt_lade_und_entlade_phasen() {
        let template = test_ship_template();
        let catalog = test_catalog();
        let mut world = CombatWorld::with_default_asteroid_field(&catalog);
        world.ensure_ship(SCHUTZE, &template);
        // Bergbau vorab aktivieren — der Cruise-Einschalter muss es
        // stoppen (Sperrwirkung greift konsistent).
        world.set_fitting(SCHUTZE, ein_mining_laser());
        let asteroid_id = world.asteroid_snapshots()[0].entity_id;
        let positions = HashMap::from([(SCHUTZE, DVec3::ZERO)]);
        assert_eq!(world.lock_target(SCHUTZE, asteroid_id), Ok(()));
        world
            .start_mining(SCHUTZE, &positions, &catalog)
            .expect("Bergbau muss starten");
        assert_eq!(world.cruise_phase(SCHUTZE), Some(CruisePhase::Off));
        // Einschalten: Bergbau stoppt sofort, Phase geht auf Charging.
        world.toggle_cruise(SCHUTZE, true);
        assert!(!world.ships[&SCHUTZE].mining);
        assert_eq!(world.cruise_phase(SCHUTZE), Some(CruisePhase::Charging));
        // Nach 1,5 s Ladezeit: volle Boost-Geschwindigkeit.
        world.tick(1.5, &positions, &catalog);
        assert_eq!(world.cruise_phase(SCHUTZE), Some(CruisePhase::Active));
        assert_eq!(world.cruise_speed_multiplier(SCHUTZE), 1.5);
        // Loslassen: Entlade-Phase mit abgesunkenem Limit.
        world.toggle_cruise(SCHUTZE, false);
        assert_eq!(world.cruise_phase(SCHUTZE), Some(CruisePhase::Discharging));
        assert_eq!(world.cruise_speed_multiplier(SCHUTZE), 1.0);
        world.tick(2.0, &positions, &catalog);
        assert_eq!(world.cruise_phase(SCHUTZE), Some(CruisePhase::Off));
        // Unbekanntes Schiff: Accessoren liefern defensiv Neutralwerte.
        assert_eq!(world.cruise_phase(u64::MAX), None);
        assert_eq!(world.cruise_speed_multiplier(u64::MAX), 1.0);
        world.toggle_cruise(u64::MAX, true); // No-op
    }

    /// v0.1.5.6 (Prompt 5.7, Schritt C.1): Solange die Cruise-Engine
    /// lädt oder aktiv ist, lehnen `fire_weapons` und `start_mining`
    /// mit `CombatError::CruiseActive` ab.
    #[test]
    fn cruise_blockiert_feuer_und_bergbau() {
        let template = test_ship_template();
        let catalog = test_catalog();
        let mut world = CombatWorld::with_default_asteroid_field(&catalog);
        world.ensure_ship(SCHUTZE, &template);
        world.ensure_ship(ZIEL, &template);
        world.set_fitting(SCHUTZE, drei_laser());
        let positions =
            HashMap::from([(SCHUTZE, DVec3::ZERO), (ZIEL, -DVec3::new(100.0, 0.0, 0.0))]);
        // Vorab-Bedingung: Ohne Cruise-Engine feuern beide frei (nur
        // damit die Sperre eindeutig isoliert prüfbar ist).
        assert_eq!(world.lock_target(SCHUTZE, ZIEL), Ok(()));
        assert!(world.fire_weapons(SCHUTZE, &positions, &catalog).is_ok());
        // Cruise einschalten: das Feuern ist gesperrt.
        world.toggle_cruise(SCHUTZE, true);
        assert!(matches!(
            world.fire_weapons(SCHUTZE, &positions, &catalog),
            Err(CombatError::CruiseActive)
        ));
        // Nach abgeschlossenem Laden bleibt die Sperre (Phase Active).
        world.tick(1.5, &positions, &catalog);
        assert_eq!(world.cruise_phase(SCHUTZE), Some(CruisePhase::Active));
        assert!(matches!(
            world.fire_weapons(SCHUTZE, &positions, &catalog),
            Err(CombatError::CruiseActive)
        ));
        // Auch StartMining läuft in die gleiche Sperre.
        let asteroid_id = world.asteroid_snapshots()[0].entity_id;
        assert_eq!(world.lock_target(SCHUTZE, asteroid_id), Ok(()));
        world.set_fitting(SCHUTZE, ein_mining_laser());
        assert!(matches!(
            world.start_mining(SCHUTZE, &positions, &catalog),
            Err(CombatError::CruiseActive)
        ));
        // Nach Entladen ist wieder alles freigegeben.
        world.toggle_cruise(SCHUTZE, false);
        world.tick(2.0, &positions, &catalog);
        assert_eq!(world.cruise_phase(SCHUTZE), Some(CruisePhase::Off));
        // Das Fitting steht für den Bergbau-Check auf dem Mining-Laser —
        // für den Schluss-Feuer wieder drei Laser mounten.
        world.set_fitting(SCHUTZE, drei_laser());
        assert_eq!(world.lock_target(SCHUTZE, ZIEL), Ok(()));
        assert!(world.fire_weapons(SCHUTZE, &positions, &catalog).is_ok());
    }

    /// v0.1.5.6 (Prompt 5.7, Schritt C.1): Warp und Sprungtor lassen
    /// die Cruise-Engine unangetastet — ein aktiver Boost überlebt
    /// beide Zonenwechsel (der Zustand hängt an der CombatWorld, nicht
    /// an Physik oder Zone).
    #[test]
    fn cruise_uebersteht_warp_und_stargate() {
        let template = test_ship_template();
        let catalog = test_catalog();
        let mut world = CombatWorld::with_default_asteroid_field(&catalog);
        world.ensure_ship(SCHUTZE, &template);
        // Lade-Vorgang abschließen: Phase Active mit vollem Boost.
        world.toggle_cruise(SCHUTZE, true);
        world.tick(1.5, &HashMap::new(), &catalog);
        assert_eq!(world.cruise_phase(SCHUTZE), Some(CruisePhase::Active));
        // Warp in die eigene Zone (gleiches System): erlaubt, Boost bleibt.
        assert_eq!(
            world.warp_to_zone(SCHUTZE, DEFAULT_ZONE_ID, &catalog),
            Ok(ZoneLocation::start_zone())
        );
        assert_eq!(world.cruise_phase(SCHUTZE), Some(CruisePhase::Active));
        // Stargate-Sprung aus der Startzone: auch hier bleibt der Boost
        // (6.9a: Schiff steht am Tor, Jump-Proximity erfüllt).
        let gate_pos = space_object_position(&catalog, "sol_alpha_gate_tau_ceti");
        let ziel_zone = world
            .activate_stargate(SCHUTZE, "sol_alpha_gate_tau_ceti", gate_pos, &catalog)
            .expect("Sprungtor der Startzone muss aktivierbar sein");
        assert_eq!(ziel_zone.system_id, "tau_ceti");
        assert_eq!(ziel_zone.zone_id, "tau_ceti_belt");
        assert_eq!(world.cruise_phase(SCHUTZE), Some(CruisePhase::Active));
        assert_eq!(world.cruise_speed_multiplier(SCHUTZE), 1.5);
    }

    /// v0.1.6.51 (Roadmap 6.9b): Ein gate-getarntes Ziel ist unverwundbar
    /// (EVE absolute Invulnerability) — `fire_weapons` verweigert mit
    /// `CombatError::Cloaked`, die HP bleiben unangetastet.
    #[test]
    fn cloaked_ziel_verweigert_waffenbeschuss() {
        let template = test_ship_template();
        let catalog = test_catalog();
        let positions =
            HashMap::from([(SCHUTZE, DVec3::ZERO), (ZIEL, DVec3::new(100.0, 0.0, 0.0))]);
        let mut world = CombatWorld::new();
        world.ensure_ship(SCHUTZE, &template);
        world.ensure_ship(ZIEL, &template);
        world.set_fitting(SCHUTZE, drei_laser());
        world
            .lock_target(SCHUTZE, ZIEL)
            .expect("Lock muss gelingen");
        // Ziel gate-getarnt (Cloak läuft noch).
        world
            .ships
            .get_mut(&ZIEL)
            .expect("Ziel existiert")
            .cloak_until_ms = epoch_ms_now() + GATE_CLOAK_MS;
        assert!(world.is_cloaked(ZIEL));
        // Beschuss wird verweigert; HP bleiben voll.
        assert_eq!(
            world.fire_weapons(SCHUTZE, &positions, &catalog),
            Err(CombatError::Cloaked { entity_id: ZIEL })
        );
        let ziel = &world.ships[&ZIEL];
        assert_eq!(ziel.damage.shield_hp, template.max_shield_hp);
        assert_eq!(ziel.damage.hull_hp, template.max_hull_hp);
    }

    /// v0.1.6.51 (Roadmap 6.9b): `is_cloaked` ist die Grundlage für den
    /// Kollisionsskip in `crate::net` (gecloakte Schiffe kollidieren
    /// nicht und nehmen keinen Kollisionsschaden). Fixiert den
    /// Zustandsübergang, auf dem der Skip aufsetzt.
    #[test]
    fn is_cloaked_ist_die_grundlage_fuer_den_kollisionsskip() {
        let template = test_ship_template();
        let mut world = CombatWorld::new();
        world.ensure_ship(ZIEL, &template);
        // Frisches Schiff: nicht gecloakt (Kollisionen wirken).
        assert!(!world.is_cloaked(ZIEL));
        // Cloak läuft: net.rs überspringt Kollision + Schaden.
        world
            .ships
            .get_mut(&ZIEL)
            .expect("Ziel existiert")
            .cloak_until_ms = epoch_ms_now() + GATE_CLOAK_MS;
        assert!(world.is_cloaked(ZIEL));
        // Abgelaufen: nicht mehr gecloakt.
        world
            .ships
            .get_mut(&ZIEL)
            .expect("Ziel existiert")
            .cloak_until_ms = epoch_ms_now().saturating_sub(1_000);
        assert!(!world.is_cloaked(ZIEL));
    }

    /// v0.1.6.51 (Roadmap 6.9b): Läuft der Cloak ab (`cloak_until_ms` in
    /// der Vergangenheit), ist das Ziel wieder verwundbar.
    #[test]
    fn cloak_laesst_sich_ausheizen() {
        let template = test_ship_template();
        let catalog = test_catalog();
        let positions =
            HashMap::from([(SCHUTZE, DVec3::ZERO), (ZIEL, DVec3::new(100.0, 0.0, 0.0))]);
        let mut world = CombatWorld::new();
        world.ensure_ship(SCHUTZE, &template);
        world.ensure_ship(ZIEL, &template);
        world.set_fitting(SCHUTZE, drei_laser());
        world
            .lock_target(SCHUTZE, ZIEL)
            .expect("Lock muss gelingen");
        // Cloak bereits abgelaufen (1 s in der Vergangenheit).
        world
            .ships
            .get_mut(&ZIEL)
            .expect("Ziel existiert")
            .cloak_until_ms = epoch_ms_now().saturating_sub(1_000);
        assert!(!world.is_cloaked(ZIEL));
        // Beschuss wirkt wieder (75 Schaden auf den Schild).
        world
            .fire_weapons(SCHUTZE, &positions, &catalog)
            .expect("Salve muss feuern");
        assert_eq!(
            world.ships[&ZIEL].damage.shield_hp,
            template.max_shield_hp - 75.0
        );
    }

    /// v0.1.6.51 (Roadmap 6.9b): Eigenes Feuer bricht den eigenen
    /// Gate-Cloak sofort und setzt den Weapon-Timer (Sprungtor-Sperre).
    #[test]
    fn eigenes_feuer_bricht_den_cloak_und_setzt_weapon_timer() {
        let template = test_ship_template();
        let catalog = test_catalog();
        let positions =
            HashMap::from([(SCHUTZE, DVec3::ZERO), (ZIEL, DVec3::new(100.0, 0.0, 0.0))]);
        let mut world = CombatWorld::new();
        world.ensure_ship(SCHUTZE, &template);
        world.ensure_ship(ZIEL, &template);
        world.set_fitting(SCHUTZE, drei_laser());
        world
            .lock_target(SCHUTZE, ZIEL)
            .expect("Lock muss gelingen");
        // Schütze ist selbst gecloakt.
        world
            .ships
            .get_mut(&SCHUTZE)
            .expect("Schütze existiert")
            .cloak_until_ms = epoch_ms_now() + GATE_CLOAK_MS;
        assert!(world.is_cloaked(SCHUTZE));
        // Salve aufs (ungecloakte) Ziel -> Erfolg, Cloak bricht.
        world
            .fire_weapons(SCHUTZE, &positions, &catalog)
            .expect("Salve muss feuern");
        assert!(!world.is_cloaked(SCHUTZE), "Eigenes Feuer bricht den Cloak");
        assert_eq!(world.ships[&SCHUTZE].cloak_until_ms, 0);
        assert_ne!(world.ships[&SCHUTZE].last_aggression_ms, 0);
    }

    /// v0.1.6.51 (Roadmap 6.9b): `cloak_remaining_ms` im Snapshot
    /// sättigt bei `u32::MAX` (beliebig weit in der Zukunft liegender
    /// Cloak); ein frisches Schiff meldet 0, ein normaler Cloak den
    /// Restwert (~60 s).
    #[test]
    fn snapshot_cloak_remaining_saturiert_bei_u32_max() {
        let template = test_ship_template();
        let ship_states: HashMap<EntityId, ShipPhysicsState> =
            HashMap::from([(SCHUTZE, ShipPhysicsState::new())]);
        let mut welt = CombatWorld::new();
        welt.ensure_ship(SCHUTZE, &template);
        // Frisches Schiff: 0 (nie gecloakt).
        let snaps = welt.build_ship_snapshots(&ship_states, &template);
        assert_eq!(snaps[0].cloak_remaining_ms, 0);
        // Normaler Cloak (60 s): Restwert ~60 s (nicht gesättigt).
        welt.ships
            .get_mut(&SCHUTZE)
            .expect("Schütze existiert")
            .cloak_until_ms = epoch_ms_now() + GATE_CLOAK_MS;
        let snaps = welt.build_ship_snapshots(&ship_states, &template);
        let remaining = snaps[0].cloak_remaining_ms;
        assert!(
            (55_000..=60_000).contains(&remaining),
            "Cloak-Restwert muss ~60 s sein, war {remaining}"
        );
        // u64::MAX (weit in der Zukunft): Remaining > u32::MAX => Sättigung.
        welt.ships
            .get_mut(&SCHUTZE)
            .expect("Schütze existiert")
            .cloak_until_ms = u64::MAX;
        let snaps = welt.build_ship_snapshots(&ship_states, &template);
        assert_eq!(snaps[0].cloak_remaining_ms, u32::MAX);
    }

    /// v0.1.6.51 (Roadmap 6.9b): Wer frisch eigenes PvP-Feuer abgesetzt
    /// hat, kann nicht springen (`CombatError::WeaponTimerActive`); die
    /// Zone bleibt unverändert (totale Ablehnung).
    #[test]
    fn weapon_timer_blockiert_sprungtor() {
        let template = test_ship_template();
        let catalog = test_catalog();
        let positions =
            HashMap::from([(SCHUTZE, DVec3::ZERO), (ZIEL, DVec3::new(100.0, 0.0, 0.0))]);
        let mut world = CombatWorld::with_default_asteroid_field(&catalog);
        world.ensure_ship(SCHUTZE, &template);
        world.ensure_ship(ZIEL, &template);
        world.set_fitting(SCHUTZE, drei_laser());
        world
            .lock_target(SCHUTZE, ZIEL)
            .expect("Lock muss gelingen");
        // PvP-Feuer -> Weapon-Timer startet.
        world
            .fire_weapons(SCHUTZE, &positions, &catalog)
            .expect("Salve muss feuern");
        assert_ne!(world.ships[&SCHUTZE].last_aggression_ms, 0);
        // Sprungtor direkt danach -> Sperre (Weapon-Timer aktiv).
        let gate_pos = space_object_position(&catalog, "sol_alpha_gate_tau_ceti");
        assert_eq!(
            world.activate_stargate(SCHUTZE, "sol_alpha_gate_tau_ceti", gate_pos, &catalog),
            Err(CombatError::WeaponTimerActive)
        );
        assert_eq!(world.ship_zone(SCHUTZE), Some(&ZoneLocation::start_zone()));
    }

    /// v0.1.6.51 (Roadmap 6.9b): Läuft der Weapon-Timer ab
    /// (`last_aggression_ms` älter als `WEAPON_TIMER_MS`), ist das
    /// Sprungtor wieder frei — und der erfolgreiche Sprung gewährt den
    /// Gate-Cloak.
    #[test]
    fn weapon_timer_laesst_sich_ausheizen_und_sprung_gewaehrt_cloak() {
        let template = test_ship_template();
        let catalog = test_catalog();
        let mut world = CombatWorld::with_default_asteroid_field(&catalog);
        world.ensure_ship(SCHUTZE, &template);
        // Weapon-Timer bereits abgelaufen (älter als WEAPON_TIMER_MS).
        world
            .ships
            .get_mut(&SCHUTZE)
            .expect("Schütze existiert")
            .last_aggression_ms = epoch_ms_now().saturating_sub(WEAPON_TIMER_MS + 1_000);
        let gate_pos = space_object_position(&catalog, "sol_alpha_gate_tau_ceti");
        world
            .activate_stargate(SCHUTZE, "sol_alpha_gate_tau_ceti", gate_pos, &catalog)
            .expect("Sprungtor nach abgelaufenem Weapon-Timer muss aktivierbar sein");
        assert!(
            world.is_cloaked(SCHUTZE),
            "Erfolgreicher Sprung gewährt Cloak"
        );
    }

    /// v0.1.6.51 (Roadmap 6.9b): Bergbau setzt den Weapon-Timer NICHT
    /// (`last_aggression_ms` bleibt 0) — das Sprungtor ist trotz
    /// laufendem Bergbau sofort nutzbar.
    #[test]
    fn bergbau_setzt_keinen_weapon_timer() {
        let template = test_ship_template();
        let catalog = test_catalog();
        let positions = HashMap::from([(SCHUTZE, DVec3::ZERO)]);
        let mut world = CombatWorld::with_default_asteroid_field(&catalog);
        world.ensure_ship(SCHUTZE, &template);
        world.set_fitting(SCHUTZE, ein_mining_laser());
        let asteroid_id = world.asteroid_snapshots()[0].entity_id;
        world
            .lock_target(SCHUTZE, asteroid_id)
            .expect("Lock muss gelingen");
        world
            .start_mining(SCHUTZE, &positions, &catalog)
            .expect("Bergbau muss starten");
        world.tick(1.0, &positions, &catalog);
        // Weapon-Timer wurde durch den Bergbau nicht gesetzt.
        assert_eq!(world.ships[&SCHUTZE].last_aggression_ms, 0);
        // Sprungtor trotz Bergbau sofort nutzbar.
        let gate_pos = space_object_position(&catalog, "sol_alpha_gate_tau_ceti");
        world
            .activate_stargate(SCHUTZE, "sol_alpha_gate_tau_ceti", gate_pos, &catalog)
            .expect("Bergbau darf das Sprungtor nicht sperren");
    }
}
