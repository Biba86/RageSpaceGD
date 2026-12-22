//! Statische Spieldaten-Vorlagen (Schiff & Module) als RON-Dateien.
//
//! Schritt 2.1 (v0.2.0): [`ShipTemplate`] und [`ModuleTemplate`] definieren
//! die Basisdaten eines Schiffstyps bzw. Ausrüstungsstücks (Masse, Schub,
//! Trägheitsdämpfer, Powergrid, CPU, Capacitor, Slots). [`GameCatalog`]
//! verwaltet beide Vorlagenklassen nach `id`. Die Vorlagen liegen als
//! menschenlesbare `ron`-Dateien unter `assets_data/` (Beispiele:
//! `assets_data/ships/frigate_01.ron`, `assets_data/modules/laser_01.ron`)
//! und werden beim Serverstart geladen.
//
//! RON ("Rusty Object Notation") ist ein Serde-Format: dieselben Structs
//! bleiben für JSON/TOML etc. wiederverwendbar, sobald Bedarf besteht.
//!
//! v0.4.1 (Prompt 4.2): [`ShipTemplate`] trägt die maximalen
//! Trefferpunkte der drei Kampfschichten (Schild/Panzerung/Rumpf);
//! [`ModuleTemplate`] trägt die Funktion ([`ModuleKind`], Schaden,
//! Reichweite) für Waffen und Bergbau-Laser.
//!
//! v0.5.0 (Prompt 5.1): [`StarSystemTemplate`] bündelt Zonen
//! ([`ZoneTemplate`] mit [`ZoneKind`]) und Sprungtore
//! ([`StargateTemplate`]); [`GameCatalog::systems`] verwaltet sie nach
//! System-ID (`assets_data/systems/*.ron`) und `load_from_dir` validiert
//! die Querverweise fail-fast ([`GameCatalog::validate_systems`]).
//!
//! v0.5.2 (Prompt 5.3): [`EconomyConfig`] bündelt die Wirtschafts-
//! Parameter (Broker-Gebühr, Umsatzsteuer, Startguthaben) aus
//! `assets_data/economy.ron`; [`ZoneKind::Station`] markiert andockbare
//! Raumstationen (Hangar-Transfers); [`ShipTemplate::cargo_capacity_kg`]
//! begrenzt den Frachtraum eines Schiffstyps.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Slot-Kategorie für Module (Fitting-Layout eines Schiffstyps).
//
/// In v0.2.0 rein deklarativ; die eigentliche Fitting-Validierung folgt in
/// einem späteren Schritt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SlotType {
    /// High-Slots (Harte Außenstelle, z. B. Waffen).
    High,
    /// Mid-Slots (Mittlere Außenstelle, z. B. Mittelgeräte).
    Mid,
    /// Low-Slots (Innenhülle, z. B. Antriebe oder Versorgung).
    Low,
}

/// Funktionale Kategorie eines Moduls (Prompt 4.2, v0.4.1).
//
/// Steuert, wie die serverseitige `CombatWorld` das Modul behandelt:
/// Waffen feuern auf Schiffe (`damage` pro Schuss), Bergbau-Laser
/// bauen Asteroiden ab (`damage` Trefferpunkte pro Sekunde).
/// [`ModuleKind::Utility`]-Module (Serde-Default) haben keine
/// Kampf- oder Bauwirkung.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ModuleKind {
    /// Waffe: feuert mit `damage` Schaden pro Schuss auf Schiffe
    /// (verbraucht `capacitor_cost_gj` aus dem Capacitor, max.
    /// Reichweite `range_m`).
    Weapon,
    /// Bergbau-Laser: baut Asteroiden mit `damage` Trefferpunkten pro
    /// Sekunde ab (max. Reichweite `range_m`).
    Mining,
    /// Utility-/Versorgungsmodul ohne Kampf- oder Bauwirkung.
    /// Serde-Default: ein in der `.ron`-Datei fehlendes `module_kind`
    /// zählt als `Utility` (Rückwärtskompatibilität).
    #[default]
    Utility,
}

/// Slot-Layout: Anzahl der verfügbaren Slots pro Kategorie.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShipSlots {
    /// Anzahl High-Slots.
    pub high: u8,
    /// Anzahl Mid-Slots.
    pub mid: u8,
    /// Anzahl Low-Slots.
    pub low: u8,
}

/// Schiffsvorlage: statische Basisdaten eines Schiffstyps.
//
/// Die Werte stammen aus den `.ron`-Dateien unter `assets_data/ships/`;
/// die Physik (Schub, Dämpfung, Slots) wird ab Schritt 2.2 verwendet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShipTemplate {
    /// Eindeutige technische ID (z. B. `"frigate_01"`).
    pub id: String,
    /// Anzeigename (UI/Logging).
    pub name: String,
    /// Leermasse in kg.
    pub mass_kg: f32,
    /// Maximaler Hauptschub in Newton (Betrag).
    pub max_thrust_n: f32,
    /// Maximale Rotationsbeschleunigung in rad/s².
    pub angular_accel_rad_s2: f32,
    /// Höchstgeschwindigkeit des Trägheitsdämpfers in m/s.
    pub max_speed_m_s: f32,
    /// Trägheitsdämpfung als Faktor (1.0 = reibungsfrei, kleiner = stärker).
    pub inertia_damping: f32,
    /// Powergrid-Erzeugung in MW.
    pub powergrid_mw: f32,
    /// CPU-Leistung in TeraFLOPS.
    pub cpu_tf: f32,
    /// Capacitor-Puffer in Giga-Joule.
    pub capacitor_gj: f32,
    /// Maximale Schild-Trefferpunkte (Prompt 4.2, v0.4.1): 1. Schicht
    /// der Schadens-Kaskade Schild -> Panzerung -> Rumpf (siehe
    /// [`crate::combat`]). Pflichtfeld — eine Vorlage ohne die drei
    /// Felder scheitert beim Laden (Fail-fast wie bei allen anderen).
    pub max_shield_hp: f32,
    /// Maximale Panzerungs-Trefferpunkte (2. Schicht der Kaskade).
    pub max_armor_hp: f32,
    /// Maximale Rumpf-Trefferpunkte (3. Schicht); bei 0 ist das Schiff
    /// zerstört und droppt ein Wrack (Loot-Container).
    pub max_hull_hp: f32,
    /// Frachtraum-Kapazität in kg (v0.5.2, Prompt 5.3): Limit für den
    /// Bergbau-Einsack und Hangar-Transfers (Schiff <-> Raumstation).
    /// `#[serde(default)]` => 0.0 (kein Frachtraum) für Vorlagen ohne
    /// Angabe — rückwärtskompatibel.
    #[serde(default)]
    pub cargo_capacity_kg: f32,
    /// Verfügbare Fitting-Slots.
    pub slots: ShipSlots,
}

impl ShipTemplate {
    /// Parst eine [`ShipTemplate`] aus einem RON-String.
    pub fn from_ron_str(text: &str) -> Result<Self, TemplateError> {
        Ok(ron::from_str(text)?)
    }

