//! Netzwerk-Nachrichten (Wire-Protokoll) für RageSpace.
//!
//! Dedicated Server und Client teilen sich diese Crate und codieren alle
//! Nachrichten binär mit `bincode` (auf Basis von `serde`). Damit bleibt die
//! Serialisierung auf beiden Seiten symmetrisch.

use serde::{Deserialize, Serialize};

/// Nachricht vom Client zum Server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClientMessage {
    /// Herzschlag-/Verbindungsprüfung des Clients.
    ///
    /// `timestamp` ist der Sendezeitpunkt in Millisekunden seit der
    /// UNIX-Epoche. Der Server gibt den Wert unverändert im
    /// [`ServerMessage::Pong`] zurück, damit der Client die
    /// Round-Trip-Zeit (RTT) berechnen kann.
    Ping { timestamp: u64 },
}

/// Nachricht vom Server zum Client.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServerMessage {
    /// Antwort auf [`ClientMessage::Ping`].
    ///
    /// `timestamp` ist der unverändert aus dem Ping übernommene
    /// Sendezeitpunkt (Millisekunden seit UNIX-Epoche); der Client
    /// berechnet daraus `RTT = aktuelle Zeit - timestamp`.
    Pong { timestamp: u64 },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ping_uebersteht_bincode_roundtrip() {
        let msg = ClientMessage::Ping {
            timestamp: 1_700_000_000_123,
        };
        let bytes = bincode::serialize(&msg).expect("Serialisierung von Ping muss klappen");
        let decoded: ClientMessage =
            bincode::deserialize(&bytes).expect("Deserialisierung von Ping muss klappen");
        assert_eq!(msg, decoded);
    }

    #[test]
    fn pong_uebersteht_bincode_roundtrip() {
        let msg = ServerMessage::Pong {
            timestamp: u64::MAX,
        };
        let bytes = bincode::serialize(&msg).expect("Serialisierung von Pong muss klappen");
        let decoded: ServerMessage =
            bincode::deserialize(&bytes).expect("Deserialisierung von Pong muss klappen");
        assert_eq!(msg, decoded);
    }

    #[test]
    fn ping_wire_format_u32_index_plus_u64_timestamp() {
        // Dokumentiert das bincode-1.3-Wire-Format:
        // u32 little-endian Varianten-Index (0 = erste Variante) + u64
        // little-endian Payload. Spätere Schritte (Framing, Kompression)
        // setzen auf diesem Format auf.
        let bytes = bincode::serialize(&ClientMessage::Ping { timestamp: 42 }).unwrap();
        assert_eq!(bytes, vec![0, 0, 0, 0, 42, 0, 0, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn decode_unbekannter_varianten_index_liefert_fehler() {
        // Defensivität für später: Ein Index, den es im Enum nicht gibt,
        // muss als Fehler zurückkommen – nicht als Erfolg oder Panic.
        let mut bytes = vec![0u8; 12];
        bytes[0..4].copy_from_slice(&99u32.to_le_bytes()); // Ungültiger Varianten-Index
        bytes[4..12].copy_from_slice(&42u64.to_le_bytes());
        assert!(bincode::deserialize::<ClientMessage>(&bytes).is_err());
    }
}