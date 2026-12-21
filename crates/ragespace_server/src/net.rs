//! UDP-Server-Loop (renet + renet_netcode) mit deterministischem 30-Hz-Tick.
//!
//! Der Dedicated Server bindet einen UDP-Socket (Produktion:
//! `127.0.0.1:5000`), kapselt ihn in einen `NetcodeServerTransport`
//! (Netcode-Protokoll, gemeinsame `PROTOCOL_ID` aus `ragespace_shared`)
//! und treibt Server + Transport in einer festen 30-Hz-Schleife.
//! Jedes `ClientMessage::Ping` wird im selben Tick mit
//! `ServerMessage::Pong` beantwortet – Grundlage für die RTT-Messung
//! in Schritt 1.3.
//!
//! v0.2.1 (Schritt 2.2): Jeder verbundene Client bekommt das Startschiff
//! ([`DEFAULT_SHIP_ID`]) zugewiesen; dessen 6-DOF-Physik-Zustand
//! ([`step_ship_physics`]) wird in jedem Tick mit festem Zeitschritt
//! weitergetrieben. `ClientMessage::FlightInput` wird auf beiden
//! Channels entgegengenommen (pro Client gewinnt der letzte Wert).
//!
//! v0.2.2 (Schritt 2.3): Jeder Tick broadcastet den Welt-Zustand aller
//! aktiven Schiffe als [`ServerMessage::WorldSnapshot`] (Liste, sortiert
//! nach [`EntityId`]) an alle verbundenen Clients.
//!
//! v0.3.1 (Prompt 3.2): Ein fehlgeschlagener Admin-Bind ist nicht mehr
//! fatal — nur ein `warn!`; der UDP-Game-Loop läuft ohne HTTP-API weiter.

use std::collections::HashMap;
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use renet::{DefaultChannel, RenetServer, ServerEvent};
use renet_netcode::{NetcodeServerTransport, ServerAuthentication, ServerConfig};
use tracing::{debug, error, info, warn};

use ragespace_shared::{
    decode, encode, ClientMessage, EntityId, FlightInput, ServerMessage, ShipPhysicsState,
    ShipSnapshot, ShipTemplate, step_ship_physics, PROTOCOL_ID,
};

use crate::admin;

/// Server-Tickrate in Hertz.
pub const TICK_HZ: u32 = 30;

/// Fixe Delta-Zeit pro Tick (~33,33 ms). Deterministischer Schritt für
/// `server.update()`/`transport.update()` – unabhängig von der
/// tatsächlichen Verarbeitungszeit des Ticks.
///
/// Über Ganzzahl-Nanos konstruiert, weil `Duration::from_secs_f64`
/// keine `const fn` ist (1/30 s = 33.333.333 ns ≈ 33,333 ms).
pub const TICK_DURATION: Duration = Duration::from_nanos(1_000_000_000 / TICK_HZ as u64);

/// Standard-Bind-Adresse (Produktion).
pub const DEFAULT_BIND_ADDR: &str = "127.0.0.1:5000";

/// Standard-Obergrenze für gleichzeitige Client-Verbindungen.
pub const DEFAULT_MAX_CLIENTS: usize = 64;

/// v0.2.1: ID des Startschiffs, das jeder neuen Client-Verbindung
/// zugewiesen wird (muss im `GameCatalog` aus `assets_data/` existieren).
pub const DEFAULT_SHIP_ID: &str = "frigate_01";

