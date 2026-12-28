//! Deterministischer Streu-Seed der Warp-Runtime: SplitMix64-PRNG,
//! FNV-1a-64-String-Hash, Ziel-Seed und die Dropout-Streuung (inklusive
//! Exklusions-Clamp via `clamp_outside_exclusion`).
//!
//! Rein mechanisch aus `warp_runtime.rs` ausgegliedert (Refactoring vor
//! 6.8c, kein Verhaltenswechsel); die oeffentliche API bleibt ueber die
//! Re-Exports in `crate::warp_runtime` identisch.

use glam::DVec3;
use ragespace_shared::space::{clamp_outside_exclusion, TargetRef};

/// Deterministischer PRNG (SplitMix64) ohne externe Abhaengigkeit.
///
/// NICHT kryptografisch — bewusst stabil und reproduzierbar ueber Versionen
/// und Plattformen hinweg (SipHash ist es nicht semver-stabil, `rand` ist
/// nicht deterministisch).
#[derive(Debug, Clone)]
pub struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    /// Erzeugt einen Generator mit dem Start-`seed`.
    pub fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// Naechster 64-Bit-Wert (SplitMix64-Mix, wrapping-Arithmetik).
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }

    /// Naechster f64 in `[0, 1)` (oberer 53 Bit, wie beim `rand`-Koenigsweg).
    pub fn next_f64(&mut self) -> f64 {
        let mantisse = self.next_u64() >> 11;
        (mantisse as f64) / ((1u64 << 53) as f64)
    }
}

/// FNV-1a-64 String-Hash (deterministisch, ohne `rand`/SipHash).
///
/// NICHT kryptografisch — bewusst stabil ueber Versionen hinweg. Basis fuer
/// den deterministischen Streu-Seed.
pub fn fnv1a64(bytes: &[u8]) -> u64 {
    const OFFSET: u64 = 0xcbf29ce484222325;
    const PRIME: u64 = 0x100000001b3;
    let mut hash = OFFSET;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(PRIME);
    }
    hash
}

/// Deterministischer Streu-Seed fuer ein [`TargetRef`].
///
/// Gleiche Ziel-Referenz ergibt denselben Seed (reproduzierbar ueber
/// Lade-grenzen und Plattformen hinweg).
pub fn target_seed(target: &TargetRef) -> u64 {
    let key = match target {
        TargetRef::Object(name) => format!("obj:{name}"),
        TargetRef::Entity(id) => format!("ent:{id}"),
    };
    fnv1a64(key.as_bytes())
}

/// Radius der deterministischen Dropout-Streu-Kugel um das Ziel (Meter).
///
/// Beim Uebergang aus [`ragespace_shared::warp::WarpPhase::Done`] nach
/// Dropout wird das Schiff via [`target_seed`] + [`SplitMix64`] (bewusst
/// ohne `rand`) deterministisch in dieser Kugel gestreut, damit Server und
/// Client denselben Austrittspunkt reproduzieren koennen.
pub const DROPOUT_SCATTER_RADIUS_M: f64 = 2_500.0;

/// Deterministischer Dropout-Streu-Punkt: gleichmaessig in einer Kugel vom
/// Radius [`DROPOUT_SCATTER_RADIUS_M`] um `target_position_m`, danach aus der
/// Exklusions-Sphaere (`exclusion_radius_m`, siehe [`clamp_outside_exclusion`])
/// herausgeschoben.
///
/// Reine Funktion von (Seed, Ziel-Position, Exklusions-Radius) — kein `rand`,
/// reproduzierbar ueber Server/Client und Lade-Grenzen hinweg.
pub fn dropout_position(seed: u64, target_position_m: DVec3, exclusion_radius_m: f64) -> DVec3 {
    let mut rng = SplitMix64::new(seed);
    // Gleichmaessige Richtung auf der Einheitskugel: z ~ U[-1, 1], phi ~ U[0, 2pi).
    let z = 2.0 * rng.next_f64() - 1.0;
    let phi = std::f64::consts::TAU * rng.next_f64();
    // Gleichmaessig im Volumen: r = R * cbrt(u).
    let radius_m = DROPOUT_SCATTER_RADIUS_M * rng.next_f64().cbrt();
    let sin_theta = (1.0 - z * z).max(0.0).sqrt();
    let dir = DVec3::new(sin_theta * phi.cos(), sin_theta * phi.sin(), z);
    let raw = target_position_m + dir * radius_m;
    clamp_outside_exclusion(raw, target_position_m, exclusion_radius_m)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splitmix64_ist_deterministisch() {
        let mut a = SplitMix64::new(42);
        let mut b = SplitMix64::new(42);
        for _ in 0..1000 {
            assert_eq!(a.next_u64(), b.next_u64());
        }
        // Verschiedene Seeds erzeugen verschiedene Erstwerte (Sanity).
        let c = SplitMix64::new(0).next_u64();
        let d = SplitMix64::new(1).next_u64();
        assert_ne!(c, d);
    }

    #[test]
    fn splitmix64_next_f64_ist_in_null_eins() {
        let mut g = SplitMix64::new(7);
        for _ in 0..10_000 {
            let v = g.next_f64();
            assert!((0.0..1.0).contains(&v), "Wert ausserhalb [0,1): {v}");
        }
    }

    #[test]
    fn fnv1a64_kanonvektoren() {
        // Offizielle FNV-1a-64-Kanonvektoren.
        assert_eq!(fnv1a64(b""), 0xcbf29ce484222325);
        assert_eq!(fnv1a64(b"a"), 0xaf63dc4c8601ec8c);
        assert_eq!(fnv1a64(b"foobar"), 0x85944171f73967e8);
    }

    #[test]
    fn target_seed_ist_deterministisch_und_unterschiedlich() {
        let t1 = TargetRef::Object("Station Omega".into());
        let t2 = TargetRef::Object("Station Omega".into());
        let t3 = TargetRef::Object("Station Alpha".into());
        let e1 = TargetRef::Entity(99);
        assert_eq!(target_seed(&t1), target_seed(&t2));
        assert_ne!(target_seed(&t1), target_seed(&t3));
        assert_ne!(target_seed(&t1), target_seed(&e1));
    }

    #[test]
    fn dropout_position_ist_deterministisch() {
        let ziel = DVec3::new(1.0, 2.0, 3.0);
        let p1 = dropout_position(123, ziel, 0.0);
        assert_eq!(
            p1,
            dropout_position(123, ziel, 0.0),
            "gleicher Seed -> gleicher Punkt"
        );
        assert_ne!(
            p1,
            dropout_position(124, ziel, 0.0),
            "andere Seeds -> anderer Punkt"
        );
        assert!(
            (p1 - ziel).length() <= DROPOUT_SCATTER_RADIUS_M + 1e-6,
            "Punkt muss in der Streu-Kugel liegen"
        );
    }

    #[test]
    fn dropout_position_respektiert_exklusion() {
        let ziel = DVec3::ZERO;
        for seed in 0..100 {
            let p = dropout_position(seed, ziel, 1_000.0);
            assert!(
                (p - ziel).length() >= 1_000.0 - 1e-6,
                "Seed {seed} liegt in der Exklusions-Sphaere"
            );
        }
    }
}
