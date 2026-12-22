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

    #[test]
    fn encode_decode_roundtrip_update_fitting() {
        // v0.4.0 (Prompt 4.1): Der neue Client-Server-Pfad Fitting muss
        // den zentralen Codec symmetrisch durchlaufen.
        use crate::fitting::ShipFitting;
        let msg = ClientMessage::UpdateFitting {
            fitting: ShipFitting {
                high: vec![Some("laser_01".to_string())],
                ..Default::default()
            },
        };
        let bytes = encode(&msg).expect("encode muss klappen");
        let decoded: ClientMessage = decode(&bytes).expect("decode muss klappen");
        assert_eq!(msg, decoded);
    }

    #[test]
    fn decode_von_manipuliertem_und_abgeschnittenem_fitting_packet_liefert_fehler() {
        // v0.4.0 (Prompt 4.1): Manipulierte Längen-Prefixe oder
        // abgeschnittene Pakete dürfen nicht paniken (bincode 1.3 prüft
        // Listenlängen gegen die tatsächlich vorhandenen Bytes) — nur ein
        // sauberer Fehler. Der Server verarbeitet fremde Bytes bereits
        // defensiv (`warn!` statt Panic).
        use crate::fitting::ShipFitting;
        let msg = ClientMessage::UpdateFitting {
            fitting: ShipFitting {
                high: vec![Some("laser_01".to_string())],
                ..Default::default()
            },
        };
        let mut bytes = encode(&msg).expect("encode muss klappen");

        // Wire-Layout: u32 Varianten-Index, danach pro Vec eine u64-
        // Länge — die Länge der `high`-Liste beginnt bei Byte 4.
        bytes[4..12].copy_from_slice(&(u64::MAX / 2).to_le_bytes());
        assert!(
            decode::<ClientMessage>(&bytes).is_err(),
            "manipulierte Listenlänge muss als Fehler enden"
        );

        // Abgeschnittenes Paket: die letzten Bytes fehlen.
        let original = encode(&msg).expect("encode muss klappen");
        let truncated = &original[..original.len() - 1];
        assert!(
            decode::<ClientMessage>(truncated).is_err(),
            "abgeschnittenes Paket muss als Fehler enden"
        );
    }
}
