//! Nachrichten-Dispatch: `MessageContext` (gebündelter mutabler
//! Tick-Zustand), `handle_client_messages` (beide Channels pro
//! Client), `handle_raw_message` (exhaustiver `ClientMessage`-Match)
//! und `world_positions` (Reichweiten-Grundlage pro Tick).
//!
//! Rein mechanisch ausgegliedert aus `net.rs` (Prompt v0.1.6.57 —
//! Muster analog `combat/`): kein Verhaltenswechsel, 1:1.

use std::collections::HashMap;

use glam::{DVec3, Vec3};
use renet::{DefaultChannel, RenetServer};
use tracing::{debug, error, warn};

use ragespace_shared::{
    decode, encode, validate_fitting, ClientMessage, EntityId, FlightInput, GameCatalog,
    ServerMessage, ShipPhysicsState, ShipTemplate,
};

use crate::combat::{stargate_target_position, CombatWorld};
use crate::persistence::SharedStore;
use crate::warp_mode::WarpMode;
use crate::warp_runtime::WarpRuntime;

use super::approach::{handle_approach_command, Approach};
use super::hangar::handle_hangar_transfer;
use super::sending::{send_combat_result, send_hangar_result, send_warp_result};
use super::stargate::stargate_spawn_state;
use super::warp::{handle_warp_command, handle_warp_to_position};
/// v0.4.1 (Prompt 4.2): Gebündelter mutabler Kontext für die
/// Nachrichten-Verarbeitung.
///
/// Mit der neuen [`CombatWorld`] würden [`handle_client_messages`] und
/// [`handle_raw_message`] das clippy-Schwella für `too_many_arguments`
/// überschreiten; die Struktur bündelt den mutablen Tick-Zustand
/// (Flight-Inputs, effektive Vorlagen, Kampfschaden-Welt) plus den
/// read-only Fitting-Kontext (Katalog, Basis-Schiff).
pub(super) struct MessageContext<'a> {
    /// Neuester, noch nicht angewandter `FlightInput` pro Client
    /// (letzter Wert gewinnt).
    pub(super) pending_flight_inputs: &'a mut HashMap<u64, FlightInput>,
    /// v0.5.0 (Prompt 5.1): 6-DOF-Physik-Zustand pro Client — nach
    /// einem erfolgreichen Warp wird der Zustand auf den Zonen-Ursprung
    /// (Ruhe) zurückgesetzt; v0.1.6.50 (Roadmap 6.9a): ein
    /// Sprungtor-Sprung setzt das Schiff deterministisch ~12 km ans
    /// **Ziel**-Tor statt an den Zonen-Ursprung (siehe
    /// `stargate_spawn_state`).
    pub(super) ship_states: &'a mut HashMap<u64, ShipPhysicsState>,
    /// Modul-Katalog (Waffen-/Bergbau-Laser-Nachschlag, Fitting-
    /// Validierung).
    pub(super) catalog: &'a GameCatalog,
    /// Basis-Schiff-Vorlage (Slot-/Ressourcen-Limits für
    /// `validate_fitting`).
    pub(super) base_ship: &'a ShipTemplate,
    /// Effektive Vorlagen pro Client (Effective-Masse nach gültigem
    /// `UpdateFitting`).
    pub(super) ship_templates: &'a mut HashMap<u64, ShipTemplate>,
    /// v0.4.1: serverautoritative Kampfschaden-Welt (HP-Kaskade,
    /// Ziel-Locks, Bergbau, Wracks).
    pub(super) combat: &'a mut CombatWorld,
    /// v0.5.1 (Prompt 5.2): SQLite-Store der Server-Welt — jedes
    /// gültige `UpdateFitting` wird auf dem Spielerkonto gespeichert.
    pub(super) world_store: &'a SharedStore,
    /// v0.1.6.27 (Prompt 6.8b): Warp-Runtimes pro Client (Registry der
    /// 4-Phasen-State-Maschine); `WarpToCommand`/`AlignToCommand`
    /// starten, `CancelWarpCommand` bricht ab (nur im `Timed`-Modus).
    pub(super) warp_runtimes: &'a mut HashMap<u64, WarpRuntime>,
    /// v0.1.6.60 (Prompt 6.60): Laufende Anflug-Autopiloten pro Client
    /// (`AlignToCommand { approach: true }`, siehe `net/approach.rs`);
    /// der Runner tickt sie pro Schritt VOR der Physik und entfernt sie
    /// bei Ankunft, manuellem `FlightInput`, `CancelWarpCommand` oder
    /// Warp-Start.
    pub(super) approaches: &'a mut HashMap<u64, Approach>,
    /// v0.1.6.27 (Prompt 6.8b): Aktiver Warp-Modus (Kopie — [`WarpMode`]
    /// ist `Copy`); der Kommando-Handler verzweigt danach zwischen der
    /// 4-Phasen-Runtime und dem Sofort-Sprung (Bestandsverhalten).
    pub(super) warp_mode: WarpMode,
    /// v0.1.6.50 (Roadmap 6.9a): Aktueller Server-Tick-Zähler (Kopie) —
    /// Basis des deterministischen Sprungtor-Drop-out-Seeds
    /// (`stargate_dropout_seed`, 2-Sekunden-Bucket `tick / 60`).
    pub(super) tick: u64,
}

