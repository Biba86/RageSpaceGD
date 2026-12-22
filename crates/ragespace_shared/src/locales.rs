//! Lokalisierungstabellen (DE/EN) als flache JSON-Dateien.
//!
//! v0.1.5.5 (Prompt 5.6): Alle sichtbaren UI-Texte von Client und
//! Admin-Web-Dashboard stammen aus [`LocaleCatalog`]-Tabellen statt aus
//! hartkodierten Strings:
//!
//! - **Basistabellen:** `assets_data/locales/de.json` +
//!   `assets_data/locales/en.json` — flache JSON-Objekte
//!   (`"schlüssel": "Text"`) mit Namespaces wie `hud.*`, `fitting.*`,
//!   `controls.*`, `admin.*`. Beide Pflicht-Sprachen werden fail-fast
//!   geladen (fehlende/defekte Datei => [`LocaleError`]).
//! - **Mod-Overlays:** `mods/<mod_id>/locales/<lang>.json` — Mod-Erkennung
//!   und Anwendungs-Reihenfolge identisch zu
//!   [`crate::templates::GameCatalog::load_from_dir_with_mods`]
//!   (Unterordner mit `mod.ron`, `(load_order, id)`, nur `enabled`-Mods,
//!   letzter gewinnt pro Schlüssel); deaktiviert oder fehlende
//!   `locales/`-Unterordner sind kein Fehler (Plug-and-play).
//! - **Fallback:** pro Schlüssel wird auf [`DEFAULT_LANGUAGE`] (`"de"`)
//!   zurückgefallen ([`LocaleCatalog::get`]); zum Ausliefern zusammen mit
//!   der Fallback-Tabelle nutzt [`LocaleCatalog::effective_table`].
//!
//! Bewusst **kein** Godot-`TranslationServer` und kein CSV: dieselben
//! JSON-Dateien speisen den Rust-Server (`GET /api/locales/{lang}` im
//! Admin-Backend) und den Godot-Client (Direktlesen der Dateien über
//! `godot/scripts/locales.gd`), damit beide Seiten identische Texte
//! sehen. Server-Meldungen/-Logs bleiben bewusst Deutsch — das
//! Wire-Protokoll trägt keine Lokalisierungscodes.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::templates::{ModManifest, TemplateError};

/// Fallback-Sprache: pro Schlüssel wird hierher zurückgefallen, wenn die
/// angefragte Sprache den Schlüssel (noch) nicht kennt
/// ([`LocaleCatalog::get`], [`LocaleCatalog::effective_table`]).
pub const DEFAULT_LANGUAGE: &str = "de";

/// Ausgelieferte Basissprachen; Datei-Name = Sprach-Code in
/// `assets_data/locales/<code>.json`. Beide sind Pflicht (Fail-fast beim
/// Laden, siehe [`LocaleCatalog::load_from_dir`]).
pub const SUPPORTED_LANGUAGES: [&str; 2] = ["de", "en"];

/// Unterverzeichnis der Lokalisierungs-Dateien (relativ zu `assets_data/`
/// bzw. zu `mods/<mod_id>/`).
const LOCALES_SUBDIR: &str = "locales";

/// Fehler beim Laden/Validieren einer Lokalisierungstabelle.
#[derive(Debug)]
pub enum LocaleError {
    /// Lesen einer Datei/des Verzeichnisses fehlgeschlagen
    /// (Pfad, Berechtigung, …).
    Io(std::io::Error),
    /// JSON-Syntaxfehler oder Typ-Fehlpassung (ein Wert ist kein String).
    Json(serde_json::Error),
    /// Fail-fast-Validierungsfehler: Pflicht-Sprache fehlt, leerer
    /// Schlüssel, leerer Katalog, …
    Validation(String),
    /// Mod-Manifest (`mod.ron`) defekt/ungültig — der Overlay-Ladepfad
    /// nutzt dieselben Manifeste wie [`crate::templates::GameCatalog`].
    Mod(TemplateError),
}

impl fmt::Display for LocaleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "Datei-Zugriff fehlgeschlagen: {err}"),
            Self::Json(err) => write!(f, "JSON-Syntaxfehler: {err}"),
            Self::Validation(msg) => write!(f, "Lokalisierungs-Validierung fehlgeschlagen: {msg}"),
            Self::Mod(err) => write!(f, "{err}"),
        }
    }
}

