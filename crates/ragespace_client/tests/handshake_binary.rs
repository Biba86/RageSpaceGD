//! Integrationstest (Prompt 3.2, v0.3.1): Netcode-Handshake gegen das echte Server-Binary.
//!
//! Abgrenzung zu `ping_pong.rs` (Server-Lib im Testprozess, ephemerer Port):
//! Hier startet `target/debug/ragespace_server` als echter Kindprozess auf der
//! festen Adresse `127.0.0.1:5000` (wie sie der ServerLauncher fuer Godot
//! nutzt), und der [`NetClient`] wird im Godot-Frame-Takt (~60 Hz) getrieben.
//! Ziel: den Godot-Befund (Client beantwortet Challenges nicht bzw. bleibt
//! stumm) nativ reproduzierbar machen oder ausschliessen.
//!
//! Diagnose-Log: Ein stderr-Adapter macht renetcode-interne `log::`-Aufrufe
//! sichtbar - u. a. `Failed to decode packet` und `Received packet from
//! server` (Trace). Ohne Subscriber (wie im Godot-cdylib) sind diese Meldungen
//! untergegangen; hier erscheinen sie im Test-Output.
//!
//! Voraussetzungen: Port 5000 frei. Hinweis: Linux begrenzt Prozessnamen
//! (`comm`) auf 15 Zeichen, `pkill -x ragespace_server` matcht deshalb nie;
//! korrekt ist `pkill -x ragespace_serve`. Das Binary baut
//! `cargo build --workspace` mit (einmalig noetig, falls `cargo test` das
//! Binaerziel nicht vorbaut).
//!
//! Aufruf: `cargo test -p ragespace_client --test handshake_binary -- --nocapture`

use std::net::SocketAddr;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use ragespace_client::NetClient;

/// Feste Server-Adresse - identisch zu ServerLauncher und Godot-Bridge.
const SERVER_ADDR: &str = "127.0.0.1:5000";
/// Maximale Wartezeit fuer den Handshake; Godot-Laeufe blieben darunter.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(12);
/// Client-Update-Takt ~60 Hz wie Godot `--fixed-fps 60` (Frame-Delta 16.7 ms).
const UPDATE_DELTA: Duration = Duration::from_millis(16);
/// Wartezeit nach dem Spawn, damit Bind und Katalog-Laden fertig sind.
const SERVER_BOOT_WAIT: Duration = Duration::from_millis(800);
/// Tick-Limit des Kindprozesses (~20 s bei 30 Hz): Sicherheitsnetz, falls
/// der Test panikt und der Server nicht sauber beendet wird.
const SERVER_MAX_TICKS: &str = "600";

/// Minimaler `log`-Adapter: schreibt alles ab Trace-Level nach stderr und
/// macht damit renetcode-interne Decoder-Fehler und Paket-Eingahe sichtbar.
struct StderrLogger;

impl log::Log for StderrLogger {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() <= log::Level::Trace
    }

    fn log(&self, record: &log::Record) {
        eprintln!("[{} {}] {}", record.level(), record.target(), record.args());
    }

    fn flush(&self) {}
}

/// Startet das echte Server-Binary; stdout/stderr geerbt, damit die
/// Server-Logs (tracing) direkt im Test-Output erscheinen.
fn spawn_server_binary() -> Child {
    let binary = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../target/debug/ragespace_server"
    );
    Command::new(binary)
        .args(["--max-ticks", SERVER_MAX_TICKS])
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap_or_else(|err| panic!("Server-Binary {binary} nicht gestartet: {err}"))
}

#[test]
fn handshake_gegen_echtes_server_binary() {
    // Logger einmalig pro Testprozess installieren; Trace-Level zeigt
    // renetcode-Paket-Eingahe und Decoder-Fehler (in Godot unsichtbar).
    // `set_logger` mit statischer Referenz statt `set_boxed_logger` (das
    // letztere braucht das `alloc`-Feature von `log`, das hier nicht aktiv ist).
    static LOGGER: StderrLogger = StderrLogger;
    log::set_logger(&LOGGER).expect("Logger darf nur einmal installiert werden");
    log::set_max_level(log::LevelFilter::Trace);

    // 1) Echtes Server-Binary starten und Bootzeit abwarten.
    let mut server = spawn_server_binary();
    thread::sleep(SERVER_BOOT_WAIT);
    if let Some(status) = server.try_wait().expect("Kindprozess-Status abfragen") {
        panic!("Server-Binary endete sofort (Port 5000 vermutlich belegt?): {status}");
    }

    // 2) Client verbinden - gleiche Adresse und Aufbau wie die Godot-Bridge.
    let server_addr: SocketAddr = SERVER_ADDR
        .parse()
        .expect("Server-Adresse muss parsebar sein");
    let mut client =
        NetClient::connect(server_addr).expect("NetClient muss Socket + Transport erzeugen");

    // 3) Im Godot-Frame-Takt updaten, bis der Handshake abgeschlossen ist.
    let start = Instant::now();
    let mut ticks: u64 = 0;
    while !client.is_connected() {
        client
            .update(UPDATE_DELTA)
            .expect("Update waehrend des Handshakes darf nicht fehlschlagen");
        ticks += 1;
        assert!(
            start.elapsed() < HANDSHAKE_TIMEOUT,
            "Kein Handshake innerhalb von {HANDSHAKE_TIMEOUT:?} ({ticks} Ticks)"
        );
        thread::sleep(UPDATE_DELTA);
    }
    let elapsed = start.elapsed();
    assert!(
        client.client_id() > 0,
        "Server muss eine gueltige Client-ID uebernehmen"
    );
    println!(
        "Handshake gegen echtes Server-Binary OK: {ticks} Ticks in {:.1} ms, client_id={}, rtt={:.1} ms",
        elapsed.as_secs_f64() * 1000.0,
        client.client_id(),
        client.rtt() * 1000.0
    );

    // 4) Abbau: Client trennen und Kindprozess sicher beenden.
    client.disconnect();
    let _ = server.kill();
    let _ = server.wait();
}
