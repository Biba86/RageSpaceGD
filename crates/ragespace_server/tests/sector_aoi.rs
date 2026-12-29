//! Integrationstest (v0.5.0, Prompt 5.1 Teil B): Sector/AOI —
//! zonen-gefilterter World-Snapshot und Warp-/Sprungtor-Sprünge über
//! den Wire.
//!
//! Startet den Server-Loop (aus dem Lib-Target) in einem Hintergrund-
//! Thread auf einem ephemeren Port (`127.0.0.1:0`) und verbindet
//! **zwei** [`NetClient`]s. Beide starten in der Server-Startzone
//! (`sol_alpha_belt`). Client A springt dann per Sprungtor
//! `sol_alpha_gate_tau_ceti` nach `tau_ceti_belt` (Systemwechsel) und
//! wieder zurück. Erwartungen:
//!
//! * Beide Clients erhalten `WorldSnapshot`s mit Zonen-Kontext
//!   (`system_id`/`zone_id`) und — solange beide in `sol_alpha_belt`
//!   sind — mit **beiden** Schiffen,
//! * Nach A's Sprung enthält A's Snapshot nur A (`tau_ceti_belt`),
//!   B's Snapshot nur B (`sol_alpha_belt`) — der Broadcast ist
//!   grid-gefiltert (objekt-abgeleitete AOI, v0.1.6.6); Zone/System
//!   bleiben Sicht-Kontext,
//! * Jeder Warp-/Sprungtor-Befehl wird serverseitig mit `WarpResult`
//!   beantwortet (Erfolg: `ok: true`; Ablehnung: `ok: false` +
//!   menschenlesbare Fehlermeldung),
//! * Bei Erfolg setzt der Server den Physik-Zustand zurück (das
//!   Schiff wird umplatziert: Position null).
//!
//! Hinweis: v1 spawnnt das Asteroidenfeld nur in die Startzone
//! (Per-Zonen-Generierung folgt mit einem späteren Prompt) — die
//! Asteroiden-Liste wird hier bewusst nicht geprüft.
//!
//! Aufruf: `cargo test -p ragespace_server --test sector_aoi -- --nocapture`

use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use ragespace_client::NetClient;
use ragespace_server::net::{run, ServerRunConfig, StartWorldContent, DEFAULT_SHIP_ID};
use ragespace_server::warp_mode::WarpMode;
use ragespace_shared::{GameCatalog, ServerMessage, ShipSnapshot, ShipTemplate};

/// Maximale Wartezeit für Bind-Adresse, Handshake, Snapshots und
/// WarpResult. Der Netcode-Handshake braucht mehrere Roundtrips; der
/// Server tickt mit 30 Hz — 5 s sind fehlertolerant gegen langsame
/// CI-Maschinen.
const TIMEOUT: Duration = Duration::from_secs(5);

/// Delta zwischen den Client-Updates (~100 Hz, Pacing wie in
/// ping_pong.rs: echter Schlaf pro Iteration, damit die interne
/// renet/Netcode-Zeit nicht schneller läuft als die reale).
const UPDATE_DELTA: Duration = Duration::from_millis(10);

/// Server-Startzone (`assets_data/systems/sol_alpha.ron`): Beide
/// Clients spawnen hier; das Sprungtor `sol_alpha_gate_tau_ceti` liegt
/// ebenfalls hier.
const START_ZONE: &str = "sol_alpha_belt";

/// Zielzone des Sprungtor-Sprungs (`assets_data/systems/tau_ceti.ron`).
const TAU_CETI_ZONE: &str = "tau_ceti_belt";

/// Sprungtor von `sol_alpha_belt` nach `tau_ceti_belt` (und zurück).
const GATE_THERE: &str = "sol_alpha_gate_tau_ceti";
const GATE_BACK: &str = "tau_ceti_gate_sol_alpha";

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

