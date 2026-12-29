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
//!
//! v0.4.0 (Prompt 4.1): Serverautoritäre Fitting-Logik —
//! [`ServerRunConfig::catalog`] trägt den Modul-Katalog für
//! [`validate_fitting`]; jedes [`ClientMessage::UpdateFitting`] wird
//! gegen das Basis-Schiff (Slot-Anzahlen, Powergrid/CPU/Capacitor) und
//! die Modul-Massen validiert und mit [`ServerMessage::FittingResult`]
//! beantwortet. Bei Erfolg wirkt die Effective-Masse (Leermasse +
//! Modulmassen) ab dem nächsten Tick auf die Physik des Clients.
//!
//! v0.4.1 (Prompt 4.2): Serverautoritative Kampfschaden-Welt —
//! [`crate::combat::CombatWorld`] führt die HP-Kaskade (Schild ->
//! Panzerung -> Rumpf), deterministische Asteroiden, Bergbau pro Tick
//! und Wracks mit Loot-Containern. Die neuen
//! [`ClientMessage`]s `LockTarget`/`FireWeapons`/`StartMining`/
//! `StopMining` werden serverautoritär geprüft und mit
//! [`ServerMessage::CombatResult`] beantwortet; der
//! [`ServerMessage::WorldSnapshot`] trägt zusätzlich
//! [`AsteroidSnapshot`](ragespace_shared::AsteroidSnapshot)- und
//! [`WreckSnapshot`](ragespace_shared::WreckSnapshot)-Listen.
//!
//! v0.5.0 (Prompt 5.1, Teil B): Sternsysteme & Zonen —
//! [`ClientMessage`] `WarpToZone` wechselt zone-gefiltert innerhalb des
//! eigenen Sternsystems, `ActivateStargate` springt systemübergreifend;
//! beide werden serverautoritär gegen [`GameCatalog`] + [`CombatWorld`]
//! geprüft und mit [`ServerMessage::WarpResult`] beantwortet. Nach
//! einem erfolgreichen Sprung wird die Physik des Schiffes an den
//! Zonen-Ursprung zurückgesetzt (Ruhezustand). Der
//! [`ServerMessage::WorldSnapshot`] wird pro Empfänger-Client
//! zone-gefiltert gebaut und trägt `system_id`/`zone_id` der
//! abgebildeten Zone.
//!
//! v0.5.1 (Prompt 5.2): SQLite-Persistenz der Server-Welt —
//! [`ServerRunConfig::world_store`] trägt den geteilten
//! [`crate::persistence::Store`] (Spielerkonten: Credits/Inventar/
//! letztes gültiges Fitting + Markt-Orders). Beim Client-Connect wird
//! das Konto idempotent angelegt und das letzte gültige Fitting
//! wiederhergestellt; jedes erfolgreiche `UpdateFitting` wird auf dem
//! Konto gespeichert. Die Admin-API bekommt Welt-Endpunkte
//! (`/api/world/*`, siehe [`crate::admin`]).
//!
//! v0.5.2 (Prompt 5.3): Raumstationen & Live-Admin —
//! [`ClientMessage::HangarTransfer`] bucht Items serverautoritär
//! zwischen dem Laderaum des Schiffes (`players.inventory`) und dem
//! Hangar der Station (Tabelle `hangar_inventory` im
//! [`crate::persistence::Store`]); gesetzt ist nur, wer in einer Zone
//! vom Typ [`ZoneKind::Station`] andockt, und an Bord gilt die
//! Frachtraum-Kapazität der Schiffsvorlage
//! ([`ShipTemplate::cargo_capacity_kg`]). Die Admin-API bekommt die
//! Live-Endpunkte (`GET /api/players`, `GET /api/sectors`,
//! `POST /api/players/{client_id}/kick`, `POST /api/broadcast`,
//! `GET/PUT /api/world/economy`, `GET /api/world/hangar`) plus ein
//! eingebettetes HTML-Dashboard (`GET /`); Kick/Broadcast laufen über
//! einen mpsc-Kommandokanal ([`admin::AdminCommand`]), den der
//! Tick-Loop pro Tick non-blocking abarbeitet.
//!
//! v0.1.5.6 (Prompt 5.7): Cruise-Engine — [`ClientMessage::ToggleCruise`]
//! trägt den rohen Tasten-Zustand in die serverautoritative
//! Zustandsmaschine ([`crate::combat::CombatWorld::toggle_cruise`]);
//! während `Charging`/`Active` lehnt der Server Waffen/Bergbau mit
//! `CruiseActive` ab. Der Schub-Limit-Multiplikator
//! ([`crate::combat::CombatWorld::cruise_speed_multiplier`]) fließt in
//! Schritt 4b in [`step_ship_physics`]; die Phase läuft dem Client über
//! den [`ServerMessage::WorldSnapshot`] (`cruise_state`) zurück — ein
//! dediziertes Antwort-Paket gibt es bewusst nicht.
//!
//! v0.1.6.6 (Prompt 6.4a): Objekt-abgeleitete Grid-AOI — [`GridState`]
//! ([`crate::grid_state`]) ordnet jedem Schiff pro Tick ein
//! objekt-abgeleitetes Grid zu (Anker-Objekt + Hysterese, sonst
//! `deepspace`); der `WorldSnapshot`-Broadcast filtert darauf
//! grid-basiert (`grid_id` + [`is_visible_to`]), Zone/System bleiben
//! Sicht-Kontext der Payload.
//!
//! v0.1.6.27 (Prompt 6.8b): Der serverautoritative 4-Phasen-Warp ist
//! verdrahtet — [`ClientMessage`] `WarpToCommand`/`AlignToCommand`/
//! `CancelWarpCommand` starten/brechen pro Client eine
//! [`WarpRuntime`](crate::warp_runtime::WarpRuntime) ab (Registry im
//! Tick-Loop); während `Warping`/`Dropout` überschreibt die Runtime den
//! Flug (statt freier Physik), bucht der Gate-Pass die Eintrittskosten
//! über die CombatWorld ab und sendet `ServerMessage::WarpTelemetry`
//! (~5 Hz + Phasenwechsel). `WarpMode::Timed` ist der Produktions-
//! Default; `WarpToZone`/`ActivateStargate` bleiben der direkte
//! Zonen-Sprung.

use std::collections::HashMap;
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use glam::{DQuat, DVec3, Quat, Vec3};
use renet::{DefaultChannel, RenetServer, ServerEvent};
use renet_netcode::{NetcodeServerTransport, ServerAuthentication, ServerConfig};
use tracing::{debug, error, info, warn};

use ragespace_shared::{
    decode, encode, resolve_ship_collisions, step_ship_physics, validate_fitting, ClientMessage,
    EntityId, FlightInput, GameCatalog, ServerMessage, ShipPhysicsState, ShipTemplate, TargetRef,
    WarpTelemetryPhase, ZoneKind, DEEP_SPACE_GRID_ID, PROTOCOL_ID,
};

use ragespace_shared::locales::LocaleCatalog;

use crate::admin;
use crate::combat::{
    stargate_target_position, CombatWorld, ZoneLocation, DEFAULT_SYSTEM_ID, DEFAULT_ZONE_ID,
};
use crate::grid_state::{is_visible_to, GridState};
use crate::persistence::SharedStore;
use crate::warp_mode::WarpMode;
use crate::warp_runtime::{
    default_warp_profile, fnv1a64, position_seed, ranged_dropout_position, resolve_object_target,
    target_seed, validate_warp_range, SplitMix64, WarpAim, WarpRuntime, WarpRuntimePhase,
    WarpShipState,
};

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

