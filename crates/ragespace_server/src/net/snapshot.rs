//! Physik-Step und Welt-Snapshot-Broadcast: `step_all_ship_physics`
//! (6-DOF pro Client, Warp-Überspringung) und
//! `broadcast_world_snapshot` (grid-gefiltert, pro Empfänger).
//!
//! Rein mechanisch ausgegliedert aus `net.rs` (Prompt v0.1.6.57 —
//! Muster analog `combat/`): kein Verhaltenswechsel, 1:1.

use std::collections::HashMap;

use glam::DVec3;
use renet::{DefaultChannel, RenetServer};
use tracing::{debug, error};

use ragespace_shared::{
    encode, step_ship_physics, FlightInput, ServerMessage, ShipPhysicsState, ShipTemplate,
    DEEP_SPACE_GRID_ID,
};

use crate::combat::{CombatWorld, ZoneLocation};
use crate::grid_state::{is_visible_to, GridState};
use crate::warp_runtime::{WarpRuntime, WarpRuntimePhase};
/// v0.2.1: Treibt die 6-DOF-Physik für alle aktiven Schiffe um einen
/// festen Tick-Schritt weiter ([`step_ship_physics`]). Der jeweils
/// neueste `FlightInput` eines Clients wird genau einmal verbraucht;
/// ohne neue Nachricht gilt der leere Input — dann wirkt nur der
/// Trägheitsdämpfer.
///
/// v0.4.0 (Prompt 4.1): Die Massendaten kommen aus `ship_templates`
/// (pro Client); `default_template` ist der Fallback für Clients ohne
/// Eintrag. Nach einem gültigen `UpdateFitting` trägt die Vorlage die
/// Effective-Masse (Leermasse + Modulmassen) — bestückte Schiffe
/// beschleunigen messbar träger (`a = F/m`).
///
/// v0.1.5.6 (Prompt 5.7): `combat` liefert pro Client den Cruise-Limit-
/// Multiplikator ([`CombatWorld::cruise_speed_multiplier`]); der Boost
/// hebt das Geschwindigkeitslimit in `step_ship_physics` (kein extra
/// Schub). Unbekannte Schiffe erhalten den Neutralwert `1.0`.
///
/// v0.1.6.27 (Prompt 6.8b): `warped` trägt die Registry der
/// Warp-Runtimes — Schiffe in Phase `Aligning`/`Warping`/`Dropout` werden
/// übersprungen (die Runtime steuert ihren Flug deterministisch aus dem
/// WarpPlan, siehe Schritt 4b-bis im Tick-Loop). v0.1.6.33 (Prompt 6.8g):
/// Auch das Aligning läuft serverseitig (Autopilot), nicht mehr frei.
pub(super) fn step_all_ship_physics(
    ship_states: &mut HashMap<u64, ShipPhysicsState>,
    pending_flight_inputs: &mut HashMap<u64, FlightInput>,
    ship_templates: &HashMap<u64, ShipTemplate>,
    default_template: &ShipTemplate,
    combat: &CombatWorld,
    warped: &HashMap<u64, WarpRuntime>,
    dt: f32,
) {
    for (client_id, state) in ship_states.iter_mut() {
        let input = pending_flight_inputs.remove(client_id).unwrap_or_default();
        // v0.1.6.27 (Prompt 6.8b): Während Warping/Dropout steuert die
        // Warp-Runtime den Flug (Position/Geschwindigkeit werden pro Tick
        // aus dem WarpPlan überschrieben — Schritt 4b-bis); die freie
        // Physik läuft für diese Schiffe nicht und der Input wird
        // verworfen. v0.1.6.33 (Prompt 6.8g): Auch im Aligning steuert die
        // Runtime den Flug — der Server-Autopilot dreht den Bug zum Ziel und
        // Schubt zur Gate-Geschwindigkeit (keine freie Physik mehr dort).
        let runtime_drives_flight = matches!(
            warped.get(client_id).map(WarpRuntime::phase),
            Some(WarpRuntimePhase::Warping(_))
                | Some(WarpRuntimePhase::Dropout)
                | Some(WarpRuntimePhase::Aligning)
        );
        if runtime_drives_flight {
            continue;
        }
        let template = ship_templates.get(client_id).unwrap_or(default_template);
        let speed_multiplier = combat.cruise_speed_multiplier(*client_id);
        step_ship_physics(state, template, &input, dt, speed_multiplier);
    }
}

