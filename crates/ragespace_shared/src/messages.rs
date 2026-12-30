//! Netzwerk-Nachrichten (Wire-Protokoll) für RageSpace.
//!
//! Dedicated Server und Client teilen sich diese Crate und codieren alle
//! Nachrichten binär mit `bincode` (auf Basis von `serde`). Damit bleibt die
//! Serialisierung auf beiden Seiten symmetrisch.

use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

use crate::fitting::{EffectiveShipStats, ShipFitting};
use crate::space::TargetRef;
use crate::warp::WarpPhase;

/// Nachricht vom Client zum Server.
//
// v0.2.1: `Eq` wurde entfernt, weil [`ClientMessage::FlightInput`]
// `glam::Vec3`-Felder trägt (Gleitkomma-Typen sind nur `PartialEq`,
// nicht `Eq`). Die Wire-Kompatibilität bleibt: `Ping` bleibt
// Varianten-Index 0, `FlightInput` hängt als Index 1 dahinter.
// v0.4.0 (Prompt 4.1): `UpdateFitting` hängt als Index 2 dahinter —
// neue Varianten werden ausschließlich ANGEHÄNGT.
// v0.4.1 (Prompt 4.2): `LockTarget` (Index 3), `FireWeapons` (4),
// `StartMining` (5) und `StopMining` (6) hängen dahinter.
// v0.5.0 (Prompt 5.1, Teil B): `WarpToZone` (Index 7) und
// `ActivateStargate` (8) hängen dahinter an.
// v0.5.2 (Prompt 5.3): `HangarTransfer` (Index 9) hängt dahinter an.
// v0.1.5.6 (Prompt 5.7): `ToggleCruise` (Index 10) hängt dahinter an.
// v0.1.6.26 (Prompt 6.8): `WarpToCommand` (Index 11), `AlignToCommand`
// (12) und `CancelWarpCommand` (13) hängen dahinter an.
// v0.1.6.29 (Prompt 6.8d): `WarpToCommand` erhält das Feld `range_m`
// (gewünschte Ankunfts-Distanz; das Feld wird ANGEHÄNGT, Index 11 bleibt)
// und `WarpToPositionCommand` (Index 14, Bookmark-Warp zu einer reinen
// Welt-Position) hängt dahinter an.
// v0.1.6.59 (Prompt 6.59): `WarpToCommand` und `WarpToPositionCommand`
// erhalten das Feld `instant` (Sofort-Sprung statt Timed-Flug — wird
// ANGEHÄNGT, beide Varianten-Indizes bleiben 11 bzw. 14).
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
    /// v0.4.1 (Prompt 4.2): Zielerfassung (Lock) — `target` ist die
    /// [`EntityId`] des Ziels (ein anderes Schiff ODER ein Asteroid).
    ///
    /// Der Server validiert, dass das Ziel existiert, und speichert den
    /// Lock serverautoritär pro Client; [`ClientMessage::FireWeapons`]
    /// und [`ClientMessage::StartMining`] orientieren sich am
    /// aktuellen Lock. Antwort: [`ServerMessage::CombatResult`].
    LockTarget { target: EntityId },
    /// v0.4.1 (Prompt 4.2): Alle am eigenen Schiff montierten
    /// Waffen-Module ([`crate::templates::ModuleKind::Weapon`])
    /// feuern einmalig salvengleich auf das gesperrte Ziel
    /// (Schadens-Kaskade siehe [`crate::combat`]).
    ///
    /// Der Server prüft: Ziel existiert und ist lebendig, Reichweite
    /// der Waffen, Capacitor-Restladung. Jeder Schuss verbraucht
    /// `capacitor_cost_gj` des Moduls; bei Ablehnung antwortet
    /// [`ServerMessage::CombatResult`] mit einem Fehler.
    FireWeapons,
    /// v0.4.1 (Prompt 4.2): Bergbau starten — der Server baut das
    /// gesperrte Asteroid-Ziel pro Tick mit der Summe der `damage`-
    /// Werte der montierten Bergbau-Laser
    /// ([`crate::templates::ModuleKind::Mining`], Trefferpunkte/
    /// Sekunde) ab, bis es erschöpft ist; dann verschwindet es und
    /// ein Loot-Container (Erz) spawnt an seiner Position.
    /// Antwort: [`ServerMessage::CombatResult`].
    StartMining,
    /// v0.4.1 (Prompt 4.2): Bergbau stoppen (der Lock bleibt
    /// bestehen). Antwort: [`ServerMessage::CombatResult`].
    StopMining,
    /// v0.5.0 (Prompt 5.1, Teil B): Warp in eine andere Zone DES
    /// eigenen Sternsystems.
    ///
    /// `zone_id` ist die Ziel-Zone (katalogweit eindeutig, siehe
    /// [`crate::templates::GameCatalog::zone`]). Der Server prüft,
    /// dass die Ziel-Zone im selben Sternsystem wie die aktuelle Zone
    /// des Schiffes liegt (Systemwechsel nur per
    /// [`ClientMessage::ActivateStargate`]); bei Erfolg setzt er den
    /// Physik-Zustand auf den Zonen-Ursprung (Ruhe) zurück und hebt
    /// Ziel-Lock und Bergbau auf. Antwort:
    /// [`ServerMessage::WarpResult`].
    WarpToZone { zone_id: String },
    /// v0.5.0 (Prompt 5.1, Teil B): Sprungtor aktivieren — wechselt
    /// das Schiff in die Ziel-Zone des Tors (auch systemübergreifend).
    ///
    /// `gate_id` ist die ID des Sprungtors (siehe
    /// [`crate::templates::StargateTemplate`]). Der Server prüft,
    /// dass das Tor physisch in der aktuellen Zone des Schiffes liegt
    /// und sich das Schiff in der Jump-Proximity (<= 2500 m) am Tor
    /// befindet (v0.1.6.50, Roadmap 6.9a); bei Erfolg landet es
    /// deterministisch 12 000 m vor dem **Ziel**-Tor (Zwilling) mit
    /// Blick darauf — nicht mehr am Zonen-Ursprung. Antwort:
    /// [`ServerMessage::WarpResult`].
    ActivateStargate { gate_id: String },
    /// v0.5.2 (Prompt 5.3): Hangar-Transfer zwischen dem Laderaum des
    /// eigenen Schiffes und dem Hangar der Raumstation, in der das
    /// Schiff gerade andockt.
    ///
    /// `item_id` ist die Item-ID (z. B. `"ore"`), `quantity` die Menge
    /// (> 0). `to_hangar = true` bucht vom Schiff in den Hangar der
    /// Station, `to_hangar = false` aus dem Hangar an Bord. Der Server
    /// prüft serverautoritär: das Schiff muss in einer Zone vom Typ
    /// [`ZoneKind::Station`](crate::templates::ZoneKind::Station) sein,
    /// die Quelle muss genug Bestand haben und ein Transfer an Bord darf
    /// die Frachtraum-Kapazität
    /// ([`ShipTemplate::cargo_capacity_kg`](crate::templates::ShipTemplate::cargo_capacity_kg))
    /// nicht überschreiten. Antwort: [`ServerMessage::HangarResult`].
    HangarTransfer {
        /// Item-ID (z. B. `"ore"`).
        item_id: String,
        /// Menge (> 0; 0 oder negativ wird abgelehnt).
        quantity: i64,
        /// `true` = Schiff -> Hangar, `false` = Hangar -> Schiff.
        to_hangar: bool,
    },
    /// Cruise-Engine-Schalter (v0.1.5.6, Prompt 5.7).
    ///
    /// `active = true` startet das Laden (nach 1,5 s Haltezeit geht die
    /// Cruise-Engine in `Active` über — Schub-Limit-Boost), `active =
    /// false` löst das Entladen aus (2,0 s, danach `Off`). Solange die
    /// Engine lädt oder aktiv ist, lehnt der Server `FireWeapons` und
    /// `StartMining` mit dem Fehler `CruiseActive` ab. Die aktuelle
    /// Phase läuft dem Client über [`ShipSnapshot::cruise_state`] zurück.
    ToggleCruise {
        /// `true` = Taste gedrückt gehalten, `false` = Taste gelöst.
        active: bool,
    },
    /// v0.1.6.26 (Prompt 6.8): Warp-Kommando zum Ziel (serverautoritär).
    ///
    /// v0.1.6.29 (Prompt 6.8d): `range_m` ist die gewünschte
    /// Ankunftsdistanz zum Ziel in Metern (0 = direkt am Ziel bzw. am
    /// Standoff-Clamp); der Server streut deterministisch in einer Kugel
    /// um das Ziel (Radius `range_m` + Streu-Kugel) und klemmt außerhalb
    /// der Exklusions-Sphäre.
    ///
    /// v0.1.6.59 (Prompt 6.59): `instant` erzwingt den Sofort-Sprung —
    /// im `Timed`-Modus wird der Instant-Zweig wie im `Instant`-Modus
    /// betreten (kein Aligning/Warp/Cruising, keine Runtime, keine
    /// Energie-Abbuchung). `false` = regulärer Timed-Warp.
    WarpToCommand {
        /// Ziel-Referenz des Warps.
        target: TargetRef,
        /// Gewünschte Ankunftsdistanz zum Ziel in Metern (v0.1.6.29).
        range_m: f64,
        /// Sofort-Sprung ohne Flugphase (v0.1.6.59; ANGEHÄNGT hinter
        /// `range_m`).
        instant: bool,
    },
    /// v0.1.6.26 (Prompt 6.8): Align-Kommando (Peilung vor Warp-Start).
    ///
    /// v0.1.6.60 (Prompt 6.60): `approach = true` wechselt vom reinen
    /// Peilungs-Manöver (Timed-Warp-Vorbereitung) zum **sichtbaren
    /// Anflug** — serverseitiger Autopilot (Rotation zum Ziel + Schub
    /// `APPROACH_THROTTLE_FRAC` — bewusst symbolisch, der Wert wurde in
    /// v0.1.6.62 von 50 % auf 75 % angepasst, Ankunft ~500 m vor dem
    /// Ziel, Abbruch bei manuellem Steuer-Input oder `CancelWarpCommand`;
    /// kein Energie-Abzug, keine Warp-Runtime). Doppelklick auf eine
    /// Zeile + RMB „Anfliegen" (Grid-Lage oder Objekt-/Entitäts-Zeile).
    ///
    /// v0.1.6.61 (Prompt 6.61): `target` darf nun auch
    /// [`TargetRef::Position`] sein — Doppelklick in den Leerraum der
    /// Weltraum-Szene (Anflug in Cursor-Richtung) und Anflug auf
    /// Asteroiden/Wracks (Wire-Bump 8→9).
    AlignToCommand {
        /// Ziel-Referenz für das Align-Manöver (v0.1.6.61: inkl.
        /// [`TargetRef::Position`]).
        target: TargetRef,
        /// Sichtbarer Anflug statt reiner Peilung (v0.1.6.60;
        /// ANGEHÄNGT hinter `target` — Wire-Bump 7→8).
        approach: bool,
    },
    /// v0.1.6.26 (Prompt 6.8): Aktiven Warp abbrechen.
    CancelWarpCommand,
    /// v0.1.6.29 (Prompt 6.8d): Warp zu einer reinen Welt-Position
    /// (Bookmark-Warp).
    ///
    /// Der Server streut deterministisch in einer Kugel um die Position
    /// (Radius `range_m` + Streu-Kugel) und klemmt außerhalb der
    /// Exklusions-Sphäre; keine Ziel-Auflösung nötig. Nicht-finite
    /// Koordinaten lehnt der Server ab.
    ///
    /// v0.1.6.59 (Prompt 6.59): `instant` erzwingt den Sofort-Sprung —
    /// analog [`ClientMessage::WarpToCommand`].
    WarpToPositionCommand {
        /// Welt-Position des Zielpunkts in Metern (f64, Grid-lokal).
        position_m_f64: [f64; 3],
        /// Gewünschte Ankunftsdistanz zur Position in Metern (v0.1.6.29).
        range_m: f64,
        /// Sofort-Sprung ohne Flugphase (v0.1.6.59; ANGEHÄNGT hinter
        /// `range_m`).
        instant: bool,
    },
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
    /// Welt-Position in Metern — bewusst `f64` statt `Vec3` (v0.1.6.36,
    /// Prompt 6.8i).
    ///
    /// Der Wire trägt absolute Weltkoordinaten (Katalogdistanzen bis
    /// ~1,5e11 m, z. B. Sol → Tau Ceti); `f32` quantisiert ab ~1e8 m
    /// (ULP ≈ 16 km bei 1,5e11 m — Positionen würden verspringen). Die
    /// Server-Physik bleibt `f32` (Zwei-Ebenen-Regel, ROADMAP Stufe 6):
    /// die Verbreiterung passiert an der Wire-Grenze, der Godot-Client
    /// relativiert gegen den eigenen Ursprung (Floating Origin, siehe
    /// `godot_bridge.rs`).
    pub position_m_f64: [f64; 3],
    /// Orientierung als Einheits-Quaternion (`Quat::IDENTITY` = Bug zeigt
    /// Richtung `-Z`).
    pub rotation: Quat,
    /// Welt-Geschwindigkeit in m/s.
    pub velocity: Vec3,
    /// Aktuelle Schild-Trefferpunkte (Prompt 4.2, v0.4.1; 1. Kampfschicht).
    pub shield_hp: f32,
    /// Maximale Schild-Trefferpunkte (aus der Schiffsvorlage).
    pub max_shield_hp: f32,
    /// Aktuelle Panzerungs-Trefferpunkte (2. Kampfschicht).
    pub armor_hp: f32,
    /// Maximale Panzerungs-Trefferpunkte.
    pub max_armor_hp: f32,
    /// Aktuelle Rumpf-Trefferpunkte (3. Kampfschicht); `<= 0` = zerstört.
    pub hull_hp: f32,
    /// Maximale Rumpf-Trefferpunkte.
    pub max_hull_hp: f32,
    /// Cruise-Engine-Phase (v0.1.5.6, Prompt 5.7): 0 = aus, 1 = lädt,
    /// 2 = aktiv, 3 = entlädt (siehe
    /// [`CruisePhase::as_u8`](crate::physics::CruisePhase::as_u8)).
    pub cruise_state: u8,
    /// v0.1.6.51 (Roadmap 6.9b): Rest-Gate-Cloak-Zeit in Millisekunden
    /// (`0` = nicht gecloakt). Solange `> 0`, ist das Schiff nach einem
    /// Sprungtor-Sprung unverwundbar und unsichtbar. WHY `u32` mit
    /// Sättigung: nötig, damit FREMDE gecloakte Schiffe client-seitig
    /// versteckbar sind (EVE „not appear visibly on grid") — der Renderer
    /// verbirgt Schiffe mit `cloak_remaining_ms > 0`. Sattiniert bei
    /// `u32::MAX` statt zu wraparounden (siehe ROADMAP-Restriktion).
    pub cloak_remaining_ms: u32,
}

