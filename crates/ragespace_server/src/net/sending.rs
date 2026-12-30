//! Sende-Helfer: Codiert und versendet Antworten (`CombatResult`,
//! `WarpResult`, `WarpTelemetry`, `HangarResult`) auf dem
//! zuverlässig sortierten Channel sowie den Admin-Broadcast.
//!
//! Rein mechanisch ausgegliedert aus `net.rs` (Prompt v0.1.6.57 —
//! Muster analog `combat/`): kein Verhaltenswechsel, 1:1.

use renet::{DefaultChannel, RenetServer};
use tracing::{error, info};

use ragespace_shared::{encode, ServerMessage};
/// v0.4.1 (Prompt 4.2): Codiert ein [`ServerMessage::CombatResult`]
/// und sendet es an den Client auf dem zuverlässig sortierten Channel —
/// zustandsbehaftend: genau eine Antwort pro Anfrage (gleiches Muster
/// wie `FittingResult`).
pub(super) fn send_combat_result(server: &mut RenetServer, client_id: u64, result: &ServerMessage) {
    match encode(result) {
        Ok(bytes) => {
            server.send_message(client_id, DefaultChannel::ReliableOrdered, bytes);
        }
        Err(err) => {
            error!(client_id, %err, "CombatResult konnte nicht codiert werden");
        }
    }
}

/// v0.5.0 (Prompt 5.1): Codiert ein [`ServerMessage::WarpResult`] und
/// sendet es an den Client auf dem zuverlässig sortierten Channel —
/// zustandsbehaftet: genau eine Antwort pro Warp-/Sprungtor-Anfrage
/// (gleiches Muster wie [`send_combat_result`]).
pub(super) fn send_warp_result(server: &mut RenetServer, client_id: u64, result: &ServerMessage) {
    match encode(result) {
        Ok(bytes) => {
            server.send_message(client_id, DefaultChannel::ReliableOrdered, bytes);
        }
        Err(err) => {
            error!(client_id, %err, "WarpResult konnte nicht codiert werden");
        }
    }
}

/// v0.1.6.27 (Prompt 6.8b): Codiert eine [`ServerMessage::WarpTelemetry`]
/// und sendet sie an den Client. Routine-Telemetrie (~5 Hz) läuft
/// unzuverlässig ungeordnet — eine zustandsbehaftete Momentaufnahme, ein
/// verlorenes Paket wird vom nächsten überholt (gleiches Muster wie der
/// `WorldSnapshot`-Broadcast, aber gerichtet). End-Zustände (`Done`/
/// `Idle` nach Abbruch) laufen zuverlässig sortiert: ein verlorenes
/// Endpaket würde die Client-HUD in der Warp-Phase gefangen halten.
pub(super) fn send_warp_telemetry(
    server: &mut RenetServer,
    client_id: u64,
    telemetry: &ServerMessage,
    reliable: bool,
) {
    let channel = if reliable {
        DefaultChannel::ReliableOrdered
    } else {
        DefaultChannel::Unreliable
    };
    match encode(telemetry) {
        Ok(bytes) => {
            server.send_message(client_id, channel, bytes);
        }
        Err(err) => {
            error!(client_id, %err, "WarpTelemetry konnte nicht codiert werden");
        }
    }
}

/// v0.5.2 (Prompt 5.3): Codiert ein [`ServerMessage::HangarResult`] und
/// sendet es an den Client auf dem zuverlässig sortierten Channel —
/// zustandsbehaftet: genau eine Antwort pro Hangar-Transfer (gleiches
/// Muster wie [`send_warp_result`]).
pub(super) fn send_hangar_result(server: &mut RenetServer, client_id: u64, result: &ServerMessage) {
    match encode(result) {
        Ok(bytes) => {
            server.send_message(client_id, DefaultChannel::ReliableOrdered, bytes);
        }
        Err(err) => {
            error!(client_id, %err, "HangarResult konnte nicht codiert werden");
        }
    }
}

/// v0.5.2 (Prompt 5.3): Codiert einen Admin-Broadcast
/// ([`ServerMessage::Broadcast`]) **einmal** und sendet ihn an alle
/// verbundenen Clients (zuverlässig sortiert — ein Broadcast soll nicht
/// verloren gehen; gleiches Sende-Muster wie die Ergebnis-Antworten).
pub(super) fn broadcast_admin_message(server: &mut RenetServer, message: &str) {
    let broadcast = ServerMessage::Broadcast {
        message: message.to_string(),
    };
    let bytes = match encode(&broadcast) {
        Ok(bytes) => bytes,
        Err(err) => {
            error!(%err, "Admin-Broadcast konnte nicht codiert werden");
            return;
        }
    };
    let client_ids = server.clients_id();
    let count = client_ids.len();
    for client_id in client_ids {
        server.send_message(client_id, DefaultChannel::ReliableOrdered, bytes.clone());
    }
    info!(clients = count, "Admin-Broadcast an alle Clients gesendet");
}
