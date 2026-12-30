//! Nicht-blockierender UDP-Netzwerk-Client (renet + renet_netcode).
//!
//! Schritt 1.3 (v0.1.2): [`NetClient`] spiegelt den Server-Stack — ein
//! ephemerer UDP-Socket (`127.0.0.1:0`) wird in einen
//! `NetcodeClientTransport` (Netcode-Protokoll, gemeinsame `PROTOCOL_ID`
//! aus `ragespace_shared`, serverseitig `ServerAuthentication::Unsecure`)
//! gekapselt; [`RenetClient`] treibt Verbindungs-/Nachrichtenverwaltung.
//!
//! Ablauf exakt nach dem offiziellen renet-2.0-Beispiel:
//! `RenetClient::update` -> `NetcodeClientTransport::update` -> (senden /
//! empfangen) -> `NetcodeClientTransport::send_packets`.
//!
//! Keine eigenen Threads/Timer: Alles timinghaengig laeuft ueber die
//! `delta`-Zeitraeume, die der Aufrufer an [`NetClient::update`] reicht
//! (Godot-Anbindung folgt in Schritt 3.1).
//!
//! **Pacing-Wichtig:** Der Aufrufer muss `update` in echten Abstaenden von
//! etwa `delta` aufrufen (im Godot-Frame-Loop natuerlich gegeben). renet und
//! Netcode zaehlen die uebergebenen deltas in ihre interne Zeit hoch — ein
//! Busy-Spin ohne Schlaf liesse interne Timeouts frueher zounden, als die
//! Gegenseite (echte Sekunden) antworten koennte.
//!
//! v0.2.2 (Schritt 2.3): [`NetClient::send_flight_input`] (Steuer-Input auf
//! dem unzuverlaessigen Channel) sowie [`NetClient::recv_messages`] /
//! [`NetClient::recv_world_snapshot`] fuer die 30-Hz-World-Snapshots.
//! Incoming-Nachrichten landen in einer internen Queue
//! ([`NetClient::rx_queue`]), damit [`NetClient::recv_pong`] fremde Pakete
//! (z. B. Snapshots) nicht mehr verwirft.
//!
//! v0.4.0 (Prompt 4.1): [`NetClient::send_update_fitting`] reiht
//! [`ClientMessage::UpdateFitting`] auf den zuverlässigen Channel ein
//! (der Server validiert strikt und antwortet mit
//! [`ServerMessage::FittingResult`]); [`NetClient::recv_fitting_result`]
//! holt das Ergebnis aus der internen Queue. Die Godot-Brücke konsumiert
//! `FittingResult` erst ab Prompt 4.3 (Fitting-UI).
//!
//! v0.4.1 (Prompt 4.2): Die vier Kampf-/Bergbau-Befehle
//! [`NetClient::send_lock_target`], [`NetClient::send_fire_weapons`],
//! [`NetClient::send_start_mining`] und [`NetClient::send_stop_mining`]
//! reihen [`ClientMessage::LockTarget`]/`FireWeapons`/`StartMining`/
//! `StopMining` auf den zuverlässigen Channel ein (der Server prüft
//! serverautoritär gegen seine `CombatWorld` und antwortet mit
//! [`ServerMessage::CombatResult`]); [`NetClient::recv_combat_result`]
//! holt das Ergebnis aus der internen Queue. Die Godot-Brücke konsumiert
//! `CombatResult` erst ab Prompt 4.3 (Kampf-HUD).
//!
//! v0.5.2 (Prompt 5.3): [`NetClient::send_hangar_transfer`] reiht
//! [`ClientMessage::HangarTransfer`] auf den zuverlässigen Channel ein
//! (der Server prüft andockbare Zone, Quellen-Bestand und
//! Frachtraum-Kapazität und antwortet mit
//! [`ServerMessage::HangarResult`]); [`NetClient::recv_hangar_result`]
//! holt das Ergebnis aus der internen Queue. Die Godot-Brücke konsumiert
//! `HangarResult` seit Prompt 5.3 (Signal `hangar_result_received`).

use std::collections::VecDeque;
use std::net::{SocketAddr, UdpSocket};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use glam::Vec3;
use renet::{ConnectionConfig, DefaultChannel, RenetClient};
use renet_netcode::{ClientAuthentication, NetcodeClientTransport};

use ragespace_shared::{
    decode, encode, ClientMessage, EntityId, ServerMessage, ShipFitting, TargetRef, PROTOCOL_ID,
};

/// Lokale Bind-Adresse des Clients: Port `0` laesst das OS einen freien
/// ephemeren Port vergeben (parallel-test-safe, analog zum Server).
const LOCAL_BIND_ADDR: &str = "127.0.0.1:0";