/// Laufzeit-Konfiguration für [`run`].
///
/// Hinweis: kein `Clone`-Derive — [`mpsc::Sender`] ist nicht `Clone`, und
/// niemand klont diese Konfiguration.
#[derive(Debug)]
pub struct ServerRunConfig {
    /// UDP-Bind-Adresse (Produktion: `127.0.0.1:5000`; Tests: Port `0`).
    pub bind_addr: SocketAddr,
    /// Maximale Anzahl gleichzeitiger Client-Verbindungen.
    pub max_clients: usize,
    /// `Some(n)`: Server beendet sich nach `n` Ticks sauber
    /// (automatisierte Tests, z. B. `--max-ticks`/`RAGESPACE_MAX_TICKS`).
    /// `None`: läuft bis zum Prozess-Ende oder bis [`Self::shutdown_flag`]
    /// auf `true` gesetzt wird.
    pub max_ticks: Option<u64>,
    /// `Some(flag)`: der Tick-Loop beendet sich sauber, sobald das Flag auf
    /// `true` steht (Prüfung am Anfang jedes Ticks; Integrationstests,
    /// Schritt 1.3).
    pub shutdown_flag: Option<Arc<AtomicBool>>,
    /// `Some(tx)`: die tatsächlich gebundene Adresse wird nach dem Bind
    /// genau einmal durch den Kanal gesendet — nötig für Tests mit Port `0`
    /// (ephemerer Port, vom OS vergeben).
    pub bound_addr_tx: Option<mpsc::Sender<SocketAddr>>,
    /// v0.1.4: `Some(addr)` startet zusätzlich den asynchronen Admin-Web-
    /// Server (axum, siehe [`crate::admin`]) auf dieser Adresse — Produktion:
    /// `127.0.0.1:8080`, Tests: Port `0` (ephemerer Port). `None`: kein
    /// Webserver (bestehende Tests laufen unverändert).
    pub admin_bind_addr: Option<SocketAddr>,
    /// v0.1.4: `Some(tx)`: die tatsächlich gebundene Admin-Adresse wird nach
    /// dem Bind genau einmal durch den Kanal gesendet (nötig bei Port `0` in
    /// Integrationstests, siehe [`crate::admin::spawn`]).
    pub bound_admin_addr_tx: Option<mpsc::Sender<SocketAddr>>,
    /// v0.2.1: Statische Vorlage des Startschiffs für jede neue
    /// Client-Verbindung (z. B. `frigate_01`). Alle verbundenen Schiffe
    /// werden in jedem Tick mit [`step_ship_physics`] simuliert.
    pub initial_ship: ShipTemplate,
}

