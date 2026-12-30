//! Ablehnungsgründe eines Kampf-/Bergbau-/Warp-Befehls (`CombatError`).
//!
//! Rein mechanisch ausgegliedert aus `combat.rs` (Prompt v0.1.6.54,
//! Phase 3 — Muster analog `warp_runtime/`): kein Verhaltenswechsel.
//! `crate::combat::CombatError` bleibt über den Re-Export in `mod.rs` stabil.

use std::fmt;

use ragespace_shared::EntityId;

use super::STARGATE_JUMP_PROXIMITY_M;

/// Ablehnungsgrund eines Kampf-/Bergbau-/Warp-Befehls (ab v0.5.0
/// inkl. Sprungtor).
///
/// Wird als menschenlesbarer [`fmt::Display`]-Text im `error`-Feld
/// von `ServerMessage::CombatResult` bzw. `ServerMessage::WarpResult`
/// an den Client übermittelt (gleiches Muster wie
/// `ragespace_shared::FittingError`: das Wire-Format trägt keine
/// strukturierten Fehlerdaten).
#[derive(Debug, Clone, PartialEq)]
pub enum CombatError {
    /// Das ausführende Schiff existiert nicht (mehr) — verbindunglos
    /// oder bereits zerstört.
    UnknownShip {
        /// Die Entity-ID des nichtexistenten Schiffes.
        entity_id: EntityId,
    },
    /// Das Ziel existiert nicht (mehr) — zerstört, abgebaut oder
    /// niemals existiert.
    UnknownTarget {
        /// Die Entity-ID des nichtexistenten Zieles.
        entity_id: EntityId,
    },
    /// Das eigene Schiff kann nicht als Ziel erfasst werden.
    SelfLock,
    /// Kein Ziel erfasst — zuvor `ClientMessage::LockTarget` senden.
    NoLock,
    /// Waffen treffen nur Schiffe — das gesperrte Ziel ist ein
    /// Asteroid (der wird mit `StartMining` berggebaut).
    TargetNotShip,
    /// Bergbau braucht ein Asteroid-Ziel — das gesperrte Ziel ist ein
    /// Schiff.
    TargetNotAsteroid,
    /// Im Fitting sind keine Waffen-Module montiert.
    NoWeapons,
    /// Im Fitting ist kein Bergbau-Laser montiert.
    NoMiningLasers,
    /// Ziel außer Reichweite aller passenden Module.
    OutOfRange {
        /// Tatsächliche Entfernung in Metern.
        distance_m: f32,
        /// Größte Reichweite der montierten (passenden) Module in Metern.
        range_m: f32,
    },
    /// Die Capacitor-Restladung reicht nicht für die Salve.
    CapacitorEmpty {
        /// Für die Salve benötigte Ladung in GJ.
        needed_gj: f32,
        /// Tatsächlich verfügbare Ladung in GJ.
        available_gj: f32,
    },
    /// v0.5.0 (Prompt 5.1): Unbekannte Ziel-Zone — die ID existiert
    /// nicht im Sternsystem-Katalog.
    UnknownZone {
        /// Die ID der nichtexistenten Zone.
        zone_id: String,
    },
    /// v0.5.0 (Prompt 5.1): Die Ziel-Zone liegt in einem anderen
    /// Sternsystem — innerhalb eines Systems nur per `WarpToZone`,
    /// systemübergreifend nur per Sprungtor (`ActivateStargate`).
    ZoneInOtherSystem {
        /// Die ID der angefragten Zone.
        zone_id: String,
    },
    /// v0.5.0 (Prompt 5.1): Unbekanntes Sprungtor — die ID existiert
    /// nicht im Sternsystem-Katalog.
    UnknownGate {
        /// Die ID des nichtexistenten Sprungtors.
        gate_id: String,
    },
    /// v0.5.0 (Prompt 5.1): Das Sprungtor liegt nicht in der aktuellen
    /// Zone des Schiffes — aktivierbar nur aus der Zone heraus, in der
    /// das Tor liegt (v0.1.6.50: Welt-Position und Jump-Proximity
    /// prüft [`CombatWorld::activate_stargate`] gegen das
    /// Katalog-Welt-Objekt des Tores).
    GateNotInCurrentZone {
        /// Die ID des Sprungtors.
        gate_id: String,
    },
    /// v0.1.6.50 (Roadmap 6.9a): Das Ziel-Tupel des Sprungtors löst
    /// nicht auf — die referenzierte Ziel-Objekt-ID existiert nicht im
    /// Sternsystem-Katalog. Komplette Ablehnung (kein halber
    /// Zonenwechsel). WHY defensiv: [`GameCatalog::validate_space_objects`]
    /// prüft die Tupel fail-fast beim Katalog-Laden — im Produktions-
    /// pfad unerreichbar, hier trotzdem explizit (Ausbaustoff für
    /// 6.9b/6.9c).
    GateTargetUnresolved {
        /// Die ID des Sprungtors.
        gate_id: String,
        /// Die nichtexistent referenzierte Ziel-Objekt-ID.
        target_object_id: String,
    },
    /// v0.1.6.50 (Roadmap 6.9a): Das Schiff steht weiter als
    /// [`STARGATE_JUMP_PROXIMITY_M`] (2500 m, EVE-Jump-Proximity) vom
    /// aktiven Sprungtor entfernt — Sprünge verlangt Nähe (in EVE
    /// sonst Annähern).
    GateOutOfRange {
        /// Die ID des Sprungtors.
        gate_id: String,
        /// Tatsächliche Entfernung Schiff ↔ Tor in Metern (f64 —
        /// Weltkoordinaten-Skala; abweichend vom f32-`OutOfRange`).
        distance_m: f64,
    },
    /// v0.1.5.6 (Prompt 5.7): Die Cruise-Engine lädt oder ist aktiv —
    /// Waffen und Bergbau sind in diesen Phasen serverseitig gesperrt.
    CruiseActive,
    /// v0.1.6.51 (Roadmap 6.9b): Das Ziel ist gate-getarnt (Cloak nach
    /// Sprungtor-Sprung) — absolute Invulnerability, kein Beschuss möglich.
    Cloaked {
        /// Die ID des gecloakten Zielschiffs.
        entity_id: EntityId,
    },
    /// v0.1.6.51 (Roadmap 6.9b): Sprungtor durch den Weapon-Timer gesperrt
    /// (das Schiff hat in den letzten 60 s eigenes PvP-Feuer abgefeuert).
    WeaponTimerActive,
}

