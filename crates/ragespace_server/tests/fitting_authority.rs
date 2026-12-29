//! Integrationstest (Prompt 4.1, v0.4.0): Serverautoritative Fitting-Validierung.
//!
//! Startet den Server-Loop (aus dem Lib-Target) in einem Hintergrund-Thread
//! auf einem ephemeren Port (`127.0.0.1:0`) und verbindet einen [`NetClient`].
//! Geprüft wird der komplette Wire-Weg `UpdateFitting` -> `FittingResult`:
//!
//! 1. Gültiges Voll-Fitting (3 × `laser_01` in den High-Slots) wird
//!    angenommen: `ok = true`, Effective-Masse 127 500 kg (120 t + 3 ×
//!    2,5 t), Powergrid 6/20 MW, CPU 1,5/5 TFLOPS, Capacitor 3/40 GJ.
//! 2. Unbekannte Modul-ID wird abgelehnt: `ok = false`, die
//!    menschenlesbare Fehlermeldung nennt die Modul-ID.
//! 3. Ein leeres Fitting wird wieder angenommen und stellt die Leermasse
//!    (120 000 kg) wieder her — die serverseitige Effective-Masse folgt
//!    in beide Richtungen (sie wird immer aus der unveränderten
//!    Basis-Vorlage neu berechnet, nie aufpromotet).
//! 4. Ein Powergrid-Overload (synthetische Vorlage mit nur 3 MW gegen
//!    6 MW Laser) wird serverseitig abgelehnt.
//!
//! Aufruf: `cargo test -p ragespace_server --test fitting_authority -- --nocapture`

use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use ragespace_client::NetClient;
use ragespace_server::net::{run, ServerRunConfig, StartWorldContent};
use ragespace_server::warp_mode::WarpMode;
use ragespace_shared::{GameCatalog, ServerMessage, ShipFitting, ShipSlots, ShipTemplate};

/// Maximale Wartezeit für Bind-Adresse, Handshake und FittingResult. Der
/// Netcode-Handshake braucht mehrere Roundtrips; der Server tickt mit
/// 30 Hz — 5 s sind fehlertolerant gegen langsame CI-Maschinen (gleiches
/// Muster wie in `world_snapshot.rs`).
const TIMEOUT: Duration = Duration::from_secs(5);

/// Delta zwischen den Client-Updates (~100 Hz, Pacing wie in
/// `ping_pong.rs`: echter Schlaf pro Iteration, damit die interne
/// renet/Netcode-Zeit nicht schneller läuft als die reale).
const UPDATE_DELTA: Duration = Duration::from_millis(10);

/// Workspace-Root-Assets (`crates/ragespace_server/../../assets_data`);
/// deterministisch, unabhängig vom CWD des Test-Läufers (gleiches Muster
/// wie in den Fitting-Tests von `ragespace_shared`).
const ASSETS_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets_data");

/// Echtes Startschiff `frigate_01` (3 High-/2 Mid-/4 Low-Slots, 120 t
/// Leermasse, 20 MW, 5 TFLOPS, 40 GJ).
fn frigate_01() -> ShipTemplate {
    ShipTemplate::load_from_file(format!("{ASSETS_DIR}/ships/frigate_01.ron"))
        .expect("assets_data/ships/frigate_01.ron muss parsebar sein")
}

/// Echter Modul-Katalog (`frigate_01` + `laser_01`).
fn katalog() -> GameCatalog {
    GameCatalog::load_from_dir(ASSETS_DIR).expect("assets_data/ muss parsebar sein")
}

/// 3 × `laser_01` in den High-Slots (je 2 MW, 0,5 TFLOPS, 1 GJ, 2,5 t).
fn drei_laser() -> ShipFitting {
    ShipFitting {
        high: vec![
            Some("laser_01".to_string()),
            Some("laser_01".to_string()),
            Some("laser_01".to_string()),
        ],
        mid: Vec::new(),
        low: Vec::new(),
    }
}