/// v0.1.5.7 (Hardening): Minimalabstand zwischen zwei Decode-Fehler-Logs in
/// `pump_rx_queue` (Rate-Limiting). Ein perpetuell fehlschlagender Decode-Stream
/// (z. B. veraltete `.so` gegen neueren Server) soll das Log nicht fluten, die
/// Fehler aber rate-limited sichtbar bleiben.
const DECODE_ERROR_LOG_INTERVAL: Duration = Duration::from_secs(10);

/// Nicht-blockierender Netzwerk-Client fuer RageSpace.
///
/// Lebenszyklus:
/// 1. [`NetClient::connect`] — Socket + Transport erzeugen; der
///    Netcode-Handshake (ConnectionRequest -> Challenge -> Response)
///    startet noch nicht und
/// 2. [`NetClient::update`] wiederholt aufrufen — treibt Handshake,
///    Keepalives und Sende-/Empfangsqueues; sobald [`NetClient::is_connected`]
///    `true` liefert, ist der Handshake abgeschlossen,
/// 3. [`NetClient::send_ping`] reiht `ClientMessage::Ping` ein (Flush erst
///    im naechsten `update`),
/// 4. [`NetClient::recv_pong`] leiert eingehende Nachrichten ab und gibt den
///    Zeitstempel des ersten empfangenen `ServerMessage::Pong` zurueck.
///
/// v0.2.2 (Schritt 2.3) ergaenzen:
/// 5. [`NetClient::send_flight_input`] reiht Steuer-Inputs auf den
///    unzuverlaessigen Channel ein (Flush erst im naechsten `update`),
/// 6. [`NetClient::recv_world_snapshot`] / [`NetClient::recv_messages`]
///    holen die 30-Hz-Welt-Snapshots aus der internen [`NetClient::rx_queue`].
///
/// v0.4.0 (Prompt 4.1) ergaenzen:
/// 7. [`NetClient::send_update_fitting`] — Fitting-Änderung auf dem
///    zuverlässigen Channel (Server validiert strikt, Server-Autorität),
/// 8. [`NetClient::recv_fitting_result`] holt [`ServerMessage::FittingResult`]
///    aus der [`NetClient::rx_queue`].
///
/// v0.4.1 (Prompt 4.2) ergaenzen:
/// 9. [`NetClient::send_lock_target`] — Ziel-Lock auf dem zuverlässigen
///    Channel (Server validiert Existenz und lehnt Selbst-Lock ab),
/// 10. [`NetClient::send_fire_weapons`] — Salve-Anfrage (Server berechnet
///     Schaden-Kaskade + Capacitor-Kosten),
/// 11. [`NetClient::send_start_mining`] / [`NetClient::send_stop_mining`]
///     — Bergbau-Aktivierung/-Stopp (Ziel muss ein Asteroid sein),
/// 12. [`NetClient::recv_combat_result`] holt
///     [`ServerMessage::CombatResult`] aus der [`NetClient::rx_queue`].
///
/// v0.5.2 (Prompt 5.3) ergaenzen:
/// 13. [`NetClient::send_hangar_transfer`] — Hangar-Transfer
///     (Laderaum <-> stationsgebundener Hangar) auf dem zuverlässigen
///     Channel (Server prüft andockbar + Bestand + Frachtraum),
/// 14. [`NetClient::recv_hangar_result`] holt
///     [`ServerMessage::HangarResult`] aus der [`NetClient::rx_queue`].
pub struct NetClient {
    client: RenetClient,
    transport: NetcodeClientTransport,
    /// v0.2.2: Queue fuer entschlüsselte `ServerMessage`s (beide
    /// Standard-Channels), damit `recv_pong` fremde Nachrichten (z. B.
    /// World-Snapshots) nicht verwirft und `recv_messages` /
    /// `recv_world_snapshot` sie abholen koennen.
    rx_queue: VecDeque<ServerMessage>,
    /// v0.1.5.7 (Hardening): Anzahl der in `pump_rx_queue` nicht dekodierbaren
    /// Nachrichten (Diagnose; wird mit in das rate-limitede Fehler-Log geschrieben).
    decode_errors: u64,
    /// v0.1.5.7 (Hardening): Zeitstempel des letzten geloggten Decode-Fehlers
    /// (Rate-Limit-Anker; `None` = noch keiner geloggt).
    last_decode_error_log: Option<Instant>,
}