/// v0.1.6.40 (Roadmap 6.8m): Inhalt der Kampfschaden-Welt beim
/// Server-Start (siehe [`ServerRunConfig::start_world`]). Ersetzt das
/// Boolean [`ServerRunConfig::default_asteroid_field`] (v0.1.6.24,
/// User-Bugliste 6). v0.1.6.47 (Roadmap 6.8s): Produktion startet
/// wieder `Empty` — die Stationswelt (Strukturen-Renderer, Andock-
/// Nav) trägt die visuellen Bezugspunkte; die Landmarken-Schale
/// bleibt als Option verfügbar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StartWorldContent {
    /// Leere Kampfschaden-Welt ([`CombatWorld::new`]) — kein Welt-Inhalt.
    #[default]
    Empty,
    /// Deterministisches Default-Asteroidenfeld (6 Platzhalter im
    /// 500-m-Ring, [`CombatWorld::with_default_asteroid_field`]) —
    /// Bestandsverhalten, das die Integrationstests pinnen.
    DefaultField,
    /// Motion-Cue-Landmarken ([`CombatWorld::with_start_landmarks`]):
    /// 12 Asteroiden in zwei Schalen (800 m / 3 km, 3D-verteilt) um den
    /// Nullort — Option seit v0.1.6.40 (Roadmap 6.8m): im schiff-
    /// zentrierten Frame (6.8i) strömen ihre relativierten Positionen
    /// beim Fliegen sichtbar vorbei. Produktion nutzt sie seit
    /// v0.1.6.47 (Roadmap 6.8s) nicht mehr als Default.
    Landmarks,
}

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
    /// v0.4.0 (Prompt 4.1): Game-Catalog für die serverautoritative
    /// Fitting-Validierung — [`validate_fitting`] schlägt jede belegte
    /// Modul-ID hier nach (Masse, Slot-Typ, Powergrid/CPU/Capacitor).
    /// Eigener Besitz, damit [`run`] unabhängig von `main` lebt.
    pub catalog: GameCatalog,
    /// v0.1.5.5 (Prompt 5.6): Lokalisierungstabellen (DE/EN-Basis +
    /// Mod-Overlays) für den Admin-Endpunkt `GET /api/locales/{lang}`
    /// (siehe [`crate::admin`]). Unveränderlicher Eigenbesitz als `Arc`
    /// (wie [`catalog`]), damit [`run`] unabhängig von `main` lebt; in
    /// `main` fail-fast aus `assets_data/locales/` + `mods/*/locales/`
    /// geladen (Mod-Reihenfolge wie der Spielkatalog).
    pub locales: Arc<LocaleCatalog>,
    /// v0.5.1 (Prompt 5.2): Geteilter SQLite-Store der Server-Welt
    /// (Spielerkonten: Credits/Inventar/letztes gültiges Fitting +
    /// Markt-Orders; siehe [`crate::persistence`]). Wird mit dem
    /// Tick-Loop geteilt (Connect: Konto anlegen + Fitting
    /// wiederherstellen; gültiges `UpdateFitting`: speichern) und mit
    /// den Admin-Handlern (Welt-Endpunkte in [`crate::admin`]).
    /// Produktion: Dateisystem-DB; Integrationstests: `":memory:"`.
    pub world_store: SharedStore,
    /// v0.1.6.0 (Prompt 6.0c.1): Wie der Server Warps abwickelt —
    /// [`WarpMode::Timed`] (Default seit v0.1.6.27: 4-Phasen-Warp-
    /// Sequenz mit Telemetrie + Energie-Abbuchung) oder
    /// [`WarpMode::Instant`] (Bestandsverhalten: sofortiger
    /// Positionswechsel). Quelle der Wahrheit ist die Env-Var
    /// `RAGESPACE_WARP_MODE` (siehe `main::load_config`);
    /// Integrationstests setzen den Modus explizit.
    pub warp_mode: WarpMode,
    /// v0.1.6.40 (Roadmap 6.8m): Welt-Inhalt beim Server-Start —
    /// [`StartWorldContent::Landmarks`] (Motion-Cue-Landmarken,
    /// Produktion), [`StartWorldContent::DefaultField`] (deterministisches
    /// 6er-Platzhalterfeld, von den Integrationstests gepinnt) oder
    /// [`StartWorldContent::Empty`] (leere Welt). Ersetzt das frühere
    /// Boolean `default_asteroid_field` (v0.1.6.24, User-Bugliste 6).
    pub start_world: StartWorldContent,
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
///    einsammeln, v0.4.0: UpdateFitting validieren, v0.4.1: Kampf-/
///    Bergbau-Befehle ausführen, v0.5.0: Warp-/Sprungtor-Befehle,
///    v0.1.6.27: Warp-Kommandos starten/brechen die Warp-Runtimes),
///    4b. v0.2.1: 6-DOF-Physik für alle aktiven Schiffe treiben
///    (Warping/Dropout-Schiffe überspringen — die Runtime steuert sie),
///    4b-bis. v0.1.6.27: Warp-Runtimes ticken (Flug-Überschreibung,
///    Energie-Abbuchung am Gate, ~5-Hz-Telemetrie),
///    4c. v0.4.1: Kampfschaden-Welt ticken (Capacitor-Aufladung,
///    Bergbau), zerstörte Schiffe aus der Physik entfernen,
///    4d. v0.2.2/v0.5.0: World-Snapshot (inkl. Asteroiden/Wracks)
///    zone-gefiltert pro Empfänger-Client broadcasten,
/// 5. `NetcodeServerTransport::send_packets` – gepufferte Pakete senden.
///
/// Danach Schlaf bis zur nächsten Tick-Deadline (drift-frei via
/// `Instant`-Deadline) – keine 100-%-CPU-Last.
pub fn run(cfg: ServerRunConfig) -> Result<(), Box<dyn std::error::Error>> {
    // v0.5.0 (Prompt 5.1): Fail-fast — Startsystem und Startzone der
    // Spieler müssen im Katalog (`assets_data/systems/*.ron`)
    // existieren, bevor der Server lauscht. Ohne sie fielen alle
    // Warp-/Sprungtor-Befehle ins Leere; der Fehler ist ein Start-
    // fehler, kein Laufzeitfehler.
    if cfg.catalog.system(DEFAULT_SYSTEM_ID).is_none() {
        return Err(std::io::Error::other(format!(
            "Startsystem '{DEFAULT_SYSTEM_ID}' fehlt im GameCatalog (assets_data/systems/)"
        ))
        .into());
    }
    if cfg.catalog.zone(DEFAULT_ZONE_ID).is_none() {
        return Err(std::io::Error::other(format!(
            "Startzone '{DEFAULT_ZONE_ID}' fehlt im GameCatalog (assets_data/systems/)"
        ))
        .into());
    }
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
    // v0.5.1 (Prompt 5.2): Geteilter SQLite-Store der Server-Welt —
    // wird mit dem Tick-Loop (Connect/UpdateFitting) und den
    // Admin-Handlern (Welt-Endpunkte `/api/world/*`) geteilt.
    let world_store = Arc::clone(&cfg.world_store);
    let admin_state = admin::new_shared_state();
    // v0.5.2 (Prompt 5.3): Live-Kommandokanal (Kick/Broadcast) — die
    // Admin-HTTP-Handler laufen in einem eigenen OS-Thread, der renet-
    // Server (`RenetServer`) aber nur im Tick-Loop unten; die Handler
    // reihen ihre Kommandos hier ein und der Tick-Loop arbeitet sie pro
    // Tick non-blocking ab (Schritt 0b).
    let (admin_command_tx, admin_command_rx) = mpsc::channel::<admin::AdminCommand>();
    let admin_handle = match cfg.admin_bind_addr {
        Some(bind_addr) => match admin::spawn(
            bind_addr,
            // v0.1.5.5 (Prompt 5.6): Abhängigkeiten als Struktur
            // gebündelt (Clippy `too_many_arguments`: 8/7) — gleiches
            // Muster wie `MessageContext` weiter unten.
            admin::AdminSpawnDeps {
                state: Arc::clone(&admin_state),
                world_store: Arc::clone(&world_store),
                catalog: Arc::new(cfg.catalog.clone()),
                locales: Arc::clone(&cfg.locales),
                admin_command_tx,
                shutdown_flag: cfg.shutdown_flag.clone(),
                bound_addr_tx: cfg.bound_admin_addr_tx.clone(),
            },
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
        // v0.1.6.0 (Prompt 6.0c.1): Aktiver Warp-Modus (Env
        // `RAGESPACE_WARP_MODE`, Default `Timed` seit v0.1.6.27).
        warp_mode = ?cfg.warp_mode,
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
    // v0.4.0 (Prompt 4.1): Effektive Schiffsvorlage pro Client (anfangs
    // eine Kopie des Startschiffs; bei gültigem `UpdateFitting` wird
    // `mass_kg` auf die Effective-Masse gesetzt).
    let mut ship_templates: HashMap<u64, ShipTemplate> = HashMap::new();
    // v0.1.6.27 (Prompt 6.8b): Warp-Runtimes pro Client (Registry der
    // 4-Phasen-State-Maschine). Befüllt vom Warp-Command-Handler (nur
    // `WarpMode::Timed`), pro Tick geticktet (Schritt 4b-bis) und bei
    // Disconnect/Zerstörung/Abschluss wieder entfernt.
    let mut warp_runtimes: HashMap<u64, WarpRuntime> = HashMap::new();
    // v0.4.1 (Prompt 4.2): Serverautoritative Kampfschaden-Welt —
    // HP-Kaskade (Schild -> Panzerung -> Rumpf) und Wrack-/Loot-
    // Container. Die Damage-Autorität ist ausschließlich `apply_damage`
    // (ragespace_shared::combat). v0.1.6.47 (Roadmap 6.8s): Der Welt-
    // Inhalt kommt aus `cfg.start_world` — Produktion startet `Empty`
    // (die Stationswelt trägt die Bezugspunkte), die
    // Integrationstests pinnen `StartWorldContent::DefaultField`
    // (Bestandsverhalten) ein.
    let mut combat = match cfg.start_world {
        StartWorldContent::Empty => CombatWorld::new(),
        StartWorldContent::DefaultField => CombatWorld::with_default_asteroid_field(&cfg.catalog),
        StartWorldContent::Landmarks => CombatWorld::with_start_landmarks(&cfg.catalog),
    };
    info!(
        asteroids = combat.asteroid_count(),
        systems = cfg.catalog.system_count(),
        // Zonen-/Sprungtor-Gesamtzahl über die System-Maps summiert
        // (der Katalog führt keine separaten Count-Zugriffe).
        zones = cfg
            .catalog
            .systems
            .values()
            .map(|s| s.zones.len())
            .sum::<usize>(),
        stargates = cfg
            .catalog
            .systems
            .values()
            .map(|s| s.stargates.len())
            .sum::<usize>(),
        start_zone = DEFAULT_ZONE_ID,
        "Kampfschaden-Welt gestartet"
    );

    // v0.1.6.6 (Prompt 6.4a): Objekt-abgeleitete Grid-AOI — pro Tick
    // wird jedes Schiff einem objekt-abgeleiteten Grid zugeordnet
    // (Anker + Hysterese, sonst DeepSpace); der Snapshot-Broadcast
    // (4d) filtert damit grid-basiert statt zoniert.
    let mut grid_state = GridState::new();

    loop {
        // 0) Shutdown-Signal (Integrationstests, Schritt 1.3): sauber vor dem
        //    naechsten Tick beenden.
        if let Some(flag) = &cfg.shutdown_flag {
            if flag.load(Ordering::Relaxed) {
                info!("Shutdown-Signal empfangen – fahre sauber herunter");
                break;
            }
        }

        // 0b) v0.5.2 (Prompt 5.3): Admin-Live-Kommandos abarbeiten
        //     (Kick/Broadcast aus den HTTP-Handlern; non-blocking — der
        //     Tick-Loop wartet nie auf den Admin-Thread).
        while let Ok(command) = admin_command_rx.try_recv() {
            match command {
                admin::AdminCommand::Kick { client_id } => {
                    info!(
                        client_id,
                        "Kick über Admin-API ausgeführt – Client getrennt"
                    );
                    server.disconnect(client_id);
                }
                admin::AdminCommand::Broadcast { message } => {
                    broadcast_admin_message(&mut server, &message);
                }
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
                    // Ruhezustand (keine Bewegung) zugewiesen.
                    // v0.4.0: dazu die effektive Vorlage (Kopie) — bei
                    // gültigem `UpdateFitting` wird deren `mass_kg` auf
                    // die Effective-Masse gesetzt.
                    let mut state = ShipPhysicsState::new();
                    // v0.1.6.42 (Roadmap 6.8o): Spawn-Versatz — die
                    // Startwelt verankert Schiff UND Landmarken bei
                    // `start_world::spawn_position_m` (~3 km neben der
                    // Raumstation); ohne Stations-Anker (Test-Kataloge,
                    // leeres Feld) bleibt der Nullort. v0.1.6.47
                    // (Roadmap 6.8s): Auch die `Empty`-Startwelt verankert
                    // am Station-Anker — das Schiff startet unabhängig vom
                    // Welt-Inhalt neben der Raumstation.
                    if matches!(
                        cfg.start_world,
                        StartWorldContent::Empty | StartWorldContent::Landmarks
                    ) {
                        if let Some(spawn_m) = crate::start_world::spawn_position_m(&cfg.catalog) {
                            state.position = spawn_m;
                        }
                    }
                    ship_states.insert(client_id, state);
                    ship_templates.insert(client_id, cfg.initial_ship.clone());
                    pending_flight_inputs.remove(&client_id);
                    // v0.4.1: Kampfschaden-Welt — volle HP aus der
                    // Startschiff-Vorlage (Schild/Panzerung/Rumpf).
                    combat.ensure_ship(client_id, &cfg.initial_ship);
                    info!(client_id, ship = %cfg.initial_ship.id, "Client verbunden");
                    // v0.5.1 (Prompt 5.2): Spielerkonto idempotent anlegen
                    // und das letzte gültige Fitting wiederherstellen.
                    restore_player_account(
                        &world_store,
                        client_id,
                        &cfg.initial_ship,
                        &cfg.catalog,
                        &mut ship_templates,
                        &mut combat,
                    );
                }
                ServerEvent::ClientDisconnected { client_id, reason } => {
                    ship_states.remove(&client_id);
                    ship_templates.remove(&client_id);
                    pending_flight_inputs.remove(&client_id);
                    // v0.1.6.27 (Prompt 6.8b): Laufende Warps verwerfen.
                    warp_runtimes.remove(&client_id);
                    // v0.4.1: Kampfschaden-Zustand mitsamt Lock/Bergbau
                    // verwerfen (Wracks bleiben als Welt-Objekte stehen).
                    combat.remove_ship(client_id);
                    // v0.1.6.6 (Prompt 6.4a): Grid-Zuordnung verwerfen.
                    grid_state.remove(client_id);
                    info!(client_id, ?reason, "Client getrennt");
                }
            }
        }

        // 4) Applikations-Nachrichten: Ping -> Pong (sofort, im selben Tick),
        //    FlightInput einsammeln (Anwendung in Schritt 4b), v0.4.0:
        //    UpdateFitting validieren, v0.4.1: Kampf-/Bergbau-Befehle
        //    (LockTarget/FireWeapons/StartMining/StopMining), v0.5.0:
        //    Warp-/Sprungtor-Befehle (WarpToZone/ActivateStargate) und
        //    v0.1.5.6: Cruise-Tasten-Zustand (ToggleCruise) serverautoritär
        //    ausführen — Antwort (außer FlightInput/ToggleCruise) jeweils
        //    sofort im selben Tick.
        let positions = world_positions(&ship_states);
        {
            let mut ctx = MessageContext {
                pending_flight_inputs: &mut pending_flight_inputs,
                catalog: &cfg.catalog,
                base_ship: &cfg.initial_ship,
                ship_templates: &mut ship_templates,
                combat: &mut combat,
                world_store: &world_store,
                ship_states: &mut ship_states,
                warp_runtimes: &mut warp_runtimes,
                warp_mode: cfg.warp_mode,
                // v0.1.6.50: Tick-Zähler (Drop-out-Seed-Basis).
                tick,
            };
            handle_client_messages(&mut server, &positions, &mut ctx);
        }

        // 4b) v0.2.1: 6-DOF-Physik für alle aktiven Schiffe — fester Tick-
        //     Schritt; auch ohne neue Nachricht wirkt der Trägheitsdämpfer.
        step_all_ship_physics(
            &mut ship_states,
            &mut pending_flight_inputs,
            &ship_templates,
            &cfg.initial_ship,
            &combat,
            &warp_runtimes,
            TICK_DURATION.as_secs_f32(),
        );

        // 4b-bis) v0.1.6.27 (Prompt 6.8b): Warp-Runtimes ticken — der
        //         Handler legt sie nur im `WarpMode::Timed` an (im
        //         Instant-Modus ist die Registry leer, der Loop ein
        //         No-op). Pro Tick: Flug-Position/-Geschwindigkeit aus
        //         dem WarpPlan auf die Physik überschreiben (die freie
        //         Physik wurde in 4b übersprungen), Gate-Pass-Energie
        //         über die CombatWorld abbuchen und die Telemetrie
        //         (~5 Hz + Phasenwechsel) an den Besitz-Client senden.
        //         Abgeschlossene Warps werden verworfen (End-Telemetrie:
        //         `Done`); scheitert die Energie-Buchung, wird der Warp
        //         abgebrochen (`Idle`).
        //         v0.1.6.33 (Prompt 6.8g): Im Aligning steuert der
        //         Server-Autopilot den Flug (Bug-Drehung zum Ziel + Schub
        //         zur Gate-Geschwindigkeit); die outcome-Rotation wird pro
        //         Tick zurueck in den Physik-Zustand geschrieben.
        let now_s = tick as f64 / f64::from(TICK_HZ);
        let mut finished_warps: Vec<u64> = Vec::new();
        for (client_id, runtime) in warp_runtimes.iter_mut() {
            // Physik-Zustand fehlt (Schiff zerstört/getrennt): Runtime
            // defensiv verwerfen.
            let ship = match ship_states.get(client_id) {
                Some(state) => WarpShipState {
                    position_m: state.position,
                    velocity_mps: DVec3::from(state.velocity),
                    forward: DVec3::from(state.rotation * Vec3::NEG_Z),
                    // v0.1.6.33 (Prompt 6.8g): Der Align-Autopilot braucht die
                    // aktuelle Bug-Ausrichtung; die Warp-Runtime rechnet in
                    // f64 (Zwei-Ebenen-Regel).
                    rotation: DQuat::from_xyzw(
                        state.rotation.x as f64,
                        state.rotation.y as f64,
                        state.rotation.z as f64,
                        state.rotation.w as f64,
                    ),
                },
                None => {
                    finished_warps.push(*client_id);
                    continue;
                }
            };
            let outcome = runtime.tick(&ship, now_s);
            // Flug-Überschreibung: Warping/Dropout steuert den Flug
            // deterministisch aus dem Plan. Position ist seit v0.1.6.42
            // (Roadmap 6.8o) direkt f64 — keine Konversion mehr.
            if let (Some(position_m), Some(state)) =
                (outcome.position_m, ship_states.get_mut(client_id))
            {
                state.position = position_m;
            }
            if let (Some(velocity_mps), Some(state)) =
                (outcome.velocity_mps, ship_states.get_mut(client_id))
            {
                state.velocity = Vec3::new(
                    velocity_mps.x as f32,
                    velocity_mps.y as f32,
                    velocity_mps.z as f32,
                );
            }
            // v0.1.6.33 (Prompt 6.8g): Der Align-Autopilot hat den Bug zum
            // Ansteuerungsvektor gedreht — die neue Rotation zurueck in den
            // Physik-Zustand (f64 -> f32, Zwei-Ebenen-Regel). Der naechste
            // Tick leitet `forward` daraus ab (WarpShipState oben).
            if let (Some(rotation), Some(state)) =
                (outcome.rotation, ship_states.get_mut(client_id))
            {
                state.rotation = Quat::from_xyzw(
                    rotation.x as f32,
                    rotation.y as f32,
                    rotation.z as f32,
                    rotation.w as f32,
                );
            }
            // Gate-Pass: Eintrittskosten abbuchen (alles-oder-nichts).
            // Scheitert die Buchung (Capacitor inzwischen leer), wird der
            // Warp abgebrochen und dem Client `Idle` gemeldet (
            // zuverlässig — ein verlorenes Endpaket würde die Client-HUD
            // in der Warp-Phase gefangen halten).
            let mut aborted = false;
            if let Some(charge_gj) = outcome.charge_gj {
                if !combat.spend_capacitor_gj(*client_id, charge_gj as f32) {
                    warn!(
                        client_id,
                        charge_gj, "Warp-Abbruch: Capacitor reicht nicht mehr für den Gate-Pass"
                    );
                    runtime.cancel();
                    aborted = true;
                }
            }
            if aborted {
                send_warp_telemetry(
                    &mut server,
                    *client_id,
                    &ServerMessage::WarpTelemetry {
                        phase: WarpTelemetryPhase::Idle,
                        speed_mps: 0.0,
                        remaining_m: 0.0,
                        progress: 0.0,
                    },
                    true,
                );
            } else if let Some(snapshot) = outcome.telemetry {
                send_warp_telemetry(
                    &mut server,
                    *client_id,
                    &ServerMessage::WarpTelemetry {
                        phase: snapshot.phase,
                        speed_mps: snapshot.speed_mps,
                        remaining_m: snapshot.remaining_m,
                        progress: snapshot.progress,
                    },
                    false,
                );
            }
            if outcome.finished {
                // End-Telemetrie (`Done`) senden und die Runtime verwerfen.
                send_warp_telemetry(
                    &mut server,
                    *client_id,
                    &ServerMessage::WarpTelemetry {
                        phase: WarpTelemetryPhase::Done,
                        speed_mps: 0.0,
                        remaining_m: 0.0,
                        progress: 1.0,
                    },
                    true,
                );
                finished_warps.push(*client_id);
            }
        }
        for client_id in finished_warps {
            warp_runtimes.remove(&client_id);
        }

        // 4b-ter) v0.1.6.47 (Roadmap 6.8s): Kollision Schiff ↔
        //         Welt-Objekt — das Schiff ist eine Kugel, die Objekte
        //         tragen ihre Standoff-Radien (dieselbe Exklusions-
        //         Geometrie wie Warp-Dropout und Grid-Annäherung;
        //         Sterne sind bewusst keine Hindernisse — siehe
        //         `resolve_ship_collisions`). Push-out/Slide werden
        //         direkt in den Physik-Zustand geschrieben; der Schaden
        //         geht in die Kampfschaden-Welt (Zerstörung → Wrack +
        //         Entfernung über die 4c-Drain). Gewarpte Schiffe werden
        //         übersprungen: ihr Flug wird deterministisch aus dem
        //         Plan gesteuert und der Dropout setzt das Schiff
        //         außerhalb der Exklusionszone ab. Die Objekt-Liste wird
        //         direkt aus dem Katalog geborrt (kein Klonen; das
        //         System kommt aus der Zone des Schiffs, wie die Grid-
        //         Auflösung).
        for (client_id, state) in ship_states.iter_mut() {
            if warp_runtimes.contains_key(client_id) {
                continue;
            }
            // v0.1.6.51 (Roadmap 6.9b): gecloakte Schiffe kollidieren
            // nicht — kein Bump/Push-out und kein Kollisionsschaden (EVE:
            // gate-getarnte Schiffe sind unverwundbar). WHY skip VOR
            // `resolve_ship_collisions`: sonst wird das Schiff noch
            // weggedrueckt, obwohl es unverwundbar sein soll.
            if combat.is_cloaked(*client_id) {
                continue;
            }
            let Some(system_id) = combat
                .ship_zone(*client_id)
                .map(|zone| zone.system_id.clone())
            else {
                continue;
            };
            let Some(system) = cfg.catalog.system(&system_id) else {
                continue;
            };
            let mut velocity = state.velocity;
            let events =
                resolve_ship_collisions(&mut state.position, &mut velocity, &system.space_objects);
            state.velocity = velocity;
            let damage: f32 = events.iter().map(|event| event.damage).sum();
            if damage > 0.0 {
                combat.apply_collision_damage(*client_id, damage, state.position, &cfg.catalog);
                info!(
                    client_id,
                    damage, "Kollision mit Welt-Objekt – Kampfschaden angewendet"
                );
            }
        }

        // 4c) v0.4.1 (Prompt 4.2): Kampfschaden-Welt ticken —
        //     Capacitor-Aufladung, Bergbau-Schaden, erschöpfte
        //     Asteroiden -> Erz-Container. Zerstörte Schiffe verlassen
        //     Physik- und Vorlagen-Zustand (das Wrack bleibt als
        //     Welt-Objekt in der Kampfschaden-Welt stehen).
        let tick_report = combat.tick(TICK_DURATION.as_secs_f32(), &positions, &cfg.catalog);
        for destroyed_id in combat.take_destroyed_ships() {
            ship_states.remove(&destroyed_id);
            ship_templates.remove(&destroyed_id);
            pending_flight_inputs.remove(&destroyed_id);
            // v0.1.6.27 (Prompt 6.8b): Laufende Warps verwerfen.
            warp_runtimes.remove(&destroyed_id);
            info!(
                entity_id = destroyed_id,
                "Schiff zerstört – Wrack als Welt-Objekt stehen lassen"
            );
        }
        if !tick_report.depleted_asteroids.is_empty() || tick_report.wrecks_spawned > 0 {
            info!(
                depleted_asteroids = ?tick_report.depleted_asteroids,
                wrecks_spawned = tick_report.wrecks_spawned,
                "Kampfschaden-Tick: Asteroiden erschöpft, Wracks/Container gespawnt"
            );
        }

        // 4c-bis) v0.1.6.6 (Prompt 6.4a): Objekt-abgeleitete Grid-AOI —
        //         jedes Schiff in sein Anker-Grid (Hysterese) oder
        //         DeepSpace zuordnen; der Snapshot-Filter (4d) nutzt
        //         diese Zuordnung. Zerstoere/getrennte Clients werden
        //         per Retention verworfen.
        grid_state.update_tick(&ship_states, &combat, &cfg.catalog);

        // 4d) v0.2.2/v0.4.1: Welt-Zustand aller aktiven Schiffe (inkl.
        //     HP-Kaskade), Asteroiden und Wracks als Snapshot an alle
        //     Clients broadcasten (Server-Autorität; der Client rendert
        //     ausschließlich diesen Zustand).
        broadcast_world_snapshot(
            &mut server,
            &combat,
            &grid_state,
            &ship_states,
            &cfg.initial_ship,
            tick,
        );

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

            // v0.5.2 (Prompt 5.3): Live-Client-Liste für `GET /api/players`
            // (Admin-Dashboard) — pro Tick neu aus renet-Server- und
            // Kampfschaden-Welt-Sicht gebaut (Write-Lock nur für wenige
            // Feld-Zuweisungen, wie die Telemetrie oben).
            let live_clients: Vec<admin::LiveClientInfo> = server
                .clients_id()
                .into_iter()
                .map(|client_id| {
                    // Sicht-Zone wie beim Snapshot-Broadcast: Fallback =
                    // Startzone (Client noch nicht als Schiff registriert).
                    let zone = combat
                        .ship_zone(client_id)
                        .cloned()
                        .unwrap_or_else(ZoneLocation::start_zone);
                    admin::LiveClientInfo {
                        client_id,
                        ship_template_id: ship_templates
                            .get(&client_id)
                            .map(|template| template.id.clone()),
                        system_id: zone.system_id,
                        zone_id: zone.zone_id,
                    }
                })
                .collect();

            let mut state = admin_state
                .write()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            state.total_ticks = tick;
            state.actual_tick_hz = actual_tick_hz;
            state.connected_clients = server.clients_id().len();
            state.live_clients = live_clients;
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

/// v0.5.1 (Prompt 5.2): Legt beim Client-Connect das Spielerkonto
/// idempotent an und stellt das letzte gültige Fitting wieder her
/// (Effective-Masse der Vorlage + Kampfschaden-Welt). Fehler der
/// Persistenz-Schicht oder ein ungültiges gespeichertes Fitting sind
/// nicht fatal: das Startschiff bleibt dann unverändert aktiv
/// (nur `warn!`-/`error!`-Log).
fn restore_player_account(
    world_store: &SharedStore,
    client_id: u64,
    base_ship: &ShipTemplate,
    catalog: &GameCatalog,
    ship_templates: &mut HashMap<u64, ShipTemplate>,
    combat: &mut CombatWorld,
) {
    let record = match world_store.ensure_player(client_id as i64) {
        Ok(record) => record,
        Err(err) => {
            warn!(client_id, %err, "Spielerkonto konnte nicht angelegt werden");
            return;
        }
    };
    let Some(fitting) = record.fitting else {
        // Nie ein gültiges Fitting gespeichert — Startschiff bleibt.
        return;
    };
    match validate_fitting(base_ship, &fitting, catalog) {
        Ok(stats) => {
            if let Some(template) = ship_templates.get_mut(&client_id) {
                template.mass_kg = stats.mass_kg;
            }
            combat.set_fitting(client_id, fitting);
            info!(client_id, "Gespeichertes Fitting wiederhergestellt");
        }
        Err(err) => {
            warn!(
                client_id,
                %err,
                "Gespeichertes Fitting ist ungültig – Startschiff bleibt aktiv"
            );
        }
    }
}

/// v0.4.1 (Prompt 4.2): Gebündelter mutabler Kontext für die
/// Nachrichten-Verarbeitung.
///
/// Mit der neuen [`CombatWorld`] würden [`handle_client_messages`] und
/// [`handle_raw_message`] das clippy-Schwella für `too_many_arguments`
/// überschreiten; die Struktur bündelt den mutablen Tick-Zustand
/// (Flight-Inputs, effektive Vorlagen, Kampfschaden-Welt) plus den
/// read-only Fitting-Kontext (Katalog, Basis-Schiff).
struct MessageContext<'a> {
    /// Neuester, noch nicht angewandter `FlightInput` pro Client
    /// (letzter Wert gewinnt).
    pending_flight_inputs: &'a mut HashMap<u64, FlightInput>,
    /// v0.5.0 (Prompt 5.1): 6-DOF-Physik-Zustand pro Client — nach
    /// einem erfolgreichen Warp wird der Zustand auf den Zonen-Ursprung
    /// (Ruhe) zurückgesetzt; v0.1.6.50 (Roadmap 6.9a): ein
    /// Sprungtor-Sprung setzt das Schiff deterministisch ~12 km ans
    /// **Ziel**-Tor statt an den Zonen-Ursprung (siehe
    /// `stargate_spawn_state`).
    ship_states: &'a mut HashMap<u64, ShipPhysicsState>,
    /// Modul-Katalog (Waffen-/Bergbau-Laser-Nachschlag, Fitting-
    /// Validierung).
    catalog: &'a GameCatalog,
    /// Basis-Schiff-Vorlage (Slot-/Ressourcen-Limits für
    /// `validate_fitting`).
    base_ship: &'a ShipTemplate,
    /// Effektive Vorlagen pro Client (Effective-Masse nach gültigem
    /// `UpdateFitting`).
    ship_templates: &'a mut HashMap<u64, ShipTemplate>,
    /// v0.4.1: serverautoritative Kampfschaden-Welt (HP-Kaskade,
    /// Ziel-Locks, Bergbau, Wracks).
    combat: &'a mut CombatWorld,
    /// v0.5.1 (Prompt 5.2): SQLite-Store der Server-Welt — jedes
    /// gültige `UpdateFitting` wird auf dem Spielerkonto gespeichert.
    world_store: &'a SharedStore,
    /// v0.1.6.27 (Prompt 6.8b): Warp-Runtimes pro Client (Registry der
    /// 4-Phasen-State-Maschine); `WarpToCommand`/`AlignToCommand`
    /// starten, `CancelWarpCommand` bricht ab (nur im `Timed`-Modus).
    warp_runtimes: &'a mut HashMap<u64, WarpRuntime>,
    /// v0.1.6.27 (Prompt 6.8b): Aktiver Warp-Modus (Kopie — [`WarpMode`]
    /// ist `Copy`); der Kommando-Handler verzweigt danach zwischen der
    /// 4-Phasen-Runtime und dem Sofort-Sprung (Bestandsverhalten).
    warp_mode: WarpMode,
    /// v0.1.6.50 (Roadmap 6.9a): Aktueller Server-Tick-Zähler (Kopie) —
    /// Basis des deterministischen Sprungtor-Drop-out-Seeds
    /// (`stargate_dropout_seed`, 2-Sekunden-Bucket `tick / 60`).
    tick: u64,
}

/// v0.4.1 (Prompt 4.2): Baut die Positions-Map (Entity-ID ->
/// Welt-Koordinaten) für die Reichweiten-Prüfung in
/// [`CombatWorld::fire_weapons`], [`CombatWorld::start_mining`] und
/// [`CombatWorld::tick`]. Pro Tick genau einmal (vor Schritt 4)
/// erzeugt — Reichweiten-Prüfungen nutzen die Lagen zum Tick-Start.
fn world_positions(ship_states: &HashMap<EntityId, ShipPhysicsState>) -> HashMap<EntityId, DVec3> {
    ship_states
        .iter()
        .map(|(entity_id, state)| (*entity_id, state.position))
        .collect()
}

/// v0.1.6.50 (Roadmap 6.9a): Exakte Drop-out-Distanz eines Sprungtor-
/// Wechsels in Metern (f64-Weltkoordinaten). Nur die *Richtung* des
/// Drop-out-Punkts variiert deterministisch (pro 2-Sekunden-Bucket),
/// die Distanz zum **Ziel**-Tor ist fix.
const STARGATE_DROPOUT_DISTANCE_M: f64 = 12_000.0;

/// v0.1.6.50 (Roadmap 6.9a): Deterministischer Seed für die Drop-out-
/// Richtung eines Sprungtor-Sprungs — FNV-1a-64 über `(entity_id,
/// gate_id, tick / 60)`. Der 2-Sekunden-Bucket (`tick / 60` bei 30 Hz)
/// hält die Richtung pro Bucket stabil, variiert aber über Schiffe und
/// Sprünge hinweg reproduzierbar (kein `rand`, keine Uhr-Zeit — rein
/// deterministisch über Server/Client und Lade-Grenzen).
fn stargate_dropout_seed(entity_id: u64, gate_id: &str, tick: u64) -> u64 {
    let mut bytes = Vec::with_capacity(16 + gate_id.len());
    bytes.extend_from_slice(&entity_id.to_le_bytes());
    bytes.extend_from_slice(gate_id.as_bytes());
    bytes.extend_from_slice(&(tick / 60).to_le_bytes());
    fnv1a64(&bytes)
}

/// v0.1.6.50 (Roadmap 6.9a): Spawn-Zustand eines Schiffes nach einem
/// Sprungtor-Wechsel — deterministisch am **Ziel**-Tor (Zwilling des
/// gesprungenen Tors), exakt [`STARGATE_DROPOUT_DISTANCE_M`] entfernt.
///
/// Die Richtung streut gleichmäßig über die **volle Kugel** (Seed aus
/// [`stargate_dropout_seed`]); die Schiffsnase (lokal `-Z`, siehe
/// [`ShipPhysicsState::rotation`] = `Quat::IDENTITY` → Bug zeigt `-Z`)
/// zeigt dabei direkt auf das Ziel-Tor, Geschwindigkeit und
/// Winkelgeschwindigkeit sind null. Reine Funktion von
/// `(entity_id, gate_id, tick, target_gate_pos_m)` — reproduzierbar,
/// kein `rand`.
fn stargate_spawn_state(
    entity_id: u64,
    gate_id: &str,
    tick: u64,
    target_gate_pos_m: DVec3,
) -> ShipPhysicsState {
    let mut rng = SplitMix64::new(stargate_dropout_seed(entity_id, gate_id, tick));
    // Gleichmaessige Richtung auf der vollen Einheitskugel:
    // z ~ U[-1, 1], phi ~ U[0, 2pi) (Muster wie `ranged_dropout_position`).
    let z = 2.0 * rng.next_f64() - 1.0;
    let phi = std::f64::consts::TAU * rng.next_f64();
    let sin_theta = (1.0 - z * z).max(0.0).sqrt();
    let dir = DVec3::new(sin_theta * phi.cos(), sin_theta * phi.sin(), z);
    let position = target_gate_pos_m + dir * STARGATE_DROPOUT_DISTANCE_M;

    // Bug (lokal -Z) soll zum Ziel-Tor zeigen: Vorwärts-Vektor ist
    // `target - position`. Minimal-invasive Drehung von `-Z` auf den
    // Ziel-Vektor via Achse-Winkel (glam 0.29 hat kein `Quat::between`);
    // die Degenerationen (parallel/antiparallel) werden abgefangen, damit
    // nie ein NaN-/Null-Quaternion entsteht.
    let to_gate = (target_gate_pos_m - position).normalize().as_vec3();
    let forward = Vec3::NEG_Z;
    let cos = forward.dot(to_gate).clamp(-1.0, 1.0);
    let rotation = if cos > 0.999_9 {
        Quat::IDENTITY
    } else if cos < -0.999_9 {
        // Exakt entgegengesetzt: 180° um die Y-Achse (stabile Achse).
        Quat::from_axis_angle(Vec3::Y, std::f32::consts::PI)
    } else {
        Quat::from_axis_angle(forward.cross(to_gate).normalize(), cos.acos())
    };

    ShipPhysicsState {
        position,
        velocity: Vec3::ZERO,
        rotation,
        angular_velocity: Vec3::ZERO,
    }
}

/// v0.4.1 (Prompt 4.2): Codiert ein [`ServerMessage::CombatResult`]
/// und sendet es an den Client auf dem zuverlässig sortierten Channel —
/// zustandsbehaftend: genau eine Antwort pro Anfrage (gleiches Muster
/// wie `FittingResult`).
fn send_combat_result(server: &mut RenetServer, client_id: u64, result: &ServerMessage) {
    match encode(result) {
        Ok(bytes) => {
            server.send_message(client_id, DefaultChannel::ReliableOrdered, bytes);
        }
        Err(err) => {
            error!(client_id, %err, "CombatResult konnte nicht codiert werden");
        }
    }
}

/// v0.5.0 (Prompt 5.1): Codiert ein [`ServerMessage::WarpResult`] und
/// sendet es an den Client auf dem zuverlässig sortierten Channel —
/// zustandsbehaftet: genau eine Antwort pro Warp-/Sprungtor-Anfrage
/// (gleiches Muster wie [`send_combat_result`]).
fn send_warp_result(server: &mut RenetServer, client_id: u64, result: &ServerMessage) {
    match encode(result) {
        Ok(bytes) => {
            server.send_message(client_id, DefaultChannel::ReliableOrdered, bytes);
        }
        Err(err) => {
            error!(client_id, %err, "WarpResult konnte nicht codiert werden");
        }
    }
}

/// v0.1.6.27 (Prompt 6.8b): Codiert eine [`ServerMessage::WarpTelemetry`]
/// und sendet sie an den Client. Routine-Telemetrie (~5 Hz) läuft
/// unzuverlässig ungeordnet — eine zustandsbehaftete Momentaufnahme, ein
/// verlorenes Paket wird vom nächsten überholt (gleiches Muster wie der
/// `WorldSnapshot`-Broadcast, aber gerichtet). End-Zustände (`Done`/
/// `Idle` nach Abbruch) laufen zuverlässig sortiert: ein verlorenes
/// Endpaket würde die Client-HUD in der Warp-Phase gefangen halten.
fn send_warp_telemetry(
    server: &mut RenetServer,
    client_id: u64,
    telemetry: &ServerMessage,
    reliable: bool,
) {
    let channel = if reliable {
        DefaultChannel::ReliableOrdered
    } else {
        DefaultChannel::Unreliable
    };
    match encode(telemetry) {
        Ok(bytes) => {
            server.send_message(client_id, channel, bytes);
        }
        Err(err) => {
            error!(client_id, %err, "WarpTelemetry konnte nicht codiert werden");
        }
    }
}

/// v0.5.2 (Prompt 5.3): Codiert ein [`ServerMessage::HangarResult`] und
/// sendet es an den Client auf dem zuverlässig sortierten Channel —
/// zustandsbehaftet: genau eine Antwort pro Hangar-Transfer (gleiches
/// Muster wie [`send_warp_result`]).
fn send_hangar_result(server: &mut RenetServer, client_id: u64, result: &ServerMessage) {
    match encode(result) {
        Ok(bytes) => {
            server.send_message(client_id, DefaultChannel::ReliableOrdered, bytes);
        }
        Err(err) => {
            error!(client_id, %err, "HangarResult konnte nicht codiert werden");
        }
    }
}

/// v0.5.2 (Prompt 5.3): Codiert einen Admin-Broadcast
/// ([`ServerMessage::Broadcast`]) **einmal** und sendet ihn an alle
/// verbundenen Clients (zuverlässig sortiert — ein Broadcast soll nicht
/// verloren gehen; gleiches Sende-Muster wie die Ergebnis-Antworten).
fn broadcast_admin_message(server: &mut RenetServer, message: &str) {
    let broadcast = ServerMessage::Broadcast {
        message: message.to_string(),
    };
    let bytes = match encode(&broadcast) {
        Ok(bytes) => bytes,
        Err(err) => {
            error!(%err, "Admin-Broadcast konnte nicht codiert werden");
            return;
        }
    };
    let client_ids = server.clients_id();
    let count = client_ids.len();
    for client_id in client_ids {
        server.send_message(client_id, DefaultChannel::ReliableOrdered, bytes.clone());
    }
    info!(clients = count, "Admin-Broadcast an alle Clients gesendet");
}

/// v0.5.2 (Prompt 5.3): Masse pro Einheit eines Cargo-Items (kg) für
/// die Frachtraum-Prüfung bei Hangar-Transfers.
//
/// Bewusst kleine Platzhalter-Tabelle, bis ein Item-Katalog mit Massen
/// existiert (Prompt 5.4): unbekannte Item-IDs zählen 0 kg — der
/// Transfer bleibt dann rein mengenbasiert möglich (kein
/// Frachtraum-Verbrauch), statt ihn hart abzulehnen.
fn item_unit_mass_kg(item_id: &str) -> f32 {
    match item_id {
        "ore" => 50.0,
        _ => 0.0,
    }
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
/// v0.4.0 (Prompt 4.1): `ClientMessage::UpdateFitting` wird mit
/// [`validate_fitting`] gegen das Basis-Schiff + den Katalog validiert;
/// bei Erfolg setzt die effektive Vorlage `mass_kg = Effective-Masse`,
/// und das `ServerMessage::FittingResult` geht zuverlässig sortiert
/// zurück.
///
/// v0.4.1 (Prompt 4.2): Die Kampf-/Bergbau-Befehle `LockTarget`,
/// `FireWeapons`, `StartMining` und `StopMining` werden serverautoritär
/// gegen die [`CombatWorld`] geprüft; der mutable Zustand (Flight-
/// Inputs, Vorlagen, Kampfschaden-Welt) wird als [`MessageContext`]
/// mitgegeben, `positions` als Read-Only-Rechnungsgrundlage.
///
/// v0.5.0 (Prompt 5.1): `WarpToZone` und `ActivateStargate` werden
/// ebenfalls serverautoritär gegen [`CombatWorld`] + [`GameCatalog`]
/// geprüft und mit `ServerMessage::WarpResult` beantwortet.
///
/// Hinweis: `DefaultChannel` ist nicht `Copy`, daher prüft jeder Channel
/// eine eigene Schleife mit frischem Enum-Wert.
fn handle_client_messages(
    server: &mut RenetServer,
    positions: &HashMap<EntityId, DVec3>,
    ctx: &mut MessageContext<'_>,
) {
    for client_id in server.clients_id() {
        while let Some(raw) = server.receive_message(client_id, DefaultChannel::Unreliable) {
            handle_raw_message(server, client_id, &raw, positions, ctx);
        }
        while let Some(raw) = server.receive_message(client_id, DefaultChannel::ReliableOrdered) {
            handle_raw_message(server, client_id, &raw, positions, ctx);
        }
    }
}

/// Decodiert eine einzelne Rohe Nachricht und verarbeitet sie.
///
/// Der `match` ist bewusst ohne `_`-Zweig exhaustiv: Sobald
/// `ClientMessage` weitere Varianten erhält, erzwingt der Compiler hier
/// die Behandlung (kein stilles Verwerfen unbekannter Nachrichten).
///
/// v0.4.0 (Prompt 4.1): Der `UpdateFitting`-Zweig validiert strikt
/// serverautoritär gegen das Basis-Schiff + den Katalog und antwortet
/// mit `ServerMessage::FittingResult` auf dem zuverlässig sortierten
/// Channel.
///
/// v0.4.1 (Prompt 4.2): Die Kampf-/Bergbau-Befehle `LockTarget`,
/// `FireWeapons`, `StartMining` und `StopMining` werden gegen die
/// [`CombatWorld`] geprüft und mit `ServerMessage::CombatResult`
/// beantwortet (gleiches zuverlässig sortiertes Antwort-Muster).
/// `positions` trägt die Welt-Koordinaten aller Schiffe für die
/// Reichweiten-Prüfung (Lagen zum Tick-Start, siehe
/// [`world_positions`]).
///
/// v0.5.0 (Prompt 5.1): `WarpToZone` und `ActivateStargate` werden
/// gegen [`CombatWorld`] + [`GameCatalog`] geprüft und mit
/// `ServerMessage::WarpResult` beantwortet; bei Erfolg wird die Physik
/// des springenden Schiffes zurückgesetzt — `WarpToZone` an den
/// Zonen-Ursprung (Ruhezustand), v0.1.6.50 (Roadmap 6.9a):
/// `ActivateStargate` deterministisch ~12 km ans **Ziel**-Tor (siehe
/// `stargate_spawn_state`).
fn handle_raw_message(
    server: &mut RenetServer,
    client_id: u64,
    raw: &[u8],
    positions: &HashMap<EntityId, DVec3>,
    ctx: &mut MessageContext<'_>,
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
            ctx.pending_flight_inputs
                .insert(client_id, FlightInput { thrust, rotation });
            debug!(client_id, "FlightInput angenommen");
        }
        Ok(ClientMessage::UpdateFitting { fitting }) => {
            // v0.4.0 (Prompt 4.1): Strikt serverautoritative Validierung
            // gegen das Basis-Schiff (Slot-Anzahlen, Powergrid/CPU/
            // Capacitor) und den Modul-Katalog (Massen, Slot-Typen). Bei
            // Erfolg wird die Effective-Masse (Leermasse + Modulmassen)
            // ab dem nächsten Tick auf die Physik des Clients angewandt;
            // bei Ablehnung bleibt das zuvor gültige Fitting aktiv.
            let result = match validate_fitting(ctx.base_ship, &fitting, ctx.catalog) {
                Ok(stats) => {
                    if let Some(template) = ctx.ship_templates.get_mut(&client_id) {
                        template.mass_kg = stats.mass_kg;
                    }
                    // v0.4.1 (Prompt 4.2): Die Kampfschaden-Welt
                    // übernimmt das gültige Fitting — Waffen und
                    // Bergbau-Laser werden bei `FireWeapons`/
                    // `StartMining` per ID im Katalog nachgeschlagen.
                    // v0.5.1 (Prompt 5.2): Vor der Übernahme auf dem
                    // Spielerkonto persistent speichern (Reconnect
                    // stellt es wieder her); ein DB-Fehler ist nicht
                    // fatal — das Fitting gilt ab sofort trotzdem.
                    if let Err(err) = ctx.world_store.set_fitting(client_id as i64, &fitting) {
                        warn!(
                            client_id,
                            %err,
                            "Fitting konnte nicht persistent gespeichert werden"
                        );
                    }
                    ctx.combat.set_fitting(client_id, fitting);
                    debug!(
                        client_id,
                        mass_kg = f64::from(stats.mass_kg),
                        total_modules = stats.total_modules,
                        "Fitting angenommen"
                    );
                    ServerMessage::FittingResult {
                        ok: true,
                        error: None,
                        stats: Some(stats),
                    }
                }
                Err(err) => {
                    warn!(client_id, %err, "Fitting abgelehnt");
                    ServerMessage::FittingResult {
                        ok: false,
                        error: Some(err.to_string()),
                        stats: None,
                    }
                }
            };
            // Zustandsbehaftet wie Ping/Pong: Antwort auf dem
            // zuverlässig sortierten Channel — der Client muss genau
            // eine Antwort pro Anfrage erhalten.
            match encode(&result) {
                Ok(bytes) => {
                    server.send_message(client_id, DefaultChannel::ReliableOrdered, bytes);
                }
                Err(err) => {
                    error!(client_id, %err, "FittingResult konnte nicht codiert werden");
                }
            }
        }
        Ok(ClientMessage::LockTarget { target }) => {
            // v0.4.1 (Prompt 4.2): Serverautoriteter Ziel-Lock — das
            // Ziel muss existieren (Schiff ODER Asteroid) und darf
            // nicht das eigene Schiff sein. Gameplay-erwartete
            // Ablehnungen (z. B. Ziel bereits zerstört) bleiben bei
            // `debug!` — kein Server-Fehler.
            let result = match ctx.combat.lock_target(client_id, target) {
                Ok(()) => {
                    debug!(client_id, target, "Ziel-Lock übernommen");
                    ServerMessage::CombatResult {
                        ok: true,
                        error: None,
                    }
                }
                Err(err) => {
                    debug!(client_id, target, %err, "Ziel-Lock abgelehnt");
                    ServerMessage::CombatResult {
                        ok: false,
                        error: Some(err.to_string()),
                    }
                }
            };
            send_combat_result(server, client_id, &result);
        }
        Ok(ClientMessage::FireWeapons) => {
            // v0.4.1: Salve = Summe der Schaden-Werte aller in
            // Reichweite montierten Waffen-Module; die HP-Kaskade
            // (Schild -> Panzerung -> Rumpf) läuft ausschließlich über
            // `apply_damage` (ragespace_shared::combat). Bei
            // Zerstörung spawnt das Wrack mit den Modul-IDs als Loot.
            let result = match ctx.combat.fire_weapons(client_id, positions, ctx.catalog) {
                Ok(report) => {
                    debug!(
                        client_id,
                        total_damage = f64::from(report.total_damage),
                        destroyed = ?report.destroyed,
                        "Salve gefeuert"
                    );
                    ServerMessage::CombatResult {
                        ok: true,
                        error: None,
                    }
                }
                Err(err) => {
                    debug!(client_id, %err, "Salve abgelehnt");
                    ServerMessage::CombatResult {
                        ok: false,
                        error: Some(err.to_string()),
                    }
                }
            };
            send_combat_result(server, client_id, &result);
        }
        Ok(ClientMessage::StartMining) => {
            // v0.4.1: Bergbau-Aktivierung — Ziel muss ein Asteroid in
            // Reichweite sein; die Aktivierung kostet einmalig
            // Capacitor, der Schaden fließt pro Tick in
            // [`CombatWorld::tick`].
            let result = match ctx.combat.start_mining(client_id, positions, ctx.catalog) {
                Ok(()) => {
                    debug!(client_id, "Bergbau gestartet");
                    ServerMessage::CombatResult {
                        ok: true,
                        error: None,
                    }
                }
                Err(err) => {
                    debug!(client_id, %err, "Bergbau abgelehnt");
                    ServerMessage::CombatResult {
                        ok: false,
                        error: Some(err.to_string()),
                    }
                }
            };
            send_combat_result(server, client_id, &result);
        }
        Ok(ClientMessage::StopMining) => {
            // Unfehlbar (idempotent): auch ohne aktiven Bergbau oder
            // unbekanntes Schiff immer eine bejahende Antwort.
            ctx.combat.stop_mining(client_id);
            debug!(client_id, "Bergbau gestoppt");
            send_combat_result(
                server,
                client_id,
                &ServerMessage::CombatResult {
                    ok: true,
                    error: None,
                },
            );
        }
        Ok(ClientMessage::ToggleCruise { active }) => {
            // v0.1.5.6 (Prompt 5.7): Roher Cruise-Tasten-Zustand —
            // serverautoritative Zustandsmaschine in der CombatWorld
            // (Laden 1,5 s → Active, Entladen 2,0 s → Off). Kein eigenes
            // Antwort-Paket (wie FlightInput): die Phase läuft dem Client
            // über den WorldSnapshot (`cruise_state`) zurück; Waffen und
            // Bergbau sind während Charging/Active gesperrt
            // (CombatError::CruiseActive).
            ctx.combat.toggle_cruise(client_id, active);
            debug!(client_id, active, "Cruise-Tasten-Zustand übernommen");
        }
        Ok(ClientMessage::WarpToZone { zone_id }) => {
            // v0.5.0 (Prompt 5.1): Direkter Zonenwechsel innerhalb
            // des eigenen Sternsystems. Serverautoritative Prüfung
            // gegen Katalog + Kampfschaden-Welt (Zone existiert?
            // gleiches System?); bei Erfolg wird die Physik an den
            // Zonen-Ursprung zurückgesetzt (Ruhezustand) und der
            // nächste Snapshot trägt die neue Zone.
            let result = match ctx.combat.warp_to_zone(client_id, &zone_id, ctx.catalog) {
                Ok(zone) => {
                    if let Some(state) = ctx.ship_states.get_mut(&client_id) {
                        *state = ShipPhysicsState::new();
                    }
                    // v0.1.6.27 (Prompt 6.8b): Ein Zonen-Sprung ist kein
                    // Deep-Space-Warp — eine laufende Warp-Runtime wird
                    // verworfen (Physik steht im Ruhezustand).
                    ctx.warp_runtimes.remove(&client_id);
                    debug!(
                        client_id,
                        zone_id,
                        system_id = %zone.system_id,
                        "Warp auf neue Zone ausgeführt"
                    );
                    ServerMessage::WarpResult {
                        ok: true,
                        error: None,
                    }
                }
                Err(err) => {
                    debug!(client_id, zone_id, %err, "Warp abgelehnt");
                    ServerMessage::WarpResult {
                        ok: false,
                        error: Some(err.to_string()),
                    }
                }
            };
            send_warp_result(server, client_id, &result);
        }
        Ok(ClientMessage::ActivateStargate { gate_id }) => {
            // v0.1.6.50 (Roadmap 6.9a): Sprungtor als 2500-m-Nähe-Wechsel
            // — das Schiff muss am Tor stehen (Proximity-Prüfung in
            // `activate_stargate`); der Ziel-Spawn liegt deterministisch
            // exakt 12 km am **Ziel**-Tor (Zwilling), nicht mehr am
            // Zonen-Ursprung. Wire bleibt byte-identisch (`WarpResult`).
            let ship_position_m = positions.get(&client_id).copied().unwrap_or(DVec3::ZERO);
            let result = match ctx.combat.activate_stargate(
                client_id,
                &gate_id,
                ship_position_m,
                ctx.catalog,
            ) {
                Ok(zone) => {
                    // v0.1.6.50: Ziel-Spawn am Ziel-Tor (Zwilling) — die
                    // Ziel-Tupel-Auflösung hat `activate_stargate` bereits
                    // fail-fast geprüft, `unwrap_or` ist rein defensiv.
                    if let Some(state) = ctx.ship_states.get_mut(&client_id) {
                        let target_gate_pos_m =
                            stargate_target_position(ctx.catalog, &gate_id).unwrap_or(DVec3::ZERO);
                        *state =
                            stargate_spawn_state(client_id, &gate_id, ctx.tick, target_gate_pos_m);
                    }
                    // v0.1.6.27 (Prompt 6.8b): Systemwechsel bricht eine
                    // laufende Warp-Runtime ab (Physik steht im Ruhezustand).
                    ctx.warp_runtimes.remove(&client_id);
                    debug!(
                        client_id,
                        gate_id,
                        system_id = %zone.system_id,
                        zone_id = %zone.zone_id,
                        "Sprungtor aktiviert – Ziel-Spawn am Zwillingstor"
                    );
                    ServerMessage::WarpResult {
                        ok: true,
                        error: None,
                    }
                }
                Err(err) => {
                    debug!(client_id, gate_id, %err, "Sprungtor abgelehnt");
                    ServerMessage::WarpResult {
                        ok: false,
                        error: Some(err.to_string()),
                    }
                }
            };
            send_warp_result(server, client_id, &result);
        }
        Ok(ClientMessage::HangarTransfer {
            item_id,
            quantity,
            to_hangar,
        }) => {
            // v0.5.2 (Prompt 5.3): Hangar-Transfer zwischen Laderaum
            // und Stations-Hangar — serverautoritär gegen Zone
            // (`ZoneKind::Station`), Quellen-Bestand und
            // Frachtraum-Kapazität geprüft (siehe
            // `handle_hangar_transfer`); Antwort auf dem zuverlässig
            // sortierten Channel.
            let result = handle_hangar_transfer(ctx, client_id, &item_id, quantity, to_hangar);
            send_hangar_result(server, client_id, &result);
        }
        Ok(ClientMessage::WarpToCommand { target, range_m }) => {
            // v0.1.6.27 (Prompt 6.8b): Warp-Kommando — im `Timed`-Modus
            // startet es die Warp-Runtime (Align -> Warp -> Dropout), im
            // `Instant`-Modus springt das Schiff sofort an den
            // deterministischen Streu-Punkt (siehe `handle_warp_command`).
            // v0.1.6.29 (Prompt 6.8d): `range_m` ist die gewünschte
            // Ankunftsdistanz zum Ziel (0 = Bestandsverhalten/Standoff).
            let result = handle_warp_command(ctx, client_id, target, true, range_m);
            send_warp_result(server, client_id, &result);
        }
        Ok(ClientMessage::AlignToCommand { target }) => {
            // v0.1.6.27 (Prompt 6.8b): Align-Manöver ohne Auto-Warp — die
            // Runtime peilt das Ziel an, warpt aber nicht automatisch.
            // v0.1.6.29 (Prompt 6.8d): Align-Manöver haben keine
            // Reichweite (0.0 = Ankunft am Standoff-Clamp).
            let result = handle_warp_command(ctx, client_id, target, false, 0.0);
            send_warp_result(server, client_id, &result);
        }
        Ok(ClientMessage::WarpToPositionCommand {
            position_m_f64,
            range_m,
        }) => {
            // v0.1.6.29 (Prompt 6.8d): Warp zu einer reinen Welt-Position
            // (f64-Meter, z. B. aus einem Bookmark) — ohne `TargetRef`.
            // Nicht-finite Koordinaten und ungültige Reichweiten werden
            // serverautoritär abgelehnt (siehe `handle_warp_to_position`).
            let result = handle_warp_to_position(ctx, client_id, position_m_f64, range_m);
            send_warp_result(server, client_id, &result);
        }
        Ok(ClientMessage::CancelWarpCommand) => {
            // v0.1.6.27 (Prompt 6.8b): Aktiven Warp abbrechen (idempotent —
            // auch ohne aktive Runtime eine bejahende Antwort, wie beim
            // Bergbau-Stopp).
            ctx.warp_runtimes.remove(&client_id);
            debug!(client_id, "Warp abgebrochen (CancelWarpCommand)");
            send_warp_result(
                server,
                client_id,
                &ServerMessage::WarpResult {
                    ok: true,
                    error: None,
                },
            );
        }
        Err(err) => {
            warn!(client_id, %err, "ungültige ClientMessage-Bytes empfangen");
        }
    }
}

/// v0.1.6.27 (Prompt 6.8b) / v0.1.6.29 (Prompt 6.8d): Verarbeitet ein
/// Warp-Ziel-Kommando (`WarpToCommand`/`AlignToCommand`) serverautoritär
/// und liefert die `WarpResult`-Antwort zurück (das Senden übernimmt der
/// Caller — gleiches Muster wie [`handle_hangar_transfer`]).
///
/// `range_m` (v0.1.6.29) ist die gewünschte Ankunftsdistanz zum Ziel in
/// Metern: der Dropout-Streu-Punkt liegt mindestens `range_m` vom Ziel
/// entfernt (auf diese Distanz addiert die deterministische Streu-Kugel
/// bis zu `DROPOUT_SCATTER_RADIUS_M`). `0.0` reproduziert das
/// Bestandsverhalten (der Standoff-Clamp allein entscheidet).
///
/// [`WarpMode::Instant`]: sofortiger Sprung an den deterministischen
/// Dropout-Streu-Punkt, Physik danach im Ruhezustand — keine Runtime,
/// keine Energie-Abbuchung.
///
/// [`WarpMode::Timed`]: (1) ein laufender Warp in Phase
/// `Warping`/`Dropout` wird nicht überschrieben (erst `CancelWarpCommand`
/// oder Abschluss); (2) Ziel-Auflösung via [`resolve_warp_aim`]; (3)
/// [`WarpRuntime::start`] prüft Reichweite, Mindest-Warprdistanz und —
/// bei `auto_warp` — die Eintrittskosten gegen den Capacitor. Bei einer
/// Ablehnung bleibt kein Registry-Eintrag zurück.
fn handle_warp_command(
    ctx: &mut MessageContext<'_>,
    client_id: EntityId,
    target: TargetRef,
    auto_warp: bool,
    range_m: f64,
) -> ServerMessage {
    // Command-Validität (v0.1.6.29): Reichweite zuerst prüfen —
    // unabhängig von Ziel, Distanz und Energie.
    if let Err(err) = validate_warp_range(range_m) {
        return warp_result_err(err.message());
    }
    // Ziel-Auflösung (Katalog bzw. Physik-States) + deterministischer
    // Streu-Seed (wie vor 6.8d aus dem TargetRef abgeleitet).
    let Some(aim) = resolve_warp_aim(ctx, client_id, &target) else {
        return warp_target_missing(&target);
    };
    let seed = target_seed(&target);
    handle_resolved_warp(
        ctx,
        client_id,
        aim,
        seed,
        range_m,
        auto_warp,
        format!("{target:?}"),
    )
}

/// v0.1.6.29 (Prompt 6.8d): Verarbeitet `WarpToPositionCommand` — einen
/// Warp zu einer reinen Welt-Position (f64-Meter, z. B. aus einem
/// Bookmark) ohne [`TargetRef`].
///
/// Nicht-finite Koordinaten werden abgelehnt (Wire-Validität vor Physik).
/// Die Exklusions-Sphäre ist `0.0` (eine reine Position hat keinen
/// Standoff-Radius); der Streu-Seed stammt aus [`position_seed`], damit
/// Bookmark-Warps deterministisch reproduzierbar streuen.
fn handle_warp_to_position(
    ctx: &mut MessageContext<'_>,
    client_id: EntityId,
    position_m_f64: [f64; 3],
    range_m: f64,
) -> ServerMessage {
    if let Err(err) = validate_warp_range(range_m) {
        return warp_result_err(err.message());
    }
    if !position_m_f64.iter().all(|value| value.is_finite()) {
        return warp_result_err(
            "Warp-Position muss finite Koordinaten (f64-Meter) enthalten".to_string(),
        );
    }
    let aim = WarpAim {
        target_position_m: DVec3::new(position_m_f64[0], position_m_f64[1], position_m_f64[2]),
        exclusion_radius_m: 0.0,
    };
    let seed = position_seed(aim.target_position_m);
    handle_resolved_warp(
        ctx,
        client_id,
        aim,
        seed,
        range_m,
        true,
        format!("Position {:?}", aim.target_position_m),
    )
}

/// v0.1.6.29 (Prompt 6.8d): Einheits-Helfer für eine abgelehnte
/// `WarpResult`-Antwort (vermeidet wiederholtes Inline-Konstruieren).
fn warp_result_err(error: String) -> ServerMessage {
    ServerMessage::WarpResult {
        ok: false,
        error: Some(error),
    }
}

/// v0.1.6.29 (Prompt 6.8d): Gemeinsamer Instant/Timed-Codepfad für einen
/// aufgelösten Warp-Zielpunkt (`aim` + deterministischer `seed` +
/// gewünschte `range_m`). `label` dient nur dem Logging (TargetRef bzw.
/// Position).
///
/// Invariante: im `Instant`-Modus wird `auto_warp == true` erwartet
/// (Align wird von [`handle_warp_command`] schon abgefangen); die
/// defensive Prüfung unten bleibt als Schutz vor künftigen Callern.
fn handle_resolved_warp(
    ctx: &mut MessageContext<'_>,
    client_id: EntityId,
    aim: WarpAim,
    seed: u64,
    range_m: f64,
    auto_warp: bool,
    label: String,
) -> ServerMessage {
    // Zweig Instant: sofortiger Positionswechsel (Bestandsverhalten).
    if ctx.warp_mode == WarpMode::Instant {
        if !auto_warp {
            return warp_result_err(
                "Align-Manöver erfordert WarpMode::Timed (Instant-Modus: kein Align-Fenster)"
                    .to_string(),
            );
        }
        // v0.1.6.29: Reichweiten-Offset — Ankunft in
        // [range_m, range_m + DROPOUT_SCATTER_RADIUS_M] um das Ziel.
        let scatter_m =
            ranged_dropout_position(seed, aim.target_position_m, aim.exclusion_radius_m, range_m);
        if let Some(state) = ctx.ship_states.get_mut(&client_id) {
            *state = ShipPhysicsState::new();
            // v0.1.6.42 (Roadmap 6.8o): Position ist direkt f64;
            // Ruhezustand (Geschwindigkeit/Rotation) aus `new()`.
            state.position = scatter_m;
        }
        debug!(
            client_id,
            %label,
            range_m,
            "Instant-Warp: Sprung an den deterministischen Streu-Punkt"
        );
        return ServerMessage::WarpResult {
            ok: true,
            error: None,
        };
    }

    // Zweig Timed: 4-Phasen-Runtime starten.
    // 1) Laufender Warp in Flug-Phase: erst abbrechen oder abwarten.
    let busy = matches!(
        ctx.warp_runtimes.get(&client_id).map(WarpRuntime::phase),
        Some(WarpRuntimePhase::Warping(_)) | Some(WarpRuntimePhase::Dropout)
    );
    if busy {
        return warp_result_err(
            "Warp läuft bereits — erst CancelWarpCommand senden oder Abschluss abwarten"
                .to_string(),
        );
    }
    // 2) Eigenen Physik-Zustand + Capacitorstand lesen.
    let ship_position_m = match ctx.ship_states.get(&client_id) {
        Some(state) => state.position,
        None => {
            return warp_result_err("Eigenes Schiff fehlt in der Physik-Registry".to_string());
        }
    };
    let capacitor_gj = ctx.combat.capacitor_gj(client_id).map_or(0.0, f64::from);
    // Start prüfen + Runtime (ein-)legen; bei Ablehnung den Registry-
    // Eintrag wieder entfernen (keine Zombie-Runtimes).
    let started = {
        let runtime = ctx.warp_runtimes.entry(client_id).or_default();
        runtime.start(
            default_warp_profile(),
            // v0.1.6.29: `start` besitzt den Streu-Seed (u64, Copy) statt
            // des TargetRef; `range_m` wurde bereits validiert (siehe
            // `validate_warp_range`) und geht vor Distanz/Energie in die
            // Start-Prüfung.
            seed,
            aim,
            range_m,
            ship_position_m,
            capacitor_gj,
            auto_warp,
        )
    };
    if let Err(err) = started {
        ctx.warp_runtimes.remove(&client_id);
        debug!(
            client_id,
            %label,
            range_m,
            error = %err.message(),
            "Warp-Start abgelehnt"
        );
        return warp_result_err(err.message());
    }
    debug!(
        client_id,
        %label,
        range_m,
        auto_warp,
        "Warp-Runtime gestartet (Phase Aligning)"
    );
    ServerMessage::WarpResult {
        ok: true,
        error: None,
    }
}

/// v0.1.6.27 (Prompt 6.8b): Einheitliche Ablehnung, wenn ein Warp-Ziel
/// nicht aufgelöst werden kann (Objekt außerhalb des aktuellen Systems
/// bzw. Entity nicht in der Physik-Registry).
fn warp_target_missing(target: &TargetRef) -> ServerMessage {
    ServerMessage::WarpResult {
        ok: false,
        error: Some(format!("Warp-Ziel '{target:?}' nicht gefunden")),
    }
}

/// v0.1.6.27 (Prompt 6.8b): Löst ein Warp-Ziel in [`WarpAim`] auf.
///
/// [`TargetRef::Object`]: Katalog des Systems, in dem das Schiff gerade
/// steht (authoritative Zone via [`CombatWorld::ship_zone`], Fallback
/// Startzone). [`TargetRef::Entity`]: Position aus den Physik-States,
/// Exklusionsradius `0.0` (Schiffe haben keinen Standoff-Radius).
fn resolve_warp_aim(
    ctx: &MessageContext<'_>,
    client_id: EntityId,
    target: &TargetRef,
) -> Option<WarpAim> {
    match target {
        TargetRef::Object(_) => {
            let system_id = ctx
                .combat
                .ship_zone(client_id)
                .map(|zone| zone.system_id.clone())
                .unwrap_or_else(|| DEFAULT_SYSTEM_ID.to_string());
            let system = ctx.catalog.system(&system_id)?;
            resolve_object_target(&system.space_objects, target)
        }
        TargetRef::Entity(entity_id) => {
            let state = ctx.ship_states.get(entity_id)?;
            Some(WarpAim {
                target_position_m: state.position,
                exclusion_radius_m: 0.0,
            })
        }
    }
}

/// v0.5.2 (Prompt 5.3): Bucht einen Hangar-Transfer zwischen dem
/// Laderaum des Schiffes (`players.inventory`) und dem Hangar der
/// Raumstation (`hangar_inventory`) — serverautoritär.
//
/// Prüfreihenfolge (jede Ablehnung liefert `HangarResult { ok: false }`
/// und verändert **keine** Persistenz):
//
/// 1. Menge > 0.
/// 2. Das Schiff muss in einer Zone sein, die im Katalog als
///    [`ZoneKind::Station`] (andockbar) geführt wird.
/// 3. Quellen-Bestand: reicht die Quelle nicht aus, wird abgelehnt.
/// 4. Frachtraum (nur `to_hangar == false`, Hangar -> Laderaum): die
///    Masse des gesamten Laderaums (bestehender Bestand + neu zu
///    buchende Menge, je [`item_unit_mass_kg`]) darf die Kapazität der
///    effektiven Schiffsvorlage ([`ShipTemplate::cargo_capacity_kg`])
///    nicht überschreiten.
///
/// Hinweis (bewusste LIMITIERUNG v0.5.2): Die zwei Buchungen laufen in
/// zwei getrennten Transaktionen — scheitert die Ziel-Buchung an einem
/// SQL-Fehler, ist die Quellen-Buchung nicht automatisch rückgängig
/// (Extremfall; die Item-Katalog-Integration in Prompt 5.4 kann eine
/// gemeinsame Transaktion einführen).
fn handle_hangar_transfer(
    ctx: &MessageContext<'_>,
    client_id: u64,
    item_id: &str,
    quantity: i64,
    to_hangar: bool,
) -> ServerMessage {
    let deny = |message: String| ServerMessage::HangarResult {
        ok: false,
        error: Some(message),
    };

    // (1) Menge.
    if quantity <= 0 {
        return deny("Menge muss größer als 0 sein".to_string());
    }

    // (2) Zone des Schiffes + Stations-Pflicht (andockbar).
    let zone = match ctx.combat.ship_zone(client_id) {
        Some(zone) => zone.clone(),
        None => {
            return deny(
                "Kein Schiff in einer Zone — Hangar-Transfers nur andockbar möglich".to_string(),
            );
        }
    };
    let Some(zone_template) = ctx.catalog.zone(&zone.zone_id) else {
        return deny(format!("Zone '{}' ist nicht im Katalog", zone.zone_id));
    };
    if zone_template.kind != ZoneKind::Station {
        return deny(format!(
            "Zone '{}' ist keine Raumstation — Hangar-Transfers nur andockbar möglich",
            zone.zone_id
        ));
    }

    let player_id = client_id as i64;
    let station_zone_id = zone.zone_id.clone();

    // (3) Quellen-Bestand: Laderaum (zu Hangar) bzw. Hangar (in den
    // Laderaum).
    let source_before = if to_hangar {
        match ctx.world_store.player(player_id) {
            Ok(record) => record
                .inventory
                .iter()
                .find(|item| item.item_id == item_id)
                .map_or(0, |item| item.quantity),
            Err(err) => {
                error!(client_id, %err, "Spielerkonto für Hangar-Transfer nicht lesbar");
                return deny("Interner Persistenzfehler beim Lesen des Laderaums".to_string());
            }
        }
    } else {
        match ctx
            .world_store
            .hangar_inventory(player_id, &station_zone_id)
        {
            Ok(items) => items
                .iter()
                .find(|item| item.item_id == item_id)
                .map_or(0, |item| item.quantity),
            Err(err) => {
                error!(client_id, %err, "Hangar-Bestand nicht lesbar");
                return deny("Interner Persistenzfehler beim Lesen des Hangars".to_string());
            }
        }
    };
    if source_before < quantity {
        return deny(format!(
            "Zu wenig '{item_id}' an der Quelle (Bestand: {source_before})"
        ));
    }

    // (4) Frachtraum-Prüfung nur beim Transfer IN den Laderaum.
    if !to_hangar {
        let capacity = ctx
            .ship_templates
            .get(&client_id)
            .map_or(ctx.base_ship.cargo_capacity_kg, |template| {
                template.cargo_capacity_kg
            });
        let cargo_mass: f32 = match ctx.world_store.player(player_id) {
            Ok(record) => record
                .inventory
                .iter()
                .map(|item| item.quantity as f32 * item_unit_mass_kg(&item.item_id))
                .sum(),
            Err(err) => {
                error!(client_id, %err, "Laderaum-Bestand für Frachtraum-Prüfung nicht lesbar");
                return deny("Interner Persistenzfehler beim Lesen des Laderaums".to_string());
            }
        };
        let incoming_mass = quantity as f32 * item_unit_mass_kg(item_id);
        if cargo_mass + incoming_mass > capacity {
            return deny(format!(
                "Frachtraum-Überlast: {cargo_mass:.1} kg belegt + {incoming_mass:.1} kg neu \
                 > Kapazität {capacity:.1} kg"
            ));
        }
    }

    // Buchungen: Quelle minus, Ziel plus (die Quellen-Buchung kann
    // nach der Bestandsprüfung nicht scheitern).
    let source_after = if to_hangar {
        ctx.world_store
            .adjust_inventory(player_id, item_id, -quantity)
    } else {
        ctx.world_store
            .adjust_hangar_inventory(player_id, &station_zone_id, item_id, -quantity)
    };
    let source_after = match source_after {
        Ok(value) => value,
        Err(err) => {
            error!(client_id, %err, "Hangar-Transfer: Quellen-Buchung fehlgeschlagen");
            return deny("Interner Persistenzfehler bei der Quellen-Buchung".to_string());
        }
    };
    let target_after = if to_hangar {
        ctx.world_store
            .adjust_hangar_inventory(player_id, &station_zone_id, item_id, quantity)
    } else {
        ctx.world_store
            .adjust_inventory(player_id, item_id, quantity)
    };
    let target_after = match target_after {
        Ok(value) => value,
        Err(err) => {
            error!(client_id, %err, "Hangar-Transfer: Ziel-Buchung fehlgeschlagen");
            return deny("Interner Persistenzfehler bei der Ziel-Buchung".to_string());
        }
    };

    debug!(
        client_id,
        item_id, quantity, to_hangar, source_after, target_after, "Hangar-Transfer abgeschlossen"
    );
    ServerMessage::HangarResult {
        ok: true,
        error: None,
    }
}

/// v0.2.1: Treibt die 6-DOF-Physik für alle aktiven Schiffe um einen
/// festen Tick-Schritt weiter ([`step_ship_physics`]). Der jeweils
/// neueste `FlightInput` eines Clients wird genau einmal verbraucht;
/// ohne neue Nachricht gilt der leere Input — dann wirkt nur der
/// Trägheitsdämpfer.
///
/// v0.4.0 (Prompt 4.1): Die Massendaten kommen aus `ship_templates`
/// (pro Client); `default_template` ist der Fallback für Clients ohne
/// Eintrag. Nach einem gültigen `UpdateFitting` trägt die Vorlage die
/// Effective-Masse (Leermasse + Modulmassen) — bestückte Schiffe
/// beschleunigen messbar träger (`a = F/m`).
///
/// v0.1.5.6 (Prompt 5.7): `combat` liefert pro Client den Cruise-Limit-
/// Multiplikator ([`CombatWorld::cruise_speed_multiplier`]); der Boost
/// hebt das Geschwindigkeitslimit in `step_ship_physics` (kein extra
/// Schub). Unbekannte Schiffe erhalten den Neutralwert `1.0`.
///
/// v0.1.6.27 (Prompt 6.8b): `warped` trägt die Registry der
/// Warp-Runtimes — Schiffe in Phase `Aligning`/`Warping`/`Dropout` werden
/// übersprungen (die Runtime steuert ihren Flug deterministisch aus dem
/// WarpPlan, siehe Schritt 4b-bis im Tick-Loop). v0.1.6.33 (Prompt 6.8g):
/// Auch das Aligning läuft serverseitig (Autopilot), nicht mehr frei.
fn step_all_ship_physics(
    ship_states: &mut HashMap<u64, ShipPhysicsState>,
    pending_flight_inputs: &mut HashMap<u64, FlightInput>,
    ship_templates: &HashMap<u64, ShipTemplate>,
    default_template: &ShipTemplate,
    combat: &CombatWorld,
    warped: &HashMap<u64, WarpRuntime>,
    dt: f32,
) {
    for (client_id, state) in ship_states.iter_mut() {
        let input = pending_flight_inputs.remove(client_id).unwrap_or_default();
        // v0.1.6.27 (Prompt 6.8b): Während Warping/Dropout steuert die
        // Warp-Runtime den Flug (Position/Geschwindigkeit werden pro Tick
        // aus dem WarpPlan überschrieben — Schritt 4b-bis); die freie
        // Physik läuft für diese Schiffe nicht und der Input wird
        // verworfen. v0.1.6.33 (Prompt 6.8g): Auch im Aligning steuert die
        // Runtime den Flug — der Server-Autopilot dreht den Bug zum Ziel und
        // Schubt zur Gate-Geschwindigkeit (keine freie Physik mehr dort).
        let runtime_drives_flight = matches!(
            warped.get(client_id).map(WarpRuntime::phase),
            Some(WarpRuntimePhase::Warping(_))
                | Some(WarpRuntimePhase::Dropout)
                | Some(WarpRuntimePhase::Aligning)
        );
        if runtime_drives_flight {
            continue;
        }
        let template = ship_templates.get(client_id).unwrap_or(default_template);
        let speed_multiplier = combat.cruise_speed_multiplier(*client_id);
        step_ship_physics(state, template, &input, dt, speed_multiplier);
    }
}

/// v0.2.2: Codiert den Welt-Zustand **einmal pro Tick** und sendet ihn
/// an alle verbundenen Clients
/// ([`DefaultChannel::Unreliable`] — ein Snapshot ist eine
/// zustandsbehaftete Momentaufnahme; ein verlorenes Paket wird vom
/// nächsten überholt).
///
/// v0.4.1 (Prompt 4.2): Die Payload trägt zusätzlich die
/// [`AsteroidSnapshot`](ragespace_shared::AsteroidSnapshot)- und
/// [`WreckSnapshot`](ragespace_shared::WreckSnapshot)-Listen; die
/// Schiffs-Snapshots enthalten die HP-Kaskade
/// ([`CombatWorld::build_ship_snapshots`]).
///
/// v0.1.6.6 (Prompt 6.4a): **Pro Empfänger grid-gefiltert** — jeder
/// Client erhält nur die Entities, deren objekt-abgeleitetes Grid für
/// das eigene Grid sichtbar ist ([`is_visible_to`]: gleiches Anker-
/// Grid in beliebiger Distanz, DeepSpace nur bis
/// `DEEP_SPACE_GRID_RADIUS_M`; zusätzlich System-Gleichstand, weil
/// DeepSpace systemblind ist). Schiffe tragen ihre [`GridState`]-
/// Zuordnung, Asteroiden/Wracks ihre Spawn-`grid_id`
/// ([`crate::combat`]); `system_id`/`zone_id` bleiben Sicht-Kontext
/// (authoritative Quelle: [`CombatWorld::ship_zone`], Fallback die
/// Startzone). Da sich die Grids der Clients unterscheiden können,
/// wird pro Client neu encodiert.
///
/// Deterministisch: alle drei Listen sind je Client nach
/// [`EntityId`] sortiert; `tick` ist reine Telemetrie (Logging) und
/// fließt nicht ins Wire-Format.
fn broadcast_world_snapshot(
    server: &mut RenetServer,
    combat: &CombatWorld,
    grid_state: &GridState,
    ship_states: &HashMap<u64, ShipPhysicsState>,
    template: &ShipTemplate,
    tick: u64,
) {
    if ship_states.is_empty() {
        return;
    }
    for client_id in server.clients_id() {
        // Sicht-Zone des Empfängers: authoritative in der Kampf-
        // schaden-Welt registriert; Fallback = Startzone (Client
        // noch nicht als Schiff in der Welt).
        let zone = combat
            .ship_zone(client_id)
            .cloned()
            .unwrap_or_else(ZoneLocation::start_zone);
        // v0.1.6.6 (Prompt 6.4a): Grid-AOI des Empfängers — eigene
        // Grid-Zuordnung (Fallback DeepSpace für Zuschauer ohne
        // Schiff) plus Welt-Position in Metern (f64 — Zwei-Ebenen-
        // Regel, seit v0.1.6.42 ohne Konversion).
        let own_grid = grid_state.grid_of(client_id).unwrap_or(DEEP_SPACE_GRID_ID);
        let viewer_pos_m = ship_states
            .get(&client_id)
            .map_or(DVec3::ZERO, |state| state.position);
        // Schiffe: gleiches System (DeepSpace ist systemblind) und
        // für das eigene Grid sichtbar.
        let ships: Vec<_> = combat
            .build_ship_snapshots(ship_states, template)
            .into_iter()
            .filter(|ship| {
                let Some(state) = ship_states.get(&ship.entity_id) else {
                    return false;
                };
                let Some(other_grid) = grid_state.grid_of(ship.entity_id) else {
                    return false;
                };
                let Some(other_zone) = combat.ship_zone(ship.entity_id) else {
                    return false;
                };
                other_zone.system_id == zone.system_id
                    && is_visible_to(own_grid, viewer_pos_m, other_grid, state.position)
            })
            .collect();
        // Asteroiden/Wracks: Spawn-`grid_id` + System-Filter intern.
        let asteroids =
            combat.asteroid_snapshots_visible_to(&zone.system_id, own_grid, viewer_pos_m);
        let wrecks = combat.wreck_snapshots_visible_to(&zone.system_id, own_grid, viewer_pos_m);
        // Zaehlungen VOR dem Move in das Snapshot-Struct erfassen
        // (die Vektoren selbst gehort danach dem codierten Snapshot).
        let ship_count = ships.len();
        let asteroid_count = asteroids.len();
        let wreck_count = wrecks.len();
        let snapshot = ServerMessage::WorldSnapshot {
            // Klonen, damit `zone.system_id`/`zone.zone_id` im
            // Erfolgs-Log unterhalb noch referenzierbar bleiben.
            system_id: zone.system_id.clone(),
            zone_id: zone.zone_id.clone(),
            // v0.1.6.6 (Prompt 6.4a): Grid-Zuordnung des Empfängers
            // (AOI-Basis der obigen Filterung).
            grid_id: own_grid.to_string(),
            ships,
            asteroids,
            wrecks,
        };
        match encode(&snapshot) {
            Ok(bytes) => {
                server.send_message(client_id, DefaultChannel::Unreliable, bytes);
                debug!(
                    tick,
                    client_id,
                    system_id = %zone.system_id,
                    zone_id = %zone.zone_id,
                    grid_id = own_grid,
                    ships = ship_count,
                    asteroids = asteroid_count,
                    wrecks = wreck_count,
                    "WorldSnapshot (grid-gefiltert) an Client gesendet"
                );
            }
            Err(err) => {
                error!(client_id, %err, "WorldSnapshot konnte nicht codiert werden");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // Welt-Koordinaten (Vec3) für den Effective-Masse-Physik-Test (4.1).
    use glam::Vec3;
    // v0.1.6.50 (Roadmap 6.9a): Sprungtor-Ziel-Auflösungs-Helfer aus
    // `combat` für die Proximitäts-/Spawn-Tests (kein Re-Export über
    // `use super::*`, da sie in `crate::combat` definiert sind).
    use crate::combat::{resolve_stargate_target, stargate_target_position};

    /// v0.5.1 (Prompt 5.2): Frische In-Memory-Welt-DB pro Test
    /// (keine DB-Dateien im Repo, parallel-test-sicher).
    fn test_world_store() -> SharedStore {
        Arc::new(crate::persistence::Store::open(":memory:").expect("In-Memory-DB muss öffnen"))
    }

    /// v0.2.1: Echtes Startschiff aus `assets_data/` (CWD-unabhängig
    /// über `CARGO_MANIFEST_DIR`).
    fn test_ship_template() -> ShipTemplate {
        ShipTemplate::load_from_file(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets_data/ships/frigate_01.ron"
        ))
        .expect("assets_data/ships/frigate_01.ron muss parsebar sein")
    }

    /// v0.4.0 (Prompt 4.1): Echter Katalog aus `assets_data/`
    /// (frigate_01 + laser_01) — CWD-unabhängig über `CARGO_MANIFEST_DIR`,
    /// gleicher Pfad wie `test_ship_template`.
    fn test_catalog() -> GameCatalog {
        GameCatalog::load_from_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets_data"))
            .expect("assets_data/ muss parsebar sein")
    }

    /// v0.1.5.5 (Prompt 5.6): Echte Lokalisierungstabellen aus
    /// `assets_data/locales/` + `mods/*/locales/` — gleicher Pfad wie
    /// `test_catalog`, CWD-unabhängig über `CARGO_MANIFEST_DIR`.
    fn test_locales() -> Arc<LocaleCatalog> {
        Arc::new(
            LocaleCatalog::load_from_dir_with_mods(
                concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets_data"),
                concat!(env!("CARGO_MANIFEST_DIR"), "/../../mods"),
            )
            .expect("assets_data/locales muss parsebar sein"),
        )
    }

    #[test]
    fn server_init_und_drei_ticks_ohne_panik() {
        // Port 0 -> das OS vergibt einen freien ephemeren Port
        // (parallel-test-safe). 3 Ticks à 30 Hz ≈ 100 ms Laufzeit.
        let cfg = ServerRunConfig {
            bind_addr: "127.0.0.1:0"
                .parse()
                .expect("Test-Bind-Adresse muss gültig sein"),
            max_clients: 4,
            max_ticks: Some(3),
            shutdown_flag: None,
            bound_addr_tx: None,
            admin_bind_addr: None,
            bound_admin_addr_tx: None,
            initial_ship: test_ship_template(),
            catalog: test_catalog(),
            // v0.1.5.5 (Prompt 5.6): Lokalisierungstabellen (Admin-API).
            locales: test_locales(),
            // v0.5.1 (Prompt 5.2): Frische In-Memory-Welt-DB.
            world_store: test_world_store(),
            // v0.1.6.0 (Prompt 6.0c.1): Bestandsverhalten unverändert.
            warp_mode: WarpMode::Instant,
            start_world: StartWorldContent::DefaultField,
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
            catalog: test_catalog(),
            // v0.1.5.5 (Prompt 5.6): Lokalisierungstabellen (Admin-API).
            locales: test_locales(),
            // v0.5.1 (Prompt 5.2): Frische In-Memory-Welt-DB.
            world_store: test_world_store(),
            // v0.1.6.0 (Prompt 6.0c.1): Bestandsverhalten unverändert.
            warp_mode: WarpMode::Instant,
            start_world: StartWorldContent::DefaultField,
        };
        assert!(
            run(cfg).is_err(),
            "Bind auf belegten Port muss fehlschlagen"
        );
    }

    #[test]
    fn belegter_admin_port_ist_nicht_fatal() {
        // v0.3.1: Einen TCP-Port belegen, damit der Admin-Bind in `run`
        // scheitert. Der Server muss trotzdem sauber 1 Tick schaffen und
        // `Ok` liefern — nur ein `warn!`, kein fataler Fehler.
        let blocker = std::net::TcpListener::bind("127.0.0.1:0").expect("Blocker-Port muss binden");
        let admin_addr = blocker.local_addr().expect("local_addr des Blockers");
        // `blocker` bleibt bis zum Ende der Test-Funktion gebunden.
        let cfg = ServerRunConfig {
            bind_addr: "127.0.0.1:0"
                .parse()
                .expect("Test-Bind-Adresse muss gültig sein"),
            max_clients: 4,
            max_ticks: Some(1),
            shutdown_flag: None,
            bound_addr_tx: None,
            admin_bind_addr: Some(admin_addr),
            bound_admin_addr_tx: None,
            initial_ship: test_ship_template(),
            catalog: test_catalog(),
            // v0.1.5.5 (Prompt 5.6): Lokalisierungstabellen (Admin-API).
            locales: test_locales(),
            // v0.5.1 (Prompt 5.2): Frische In-Memory-Welt-DB.
            world_store: test_world_store(),
            // v0.1.6.0 (Prompt 6.0c.1): Bestandsverhalten unverändert.
            warp_mode: WarpMode::Instant,
            start_world: StartWorldContent::DefaultField,
        };
        let result = run(cfg);
        assert!(
            result.is_ok(),
            "Belegter Admin-Port darf den Server nicht stoppen, bekam: {result:?}"
        );
    }

    /// v0.1.6.0 (Prompt 6.0c.1): Env-Override-Pfad — `main.rs` liest
    /// `RAGESPACE_WARP_MODE` und gibt das Ergebnis über
    /// `resolve_warp_mode` in [`ServerRunConfig::warp_mode`] weiter.
    /// Hier wird dieselbe reine Funktion gefüttert (kein `set_var`,
    /// damit die Tests parallel-sicher bleiben) und der Weg in die
    /// Config geprüft.
    #[test]
    fn server_run_config_umgibt_warp_mode_aus_env() {
        let mode = crate::warp_mode::resolve_warp_mode(Some("timed".to_string()))
            .expect("'timed' muss parsebar sein");
        let cfg = ServerRunConfig {
            bind_addr: "127.0.0.1:0"
                .parse()
                .expect("Test-Bind-Adresse muss gültig sein"),
            max_clients: 4,
            max_ticks: Some(1),
            shutdown_flag: None,
            bound_addr_tx: None,
            admin_bind_addr: None,
            bound_admin_addr_tx: None,
            initial_ship: test_ship_template(),
            catalog: test_catalog(),
            locales: test_locales(),
            world_store: test_world_store(),
            warp_mode: mode,
            start_world: StartWorldContent::DefaultField,
        };
        assert_eq!(cfg.warp_mode, WarpMode::Timed);
        // Ohne Env-Var bleibt der Default (seit v0.1.6.27: `Timed`).
        assert_eq!(
            crate::warp_mode::resolve_warp_mode(None).expect("Default muss auflösbar sein"),
            WarpMode::Timed
        );
    }

    /// v0.4.0 (Prompt 4.1): Die Effective-Masse aus einem gültigen
    /// Fitting fließt in die Flugphysik — zwei Schiffe mit identischem
    /// Schub, eines davon mit drei Lasern (3 × 2,5 t) bestückt: über
    /// denselben 3-Sekunden-Flug mit identischem Input fährt das
    /// schwerere Schiff kürzere Strecke (`a = F/m`: 5,00 vs. 4,71 m/s²).
    #[test]
    fn effektive_masse_verraechert_die_beschleunigung() {
        let base = test_ship_template();
        let mut fitted = base.clone();
        fitted.mass_kg = base.mass_kg + 3.0 * 2500.0; // 3 × laser_01 = 127,5 t

        let dt = TICK_DURATION.as_secs_f32();
        let ticks = 90; // 3 s bei 30 Hz
        let input = FlightInput {
            thrust: Vec3::new(0.0, 0.0, -1.0),
            rotation: Vec3::ZERO,
        };

        let mut states: HashMap<u64, ShipPhysicsState> = HashMap::new();
        states.insert(1, ShipPhysicsState::new());
        states.insert(2, ShipPhysicsState::new());
        let mut templates: HashMap<u64, ShipTemplate> = HashMap::new();
        templates.insert(1, base.clone());
        templates.insert(2, fitted);
        let mut pending: HashMap<u64, FlightInput> = HashMap::new();
        // v0.1.5.6 (Prompt 5.7): Leere CombatWorld — beide Test-Schiffe
        // sind dort nicht registriert und erhalten den Neutral-Multiplikator.
        let combat = CombatWorld::new();
        // v0.1.6.27 (Prompt 6.8b): Leere Warp-Runtime-Registry — kein
        // Test-Schiff wird von der Runtime getickt.
        let warped: HashMap<u64, WarpRuntime> = HashMap::new();

        for _ in 0..ticks {
            // Wie ein echter Client, der den Input jeden Tick sendet
            // (pro Tick gewinnt der letzte Wert).
            pending.insert(1, input);
            pending.insert(2, input);
            step_all_ship_physics(
                &mut states,
                &mut pending,
                &templates,
                &base,
                &combat,
                &warped,
                dt,
            );
        }

        let light = states[&1].position.z;
        let heavy = states[&2].position.z;
        assert!(
            light < heavy && heavy < 0.0,
            "Leichteres Schiff muss weiter vorfliegen (-Z): light={light}, heavy={heavy}"
        );
        // Erwartete Differenz nach 3 s: ~1 m — weiche Untergrenze gegen
        // f32-Akkumulationsfehler.
        assert!(
            light - heavy < -0.05,
            "Massedifferenz muss die Strecke messbar verkürzen: light={light}, heavy={heavy}"
        );
    }

    /// v0.5.0 (Prompt 5.1, Schritt B.2): Kleinste Realistik-Harness
    /// für die Warp-/Sprungtor-Zweige der Server-Message-Schleife:
    /// echter Server (`bind 127.0.0.1:0`), ein registrierter Client
    /// (Entity-ID 7) und dieselben Helfer wie der Tick-Loop
    /// (`world_positions`, `handle_raw_message`) — so fließen die
    /// neuen `ClientMessage`-Varianten exakt über den Codepfad, den
    /// auch der echte Server-Fahrplan fährt.
    struct WarpRig {
        server: RenetServer,
        pending_flight_inputs: HashMap<u64, FlightInput>,
        combat: CombatWorld,
        catalog: GameCatalog,
        base_ship: ShipTemplate,
        ship_templates: HashMap<u64, ShipTemplate>,
        ship_states: HashMap<u64, ShipPhysicsState>,
        /// v0.5.1 (Prompt 5.2): Frische In-Memory-Welt-DB pro Harness.
        world_store: SharedStore,
        /// v0.1.6.27 (Prompt 6.8b): Warp-Runtime-Registry (pro Client).
        warp_runtimes: HashMap<u64, WarpRuntime>,
        /// v0.1.6.27 (Prompt 6.8b): Aktiver Warp-Modus des Harness.
        warp_mode: WarpMode,
        /// v0.1.6.50 (Roadmap 6.9a): Server-Tick-Zähler des Harness —
        /// Basis des deterministischen Sprungtor-Drop-out-Seeds.
        tick: u64,
    }

    impl WarpRig {
        fn new() -> Self {
            // Kein echter Transport noetig: `handle_raw_message`
            // braucht nur eine `RenetServer`-Instanz, um die
            // (hier unbeantwortete) `WarpResult`-Nachricht "zu
            // senden" — `send_message` auf einem nicht verbundenen
            // Client ist ein No-op (renet loggt nur einen Fehler).
            // Die Assertionen pruefen den combat-/physics-Zustand.
            let server = RenetServer::new(Default::default());

            let base_ship = test_ship_template();
            let mut rig = Self {
                server,
                pending_flight_inputs: HashMap::new(),
                combat: CombatWorld::new(),
                catalog: test_catalog(),
                base_ship,
                ship_templates: HashMap::new(),
                ship_states: HashMap::new(),
                // v0.5.1 (Prompt 5.2): Frische In-Memory-Welt-DB.
                world_store: test_world_store(),
                // v0.1.6.27 (Prompt 6.8b): Leere Runtime-Registry; Modus
                // Default `Timed` (Produktions-Default seit v0.1.6.27).
                warp_runtimes: HashMap::new(),
                warp_mode: WarpMode::Timed,
                // v0.1.6.50: fester Tick-Zähler (Drop-out-Seed-Basis).
                tick: 0,
            };
            // Spielerkonto des Harness-Clients anlegen — wie der echte
            // Run-Loop beim Client-Connect (`ensure_player`), damit ein
            // gültiges `UpdateFitting` persistent gespeichert werden kann.
            rig.world_store
                .ensure_player(7)
                .expect("In-Memory-Konto muss angelegt werden");
            // Schiff des Clients in der Startzone registrieren
            // (start_zone: sol_alpha / sol_alpha_belt) — wie der
            // echte Run-Loop beim Client-Connect (`ensure_ship`).
            rig.combat.ensure_ship(7, &rig.base_ship);
            let mut state = ShipPhysicsState::new();
            state.velocity = Vec3::new(0.0, 0.0, -40.0);
            rig.ship_states.insert(7, state);
            rig
        }

        /// Client-Nachricht durch den v0.4.1-Handler jagen — exakt
        /// der Codepfad des Tick-Loops (`handle_raw_message`).
        fn send(&mut self, msg: &ClientMessage) {
            let raw = encode(msg).expect("Testnachricht muss encodierbar sein");
            let positions = world_positions(&self.ship_states);
            let mut ctx = MessageContext {
                pending_flight_inputs: &mut self.pending_flight_inputs,
                catalog: &self.catalog,
                base_ship: &self.base_ship,
                ship_templates: &mut self.ship_templates,
                combat: &mut self.combat,
                world_store: &self.world_store,
                ship_states: &mut self.ship_states,
                // v0.1.6.27 (Prompt 6.8b): Warp-Runtime-Registry + Modus.
                warp_runtimes: &mut self.warp_runtimes,
                warp_mode: self.warp_mode,
                // v0.1.6.50: Tick-Zähler (Drop-out-Seed-Basis).
                tick: self.tick,
            };
            handle_raw_message(&mut self.server, 7, &raw, &positions, &mut ctx);
        }
    }

    #[test]
    fn warp_zweig_wechselt_zone_und_nullt_physik() {
        let mut rig = WarpRig::new();
        assert_eq!(
            rig.combat.ship_zone(7).cloned(),
            Some(ZoneLocation::start_zone())
        );

        // Unbekannte Zone: Ablehnung, Zone und Physik bleiben
        // unangetastet (keine Stilllegung des Schiffes).
        rig.send(&ClientMessage::WarpToZone {
            zone_id: "tau_ceti_belt".into(),
        });
        assert_eq!(
            rig.combat.ship_zone(7).cloned(),
            Some(ZoneLocation::start_zone()),
            "fremdes System darf nicht Adoptiert werden"
        );
        assert_eq!(rig.ship_states[&7].velocity, Vec3::new(0.0, 0.0, -40.0));

        // Eigene Zone (sol_alpha_belt, gleiches System): Erfolg —
        // Physik geht auf den Zonen-Ursprung (Ruhezustand) zurück.
        rig.send(&ClientMessage::WarpToZone {
            zone_id: DEFAULT_ZONE_ID.into(),
        });
        assert_eq!(
            rig.combat.ship_zone(7).cloned(),
            Some(ZoneLocation::start_zone()),
            "Warp in die eigene Zone bleibt in der Startzone"
        );
        assert_eq!(
            rig.ship_states[&7],
            ShipPhysicsState::new(),
            "Erfolgreicher Warp setzt die Physik auf den Ruhezustand"
        );
    }

    /// v0.1.6.50 (Roadmap 6.9a): Platziert das Harness-Schiff (Entity 7)
    /// exakt ans Welt-Objekt des Sprungtors `gate_id` — Voraussetzung für
    /// die 2500-m-Proximitäts-Prüfung in `activate_stargate`.
    fn place_ship_at_gate(rig: &mut WarpRig, gate_id: &str) {
        let pos = resolve_stargate_target(&rig.catalog, gate_id)
            .expect("Tor-Objekt muss im Katalog sein")
            .position_vec();
        rig.ship_states
            .get_mut(&7)
            .expect("Schiff-State muss registriert sein")
            .position = pos;
    }

    #[test]
    fn stargate_zweig_springt_systemueber_und_zurueck() {
        let mut rig = WarpRig::new();

        // Sprungtor der Startzone -> tau_ceti_belt (System tau_ceti).
        // v0.1.6.50: Proximitäts-Anforderung — 2500 m am Quell-Tor.
        place_ship_at_gate(&mut rig, "sol_alpha_gate_tau_ceti");
        rig.send(&ClientMessage::ActivateStargate {
            gate_id: "sol_alpha_gate_tau_ceti".into(),
        });
        let forward = rig.combat.ship_zone(7).cloned().expect("Zone");
        assert_eq!(forward.system_id, "tau_ceti");
        assert_eq!(forward.zone_id, "tau_ceti_belt");
        // v0.1.6.50: Drop-out exakt ~12 km vom ZIEL-Tor (Zwilling
        // `tau_ceti_gate_sol_alpha`), nicht mehr am Zonen-Ursprung.
        let target_gate = stargate_target_position(&rig.catalog, "sol_alpha_gate_tau_ceti")
            .expect("Ziel-Tor-Position muss auflösbar sein");
        let dropout_m = (rig.ship_states[&7].position - target_gate).length();
        assert!(
            (dropout_m - STARGATE_DROPOUT_DISTANCE_M).abs() < 1.0,
            "Drop-out muss ~12 km vom Ziel-Tor liegen: {dropout_m}"
        );
        assert_eq!(
            rig.ship_states[&7].velocity,
            Vec3::ZERO,
            "Drop-out ist ruhend (keine Eigenvelocity)"
        );

        // Dasselbe Tor erneut: liegt nicht mehr in der aktuellen Zone ->
        // Ablehnung (der Zonen-Check fällt VOR die Proximitäts-Prüfung),
        // Zone bleibt die von tau_ceti.
        rig.send(&ClientMessage::ActivateStargate {
            gate_id: "sol_alpha_gate_tau_ceti".into(),
        });
        assert_eq!(rig.combat.ship_zone(7).cloned(), Some(forward.clone()));

        // Rück-Tor der Zielzone -> zurück zur Startzone.
        place_ship_at_gate(&mut rig, "tau_ceti_gate_sol_alpha");
        rig.send(&ClientMessage::ActivateStargate {
            gate_id: "tau_ceti_gate_sol_alpha".into(),
        });
        assert_eq!(
            rig.combat.ship_zone(7).cloned(),
            Some(ZoneLocation::start_zone()),
            "Rück-Sprung muss in die Startzone führen"
        );
        // Drop-out des Rück-Sprungs liegt ~12 km vom Ziel-Tor des
        // Rück-Tors (`sol_alpha_gate_tau_ceti`) entfernt.
        let return_target = stargate_target_position(&rig.catalog, "tau_ceti_gate_sol_alpha")
            .expect("Ziel-Tor-Position muss auflösbar sein");
        let dropout_back_m = (rig.ship_states[&7].position - return_target).length();
        assert!(
            (dropout_back_m - STARGATE_DROPOUT_DISTANCE_M).abs() < 1.0,
            "Rück-Drop-out muss ~12 km vom Ziel-Tor liegen: {dropout_back_m}"
        );
    }

    /// v0.1.6.50 (Roadmap 6.9a): Der Drop-out-Punkt liegt exakt
    /// `STARGATE_DROPOUT_DISTANCE_M` (12 km) vom **Ziel**-Tor entfernt
    /// (EVE-Style). Die deterministisch streuende Drop-out-Richtung
    /// ändert an dieser Distanz nichts.
    #[test]
    fn sprungtor_ziel_spawn_exakt_12km_vom_zieltor() {
        let mut rig = WarpRig::new();
        place_ship_at_gate(&mut rig, "sol_alpha_gate_tau_ceti");
        rig.send(&ClientMessage::ActivateStargate {
            gate_id: "sol_alpha_gate_tau_ceti".into(),
        });
        let target_gate = stargate_target_position(&rig.catalog, "sol_alpha_gate_tau_ceti")
            .expect("Ziel-Tor-Position muss auflösbar sein");
        let dropout_m = (rig.ship_states[&7].position - target_gate).length();
        assert!(
            (dropout_m - STARGATE_DROPOUT_DISTANCE_M).abs() < 1.0,
            "Drop-out muss exakt ~12 km vom Ziel-Tor liegen: {dropout_m}"
        );
    }

    /// v0.1.6.50 (Roadmap 6.9a): Determinismus — derselbe Server-Tick
    /// (identischer Seed-Bucket `tick / 60`) erzeugt denselben Drop-out-
    /// Punkt; die Spawn-Position variiert nicht (replay- und
    /// lade-grenzensicher, kein `rand`, keine Uhrzeit).
    #[test]
    fn sprungtor_drop_out_ist_pro_tick_deterministisch() {
        let sprung = |rig_tick: u64| -> (DVec3, Vec3) {
            let mut rig = WarpRig::new();
            rig.tick = rig_tick;
            place_ship_at_gate(&mut rig, "sol_alpha_gate_tau_ceti");
            rig.send(&ClientMessage::ActivateStargate {
                gate_id: "sol_alpha_gate_tau_ceti".into(),
            });
            let state = &rig.ship_states[&7];
            (state.position, state.velocity)
        };
        let (pos_a, vel_a) = sprung(0);
        let (pos_b, vel_b) = sprung(0);
        assert_eq!(
            pos_a, pos_b,
            "Gleicher Tick muss denselben Drop-out-Punkt ergeben"
        );
        assert_eq!(
            vel_a, vel_b,
            "Gleicher Tick => gleiche Drop-out-Geschwindigkeit"
        );
    }

    /// v0.1.6.50 (Roadmap 6.9a): Nach dem Sprung showt das Schiff mit
    /// Lokal-`-Z` direkt zum Ziel-Tor (Vorwärts-Vektor parallel zum
    /// Vektor „Ziel-Tor minus Drop-out-Position"); Velocity und
    /// Kreisbahn sind null (Ruhezustand am Ziel-Tor).
    #[test]
    fn sprungtor_drop_out_showt_zum_zieltor() {
        let mut rig = WarpRig::new();
        place_ship_at_gate(&mut rig, "sol_alpha_gate_tau_ceti");
        rig.send(&ClientMessage::ActivateStargate {
            gate_id: "sol_alpha_gate_tau_ceti".into(),
        });
        let state = &rig.ship_states[&7];
        assert_eq!(state.velocity, Vec3::ZERO, "Drop-out ohne Eigenvelocity");
        assert_eq!(
            state.angular_velocity,
            Vec3::ZERO,
            "Drop-out ohne Kreisbahn"
        );
        // Lokaler Vorwärts-Vektor ist `-Z`; nach der Drop-out-Rotation
        // muss `rotation * (-Z)` zum Ziel-Tor zeigen.
        let target_gate = stargate_target_position(&rig.catalog, "sol_alpha_gate_tau_ceti")
            .expect("Ziel-Tor-Position muss auflösbar sein");
        let to_gate = target_gate - state.position;
        let forward = DVec3::from(state.rotation * Vec3::NEG_Z);
        let cos = to_gate.dot(forward) / (to_gate.length() * forward.length());
        assert!(cos > 0.999, "Schiff muss zum Ziel-Tor zeigen: cos={cos}");
    }

    /// v0.1.6.50 (Roadmap 6.9a): Sprung außerhalb der 2500-m-Proximität
    /// wird abgelehnt (`CombatError::GateOutOfRange`) — Zone und Position
    /// bleiben unangetastet (kein Teleport ins Nichts).
    #[test]
    fn sprungtor_ausserhalb_der_proximitaet_wird_abgelehnt() {
        let mut rig = WarpRig::new();
        // Schiff 50 km vom Quell-Tor entfernen (>> 2500 m Proximität).
        let gate_pos = resolve_stargate_target(&rig.catalog, "sol_alpha_gate_tau_ceti")
            .expect("Tor-Objekt muss im Katalog sein")
            .position_vec();
        rig.ship_states
            .get_mut(&7)
            .expect("Schiff-State muss registriert sein")
            .position = gate_pos + DVec3::new(50_000.0, 0.0, 0.0);
        let zone_before = rig.combat.ship_zone(7).cloned();
        let pos_before = rig.ship_states[&7].position;

        rig.send(&ClientMessage::ActivateStargate {
            gate_id: "sol_alpha_gate_tau_ceti".into(),
        });
        assert_eq!(
            rig.combat.ship_zone(7).cloned(),
            zone_before,
            "Außerhalb der Proximität darf die Zone nicht wechseln"
        );
        assert_eq!(
            rig.ship_states[&7].position, pos_before,
            "Abgelehnter Sprung darf die Position nicht ändern"
        );
    }

    // =================================================================
    // v0.1.6.27 (Prompt 6.8b): Warp-Kommando-Verdrahtung — `Timed`-Modus
    // startet/bricht die Warp-Runtime ab, `Instant`-Modus springt sofort
    // an den deterministischen Streu-Punkt (keine Runtime).
    // =================================================================

    /// `WarpToCommand` im `Timed`-Modus: startet die Runtime in Phase
    /// `Aligning` (kein Sofort-Teleport — Position bleibt unangetastet,
    /// Energie wird erst am Gate-Pass abgebucht), `CancelWarpCommand`
    /// entfernt sie wieder (idempotent).
    #[test]
    fn warp_command_timed_startet_runtime_und_cancel_bricht_ab() {
        let mut rig = WarpRig::new();
        // Ziel-Schiff 8 registrieren (Entity-Ziele werden aus den
        // Physik-States aufgelöst).
        rig.ship_states.insert(8, ShipPhysicsState::new());
        rig.ship_states
            .get_mut(&8)
            .expect("Ziel-Schiff muss registriert sein")
            .position = DVec3::new(0.0, 0.0, -1_000_000.0);

        let capacitor_before = rig.combat.capacitor_gj(7);
        rig.send(&ClientMessage::WarpToCommand {
            target: TargetRef::Entity(8),
            range_m: 0.0,
        });

        // Runtime gestartet (Phase Aligning) — Position/Velocity des
        // eigenen Schiffs unangetastet, Capacitor noch nicht angefasst.
        assert_eq!(
            rig.warp_runtimes.get(&7).map(WarpRuntime::phase),
            Some(WarpRuntimePhase::Aligning),
            "WarpToCommand (Timed) muss die Runtime starten"
        );
        assert_eq!(rig.ship_states[&7].position, DVec3::ZERO);
        assert_eq!(rig.combat.capacitor_gj(7), capacitor_before);

        // Cancel entfernt die Runtime; ein zweites Cancel ist ein No-op.
        rig.send(&ClientMessage::CancelWarpCommand);
        assert!(rig.warp_runtimes.is_empty());
        rig.send(&ClientMessage::CancelWarpCommand);
        assert!(rig.warp_runtimes.is_empty());
    }

    /// `AlignToCommand` startet die Runtime **ohne** Auto-Warp — keine
    /// Energie-Prüfung beim Start (der Abzug erfolgt erst am Gate-Pass
    /// nach erreichter Ausrichtung).
    #[test]
    fn warp_command_align_to_startet_ohne_auto_warp() {
        let mut rig = WarpRig::new();
        rig.send(&ClientMessage::AlignToCommand {
            target: TargetRef::Object("sol_alpha_p1".into()),
        });
        assert_eq!(
            rig.warp_runtimes.get(&7).map(WarpRuntime::phase),
            Some(WarpRuntimePhase::Aligning)
        );
        assert_eq!(rig.ship_states[&7].position, DVec3::ZERO);
    }

    /// `Instant`-Modus: `WarpToCommand` springt sofort an den
    /// deterministischen Streu-Punkt (gleiche Berechnung wie der
    /// Handler), legt keine Runtime an und lässt die Physik im
    /// Ruhezustand enden. `AlignToCommand` wird im Instant-Modus
    /// abgelehnt (kein Align-Fenster).
    #[test]
    fn warp_command_instant_modus_springt_sofort_an_streu_punkt() {
        let mut rig = WarpRig::new();
        rig.warp_mode = WarpMode::Instant;

        let target = TargetRef::Object("sol_alpha_p1".into());
        // Erwartung: dieselbe Ziel-Auflösung + Streuung wie der Handler.
        let aim = resolve_object_target(
            &rig.catalog
                .system("sol_alpha")
                .expect("sol_alpha muss im Katalog sein")
                .space_objects,
            &target,
        )
        .expect("sol_alpha_p1 muss auflösbar sein");
        // v0.1.6.29 (Prompt 6.8d): `range_m == 0.0` reproduziert das
        // Bestandsverhalten — `ranged_dropout_position` fällt dann exakt
        // mit der alten `dropout_position` zusammen (Standoff-Clamp
        // allein entscheidet).
        let expected = ranged_dropout_position(
            target_seed(&target),
            aim.target_position_m,
            aim.exclusion_radius_m,
            0.0,
        );

        rig.send(&ClientMessage::WarpToCommand {
            target,
            range_m: 0.0,
        });
        assert!(
            rig.warp_runtimes.is_empty(),
            "Instant-Modus darf keine Runtime anlegen"
        );
        let position = rig.ship_states[&7].position;
        let expected_v3 = DVec3::new(expected.x, expected.y, expected.z);
        assert!(
            (position - expected_v3).length() < 0.5,
            "Sprung muss an den Streu-Punkt führen: {position} vs {expected_v3}"
        );
        assert_eq!(
            rig.ship_states[&7].velocity,
            Vec3::ZERO,
            "Physik endet nach dem Instant-Warp im Ruhezustand"
        );

        // AlignToCommand im Instant-Modus: Ablehnung, Position bleibt.
        rig.send(&ClientMessage::AlignToCommand {
            target: TargetRef::Entity(8),
        });
        assert!(rig.warp_runtimes.is_empty());
        assert_eq!(rig.ship_states[&7].position, position);
    }

    /// Ablehnungs-Pfade: Unbekanntes Objekt-Ziel und die eigene Position
    /// als Entity-Ziel (Distanz 0) hinterlassen weder einen Runtime-
    /// Eintrag noch verändern sie die Physik.
    #[test]
    fn warp_command_lehnt_unbekanntes_ziel_und_eigene_position_ab() {
        let mut rig = WarpRig::new();

        // Unbekanntes Objekt: Ziel-Auflösung schlägt fehl -> keine
        // Runtime, Position unangetastet.
        rig.send(&ClientMessage::WarpToCommand {
            target: TargetRef::Object("gibts_nicht".into()),
            range_m: 0.0,
        });
        assert!(rig.warp_runtimes.is_empty());
        assert_eq!(rig.ship_states[&7].position, DVec3::ZERO);

        // Eigene Position als Entity-Ziel: Distanz 0 -> TargetTooClose;
        // der Runtime-Eintrag wird wieder entfernt (keine Zombie-Runtime).
        rig.send(&ClientMessage::WarpToCommand {
            target: TargetRef::Entity(7),
            range_m: 0.0,
        });
        assert!(rig.warp_runtimes.is_empty());
        assert_eq!(rig.ship_states[&7].position, DVec3::ZERO);
    }

    /// v0.1.6.29 (Prompt 6.8d): `Instant`-Warp mit Reichweite landet
    /// mindestens `range_m` vom Ziel (`ranged_dropout_position`, wie der
    /// Handler) — nicht am alten Standoff-Clamp.
    #[test]
    fn warp_instant_range_10km_streut_mindestens_so_weit_vom_ziel() {
        let mut rig = WarpRig::new();
        rig.warp_mode = WarpMode::Instant;
        let target = TargetRef::Object("sol_alpha_p1".into());
        let aim = resolve_object_target(
            &rig.catalog
                .system("sol_alpha")
                .expect("System")
                .space_objects,
            &target,
        )
        .expect("sol_alpha_p1");
        const RANGE_M: f64 = 10_000.0;
        let expected = ranged_dropout_position(
            target_seed(&target),
            aim.target_position_m,
            aim.exclusion_radius_m,
            RANGE_M,
        );
        rig.send(&ClientMessage::WarpToCommand {
            target,
            range_m: RANGE_M,
        });
        let position = rig.ship_states[&7].position;
        let expected_v3 = DVec3::new(expected.x, expected.y, expected.z);
        assert!(
            (position - expected_v3).length() < 0.5,
            "Sprung an range-weiten Streu-Punkt: {position} vs {expected_v3}"
        );
        let distance_m = (position - aim.target_position_m).length();
        assert!(
            distance_m >= RANGE_M,
            "Ankunft >= Range ({RANGE_M} m): {distance_m} m"
        );
        assert!(rig.warp_runtimes.is_empty(), "Instant: keine Runtime");
    }

    /// v0.1.6.29 (Prompt 6.8d): Command-Validität wird serverautoritär
    /// abgelehnt, bevor ein Warp zustande kommt — negative/NaN/über-Cap
    /// Reichweiten (`WarpToCommand`) und NaN-Koordinaten
    /// (`WarpToPositionCommand`) lassen Physik + Registry unangetastet.
    #[test]
    fn warp_lehnt_ungueltige_reichweite_und_koordinaten_ab() {
        let over_cap = crate::warp_runtime::MAX_WARP_RANGE_M + 1.0;
        for range_m in [-1.0, f64::NAN, over_cap] {
            let mut rig = WarpRig::new();
            rig.warp_mode = WarpMode::Instant;
            rig.send(&ClientMessage::WarpToCommand {
                target: TargetRef::Object("sol_alpha_p1".into()),
                range_m,
            });
            assert_eq!(rig.ship_states[&7].position, DVec3::ZERO, "Range {range_m}");
            assert!(rig.warp_runtimes.is_empty(), "Range {range_m}");
        }
        let mut rig = WarpRig::new();
        rig.warp_mode = WarpMode::Instant;
        rig.send(&ClientMessage::WarpToPositionCommand {
            position_m_f64: [f64::NAN, 0.0, 0.0],
            range_m: 0.0,
        });
        assert_eq!(rig.ship_states[&7].position, DVec3::ZERO, "NaN-Koordinate");
        assert!(rig.warp_runtimes.is_empty());
    }

    /// v0.1.6.29 (Prompt 6.8d): `WarpToPositionCommand` im `Instant`-Modus
    /// springt deterministisch an den `ranged_dropout_position`-Punkt um
    /// die reine Welt-Position (Exklusions-Radius 0, `position_seed`).
    /// Zwei frische Harness-Läufe liefern denselben Ankunftspunkt.
    #[test]
    fn warp_zu_position_instant_landet_deterministisch_am_streu_punkt() {
        const POSITION_M: [f64; 3] = [1_000_000.0, 2_000_000.0, 3_000_000.0];
        const RANGE_M: f64 = 5_000.0;
        let position_m = DVec3::new(POSITION_M[0], POSITION_M[1], POSITION_M[2]);
        let expected = ranged_dropout_position(position_seed(position_m), position_m, 0.0, RANGE_M);
        let expected_v3 = DVec3::new(expected.x, expected.y, expected.z);

        let mut rig_a = WarpRig::new();
        rig_a.warp_mode = WarpMode::Instant;
        rig_a.send(&ClientMessage::WarpToPositionCommand {
            position_m_f64: POSITION_M,
            range_m: RANGE_M,
        });
        let first = rig_a.ship_states[&7].position;
        assert!(rig_a.warp_runtimes.is_empty());

        let mut rig_b = WarpRig::new();
        rig_b.warp_mode = WarpMode::Instant;
        rig_b.send(&ClientMessage::WarpToPositionCommand {
            position_m_f64: POSITION_M,
            range_m: RANGE_M,
        });
        let second = rig_b.ship_states[&7].position;
        assert!(rig_b.warp_runtimes.is_empty());

        for position in [first, second] {
            assert!(
                (position - expected_v3).length() < 0.5,
                "Positions-Warp an Streu-Punkt: {position} vs {expected_v3}"
            );
            let distance_m = (position - position_m).length();
            assert!(
                distance_m >= RANGE_M,
                "Ankunft >= Range ({RANGE_M} m): {distance_m} m"
            );
        }
        assert_eq!(
            first, second,
            "gleicher Seed => gleicher Punkt (Determinismus)"
        );
    }

    /// v0.1.5.6 (Prompt 5.7): `ToggleCruise` fließt über den Message-
    /// Handler in die CombatWorld-Zustandsmaschine (Lade-Phase) und läuft
    /// dem Client als `cruise_state` im Ship-Snapshot zurück — ein
    /// dediziertes Antwort-Paket gibt es bewusst nicht. Ein Abbruch
    /// während des Ladens geht sofort auf `Off` (ohne Entladephase).
    #[test]
    fn cruise_taste_steuert_zustandsmaschine_und_snapshot() {
        let mut rig = WarpRig::new();
        rig.send(&ClientMessage::ToggleCruise { active: true });
        assert_eq!(
            rig.combat.cruise_phase(7),
            Some(ragespace_shared::CruisePhase::Charging),
            "ToggleCruise muss den Lade-Vorgang starten"
        );
        let snapshots = rig
            .combat
            .build_ship_snapshots(&rig.ship_states, &rig.base_ship);
        assert_eq!(snapshots.len(), 1);
        assert_eq!(
            snapshots[0].cruise_state,
            ragespace_shared::CruisePhase::Charging.as_u8()
        );
        // Abbruch während des Ladens: sofort Off (keine Entladephase).
        rig.send(&ClientMessage::ToggleCruise { active: false });
        assert_eq!(
            rig.combat.cruise_phase(7),
            Some(ragespace_shared::CruisePhase::Off)
        );
    }

    /// v0.5.2 (Prompt 5.3): Bestands-Helfer für die Hangar-Transfer-Tests
    /// — Laderaum = `players.inventory`, Hangar = `hangar_inventory` der
    /// jeweiligen Stations-Zone (authoritative Quelle ist der Store; die
    /// `HangarResult`-Antwort geht ins Leere, der Harness-Client ist nicht
    /// verbunden — wie bei den Warp-Tests prüfbar nur an der Persistenz).
    fn hold_menge(rig: &WarpRig, item_id: &str) -> i64 {
        rig.world_store
            .player(7)
            .expect("Konto 7 muss existieren")
            .inventory
            .iter()
            .find(|item| item.item_id == item_id)
            .map_or(0, |item| item.quantity)
    }

    /// v0.5.2 (Prompt 5.3): Bestand eines Items im Hangar einer
    /// Stations-Zone (0 = kein Eintrag).
    fn hangar_menge(rig: &WarpRig, station_zone_id: &str, item_id: &str) -> i64 {
        rig.world_store
            .hangar_inventory(7, station_zone_id)
            .expect("Hangar-Liste muss lesbar sein")
            .iter()
            .find(|item| item.item_id == item_id)
            .map_or(0, |item| item.quantity)
    }

    /// v0.5.2 (Prompt 5.3): Hangar-Transfers sind nur andockbar möglich —
    /// in der Startzone (`sol_alpha_belt`, [`ZoneKind::AsteroidBelt`])
    /// lehnt der Server beide Richtungen ab; die Persistenz bleibt
    /// unangetastet.
    #[test]
    fn hangar_transfer_in_nicht_station_zonen_wird_abgelehnt() {
        let mut rig = WarpRig::new();
        assert_eq!(
            rig.combat.ship_zone(7).cloned(),
            Some(ZoneLocation::start_zone())
        );
        // Bergbau-Simulation: 100 Erze im Laderaum.
        rig.world_store
            .adjust_inventory(7, "ore", 100)
            .expect("Inventar-Buchung");

        // In den Hangar (to_hangar = true) und aus dem Hangar
        // (to_hangar = false): beide scheitern an der Zonen-Prüfung
        // (sol_alpha_belt ist keine Raumstation).
        rig.send(&ClientMessage::HangarTransfer {
            item_id: "ore".into(),
            quantity: 10,
            to_hangar: true,
        });
        rig.send(&ClientMessage::HangarTransfer {
            item_id: "ore".into(),
            quantity: 10,
            to_hangar: false,
        });

        assert_eq!(
            hold_menge(&rig, "ore"),
            100,
            "Ablehnung darf den Laderaum nicht ändern"
        );
        assert_eq!(
            hangar_menge(&rig, "sol_alpha_belt", "ore"),
            0,
            "Ablehnung darf keinen Hangar-Eintrag anlegen"
        );
        assert_eq!(hangar_menge(&rig, "sol_alpha_station", "ore"), 0);
    }

    /// v0.5.2 (Prompt 5.3): Andockbar (sol_alpha_station,
    /// [`ZoneKind::Station`]) funktionieren Transfers in beide
    /// Richtungen; die Frachtraum-Kapazität der Fregatte (5 000 kg,
    /// Erze à 50 kg → max. 100 Einheiten) wird nur beim Transfer IN den
    /// Laderaum erzwungen (Genau-gut 5 000 kg ist noch erlaubt, 5 050 kg
    /// nicht); der Rücktransfer in den Hangar ist frei.
    #[test]
    fn hangar_transfer_an_raumstation_bucht_und_prueft_frachtraum() {
        let mut rig = WarpRig::new();
        // Andocken: sol_alpha_station liegt im eigenen System (sol_alpha).
        rig.send(&ClientMessage::WarpToZone {
            zone_id: "sol_alpha_station".into(),
        });
        let zone = rig.combat.ship_zone(7).cloned().expect("Zone");
        assert_eq!(zone.zone_id, "sol_alpha_station");

        // Versorgung des Stations-Hangars mit 200 Erzen.
        assert_eq!(
            rig.world_store
                .adjust_hangar_inventory(7, "sol_alpha_station", "ore", 200)
                .expect("Hangar-Auffüllung"),
            200
        );

        // Menge <= 0: Ablehnung (Persistenz unverändert).
        rig.send(&ClientMessage::HangarTransfer {
            item_id: "ore".into(),
            quantity: 0,
            to_hangar: false,
        });
        assert_eq!(hold_menge(&rig, "ore"), 0);

        // 50 Erze in den Laderaum: 50 × 50 kg = 2 500 kg ≤ 5 000 kg.
        rig.send(&ClientMessage::HangarTransfer {
            item_id: "ore".into(),
            quantity: 50,
            to_hangar: false,
        });
        assert_eq!(hold_menge(&rig, "ore"), 50);
        assert_eq!(hangar_menge(&rig, "sol_alpha_station", "ore"), 150);

        // Genau an die Kapazität: 100 × 50 kg = 5 000 kg (nicht >) → ok.
        rig.send(&ClientMessage::HangarTransfer {
            item_id: "ore".into(),
            quantity: 50,
            to_hangar: false,
        });
        assert_eq!(hold_menge(&rig, "ore"), 100);
        assert_eq!(hangar_menge(&rig, "sol_alpha_station", "ore"), 100);

        // Überlast: eine Einheit mehr → 5 050 kg > 5 000 kg → Ablehnung,
        // keine Teil-Buchung.
        rig.send(&ClientMessage::HangarTransfer {
            item_id: "ore".into(),
            quantity: 1,
            to_hangar: false,
        });
        assert_eq!(hold_menge(&rig, "ore"), 100, "Überlast darf nichts buchen");
        assert_eq!(hangar_menge(&rig, "sol_alpha_station", "ore"), 100);

        // Zurück in den Hangar (kein Frachtraum-Check): 100 Einheiten.
        rig.send(&ClientMessage::HangarTransfer {
            item_id: "ore".into(),
            quantity: 100,
            to_hangar: true,
        });
        assert_eq!(hold_menge(&rig, "ore"), 0);
        assert_eq!(hangar_menge(&rig, "sol_alpha_station", "ore"), 200);
    }
}