    /// Lädt eine [`ShipTemplate`] aus einer RON-Datei.
    pub fn load_from_file(path: impl AsRef<Path>) -> Result<Self, TemplateError> {
        let text = std::fs::read_to_string(path)?;
        Self::from_ron_str(&text)
    }
}

/// Modulvorlage: Ausrüstungsstück, das in genau einen Slot passt.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModuleTemplate {
    /// Eindeutige technische ID (z. B. `"laser_01"`).
    pub id: String,
    /// Anzeigename (UI/Logging).
    pub name: String,
    /// Slot-Kategorie, in die das Modul passt.
    pub slot_type: SlotType,
    /// Powergrid-Verbrauch in MW.
    pub powergrid_usage_mw: f32,
    /// CPU-Belegung in TeraFLOPS.
    pub cpu_usage_tf: f32,
    /// Energiekosten pro Aktivierung in Giga-Joule (aus dem Capacitor).
    pub capacitor_cost_gj: f32,
    /// Masse des Moduls in kg (Prompt 4.1, v0.4.0).
    ///
    /// Fließt in die Effective-Masse ein (Leermasse + Modulmassen, siehe
    /// [`crate::fitting`]). Dank `#[serde(default)]` zählt ein in der
    /// `.ron`-Datei fehlendes Feld als 0 kg — bestehende Dateien ohne
    /// Massenangabe bleiben rückwärtskompatibel.
    #[serde(default)]
    pub mass_kg: f32,
    /// Funktionale Kategorie (Prompt 4.2, v0.4.1): Waffe / Bergbau /
    /// Utility. Dank `#[serde(default)]` zählt ein fehlendes Feld als
    /// [`ModuleKind::Utility`] — bestehende `.ron`-Dateien bleiben
    /// rückwärtskompatibel.
    #[serde(default)]
    pub module_kind: ModuleKind,
    /// Schaden: bei [`ModuleKind::Weapon`] pro Schuss, bei
    /// [`ModuleKind::Mining`] Trefferpunkte pro Sekunde.
    /// `#[serde(default)]` => 0.0 (wirkungslos).
    #[serde(default)]
    pub damage: f32,
    /// Effektiv-Reichweite in Metern (Waffe: Zielentfernung zum Schiff;
    /// Bergbau-Laser: Entfernung zum Asteroiden). `#[serde(default)]`
    /// => 0.0 (nur in 0 m Entfernung wirkbar).
    #[serde(default)]
    pub range_m: f32,
}

impl ModuleTemplate {
    /// Parst eine [`ModuleTemplate`] aus einem RON-String.
    pub fn from_ron_str(text: &str) -> Result<Self, TemplateError> {
        Ok(ron::from_str(text)?)
    }

    /// Lädt eine [`ModuleTemplate`] aus einer RON-Datei.
    pub fn load_from_file(path: impl AsRef<Path>) -> Result<Self, TemplateError> {
        let text = std::fs::read_to_string(path)?;
        Self::from_ron_str(&text)
    }

    /// `true`, wenn das Modul eine Waffe ist (Prompt 4.2): feuert mit
    /// `damage` Schaden pro Schuss auf Schiffe.
    pub fn is_weapon(&self) -> bool {
        self.module_kind == ModuleKind::Weapon
    }

    /// `true`, wenn das Modul ein Bergbau-Laser ist (Prompt 4.2):
    /// baut Asteroiden mit `damage` Trefferpunkten pro Sekunde ab.
    pub fn is_mining(&self) -> bool {
        self.module_kind == ModuleKind::Mining
    }
}

/// Ökonomie-Konfiguration (v0.5.2, Prompt 5.3).
//
/// Bündelt die drei globalen Wirtschafts-Parameter, die sonst hartkodiert
/// wären: die Broker-Gebühr (Anteil am Brutto einer Markt-Order), die
/// Umsatzsteuer (Anteil am Brutto nach Broker-Gebühr) und das
/// Startguthaben jedes neuen Spielerkontos. Geladen aus
/// `assets_data/economy.ron` (siehe [`GameCatalog::load_from_dir`]);
/// ungültige Werte (Gebühren außerhalb 0.0..=100.0, negatives
/// Startguthaben) scheitern beim Laden fail-fast
/// ([`TemplateError::Validation`]).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EconomyConfig {
    /// Broker-Gebühr in Prozent vom Bruttoumsatz einer Markt-Order
    /// (0.0 ..= 100.0).
    pub broker_fee_percent: f64,
    /// Umsatzsteuer in Prozent auf den Brutto-Umsatz nach Broker-Gebühr
    /// (0.0 ..= 100.0).
    pub sales_tax_percent: f64,
    /// Startguthaben (Credits) jedes neuen Spielerkontos (>= 0).
    pub starting_credits: i64,
}

impl EconomyConfig {
    /// Neutrale Konfiguration: 0 % Gebühren, 1000 Start-Credits.
    ///
    /// Bewusst als `const fn` — Compile-Time-Konstanten können daraus
    /// ableiten (z. B. `ragespace_server::persistence::STARTING_CREDITS`).
    pub const fn new_default() -> Self {
        Self {
            broker_fee_percent: 0.0,
            sales_tax_percent: 0.0,
            starting_credits: 1_000,
        }
    }

    /// Parst eine [`EconomyConfig`] aus einem RON-String.
    pub fn from_ron_str(text: &str) -> Result<Self, TemplateError> {
        Ok(ron::from_str(text)?)
    }

    /// Lädt eine [`EconomyConfig`] aus einer RON-Datei.
    pub fn load_from_file(path: impl AsRef<Path>) -> Result<Self, TemplateError> {
        let text = std::fs::read_to_string(path)?;
        Self::from_ron_str(&text)
    }

    /// Fail-fast-Wertebereich (v0.5.2): Gebühren in `0.0 ..= 100.0`
    /// (NaN wird abgelehnt, da die Bereichsprüfung es ausschließt),
    /// Startguthaben >= 0.
    pub fn validate(&self) -> Result<(), TemplateError> {
        if !(0.0..=100.0).contains(&self.broker_fee_percent) {
            return Err(TemplateError::Validation(format!(
                "broker_fee_percent muss in 0.0..=100.0 liegen, bekam {}",
                self.broker_fee_percent
            )));
        }
        if !(0.0..=100.0).contains(&self.sales_tax_percent) {
            return Err(TemplateError::Validation(format!(
                "sales_tax_percent muss in 0.0..=100.0 liegen, bekam {}",
                self.sales_tax_percent
            )));
        }
        if self.starting_credits < 0 {
            return Err(TemplateError::Validation(format!(
                "starting_credits muss >= 0 sein, bekam {}",
                self.starting_credits
            )));
        }
        Ok(())
    }
}

impl Default for EconomyConfig {
    /// Neutral ([`EconomyConfig::new_default`]); bewusst nicht
    /// `#[derive(Default)]`, weil der Typ-Default von `i64` (0) kein
    /// sinnvolles Startguthaben wäre.
    fn default() -> Self {
        Self::new_default()
    }
}