impl NetClient {
    /// Verbindet (asynchron) mit `server_addr` und gibt den Client zurueck.
    ///
    /// Der eigentliche Handshake laeuft erst in den subsequenten
    /// [`NetClient::update`]-Aufrufen (Netcode-Protokoll); auf
    /// [`NetClient::is_connected`] pollen. Die `client_id` wird aus der
    /// aktuellen Zeit in Millisekunden abgeleitet (analog zum renet-Beispiel;
    /// der Server lehnt nur bereits belegte IDs/Adressen ab).
    pub fn connect(server_addr: SocketAddr) -> Result<Self, Box<dyn std::error::Error>> {
        let socket = UdpSocket::bind(LOCAL_BIND_ADDR)?;
        // Netcode verlangt die aktuelle Zeit als Duration seit UNIX-Epoche.
        let current_time = SystemTime::now().duration_since(UNIX_EPOCH)?;
        let authentication = ClientAuthentication::Unsecure {
            protocol_id: PROTOCOL_ID,
            client_id: current_time.as_millis() as u64,
            server_addr,
            user_data: None,
        };

        let transport = NetcodeClientTransport::new(current_time, authentication, socket)?;
        let client = RenetClient::new(ConnectionConfig::default());

        Ok(Self {
            client,
            transport,
            rx_queue: VecDeque::new(),
            decode_errors: 0,
            last_decode_error_log: None,
        })
    }

    /// Treibt Client und Transport um `delta` weiter; muss in jedem Frame/Tick
    /// aufgerufen werden (Reihenfolge wie im offiziellen renet-Beispiel).
    ///
    /// Liefert `Err`, sobald der Transport eine Trennung meldet (z. B.
    /// Server lehnt ab oder faehrt herunter) — in diesem Fall den Client
    /// verwerfen oder neu verbinden.
    pub fn update(&mut self, delta: Duration) -> Result<(), Box<dyn std::error::Error>> {
        // 1) RenetClient-Zustandsmaschine (Keepalives, Queues),
        // 2) eingehende Pakete empfangen + Verbindungsstatus spiegeln,
        // 3) gepufferte Pakete an den Server senden.
        self.client.update(delta);
        self.transport.update(delta, &mut self.client)?;
        self.transport.send_packets(&mut self.client)?;
        Ok(())
    }

    /// `true`, sobald der Handshake abgeschlossen ist und der Server die
    /// Verbindung angenommen hat.
    pub fn is_connected(&self) -> bool {
        self.client.is_connected()
    }

    /// Die vom Server uebernommene Client-ID (erst verbunden sinnvoll).
    pub fn client_id(&self) -> u64 {
        self.transport.client_id()
    }

    /// Renets interne, geglaettete Round-Trip-Zeit-Schaetzung in Sekunden.
    pub fn rtt(&self) -> f64 {
        self.client.rtt()
    }

    /// Reiht `ClientMessage::Ping { timestamp }` auf den zuverlaessigen
    /// sortierten Channel ein (der Server antwortet dort mit `Pong`).
    ///
    /// `timestamp` ist der Sendezeitpunkt in ms seit UNIX-Epoche (siehe
    /// `ragespace_shared::messages`); das Paket verlaesst den Socket erst im
    /// naechsten [`NetClient::update`].
    pub fn send_ping(&mut self, timestamp: u64) -> Result<(), Box<dyn std::error::Error>> {
        let bytes = encode(&ClientMessage::Ping { timestamp })?;
        self.client
            .send_message(DefaultChannel::ReliableOrdered, bytes);
        Ok(())
    }

    /// Leiert beide Standard-Channels in die interne [`NetClient::rx_queue`]
    /// ab (empfangen + decodiert) und gibt den Zeitstempel des ersten
    /// `ServerMessage::Pong` zurueck — dieser wird aus der Queue entfernt.
    ///
    /// v0.2.2: Nicht decodierbare Nachrichten werden uebersprungen;
    /// decodierbare, aber fremde Nachrichten (z. B. `WorldSnapshot`)
    /// bleiben in der Queue und werden von [`NetClient::recv_messages`]
    /// bzw. [`NetClient::recv_world_snapshot`] abgeholt.
    /// `None` = noch kein Pong eingegangen; im Zweifel erneut nach dem
    /// naechsten [`NetClient::update`] pollen.
    pub fn recv_pong(&mut self) -> Option<u64> {
        self.pump_rx_queue();
        let index = self
            .rx_queue
            .iter()
            .position(|msg| matches!(msg, ServerMessage::Pong { .. }))?;
        match self.rx_queue.remove(index) {
            Some(ServerMessage::Pong { timestamp }) => Some(timestamp),
            _ => None,
        }
    }

