//! Integrationstest (v0.1.4): Admin-Web-Backend (axum) Ende-zu-Ende.
//!
//! Startet den Server-Loop mit UDP- **und** Admin-Bind-Adresse auf ephemeren
//! Ports (`127.0.0.1:0`), fragt `GET /api/health` und `GET /api/stats` per
//! Roh-TCP/HTTP/1.1 ab (bewusst ohne HTTP-Client-Crate) und fährt den Server
//! anschließend über `POST /api/control/shutdown` sauber herunter.
//! v0.5.3 (Prompt 5.4): Der Test-Katalog wird mit
//! `load_from_dir_with_mods` geladen — `GET /api/mods` muss das
//! Beispiel-Mod aus `mods/example_mod/` des Repos liefern.
//! v0.1.5.5 (Prompt 5.6): `GET /api/locales/{lang}` wird geprüft —
//! DE/EN-Tabelle mit Mod-Overlay-Key, unbekannte Sprache -> 404.
//! v0.1.6.2 (Prompt 6.1a.1): `GET /api/space` wird geprüft — alle
//! 21 Katalog-SpaceObjects (18 Sol Alpha + 3 Tau Ceti), sortiert nach
//! (system_id, id).

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;

use ragespace_server::admin::SERVER_VERSION;
use ragespace_server::net::{run, ServerRunConfig, StartWorldContent};
use ragespace_server::persistence::STARTING_CREDITS;
use ragespace_server::warp_mode::WarpMode;
use ragespace_shared::{GameCatalog, ShipTemplate};

/// Maximale Wartezeit auf Adresse/Antworten (CI-tolerant).
const TIMEOUT: Duration = Duration::from_secs(5);

/// Sendet eine minimale HTTP/1.1-Anfrage mit `Connection: close` und gibt
/// (Statuscode, Body) zurück; der Server schließt die Verbindung danach.
/// v0.5.2: immer auch `Content-Type: application/json` — für GET/POST ohne
/// Body irrelevant, aber von den `Json`-Extraktoren (z. B.
/// `PUT /api/world/economy`, `POST /api/broadcast`) Pflicht.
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

