//! Integrationstest (v0.5.1, Prompt 5.2): Welt-Persistenz Ende-zu-Ende.
//!
//! Zwei Flüsse über den echten Server-Stack (`net::run` mit In-Memory-Store):
//!
//! 1. **UDP-Flow:** Client verbindet sich -> der Server legt das Konto an
//!    (`STARTING_CREDITS`); ein gültiges `UpdateFitting` landet als JSON
//!    im geteilten Store (Roundtrip über [`Store::player`]).
//! 2. **Admin-HTTP-Flow:** `GET /api/world/players`, `POST /api/world/orders`
//!    (gültig -> 200, ungültige Seite -> 400), `GET /api/world/orders` und
//!    `POST /api/world/orders/{order_id}/execute` (Gutschrift + Inventar-Abzug
//!    atomar; doppelter Vollzug -> 409) — Roh-TCP/HTTP/1.1 ohne
//!    HTTP-Client-Crate (Muster wie `admin_api.rs`).
//!
//! Hinweis: Die netcode-Client-ID leitet `ragespace_client` aus der aktuellen
//! Zeit ab (ms), ein Reconnect erhält also keine alte ID — die Persistenz
//! wird hier über das geteilte `Arc<Store>` geprüft, das der Test-Thread
//! direkt lesen kann.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;

use ragespace_client::NetClient;
use ragespace_server::net::{run, ServerRunConfig, StartWorldContent};
use ragespace_server::persistence::{SharedStore, Store, STARTING_CREDITS};
use ragespace_server::warp_mode::WarpMode;
use ragespace_shared::{EconomyConfig, GameCatalog, ServerMessage, ShipFitting, ShipTemplate};

/// Maximale Wartezeit auf Adresse/Handshake/Antworten (CI-tolerant).
const TIMEOUT: Duration = Duration::from_secs(5);

/// Delta zwischen den Client-Updates (~100 Hz), s. `ping_pong.rs`.
const UPDATE_DELTA: Duration = Duration::from_millis(10);

