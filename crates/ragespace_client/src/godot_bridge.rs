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
//!     eigenen Custom-Type konsumieren kann.
//! * **`#[func]`-Methoden:** `connect_to_server()`,
//!   `disconnect_from_server()`, `send_flight_input(thrust, rotation)`,
//!   `is_server_connected()` und v0.3.2 (Prompt 3.3): `get_client_id()`;
//!   v0.4.1 (Prompt 4.2): `lock_target(target)`, `fire_weapons()`,
//!   `start_mining()` und `stop_mining()` (serverautoritativer Kampf-/
//!   Bergbau-Befehl, Antwort des Servers via `CombatResult`).
//! * **Frame-Loop:** `INode::process(delta)` treibt [`NetClient::update`] —
//!   `NetClient` besitzt bewusst keine eigenen Threads/Timer (siehe
//!   `net.rs`); das Godot-Frametempo ist der Ticker.
//!
//! Die Extension wird ueber `godot/ragespace.gdextension` geladen
//! (`entry_symbol = "gdext_rust_init"` — der Standard-Symbolname des
//! [`gdextension`]-Makros; siehe [`RageSpaceExtension`] unten).

use std::net::SocketAddr;
use std::time::Instant;

use glam::Vec3;
use godot::classes::INode;
use godot::prelude::*;

use ragespace_shared::{AsteroidSnapshot, ServerMessage, ShipSnapshot, WreckSnapshot};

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
    /// Wrack-Listen.
    #[signal]
    fn world_snapshot_received(snapshot: VarDictionary);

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
    /// dessen Konsum über die Godot-Brücke folgt mit Prompt 4.3
    /// (Kampf-HUD). `false` = nicht verbunden, ungültige ID oder
    /// Encode-Fehler.
    #[func]
    pub fn lock_target(&mut self, target: i64) -> bool {
        if target < 0 {
            godot_error!("NetworkNode: Ungueltige Ziel-entity_id {target} (erwartet >= 0).");
            return false;
        }
        let Some(client) = &mut self.client else {
            return false;
        };
        client.send_lock_target(target as u64).is_ok()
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
            last_update: Instant::now(),
        }
    }

    /// Frame-Loop-Treiber: treibt [`NetClient::update`] um `delta` weiter,
    /// signalisiert Verbindungsuebergaenge und uebermittelt eingetroffene
    /// World-Snapshots an GDScript.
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
        let (update_ok, now_connected, snapshots) = {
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
            if update_ok {
                while let Some(ServerMessage::WorldSnapshot {
                    ships,
                    asteroids,
                    wrecks,
                }) = client.recv_world_snapshot()
                {
                    snapshots.push((ships, asteroids, wrecks));
                }
            }

            (update_ok, now_connected, snapshots)
        };

        // 2) Verbindungsuebergang: genau einmal pro Wechsel emittieren.
        if now_connected != self.was_connected {
            self.was_connected = now_connected;
            if now_connected {
                self.signals().connected().emit();
            } else {
                self.signals().disconnected().emit();
            }
        }

        // 3) Transport-Fehler: Client verwerfen — ein Reconnect erfolgt
        //    ueber connect_to_server().
        if !update_ok {
            self.client = None;
        }

        // 4) Snapshots als Dictionary an GDScript uebermitteln.
        for (ships, asteroids, wrecks) in snapshots {
            self.signals()
                .world_snapshot_received()
                // Dictionary hat ToGodot<Pass = ByRef> -> AsArg nur per Referenz.
                .emit(&snapshot_dictionary(&ships, &asteroids, &wrecks));
        }
    }
}

/// Uebersetzt die drei Listen eines `ServerMessage::WorldSnapshot` in ein
/// ungetyptes Godot-`Dictionary` (das Payload des
/// `world_snapshot_received`-Signals):
///
/// ```text
/// {
///   "ship_count": int,
///   "ships": [
///     {
///       "entity_id": int,
///       "ship_template_id": String,
///       "position": Vector3,       // Welt-Koordinaten, -Z = vorwaerts
///       "rotation": Quaternion,
///       "velocity": Vector3,
///       "shield_hp": float, "max_shield_hp": float,   // v0.4.1-Kampfschicht 1
///       "armor_hp": float,  "max_armor_hp": float,    // v0.4.1-Kampfschicht 2
///       "hull_hp": float,    "max_hull_hp": float     // v0.4.1-Kampfschicht 3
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
///   ]
/// }
/// ```
///
/// v0.4.1 (Prompt 4.2): Die HP-Felder pro Schiff tragen die
/// Schaden-Kaskade (Schild -> Panzerung -> Rumpf, aktuell + maximal —
/// fuer HUD-Balken); `asteroids`/`wrecks` machen Bergbau-Ziele und
/// Beute-Containers fuer GDScript sichtbar.
///
/// Bewusst `VarDictionary`/`VarArray` (ungetypte Variant-Behaelter) statt
/// eines benutzerdefinierten Godot-Typs: GDScript konsumiert das Payload
/// ohne zusaetzliche Registrierung. Die `glam`-Werte mappen 1:1 auf die
/// Godot-Vektoren (beide rechtshaendig, `-Z` = vorwaerts).
fn snapshot_dictionary(
    ships: &[ShipSnapshot],
    asteroids: &[AsteroidSnapshot],
    wrecks: &[WreckSnapshot],
) -> VarDictionary {
    let mut ship_entries = VarArray::new();
    for ship in ships {
        let mut entry = VarDictionary::new();
        entry.set("entity_id", ship.entity_id as i64);
        entry.set("ship_template_id", ship.ship_template_id.as_str());
        entry.set(
            "position",
            Vector3::new(ship.position.x, ship.position.y, ship.position.z),
        );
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
        ship_entries.push(&entry);
    }

    let mut asteroid_entries = VarArray::new();
    for asteroid in asteroids {
        let mut entry = VarDictionary::new();
        entry.set("entity_id", asteroid.entity_id as i64);
        entry.set(
            "position",
            Vector3::new(
                asteroid.position.x,
                asteroid.position.y,
                asteroid.position.z,
            ),
        );
        entry.set("hp", f64::from(asteroid.hp));
        entry.set("max_hp", f64::from(asteroid.max_hp));
        asteroid_entries.push(&entry);
    }

    let mut wreck_entries = VarArray::new();
    for wreck in wrecks {
        let mut entry = VarDictionary::new();
        entry.set("entity_id", wreck.entity_id as i64);
        entry.set(
            "position",
            Vector3::new(wreck.position.x, wreck.position.y, wreck.position.z),
        );
        let mut contents = VarArray::new();
        for item in &wreck.contents {
            contents.push(item.as_str());
        }
        entry.set("contents", &contents);
        wreck_entries.push(&entry);
    }

    let mut snapshot = VarDictionary::new();
    snapshot.set("ship_count", ships.len() as i64);
    snapshot.set("ships", &ship_entries);
    snapshot.set("asteroid_count", asteroids.len() as i64);
    snapshot.set("asteroids", &asteroid_entries);
    snapshot.set("wreck_count", wrecks.len() as i64);
    snapshot.set("wrecks", &wreck_entries);
    snapshot
}