/// v0.2.2: Codiert den Welt-Zustand **einmal pro Tick** und sendet ihn
/// an alle verbundenen Clients
/// ([`DefaultChannel::Unreliable`] — ein Snapshot ist eine
/// zustandsbehaftete Momentaufnahme; ein verlorenes Paket wird vom
/// nächsten überholt).
///
/// v0.4.1 (Prompt 4.2): Die Payload trägt zusätzlich die
/// [`AsteroidSnapshot`](ragespace_shared::AsteroidSnapshot)- und
/// [`WreckSnapshot`](ragespace_shared::WreckSnapshot)-Listen; die
/// Schiffs-Snapshots enthalten die HP-Kaskade
/// ([`CombatWorld::build_ship_snapshots`]).
///
/// v0.1.6.6 (Prompt 6.4a): **Pro Empfänger grid-gefiltert** — jeder
/// Client erhält nur die Entities, deren objekt-abgeleitetes Grid für
/// das eigene Grid sichtbar ist ([`is_visible_to`]: gleiches Anker-
/// Grid in beliebiger Distanz, DeepSpace nur bis
/// `DEEP_SPACE_GRID_RADIUS_M`; zusätzlich System-Gleichstand, weil
/// DeepSpace systemblind ist). Schiffe tragen ihre [`GridState`]-
/// Zuordnung, Asteroiden/Wracks ihre Spawn-`grid_id`
/// ([`crate::combat`]); `system_id`/`zone_id` bleiben Sicht-Kontext
/// (authoritative Quelle: [`CombatWorld::ship_zone`], Fallback die
/// Startzone). Da sich die Grids der Clients unterscheiden können,
/// wird pro Client neu encodiert.
///
/// Deterministisch: alle drei Listen sind je Client nach
/// [`EntityId`] sortiert; `tick` ist reine Telemetrie (Logging) und
/// fließt nicht ins Wire-Format.
pub(super) fn broadcast_world_snapshot(
    server: &mut RenetServer,
    combat: &CombatWorld,
    grid_state: &GridState,
    ship_states: &HashMap<u64, ShipPhysicsState>,
    template: &ShipTemplate,
    tick: u64,
) {
    if ship_states.is_empty() {
        return;
    }
    for client_id in server.clients_id() {
        // Sicht-Zone des Empfängers: authoritative in der Kampf-
        // schaden-Welt registriert; Fallback = Startzone (Client
        // noch nicht als Schiff in der Welt).
        let zone = combat
            .ship_zone(client_id)
            .cloned()
            .unwrap_or_else(ZoneLocation::start_zone);
        // v0.1.6.6 (Prompt 6.4a): Grid-AOI des Empfängers — eigene
        // Grid-Zuordnung (Fallback DeepSpace für Zuschauer ohne
        // Schiff) plus Welt-Position in Metern (f64 — Zwei-Ebenen-
        // Regel, seit v0.1.6.42 ohne Konversion).
        let own_grid = grid_state.grid_of(client_id).unwrap_or(DEEP_SPACE_GRID_ID);
        let viewer_pos_m = ship_states
            .get(&client_id)
            .map_or(DVec3::ZERO, |state| state.position);
        // Schiffe: gleiches System (DeepSpace ist systemblind) und
        // für das eigene Grid sichtbar.
        let ships: Vec<_> = combat
            .build_ship_snapshots(ship_states, template)
            .into_iter()
            .filter(|ship| {
                let Some(state) = ship_states.get(&ship.entity_id) else {
                    return false;
                };
                let Some(other_grid) = grid_state.grid_of(ship.entity_id) else {
                    return false;
                };
                let Some(other_zone) = combat.ship_zone(ship.entity_id) else {
                    return false;
                };
                other_zone.system_id == zone.system_id
                    && is_visible_to(own_grid, viewer_pos_m, other_grid, state.position)
            })
            .collect();
        // Asteroiden/Wracks: Spawn-`grid_id` + System-Filter intern.
        let asteroids =
            combat.asteroid_snapshots_visible_to(&zone.system_id, own_grid, viewer_pos_m);
        let wrecks = combat.wreck_snapshots_visible_to(&zone.system_id, own_grid, viewer_pos_m);
        // Zaehlungen VOR dem Move in das Snapshot-Struct erfassen
        // (die Vektoren selbst gehort danach dem codierten Snapshot).
        let ship_count = ships.len();
        let asteroid_count = asteroids.len();
        let wreck_count = wrecks.len();
        let snapshot = ServerMessage::WorldSnapshot {
            // Klonen, damit `zone.system_id`/`zone.zone_id` im
            // Erfolgs-Log unterhalb noch referenzierbar bleiben.
            system_id: zone.system_id.clone(),
            zone_id: zone.zone_id.clone(),
            // v0.1.6.6 (Prompt 6.4a): Grid-Zuordnung des Empfängers
            // (AOI-Basis der obigen Filterung).
            grid_id: own_grid.to_string(),
            ships,
            asteroids,
            wrecks,
        };
        match encode(&snapshot) {
            Ok(bytes) => {
                server.send_message(client_id, DefaultChannel::Unreliable, bytes);
                debug!(
                    tick,
                    client_id,
                    system_id = %zone.system_id,
                    zone_id = %zone.zone_id,
                    grid_id = own_grid,
                    ships = ship_count,
                    asteroids = asteroid_count,
                    wrecks = wreck_count,
                    "WorldSnapshot (grid-gefiltert) an Client gesendet"
                );
            }
            Err(err) => {
                error!(client_id, %err, "WorldSnapshot konnte nicht codiert werden");
            }
        }
    }
}
