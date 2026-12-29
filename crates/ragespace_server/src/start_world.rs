//! Startwelt-Landmarken für Motion Cues (v0.1.6.40, Roadmap 6.8m).
//!
//! Seit 6.8i ist die Szene schiff-zentriert (Floating Origin): das
//! eigene Schiff steht fest am Szenen-Ursprung, die Starfield-Schale
//! klebt im selben Frame (6.8l) und die Startwelt ist seit 6.6h leer —
//! beim Fliegen gibt es damit visuell keinen einzigen Bezugspunkt, der
//! vorbeizieht. Dieses Modul liefert die Positionen für ein
//! **Landmarken-Feld**: wenige Asteroiden in Reichweite, deren
//! relativierte Snapshot-Positionen (6.8i) beim Flug sichtbar an
//! einem vorbeiströmen und so das Bewegungsempfinden tragen.
//!
//! # Layout (deterministisch, ohne RNG)
//! Zwei Kugelschalen um den Nullort, jeweils [`START_LANDMARK_SHELL_SIZE`]
//! Punkte in Gold-Winkel-Spiralen-Verteilung (3D — die alte 500-m-Ring-
//! Platzhalterwelt lag ausschließlich in der XZ-Ebene):
//!
//! - **Nahe Schale:** [`START_LANDMARK_NEAR_RADIUS_M`] (800 m) — bei
//!   Sublight-Tempi (~250 m/s) in wenigen Sekunden vorbeigezogen,
//!   sofortig sichtbarer Motion-Cue ab dem Start.
//! - **Ferne Schale:** [`START_LANDMARK_FAR_RADIUS_M`] (3 km), gegen-
//!   cadert (Phasen-Versatz) — länger anhaltende Parallaxe-Referenz.
//!
//! # AOI-Kopplung (WHY die Radien begrenzt sind)
//! Der Nullort liegt in keinem Anker-Grid (nächster Anker ~11,9 Mrd. m
//! entfernt, `grid_state`-Test) — Schiff und Landmarken fallen beide im
//! **DeepSpace-Grid** zusammen und sind nur bis
//! [`DEEP_SPACE_GRID_RADIUS_M`](ragespace_shared::DEEP_SPACE_GRID_RADIUS_M)
//! (50 km) gegenseitig sichtbar. Beide Schalen liegen weit darunter;
//! größere Radien würden die Landmarken für das eigene Schiff
//! unsichtbar machen.
//!
//! Die Trefferpunkte kommen aus [`crate::combat::DEFAULT_ASTEROID_HP`]
//! (wie im alten Platzhalterfeld — bergbar), das Spawnen selbst macht
//! [`crate::combat::CombatWorld::with_start_landmarks`].

use glam::Vec3;

/// Anzahl der Landmarken-Asteroiden im Startfeld (2 Schalen zu
/// [`START_LANDMARK_SHELL_SIZE`]).
pub const START_LANDMARK_COUNT: usize = 12;

/// Punkte pro Schale (Gold-Winkel-Spirale).
pub const START_LANDMARK_SHELL_SIZE: usize = 6;

/// Radius der nahen Schale um den Nullort (m) — sofortiger Motion-Cue.
pub const START_LANDMARK_NEAR_RADIUS_M: f32 = 800.0;

/// Radius der fernen Schale um den Nullort (m) — langsame Parallaxe.
pub const START_LANDMARK_FAR_RADIUS_M: f32 = 3_000.0;

/// Gold-Winkel (rad) = π·(3 − √5) ≈ 2,39996 — gleichmäßige 3D-
/// Verteilung ohne RNG (Vergleichswinkel pro Punkt; Determinismus wie
/// das 500-m-Platzhalterfeld in [`crate::combat`]). Literal statt
/// Formel: `f32::sqrt` ist in `const` Kontexten nicht aufrufbar.
const GOLDEN_ANGLE_RAD: f32 = 2.399_963_2;