impl std::error::Error for LocaleError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            Self::Json(err) => Some(err),
            Self::Validation(_) => None,
            Self::Mod(err) => Some(err),
        }
    }
}

impl From<std::io::Error> for LocaleError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

impl From<serde_json::Error> for LocaleError {
    fn from(err: serde_json::Error) -> Self {
        Self::Json(err)
    }
}

impl From<TemplateError> for LocaleError {
    fn from(err: TemplateError) -> Self {
        Self::Mod(err)
    }
}

/// Lokalisierungskatalog: Sprach-Code -> (Schlüssel -> Text).
///
/// Schlüssel sind flach (`"hud.title"`, `"admin.th.kick"`, …) und
/// namespaciert; `BTreeMap` hält die Iteration deterministisch.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LocaleCatalog {
    /// Tabellen nach Sprach-Code (`"de"`, `"en"`, …).
    pub tables: BTreeMap<String, BTreeMap<String, String>>,
}

impl LocaleCatalog {
    /// Erzeugt einen leeren Katalog (für Tests/Overlays in Memory).
    pub fn new() -> Self {
        Self::default()
    }

    /// Parst eine flache JSON-Tabelle (`{"schlüssel": "Text"}`) aus einem
    /// String; nicht-stringwerte Werte sind [`LocaleError::Json`].
    pub fn parse_table(text: &str) -> Result<BTreeMap<String, String>, LocaleError> {
        let table: BTreeMap<String, String> = serde_json::from_str(text)?;
        Ok(table)
    }

    /// Lädt eine einzelne Tabelle aus einer JSON-Datei
    /// (`<dir>/<lang>.json`).
    pub fn load_table_from_file(
        path: impl AsRef<Path>,
    ) -> Result<BTreeMap<String, String>, LocaleError> {
        let text = std::fs::read_to_string(path)?;
        Self::parse_table(&text)
    }

    /// Lädt die Basistabellen aus `<assets_dir>/locales/{de,en}.json`.
    ///
    /// Beide Sprachen aus [`SUPPORTED_LANGUAGES`] sind Pflicht: fehlt
    /// eine Datei (oder ist das JSON defekt), kommt ein
    /// [`LocaleError::Io`]/[`LocaleError::Json`] zurück — der Aufrufer
    /// (Server-Start) beendet sauber mit Exit 1 (Fail-fast wie beim
    /// [`crate::templates::GameCatalog`]).
    pub fn load_from_dir(assets_dir: impl AsRef<Path>) -> Result<Self, LocaleError> {
        let dir = assets_dir.as_ref().join(LOCALES_SUBDIR);
        let mut catalog = Self::new();
        for lang in SUPPORTED_LANGUAGES {
            let table = Self::load_table_from_file(dir.join(format!("{lang}.json")))?;
            catalog.tables.insert(lang.to_string(), table);
        }
        catalog.validate()?;
        Ok(catalog)
    }