/// Haelt **beide** Clients aktiv (Netcode-Keepalive — der Server
/// koennte eine ungetriebene Verbindung wegen eines Netcode-Timeouts
/// trennen) und wartet auf einen `WorldSnapshot` von `client`, dessen
/// `zone_id` zu `expected_zone` passt **und** der genau
/// `expected_ship_count` Schiffe enthaelt.
///
/// Aeltere Snapshots (falsche Zone oder falsche Schiffsanzahl — z. B.
/// vor dem Connect des zweiten Clients oder vor einem Sprung) werden
/// dabei verworfen (abgearbeitet). Jeder Snapshot muss ausserdem eine
/// nicht-leere `grid_id` tragen (v0.1.6.6: objekt-abgeleitete AOI).
/// Gibt `(system_id, zone_id, ships)` des passenden Snapshots zurueck.
fn wait_zone_snapshot(
    client: &mut NetClient,
    other: &mut NetClient,
    expected_zone: &str,
    expected_ship_count: usize,
) -> (String, String, Vec<ShipSnapshot>) {
    let start = Instant::now();
    loop {
        client
            .update(UPDATE_DELTA)
            .expect("Update beim Warten auf den Snapshot darf nicht fehlschlagen");
        other
            .update(UPDATE_DELTA)
            .expect("Update beim Warten auf den Snapshot darf nicht fehlschlagen");
        if let Some(ServerMessage::WorldSnapshot {
            system_id,
            zone_id,
            grid_id,
            ships,
            ..
        }) = client.recv_world_snapshot()
        {
            assert!(
                !grid_id.is_empty(),
                "WorldSnapshot muss eine Grid-Zuordnung tragen (v0.1.6.6, Prompt 6.4a)"
            );
            if zone_id == expected_zone && ships.len() == expected_ship_count {
                return (system_id, zone_id, ships);
            }
        }
        assert!(
            start.elapsed() < TIMEOUT,
            "Kein WorldSnapshot mit Zone {expected_zone} und \
             {expected_ship_count} Schiff(en) innerhalb von {TIMEOUT:?}"
        );
        thread::sleep(UPDATE_DELTA);
    }
}

/// Haelt beide Clients aktiv und wartet auf das naechste
/// `WarpResult` von `client` (liefert `(ok, error)`).
fn wait_warp_result(client: &mut NetClient, other: &mut NetClient) -> (bool, Option<String>) {
    let start = Instant::now();
    loop {
        client
            .update(UPDATE_DELTA)
            .expect("Update beim Warten auf das WarpResult darf nicht fehlschlagen");
        other
            .update(UPDATE_DELTA)
            .expect("Update beim Warten auf das WarpResult darf nicht fehlschlagen");
        if let Some(ServerMessage::WarpResult { ok, error }) = client.recv_warp_result() {
            return (ok, error);
        }
        assert!(
            start.elapsed() < TIMEOUT,
            "Server sendete kein WarpResult innerhalb von {TIMEOUT:?}"
        );
        thread::sleep(UPDATE_DELTA);
    }
}

/// Leert alle aktuell in der Queue von `client` liegenden
/// `WorldSnapshot`s (Tight-Loop ohne Schlaf — der Server sendet mit
/// 30 Hz, die Queue laeuft daher schneller leer als sie nachwaechst).
///
/// Wird vor Pruefungen nach einem Sprung aufgerufen, damit der
/// gelesene Snapshot garantiert **nach** dem Sprung erzeugt wurde
/// (aeltere Snapshots koennten sonst vorgetaeuscht aktuell wirken).
/// Das Cap verhindert eine Endlosschleife bei ueberaschend schnell
/// tickendem Server.
fn drain_snapshots(client: &mut NetClient) {
    for _ in 0..1000 {
        if client.recv_world_snapshot().is_none() {
            break;
        }
    }
}

