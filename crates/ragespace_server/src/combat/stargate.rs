//! Zonen-Warp + Sprungtor (`warp_to_zone`, `activate_stargate`) und
//! Tor-Katalog-Helfer (`find_space_object`, `resolve_stargate_target`,
//! `stargate_target_position`).
//!
//! Rein mechanisch ausgegliedert aus `combat.rs` (Prompt v0.1.6.54,
//! Phase 3 — Muster analog `warp_runtime/`): kein Verhaltenswechsel.

use glam::DVec3;

use ragespace_shared::{EntityId, GameCatalog, SpaceObject, SpaceObjectKind};

use super::cloak::{epoch_ms_now, GATE_CLOAK_MS, WEAPON_TIMER_MS};
use super::{CombatError, CombatWorld, ZoneLocation, STARGATE_JUMP_PROXIMITY_M};

impl CombatWorld {
    /// v0.5.0 (Prompt 5.1): Warpt ein Schiff in eine Zone **im
    /// eigenen System** (`ClientMessage::WarpToZone`). Server-
    /// autoritative Prüfung gegen den [`GameCatalog`]:
    ///
    /// 1. Das ausführende Schiff muss bekannt sein (`UnknownShip`),
    /// 2. die Ziel-Zone muss im Katalog existieren (`UnknownZone`),
    /// 3. die Ziel-Zone muss im System des Schiffes liegen
    ///    (`ZoneInOtherSystem` — Systemwechsel nur per
    ///    [`Self::activate_stargate`]).
    ///
    /// Bei Erfolg: Der [`ZoneLocation`]-Aufenthalt des Schiffes
    /// wechselt, Ziel-Lock und Bergbau-Flag werden aufgehoben (ein
    /// gewarptes Schiff zieht seine alten Gefechte nicht mit). Das
    /// Zurücksetzen des Physik-Zustands (Ruhe im Zonen-Ursprung)
    /// erledigt `crate::net`.
    ///
    /// v0.1.5.6 (Prompt 5.7): Die Cruise-Engine behält ihren Zustand —
    /// ein Warp während eines Boosts ist ausdrücklich erlaubt.
    ///
    /// # Errors
    /// Liefert einen Fehler, wenn Schiff/Zone unbekannt ist oder die
    /// Ziel-Zone zu einem anderen System gehört.
    pub fn warp_to_zone(
        &mut self,
        entity_id: EntityId,
        zone_id: &str,
        catalog: &GameCatalog,
    ) -> Result<ZoneLocation, CombatError> {
        let ship = self
            .ships
            .get_mut(&entity_id)
            .ok_or(CombatError::UnknownShip { entity_id })?;
        let target_zone = catalog
            .zone(zone_id)
            .ok_or_else(|| CombatError::UnknownZone {
                zone_id: zone_id.to_string(),
            })?;
        if target_zone.system_id != ship.zone.system_id {
            return Err(CombatError::ZoneInOtherSystem {
                zone_id: zone_id.to_string(),
            });
        }
        // Erfolg: Zone tauschen, Lock + Bergbau-Flag aufheben.
        ship.zone = ZoneLocation {
            system_id: target_zone.system_id.clone(),
            zone_id: target_zone.id.clone(),
        };
        ship.target = None;
        ship.mining = false;
        Ok(ship.zone.clone())
    }

