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
//!
//! # Modul-Schnitt (v0.1.6.57)
//! Rein mechanisch in Submodule ausgegliedert (Muster analog
//! `combat/`, v0.1.6.54): `runner` (Konstanten + `run`-Tick-Loop),
//! `dispatch` (`MessageContext` + `ClientMessage`-Verarbeitung),
//! `sending` (Antwort-Codierung/-Versand), `warp` (Warp-Handler-
//! Kette), `hangar` (Hangar-Transfer-Buchung), `stargate` (Dropout-
//! Primitive) und `snapshot` (Physik-Step + Snapshot-Broadcast). Kein
//! Verhaltenswechsel; alle öffentlichen Pfade (`crate::net::…`)
//! bleiben über Re-Exports unverändert. Die Warp-Runtime liegt in
//! `crate::warp_runtime` und ist von der Zerlegung nicht berührt.
//!
//! v0.1.6.60 (Prompt 6.60): NEU `approach` — serverautoritativer
//! Anflug-Autopilot hinter `AlignToCommand { approach: true }`
//! (Doppelklick im Übersichts-Panel: sichtbarer Anflug statt Sprung).

mod approach;
mod dispatch;
mod hangar;
mod runner;
mod sending;
mod snapshot;
mod stargate;
mod warp;

pub use runner::run;

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::atomic::AtomicBool;
use std::sync::{mpsc, Arc};
use std::time::Duration;

use ragespace_shared::locales::LocaleCatalog;
use ragespace_shared::{validate_fitting, GameCatalog, ShipTemplate};

use tracing::{info, warn};

use crate::combat::CombatWorld;
use crate::persistence::SharedStore;
use crate::warp_mode::WarpMode;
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