#[test]
fn sprungtor_wechselt_system_und_snapshot_ist_zonen_gefiltert() {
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
            // v0.5.0 (Prompt 5.1): Echter Katalog mit Sternsystemen/
            // Zonen/Sprungtoren — die Warp-/Sprungtor-Validierung
            // (serverautoritaet) laeuft dagegen.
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
        // Thread-Grenze in einen String umwandeln (test-lokal).
        run(cfg).map_err(|err| err.to_string())
    });

    // 2) Auf die tatsaechlich gebundene Adresse warten (mpsc, max. 5 s).
    let server_addr: SocketAddr = addr_rx
        .recv_timeout(TIMEOUT)
        .expect("Server muss die Bind-Adresse innerhalb von 5 s melden");

    // 3) Zwei Clients verbinden (kleiner Schlaf zwischen den Connects:
    //    die Client-ID wird aus Millisekunden abgeleitet — verhindert
    //    eine ID-Kollision im selben Millisekunden-Fenster).
    let mut client_a =
        NetClient::connect(server_addr).expect("Client A muss Socket + Transport erzeugen");
    thread::sleep(Duration::from_millis(5));
    let mut client_b =
        NetClient::connect(server_addr).expect("Client B muss Socket + Transport erzeugen");
    wait_connected(&mut client_a);
    wait_connected(&mut client_b);

    // 4) Beide starten in der Startzone: A's Snapshot muss beide
    //    Schiffe mit Zonen-Kontext `sol_alpha`/`sol_alpha_belt` tragen.
    //    (Der Helper arbeitet sich durch aeltere Snapshots, bis das
    //    zweite Schiff auftaucht — der allererste Snapshot koennte
    //    vor B's Connect broadcastet worden sein.)
    let (system_id, zone_id, ships) =
        wait_zone_snapshot(&mut client_a, &mut client_b, START_ZONE, 2);
    assert_eq!(system_id, "sol_alpha", "Startsystem muss sol_alpha sein");
    assert_eq!(
        zone_id, START_ZONE,
        "Startzone muss die Server-Startzone sein"
    );
    for ship in &ships {
        assert_eq!(
            ship.ship_template_id, DEFAULT_SHIP_ID,
            "Jedes Schiff muss die Startschiff-Vorlage tragen"
        );
    }

    // 5) A springt per Sprungtor nach Tau Ceti: Befehl auf dem
    //    zuverlaessigen Channel, der Server antwortet mit WarpResult.
    client_a
        .send_activate_stargate(GATE_THERE)
        .expect("ActivateStargate muss in die Sende-Queue");
    let (ok, error) = wait_warp_result(&mut client_a, &mut client_b);
    assert!(
        ok,
        "Sprungtor-Sprung muss angenommen werden (error: {error:?})"
    );
    assert!(error.is_none(), "Bei Erfolg muss das Fehlerfeld leer sein");

    // 6) Zonen-gefilterter Snapshot fuer A: nur A in `tau_ceti_belt` —
    //    B wird aus dem Broadcast herausgefiltert (Sector/AOI). Der
    //    Physik-Zustand wurde vom Server zurueckgesetzt (das Schiff
    //    wird an den Zonen-Ursprung umplatziert).
    let (system_id, zone_id, ships) =
        wait_zone_snapshot(&mut client_a, &mut client_b, TAU_CETI_ZONE, 1);
    assert_eq!(
        system_id, "tau_ceti",
        "Nach dem Sprung muss A in System tau_ceti stehen"
    );
    assert_eq!(
        zone_id, TAU_CETI_ZONE,
        "Nach dem Sprung muss A in Zone tau_ceti_belt stehen"
    );
    assert_eq!(
        ships[0].entity_id,
        client_a.client_id(),
        "A's Snapshot darf nur A enthalten (B ist andere Zone)"
    );
    assert_eq!(
        ships[0].position_m_f64, [0.0; 3],
        "Der Server muss den Physik-Zustand bei Erfolg zuruecksetzen"
    );

    // 7) B bleibt in der Startzone und sieht A nicht mehr: B's Snapshot
    //    enthaelt nur B. Aeltere Snapshots in B's Queue (aus der Zeit
    //    vor dem Sprung) zuerst abarbeiten, damit die Pruefung einen
    //    garantiert aktuellen Snapshot trifft.
    drain_snapshots(&mut client_b);
    let (system_id, zone_id, ships) =
        wait_zone_snapshot(&mut client_b, &mut client_a, START_ZONE, 1);
    assert_eq!(system_id, "sol_alpha", "B muss im System sol_alpha bleiben");
    assert_eq!(zone_id, START_ZONE, "B muss in der Startzone bleiben");
    assert_eq!(
        ships[0].entity_id,
        client_b.client_id(),
        "B's Snapshot darf nur B enthalten (A ist nach dem Sprung \
         aussen vor — zonen-gefilterter Broadcast)"
    );

    // 8) A springt zurueck: nach dem WarpResult sind wieder beide
    //    Schiffe in der Startzone sichtbar. A's Queue enthaelt noch
    //    alte 2-Schiffe-Snapshots (aus der Zeit vor dem Rausfluss) —
    //    erst abarbeiten, damit der gelesene Snapshot garantiert nach
    //    dem Ruecksprung erzeugt wurde.
    client_a
        .send_activate_stargate(GATE_BACK)
        .expect("Ruecksprung muss in die Sende-Queue");
    let (ok, error) = wait_warp_result(&mut client_a, &mut client_b);
    assert!(ok, "Ruecksprung muss angenommen werden (error: {error:?})");
    drain_snapshots(&mut client_a);
    let (_system_id, _zone_id, ships) =
        wait_zone_snapshot(&mut client_a, &mut client_b, START_ZONE, 2);
    assert_eq!(
        ships.len(),
        2,
        "Nach dem Ruecksprung muessen beide Schiffe wieder sichtbar sein"
    );

    // 9) Ablehnungs-Pfade (Server-Autoritaet):
    //    a) Unbekannte Zone -> `ok: false` + Katalog-Fehlermeldung.
    client_a
        .send_warp_to_zone("gibt_es_nicht")
        .expect("WarpToZone muss in die Sende-Queue");
    let (ok, error) = wait_warp_result(&mut client_a, &mut client_b);
    assert!(!ok, "Warp in eine unbekannte Zone muss abgelehnt werden");
    let error = error.expect("Ablehnung muss eine Fehlermeldung tragen");
    assert!(
        error.contains("existiert nicht im Sternsystem-Katalog"),
        "Unerwartete Fehlermeldung: {error}"
    );

    //    b) Zone in einem anderen System -> Systemwechsel nur per Tor.
    client_a
        .send_warp_to_zone(TAU_CETI_ZONE)
        .expect("WarpToZone muss in die Sende-Queue");
    let (ok, error) = wait_warp_result(&mut client_a, &mut client_b);
    assert!(
        !ok,
        "Warp in eine Zone eines anderen Systems muss abgelehnt werden"
    );
    let error = error.expect("Ablehnung muss eine Fehlermeldung tragen");
    assert!(
        error.contains("liegt in einem anderen System"),
        "Unerwartete Fehlermeldung: {error}"
    );

    //    c) Sprungtor nicht in der aktuellen Zone (A steht wieder in
    //       sol_alpha_belt, GATE_BACK liegt in tau_ceti_belt).
    client_a
        .send_activate_stargate(GATE_BACK)
        .expect("ActivateStargate muss in die Sende-Queue");
    let (ok, error) = wait_warp_result(&mut client_a, &mut client_b);
    assert!(
        !ok,
        "Sprungtor ausserhalb der aktuellen Zone muss abgelehnt werden"
    );
    let error = error.expect("Ablehnung muss eine Fehlermeldung tragen");
    assert!(
        error.contains("liegt nicht in der aktuellen Zone"),
        "Unerwartete Fehlermeldung: {error}"
    );

    //    d) Gueltiger Warp im eigenen System (die Startzone ist die
    //       einzige Zone des Systems — der Warp auf sich selbst ist
    //       zonen-seitig ein No-op, hebt aber Lock/Bergbau auf und
    //       setzt die Physik zurueck).
    client_a
        .send_warp_to_zone(START_ZONE)
        .expect("WarpToZone muss in die Sende-Queue");
    let (ok, error) = wait_warp_result(&mut client_a, &mut client_b);
    assert!(
        ok,
        "Warp im eigenen System muss angenommen werden (error: {error:?})"
    );

    // 10) Sauberer Abbau: Clients trennen, Server-Loop ueber das
    //     Shutdown-Flag beenden und den Thread-Fehlerstatus pruefen.
    client_a.disconnect();
    client_b.disconnect();
    shutdown_flag.store(true, Ordering::Relaxed);
    let server_result = server.join().expect("Server-Thread darf nicht paniken");
    server_result.expect("Server muss nach Shutdown-Signal fehlerfrei enden");
}
