//! # Admin-Web-Backend & Telemetrie (v0.5.3)
//!
//! Asynchrone `axum`-Verwaltungsschnittstelle (JSON-API) des Dedicated-Servers,
//! standardmäßig auf `127.0.0.1:8080`. Der HTTP-Server läuft in einem
//! **eigenen OS-Thread mit eigener Current-Thread-Tokio-Runtime**
//! (`tokio::runtime::Builder::new_current_thread().enable_all().build()`),
//! damit der deterministische 30-Hz-Game-Loop im Haupt-Thread niemals
//! blockiert oder gestört wird.
//!
//! ## Datenfluss
//!
//! Der Tick-Loop ([`crate::net::run`]) aktualisiert den geteilten
//! [`AdminState`] bei jedem Tick ohne Blocking (Write-Lock nur für wenige
//! Feld-Zuweisungen, Poisoning wird entsorgt); die HTTP-Handler lesen den
//! Zustand über einen Read-Lock. Das bestehende `Arc<AtomicBool>`-Shutdown-Flag
//! wird vom Shutdown-Endpunkt gesetzt und vom Tick-Loop ausgewertet.
//!
//! ## Endpunkte
//!
//! | Methode | Pfad | Antwort |
//! |---------|------|---------|
//! | `GET` | `/` | Eingebettetes HTML-Dashboard (v0.5.2) |
//! | `GET` | `/api/health` | `{"status":"ok","version":"v0.1.5.5","uptime_secs":<f64>}` |
//! | `GET` | `/api/stats` | `{"tick_hz":30,"actual_tick_hz":<f64>,"total_ticks":<u64>,"connected_clients":<usize>}` |
//! | `GET` | `/api/players` | Live-Client-Liste + Anzahl (v0.5.2) |
//! | `POST` | `/api/players/{client_id}/kick` | Kick-Kommando in den Tick-Loop reihen (v0.5.2) |
//! | `GET` | `/api/sectors` | Sternsysteme mit Zonen + Sprungtoren (statisch, v0.5.2) |
//! | `GET` | `/api/space` | Alle SpaceObjects des Katalogs, sortiert nach (system_id, id) (statisch, v0.1.6.1) |
//! | `GET` | `/api/mods` | Geladene Mod-Manifeste, inkl. deaktivierter (statisch, v0.5.3) |
//! | `GET` | `/api/locales/{lang}` | Lokalisierungstabelle der Sprache (DE-Basis + Mod-Overlays; `404` bei unbekannter Sprache; v0.1.5.5) |
//! | `POST` | `/api/broadcast` | Server-Meldung an alle Clients (JSON-Body `{"message":<str>}`; v0.5.2) |
//! | `GET` | `/api/world/economy` | Ökonomie-Konfiguration (v0.5.2) |
//! | `PUT` | `/api/world/economy` | Ökonomie-Konfiguration ersetzen (JSON-Body; v0.5.2) |
//! | `GET` | `/api/world/hangar` | Alle Hangar-Einträge aller Spieler/Stationen (v0.5.2) |
//! | `GET` | `/api/world/players` | Liste aller Spielerkonten (v0.5.1) |
//! | `GET` | `/api/world/orders` | Liste aller offenen Markt-Orders (v0.5.1) |
//! | `POST` | `/api/world/orders` | Neue Markt-Order anlegen (JSON-Body; v0.5.1) |
//! | `POST` | `/api/world/orders/{order_id}/execute` | sell-Order des Eigentümers ausführen (JSON-Body `{"player_id":<i64>}`; v0.5.1) |
//! | `POST` | `/api/control/shutdown` | `{"status":"shutting_down"}` — setzt das gemeinsame Flag |
//!
//! Ohne konfiguriertes `shutdown_flag` antwortet der Shutdown-Endpunkt mit
//! `503` und `{"status":"no_shutdown_flag"}`. Die Welt-Endpunkte
//! (v0.5.1, Prompt 5.2) lesen/schreiben den geteilten
//! [`crate::persistence::Store`] (SQLite): ungültige Order-Eingaben liefern
//! `400`, nicht ausführbare Orders `409`, interne Fehler `500`.
//! v0.5.2 (Prompt 5.3): Die Live-Endpunkte (Clients, Kick, Broadcast,
//! Ökonomie, Hangar) ergänzen die Welt-Endpunkte. Kick/Broadcast laufen
//! über den mpsc-Kommandokanal [`AdminCommand`], den der Tick-Loop pro
//! Tick non-blocking abarbeitet — geschlossen (Server im Shutdown)
//! antworten beide mit `503` und `{"status":"server_shutting_down"}`.
//! Ungültige Ökonomie-Werte (PUT) liefern `400`
//! ([`StoreError::InvalidEconomy`]).
//! v0.5.3 (Prompt 5.4): `GET /api/mods` liefert die beim Start aus
//! `mods/*/mod.ron` geladenen Mod-Manifeste ([`GameCatalog::loaded_mods`],
//! deterministisch nach `(load_order, id)`); das Dashboard zeigt sie als
//! eigene Sektion.
//! v0.1.5.5 (Prompt 5.6): `GET /api/locales/{lang}` liefert die
//! Lokalisierungstabellen aus [`LocaleCatalog`] (Basis
//! `assets_data/locales/`, per-Key-Fallback auf Deutsch, Mod-Overlays
//! aus `mods/*/locales/`); unbekannte Sprachen antworten `404`. Das
//! Dashboard hat einen DE/EN-Umschalter (localStorage) und holt sich
//! seine Übersetzungen über denselben Endpunkt.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, RwLock};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::Html;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;
use tracing::{debug, error, info, warn};

use ragespace_shared::locales::LocaleCatalog;
use ragespace_shared::{EconomyConfig, GameCatalog, ModManifest, SpaceObject, ZoneKind};

use crate::net::TICK_HZ;
use crate::persistence::{HangarRecord, OrderRecord, PlayerRecord, SharedStore, StoreError};

