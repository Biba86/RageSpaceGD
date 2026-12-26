//! Warp-Modus-Konfiguration (v0.1.6.0, Prompt 6.0c.1).
//!
//! Stufe 6 trennt die *Frage*, wie Warps abgewickelt werden, von der
//! Mathematik selbst (`ragespace_shared::warp`, Prompt 6.0b). Der Modus
//! ist reine Server-Konfiguration: `main.rs` liest die Env-Var
//! `RAGESPACE_WARP_MODE`, parst sie fail-fast und gibt sie als
//! [`ServerRunConfig::warp_mode`](crate::net::ServerRunConfig) weiter.
//! Die eigentliche zeitbasierte Warp-Verdrahtung (Align-Phase +
//! `WarpPlan` aus `ragespace_shared::warp`) folgt mit Prompt 6.8 — bis
//! dahin bleibt der Default [`WarpMode::Instant`] (Bestandsverhalten:
//! sofortiger Positionswechsel ohne Animation).

use serde::{Deserialize, Serialize};
use std::str::FromStr;

/// Wie der Server Warps abwickelt (Stufe 6, Prompt 6.0c.1).
///
/// Default ist [`WarpMode::Instant`], damit alle bestehenden Setups und
/// Tests ohne Verhaltensänderung laufen. [`WarpMode::Timed`] reserviert
/// die zeitbasierte EVE-Warp-Abwicklung; die Verdrahtung erfolgt mit
/// Prompt 6.8.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum WarpMode {
    /// Sofortiger Positionswechsel (Bestandsverhalten; Default).
    #[default]
    Instant,
    /// Zeitbasierte EVE-Warp-Abwicklung (Verdrahtung folgt mit Prompt 6.8).
    Timed,
}

impl FromStr for WarpMode {
    type Err = String;

    /// Case-insensitives Parsing (`"instant"`, `"TIMED"`, `"Timed"` …);
    /// führende/folgende Leerzeichen werden für Env-Werte ignoriert.
    /// Alles andere wird mit einer aussagekräftigen Meldung abgelehnt
    /// (fail-fast beim Server-Start).
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "instant" => Ok(WarpMode::Instant),
            "timed" => Ok(WarpMode::Timed),
            other => Err(format!(
                "Ungültiger Warp-Modus '{other}' (gültig: 'instant', 'timed')"
            )),
        }
    }
}

/// Löst den Warp-Modus aus der Env-Var `RAGESPACE_WARP_MODE` auf.
///
/// `None` (nicht gesetzt) oder leer ⇒ Default [`WarpMode::Instant`];
/// sonst Parsing per [`FromStr`] — ungültige Werte ergeben ein
/// aussagekräftiges `Err` (fail-fast in `main::load_config`). Bewusst
/// als reine Funktion (ohne Prozess-Globals) gebaut, damit die
/// Rangfolge unit-getestet werden kann (Muster wie `pick_admin_addr`
/// in `main.rs`).
pub fn resolve_warp_mode(from_env: Option<String>) -> Result<WarpMode, String> {
    match from_env {
        Some(value) if value.trim().is_empty() => Ok(WarpMode::default()),
        Some(value) => value.parse::<WarpMode>(),
        None => Ok(WarpMode::default()),
    }
}

#[cfg(test)]
mod tests {
    use super::{resolve_warp_mode, WarpMode};

    /// v0.1.6.0 (Prompt 6.0c.1): Default ist überall `Instant` —
    /// Derive, fehlende Env-Var, leerer und Whitespace-String.
    #[test]
    fn default_ist_instant() {
        assert_eq!(WarpMode::default(), WarpMode::Instant);
        assert_eq!(resolve_warp_mode(None), Ok(WarpMode::Instant));
        assert_eq!(
            resolve_warp_mode(Some(String::new())),
            Ok(WarpMode::Instant)
        );
        assert_eq!(
            resolve_warp_mode(Some("   ".to_string())),
            Ok(WarpMode::Instant)
        );
    }

    /// v0.1.6.0 (Prompt 6.0c.1): Parsing ist case-insensitiv.
    #[test]
    fn from_str_ist_case_insensitiv() {
        assert_eq!("instant".parse::<WarpMode>(), Ok(WarpMode::Instant));
        assert_eq!("Instant".parse::<WarpMode>(), Ok(WarpMode::Instant));
        assert_eq!("timed".parse::<WarpMode>(), Ok(WarpMode::Timed));
        assert_eq!("TIMED".parse::<WarpMode>(), Ok(WarpMode::Timed));
        assert_eq!("Timed".parse::<WarpMode>(), Ok(WarpMode::Timed));
    }

    /// v0.1.6.0 (Prompt 6.0c.1): Ungültige Werte werden fail-fast mit
    /// aussagekräftiger Meldung abgelehnt (Env-Override-Pfad); die
    /// Meldung nennt beide gültigen Werte.
    #[test]
    fn resolve_lehnt_ingueltige_werte_ab() {
        let err = "invalid".parse::<WarpMode>().unwrap_err();
        assert!(
            err.contains("instant") && err.contains("timed"),
            "Fehlermeldung nennt gültige Werte: {err}"
        );
        assert_eq!(resolve_warp_mode(Some("invalid".to_string())), Err(err));
    }
}