    /// v0.2.2: Reiht `ClientMessage::FlightInput { thrust, rotation }` auf
    /// den unzuverlaessigen Channel ein (Flush erst im naechsten
    /// [`NetClient::update`]).
    ///
    /// Server-Autoritaet: Der Server wendet den Input in seinem naechsten
    /// Physik-Schritt an; das sichtbare Feedback kommt als
    /// [`ServerMessage::WorldSnapshot`] zurueck. Beide Vektoren leben im
    /// lokalen Schiffsraum und werden serverseitig auf `[-1, 1]` geklemmt
    /// (`-Z` = vorwärts, siehe `ragespace_shared::physics`).
    pub fn send_flight_input(
        &mut self,
        thrust: Vec3,
        rotation: Vec3,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let bytes = encode(&ClientMessage::FlightInput { thrust, rotation })?;
        self.client.send_message(DefaultChannel::Unreliable, bytes);
        Ok(())
    }

    /// v0.4.0 (Prompt 4.1): Reiht `ClientMessage::UpdateFitting { fitting }`
    /// auf den **zuverlässig sortierten** Channel ein (Flush erst im
    /// nächsten [`NetClient::update`]).
    ///
    /// Server-Autorität: Der Server validiert das Fitting strikt gegen
    /// Schiffsvorlage und Modul-Katalog (`validate_fitting` in
    /// `ragespace_shared`) und antwortet mit [`ServerMessage::FittingResult`]
    /// — bei Erfolg wirkt die Effective-Masse ab dem nächsten Physik-Tick.
    /// Eine Fitting-Änderung ist zustandsbehaftet und darf nicht verloren
    /// gehen, daher zuverlässiger Channel (anders als `FlightInput`).
    pub fn send_update_fitting(
        &mut self,
        fitting: &ShipFitting,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let bytes = encode(&ClientMessage::UpdateFitting {
            fitting: fitting.clone(),
        })?;
        self.client
            .send_message(DefaultChannel::ReliableOrdered, bytes);
        Ok(())
    }

    /// v0.4.1 (Prompt 4.2): Reiht `ClientMessage::LockTarget { target }`
    /// auf den **zuverlässig sortierten** Channel ein (Flush erst im
    /// nächsten [`NetClient::update`]).
    ///
    /// Server-Autorität: Der Server validiert das Ziel (muss existieren —
    /// Schiff ODER Asteroid — und darf nicht das eigene Schiff sein) und
    /// antwortet mit [`ServerMessage::CombatResult`]. Der Lock ist
    /// zustandsbehaftet und Voraussetzung für die späteren Aufrufe von
    /// [`NetClient::send_fire_weapons`] / [`NetClient::send_start_mining`],
    /// daher zuverlässiger Channel.
    pub fn send_lock_target(&mut self, target: EntityId) -> Result<(), Box<dyn std::error::Error>> {
        let bytes = encode(&ClientMessage::LockTarget { target })?;
        self.client
            .send_message(DefaultChannel::ReliableOrdered, bytes);
        Ok(())
    }

    /// v0.4.1 (Prompt 4.2): Reiht `ClientMessage::FireWeapons` auf den
    /// **zuverlässig sortierten** Channel ein (Flush erst im nächsten
    /// [`NetClient::update`]).
    ///
    /// Server-Autorität: Der Server feuert eine Salve mit allen
    /// Waffen-Modulen in Reichweite (Schaden-Kaskade Schild -> Panzerung
    /// -> Rumpf via `apply_damage`), verbraucht Capacitor-Energie und
    /// antwortet mit [`ServerMessage::CombatResult`]. Eine verlorene
    /// Feuer-Anfrage wäre eine verlorene Salve, daher zuverlässiger
    /// Channel (anders als `FlightInput`).
    pub fn send_fire_weapons(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        let bytes = encode(&ClientMessage::FireWeapons)?;
        self.client
            .send_message(DefaultChannel::ReliableOrdered, bytes);
        Ok(())
    }

    /// v0.4.1 (Prompt 4.2): Reiht `ClientMessage::StartMining` auf den
    /// **zuverlässig sortierten** Channel ein (Flush erst im nächsten
    /// [`NetClient::update`]).
    ///
    /// Server-Autorität: Ziel muss ein Asteroid in Reichweite sein; die
    /// Aktivierung kostet einmalig Capacitor, der Schaden fließt pro
    /// Tick in die serverseitige `CombatWorld::tick`. Der Server
    /// antwortet mit [`ServerMessage::CombatResult`].
    pub fn send_start_mining(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        let bytes = encode(&ClientMessage::StartMining)?;
        self.client
            .send_message(DefaultChannel::ReliableOrdered, bytes);
        Ok(())
    }