/// v0.4.1 (Prompt 4.2): Baut die Positions-Map (Entity-ID ->
/// Welt-Koordinaten) für die Reichweiten-Prüfung in
/// [`CombatWorld::fire_weapons`], [`CombatWorld::start_mining`] und
/// [`CombatWorld::tick`]. Pro Tick genau einmal (vor Schritt 4)
/// erzeugt — Reichweiten-Prüfungen nutzen die Lagen zum Tick-Start.
pub(super) fn world_positions(
    ship_states: &HashMap<EntityId, ShipPhysicsState>,
) -> HashMap<EntityId, DVec3> {
    ship_states
        .iter()
        .map(|(entity_id, state)| (*entity_id, state.position))
        .collect()
}

/// Prüft bei allen verbundenen Clients beide Standard-Channels
/// (unzuverlässig + zuverlässig sortiert) und beantwortet jedes
/// `ClientMessage::Ping` sofort mit `ServerMessage::Pong`.
///
/// Die Antwort geht über den zuverlässig sortierten Channel, damit der
/// Client das Pong garantiert erhält (RTT-Messung in Schritt 1.3).
///
/// v0.2.1: Jedes `ClientMessage::FlightInput` (beide Channels) wird in
/// `pending_flight_inputs` abgelegt — pro Client gewinnt der letzte Wert
/// — und im nächsten Physik-Schritt (4b des Tick-Loops) angewandt.
///
/// v0.4.0 (Prompt 4.1): `ClientMessage::UpdateFitting` wird mit
/// [`validate_fitting`] gegen das Basis-Schiff + den Katalog validiert;
/// bei Erfolg setzt die effektive Vorlage `mass_kg = Effective-Masse`,
/// und das `ServerMessage::FittingResult` geht zuverlässig sortiert
/// zurück.
///
/// v0.4.1 (Prompt 4.2): Die Kampf-/Bergbau-Befehle `LockTarget`,
/// `FireWeapons`, `StartMining` und `StopMining` werden serverautoritär
/// gegen die [`CombatWorld`] geprüft; der mutable Zustand (Flight-
/// Inputs, Vorlagen, Kampfschaden-Welt) wird als [`MessageContext`]
/// mitgegeben, `positions` als Read-Only-Rechnungsgrundlage.
///
/// v0.5.0 (Prompt 5.1): `WarpToZone` und `ActivateStargate` werden
/// ebenfalls serverautoritär gegen [`CombatWorld`] + [`GameCatalog`]
/// geprüft und mit `ServerMessage::WarpResult` beantwortet.
///
/// Hinweis: `DefaultChannel` ist nicht `Copy`, daher prüft jeder Channel
/// eine eigene Schleife mit frischem Enum-Wert.
pub(super) fn handle_client_messages(
    server: &mut RenetServer,
    positions: &HashMap<EntityId, DVec3>,
    ctx: &mut MessageContext<'_>,
) {
    for client_id in server.clients_id() {
        while let Some(raw) = server.receive_message(client_id, DefaultChannel::Unreliable) {
            handle_raw_message(server, client_id, &raw, positions, ctx);
        }
        while let Some(raw) = server.receive_message(client_id, DefaultChannel::ReliableOrdered) {
            handle_raw_message(server, client_id, &raw, positions, ctx);
        }
    }
}