impl fmt::Display for CombatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownShip { entity_id } => {
                write!(f, "Schiff {entity_id} existiert nicht (mehr)")
            }
            Self::UnknownTarget { entity_id } => {
                write!(f, "Ziel {entity_id} existiert nicht (mehr)")
            }
            Self::SelfLock => write!(f, "Das eigene Schiff kann nicht als Ziel erfasst werden"),
            Self::NoLock => write!(f, "Kein Ziel erfasst — zuerst LockTarget senden"),
            Self::TargetNotShip => write!(
                f,
                "Waffen treffen nur Schiffe — Asteroiden werden mit StartMining abgebaut"
            ),
            Self::TargetNotAsteroid => write!(
                f,
                "StartMining braucht ein Asteroid-Ziel — das gesperrte Ziel ist ein Schiff"
            ),
            Self::NoWeapons => write!(f, "Keine Waffen-Module montiert"),
            Self::NoMiningLasers => write!(f, "Kein Bergbau-Laser montiert"),
            Self::OutOfRange {
                distance_m,
                range_m,
            } => {
                write!(
                    f,
                    "Ziel außer Reichweite ({distance_m:.0} m > {range_m:.0} m)"
                )
            }
            Self::CapacitorEmpty {
                needed_gj,
                available_gj,
            } => write!(
                f,
                "Capacitor-Restladung zu gering ({needed_gj:.1} GJ nötig, \
                 {available_gj:.1} GJ verfügbar)"
            ),
            Self::UnknownZone { zone_id } => {
                write!(f, "Zone {zone_id} existiert nicht im Sternsystem-Katalog")
            }
            Self::ZoneInOtherSystem { zone_id } => write!(
                f,
                "Zone {zone_id} liegt in einem anderen System — Systemwechsel nur per Sprungtor"
            ),
            Self::UnknownGate { gate_id } => {
                write!(
                    f,
                    "Sprungtor {gate_id} existiert nicht im Sternsystem-Katalog"
                )
            }
            Self::GateNotInCurrentZone { gate_id } => {
                write!(f, "Sprungtor {gate_id} liegt nicht in der aktuellen Zone")
            }
            Self::GateTargetUnresolved {
                gate_id,
                target_object_id,
            } => write!(
                f,
                "Ziel-Objekt {target_object_id} von Sprungtor {gate_id} existiert nicht \
                 im Sternsystem-Katalog"
            ),
            Self::GateOutOfRange {
                gate_id,
                distance_m,
            } => write!(
                f,
                "Sprungtor {gate_id} außer Reichweite ({distance_m:.0} m > {max_m:.0} m)",
                max_m = STARGATE_JUMP_PROXIMITY_M
            ),
            Self::CruiseActive => write!(
                f,
                "Cruise-Engine lädt/aktiv — Waffen und Bergbau sind gesperrt"
            ),
            Self::Cloaked { entity_id } => {
                write!(f, "Ziel {entity_id} ist gate-getarnt (unverwundbar)")
            }
            Self::WeaponTimerActive => write!(
                f,
                "Sprungtor durch Weapon-Timer gesperrt (nach letztem PvP-Feuer)"
            ),
        }
    }
}