/// Server-Version, wie sie die Telemetrie-Endpunkte melden.
/// v0.1.5.5 (Prompt 5.6): DE/EN-Lokalisierung für Client-UI und dieses
/// Dashboard (`GET /api/locales/{lang}`).
pub const SERVER_VERSION: &str = "v0.1.5.5";

/// Standard-Bind-Adresse des Admin-Web-Backends (Produktion, siehe `main.rs`).
/// v0.3.1 (Prompt 3.2): per CLI `--admin-addr` oder Env-Var
/// `RAGESPACE_ADMIN_ADDR` überschreibbar.
pub const DEFAULT_ADMIN_BIND_ADDR: &str = "127.0.0.1:8080";

/// Thread-sicherer, vom 30-Hz-Tick-Loop bei jedem Tick aktualisierter
/// Telemetrie-Zustand. Wird als [`SharedAdminState`] mit den HTTP-Handlern
/// geteilt; Write-Locks dauern nur wenige Feld-Zuweisungen (kein Blocking des
/// Game-Loops), Read-Locks nur die Serialisierung der Antwort.
#[derive(Debug)]
pub struct AdminState {
    /// Server-Version (z. B. `"v0.1.4"`).
    pub version: String,
    /// Zeitpunkt des Serverstarts (Basis für die Uptime).
    pub started_at: Instant,
    /// Anzahl bisher abgeschlossener Ticks.
    pub total_ticks: u64,
    /// Soll-Tickrate in Hz (konstant, siehe [`crate::net::TICK_HZ`]).
    pub tick_hz: u32,
    /// Geglättete gemessene Ist-Tickrate in Hz (EMA über Tick-Intervalle;
    /// `0.0`, bis der erste Messpunkt vorliegt).
    pub actual_tick_hz: f64,
    /// Aktuell verbundene Clients (aus der renet-Server-Sicht).
    pub connected_clients: usize,
    /// v0.5.2 (Prompt 5.3): Live-Client-Liste (wer ist in welchem
    /// System/welcher Zone unterwegs) — pro Tick vom Tick-Loop neu
    /// gebaut (siehe `crate::net::run`); Read-Lock nur für die
    /// Serialisierung der Antwort.
    pub live_clients: Vec<LiveClientInfo>,
}

/// v0.5.2 (Prompt 5.3): Snapshot eines verbundenen Clients für
/// `GET /api/players` (Admin-Dashboard). Wird pro Tick aus der
/// renet-Server-Sicht + der Kampfschaden-Welt gebaut (siehe
/// `crate::net::run`) und ist damit bewusst ein momentaner Zustand,
/// keine persistierte Entität.
#[derive(Debug, Clone, Serialize)]
pub struct LiveClientInfo {
    /// Netcode-Client-ID (gleichzeitig Account-Schlüssel, v0.5.1).
    pub client_id: u64,
    /// Schiffsvorlage des Clients (`None`, falls noch nie ein Schiff
    /// registriert wurde — z. B. unmittelbar nach dem Connect).
    pub ship_template_id: Option<String>,
    /// Sternsystem-ID der Sicht-Zone des Clients.
    pub system_id: String,
    /// Zonen-ID der Sicht-Zone des Clients.
    pub zone_id: String,
}

/// v0.5.2 (Prompt 5.3): Kommando der Admin-HTTP-Handler an den
/// 30-Hz-Tick-Loop. Der renet-Server existiert nur im Tick-Loop; die
/// Handler laufen in einem eigenen OS-Thread. Die Handler reihen ihre
/// Kommandos über [`AdminContext::admin_command_tx`] ein; der
/// Tick-Loop arbeitet sie pro Tick non-blocking ab (Schritt 0b in
/// `crate::net::run`).
#[derive(Debug, Clone)]
pub enum AdminCommand {
    /// Trennt den Client mit dieser ID sauber
    /// (`RenetServer::disconnect`, im Tick-Loop ausgeführt).
    Kick {
        /// Netcode-Client-ID des zu trennenden Clients.
        client_id: u64,
    },
    /// Sendet eine Server-Meldung ([`ServerMessage::Broadcast`],
    /// zuverlässig sortiert) an alle verbundenen Clients.
    Broadcast {
        /// Meldungstext.
        message: String,
    },
}

/// Geteilter Zugriffstyp auf [`AdminState`].
pub type SharedAdminState = Arc<RwLock<AdminState>>;

/// Erzeugt den mit Startzeit/Version gefüllten geteilten Admin-Zustand.
pub fn new_shared_state() -> SharedAdminState {
    Arc::new(RwLock::new(AdminState {
        version: SERVER_VERSION.to_string(),
        started_at: Instant::now(),
        total_ticks: 0,
        tick_hz: TICK_HZ,
        actual_tick_hz: 0.0,
        connected_clients: 0,
        live_clients: Vec::new(),
    }))
}

/// Clone-fähiger Kontext für die axum-Handler: der geteilte Telemetrie-Zustand
/// ([`SharedAdminState`]), der geteilte Welt-Store ([`SharedStore`], v0.5.1)
/// plus das bestehende `Arc<AtomicBool>`-Shutdown-Flag (geteilt mit dem
/// Tick-Loop aus [`crate::net::ServerRunConfig`]).
#[derive(Clone)]
pub struct AdminContext {
    /// Geteilter Telemetrie-Zustand (Read-Lock in den Handlern).
    pub state: SharedAdminState,
    /// v0.5.1 (Prompt 5.2): Geteilter SQLite-Store der Server-Welt
    /// (Spielerkonten + Markt-Orders + Hangare) für die Welt-Endpunkte
    /// (`/api/world/*`).
    pub world_store: SharedStore,
    /// v0.5.2 (Prompt 5.3): Statischer Spielkatalog (Sternsysteme/
    /// Zonen/Sprungtore) für die Sektor-Übersicht (`GET /api/sectors`).
    /// v0.5.3 (Prompt 5.4): enthält zusätzlich die Mod-Manifeste
    /// (`loaded_mods`) für `GET /api/mods`.
    pub catalog: Arc<GameCatalog>,
    /// v0.1.5.5 (Prompt 5.6): Lokalisierungstabellen (DE/EN-Basis +
    /// Mod-Overlays) für `GET /api/locales/{lang}`. Unveränderlich nach
    /// dem Laden (Fail-fast in `main`), daher `Arc` ohne Locking.
    pub locales: Arc<LocaleCatalog>,
    /// v0.5.2 (Prompt 5.3): Kommandokanal zum Tick-Loop (Kick/
    /// Broadcast); geschlossen, sobald der Tick-Loop sein Ende
    /// erreicht hat (dann antworten die Live-Endpunkte mit `503`).
    pub admin_command_tx: mpsc::Sender<AdminCommand>,
    /// Gemeinsames Shutdown-Flag; `None`, falls der Server ohne Flag läuft.
    pub shutdown_flag: Option<Arc<AtomicBool>>,
}