    /// Lädt Basistabellen **plus** Mod-Overlays aus `mods_dir`.
    ///
    /// Mod-Erkennung/Reihenfolge sind bewusst identisch zu
    /// [`crate::templates::GameCatalog::load_from_dir_with_mods`]:
    /// Unterordner mit `mod.ron` sind Mods; angewendet wird in
    /// `(load_order, id)`-Reihenfolge nur, was `enabled` ist; pro
    /// Schlüssel gewinnt das letzte Overlay. Jedes
    /// `mods/<id>/locales/*.json` speist die Tabelle seines Datei-Namens
    /// (z. B. `en.json` -> `"en"`) und darf auch Sprachen anlegen, die
    /// die Basis nicht kennt. Ein fehlendes `mods/`-Verzeichnis ist kein
    /// Fehler (Plug-and-play wie der Daten-Katalog).
    pub fn load_from_dir_with_mods(
        assets_dir: impl AsRef<Path>,
        mods_dir: impl AsRef<Path>,
    ) -> Result<Self, LocaleError> {
        let mut catalog = Self::load_from_dir(assets_dir)?;

        // mods/-Ordner durchsuchen (deterministisch: alphabetisch nach
        // Ordnername); nur Unterordner mit mod.ron sind Mods — exakt wie
        // in GameCatalog::load_from_dir_with_mods.
        let mod_entries = match std::fs::read_dir(mods_dir.as_ref()) {
            Ok(entries) => entries,
            // Kein mods/-Ordner: Basistabellen unverändert (Mods optional).
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(catalog),
            Err(err) => return Err(LocaleError::Io(err)),
        };
        let mut mod_dirs: Vec<PathBuf> = Vec::new();
        for entry in mod_entries {
            let path = entry?.path();
            if path.is_dir() && path.join("mod.ron").is_file() {
                mod_dirs.push(path);
            }
        }
        mod_dirs.sort();

        // Manifeste lesen + validieren (fail-fast); deaktiverte Mods
        // werden nicht angewendet.
        let mut mods: Vec<(ModManifest, PathBuf)> = Vec::new();
        for dir in &mod_dirs {
            let manifest = ModManifest::load_from_file(dir.join("mod.ron"))?;
            manifest.validate()?;
            mods.push((manifest, dir.clone()));
        }
        // Anwendungs-Reihenfolge: (load_order, id) — deterministisch und
        // unabhängig von der Ordner-Namens-Sortierung.
        mods.sort_by(|(a, _), (b, _)| (a.load_order, &a.id).cmp(&(b.load_order, &b.id)));

        // Overlays in Ladereihenfolge anwenden (letzter gewinnt pro
        // Schlüssel; neue Sprachen werden angelegt).
        for (_manifest, dir) in &mods {
            for path in list_json_files_optional(&dir.join(LOCALES_SUBDIR))? {
                // Datei-Name = Sprach-Code (z. B. "en" aus "en.json").
                let lang = path
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .unwrap_or_default()
                    .to_string();
                if lang.trim().is_empty() {
                    continue;
                }
                let table = Self::load_table_from_file(&path)?;
                catalog.tables.entry(lang).or_default().extend(table);
            }
        }

        catalog.validate()?;
        Ok(catalog)
    }

    /// Setzt (oder ersetzt) eine ganze Tabelle — wird für Tests und
    /// programmatische Overlays in Memory genutzt.
    pub fn insert_table(&mut self, lang: impl Into<String>, table: BTreeMap<String, String>) {
        self.tables.insert(lang.into(), table);
    }

    /// Schlägt einen Schlüssel nach — mit per-Key-Fallback auf
    /// [`DEFAULT_LANGUAGE`] (Prompt 5.6: „pro Key Fallback auf
    /// Deutsch"). Unbekannte Sprachen fallen ebenfalls auf Deutsch zurück;
    /// `None` heißt: in keiner vorhandenen Tabelle vorhanden.
    pub fn get(&self, lang: &str, key: &str) -> Option<&str> {
        if let Some(table) = self.tables.get(lang) {
            if let Some(text) = table.get(key) {
                return Some(text.as_str());
            }
        }
        if lang != DEFAULT_LANGUAGE {
            return self
                .tables
                .get(DEFAULT_LANGUAGE)
                .and_then(|table| table.get(key))
                .map(String::as_str);
        }
        None
    }

    /// Roh-Tabelle einer Sprache (ohne Fallback-Mischung); `None`, wenn
    /// die Sprache nicht geladen ist.
    pub fn table(&self, lang: &str) -> Option<&BTreeMap<String, String>> {
        self.tables.get(lang)
    }

    /// Zum Ausliefern gemischte Tabelle: [`DEFAULT_LANGUAGE`] als Basis,
    /// darüber die Werte von `lang` (der per-Key-Fallback ist damit
    /// bereits eingearbeitet). `None` für unbekannte Sprachen — der
    /// Admin-Endpunkt `GET /api/locales/{lang}` antwortet damit sauber
    /// mit 404.
    pub fn effective_table(&self, lang: &str) -> Option<BTreeMap<String, String>> {
        let lang_table = self.tables.get(lang)?;
        if lang == DEFAULT_LANGUAGE {
            return Some(lang_table.clone());
        }
        let mut merged = self
            .tables
            .get(DEFAULT_LANGUAGE)
            .cloned()
            .unwrap_or_default();
        merged.extend(lang_table.clone());
        Some(merged)
    }

    /// Geladene Sprach-Codes (sortiert, z. B. `["de", "en"]`).
    pub fn languages(&self) -> Vec<String> {
        self.tables.keys().cloned().collect()
    }

    /// `true`, wenn die Sprache als Tabelle geladen ist.
    pub fn has_language(&self, lang: &str) -> bool {
        self.tables.contains_key(lang)
    }