/// Führt den Dedicated Server aus, bis `cfg.max_ticks` Ticks vergangen sind,
/// `cfg.shutdown_flag` auf `true` gesetzt wird (Schritt 1.3) oder der Prozess
/// endet (unbegrenzt, wenn `None`).
///
/// Reihenfolge pro Tick (deterministisch, analog zum renet-Beispiel):
/// 1. `RenetServer::update` – Server-Zustandsmaschine weitertreiben,
/// 2. `NetcodeServerTransport::update` – eingehende Pakete empfangen,
/// 3. Verbindungs-Events verarbeiten (Logging via `tracing`),
/// 4. Applikations-Nachrichten verarbeiten (Ping -> Pong, FlightInput
///    einsammeln),
/// 4b. v0.2.1: 6-DOF-Physik für alle aktiven Schiffe treiben,
/// 4c. v0.2.2: World-Snapshot an alle Clients broadcasten,
/// 5. `NetcodeServerTransport::send_packets` – gepufferte Pakete senden.
///
/// Danach Schlaf bis zur nächsten Tick-Deadline (drift-frei via
/// `Instant`-Deadline) – keine 100-%-CPU-Last.
pub fn run(cfg: ServerRunConfig) -> Result<(), Box<dyn std::error::Error>> {
    let socket = UdpSocket::bind(cfg.bind_addr)?;
    // Der Tick-Loop darf beim recv nie blockieren; renet treibt alles
    // über nicht-blockierende update()-Aufrufe.
    socket.set_nonblocking(true)?;
    let local_addr = socket.local_addr()?;

    // Die tatsächlich gebundene Adresse (bei Port `0` vom OS vergeben) direkt
    // nach dem Bind melden, damit IntegrationsTests den Port kennen, ohne
    // ihn selbst zu vergeben (Schritt 1.3).
    if let Some(tx) = &cfg.bound_addr_tx {
        if tx.send(local_addr).is_err() {
            debug!("bound_addr_tx: Empfaenger bereits geschlossen");
        }
    }

    // v0.1.4: Admin-Web-Backend (optional). Der TCP-Bind erfolgt synchron,
    // damit die tatsächlich gebundene Adresse (bei Port `0`) deterministisch
    // gemeldet werden kann. Das eigentliche HTTP-Serving läuft in einem
    // eigenen OS-Thread mit eigener Current-Thread-Tokio-Runtime – der
    // 30-Hz-Game-Loop unten wird davon nie blockiert.
    // v0.3.1 (Prompt 3.2): Ein fehlgeschlagener Admin-Bind ist nicht mehr
    // fatal — der Server braucht für den Client-Start primär UDP; ein
    // belegter Admin-Port (z. B. 8080 von einer anderen App) erzeugt nur
    // ein Warn, der Game-Loop läuft trotzdem.
    let admin_state = admin::new_shared_state();
    let admin_handle = match cfg.admin_bind_addr {
        Some(bind_addr) => match admin::spawn(
            bind_addr,
            Arc::clone(&admin_state),
            cfg.shutdown_flag.clone(),
            cfg.bound_admin_addr_tx.clone(),
        ) {
            Ok(handle) => Some(handle),
            Err(err) => {
                warn!(
                    %err,
                    bind = %bind_addr,
                    "Admin-Web-Backend nicht gestartet – Game-Loop läuft ohne HTTP-API weiter"
                );
                None
            }
        },
        None => None,
    };

    let server_config = ServerConfig {
        // Netcode verlangt die aktuelle Zeit als Duration seit UNIX-Epoche.
        current_time: SystemTime::now().duration_since(UNIX_EPOCH)?,
        max_clients: cfg.max_clients,
        protocol_id: PROTOCOL_ID,
        public_addresses: vec![local_addr],
        // Unsecure reicht für lokale Entwicklung (Schritt 1.2); die
        // verschlüsselte Verbindung via ConnectToken folgt mit dem
        // echten Client (Schritt 1.3+).
        authentication: ServerAuthentication::Unsecure,
    };

    let mut transport = NetcodeServerTransport::new(server_config, socket)?;
    let mut server = RenetServer::new(Default::default());

    info!(
        bind = %local_addr,
        protocol_id = PROTOCOL_ID,
        tick_hz = TICK_HZ,
        max_clients = cfg.max_clients,
        "RageSpace-Server lauscht auf UDP"
    );

    let mut tick: u64 = 0;
    let mut next_tick = Instant::now();

    // Telemetrie (v0.1.4): geglättete Ist-Tickrate als exponentiell geglätteter
    // Moving Average (EMA, Alpha = 0.2) über die gemessenen Tick-Intervalle.
    // `None` bis zum ersten Messzeitpunkt — der erste Tick enthält noch
    // Setup-Zeit und wäre als Einzelmessung irreführend.
    let mut last_telemetry_at: Option<Instant> = None;
    let mut actual_tick_hz = 0.0_f64;

    // v0.2.1: 6-DOF-Flugphysik — dynamischer Zustand pro verbundenem
    // Client (Schlüssel: renet-Client-ID) plus der jeweils neueste, noch
    // nicht angewandte FlightInput pro Client (letzter Wert gewinnt).
    let mut ship_states: HashMap<u64, ShipPhysicsState> = HashMap::new();
    let mut pending_flight_inputs: HashMap<u64, FlightInput> = HashMap::new();

    loop {
        // 0) Shutdown-Signal (Integrationstests, Schritt 1.3): sauber vor dem
        //    naechsten Tick beenden.
        if let Some(flag) = &cfg.shutdown_flag {
            if flag.load(Ordering::Relaxed) {
                info!("Shutdown-Signal empfangen – fahre sauber herunter");
                break;
            }
        }

        // 1) Server-Zustandsmaschine um die feste Delta-Zeit weitertreiben.
        server.update(TICK_DURATION);

        // 2) Eingehende Netzwerk-Pakete empfangen.
        transport.update(TICK_DURATION, &mut server)?;

        // 3) Verbindungs-Events sauber loggen.
        while let Some(event) = server.get_event() {
            match event {
                ServerEvent::ClientConnected { client_id } => {
                    // v0.2.1: Neue Verbindung bekommt das Startschiff im
                    // Ruhezustand (Nullort, keine Bewegung) zugewiesen.
                    ship_states.insert(client_id, ShipPhysicsState::new());
                    pending_flight_inputs.remove(&client_id);
                    info!(client_id, ship = %cfg.initial_ship.id, "Client verbunden");
                }
                ServerEvent::ClientDisconnected { client_id, reason } => {
                    ship_states.remove(&client_id);
                    pending_flight_inputs.remove(&client_id);
                    info!(client_id, ?reason, "Client getrennt");
                }
            }
        }

        // 4) Applikations-Nachrichten: Ping -> Pong (sofort, im selben Tick)
        //    und FlightInput einsammeln (Anwendung in Schritt 4b).
        handle_client_messages(&mut server, &mut pending_flight_inputs);

        // 4b) v0.2.1: 6-DOF-Physik für alle aktiven Schiffe — fester Tick-
        //     Schritt; auch ohne neue Nachricht wirkt der Trägheitsdämpfer.
        step_all_ship_physics(
            &mut ship_states,
            &mut pending_flight_inputs,
            &cfg.initial_ship,
            TICK_DURATION.as_secs_f32(),
        );

        // 4c) v0.2.2: Welt-Zustand aller aktiven Schiffe als Snapshot an
        //     alle Clients broadcasten (Server-Autorität; der Client
        //     rendelt ausschließlich diesen Zustand).
        broadcast_world_snapshot(&mut server, &ship_states, &cfg.initial_ship, tick);

        // 5) Gepufferte Pakete an die Clients senden.
        transport.send_packets(&mut server);

        tick += 1;

        // Telemetrie (v0.1.4): Shared-Admin-State ohne Blocking aktualisieren
        // (Write-Lock nur für wenige Feld-Zuweisungen; die HTTP-Handler lesen
        // via Read-Lock). Poisoning wird bewusst entsorgt: ein Paniker in
        // einem Handler darf die Telemetrie nicht blockieren.
        {
            let now = Instant::now();
            if let Some(previous) = last_telemetry_at {
                let dt = now - previous;
                if !dt.is_zero() {
                    let instantaneous_hz = 1.0 / dt.as_secs_f64();
                    actual_tick_hz = if actual_tick_hz == 0.0 {
                        instantaneous_hz
                    } else {
                        0.8 * actual_tick_hz + 0.2 * instantaneous_hz
                    };
                }
            }
            last_telemetry_at = Some(now);

            let mut state = admin_state.write().unwrap_or_else(|poisoned| poisoned.into_inner());
            state.total_ticks = tick;
            state.actual_tick_hz = actual_tick_hz;
            state.connected_clients = server.clients_id().len();
        }

        if let Some(max_ticks) = cfg.max_ticks {
            if tick >= max_ticks {
                info!(ticks = tick, "max_ticks erreicht – fahre sauber herunter");
                break;
            }
        }

        // 6) Drift-frei schlafen bis zur nächsten Tick-Deadline.
        next_tick += TICK_DURATION;
        let now = Instant::now();
        if next_tick > now {
            std::thread::sleep(next_tick - now);
        } else {
            // Verzug (bei dieser Leichtlast bei 30 Hz unerwartet): Neu
            // synchronisieren statt Aufholjagd.
            warn!(
                overshoot_ms = now.saturating_duration_since(next_tick).as_millis() as u64,
                "Tick liegt im Verzug – Neu-Synchronisierung"
            );
            next_tick = now;
        }

        debug!(tick, "Tick abgeschlossen");
    }

    // Admin-Web-Backend sauber herunterfahren (Graceful-Shutdown-Signal +
    // Thread-Join), damit kein Hintergrund-Thread zurückbleibt. Auf Fehlerpfaden
    // (z. B. `transport.update` gibt `Err` zurück) übernimmt
    // `AdminHandle::drop` mindestens das Signal.
    if let Some(handle) = admin_handle {
        handle.shutdown();
    }

    Ok(())
}