/// v0.1.5.5 (Prompt 5.6): Bundelt die Abhängigkeiten von [`spawn`].
///
/// Mit `locales` wäre die Signatur von [`spawn`] auf 8 Argumente
/// angewachsen und hätte das clippy-Schwella für `too_many_arguments`
/// (7) überschritten; die Struktur folgt dem Muster von
/// `MessageContext` in [`crate::net`] und hält die Signatur schlank.
pub struct AdminSpawnDeps {
    /// Geteilter Telemetrie-Zustand (von `net::run` erzeugt).
    pub state: SharedAdminState,
    /// v0.5.1 (Prompt 5.2): Geteilter SQLite-Store der Server-Welt.
    pub world_store: SharedStore,
    /// v0.5.2 (Prompt 5.3): Statischer Spielkatalog (`/api/sectors`,
    /// `/api/mods`).
    pub catalog: Arc<GameCatalog>,
    /// v0.1.5.5 (Prompt 5.6): Lokalisierungstabellen
    /// (`/api/locales/{lang}`).
    pub locales: Arc<LocaleCatalog>,
    /// v0.5.2 (Prompt 5.3): Kommandokanal zum Tick-Loop (Kick/
    /// Broadcast).
    pub admin_command_tx: mpsc::Sender<AdminCommand>,
    /// Gemeinsames Shutdown-Flag; `None`, falls der Server ohne Flag läuft.
    pub shutdown_flag: Option<Arc<AtomicBool>>,
    /// v0.1.4: Kanal für die tatsächlich gebundene Admin-Adresse
    /// (bei Port `0` vom OS vergeben).
    pub bound_addr_tx: Option<mpsc::Sender<SocketAddr>>,
}
/// Handle zum Admin-Server-Thread (aus [`crate::net::run`] gehalten).
///
/// [`AdminHandle::shutdown`] löst das Graceful-Shutdown-Signal aus und wartet
/// auf den Thread; auf Fehlerpfaden (z. B. early `return Err` im Tick-Loop)
/// sendet die Drop-Implementation mindestens das Signal, damit kein
/// Hintergrund-Thread zurückbleibt.
pub struct AdminHandle {
    shutdown_tx: Option<oneshot::Sender<()>>,
    join_handle: Option<JoinHandle<()>>,
}

impl AdminHandle {
    /// Löst das Graceful-Shutdown-Signal aus und wartet auf das Ende des
    /// Admin-Threads (der axum-Server schließt offene Verbindungen sauber ab).
    pub fn shutdown(mut self) {
        self.signal();
        if let Some(handle) = self.join_handle.take() {
            let _ = handle.join();
        }
    }

    /// Sendet das Shutdown-Signal (nur einmalig; wiederholte Aufrufe sind
    /// No-Ops).
    fn signal(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
    }
}

impl Drop for AdminHandle {
    fn drop(&mut self) {
        // Fehlerpfade: mindestens signalisieren, aber nicht warten – der
        // Aufrufer soll bei `Err` nicht zusätzlich blockieren.
        self.signal();
    }
}

