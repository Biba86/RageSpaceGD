//! # ragespace_shared
//
//! Gemeinsame Basis-Crate für RageSpace: Sie definiert den "Vertrag" zwischen
//! dem Dedicated Server (`ragespace_server`) und dem Client
//! (`ragespace_client` bzw. später die Godot-GDExtension).
//
//! ## Inhalt (v0.4.1)
//
//! - [`messages`]: serialisierbare Netzwerk-Nachrichten ([`ClientMessage`],
//!   [`ServerMessage`]), codiert mit `bincode` über `serde`; v0.2.2:
//!   [`EntityId`]/[`ShipSnapshot`] und [`ServerMessage::WorldSnapshot`].
//! - [`codec`]: zentrale [`encode`]/[`decode`]-Helfer für das binäre
//!   Wire-Format – beide Seiten nutzen dieselben Funktionen.
//! - [`protocol`]: [`PROTOCOL_ID`] – gemeinsame Verbindungs-ID für den
//!   renet/netcode-Transport (Server und Client müssen identisch sein).
//! - [`templates`] (Schritt 2.1): statische Spieldaten-Vorlagen
//!   ([`ShipTemplate`], [`ModuleTemplate`]) und ihr [`GameCatalog`]; die
//!   Vorlagen liegen als menschenlesbare RON-Dateien unter `assets_data/`
//!   (Beispiele: `assets_data/ships/frigate_01.ron`,
//!   `assets_data/modules/laser_01.ron`). v0.5.0 (Prompt 5.1): zusätzlich
//!   [`StarSystemTemplate`] mit [`ZoneTemplate`]/[`ZoneKind`] und
//!   [`StargateTemplate`] (`assets_data/systems/*.ron`), verwaltet in
//!   [`GameCatalog::systems`] und beim Laden fail-fast validiert.
//!   v0.5.2 (Prompt 5.3): [`EconomyConfig`] (`assets_data/economy.ron`)
//!   mit Broker-Gebühr, Umsatzsteuer und Startguthaben.
//!   v0.5.3 (Prompt 5.4): [`ModManifest`] (`mods/<ordner>/mod.ron`) und
//!   [`GameCatalog::load_from_dir_with_mods`] overlayt aktivierte Mods auf
//!   den Basiskatalog (Registry: [`GameCatalog::loaded_mods`]).
//!   v0.1.6.1 (Prompt 6.0c.2): [`StarSystemTemplate::space_objects`]
//!   (Weltobjekte je System) wird beim Laden fail-fast validiert
//!   ([`GameCatalog::validate_space_objects`]).
//! - [`locales`] (Prompt 5.6, v0.1.5.5): Lokalisierungstabellen der UI
//!   (`assets_data/locales/de.json` + `en.json`, flache JSON-Objekte) als
//!   [`LocaleCatalog`]; `mods/<mod_id>/locales/<lang>.json` werden mit
//!   denselben Mod-Regeln wie [`GameCatalog`] überlagert
//!   (`(load_order, id)`, letzter gewinnt pro Schlüssel) und pro Schlüssel
//!   auf Deutsch zurückgefallen ([`LocaleCatalog::get`],
//!   [`LocaleCatalog::effective_table`]).
//! - [`physics`] (Schritt 2.2): deterministische 6-DOF-Flugphysik auf
//!   Basis von `glam` (`Vec3`/`Quat`) — [`ShipPhysicsState`],
//!   [`step_ship_physics`] und der Steuer-Input [`FlightInput`];
//!   die Koordinatensystem-Regeln stehen in der Modul-Doku.
//! - [`fitting`] (Prompt 4.1): Fitting-Logik — [`ShipFitting`],
//!   [`FittingError`], [`EffectiveShipStats`] und die reine,
//!   deterministische [`validate_fitting`] (Slot-Grenzen/-Typen,
//!   Powergrid, CPU, Capacitor inkl. Effective-Masse); die strikte
//!   Validierung läuft serverautoritär.
//! - [`combat`] (Prompt 4.2): Kampfschaden — [`ShipCombatState`],
//!   [`DamageOutcome`] und die reine, deterministische [`apply_damage`]
//!   (Schadens-Kaskade Schild -> Panzerung -> Rumpf mit Clamping
//!   `>= 0`); die serverseitige `CombatWorld` nutzt sie als einzige
//!   Damage-Autorität.
//! - [`space`] (Stufe 6, Prompt 6.0a, v0.1.5.8): Welt-Modell-Typen in
//!   `f64`-Metern — [`SpaceObject`] (Himmelskörper/Landmarks mit
//!   [`SpaceObjectKind`]), [`GridAnchorMode`] (Centered/Surface),
//!   [`TargetRef`], die Exklusions-Geometrie [`clamp_outside_exclusion`]
//!   und die Fail-fast-Validierung [`validate_space`]; dazu die
//!   Einheiten-Konstanten [`AU_M`], [`DEFAULT_GRID_RADIUS_M`],
//!   [`MIN_WARP_DISTANCE_M`] und [`DEEP_SPACE_GRID_RADIUS_M`].
//! - [`collision`] (v0.1.6.47, Roadmap 6.8s): Kollision Schiff ↔
//!   Welt-Objekt als reine `f64`-Meter-Mathematik —
//!   [`resolve_ship_collisions`] (Kugel-Überlappung gegen die
//!   [`SpaceObject`]-Standoff-Radien, Push-out über
//!   [`clamp_outside_exclusion`], Tangential-Slide, Schaden
//!   proportional zur Anpress-Geschwindigkeit) + [`CollisionEvent`].
//! - [`warp`] (Stufe 6, Prompt 6.0b, v0.1.5.9): EVE-Warp-Mathematik als
//!   reines `f64`-Modul — [`WarpProfile`], [`WarpPlan::new`] (Regime-
//!   Entscheidung plus 1D-`v_peak_mps`-Solver für Kurzstrecken) und
//!   [`WarpPlan::sample`] mit [`WarpSample`]/[`WarpPhase`]; Decel-Invariante
//!   `v = k_decel_per_s·r` bis zum Austrittsradius, Ablehnung unterhalb
//!   [`MIN_WARP_DISTANCE_M`] über [`WarpPlanError::DistanceBelowMin`].
//! - [`grid`] (Stufe 6, Prompt 6.4a, v0.1.6.6): objekt-abgeleitete
//!   Grid-Zuordnung — [`resolve_grid`] (nächster
//!   [`SpaceObject`]-Anker mit `grid_radius_m > 0` gewinnt, Gleichstand
//!   lexikographisch) mit [`GridAssignment`], Hysterese-Puffer
//!   [`GRID_HYSTERESIS_M`] gegen Grenz-Flapping und DeepSpace-Fallback
//!   [`DEEP_SPACE_GRID_ID`]; reine `f64`-Meter-Mathematik.
//!
//! Server und Client müssen exakt dieselben Typen (und dieselbe
//! Crate-Version) verwenden, damit Serialisierung und Deserialisierung
//! symmetrisch bleiben.