/// Prüft bei allen verbundenen Clients beide Standard-Channels
/// (unzuverlässig + zuverlässig sortiert) und beantwortet jedes
/// `ClientMessage::Ping` sofort mit `ServerMessage::Pong`.
///
/// Die Antwort geht über den zuverlässig sortierten Channel, damit der
/// Client das Pong garantiert erhält (RTT-Messung in Schritt 1.3).
///
/// v0.2.1: Jedes `ClientMessage::FlightInput` (beide Channels) wird in
/// `pending_flight_inputs` abgelegt — pro Client gewinnt der letzte Wert
/// — und im nächsten Physik-Schritt (4b des Tick-Loops) angewandt.
///
/// Hinweis: `DefaultChannel` ist nicht `Copy`, daher prüft jeder Channel
/// eine eigene Schleife mit frischem Enum-Wert.
fn handle_client_messages(
    server: &mut RenetServer,
    pending_flight_inputs: &mut HashMap<u64, FlightInput>,
) {
    for client_id in server.clients_id() {
        while let Some(raw) = server.receive_message(client_id, DefaultChannel::Unreliable) {
            handle_raw_message(server, client_id, &raw, pending_flight_inputs);
        }
        while let Some(raw) = server.receive_message(client_id, DefaultChannel::ReliableOrdered) {
            handle_raw_message(server, client_id, &raw, pending_flight_inputs);
        }
    }
}

