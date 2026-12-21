//! # ragespace_server
//!
//! Dedizierter RageSpace-Server: headless, reines Rust-Binary ohne Godot.
//!
//! v0.1.1: Lauscht via `renet`/`renet_netcode` (Netcode-Protokoll,
//! `PROTOCOL_ID` aus `ragespace_shared`) auf UDP `127.0.0.1:5000`,
//! treibt einen deterministischen 30-Hz-Tick-Loop und beantwortet jedes
//! `ClientMessage::Ping` sofort mit `ServerMessage::Pong`.
//!
//! v0.1.2 (Schritt 1.3): Der Server-Loop liegt im Lib-Target
//! (`ragespace_server::net::run`) und wird von hier nur noch mit CLI/Logging
//! versorgt; Integrationstests (`tests/ping_pong.rs`) starten ihn direkt.
//!
//! v0.1.4: Das Binary startet zusätzlich den Admin-Web-Server (axum) auf
//! `127.0.0.1:8080` und besitzt das gemeinsame Shutdown-Flag, damit
//! `POST /api/control/shutdown` den Server sauber beenden kann.
//!
//! ## CLI
//!
//! - `--max-ticks <N>`: beendet sich nach `N` Ticks sauber (alternativ
//!   via Env-Var `RAGESPACE_MAX_TICKS`) – für automatisierte Tests/CI.

use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use tracing::error;

use ragespace_server::admin::DEFAULT_ADMIN_BIND_ADDR;
use ragespace_server::net::{run, ServerRunConfig, DEFAULT_BIND_ADDR, DEFAULT_MAX_CLIENTS};

fn main() {
    // Strukturiertes Konsolen-Logging; Level per RUST_LOG (Default: info).
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let cfg = match load_config() {
        Ok(cfg) => cfg,
        Err(err) => {
            error!("{err}");
            std::process::exit(1);
        }
    };

    if let Err(err) = run(cfg) {
        error!(%err, "Server wurde mit Fehler beendet");
        std::process::exit(1);
    }
}

/// Baut die Laufzeit-Konfiguration aus CLI-Args und Env-Var zusammen.
///
/// Die Bind-Adresse ist in v0.1.1 fest auf `127.0.0.1:5000` gesetzt
/// (Scope dieses Schritts); konfigurierbar ist allein `max_ticks`.
fn load_config() -> Result<ServerRunConfig, String> {
    let bind_addr = DEFAULT_BIND_ADDR
        .parse()
        .map_err(|err| format!("Ungültige Bind-Adresse '{DEFAULT_BIND_ADDR}': {err}"))?;
    let admin_bind_addr = DEFAULT_ADMIN_BIND_ADDR
        .parse()
        .map_err(|err| {
            format!("Ungültige Admin-Bind-Adresse '{DEFAULT_ADMIN_BIND_ADDR}': {err}")
        })?;
    // v0.1.4: Das Binary besitzt das Shutdown-Flag; der Admin-Endpunkt
    // `POST /api/control/shutdown` setzt es, damit der Tick-Loop sauber endet.
    let shutdown_flag = Arc::new(AtomicBool::new(false));
    Ok(ServerRunConfig {
        bind_addr,
        max_clients: DEFAULT_MAX_CLIENTS,
        max_ticks: parse_max_ticks()?,
        shutdown_flag: Some(Arc::clone(&shutdown_flag)),
        bound_addr_tx: None,
        // Produktion: fixes Admin-Port; die gebundene Adresse muss nicht
        // gemeldet werden (der Admin-Server loggt sie selbst).
        admin_bind_addr: Some(admin_bind_addr),
        bound_admin_addr_tx: None,
    })
}

/// Liest das Tick-Limit: CLI-Flag `--max-ticks <N>` hat Vorrang, sonst
/// Env-Var `RAGESPACE_MAX_TICKS`. `None` = unbegrenzt laufen.
fn parse_max_ticks() -> Result<Option<u64>, String> {
    let mut args = std::env::args().skip(1);
    let mut from_cli: Option<String> = None;
    while let Some(arg) = args.next() {
        if arg == "--max-ticks" {
            from_cli = Some(
                args.next()
                    .ok_or_else(|| "--max-ticks erwartet einen numerischen Wert".to_string())?,
            );
        }
    }

    let raw = from_cli.or_else(|| std::env::var("RAGESPACE_MAX_TICKS").ok());
    match raw {
        None => Ok(None),
        Some(value) => value
            .parse::<u64>()
            .map(Some)
            .map_err(|_| format!("Ungültige Tick-Anzahl '{value}': muss positive Ganzzahl sein")),
    }
}