/// Momentaufnahme eines Asteroiden im Welt-Zustand (Prompt 4.2, v0.4.1).
///
/// Wird vom Server jeden Tick als Teil des
/// [`ServerMessage::WorldSnapshot`] broadcastet; Bergbau-Laser
/// reduzieren `hp`, bis der Asteroid erschöpft ist und verschwindet
/// (stattdessen spawnt ein Erz-Container).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AsteroidSnapshot {
    /// Eindeutige Identität des Asteroiden in der Welt (siehe [`EntityId`]).
    pub entity_id: EntityId,
    /// Welt-Position in Metern (f64, v0.1.6.36/6.8i — statisch, Asteroiden
    /// bewegen sich nicht). Siehe [`ShipSnapshot::position_m_f64`].
    pub position_m_f64: [f64; 3],
    /// Aktuelle Trefferpunkte des Asteroiden.
    pub hp: f32,
    /// Maximale Trefferpunkte (Voll-Zustand beim Spawn).
    pub max_hp: f32,
}

/// Momentaufnahme eines Wracks/Loot-Containers (Prompt 4.2, v0.4.1).
///
/// Der Server spawnt ein Wrack an der Position eines zerstörten
/// Schiffs (Inhalt: IDs der geborgenen Module) bzw. einen Erz-
/// Container an der Position eines erschöpften Asteroiden (Inhalt:
/// `"ore"`). Beides sind statische Welt-Objekte bis zum Einsammeln
/// (das Einsammeln folgt mit dem Inventar-System in Prompt 5.2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WreckSnapshot {
    /// Eindeutige Identität des Wracks in der Welt (siehe [`EntityId`]).
    pub entity_id: EntityId,
    /// Welt-Position in Metern (f64, v0.1.6.36/6.8i — statisch). Siehe
    /// [`ShipSnapshot::position_m_f64`].
    pub position_m_f64: [f64; 3],
    /// Inhalt-IDs: bei Schiffswracks die IDs der geborgenen Module,
    /// bei Asteroiden-Wracks `"ore"` (Platzhalter bis Prompt 5.2).
    pub contents: Vec<String>,
}

