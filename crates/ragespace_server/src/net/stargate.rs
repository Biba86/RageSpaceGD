//! Sprungtor-Dropout-Primitive: Drop-out-Distanz, deterministischer
//! 2-Sekunden-Bucket-Seed (`fnv1a64`/`SplitMix64`) und
//! `stargate_spawn_state` (ziel-Tor-orientierter Spawn nach einem
//! Sprung).
//!
//! Rein mechanisch ausgegliedert aus `net.rs` (Prompt v0.1.6.57 —
//! Muster analog `combat/`): kein Verhaltenswechsel, 1:1. Andere
//! Modul-Grenzen als `combat/stargate.rs` (Ziel-Auflösung dort).

use glam::{DVec3, Quat, Vec3};

use ragespace_shared::ShipPhysicsState;

use crate::warp_runtime::{fnv1a64, SplitMix64};
/// v0.1.6.50 (Roadmap 6.9a): Exakte Drop-out-Distanz eines Sprungtor-
/// Wechsels in Metern (f64-Weltkoordinaten). Nur die *Richtung* des
/// Drop-out-Punkts variiert deterministisch (pro 2-Sekunden-Bucket),
/// die Distanz zum **Ziel**-Tor ist fix.
pub(super) const STARGATE_DROPOUT_DISTANCE_M: f64 = 12_000.0;

/// v0.1.6.50 (Roadmap 6.9a): Deterministischer Seed für die Drop-out-
/// Richtung eines Sprungtor-Sprungs — FNV-1a-64 über `(entity_id,
/// gate_id, tick / 60)`. Der 2-Sekunden-Bucket (`tick / 60` bei 30 Hz)
/// hält die Richtung pro Bucket stabil, variiert aber über Schiffe und
/// Sprünge hinweg reproduzierbar (kein `rand`, keine Uhr-Zeit — rein
/// deterministisch über Server/Client und Lade-Grenzen).
fn stargate_dropout_seed(entity_id: u64, gate_id: &str, tick: u64) -> u64 {
    let mut bytes = Vec::with_capacity(16 + gate_id.len());
    bytes.extend_from_slice(&entity_id.to_le_bytes());
    bytes.extend_from_slice(gate_id.as_bytes());
    bytes.extend_from_slice(&(tick / 60).to_le_bytes());
    fnv1a64(&bytes)
}

/// v0.1.6.50 (Roadmap 6.9a): Spawn-Zustand eines Schiffes nach einem
/// Sprungtor-Wechsel — deterministisch am **Ziel**-Tor (Zwilling des
/// gesprungenen Tors), exakt [`STARGATE_DROPOUT_DISTANCE_M`] entfernt.
///
/// Die Richtung streut gleichmäßig über die **volle Kugel** (Seed aus
/// [`stargate_dropout_seed`]); die Schiffsnase (lokal `-Z`, siehe
/// [`ShipPhysicsState::rotation`] = `Quat::IDENTITY` → Bug zeigt `-Z`)
/// zeigt dabei direkt auf das Ziel-Tor, Geschwindigkeit und
/// Winkelgeschwindigkeit sind null. Reine Funktion von
/// `(entity_id, gate_id, tick, target_gate_pos_m)` — reproduzierbar,
/// kein `rand`.
pub(super) fn stargate_spawn_state(
    entity_id: u64,
    gate_id: &str,
    tick: u64,
    target_gate_pos_m: DVec3,
) -> ShipPhysicsState {
    let mut rng = SplitMix64::new(stargate_dropout_seed(entity_id, gate_id, tick));
    // Gleichmaessige Richtung auf der vollen Einheitskugel:
    // z ~ U[-1, 1], phi ~ U[0, 2pi) (Muster wie `ranged_dropout_position`).
    let z = 2.0 * rng.next_f64() - 1.0;
    let phi = std::f64::consts::TAU * rng.next_f64();
    let sin_theta = (1.0 - z * z).max(0.0).sqrt();
    let dir = DVec3::new(sin_theta * phi.cos(), sin_theta * phi.sin(), z);
    let position = target_gate_pos_m + dir * STARGATE_DROPOUT_DISTANCE_M;

    // Bug (lokal -Z) soll zum Ziel-Tor zeigen: Vorwärts-Vektor ist
    // `target - position`. Minimal-invasive Drehung von `-Z` auf den
    // Ziel-Vektor via Achse-Winkel (glam 0.29 hat kein `Quat::between`);
    // die Degenerationen (parallel/antiparallel) werden abgefangen, damit
    // nie ein NaN-/Null-Quaternion entsteht.
    let to_gate = (target_gate_pos_m - position).normalize().as_vec3();
    let forward = Vec3::NEG_Z;
    let cos = forward.dot(to_gate).clamp(-1.0, 1.0);
    let rotation = if cos > 0.999_9 {
        Quat::IDENTITY
    } else if cos < -0.999_9 {
        // Exakt entgegengesetzt: 180° um die Y-Achse (stabile Achse).
        Quat::from_axis_angle(Vec3::Y, std::f32::consts::PI)
    } else {
        Quat::from_axis_angle(forward.cross(to_gate).normalize(), cos.acos())
    };

    ShipPhysicsState {
        position,
        velocity: Vec3::ZERO,
        rotation,
        angular_velocity: Vec3::ZERO,
    }
}