/// Sendet eine minimale HTTP/1.1-Anfrage mit `Connection: close` und gibt
/// (Statuscode, Body) zurück; der Server schließt die Verbindung danach
/// (Muster wie `admin_api.rs`).
fn http_request(addr: SocketAddr, request_line: &str, body: &str) -> (u16, String) {
    let mut stream = TcpStream::connect(addr)
        .unwrap_or_else(|err| panic!("Verbindung zu {addr} muss klappen: {err}"));
    stream
        .set_read_timeout(Some(TIMEOUT))
        .expect("Read-Timeout muss setzbar sein");
    let request = format!(
        "{request_line}\r\nHost: {addr}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {len}\r\n\r\n{body}",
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

/// UDP-Flow: Verbindung legt das Konto an; ein gültiges Fitting wird
/// im geteilten Store persistiert (Roundtrip über `Store::player`).
#[test]
fn udp_flow_legt_konto_an_und_persistiert_fitting() {
    // 1) Geteilten In-Memory-Store + Server auf ephemeren Port starten.
    let world_store: SharedStore =
        Arc::new(Store::open(":memory:").expect("In-Memory-Welt-DB muss öffnen"));
    let (addr_tx, addr_rx) = mpsc::channel();
    let shutdown_flag = Arc::new(AtomicBool::new(false));
    let server_shutdown = Arc::clone(&shutdown_flag);
    let store_for_server = Arc::clone(&world_store);

    let server = thread::spawn(move || {
        let cfg = ServerRunConfig {
            bind_addr: "127.0.0.1:0"
                .parse()
                .expect("Test-Bind-Adresse muss gültig sein"),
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
            world_store: store_for_server,
            // v0.1.6.0 (Prompt 6.0c.1): Warp-Modus — Bestandsverhalten.
            warp_mode: WarpMode::Instant,
            start_world: StartWorldContent::DefaultField,
        };
        // run() liefert Box<dyn Error> (nicht Send) -> fuer die Thread-
        // Grenze in einen String umwandeln (Test-lokal, gleiches Muster
        // wie in den anderen Integrationstests).
        run(cfg).map_err(|err| err.to_string())
    });

    let server_addr: SocketAddr = addr_rx
        .recv_timeout(TIMEOUT)
        .expect("Server muss die Bind-Adresse innerhalb von 5 s melden");

    // 2) Verbinden und auf abgeschlossenen Handshake warten (Pacing mit
    //    echtem Schlaf, s. `ping_pong.rs`).
    let mut client =
        NetClient::connect(server_addr).expect("NetClient muss Socket + Transport erzeugen");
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
    let player_id = client.client_id() as i64;
    assert!(
        player_id > 0,
        "Server muss eine gueltige Client-ID uebernehmen"
    );

    // 3) Konto muss im Store auftauchen (das ClientConnected-Event wird
    //    erst im naechsten Tick verarbeitet -> polling).
    let account_start = Instant::now();
    let record = loop {
        if let Ok(record) = world_store.player(player_id) {
            break record;
        }
        assert!(
            account_start.elapsed() < TIMEOUT,
            "Konto fuer Client {player_id} muss im Store auftauchen"
        );
        thread::sleep(UPDATE_DELTA);
    };
    assert_eq!(record.player_id, player_id);
    assert_eq!(record.credits, STARTING_CREDITS);
    assert!(record.fitting.is_none(), "Frisches Konto hat kein Fitting");
    assert!(
        record.inventory.is_empty(),
        "Frisches Konto hat kein Inventar"
    );

    // 4) Gültiges Fitting senden (3 × laser_01, s. `fitting_authority.rs`)
    //    und die Annahme abwarten.
    let fitting = ShipFitting {
        high: vec![
            Some("laser_01".to_string()),
            Some("laser_01".to_string()),
            Some("laser_01".to_string()),
        ],
        mid: Vec::new(),
        low: Vec::new(),
    };
    client
        .send_update_fitting(&fitting)
        .expect("UpdateFitting muss in die Sende-Queue");
    let result_start = Instant::now();
    let result = loop {
        client
            .update(UPDATE_DELTA)
            .expect("Update waehrend des Wartens auf FittingResult darf nicht fehlschlagen");
        // Snapshots drainieren, damit die Queue nicht waechst.
        while client.recv_world_snapshot().is_some() {}
        if let Some(message) = client.recv_fitting_result() {
            break message;
        }
        assert!(
            result_start.elapsed() < TIMEOUT,
            "Server antwortete nicht mit FittingResult innerhalb von {TIMEOUT:?}"
        );
        thread::sleep(UPDATE_DELTA);
    };
    match result {
        ServerMessage::FittingResult { ok: true, .. } => {}
        other => panic!("Gültiges Fitting muss angenommen werden, bekommen: {other:?}"),
    }

    // 5) Fitting muss im Store liegen (JSON-Roundtrip).
    let fitting_start = Instant::now();
    let stored = loop {
        if let Ok(record) = world_store.player(player_id) {
            if let Some(stored) = record.fitting {
                break stored;
            }
        }
        assert!(
            fitting_start.elapsed() < TIMEOUT,
            "Fitting muss im Store persistiert werden"
        );
        thread::sleep(UPDATE_DELTA);
    };
    assert_eq!(stored, fitting);

    // 6) Sauber herunterfahren.
    shutdown_flag.store(true, Ordering::SeqCst);
    server
        .join()
        .expect("Server-Thread darf nicht paniken")
        .expect("Server muss sauber beendet werden");
}

/// Admin-HTTP-Flow: Spielerliste, Order anlegen (200/400), Orders listen,
/// sell-Order ausführen (atomare Buchung; doppelter Vollzug -> 409).
#[test]
fn admin_welt_endpunkte_verwalten_konten_und_markt_orders() {
    // 1) Store mit einem Konto (42) + Inventar (100 Erze) vorbereiten.
    // v0.5.2 (Prompt 5.3): explizite Ökonomie-Konfiguration (Spiegel von
    // assets_data/economy.ron) — Startguthaben und Markt-Netto-Buchung
    // müssen die Konfiguration widerspiegeln, nicht die neutralen Defaults.
    let economy = EconomyConfig {
        broker_fee_percent: 1.5,
        sales_tax_percent: 2.0,
        starting_credits: 10_000,
    };
    let world_store: SharedStore = Arc::new(
        Store::open_with_economy(":memory:", economy).expect("In-Memory-Welt-DB muss öffnen"),
    );
    world_store
        .ensure_player(42)
        .expect("Konto 42 muss angelegt werden");
    assert_eq!(
        world_store
            .adjust_inventory(42, "ore", 100)
            .expect("Inventar-Buchung muss klappen"),
        100
    );

    // 2) Server mit UDP + Admin auf ephemeren Ports starten.
    let (addr_tx, addr_rx) = mpsc::channel();
    let (admin_tx, admin_rx) = mpsc::channel();
    let shutdown_flag = Arc::new(AtomicBool::new(false));
    let server_shutdown = Arc::clone(&shutdown_flag);
    let store_for_server = Arc::clone(&world_store);

    let server = thread::spawn(move || {
        let cfg = ServerRunConfig {
            bind_addr: "127.0.0.1:0"
                .parse()
                .expect("Test-Bind-Adresse muss gültig sein"),
            max_clients: 4,
            max_ticks: None,
            shutdown_flag: Some(server_shutdown),
            bound_addr_tx: Some(addr_tx),
            admin_bind_addr: Some(
                "127.0.0.1:0"
                    .parse()
                    .expect("Admin-Bind-Adresse muss gültig sein"),
            ),
            bound_admin_addr_tx: Some(admin_tx),
            initial_ship: ShipTemplate::load_from_file(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../assets_data/ships/frigate_01.ron"
            ))
            .expect("assets_data/ships/frigate_01.ron muss parsebar sein"),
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
            world_store: store_for_server,
            // v0.1.6.0 (Prompt 6.0c.1): Warp-Modus — Bestandsverhalten.
            warp_mode: WarpMode::Instant,
            start_world: StartWorldContent::DefaultField,
        };
        run(cfg).map_err(|err| err.to_string())
    });

    // UDP- und Admin-Bind-Adresse abwarten.
    addr_rx
        .recv_timeout(TIMEOUT)
        .expect("UDP-Bind-Adresse muss gemeldet werden");
    let admin_addr = admin_rx
        .recv_timeout(TIMEOUT)
        .expect("Admin-Bind-Adresse muss gemeldet werden");

    // 3) GET /api/world/players — Konto 42 mit Startguthaben + Erzen.
    let (status, body) = http_request(admin_addr, "GET /api/world/players HTTP/1.1", "");
    assert_eq!(status, 200, "players-Liste muss 200 liefern: {body}");
    let players: Value = serde_json::from_str(&body).expect("players-JSON");
    assert_eq!(players.as_array().map(Vec::len), Some(1));
    assert_eq!(players[0]["player_id"], 42);
    // v0.5.2 (Prompt 5.3): Startguthaben = economy.starting_credits.
    assert_eq!(players[0]["credits"], economy.starting_credits);
    assert_eq!(players[0]["inventory"][0]["item_id"], "ore");
    assert_eq!(players[0]["inventory"][0]["quantity"], 100);

    // 4) POST /api/world/orders — gültige sell-Order (10 Erze à 10 CR).
    let create_body = r#"{"side":"sell","owner_id":42,"item_id":"ore","system_id":"sol","price_per_unit":10,"quantity":10}"#;
    let (status, body) = http_request(admin_addr, "POST /api/world/orders HTTP/1.1", create_body);
    assert_eq!(status, 200, "Order-Anlage muss 200 liefern: {body}");
    let order: Value = serde_json::from_str(&body).expect("order-JSON");
    let order_id = order["order_id"]
        .as_i64()
        .expect("order_id muss eine Zahl sein");
    assert_eq!(order["side"], "sell");
    assert_eq!(order["owner_id"], 42);
    assert_eq!(order["item_id"], "ore");

    // 4b) Ungültige Seite -> 400 (StoreError::InvalidOrder).
    let invalid_body = r#"{"side":"gift","owner_id":42,"item_id":"ore","system_id":"sol","price_per_unit":10,"quantity":10}"#;
    let (status, body) = http_request(admin_addr, "POST /api/world/orders HTTP/1.1", invalid_body);
    assert_eq!(status, 400, "Ungültige Seite muss 400 liefern: {body}");

    // 5) GET /api/world/orders — genau eine offene Order.
    let (status, body) = http_request(admin_addr, "GET /api/world/orders HTTP/1.1", "");
    assert_eq!(status, 200, "orders-Liste muss 200 liefern: {body}");
    let orders: Value = serde_json::from_str(&body).expect("orders-JSON");
    assert_eq!(orders.as_array().map(Vec::len), Some(1));
    assert_eq!(orders[0]["order_id"], order_id);

    // 6) Execute als Eigentümer (42): 10 Erze à 10 CR = 100 brutto; bei
    //    1,5 % Broker-Gebühr und 2,0 % Umsatzsteuer (v0.5.2, Prompt 5.3):
    //    Gebühr round(1,5) = 2, Steuer round(1,96) = 2 → 96 CR netto.
    let execute_body = r#"{"player_id":42}"#;
    let (status, body) = http_request(
        admin_addr,
        &format!("POST /api/world/orders/{order_id}/execute HTTP/1.1"),
        execute_body,
    );
    assert_eq!(status, 200, "Execute muss 200 liefern: {body}");
    let execution: Value = serde_json::from_str(&body).expect("execution-JSON");
    assert_eq!(execution["price_per_unit"], 10);
    assert_eq!(execution["gross"], 100);
    assert_eq!(execution["broker_fee"], 2);
    assert_eq!(execution["sales_tax"], 2);
    assert_eq!(execution["credits"], 96);
    assert_eq!(execution["new_balance"], economy.starting_credits + 96);

    // 6b) Erneuter Vollzug -> 409 (die Order ist gelöscht).
    let (status, body) = http_request(
        admin_addr,
        &format!("POST /api/world/orders/{order_id}/execute HTTP/1.1"),
        execute_body,
    );
    assert_eq!(status, 409, "Doppelter Vollzug muss 409 liefern: {body}");

    // 7) Konto steht korrekt im Store; die Order-Liste ist wieder leer.
    let record = world_store.player(42).expect("Konto 42 muss lesbar sein");
    assert_eq!(record.credits, economy.starting_credits + 96);
    assert_eq!(record.inventory.len(), 1);
    assert_eq!(record.inventory[0].item_id, "ore");
    assert_eq!(record.inventory[0].quantity, 90);
    let (status, body) = http_request(admin_addr, "GET /api/world/orders HTTP/1.1", "");
    assert_eq!(status, 200, "orders-Liste muss 200 liefern: {body}");
    let orders: Value = serde_json::from_str(&body).expect("orders-JSON");
    assert_eq!(orders.as_array().map(Vec::len), Some(0));

    // 8) Sauber herunterfahren.
    shutdown_flag.store(true, Ordering::SeqCst);
    server
        .join()
        .expect("Server-Thread darf nicht paniken")
        .expect("Server muss sauber beendet werden");
}
