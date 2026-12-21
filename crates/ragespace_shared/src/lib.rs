//! # ragespace_shared
//
//! Gemeinsame Basis-Crate für RageSpace: Sie definiert den "Vertrag" zwischen
//! dem Dedicated Server (`ragespace_server`) und dem Client
//! (`ragespace_client` bzw. später die Godot-GDExtension).
//
//! ## Inhalt (v0.2.2)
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
//!   `assets_data/modules/laser_01.ron`).
//! - [`physics`] (Schritt 2.2): deterministische 6-DOF-Flugphysik auf
//!   Basis von `glam` (`Vec3`/`Quat`) — [`ShipPhysicsState`],
//!   [`step_ship_physics`] und der Steuer-Input [`FlightInput`];
//!   die Koordinatensystem-Regeln stehen in der Modul-Doku.
//
//! Server und Client müssen exakt dieselben Typen (und dieselbe
//! Crate-Version) verwenden, damit Serialisierung und Deserialisierung
//! symmetrisch bleiben.

pub mod codec;
pub mod messages;
pub mod physics;
pub mod protocol;
pub mod templates;

pub use codec::{decode, encode};
pub use messages::{ClientMessage, EntityId, ServerMessage, ShipSnapshot};
pub use physics::{step_ship_physics, FlightInput, ShipPhysicsState};
pub use protocol::PROTOCOL_ID;
pub use templates::{
    GameCatalog, ModuleTemplate, ShipSlots, ShipTemplate, SlotType, TemplateError,
};
