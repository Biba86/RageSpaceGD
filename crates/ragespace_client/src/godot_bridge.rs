//! Godot-4-GDExtension-Bruecke (Schritt 3.1, v0.3.0).
//!
//! Macht [`NetClient`](crate::net::NetClient) als Godot-Klasse `NetworkNode`
//! sichtbar und fuer GDScript nutzbar:
//!
//! * **Signale** (im Testprojekt `godot/scenes/main.gd` verbunden):
//!   * `connected` / `disconnected` — werden genau einmal pro
//!     Verbindungsuebergang emittiert (nicht pro Frame),
//!   * `world_snapshot_received(snapshot)` — pro empfangenem 30-Hz-World-
//!     Snapshot des Servers; Payload als ungetyptes Godot-`Dictionary`
//!     (siehe [`snapshot_dictionary`]), damit GDScript das Ergebnis ohne
//!     eigenen Custom-Type konsumieren kann; v0.4.2 (Prompt 4.3) traegt
//!     zusaetzlich den Schluessel `locked_target` (lokal gesperrtes Ziel),
//!     v0.5.0 (Prompt 5.1) `system_id`/`zone_id` (Zone des Snapshots),
//!   * `fitting_result_received(success, message)`,
//!     `combat_result_received(success, message)`,
//!     `warp_result_received(success, message)` und
//!     `hangar_result_received(success, message)` — v0.4.2 (Prompt 4.3) /
//!     v0.5.0 (Prompt 5.1) / v0.5.2 (Prompt 5.3): Serverantworten auf
//!     `send_fitting`, die Kampf-/Bergbau-Befehle, Warp/Sprungtor bzw.
//!     Hangar-Transfers; `message` ist die Fehlermeldung des Servers
//!     (bei Erfolg leer).
//! * **`#[func]`-Methoden:** `connect_to_server()`,
//!   `disconnect_from_server()`, `send_flight_input(thrust, rotation)`,
//!   `is_server_connected()` und v0.3.2 (Prompt 3.3): `get_client_id()`;
//!   v0.4.1 (Prompt 4.2): `lock_target(target)`, `fire_weapons()`,
//!   `start_mining()` und `stop_mining()` (serverautoritativer Kampf-/
//!   Bergbau-Befehl, Antwort des Servers via `CombatResult`);
//!   v0.4.2 (Prompt 4.3): `send_fitting(high, mid, low)`,
//!   `get_locked_target()`, `get_module_catalog()` und
//!   `get_ship_slot_counts(template_id)` (Fitting-Fenster + Kampf-HUD);
//!   v0.5.0 (Prompt 5.1): `warp_to_zone(zone_id)` und
//!   `activate_stargate(gate_id)` (Warp/Sprungtor, Antwort des Servers
//!   via `warp_result_received`).
//!   v0.5.2 (Prompt 5.3): `send_hangar_transfer(item_id, quantity,
//!   to_hangar)` (Hangar-Transfer andockbar, Antwort des Servers via
//!   `hangar_result_received`).
//!   v0.5.3 (Prompt 5.4): `get_loaded_mods()` (alle im Repo-`mods/`-
//!   Overlay gefundenen Mods — client-seitiger Handshake-Check; dieselbe
//!   Liste wie `GET /api/mods` des Servers).
//!   v0.1.5.6 (Prompt 5.7): `toggle_cruise(active)` (Cruise-Engine-
//!   Tastenzustand; serverautoritative Zustandsmaschine, Phase via
//!   Snapshot-Schluessel `cruise_state` zurueck).
//!   v0.1.6.3 (Prompt 6.1a.2): `get_space_objects()` (alle SpaceObjects
//!   des Katalogs als VarArray aus Dictionaries — Key-Schema und
//!   Projektion siehe [`crate::space_bridge`]).
//!   v0.1.6.28 (Prompt 6.8c): `warp_to_target(entity_id, range_m)`,
//!   `warp_to_object(object_id, range_m)`, `align_to_target(entity_id)`,
//!   `align_to_object(object_id)` und `cancel_warp()` (server-
//!   autoritischer 4-Phasen-Warp; Phase via Signal
//!   `warp_telemetry_received`, Fehler via `warp_result_received`).
//!   v0.1.6.29 (Prompt 6.8d): `warp_to_position(position, range_m)`
//!   (Bookmark-Warp zu einer reinen Welt-Position).
//!   v0.1.6.59 (Prompt 6.59): `warp_to_target`/`warp_to_object`/
//!   `warp_to_position` erhalten den dritten Parameter `instant`
//!   (Sofort-Sprung per Kommando, auch im serverseitigen `Timed`-Modus).
//!   v0.1.6.60 (Prompt 6.60): `align_to_target`/`align_to_object`
//!   erhalten den Parameter `approach` (serverautoritativer Anflug-
//!   autopilot statt Warp-Runtime — sichtbarer Anflug zum Ziel).
//!   v0.1.6.61 (Prompt 6.61): `align_to_position(x, y, z)` (Anflug-
//!   autopilot auf eine absolute Welt-Position — Doppelklick in den
//!   Leerraum der Weltraum-Szene; Wire `TargetRef::Position`).
//!   v0.1.6.69 (Prompt 6.69): `get_ship_max_speed_m_s(template_id)`
//!   (Limitspeed-Basis für das HUD-Velocity-Prozent; derselbe
//!   OnceLock-Katalog wie `get_ship_slot_counts`).
//! * **Frame-Loop:** `INode::process(delta)` treibt [`NetClient::update`] —
//!   `NetClient` besitzt bewusst keine eigenen Threads/Timer (siehe
//!   `net.rs`); das Godot-Frametempo ist der Ticker.
//!
//! Die Extension wird ueber `godot/ragespace.gdextension` geladen
//! (`entry_symbol = "gdext_rust_init"` — der Standard-Symbolname des
//! [`gdextension`]-Makros; siehe [`RageSpaceExtension`] unten).

use std::net::SocketAddr;
use std::sync::OnceLock;
use std::time::Instant;

use glam::Vec3;
use godot::classes::INode;
use godot::prelude::*;

use ragespace_shared::{
    AsteroidSnapshot, GameCatalog, ModuleKind, ServerMessage, ShipFitting, ShipSnapshot, SlotType,
    TargetRef, WarpTelemetryPhase, WreckSnapshot,
};

use crate::net::NetClient;

/// Zieladresse des Dedikation-Servers (UDP; `PROTOCOL_ID` und Wire-Format
/// kommen aus `ragespace_shared`, der Server-Start aus `ragespace_server`).
const SERVER_ADDR: &str = "127.0.0.1:5000";

/// `log`-Adapter, der alle Aufzeichnungen ab Trace-Level nach stderr
/// schreibt (fester Bestandteil seit Prompt 3.2 / v0.3.1).
///
/// Annahme beim Einfuehren: renet, renet_netcode und renetcode melden
/// Verbindungsprobleme ueber das `log`-Crate (z. B.
/// `log::debug!("Discarded packet from unknown server ..")` in
/// renet_netcode/src/client.rs); ohne installierten Subscriber
/// verpuffen diese Meldungen unter Godot.
///
/// Empirisch hat sich das **nicht** bestaetigt: Mit aktivem Adapter
/// (Kontrolle: eine eigene `TRACE`-Zeile des Adapters erschien in der
/// Godot-Konsole) und `RUST_LOG=debug` lieferte renet/renet_netcode/
/// renetcode keine einzigen Meldungen. Vermutlich loggen sie ueber
/// `tracing` statt `log`, oder die relevanten Aufrufpfade werden nie
/// erreicht. Der Adapter bleibt deshalb als guenstige Diagnose-Safety-
/// Net installiert — er faengt jede `log`-Ausgabe (auch kuenftiger
/// eigener Crates).
struct StderrLogAdapter;

impl log::Log for StderrLogAdapter {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() <= log::Level::Trace
    }

    fn log(&self, record: &log::Record) {
        eprintln!("[{} {}] {}", record.level(), record.target(), record.args());
    }

    fn flush(&self) {}
}

/// Installiert den stderr-Log-Adapter genau einmal (idempotent via `Once`).
///
/// Bewusst `log::set_logger` mit statischer Referenz statt
/// `set_boxed_logger` — letzteres verlangt das `alloc`-Feature von `log`,
/// das hier nicht aktiviert ist.
fn install_log_subscriber() {
    use std::sync::Once;
    static ONCE: Once = Once::new();
    static LOGGER: StderrLogAdapter = StderrLogAdapter;
    ONCE.call_once(|| {
        if log::set_logger(&LOGGER).is_ok() {
            log::set_max_level(log::LevelFilter::Trace);
        }
    });
}

/// Godot-Einstiegspunkt der GDExtension.
///
/// Das [`gdextension`]-Macro generiert die von Godot zu ladende Init-
/// Funktion `gdext_rust_init` (Standard-Symbolname des Makros, per
/// `nm -D` in der gebauten .so verifiziert). [`ExtensionLibrary`] benoetigt
/// keine eigenen Methoden — alle Trait-Methoden haben Default-
/// Implementierungen.
pub struct RageSpaceExtension;

#[gdextension]
unsafe impl ExtensionLibrary for RageSpaceExtension {}