/// Synthetische Vorlage mit knappem Powergrid (nur 3 MW): 3 ×
/// `laser_01` = 6 MW passen nicht hinein — Overload-Fall für Fall 4.
fn powergrid_eng() -> ShipTemplate {
    ShipTemplate {
        id: "grid_eng_01".to_string(),
        name: "Grid Eng".to_string(),
        // v0.5.2: Frachtraum für den Powergrid-Test irrelevant.
        cargo_capacity_kg: 0.0,
        mass_kg: 1000.0,
        max_thrust_n: 1000.0,
        angular_accel_rad_s2: 1.0,
        max_speed_m_s: 100.0,
        inertia_damping: 0.9,
        powergrid_mw: 3.0,
        cpu_tf: 10.0,
        capacitor_gj: 10.0,
        max_shield_hp: 100.0,
        max_armor_hp: 200.0,
        max_hull_hp: 300.0,
        slots: ShipSlots {
            high: 3,
            mid: 0,
            low: 0,
        },
    }
}
/// Startet den Server-Loop in einem Hintergrund-Thread (ephemerer Port)
/// und liefert (Adress-Empfänger, Shutdown-Flag, Thread-Handle). Der
/// `run`-Rückgabewert (`Box<dyn Error>`, nicht `Send`) wird an der
/// Thread-Grenze in einen `String` gewandelt (test-lokal, gleiches
/// Muster wie in `ping_pong.rs`).
fn spawn_server(
    initial_ship: ShipTemplate,
) -> (
    mpsc::Receiver<SocketAddr>,
    Arc<AtomicBool>,
    thread::JoinHandle<Result<(), String>>,
) {
    let (addr_tx, addr_rx) = mpsc::channel();
    let shutdown_flag = Arc::new(AtomicBool::new(false));
    let server_shutdown = Arc::clone(&shutdown_flag);
    let catalog = katalog();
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
            initial_ship,
            // v0.4.0 (Prompt 4.1): Katalog für die
            // serverautoritative Fitting-Validierung.
            catalog,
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
    (addr_rx, shutdown_flag, server)
}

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