    /// v0.1.6.50 (Roadmap 6.9a): Aktiviert ein Sprungtor
    /// (`ClientMessage::ActivateStargate`) — systemübergreifender
    /// Zonenwechsel mit EVE-skalierter Ziel-Nähe. Der Server prüft
    /// **alle** Bedingungen VOR jedem Zonen-Wechsel (totale Ablehnung —
    /// kein halber Wechsel):
    ///
    /// 1. Das ausführende Schiff muss bekannt sein (`UnknownShip`),
    /// 2. das Sprungtor muss im Katalog existieren (`UnknownGate`) —
    ///    Template UND Zwilling-Welt-Objekt (ein Tor ohne Welt-Position
    ///    kann nicht gesprungen werden),
    /// 3. das Sprungtor muss in der **aktuellen** Zone des Schiffes
    ///    liegen (`GateNotInCurrentZone` — man springt nur aus der
    ///    Zone heraus, in der das Tor liegt),
    /// 4. das Ziel-Tupel des Tores muss im Katalog auflösen
    ///    (`GateTargetUnresolved` — der Ziel-Spawn am Ziel-Tor
    ///    (`crate::net`) braucht die Welt-Position des Ziel-Objekts),
    /// 5. das Schiff muss höchstens [`STARGATE_JUMP_PROXIMITY_M`]
    ///    (2500 m, EVE-Jump-Proximity) vom Tor entfernt stehen
    ///    (`GateOutOfRange`), und
    /// 6. der Weapon-Timer muss abgelaufen sein — wer in den letzten
    ///    [`WEAPON_TIMER_MS`] (60 s) eigenes PvP-Feuer abgefeuert hat,
    ///    kann nicht springen (`WeaponTimerActive`; v0.1.6.51, 6.9b).
    ///
    /// Bei Erfolg: Der [`ZoneLocation`]-Aufenthalt des Schiffes wird
    /// auf die Zielzone des Tors getauscht (ein anderes System ist so
    /// möglich), Ziel-Lock und Bergbau-Flag werden aufgehoben, und das
    /// Schiff wird für [`GATE_CLOAK_MS`] (60 s) gate-getarnt
    /// (unverwundbar + unsichtbar; v0.1.6.51, Roadmap 6.9b). Den
    /// Physik-Zustand setzt `crate::net` auf den 12-km-Drop-out am
    /// **Ziel-Tor** (v0.1.6.50 — nicht mehr auf den Zonen-Ursprung).
    ///
    /// v0.1.5.6 (Prompt 5.7): Die Cruise-Engine behält ihren Zustand —
    /// ein Stargate-Sprung während eines Boosts ist ausdrücklich
    /// erlaubt.
    ///
    /// # Errors
    /// Liefert einen Fehler, wenn Schiff/Sprungtor unbekannt ist, das
    /// Sprungtor nicht in der aktuellen Zone liegt, das Ziel-Tupel
    /// nicht auflöst, die Jump-Proximity (2500 m) verletzt ist oder
    /// der Weapon-Timer (60 s nach eigenem PvP-Feuer) aktiv ist.
    pub fn activate_stargate(
        &mut self,
        entity_id: EntityId,
        gate_id: &str,
        ship_position_m: DVec3,
        catalog: &GameCatalog,
    ) -> Result<ZoneLocation, CombatError> {
        let ship = self
            .ships
            .get_mut(&entity_id)
            .ok_or(CombatError::UnknownShip { entity_id })?;
        let gate = catalog
            .stargate(gate_id)
            .ok_or_else(|| CombatError::UnknownGate {
                gate_id: gate_id.to_string(),
            })?;
        if gate.zone_id != ship.zone.zone_id {
            return Err(CombatError::GateNotInCurrentZone {
                gate_id: gate_id.to_string(),
            });
        }
        // v0.1.6.50 (Roadmap 6.9a): Das Tor muss als Welt-Objekt mit
        // aufloesendem Ziel-Tupel existieren — Proximitaets-Pruefung und
        // Ziel-Spawn (`crate::net`) brauchen seine Welt-Position. WHY
        // auch hier `UnknownGate`: Ein Tor-Template ohne zwillinghaftes
        // Welt-Objekt hat keine Welt-Position und kann nicht gesprungen
        // werden (defensiv — alle Template-Tore der Shipping-Kataloge
        // haben ein Zwilling-Objekt; `validate_space_objects` prüft die
        // Ziel-Tupel fail-fast beim Laden).
        let gate_object =
            find_space_object(catalog, gate_id).ok_or_else(|| CombatError::UnknownGate {
                gate_id: gate_id.to_string(),
            })?;
        let target_object_id = match &gate_object.kind {
            SpaceObjectKind::Stargate {
                target_object_id, ..
            } => target_object_id.clone(),
            // Defensiv wie oben: Die ID verweist auf ein kein-Stargate-
            // Welt-Objekt — kein gueltiges Sprungtor.
            _ => {
                return Err(CombatError::UnknownGate {
                    gate_id: gate_id.to_string(),
                })
            }
        };
        if find_space_object(catalog, &target_object_id).is_none() {
            return Err(CombatError::GateTargetUnresolved {
                gate_id: gate_id.to_string(),
                target_object_id,
            });
        }
        // v0.1.6.50 (Roadmap 6.9a): Jump-Proximity — EVE-Wert 2500 m
        // (EVE-University „Stargates": sofortiger Sprung innerhalb
        // 2500 m, sonst Annäherung).
        let distance_m = (ship_position_m - gate_object.position_vec()).length();
        if distance_m > STARGATE_JUMP_PROXIMITY_M {
            return Err(CombatError::GateOutOfRange {
                gate_id: gate_id.to_string(),
                distance_m,
            });
        }
        // v0.1.6.51 (Roadmap 6.9b): Weapon-Timer — wer in den letzten
        // 60 s eigenes PvP-Feuer abgefeuert hat, kann nicht springen.
        // `0` = nie gefeuert (Sentinel) => explizit übersprungen (robust
        // gegen eine degenerate Uhr; s. `epoch_ms_now`).
        let now_ms = epoch_ms_now();
        if ship.last_aggression_ms != 0
            && now_ms.saturating_sub(ship.last_aggression_ms) < WEAPON_TIMER_MS
        {
            return Err(CombatError::WeaponTimerActive);
        }
        // Erfolg: Zone auf die Zielzone des Tors tauschen (kann ein
        // anderes System sein), Lock + Bergbau-Flag aufheben, und den
        // Gate-Cloak gewähren (v0.1.6.51, Roadmap 6.9b).
        ship.zone = ZoneLocation {
            system_id: gate.target_system_id.clone(),
            zone_id: gate.target_zone_id.clone(),
        };
        ship.target = None;
        ship.mining = false;
        ship.cloak_until_ms = now_ms + GATE_CLOAK_MS;
        Ok(ship.zone.clone())
    }
}