    /// v0.4.1 (Prompt 4.2): Reiht `ClientMessage::StopMining` auf den
    /// **zuverlässig sortierten** Channel ein (Flush erst im nächsten
    /// [`NetClient::update`]).
    ///
    /// Serverseitig unfehlbar/idempotent — der Server antwortet dennoch
    /// mit [`ServerMessage::CombatResult`] (`ok: true`).
    pub fn send_stop_mining(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        let bytes = encode(&ClientMessage::StopMining)?;
        self.client
            .send_message(DefaultChannel::ReliableOrdered, bytes);
        Ok(())
    }

    /// v0.1.5.6 (Prompt 5.7): Reiht `ClientMessage::ToggleCruise { active }`
    /// auf den **zuverlässig sortierten** Channel ein (Flush erst im
    /// nächsten [`NetClient::update`]).
    ///
    /// Server-Autorität: `active = true` startet den Lade-Vorgang
    /// (1,5 s → Phase `Active` mit Schub-Limit-Boost), `false` leitet
    /// die Entladung ein (2,0 s → `Off`); während `Charging`/`Active`
    /// lehnt der Server `FireWeapons`/`StartMining` mit `CruiseActive`
    /// ab. Es gibt keine dedizierte Antwort — die Phase läuft dem Client
    /// über [`ServerMessage::WorldSnapshot`] (`cruise_state`) zurück.
    pub fn send_toggle_cruise(&mut self, active: bool) -> Result<(), Box<dyn std::error::Error>> {
        let bytes = encode(&ClientMessage::ToggleCruise { active })?;
        self.client
            .send_message(DefaultChannel::ReliableOrdered, bytes);
        Ok(())
    }

    /// v0.5.0 (Prompt 5.1): Reiht `ClientMessage::WarpToZone { zone_id }`
    /// auf den **zuverlässig sortierten** Channel ein (Flush erst im
    /// nächsten [`NetClient::update`]).
    ///
    /// Server-Autorität: Der Server validiert `zone_id` gegen den Zonen-
    /// Katalog (muss existieren), hebt aktive Kampf-Aufträge des Clients
    /// auf, setzt die Physik-Geschwindigkeit zurück (das Schiff wird
    /// „umplatziert\") und antwortet mit [`ServerMessage::WarpResult`].
    /// Ein Warp ist zustandsbehaftet und darf nicht verloren gehen, daher
    /// zuverlässiger Channel (anders als `FlightInput`).
    pub fn send_warp_to_zone(&mut self, zone_id: &str) -> Result<(), Box<dyn std::error::Error>> {
        let bytes = encode(&ClientMessage::WarpToZone {
            zone_id: zone_id.to_string(),
        })?;
        self.client
            .send_message(DefaultChannel::ReliableOrdered, bytes);
        Ok(())
    }

    /// v0.5.0 (Prompt 5.1): Reiht `ClientMessage::ActivateStargate
    /// { gate_id }` auf den **zuverlässig sortierten** Channel ein
    /// (Flush erst im nächsten [`NetClient::update`]).
    ///
    /// Server-Autorität: Der Server löst `gate_id` gegen den Sprungtor-
    /// Katalog auf (muss existieren), validiert dass der Client in der
    /// Zone des Tores steht und sich in der Jump-Proximity (<= 2500 m)
    /// am Tor befindet (v0.1.6.50, Roadmap 6.9a), und setzt das
    /// Schiff deterministisch 12 000 m vor dem Ziel-Tor auf — Antwort
    /// mit [`ServerMessage::WarpResult`].
    pub fn send_activate_stargate(
        &mut self,
        gate_id: &str,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let bytes = encode(&ClientMessage::ActivateStargate {
            gate_id: gate_id.to_string(),
        })?;
        self.client
            .send_message(DefaultChannel::ReliableOrdered, bytes);
        Ok(())
    }

    /// v0.1.6.28 (Prompt 6.8c): Reiht `ClientMessage::WarpToCommand
    /// { target, range_m, instant }` auf den **zuverlässig sortierten**
    /// Channel ein (Flush erst im nächsten [`NetClient::update`]).
    ///
    /// v0.1.6.29 (Prompt 6.8d): `range_m` ist die gewünschte
    /// Ankunftsdistanz zum Ziel in Metern (0 = direkt am Ziel bzw. am
    /// Standoff-Clamp). Der Server streut deterministisch in einer Kugel
    /// um das Ziel (Radius `range_m` + Streu-Kugel).
    ///
    /// v0.1.6.59 (Prompt 6.59): `instant` erzwingt den Sofort-Sprung
    /// auch im serverseitigen `Timed`-Modus (Doppelklick im
    /// Übersichtspanel); `false` = regulärer Timed-Warp.
    ///
    /// Server-Autorität: Der serverautoritative 4-Phasen-Warp
    /// (`warp_runtime`) prüft Zielauflösung, Align-Bedingungen, Reichweite
    /// und Entry-Kosten; die Phase läuft dem Client als
    /// [`ServerMessage::WarpTelemetry`] zurück, Fehler als
    /// [`ServerMessage::WarpResult`]. Der Befehl ist zustandsbehaftet und
    /// darf nicht verloren gehen, daher zuverlässiger Channel (gleiches
    /// Muster wie [`NetClient::send_warp_to_zone`]).
    pub fn send_warp_to_target(
        &mut self,
        target: TargetRef,
        range_m: f64,
        instant: bool,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let bytes = encode(&ClientMessage::WarpToCommand {
            target,
            range_m,
            instant,
        })?;
        self.client
            .send_message(DefaultChannel::ReliableOrdered, bytes);
        Ok(())
    }

