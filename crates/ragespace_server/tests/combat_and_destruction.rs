//! Integrationstest (Prompt 4.2, v0.4.1): Kampf & Zerstörung über den
//! Wire.
//!
//! Startet den Server-Loop (aus dem Lib-Target) in einem Hintergrund-Thread
//! auf einem ephemeren Port (`127.0.0.1:0`) und verbindet einen oder zwei
//! [`NetClient`]s. Geprüft wird der komplette serverautoritative Weg
//! `LockTarget` / `FireWeapons` / `StartMining` / `StopMining` ->
//! `CombatResult` sowie die HP-Kaskade und Wracks im
//! `ServerMessage::WorldSnapshot`:
//!
//! 1. **Ablehnungen:** Salve ohne Ziel-Lock (`NoLock`), Lock auf eine
//!    nicht existierende ID (`UnknownTarget`) und Selbst-Lock
//!    (`SelfLock`) werden mit menschenlesbarem Fehler abgelehnt.
//! 2. **Zerstörungskette:** Salve 1 (25 Schaden) bricht Schild (10) und
//!    Panzerung (10) auf und lässt den Rumpf bei 5 stehen; Salve 2
//!    zerstört das Schiff — es verschwindet aus dem Snapshot (für beide
//!    Clients) und hinterlässt ein Wrack an der Zerstörungsposition mit
//!    den Modul-IDs des Opfers als Beute.
//! 3. **Bergbau:** Ein `mining_laser_01` baut einen Asteroiden sichtbar
//!    ab (HP-Senkung über mehrere Server-Ticks); `StopMining` ist
//!    idempotent und stellt den Ruhezustand her (HP stabil in zwei
//!    aufeinanderfolgenden Snapshots). Waffen gegen ein Asteroid-Ziel
//!    werden mit `TargetNotShip` abgelehnt.
//!
//! # bewusst synthetische Trefferpunkte
//! Das Testschiff trägt 10/10/10 HP (statt 400/600/800 von
//! `frigate_01`): Eine Salve aus einem `laser_01` (25 Schaden) würde
//! gegen die 1 800-HP-Fregatte Dutzende Salven brauchen — bei 1-GJ-Salve
//! und 1-GJ/s-Aufladung ~3 s reale Zeit pro Salve, also minutenlange
//! Tests. Die Fregatte-Werte sind durch die Unit-Tests in `src/combat.rs`
//! abgedeckt; hier zählt der Wire-Weg. Gleiches Muster wie die
//! synthetische `powergrid_eng`-Vorlage in `fitting_authority.rs`. Die
//! Asteroiden-Erschöpfung (6 s Bergbau -> Erz-Container) ist ebenso ein
//! Unit-Test-Fall und wird hier nicht wiederholt.
//!
//! Aufruf: `cargo test -p ragespace_server --test combat_and_destruction -- --nocapture`

use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use ragespace_client::NetClient;
use ragespace_server::combat::{DEFAULT_ASTEROID_COUNT, DEFAULT_ASTEROID_HP};
use ragespace_server::net::{run, ServerRunConfig, StartWorldContent};
use ragespace_server::warp_mode::WarpMode;
use ragespace_shared::{
    AsteroidSnapshot, EntityId, GameCatalog, ServerMessage, ShipFitting, ShipSlots, ShipSnapshot,
    ShipTemplate, WreckSnapshot,
};

/// Maximale Wartezeit für Bind-Adresse, Handshake, CombatResult und
/// Snapshots. Der Netcode-Handshake braucht mehrere Roundtrips; der
/// Server tickt mit 30 Hz — 5 s sind fehlertolerant gegen langsame
/// CI-Maschinen (gleiches Muster wie in `fitting_authority.rs`).
const TIMEOUT: Duration = Duration::from_secs(5);

/// Delta zwischen den Client-Updates (~100 Hz, Pacing wie in
/// `fitting_authority.rs`: echter Schlaf pro Iteration, damit die interne
/// renet/Netcode-Zeit nicht schneller läuft als die reale).
const UPDATE_DELTA: Duration = Duration::from_millis(10);