#[test]
fn admin_api_health_stats_und_shutdown() {
    // 1) Server-Loop mit UDP + Admin-HTTP auf ephemeren Ports starten.
    let (udp_tx, udp_rx) = mpsc::channel();
    let (admin_tx, admin_rx) = mpsc::channel();
    let shutdown_flag = Arc::new(AtomicBool::new(false));
    let server_shutdown = Arc::clone(&shutdown_flag);

    let server = thread::spawn(move || {
        let cfg = ServerRunConfig {
            bind_addr: "127.0.0.1:0"
                .parse()
                .expect("Test-Bind-Adresse muss gültig sein"),
            max_clients: 4,
            max_ticks: None,
            shutdown_flag: Some(server_shutdown),
            bound_addr_tx: Some(udp_tx),
            admin_bind_addr: Some(
                "127.0.0.1:0"
                    .parse()
                    .expect("Admin-Bind-Adresse muss gültig sein"),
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
            // v0.5.3 (Prompt 5.4): Zusätzliches Mod-Overlay aus mods/ —
            // damit GET /api/mods den Beispiel-Mod des Repos liefert.
            catalog: GameCatalog::load_from_dir_with_mods(
                concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets_data"),
                concat!(env!("CARGO_MANIFEST_DIR"), "/../../mods"),
            )
            .expect("assets_data/ + mods/ muss parsebar sein"),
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
    assert_eq!(
        status, 200,
        "GET /api/health muss 200 liefern, Body: {body}"
    );
    let health: Value = serde_json::from_str(&body).expect("Health-Antwort muss JSON sein");
    assert_eq!(health["status"], "ok");
    assert_eq!(
        SERVER_VERSION, "v0.1.5.5",
        "SERVER_VERSION-Konstante stimmt nicht"
    );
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

    // 3b) v0.5.2 (Prompt 5.3): Live-Verwaltungs-Endpunkte. Bewusst ohne
    //     verbundenen UDP-Client (der Handshake-/Broadcast-Empfangs-Flow
    //     deckt world_persistence.rs ab) — geprüft wird hier die HTTP-Form.

    // GET /api/players — Live-Spielerliste (niemand verbunden).
    let (status, body) = http_request(admin_addr, "GET /api/players HTTP/1.1", "");
    assert_eq!(
        status, 200,
        "GET /api/players muss 200 liefern, Body: {body}"
    );
    let live: Value = serde_json::from_str(&body).expect("Spieler-Antwort muss JSON sein");
    assert_eq!(live["connected_clients"], 0);
    assert_eq!(live["clients"].as_array().map(Vec::len), Some(0));

    // GET /api/sectors — Katalog-Übersicht: sol_alpha mit Asteroidengürtel
    // UND Raumstation (v0.5.2-Hangar-Zone) + ein Sprungtor nach tau_ceti.
    let (status, body) = http_request(admin_addr, "GET /api/sectors HTTP/1.1", "");
    assert_eq!(
        status, 200,
        "GET /api/sectors muss 200 liefern, Body: {body}"
    );
    let sectors: Value = serde_json::from_str(&body).expect("Sektor-Antwort muss JSON sein");
    let sol = sectors
        .as_array()
        .expect("Sektoren müssen eine Liste sein")
        .iter()
        .find(|row| row["system_id"] == "sol_alpha")
        .cloned()
        .expect("sol_alpha muss im Katalog stehen");
    let zones = sol["zones"].as_array().expect("sol_alpha braucht Zonen");
    assert_eq!(zones.len(), 2, "sol_alpha hat genau Belt + Station");
    assert!(
        zones
            .iter()
            .any(|zone| zone["zone_id"] == "sol_alpha_belt" && zone["kind"] == "asteroid_belt"),
        "Asteroidengürtel fehlt: {zones:?}"
    );
    assert!(
        zones
            .iter()
            .any(|zone| zone["zone_id"] == "sol_alpha_station" && zone["kind"] == "station"),
        "Raumstation fehlt: {zones:?}"
    );
    let gates = sol["stargates"]
        .as_array()
        .expect("sol_alpha braucht Stargates");
    assert_eq!(gates.len(), 1);
    assert_eq!(gates[0]["gate_id"], "sol_alpha_gate_tau_ceti");

    // GET /api/mods — Mod-Manifeste (v0.5.3, Prompt 5.4): der
    // Beispiel-Mod des Repos muss beim Start geladen und registriert
    // sein (mods/example_mod/mod.ron).
    let (status, body) = http_request(admin_addr, "GET /api/mods HTTP/1.1", "");
    assert_eq!(status, 200, "GET /api/mods muss 200 liefern, Body: {body}");
    let mods: Value = serde_json::from_str(&body).expect("Mods-Antwort muss JSON sein");
    let example = mods
        .as_array()
        .expect("Mods müssen eine Liste sein")
        .iter()
        .find(|m| m["id"] == "example_mod")
        .cloned()
        .expect("example_mod muss in /api/mods stehen (mods/example_mod/mod.ron)");
    assert_eq!(example["name"], "Beispiel-Mod");
    assert_eq!(example["version"], "0.1.0");
    assert_eq!(example["enabled"], true);
    assert_eq!(example["load_order"], 10);

    // GET /api/locales/{lang} — Lokalisierungstabellen (v0.1.5.5,
    // Prompt 5.6): DE- und EN-Tabelle enthalten die Basis-Keys UND den
    // Mod-Overlay-Key aus mods/example_mod/locales/ (beide Sprachen).
    for lang in ["de", "en"] {
        let (status, body) =
            http_request(admin_addr, &format!("GET /api/locales/{lang} HTTP/1.1"), "");
        assert_eq!(
            status, 200,
            "GET /api/locales/{lang} muss 200 liefern, Body: {body}"
        );
        let table: Value = serde_json::from_str(&body).expect("Locale-Antwort muss JSON sein");
        assert!(
            table["hud.title"].as_str().is_some(),
            "{lang}: hud.title fehlt in der Tabelle"
        );
        assert!(
            table["admin.th.kick"].as_str().is_some(),
            "{lang}: admin.th.kick fehlt in der Tabelle"
        );
        assert!(
            table["example_mod.greeting"].as_str().is_some(),
            "{lang}: Mod-Overlay-Key example_mod.greeting fehlt (Overlay greift nicht)"
        );
    }

    // GET /api/locales/{lang} — unbekannte Sprache: 404 + Fehler-JSON.
    let (status, body) = http_request(admin_addr, "GET /api/locales/fr HTTP/1.1", "");
    assert_eq!(
        status, 404,
        "Unbekannte Sprache muss 404 liefern, Body: {body}"
    );
    let value: Value = serde_json::from_str(&body).expect("Fehler-Antwort muss JSON sein");
    assert!(
        value["error"].as_str().is_some(),
        "404-Antwort braucht ein 'error'-Feld: {body}"
    );

    // POST /api/players/{client_id}/kick — unbekannte ID: das Kommando
    // wird eingereiht; der Tick-Loop trennt ins Leere (renet 2.0:
    // "does nothing if the client does not exist") — kein Fehler.
    let (status, body) = http_request(admin_addr, "POST /api/players/999/kick HTTP/1.1", "");
    assert_eq!(status, 200, "Kick-POST muss 200 liefern, Body: {body}");
    let value: Value = serde_json::from_str(&body).expect("Kick-Antwort muss JSON sein");
    assert_eq!(value["status"], "kick_queued");

    // POST /api/broadcast — Text wird in den Kommandokanal eingereiht
    // (kein Client verbunden; der Tick-Loop verteilt an alle).
    let broadcast_body = r#"{"message":"Wartung in 5 Minuten"}"#;
    let (status, body) = http_request(admin_addr, "POST /api/broadcast HTTP/1.1", broadcast_body);
    assert_eq!(status, 200, "Broadcast-POST muss 200 liefern, Body: {body}");
    let value: Value = serde_json::from_str(&body).expect("Broadcast-Antwort muss JSON sein");
    assert_eq!(value["status"], "broadcast_queued");

    // GET /api/world/economy — neutrale Default-Ökonomie des Test-Stores.
    let (status, body) = http_request(admin_addr, "GET /api/world/economy HTTP/1.1", "");
    assert_eq!(
        status, 200,
        "GET /api/world/economy muss 200 liefern, Body: {body}"
    );
    let economy: Value = serde_json::from_str(&body).expect("Ökonomie-Antwort muss JSON sein");
    assert_eq!(economy["broker_fee_percent"].as_f64(), Some(0.0));
    assert_eq!(economy["sales_tax_percent"].as_f64(), Some(0.0));
    assert_eq!(economy["starting_credits"].as_i64(), Some(STARTING_CREDITS));

    // PUT /api/world/economy — gültiger Wechsel: 200 + Echo, und der neue
    // Wert sitzt danach im Store (Laufzeit-Änderung, nicht persistent —
    // Quelle der Wahrheit bleibt assets_data/economy.ron).
    let put_body = r#"{"broker_fee_percent":3.5,"sales_tax_percent":1.0,"starting_credits":5000}"#;
    let (status, body) = http_request(admin_addr, "PUT /api/world/economy HTTP/1.1", put_body);
    assert_eq!(
        status, 200,
        "PUT /api/world/economy muss 200 liefern, Body: {body}"
    );
    let updated: Value = serde_json::from_str(&body).expect("Ökonomie-Echo muss JSON sein");
    assert_eq!(updated["broker_fee_percent"].as_f64(), Some(3.5));
    assert_eq!(updated["sales_tax_percent"].as_f64(), Some(1.0));
    assert_eq!(updated["starting_credits"].as_i64(), Some(5000));
    let (status, body) = http_request(admin_addr, "GET /api/world/economy HTTP/1.1", "");
    assert_eq!(status, 200);
    let economy: Value = serde_json::from_str(&body).expect("Ökonomie-Antwort muss JSON sein");
    assert_eq!(
        economy["broker_fee_percent"].as_f64(),
        Some(3.5),
        "Wechsel muss im Store sitzen"
    );

    // PUT mit ungültiger Gebühr (> 100): 400 + Fehler-JSON, der Store
    // bleibt unverändert.
    let invalid_body =
        r#"{"broker_fee_percent":101.0,"sales_tax_percent":1.0,"starting_credits":5000}"#;
    let (status, body) = http_request(admin_addr, "PUT /api/world/economy HTTP/1.1", invalid_body);
    assert_eq!(
        status, 400,
        "ungültige Ökonomie muss 400 liefern, Body: {body}"
    );
    let value: Value = serde_json::from_str(&body).expect("Fehler-Antwort muss JSON sein");
    assert!(
        value["error"].as_str().is_some(),
        "400-Antwort braucht ein 'error'-Feld: {body}"
    );
    let (status, body) = http_request(admin_addr, "GET /api/world/economy HTTP/1.1", "");
    assert_eq!(status, 200);
    let economy: Value = serde_json::from_str(&body).expect("Ökonomie-Antwort muss JSON sein");
    assert_eq!(
        economy["broker_fee_percent"].as_f64(),
        Some(3.5),
        "400 darf die Konfiguration nicht ändern"
    );

    // GET /api/world/hangar — leerer Hangar (keine Buchungen, keine Zeilen).
    let (status, body) = http_request(admin_addr, "GET /api/world/hangar HTTP/1.1", "");
    assert_eq!(
        status, 200,
        "GET /api/world/hangar muss 200 liefern, Body: {body}"
    );
    let hangar: Value = serde_json::from_str(&body).expect("Hangar-Antwort muss JSON sein");
    assert_eq!(hangar.as_array().map(Vec::len), Some(0));

    // GET / — eingebettetes HTML-Dashboard.
    let (status, body) = http_request(admin_addr, "GET / HTTP/1.1", "");
    assert_eq!(status, 200, "GET / muss 200 liefern");
    assert!(
        body.contains("<title>RageSpace Admin</title>"),
        "Dashboard-HTML fehlt im Body von GET /"
    );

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

#[test]
fn admin_api_space_liefert_katalog_space_objekte() {
    // v0.1.6.1 (Prompt 6.0c.2): GET /api/space liefert die
    // SpaceObjects des Katalogs als JSON-Array — deterministisch
    // sortiert nach (system_id, id), direkte Serialisierung wie
    // GET /api/mods (statischer Endpunkt).
    let (udp_tx, udp_rx) = mpsc::channel();
    let (admin_tx, admin_rx) = mpsc::channel();
    let shutdown_flag = Arc::new(AtomicBool::new(false));
    let server_shutdown = Arc::clone(&shutdown_flag);

    let server = thread::spawn(move || {
        let cfg = ServerRunConfig {
            bind_addr: "127.0.0.1:0"
                .parse()
                .expect("Test-Bind-Adresse muss gültig sein"),
            max_clients: 4,
            max_ticks: None,
            shutdown_flag: Some(server_shutdown),
            bound_addr_tx: Some(udp_tx),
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
            // v0.1.6.1: Basiskatalog ohne Mods — die SpaceObjects kommen
            // aus assets_data/systems/*.ron.
            catalog: GameCatalog::load_from_dir(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../assets_data"
            ))
            .expect("assets_data/ muss parsebar sein"),
            locales: Arc::new(
                ragespace_shared::LocaleCatalog::load_from_dir_with_mods(
                    concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets_data"),
                    concat!(env!("CARGO_MANIFEST_DIR"), "/../../mods"),
                )
                .expect("assets_data/locales muss parsebar sein"),
            ),
            world_store: Arc::new(
                ragespace_server::persistence::Store::open(":memory:")
                    .expect("In-Memory-Welt-DB muss öffnen"),
            ),
            warp_mode: WarpMode::Instant,
            start_world: StartWorldContent::DefaultField,
        };
        run(cfg).map_err(|err| err.to_string())
    });

    // UDP-Bind-Adresse abwarten; danach die Admin-Adresse empfangen.
    udp_rx
        .recv_timeout(TIMEOUT)
        .expect("UDP-Bind-Adresse muss gemeldet werden");
    let admin_addr = admin_rx
        .recv_timeout(TIMEOUT)
        .expect("Admin-Server muss seine Adresse melden");

    // GET /api/space — alle 29 SpaceObjects aller drei Systeme
    // (v0.1.6.3 / Prompt 6.1a.2 ergänzt sirius_prime).
    let (status, body) = http_request(admin_addr, "GET /api/space HTTP/1.1", "");
    assert_eq!(status, 200, "GET /api/space muss 200 liefern, Body: {body}");
    let space: Value = serde_json::from_str(&body).expect("Space-Antwort muss JSON sein");
    let objekte = space
        .as_array()
        .expect("Space-Antwort muss eine Liste sein");
    assert_eq!(
        objekte.len(),
        29,
        "alle drei Systeme tragen 29 SpaceObjects: {body}"
    );
    let ids: Vec<&str> = objekte
        .iter()
        .map(|o| o["id"].as_str().expect("jedes Objekt braucht eine id"))
        .collect();
    assert_eq!(
        ids,
        [
            "sirius_prime_belt",
            "sirius_prime_gate_sol_alpha",
            "sirius_prime_p1",
            "sirius_prime_p1_m1",
            "sirius_prime_p2",
            "sirius_prime_p2_m1",
            "sirius_prime_star",
            "sirius_prime_station",
            "sol_alpha_belt_1",
            "sol_alpha_belt_2",
            "sol_alpha_belt_3",
            "sol_alpha_gate_outer",
            "sol_alpha_gate_tau_ceti",
            "sol_alpha_p1",
            "sol_alpha_p1_m1",
            "sol_alpha_p2",
            "sol_alpha_p2_m1",
            "sol_alpha_p2_m2",
            "sol_alpha_p3",
            "sol_alpha_p3_m1",
            "sol_alpha_p3_m2",
            "sol_alpha_p4",
            "sol_alpha_p4_m1",
            "sol_alpha_p4_m2",
            "sol_alpha_star",
            "sol_alpha_station",
            "tau_ceti_belt",
            "tau_ceti_gate_sol_alpha",
            "tau_ceti_star",
        ],
        "sortiert nach (system_id, id)"
    );
    // Stern: kein Warp-Anker (grid_radius_m: 0.0).
    let stern = objekte
        .iter()
        .find(|o| o["id"] == "sol_alpha_star")
        .expect("sol_alpha_star muss in der Antwort stehen");
    assert_eq!(stern["grid_radius_m"].as_f64(), Some(0.0));
    // Sprungtor: Ziel-Tuple auf das Gegenstück in tau_ceti.
    let gate = objekte
        .iter()
        .find(|o| o["id"] == "sol_alpha_gate_tau_ceti")
        .expect("sol_alpha_gate_tau_ceti muss in der Antwort stehen");
    assert_eq!(gate["kind"]["Stargate"]["target_system_id"], "tau_ceti");
    assert_eq!(
        gate["kind"]["Stargate"]["target_object_id"],
        "tau_ceti_gate_sol_alpha"
    );
    // Sprungtor outer: seit Prompt 6.1a.2 (v0.1.6.3) zeigt es auf
    // sirius_prime (bidirektionale Tor-Kette).
    let gate_outer = objekte
        .iter()
        .find(|o| o["id"] == "sol_alpha_gate_outer")
        .expect("sol_alpha_gate_outer muss in der Antwort stehen");
    assert_eq!(
        gate_outer["kind"]["Stargate"]["target_system_id"],
        "sirius_prime"
    );
    assert_eq!(
        gate_outer["kind"]["Stargate"]["target_object_id"],
        "sirius_prime_gate_sol_alpha"
    );

    // Shutdown + sauberer Endes des Server-Threads.
    let (status, _) = http_request(admin_addr, "POST /api/control/shutdown HTTP/1.1", "");
    assert_eq!(status, 200, "Shutdown-POST muss 200 liefern");
    let server_result = server.join().expect("Server-Thread darf nicht paniken");
    server_result.expect("Server muss nach Shutdown-Signal fehlerfrei enden");
}