    /// v0.1.6.29 (Prompt 6.8d): Reiht `ClientMessage::WarpToPositionCommand
    /// { position_m_f64, range_m, instant }` auf den **zuverlässig
    /// sortierten** Channel ein (Bookmark-Warp zu einer reinen
    /// Welt-Position).
    ///
    /// v0.1.6.59 (Prompt 6.59): `instant` erzwingt den Sofort-Sprung
    /// (analog [`NetClient::send_warp_to_target`]).
    ///
    /// Server-Autorität: Der Server streut deterministisch in einer Kugel
    /// um die Position (Radius `range_m` + Streu-Kugel) und lehnt nicht-
    /// finite Koordinaten ab; eine Ziel-Auflösung entfällt. Phase via
    /// [`ServerMessage::WarpTelemetry`], Fehler via
    /// [`ServerMessage::WarpResult`]. zustandsbehaftet => zuverlässiger
    /// Channel (gleiches Muster wie [`NetClient::send_warp_to_target`]).
    pub fn send_warp_to_position(
        &mut self,
        position_m: [f64; 3],
        range_m: f64,
        instant: bool,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let bytes = encode(&ClientMessage::WarpToPositionCommand {
            position_m_f64: position_m,
            range_m,
            instant,
        })?;
        self.client
            .send_message(DefaultChannel::ReliableOrdered, bytes);
        Ok(())
    }

    /// v0.1.6.28 (Prompt 6.8c): Reiht `ClientMessage::AlignToCommand
    /// { target, approach }` auf den **zuverlässig sortierten** Channel
    /// ein. Eigenständiges Align-Manöver ohne Warp-Auslösung (das Schiff
    /// fliegt die Zielpeilung an); Antwort likewise via
    /// [`ServerMessage::WarpResult`].
    ///
    /// v0.1.6.60 (Prompt 6.60): `approach = true` startet den
    /// serverautoritativen Anflug-Autopiloten (sichtbarer Anflug:
    /// Ausrichten + 50 % Schub, Ankunft bei ~500 m, Abbruch per
    /// manuellem `FlightInput`/`CancelWarpCommand`) — der Doppelklick
    /// im Übersichts-Panel nutzt diesen Pfad; `false` bleibt das reine
    /// Menü-Align (Warp-Runtime, `auto_warp = false`).
    pub fn send_align_to_target(
        &mut self,
        target: TargetRef,
        approach: bool,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let bytes = encode(&ClientMessage::AlignToCommand { target, approach })?;
        self.client
            .send_message(DefaultChannel::ReliableOrdered, bytes);
        Ok(())
    }

    /// v0.1.6.28 (Prompt 6.8c): Reiht `ClientMessage::CancelWarpCommand`
    /// auf den **zuverlässig sortierten** Channel ein. Idempotent beim
    /// Server (kein laufender Warp => No-op); der Abbruch endet mit
    /// zuverlässiger [`ServerMessage::WarpTelemetry`] (`Idle`).
    pub fn send_cancel_warp(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        let bytes = encode(&ClientMessage::CancelWarpCommand)?;
        self.client
            .send_message(DefaultChannel::ReliableOrdered, bytes);
        Ok(())
    }

    /// v0.5.2 (Prompt 5.3): Reiht `ClientMessage::HangarTransfer
    /// { item_id, quantity, to_hangar }` auf den **zuverlässig
    /// sortierten** Channel ein (Flush erst im nächsten
    /// [`NetClient::update`]).
    ///
    /// Server-Autorität: Der Server verlangt, dass das Schiff in einer
    /// Raumstation-Zone (andockbar) steht, prüft den Quellen-Bestand
    /// (Laderaum bzw. Hangar der Station) und beim Transfer in den
    /// Laderaum die Frachtraum-Kapazität der Schiffsvorlage — Antwort
    /// mit [`ServerMessage::HangarResult`]. Ein Transfer ist
    /// zustandsbehaftet und darf nicht verloren gehen, daher
    /// zuverlässiger Channel (anders als `FlightInput`).
    pub fn send_hangar_transfer(
        &mut self,
        item_id: &str,
        quantity: i64,
        to_hangar: bool,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let bytes = encode(&ClientMessage::HangarTransfer {
            item_id: item_id.to_string(),
            quantity,
            to_hangar,
        })?;
        self.client
            .send_message(DefaultChannel::ReliableOrdered, bytes);
        Ok(())
    }