/// Decodiert eine einzelne Rohe Nachricht und verarbeitet sie.
///
/// Der `match` ist bewusst ohne `_`-Zweig exhaustiv: Sobald
/// `ClientMessage` weitere Varianten erhält, erzwingt der Compiler hier
/// die Behandlung (kein stilles Verwerfen unbekannter Nachrichten).
fn handle_raw_message(
    server: &mut RenetServer,
    client_id: u64,
    raw: &[u8],
    pending_flight_inputs: &mut HashMap<u64, FlightInput>,
) {
    match decode::<ClientMessage>(raw) {
        Ok(ClientMessage::Ping { timestamp }) => {
            let pong = ServerMessage::Pong { timestamp };
            match encode(&pong) {
                Ok(bytes) => {
                    server.send_message(client_id, DefaultChannel::ReliableOrdered, bytes);
                    debug!(client_id, timestamp, "Ping -> Pong");
                }
                Err(err) => {
                    error!(client_id, %err, "Pong konnte nicht codiert werden");
                }
            }
        }
        Ok(ClientMessage::FlightInput { thrust, rotation }) => {
            // v0.2.1: Letzter Wert gewinnt für den nächsten Physik-Schritt
            // (auf dem unzuverlässigen Channel sind Duplikate und
            // Reihenvertauschungen möglich).
            pending_flight_inputs.insert(client_id, FlightInput { thrust, rotation });
            debug!(client_id, "FlightInput angenommen");
        }
        Err(err) => {
            warn!(client_id, %err, "ungültige ClientMessage-Bytes empfangen");
        }
    }
}

/// v0.2.1: Treibt die 6-DOF-Physik für alle aktiven Schiffe um einen
/// festen Tick-Schritt weiter ([`step_ship_physics`]). Der jeweils
/// neueste `FlightInput` eines Clients wird genau einmal verbraucht;
/// ohne neue Nachricht gilt der leere Input — dann wirkt nur der
/// Trägheitsdämpfer.
fn step_all_ship_physics(
    ship_states: &mut HashMap<u64, ShipPhysicsState>,
    pending_flight_inputs: &mut HashMap<u64, FlightInput>,
    template: &ShipTemplate,
    dt: f32,
) {
    for (client_id, state) in ship_states.iter_mut() {
        let input = pending_flight_inputs.remove(client_id).unwrap_or_default();
        step_ship_physics(state, template, &input, dt);
    }
}

