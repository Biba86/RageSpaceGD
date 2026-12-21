//! # ragespace_shared
//!
//! Gemeinsame Basis-Crate für RageSpace: Sie definiert den "Vertrag" zwischen
//! dem Dedicated Server (`ragespace_server`) und dem Client
//! (`ragespace_client` bzw. später die Godot-GDExtension).
//!
//! ## Inhalt (v0.1.1)
//!
//! - [`messages`]: serialisierbare Netzwerk-Nachrichten ([`ClientMessage`],
//!   [`ServerMessage`]), codiert mit `bincode` über `serde`.
//! - [`codec`]: zentrale [`encode`]/[`decode`]-Helfer für das binäre
//!   Wire-Format – beide Seiten nutzen dieselben Funktionen.
//! - [`protocol`]: [`PROTOCOL_ID`] – gemeinsame Verbindungs-ID für den
//!   renet/netcode-Transport (Server und Client müssen identisch sein).
//!
//! Server und Client müssen exakt dieselben Typen (und dieselbe
//! Crate-Version) verwenden, damit Serialisierung und Deserialisierung
//! symmetrisch bleiben.

pub mod codec;
pub mod messages;
pub mod protocol;

pub use codec::{decode, encode};
pub use messages::{ClientMessage, ServerMessage};
pub use protocol::PROTOCOL_ID;