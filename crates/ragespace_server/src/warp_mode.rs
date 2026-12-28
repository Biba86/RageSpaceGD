//! Warp-Modus-Konfiguration (v0.1.6.0, Prompt 6.0c.1).
//!
//! Stufe 6 trennt die *Frage*, wie Warps abgewickelt werden, von der
//! Mathematik selbst (`ragespace_shared::warp`, Prompt 6.0b). Der Modus
//! ist reine Server-Konfiguration: `main.rs` liest die Env-Var
//! `RAGESPACE_WARP_MODE`, parst sie fail-fast und gibt sie als
//! [`ServerRunConfig::warp_mode`](crate::net::ServerRunConfig) weiter.
//! Die zeitbasierte Warp-Verdrahtung (4-Phasen-State-Maschine +
//! `WarpPlan` aus `ragespace_shared::warp`) lebt seit v0.1.6.27
//! (Prompt 6.8b) in [`crate::net`]; der Default ist [`WarpMode::Timed`],
//! [`WarpMode::Instant`] bleibt der explizite Opt-out (Sofort-Sprung).

use serde::{Deserialize, Serialize};
use std::str::FromStr;

/// Wie der Server Warps abwickelt (Stufe 6, Prompt 6.0c.1).
///
/// Default ist [`WarpMode::Timed`] (seit v0.1.6.27, Prompt 6.8b): die
/// 4-Phasen-Warp-Sequenz läuft serverautoritär in [`crate::net`].
/// [`WarpMode::Instant`] bleibt der explizite Opt-out für Setups, die
/// den Sofort-Sprung ohne Animations-Fenster wollen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum WarpMode {
    /// Sofortiger Positionswechsel (Bestandsverhalten; expliziter
    /// Opt-out via `RAGESPACE_WARP_MODE=instant`).
    Instant,
    /// Zeitbasierte EVE-Warp-Abwicklung (Default): `WarpToCommand`
    /// startet die [`WarpRuntime`](crate::warp_runtime::WarpRuntime)
    /// (Align -> Warp -> Dropout, Telemetrie ~5 Hz, Energie-Abbuchung
    /// am Gate); `WarpToZone`/`ActivateStargate` bleiben der direkte
    /// Zonen-Sprung (Zonenwechsel ≠ Deep-Space-Warp).
    #[default]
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
/// `None` (nicht gesetzt) oder leer ⇒ Default [`WarpMode::Timed`];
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

    /// v0.1.6.27 (Prompt 6.8b): Default ist überall `Timed` (der
    /// 4-Phasen-Warp ist verdrahtet) — Derive, fehlende Env-Var, leerer
    /// und Whitespace-String.
    #[test]
    fn default_ist_timed() {
        assert_eq!(WarpMode::default(), WarpMode::Timed);
        assert_eq!(resolve_warp_mode(None), Ok(WarpMode::Timed));
        assert_eq!(resolve_warp_mode(Some(String::new())), Ok(WarpMode::Timed));
        assert_eq!(
            resolve_warp_mode(Some("   ".to_string())),
            Ok(WarpMode::Timed)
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
