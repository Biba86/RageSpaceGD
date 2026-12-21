//! Binär-Codec für Netzwerk-Nachrichten (`bincode`).
//!
//! Server und Client verwenden exakt diese Funktionen, um Nachrichten binär
//! zu codieren bzw. zu decodieren – so bleibt das Wire-Format auf beiden
//! Seiten symmetrisch.

use serde::{de::DeserializeOwned, Serialize};

/// Codiert eine Nachricht binär (`bincode`) für den Versand über das Netzwerk.
pub fn encode<T: Serialize>(msg: &T) -> Result<Vec<u8>, bincode::Error> {
    bincode::serialize(msg)
}

/// Decodiert eine binär codierte Nachricht (`bincode`) zurück in den Typ `T`.
pub fn decode<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, bincode::Error> {
    bincode::deserialize(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::messages::{ClientMessage, ServerMessage};

    #[test]
    fn encode_decode_roundtrip_ping() {
        let msg = ClientMessage::Ping { timestamp: 99 };
        let bytes = encode(&msg).expect("encode muss klappen");
        let decoded: ClientMessage = decode(&bytes).expect("decode muss klappen");
        assert_eq!(msg, decoded);
    }

    #[test]
    fn encode_decode_roundtrip_pong() {
        let msg = ServerMessage::Pong { timestamp: 0 };
        let bytes = encode(&msg).expect("encode muss klappen");
        let decoded: ServerMessage = decode(&bytes).expect("decode muss klappen");
        assert_eq!(msg, decoded);
    }

    #[test]
    fn decode_von_muell_liefert_fehler() {
        // Defensivität für später: Ungültige Bytes dürfen nicht paniken,
        // sondern müssen als Fehler zurückgegeben werden.
        let garbage = [0xFF, 0xFE, 0xFD, 0xFC];
        assert!(decode::<ClientMessage>(&garbage).is_err());
    }
}