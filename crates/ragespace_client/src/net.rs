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
//! [`ClientMessage::UpdateFitting`] auf den zuverlaessigen Channel ein
//! (der Server validiert strikt und antwortet mit
//! [`ServerMessage::FittingResult`]); [`NetClient::recv_fitting_result`]
//! holt das Ergebnis aus der internen Queue. Die Godot-Brücke konsumiert
//! `FittingResult` erst ab Prompt 4.3 (Fitting-UI).

use std::collections::VecDeque;
use std::net::{SocketAddr, UdpSocket};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use glam::Vec3;
use renet::{ConnectionConfig, DefaultChannel, RenetClient};
use renet_netcode::{ClientAuthentication, NetcodeClientTransport};

use ragespace_shared::{
    decode, encode, ClientMessage, ServerMessage, ShipFitting, PROTOCOL_ID,
};

/// Lokale Bind-Adresse des Clients: Port `0` laesst das OS einen freien
/// ephemeren Port vergeben (parallel-test-safe, analog zum Server).
const LOCAL_BIND_ADDR: &str = "127.0.0.1:0";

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
pub struct NetClient {
    client: RenetClient,
    transport: NetcodeClientTransport,
    /// v0.2.2: Queue fuer entschlüsselte `ServerMessage`s (beide
    /// Standard-Channels), damit `recv_pong` fremde Nachrichten (z. B.
    /// World-Snapshots) nicht verwirft und `recv_messages` /
    /// `recv_world_snapshot` sie abholen koennen.
    rx_queue: VecDeque<ServerMessage>,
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
        self.client
            .send_message(DefaultChannel::Unreliable, bytes);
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
        let bytes = encode(&ClientMessage::UpdateFitting { fitting: fitting.clone() })?;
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

    /// Leiert beide Standard-Channels ab, decodiert jede Nachricht und
    /// reiht die Treffer in [`NetClient::rx_queue`] ein.
    ///
    /// Der Decode-Treffer wird hier bewusst **nicht** exhaustiv gematcht
    /// (anders als das alte `recv_pong`): Die Queue ist variantenoffen
    /// gedacht und reicht jede decodierbare Nachricht durch — unbegrenzte
    /// neue [`ServerMessage`]-Varianten erfordern hier keine Anpassung.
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
                    Err(_) => continue,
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