//! Integrationstest (Schritt 2.3, v0.2.2): World-Snapshot & Delta-Sync.
//!
//! Startet den Server-Loop (aus dem Lib-Target) in einem Hintergrund-Thread
//! auf einem ephemeren Port (`127.0.0.1:0`) und verbindet **zwei**
//! [`NetClient`]s. Client A fährt ~1,5 s Volllast in Bug-Richtung (`-Z`),
//! Client B bleibt untouched. Erwartung: Der Server broadcastet jeden Tick
//! (30 Hz) einen `ServerMessage::WorldSnapshot` mit **beiden** Schiffen
//! (sortiert nach `entity_id`, Vorlage `frigate_01`); A hat sich deutlich
//! nach `-Z` bewegt (`position.z < -0,5`), B liegt exakt im Nullort.
//!
//! Aufruf: `cargo test -p ragespace_server --test world_snapshot -- --nocapture`

use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use glam::Vec3;
use ragespace_client::NetClient;
use ragespace_server::net::{run, ServerRunConfig, StartWorldContent, DEFAULT_SHIP_ID};
use ragespace_server::warp_mode::WarpMode;
use ragespace_shared::{GameCatalog, ServerMessage, ShipTemplate};

/// Maximale Wartezeit für Bind-Adresse, Handshake und Snapshots. Der
/// Netcode-Handshake braucht mehrere Roundtrips; der Server tickt mit
/// 30 Hz — 5 s sind fehlertolerant gegen langsame CI-Maschinen.
const TIMEOUT: Duration = Duration::from_secs(5);

/// Delta zwischen den Client-Updates (~100 Hz, Pacing wie in ping_pong.rs:
/// echter Schlaf pro Iteration, damit die interne renet/Netcode-Zeit nicht
/// schneller läuft als die reale).
const UPDATE_DELTA: Duration = Duration::from_millis(10);

/// Dauer des Schub-Manövers auf Client A (reale Zeit, ~45 Server-Ticks).
const THRUST_DURATION: Duration = Duration::from_millis(1500);

/// Treibt `client` bis zum abgeschlossenen Handshake (Pacing mit echtem
/// Schlaf — siehe Modul-Doku in `ragespace_client::net`).
fn wait_connected(client: &mut NetClient) {
    let start = Instant::now();
    while !client.is_connected() {
        client
            .update(UPDATE_DELTA)
            .expect("Update waehrend des Handshakes darf nicht fehlschlagen");
        assert!(
            start.elapsed() < TIMEOUT,
            "Handshake dauerte laenger als {TIMEOUT:?}"
        );
        thread::sleep(UPDATE_DELTA);
    }
}