/// Zonen-Art innerhalb eines Sternsystems (Prompt 5.1, v0.5.0).
//
/// Steuert die serverseitige Welt-Generierung:
/// [`ZoneKind::AsteroidBelt`] spannt einen deterministischen Ring aus
/// Asteroiden auf (siehe `combat::CombatWorld`), [`ZoneKind::OpenSpace`]
/// bleibt leer (nur Schiffe/Wracks im Zeitverlauf); [`ZoneKind::Station`]
/// (v0.5.2, Prompt 5.3) ist eine andockbare Raumstation für
/// Hangar-Transfers und generiert ebenfalls keine Welt-Objekte.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ZoneKind {
    /// Asteroidengürtel: der Server spannt `asteroid_count` Asteroiden in
    /// einem deterministischen Ring um den Ursprung der Zone auf.
    AsteroidBelt {
        /// Anzahl Asteroiden im Ring (Welt-Generierung; 0 = kein Ring).
        asteroid_count: u32,
    },
    /// Offener Raum: keine statischen Welt-Objekte.
    OpenSpace,
    /// Raumstation (v0.5.2, Prompt 5.3): andockbar — in dieser Zone
    /// funktionieren Hangar-Transfers zwischen dem Laderaum des Schiffs
    /// und dem Hangar der Station (siehe `ragespace_server::net` und
    /// `ragespace_server::persistence`). Keine statische
    /// Welt-Generierung.
    Station,
}

/// Zonen-Vorlage: benannter Bereich innerhalb eines Sternsystems
/// (AOI-Einheit, Prompt 5.1, v0.5.0).
//
/// Der Server führt den Welt-Zustand pro Zone und sendet einem Client nur
/// die Entities seiner aktuellen Zone im `WorldSnapshot` (zone-gefilterter
/// Broadcast). Die Zone selbst trägt keine Koordinaten — alle Entities
/// einer Zone leben lokal um deren Ursprung (0, 0, 0).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ZoneTemplate {
    /// Eindeutige technische ID (z. B. `"sol_alpha_belt"`); katalogweit
    /// eindeutig über alle Systeme hinweg (Fail-fast-Validierung beim
    /// Laden, siehe [`GameCatalog::validate_systems`]).
    pub id: String,
    /// Anzeigename (UI/Logging).
    pub name: String,
    /// ID des Heimat-Sternsystems — muss mit dem System übereinstimmen,
    /// in dem die Zone gespeichert ist (Fail-fast-Validierung beim Laden).
    pub system_id: String,
    /// Zonen-Art: steuert die Welt-Generierung (Asteroiden-Ring vs.
    /// offener Raum).
    pub kind: ZoneKind,
}

impl ZoneTemplate {
    /// Parst eine [`ZoneTemplate`] aus einem RON-String.
    pub fn from_ron_str(text: &str) -> Result<Self, TemplateError> {
        Ok(ron::from_str(text)?)
    }

    /// Lädt eine [`ZoneTemplate`] aus einer RON-Datei.
    pub fn load_from_file(path: impl AsRef<Path>) -> Result<Self, TemplateError> {
        let text = std::fs::read_to_string(path)?;
        Self::from_ron_str(&text)
    }
}

/// Sprungtor (Prompt 5.1, v0.5.0): verbindet eine Zone mit einer
/// Ziel-Zone (im selben oder einem anderen Sternsystem).
//
/// Das Tor ist in v0.5.0 eine reine Katalog-Entität (keine Welt-Position):
/// Der Client sendet seine ID per `ClientMessage::ActivateStargate`, der
/// Server prüft serverautoritär, dass das Tor in der aktuellen Zone des
/// Senders liegt, und warpht ihn ins Ziel.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StargateTemplate {
    /// Eindeutige technische ID (z. B. `"sol_alpha_gate_tau_ceti"`);
    /// katalogweit eindeutig über alle Systeme hinweg (Fail-fast-
    /// Validierung beim Laden).
    pub id: String,
    /// Anzeigename (UI/Logging).
    pub name: String,
    /// Zone, in der das Tor physisch liegt — muss im Heimat-System
    /// existieren (Fail-fast-Validierung beim Laden).
    pub zone_id: String,
    /// ID des Zielsystems — muss im Katalog existieren (Fail-fast-
    /// Validierung beim Laden).
    pub target_system_id: String,
    /// ID der Ziel-Zone — muss im Zielsystem existieren (Fail-fast-
    /// Validierung beim Laden).
    pub target_zone_id: String,
}

impl StargateTemplate {
    /// Parst eine [`StargateTemplate`] aus einem RON-String.
    pub fn from_ron_str(text: &str) -> Result<Self, TemplateError> {
        Ok(ron::from_str(text)?)
    }

    /// Lädt eine [`StargateTemplate`] aus einer RON-Datei.
    pub fn load_from_file(path: impl AsRef<Path>) -> Result<Self, TemplateError> {
        let text = std::fs::read_to_string(path)?;
        Self::from_ron_str(&text)
    }
}

/// Sternsystem-Vorlage: Sammlung von Zonen und Sprungtoren
/// (Prompt 5.1, v0.5.0).
//
/// Liegt als RON-Datei unter `assets_data/systems/*.ron`; wird von
/// [`GameCatalog::load_from_dir`] geladen und dort fail-fast validiert
/// (Querverweise zwischen Systemen, Zonen und Sprungtoren).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StarSystemTemplate {
    /// Eindeutige technische ID (z. B. `"sol_alpha"`); muss dem
    /// Map-Schlüssel in [`GameCatalog::systems`] entsprechen (Fail-fast-
    /// Validierung beim Laden).
    pub id: String,
    /// Anzeigename (UI/Logging).
    pub name: String,
    /// Zonen nach ID (`BTreeMap` = deterministische Iteration; Schlüssel
    /// müssen der jeweiligen [`ZoneTemplate::id`] entsprechen).
    pub zones: BTreeMap<String, ZoneTemplate>,
    /// Sprungtore nach ID (`BTreeMap` = deterministische Iteration;
    /// Schlüssel müssen der jeweiligen [`StargateTemplate::id`]
    /// entsprechen).
    pub stargates: BTreeMap<String, StargateTemplate>,
}

impl StarSystemTemplate {
    /// Parst eine [`StarSystemTemplate`] aus einem RON-String.
    pub fn from_ron_str(text: &str) -> Result<Self, TemplateError> {
        Ok(ron::from_str(text)?)
    }

    /// Lädt eine [`StarSystemTemplate`] aus einer RON-Datei.
    pub fn load_from_file(path: impl AsRef<Path>) -> Result<Self, TemplateError> {
        let text = std::fs::read_to_string(path)?;
        Self::from_ron_str(&text)
    }
}

/// Fehler beim Laden einer Vorlagendatei.
#[derive(Debug)]
pub enum TemplateError {
    /// Lesen der Datei/des Verzeichnisses fehlgeschlagen (Pfad, Berechtigung, …).
    Io(std::io::Error),
    /// RON-Syntaxfehler oder Typ-Fehlpassung (inkl. Positionsangabe).
    Ron(ron::de::SpannedError),
    /// Fail-fast-Validierungsfehler (Prompt 5.1, v0.5.0): kataloginterne
    /// Querverweise (System ↔ Zone ↔ Sprungtor) sind inkonsistent.
    Validation(String),
}

