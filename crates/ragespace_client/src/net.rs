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

use std::net::{SocketAddr, UdpSocket};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use renet::{ConnectionConfig, DefaultChannel, RenetClient};
use renet_netcode::{ClientAuthentication, NetcodeClientTransport};

use ragespace_shared::{decode, encode, ClientMessage, ServerMessage, PROTOCOL_ID};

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
pub struct NetClient {
    client: RenetClient,
    transport: NetcodeClientTransport,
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

        Ok(Self { client, transport })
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

    /// Leiert beide Standard-Channels ab und gibt den Zeitstempel des
    /// ersten empfangenen `ServerMessage::Pong` zurueck.
    ///
    /// Nicht decodierbare Nachrichten werden uebersprungen; der Decode-
    /// Treffer wird exhaustiv gematcht (aktuell existiert nur `Pong`).
    /// `None` = noch kein Pong eingegangen; im Zweifel erneut nach dem
    /// naechsten [`NetClient::update`] pollen.
    pub fn recv_pong(&mut self) -> Option<u64> {
        loop {
            // DefaultChannel ist nicht Copy -> pro Channel ein frischer Wert.
            let raw = match self.client.receive_message(DefaultChannel::Unreliable) {
                Some(msg) => Some(msg),
                None => self.client.receive_message(DefaultChannel::ReliableOrdered),
            };
            match raw {
                Some(msg) => match decode::<ServerMessage>(&msg) {
                    // Exhaustiv ohne `_`-Zweig: sobald `ServerMessage` weitere
                    // Varianten erhaelt, erzwingt der Compiler hier die
                    // Behandlung (analog zur Server-Seite in net.rs).
                    Ok(ServerMessage::Pong { timestamp }) => return Some(timestamp),
                    Err(_) => continue,
                },
                None => return None,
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