    /// v0.2.2: Holt **alle** aktuell in der [`NetClient::rx_queue`]
    /// liegenden, decodierten `ServerMessage`s ab (die Queue wird danach
    /// geleert) — einschliesslich Pong-Antworten und World-Snapshots.
    pub fn recv_messages(&mut self) -> Vec<ServerMessage> {
        self.pump_rx_queue();
        let mut drained = VecDeque::new();
        std::mem::swap(&mut self.rx_queue, &mut drained);
        drained.into_iter().collect()
    }

    /// v0.2.2: Holt den ersten eingehenden [`ServerMessage::WorldSnapshot`]
    /// aus der [`NetClient::rx_queue`] (dort entfernen). `None` = noch
    /// keiner eingegangen; im Zweifel nach dem naechsten
    /// [`NetClient::update`] erneut pollen.
    pub fn recv_world_snapshot(&mut self) -> Option<ServerMessage> {
        self.pump_rx_queue();
        let index = self
            .rx_queue
            .iter()
            .position(|msg| matches!(msg, ServerMessage::WorldSnapshot { .. }))?;
        self.rx_queue.remove(index)
    }

    /// v0.4.0 (Prompt 4.1): Holt den ersten eingehenden
    /// [`ServerMessage::FittingResult`] aus der [`NetClient::rx_queue`]
    /// (dort entfernen). `None` = noch keines eingegangen; im Zweifel
    /// nach dem nächsten [`NetClient::update`] erneut pollen.
    ///
    /// Symmetrisch zu [`NetClient::recv_world_snapshot`]: fremde
    /// Nachrichten (z. B. World-Snapshots) bleiben in der Queue und
    /// werden von deren Accessor abgeholt.
    pub fn recv_fitting_result(&mut self) -> Option<ServerMessage> {
        self.pump_rx_queue();
        let index = self
            .rx_queue
            .iter()
            .position(|msg| matches!(msg, ServerMessage::FittingResult { .. }))?;
        self.rx_queue.remove(index)
    }

    /// v0.4.1 (Prompt 4.2): Holt den ersten eingehenden
    /// [`ServerMessage::CombatResult`] aus der [`NetClient::rx_queue`]
    /// (dort entfernen). `None` = noch keines eingegangen; im Zweifel
    /// nach dem nächsten [`NetClient::update`] erneut pollen.
    ///
    /// Symmetrisch zu [`NetClient::recv_fitting_result`]: fremde
    /// Nachrichten (z. B. World-Snapshots) bleiben in der Queue und
    /// werden von deren Accessor abgeholt. Die Godot-Brücke konsumiert
    /// `CombatResult` erst ab Prompt 4.3 (Kampf-HUD).
    pub fn recv_combat_result(&mut self) -> Option<ServerMessage> {
        self.pump_rx_queue();
        let index = self
            .rx_queue
            .iter()
            .position(|msg| matches!(msg, ServerMessage::CombatResult { .. }))?;
        self.rx_queue.remove(index)
    }

    /// v0.5.0 (Prompt 5.1): Holt den ersten eingehenden
    /// [`ServerMessage::WarpResult`] aus der [`NetClient::rx_queue`]
    /// (dort entfernen). `None` = noch keines eingegangen; im Zweifel
    /// nach dem nächsten [`NetClient::update`] erneut pollen.
    ///
    /// Symmetrisch zu [`NetClient::recv_combat_result`]: fremde
    /// Nachrichten (z. B. World-Snapshots) bleiben in der Queue und
    /// werden von deren Accessor abgeholt. Die Godot-Brücke konsumiert
    /// `WarpResult` seit Prompt 5.1 (Warp-/Sprungtor-HUD-Feedback).
    pub fn recv_warp_result(&mut self) -> Option<ServerMessage> {
        self.pump_rx_queue();
        let index = self
            .rx_queue
            .iter()
            .position(|msg| matches!(msg, ServerMessage::WarpResult { .. }))?;
        self.rx_queue.remove(index)
    }