impl fmt::Display for TemplateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "Datei-Zugriff fehlgeschlagen: {err}"),
            Self::Ron(err) => write!(f, "RON-Syntaxfehler: {err}"),
            Self::Validation(msg) => write!(f, "Katalog-Validierung fehlgeschlagen: {msg}"),
        }
    }
}

impl std::error::Error for TemplateError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            Self::Ron(err) => Some(err),
            Self::Validation(_) => None,
        }
    }
}

impl From<std::io::Error> for TemplateError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

impl From<ron::de::SpannedError> for TemplateError {
    fn from(err: ron::de::SpannedError) -> Self {
        Self::Ron(err)
    }
}

/// Katalog aller statischen Spieldaten: Schiffe und Module, verwaltet nach `id`.
//
/// `BTreeMap` statt `HashMap`, damit Iteration und Logging deterministisch
/// (alphabetisch nach ID) ablaufen. Beim Laden gewinnt bei doppelter ID die
/// alphabetisch letzte Datei (Insert überschreibt).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct GameCatalog {
    /// Schiffsvorlagen nach `id`.
    pub ships: BTreeMap<String, ShipTemplate>,
    /// Modulvorlagen nach `id`.
    pub modules: BTreeMap<String, ModuleTemplate>,
    /// Sternsystem-Vorlagen nach `id` (Prompt 5.1, v0.5.0). Dank
    /// `#[serde(default)]` bleibt ein serialisierter Katalog ohne
    /// `systems` rückwärtskompatibel (leere System-Liste).
    #[serde(default)]
    pub systems: BTreeMap<String, StarSystemTemplate>,
    /// Ökonomie-Konfiguration (v0.5.2, Prompt 5.3): Broker-Gebühr,
    /// Umsatzsteuer und Startguthaben (siehe [`EconomyConfig`]). Dank
    /// `#[serde(default)]` bleibt ein serialisierter Katalog ohne
    /// `economy` rückwärtskompatibel (neutrale Konfiguration).
    #[serde(default)]
    pub economy: EconomyConfig,
}

impl GameCatalog {
    /// Erzeugt einen leeren Katalog.
    pub fn new() -> Self {
        Self::default()
    }

    /// Hängt eine Schiffsvorlage ein (Schlüssel: `template.id`).
    pub fn insert_ship(&mut self, template: ShipTemplate) {
        self.ships.insert(template.id.clone(), template);
    }

    /// Hängt eine Modulvorlage ein (Schlüssel: `template.id`).
    pub fn insert_module(&mut self, template: ModuleTemplate) {
        self.modules.insert(template.id.clone(), template);
    }

    /// Sucht eine Schiffsvorlage per ID.
    pub fn ship(&self, id: &str) -> Option<&ShipTemplate> {
        self.ships.get(id)
    }

    /// Sucht eine Modulvorlage per ID.
    pub fn module(&self, id: &str) -> Option<&ModuleTemplate> {
        self.modules.get(id)
    }

    /// Anzahl geladener Schiffsvorlagen.
    pub fn ship_count(&self) -> usize {
        self.ships.len()
    }

    /// Anzahl geladener Modulvorlagen.
    pub fn module_count(&self) -> usize {
        self.modules.len()
    }

    /// Hängt ein Sternsystem ein (Schlüssel: `template.id`).
    ///
    /// v0.5.0 (Prompt 5.1): Die Querverweise (System ↔ Zone ↔ Sprungtor)
    /// prüft [`GameCatalog::validate_systems`] fail-fast beim Laden.
    pub fn insert_system(&mut self, template: StarSystemTemplate) {
        self.systems.insert(template.id.clone(), template);
    }

    /// Sucht ein Sternsystem-Template per ID.
    pub fn system(&self, id: &str) -> Option<&StarSystemTemplate> {
        self.systems.get(id)
    }

    /// Sucht eine Zone katalogweit per ID.
    ///
    /// Zonen-IDs sind über alle Systeme hinweg eindeutig (Fail-fast-
    /// Validierung); die Iterationsreihenfolge ist deterministisch
    /// (alphabetisch nach System-ID, `BTreeMap`).
    pub fn zone(&self, zone_id: &str) -> Option<&ZoneTemplate> {
        self.systems
            .values()
            .find_map(|system| system.zones.get(zone_id))
    }

    /// Sucht ein Sprungtor katalogweit per ID (IDs sind über alle Systeme
    /// hinweg eindeutig — Fail-fast-Validierung).
    pub fn stargate(&self, gate_id: &str) -> Option<&StargateTemplate> {
        self.systems
            .values()
            .find_map(|system| system.stargates.get(gate_id))
    }

    /// Anzahl geladener Sternsystem-Vorlagen.
    pub fn system_count(&self) -> usize {
        self.systems.len()
    }

    /// Fail-fast-Validierung der Sternsystem-Querverweise (v0.5.0,
    /// Prompt 5.1).
    //
    // Jede Verletzung liefert [`TemplateError::Validation`]:
    //
    // 1. Map-Schlüssel stimmt mit dem `id`-Feld überein (System, Zone,
    //    Sprungtor).
    // 2. Jedes System hat mindestens eine Zone.
    // 3. `ZoneTemplate::system_id` stimmt mit dem Enthaltungssystem
    //    überein; Zonen-IDs sind katalogweit eindeutig.
    // 4. Sprungtor-IDs sind katalogweit eindeutig; `zone_id` existiert im
    //    Enthaltungssystem.
    // 5. `target_system_id` existiert im Katalog; `target_zone_id`
    //    existiert im Zielsystem.
    pub fn validate_systems(&self) -> Result<(), TemplateError> {
        let mut zone_ids: BTreeSet<&str> = BTreeSet::new();
        let mut gate_ids: BTreeSet<&str> = BTreeSet::new();
        for (system_key, system) in &self.systems {
            if system.id != *system_key {
                return Err(TemplateError::Validation(format!(
                    "System-Schlüssel {system_key:?} weicht von der System-id {:?} ab",
                    system.id
                )));
            }
            if system.zones.is_empty() {
                return Err(TemplateError::Validation(format!(
                    "System {system_key:?} hat keine Zonen"
                )));
            }
            for (zone_key, zone) in &system.zones {
                if zone.id != *zone_key {
                    return Err(TemplateError::Validation(format!(
                        "Zonen-Schlüssel {zone_key:?} in System {system_key:?} weicht von der Zonen-id {:?} ab",
                        zone.id
                    )));
                }
                if zone.system_id != system.id {
                    return Err(TemplateError::Validation(format!(
                        "Zone {:?} in System {system_key:?} verweist mit system_id {:?} auf ein anderes System",
                        zone.id, zone.system_id
                    )));
                }
                if !zone_ids.insert(zone.id.as_str()) {
                    return Err(TemplateError::Validation(format!(
                        "Zonen-id {:?} ist doppelt (nicht katalogweit eindeutig)",
                        zone.id
                    )));
                }
            }
            for (gate_key, gate) in &system.stargates {
                if gate.id != *gate_key {
                    return Err(TemplateError::Validation(format!(
                        "Sprungtor-Schlüssel {gate_key:?} in System {system_key:?} weicht von der Tor-id {:?} ab",
                        gate.id
                    )));
                }
                if !gate_ids.insert(gate.id.as_str()) {
                    return Err(TemplateError::Validation(format!(
                        "Sprungtor-id {:?} ist doppelt (nicht katalogweit eindeutig)",
                        gate.id
                    )));
                }
                if !system.zones.contains_key(&gate.zone_id) {
                    return Err(TemplateError::Validation(format!(
                        "Sprungtor {:?} in System {system_key:?} verweist auf unbekannte Zone {:?}",
                        gate.id, gate.zone_id
                    )));
                }
            }
        }
        // Ziel-Referenzen erst prüfen, wenn alle Zonen bekannt sind
        // (dateiübergreifende Verweise, z. B. sol_alpha -> tau_ceti, sind
        // erst nach vollständigem Katalog-Laden auflösbar).
        for system in self.systems.values() {
            for gate in system.stargates.values() {
                let Some(target_system) = self.systems.get(&gate.target_system_id) else {
                    return Err(TemplateError::Validation(format!(
                        "Sprungtor {:?} verweist auf unbekanntes Zielsystem {:?}",
                        gate.id, gate.target_system_id
                    )));
                };
                if !target_system.zones.contains_key(&gate.target_zone_id) {
                    return Err(TemplateError::Validation(format!(
                        "Sprungtor {:?} verweist auf unbekannte Zielzone {:?} in System {:?}",
                        gate.id, gate.target_zone_id, gate.target_system_id
                    )));
                }
            }
        }
        Ok(())
    }