/// Godot-Klasse `NetworkNode` (Basis: `Node`) — duenne, frame-getriebene
/// Huellschale um [`NetClient`].
///
/// Server-Autoritaet: Alle Spiellogik (Physik, Kollisionen) rechnet
/// serverseitig in `ragespace_server`; dieser Knoten leitet nur Inputs
/// weiter und gibt Welt-Zustaende als Snapshots an GDScript zurueck.
#[derive(GodotClass)]
#[class(base = Node)]
pub struct NetworkNode {
    /// Godot-Basishandle — fuer `self.signals()` zwingend erforderlich.
    base: Base<Node>,

    /// Der eigentliche Netzwerk-Client. Wird beim ersten
    /// `connect_to_server()` erzeugt (lazy), damit ein im Baum
    /// platzierter Knoten keine Seiteneffekte hat, solange er nicht
    /// verbunden ist. Nach einem Transport-Fehler wieder `None` (net.rs:
    /// "Client verwerfen oder neu verbinden").
    client: Option<NetClient>,

    /// Merkt den letzten Verbindungsstatus, damit `connected` /
    /// `disconnected` genau einmal pro Uebergang emittiert werden.
    was_connected: bool,

    /// v0.4.2 (Prompt 4.3): `entity_id` des lokal gesperrten Ziels
    /// (`-1` = keines).
    ///
    /// Bewusst client-lokal: Der Server-Snapshot traegt kein
    /// Ziel-Lock-Feld (der Lock wirkt serverseitig nur bei
    /// `FireWeapons`/`StartMining`). Die Bridge merkt sich das Ziel
    /// nach erfolgreichem `lock_target()` und spiegelt es als
    /// `"locked_target"`-Schluessel jedes Snapshots (siehe
    /// [`snapshot_dictionary`]); bei Trennung zurueckgesetzt.
    locked_target: i64,

    /// Wall-Clock-Zeitstempel des letzten `process`-Aufrufs.
    ///
    /// renet/renetcode zaehlen das an [`NetClient::update`] uebergebene
    /// `delta` in ihre interne Zeit hoch. Damit der Handshake nicht vom
    /// Godot-Frametempo abhaengt (Headless-Busy-Loop, `--fixed-fps`,
    /// Fast-Forward), treibt [`NetworkNode::process`] den Client mit der
    /// *tatsaechlich* vergangenen Wanduhr-Zeit statt mit Godots `delta`
    /// an — siehe net.rs „Pacing-Wichtig".
    last_update: Instant,
}

#[godot_api]
impl NetworkNode {
    /// Signal: Der Netcode-Handshake mit dem Server ist abgeschlossen.
    #[signal]
    fn connected();

    /// Signal: Die Verbindung zum Server ist getrennt worden (Server-
    /// Shutdown, [`NetworkNode::disconnect_from_server`] oder ein
    /// Transport-Fehler).
    #[signal]
    fn disconnected();

    /// Signal: Ein 30-Hz-World-Snapshot des Servers ist eingetroffen.
    ///
    /// `snapshot` ist ein ungetyptes Godot-`Dictionary`:
    /// `{ "ship_count": int, "ships": [ ... ], "asteroid_count": int,
    /// "asteroids": [ ... ], "wreck_count": int, "wrecks": [ ... ] }`
    /// (Details siehe [`snapshot_dictionary`]); v0.4.1 (Prompt 4.2)
    /// ergänzen die HP-Kaskade pro Schiff sowie die Asteroiden- und
    /// Wrack-Listen; v0.4.2 (Prompt 4.3) ergänzt den Schlüssel
    /// `locked_target` (lokal gesperrtes Ziel, `-1` = keines).
    #[signal]
    fn world_snapshot_received(snapshot: VarDictionary);

    /// Signal: Server-Antwort auf [`NetworkNode::send_fitting`]
    /// (`ServerMessage::FittingResult`).
    ///
    /// `success` = Fitting serverseitig validiert und übernommen;
    /// `message` = Fehlermeldung des Servers bei Ablehnung (sonst
    /// leer). v0.4.2 (Prompt 4.3) — Datenquelle für das Fitting-Fenster.
    #[signal]
    fn fitting_result_received(success: bool, message: String);

    /// Signal: Server-Antwort auf die Kampf-/Bergbau-Befehle
    /// (`ServerMessage::CombatResult`).
    ///
    /// `success` = Befehl serverseitig übernommen/ausgeführt;
    /// `message` = Fehlermeldung des Servers bei Ablehnung (z. B. Ziel
    /// zerstört/außer Reichweite, Capacitor leer; sonst leer).
    /// v0.4.2 (Prompt 4.3) — Datenquelle für das Kampf-HUD.
    #[signal]
    fn combat_result_received(success: bool, message: String);

    /// Signal: Server-Antwort auf [`NetworkNode::warp_to_zone`] bzw.
    /// [`NetworkNode::activate_stargate`] (`ServerMessage::WarpResult`).
    ///
    /// `success` = Warp/Sprungtor-Sprung serverseitig angewendet (das
    /// Schiff steht jetzt in der neuen Zone; Physik-Geschwindigkeit auf
    /// null zurückgesetzt);
    /// `message` = Fehlermeldung des Servers bei Ablehnung (z. B. unbekannte
    /// Zone/unbekanntes Sprungtor, nicht in der Tor-Zone; sonst leer).
    /// v0.5.0 (Prompt 5.1) — Datenquelle für Warp-/Sprungtor-Feedback.
    #[signal]
    fn warp_result_received(success: bool, message: String);

    /// Signal: Telemetrie-Snapshot des serverautoritären 4-Phasen-Warps
    /// (`ServerMessage::WarpTelemetry`, Routine ~5 Hz unzuverlässig,
    /// Endzustände zuverlässig).
    ///
    /// `phase` ist der Kleinbuchstaben-Name der Wire-Phase — eine von
    /// `idle`/`aligning`/`accelerating`/`cruising`/`decelerating`/
    /// `dropout`/`done`; `speed_mps` das aktuelle Tempo (m/s, f64),
    /// `remaining_m` die Restdistanz zum Streu-Punkt (m, f64) und
    /// `progress` der Fortschritt des Plans in [0, 1]. v0.1.6.28
    /// (Prompt 6.8c) — Datenquelle für `warp_hud.gd` + `warp_fx.gd`;
    /// Fehler (z. B. Align-Verletzung, Exklusions-Sphäre, Kosten) kommen
    /// weiterhin über `warp_result_received`.
    #[signal]
    fn warp_telemetry_received(phase: String, speed_mps: f64, remaining_m: f64, progress: f64);

    /// Signal: Server-Antwort auf [`NetworkNode::send_hangar_transfer`]
    /// (`ServerMessage::HangarResult`).
    ///
    /// `success` = Transfer serverseitig gebucht (Menge zwischen
    /// Laderaum und dem Hangar der Raumstation-Zone umgebucht);
    /// `message` = Fehlermeldung des Servers bei Ablehnung (z. B.
    /// nicht andockbar, zu wenig Bestand an der Quelle, Frachtraum-
    /// Überladung; sonst leer). v0.5.2 (Prompt 5.3) — Datenquelle für
    /// das Hangar-UI-Feedback.
    #[signal]
    fn hangar_result_received(success: bool, message: String);

    /// Verbindet (asynchron) mit [`SERVER_ADDR`].
    ///
    /// `true` = Verbindungsaufbau initiiert bzw. bereits verbunden; der
    /// Handshake laeuft asynchron in `INode::process` — das
    /// `connected`-Signal meldet den Abschluss. `false` = Socket- oder
    /// Adress-Fehler (ausfuehrlich per `godot_error!` geloggt).
    #[func]
    pub fn connect_to_server(&mut self) -> bool {
        if self.is_server_connected() {
            return true;
        }

        let server_addr: SocketAddr = match SERVER_ADDR.parse() {
            Ok(addr) => addr,
            Err(err) => {
                godot_error!("NetworkNode: Ungueltige Server-Adresse \"{SERVER_ADDR}\": {err}");
                return false;
            }
        };

        match NetClient::connect(server_addr) {
            Ok(client) => {
                self.client = Some(client);
                self.was_connected = false;
                // v0.4.2: Neue Sitzung — ein alter Ziel-Lock waere weg.
                self.locked_target = -1;
                // Frischen Wall-Clock-Referenzpunkt setzen, damit der erste
                // `update` nach dem Connect ein kleines delta sieht (siehe
                // `process` / `last_update`).
                self.last_update = Instant::now();
                true
            }
            Err(err) => {
                godot_error!("NetworkNode: Verbindung zu {SERVER_ADDR} fehlgeschlagen: {err}");
                false
            }
        }
    }

    /// Trennt die Server-Verbindung (Disconnect-Packet sofort).
    ///
    /// Das `disconnected`-Signal emittiert `INode::process`, sobald der
    /// Transport die Trennung bestaetigt (bzw. `update` ein `Err` liefert).
    #[func]
    pub fn disconnect_from_server(&mut self) {
        if let Some(client) = &mut self.client {
            client.disconnect();
        }
    }