/// v0.2.2: Codiert den Welt-Zustand aller aktiven Schiffe **einmal pro
/// Tick** und sendet ihn an alle verbundenen Clients
/// ([`DefaultChannel::Unreliable`] — ein Snapshot ist eine
/// zustandsbehaftete Momentaufnahme; ein verlorenes Paket wird vom
/// nächsten überholt).
///
/// Deterministisch: Die Liste ist nach [`EntityId`] sortiert; die Bytes
/// werden genau einmal encodiert und pro Client nur geklont. `tick` ist
/// reine Telemetrie (Logging) und fließt nicht ins Wire-Format.
fn broadcast_world_snapshot(
    server: &mut RenetServer,
    ship_states: &HashMap<u64, ShipPhysicsState>,
    template: &ShipTemplate,
    tick: u64,
) {
    if ship_states.is_empty() {
        return;
    }
    let mut ships: Vec<(EntityId, ShipSnapshot)> = ship_states
        .iter()
        .map(|(client_id, state)| {
            (
                *client_id,
                ShipSnapshot {
                    entity_id: *client_id,
                    ship_template_id: template.id.clone(),
                    position: state.position,
                    rotation: state.rotation,
                    velocity: state.velocity,
                },
            )
        })
        .collect();
    ships.sort_by_key(|(entity_id, _)| *entity_id);
    let ship_count = ships.len();
    let snapshot = ServerMessage::WorldSnapshot {
        ships: ships.into_iter().map(|(_, ship)| ship).collect(),
    };
    let bytes = match encode(&snapshot) {
        Ok(bytes) => bytes,
        Err(err) => {
            error!(%err, "WorldSnapshot konnte nicht codiert werden");
            return;
        }
    };
    for client_id in server.clients_id() {
        server.send_message(client_id, DefaultChannel::Unreliable, bytes.clone());
    }
    debug!(tick, ships = ship_count, "WorldSnapshot an alle Clients gesendet");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// v0.2.1: Echtes Startschiff aus `assets_data/` (CWD-unabhängig
    /// über `CARGO_MANIFEST_DIR`).
    fn test_ship_template() -> ShipTemplate {
        ShipTemplate::load_from_file(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets_data/ships/frigate_01.ron"
        ))
        .expect("assets_data/ships/frigate_01.ron muss parsebar sein")
    }

    #[test]
    fn server_init_und_drei_ticks_ohne_panik() {
        // Port 0 -> das OS vergibt einen freien ephemeren Port
        // (parallel-test-safe). 3 Ticks à 30 Hz ≈ 100 ms Laufzeit.
        let cfg = ServerRunConfig {
            bind_addr: "127.0.0.1:0".parse().expect("Test-Bind-Adresse muss gültig sein"),
            max_clients: 4,
            max_ticks: Some(3),
            shutdown_flag: None,
            bound_addr_tx: None,
            admin_bind_addr: None,
            bound_admin_addr_tx: None,
            initial_ship: test_ship_template(),
        };
        let result = run(cfg);
        assert!(
            result.is_ok(),
            "Server muss 3 Ticks fehlerfrei schaffen, bekam: {result:?}"
        );
    }

    #[test]
    fn run_auf_belegtem_port_liefert_fehler_statt_panik() {
        // Einen Port belegen und versuchen, einen zweiten Server darauf
        // zu binden: muss als Err zurückkommen (kein Panic, keine
        // Endlosschleife).
        let blocker = UdpSocket::bind("127.0.0.1:0").expect("Blocker-Socket muss binden");
        let cfg = ServerRunConfig {
            bind_addr: blocker.local_addr().expect("local_addr des Blockers"),
            max_clients: 4,
            max_ticks: Some(1),
            shutdown_flag: None,
            bound_addr_tx: None,
            admin_bind_addr: None,
            bound_admin_addr_tx: None,
            initial_ship: test_ship_template(),
        };
        assert!(run(cfg).is_err(), "Bind auf belegten Port muss fehlschlagen");
    }

    #[test]
    fn belegter_admin_port_ist_nicht_fatal() {
        // v0.3.1: Einen TCP-Port belegen, damit der Admin-Bind in `run`
        // scheitert. Der Server muss trotzdem sauber 1 Tick schaffen und
        // `Ok` liefern — nur ein `warn!`, kein fataler Fehler.
        let blocker =
            std::net::TcpListener::bind("127.0.0.1:0").expect("Blocker-Port muss binden");
        let admin_addr = blocker.local_addr().expect("local_addr des Blockers");
        // `blocker` bleibt bis zum Ende der Test-Funktion gebunden.
        let cfg = ServerRunConfig {
            bind_addr: "127.0.0.1:0".parse().expect("Test-Bind-Adresse muss gültig sein"),
            max_clients: 4,
            max_ticks: Some(1),
            shutdown_flag: None,
            bound_addr_tx: None,
            admin_bind_addr: Some(admin_addr),
            bound_admin_addr_tx: None,
            initial_ship: test_ship_template(),
        };
        let result = run(cfg);
        assert!(
            result.is_ok(),
            "Belegter Admin-Port darf den Server nicht stoppen, bekam: {result:?}"
        );
    }
}