    /// Lädt `<dir>/ships/*.ron`, `<dir>/modules/*.ron` und
    ///
    /// Alle drei Unterverzeichnisse müssen existieren; fehlende
    /// Verzeichnisse und defekte `.ron`-Dateien liefern
    /// [`TemplateError`] (Fail-fast statt Serverstart ohne Spieldaten).
    /// Dateien werden alphabetisch sortiert geladen (deterministisch).
    /// v0.5.0 (Prompt 5.1): Abschließend prüft
    /// [`GameCatalog::validate_systems`] die Querverweise zwischen
    /// Systemen, Zonen und Sprungtoren (Fail-fast).
    /// v0.5.2 (Prompt 5.3): Zusätzlich wird `<dir>/economy.ron`
    /// ([`EconomyConfig`]) geladen und validiert (Fail-fast).
    pub fn load_from_dir(dir: impl AsRef<Path>) -> Result<Self, TemplateError> {
        let dir = dir.as_ref();
        let mut catalog = Self::new();
        for path in list_ron_files(&dir.join("ships"))? {
            catalog.insert_ship(ShipTemplate::load_from_file(&path)?);
        }
        for path in list_ron_files(&dir.join("modules"))? {
            catalog.insert_module(ModuleTemplate::load_from_file(&path)?);
        }
        for path in list_ron_files(&dir.join("systems"))? {
            catalog.insert_system(StarSystemTemplate::load_from_file(&path)?);
        }
        // v0.5.2 (Prompt 5.3): Ökonomie-Konfiguration aus
        // `<dir>/economy.ron` — fehlende/defekte Datei oder ungültige
        // Werte sind fail-fast (wie bei den Unterverzeichnissen).
        catalog.economy = EconomyConfig::load_from_file(dir.join("economy.ron"))?;
        catalog.economy.validate()?;
        catalog.validate_systems()?;
        Ok(catalog)
    }
}