    /// Leitet einen 6-DOF-Steuer-Input an den Server weiter
    /// (`ClientMessage::FlightInput`, unzuverlaessiger Channel).
    ///
    /// `thrust`/`rotation` leben im lokalen Schiffsraum (rechtshaendig,
    /// `-Z` = vorwaerts; serverseitiges Clamping auf `[-1, 1]`, siehe
    /// `ragespace_shared::physics`). `false` = nicht verbunden oder
    /// Encode-Fehler.
    #[func]
    pub fn send_flight_input(&mut self, thrust: Vector3, rotation: Vector3) -> bool {
        let Some(client) = &mut self.client else {
            return false;
        };

        // glam <-> Godot: Komponenten 1:1 (beide rechtshaendig, f32).
        let thrust = Vec3::new(thrust.x, thrust.y, thrust.z);
        let rotation = Vec3::new(rotation.x, rotation.y, rotation.z);

        client.send_flight_input(thrust, rotation).is_ok()
    }

    /// `true`, solange der Handshake abgeschlossen ist und die Verbindung
    /// besteht (Spiegel von [`NetClient::is_connected`]).
    #[func]
    pub fn is_server_connected(&self) -> bool {
        self.client
            .as_ref()
            .is_some_and(|client| client.is_connected())
    }

    /// v0.3.2 (Prompt 3.3): Die vom Server uebernommene Client-ID —
    /// gleichbedeutend mit der `entity_id` des eigenen Schiffs in einem
    /// `WorldSnapshot` (serverseitig fuehrt `ragespace_server::net` den
    /// Physik-Zustand pro renet-Client-ID und setzt sie als `entity_id`
    /// ein). `-1` = noch kein Client vorhanden/verbunden — GDScript kann
    /// das eigene Schiff dann (z. B. fuer die Verfolgekamera) noch nicht
    /// zuordnen.
    #[func]
    pub fn get_client_id(&self) -> i64 {
        match &self.client {
            Some(client) => client.client_id() as i64,
            None => -1,
        }
    }

    /// v0.4.1 (Prompt 4.2): Setzt den serverautoritativen Ziel-Lock
    /// (`ClientMessage::LockTarget`, zuverlässiger Channel).
    ///
    /// `target` ist die `entity_id` eines Schiffes oder Asteroiden aus
    /// dem letzten `WorldSnapshot`. Der Server validiert (Existenz,
    /// nicht das eigene Schiff) und antwortet mit `CombatResult` —
    /// dessen Konsum erfolgt seit v0.4.2 (Prompt 4.3) über das Signal
    /// `combat_result_received`. `false` = nicht verbunden, ungültige
    /// ID oder Encode-Fehler.
    ///
    /// v0.4.2 (Prompt 4.3): Bei Erfolg wird `target` als lokal
    /// gesperrtes Ziel vormerkt (`get_locked_target()` bzw. Snapshot-
    /// Schluessel `"locked_target"`). Der serverautoritative Lock
    /// besteht bis zum naechsten `lock_target()`.
    #[func]
    pub fn lock_target(&mut self, target: i64) -> bool {
        if target < 0 {
            godot_error!("NetworkNode: Ungueltige Ziel-entity_id {target} (erwartet >= 0).");
            return false;
        }
        let Some(client) = &mut self.client else {
            return false;
        };
        let ok = client.send_lock_target(target as u64).is_ok();
        if ok {
            self.locked_target = target;
        }
        ok
    }

    /// v0.4.1 (Prompt 4.2): Feuert alle Waffen-Module in Reichweite
    /// (`ClientMessage::FireWeapons`, zuverlässiger Channel). Der Server
    /// berechnet die Salve (Schaden-Kaskade Schild -> Panzerung ->
    /// Rumpf, Capacitor-Kosten, ggf. Wrack-Spawn) und antwortet mit
    /// `CombatResult`. `false` = nicht verbunden oder Encode-Fehler.
    #[func]
    pub fn fire_weapons(&mut self) -> bool {
        let Some(client) = &mut self.client else {
            return false;
        };
        client.send_fire_weapons().is_ok()
    }

    /// v0.4.1 (Prompt 4.2): Aktiviert die Bergbau-Laser gegen den
    /// gesperrten Asteroiden (`ClientMessage::StartMining`, zuverlässiger
    /// Channel). Der Server prüft Ziel-Kategorie (muss Asteroid sein) +
    /// Reichweite und antwortet mit `CombatResult`; der Schaden fließt
    /// serverseitig pro Tick. `false` = nicht verbunden oder
    /// Encode-Fehler.
    #[func]
    pub fn start_mining(&mut self) -> bool {
        let Some(client) = &mut self.client else {
            return false;
        };
        client.send_start_mining().is_ok()
    }

    /// v0.4.1 (Prompt 4.2): Stoppt den aktiven Bergbau
    /// (`ClientMessage::StopMining`, zuverlässiger Channel, serverseitig
    /// idempotent). `false` = nicht verbunden oder Encode-Fehler.
    #[func]
    pub fn stop_mining(&mut self) -> bool {
        let Some(client) = &mut self.client else {
            return false;
        };
        client.send_stop_mining().is_ok()
    }

    /// v0.1.5.6 (Prompt 5.7): Sendet den rohen Cruise-Tasten-Zustand
    /// (`ClientMessage::ToggleCruise`, zuverlässiger Channel). `true` =
    /// Taste gedrueckt (Lade-Vorgang; nach 1,5 s Boost mit erhoehtem
    /// Schub-Limit, Waffen/Bergbau gesperrt), `false` = Taste geloest
    /// (Entladen, 2,0 s bis `Off`). Es gibt keine dedizierte Antwort —
    /// die Phase laeuft ueber den Snapshot-Schluessel `"cruise_state"`
    /// (0=aus, 1=laedt, 2=aktiv, 3=entlaedt) zurueck. `false` = nicht
    /// verbunden oder Encode-Fehler.
    #[func]
    pub fn toggle_cruise(&mut self, active: bool) -> bool {
        let Some(client) = &mut self.client else {
            return false;
        };
        client.send_toggle_cruise(active).is_ok()
    }

    /// v0.5.0 (Prompt 5.1): Warp in eine andere Zone desselben Systems
    /// (`ClientMessage::WarpToZone`, zuverlässiger Channel).
    ///
    /// `zone_id` muss eine Zone des aktuellen Systems sein (Katalog); der
    /// Server hebt aktive Kampf-Aufträge auf, setzt die Physik-
    /// Geschwindigkeit zurück (das Schiff wird „umplatziert\") und
    /// antwortet mit `WarpResult` — Konsum über das Signal
    /// `warp_result_received`. `false` = nicht verbunden oder
    /// Encode-Fehler.
    #[func]
    pub fn warp_to_zone(&mut self, zone_id: String) -> bool {
        let Some(client) = &mut self.client else {
            return false;
        };
        client.send_warp_to_zone(&zone_id).is_ok()
    }

    /// v0.5.0 (Prompt 5.1): Sprung durch ein Sprungtor in ein anderes
    /// System (`ClientMessage::ActivateStargate`, zuverlässiger Channel).
    ///
    /// `gate_id` muss ein Sprungtor des Katalogs sein; der Server
    /// validiert, dass der Client in der Zone des Tores steht und sich
    /// in der Jump-Proximity (<= 2500 m) am Tor befindet
    /// (v0.1.6.50, Roadmap 6.9a), und setzt das Schiff deterministisch
    /// 12 000 m vor dem Ziel-Tor auf — Antwort mit `WarpResult` (siehe
    /// [`NetworkNode::warp_to_zone`]). `false` = nicht verbunden oder
    /// Encode-Fehler.
    #[func]
    pub fn activate_stargate(&mut self, gate_id: String) -> bool {
        let Some(client) = &mut self.client else {
            return false;
        };
        client.send_activate_stargate(&gate_id).is_ok()
    }

    /// v0.1.6.28 (Prompt 6.8c): Warp zu einer Entität
    /// (`ClientMessage::WarpToCommand`, zuverlässiger Channel).
    ///
    /// `entity_id` ist die serverseitige Entity-ID des Ziel-Schiffs/-
    /// Asteroiden/-Wracks, `range_m` die gewünschte Ankunftsdistanz zum
    /// Ziel in Metern (v0.1.6.29; 0 = direkt am Ziel bzw. am
    /// Standoff-Clamp). `instant` (v0.1.6.59) erzwingt den Sofort-Sprung
    /// auch im serverseitigen `Timed`-Modus (Doppelklick im
    /// Übersichtspanel). Der Server löst das Ziel autoritär auf, streut
    /// deterministisch um das Ziel und läuft den 4-Phasen-Warp in
    /// `warp_runtime` — Phase via [`NetworkNode::warp_telemetry_received`],
    /// Fehler via [`NetworkNode::warp_result_received`]. `false` = nicht
    /// verbunden oder Encode-Fehler.
    #[func]
    pub fn warp_to_target(&mut self, entity_id: i64, range_m: f64, instant: bool) -> bool {
        let Some(client) = &mut self.client else {
            return false;
        };
        client
            .send_warp_to_target(TargetRef::Entity(entity_id as u64), range_m, instant)
            .is_ok()
    }