/// Startet den Admin-Web-Server in einem **eigenen OS-Thread** mit eigener
/// Current-Thread-Tokio-Runtime und meldet die tatsächlich gebundene Adresse
/// (bei Port `0` vom OS vergeben) deterministisch an `bound_addr_tx`.
///
/// Der TCP-Bind erfolgt bewusst **synchron** vor dem Thread-Start: Bind-Fehler
/// propagieren als `Err` an den Aufrufer statt still im Hintergrund zu
/// scheitern. Ab v0.3.1 (Prompt 3.2) stuft [`crate::net::run`] diesen Fehler
/// nicht mehr als fatal ein: ein belegter Admin-Port erzeugt nur ein `warn!`,
/// der UDP-Game-Loop läuft ohne HTTP-API weiter.
///
/// v0.5.1 (Prompt 5.2): `world_store` ist der geteilte SQLite-Store der
/// Server-Welt, den die Welt-Endpunkte (`/api/world/*`) lesen/schreiben.
/// v0.5.2 (Prompt 5.3): `catalog` (statischer Spielkatalog für
/// `GET /api/sectors`) und `admin_command_tx` (Kommandokanal zum
/// Tick-Loop für Kick/Broadcast) ergänzen den Kontext.
/// v0.1.5.5 (Prompt 5.6): `locales` (Lokalisierungstabellen für
/// `GET /api/locales/{lang}`) ergänzt den Kontext — ab hier als
/// [`AdminSpawnDeps`]-Struktur gebündelt (Clippy
/// `too_many_arguments`: 8/7), gleiches Muster wie `MessageContext`
/// in [`crate::net`].
pub fn spawn(
    bind_addr: SocketAddr,
    deps: AdminSpawnDeps,
) -> Result<AdminHandle, Box<dyn std::error::Error>> {
    // Argumente entpacken — der übrige Körper bleibt damit unverändert.
    let AdminSpawnDeps {
        state,
        world_store,
        catalog,
        locales,
        admin_command_tx,
        shutdown_flag,
        bound_addr_tx,
    } = deps;
    let std_listener = std::net::TcpListener::bind(bind_addr)?;
    std_listener.set_nonblocking(true)?;
    let bound_addr = std_listener.local_addr()?;
    if let Some(tx) = bound_addr_tx {
        if tx.send(bound_addr).is_err() {
            debug!("bound_admin_addr_tx: Empfaenger bereits geschlossen");
        }
    }

    let ctx = AdminContext {
        state,
        world_store,
        catalog,
        locales,
        admin_command_tx,
        shutdown_flag,
    };
    let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();

    let join_handle = thread::Builder::new()
        .name("admin-http".to_string())
        .spawn(move || {
            // Eigene Current-Thread-Runtime im Hintergrund-Thread: teilt keine
            // Threads/State mit dem 30-Hz-Game-Loop.
            let runtime = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime,
                Err(err) => {
                    error!(%err, "Admin-Runtime konnte nicht gebaut werden");
                    return;
                }
            };
            runtime.block_on(async move {
                // Sync-gebundenen Listener in den Tokio-IO-Driver überführen
                // (erfordert laufende Runtime – hier per block_on gegeben).
                let listener = match tokio::net::TcpListener::from_std(std_listener) {
                    Ok(listener) => listener,
                    Err(err) => {
                        error!(%err, "Admin-Listener konnte nicht an Tokio uebergeben werden");
                        return;
                    }
                };
                info!(addr = %bound_addr, "Admin-Web-Backend lauscht auf HTTP");
                let app = Router::new()
                    // v0.5.2 (Prompt 5.3): eingebettetes HTML-Dashboard.
                    .route("/", get(dashboard))
                    .route("/api/health", get(health))
                    .route("/api/stats", get(stats))
                    // v0.5.2 (Prompt 5.3): Live-Endpunkte (Clients,
                    // Kick/Broadcast über den Kommandokanal, Sektoren).
                    .route("/api/players", get(players_live))
                    .route("/api/players/{client_id}/kick", post(players_kick))
                    .route("/api/sectors", get(sectors))
                    // v0.1.6.1 (Prompt 6.0c.2): Weltobjekte (statisch).
                    .route("/api/space", get(space))
                    // v0.5.3 (Prompt 5.4): Mod-Manifeste (statisch).
                    .route("/api/mods", get(mods))
                    // v0.1.5.5 (Prompt 5.6): Lokalisierungstabellen
                    // (statisch, DE-Basis + Mod-Overlays).
                    .route("/api/locales/{lang}", get(locales_table))
                    .route("/api/broadcast", post(broadcast))
                    .route("/api/control/shutdown", post(control_shutdown))
                    // v0.5.1 (Prompt 5.2): Welt-Endpunkte (SQLite-Store).
                    .route("/api/world/players", get(world_players))
                    .route(
                        "/api/world/orders",
                        get(world_orders).post(world_create_order),
                    )
                    .route(
                        "/api/world/orders/{order_id}/execute",
                        post(world_execute_order),
                    )
                    // v0.5.2 (Prompt 5.3): Ökonomie + Hangar (Store).
                    .route(
                        "/api/world/economy",
                        get(world_economy).put(world_economy_set),
                    )
                    .route("/api/world/hangar", get(world_hangar))
                    .with_state(ctx);
                let serve = axum::serve(listener, app).with_graceful_shutdown(async move {
                    // Auf das Signal aus `AdminHandle::shutdown`/`Drop` warten.
                    let _ = shutdown_rx.await;
                });
                if let Err(err) = serve.await {
                    error!(%err, "Admin-Server wurde mit Fehler beendet");
                }
            });
        })?;

    Ok(AdminHandle {
        shutdown_tx: Some(shutdown_tx),
        join_handle: Some(join_handle),
    })
}

/// Antwort von `GET /api/health`.
#[derive(Serialize)]
struct HealthResponse {
    status: &'static str,
    version: String,
    uptime_secs: f64,
}

/// Antwort von `GET /api/stats`.
#[derive(Serialize)]
struct StatsResponse {
    tick_hz: u32,
    actual_tick_hz: f64,
    total_ticks: u64,
    connected_clients: usize,
}

/// Ein-Feld-Statusmeldung für `POST /api/control/shutdown` (200er *und*
/// 503er Fall – gleiche Struktur, unterschiedlicher Statuscode).
/// v0.5.2: auch für Kick/Broadcast (`kick_queued`/`broadcast_queued`
/// bzw. `server_shutting_down`).
#[derive(Serialize)]
struct StatusResponse {
    status: &'static str,
}

