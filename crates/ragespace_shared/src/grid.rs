//! Objekt-abgeleitete Grid-Zuordnung (Stufe 6, Prompt 6.4a, v0.1.6.6).
//!
//! Weist Welt-Positionen ein **objekt-abgeleitetes Grid** zu: die Anker
//! sind [`SpaceObject`]-Objekte mit `grid_radius_m > 0` (Gürtel, Stationen,
//! Sprungtore, Planeten, Monde — Sterne sind ausgeschlossen), der
//! Fallback ist das DeepSpace-Grid [`DEEP_SPACE_GRID_ID`]. Reine
//! `f64`-Meter-Mathematik gemäß Zwei-Ebenen-Regel (Weltkoordinaten strikt
//! `f64`); die Konversion aus `f32` (Physik/Godot) erfolgt beim Aufrufer
//! per [`DVec3::from`] — explizite Floating-Origin-Transformation.
//!
//! ## Zuordnungsregeln (deterministisch)
//! 1. **Kandidaten**: alle Anker mit `grid_radius_m > 0`; gemessen wird
//!    die Distanz zu [`SpaceObject::grid_center_m`] (bei
//!    [`GridAnchorMode::Surface`] außerhalb des Kerns).
//! 2. **Eintritt**: in ein Grid kommt man bei `d <= grid_radius_m`;
//!    gewinnen tut der **nächste** Anker, Gleichstand geht lexikographisch
//!    über die Objekt-ID.
//! 3. **Hysterese**: ein bestehendes Grid wird gehalten, solange die
//!    Distanz zu seinem Anker höchstens `grid_radius_m +
//!    GRID_HYSTERESIS_M` beträgt — kein Flapping bei Oszillation an der
//!    Grid-Grenze.
//! 4. **Fallback**: kein Kandidat in Reichweite ⇒ [`DEEP_SPACE_GRID_ID`].
//!
//! Warp-/Sprungtor-Sprünge bleiben bis Prompt 6.8 zone-basiert (Dual
//! Track); nach einem expliziten Warp evaluiert die Hysterese die Anker
//! des neuen Systems aus der neuen Position neu (kein manueller Grid-Reset
//! nötig — das System liefert `crate::grid_state::GridState`).

use glam::DVec3;

use crate::space::SpaceObject;

/// ID des DeepSpace-Fallback-Grids (kein Katalog-Objekt; Sichtbarkeits-
/// radius siehe [`crate::space::DEEP_SPACE_GRID_RADIUS_M`]).
pub const DEEP_SPACE_GRID_ID: &str = "deepspace";

/// Hysterese-Puffer in Metern: ein gehaltenes Grid wird erst verlassen,
/// wenn die Distanz zu seinem Anker dessen `grid_radius_m` um diesen
/// Puffer überschreitet. Verhindert Flapping der Grid-Zuordnung bei
/// Oszillation an der Grid-Grenze.
pub const GRID_HYSTERESIS_M: f64 = 2_500.0;

/// Ergebnis eines [`resolve_grid`]-Aufrufs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GridAssignment {
    /// ID des zugewiesenen Grids — Objekt-ID des Ankers oder
    /// [`DEEP_SPACE_GRID_ID`] (DeepSpace-Fallback).
    pub grid_id: String,
    /// Anker-Objekt-ID des Grids; `None` im DeepSpace-Fallback.
    pub anchor_id: Option<String>,
}