#[cfg(test)]
mod tests {
    // WHY: Alle Tests bleiben zentral in `mod.rs` statt auf die
    // Submodule verteilt zu werden (Präzedenz `combat/mod.rs`,
    // v0.1.6.54): Der `WarpRig`-Harness berührt dispatch+warp+hangar+
    // stargate+snapshot gleichzeitig, die Run-Tests runner+admin+
    // persistence — verteilte Test-Blöcke würden geteilte Helfer
    // (`test_catalog` & Co.) zu Test-Reexporten zwingen (wie
    // `combat::test_support`), ohne Cohesions-Gewinn.
    // v0.1.6.60 (Prompt 6.60): Anflug-Autopilot (net/approach.rs) —
    // explizite Importe; die Namen stehen nicht in `mod.rs`-Scope.
    use super::approach::{
        approach_desired_rate, approach_rotation_axis, approach_step, approach_thrust_scale,
        arrival_check, arrive_brake_velocity, Approach, ApproachStep, APPROACH_ARRIVAL_ANGLE_DEG,
        APPROACH_STABLE_AXIS_ANGLE_DEG, APPROACH_STOP_DISTANCE_M, APPROACH_THROTTLE_FRAC,
        ARRIVE_BRAKE_S,
    };
    use super::dispatch::{handle_raw_message, world_positions, MessageContext};
    use super::snapshot::step_all_ship_physics;
    use super::stargate::STARGATE_DROPOUT_DISTANCE_M;
    // v0.1.6.61 (Prompt 6.61): Positions-Ziel-Auflösung + Finite-Validator
    // (net/warp.rs) für die Anflug-auf-Position-Tests.
    use super::warp::{resolve_warp_aim, validate_target_finite};
    use super::*;
    // Welt-Koordinaten (Vec3) für den Effective-Masse-Physik-Test (4.1)
    // und die Sprungtor-Determinismus-Tests (6.9a, DVec3).
    use glam::{DVec3, Quat, Vec3};
    // v0.1.6.57 (net/-Zerlegung): Explizite Importe für Namen, die nach
    // der Zerlegung nicht mehr in `mod.rs`-Scope stehen (vorher via
    // `use super::*` aus `net.rs` sichtbar) — gleiches Muster wie die
    // `combat/mod.rs`-Tests.
    use ragespace_shared::{
        encode,
        physics::{step_ship_physics, BRAKE_STOP_SECONDS},
        ClientMessage, FlightInput, ShipPhysicsState, TargetRef,
    };
    use renet::RenetServer;
    use std::net::UdpSocket;
    // v0.1.6.50 (Roadmap 6.9a): Sprungtor-Ziel-Auflösungs-Helfer aus
    // `combat` für die Proximitäts-/Spawn-Tests (kein Re-Export über
    // `use super::*`, da sie in `crate::combat` definiert sind).
    use crate::combat::{
        resolve_stargate_target, stargate_target_position, ZoneLocation, DEFAULT_ZONE_ID,
    };
    // Warp-Runtime-Helfer (6.8b/6.8d) für die Warp-/Bookmark-Tests —
    // ebenfalls nicht in `mod.rs`-Scope (in `crate::warp_runtime`).
    use crate::warp_runtime::{
        position_seed, ranged_dropout_position, resolve_object_target, target_seed, WarpRuntime,
        WarpRuntimePhase,
    };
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
        /// v0.1.6.60 (Prompt 6.60): Anflug-Autopilot-Registry (pro Client).
        approaches: HashMap<u64, Approach>,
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
                // v0.1.6.60 (Prompt 6.60): Leere Anflug-Registry.
                approaches: HashMap::new(),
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
                // v0.1.6.60 (Prompt 6.60): Anflug-Autopilot-Registry.
                approaches: &mut self.approaches,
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
            instant: false,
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
            approach: false,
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
            instant: false,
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
            approach: false,
        });
        assert!(rig.warp_runtimes.is_empty());
        assert_eq!(rig.ship_states[&7].position, position);
    }

    /// v0.1.6.60 (Prompt 6.60): `arrival_check` ist die pure
    /// Ankunfts-Funktion — Bedingung 1 (Distanz <= 500 m) zählt allein;
    /// Bedingung 2 (<= 2500 m UND <= 0.5 m/s UND <= 5°) ist die
    /// konkave Alternative.
    #[test]
    fn arrival_check_pure_arrivalsbedingungen() {
        // Bedingung 1: Distanz <= 500 m — unabhängig von Speed/Winkel.
        assert!(arrival_check(
            APPROACH_STOP_DISTANCE_M,
            0.0,
            std::f32::consts::PI
        ));
        assert!(arrival_check(APPROACH_STOP_DISTANCE_M - 0.1, 99.0, 3.0));
        // Bedingung 2: genau an den Schwellen — noch Ankunfts-Form.
        let max_angle = APPROACH_ARRIVAL_ANGLE_DEG.to_radians();
        assert!(arrival_check(2500.0, 0.5, max_angle));
        // Jede Bedingung verletzt -> keine Ankunft.
        assert!(!arrival_check(2500.1, 0.0, 0.0));
        assert!(!arrival_check(1000.0, 0.51, 0.0));
        assert!(!arrival_check(1000.0, 0.0, max_angle + 0.01));
        // Jenseits von 2500 m zählt nur Bedingung 1.
        assert!(!arrival_check(2501.0, 0.0, 0.0));
    }

    /// Der Autopilot-Schub zeigt in WELTRAUM-Richtung Ziel und beträgt
    /// genau `APPROACH_THROTTLE_FRAC` des Schub-Bereichs (die Physik
    /// rechnet `rotation * (thrust * max_thrust)`) — gedämpft nach
    /// Bremsprofil (No-op bei stehendem Schiff) und Schub-Gating
    /// (180°-Fall: Faktor 0, v0.1.6.64).
    #[test]
    fn approach_step_schub_zeigt_zum_ziel_mit_throttle_frac() {
        let template = test_ship_template();
        let dt = 1.0 / 30.0;
        // Schiff im Urspung (Identität: Bug zeigt nach -Z), Ziel 10 km
        // entfernt in -Z-Richtung — der Bug zeigt bereits zum Ziel.
        let mut state = ShipPhysicsState::new();
        state.position = DVec3::ZERO;
        let ApproachStep::Flying(input) =
            approach_step(&state, DVec3::new(0.0, 0.0, -10_000.0), &template, dt)
        else {
            panic!("Ziel 10 km entfernt — der Anflug muss laufen");
        };
        // Identitäts-Rotation: lokal == welt. Schub = FRAC nach -Z.
        let expected = Vec3::new(0.0, 0.0, -APPROACH_THROTTLE_FRAC);
        assert!(
            (input.thrust - expected).length() < 1e-6,
            "Schub muss APPROACH_THROTTLE_FRAC in Zielrichtung sein: {:?}",
            input.thrust
        );

        // 180°-Fall (Ziel direkt hinter dem Bug): Die Drehachse ist
        // nicht definiert -> v0.1.6.64: stabile Welt-Referenzachse
        // (dir × UP, NICHT mehr aus `forward`); volles Drehmoment
        // (frigate_01: A = 1.5 rad/s² -> Stopp-Gesetz 1.57 rad/s,
        // Feedforward-Clamp greift). Der Schub ist gegated
        // (v0.1.6.64: Gating-Faktor 1 − angle/π = 0 bei ~180°) —
        // das Schiff richtet sich erst aus, dann beschleunigt es.
        let ApproachStep::Flying(input) =
            approach_step(&state, DVec3::new(0.0, 0.0, 10_000.0), &template, dt)
        else {
            panic!("180°-Fall muss rotieren (Schub ist wg. Gating 0)");
        };
        assert!(
            input.rotation.length() > 0.9,
            "180°-Fall: volles Drehmoment erwartet"
        );
        assert!(
            input.thrust.length() < 1e-6,
            "180°-Fall: Schub-Gating => kein Schub: {:?}",
            input.thrust
        );
    }

    /// `AlignToCommand { approach: true }` registriert den Autopiloten —
    /// OHNE Warp-Runtime (reiner Anflug, kein Warp-Gate).
    #[test]
    fn approach_command_startet_autopilot_ohne_warp_runtime() {
        let mut rig = WarpRig::new();
        // Ziel-Schiff 8 weit entfernt (> 500 m Anflug-Radius).
        let mut other = ShipPhysicsState::new();
        other.position = DVec3::new(0.0, 0.0, -50_000.0);
        rig.ship_states.insert(8, other);

        rig.send(&ClientMessage::AlignToCommand {
            target: TargetRef::Entity(8),
            approach: true,
        });
        assert!(
            rig.approaches.contains_key(&7),
            "Anflug muss registriert sein"
        );
        assert!(
            rig.warp_runtimes.is_empty(),
            "Anflug startet KEINE Warp-Runtime"
        );
    }

    /// Manuelles `FlightInput` (Schub ODER Rotation != 0) bricht den
    /// Anflug ab — die Kontrolle geht zurück an den Spieler. Null-Input
    /// (Schweben) lässt den Anflug unberührt.
    #[test]
    fn manuelles_flight_input_bricht_anflug_ab() {
        let mut rig = WarpRig::new();
        let mut other = ShipPhysicsState::new();
        other.position = DVec3::new(0.0, 0.0, -50_000.0);
        rig.ship_states.insert(8, other);
        rig.send(&ClientMessage::AlignToCommand {
            target: TargetRef::Entity(8),
            approach: true,
        });
        assert!(rig.approaches.contains_key(&7));

        // Manuelle Steuer-Entscheidung bricht ab ...
        rig.send(&ClientMessage::FlightInput {
            thrust: Vec3::new(1.0, 0.0, 0.0),
            rotation: Vec3::ZERO,
        });
        assert!(
            rig.approaches.is_empty(),
            "FlightInput muss den Anflug brechen"
        );

        // ... Null-Input (Schweben) nicht.
        rig.send(&ClientMessage::AlignToCommand {
            target: TargetRef::Entity(8),
            approach: true,
        });
        assert!(rig.approaches.contains_key(&7));
        rig.send(&ClientMessage::FlightInput {
            thrust: Vec3::ZERO,
            rotation: Vec3::ZERO,
        });
        assert!(
            rig.approaches.contains_key(&7),
            "Null-Input darf den Anflug nicht brechen"
        );
    }

    /// v0.1.6.61 (Prompt 6.61): Doppelklick in den Leerraum der
    /// Weltraum-Szene schickt `TargetRef::Position` — der Anflug-
    /// Autopilot startet auf die absolute Ziel-Position (Exklusion
    /// 0.0, KEINE Warp-Runtime).
    #[test]
    fn approach_command_position_ziel_startet_autopilot() {
        let mut rig = WarpRig::new();
        // Eigenes Schiff steht bei (0,0,0) (ShipPhysicsState::new());
        // Ziel 50 km entfernt (> 500 m Anflug-Radius).
        rig.send(&ClientMessage::AlignToCommand {
            target: TargetRef::Position([0.0, 0.0, -50_000.0]),
            approach: true,
        });
        assert!(
            rig.approaches.contains_key(&7),
            "Positions-Anflug muss registriert sein"
        );
        assert_eq!(
            rig.approaches
                .get(&7)
                .map(|approach| approach.target_position_m),
            Some(DVec3::new(0.0, 0.0, -50_000.0)),
            "Ziel-Position muss exakt übernommen werden"
        );
        assert!(
            rig.warp_runtimes.is_empty(),
            "Positions-Anflug startet KEINE Warp-Runtime"
        );
    }

    /// v0.1.6.61 (Prompt 6.61): Nicht-finite Koordinaten in
    /// `TargetRef::Position` werden abgelehnt, BEVOR Seed/Physik sie
    /// anfassen (Wire-Validität vor Physik) — der Anflug startet nicht.
    #[test]
    fn approach_command_position_nonfinite_wird_abgelehnt() {
        let mut rig = WarpRig::new();
        rig.send(&ClientMessage::AlignToCommand {
            target: TargetRef::Position([f64::NAN, 0.0, 0.0]),
            approach: true,
        });
        assert!(
            rig.approaches.is_empty(),
            "Nonfinite Position darf keinen Anflug starten"
        );
        assert!(rig.warp_runtimes.is_empty());
    }

    /// v0.1.6.61 (Prompt 6.61): `resolve_warp_aim` löst `Position`
    /// direkt auf (Exklusion 0.0 wie Entity/Bookmark); nicht-finite
    /// Koordinaten liefern `None` (Defense-in-depth — die Caller
    /// lehnen vorher via `validate_target_finite` mit präziser Meldung
    /// ab).
    #[test]
    fn resolve_warp_aim_position_zweig() {
        let mut rig = WarpRig::new();
        let ctx = MessageContext {
            pending_flight_inputs: &mut rig.pending_flight_inputs,
            catalog: &rig.catalog,
            base_ship: &rig.base_ship,
            ship_templates: &mut rig.ship_templates,
            combat: &mut rig.combat,
            world_store: &rig.world_store,
            ship_states: &mut rig.ship_states,
            warp_runtimes: &mut rig.warp_runtimes,
            approaches: &mut rig.approaches,
            warp_mode: rig.warp_mode,
            tick: rig.tick,
        };
        let aim = resolve_warp_aim(&ctx, 7, &TargetRef::Position([1.0, 2.0, 3.0]));
        assert_eq!(
            aim.map(|aim| aim.target_position_m),
            Some(DVec3::new(1.0, 2.0, 3.0)),
            "Positions-Ziel = exakte Ziel-Position"
        );
        assert_eq!(
            aim.map(|aim| aim.exclusion_radius_m),
            Some(0.0),
            "Positions-Ziele haben keinen Standoff-Radius"
        );
        assert!(
            resolve_warp_aim(&ctx, 7, &TargetRef::Position([f64::NAN, 0.0, 0.0])).is_none(),
            "Nonfinite Position darf nicht aufgelöst werden"
        );
    }

    /// v0.1.6.61 (Prompt 6.61): `validate_target_finite` lehnt NaN/±Inf
    /// in `TargetRef::Position` ab; Object/Entity sind immer gültig.
    #[test]
    fn validate_target_finite_lehnt_nonfinite_position_ab() {
        assert!(
            validate_target_finite(&TargetRef::Object("sol_alpha_station".to_string())).is_ok()
        );
        assert!(validate_target_finite(&TargetRef::Entity(42)).is_ok());
        assert!(validate_target_finite(&TargetRef::Position([0.0, 0.0, 0.0])).is_ok());
        assert!(validate_target_finite(&TargetRef::Position([f64::NAN, 0.0, 0.0])).is_err());
        assert!(
            validate_target_finite(&TargetRef::Position([0.0, f64::INFINITY, -f64::INFINITY]))
                .is_err()
        );
    }

    /// `CancelWarpCommand` (Ctrl+Space) bricht auch einen laufenden
    /// Anflug ab — idempotent wie beim Warp.
    #[test]
    fn cancel_warp_command_bricht_anflug_ab() {
        let mut rig = WarpRig::new();
        let mut other = ShipPhysicsState::new();
        other.position = DVec3::new(0.0, 0.0, -50_000.0);
        rig.ship_states.insert(8, other);
        rig.send(&ClientMessage::AlignToCommand {
            target: TargetRef::Entity(8),
            approach: true,
        });
        assert!(rig.approaches.contains_key(&7));

        rig.send(&ClientMessage::CancelWarpCommand);
        assert!(
            rig.approaches.is_empty(),
            "CancelWarpCommand muss den Anflug brechen"
        );
        // Zweites Cancel: No-op (idempotent).
        rig.send(&ClientMessage::CancelWarpCommand);
        assert!(rig.approaches.is_empty());
    }

    /// Ein akzeptierter Warp hat Vorrang: Der Timed-Warp-Start verwirft
    /// einen laufenden Anflug (der Runtime-Tick überschreibt den Flug
    /// deterministisch — beide Autopiloten würden kollidieren).
    #[test]
    fn warp_start_verwirft_laufenden_anflug() {
        let mut rig = WarpRig::new();
        // Ziel weit genug für den Timed-Warp (> 150 km Mindest-
        // reichweite), aber > 500 m — der Anflug läuft zuerst.
        let mut other = ShipPhysicsState::new();
        other.position = DVec3::new(0.0, 0.0, -1_000_000.0);
        rig.ship_states.insert(8, other);
        rig.send(&ClientMessage::AlignToCommand {
            target: TargetRef::Entity(8),
            approach: true,
        });
        assert!(rig.approaches.contains_key(&7));

        rig.send(&ClientMessage::WarpToCommand {
            target: TargetRef::Entity(8),
            range_m: 0.0,
            instant: false,
        });
        assert!(rig.approaches.is_empty(), "Timed-Warp hat Vorrang");
        assert!(rig.warp_runtimes.contains_key(&7), "Runtime muss starten");
    }

    /// Ankunft endet den Autopiloten: Bei Distanz <= 500 m liefert der
    /// nächste Autopilot-Tick `Arrived` (Grenzfall `<=`) — auch bei
    /// hoher Annäherungsgeschwindigkeit zählt Bedingung 1 allein; das
    /// Schiff bremst danach per Trägheitsdämpfer aus.
    #[test]
    fn approach_step_ankunft_mendet_den_autopiloten() {
        let template = test_ship_template();
        let mut state = ShipPhysicsState::new();
        // 400 m vor dem Ziel bei -900 m: Distanz genau 500 m (Grenzfall
        // `<=`) — auch mit 500 m/s Annäherung gilt Bedingung 1 allein.
        state.position = DVec3::new(0.0, 0.0, -400.0);
        state.velocity = Vec3::new(0.0, 0.0, -500.0);
        assert!(matches!(
            approach_step(&state, DVec3::new(0.0, 0.0, -900.0), &template, 1.0 / 30.0),
            ApproachStep::Arrived
        ));
    }

    /// v0.1.6.69 (Nutzer 31.12.): EVE-Approach = Anflug UND HALTEN —
    /// auf dem Arrived-Tick legt der Caller (Runner-Zweig 4a-beta) den
    /// Bremsstoß [`arrive_brake_velocity`] auf die State-Velocity
    /// (`approach_step` bleibt eine pure Funktion); danach steht das
    /// Schiff sofort und die Physik hält den Stand — kein Weitergleiten
    /// wie im alten Trägheitsdämpfer-Zustand (der aus 250 m/s ~2,9 s
    /// brauchte). Ankunftsschwelle unverändert (Bedingung 1: <= 500 m).
    #[test]
    fn arrive_brake_bringt_das_schiff_auf_arrived_zum_stehen() {
        let template = test_ship_template();
        let dt = 1.0 / 30.0;
        let mut state = ShipPhysicsState::new();
        // Limit-Tempo (250 m/s) direkt auf das Ziel; das Ziel liegt auf
        // der 500-m-Ankunftsschwelle — Bedingung 1 gilt allein (Rest-
        // geschwindigkeit ist hier egal), der alte Zustand ließ das
        // Schiff mit voller Geschwindigkeit weitergleiten.
        state.position = DVec3::ZERO;
        state.velocity = Vec3::new(0.0, 0.0, -template.max_speed_m_s);
        let target = DVec3::new(0.0, 0.0, -APPROACH_STOP_DISTANCE_M);

        // Wie der Runner-Zweig 4a-beta: approach_step endet mit Arrived,
        // der Caller bremst (approach_step bleibt pure).
        assert!(
            matches!(
                approach_step(&state, target, &template, dt),
                ApproachStep::Arrived
            ),
            "Ziel liegt auf der 500-m-Schwelle — Arrived erwartet"
        );
        state.velocity = arrive_brake_velocity(state.velocity);
        assert_eq!(
            state.velocity.length(),
            0.0,
            "Bremsstoß muss das Schiff auf Arrived zum Stehen bringen"
        );

        // Physik hält den Stand (Null-Input = Bremszustand): Position
        // driftet über ARRIVE_BRAKE_S nicht weiter (kein Gleiten).
        let ticks = (ARRIVE_BRAKE_S / dt).ceil() as usize;
        for _ in 0..ticks {
            step_ship_physics(&mut state, &template, &FlightInput::default(), dt, 1.0);
        }
        assert_eq!(
            state.velocity.length(),
            0.0,
            "Anflug endet — Schiff steht (kein Weitergleiten)"
        );
        assert_eq!(
            state.position,
            DVec3::ZERO,
            "Position driftet nach dem Stopp nicht weiter"
        );
    }

    /// v0.1.6.65 (Prompt 6.65): Kontinuierlicher Winkelrate-Deckel —
    /// ersetzt den statischen 6.64-Nahzone-Deckel (< 1500 m,
    /// `APPROACH_ROT_FREEZE_DIST_M` entfallen). Die Ziel-Winkelrate
    /// bleibt bei BELIEBIGER Distanz <= max(Floor 8°/s, K·w_dir) und
    /// <= 90°/s: Der Bug überholt den kippenden Ansteuerungsvektor in
    /// jeder Distanz nicht (Vorhang-Oszillation-Fix; Video-Befund
    /// 39–46 s: Pendeln bei Kilometer-Distanz). Test wie vom Prompt:
    /// 500 m UND 3 km mit grosser Quer-Geschwindigkeit, rate <= K·w_dir
    /// (+ Floor-Toleranz); w_dir = 0 => Floor deckelt; Totzone = 0.
    #[test]
    fn deckel_deckt_ziel_winkelrate_kontinuierlich() {
        let template = test_ship_template();
        let accel = template.angular_accel_rad_s2; // frigate_01: 1.5 rad/s²
        let angle = 60.0_f32.to_radians(); // > Deadzone; Stopp-Gesetz ≈ 1.77 rad/s
        let max_rate = 90.0_f32.to_radians();
        let floor = 8.0_f32.to_radians();
        // 3 km mit grosser Quer-Geschwindigkeit (630 m/s, Video-Befund):
        // w_dir = 0.21 rad/s => Cap = max(8°/s, 0.42) = 0.42 rad/s
        // (K·w_dir bindet über dem Floor, unter MAX_RATE).
        let w_mid = 630.0_f32 / 3000.0;
        let mid = approach_desired_rate(angle, accel, w_mid);
        let cap_mid = (2.0 * w_mid).max(floor).min(max_rate);
        assert!(
            mid <= cap_mid + 1e-6,
            "Deckel verletzt (3 km): {mid} > {cap_mid}"
        );
        assert!(
            (mid - 2.0 * w_mid).abs() < 1e-6,
            "3 km: K·w_dir-Cap erwartet: {mid}"
        );
        // 500 m: w_dir = 1.26 rad/s => Cap = min(90°/s, 2.52) = 90°/s
        // (MAX_RATE bindet) — die Obergrenze hält auch hier.
        let w_near = 630.0_f32 / 500.0;
        let near = approach_desired_rate(angle, accel, w_near);
        assert!(
            near <= (2.0 * w_near).max(floor).min(max_rate) + 1e-6,
            "Deckel verletzt (500 m): {near}"
        );
        // Geradsflug (w_dir = 0): Floor deckelt auf 8°/s — der Bug
        // friert nicht ein (6.64 hatte hier 1°/s-Marge).
        let quiet = approach_desired_rate(angle, accel, 0.0);
        assert!(
            (quiet - floor).abs() < 1e-6,
            "w_dir = 0 => Floor 8°/s: {quiet}"
        );
        // Totzone unverändert: desired_rate = 0 (nur Dämpfung bleibt).
        assert_eq!(approach_desired_rate(0.01, accel, w_mid), 0.0);
    }

    /// v0.1.6.65 (Prompt 6.65): Der Winkelrate-Deckel skaliert mit der
    /// Distanz — gleiche Quer-Geschwindigkeit (630 m/s) bei 500 m und
    /// 5 km. Die Kipp-Rate des Ansteuerungsvektors ist w_dir =
    /// v_perp/dist (Distanz im Nenner), der Deckel max(8°/s, 2·w_dir)
    /// damit bei 5 km deutlich kleiner als bei 500 m (Formel-Test; der
    /// 6.64-Deckel war statisch < 1500 m und griff bei Kilometer-
    /// Distanz zu spät — Vorhang-Oszillation blieb).
    #[test]
    fn winkelrate_deckel_skaliert_mit_distanz() {
        let template = test_ship_template();
        let accel = template.angular_accel_rad_s2; // frigate_01: 1.5 rad/s²
        let angle = 60.0_f32.to_radians(); // Stopp-Gesetz ≈ 1.77 rad/s > beide Caps
        let v_perp = 630.0_f32; // Vollgas-Queranteil (Video-Befund 6.65)
        let max_rate = 90.0_f32.to_radians();
        let floor = 8.0_f32.to_radians();
        // 500 m: w_dir = 1.26 rad/s => Cap = min(90°/s, max(8°/s,
        // 2.52)) = 90°/s (MAX_RATE bindet) => rate = MAX_RATE.
        let w_near = v_perp / 500.0;
        let near = approach_desired_rate(angle, accel, w_near);
        assert!(
            (near - max_rate).abs() < 1e-6,
            "500 m: MAX_RATE-Cap erwartet: {near}"
        );
        // 5 km: w_dir = 0.126 rad/s => Cap = max(8°/s, 0.252) =
        // 0.252 rad/s (K·w_dir bindet über dem Floor) => rate = 0.252.
        let w_far = v_perp / 5000.0;
        let far = approach_desired_rate(angle, accel, w_far);
        assert!(
            (far - 2.0 * w_far).abs() < 1e-6,
            "5 km: K·w_dir-Cap erwartet: {far}"
        );
        assert!(
            far < near,
            "Deckel bei 5 km muss kleiner sein als bei 500 m"
        );
        assert!(
            far > floor,
            "Fixture: K·w_dir muss über dem Floor liegen: {far}"
        );
    }

    /// v0.1.6.64 (Prompt 6.64): Bremsprofil — der Schub rampet linear
    /// gegen die Bremsdistanz `v² / (2·a_brake)` (a_brake wie der
    /// Physik-Bremszustand), statt bis 500 m Vollschub zu geben:
    /// dist gross -> volle FRAC; dist = brake_dist/2 -> halbe FRAC;
    /// dist >= 2·brake_dist -> volle FRAC.
    #[test]
    fn bremsprofil_rampet_schub_gegen_bremsdistanz() {
        let template = test_ship_template();
        let speed = 170.0_f32;
        // a_brake = 0.85 · 250 / 2.5 = 85 m/s² (physics.rs-Formel);
        // brake_dist = 170² / (2·85) = 170 m.
        let a_brake =
            f64::from(template.inertia_damping * template.max_speed_m_s / BRAKE_STOP_SECONDS);
        let brake_dist = f64::from(speed * speed) / (2.0 * a_brake);
        assert!((brake_dist - 170.0).abs() < 0.01, "Fixture: {brake_dist}");
        // Angleichung isoliert: angle = 0 => Gating-Faktor 1.
        let full = approach_thrust_scale(10_000.0, speed, 0.0, &template);
        assert!(
            (full - APPROACH_THROTTLE_FRAC).abs() < 1e-6,
            "dist gross -> volle FRAC: {full}"
        );
        let half = approach_thrust_scale(brake_dist / 2.0, speed, 0.0, &template);
        assert!(
            (half - APPROACH_THROTTLE_FRAC / 2.0).abs() < 1e-3,
            "dist = brake_dist/2 -> halbe FRAC: {half}"
        );
        let double = approach_thrust_scale(brake_dist * 2.0, speed, 0.0, &template);
        assert!(
            (double - APPROACH_THROTTLE_FRAC).abs() < 1e-6,
            "dist >= 2·brake_dist -> volle FRAC: {double}"
        );
        // Stillstand: brake_dist = 0 => kein Bremsbedarf, volle FRAC.
        let stopped = approach_thrust_scale(10_000.0, 0.0, 0.0, &template);
        assert!((stopped - APPROACH_THROTTLE_FRAC).abs() < 1e-6);
    }

    /// v0.1.6.64 (Prompt 6.64): Stabile Drehachse bei der
    /// Großwinkel-Wende (6.10-Nachtrag: Leerraum-Klick aus der auf-
    /// das-Tor-ausgerichteten Position, Ziel ~180° HINTER dem
    /// Schiff). Während `forward` die Wende rotiert, leitet die
    /// Achse aus der festen Welt-Referenz `dir × UP` ab — sie darf
    /// NICHT diskontinuierlich springen (alter Code:
    /// Hilfsachsen-Y/X-Sprung beim Überschreiten der `forward.y`-
    /// Schwelle 0.9). Normalwinkel bleiben unverändert `forward × dir`.
    #[test]
    fn drehabse_stabil_bei_grosswender_wende() {
        // Ziel in +Z; Bug startet exakt entgegen (Winkel π,
        // Anflugwinkel ~180°).
        let dir = Vec3::Z;
        let forward0 = Vec3::NEG_Z;
        let first = approach_rotation_axis(forward0, dir, std::f32::consts::PI);
        assert!(
            (first.length() - 1.0).abs() < 1e-6,
            "Achse muss normiert sein"
        );
        // Wende in kleinen Schritten um Y: forward rotiert auf die
        // Zielrichtung zu; der Winkel bleibt > 150° (stabiler Zweig).
        for step in 1..=5 {
            let t = step as f32 * 5.0_f32.to_radians();
            let forward = Quat::from_axis_angle(Vec3::Y, t) * forward0;
            let angle = forward.dot(dir).clamp(-1.0, 1.0).acos();
            assert!(
                angle > APPROACH_STABLE_AXIS_ANGLE_DEG.to_radians(),
                "Fixture muss im Großwinkel-Bereich bleiben (Schritt {step})"
            );
            let axis = approach_rotation_axis(forward, dir, angle);
            assert!(
                axis.dot(first) > 0.999,
                "Drehachse darf bei der Wende nicht springen (Schritt {step}): {axis} vs {first}"
            );
        }
        // Normalwinkel (30°): unverändert `forward × dir` (kürzester Weg).
        let forward30 = Vec3::new(0.5, 0.0, 0.866_025_4).normalize();
        let axis30 = approach_rotation_axis(forward30, dir, 30.0_f32.to_radians());
        let expected30 = forward30.cross(dir).normalize();
        assert!(
            (axis30 - expected30).length() < 1e-6,
            "Normalwinkel: Achse muss forward × dir bleiben: {axis30}"
        );
    }

    /// v0.1.6.64 (Prompt 6.64): Schub-Gating skaliert den Schub mit
    /// der Bug-Ausrichtung (erst ausrichten, dann beschleunigen):
    /// angle ~0 -> ~volle FRAC; angle ~π/2 -> ~halbe FRAC; angle ~π
    /// -> ~0 — das Schiff beschleunigt nicht mehr während der Wende
    /// (die velocity-ausgerichtete Chase-Cam pendelt nicht mehr mit).
    #[test]
    fn schub_gating_skaliert_mit_winkel() {
        let template = test_ship_template();
        // Bremsprofil isoliert: speed = 0 => brake_dist = 0 => Faktor 1.
        let dist = 10_000.0;
        let aligned = approach_thrust_scale(dist, 0.0, 0.0, &template);
        assert!(
            (aligned - APPROACH_THROTTLE_FRAC).abs() < 1e-6,
            "angle ~0 -> volle FRAC: {aligned}"
        );
        let quarter = approach_thrust_scale(dist, 0.0, std::f32::consts::FRAC_PI_2, &template);
        assert!(
            (quarter - APPROACH_THROTTLE_FRAC / 2.0).abs() < 1e-6,
            "angle ~π/2 -> halbe FRAC: {quarter}"
        );
        let behind = approach_thrust_scale(dist, 0.0, std::f32::consts::PI, &template);
        assert!(behind.abs() < 1e-6, "angle ~π -> kein Schub: {behind}");
    }

    /// v0.1.6.59 (Prompt 6.59): Das per-Kommando-Flag `instant` springt
    /// auch im Produktions-Modus `Timed` sofort an den
    /// `ranged_dropout_position`-Punkt — ohne Runtime-Eintrag und ohne
    /// Energie-Abbuchung; einen parallel laufenden Timed-Warp verwirft
    /// der Instant-Zweig (sonst würde der Runtime-Tick die Sprung-
    /// Position sofort überschreiben). Ein Kommando mit `instant =
    /// false` startet danach weiterhin die Timed-Runtime (der Modus
    /// selbst bleibt unverändert `Timed`).
    #[test]
    fn warp_instant_flag_im_timed_modus_springt_sofort() {
        let mut rig = WarpRig::new();
        // Modus bleibt der Produktions-Default `Timed` (WarpRig::new).
        assert_eq!(rig.warp_mode, WarpMode::Timed);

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
        let expected = ranged_dropout_position(
            target_seed(&target),
            aim.target_position_m,
            aim.exclusion_radius_m,
            0.0,
        );
        let expected_v3 = DVec3::new(expected.x, expected.y, expected.z);
        let capacitor_before = rig.combat.capacitor_gj(7);

        // 1) WarpToCommand mit instant=true: Sofort-Sprung statt Timed-Flug.
        rig.send(&ClientMessage::WarpToCommand {
            target,
            range_m: 0.0,
            instant: true,
        });
        assert!(
            rig.warp_runtimes.is_empty(),
            "instant-Kommando darf keine Runtime anlegen"
        );
        let position = rig.ship_states[&7].position;
        assert!(
            (position - expected_v3).length() < 0.5,
            "instant muss an den Streu-Punkt springen: {position} vs {expected_v3}"
        );
        assert_eq!(
            rig.ship_states[&7].velocity,
            Vec3::ZERO,
            "Physik endet nach dem instant-Sprung im Ruhezustand"
        );
        assert_eq!(
            rig.combat.capacitor_gj(7),
            capacitor_before,
            "instant springt ohne Energie-Abbuchung"
        );

        // 2) WarpToPositionCommand mit instant=true: ebenso Sofort-Sprung.
        const POSITION_M: [f64; 3] = [1_000_000.0, 2_000_000.0, 3_000_000.0];
        let position_m = DVec3::new(POSITION_M[0], POSITION_M[1], POSITION_M[2]);
        let expected_pos = ranged_dropout_position(position_seed(position_m), position_m, 0.0, 0.0);
        let expected_pos_v3 = DVec3::new(expected_pos.x, expected_pos.y, expected_pos.z);
        rig.send(&ClientMessage::WarpToPositionCommand {
            position_m_f64: POSITION_M,
            range_m: 0.0,
            instant: true,
        });
        assert!(rig.warp_runtimes.is_empty());
        assert!(
            (rig.ship_states[&7].position - expected_pos_v3).length() < 0.5,
            "instant-Positions-Warp muss an den Streu-Punkt springen"
        );
        assert_eq!(
            rig.combat.capacitor_gj(7),
            capacitor_before,
            "instant-Positions-Warp bucht ebenfalls nicht ab"
        );

        // 3) Laufender Timed-Warp wird durch instant verworfen; ein
        //    Kommando mit instant=false startet danach weiterhin die
        //    Runtime (Modus bleibt Timed).
        rig.ship_states.insert(8, ShipPhysicsState::new());
        rig.ship_states
            .get_mut(&8)
            .expect("Ziel-Schiff muss registriert sein")
            .position = DVec3::new(0.0, 0.0, -1_000_000.0);
        let entity_target = TargetRef::Entity(8);
        rig.send(&ClientMessage::WarpToCommand {
            target: entity_target.clone(),
            range_m: 0.0,
            instant: false,
        });
        assert_eq!(
            rig.warp_runtimes.get(&7).map(WarpRuntime::phase),
            Some(WarpRuntimePhase::Aligning),
            "instant=false startet weiterhin die Timed-Runtime"
        );
        rig.send(&ClientMessage::WarpToCommand {
            target: entity_target,
            range_m: 0.0,
            instant: true,
        });
        assert!(
            rig.warp_runtimes.is_empty(),
            "instant muss einen laufenden Timed-Warp verwerfen"
        );
        assert_eq!(
            rig.combat.capacitor_gj(7),
            capacitor_before,
            "Abbruch des Timed-Warps vor dem Gate-Pass bucht nicht ab"
        );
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
            instant: false,
        });
        assert!(rig.warp_runtimes.is_empty());
        assert_eq!(rig.ship_states[&7].position, DVec3::ZERO);

        // Eigene Position als Entity-Ziel: Distanz 0 -> TargetTooClose;
        // der Runtime-Eintrag wird wieder entfernt (keine Zombie-Runtime).
        rig.send(&ClientMessage::WarpToCommand {
            target: TargetRef::Entity(7),
            range_m: 0.0,
            instant: false,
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
            instant: false,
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
                instant: false,
            });
            assert_eq!(rig.ship_states[&7].position, DVec3::ZERO, "Range {range_m}");
            assert!(rig.warp_runtimes.is_empty(), "Range {range_m}");
        }
        let mut rig = WarpRig::new();
        rig.warp_mode = WarpMode::Instant;
        rig.send(&ClientMessage::WarpToPositionCommand {
            position_m_f64: [f64::NAN, 0.0, 0.0],
            range_m: 0.0,
            instant: false,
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
            instant: false,
        });
        let first = rig_a.ship_states[&7].position;
        assert!(rig_a.warp_runtimes.is_empty());

        let mut rig_b = WarpRig::new();
        rig_b.warp_mode = WarpMode::Instant;
        rig_b.send(&ClientMessage::WarpToPositionCommand {
            position_m_f64: POSITION_M,
            range_m: RANGE_M,
            instant: false,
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
