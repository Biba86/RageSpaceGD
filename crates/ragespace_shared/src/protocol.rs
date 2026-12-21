//! Gemeinsame Protokoll-Konstanten für das RageSpace-Wire-Protokoll.
//!
//! [`PROTOCOL_ID`] identifiziert Spiel/Protokoll-Version im
//! Verbindungs-Handshake von renet/netcode (Transport-Layer). Server und
//! Client müssen denselben Wert verwenden, sonst verweigert der
//! Transport die Verbindung.

/// Eindeutige Protokoll-ID für den renet/netcode-Transport-Layer.
///
/// Wird vom Dedicated Server (`ServerConfig.protocol_id`) und später vom
/// Client (`ClientAuthentication`) verwendet. Bei inkompatiblen
/// Änderungen am Handshake oder Wire-Format muss dieser Wert erhöht
/// werden – alte Clients können sich dann nicht mit neuen Servern
/// verbinden (gewollt).
pub const PROTOCOL_ID: u64 = 1;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protocol_id_aendert_sich_nur_bewusst() {
        // Change-Detector: Fällt dieser Test fehl, wurde PROTOCOL_ID
        // ohne Dokumentation geändert – Server-/Client-Auswirkung prüfen
        // und in der VERSION.md begründen.
        assert_eq!(PROTOCOL_ID, 1);
    }
}