/// Workspace-Root-Assets (`crates/ragespace_server/../../assets_data`);
/// deterministisch, unabhängig vom CWD des Test-Läufers.
const ASSETS_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets_data");

/// ID der synthetischen Test-Vorlage (siehe Modul-Doku: bewusst niedrige
/// HP für eine Salven-Zerstörung in Echtzeit).
const TEST_SHIP_ID: &str = "combat_test_01";

/// Jede HP-Schicht (Schild/Panzerung/Rumpf) des Testschiffs: 10/10/10.
/// Salve 1 (25 Schaden) => Schild 0, Panzerung 0, Rumpf 5; Salve 2 tötet.
const SCHICHT_HP: f32 = 10.0;

/// Rumpf-HP nach Salve 1: 25 Schaden − 10 (Schild) − 10 (Panzerung) = 5.
const RUMPF_NACH_SALVE_EINS: f32 = 5.0;

/// Synthetische Vorlage mit niedriger HP-Kaskade (10/10/10) — Slot- und
/// Ressourzen-Zahlen wie `frigate_01`, damit `ein_laser()` und
/// `laser_und_mining()` durch die serverautoritative Validierung passen.
fn kobold() -> ShipTemplate {
    ShipTemplate {
        id: TEST_SHIP_ID.to_string(),
        name: "Kobold".to_string(),
        mass_kg: 1000.0,
        max_thrust_n: 1000.0,
        angular_accel_rad_s2: 1.0,
        max_speed_m_s: 100.0,
        inertia_damping: 0.9,
        powergrid_mw: 20.0,
        cpu_tf: 5.0,
        capacitor_gj: 40.0,
        max_shield_hp: SCHICHT_HP,
        max_armor_hp: SCHICHT_HP,
        max_hull_hp: SCHICHT_HP,
        // v0.5.2 (Prompt 5.3): Kampftest ohne Frachtraum.
        cargo_capacity_kg: 0.0,
        slots: ShipSlots {
            high: 3,
            mid: 2,
            low: 4,
        },
    }
}

/// Echter Modul-Katalog (`laser_01` + `mining_laser_01` + Vorlagen).
fn katalog() -> GameCatalog {
    GameCatalog::load_from_dir(ASSETS_DIR).expect("assets_data/ muss parsebar sein")
}

/// 1 × `laser_01` im ersten High-Slot (2 MW, 0,5 TF, 1 GJ, 25 Schaden,
/// 3 000 m Reichweite) — Salve über den Wire für Test 1.
fn ein_laser() -> ShipFitting {
    ShipFitting {
        high: vec![Some("laser_01".to_string())],
        mid: Vec::new(),
        low: Vec::new(),
    }
}

/// 1 × `laser_01` (High) + 1 × `mining_laser_01` (Mid; 1,5 MW, 0,3 TF,
/// 0,5 GJ Aktivierung, 10 Schaden/s, 1 500 m Reichweite) — Bergbau-
/// Fitting für Test 2.
fn laser_und_mining() -> ShipFitting {
    ShipFitting {
        high: vec![Some("laser_01".to_string())],
        mid: vec![Some("mining_laser_01".to_string())],
        low: Vec::new(),
    }
}

/// Startet den Server-Loop in einem Hintergrund-Thread (ephemerer Port)
/// und liefert (Adress-Empfänger, Shutdown-Flag, Thread-Handle). Der
/// `run`-Rückgabewert (`Box<dyn Error>`, nicht `Send`) wird an der
/// Thread-Grenze in einen `String` gewandelt (test-lokal, gleiches
/// Muster wie in `fitting_authority.rs`).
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

