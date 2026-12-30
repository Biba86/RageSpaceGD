//! Cloak-/Weapon-Timer-Primitive (v0.1.6.51, Roadmap 6.9b).
//!
//! Rein mechanisch ausgegliedert aus `combat.rs` (Prompt v0.1.6.54,
//! Phase 3 — Muster analog `warp_runtime/`): kein Verhaltenswechsel.
//! Wanduhr + gesättigte Restzeit; genutzt von state/weapons/snapshots/stargate.

/// v0.1.6.51 (Roadmap 6.9b): Gate-Cloak-Dauer nach einem Sprungtor-Sprung
/// in Millisekunden (EVE-Jump-Installation: 60 s absolute Invulnerability
/// + Unsichtbarkeit; Ende früher bei eigenem Waffenfeuer).
pub(super) const GATE_CLOAK_MS: u64 = 60_000;

/// v0.1.6.51 (Roadmap 6.9b): Weapon-Timer / Sprungtor-Sperre nach eigenem
/// PvP-Feuer in Millisekunden (EVE: 60 s; wird pro Schiffstreffer erneuert,
/// Bergbau/NPC-Treffer setzen ihn nicht).
pub(super) const WEAPON_TIMER_MS: u64 = 60_000;

/// v0.1.6.51 (Roadmap 6.9b): Wanduhr in Epochen-ms — gleiches Muster wie
/// `crate::persistence` (`SystemTime`/`UNIX_EPOCH`, `map_or(0, …)` statt
/// `expect`). WHY `0`: eine Uhr vor 1970 ist unmöglich; `0` bedeutet „sehr
/// weit in der Vergangenheit" => Cloak/Weapon-Timer werden als abgelaufen
/// gewertet (sichere Seite: keine Invulnerability-/Sperre durch kaputte Uhr).
pub(super) fn epoch_ms_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// v0.1.6.51 (Roadmap 6.9b): Rest-Cloak-Zeit in ms, gesättigt bei
/// `u32::MAX` (das Wire-Feld ist `u32`; Sättigung statt Wraparound —
/// ROADMAP-Restriktion). `0` = nicht gecloakt / abgelaufen.
pub(super) fn cloak_remaining_ms_u32(cloak_until_ms: u64) -> u32 {
    u32::try_from(cloak_until_ms.saturating_sub(epoch_ms_now())).unwrap_or(u32::MAX)
}