pub mod codec;
pub mod collision;
pub mod combat;
pub mod fitting;
pub mod grid;
pub mod locales;
pub mod messages;
pub mod physics;
pub mod protocol;
pub mod space;
pub mod templates;
pub mod warp;

pub use codec::{decode, encode};
pub use collision::{resolve_ship_collisions, CollisionEvent};
pub use combat::{apply_damage, DamageOutcome, ShipCombatState};
pub use fitting::{validate_fitting, EffectiveShipStats, FittingError, ShipFitting};
pub use grid::{resolve_grid, GridAssignment, DEEP_SPACE_GRID_ID, GRID_HYSTERESIS_M};
pub use locales::{LocaleCatalog, LocaleError, DEFAULT_LANGUAGE, SUPPORTED_LANGUAGES};
pub use messages::{
    AsteroidSnapshot, ClientMessage, EntityId, ServerMessage, ShipSnapshot, WarpTelemetryPhase,
    WreckSnapshot,
};
pub use physics::{
    step_ship_physics, CruiseController, CruisePhase, FlightInput, ShipPhysicsState,
};
pub use protocol::PROTOCOL_ID;
pub use space::{
    au_to_meters, clamp_outside_exclusion, meters_to_au, validate_space, GridAnchorMode,
    SpaceObject, SpaceObjectKind, TargetRef, AU_M, DEEP_SPACE_GRID_RADIUS_M, DEFAULT_GRID_RADIUS_M,
    MIN_WARP_DISTANCE_M,
};
pub use templates::{
    EconomyConfig, GameCatalog, ModManifest, ModuleKind, ModuleTemplate, ShipSlots, ShipTemplate,
    SlotType, StarSystemTemplate, StargateTemplate, TemplateError, ZoneKind, ZoneTemplate,
};
pub use warp::{
    WarpPhase, WarpPlan, WarpPlanError, WarpProfile, WarpSample, DEFAULT_MIN_EXIT_RADIUS_M,
    FULL_SPEED_FRACTION, MAX_WARP_DROPOUT_MPS,
};