/// v0.5.2 (Prompt 5.3): Eingebettetes HTML-Dashboard (`GET /`).
/// Bewusst ein einziges, abhängigkeitsfreies Dokument (fetch-API +
/// Intervall-Polling), damit der Server keine statischen Dateien
/// braucht. Zeigt Health/Stats, die Live-Client-Liste, die Sektor-
/// Übersicht, Ökonomie und Hangar; Kick/Broadcast/Economy-PUT sind
/// per Formular bedienbar.
/// v0.1.5.5 (Prompt 5.6): DE/EN-Umschalter — die Übersetzungen
/// kommen aus `GET /api/locales/{lang}` (dieselben Tabellen wie der
/// Godot-Client), die Auswahl liegt in `localStorage`.
const DASHBOARD_HTML: &str = r#"<!doctype html>
<html lang="de">
<head>
<meta charset="utf-8">
<title>RageSpace Admin</title>
<style>
 body { font-family: monospace; background: #101418; color: #d8e0e8; margin: 2rem; }
 h1 { font-size: 1.3rem; } h2 { font-size: 1.05rem; margin-top: 1.6rem; }
 table { border-collapse: collapse; margin-top: .5rem; }
 th, td { border: 1px solid #2c3640; padding: .25rem .6rem; text-align: left; }
 th { background: #1a2129; }
 button { background: #24405c; color: #d8e0e8; border: 1px solid #3a5a7a; padding: .2rem .7rem; cursor: pointer; }
 input, select { background: #101418; color: #d8e0e8; border: 1px solid #3a5a7a; padding: .2rem .4rem; }
 #status { color: #8aa; margin-left: .6rem; font-size: .9rem; }
 #langbar { margin-top: .4rem; font-size: .9rem; }
</style>
</head>
<body>
<h1><span data-i18n="admin.title">RageSpace Admin-Dashboard</span> <span id="status" data-i18n="admin.auto_refresh">(auto-refresh 2s)</span></h1>
<div id="langbar"><label><span data-i18n="admin.language">Sprache</span> <select id="lang"><option value="de">DE</option><option value="en">EN</option></select></label></div>

<h2 data-i18n="admin.section_health">Health &amp; Stats</h2>
<pre id="health"></pre>

<h2 data-i18n="admin.section_players">Spieler (live)</h2>
<table id="players"><thead><tr><th data-i18n="admin.th.client_id">Client-ID</th><th data-i18n="admin.th.ship">Schiff</th><th data-i18n="admin.th.system">System</th><th data-i18n="admin.th.zone">Zone</th><th></th></tr></thead><tbody></tbody></table>

<h2 data-i18n="admin.section_sectors">Sektoren</h2>
<pre id="sectors"></pre>

<h2 data-i18n="admin.section_mods">Mods</h2>
<table id="mods"><thead><tr><th data-i18n="admin.th.mod_id">ID</th><th data-i18n="admin.th.mod_name">Name</th><th data-i18n="admin.th.mod_version">Version</th><th data-i18n="admin.th.mod_author">Autor</th><th data-i18n="admin.th.mod_order">Reihenfolge</th><th data-i18n="admin.th.mod_enabled">Aktiv</th></tr></thead><tbody></tbody></table>

<h2 data-i18n="admin.section_economy">Ökonomie</h2>
<form id="econ"></form>
<pre id="economy"></pre>

<h2 data-i18n="admin.section_hangar">Hangar</h2>
<table id="hangar"><thead><tr><th data-i18n="admin.th.player">Spieler</th><th data-i18n="admin.th.station">Station</th><th data-i18n="admin.th.item">Item</th><th data-i18n="admin.th.quantity">Menge</th></tr></thead><tbody></tbody></table>

<h2 data-i18n="admin.section_broadcast">Broadcast</h2>
<form id="broadcast"><input id="bc-msg" size="48" placeholder="Nachricht" data-i18n-ph="admin.broadcast_placeholder"> <button data-i18n="admin.broadcast_send">Senden</button></form>

<script>
async function api(path, opts) {
  const res = await fetch(path, opts);
  const text = await res.text();
  let body; try { body = JSON.parse(text); } catch (e) { body = text; }
  if (!res.ok) throw new Error((body && body.error) || res.status);
  return body;
}
function esc(s) { return String(s).replace(/[&<>"]/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;'}[c])); }

// v0.1.5.5 (Prompt 5.6): Lokalisierung — Tabelle kommt aus
// `GET /api/locales/{lang}`, unbekannter Key fällt auf sich selbst
// zurück (sichtbar statt still verschwinden).
let T = {};
let lang = 'de';
function t(k) { return T[k] !== undefined ? T[k] : k; }
function applyI18n() {
  document.querySelectorAll('[data-i18n]').forEach(el => { el.textContent = t(el.dataset.i18n); });
  document.querySelectorAll('[data-i18n-ph]').forEach(el => { el.placeholder = t(el.dataset.i18nPh); });
  document.documentElement.lang = lang;
}

async function refreshHealth() {
  const h = await api('/api/health');
  const s = await api('/api/stats');
  document.getElementById('health').textContent =
    t('admin.health_version') + ' ' + h.version + '\n' +
    t('admin.health_uptime') + ' ' + h.uptime_secs.toFixed(1) + 's' + '\n' +
    t('admin.health_ticks') + ' ' + s.total_ticks + ' (' + s.actual_tick_hz.toFixed(1) + ' Hz)' + '\n' +
    t('admin.health_clients') + ' ' + s.connected_clients;
}
async function refreshPlayers() {
  const p = await api('/api/players');
  const rows = p.clients.map(c =>
    '<tr><td>' + c.client_id + '</td><td>' + esc(c.ship_template_id || '-') + '</td>' +
    '<td>' + esc(c.system_id) + '</td><td>' + esc(c.zone_id) + '</td>' +
    '<td><button data-kick="' + c.client_id + '">' + esc(t('admin.th.kick')) + '</button></td></tr>').join('');
  document.querySelector('#players tbody').innerHTML = rows;
}
async function refreshSectors() {
  const rows = await api('/api/sectors');
  document.getElementById('sectors').textContent = rows.map(s =>
    s.system_id + ' — ' + s.system_name + '\n' +
    s.zones.map(z => '  zone ' + z.zone_id + ' (' + z.kind + '): ' + z.name).join('\n') +
    (s.stargates.length ? '\n' + s.stargates.map(g => '  gate ' + g.gate_id + ' -> ' + g.target_system_id + '/' + g.target_zone_id).join('\n') : '')
  ).join('\n\n');
}
async function refreshMods() {
  const rows = await api('/api/mods');
  document.querySelector('#mods tbody').innerHTML = rows.map(m =>
    '<tr><td>' + esc(m.id) + '</td><td>' + esc(m.name) + '</td><td>' + esc(m.version) + '</td>' +
    '<td>' + esc(m.author || '-') + '</td><td>' + m.load_order + '</td><td>' + esc(m.enabled ? t('admin.enabled_yes') : t('admin.enabled_no')) + '</td></tr>').join('');
}
async function refreshEconomy() {
  const e = await api('/api/world/economy');
  document.getElementById('economy').textContent = JSON.stringify(e, null, 2);
  document.getElementById('econ').innerHTML =
    'broker_fee_percent <input name="broker_fee_percent" value="' + e.broker_fee_percent + '"> ' +
    'sales_tax_percent <input name="sales_tax_percent" value="' + e.sales_tax_percent + '"> ' +
    'starting_credits <input name="starting_credits" value="' + e.starting_credits + '"> ' +
    '<button>' + esc(t('admin.economy_apply')) + '</button>';
}
async function refreshHangar() {
  const rows = await api('/api/world/hangar');
  document.querySelector('#hangar tbody').innerHTML = rows.map(r =>
    '<tr><td>' + r.player_id + '</td><td>' + esc(r.station_zone_id) + '</td>' +
    '<td>' + esc(r.item_id) + '</td><td>' + r.quantity + '</td></tr>').join('');
}
document.addEventListener('click', async ev => {
  const kick = ev.target.dataset && ev.target.dataset.kick;
  if (kick) {
    try { await api('/api/players/' + kick + '/kick', { method: 'POST' }); } catch (e) { alert(e.message); }
    refreshPlayers();
  }
});
document.getElementById('broadcast').addEventListener('submit', async ev => {
  ev.preventDefault();
  const message = document.getElementById('bc-msg').value;
  try {
    await api('/api/broadcast', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ message: message }) });
  } catch (e) { alert(e.message); }
});
document.getElementById('econ').addEventListener('submit', async ev => {
  ev.preventDefault();
  const fd = new FormData(ev.target);
  const economy = {
    broker_fee_percent: Number(fd.get('broker_fee_percent')),
    sales_tax_percent: Number(fd.get('sales_tax_percent')),
    starting_credits: Number(fd.get('starting_credits')),
  };
  try {
    await api('/api/world/economy', { method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(economy) });
  } catch (e) { alert(e.message); }
  refreshEconomy();
});
// v0.1.5.5 (Prompt 5.6): Sprachwahl (localStorage) + Initialisierung.
// Fällt auf die Browser-Sprache zurück, dann auf Deutsch.
async function refreshAll() {
  await Promise.all([refreshHealth(), refreshPlayers(), refreshSectors(), refreshEconomy(), refreshHangar(), refreshMods()]);
}
async function setLang(l) {
  lang = (l === 'en') ? 'en' : 'de';
  localStorage.setItem('ragespace_lang', lang);
  document.getElementById('lang').value = lang;
  try { T = await api('/api/locales/' + lang); } catch (e) { T = {}; }
  applyI18n();
  await refreshAll();
}
document.getElementById('lang').addEventListener('change', ev => setLang(ev.target.value));
const savedLang = localStorage.getItem('ragespace_lang');
const navLang = String(navigator.language || 'de').slice(0, 2).toLowerCase();
setLang(savedLang === 'de' || savedLang === 'en' ? savedLang : (navLang === 'en' ? 'en' : 'de'));
setInterval(function () { refreshHealth(); refreshPlayers(); refreshHangar(); }, 2000);
</script>
</body>
</html>"#;

/// `GET /` — liefert das eingebettete HTML-Dashboard aus
/// [`DASHBOARD_HTML`] (v0.5.2, Prompt 5.3).
async fn dashboard() -> Html<&'static str> {
    Html(DASHBOARD_HTML)
}

/// `GET /api/health` — Liveness-Meldung, Version und Uptime in Sekunden.
async fn health(State(ctx): State<AdminContext>) -> Json<HealthResponse> {
    // Poisoning bewusst entsorgen: ein Paniker in einem anderen Handler darf
    // die Health-Anfrage nicht blockieren.
    let state = ctx
        .state
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    Json(HealthResponse {
        status: "ok",
        version: state.version.clone(),
        uptime_secs: state.started_at.elapsed().as_secs_f64(),
    })
}

/// `GET /api/stats` — Tick-Telemetrie (Soll/Ist-Rate, Count) und Client-Anzahl.
async fn stats(State(ctx): State<AdminContext>) -> Json<StatsResponse> {
    let state = ctx
        .state
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    Json(StatsResponse {
        tick_hz: state.tick_hz,
        actual_tick_hz: state.actual_tick_hz,
        total_ticks: state.total_ticks,
        connected_clients: state.connected_clients,
    })
}

/// v0.5.1 (Prompt 5.2): Fehlerantwort der Welt-Endpunkte
/// (`400` ungültige Eingabe, `409` nicht ausführbar, `500` intern).
#[derive(Serialize)]
struct ErrorResponse {
    error: String,
}

/// v0.5.1 (Prompt 5.2): JSON-Body von `POST /api/world/orders`.
#[derive(Deserialize)]
struct CreateOrderRequest {
    /// `"sell"` oder `"buy"`.
    side: String,
    /// Account des Order-Erstellers (netcode-Client-ID).
    owner_id: i64,
    /// Item-ID (z. B. `"ore"`).
    item_id: String,
    /// System-ID des Marktplatzes (z. B. `"sol_alpha"`).
    system_id: String,
    /// Preis pro Einheit in Credits (>= 0).
    price_per_unit: i64,
    /// Order-Menge (> 0).
    quantity: i64,
}

/// v0.5.1 (Prompt 5.2): JSON-Body von
/// `POST /api/world/orders/{order_id}/execute`.
#[derive(Deserialize)]
struct ExecuteOrderRequest {
    /// Ausführender Account — muss der Eigentümer der Order sein.
    player_id: i64,
}

/// Mappt einen [`StoreError`] auf die passende HTTP-Antwort:
/// Eingabefehler (`InvalidOrder`/`InvalidEconomy`) -> `400`, alles
/// andere -> `500`.
fn store_error_response(err: StoreError) -> (StatusCode, Json<ErrorResponse>) {
    match err {
        StoreError::InvalidOrder(msg) | StoreError::InvalidEconomy(msg) => {
            (StatusCode::BAD_REQUEST, Json(ErrorResponse { error: msg }))
        }
        other => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse {
                error: other.to_string(),
            }),
        ),
    }
}

/// `GET /api/world/players` — alle Spielerkonten (v0.5.1, Prompt 5.2).
async fn world_players(
    State(ctx): State<AdminContext>,
) -> Result<Json<Vec<PlayerRecord>>, (StatusCode, Json<ErrorResponse>)> {
    ctx.world_store
        .all_players()
        .map(Json)
        .map_err(store_error_response)
}

/// `GET /api/world/orders` — alle offenen Markt-Orders (v0.5.1).
async fn world_orders(
    State(ctx): State<AdminContext>,
) -> Result<Json<Vec<OrderRecord>>, (StatusCode, Json<ErrorResponse>)> {
    ctx.world_store
        .all_orders()
        .map(Json)
        .map_err(store_error_response)
}

/// `POST /api/world/orders` — legt eine Markt-Order an (v0.5.1).
/// Ungültige Eingabe (Seite/Preis/Menge) -> `400`.
async fn world_create_order(
    State(ctx): State<AdminContext>,
    Json(request): Json<CreateOrderRequest>,
) -> Result<Json<OrderRecord>, (StatusCode, Json<ErrorResponse>)> {
    ctx.world_store
        .create_order(
            &request.side,
            request.owner_id,
            &request.item_id,
            &request.system_id,
            request.price_per_unit,
            request.quantity,
        )
        .map(Json)
        .map_err(store_error_response)
}

/// `POST /api/world/orders/{order_id}/execute` — führt eine sell-Order
/// aus (v0.5.1): Inventar-Abzug, Order-Löschung und Gutschrift laufen
/// atomar in einer SQLite-Transaktion. `409`, wenn die Order nicht
/// ausführbar ist (unbekannt, buy-Seite, fremder Ausführer oder
/// Inventar unzureichend).
async fn world_execute_order(
    State(ctx): State<AdminContext>,
    Path(order_id): Path<i64>,
    Json(request): Json<ExecuteOrderRequest>,
) -> Result<Json<crate::persistence::OrderExecution>, (StatusCode, Json<ErrorResponse>)> {
    match ctx
        .world_store
        .execute_sell_order(order_id, request.player_id)
    {
        Ok(Some(execution)) => Ok(Json(execution)),
        Ok(None) => Err((
            StatusCode::CONFLICT,
            Json(ErrorResponse {
                error: format!(
                    "Order {order_id} nicht ausführbar (unbekannt, buy-Seite, \
                     fremder Ausführer oder Inventar unzureichend)"
                ),
            }),
        )),
        Err(err) => Err(store_error_response(err)),
    }
}

/// `POST /api/control/shutdown` — setzt das gemeinsame Shutdown-Flag, das der
/// Tick-Loop (`crate::net::run`) am nächsten Tick-Header auswertet und den
/// Server sauber beendet. Ohne konfiguriertes Flag: `503`.
async fn control_shutdown(State(ctx): State<AdminContext>) -> (StatusCode, Json<StatusResponse>) {
    match &ctx.shutdown_flag {
        Some(flag) => {
            flag.store(true, Ordering::Relaxed);
            info!("Shutdown-Signal über POST /api/control/shutdown gesetzt");
            (
                StatusCode::OK,
                Json(StatusResponse {
                    status: "shutting_down",
                }),
            )
        }
        None => {
            warn!("Shutdown angefragt, aber kein `shutdown_flag` konfiguriert");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(StatusResponse {
                    status: "no_shutdown_flag",
                }),
            )
        }
    }
}

// ===================== v0.5.2 (Prompt 5.3): Live-Admin =====================

/// v0.5.2 (Prompt 5.3): Antwort von `GET /api/players` — Live-Client-
/// Liste (wer sitzt in welchem System/welcher Zone) plus die Anzahl
/// aus der renet-Server-Sicht.
#[derive(Serialize)]
struct PlayersResponse {
    connected_clients: usize,
    clients: Vec<LiveClientInfo>,
}

/// v0.5.2 (Prompt 5.3): JSON-Body von `POST /api/broadcast`.
#[derive(Deserialize)]
struct BroadcastRequest {
    /// Meldungstext für alle verbundenen Clients.
    message: String,
}

/// `GET /api/players` — Live-Client-Liste (v0.5.2): pro Tick vom
/// Tick-Loop gebauter [`LiveClientInfo`]-Snapshot.
async fn players_live(State(ctx): State<AdminContext>) -> Json<PlayersResponse> {
    let state = ctx
        .state
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    Json(PlayersResponse {
        connected_clients: state.connected_clients,
        clients: state.live_clients.clone(),
    })
}

/// `POST /api/players/{client_id}/kick` — reiht ein Kick-Kommando in
/// den Tick-Loop ein (v0.5.2): der renet-Server existiert nur dort,
/// der HTTP-Thread kann selbst nicht trennen. Channel geschlossen
/// (Server im Shutdown) -> `503`.
async fn players_kick(
    State(ctx): State<AdminContext>,
    Path(client_id): Path<u64>,
) -> (StatusCode, Json<StatusResponse>) {
    match ctx.admin_command_tx.send(AdminCommand::Kick { client_id }) {
        Ok(()) => {
            info!(client_id, "Kick über Admin-API eingereiht");
            (
                StatusCode::OK,
                Json(StatusResponse {
                    status: "kick_queued",
                }),
            )
        }
        Err(_) => {
            warn!(client_id, "Kick nicht möglich – Tick-Loop bereits beendet");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(StatusResponse {
                    status: "server_shutting_down",
                }),
            )
        }
    }
}