/// Sendet `fitting` und wartet auf die Antwort des Servers
/// (`ServerMessage::FittingResult`). Die zwischenzeitlich eintreffenden
/// World-Snapshots (30 Hz) werden aus der Queue entfernt — sie würden
/// sonst unbegrenzt wachsen; [`NetClient::recv_fitting_result`] holt
/// sich das Fitting-Ergebnis heraus, ohne sie zu beeinflussen.
fn send_and_wait_result(client: &mut NetClient, fitting: &ShipFitting) -> ServerMessage {
    client
        .send_update_fitting(fitting)
        .expect("UpdateFitting muss in die Sende-Queue");
    let start = Instant::now();
    loop {
        client
            .update(UPDATE_DELTA)
            .expect("Update waehrend des Wartens auf FittingResult darf nicht fehlschlagen");
        // Snapshots drainieren (recv_world_snapshot entfernt nur
        // Snapshots — FittingResults bleiben in der Queue).
        while client.recv_world_snapshot().is_some() {}
        if let Some(result) = client.recv_fitting_result() {
            return result;
        }
        assert!(
            start.elapsed() < TIMEOUT,
            "Server antwortete nicht mit FittingResult innerhalb von {TIMEOUT:?}"
        );
        thread::sleep(UPDATE_DELTA);
    }
}
/// Fälle 1–3: Gültiges Voll-Fitting wird angenommen (exakte Effective-
/// Werte), unbekannte Modul-ID wird abgelehnt (Meldung nennt die ID),
/// leeres Fitting stellt die Leermasse wieder her.
#[test]
fn gueltiges_fitting_angenommen_unbekanntes_modul_abgelehnt() {
    // 1) Server mit echtem Startschiff + echtem Katalog starten.
    let (addr_rx, shutdown_flag, server) = spawn_server(frigate_01());
    let server_addr: SocketAddr = addr_rx
        .recv_timeout(TIMEOUT)
        .expect("Server muss die Bind-Adresse innerhalb von 5 s melden");

    // 2) Client verbinden und auf abgeschlossenen Handshake warten.
    let mut client =
        NetClient::connect(server_addr).expect("NetClient muss Socket + Transport erzeugen");
    wait_connected(&mut client);
    assert!(
        client.client_id() > 0,
        "Server muss eine gueltige Client-ID uebernehmen"
    );

    // 3) Gültiges Voll-Fitting: 3 × laser_01 in den High-Slots.
    //    Erwartet: ok, stats mit exakter Effective-Masse (120 t +
    //    3 × 2,5 t = 127 500 kg; alle Werte exakt in f32 darstellbar)
    //    und den Ressourcen-Budgets 6/20 MW, 1,5/5 TF, 3/40 GJ.
    match send_and_wait_result(&mut client, &drei_laser()) {
        ServerMessage::FittingResult {
            ok: true,
            error: None,
            stats: Some(stats),
        } => {
            assert_eq!(stats.ship_id, "frigate_01");
            assert_eq!(stats.mass_kg, 127_500.0);
            assert_eq!(stats.powergrid_used_mw, 6.0);
            assert_eq!(stats.powergrid_max_mw, 20.0);
            assert_eq!(stats.cpu_used_tf, 1.5);
            assert_eq!(stats.cpu_max_tf, 5.0);
            assert_eq!(stats.capacitor_used_gj, 3.0);
            assert_eq!(stats.capacitor_max_gj, 40.0);
            assert_eq!(stats.high_used, 3);
            assert_eq!(stats.total_modules, 3);
        }
        other => panic!("Gültiges Fitting muss angenommen werden, bekommen: {other:?}"),
    }

    // 4) Unbekannte Modul-ID: Ablehnung mit menschenlesbarer Meldung,
    //    die die ID nennt (der Server kennt das Modul nicht im Katalog).
    let unbekannt = ShipFitting {
        high: vec![Some("gibt_es_nicht".to_string())],
        ..Default::default()
    };
    match send_and_wait_result(&mut client, &unbekannt) {
        ServerMessage::FittingResult {
            ok: false,
            error: Some(text),
            stats: None,
        } => {
            assert!(
                text.contains("gibt_es_nicht"),
                "Fehlermeldung muss die Modul-ID nennen: {text}"
            );
            assert!(
                text.contains("Unbekanntes Modul"),
                "Fehlermeldung muss selbsterklaerend sein: {text}"
            );
        }
        other => panic!("Unbekanntes Modul muss abgelehnt werden, bekommen: {other:?}"),
    }

    // 5) Leeres Fitting: wieder angenommen — Effective-Masse faellt auf
    //    die Leermasse zurueck. Die Validierung rechnet immer gegen die
    //    unveraenderte Basis-Vorlage (kein Promoten der Masse).
    match send_and_wait_result(&mut client, &ShipFitting::default()) {
        ServerMessage::FittingResult {
            ok: true,
            stats: Some(stats),
            ..
        } => {
            assert_eq!(stats.mass_kg, 120_000.0);
            assert_eq!(stats.total_modules, 0);
        }
        other => panic!("Leeres Fitting muss gueltig sein, bekommen: {other:?}"),
    }
    println!("Fitting-Validierung OK (Server {server_addr})");

    // 6) Sauberer Abbau: Client trennen, Server-Loop ueber das
    //    Shutdown-Flag beenden und den Thread-Fehlerstatus pruefen.
    client.disconnect();
    shutdown_flag.store(true, Ordering::Relaxed);
    let server_result = server.join().expect("Server-Thread darf nicht paniken");
    server_result.expect("Server muss nach Shutdown-Signal fehlerfrei enden");
}
/// Fall 4: Powergrid-Überload wird serverseitig abgelehnt (synthetische
/// Vorlage mit nur 3 MW gegen 3 × `laser_01` = 6 MW; 3 High-Slots passen,
/// das Overload-Limit allein soll entscheiden).
#[test]
fn powergrid_overload_wird_serverseitig_abgelehnt() {
    let (addr_rx, shutdown_flag, server) = spawn_server(powergrid_eng());
    let server_addr: SocketAddr = addr_rx
        .recv_timeout(TIMEOUT)
        .expect("Server muss die Bind-Adresse innerhalb von 5 s melden");

    let mut client =
        NetClient::connect(server_addr).expect("NetClient muss Socket + Transport erzeugen");
    wait_connected(&mut client);

    match send_and_wait_result(&mut client, &drei_laser()) {
        ServerMessage::FittingResult {
            ok: false,
            error: Some(text),
            stats: None,
        } => {
            assert!(
                text.contains("Powergrid-Überlast"),
                "Fehlermeldung muss den Grund nennen: {text}"
            );
        }
        other => panic!("Powergrid-Überlast muss abgelehnt werden, bekommen: {other:?}"),
    }
    println!("Powergrid-Überlast abgelehnt OK (Server {server_addr})");

    client.disconnect();
    shutdown_flag.store(true, Ordering::Relaxed);
    let server_result = server.join().expect("Server-Thread darf nicht paniken");
    server_result.expect("Server muss nach Shutdown-Signal fehlerfrei enden");
}