/// Wire-Phase der Warp-Telemetrie ([`ServerMessage::WarpTelemetry::phase`]).
///
/// Ehrliche 6+1 Zustände für den Client: `Idle` (kein Warp aktiv),
/// `Aligning` (Peilung vor Warp-Start), `Dropout` (Auslauf-Fenster nach
/// dem Warp) sowie die vier Flug-Phasen des Warp-Plans (`Accelerating`,
/// `Cruising`, `Decelerating`, `Done`). Bewusst ein EIGENSTÄNDIGES
/// Wire-Enum und keine Überladung von [`WarpPhase`]: [`WarpPhase`] bleibt
/// reine WarpPlan-Mathematik und unangetastet. Das verlustfreie Mapping
/// von [`WarpPhase`] auf dieses Wire-Enum erfolgt über `From<WarpPhase>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WarpTelemetryPhase {
    /// Kein Warp aktiv.
    Idle,
    /// Peilung/Align-Manöver vor dem Warp-Start.
    Aligning,
    /// Exponentielle Annäherung an das Peak-Tempo.
    Accelerating,
    /// Konstantes Volllast-Tempo (nur Langstrecken-Plan).
    Cruising,
    /// Abbremsung unter der Decel-Invariante bis zum Austrittsradius.
    Decelerating,
    /// Auslauf-Fenster nach dem Warp (Dropout).
    Dropout,
    /// Plan abgeschlossen (Restdistanz = `exit_radius_m`).
    Done,
}

impl From<WarpPhase> for WarpTelemetryPhase {
    /// Verlustfreies Mapping: jede [`WarpPhase`]-Variante hat exakt
    /// dasselbebenanntes [`WarpTelemetryPhase`]-Gegenstück.
    fn from(phase: WarpPhase) -> Self {
        match phase {
            WarpPhase::Accelerating => WarpTelemetryPhase::Accelerating,
            WarpPhase::Cruising => WarpTelemetryPhase::Cruising,
            WarpPhase::Decelerating => WarpTelemetryPhase::Decelerating,
            WarpPhase::Done => WarpTelemetryPhase::Done,
        }
    }
}