/// Weist `pos_m` das nächste Objekt-Grid zu (hysterese-behaftet).
///
/// `current_grid` ist das Grid des Vor-Ticks (serverseitig aus
/// `crate::grid_state::GridState`): Solange sein Anker existiert und die
/// Distanz zu ihm höchstens `grid_radius_m + GRID_HYSTERESIS_M` beträgt,
/// wird dieses Grid **gehalten** (Hysterese). Sonst — inklusive
/// [`DEEP_SPACE_GRID_ID`] und unbekannter IDs — läuft eine frische
/// Auflösung: der nächste Kandidat mit `d <= grid_radius_m` gewinnt
/// (Gleichstand lexikographisch über die Objekt-ID), sonst DeepSpace.
///
/// `anchors` sollten nur die Objekte des relevanten Sternsystems enthalten
/// (z. B. nach [`SpaceObject::system_id`] gefiltert); Sterne passieren
/// mit `grid_radius_m == 0.0` und werden automatisch ausgeschlossen.
#[must_use]
pub fn resolve_grid(
    pos_m: DVec3,
    anchors: &[&SpaceObject],
    current_grid: Option<&str>,
) -> GridAssignment {
    // Hysterese: bestehendes Grid halten, solange der Anker noch existiert
    // (und ein echtes Grid trägt) und die Distanz den Puffer nicht
    // überschreitet. DeepSpace hat keinen Anker => frische Auflösung.
    if let Some(current_id) = current_grid.filter(|id| *id != DEEP_SPACE_GRID_ID) {
        if let Some(anchor) = anchors
            .iter()
            .copied()
            .find(|candidate| candidate.id == current_id && candidate.grid_radius_m > 0.0)
        {
            let distance = (pos_m - anchor.grid_center_m()).length();
            if distance <= anchor.grid_radius_m + GRID_HYSTERESIS_M {
                return GridAssignment {
                    grid_id: anchor.id.clone(),
                    anchor_id: Some(anchor.id.clone()),
                };
            }
        }
    }
    // Frische Auflösung: nächster Kandidat innerhalb des Grid-Radius
    // gewinnt; Gleichstand lexikographisch über die Objekt-ID.
    let mut best: Option<(f64, &SpaceObject)> = None;
    for anchor in anchors.iter().copied() {
        if anchor.grid_radius_m <= 0.0 {
            continue; // Sterne (und andere Nicht-Anker) sind ausgeschlossen.
        }
        let distance = (pos_m - anchor.grid_center_m()).length();
        if distance > anchor.grid_radius_m {
            continue; // Eintritt nur innerhalb des Grid-Radius.
        }
        let better = match best {
            None => true,
            Some((best_distance, best_anchor)) => {
                distance < best_distance
                    || (distance == best_distance && anchor.id < best_anchor.id)
            }
        };
        if better {
            best = Some((distance, anchor));
        }
    }
    match best {
        Some((_, anchor)) => GridAssignment {
            grid_id: anchor.id.clone(),
            anchor_id: Some(anchor.id.clone()),
        },
        None => GridAssignment {
            grid_id: DEEP_SPACE_GRID_ID.to_string(),
            anchor_id: None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::space::{GridAnchorMode, SpaceObjectKind};

    /// Test-Builder: Centered-Anker bei `position`, Grid-Radius
    /// `grid_radius_m` (0.0 = Stern-Semantik: kein Anker).
    fn anchor(id: &str, position: (f64, f64, f64), grid_radius_m: f64) -> SpaceObject {
        SpaceObject {
            id: id.to_string(),
            name: format!("Test-{id}"),
            system_id: "test_system".to_string(),
            position_m: [position.0, position.1, position.2],
            radius_m: 1_000.0,
            grid_radius_m,
            anchor_mode: GridAnchorMode::Centered,
            kind: SpaceObjectKind::AsteroidBelt {
                asteroid_count: 6,
                ore_focus: Vec::new(),
            },
        }
    }

    #[test]
    fn resolve_ohne_anker_ist_deep_space() {
        // Leere Anker-Liste: immer DeepSpace.
        let zuteilung = resolve_grid(DVec3::ZERO, &[], None);
        assert_eq!(zuteilung.grid_id, DEEP_SPACE_GRID_ID);
        assert_eq!(zuteilung.anchor_id, None);
        // Anker existiert, aber die Position liegt weit außerhalb.
        let guertel = anchor("guertel", (0.0, 0.0, 0.0), 25_000.0);
        let refs = [&guertel];
        let weit_entfernt = resolve_grid(DVec3::new(1.0e9, 0.0, 0.0), &refs, None);
        assert_eq!(weit_entfernt.grid_id, DEEP_SPACE_GRID_ID);
    }

    #[test]
    fn eintritt_genau_bei_grid_radius_und_darueber() {
        let guertel = anchor("guertel", (0.0, 0.0, 0.0), 25_000.0);
        let refs = [&guertel];
        // Exakt auf dem Radius (Grenze inklusiv): eingetreten.
        let am_rand = resolve_grid(DVec3::new(25_000.0, 0.0, 0.0), &refs, None);
        assert_eq!(am_rand.grid_id, "guertel");
        assert_eq!(am_rand.anchor_id.as_deref(), Some("guertel"));
        // Ein Meter darüber (ohne Hysterese-Kontext): DeepSpace.
        let draussen = resolve_grid(DVec3::new(25_001.0, 0.0, 0.0), &refs, None);
        assert_eq!(draussen.grid_id, DEEP_SPACE_GRID_ID);
    }

    #[test]
    fn hysterese_haelt_anker_grid_bei_oszillation() {
        let guertel = anchor("guertel", (0.0, 0.0, 0.0), 25_000.0);
        let refs = [&guertel];
        // Zwischen Radius und Radius + Puffer oszillierend: das Grid
        // bleibt dank Hysterese halten (kein Flapping).
        for distanz in [25_100.0, 27_400.0, 25_001.0, 27_500.0] {
            let gehalten = resolve_grid(DVec3::new(distanz, 0.0, 0.0), &refs, Some("guertel"));
            assert_eq!(
                gehalten.grid_id, "guertel",
                "Distanz {distanz} muss das Grid halten"
            );
        }
        // Knapp über dem Puffer (27_500 m): Austritt => DeepSpace.
        let verlassen = resolve_grid(DVec3::new(27_501.0, 0.0, 0.0), &refs, Some("guertel"));
        assert_eq!(verlassen.grid_id, DEEP_SPACE_GRID_ID);
    }

    #[test]
    fn gleichstand_gewinnt_lexikographisch() {
        // Zwei Anker exakt gleich weit entfernt: die lexikographisch
        // kleinere Objekt-ID gewinnt (deterministisch).
        let a = anchor("a_ring", (10_000.0, 0.0, 0.0), 25_000.0);
        let b = anchor("b_ring", (-10_000.0, 0.0, 0.0), 25_000.0);
        let refs = [&a, &b];
        let zuteilung = resolve_grid(DVec3::ZERO, &refs, None);
        assert_eq!(zuteilung.grid_id, "a_ring");
        // Umgekehrte Iterationsreihenfolge bestätigt die Regel.
        let refs_spiegel = [&b, &a];
        assert_eq!(
            resolve_grid(DVec3::ZERO, &refs_spiegel, None).grid_id,
            "a_ring"
        );
    }

    #[test]
    fn sterne_sind_keine_anker() {
        // Stern-Semantik: grid_radius_m == 0.0 => ausgeschlossen, auch
        // wenn die Position exakt im Sternzentrum liegt.
        let stern = anchor("stern", (0.0, 0.0, 0.0), 0.0);
        let refs = [&stern];
        let zuteilung = resolve_grid(DVec3::ZERO, &refs, None);
        assert_eq!(zuteilung.grid_id, DEEP_SPACE_GRID_ID);
        // Ein (defensiv) übergebenes Stern-`current_grid` wird nicht
        // gehalten, sondern neu aufgelöst.
        let neu_aufgeloest = resolve_grid(DVec3::ZERO, &refs, Some("stern"));
        assert_eq!(neu_aufgeloest.grid_id, DEEP_SPACE_GRID_ID);
    }

    #[test]
    fn surface_anker_misst_vom_grid_center() {
        // Planet: Surface-Anker schiebt das Grid-Zentrum um
        // min_standoff_m() + margin_m aus dem Kern heraus.
        let planet = SpaceObject {
            id: "planet".to_string(),
            name: "Test-Planet".to_string(),
            system_id: "test_system".to_string(),
            position_m: [0.0, 0.0, 0.0],
            radius_m: 1_000_000.0,
            grid_radius_m: 30_000.0,
            anchor_mode: GridAnchorMode::Surface {
                offset_dir: [0.0, 1.0, 0.0],
                margin_m: 0.0,
            },
            kind: SpaceObjectKind::Planet {
                atmosphere_m: 0.0,
                color: [0.5; 3],
                has_rings: false,
            },
        };
        let refs = [&planet];
        let grid_center = planet.grid_center_m(); // (0, 1_005_000, 0)
                                                  // Im Kern: Distanz zum Grid-Zentrum > Grid-Radius => DeepSpace.
        let im_kern = resolve_grid(DVec3::ZERO, &refs, None);
        assert_eq!(im_kern.grid_id, DEEP_SPACE_GRID_ID);
        // Im Grid-Zentrum: Eintritt.
        let im_grid = resolve_grid(grid_center, &refs, None);
        assert_eq!(im_grid.grid_id, "planet");
    }

    #[test]
    fn unbekanntes_current_grid_wird_neu_aufgeloest() {
        // current_grid verweist auf einen Anker, der (z. B. nach einem
        // Systemwechsel) nicht mehr in der Liste steht: frische
        // Auflösung statt Halten — die Position liegt im Gürtel =>
        // Gürtel gewinnt.
        let guertel = anchor("guertel", (0.0, 0.0, 0.0), 25_000.0);
        let refs = [&guertel];
        let zuteilung = resolve_grid(DVec3::ZERO, &refs, Some("fremdes_grid"));
        assert_eq!(zuteilung.grid_id, "guertel");
    }

    #[test]
    fn naechster_anker_gewinnt_uber_ferneren() {
        // Zwei überlappende Grids: der nächstgelegene Anker gewinnt,
        // auch wenn er nicht der erste in der Liste ist.
        let fern = anchor("ferner_guertel", (0.0, 0.0, 0.0), 25_000.0);
        let nah = anchor("naher_guertel", (10_000.0, 0.0, 0.0), 25_000.0);
        let refs = [&fern, &nah];
        // Position nahe am zweiten Anker (8_000 m): beide im Radius,
        // aber der nächstgelegene gewinnt (2_000 m < 8_000 m).
        let zuteilung = resolve_grid(DVec3::new(8_000.0, 0.0, 0.0), &refs, None);
        assert_eq!(zuteilung.grid_id, "naher_guertel");
        assert_eq!(zuteilung.anchor_id.as_deref(), Some("naher_guertel"));
    }
}