    /// v0.1.6.28 (Prompt 6.8c): Warp zu einem Space-Object
    /// (`ClientMessage::WarpToCommand`, zuverlässiger Channel) —
    /// `object_id` ist die Katalog-ID (z. B. `"station_sol_alpha_1"`),
    /// `range_m` die gewünschte Ankunftsdistanz (v0.1.6.29), `instant`
    /// der Sofort-Sprung-Flag (v0.1.6.59).
    /// Siehe [`NetworkNode::warp_to_target`].
    #[func]
    pub fn warp_to_object(&mut self, object_id: String, range_m: f64, instant: bool) -> bool {
        let Some(client) = &mut self.client else {
            return false;
        };
        client
            .send_warp_to_target(TargetRef::Object(object_id), range_m, instant)
            .is_ok()
    }

    /// v0.1.6.29 (Prompt 6.8d): Warp zu einer reinen Welt-Position
    /// (`ClientMessage::WarpToPositionCommand`, zuverlässiger Channel) —
    /// Bookmark-Warp. `position` ist der Ziel-Punkt in Metern (Godot-
    /// `PackedFloat64Array`, `[x, y, z]`), `range_m` die gewünschte
    /// Ankunftsdistanz, `instant` der Sofort-Sprung-Flag (v0.1.6.59).
    /// Der Server streut deterministisch um die Position und lehnt nicht-
    /// finite Koordinaten ab; `false` = nicht verbunden, Encode-Fehler
    /// oder `position` Länge ≠ 3.
    /// Siehe [`NetworkNode::warp_to_target`].
    #[func]
    pub fn warp_to_position(
        &mut self,
        position: PackedFloat64Array,
        range_m: f64,
        instant: bool,
    ) -> bool {
        let Some(client) = &mut self.client else {
            return false;
        };
        let coords = position.to_vec();
        if coords.len() != 3 {
            return false;
        }
        client
            .send_warp_to_position([coords[0], coords[1], coords[2]], range_m, instant)
            .is_ok()
    }

    /// v0.1.6.28 (Prompt 6.8c): Eigenständiges Align-Manöver zu einer
    /// Entität (`ClientMessage::AlignToCommand`, zuverlässiger Channel) —
    /// ohne Warp-Auslösung; der Server fliegt die Zielpeilung an.
    /// Siehe [`NetworkNode::warp_to_target`].
    ///
    /// v0.1.6.60 (Prompt 6.60): `approach = true` startet den
    /// serverautoritativen Anflug-Autopiloten (sichtbarer Anflug zum
    /// Ziel statt Warp-Runtime; Doppelklick im Übersichts-Panel,
    /// User-Wunsch „NICHT SPRINGEN!“); `false` bleibt das Menü-Align.
    #[func]
    pub fn align_to_target(&mut self, entity_id: i64, approach: bool) -> bool {
        let Some(client) = &mut self.client else {
            return false;
        };
        client
            .send_align_to_target(TargetRef::Entity(entity_id as u64), approach)
            .is_ok()
    }

    /// v0.1.6.28 (Prompt 6.8c): Eigenständiges Align-Manöver zu einem
    /// Space-Object (`ClientMessage::AlignToCommand`, zuverlässiger
    /// Channel). Siehe [`NetworkNode::warp_to_object`].
    ///
    /// v0.1.6.60 (Prompt 6.60): `approach = true` startet den
    /// serverautoritativen Anflug-Autopiloten (siehe
    /// [`NetworkNode::align_to_target`]).
    #[func]
    pub fn align_to_object(&mut self, object_id: String, approach: bool) -> bool {
        let Some(client) = &mut self.client else {
            return false;
        };
        client
            .send_align_to_target(TargetRef::Object(object_id), approach)
            .is_ok()
    }

    /// v0.1.6.61 (Prompt 6.61): Anflug-Autopilot auf eine absolute
    /// Welt-Position (`ClientMessage::AlignToCommand` mit
    /// `TargetRef::Position`, zuverlässiger Channel) — Doppelklick in
    /// den Leerraum der Weltraum-Szene (User-Wunsch „NICHT SPRINGEN!“).
    /// `x`/`y`/`z` sind f64-Meter der Ziel-Position; der Server lehnt
    /// nicht-finite Koordinaten ab (`WarpResult` mit Fehlermeldung).
    /// `false` = nicht verbunden oder Encode-Fehler. Siehe
    /// [`NetworkNode::align_to_target`].
    #[func]
    pub fn align_to_position(&mut self, x: f64, y: f64, z: f64) -> bool {
        let Some(client) = &mut self.client else {
            return false;
        };
        client
            .send_align_to_target(TargetRef::Position([x, y, z]), true)
            .is_ok()
    }

    /// v0.1.6.28 (Prompt 6.8c): Laufenden Warp abbrechen
    /// (`ClientMessage::CancelWarpCommand`, zuverlässiger Channel).
    /// Idempotent beim Server (kein laufender Warp = No-op); der
    /// Abbruch endet mit zuverlässiger `Idle`-Telemetrie. `false` =
    /// nicht verbunden oder Encode-Fehler.
    #[func]
    pub fn cancel_warp(&mut self) -> bool {
        let Some(client) = &mut self.client else {
            return false;
        };
        client.send_cancel_warp().is_ok()
    }

    /// v0.5.2 (Prompt 5.3): Bußt Waren zwischen Laderaum und dem Hangar
    /// der Raumstation-Zone um (`ClientMessage::HangarTransfer`,
    /// zuverlässiger Channel).
    ///
    /// `item_id` ist die Item-ID (z. B. `"ore"`), `quantity` die Menge
    /// (> 0) und `to_hangar` die Richtung (`true` = Schiff -> Hangar,
    /// `false` = Hangar -> Schiff). Der Server verlangt, dass das
    /// Schiff in einer Raumstation-Zone (andockbar) steht, prüft den
    /// Quellen-Bestand und beim Transfer in den Laderaum die
    /// Frachtraum-Kapazität der Schiffsvorlage — Antwort mit
    /// `HangarResult` (Signal `hangar_result_received`). `false` =
    /// nicht verbunden oder Encode-Fehler.
    #[func]
    pub fn send_hangar_transfer(
        &mut self,
        item_id: String,
        quantity: i64,
        to_hangar: bool,
    ) -> bool {
        let Some(client) = &mut self.client else {
            return false;
        };
        client
            .send_hangar_transfer(&item_id, quantity, to_hangar)
            .is_ok()
    }

    /// v0.4.2 (Prompt 4.3): Sendet ein neues Fitting an den Server
    /// (`ClientMessage::UpdateFitting`, zuverlässiger Channel). Der
    /// Server validiert strikt (Slot-Typen/-Anzahl, Powergrid, CPU,
    /// Capacitor) und antwortet asynchron mit `FittingResult` —
    /// Konsum über das Signal `fitting_result_received`.
    ///
    /// Jedes Array trägt die Modul-IDs der jeweiligen Slot-Kategorie
    /// (`""` = Slot bleibt frei); Listen dürfen kürzer sein als die
    /// Slot-Anzahl des eigenen Schiffes (fehlende Slots zählen als
    /// frei), längere Listen lehnt der Server ab. `false` = nicht
    /// verbunden oder Encode-Fehler.
    #[func]
    pub fn send_fitting(
        &mut self,
        high_slots: PackedStringArray,
        mid_slots: PackedStringArray,
        low_slots: PackedStringArray,
    ) -> bool {
        let Some(client) = &mut self.client else {
            return false;
        };
        let fitting = build_fitting(
            &packed_to_strings(&high_slots),
            &packed_to_strings(&mid_slots),
            &packed_to_strings(&low_slots),
        );
        client.send_update_fitting(&fitting).is_ok()
    }

    /// v0.4.2 (Prompt 4.3): `entity_id` des lokal gesperrten Ziels
    /// (siehe [`NetworkNode::lock_target`]); `-1` = kein Ziel gesperrt.
    ///
    /// Client-lokal gemerkt und zusaetzlich als `"locked_target"`-
    /// Schluessel jedes `world_snapshot_received`-Payloads gespiegelt,
    /// damit das Kampf-HUD beides aus einer Quelle lesen kann.
    #[func]
    pub fn get_locked_target(&self) -> i64 {
        self.locked_target
    }

    /// v0.4.2 (Prompt 4.3): Kompletter Modul-Katalog als Array aus
    /// Dictionaries — Datenquelle für das Fitting-Fenster:
    /// `{ "id", "name", "slot_type" ("High"/"Mid"/"Low"),
    /// "module_kind" ("Weapon"/"Mining"/"Utility"),
    /// "powergrid_usage_mw", "cpu_usage_tf", "capacitor_cost_gj",
    /// "mass_kg", "damage", "range_m" }`.
    ///
    /// Laedt `assets_data/` einmalig (Compile-Zeit-Pfad, [`OnceLock`]-
    /// Cache); ein Ladefehler wird per `godot_error!` gemeldet und
    /// liefert einen leeren Katalog (das Fitting-Fenster zeigt dann
    /// schlicht keine Module).
    #[func]
    pub fn get_module_catalog(&self) -> VarArray {
        let mut entries = VarArray::new();
        for (id, module) in &module_catalog().modules {
            let mut entry = VarDictionary::new();
            entry.set("id", id.as_str());
            entry.set("name", module.name.as_str());
            entry.set("slot_type", slot_type_name(module.slot_type));
            entry.set("module_kind", module_kind_name(module.module_kind));
            entry.set("powergrid_usage_mw", f64::from(module.powergrid_usage_mw));
            entry.set("cpu_usage_tf", f64::from(module.cpu_usage_tf));
            entry.set("capacitor_cost_gj", f64::from(module.capacitor_cost_gj));
            entry.set("mass_kg", f64::from(module.mass_kg));
            entry.set("damage", f64::from(module.damage));
            entry.set("range_m", f64::from(module.range_m));
            entries.push(&entry);
        }
        entries
    }