    /// Anzahl Schlüssel der Roh-Tabelle einer Sprache (0, wenn unbekannt).
    pub fn key_count(&self, lang: &str) -> usize {
        self.tables.get(lang).map_or(0, |table| table.len())
    }

    /// Fail-fast-Validierung: Katalog darf nicht leer sein, die
    /// Pflicht-Fallback-Sprache [`DEFAULT_LANGUAGE`] muss geladen sein und
    /// Schlüssel dürfen nicht leer/Leerzeichen sein (gleiche Strenge wie
    /// [`ModManifest::validate`]).
    pub fn validate(&self) -> Result<(), LocaleError> {
        if self.tables.is_empty() {
            return Err(LocaleError::Validation(
                "Katalog ist leer — mindestens eine Sprach-Tabelle fehlt".to_string(),
            ));
        }
        if !self.tables.contains_key(DEFAULT_LANGUAGE) {
            return Err(LocaleError::Validation(format!(
                "Pflicht-Sprache '{DEFAULT_LANGUAGE}' fehlt (Fallback-Tabelle)"
            )));
        }
        for (lang, table) in &self.tables {
            for key in table.keys() {
                if key.trim().is_empty() {
                    return Err(LocaleError::Validation(format!(
                        "Tabelle '{lang}' enthält einen leeren Schlüssel"
                    )));
                }
            }
        }
        Ok(())
    }
}