/// Sendet `fitting` und wartet auf `ServerMessage::FittingResult`;
/// zwischenzeitliche World-Snapshots werden aus der Queue entfernt
/// (gleiches Muster wie `send_and_wait_result` in `fitting_authority.rs`).
fn send_and_wait_fitting(client: &mut NetClient, fitting: &ShipFitting) -> ServerMessage {
    client
        .send_update_fitting(fitting)
        .expect("UpdateFitting muss in die Sende-Queue");
    let start = Instant::now();
    loop {
        client
            .update(UPDATE_DELTA)
            .expect("Update waehrend des Wartens auf FittingResult darf nicht fehlschlagen");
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

/// Führt einen Kampf-/Bergbau-Befehl aus (über den übergebenen Sender)
/// und wartet auf die Antwort des Servers (`ServerMessage::CombatResult`).
/// Zwischenzeitliche World-Snapshots werden aus der Queue entfernt;
/// [`NetClient::recv_combat_result`] holt sich das Ergebnis heraus, ohne
/// sie zu beeinflussen.
fn send_and_wait_combat(
    client: &mut NetClient,
    send: impl FnOnce(&mut NetClient) -> Result<(), Box<dyn std::error::Error>>,
) -> ServerMessage {
    send(client).expect("Kampfbefehl muss in die Sende-Queue");
    let start = Instant::now();
    loop {
        client
            .update(UPDATE_DELTA)
            .expect("Update waehrend des Wartens auf CombatResult darf nicht fehlschlagen");
        while client.recv_world_snapshot().is_some() {}
        if let Some(result) = client.recv_combat_result() {
            return result;
        }
        assert!(
            start.elapsed() < TIMEOUT,
            "Server antwortete nicht mit CombatResult innerhalb von {TIMEOUT:?}"
        );
        thread::sleep(UPDATE_DELTA);
    }
}

/// Wartet auf einen World-Snapshot, dessen Payload das `predicate`
/// erfüllt, und liefert die drei Snapshot-Listen. Ältere Snapshots
/// (z. B. vom Zustand vor einer Salve) werden verworfen — der
/// Prädikat-Ansatz macht die Prüfung gegen den 30-Hz-Broadcast robust.
fn recv_snapshot_matching(
    client: &mut NetClient,
    predicate: impl Fn(&[ShipSnapshot], &[AsteroidSnapshot], &[WreckSnapshot]) -> bool,
) -> (Vec<ShipSnapshot>, Vec<AsteroidSnapshot>, Vec<WreckSnapshot>) {
    let start = Instant::now();
    loop {
        client
            .update(UPDATE_DELTA)
            .expect("Update waehrend des Wartens auf den Snapshot darf nicht fehlschlagen");
        if let Some(ServerMessage::WorldSnapshot {
            ships,
            asteroids,
            wrecks,
            ..
        }) = client.recv_world_snapshot()
        {
            if predicate(&ships, &asteroids, &wrecks) {
                return (ships, asteroids, wrecks);
            }
        }
        assert!(
            start.elapsed() < TIMEOUT,
            "Server sendete keinen passenden WorldSnapshot innerhalb von {TIMEOUT:?}"
        );
        thread::sleep(UPDATE_DELTA);
    }
}

/// Leert die Snapshot-Queue für `duration` (reale Zeit) — alle in-flight
/// Snapshots sind danach eingetroffen und verworfen.
fn drain_snapshots(client: &mut NetClient, duration: Duration) {
    let start = Instant::now();
    while start.elapsed() < duration {
        client
            .update(UPDATE_DELTA)
            .expect("Update waehrend des Drainens darf nicht fehlschlagen");
        let _ = client.recv_world_snapshot();
        thread::sleep(UPDATE_DELTA);
    }
}

/// Sucht das Schiff mit der Entity-ID `entity_id` im Snapshot (panikt,
/// wenn es nicht existiert — die Tests prüfen das vorher per Prädikat).
fn ship_by_id(ships: &[ShipSnapshot], entity_id: EntityId) -> &ShipSnapshot {
    ships
        .iter()
        .find(|ship| ship.entity_id == entity_id)
        .expect("Schiff muss im Snapshot existieren")
}
/// Zerstörungskette über den Wire: Ablehnungen (`NoLock` /
/// `UnknownTarget` / `SelfLock`), HP-Kaskaden-Abtrag (Salve 1: 25
/// Schaden => Schild 0, Panzerung 0, Rumpf 5) und die Zerstörung mit
/// Wrack + Beute — für beide Clients sichtbar.
#[test]
fn zerstoerungskette_ueber_den_wire() {
    // 1) Server mit synthetischem Testschiff (10/10/10 HP) + echtem
    //    Katalog starten.
    let (addr_rx, shutdown_flag, server) = spawn_server(kobold());
    let server_addr: SocketAddr = addr_rx
        .recv_timeout(TIMEOUT)
        .expect("Server muss die Bind-Adresse innerhalb von 5 s melden");

    // 2) Zwei Clients verbinden (5 ms Schlaf zwischen den Connects:
    //    renet leitet die Client-ID aus Millisekunden ab — gleiche
    //    Kollisions-Vermeidung wie in `world_snapshot.rs`).
    let mut client_a =
        NetClient::connect(server_addr).expect("Client A muss Socket + Transport erzeugen");
    thread::sleep(Duration::from_millis(5));
    let mut client_b =
        NetClient::connect(server_addr).expect("Client B muss Socket + Transport erzeugen");
    wait_connected(&mut client_a);
    wait_connected(&mut client_b);
    let id_a = client_a.client_id();
    let id_b = client_b.client_id();
    assert_ne!(
        id_a, id_b,
        "Beide Clients müssen unterschiedliche IDs haben"
    );

    // 3) Ersten Snapshot mit beiden Schiffen abwarten: volle HP-Kaskade
    //    aus der Vorlage (10/10/10), deterministisches Asteroidenfeld,
    //    keine Wracks. Beide Schiffe starten im Nullort (Ruhezustand).
    let (ships, asteroids, wrecks) =
        recv_snapshot_matching(&mut client_a, |ships, asteroids, wrecks| {
            ships.len() == 2 && asteroids.len() == DEFAULT_ASTEROID_COUNT && wrecks.is_empty()
        });
    assert_eq!(asteroids.len(), DEFAULT_ASTEROID_COUNT);
    assert!(wrecks.is_empty());
    for ship in &ships {
        assert_eq!(ship.ship_template_id, TEST_SHIP_ID);
        assert_eq!(
            ship.position_m_f64, [0.0; 3],
            "Startschiff steht im Nullort"
        );
        assert_eq!(ship.shield_hp, SCHICHT_HP, "Schild muss voll starten");
        assert_eq!(ship.max_shield_hp, SCHICHT_HP);
        assert_eq!(ship.armor_hp, SCHICHT_HP, "Panzerung muss voll starten");
        assert_eq!(ship.max_armor_hp, SCHICHT_HP);
        assert_eq!(ship.hull_hp, SCHICHT_HP, "Rumpf muss voll starten");
        assert_eq!(ship.max_hull_hp, SCHICHT_HP);
    }

    // 4) Ablehnungen über den Wire (die Display-Texte von `CombatError`
    //    landen im `error`-Feld von `CombatResult`).
    match send_and_wait_combat(&mut client_a, |c| c.send_fire_weapons()) {
        ServerMessage::CombatResult {
            ok: false,
            error: Some(text),
        } => {
            assert!(
                text.contains("Kein Ziel erfasst"),
                "Salve ohne Lock muss NoLock melden: {text}"
            );
        }
        other => panic!("Salve ohne Lock muss abgelehnt werden, bekommen: {other:?}"),
    }
    match send_and_wait_combat(&mut client_a, |c| c.send_lock_target(999_999)) {
        ServerMessage::CombatResult {
            ok: false,
            error: Some(text),
        } => {
            assert!(
                text.contains("existiert nicht"),
                "Lock auf unbekannte ID muss UnknownTarget melden: {text}"
            );
        }
        other => panic!("Fremder-Lock muss abgelehnt werden, bekommen: {other:?}"),
    }
    match send_and_wait_combat(&mut client_a, |c| c.send_lock_target(id_a)) {
        ServerMessage::CombatResult {
            ok: false,
            error: Some(text),
        } => {
            assert!(
                text.contains("eigene Schiff"),
                "Selbst-Lock muss SelfLock melden: {text}"
            );
        }
        other => panic!("Selbst-Lock muss abgelehnt werden, bekommen: {other:?}"),
    }
    // 5) Beide Clients rüsten je 1 × `laser_01` aus (High-Slot frei,
    //    2 MW ≤ 20 MW, 0,5 TF ≤ 5 TF, 1 GJ ≤ 40 GJ) — serverautoritiv
    //    validiert und angenommen.
    for client in [&mut client_a, &mut client_b] {
        match send_and_wait_fitting(client, &ein_laser()) {
            ServerMessage::FittingResult { ok: true, .. } => {}
            other => panic!("Validiertes Fitting muss angenommen werden, bekommen: {other:?}"),
        }
    }

    // 6) A sperrt B und feuert Salve 1 (25 Schaden). Kaskade: Schild
    //    (10) bricht auf 0, Panzerung (10) auf 0, Rumpf bleibt bei 5.
    //    Das Prädikat toleriert Zwischen-Snapshots (Zustand vor der
    //    Salve) — der Server broadcastet fortlaufend mit 30 Hz.
    match send_and_wait_combat(&mut client_a, |c| c.send_lock_target(id_b)) {
        ServerMessage::CombatResult {
            ok: true,
            error: None,
        } => {}
        other => panic!("Lock auf B muss akzeptiert werden, bekommen: {other:?}"),
    }
    match send_and_wait_combat(&mut client_a, |c| c.send_fire_weapons()) {
        ServerMessage::CombatResult {
            ok: true,
            error: None,
        } => {}
        other => panic!("Salve 1 muss ausgeführt werden, bekommen: {other:?}"),
    }
    let (ships, _, _) = recv_snapshot_matching(&mut client_a, |ships, _, _| {
        ships
            .iter()
            .any(|ship| ship.entity_id == id_b && ship.hull_hp == RUMPF_NACH_SALVE_EINS)
    });
    let b = ship_by_id(&ships, id_b);
    assert_eq!(b.shield_hp, 0.0, "Salve 1 muss den Schild aufheben");
    assert_eq!(b.armor_hp, 0.0, "Salve 1 muss die Panzerung aufheben");
    assert_eq!(b.hull_hp, RUMPF_NACH_SALVE_EINS, "Rumpf muss bei 5 stehen");
    assert_eq!(b.max_hull_hp, SCHICHT_HP);

    // 7) Salve 2 zerstört B: für A verschwindet das Schiff aus dem
    //    Snapshot; ein Wrack steht an der Zerstörungsposition (Nullort,
    //    B flog nie) und trägt die geborgene Modul-ID als Beute.
    match send_and_wait_combat(&mut client_a, |c| c.send_fire_weapons()) {
        ServerMessage::CombatResult {
            ok: true,
            error: None,
        } => {}
        other => panic!("Salve 2 muss ausgeführt werden, bekommen: {other:?}"),
    }
    let (ships_a, _, wrecks_a) = recv_snapshot_matching(&mut client_a, |ships, _, wrecks| {
        ships.len() == 1 && wrecks.len() == 1 && ships[0].entity_id == id_a
    });
    assert_eq!(ships_a.len(), 1);
    assert_eq!(ships_a[0].entity_id, id_a);
    let wreck = &wrecks_a[0];
    assert_eq!(
        wreck.contents,
        vec!["laser_01".to_string()],
        "Wrack-Beute = IDs der geborgenen Module"
    );
    assert_eq!(
        wreck.position_m_f64, [0.0; 3],
        "Wrack steht an der Zerstörungsposition (B flog nie)"
    );

    // 8) Für Client B (den Opfer-Client) muss derselbe Zustand sichtbar
    //    sein: Das Schiff von B fehlt im Snapshot, das Wrack steht da.
    //    A lebt weiter — der Welt-Broadcast ist client-unabhängig.
    let (ships_b, _, wrecks_b) = recv_snapshot_matching(&mut client_b, |ships, _, wrecks| {
        ships.len() == 1 && ships[0].entity_id == id_a && wrecks.len() == 1
    });
    assert!(
        ships_b.iter().all(|ship| ship.entity_id != id_b),
        "B darf für sich selbst nicht mehr im Snapshot stehen"
    );
    assert_eq!(wrecks_b[0].contents, wreck.contents);
    assert_eq!(wrecks_b[0].position_m_f64, wreck.position_m_f64);

    // 9) Sauberer Abbau: Clients trennen, Server-Loop über das
    //    Shutdown-Flag beenden und den Thread-Fehlerstatus prüfen.
    client_a.disconnect();
    client_b.disconnect();
    shutdown_flag.store(true, Ordering::Relaxed);
    let server_result = server.join().expect("Server-Thread darf nicht paniken");
    server_result.expect("Server muss nach Shutdown-Signal fehlerfrei enden");
    println!("Zerstörungskette OK (Server {server_addr})");
}
/// Bergbau-Laser baut einen Asteroiden ab und `StopMining` stellt den
/// Ruhezustand sauber her (idempotent, auch doppelt). Zusätzlich wird
/// die Ablehnung `TargetNotShip` geprüft: Waffen treffen nur Schiffe.
#[test]
fn bergbau_laser_baut_asteroiden_ab_und_stoppt_sauber() {
    // 1) Server starten; ein Client verbinden und auf den ersten
    //    Snapshot (1 Schiff, volles Asteroidenfeld, keine Wracks)
    //    warten.
    let (addr_rx, shutdown_flag, server) = spawn_server(kobold());
    let server_addr: SocketAddr = addr_rx
        .recv_timeout(TIMEOUT)
        .expect("Server muss die Bind-Adresse innerhalb von 5 s melden");
    let mut client =
        NetClient::connect(server_addr).expect("Client muss Socket + Transport erzeugen");
    wait_connected(&mut client);
    let (ships, asteroids, _) = recv_snapshot_matching(&mut client, |ships, asteroids, wrecks| {
        ships.len() == 1 && asteroids.len() == DEFAULT_ASTEROID_COUNT && wrecks.is_empty()
    });
    assert_eq!(ships.len(), 1);

    // 2) Asteroid 0 liegt (deterministischer Ring, Start bei +X) bei
    //    (500, 0, 0) m — 500 m vom Nullort-Schiff entfernt, also in
    //    Reichweite des Mining-Lasers (1 500 m) und der Waffe (3 000 m).
    let asteroid = &asteroids[0];
    assert_eq!(asteroid.position_m_f64, [500.0, 0.0, 0.0]);
    assert_eq!(asteroid.hp, DEFAULT_ASTEROID_HP);
    assert_eq!(asteroid.max_hp, DEFAULT_ASTEROID_HP);
    let asteroid_id = asteroid.entity_id;

    // 3) Fitting: 1 × `laser_01` (High) + 1 × `mining_laser_01` (Mid).
    match send_and_wait_fitting(&mut client, &laser_und_mining()) {
        ServerMessage::FittingResult { ok: true, .. } => {}
        other => panic!("Validiertes Fitting muss angenommen werden, bekommen: {other:?}"),
    }

    // 4) Asteroid sperren (zulässig: Schiffe ODER Asteroiden), dann
    //    Salve feuern — Waffen treffen nur Schiffe (`TargetNotShip`).
    match send_and_wait_combat(&mut client, |c| c.send_lock_target(asteroid_id)) {
        ServerMessage::CombatResult {
            ok: true,
            error: None,
        } => {}
        other => panic!("Asteroid-Lock muss akzeptiert werden, bekommen: {other:?}"),
    }
    match send_and_wait_combat(&mut client, |c| c.send_fire_weapons()) {
        ServerMessage::CombatResult {
            ok: false,
            error: Some(text),
        } => {
            assert!(
                text.contains("nur Schiffe"),
                "Waffen gegen Asteroid-Ziel müssen TargetNotShip melden: {text}"
            );
        }
        other => panic!("Salve gegen Asteroid muss abgelehnt werden, bekommen: {other:?}"),
    }
    // 5) Bergbau starten: der Server zieht pro Tick die Summe der
    //    `damage`-Werte der Bergbau-Module ab (10 Schaden/s; 60 HP =>
    //    6 s bis zur Erschöpfung). Nach rund einer Sekunde muss der
    //    Snapshot sichtbar weniger HP zeigen (Prädikat: hp ≤ 50).
    match send_and_wait_combat(&mut client, |c| c.send_start_mining()) {
        ServerMessage::CombatResult {
            ok: true,
            error: None,
        } => {}
        other => panic!("StartMining muss akzeptiert werden, bekommen: {other:?}"),
    }
    let (_, asteroids, _) = recv_snapshot_matching(&mut client, |_, asteroids, _| {
        asteroids.len() == DEFAULT_ASTEROID_COUNT
            && asteroids
                .iter()
                .any(|a| a.entity_id == asteroid_id && a.hp <= 50.0 && a.hp > 0.0)
    });
    let abgebaut = asteroids
        .iter()
        .find(|a| a.entity_id == asteroid_id)
        .expect("Asteroid muss noch existieren (6 s bis zur Erschöpfung)");
    assert!(
        abgebaut.hp <= 50.0,
        "Bergbau muss HP sichtbar senken (hp = {})",
        abgebaut.hp
    );

    // 6) StopMining ist idempotent: auch ein zweimaliges Stoppen wird
    //    mit `ok: true` beantwortet (der Lock bleibt bestehen).
    for _ in 0..2 {
        match send_and_wait_combat(&mut client, |c| c.send_stop_mining()) {
            ServerMessage::CombatResult {
                ok: true,
                error: None,
            } => {}
            other => panic!("StopMining muss akzeptiert werden, bekommen: {other:?}"),
        }
    }

    // 7) Nach StopMining darf der Asteroid nicht weiter abbauen: zwei
    //    aufeinanderfolgende Snapshots (300 ms Abstand) zeigen
    //    dieselben HP — der Ruhezustand ist wiederhergestellt.
    drain_snapshots(&mut client, Duration::from_millis(500));
    let (_, asteroids_1, _) = recv_snapshot_matching(&mut client, |_, asteroids, _| {
        asteroids.len() == DEFAULT_ASTEROID_COUNT
    });
    let hp_1 = asteroids_1
        .iter()
        .find(|a| a.entity_id == asteroid_id)
        .expect("Asteroid muss existieren")
        .hp;
    thread::sleep(Duration::from_millis(300));
    let (_, asteroids_2, _) = recv_snapshot_matching(&mut client, |_, asteroids, _| {
        asteroids.len() == DEFAULT_ASTEROID_COUNT
    });
    let hp_2 = asteroids_2
        .iter()
        .find(|a| a.entity_id == asteroid_id)
        .expect("Asteroid muss existieren")
        .hp;
    assert_eq!(
        hp_1, hp_2,
        "Nach StopMining darf der Asteroid nicht weiter abbauen"
    );

    // 8) Sauberer Abbau: Client trennen, Server-Loop über das
    //    Shutdown-Flag beenden und den Thread-Fehlerstatus prüfen.
    client.disconnect();
    shutdown_flag.store(true, Ordering::Relaxed);
    let server_result = server.join().expect("Server-Thread darf nicht paniken");
    server_result.expect("Server muss nach Shutdown-Signal fehlerfrei enden");
    println!("Bergbau OK (Server {server_addr})");
}
