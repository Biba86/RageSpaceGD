//! Server-Runner: `run` — der 30-Hz-Tick-Loop (Verbindungs-Events,
//! Dispatch, Physik, Warp-Runtime-Ticks, Snapshot-Broadcast,
//! Admin-Queue) plus die Laufzeit-Konfiguration (`ServerRunConfig`,
//! `StartWorldContent`).
//!
//! Rein mechanisch ausgegliedert aus `net.rs` (Prompt v0.1.6.57 —
//! Muster analog `combat/`): kein Verhaltenswechsel, 1:1.

use std::collections::HashMap;
use std::net::UdpSocket;
use std::sync::atomic::Ordering;
use std::sync::{mpsc, Arc};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use glam::{DQuat, DVec3, Quat, Vec3};
use renet::{RenetServer, ServerEvent};
use renet_netcode::{NetcodeServerTransport, ServerAuthentication, ServerConfig};
use tracing::{debug, info, warn};

use ragespace_shared::{
    resolve_ship_collisions, FlightInput, ServerMessage, ShipPhysicsState, ShipTemplate,
    WarpTelemetryPhase, PROTOCOL_ID,
};

use crate::admin;
use crate::combat::{CombatWorld, ZoneLocation, DEFAULT_SYSTEM_ID, DEFAULT_ZONE_ID};
use crate::grid_state::GridState;
use crate::warp_runtime::{WarpRuntime, WarpShipState};

use super::approach::{approach_step, arrive_brake_velocity, Approach, ApproachStep};
use super::dispatch::{handle_client_messages, world_positions, MessageContext};
use super::sending::{broadcast_admin_message, send_warp_telemetry};
use super::snapshot::{broadcast_world_snapshot, step_all_ship_physics};
use super::{restore_player_account, ServerRunConfig, StartWorldContent, TICK_DURATION, TICK_HZ};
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
    // v0.1.6.60 (Prompt 6.60): Anflug-Autopiloten pro Client (Registry
    // der `AlignToCommand { approach: true }`-Zustände). Befüllt vom
    // Command-Handler, pro Tick geticktet (Schritt 4a-beta, VOR der
    // Physik) und bei Ankunft/Cancel/Warp-Start/Disconnect/Zerstörung
    // wieder entfernt.
    let mut approaches: HashMap<u64, Approach> = HashMap::new();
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
                    // v0.1.6.60 (Prompt 6.60): Laufende Anflüge verwerfen.
                    approaches.remove(&client_id);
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
                // v0.1.6.60 (Prompt 6.60): Anflug-Autopilot-Registry.
                approaches: &mut approaches,
                warp_mode: cfg.warp_mode,
                // v0.1.6.50: Tick-Zähler (Drop-out-Seed-Basis).
                tick,
            };
            handle_client_messages(&mut server, &positions, &mut ctx);
        }

        // 4a-beta) v0.1.6.60 (Prompt 6.60): Anflug-Autopiloten ticken —
        //         der Autopilot synthetisiert den FlightInput für diesen
        //         Tick und injiziert ihn VOR dem Physik-Schritt (4b),
        //         damit das Schiff mit der regulären 6-DOF-Physik zum
        //         Ziel fliegt (Trägheitsdämpfer + max. Geschwindigkeit
        //         wirken automatisch mit). Ankunft entfernt den Eintrag;
        //         seit v0.1.6.69 endet sie MIT hartem Bremsstoß (Nutzer-
        //         Wunsch: EVE-Approach = Anflug UND HALTEN, kein Gleiten).
        //         Mutually exclusive zur Warp-Runtime (Command-Handler
        //         lehnt ab / Warp-Start verwirft).
        let approach_dt = TICK_DURATION.as_secs_f32();
        let mut arrived_approaches: Vec<u64> = Vec::new();
        for (client_id, approach) in approaches.iter_mut() {
            // Physik-Zustand fehlt (Schiff zerstört/getrennt): Eintrag
            // defensiv verwerfen.
            let Some(state) = ship_states.get(client_id) else {
                arrived_approaches.push(*client_id);
                continue;
            };
            let template = ship_templates.get(client_id).unwrap_or(&cfg.initial_ship);
            match approach_step(state, approach.target_position_m, template, approach_dt) {
                ApproachStep::Flying(input) => {
                    pending_flight_inputs.insert(*client_id, input);
                }
                ApproachStep::Arrived => {
                    // v0.1.6.69 (Prompt 6.69 / Nutzer 31.12.): Der Caller
                    // bringt die Velocity mit dem Bremsstoß auf Null
                    // (approach_step bleibt PUR); Ankunftsschwellen
                    // unverändert — nur der Stopp kommt dazu.
                    let distance_m = (approach.target_position_m - state.position).length();
                    if let Some(braked_state) = ship_states.get_mut(client_id) {
                        braked_state.velocity = arrive_brake_velocity(braked_state.velocity);
                    }
                    info!(
                        client_id,
                        distance_m,
                        "Anflug beendet (Ankunft, harter Stopp) — manuelle Flugkontrolle"
                    );
                    arrived_approaches.push(*client_id);
                }
            }
        }
        for client_id in arrived_approaches {
            approaches.remove(&client_id);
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
            // v0.1.6.60 (Prompt 6.60): Laufende Anflüge verwerfen.
            approaches.remove(&destroyed_id);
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