/// Nachricht vom Server zum Client.
//
// v0.2.2: `Eq` wurde entfernt, weil [`ServerMessage::WorldSnapshot`]
// [`ShipSnapshot`]-Listen mit `glam`-Gleitkomma-Feldern trägt (nur
// `PartialEq`, nicht `Eq`). Die Wire-Kompatibilität bleibt: `Pong`
// bleibt Varianten-Index 0, `WorldSnapshot` hängt als Index 1 dahinter.
// v0.4.0 (Prompt 4.1): `FittingResult` hängt als Index 2 dahinter —
// neue Varianten werden ausschließlich ANGEHÄNGT.
// v0.4.1 (Prompt 4.2): `CombatResult` hängt als Index 3 dahinter;
// `WorldSnapshot` (Index 1) behält seinen Varianten-Index, seine
// Payload erhält aber die zusätzlichen Listen `asteroids` und
// `wrecks` (Strukturerweiterung — Client und Server werden im
// Monorepo gemeinsam gebaut, siehe VERSION.md).
// v0.5.0 (Prompt 5.1, Teil B): `WarpResult` hängt als Index 4
// dahinter an; `WorldSnapshot` (Index 1) behält seinen Varianten-
// Index, seine Payload erhält aber die zusätzlichen Felder
// `system_id`/`zone_id` (zone-filterter Broadcast).
// v0.5.2 (Prompt 5.3): `HangarResult` (Index 5) und `Broadcast`
// (Index 6) hängen dahinter an.
// v0.1.6.26 (Prompt 6.8): `WarpTelemetry` (Index 7) hängt dahinter an.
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
    ///
    /// v0.4.1 (Prompt 4.2): Die Payload erhält zusätzlich `asteroids`
    /// (Bergbau-Ziele) und `wrecks` (Wracks/Loot-Container); beide
    /// Listen sind ebenfalls deterministisch nach [`EntityId`]
    /// sortiert.
    ///
    /// v0.5.0 (Prompt 5.1, Teil B): Der Broadcast ist zone-
    /// gefiltert — die Listen enthalten nur die Entities der Zone des
    /// Empfängers; `system_id`/`zone_id` nennt die abgebildete Zone.
    ///
    /// v0.1.6.6 (Prompt 6.4a): Zusätzliches `grid_id` — die Listen
    /// sind auf das objekt-abgeleitete Grid des Empfängers gefiltert
    /// (AOI-Basis); die Zone bleibt System-/Sicht-Kontext.
    WorldSnapshot {
        /// Alle lebenden Schiffe.
        ships: Vec<ShipSnapshot>,
        /// Alle Asteroiden im Startfeld.
        asteroids: Vec<AsteroidSnapshot>,
        /// Alle Wracks/Loot-Container (zerstörte Schiffe, erschöpfte Asteroiden).
        wrecks: Vec<WreckSnapshot>,
        /// v0.5.0 (Prompt 5.1): ID des Sternsystems der abgebildeten
        /// Zone (z. B. `"sol_alpha"`).
        system_id: String,
        /// v0.5.0 (Prompt 5.1): ID der Zone, deren Entities die
        /// Listen enthalten (z. B. `"sol_alpha_belt"`).
        zone_id: String,
        /// v0.1.6.6 (Prompt 6.4a): ID des Grids, dem der Empfänger
        /// aktuell zugeordnet ist (objekt-abgeleitet: Anker-Objekt-ID
        /// wie `"sol_alpha_belt_2"` oder `"deepspace"`). Die
        /// Snapshot-Listen sind auf dieses Grid gefiltert (AOI-Basis).
        grid_id: String,
    },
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
    /// v0.4.1 (Prompt 4.2): Ergebnis der Kampf-/Bergbau-Befehle
    /// (Antwort auf [`ClientMessage::LockTarget`],
    /// [`ClientMessage::FireWeapons`], [`ClientMessage::StartMining`]
    /// und [`ClientMessage::StopMining`]).
    ///
    /// Erfolg: `ok = true`, `error = None`. Ablehnung (z. B. kein
    /// Lock, Ziel zerstört, Ziel außer Reichweite, Capacitor leer):
    /// `ok = false`, `error = Some(Meldung)`. Die HP-Veränderungen
    /// selbst sind im nächsten [`ServerMessage::WorldSnapshot`]
    /// sichtbar (serverautoritär).
    CombatResult {
        /// `true` = Befehl serverseitig übernommen/ausgeführt.
        ok: bool,
        /// Fehlermeldung bei Ablehnung (sonst `None`).
        error: Option<String>,
    },
    /// v0.5.0 (Prompt 5.1, Teil B): Ergebnis der Warp-/Sprungtor-
    /// Befehle (Antwort auf [`ClientMessage::WarpToZone`] und
    /// [`ClientMessage::ActivateStargate`]).
    ///
    /// Erfolg: `ok = true`, `error = None` — das Schiff steht in der
    /// Ziel-Zone (Lock und Bergbau aufgehoben). Physik-Zustand: Bei
    /// `WarpToZone` am Zonen-Ursprung (Ruhe); bei `ActivateStargate`
    /// deterministisch 12 000 m vor dem Ziel-Tor mit Blick darauf
    /// (v0.1.6.50, Roadmap 6.9a). Ablehnung (unbekannte Zone, Zone in
    /// fremdem System, unbekanntes Sprungtor, Tor nicht in der
    /// aktuellen Zone, Tor außer Reichweite > 2500 m): `ok = false`,
    /// `error = Some(Meldung)`.
    WarpResult {
        /// `true` = Warp serverseitig übernommen.
        ok: bool,
        /// Fehlermeldung bei Ablehnung (sonst `None`).
        error: Option<String>,
    },
    /// v0.5.2 (Prompt 5.3): Ergebnis eines Hangar-Transfers
    /// (Antwort auf [`ClientMessage::HangarTransfer`]).
    ///
    /// Erfolg: `ok = true`, `error = None` — die Menge ist zwischen
    /// Laderaum des Schiffes und dem Hangar der Raumstation gebucht.
    /// Ablehnung (nicht in einer Raumstation-Zone, unzureichender
    /// Bestand an der Quelle, Frachtraum-Überladung, ungültige Menge):
    /// `ok = false`, `error = Some(Meldung)`.
    HangarResult {
        /// `true` = Transfer serverseitig gebucht.
        ok: bool,
        /// Fehlermeldung bei Ablehnung (sonst `None`).
        error: Option<String>,
    },
    /// v0.5.2 (Prompt 5.3): Server-Broadcast (Admin-API
    /// `POST /api/broadcast`) — Text an alle verbundenen Clients,
    /// zuverlässig sortiert.
    Broadcast {
        /// Broadcast-Text (nicht leer).
        message: String,
    },
    /// v0.1.6.26 (Prompt 6.8): Warp-Telemetrie (Phase, Tempo, Restdistanz,
    /// Fortschritt) — vom Server während des 4-Phasen-Warps gesendet.
    WarpTelemetry {
        /// Aktuelle Warp-Phase (Wire-Enum [`WarpTelemetryPhase`], nicht das
        /// reine WarpPlan-Mathematik-Enum [`WarpPhase`]).
        phase: WarpTelemetryPhase,
        /// Aktuelle Geschwindigkeit in m/s.
        speed_mps: f64,
        /// Restdistanz zum Ziel in Metern.
        remaining_m: f64,
        /// Fortschritt 0.0..=1.0.
        progress: f64,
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
        let bytes = bincode::serialize(&msg).expect("Serialisierung von FlightInput muss klappen");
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
                position_m_f64: [1.5, -2.0, 100.25],
                rotation: Quat::from_axis_angle(Vec3::Y, 0.5),
                velocity: Vec3::new(0.0, 0.0, -5.5),
                // v0.4.1 (Prompt 4.2): Kampfschicht-Werte (beschädigt).
                shield_hp: 80.0,
                max_shield_hp: 100.0,
                armor_hp: 150.0,
                max_armor_hp: 150.0,
                hull_hp: 250.0,
                max_hull_hp: 250.0,
                // v0.1.5.6 (Prompt 5.7): Phase 2 = Active (Roundtrip-Wert).
                cruise_state: 2,
                // v0.1.6.51 (Roadmap 6.9b): Mittel-Wert (kein Cloak).
                cloak_remaining_ms: 30_000,
            },
            ShipSnapshot {
                entity_id: 42,
                ship_template_id: "frigate_01".to_string(),
                position_m_f64: [0.0; 3],
                rotation: Quat::IDENTITY,
                velocity: Vec3::ZERO,
                shield_hp: 0.0,
                max_shield_hp: 0.0,
                armor_hp: 0.0,
                max_armor_hp: 0.0,
                hull_hp: 0.0,
                max_hull_hp: 0.0,
                cruise_state: 0,
                // v0.1.6.51 (Roadmap 6.9b): zweites Schiff = 0 (kein Cloak).
                cloak_remaining_ms: 0,
            },
        ];
        // v0.4.1 (Prompt 4.2): zusätzlich ein Asteroid und ein Wrack.
        let asteroids = vec![AsteroidSnapshot {
            entity_id: 1_000_001,
            position_m_f64: [400.0, 0.0, -400.0],
            hp: 42.5,
            max_hp: 60.0,
        }];
        let wrecks = vec![WreckSnapshot {
            entity_id: 1_000_002,
            position_m_f64: [-120.0, 5.0, 80.0],
            contents: vec!["laser_01".to_string(), "ore".to_string()],
        }];
        let msg = ServerMessage::WorldSnapshot {
            ships,
            asteroids,
            wrecks,
            // v0.5.0 (Prompt 5.1): Zone-angaben des Snapshots.
            system_id: "sol_alpha".to_string(),
            zone_id: "sol_alpha_belt".to_string(),
            // v0.1.6.6 (Prompt 6.4a): Grid-Zuordnung des Empfängers.
            grid_id: "sol_alpha_belt_2".to_string(),
        };
        let bytes =
            bincode::serialize(&msg).expect("Serialisierung von WorldSnapshot muss klappen");
        let decoded: ServerMessage =
            bincode::deserialize(&bytes).expect("Deserialisierung von WorldSnapshot muss klappen");
        assert_eq!(msg, decoded);
    }

    /// v0.1.6.51 (Roadmap 6.9b): Der Sättigungswert `u32::MAX` (weit im
    /// Zukunft liegender Cloak) übersteht den Wire-Roundtrip unverändert
    /// — neben den Roundtrip-Werten 0/Mittel aus dem Welt-Snapshot-Test.
    /// Die Sättigungslogik selbst tested `combat.rs`.
    #[test]
    fn cloak_remaining_ms_roundtrip_0_mittel_u32_max() {
        for remaining in [0u32, 30_000, u32::MAX] {
            let ship = ShipSnapshot {
                entity_id: 1,
                ship_template_id: "frigate_01".to_string(),
                position_m_f64: [0.0; 3],
                rotation: Quat::IDENTITY,
                velocity: Vec3::ZERO,
                shield_hp: 0.0,
                max_shield_hp: 0.0,
                armor_hp: 0.0,
                max_armor_hp: 0.0,
                hull_hp: 0.0,
                max_hull_hp: 0.0,
                cruise_state: 0,
                cloak_remaining_ms: remaining,
            };
            let bytes = bincode::serialize(&ship).expect("Serialisierung muss klappen");
            let decoded: ShipSnapshot =
                bincode::deserialize(&bytes).expect("Deserialisierung muss klappen");
            assert_eq!(ship, decoded);
            assert_eq!(decoded.cloak_remaining_ms, remaining);
        }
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
                position_m_f64: [0.0; 3],
                rotation: Quat::IDENTITY,
                velocity: Vec3::ZERO,
                shield_hp: 0.0,
                max_shield_hp: 0.0,
                armor_hp: 0.0,
                max_armor_hp: 0.0,
                hull_hp: 0.0,
                max_hull_hp: 0.0,
                cruise_state: 0,
                cloak_remaining_ms: 0,
            }],
            // v0.4.1 (Prompt 4.2): Leere Zusatz-Listen ändern das
            // Präfix-Layout NICHT (`ships` bleibt die erste Payload-Liste).
            asteroids: vec![],
            wrecks: vec![],
            // v0.5.0 (Prompt 5.1): die neuen Felder hängen HINTER den
            // Listen an — das geprüfte Präfix bleibt unverändert.
            system_id: "sol_alpha".to_string(),
            zone_id: "sol_alpha_belt".to_string(),
            // v0.1.6.6 (Prompt 6.4a): grid_id hängt HINTER zone_id an
            // (das geprüfte Wire-Präfix bleibt unverändert).
            grid_id: "deepspace".to_string(),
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
        let msg = ClientMessage::UpdateFitting {
            fitting: ShipFitting::default(),
        };
        let bytes = bincode::serialize(&msg).unwrap();
        assert_eq!(&bytes[0..4], &2u32.to_le_bytes()); // Varianten-Index 2
        assert_eq!(bytes.len(), 28);
    }

    #[test]
    fn fitting_result_wire_format_index_zwei() {
        // `FittingResult` ist Varianten-Index 2 (nach Pong=0,
        // WorldSnapshot=1); Payload: ok-Flag (bincode 1.3: bool =
        // 1 Byte), danach je Option eine Disciminante.
        let msg = ServerMessage::FittingResult {
            ok: true,
            error: None,
            stats: None,
        };
        let bytes = bincode::serialize(&msg).unwrap();
        assert_eq!(&bytes[0..4], &2u32.to_le_bytes()); // Varianten-Index 2
        assert_eq!(bytes[4], 1); // ok = true
    }

    #[test]
    fn lock_target_wire_format_index_drei() {
        // v0.4.1 (Prompt 4.2): Anhängeregel — `LockTarget` ist
        // Varianten-Index 3 (nach Ping=0, FlightInput=1,
        // UpdateFitting=2); Payload = u64-EntityId little-endian.
        let msg = ClientMessage::LockTarget {
            target: 1_700_000_000_123,
        };
        let bytes = bincode::serialize(&msg).unwrap();
        assert_eq!(&bytes[0..4], &3u32.to_le_bytes()); // Varianten-Index 3
        assert_eq!(&bytes[4..12], &1_700_000_000_123u64.to_le_bytes());
        let decoded: ClientMessage =
            bincode::deserialize(&bytes).expect("LockTarget muss symmetrisch dekodieren");
        assert_eq!(msg, decoded);
    }

    #[test]
    fn fire_mining_varianten_sind_index_vier_bis_sechs() {
        // v0.4.1 (Prompt 4.2): FireWeapons=4, StartMining=5,
        // StopMining=6 — Varianten ohne Payload (nur der 4-Byte-Index).
        let cases: [(ClientMessage, u32); 3] = [
            (ClientMessage::FireWeapons, 4),
            (ClientMessage::StartMining, 5),
            (ClientMessage::StopMining, 6),
        ];
        for (msg, index) in cases {
            let bytes = bincode::serialize(&msg).unwrap();
            assert_eq!(
                &bytes[0..4],
                &index.to_le_bytes(),
                "Varianten-Index {index}"
            );
            assert_eq!(bytes.len(), 4, "Variante ohne Payload (Index {index})");
            let decoded: ClientMessage =
                bincode::deserialize(&bytes).expect("muss symmetrisch dekodieren");
            assert_eq!(msg, decoded);
        }
    }

    #[test]
    fn combat_result_uebersteht_roundtrip_und_index_drei() {
        // v0.4.1 (Prompt 4.2): `CombatResult` ist Varianten-Index 3
        // (nach Pong=0, WorldSnapshot=1, FittingResult=2).
        let ok_msg = ServerMessage::CombatResult {
            ok: true,
            error: None,
        };
        let bytes = bincode::serialize(&ok_msg).unwrap();
        assert_eq!(&bytes[0..4], &3u32.to_le_bytes()); // Varianten-Index 3
        assert_eq!(bytes[4], 1); // ok = true (bincode 1.3: bool = 1 Byte)
        let decoded: ServerMessage =
            bincode::deserialize(&bytes).expect("CombatResult muss symmetrisch dekodieren");
        assert_eq!(ok_msg, decoded);

        let err_msg = ServerMessage::CombatResult {
            ok: false,
            error: Some("Kein Ziel erfasst".to_string()),
        };
        let bytes =
            bincode::serialize(&err_msg).expect("Serialisierung von CombatResult muss klappen");
        let decoded: ServerMessage =
            bincode::deserialize(&bytes).expect("CombatResult muss symmetrisch dekodieren");
        assert_eq!(err_msg, decoded);
    }

    #[test]
    fn asteroid_und_wreck_snapshot_roundtrip() {
        // v0.4.1 (Prompt 4.2): Die neuen Snapshot-Typen müssen das
        // bincode-Format symmetrisch durchlaufen (wie alle Wire-Typen).
        let asteroid = AsteroidSnapshot {
            entity_id: 9,
            position_m_f64: [1.0, 2.0, 3.0],
            hp: 59.5,
            max_hp: 60.0,
        };
        let bytes = bincode::serialize(&asteroid)
            .expect("Serialisierung von AsteroidSnapshot muss klappen");
        let decoded: AsteroidSnapshot =
            bincode::deserialize(&bytes).expect("Deserialisierung muss klappen");
        assert_eq!(asteroid, decoded);

        let wreck = WreckSnapshot {
            entity_id: 10,
            position_m_f64: [-1.0, -2.0, -3.0],
            contents: vec!["laser_01".to_string()],
        };
        let bytes =
            bincode::serialize(&wreck).expect("Serialisierung von WreckSnapshot muss klappen");
        let decoded: WreckSnapshot =
            bincode::deserialize(&bytes).expect("Deserialisierung muss klappen");
        assert_eq!(wreck, decoded);
    }

    /// v0.1.6.36 (Prompt 6.8i): Katalogdistanzen bis ~1,5e11 m — die
    /// f64-Position muss den Roundtrip bit-exakt überstehen (in `f32`
    /// würden Werte ab ~1e8 m auf ein ~16-km-Raster quantisiert).
    #[test]
    fn snapshot_position_m_f64_roundtrip_ueber_katalog_distanz() {
        let position_m_f64 = [1.5e11, 2.0e9 + 91_000.0, -3.7e9];
        let ship = ShipSnapshot {
            entity_id: 7,
            ship_template_id: "freedom_wolf".to_string(),
            position_m_f64,
            rotation: Quat::IDENTITY,
            velocity: Vec3::ZERO,
            shield_hp: 100.0,
            max_shield_hp: 100.0,
            armor_hp: 150.0,
            max_armor_hp: 150.0,
            hull_hp: 250.0,
            max_hull_hp: 250.0,
            cruise_state: 0,
            cloak_remaining_ms: 0,
        };
        let bytes =
            bincode::serialize(&ship).expect("Serialisierung von ShipSnapshot muss klappen");
        let decoded: ShipSnapshot =
            bincode::deserialize(&bytes).expect("Deserialisierung muss klappen");
        assert_eq!(ship, decoded);
        // Kein einziges Bit darf verloren gehen: exakte f64-Treue.
        assert_eq!(decoded.position_m_f64, position_m_f64);
    }

    #[test]
    fn warp_to_zone_wire_format_index_sieben() {
        // v0.5.0 (Prompt 5.1, Teil B): Anhängeregel — `WarpToZone` ist
        // Varianten-Index 7 (nach Ping=0 … StopMining=6); Payload =
        // String (u64-Länge little-endian + UTF-8-Bytes):
        // 4 + 8 + 14 = 26 Bytes für "sol_alpha_belt".
        let msg = ClientMessage::WarpToZone {
            zone_id: "sol_alpha_belt".to_string(),
        };
        let bytes = bincode::serialize(&msg).unwrap();
        assert_eq!(&bytes[0..4], &7u32.to_le_bytes()); // Varianten-Index 7
        assert_eq!(bytes.len(), 4 + 8 + "sol_alpha_belt".len());
        let decoded: ClientMessage =
            bincode::deserialize(&bytes).expect("WarpToZone muss symmetrisch dekodieren");
        assert_eq!(msg, decoded);
    }

    #[test]
    fn activate_stargate_wire_format_index_acht() {
        // v0.5.0 (Prompt 5.1, Teil B): `ActivateStargate` ist
        // Varianten-Index 8; Payload = String (4 + 8 + 23 Bytes für
        // "sol_alpha_gate_tau_ceti").
        let msg = ClientMessage::ActivateStargate {
            gate_id: "sol_alpha_gate_tau_ceti".to_string(),
        };
        let bytes = bincode::serialize(&msg).unwrap();
        assert_eq!(&bytes[0..4], &8u32.to_le_bytes()); // Varianten-Index 8
        assert_eq!(bytes.len(), 4 + 8 + "sol_alpha_gate_tau_ceti".len());
        let decoded: ClientMessage =
            bincode::deserialize(&bytes).expect("ActivateStargate muss symmetrisch dekodieren");
        assert_eq!(msg, decoded);
    }

    #[test]
    fn warp_result_uebersteht_roundtrip_und_index_vier() {
        // v0.5.0 (Prompt 5.1, Teil B): `WarpResult` ist
        // Varianten-Index 4 (nach Pong=0, WorldSnapshot=1,
        // FittingResult=2, CombatResult=3).
        let ok_msg = ServerMessage::WarpResult {
            ok: true,
            error: None,
        };
        let bytes = bincode::serialize(&ok_msg).unwrap();
        assert_eq!(&bytes[0..4], &4u32.to_le_bytes()); // Varianten-Index 4
        assert_eq!(bytes[4], 1); // ok = true (bincode 1.3: bool = 1 Byte)
        let decoded: ServerMessage =
            bincode::deserialize(&bytes).expect("WarpResult muss symmetrisch dekodieren");
        assert_eq!(ok_msg, decoded);

        let err_msg = ServerMessage::WarpResult {
            ok: false,
            error: Some("Zone liegt in einem anderen System".to_string()),
        };
        let bytes =
            bincode::serialize(&err_msg).expect("Serialisierung von WarpResult muss klappen");
        let decoded: ServerMessage =
            bincode::deserialize(&bytes).expect("Deserialisierung von WarpResult muss klappen");
        assert_eq!(err_msg, decoded);
    }

    #[test]
    fn hangar_transfer_wire_format_index_neun() {
        // v0.5.2 (Prompt 5.3): Anhängeregel — `HangarTransfer` ist
        // Varianten-Index 9 (nach Ping=0 … ActivateStargate=8);
        // Payload = String (u64-Länge little-endian + UTF-8-Bytes),
        // i64-Menge (8 Bytes little-endian) und bool (1 Byte):
        // 4 + 8 + 3 + 8 + 1 = 24 Bytes für ("ore", 10, true).
        let msg = ClientMessage::HangarTransfer {
            item_id: "ore".to_string(),
            quantity: 10,
            to_hangar: true,
        };
        let bytes = bincode::serialize(&msg).unwrap();
        assert_eq!(&bytes[0..4], &9u32.to_le_bytes()); // Varianten-Index 9
        assert_eq!(&bytes[4..12], &3u64.to_le_bytes()); // String-Länge
        assert_eq!(&bytes[12..15], b"ore");
        assert_eq!(&bytes[15..23], &10i64.to_le_bytes());
        assert_eq!(bytes[23], 1); // to_hangar = true
        assert_eq!(bytes.len(), 24);
        let decoded: ClientMessage =
            bincode::deserialize(&bytes).expect("HangarTransfer muss symmetrisch dekodieren");
        assert_eq!(msg, decoded);
    }

    #[test]
    fn hangar_result_uebersteht_roundtrip_und_index_fuenf() {
        // v0.5.2 (Prompt 5.3): `HangarResult` ist Varianten-Index 5
        // (nach Pong=0, WorldSnapshot=1, FittingResult=2,
        // CombatResult=3, WarpResult=4); Payload: ok-Flag (1 Byte) +
        // Option-Diskriminante + ggf. String.
        let ok_msg = ServerMessage::HangarResult {
            ok: true,
            error: None,
        };
        let bytes = bincode::serialize(&ok_msg).unwrap();
        assert_eq!(&bytes[0..4], &5u32.to_le_bytes()); // Varianten-Index 5
        assert_eq!(bytes[4], 1); // ok = true (bincode 1.3: bool = 1 Byte)
        let decoded: ServerMessage =
            bincode::deserialize(&bytes).expect("HangarResult muss symmetrisch dekodieren");
        assert_eq!(ok_msg, decoded);

        let err_msg = ServerMessage::HangarResult {
            ok: false,
            error: Some("Frachtraum-Überlast".to_string()),
        };
        let bytes =
            bincode::serialize(&err_msg).expect("Serialisierung von HangarResult muss klappen");
        let decoded: ServerMessage =
            bincode::deserialize(&bytes).expect("Deserialisierung von HangarResult muss klappen");
        assert_eq!(err_msg, decoded);
    }

    #[test]
    fn broadcast_wire_format_index_sechs() {
        // v0.5.2 (Prompt 5.3): `Broadcast` ist Varianten-Index 6
        // (nach Pong=0 … HangarResult=5); Payload = String
        // (u64-Länge + UTF-8-Bytes): 4 + 8 + 8 = 20 Bytes.
        let message = "Warp aus";
        let msg = ServerMessage::Broadcast {
            message: message.to_string(),
        };
        let bytes = bincode::serialize(&msg).unwrap();
        assert_eq!(&bytes[0..4], &6u32.to_le_bytes()); // Varianten-Index 6
        assert_eq!(&bytes[4..12], &(message.len() as u64).to_le_bytes());
        assert_eq!(&bytes[12..20], message.as_bytes());
        assert_eq!(bytes.len(), 20);
        let decoded: ServerMessage =
            bincode::deserialize(&bytes).expect("Broadcast muss symmetrisch dekodieren");
        assert_eq!(msg, decoded);
    }

    #[test]
    fn toggle_cruise_wire_format_index_zehn() {
        // v0.1.5.6 (Prompt 5.7): `ToggleCruise` ist Varianten-Index 10
        // (nach Ping=0 … HangarTransfer=9); Payload = ein `bool` ohne
        // Längen-Präfix (bincode): 4 + 1 = 5 Bytes.
        let msg = ClientMessage::ToggleCruise { active: true };
        let bytes = bincode::serialize(&msg).unwrap();
        assert_eq!(&bytes[0..4], &10u32.to_le_bytes()); // Varianten-Index 10
        assert_eq!(&bytes[4..5], &[1u8]); // true
        assert_eq!(bytes.len(), 5);
        let decoded: ClientMessage = bincode::deserialize(&bytes).unwrap();
        assert_eq!(msg, decoded);
        let msg_off = ClientMessage::ToggleCruise { active: false };
        let bytes_off = bincode::serialize(&msg_off).unwrap();
        assert_eq!(&bytes_off[4..5], &[0u8]);
        let decoded_off: ClientMessage = bincode::deserialize(&bytes_off).unwrap();
        assert_eq!(msg_off, decoded_off);
    }

    #[test]
    fn warp_to_command_wire_format_index_elf() {
        // v0.1.6.26 (Prompt 6.8): `WarpToCommand` ist Varianten-Index 11.
        // v0.1.6.29 (Prompt 6.8d): Der Payload erhält `range_m` (f64,
        // 8 Bytes little-endian) als zweites Feld. v0.1.6.59 (Prompt
        // 6.59): `instant` (bool, 1 Byte ohne Längen-Präfix — bincode,
        // Muster `ToggleCruise`) wird dahinter ANGEHÄNGT — Index und
        // Ziel-Serialisierung bleiben unverändert (Anhängeregel).
        let msg = ClientMessage::WarpToCommand {
            target: crate::space::TargetRef::Object("Station".into()),
            range_m: 10_000.0,
            instant: true,
        };
        let bytes = bincode::serialize(&msg).unwrap();
        assert_eq!(&bytes[0..4], &11u32.to_le_bytes());
        assert_eq!(
            &bytes[bytes.len() - 9..bytes.len() - 1],
            &10_000.0f64.to_le_bytes()
        );
        assert_eq!(&bytes[bytes.len() - 1..], &[1u8]); // instant = true
        let decoded: ClientMessage = bincode::deserialize(&bytes).unwrap();
        assert_eq!(msg, decoded);
        // v0.1.6.59: `instant = false` rundet symmetrisch (0-Byte).
        let msg_off = ClientMessage::WarpToCommand {
            target: crate::space::TargetRef::Object("Station".into()),
            range_m: 10_000.0,
            instant: false,
        };
        let bytes_off = bincode::serialize(&msg_off).unwrap();
        assert_eq!(&bytes_off[bytes_off.len() - 1..], &[0u8]);
        let decoded_off: ClientMessage = bincode::deserialize(&bytes_off).unwrap();
        assert_eq!(msg_off, decoded_off);
    }

    #[test]
    fn align_to_command_wire_format_index_zwoelf() {
        let msg = ClientMessage::AlignToCommand {
            target: crate::space::TargetRef::Entity(42),
            approach: false,
        };
        let bytes = bincode::serialize(&msg).unwrap();
        assert_eq!(&bytes[0..4], &12u32.to_le_bytes());
        let decoded: ClientMessage = bincode::deserialize(&bytes).unwrap();
        assert_eq!(msg, decoded);
    }

    /// v0.1.6.60 (Prompt 6.60): wire-Bump 7→8 — `approach` ist ein
    /// ANHÄNGEFELD (bincode-Bool, 1 Byte ohne Längenpräfix), der
    /// Varianten-Index bleibt 12.
    #[test]
    fn align_to_command_approach_flag_wire_format() {
        for approach in [false, true] {
            let msg = ClientMessage::AlignToCommand {
                target: crate::space::TargetRef::Entity(42),
                approach,
            };
            let bytes = bincode::serialize(&msg).unwrap();
            // 4 Bytes Varianten-Index + 4 Bytes TargetRef-Diskriminante
            // + 8 Bytes Entity-Wert (u64!) + 1 Byte `approach`.
            assert_eq!(bytes.len(), 17);
            assert_eq!(&bytes[0..4], &12u32.to_le_bytes());
            assert_eq!(&bytes[16..17], &[approach as u8]);
            let decoded: ClientMessage = bincode::deserialize(&bytes).unwrap();
            assert_eq!(msg, decoded);
        }
    }

    /// v0.1.6.61 (Prompt 6.61): Wire-Bump 8→9 — `TargetRef::Position` ist
    /// die dritte Variante (Diskriminante 2). Payload: 4 Bytes
    /// Varianten-Index + 4 Bytes TargetRef-Diskriminante + 24 Bytes
    /// (3× f64 LE — feste Arrays haben KEIN Längenpräfix) + 1 Byte
    /// `approach` = 33 Bytes.
    #[test]
    fn align_to_command_position_target_wire_format() {
        let msg = ClientMessage::AlignToCommand {
            target: crate::space::TargetRef::Position([1.5e11, -2.0, 3.25]),
            approach: true,
        };
        let bytes = bincode::serialize(&msg).unwrap();
        assert_eq!(bytes.len(), 33);
        assert_eq!(&bytes[0..4], &12u32.to_le_bytes());
        // TargetRef-Diskriminante 2 = Position (dritte Variante).
        assert_eq!(&bytes[4..8], &2u32.to_le_bytes());
        assert_eq!(&bytes[32..33], &[1u8]);
        let decoded: ClientMessage = bincode::deserialize(&bytes).unwrap();
        assert_eq!(msg, decoded);
    }

    #[test]
    fn cancel_warp_command_wire_format_index_dreizehn() {
        let msg = ClientMessage::CancelWarpCommand;
        let bytes = bincode::serialize(&msg).unwrap();
        assert_eq!(&bytes[0..4], &13u32.to_le_bytes());
        assert_eq!(bytes.len(), 4);
        let decoded: ClientMessage = bincode::deserialize(&bytes).unwrap();
        assert_eq!(msg, decoded);
    }

    #[test]
    fn warp_to_position_command_wire_format_index_vierzehn() {
        // v0.1.6.29 (Prompt 6.8d): Anhängeregel — `WarpToPositionCommand`
        // ist Varianten-Index 14 (nach WarpToCommand=11 …
        // CancelWarpCommand=13); Payload = 3 × f64 (24 Bytes
        // little-endian) + f64 (8 Bytes). v0.1.6.59 (Prompt 6.59):
        // `instant` (bool, 1 Byte) wird dahinter ANGEHÄNGT:
        // 4 + 24 + 8 + 1 = 37 Bytes.
        let msg = ClientMessage::WarpToPositionCommand {
            position_m_f64: [1.0, -2.5, 3.0e6],
            range_m: 10_000.0,
            instant: true,
        };
        let bytes = bincode::serialize(&msg).unwrap();
        assert_eq!(&bytes[0..4], &14u32.to_le_bytes()); // Varianten-Index 14
        assert_eq!(&bytes[4..12], &1.0f64.to_le_bytes());
        assert_eq!(&bytes[12..20], &(-2.5f64).to_le_bytes());
        assert_eq!(&bytes[20..28], &3.0e6f64.to_le_bytes());
        assert_eq!(&bytes[28..36], &10_000.0f64.to_le_bytes());
        assert_eq!(&bytes[36..37], &[1u8]); // instant = true
        assert_eq!(bytes.len(), 37);
        let decoded: ClientMessage = bincode::deserialize(&bytes)
            .expect("WarpToPositionCommand muss symmetrisch dekodieren");
        assert_eq!(msg, decoded);
        // v0.1.6.59: `instant = false` rundet symmetrisch (0-Byte).
        let msg_off = ClientMessage::WarpToPositionCommand {
            position_m_f64: [1.0, -2.5, 3.0e6],
            range_m: 10_000.0,
            instant: false,
        };
        let bytes_off = bincode::serialize(&msg_off).unwrap();
        assert_eq!(&bytes_off[36..37], &[0u8]);
        assert_eq!(bytes_off.len(), 37);
        let decoded_off: ClientMessage = bincode::deserialize(&bytes_off)
            .expect("WarpToPositionCommand muss symmetrisch dekodieren");
        assert_eq!(msg_off, decoded_off);
    }

    #[test]
    fn warp_telemetry_wire_format_index_sieben() {
        let msg = ServerMessage::WarpTelemetry {
            phase: WarpTelemetryPhase::Cruising,
            speed_mps: 1.0,
            remaining_m: 2.0,
            progress: 0.5,
        };
        let bytes = bincode::serialize(&msg).unwrap();
        assert_eq!(&bytes[0..4], &7u32.to_le_bytes());
        let decoded: ServerMessage = bincode::deserialize(&bytes).unwrap();
        assert_eq!(msg, decoded);
    }
}
