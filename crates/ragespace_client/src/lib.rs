//! # ragespace_client
//!
//! Client-seitige RageSpace-Bibliothek.
//!
//! v0.1.0 war ein reines Geruest: `ragespace_shared`-Einbindung,
//! client-seitige Netzwerk-Typen und die reine Ping-/Pong-Antwortlogik.
//! v0.1.2 (Schritt 1.3) ergänzt [`net::NetClient`]: nicht-blockierender
//! UDP-Client via `renet`/`renet_netcode` mit echtem Handshake und
//! Ping/Pong-Roundtrip gegen den Dedicated Server.
//! v0.3.0 (Schritt 3.1) macht daraus eine Godot-4-GDExtension:
//! [`godot_bridge::NetworkNode`] kapselt [`NetClient`] als Godot-Klasse
//! (Signale `connected`/`disconnected`/`world_snapshot_received`,
//! Input-Weiterleitung, Snapshot-Payloads an GDScript); das zugehörige
//! Testprojekt liegt unter `godot/` im Workspace-Root.

pub mod godot_bridge;
pub mod net;
pub mod space_bridge;

pub use godot_bridge::NetworkNode;
pub use net::NetClient;
pub use ragespace_shared::{ClientMessage, ServerMessage};

/// Beantwortet eine eingehende [`ClientMessage`].
///
/// Reine Funktion (kein IO, deterministisch) – dieselbe Logik kann spaeter
/// sowohl im Integrationstest (Schritt 1.3) als auch serverseitig
/// wiederverwendet werden.
///
/// v0.2.1: [`ClientMessage::FlightInput`] liefert `None` — der Input
/// erzeugt keine direkte Antwort, sondern wird serverseitig auf den
/// Physik-Zustand des Schiffes angewandt (Server-Autorität); sichtbares
/// Feedback folgt mit dem World-Snapshot (Schritt 2.3).
///
/// v0.4.0 (Prompt 4.1): [`ClientMessage::UpdateFitting`] liefert ebenfalls
/// `None` — die Fitting-Validierung ist strikt serverautoritär (siehe
/// `validate_fitting` in `ragespace_shared`); der Server antwortet
/// asynchron mit [`ServerMessage::FittingResult`], nicht als direkte
/// 1:1-Antwort.
///
/// v0.4.1 (Prompt 4.2): [`ClientMessage::LockTarget`],
/// [`ClientMessage::FireWeapons`], [`ClientMessage::StartMining`] und
/// [`ClientMessage::StopMining`] liefern ebenfalls `None` — Kampf und
/// Bergbau sind strikt serverautoritär (siehe `combat::CombatWorld` im
/// Server); der Server antwortet asynchron mit
/// [`ServerMessage::CombatResult`], nicht als direkte 1:1-Antwort.
///
/// v0.5.0 (Prompt 5.1): [`ClientMessage::WarpToZone`] und
/// [`ClientMessage::ActivateStargate`] liefern ebenfalls `None` —
/// Warp und Sprungtor-Sprung sind strikt serverautoritär (siehe
/// `combat::CombatWorld` im Server); der Server antwortet asynchron
/// mit [`ServerMessage::WarpResult`], nicht als direkte 1:1-Antwort.
///
/// v0.5.2 (Prompt 5.3): [`ClientMessage::HangarTransfer`] liefert
/// ebenfalls `None` — der Hangar-Transfer (Laderaum <-> Stations-
/// Hangar) ist strikt serverautoritär (Bestand + Frachtraum-Kapazität,
/// siehe `handle_hangar_transfer` im Server); der Server antwortet
/// asynchron mit [`ServerMessage::HangarResult`], nicht als direkte
/// 1:1-Antwort.
///
/// v0.1.5.6 (Prompt 5.7): [`ClientMessage::ToggleCruise`] liefert
/// ebenfalls `None` — die Cruise-Engine-Zustandsmaschine (Laden 1,5 s →
/// Active mit Schub-Limit-Boost → Entladen 2,0 s → Off) läuft strikt
/// serverautoritär in `combat::CombatWorld`; die aktuelle Phase kommt
/// asynchron mit [`ServerMessage::WorldSnapshot`] (`cruise_state`)
/// zurück, nicht als direkte 1:1-Antwort.
///
/// v0.1.6.26 (Prompt 6.8): [`ClientMessage::WarpToCommand`],
/// [`ClientMessage::AlignToCommand`] und [`ClientMessage::CancelWarpCommand`] liefern `None` — der serverautoritative 4-Phasen-Warp läuft in `warp_runtime` (Server); die Phase kommt asynchron mit [`ServerMessage::WarpTelemetry`] zurück.
///
/// v0.1.6.28 (Prompt 6.8c): [`net::NetClient`] sendet die drei Warp-
/// Kommandos via zuverlässiger Channel (`send_warp_to_target` /
/// `send_align_to_target` / `send_cancel_warp`); [`godot_bridge::NetworkNode`]
/// leitet die Phase als Signal `warp_telemetry_received` an GDScript weiter.
///
/// v0.1.6.29 (Prompt 6.8d): [`ClientMessage::WarpToPositionCommand`]
/// (Bookmark-Warp zu einer reinen Welt-Position) liefert ebenfalls
/// `None`; [`net::NetClient::send_warp_to_position`] sendet es via
/// zuverlässiger Channel. `WarpToCommand` trägt zusätzlich `range_m`
/// (gewünschte Ankunftsdistanz) — serverautoritär validiert.
///
/// v0.1.6.59 (Prompt 6.59): [`ClientMessage::WarpToCommand`] und
/// [`ClientMessage::WarpToPositionCommand`] tragen zusätzlich `instant`
/// (Sofort-Sprung per Kommando statt Timed-Flug — serverautoritär
/// zweigt der Server auf den Instant-Pfad um).
pub fn respond(msg: &ClientMessage) -> Option<ServerMessage> {
    match msg {
        ClientMessage::Ping { timestamp } => Some(ServerMessage::Pong {
            timestamp: *timestamp,
        }),
        ClientMessage::FlightInput { .. } => None,
        ClientMessage::UpdateFitting { .. } => None,
        ClientMessage::LockTarget { .. } => None,
        ClientMessage::FireWeapons => None,
        ClientMessage::StartMining => None,
        ClientMessage::StopMining => None,
        ClientMessage::WarpToZone { .. } => None,
        ClientMessage::ActivateStargate { .. } => None,
        ClientMessage::HangarTransfer { .. } => None,
        ClientMessage::ToggleCruise { .. } => None,
        ClientMessage::WarpToCommand { .. } => None,
        ClientMessage::AlignToCommand { .. } => None,
        ClientMessage::CancelWarpCommand => None,
        ClientMessage::WarpToPositionCommand { .. } => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ping_erhaelt_pong_mit_gleichem_timestamp() {
        let ping = ClientMessage::Ping { timestamp: 1234 };
        assert_eq!(
            respond(&ping),
            Some(ServerMessage::Pong { timestamp: 1234 })
        );
    }

    #[test]
    fn flight_input_liefert_keine_direkte_antwort() {
        // v0.2.1: Flug-Input wird serverseitig verarbeitet (Physik-Zustand,
        // Server-Autorität) und braucht keine direkte Antwort.
        use ragespace_shared::FlightInput;
        let empty = FlightInput::default();
        let msg = ClientMessage::FlightInput {
            thrust: empty.thrust,
            rotation: empty.rotation,
        };
        assert_eq!(respond(&msg), None);
    }

    #[test]
    fn update_fitting_liefert_keine_direkte_antwort() {
        // v0.4.0 (Prompt 4.1): Die Fitting-Validierung läuft strikt
        // serverautoritär; der Server antwortet asynchron mit
        // ServerMessage::FittingResult — keine direkte 1:1-Antwort.
        use ragespace_shared::ShipFitting;
        let msg = ClientMessage::UpdateFitting {
            fitting: ShipFitting::default(),
        };
        assert_eq!(respond(&msg), None);
    }

    #[test]
    fn kampfbefehle_liefern_keine_direkte_antwort() {
        // v0.4.1 (Prompt 4.2): Kampf-/Bergbau-Befehle werden serverseitig
        // gegen die CombatWorld geprüft; der Server antwortet asynchron
        // mit ServerMessage::CombatResult — keine direkte 1:1-Antwort.
        assert_eq!(respond(&ClientMessage::LockTarget { target: 42 }), None);
        assert_eq!(respond(&ClientMessage::FireWeapons), None);
        assert_eq!(respond(&ClientMessage::StartMining), None);
        assert_eq!(respond(&ClientMessage::StopMining), None);
    }

    #[test]
    fn cruise_taste_liefert_keine_direkte_antwort() {
        // v0.1.5.6 (Prompt 5.7): Der rohe Cruise-Tasten-Zustand wird in
        // der serverseitigen CombatWorld-Zustandsmaschine verarbeitet;
        // die Phase kommt asynchron im WorldSnapshot (cruise_state)
        // zurück — keine direkte 1:1-Antwort.
        assert_eq!(respond(&ClientMessage::ToggleCruise { active: true }), None);
        assert_eq!(
            respond(&ClientMessage::ToggleCruise { active: false }),
            None
        );
    }

    #[test]
    fn warp_kommandos_liefern_keine_direkte_antwort() {
        // v0.1.6.26 (Prompt 6.8): Warp-Kommandos werden serverautoritär in der
        // Warp-Runtime verarbeitet; die Phase kommt asynchron mit
        // ServerMessage::WarpTelemetry zurück — keine direkte 1:1-Antwort.
        use ragespace_shared::TargetRef;
        assert_eq!(
            respond(&ClientMessage::WarpToCommand {
                target: TargetRef::Object("Station".into()),
                range_m: 0.0,
                instant: false,
            }),
            None
        );
        assert_eq!(
            respond(&ClientMessage::AlignToCommand {
                target: TargetRef::Entity(7),
                approach: false,
            }),
            None
        );
        assert_eq!(respond(&ClientMessage::CancelWarpCommand), None);
        // v0.1.6.29 (Prompt 6.8d): Bookmark-Warp zu einer reinen Position.
        assert_eq!(
            respond(&ClientMessage::WarpToPositionCommand {
                position_m_f64: [1.0, 2.0, 3.0],
                range_m: 0.0,
                instant: false,
            }),
            None
        );
    }
}
