//! Gemeinsame Protokoll-Konstanten für das RageSpace-Wire-Protokoll.
//!
//! [`PROTOCOL_ID`] identifiziert Spiel/Protokoll-Version im
//! Verbindungs-Handshake von renet/netcode (Transport-Layer). Server und
//! Client müssen denselben Wert verwenden, sonst verweigert der
//! Transport die Verbindung.
//!
//! v0.5.3 (Prompt 5.4): Modding ist bewusst datengetrieben umgesetzt
//! (RON-Overlays über `GameCatalog::load_from_dir_with_mods` auf
//! Server-/Client-Seite + optionale `.pck`-Packs im Godot-Client) und
//! ändert das Wire-Format **nicht** — `PROTOCOL_ID` bleibt `1`. Ein
//! etwaiger `ServerMessage::ServerInfo` (Mod-Liste direkt im Handshake,
//! statt beiderseitigem Laden derselben Repo-`mods/`) ist als bewusste
//! Follow-up-Aufgabe dokumentiert (VERSION.md/ROADMAP.md, Prompt 5.5+);
//! seine Einführung würde eine Erhöhung von `PROTOCOL_ID` erfordern.
//!
//! v0.1.6.6 (Prompt 6.4a): `ServerMessage::WorldSnapshot` erhält das
//! Feld `grid_id` (objekt-abgeleitete AOI-Basis; Grid-Zuordnung pro
//! Empfänger) — das Wire-Format ändert sich, `PROTOCOL_ID` steigt von
//! 1 auf 2.
//!
//! v0.1.6.26 (Prompt 6.8): Server-authoritativer 4-Phasen-Warp mit neuen
//! Client-/Server-Nachrichten (`WarpToCommand`, `AlignToCommand`,
//! `CancelWarpCommand`, `WarpTelemetry`) — `PROTOCOL_ID` steigt von
//! 2 auf 3.
//!
//! v0.1.6.29 (Prompt 6.8d): `WarpToCommand` erhält das Feld `range_m`
//! (Ankunfts-Distanz) und `WarpToPositionCommand` (Index 14, Bookmark-
//! Warp zu einer reinen Welt-Position) hängt an — `PROTOCOL_ID` steigt
//! von 3 auf 4.
//!
//! v0.1.6.36 (Prompt 6.8i): `ShipSnapshot`/`AsteroidSnapshot`/`WreckSnapshot`
//! tragen die Position als `position_m_f64: [f64; 3]` (absolute Welt-
//! koordinaten, f64 — nicht mehr `Vec3`/f32); `PROTOCOL_ID` steigt von
//! 4 auf 5.
//!
//! v0.1.6.51 (Roadmap 6.9b): `ShipSnapshot` erhält das Feld
//! `cloak_remaining_ms: u32` (Rest-Gate-Cloak-Zeit, gesättigt bei
//! `u32::MAX`) — das Wire-Format ändert sich, `PROTOCOL_ID` steigt von
//! 5 auf 6.
//!
//! v0.1.6.59 (Prompt 6.59): `WarpToCommand` und `WarpToPositionCommand`
//! erhalten das Feld `instant` (Sofort-Sprung statt Timed-Flug, per
//! Kommando — Doppelklick im Übersichtspanel) — das Wire-Format ändert
//! sich, `PROTOCOL_ID` steigt von 6 auf 7.
//!
//! v0.1.6.60 (Prompt 6.60): `AlignToCommand` erhält das Feld `approach`
//! (sichtbarer Anflug zum Ziel statt reiner Peilung — Doppelklick +
//! RMB „Anfliegen") — das Wire-Format ändert sich, `PROTOCOL_ID`
//! steigt von 7 auf 8. Warum ein Bump nötig ist, obwohl nur ein
//! ANHÄNGEFELD an einer BESTEHENDEN Variante hängt: bincode liest die
//! Payload von Variante 12 ohne Längen-/Default-Angabe sequenziell —
//! ein alter Peer würde beim fehlenden `approach`-Byte die folgenden
//! Nachrichten VERSCHLEBT (stiller Defekt statt Handshake-Fehler).
//!
//! v0.1.6.61 (Prompt 6.61): `TargetRef` erhält die dritte Variante
//! `Position([f64; 3])` (absolute Welt-Meter) — Anflug-Ziel des
//! Weltraum-Doppelklicks (Leerraum in Cursor-Richtung; Asteroiden/
//! Wracks als Positionen, da dynamische Space-Objects keine auflösbare
//! Object-/Entity-ID haben). Das Wire-Format ändert sich (eine neue
//! bincode-Variante, die ein alter Peer nicht dekodieren kann),
//! `PROTOCOL_ID` steigt von 8 auf 9.

/// Eindeutige Protokoll-ID für den renet/netcode-Transport-Layer.
///
/// Wird vom Dedicated Server (`ServerConfig.protocol_id`) und später vom
/// Client (`ClientAuthentication`) verwendet. Bei inkompatiblen
/// Änderungen am Handshake oder Wire-Format muss dieser Wert erhöht
/// werden – alte Clients können sich dann nicht mit neuen Servern
/// verbinden (gewollt).
pub const PROTOCOL_ID: u64 = 9;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protocol_id_aendert_sich_nur_bewusst() {
        // Change-Detector: Fällt dieser Test fehl, wurde PROTOCOL_ID
        // ohne Dokumentation geändert – Server-/Client-Auswirkung prüfen
        // und in der VERSION.md begründen.
        // v0.1.6.6 (Prompt 6.4a): 1 -> 2, weil `WorldSnapshot` das
        // Feld `grid_id` erhält (objekt-abgeleitete AOI-Basis).
        // v0.1.6.26 (Prompt 6.8): 2 -> 3, weil Warp-Kommandos/Telemetrie
        // (WarpToCommand/AlignToCommand/CancelWarpCommand/WarpTelemetry)
        // das Wire-Format erweitern.
        // v0.1.6.29 (Prompt 6.8d): 3 -> 4, weil `WarpToCommand` das Feld
        // `range_m` erhält und `WarpToPositionCommand` (Index 14,
        // Bookmark-Warp) anhängt.
        // v0.1.6.36 (Prompt 6.8i): 4 -> 5, weil die Snapshot-Positionen
        // `position_m_f64: [f64; 3]` werden (absolute Weltkoordinaten).
        // v0.1.6.51 (Roadmap 6.9b): 5 -> 6, weil `ShipSnapshot` das Feld
        // `cloak_remaining_ms: u32` erhält (Rest-Gate-Cloak-Zeit).
        // v0.1.6.59 (Prompt 6.59): 6 -> 7, weil `WarpToCommand` und
        // `WarpToPositionCommand` das Feld `instant` erhalten
        // (Sofort-Sprung per Kommando).
        // v0.1.6.60 (Prompt 6.60): 7 -> 8, weil `AlignToCommand` das Feld
        // `approach` erhält (sichtbarer Anflug).
        // v0.1.6.61 (Prompt 6.61): 8 -> 9, weil `TargetRef` die Variante
        // `Position([f64; 3])` erhält (Leerraum-Anflug / Asteroiden- &
        // Wrack-Anflug per Position).
        assert_eq!(PROTOCOL_ID, 9);
    }
}