/// Listet alle `*.ron`-Dateien eines Verzeichnisses (alphabetisch sortiert,
/// damit das Laden deterministisch ist).
fn list_ron_files(dir: &Path) -> Result<Vec<PathBuf>, TemplateError> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        let is_ron = path.extension().and_then(|ext| ext.to_str()) == Some("ron");
        if is_ron && path.is_file() {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Workspace-Root-Assets (`crates/ragespace_shared/../../assets_data`);
    /// deterministisch, unabhängig vom CWD des Test-Läufers.
    const ASSETS_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets_data");

    /// Vollständiger, gültiger Schiffsvorlagen-String (alle Spec-Felder).
    const SHIP_RON: &str = r#"(
        id: "test_hauler",
        name: "Test Hauler",
        mass_kg: 10000.0,
        max_thrust_n: 500.0,
        angular_accel_rad_s2: 0.5,
        max_speed_m_s: 100.0,
        inertia_damping: 0.9,
        powergrid_mw: 5.0,
        cpu_tf: 1.0,
        capacitor_gj: 10.0,
        max_shield_hp: 100.0,
        max_armor_hp: 200.0,
        max_hull_hp: 300.0,
        slots: (high: 1, mid: 2, low: 3),
    )"#;

    #[test]
    fn ship_template_parst_aus_ron_string() {
        let tpl = ShipTemplate::from_ron_str(SHIP_RON).expect("gültiges RON muss parsen");
        assert_eq!(tpl.id, "test_hauler");
        assert_eq!(tpl.name, "Test Hauler");
        assert_eq!(tpl.mass_kg, 10000.0);
        assert_eq!(tpl.max_thrust_n, 500.0);
        assert_eq!(tpl.angular_accel_rad_s2, 0.5);
        assert_eq!(tpl.max_speed_m_s, 100.0);
        assert_eq!(tpl.inertia_damping, 0.9);
        assert_eq!(tpl.powergrid_mw, 5.0);
        assert_eq!(tpl.cpu_tf, 1.0);
        assert_eq!(tpl.capacitor_gj, 10.0);
        // v0.4.1 (Prompt 4.2): Maximalwerte der drei Kampfschichten.
        assert_eq!(tpl.max_shield_hp, 100.0);
        assert_eq!(tpl.max_armor_hp, 200.0);
        assert_eq!(tpl.max_hull_hp, 300.0);
        assert_eq!(tpl.slots, ShipSlots { high: 1, mid: 2, low: 3 });
    }

    #[test]
    fn module_template_parst_aus_ron_string() {
        let text = r#"(
            id: "pulse_laser_1",
            name: "Pulse Laser I",
            slot_type: High,
            powergrid_usage_mw: 2.5,
            cpu_usage_tf: 0.5,
            capacitor_cost_gj: 1.0,
        )"#;
        let module = ModuleTemplate::from_ron_str(text).expect("gültiges RON muss parsen");
        assert_eq!(module.id, "pulse_laser_1");
        assert_eq!(module.slot_type, SlotType::High);
        assert_eq!(module.powergrid_usage_mw, 2.5);
        assert_eq!(module.cpu_usage_tf, 0.5);
        assert_eq!(module.capacitor_cost_gj, 1.0);
        // v0.4.1 (Prompt 4.2): Ohne Angabe gelten die Default-Werte
        // (Utility, kein Schaden, Reichweite 0) — Rückwärtskompatibilität.
        assert_eq!(module.module_kind, ModuleKind::Utility);
        assert_eq!(module.damage, 0.0);
        assert_eq!(module.range_m, 0.0);
        assert!(!module.is_weapon());
        assert!(!module.is_mining());
    }

    #[test]
    fn frigate_01_datei_laedt_und_wird_validiert() {
        let path = Path::new(ASSETS_DIR).join("ships/frigate_01.ron");
        let tpl = ShipTemplate::load_from_file(&path)
            .expect("assets_data/ships/frigate_01.ron muss parsebar sein");
        assert_eq!(tpl.id, "frigate_01");
        assert!(tpl.mass_kg > 0.0);
        assert!(tpl.max_thrust_n > 0.0);
        assert!(tpl.angular_accel_rad_s2 > 0.0);
        assert!(tpl.max_speed_m_s > 0.0);
        assert!(tpl.inertia_damping > 0.0 && tpl.inertia_damping <= 1.0);
        assert!(tpl.powergrid_mw > 0.0);
        assert!(tpl.cpu_tf > 0.0);
        assert!(tpl.capacitor_gj > 0.0);
        // v0.4.1 (Prompt 4.2): Die Start-Fregatte trägt volle
        // Kampfschicht-Werte (Schild/Panzerung/Rumpf > 0).
        assert!(tpl.max_shield_hp > 0.0);
        assert!(tpl.max_armor_hp > 0.0);
        assert!(tpl.max_hull_hp > 0.0);
        assert_eq!(tpl.slots, ShipSlots { high: 3, mid: 2, low: 4 });
    }

    #[test]
    fn laser_01_datei_laedt_und_wird_validiert() {
        let path = Path::new(ASSETS_DIR).join("modules/laser_01.ron");
        let module = ModuleTemplate::load_from_file(&path)
            .expect("assets_data/modules/laser_01.ron muss parsebar sein");
        assert_eq!(module.id, "laser_01");
        assert_eq!(module.slot_type, SlotType::High);
        assert!(module.powergrid_usage_mw > 0.0);
        assert!(module.cpu_usage_tf > 0.0);
        assert!(module.capacitor_cost_gj > 0.0);
        // v0.4.0 (Prompt 4.1): Das Startmodul trägt eine Masse für die
        // Effective-Berechnung (Leermasse + Modulmassen).
        assert!(
            (module.mass_kg - 2500.0).abs() < 1e-3,
            "laser_01 muss mass_kg: 2500.0 tragen"
        );
        // v0.4.1 (Prompt 4.2): laser_01 ist eine Waffe mit Schaden
        // und Reichweite.
        assert!(module.is_weapon(), "laser_01 muss ModuleKind::Weapon sein");
        assert!(module.damage > 0.0, "laser_01 muss damage > 0 haben");
        assert!(module.range_m > 0.0, "laser_01 muss range_m > 0 haben");
    }

    #[test]
    fn game_catalog_verwaltet_schiffe_und_module_nach_id() {
        let catalog = GameCatalog::load_from_dir(ASSETS_DIR)
            .expect("assets_data/ mit ships/ und modules/ muss ladbar sein");
        assert_eq!(catalog.ship_count(), 1);
        // v0.4.1 (Prompt 4.2): laser_01 + mining_laser_01.
        assert_eq!(catalog.module_count(), 2);
        assert_eq!(
            catalog.ship("frigate_01").expect("frigate_01 muss im Katalog sein").name,
            "Light Frigate Mk I"
        );
        assert_eq!(
            catalog.module("laser_01").expect("laser_01 muss im Katalog sein").slot_type,
            SlotType::High
        );
        let mining = catalog
            .module("mining_laser_01")
            .expect("mining_laser_01 muss im Katalog sein");
        assert!(mining.is_mining(), "mining_laser_01 muss ModuleKind::Mining sein");
        assert!(mining.damage > 0.0, "mining_laser_01 muss damage > 0 haben");
        assert!(catalog.ship("gibt_es_nicht").is_none());
        assert!(catalog.module("gibt_es_nicht").is_none());
    }

    #[test]
    fn fehlerhaftes_ron_und_fehlende_pfade_liefern_err() {
        // Defensivität wie im Codec: Fehler statt Panic.
        assert!(ShipTemplate::from_ron_str("(id: ").is_err());
        assert!(ModuleTemplate::from_ron_str("(id: 1, slot_type: Hoch)").is_err());
        assert!(ShipTemplate::load_from_file("/gibt/es/nicht.ron").is_err());
        assert!(GameCatalog::load_from_dir("/gibt/es/nicht").is_err());
    }

    #[test]
    fn module_template_masse_ist_optional_rueckwaertskompatibel() {
        // v0.4.0 (Prompt 4.1): `mass_kg` trägt `#[serde(default)]` —
        // fehlt das Feld in der RON, zählt es als 0 kg (Rückwärts-
        // kompatibilität für bestehende Dateien); mit Angabe wird der
        // Wert übernommen.
        let ohne_masse = ModuleTemplate::from_ron_str(
            r#"(
                id: "ohne_masse",
                name: "Ohne Masse",
                slot_type: Low,
                powergrid_usage_mw: 1.0,
                cpu_usage_tf: 0.0,
                capacitor_cost_gj: 0.0,
            )"#,
        )
        .expect("RON ohne mass_kg muss parsen");
        assert_eq!(ohne_masse.mass_kg, 0.0);

        let mit_masse = ModuleTemplate::from_ron_str(
            r#"(
                id: "mit_masse",
                name: "Mit Masse",
                slot_type: Low,
                powergrid_usage_mw: 1.0,
                cpu_usage_tf: 0.0,
                capacitor_cost_gj: 0.0,
                mass_kg: 2500.0,
            )"#,
        )
        .expect("RON mit mass_kg muss parsen");
        assert!((mit_masse.mass_kg - 2500.0).abs() < 1e-3);
    }

    #[test]
    fn module_kind_schaden_und_reichweite_sind_ron_felder() {
        // v0.4.1 (Prompt 4.2): Explizite Angaben werden übernommen …
        let waffe = ModuleTemplate::from_ron_str(
            r#"(
                id: "blaster_01",
                name: "Blaster I",
                slot_type: High,
                powergrid_usage_mw: 3.0,
                cpu_usage_tf: 0.2,
                capacitor_cost_gj: 1.5,
                module_kind: Weapon,
                damage: 40.0,
                range_m: 2500.0,
            )"#,
        )
        .expect("RON mit module_kind muss parsen");
        assert_eq!(waffe.module_kind, ModuleKind::Weapon);
        assert!(waffe.is_weapon());
        assert!(!waffe.is_mining());
        assert_eq!(waffe.damage, 40.0);
        assert_eq!(waffe.range_m, 2500.0);

        // … und fehlende Angaben fallen auf die Default-Werte zurück.
        let utility = ModuleTemplate::from_ron_str(
            r#"(
                id: "schild_relaiss",
                name: "Schild-Relais",
                slot_type: Mid,
                powergrid_usage_mw: 5.0,
                cpu_usage_tf: 0.1,
                capacitor_cost_gj: 0.0,
            )"#,
        )
        .expect("RON ohne module_kind muss parsen");
        assert_eq!(utility.module_kind, ModuleKind::Utility);
        assert!(!utility.is_weapon());
        assert!(!utility.is_mining());
    }

    #[test]
    fn system_template_parst_aus_ron_string() {
        // v0.5.0 (Prompt 5.1): Struktur-Variante `AsteroidBelt(...)`
        // (RON-Klammerform mit benannten Feldern) und die verschachtelten
        // Zonen-/Sprungtor-Maps müssen parsen.
        let text = r#"(
            id: "test_system",
            name: "Test System",
            zones: {
                "test_zone": (
                    id: "test_zone",
                    name: "Test Zone",
                    system_id: "test_system",
                    kind: AsteroidBelt(asteroid_count: 6),
                ),
                "leerraum": (
                    id: "leerraum",
                    name: "Leerraum",
                    system_id: "test_system",
                    kind: OpenSpace,
                ),
            },
            stargates: {
                "test_gate": (
                    id: "test_gate",
                    name: "Test Gate",
                    zone_id: "test_zone",
                    target_system_id: "test_system",
                    target_zone_id: "leerraum",
                ),
            },
        )"#;
        let system = StarSystemTemplate::from_ron_str(text).expect("gültiges RON muss parsen");
        assert_eq!(system.id, "test_system");
        assert_eq!(system.name, "Test System");
        assert_eq!(system.zones.len(), 2);
        assert_eq!(
            system.zones["test_zone"].kind,
            ZoneKind::AsteroidBelt { asteroid_count: 6 }
        );
        assert_eq!(system.zones["leerraum"].kind, ZoneKind::OpenSpace);
        assert_eq!(system.stargates.len(), 1);
        assert_eq!(system.stargates["test_gate"].target_zone_id, "leerraum");
    }

    #[test]
    fn systeme_laden_aus_assets_data_und_verweise_loesen_auf() {
        // v0.5.0 (Prompt 5.1): assets_data/systems/ muss die Startzone
        // sol_alpha_belt (Asteroidengürtel mit 6 Asteroiden — Anker des
        // Server-Starts) und die Sprungtor-Kette Sol Alpha <-> Tau Ceti
        // enthalten; load_from_dir validiert alle Querverweise.
        let catalog = GameCatalog::load_from_dir(ASSETS_DIR)
            .expect("assets_data/ mit ships/, modules/ und systems/ muss ladbar sein");
        assert_eq!(catalog.system_count(), 2);

        let sol = catalog
            .system("sol_alpha")
            .expect("System sol_alpha muss im Katalog sein");
        assert_eq!(sol.name, "Sol Alpha");

        let belt = catalog
            .zone("sol_alpha_belt")
            .expect("Startzone sol_alpha_belt muss im Katalog sein");
        assert_eq!(belt.system_id, "sol_alpha");
        assert_eq!(belt.kind, ZoneKind::AsteroidBelt { asteroid_count: 6 });

        let gate = catalog
            .stargate("sol_alpha_gate_tau_ceti")
            .expect("Sprungtor sol_alpha_gate_tau_ceti muss im Katalog sein");
        assert_eq!(gate.zone_id, "sol_alpha_belt");
        assert_eq!(gate.target_system_id, "tau_ceti");
        assert!(
            catalog.zone(&gate.target_zone_id).is_some(),
            "Zielzone {:?} muss im Katalog existieren",
            gate.target_zone_id
        );

        let back = catalog
            .stargate("tau_ceti_gate_sol_alpha")
            .expect("Sprungtor tau_ceti_gate_sol_alpha muss im Katalog sein");
        assert_eq!(back.target_system_id, "sol_alpha");
        assert_eq!(back.target_zone_id, "sol_alpha_belt");
    }

    #[test]
    fn validate_systems_erkelt_fehlerhafte_querverweise() {
        // v0.5.0 (Prompt 5.1): Jede der fünf Validierungsregeln muss
        // fail-fast schlagen — Konsistenz-Test mit jeweils einer
        // Verletzung plus Kontroll-Fall.
        fn zone(id: &str, system_id: &str) -> ZoneTemplate {
            ZoneTemplate {
                id: id.to_string(),
                name: id.to_string(),
                system_id: system_id.to_string(),
                kind: ZoneKind::OpenSpace,
            }
        }
        fn gate(
            id: &str,
            zone_id: &str,
            target_system: &str,
            target_zone: &str,
        ) -> StargateTemplate {
            StargateTemplate {
                id: id.to_string(),
                name: id.to_string(),
                zone_id: zone_id.to_string(),
                target_system_id: target_system.to_string(),
                target_zone_id: target_zone.to_string(),
            }
        }
        fn system(
            id: &str,
            zones: Vec<ZoneTemplate>,
            gates: Vec<StargateTemplate>,
        ) -> StarSystemTemplate {
            StarSystemTemplate {
                id: id.to_string(),
                name: id.to_string(),
                zones: zones.into_iter().map(|z| (z.id.clone(), z)).collect(),
                stargates: gates.into_iter().map(|g| (g.id.clone(), g)).collect(),
            }
        }

        // 1) System-Schlüssel weicht von der id ab.
        let mut catalog = GameCatalog::new();
        catalog.systems.insert(
            "falscher_schluessel".to_string(),
            system("richtige_id", vec![zone("z", "richtige_id")], vec![]),
        );
        assert!(catalog.validate_systems().is_err());

        // 2) System ohne Zonen.
        let mut catalog = GameCatalog::new();
        catalog.insert_system(system("leer", vec![], vec![]));
        assert!(catalog.validate_systems().is_err());

        // 3) Zonen system_id passt nicht zum Enthaltungssystem.
        let mut catalog = GameCatalog::new();
        catalog.insert_system(system("alpha", vec![zone("z", "beta")], vec![]));
        assert!(catalog.validate_systems().is_err());

        // 4) Zonen-id katalogweit doppelt.
        let mut catalog = GameCatalog::new();
        catalog.insert_system(system("alpha", vec![zone("doppelt", "alpha")], vec![]));
        catalog.insert_system(system("beta", vec![zone("doppelt", "beta")], vec![]));
        assert!(catalog.validate_systems().is_err());

        // 5) Zonen-Schlüssel weicht von der Zonen-id ab.
        let mut catalog = GameCatalog::new();
        let mut alpha = system("alpha", vec![zone("ok", "alpha")], vec![]);
        alpha.zones.insert("schluessel".to_string(), zone("id_anders", "alpha"));
        catalog.insert_system(alpha);
        assert!(catalog.validate_systems().is_err());

        // 6) Sprungtor in unbekannter Zone.
        let mut catalog = GameCatalog::new();
        catalog.insert_system(
            system("alpha", vec![zone("z", "alpha")], vec![gate("g", "gibt_nicht", "alpha", "z")]),
        );
        assert!(catalog.validate_systems().is_err());

        // 7) Sprungtor-id katalogweit doppelt.
        let mut catalog = GameCatalog::new();
        catalog.insert_system(
            system("alpha", vec![zone("z1", "alpha")], vec![gate("g", "z1", "alpha", "z1")]),
        );
        catalog.insert_system(
            system("beta", vec![zone("z2", "beta")], vec![gate("g", "z2", "beta", "z2")]),
        );
        assert!(catalog.validate_systems().is_err());

        // 8) Unbekanntes Zielsystem.
        let mut catalog = GameCatalog::new();
        catalog.insert_system(
            system("alpha", vec![zone("z", "alpha")], vec![gate("g", "z", "gibt_nicht", "z")]),
        );
        assert!(catalog.validate_systems().is_err());

        // 9) Unbekannte Zielzone.
        let mut catalog = GameCatalog::new();
        catalog.insert_system(
            system("alpha", vec![zone("z", "alpha")], vec![gate("g", "z", "beta", "gibt_nicht")]),
        );
        assert!(catalog.validate_systems().is_err());

        // Kontroll-Fall: konsistenter Katalog (dateiübergreifender Verweis)
        // besteht die Validierung.
        let mut catalog = GameCatalog::new();
        catalog.insert_system(
            system("alpha", vec![zone("z1", "alpha")], vec![gate("g", "z1", "beta", "z2")]),
        );
        catalog.insert_system(system("beta", vec![zone("z2", "beta")], vec![]));
        assert!(catalog.validate_systems().is_ok());
    }

    #[test]
    fn economy_config_parst_und_validiert_werte_bereich() {
        // v0.5.2 (Prompt 5.3): gültige Konfiguration parst …
        let config = EconomyConfig::from_ron_str(
            r#"(
                broker_fee_percent: 1.5,
                sales_tax_percent: 2.0,
                starting_credits: 10000,
            )"#,
        )
        .expect("gültiges RON muss parsen");
        assert_eq!(config.broker_fee_percent, 1.5);
        assert_eq!(config.sales_tax_percent, 2.0);
        assert_eq!(config.starting_credits, 10000);
        assert!(config.validate().is_ok());

        // … und der Default ist neutral (0 % / 1000 Credits).
        let default = EconomyConfig::default();
        assert_eq!(default.broker_fee_percent, 0.0);
        assert_eq!(default.sales_tax_percent, 0.0);
        assert_eq!(default.starting_credits, 1000);
        assert_eq!(default, EconomyConfig::new_default());

        // Ungültige Werte: Gebühren außerhalb 0.0..=100.0 (inkl. NaN)
        // und negatives Startguthaben schlagen fehl.
        let gebuehr_zu_hoch =
            EconomyConfig { broker_fee_percent: 100.5, ..default };
        assert!(matches!(
            gebuehr_zu_hoch.validate(),
            Err(TemplateError::Validation(_))
        ));
        let gebuehr_negativ = EconomyConfig { broker_fee_percent: -1.0, ..default };
        assert!(matches!(
            gebuehr_negativ.validate(),
            Err(TemplateError::Validation(_))
        ));
        let steuer_zu_hoch = EconomyConfig { sales_tax_percent: 101.0, ..default };
        assert!(matches!(
            steuer_zu_hoch.validate(),
            Err(TemplateError::Validation(_))
        ));
        let credits_negativ = EconomyConfig { starting_credits: -5, ..default };
        assert!(matches!(
            credits_negativ.validate(),
            Err(TemplateError::Validation(_))
        ));
        let nan = EconomyConfig { broker_fee_percent: f64::NAN, ..default };
        assert!(nan.validate().is_err(), "NaN muss abgelehnt werden");
        // Grenzwerte 0.0/100.0 und 0 Credits sind gültig.
        let grenzen = EconomyConfig {
            broker_fee_percent: 100.0,
            sales_tax_percent: 0.0,
            starting_credits: 0,
        };
        assert!(grenzen.validate().is_ok());

        // Defektes RON / fehlende Datei liefern Fehler (Fail-fast).
        assert!(EconomyConfig::from_ron_str("(broker_fee_percent: ").is_err());
        assert!(EconomyConfig::load_from_file("/gibt/es/nicht.ron").is_err());
    }

    #[test]
    fn assets_data_economy_ron_traegt_start_werte() {
        // v0.5.2 (Prompt 5.3): assets_data/economy.ron muss die
        // balancierten Startwerte tragen und beim Katalog-Laden mit
        // validated werden (Fail-fast).
        let catalog = GameCatalog::load_from_dir(ASSETS_DIR)
            .expect("assets_data/ mit ships/, modules/, systems/ und economy.ron muss ladbar sein");
        assert_eq!(catalog.economy.broker_fee_percent, 1.5);
        assert_eq!(catalog.economy.sales_tax_percent, 2.0);
        assert_eq!(catalog.economy.starting_credits, 10000);
        assert!(catalog.economy.validate().is_ok());
    }

    #[test]
    fn zone_kind_station_parst_aus_ron() {
        // v0.5.2 (Prompt 5.3): Unit-Variante `Station` (wie `OpenSpace`).
        let text = r#"(
            id: "test_station",
            name: "Test Station",
            system_id: "test_system",
            kind: Station,
        )"#;
        let zone = ZoneTemplate::from_ron_str(text).expect("Zone mit kind: Station muss parsen");
        assert_eq!(zone.kind, ZoneKind::Station);
    }

    #[test]
    fn ship_template_cargo_kapazitaet_ist_optional() {
        // v0.5.2 (Prompt 5.3): `cargo_capacity_kg` trägt
        // `#[serde(default)]` — fehlt das Feld, zählt 0 kg (kein
        // Frachtraum); die Start-Fregatte trägt 5000 kg.
        let ohne = ShipTemplate::from_ron_str(
            r#"(
                id: "ohne_frachtraum",
                name: "Ohne Frachtraum",
                mass_kg: 1000.0,
                max_thrust_n: 100.0,
                angular_accel_rad_s2: 1.0,
                max_speed_m_s: 100.0,
                inertia_damping: 0.9,
                powergrid_mw: 10.0,
                cpu_tf: 1.0,
                capacitor_gj: 10.0,
                max_shield_hp: 100.0,
                max_armor_hp: 100.0,
                max_hull_hp: 100.0,
                slots: (high: 1, mid: 1, low: 1),
            )"#,
        )
        .expect("RON ohne cargo_capacity_kg muss parsen");
        assert_eq!(ohne.cargo_capacity_kg, 0.0);

        let fregatte = ShipTemplate::load_from_file(
            Path::new(ASSETS_DIR).join("ships/frigate_01.ron"),
        )
        .expect("frigate_01.ron muss parsebar sein");
        assert!(
            (fregatte.cargo_capacity_kg - 5000.0).abs() < 1e-3,
            "frigate_01 muss cargo_capacity_kg: 5000.0 tragen"
        );
    }

    #[test]
    fn sol_alpha_traegt_raumstation_zone() {
        // v0.5.2 (Prompt 5.3): Die Startzone sol_alpha_belt bleibt
        // unverändert (Server-Start-Kopplung); zusätzlich existiert die
        // andockbare Raumstation sol_alpha_station (kind: Station) im
        // selben System.
        let catalog = GameCatalog::load_from_dir(ASSETS_DIR).expect("Katalog muss ladbar sein");
        let station = catalog
            .zone("sol_alpha_station")
            .expect("Zone sol_alpha_station muss im Katalog sein");
        assert_eq!(station.system_id, "sol_alpha");
        assert_eq!(station.kind, ZoneKind::Station);
        let belt = catalog
            .zone("sol_alpha_belt")
            .expect("Startzone sol_alpha_belt muss im Katalog sein");
        assert_eq!(belt.kind, ZoneKind::AsteroidBelt { asteroid_count: 6 });
    }
}