/// Listet die `*.json`-Dateien eines (optionalen) Verzeichnisses
/// deterministisch (alphabetisch sortiert). Fehlt das Verzeichnis
/// (`NotFound`), kommt eine leere Liste zurück — wie
/// `list_ron_files_optional` in [`crate::templates`].
fn list_json_files_optional(dir: &Path) -> Result<Vec<PathBuf>, LocaleError> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(LocaleError::Io(err)),
    };
    let mut files: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let path = entry?.path();
        if path.is_file() && path.extension().is_some_and(|ext| ext == "json") {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Workspace-Root-Assets (CWD-unabhängig, gleiches Muster wie in
    /// `templates::tests`).
    const ASSETS_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets_data");
    /// Workspace-Root-Mods (enthält `example_mod` mit `locales/*.json`).
    const MODS_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../mods");

    #[test]
    fn basis_katalog_laedt_de_und_en() {
        let catalog = LocaleCatalog::load_from_dir(ASSETS_DIR)
            .expect("assets_data/locales muss parsebar sein");
        // Deterministisch: BTreeMap-Iteration => sortierte Sprach-Codes.
        assert_eq!(
            catalog.languages(),
            vec!["de".to_string(), "en".to_string()],
            "Basiskatalog muss genau de+en liefern"
        );
        for lang in SUPPORTED_LANGUAGES {
            let table = catalog.table(lang).expect("Tabelle muss existieren");
            assert!(!table.is_empty(), "{lang}: Tabelle ist leer");
            // Stichproben aus zwei Namespaces (HUD + Admin).
            assert!(table.contains_key("hud.title"), "{lang}: hud.title fehlt");
            assert!(
                table.contains_key("admin.th.kick"),
                "{lang}: admin.th.kick fehlt"
            );
        }
    }

    #[test]
    fn mod_overlay_liefert_beispiel_mod_schluessel() {
        let catalog = LocaleCatalog::load_from_dir_with_mods(ASSETS_DIR, MODS_DIR)
            .expect("assets_data/ + mods/ muss parsebar sein");
        // example_mod overlayt `example_mod.greeting` in beiden Sprachen.
        assert!(catalog.get("de", "example_mod.greeting").is_some());
        assert!(catalog.get("en", "example_mod.greeting").is_some());
        // Overlay-Wert stimmt exakt mit der Mod-Datei überein.
        let mod_de = LocaleCatalog::load_table_from_file(
            Path::new(MODS_DIR).join("example_mod/locales/de.json"),
        )
        .expect("example_mod/locales/de.json muss parsebar sein");
        assert_eq!(
            catalog.get("de", "example_mod.greeting"),
            mod_de.get("example_mod.greeting").map(String::as_str),
            "Overlay-Wert muss dem Mod übereinstimmen"
        );
    }

    #[test]
    fn fallback_auf_deutsch_je_schluessel() {
        let mut catalog = LocaleCatalog::new();
        let mut de = BTreeMap::new();
        de.insert("hud.title".to_string(), "Titel DE".to_string());
        de.insert("nur.de".to_string(), "Nur DE".to_string());
        let mut en = BTreeMap::new();
        en.insert("hud.title".to_string(), "Title EN".to_string());
        catalog.insert_table("de", de);
        catalog.insert_table("en", en);
        catalog.validate().expect("gültig");

        // Vorhandener Schlüssel: jeweils eigene Tabelle gewinnt.
        assert_eq!(catalog.get("de", "hud.title"), Some("Titel DE"));
        assert_eq!(catalog.get("en", "hud.title"), Some("Title EN"));
        // Fehlender Schlüssel in EN: Fallback auf DE.
        assert_eq!(catalog.get("en", "nur.de"), Some("Nur DE"));
        // Unbekannter Schlüssel: nirgends vorhanden.
        assert_eq!(catalog.get("en", "gibt.es.nicht"), None);
        assert_eq!(catalog.get("de", "gibt.es.nicht"), None);
    }

    #[test]
    fn effective_table_vereint_basis_und_sprache() {
        let mut catalog = LocaleCatalog::new();
        let mut de = BTreeMap::new();
        de.insert("a".to_string(), "A-de".to_string());
        de.insert("b".to_string(), "B-de".to_string());
        let mut en = BTreeMap::new();
        en.insert("b".to_string(), "B-en".to_string());
        en.insert("c".to_string(), "C-en".to_string());
        catalog.insert_table("de", de);
        catalog.insert_table("en", en);

        // EN-Mischung: Basis (a) + eigene Werte (b, c), EN gewinnt bei b.
        let eff = catalog.effective_table("en").expect("en muss geladen sein");
        assert_eq!(eff.get("a").map(String::as_str), Some("A-de"));
        assert_eq!(eff.get("b").map(String::as_str), Some("B-en"));
        assert_eq!(eff.get("c").map(String::as_str), Some("C-en"));
        // DE-Mischung ist die Roh-Tabelle.
        let eff_de = catalog.effective_table("de").expect("de muss geladen sein");
        assert_eq!(eff_de.get("b").map(String::as_str), Some("B-de"));
        // Unbekannte Sprache: None => Admin-Endpunkt antwortet 404.
        assert!(catalog.effective_table("fr").is_none());
    }

    #[test]
    fn validierung_verlangt_fallback_sprache_und_schluessel() {
        // Leerer Katalog ist ungültig.
        assert!(LocaleCatalog::new().validate().is_err());
        // Ohne Pflicht-Sprache "de" (Fallback) ist es ebenfalls ungültig.
        let mut catalog = LocaleCatalog::new();
        let mut en = BTreeMap::new();
        en.insert("a".to_string(), "A".to_string());
        catalog.insert_table("en", en);
        assert!(catalog.validate().is_err(), "de als Fallback fehlt");
        // Mit de gültig.
        let mut de = BTreeMap::new();
        de.insert("a".to_string(), "A".to_string());
        catalog.insert_table("de", de);
        assert!(catalog.validate().is_ok());
        // Leerer Schlüssel ist ungültig.
        let mut broken = LocaleCatalog::new();
        let mut de2 = BTreeMap::new();
        de2.insert("   ".to_string(), "x".to_string());
        broken.insert_table("de", de2);
        assert!(broken.validate().is_err(), "leerer Schlüssel");
    }

    #[test]
    fn fehlerhafte_json_strings_fehler_sofort() {
        // Kaputtes JSON: sofortiger Fehler statt stiller Default-Werte.
        assert!(LocaleCatalog::parse_table("{kein json").is_err());
        // Wert ist kein String: Typ-Fehlpassung => Fehler.
        assert!(LocaleCatalog::parse_table(r#"{"a": 1}"#).is_err());
    }

    #[test]
    fn mods_ordner_fehlt_ist_kein_fehler() {
        // Plug-and-play: fehlendes mods/ liefert nur die Basistabellen
        // (gleiches Verhalten wie GameCatalog::load_from_dir_with_mods).
        let catalog = LocaleCatalog::load_from_dir_with_mods(ASSETS_DIR, "/pfad/gibt/es/nicht")
            .expect("fehlendes mods/ darf keinen Fehler liefern");
        assert_eq!(
            catalog.languages(),
            vec!["de".to_string(), "en".to_string()]
        );
    }
}