/// v0.1.6.50 (Roadmap 6.9a): Sucht ein Welt-Objekt (Himmelskörper,
/// Station, Sprungtor, …) katalogweit per ID. Iteriert die
/// `BTreeMap`-Systeme deterministisch; Sprungtor-Templates
/// ([`GameCatalog::stargate`]) und ihre Zwilling-Welt-Objekte teilen
/// sich die ID (z. B. `sol_alpha_gate_tau_ceti`).
pub(super) fn find_space_object<'a>(
    catalog: &'a GameCatalog,
    object_id: &str,
) -> Option<&'a SpaceObject> {
    catalog.systems.values().find_map(|system| {
        system
            .space_objects
            .iter()
            .find(|object| object.id == object_id)
    })
}

/// v0.1.6.50 (Roadmap 6.9a): Löst ein Sprungtor als Welt-Objekt auf —
/// Voraussetzung von Jump-Proximity-Prüfung
/// ([`CombatWorld::activate_stargate`]) und Ziel-Spawn
/// (`crate::net::stargate_spawn_state`). Liefert `None`, wenn die
/// Tor-ID kein [`SpaceObjectKind::Stargate`]-Welt-Objekt ist.
pub fn resolve_stargate_target<'a>(
    catalog: &'a GameCatalog,
    gate_id: &str,
) -> Option<&'a SpaceObject> {
    find_space_object(catalog, gate_id)
        .filter(|object| matches!(object.kind, SpaceObjectKind::Stargate { .. }))
}

/// v0.1.6.50 (Roadmap 6.9a): Welt-Position des **Ziel**-Tors (Zwilling)
/// eines Sprungtors — Grundlage des Ziel-Spawns in [`crate::net`].
///
/// Löst das Ziel-Tupel (`target_object_id`) des Tors `gate_id` auf und
/// liefert die Welt-Position (f64-Meter) des Zieltor-Welt-Objekts.
/// `None`, wenn `gate_id` kein [`SpaceObjectKind::Stargate`]-Welt-Objekt
/// ist oder sein Ziel-Tupel nicht auflösbar ist (defensiv —
/// [`CombatWorld::activate_stargate`] prüft dasselbe Ziel-Tupel bereits
/// fail-fast vor dem Zonenwechsel).
pub fn stargate_target_position(catalog: &GameCatalog, gate_id: &str) -> Option<DVec3> {
    let gate = resolve_stargate_target(catalog, gate_id)?;
    let target_object_id = match &gate.kind {
        SpaceObjectKind::Stargate {
            target_object_id, ..
        } => target_object_id,
        _ => return None,
    };
    find_space_object(catalog, target_object_id).map(|object| object.position_vec())
}