    /// v0.4.2 (Prompt 4.3): Slot-Anzahlen eines Schiffstemplates als
    /// Dictionary `{ "high": int, "mid": int, "low": int }` —
    /// Datenquelle für die Slot-Reihen des Fitting-Fensters.
    /// Unbekannte IDs: leeres Dictionary + `godot_error!`.
    #[func]
    pub fn get_ship_slot_counts(&self, template_id: String) -> VarDictionary {
        let mut counts = VarDictionary::new();
        match module_catalog().ship(&template_id) {
            Some(ship) => {
                counts.set("high", i64::from(ship.slots.high));
                counts.set("mid", i64::from(ship.slots.mid));
                counts.set("low", i64::from(ship.slots.low));
            }
            None => {
                godot_error!(
                    "NetworkNode: Unbekanntes Schiffstemplate \"{template_id}\" — keine Slot-Anzahlen."
                );
            }
        }
        counts
    }

    /// v0.1.6.69 (Prompt 6.69): Maximale Geschwindigkeit (m/s) eines
    /// Schiffstemplates — Basis für das HUD-Velocity-Prozent (Nutzer
    /// 31.12.: „Prozent = Velocity relativ zum Limitspeed"). Derselbe
    /// `OnceLock`-Katalog wie [`Self::get_ship_slot_counts`]; unbekannt
    /// => 0.0 (HUD zeigt dann 0 % — keine Division durch Null).
    /// Kein Wire-Change (Protokoll byte-identisch).
    #[func]
    pub fn get_ship_max_speed_m_s(&self, template_id: String) -> f32 {
        module_catalog()
            .ship(&template_id)
            .map(|ship| ship.max_speed_m_s)
            .unwrap_or(0.0)
    }

    /// v0.5.3 (Prompt 5.4): Alle beim Katalog-Laden gefundenen Mods als
    /// Array aus Dictionaries — client-seitiger „Handshake-Check":
    /// `{ "id", "name", "version", "author", "load_order", "enabled" }`.
    ///
    /// Enthält bewusst auch deaktivierte Mods (`enabled == false`: nur
    /// registriert, nicht angewendet). Client und Server lesen dasselbe
    /// Repo-`mods/` (siehe [`module_catalog`]); dieselbe Liste zeigt auch
    /// das Admin-Dashboard (`GET /api/mods`, v0.5.3). main.gd loggt sie
    /// beim Verbinden.
    #[func]
    pub fn get_loaded_mods(&self) -> VarArray {
        let mut entries = VarArray::new();
        for manifest in &module_catalog().loaded_mods {
            let mut entry = VarDictionary::new();
            entry.set("id", manifest.id.as_str());
            entry.set("name", manifest.name.as_str());
            entry.set("version", manifest.version.as_str());
            entry.set("author", manifest.author.as_str());
            entry.set("load_order", manifest.load_order);
            entry.set("enabled", manifest.enabled);
            entries.push(&entry);
        }
        entries
    }

    /// v0.1.6.3 (Prompt 6.1a.2): Alle SpaceObjects des Katalogs als
    /// VarArray aus Dictionaries — Datenquelle für den geplanten
    /// Sky-Renderer (Prompt 6.1b) und Systemübersichten. Das Key-Schema
    /// (inkl. der f64-Triplets `position_m_f64`/`grid_center_m_f64` für
    /// die vollen Weltkoordinaten) und die reine Projektionslogik liegen
    /// in [`crate::space_bridge`]; diese Methode ist die dünne FFI-Shell.
    /// Datenquelle ist derselbe `OnceLock`-Cache wie
    /// [`Self::get_module_catalog`].
    #[func]
    pub fn get_space_objects(&self) -> VarArray {
        crate::space_bridge::space_objects_to_var_array(&module_catalog().all_space_objects())
    }

    /// v0.1.6.55 (Prompt 6.9e): Anzeigename eines Sternsystems aus dem
    /// Katalog (`StarSystemTemplate.name`) — Datenquelle für das System-
    /// Info-Panel. Unbekannte IDs: leerer String (Client fällt auf die
    /// rohe ID zurück). Derselbe `OnceLock`-Cache wie
    /// [`Self::get_module_catalog`]; kein Wire-Change.
    #[func]
    pub fn get_system_name(&self, system_id: String) -> String {
        module_catalog()
            .systems
            .get(&system_id)
            .map(|system| system.name.clone())
            .unwrap_or_default()
    }

    /// v0.1.6.55 (Prompt 6.9e): Name einer Zone aus dem Katalog (Zonen-
    /// IDs sind katalogweit eindeutig — Suche über alle Systeme).
    /// Unbekannte IDs: leerer String. Kein Wire-Change.
    #[func]
    pub fn get_zone_name(&self, zone_id: String) -> String {
        for system in module_catalog().systems.values() {
            if let Some(zone) = system.zones.get(&zone_id) {
                return zone.name.clone();
            }
        }
        String::new()
    }

    /// v0.1.6.55 (Prompt 6.9e): Sicherheitsstatus eines Sternsystems
    /// (Rohwert, ungerundet — die EVE-Anzeige rundet clientseitig auf
    /// eine Stelle). Unbekannte IDs: Template-Default 1.0 (High-Sec).
    /// Kein Wire-Change.
    #[func]
    pub fn get_security_status(&self, system_id: String) -> f32 {
        module_catalog()
            .systems
            .get(&system_id)
            .map(|system| system.security_status)
            .unwrap_or(1.0)
    }
}

#[godot_api]
impl INode for NetworkNode {
    /// Von Godot aufgerufener Konstruktor: leerer Initialzustand — keine
    /// Verbindung, bis `connect_to_server()` aufgerufen wird.
    fn init(base: Base<Node>) -> Self {
        // Log-Subscriber frueh installieren (fester Bestandteil seit
        // Prompt 3.2 / v0.3.1), damit jegliche `log`-Meldungen (etwa
        // aus renet/renet_netcode/renetcode) in der Godot-Konsole
        // erscheinen (siehe install_log_subscriber).
        install_log_subscriber();
        Self {
            base,
            client: None,
            was_connected: false,
            locked_target: -1,
            last_update: Instant::now(),
        }
    }

