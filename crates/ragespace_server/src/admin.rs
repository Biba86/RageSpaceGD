//! # Admin-Web-Backend & Telemetrie (v0.1.4)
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
//! | `GET` | `/api/health` | `{"status":"ok","version":"v0.1.4","uptime_secs":<f64>}` |
//! | `GET` | `/api/stats` | `{"tick_hz":30,"actual_tick_hz":<f64>,"total_ticks":<u64>,"connected_clients":<usize>}` |
//! | `POST` | `/api/control/shutdown` | `{"status":"shutting_down"}` — setzt das gemeinsame Flag |
//! | `GET` | `/api/world/players` | Liste aller Spielerkonten (v0.5.1) |
//! | `GET` | `/api/world/orders` | Liste aller offenen Markt-Orders (v0.5.1) |
//! | `POST` | `/api/world/orders` | Neue Markt-Order anlegen (JSON-Body; v0.5.1) |
//! | `POST` | `/api/world/orders/{order_id}/execute` | sell-Order des Eigentümers ausführen (JSON-Body `{"player_id":<i64>}`; v0.5.1) |
//!
//! Ohne konfiguriertes `shutdown_flag` antwortet der Shutdown-Endpunkt mit
//! `503` und `{"status":"no_shutdown_flag"}`. Die Welt-Endpunkte
//! (v0.5.1, Prompt 5.2) lesen/schreiben den geteilten
//! [`crate::persistence::Store`] (SQLite): ungültige Order-Eingaben liefern
//! `400`, nicht ausführbare Orders `409`, interne Fehler `500`.

use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, RwLock};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;
use tracing::{debug, error, info, warn};

use crate::net::TICK_HZ;
use crate::persistence::{OrderRecord, PlayerRecord, SharedStore, StoreError};

/// Server-Version, wie sie die Telemetrie-Endpunkte melden.
pub const SERVER_VERSION: &str = "v0.1.4";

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
    /// (Spielerkonten + Markt-Orders) für die Welt-Endpunkte
    /// (`/api/world/*`).
    pub world_store: SharedStore,
    /// Gemeinsames Shutdown-Flag; `None`, falls der Server ohne Flag läuft.
    pub shutdown_flag: Option<Arc<AtomicBool>>,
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
pub fn spawn(
    bind_addr: SocketAddr,
    state: SharedAdminState,
    world_store: SharedStore,
    shutdown_flag: Option<Arc<AtomicBool>>,
    bound_addr_tx: Option<mpsc::Sender<SocketAddr>>,
) -> Result<AdminHandle, Box<dyn std::error::Error>> {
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
                    .route("/api/health", get(health))
                    .route("/api/stats", get(stats))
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
#[derive(Serialize)]
struct StatusResponse {
    status: &'static str,
}

/// `GET /api/health` — Liveness-Meldung, Version und Uptime in Sekunden.
async fn health(State(ctx): State<AdminContext>) -> Json<HealthResponse> {
    // Poisoning bewusst entsorgen: ein Paniker in einem anderen Handler darf
    // die Health-Anfrage nicht blockieren.
    let state = ctx.state.read().unwrap_or_else(|poisoned| poisoned.into_inner());
    Json(HealthResponse {
        status: "ok",
        version: state.version.clone(),
        uptime_secs: state.started_at.elapsed().as_secs_f64(),
    })
}

/// `GET /api/stats` — Tick-Telemetrie (Soll/Ist-Rate, Count) und Client-Anzahl.
async fn stats(State(ctx): State<AdminContext>) -> Json<StatsResponse> {
    let state = ctx.state.read().unwrap_or_else(|poisoned| poisoned.into_inner());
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
/// Eingabefehler (`InvalidOrder`) -> `400`, alles andere -> `500`.
fn store_error_response(err: StoreError) -> (StatusCode, Json<ErrorResponse>) {
    match err {
        StoreError::InvalidOrder(msg) => {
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