/// Decodiert eine einzelne Rohe Nachricht und verarbeitet sie.
///
/// Der `match` ist bewusst ohne `_`-Zweig exhaustiv: Sobald
/// `ClientMessage` weitere Varianten erhält, erzwingt der Compiler hier
/// die Behandlung (kein stilles Verwerfen unbekannter Nachrichten).
///
/// v0.4.0 (Prompt 4.1): Der `UpdateFitting`-Zweig validiert strikt
/// serverautoritär gegen das Basis-Schiff + den Katalog und antwortet
/// mit `ServerMessage::FittingResult` auf dem zuverlässig sortierten
/// Channel.
///
/// v0.4.1 (Prompt 4.2): Die Kampf-/Bergbau-Befehle `LockTarget`,
/// `FireWeapons`, `StartMining` und `StopMining` werden gegen die
/// [`CombatWorld`] geprüft und mit `ServerMessage::CombatResult`
/// beantwortet (gleiches zuverlässig sortiertes Antwort-Muster).
/// `positions` trägt die Welt-Koordinaten aller Schiffe für die
/// Reichweiten-Prüfung (Lagen zum Tick-Start, siehe
/// [`world_positions`]).
///
/// v0.5.0 (Prompt 5.1): `WarpToZone` und `ActivateStargate` werden
/// gegen [`CombatWorld`] + [`GameCatalog`] geprüft und mit
/// `ServerMessage::WarpResult` beantwortet; bei Erfolg wird die Physik
/// des springenden Schiffes zurückgesetzt — `WarpToZone` an den
/// Zonen-Ursprung (Ruhezustand), v0.1.6.50 (Roadmap 6.9a):
/// `ActivateStargate` deterministisch ~12 km ans **Ziel**-Tor (siehe
/// `stargate_spawn_state`).
pub(super) fn handle_raw_message(
    server: &mut RenetServer,
    client_id: u64,
    raw: &[u8],
    positions: &HashMap<EntityId, DVec3>,
    ctx: &mut MessageContext<'_>,
) {
    match decode::<ClientMessage>(raw) {
        Ok(ClientMessage::Ping { timestamp }) => {
            let pong = ServerMessage::Pong { timestamp };
            match encode(&pong) {
                Ok(bytes) => {
                    server.send_message(client_id, DefaultChannel::ReliableOrdered, bytes);
                    debug!(client_id, timestamp, "Ping -> Pong");
                }
                Err(err) => {
                    error!(client_id, %err, "Pong konnte nicht codiert werden");
                }
            }
        }
        Ok(ClientMessage::FlightInput { thrust, rotation }) => {
            // v0.2.1: Letzter Wert gewinnt für den nächsten Physik-Schritt
            // (auf dem unzuverlässigen Channel sind Duplikate und
            // Reihenvertauschungen möglich).
            // v0.1.6.60 (Prompt 6.60): Manuelle Steuer-Entscheidung
            // (Schub ODER Rotation != 0) bricht einen laufenden Anflug
            // ab — die Kontrolle geht zurück an den Spieler; derselbe
            // Tick fliegt ab dem Physik-Schritt manuell weiter.
            // Null-Input (Schweben) lässt den Anflug unberührt.
            if thrust != Vec3::ZERO || rotation != Vec3::ZERO {
                ctx.approaches.remove(&client_id);
            }
            ctx.pending_flight_inputs
                .insert(client_id, FlightInput { thrust, rotation });
            debug!(client_id, "FlightInput angenommen");
        }
        Ok(ClientMessage::UpdateFitting { fitting }) => {
            // v0.4.0 (Prompt 4.1): Strikt serverautoritative Validierung
            // gegen das Basis-Schiff (Slot-Anzahlen, Powergrid/CPU/
            // Capacitor) und den Modul-Katalog (Massen, Slot-Typen). Bei
            // Erfolg wird die Effective-Masse (Leermasse + Modulmassen)
            // ab dem nächsten Tick auf die Physik des Clients angewandt;
            // bei Ablehnung bleibt das zuvor gültige Fitting aktiv.
            let result = match validate_fitting(ctx.base_ship, &fitting, ctx.catalog) {
                Ok(stats) => {
                    if let Some(template) = ctx.ship_templates.get_mut(&client_id) {
                        template.mass_kg = stats.mass_kg;
                    }
                    // v0.4.1 (Prompt 4.2): Die Kampfschaden-Welt
                    // übernimmt das gültige Fitting — Waffen und
                    // Bergbau-Laser werden bei `FireWeapons`/
                    // `StartMining` per ID im Katalog nachgeschlagen.
                    // v0.5.1 (Prompt 5.2): Vor der Übernahme auf dem
                    // Spielerkonto persistent speichern (Reconnect
                    // stellt es wieder her); ein DB-Fehler ist nicht
                    // fatal — das Fitting gilt ab sofort trotzdem.
                    if let Err(err) = ctx.world_store.set_fitting(client_id as i64, &fitting) {
                        warn!(
                            client_id,
                            %err,
                            "Fitting konnte nicht persistent gespeichert werden"
                        );
                    }
                    ctx.combat.set_fitting(client_id, fitting);
                    debug!(
                        client_id,
                        mass_kg = f64::from(stats.mass_kg),
                        total_modules = stats.total_modules,
                        "Fitting angenommen"
                    );
                    ServerMessage::FittingResult {
                        ok: true,
                        error: None,
                        stats: Some(stats),
                    }
                }
                Err(err) => {
                    warn!(client_id, %err, "Fitting abgelehnt");
                    ServerMessage::FittingResult {
                        ok: false,
                        error: Some(err.to_string()),
                        stats: None,
                    }
                }
            };
            // Zustandsbehaftet wie Ping/Pong: Antwort auf dem
            // zuverlässig sortierten Channel — der Client muss genau
            // eine Antwort pro Anfrage erhalten.
            match encode(&result) {
                Ok(bytes) => {
                    server.send_message(client_id, DefaultChannel::ReliableOrdered, bytes);
                }
                Err(err) => {
                    error!(client_id, %err, "FittingResult konnte nicht codiert werden");
                }
            }
        }
        Ok(ClientMessage::LockTarget { target }) => {
            // v0.4.1 (Prompt 4.2): Serverautoriteter Ziel-Lock — das
            // Ziel muss existieren (Schiff ODER Asteroid) und darf
            // nicht das eigene Schiff sein. Gameplay-erwartete
            // Ablehnungen (z. B. Ziel bereits zerstört) bleiben bei
            // `debug!` — kein Server-Fehler.
            let result = match ctx.combat.lock_target(client_id, target) {
                Ok(()) => {
                    debug!(client_id, target, "Ziel-Lock übernommen");
                    ServerMessage::CombatResult {
                        ok: true,
                        error: None,
                    }
                }
                Err(err) => {
                    debug!(client_id, target, %err, "Ziel-Lock abgelehnt");
                    ServerMessage::CombatResult {
                        ok: false,
                        error: Some(err.to_string()),
                    }
                }
            };
            send_combat_result(server, client_id, &result);
        }
        Ok(ClientMessage::FireWeapons) => {
            // v0.4.1: Salve = Summe der Schaden-Werte aller in
            // Reichweite montierten Waffen-Module; die HP-Kaskade
            // (Schild -> Panzerung -> Rumpf) läuft ausschließlich über
            // `apply_damage` (ragespace_shared::combat). Bei
            // Zerstörung spawnt das Wrack mit den Modul-IDs als Loot.
            let result = match ctx.combat.fire_weapons(client_id, positions, ctx.catalog) {
                Ok(report) => {
                    debug!(
                        client_id,
                        total_damage = f64::from(report.total_damage),
                        destroyed = ?report.destroyed,
                        "Salve gefeuert"
                    );
                    ServerMessage::CombatResult {
                        ok: true,
                        error: None,
                    }
                }
                Err(err) => {
                    debug!(client_id, %err, "Salve abgelehnt");
                    ServerMessage::CombatResult {
                        ok: false,
                        error: Some(err.to_string()),
                    }
                }
            };
            send_combat_result(server, client_id, &result);
        }
        Ok(ClientMessage::StartMining) => {
            // v0.4.1: Bergbau-Aktivierung — Ziel muss ein Asteroid in
            // Reichweite sein; die Aktivierung kostet einmalig
            // Capacitor, der Schaden fließt pro Tick in
            // [`CombatWorld::tick`].
            let result = match ctx.combat.start_mining(client_id, positions, ctx.catalog) {
                Ok(()) => {
                    debug!(client_id, "Bergbau gestartet");
                    ServerMessage::CombatResult {
                        ok: true,
                        error: None,
                    }
                }
                Err(err) => {
                    debug!(client_id, %err, "Bergbau abgelehnt");
                    ServerMessage::CombatResult {
                        ok: false,
                        error: Some(err.to_string()),
                    }
                }
            };
            send_combat_result(server, client_id, &result);
        }
        Ok(ClientMessage::StopMining) => {
            // Unfehlbar (idempotent): auch ohne aktiven Bergbau oder
            // unbekanntes Schiff immer eine bejahende Antwort.
            ctx.combat.stop_mining(client_id);
            debug!(client_id, "Bergbau gestoppt");
            send_combat_result(
                server,
                client_id,
                &ServerMessage::CombatResult {
                    ok: true,
                    error: None,
                },
            );
        }
        Ok(ClientMessage::ToggleCruise { active }) => {
            // v0.1.5.6 (Prompt 5.7): Roher Cruise-Tasten-Zustand —
            // serverautoritative Zustandsmaschine in der CombatWorld
            // (Laden 1,5 s → Active, Entladen 2,0 s → Off). Kein eigenes
            // Antwort-Paket (wie FlightInput): die Phase läuft dem Client
            // über den WorldSnapshot (`cruise_state`) zurück; Waffen und
            // Bergbau sind während Charging/Active gesperrt
            // (CombatError::CruiseActive).
            ctx.combat.toggle_cruise(client_id, active);
            debug!(client_id, active, "Cruise-Tasten-Zustand übernommen");
        }
        Ok(ClientMessage::WarpToZone { zone_id }) => {
            // v0.5.0 (Prompt 5.1): Direkter Zonenwechsel innerhalb
            // des eigenen Sternsystems. Serverautoritative Prüfung
            // gegen Katalog + Kampfschaden-Welt (Zone existiert?
            // gleiches System?); bei Erfolg wird die Physik an den
            // Zonen-Ursprung zurückgesetzt (Ruhezustand) und der
            // nächste Snapshot trägt die neue Zone.
            let result = match ctx.combat.warp_to_zone(client_id, &zone_id, ctx.catalog) {
                Ok(zone) => {
                    if let Some(state) = ctx.ship_states.get_mut(&client_id) {
                        *state = ShipPhysicsState::new();
                    }
                    // v0.1.6.27 (Prompt 6.8b): Ein Zonen-Sprung ist kein
                    // Deep-Space-Warp — eine laufende Warp-Runtime wird
                    // verworfen (Physik steht im Ruhezustand).
                    ctx.warp_runtimes.remove(&client_id);
                    // v0.1.6.60 (Prompt 6.60): Zonen-Sprung bricht jeden
                    // laufenden Anflug ab (Physik steht im Ruhezustand).
                    ctx.approaches.remove(&client_id);
                    debug!(
                        client_id,
                        zone_id,
                        system_id = %zone.system_id,
                        "Warp auf neue Zone ausgeführt"
                    );
                    ServerMessage::WarpResult {
                        ok: true,
                        error: None,
                    }
                }
                Err(err) => {
                    debug!(client_id, zone_id, %err, "Warp abgelehnt");
                    ServerMessage::WarpResult {
                        ok: false,
                        error: Some(err.to_string()),
                    }
                }
            };
            send_warp_result(server, client_id, &result);
        }
        Ok(ClientMessage::ActivateStargate { gate_id }) => {
            // v0.1.6.50 (Roadmap 6.9a): Sprungtor als 2500-m-Nähe-Wechsel
            // — das Schiff muss am Tor stehen (Proximity-Prüfung in
            // `activate_stargate`); der Ziel-Spawn liegt deterministisch
            // exakt 12 km am **Ziel**-Tor (Zwilling), nicht mehr am
            // Zonen-Ursprung. Wire bleibt byte-identisch (`WarpResult`).
            let ship_position_m = positions.get(&client_id).copied().unwrap_or(DVec3::ZERO);
            let result = match ctx.combat.activate_stargate(
                client_id,
                &gate_id,
                ship_position_m,
                ctx.catalog,
            ) {
                Ok(zone) => {
                    // v0.1.6.50: Ziel-Spawn am Ziel-Tor (Zwilling) — die
                    // Ziel-Tupel-Auflösung hat `activate_stargate` bereits
                    // fail-fast geprüft, `unwrap_or` ist rein defensiv.
                    if let Some(state) = ctx.ship_states.get_mut(&client_id) {
                        let target_gate_pos_m =
                            stargate_target_position(ctx.catalog, &gate_id).unwrap_or(DVec3::ZERO);
                        *state =
                            stargate_spawn_state(client_id, &gate_id, ctx.tick, target_gate_pos_m);
                    }
                    // v0.1.6.27 (Prompt 6.8b): Systemwechsel bricht eine
                    // laufende Warp-Runtime ab (Physik steht im Ruhezustand).
                    ctx.warp_runtimes.remove(&client_id);
                    // v0.1.6.60 (Prompt 6.60): Systemwechsel bricht jeden
                    // laufenden Anflug ab (Physik steht im Ruhezustand).
                    ctx.approaches.remove(&client_id);
                    debug!(
                        client_id,
                        gate_id,
                        system_id = %zone.system_id,
                        zone_id = %zone.zone_id,
                        "Sprungtor aktiviert – Ziel-Spawn am Zwillingstor"
                    );
                    ServerMessage::WarpResult {
                        ok: true,
                        error: None,
                    }
                }
                Err(err) => {
                    debug!(client_id, gate_id, %err, "Sprungtor abgelehnt");
                    ServerMessage::WarpResult {
                        ok: false,
                        error: Some(err.to_string()),
                    }
                }
            };
            send_warp_result(server, client_id, &result);
        }
        Ok(ClientMessage::HangarTransfer {
            item_id,
            quantity,
            to_hangar,
        }) => {
            // v0.5.2 (Prompt 5.3): Hangar-Transfer zwischen Laderaum
            // und Stations-Hangar — serverautoritär gegen Zone
            // (`ZoneKind::Station`), Quellen-Bestand und
            // Frachtraum-Kapazität geprüft (siehe
            // `handle_hangar_transfer`); Antwort auf dem zuverlässig
            // sortierten Channel.
            let result = handle_hangar_transfer(ctx, client_id, &item_id, quantity, to_hangar);
            send_hangar_result(server, client_id, &result);
        }
        Ok(ClientMessage::WarpToCommand {
            target,
            range_m,
            instant,
        }) => {
            // v0.1.6.27 (Prompt 6.8b): Warp-Kommando — im `Timed`-Modus
            // startet es die Warp-Runtime (Align -> Warp -> Dropout), im
            // `Instant`-Modus springt das Schiff sofort an den
            // deterministischen Streu-Punkt (siehe `handle_warp_command`).
            // v0.1.6.29 (Prompt 6.8d): `range_m` ist die gewünschte
            // Ankunftsdistanz zum Ziel (0 = Bestandsverhalten/Standoff).
            // v0.1.6.59 (Prompt 6.59): `instant` erzwingt den Sofort-Sprung
            // auch im `Timed`-Modus (Doppelklick im Übersichtspanel).
            let result = handle_warp_command(ctx, client_id, target, true, range_m, instant);
            send_warp_result(server, client_id, &result);
        }
        Ok(ClientMessage::AlignToCommand { target, approach }) => {
            // v0.1.6.27 (Prompt 6.8b): Align-Manöver ohne Auto-Warp — die
            // Runtime peilt das Ziel an, warpt aber nicht automatisch.
            // v0.1.6.29 (Prompt 6.8d): Align-Manöver haben keine
            // Reichweite (0.0 = Ankunft am Standoff-Clamp). Align ist per
            // Definition ein Flug-Manöver — `instant` ist hier immer
            // `false` (v0.1.6.59).
            // v0.1.6.60 (Prompt 6.60): `approach = true` startet den
            // sichtbaren Anflug-Autopiloten (`net/approach.rs`) statt der
            // Warp-Runtime — der Doppelklick im Übersichts-Panel fliegt
            // zum Ziel („NICHT SPRINGEN!“); `false` bleibt das Menü-
            // Verhalten der 6.8b/6.8d unverändert.
            let result = if approach {
                handle_approach_command(ctx, client_id, target)
            } else {
                handle_warp_command(ctx, client_id, target, false, 0.0, false)
            };
            send_warp_result(server, client_id, &result);
        }
        Ok(ClientMessage::WarpToPositionCommand {
            position_m_f64,
            range_m,
            instant,
        }) => {
            // v0.1.6.29 (Prompt 6.8d): Warp zu einer reinen Welt-Position
            // (f64-Meter, z. B. aus einem Bookmark) — ohne `TargetRef`.
            // Nicht-finite Koordinaten und ungültige Reichweiten werden
            // serverautoritär abgelehnt (siehe `handle_warp_to_position`).
            // v0.1.6.59 (Prompt 6.59): `instant` = Sofort-Sprung per
            // Kommando (analog `WarpToCommand`).
            let result = handle_warp_to_position(ctx, client_id, position_m_f64, range_m, instant);
            send_warp_result(server, client_id, &result);
        }
        Ok(ClientMessage::CancelWarpCommand) => {
            // v0.1.6.27 (Prompt 6.8b): Aktiven Warp abbrechen (idempotent —
            // auch ohne aktive Runtime eine bejahende Antwort, wie beim
            // Bergbau-Stopp).
            ctx.warp_runtimes.remove(&client_id);
            // v0.1.6.60 (Prompt 6.60): Ctrl+Space bricht auch einen
            // laufenden Anflug ab (Anflug-Ende = manuelle Flugkontrolle).
            ctx.approaches.remove(&client_id);
            debug!(client_id, "Warp abgebrochen (CancelWarpCommand)");
            send_warp_result(
                server,
                client_id,
                &ServerMessage::WarpResult {
                    ok: true,
                    error: None,
                },
            );
        }
        Err(err) => {
            warn!(client_id, %err, "ungültige ClientMessage-Bytes empfangen");
        }
    }
}
