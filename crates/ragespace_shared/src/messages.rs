//! Netzwerk-Nachrichten (Wire-Protokoll) für RageSpace.
//!
//! Dedicated Server und Client teilen sich diese Crate und codieren alle
//! Nachrichten binär mit `bincode` (auf Basis von `serde`). Damit bleibt die
//! Serialisierung auf beiden Seiten symmetrisch.

use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

use crate::fitting::{EffectiveShipStats, ShipFitting};

/// Nachricht vom Client zum Server.
//
// v0.2.1: `Eq` wurde entfernt, weil [`ClientMessage::FlightInput`]
// `glam::Vec3`-Felder trägt (Gleitkomma-Typen sind nur `PartialEq`,
// nicht `Eq`). Die Wire-Kompatibilität bleibt: `Ping` bleibt
// Varianten-Index 0, `FlightInput` hängt als Index 1 dahinter.
// v0.4.0 (Prompt 4.1): `UpdateFitting` hängt als Index 2 dahinter —
// neue Varianten werden ausschließlich ANGEHÄNGT.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ClientMessage {
    /// Herzschlag-/Verbindungsprüfung des Clients.
    ///
    /// `timestamp` ist der Sendezeitpunkt in Millisekunden seit der
    /// UNIX-Epoche. Der Server gibt den Wert unverändert im
    /// [`ServerMessage::Pong`] zurück, damit der Client die
    /// Round-Trip-Zeit (RTT) berechnen kann.
    Ping { timestamp: u64 },
    /// v0.2.1 (Schritt 2.2): Steuer-Input für die 6-DOF-Flugphysik.
    ///
    /// Beide Vektoren leben im **lokalen Schiffsraum** und werden pro
    /// Achse in `[-1.0, 1.0]` interpretiert; der Server klemmt sie in
    /// [`crate::physics::step_ship_physics`] zusätzlich absichernd ab.
    ///
    /// - `thrust`: Schubvektor — `-Z` = vorwärts (Bug), `+X` =
    ///   Steuerbord, `+Y` = oben.
    /// - `rotation`: Rotations-Input — `x` = Pitch, `y` = Yaw, `z` =
    ///   Roll (Vorzeichen nach der Right-Hand-Regel um die lokale
    ///   Achse).
    ///
    /// Overall-Koordinatensystem (rechtshändig): siehe [`crate::physics`].
    FlightInput { thrust: Vec3, rotation: Vec3 },
    /// v0.4.0 (Prompt 4.1): Fitting-Änderung des eigenen Schiffs.
    ///
    /// Der Server validiert das Fitting strikt gegen die Schiffsvorlage
    /// und den Modul-Katalog ([`crate::fitting::validate_fitting`]) und
    /// antwortet mit [`ServerMessage::FittingResult`]. Bei Erfolg wirkt
    /// die Effective-Masse ab dem nächsten Physik-Tick des Servers.
    UpdateFitting { fitting: ShipFitting },
}

/// Stabile Identität eines Entities in der Welt (Schritt 2.3, v0.2.2).
///
/// Aktuell entspricht die [`EntityId`] der renet-Client-ID des Besitzers
/// (1 Client = 1 Schiff); später (mehrere Schiffe pro Client, Stationen,
/// Drohnen) vergibt sie der Server und bleibt sie über die Verbindung
/// hinweg stabil.
pub type EntityId = u64;

/// Momentaufnahme eines Schiffes im Welt-Zustand (Schritt 2.3, v0.2.2).
///
/// Wird vom Server jeden Tick (30 Hz) als Teil des
/// [`ServerMessage::WorldSnapshot`] an alle Clients broadcastet. Alle
/// Werte sind Welt-Koordinaten (Koordinatensystem-Regeln: siehe
/// [`crate::physics`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShipSnapshot {
    /// Eindeutige Identität des Schiffes in der Welt (siehe [`EntityId`]).
    pub entity_id: EntityId,
    /// `id` der [`crate::templates::ShipTemplate`]-Vorlage (z. B.
    /// `frigate_01`) — steuert Aussehen und Stammwerte für den Client.
    pub ship_template_id: String,
    /// Welt-Position in Metern.
    pub position: Vec3,
    /// Orientierung als Einheits-Quaternion (`Quat::IDENTITY` = Bug zeigt
    /// Richtung `-Z`).
    pub rotation: Quat,
    /// Welt-Geschwindigkeit in m/s.
    pub velocity: Vec3,
}

