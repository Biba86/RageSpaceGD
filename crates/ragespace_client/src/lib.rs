//! # ragespace_client
//!
//! Client-seitige RageSpace-Bibliothek.
//!
//! v0.1.0 war ein reines Geruest: `ragespace_shared`-Einbindung,
//! client-seitige Netzwerk-Typen und die reine Ping-/Pong-Antwortlogik.
//! v0.1.2 (Schritt 1.3) ergänzt [`net::NetClient`]: nicht-blockierender
//! UDP-Client via `renet`/`renet_netcode` mit echtem Handshake und
//! Ping/Pong-Roundtrip gegen den Dedicated Server. Die Godot-Anbindung als
//! GDExtension (`godot`/`gdext`-Crate, `NetworkNode` etc.) folgt in
//! Schritt 3.1 (v0.3.0).

pub mod net;

pub use net::NetClient;
pub use ragespace_shared::{ClientMessage, ServerMessage};

/// Beantwortet eine eingehende [`ClientMessage`].
///
/// Reine Funktion (kein IO, deterministisch) – dieselbe Logik kann spaeter
/// sowohl im Integrationstest (Schritt 1.3) als auch serverseitig
/// wiederverwendet werden.
pub fn respond(msg: &ClientMessage) -> ServerMessage {
    match msg {
        ClientMessage::Ping { timestamp } => ServerMessage::Pong { timestamp: *timestamp },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ping_erhaelt_pong_mit_gleichem_timestamp() {
        let ping = ClientMessage::Ping { timestamp: 1234 };
        assert_eq!(respond(&ping), ServerMessage::Pong { timestamp: 1234 });
    }
}