/// `POST /api/broadcast` — sendet eine Server-Meldung an alle
/// verbundenen Clients (v0.5.2): wird als [`AdminCommand::Broadcast`]
/// in den Tick-Loop eingereiht, der sie als `ServerMessage::Broadcast`
/// (zuverlässig sortiert) an alle Clients verteilt.
async fn broadcast(
    State(ctx): State<AdminContext>,
    Json(request): Json<BroadcastRequest>,
) -> (StatusCode, Json<StatusResponse>) {
    match ctx.admin_command_tx.send(AdminCommand::Broadcast {
        message: request.message,
    }) {
        Ok(()) => {
            info!("Broadcast über Admin-API eingereiht");
            (
                StatusCode::OK,
                Json(StatusResponse {
                    status: "broadcast_queued",
                }),
            )
        }
        Err(_) => {
            warn!("Broadcast nicht möglich – Tick-Loop bereits beendet");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(StatusResponse {
                    status: "server_shutting_down",
                }),
            )
        }
    }
}

/// v0.5.2 (Prompt 5.3): Eine Zeile der Sektoren-Übersicht
/// (`GET /api/sectors`): Sternsystem + Zonen + Sprungtore aus dem
/// statischen Katalog.
#[derive(Serialize)]
struct SectorRow {
    system_id: String,
    system_name: String,
    zones: Vec<SectorZone>,
    stargates: Vec<SectorStargate>,
}