/// `count` Punkte gleichmäßig auf einer Kugelschale um den Nullort
/// (Gold-Winkel-Spirale: `y` linear von +1 nach −1, Azimut pro Punkt
/// um [`GOLDEN_ANGLE_RAD`] weiter, `phase_rad` cadert die Schale gegen
/// die andere). Deterministisch; die Punkt-Länge ist exakt `radius`.
fn shell_positions(count: usize, radius: f32, phase_rad: f32) -> Vec<Vec3> {
    let n = count.max(1) as f32;
    (0..count)
        .map(|index| {
            let y = 1.0 - 2.0 * (index as f32 + 0.5) / n;
            let r_xz = (1.0 - y * y).max(0.0).sqrt();
            let theta = GOLDEN_ANGLE_RAD * index as f32 + phase_rad;
            Vec3::new(
                radius * r_xz * theta.cos(),
                radius * y,
                radius * r_xz * theta.sin(),
            )
        })
        .collect()
}

/// Deterministische Landmarken-Positionen (nahe Schale zuerst, dann
/// die ferne) — Speise für
/// [`crate::combat::CombatWorld::with_start_landmarks`].
#[must_use]
pub fn landmark_positions() -> Vec<Vec3> {
    let mut positions =
        shell_positions(START_LANDMARK_SHELL_SIZE, START_LANDMARK_NEAR_RADIUS_M, 0.0);
    positions.extend(shell_positions(
        START_LANDMARK_SHELL_SIZE,
        START_LANDMARK_FAR_RADIUS_M,
        GOLDEN_ANGLE_RAD,
    ));
    positions
}

#[cfg(test)]
mod tests {
    use super::*;
    use ragespace_shared::DEEP_SPACE_GRID_RADIUS_M;

    #[test]
    fn landmarken_sind_deterministisch_und_in_der_anzahl() {
        let first = landmark_positions();
        let second = landmark_positions();
        assert_eq!(first.len(), START_LANDMARK_COUNT);
        assert_eq!(first, second);
        assert_eq!(first.len(), START_LANDMARK_SHELL_SIZE * 2);
    }

    #[test]
    fn landmarken_liegen_auf_ihrer_schale_und_sind_3d_verteilt() {
        let positions = landmark_positions();
        let near = &positions[..START_LANDMARK_SHELL_SIZE];
        let far = &positions[START_LANDMARK_SHELL_SIZE..];
        for (index, position) in near.iter().enumerate() {
            let length = position.length();
            assert!(
                (length - START_LANDMARK_NEAR_RADIUS_M).abs() < 1e-2,
                "Punkt {index}: Länge {length} nicht auf der nahen Schale"
            );
        }
        for (index, position) in far.iter().enumerate() {
            let length = position.length();
            assert!(
                (length - START_LANDMARK_FAR_RADIUS_M).abs() < 1e-2,
                "Punkt {index}: Länge {length} nicht auf der fernen Schale"
            );
        }
        // 3D-Verteilung (die alte Ring-Welt lag komplett in der XZ-
        // Ebene): beide Schalen tragen Punkte mit y != 0.
        assert!(near.iter().any(|p| p.y.abs() > 1.0));
        assert!(far.iter().any(|p| p.y.abs() > 1.0));
    }

    #[test]
    fn landmarken_bleiben_im_deep_space_sichtbarkeitsradius() {
        // WHY: Nullort + Landmarken liegen im DeepSpace-Grid; dort gilt
        // als Sichtbarkeitsgrenze DEEP_SPACE_GRID_RADIUS_M (50 km) —
        // darüber wäre die Landmarke für das eigene Schiff unsichtbar.
        let limit = DEEP_SPACE_GRID_RADIUS_M as f32;
        for position in landmark_positions() {
            assert!(
                position.length() <= limit,
                "Landmarke {position:?} liegt außerhalb des DeepSpace-Radius"
            );
        }
    }
}