    /// v0.5.2 (Prompt 5.3): Holt den ersten eingehenden
    /// [`ServerMessage::HangarResult`] aus der [`NetClient::rx_queue`]
    /// (dort entfernen). `None` = noch keines eingegangen; im Zweifel
    /// nach dem nächsten [`NetClient::update`] erneut pollen.
    ///
    /// Symmetrisch zu [`NetClient::recv_warp_result`]: fremde
    /// Nachrichten (z. B. World-Snapshots) bleiben in der Queue und
    /// werden von deren Accessor abgeholt. Die Godot-Brücke konsumiert
    /// `HangarResult` seit Prompt 5.3 (Hangar-UI-Feedback).
    pub fn recv_hangar_result(&mut self) -> Option<ServerMessage> {
        self.pump_rx_queue();
        let index = self
            .rx_queue
            .iter()
            .position(|msg| matches!(msg, ServerMessage::HangarResult { .. }))?;
        self.rx_queue.remove(index)
    }

    /// v0.1.6.28 (Prompt 6.8c): Holt die erste eingehende
    /// [`ServerMessage::WarpTelemetry`] aus der [`NetClient::rx_queue`]
    /// (dort entfernen). `None` = noch keines eingegangen; im Zweifel
    /// nach dem nächsten [`NetClient::update`] erneut pollen.
    ///
    /// Symmetrisch zu [`NetClient::recv_warp_result`]: fremde
    /// Nachrichten (z. B. World-Snapshots) bleiben in der Queue und
    /// werden von deren Accessor abgeholt. Die Godot-Brücke konsumiert
    /// `WarpTelemetry` seit Prompt 6.8c (Warp-HUD + Warp-FX).
    pub fn recv_warp_telemetry(&mut self) -> Option<ServerMessage> {
        self.pump_rx_queue();
        let index = self
            .rx_queue
            .iter()
            .position(|msg| matches!(msg, ServerMessage::WarpTelemetry { .. }))?;
        self.rx_queue.remove(index)
    }

    /// Leiert beide Standard-Channels ab, decodiert jede Nachricht und
    /// reiht die Treffer in [`NetClient::rx_queue`] ein.
    ///
    /// Der Decode-Treffer wird hier bewusst **nicht** exhaustiv gematcht
    /// (anders als das alte `recv_pong`): Die Queue ist variantenoffen
    /// gedacht und reicht jede decodierbare Nachricht durch — unbegrenzte
    /// neue [`ServerMessage`]-Varianten erfordern hier keine Anpassung.
    ///
    /// v0.1.5.7 (Hardening): Nicht dekodierbare Nachrichten werden nicht mehr
    /// still verworfen, sondern mit `decode_errors` mitgezählt und rate-limited
    /// geloggt (max. 1x je [`DECODE_ERROR_LOG_INTERVAL`]). Hintergrund: Eine
    /// veraltete GDExtension (`.so`) gegen einen neueren Server dekodiert keine
    /// `WorldSnapshot`s mehr — das äußerte sich bisher als „verbunden, aber
    /// leer“ (HUD 0/0/0, kein Schiff), ohne dass eine einzige Logzeile den
    /// Grund nannte.
    fn pump_rx_queue(&mut self) {
        loop {
            // DefaultChannel ist nicht Copy -> pro Channel ein frischer Wert.
            let raw = match self.client.receive_message(DefaultChannel::Unreliable) {
                Some(msg) => Some(msg),
                None => self.client.receive_message(DefaultChannel::ReliableOrdered),
            };
            match raw {
                Some(msg) => match decode::<ServerMessage>(&msg) {
                    Ok(decoded) => self.rx_queue.push_back(decoded),
                    Err(err) => {
                        self.decode_errors += 1;
                        let now = Instant::now();
                        let should_log = self.last_decode_error_log.is_none_or(|last| {
                            now.duration_since(last) >= DECODE_ERROR_LOG_INTERVAL
                        });
                        if should_log {
                            self.last_decode_error_log = Some(now);
                            log::error!(
                                "Nachricht konnte nicht dekodiert werden ({err}); bisher {} \
                                 Fehler — läuft eine veraltete GDExtension \
                                 (target/debug/libragespace_client.so) gegen einen neueren \
                                 Server? Bitte `cargo build --workspace` ausführen.",
                                self.decode_errors
                            );
                        }
                        continue;
                    }
                },
                None => return,
            }
        }
    }

    /// Trennt sofort (sendet das Disconnect-Packet direkt) und setzt den
    /// Client-Zustand zurueck. Nachfolgende [`NetClient::update`]-Aufrufe
    /// liefern dann `Err` — Client verwerfen oder mit [`NetClient::connect`]
    /// neu erzeugen.
    pub fn disconnect(&mut self) {
        self.transport.disconnect();
        self.client.disconnect();
    }
}
