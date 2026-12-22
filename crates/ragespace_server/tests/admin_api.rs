//! Integrationstest (v0.1.4): Admin-Web-Backend (axum) Ende-zu-Ende.
//!
//! Startet den Server-Loop mit UDP- **und** Admin-Bind-Adresse auf ephemeren
//! Ports (`127.0.0.1:0`), fragt `GET /api/health` und `GET /api/stats` per
//! Roh-TCP/HTTP/1.1 ab (bewusst ohne HTTP-Client-Crate) und fährt den Server
//! anschließend über `POST /api/control/shutdown` sauber herunter.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;

use ragespace_server::admin::SERVER_VERSION;
use ragespace_server::net::{run, ServerRunConfig};
use ragespace_shared::{GameCatalog, ShipTemplate};

/// Maximale Wartezeit auf Adresse/Antworten (CI-tolerant).
const TIMEOUT: Duration = Duration::from_secs(5);

/// Sendet eine minimale HTTP/1.1-Anfrage mit `Connection: close` und gibt
/// (Statuscode, Body) zurück; der Server schließt die Verbindung danach.
fn http_request(addr: SocketAddr, request_line: &str, body: &str) -> (u16, String) {
    let mut stream = TcpStream::connect(addr)
        .unwrap_or_else(|err| panic!("Verbindung zu {addr} muss klappen: {err}"));
    stream
        .set_read_timeout(Some(TIMEOUT))
        .expect("Read-Timeout muss setzbar sein");
    let request = format!(
        "{request_line}\r\nHost: {addr}\r\nConnection: close\r\nContent-Length: {len}\r\n\r\n{body}",
        len = body.len(),
    );
    stream
        .write_all(request.as_bytes())
        .expect("Anfrage muss schreibbar sein");
    stream.flush().expect("Flush muss klappen");
    let mut response = Vec::new();
    stream
        .read_to_end(&mut response)
        .expect("Antwort muss lesbar sein");
    let text = String::from_utf8_lossy(&response).into_owned();
    let (head, body) = text
        .split_once("\r\n\r\n")
        .unwrap_or_else(|| panic!("Ungültige HTTP-Antwort: {text}"));
    let status = head
        .split_once(' ')
        .and_then(|(_, rest)| rest.split_whitespace().next())
        .and_then(|code| code.parse().ok())
        .unwrap_or_else(|| panic!("Statuscode fehlt in: {head}"));
    (status, body.to_string())
}

#[test]
fn admin_api_health_stats_und_shutdown() {
    // 1) Server-Loop mit UDP + Admin-HTTP auf ephemeren Ports starten.
    let (udp_tx, udp_rx) = mpsc::channel();
    let (admin_tx, admin_rx) = mpsc::channel();
    let shutdown_flag = Arc::new(AtomicBool::new(false));
    let server_shutdown = Arc::clone(&shutdown_flag);

    let server = thread::spawn(move || {
        let cfg = ServerRunConfig {
            bind_addr: "127.0.0.1:0".parse().expect("Test-Bind-Adresse muss gültig sein"),
            max_clients: 4,
            max_ticks: None,
            shutdown_flag: Some(server_shutdown),
            bound_addr_tx: Some(udp_tx),
            admin_bind_addr: Some(
                "127.0.0.1:0".parse().expect("Admin-Bind-Adresse muss gültig sein"),
            ),
            bound_admin_addr_tx: Some(admin_tx),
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
            // v0.5.1 (Prompt 5.2): Frische In-Memory-Welt-DB (parallel-
            // test-sicher, keine DB-Dateien im Repo).
            world_store: Arc::new(
                ragespace_server::persistence::Store::open(":memory:")
                    .expect("In-Memory-Welt-DB muss öffnen"),
            ),
        };
        run(cfg).map_err(|err| err.to_string())
    });

    // UDP-Bind-Adresse abwarten (bestätigt nur, dass `run` anlief).
    udp_rx
        .recv_timeout(TIMEOUT)
        .expect("UDP-Bind-Adresse muss gemeldet werden");
    let admin_addr = admin_rx
        .recv_timeout(TIMEOUT)
        .expect("Admin-Server muss seine Adresse innerhalb von 5 s melden");

    // 2) GET /api/health — 200, status/version/uptime prüfen.
    let (status, body) = http_request(admin_addr, "GET /api/health HTTP/1.1", "");
    assert_eq!(status, 200, "GET /api/health muss 200 liefern, Body: {body}");
    let health: Value = serde_json::from_str(&body).expect("Health-Antwort muss JSON sein");
    assert_eq!(health["status"], "ok");
    assert_eq!(SERVER_VERSION, "v0.1.4", "SERVER_VERSION-Konstante stimmt nicht");
    assert_eq!(health["version"], SERVER_VERSION);
    let uptime_secs = health["uptime_secs"]
        .as_f64()
        .expect("uptime_secs muss numerisch sein");
    assert!(uptime_secs >= 0.0, "Uptime darf nicht negativ sein");

    // 3) GET /api/stats — bis total_ticks > 0 und Ist-Rate gemessen ist
    //    pollen (30-Hz-Loop; erster EMA-Messpunkt entsteht mit Tick 2).
    let stats_deadline = Instant::now() + TIMEOUT;
    let stats = loop {
        let (status, body) = http_request(admin_addr, "GET /api/stats HTTP/1.1", "");
        assert_eq!(status, 200, "GET /api/stats muss 200 liefern, Body: {body}");
        let value: Value = serde_json::from_str(&body).expect("Stats-Antwort muss JSON sein");
        let ticks = value["total_ticks"].as_u64().unwrap_or(0);
        let actual_hz = value["actual_tick_hz"].as_f64().unwrap_or(0.0);
        if ticks > 0 && actual_hz > 0.0 {
            break value;
        }
        assert!(
            Instant::now() < stats_deadline,
            "total_ticks/actual_tick_hz blieben 0"
        );
        thread::sleep(Duration::from_millis(25));
    };
    assert!(stats["total_ticks"].as_u64().unwrap_or(0) > 0);
    assert_eq!(stats["tick_hz"], 30);
    assert!(stats["actual_tick_hz"].as_f64().unwrap_or(0.0) > 0.0);
    assert_eq!(stats["connected_clients"], 0);

    // 4) POST /api/control/shutdown — 200 + {"status":"shutting_down"}.
    let (status, body) = http_request(admin_addr, "POST /api/control/shutdown HTTP/1.1", "");
    assert_eq!(status, 200, "Shutdown-POST muss 200 liefern, Body: {body}");
    let value: Value = serde_json::from_str(&body).expect("Shutdown-Antwort muss JSON sein");
    assert_eq!(value["status"], "shutting_down");

    // 5) Flag muss gesetzt sein; Server-Thread muss sauber enden.
    assert!(
        shutdown_flag.load(Ordering::Relaxed),
        "Shutdown-Flag muss durch den POST gesetzt sein"
    );
    let server_result = server.join().expect("Server-Thread darf nicht paniken");
    server_result.expect("Server muss nach Shutdown-Signal fehlerfrei enden");
}