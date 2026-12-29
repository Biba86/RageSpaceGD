//! Integrationstest (Schritt 1.3, v0.1.2): echtes UDP-Handshake + Ping/Pong.
//!
//! Startet den Server-Loop (aus dem Lib-Target) in einem Hintergrund-Thread
//! auf einem ephemeren Port (`127.0.0.1:0`, echte Adresse kommt ueber den
//! `bound_addr_tx`-Kanal zurueck), verbindet einen [`NetClient`], wartet auf
//! den Netcode-Handshake, sendet `ClientMessage::Ping` und prueft, dass der
//! Server `ServerMessage::Pong` mit identischem Zeitstempel innerhalb von 3 s
//! beantwortet. Die gemessene Round-Trip-Zeit (RTT) wird ausgegeben.
//!
//! Aufruf: `cargo test -p ragespace_server --test ping_pong -- --nocapture`

use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use ragespace_client::NetClient;
use ragespace_server::net::{run, ServerRunConfig, StartWorldContent};
use ragespace_server::warp_mode::WarpMode;
use ragespace_shared::{GameCatalog, ShipTemplate};

/// Maximale Wartezeit fuer Bind-Adresse, Handshake und Pong. Der
/// Netcode-Handshake braucht mehrere Roundtrips; der Server tickt mit 30 Hz
/// (~33 ms pro Tick) — 3 s sind deutlich ueberdimensioniert, aber
/// fehlertolerant gegen langsame CI-Maschinen.
const TIMEOUT: Duration = Duration::from_secs(3);

/// Delta zwischen den Client-Updates (~100 Hz): genug Takt fuer
/// Handshake/Keepalive, geringe CPU-Last.
const UPDATE_DELTA: Duration = Duration::from_millis(10);

#[test]
fn udp_handshake_ping_pong_mit_rtt() {
    // 1) Server in einem Hintergrund-Thread starten (Port 0 -> vom OS vergebener Port,
    //    parallell-test-safe; keine feste 5000er-Kollision).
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
            // v0.2.1: Echtes Startschiff (CWD-unabhängig über
            // CARGO_MANIFEST_DIR).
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
        // run() liefert Box<dyn Error> (nicht Send) -> fuer die Thread-
        // Grenze in einen String umwandeln (Test-lokal, Server-API bleibt).
        run(cfg).map_err(|err| err.to_string())
    });

    // 2) Auf die tatsaechlich gebundene Adresse warten (mpsc, max. 3 s).
    let server_addr: SocketAddr = addr_rx
        .recv_timeout(TIMEOUT)
        .expect("Server muss die Bind-Adresse innerhalb von 3 s melden");

    // 3) Client verbinden und auf abgeschlossenen Handshake warten.
    let mut client =
        NetClient::connect(server_addr).expect("NetClient muss Socket + Transport erzeugen");
    let connect_start = Instant::now();
    while !client.is_connected() {
        client
            .update(UPDATE_DELTA)
            .expect("Update waehrend des Handshakes darf nicht fehlschlagen");
        assert!(
            connect_start.elapsed() < TIMEOUT,
            "Handshake dauerte laenger als {TIMEOUT:?}"
        );
        // Pacing: renet/Netcode zaehlen die uebergebenen deltas in ihre
        // interne Uhr hoch. Ohne echten Schlaf hier liefe interne Zeit
        // schneller als reale — der Server (echter 30-Hz-Tick) haette keine
        // Chance zu antworten und der client-interne Timeout zoundete.
        thread::sleep(UPDATE_DELTA);
    }
    assert!(
        client.client_id() > 0,
        "Server muss eine gueltige Client-ID uebernehmen"
    );

    // 4) Ping senden (Zeitstempel = ms seit UNIX-Epoche) und auf Pong warten.
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("Systemzeit muss nach der UNIX-Epoche liegen")
        .as_millis() as u64;
    client
        .send_ping(timestamp)
        .expect("Ping muss in die Sende-Queue");

    let rtt_start = Instant::now();
    let mut pong_timestamp: Option<u64> = None;
    while pong_timestamp.is_none() {
        client
            .update(UPDATE_DELTA)
            .expect("Update waehrend des Wartens auf Pong darf nicht fehlschlagen");
        pong_timestamp = client.recv_pong();
        assert!(
            rtt_start.elapsed() < TIMEOUT,
            "Server antwortete nicht mit Pong innerhalb von {TIMEOUT:?}"
        );
        thread::sleep(UPDATE_DELTA);
    }
    let rtt = rtt_start.elapsed();

    // 5) Auswertung: identischer Zeitstempel + RTT-Ausgabe.
    assert_eq!(
        pong_timestamp,
        Some(timestamp),
        "Pong muss den Ping-Zeitstempel unveraendert zurueckgeben"
    );
    println!(
        "Ping-Pong OK: RTT {:.3} ms (renet-interne Schaetzung: {:.3} ms, Server {server_addr})",
        rtt.as_secs_f64() * 1000.0,
        client.rtt() * 1000.0
    );

    // 6) Sauberer Abbau: Client trennen, Server-Loop ueber das Shutdown-Flag
    //    beenden und den Thread-Fehlerstatus pruefen.
    client.disconnect();
    shutdown_flag.store(true, Ordering::Relaxed);
    let server_result = server.join().expect("Server-Thread darf nicht paniken");
    server_result.expect("Server muss nach Shutdown-Signal fehlerfrei enden");
}