/// v0.5.2: Eine Zone einer Sektor-Zeile.
#[derive(Serialize)]
struct SectorZone {
    zone_id: String,
    name: String,
    /// `"asteroid_belt"`, `"open_space"` oder `"station"`.
    kind: &'static str,
}

/// v0.5.2: Ein Sprungtor einer Sektor-Zeile.
#[derive(Serialize)]
struct SectorStargate {
    gate_id: String,
    name: String,
    zone_id: String,
    target_system_id: String,
    target_zone_id: String,
}

/// Mappt eine [`ZoneKind`] auf einen stabilen API-String
/// (v0.5.2, Prompt 5.3).
fn zone_kind_str(kind: ZoneKind) -> &'static str {
    match kind {
        ZoneKind::AsteroidBelt { .. } => "asteroid_belt",
        ZoneKind::OpenSpace => "open_space",
        ZoneKind::Station => "station",
    }
}

/// `GET /api/sectors` — Übersicht aller Sternsysteme mit Zonen und
/// Sprungtoren (statisch aus dem Katalog; v0.5.2, Prompt 5.3).
/// Deterministisch (alphabetisch nach System-ID, `BTreeMap`).
async fn sectors(State(ctx): State<AdminContext>) -> Json<Vec<SectorRow>> {
    let rows = ctx
        .catalog
        .systems
        .values()
        .map(|system| SectorRow {
            system_id: system.id.clone(),
            system_name: system.name.clone(),
            zones: system
                .zones
                .values()
                .map(|zone| SectorZone {
                    zone_id: zone.id.clone(),
                    name: zone.name.clone(),
                    kind: zone_kind_str(zone.kind),
                })
                .collect(),
            stargates: system
                .stargates
                .values()
                .map(|gate| SectorStargate {
                    gate_id: gate.id.clone(),
                    name: gate.name.clone(),
                    zone_id: gate.zone_id.clone(),
                    target_system_id: gate.target_system_id.clone(),
                    target_zone_id: gate.target_zone_id.clone(),
                })
                .collect(),
        })
        .collect();
    Json(rows)
}