/// Nachricht vom Server zum Client.
//
// v0.2.2: `Eq` wurde entfernt, weil [`ServerMessage::WorldSnapshot`]
// [`ShipSnapshot`]-Listen mit `glam`-Gleitkomma-Feldern trägt (nur
// `PartialEq`, nicht `Eq`). Die Wire-Kompatibilität bleibt: `Pong`
// bleibt Varianten-Index 0, `WorldSnapshot` hängt als Index 1 dahinter.
// v0.4.0 (Prompt 4.1): `FittingResult` hängt als Index 2 dahinter —
// neue Varianten werden ausschließlich ANGEHÄNGT.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ServerMessage {
    /// Antwort auf [`ClientMessage::Ping`].
    ///
    /// `timestamp` ist der unverändert aus dem Ping übernommene
    /// Sendezeitpunkt (Millisekunden seit UNIX-Epoche); der Client
    /// berechnet daraus `RTT = aktuelle Zeit - timestamp`.
    Pong { timestamp: u64 },
    /// v0.2.2 (Schritt 2.3): Welt-Zustand aller sichtbaren Schiffe.
    ///
    /// Der Server broadcastet die Liste jeden Tick (30 Hz) an alle
    /// verbundenen Clients; `ships` ist deterministisch nach
    /// [`EntityId`] sortiert. Delta-Sync (nur geänderte Schiffe) folgt
    /// in einem späteren Schritt.
    WorldSnapshot { ships: Vec<ShipSnapshot> },
    /// v0.4.0 (Prompt 4.1): Ergebnis der serverseitigen
    /// Fitting-Validierung (Antwort auf [`ClientMessage::UpdateFitting`]).
    ///
    /// Erfolg: `ok = true`, `error = None`, `stats = Some(...)` — die
    /// [`EffectiveShipStats`] des validierten Fittings (inkl.
    /// Effective-Masse). Ablehnung: `ok = false`,
    /// `error = Some(Meldung)`, `stats = None`; das zuvor gültige
    /// Fitting bleibt dann aktiv.
    FittingResult {
        /// `true` = Fitting gültig und serverseitig übernommen.
        ok: bool,
        /// Fehlermeldung bei Ablehnung (sonst `None`).
        error: Option<String>,
        /// Effektiv-Werte bei Erfolg (sonst `None`).
        stats: Option<EffectiveShipStats>,
    },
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

    #[test]
    fn flight_input_uebersteht_bincode_roundtrip() {
        // v0.2.1: glam-Vektoren (serde-Feature) müssen bincode-1.3-
        // kompatibel sein — Server und Client teilen sich das Format.
        let msg = ClientMessage::FlightInput {
            thrust: Vec3::new(0.25, -1.0, 0.75),
            rotation: Vec3::new(-0.5, 0.125, 1.0),
        };
        let bytes =
            bincode::serialize(&msg).expect("Serialisierung von FlightInput muss klappen");
        let decoded: ClientMessage =
            bincode::deserialize(&bytes).expect("Deserialisierung von FlightInput muss klappen");
        assert_eq!(msg, decoded);
    }

    #[test]
    fn flight_input_wire_format_index_eins_plus_zwei_vec3() {
        // Dokumentiert das Wire-Format: u32 little-endian Varianten-Index
        // (1, weil `Ping` Index 0 bleibt) + je Vec3 drei f32
        // little-endian => 4 + 12 + 12 = 28 Bytes.
        let msg = ClientMessage::FlightInput {
            thrust: Vec3::new(1.0, 0.0, -1.0),
            rotation: Vec3::ZERO,
        };
        let bytes = bincode::serialize(&msg).unwrap();
        assert_eq!(bytes.len(), 28);
        assert_eq!(&bytes[0..4], &1u32.to_le_bytes()); // Varianten-Index
        assert_eq!(&bytes[4..8], &1.0f32.to_le_bytes()); // thrust.x
        assert_eq!(&bytes[12..16], &(-1.0f32).to_le_bytes()); // thrust.z
        assert_eq!(&bytes[16..28], &[0u8; 12]); // rotation = Null-Vektor
    }

    #[test]
    fn world_snapshot_uebersteht_bincode_roundtrip() {
        // v0.2.2: Zwei Schiffe mit realistischen Werten — Server und
        // Client müssen das Format symmetrisch coden/lesen können.
        let ships = vec![
            ShipSnapshot {
                entity_id: 7,
                ship_template_id: "frigate_01".to_string(),
                position: Vec3::new(1.5, -2.0, 100.25),
                rotation: Quat::from_axis_angle(Vec3::Y, 0.5),
                velocity: Vec3::new(0.0, 0.0, -5.5),
            },
            ShipSnapshot {
                entity_id: 42,
                ship_template_id: "frigate_01".to_string(),
                position: Vec3::ZERO,
                rotation: Quat::IDENTITY,
                velocity: Vec3::ZERO,
            },
        ];
        let msg = ServerMessage::WorldSnapshot { ships };
        let bytes =
            bincode::serialize(&msg).expect("Serialisierung von WorldSnapshot muss klappen");
        let decoded: ServerMessage =
            bincode::deserialize(&bytes).expect("Deserialisierung von WorldSnapshot muss klappen");
        assert_eq!(msg, decoded);
    }

    #[test]
    fn world_snapshot_wire_format_index_eins() {
        // Dokumentiert das Wire-Format: u32 little-endian Varianten-Index
        // (1, weil `Pong` Index 0 bleibt). Payload beginnt mit der
        // u64-Listenlänge, danach pro Schiff die u64-EntityId.
        let msg = ServerMessage::WorldSnapshot {
            ships: vec![ShipSnapshot {
                entity_id: 1,
                ship_template_id: "x".to_string(),
                position: Vec3::ZERO,
                rotation: Quat::IDENTITY,
                velocity: Vec3::ZERO,
            }],
        };
        let bytes = bincode::serialize(&msg).unwrap();
        assert_eq!(&bytes[0..4], &1u32.to_le_bytes()); // Varianten-Index
        assert_eq!(&bytes[4..12], &1u64.to_le_bytes()); // 1 Schiff in der Liste
        assert_eq!(&bytes[12..20], &1u64.to_le_bytes()); // entity_id = 1
    }

    #[test]
    fn update_fitting_uebersteht_bincode_roundtrip() {
        // v0.4.0 (Prompt 4.1): gemischtes Fitting (belegte + freie Slots,
        // mehrere Kategorien) muss symmetrisch coden/lesbar sein.
        let msg = ClientMessage::UpdateFitting {
            fitting: ShipFitting {
                high: vec![Some("laser_01".to_string()), None],
                mid: vec![],
                low: vec![Some("laser_01".to_string())],
            },
        };
        let bytes =
            bincode::serialize(&msg).expect("Serialisierung von UpdateFitting muss klappen");
        let decoded: ClientMessage =
            bincode::deserialize(&bytes).expect("Deserialisierung von UpdateFitting muss klappen");
        assert_eq!(msg, decoded);
    }

    #[test]
    fn fitting_result_uebersteht_bincode_roundtrip() {
        // Erfolg mit Stats …
        let ok_msg = ServerMessage::FittingResult {
            ok: true,
            error: None,
            stats: Some(EffectiveShipStats {
                ship_id: "frigate_01".to_string(),
                mass_kg: 127500.0,
                powergrid_used_mw: 6.0,
                powergrid_max_mw: 20.0,
                cpu_used_tf: 1.5,
                cpu_max_tf: 5.0,
                capacitor_used_gj: 3.0,
                capacitor_max_gj: 40.0,
                high_used: 3,
                mid_used: 0,
                low_used: 0,
                total_modules: 3,
            }),
        };
        let bytes =
            bincode::serialize(&ok_msg).expect("Serialisierung von FittingResult muss klappen");
        let decoded: ServerMessage =
            bincode::deserialize(&bytes).expect("Deserialisierung von FittingResult muss klappen");
        assert_eq!(ok_msg, decoded);

        // … und Ablehnung ohne Stats.
        let err_msg = ServerMessage::FittingResult {
            ok: false,
            error: Some("Powergrid-Überlast: 24 MW benötigt, nur 20 MW verfügbar".to_string()),
            stats: None,
        };
        let bytes =
            bincode::serialize(&err_msg).expect("Serialisierung von FittingResult muss klappen");
        let decoded: ServerMessage =
            bincode::deserialize(&bytes).expect("Deserialisierung von FittingResult muss klappen");
        assert_eq!(err_msg, decoded);
    }

    #[test]
    fn update_fitting_wire_format_index_zwei() {
        // Wire-Kompatibilitätsregel: neue Varianten werden nur
        // ANGEHÄNGT. `UpdateFitting` ist damit Varianten-Index 2 (nach
        // Ping=0, FlightInput=1); Payload = drei Vec-Listen (je u64-
        // Länge + Elemente) — leer => 4 + 3*8 = 28 Bytes.
        let msg = ClientMessage::UpdateFitting { fitting: ShipFitting::default() };
        let bytes = bincode::serialize(&msg).unwrap();
        assert_eq!(&bytes[0..4], &2u32.to_le_bytes()); // Varianten-Index 2
        assert_eq!(bytes.len(), 28);
    }

    #[test]
    fn fitting_result_wire_format_index_zwei() {
        // `FittingResult` ist Varianten-Index 2 (nach Pong=0,
        // WorldSnapshot=1); Payload: ok-Flag (bincode 1.3: bool =
        // 1 Byte), danach je Option eine Disciminante.
        let msg = ServerMessage::FittingResult { ok: true, error: None, stats: None };
        let bytes = bincode::serialize(&msg).unwrap();
        assert_eq!(&bytes[0..4], &2u32.to_le_bytes()); // Varianten-Index 2
        assert_eq!(bytes[4], 1); // ok = true
    }
}