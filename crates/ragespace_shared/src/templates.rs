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

use std::collections::BTreeMap;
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

/// Fehler beim Laden einer Vorlagendatei.
#[derive(Debug)]
pub enum TemplateError {
    /// Lesen der Datei/des Verzeichnisses fehlgeschlagen (Pfad, Berechtigung, …).
    Io(std::io::Error),
    /// RON-Syntaxfehler oder Typ-Fehlpassung (inkl. Positionsangabe).
    Ron(ron::de::SpannedError),
}

impl fmt::Display for TemplateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "Datei-Zugriff fehlgeschlagen: {err}"),
            Self::Ron(err) => write!(f, "RON-Syntaxfehler: {err}"),
        }
    }
}

impl std::error::Error for TemplateError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            Self::Ron(err) => Some(err),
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

    /// Lädt `<dir>/ships/*.ron` und `<dir>/modules/*.ron` in den Katalog.
    ///
    /// Beide Unterverzeichnisse müssen existieren; fehlende Verzeichnisse und
    /// defekte `.ron`-Dateien liefern [`TemplateError`] (Fail-fast statt
    /// Serverstart ohne Spieldaten). Dateien werden alphabetisch sortiert
    /// geladen (deterministisch).
    pub fn load_from_dir(dir: impl AsRef<Path>) -> Result<Self, TemplateError> {
        let dir = dir.as_ref();
        let mut catalog = Self::new();
        for path in list_ron_files(&dir.join("ships"))? {
            catalog.insert_ship(ShipTemplate::load_from_file(&path)?);
        }
        for path in list_ron_files(&dir.join("modules"))? {
            catalog.insert_module(ModuleTemplate::load_from_file(&path)?);
        }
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
}