/// `GET /api/mods` — Liste der beim Serverstart geladenen Mod-Manifeste
/// (v0.5.3, Prompt 5.4): alle `mods/*/mod.ron` aus
/// [`GameCatalog::loaded_mods`], deterministisch sortiert nach
/// `(load_order, id)` — inklusive deaktivierter Mods (`enabled: false`,
/// deren Inhalt **nicht** angewendet wurde).
async fn mods(State(ctx): State<AdminContext>) -> Json<Vec<ModManifest>> {
    Json(ctx.catalog.loaded_mods.clone())
}

/// `GET /api/space` — alle SpaceObjects des Katalogs (v0.1.6.1,
/// Prompt 6.0c.2): [`GameCatalog::all_space_objects`], deterministisch
/// sortiert nach `(system_id, id)`; direkte Serialisierung wie
/// `GET /api/mods` (statischer Endpunkt, kein Tick-Loop-Zugriff).
async fn space(State(ctx): State<AdminContext>) -> Json<Vec<SpaceObject>> {
    Json(ctx.catalog.all_space_objects())
}

/// `GET /api/locales/{lang}` — Lokalisierungstabelle der Sprache
/// (v0.1.5.5, Prompt 5.6): Basis `assets_data/locales/<lang>.json`,
/// per-Key-Fallback auf [`ragespace_shared::DEFAULT_LANGUAGE`] (`"de"`),
/// Mod-Overlays aus `mods/*/locales/<lang>.json`
/// ([`LocaleCatalog::effective_table`]). Unbekannte Sprachen -> `404`
/// mit [`ErrorResponse`].
async fn locales_table(
    State(ctx): State<AdminContext>,
    Path(lang): Path<String>,
) -> Result<Json<BTreeMap<String, String>>, (StatusCode, Json<ErrorResponse>)> {
    ctx.locales.effective_table(&lang).map(Json).ok_or((
        StatusCode::NOT_FOUND,
        Json(ErrorResponse {
            error: format!("Unbekannte Sprache: '{lang}'"),
        }),
    ))
}

/// `GET /api/world/economy` — aktuelle Ökonomie-Konfiguration
/// (v0.5.2, Prompt 5.3: Broker-Gebühr/Umsatzsteuer/Startguthaben).
async fn world_economy(State(ctx): State<AdminContext>) -> Json<EconomyConfig> {
    Json(ctx.world_store.economy())
}

/// `PUT /api/world/economy` — ersetzt die Ökonomie-Konfiguration zur
/// Laufzeit (v0.5.2, Prompt 5.3; **nicht** persistent — Quelle der
/// Wahrheit bleibt `assets_data/economy.ron`). Ungültige Werte
/// (Gebühren außerhalb 0..=100, negatives Startguthaben) -> `400`.
async fn world_economy_set(
    State(ctx): State<AdminContext>,
    Json(economy): Json<EconomyConfig>,
) -> Result<Json<EconomyConfig>, (StatusCode, Json<ErrorResponse>)> {
    ctx.world_store
        .set_economy(economy)
        .map_err(store_error_response)?;
    info!("Ökonomie-Konfiguration über Admin-API geändert");
    Ok(Json(ctx.world_store.economy()))
}

/// `GET /api/world/hangar` — alle Hangar-Einträge aller
/// Spieler/Stationen (v0.5.2, Prompt 5.3; deterministisch nach
/// Spieler, Station, Item sortiert).
async fn world_hangar(
    State(ctx): State<AdminContext>,
) -> Result<Json<Vec<HangarRecord>>, (StatusCode, Json<ErrorResponse>)> {
    ctx.world_store
        .all_hangar_inventory()
        .map(Json)
        .map_err(store_error_response)
}