#[test]
fn world_snapshot_broadcast_zeigt_bewegung() {
    // 1) Server in einem Hintergrund-Thread starten (Port 0 -> vom OS
    //    vergebener Port, parallell-test-safe).
    let (addr_tx, addr_rx) = mpsc::channel();
    let shutdown_flag = Arc::new(AtomicBool::new(false));
    let server_shutdown = Arc::clone(&shutdown_flag);

    let server = thread::spawn(move || {
        let cfg = ServerRunConfig {
            bind_addr: "127.0.0.1:0"
                .parse()
                .expect("Test-Bind-Adresse muss gueltig sein"),
            max_clients: 4,
            max_ticks: None,
            shutdown_flag: Some(server_shutdown),
            bound_addr_tx: Some(addr_tx),
            admin_bind_addr: None,
            bound_admin_addr_tx: None,
            initial_ship: ShipTemplate::load_from_file(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../assets_data/ships/frigate_01.ron"
            ))
            .expect("assets_data/ships/frigate_01.ron muss parsebar sein"),
            // v0.4.0 (Prompt 4.1): Echter Katalog für die
            // serverautoritative Fitting-Validierung (gleicher Pfad wie
            // das Startschiff).
            catalog: GameCatalog::load_from_dir(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../assets_data"
            ))
            .expect("assets_data/ muss parsebar sein"),
            // v0.1.5.5 (Prompt 5.6): Lokalisierungstabellen (DE/EN-Basis
            // + Mod-Overlays) für `GET /api/locales/{lang}` — echte
            // Assets, CWD-unabhängig über `CARGO_MANIFEST_DIR`.
            locales: Arc::new(
                ragespace_shared::LocaleCatalog::load_from_dir_with_mods(
                    concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets_data"),
                    concat!(env!("CARGO_MANIFEST_DIR"), "/../../mods"),
                )
                .expect("assets_data/locales muss parsebar sein"),
            ),
            // v0.5.1 (Prompt 5.2): Frische In-Memory-Welt-DB (parallel-
            // test-sicher, keine DB-Dateien im Repo).
            world_store: Arc::new(
                ragespace_server::persistence::Store::open(":memory:")
                    .expect("In-Memory-Welt-DB muss öffnen"),
            ),
            // v0.1.6.0 (Prompt 6.0c.1): Warp-Modus — Bestandsverhalten.
            warp_mode: WarpMode::Instant,
            start_world: StartWorldContent::DefaultField,
        };
        // run() liefert Box<dyn Error> (nicht Send) -> fuer die
        // Thread-Grenze in einen String umwandeln (Test-lokal).
        run(cfg).map_err(|err| err.to_string())
    });

    // 2) Auf die tatsaechlich gebundene Adresse warten (mpsc, max. 5 s).
    let server_addr: SocketAddr = addr_rx
        .recv_timeout(TIMEOUT)
        .expect("Server muss die Bind-Adresse innerhalb von 5 s melden");

    // 3) Zwei Clients verbinden. Der Netcode-Handshake leitet die
    //    Client-ID aus Millisekunden ab (Unsecure) — ein kleiner Schlaf
    //    zwischen den Connects verhindert eine ID-Kollision im selben
    //    Millisekunden-Fenster.
    let mut client_a =
        NetClient::connect(server_addr).expect("Client A muss Socket + Transport erzeugen");
    thread::sleep(Duration::from_millis(5));
    let mut client_b =
        NetClient::connect(server_addr).expect("Client B muss Socket + Transport erzeugen");
    wait_connected(&mut client_a);
    wait_connected(&mut client_b);
    assert_ne!(
        client_a.client_id(),
        client_b.client_id(),
        "Beide Clients muessen unterschiedliche Server-IDs haben"
    );

    // 4) Bestaetigen, dass der Server ueberhaupt Snapshots broadcastet
    //    (30 Hz): erstes Snapshot von Client A abwarten.
    let mut first: Option<ServerMessage> = None;
    let first_start = Instant::now();
    while first.is_none() {
        client_a
            .update(UPDATE_DELTA)
            .expect("Update darf nicht fehlschlagen");
        first = client_a.recv_world_snapshot();
        assert!(
            first_start.elapsed() < TIMEOUT,
            "Server sendete keinen WorldSnapshot innerhalb von {TIMEOUT:?}"
        );
        thread::sleep(UPDATE_DELTA);
    }

    // 5) ~1,5 s Volllast nach -Z (Bug-Richtung) auf Client A; B bleibt
    //    untouched. Zwischenzeitlich Snapshots aus den Queues leeren,
    //    damit am Ende ein frischer Snapshot pruefbar ist.
    let thrust_start = Instant::now();
    while thrust_start.elapsed() < THRUST_DURATION {
        client_a
            .send_flight_input(Vec3::new(0.0, 0.0, -1.0), Vec3::ZERO)
            .expect("FlightInput muss in die Sende-Queue");
        client_a
            .update(UPDATE_DELTA)
            .expect("Update waehrend des Manoevrs darf nicht fehlschlagen");
        client_b
            .update(UPDATE_DELTA)
            .expect("Update waehrend des Manoevrs darf nicht fehlschlagen");
        let _ = client_a.recv_world_snapshot();
        let _ = client_b.recv_world_snapshot();
        thread::sleep(UPDATE_DELTA);
    }

    // 6) Frischen Snapshot von Client A holen und auswerten.
    let mut snapshot: Option<ServerMessage> = None;
    let check_start = Instant::now();
    while snapshot.is_none() {
        client_a
            .update(UPDATE_DELTA)
            .expect("Update darf nicht fehlschlagen");
        snapshot = client_a.recv_world_snapshot();
        assert!(
            check_start.elapsed() < TIMEOUT,
            "Nach dem Manoevr kam kein frischer WorldSnapshot"
        );
        thread::sleep(UPDATE_DELTA);
    }
    let ships = match snapshot {
        // v0.4.1 (Prompt 4.2): Die Payload trägt zusätzlich `asteroids`
        // und `wrecks` — für diesen Test irrelevant (`..`).
        Some(ServerMessage::WorldSnapshot { ships, .. }) => ships,
        other => panic!("Unerwartete Nachricht statt WorldSnapshot: {other:?}"),
    };

    // 7) Assertions: beide Schiffe, deterministisch sortiert, richtige
    //    Vorlage; A geflogen (-Z), B untouched (Nullort).
    assert_eq!(
        ships.len(),
        2,
        "Snapshot muss beide verbundenen Schiffe enthalten"
    );
    let ids: Vec<u64> = ships.iter().map(|ship| ship.entity_id).collect();
    let mut sorted_ids = ids.clone();
    sorted_ids.sort_unstable();
    assert_eq!(
        ids, sorted_ids,
        "Snapshot-Liste muss nach EntityId sortiert sein"
    );
    for ship in &ships {
        assert_eq!(
            ship.ship_template_id, DEFAULT_SHIP_ID,
            "Jedes Schiff muss die Startschiff-Vorlage tragen"
        );
    }
    let ship_a = ships
        .iter()
        .find(|ship| ship.entity_id == client_a.client_id())
        .expect("Client A muss als eigenes Schiff im Snapshot sein");
    let ship_b = ships
        .iter()
        .find(|ship| ship.entity_id == client_b.client_id())
        .expect("Client B muss als eigenes Schiff im Snapshot sein");
    assert!(
        ship_a.position_m_f64[2] < -0.5,
        "A muss nach ~1,5 s Volllast Richtung -Z geflogen sein (position.z = {})",
        ship_a.position_m_f64[2]
    );
    assert_eq!(
        ship_b.position_m_f64, [0.0; 3],
        "B hat keinen Input erhalten und muss im Ruhezustand sein"
    );

    // 8) Broadcast an alle: auch Client B erhaelt World-Snapshots.
    client_b
        .update(UPDATE_DELTA)
        .expect("Update darf nicht fehlschlagen");
    assert!(
        matches!(
            client_b.recv_world_snapshot(),
            Some(ServerMessage::WorldSnapshot { .. })
        ),
        "Auch Client B muss die World-Snapshots empfangen"
    );

    // 9) Sauberer Abbau: Clients trennen, Server-Loop ueber das
    //    Shutdown-Flag beenden und den Thread-Fehlerstatus pruefen.
    client_a.disconnect();
    client_b.disconnect();
    shutdown_flag.store(true, Ordering::Relaxed);
    let server_result = server.join().expect("Server-Thread darf nicht paniken");
    server_result.expect("Server muss nach Shutdown-Signal fehlerfrei enden");
}