    /// Frame-Loop-Treiber: treibt [`NetClient::update`] um `delta` weiter,
    /// signalisiert Verbindungsuebergaenge und uebermittelt eingetroffene
    /// World-Snapshots sowie (v0.4.2, Prompt 4.3) Fitting-/Kampf-
    /// Ergebnisse an GDScript.
    fn process(&mut self, _delta: f64) {
        // Wall-Clock-Delta statt Godots `delta` verwenden: renet/renetcode
        // zaehlen das uebergebene delta in ihre interne Zeit hoch. Taktet der
        // Frame-Loop nicht in Echtzeit (Headless-Busy-Loop, `--fixed-fps`,
        // Fast-Forward), liesse Godots delta die interne Zeit rennen —
        // Verbindungs-Timeouts wuerden frueher zuenden, bevor der Server
        // (echte Sekunden) antworten kann. Die real vergangene Zeit macht den
        // Handshake unabhaengig vom Frametempo (siehe net.rs „Pacing-Wichtig").
        let now = Instant::now();
        let real_delta = now.duration_since(self.last_update);
        self.last_update = now;

        // 1) Client antreiben und Snapshots abholen. Der Borrow auf
        //    `self.client` endet mit dem Block, damit `self.signals()`
        //    im Folgenden verwendet werden kann.
        let (
            update_ok,
            now_connected,
            snapshots,
            fitting_results,
            combat_results,
            warp_results,
            hangar_results,
            warp_telemetry,
        ) = {
            let Some(client) = &mut self.client else {
                return; // Noch kein Verbindungsversuch — nichts zu tun.
            };

            // Err = Transport-Trennung (z. B. Server-Shutdown) — siehe
            // NetClient::update-Doku.
            let update_res = client.update(real_delta);
            let update_ok = update_res.is_ok();
            if !update_ok {
                godot_print!("NetworkNode: Transport-Fehler — Client wird verworfen.");
            }
            let now_connected = update_ok && client.is_connected();

            // Alle in diesem Frame eingereihten Snapshots leeren (der
            // Server sendet 30 Hz; bei Verzug mehrere pro Frame).
            // v0.4.1 (Prompt 4.2): Jeder Snapshot trägt Schiff-Liste +
            // Asteroiden + Wracks (drei deterministisch sortierte
            // Listen, serverseitig nach EntityId).
            let mut snapshots = Vec::new();
            // v0.4.2 (Prompt 4.3): Fitting- und Kampf-Ergebnisse aus der
            // internen Queue leeren; der Block unten reicht sie als
            // Signale an GDScript weiter (Fitting-Fenster bzw. Kampf-HUD).
            // v0.5.0 (Prompt 5.1): Warp-/Sprungtor-Ergebnisse ditto.
            // v0.5.2 (Prompt 5.3): Hangar-Ergebnisse ditto.
            let mut fitting_results: Vec<(bool, Option<String>)> = Vec::new();
            let mut combat_results: Vec<(bool, Option<String>)> = Vec::new();
            let mut warp_results: Vec<(bool, Option<String>)> = Vec::new();
            let mut hangar_results: Vec<(bool, Option<String>)> = Vec::new();
            // v0.1.6.28 (Prompt 6.8c): Warp-Telemetrie-Snapshots (~5 Hz)
            // aus der Queue leeren; der Block unten emittiert sie als
            // `warp_telemetry_received` an GDScript (Warp-HUD + Warp-FX).
            let mut warp_telemetry: Vec<(WarpTelemetryPhase, f64, f64, f64)> = Vec::new();
            if update_ok {
                // v0.1.6.6 (Prompt 6.4a): Snapshot trägt zusätzlich den
                // Grid-Kontext (grid_id) mit — der Broadcast ist
                // grid-gefiltert (objekt-abgeleitete AOI).
                while let Some(ServerMessage::WorldSnapshot {
                    ships,
                    asteroids,
                    wrecks,
                    system_id,
                    zone_id,
                    grid_id,
                    ..
                }) = client.recv_world_snapshot()
                {
                    snapshots.push((system_id, zone_id, grid_id, ships, asteroids, wrecks));
                }
                // `stats` (EffectiveShipStats bei Erfolg) bleibt bewusst
                // unverbraucht: Die HP-/Fitting-Werte stehen im naechsten
                // WorldSnapshot (serverautoritaer).
                while let Some(ServerMessage::FittingResult { ok, error, .. }) =
                    client.recv_fitting_result()
                {
                    fitting_results.push((ok, error));
                }
                while let Some(ServerMessage::CombatResult { ok, error }) =
                    client.recv_combat_result()
                {
                    combat_results.push((ok, error));
                }
                // v0.5.0 (Prompt 5.1): Warp-/Sprungtor-Antworten aus der
                // Queue leeren (Warp-/Sprungtor-HUD-Feedback).
                while let Some(ServerMessage::WarpResult { ok, error }) = client.recv_warp_result()
                {
                    warp_results.push((ok, error));
                }
                // v0.5.2 (Prompt 5.3): Hangar-Antworten aus der Queue
                // leeren (Hangar-UI-Feedback).
                while let Some(ServerMessage::HangarResult { ok, error }) =
                    client.recv_hangar_result()
                {
                    hangar_results.push((ok, error));
                }
                // v0.1.6.28 (Prompt 6.8c): Warp-Telemetrie aus der Queue
                // leeren (Warp-HUD + Warp-FX).
                while let Some(ServerMessage::WarpTelemetry {
                    phase,
                    speed_mps,
                    remaining_m,
                    progress,
                }) = client.recv_warp_telemetry()
                {
                    warp_telemetry.push((phase, speed_mps, remaining_m, progress));
                }
            }

            (
                update_ok,
                now_connected,
                snapshots,
                fitting_results,
                combat_results,
                warp_results,
                hangar_results,
                warp_telemetry,
            )
        };

        // 2) Verbindungsuebergang: genau einmal pro Wechsel emittieren.
        if now_connected != self.was_connected {
            self.was_connected = now_connected;
            if now_connected {
                self.signals().connected().emit();
            } else {
                self.signals().disconnected().emit();
                // v0.4.2: Der serverautoritative Ziel-Lock ist mit der
                // Verbindung weg — lokal ebenfalls zuruecksetzen.
                self.locked_target = -1;
            }
        }

        // 3) Transport-Fehler: Client verwerfen — ein Reconnect erfolgt
        //    ueber connect_to_server().
        if !update_ok {
            self.client = None;
        }

        // 4) Snapshots als Dictionary an GDScript uebermitteln.
        //    `locked_target` vorher in ein lokales Lesekopie holen:
        //    `self.signals()` borrows `self` mutabel, das Argument
        //    duerfte dann nicht mehr auf Felder zugreifen.
        let locked_target = self.locked_target;
        // v0.1.6.36 (Prompt 6.8i): Client-ID fuer die Floating-Origin-
        // Relativierung — der Ursprung ist das eigene Schiff
        // (`entity_id == client_id`) aus dem Snapshot.
        let origin_client_id = self.get_client_id();
        for (system_id, zone_id, grid_id, ships, asteroids, wrecks) in snapshots {
            self.signals()
                .world_snapshot_received()
                // Dictionary hat ToGodot<Pass = ByRef> -> AsArg nur per Referenz.
                .emit(&snapshot_dictionary(
                    &system_id,
                    &zone_id,
                    &grid_id,
                    &ships,
                    &asteroids,
                    &wrecks,
                    locked_target,
                    origin_client_id,
                ));
        }

        // 5) v0.4.2 (Prompt 4.3): Fitting- und Kampf-Ergebnisse als
        //    Signale an GDScript — `message` ist die Fehlermeldung des
        //    Servers (bei Erfolg leerer String).
        for (ok, error) in fitting_results {
            self.signals()
                .fitting_result_received()
                .emit(ok, error.unwrap_or_default());
        }
        for (ok, error) in combat_results {
            self.signals()
                .combat_result_received()
                .emit(ok, error.unwrap_or_default());
        }
        // v0.5.0 (Prompt 5.1): Warp-/Sprungtor-Ergebnisse an GDScript.
        for (ok, error) in warp_results {
            self.signals()
                .warp_result_received()
                .emit(ok, error.unwrap_or_default());
        }
        // v0.5.2 (Prompt 5.3): Hangar-Ergebnisse an GDScript.
        for (ok, error) in hangar_results {
            self.signals()
                .hangar_result_received()
                .emit(ok, error.unwrap_or_default());
        }
        // v0.1.6.28 (Prompt 6.8c): Warp-Telemetrie an GDScript — Phase
        // als stabiler Kleinbuchstaben-Name, Werte als f64.
        for (phase, speed_mps, remaining_m, progress) in warp_telemetry {
            self.signals().warp_telemetry_received().emit(
                warp_phase_name(phase).to_string(),
                speed_mps,
                remaining_m,
                progress,
            );
        }
    }
}

/// v0.1.6.36 (Prompt 6.8i): Floating-Origin-Ursprung des Snapshot-Dicts —
/// absolute Welt-Position (Meter, f64) des eigenen Schiffs (Snapshot mit
/// `entity_id == client_id`; serverseitig fuehrt `crate::net` die renet-
/// Client-ID als `entity_id`). `-1` (kein Client) oder fehlt das eigene
/// Schiff im Snapshot (z. B. Zuschauer/Zwischenzustand): `[0.0; 3]` —
/// dann bleiben die `position`-Vektoren absolut (Alt-Verhalten bis
/// 6.8i; korrigiert sich im naechsten Snapshot, sobald das eigene
/// Schiff steht).
fn snapshot_origin_m(ships: &[ShipSnapshot], client_id: i64) -> [f64; 3] {
    if client_id < 0 {
        return [0.0; 3];
    }
    ships
        .iter()
        .find(|ship| ship.entity_id as i64 == client_id)
        .map_or([0.0; 3], |ship| ship.position_m_f64)
}

/// v0.1.6.36 (Prompt 6.8i): Explizite Floating-Origin-Transformation —
/// absolute Welt-Position (f64) minus Ursprung (f64), danach als f32
/// Vektor. Die relativen Betraege (Grid-Skalen, km-Bereiche) passen
/// verlustfrei in f32, waehrend die absoluten Katalog-Koordinaten
/// (bis ~1,5e11 m, ULP ~16 km) das nicht wuerden.
fn relative_position_m(position_m_f64: [f64; 3], origin_m: [f64; 3]) -> [f32; 3] {
    [
        (position_m_f64[0] - origin_m[0]) as f32,
        (position_m_f64[1] - origin_m[1]) as f32,
        (position_m_f64[2] - origin_m[2]) as f32,
    ]
}

/// Uebersetzt die drei Listen eines `ServerMessage::WorldSnapshot` in ein
/// ungetyptes Godot-`Dictionary` (das Payload des
/// `world_snapshot_received`-Signals):
///
/// ```text
/// {
///   "system_id": String,
///   "zone_id": String,
///   // v0.5.0 (Prompt 5.1): System/Zone, deren Entities der Snapshot
///   // traegt (Sicht-Kontext)
///   // v0.1.6.6 (Prompt 6.4a): Grid-Zuordnung des Snapshots —
///   // objekt-abgeleitete AOI-Basis ("deepspace" = ohne Anker)
///   "grid_id": String,
///   // v0.1.6.36 (Prompt 6.8i): Floating-Origin-Ursprung des Snapshots —
///   // absolute Welt-Position (Meter, f64) des eigenen Schiffs; alle
///   // "position"-Vektoren unten sind RELATIV dazu (Client-lokal).
///   "origin_m": PackedFloat64Array,  // [x, y, z] Meter (f64)
///   "ship_count": int,
///   "ships": [
///     {
///       "entity_id": int,
///       "ship_template_id": String,
///       "position": Vector3,       // Client-lokal: Welt minus origin_m
///       "rotation": Quaternion,
///       "velocity": Vector3,
///       "shield_hp": float, "max_shield_hp": float,   // v0.4.1-Kampfschicht 1
///       "armor_hp": float,  "max_armor_hp": float,    // v0.4.1-Kampfschicht 2
///       "hull_hp": float,    "max_hull_hp": float,    // v0.4.1-Kampfschicht 3
///       "cruise_state": int                           // v0.1.5.6 Cruise-Phase (0-3)
///     }
///     // ... weitere Schiffe, sortiert nach EntityId (serverseitig)
///   ],
///   "asteroid_count": int,
///   "asteroids": [
///     { "entity_id": int, "position": Vector3, "hp": float, "max_hp": float }
///   ],
///   "wreck_count": int,
///   "wrecks": [
///     { "entity_id": int, "position": Vector3, "contents": [String] }
///     // Schiffswracks: IDs der geborgenen Module; Erz-Container: ["ore"]
///   ],
///   "locked_target": int
///   // v0.4.2 (Prompt 4.3): lokal gesperrtes Ziel (client-lokal gemerkt,
///   // siehe [`NetworkNode::get_locked_target`]); -1 = keines
/// }
/// ```
///
/// v0.4.1 (Prompt 4.2): Die HP-Felder pro Schiff tragen die
/// Schaden-Kaskade (Schild -> Panzerung -> Rumpf, aktuell + maximal —
/// fuer HUD-Balken); `asteroids`/`wrecks` machen Bergbau-Ziele und
/// Beute-Containers fuer GDScript sichtbar.
///
/// v0.5.0 (Prompt 5.1): `system_id`/`zone_id` identifizieren die Zone,
/// deren Entities der Snapshot traegt (Sicht-Kontext).
///
/// v0.1.6.6 (Prompt 6.4a): `grid_id` ist die objekt-abgeleitete
/// Grid-Zuordnung des Snapshots (AOI-Basis des Broadcasts);
/// `"deepspace"` = kein Anker-Objekt in Reichweite.
///
/// v0.1.6.36 (Prompt 6.8i): Die Wire-Positionen kommen als
/// `position_m_f64` (f64, absolute Weltkoordinaten bis ~1,5e11 m) an und
/// werden hier explizit gegen den eigenen Ursprung relativiert
/// (`position` = Welt-Position minus `origin_m`; Floating Origin). Der
/// Ursprung reist als `origin_m` mit (PackedFloat64Array — f64-Genauig-
/// keit, Schluessel-Konvention wie `space_bridge`). Fehlt das eigene
/// Schiff im Snapshot (z. B. Zuschauer), ist der Ursprung `[0.0; 3]` und
/// `position` bleibt absolut (Alt-Verhalten bis 6.8i).
///
/// v0.1.5.6 (Prompt 5.7): `cruise_state` pro Schiff traegt die
/// serverautoritaire Cruise-Engine-Phase (0=aus, 1=laedt, 2=aktiv,
/// 3=entlaedt) fuer HUD/Feedback; waehrend 1/2 sind Waffen und Bergbau
/// serverseitig gesperrt.
///
/// Bewusst `VarDictionary`/`VarArray` (ungetypte Variant-Behaelter) statt
/// eines benutzerdefinierten Godot-Typs: GDScript konsumiert das Payload
/// ohne zusaetzliche Registrierung. Die `glam`-Werte mappen 1:1 auf die
/// Godot-Vektoren (beide rechtshaendig, `-Z` = vorwaerts).
// 6.8i haengte `origin_client_id` an (8 Args); ein Param-Bundle ist ein
// eigener Refactor-Task, hier nur unterdrueckt (Muster wie `warp_runtime`).
#[allow(clippy::too_many_arguments)]
fn snapshot_dictionary(
    system_id: &str,
    zone_id: &str,
    grid_id: &str,
    ships: &[ShipSnapshot],
    asteroids: &[AsteroidSnapshot],
    wrecks: &[WreckSnapshot],
    locked_target: i64,
    origin_client_id: i64,
) -> VarDictionary {
    // v0.1.6.36 (Prompt 6.8i): Floating-Origin-Ursprung — absolute
    // Welt-Position (f64) des eigenen Schiffs; alle drei Listen werden
    // dagegen relativiert, damit die Godot-Nodes in der Nahumgebung
    // bleiben (auch nach Warps ueber Katalog-Distanzen).
    let origin_m = snapshot_origin_m(ships, origin_client_id);
    let mut ship_entries = VarArray::new();
    for ship in ships {
        let mut entry = VarDictionary::new();
        entry.set("entity_id", ship.entity_id as i64);
        entry.set("ship_template_id", ship.ship_template_id.as_str());
        // v0.1.6.36 (Prompt 6.8i): Client-lokale Position (relativ zu
        // origin_m) — f64-Wire-Wert, f32-Scene-Vektor.
        let [x, y, z] = relative_position_m(ship.position_m_f64, origin_m);
        entry.set("position", Vector3::new(x, y, z));
        entry.set(
            "rotation",
            Quaternion::new(
                ship.rotation.x,
                ship.rotation.y,
                ship.rotation.z,
                ship.rotation.w,
            ),
        );
        entry.set(
            "velocity",
            Vector3::new(ship.velocity.x, ship.velocity.y, ship.velocity.z),
        );
        // v0.4.1 (Prompt 4.2): HP-Kaskade — je Kampfschicht aktueller
        // und maximaler Wert (f64 fuer Godot-Variant-Kompatibilitaet).
        entry.set("shield_hp", f64::from(ship.shield_hp));
        entry.set("max_shield_hp", f64::from(ship.max_shield_hp));
        entry.set("armor_hp", f64::from(ship.armor_hp));
        entry.set("max_armor_hp", f64::from(ship.max_armor_hp));
        entry.set("hull_hp", f64::from(ship.hull_hp));
        entry.set("max_hull_hp", f64::from(ship.max_hull_hp));
        // v0.1.5.6 (Prompt 5.7): Cruise-Engine-Phase (0=aus, 1=laedt,
        // 2=aktiv, 3=entlaedt) — serverautoritater Boost-Zustand.
        entry.set("cruise_state", i64::from(ship.cruise_state));
        // v0.1.6.51 (Roadmap 6.9b): Rest-Gate-Cloak-Zeit (ms, u32 -> i64
        // fuer Godot-Variant). > 0 = gecloakt: ship.gd verbirgt das
        // Schiff (eigene UND fremde), das HUD zeigt den Countdown.
        entry.set("cloak_remaining_ms", i64::from(ship.cloak_remaining_ms));
        ship_entries.push(&entry);
    }

    let mut asteroid_entries = VarArray::new();
    for asteroid in asteroids {
        let mut entry = VarDictionary::new();
        entry.set("entity_id", asteroid.entity_id as i64);
        // v0.1.6.36 (Prompt 6.8i): Client-lokale Position (relativ zu
        // origin_m) — f64-Wire-Wert, f32-Scene-Vektor.
        let [x, y, z] = relative_position_m(asteroid.position_m_f64, origin_m);
        entry.set("position", Vector3::new(x, y, z));
        entry.set("hp", f64::from(asteroid.hp));
        entry.set("max_hp", f64::from(asteroid.max_hp));
        asteroid_entries.push(&entry);
    }

    let mut wreck_entries = VarArray::new();
    for wreck in wrecks {
        let mut entry = VarDictionary::new();
        entry.set("entity_id", wreck.entity_id as i64);
        // v0.1.6.36 (Prompt 6.8i): Client-lokale Position (relativ zu
        // origin_m) — f64-Wire-Wert, f32-Scene-Vektor.
        let [x, y, z] = relative_position_m(wreck.position_m_f64, origin_m);
        entry.set("position", Vector3::new(x, y, z));
        let mut contents = VarArray::new();
        for item in &wreck.contents {
            contents.push(item.as_str());
        }
        entry.set("contents", &contents);
        wreck_entries.push(&entry);
    }

    let mut snapshot = VarDictionary::new();
    // v0.5.0 (Prompt 5.1): Zonen-Kontext des Snapshots zuerst;
    // v0.1.6.6 (Prompt 6.4a): Grid-Zuordnung (AOI-Basis) danach.
    snapshot.set("system_id", system_id);
    snapshot.set("zone_id", zone_id);
    snapshot.set("grid_id", grid_id);
    // v0.1.6.36 (Prompt 6.8i): Ursprung der Relativierung als f64-
    // PackedArray (Schluessel-Konvention wie `space_bridge`).
    snapshot.set("origin_m", &PackedFloat64Array::from(origin_m.to_vec()));
    snapshot.set("ship_count", ships.len() as i64);
    snapshot.set("ships", &ship_entries);
    snapshot.set("asteroid_count", asteroids.len() as i64);
    snapshot.set("asteroids", &asteroid_entries);
    snapshot.set("wreck_count", wrecks.len() as i64);
    snapshot.set("wrecks", &wreck_entries);
    // v0.4.2 (Prompt 4.3): lokal gesperrtes Ziel — client-lokal gemerkt
    // (der Server-Snapshot hat kein eigenes Lock-Feld), -1 = keines.
    snapshot.set("locked_target", locked_target);
    snapshot
}

/// v0.4.2 (Prompt 4.3): Modul-Katalog der GDExtension — Datenquelle für
/// `get_module_catalog()` / `get_ship_slot_counts()`.
///
/// Laedt `assets_data/` einmalig (Compile-Zeit-Pfad relativ zum Crate —
/// unabhaengig vom Arbeitsverzeichnis, in dem Godot startet) und cached
/// das Ergebnis in einer [`OnceLock`]. Ein Ladefehler (fehlende Dateien/
/// defektes RON) wird beim ersten Aufruf per `godot_error!` gemeldet;
/// zurueckgegeben wird dann ein leerer Katalog.
/// v0.5.3 (Prompt 5.4): Zusaetzlich wird `mods/` als Overlay angewendet
/// (`load_from_dir_with_mods`) — Client und Server laden so immer
/// dasselbe Repo-`mods/` und sehen denselben (modifizierten) Katalog.
/// Ein fehlendes `mods/` ist kein Fehler (Plug-and-play); ein
/// defektes Mod ist fail-fast wie der Basiskatalog (gleicher Fehlerweg
/// mit `godot_error!` + leerer Katalog).
fn module_catalog() -> &'static GameCatalog {
    static CATALOG: OnceLock<GameCatalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        let assets_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets_data");
        let mods_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../mods");
        match GameCatalog::load_from_dir_with_mods(&assets_dir, &mods_dir) {
            Ok(catalog) => catalog,
            Err(err) => {
                godot_error!(
                    "NetworkNode: Laden von assets_data/mods fehlgeschlagen ({err}) — \
                     leere Modul-Kataloge fuer die Fitting-UI."
                );
                GameCatalog::new()
            }
        }
    })
}

/// Anzeigename einer Slot-Kategorie (Fitting-UI; stabil als
/// `"High"`/`"Mid"`/`"Low"`).
fn slot_type_name(slot: SlotType) -> &'static str {
    match slot {
        SlotType::High => "High",
        SlotType::Mid => "Mid",
        SlotType::Low => "Low",
    }
}

/// Anzeigename einer Modul-Funktion (Fitting-UI/Kampf-HUD:
/// `"Weapon"`/`"Mining"`/`"Utility"`).
fn module_kind_name(kind: ModuleKind) -> &'static str {
    match kind {
        ModuleKind::Weapon => "Weapon",
        ModuleKind::Mining => "Mining",
        ModuleKind::Utility => "Utility",
    }
}

/// v0.4.2 (Prompt 4.3): Mappt die drei GDScript-Slot-Arrays aus dem
/// Fitting-Fenster auf ein [`ShipFitting`].
///
/// Reine Funktion (kein Godot-IO) — dadurch unit-testbar. `""` in
/// einem Array bedeutet „Slot bleibt frei" (`None`). Listen duerfen
/// kuerzer sein als die Slot-Anzahl der Vorlage (fehlende Slots zaehlen
/// als frei); laengere Listen lehnt die serverseitige `validate_fitting`
/// mit `FittingError::SlotOutOfBounds` ab.
fn build_fitting(high: &[String], mid: &[String], low: &[String]) -> ShipFitting {
    fn slots(items: &[String]) -> Vec<Option<String>> {
        items
            .iter()
            .map(|id| {
                if id.is_empty() {
                    None
                } else {
                    Some(id.clone())
                }
            })
            .collect()
    }
    ShipFitting {
        high: slots(high),
        mid: slots(mid),
        low: slots(low),
    }
}

/// v0.4.2: `PackedStringArray` (Godot) -> `Vec<String>` (Rust) fuer
/// [`build_fitting`]. Leere Eintraege bleiben erhalten (`""` = freier
/// Slot) — die Laenge zaehlt fuer die Slot-Grenzen-Validierung.
fn packed_to_strings(arr: &PackedStringArray) -> Vec<String> {
    (0..arr.len())
        .filter_map(|index| arr.get(index))
        .map(String::from)
        .collect()
}

/// v0.1.6.28 (Prompt 6.8c): Mappt die Wire-Phase
/// ([`WarpTelemetryPhase`]) auf einen stabilen Kleinbuchstaben-Namen für
/// GDScript (`warp_hud.gd` / `warp_fx.gd` matchen diese Strings; das
/// Wire-Enum selbst bleibt Rust-only — keine Godot-Registrierung nötig).
fn warp_phase_name(phase: WarpTelemetryPhase) -> &'static str {
    match phase {
        WarpTelemetryPhase::Idle => "idle",
        WarpTelemetryPhase::Aligning => "aligning",
        WarpTelemetryPhase::Accelerating => "accelerating",
        WarpTelemetryPhase::Cruising => "cruising",
        WarpTelemetryPhase::Decelerating => "decelerating",
        WarpTelemetryPhase::Dropout => "dropout",
        WarpTelemetryPhase::Done => "done",
    }
}

#[cfg(test)]
mod tests {
    use super::{
        build_fitting, relative_position_m, snapshot_origin_m, warp_phase_name, ShipSnapshot,
        WarpTelemetryPhase,
    };

    /// v0.1.6.36 (Prompt 6.8i): Hilfstyp fuer die Ursprungs-Tests.
    fn ship_snapshot(entity_id: u64, position_m_f64: [f64; 3]) -> ShipSnapshot {
        ShipSnapshot {
            entity_id,
            ship_template_id: "frigate_01".to_string(),
            position_m_f64,
            rotation: glam::Quat::IDENTITY,
            velocity: glam::Vec3::ZERO,
            shield_hp: 100.0,
            max_shield_hp: 100.0,
            armor_hp: 150.0,
            max_armor_hp: 150.0,
            hull_hp: 250.0,
            max_hull_hp: 250.0,
            cruise_state: 0,
            cloak_remaining_ms: 0,
        }
    }

    #[test]
    fn build_fitting_mappt_modul_ids_auf_slots_und_leere_strings_auf_nichts() {
        let fitting = build_fitting(
            &["laser_01".to_string(), String::new()],
            &["mining_laser_01".to_string()],
            &[],
        );
        assert_eq!(fitting.high, vec![Some("laser_01".to_string()), None]);
        assert_eq!(fitting.mid, vec![Some("mining_laser_01".to_string())]);
        assert!(fitting.low.is_empty());
        assert_eq!(fitting.filled_count(), 2);
    }

    #[test]
    fn build_fitting_von_leeren_listen_liefert_leeres_fitting() {
        let fitting = build_fitting(&[], &[], &[]);
        assert!(fitting.is_empty());
        assert_eq!(fitting, ragespace_shared::ShipFitting::default());
    }

    #[test]
    fn warp_phase_name_liefert_fuer_jede_wire_phase_einen_stabilen_namen() {
        // v0.1.6.28 (Prompt 6.8c): GDScript matcht gegen diese Strings —
        // alle 7 Wire-Varianten verlustfrei + Kleinbuchstaben-Konvention.
        assert_eq!(warp_phase_name(WarpTelemetryPhase::Idle), "idle");
        assert_eq!(warp_phase_name(WarpTelemetryPhase::Aligning), "aligning");
        assert_eq!(
            warp_phase_name(WarpTelemetryPhase::Accelerating),
            "accelerating"
        );
        assert_eq!(warp_phase_name(WarpTelemetryPhase::Cruising), "cruising");
        assert_eq!(
            warp_phase_name(WarpTelemetryPhase::Decelerating),
            "decelerating"
        );
        assert_eq!(warp_phase_name(WarpTelemetryPhase::Dropout), "dropout");
        assert_eq!(warp_phase_name(WarpTelemetryPhase::Done), "done");
    }

    #[test]
    fn snapshot_origin_m_findet_eigene_position_oder_nullort() {
        // v0.1.6.36 (Prompt 6.8i): Der Ursprung ist die absolute
        // Welt-Position des eigenen Schiffs — oder der Nullort, wenn es
        // (noch) nicht im Snapshot steht / kein Client verbunden ist.
        let ships = [
            ship_snapshot(7, [1.5e11, 2.0e9, -3.7e9]),
            ship_snapshot(42, [10.0, 0.0, 0.0]),
        ];
        assert_eq!(snapshot_origin_m(&ships, 7), [1.5e11, 2.0e9, -3.7e9]);
        assert_eq!(snapshot_origin_m(&ships, -1), [0.0; 3]);
        assert_eq!(snapshot_origin_m(&ships, 99), [0.0; 3]);
    }

    #[test]
    fn relative_position_m_relativiert_katalog_distanz_ohne_quantisierung() {
        // v0.1.6.36 (Prompt 6.8i): 1 234,5 m neben dem eigenen Schiff —
        // die f64-Differenz bleibt exakt und passt verlustfrei in f32
        // (wuerde die absolute Position 1,5e11 m tragen, haette f32 ein
        // ~16-km-Raster).
        let origin_m = [1.5e11, -2.0e9, 0.0];
        let position_m_f64 = [1.5e11 + 1_234.5, -2.0e9, 0.0];
        let [x, y, z] = relative_position_m(position_m_f64, origin_m);
        assert_eq!([x, y, z], [1_234.5, 0.0, 0.0]);
    }
}
