//! Welt-Modell-Typen (Stufe 6, Prompt 6.0a, v0.1.5.8): Himmelskörper,
//! Landmarks und Grid-Anker als reine Datenverträge in `f64`-Metern.
//!
//! ## Einheiten
//! Navigation, Himmelskörper und Grid-Geometrie rechnen ausschließlich in
//! Metern (`*_m`-Suffixe); [`AU_M`] dient nur der UI-Anzeige. Die künftige
//! f32-Grid-Simulation (Floating Origin) speist sich aus
//! [`SpaceObject::grid_center_m`] und [`clamp_outside_exclusion`].
//!
//! ## Grid-Anker
//! [`GridAnchorMode::Centered`] verankert das Grid um [`SpaceObject::position_m`]
//! (Gürtel, Station, Tor, Boje); [`GridAnchorMode::Surface`] verankert es
//! außerhalb der Oberfläche (Planet, Mond) am [`SpaceObject::grid_center_m`].
//! Sterne sind kein Warp-Anker (Grid-Radius 0.0). DeepSpace ist kein
//! Katalog-Objekt, sondern serverseitiger Fallback
//! ([`DEEP_SPACE_GRID_RADIUS_M`] < [`MIN_WARP_DISTANCE_M`]).

use std::collections::BTreeSet;

use glam::DVec3;
use serde::{Deserialize, Serialize};

/// Astronomische Einheit in Metern (exakt, IAU-Wert) — nur für die UI-Anzeige.
pub const AU_M: f64 = 149_597_870_700.0;
/// Standard-Grid-Radius in Metern (Fallback der Grid-Zuordnung, Prompt 6.4a).
pub const DEFAULT_GRID_RADIUS_M: f64 = 25_000.0;
/// Mindest-Distanz in Metern, ab der gewarpt werden kann (Prompt 6.0b).
pub const MIN_WARP_DISTANCE_M: f64 = 150_000.0;
/// DeepSpace-Grid-Radius in Metern (serverseitiger Fallback, kein Katalog-Objekt).
pub const DEEP_SPACE_GRID_RADIUS_M: f64 = 50_000.0;

/// Meter in Astronomische Einheiten umgerechnet (nur für die UI-Anzeige).
pub fn meters_to_au(meters: f64) -> f64 {
    meters / AU_M
}

/// Astronomische Einheiten in Meter umgerechnet.
pub fn au_to_meters(au: f64) -> f64 {
    au * AU_M
}

/// Ziel-Identität für Overview/Targeting (Prompt 6.6): Katalog-Objekt oder
/// dynamische Entität.
///
/// v0.1.6.61 (Prompt 6.61): `Position` — reine Welt-Position (absolute
/// f64-Meter) als Ziel: Doppelklick in den Leerraum der Weltraum-Szene
/// (Anflug in Cursor-Richtung) und Anflug auf Asteroiden/Wracks
/// (dynamische Space-Objects ohne auflösbare Object-/Entity-ID).
/// `Eq`/`Hash` entfallen mit der f64-Payload (kein sinnvoller Hash für
/// NaN-Distinktheit); kein Container wird nach `TargetRef` gekeyed — nur
/// Wire + Vergleich.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum TargetRef {
    /// Statisches Welt-Objekt (siehe [`SpaceObject::id`]).
    Object(String),
    /// Dynamische Entität (Schiff, Wrack, Behälter).
    Entity(u64),
    /// Reine Welt-Position in absoluten Metern (v0.1.6.61; ANGEHÄNGT
    /// hinter `Entity` — Wire-Bump 8→9, siehe [`crate::protocol`]).
    Position([f64; 3]),
}

/// Verankerungsart des Grids eines [`SpaceObject`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum GridAnchorMode {
    /// Grid um [`SpaceObject::position_m`] (Gürtel, Station, Tor, Boje);
    /// [`validate_space`] verlangt `grid_radius_m > radius_m + 1_000`.
    Centered,
    /// Grid außerhalb der Oberfläche (Planet, Mond): in Richtung `offset_dir`
    /// (wird normiert; Nullvektor-Fallback `DVec3::Y`) im Abstand
    /// `min_standoff_m() + margin_m` vom Kern.
    Surface {
        /// Richtung vom Kern nach außen (f32; wird bei der Berechnung normiert).
        offset_dir: [f32; 3],
        /// Zusätzlicher Sicherheitsabstand in Metern jenseits des Standoffs.
        margin_m: f64,
    },
}
/// Art eines [`SpaceObject`] — steuert Grid-Radius, Standoff und Querverweise.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum SpaceObjectKind {
    /// Stern: kein Warp-Anker, `grid_radius_m` muss 0.0 sein.
    Star { corona_m: f64 },
    /// Planet: [`GridAnchorMode::Surface`]-Anker außerhalb der Atmosphäre.
    Planet {
        /// Höhen in Metern über der Oberfläche (Standoff-Beitrag).
        atmosphere_m: f64,
        /// Basis-Farbe für den Sky-Renderer (RGB, 0..1).
        color: [f32; 3],
        /// Ob der Planet Ringe trägt (rein kosmetisch).
        has_rings: bool,
    },
    /// Mond: muss einen Parent im selben System referenzieren.
    Moon {
        /// ID des Parent-Planets (muss im selben [`SpaceObject::system_id`] existieren).
        parent_id: String,
    },
    /// Asteroidengürtel: serverseitig determinisch versetzte Asteroiden.
    AsteroidBelt {
        /// Anzahl der Asteroiden im Gürtel.
        asteroid_count: u32,
        /// Erz-Schwerpunkte des Gürtels (Mining-Fokus).
        ore_focus: Vec<String>,
    },
    /// Raumstation (andockbar; Centered-Anker).
    Station,
    /// Sprungtor zwischen Sonnensystemen (Centered-Anker).
    Stargate {
        /// Ziel-System-ID des Tors.
        target_system_id: String,
        /// Ziel-Objekt-ID des Tors (muss im Zielsystem existieren).
        target_object_id: String,
    },
    /// Signalboje (Navigation; Centered-Anker).
    Beacon,
}

/// Statisches Welt-Objekt (Himmelskörper, Landmark) — Basis für Grid-Zuordnung
/// und Sky-Rendering.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpaceObject {
    /// Eindeutige ID (katalogweit; siehe [`validate_space`]).
    pub id: String,
    /// Anzeigename (UI/Logging).
    pub name: String,
    /// Enthaltendes Sonnensystem.
    pub system_id: String,
    /// Kernposition in Metern (f64-Weltkoordinaten).
    pub position_m: [f64; 3],
    /// Körper-Radius in Metern (> 0, endlich).
    pub radius_m: f64,
    /// Grid-Radius in Metern (Stern: 0.0; sonst > 0.0).
    pub grid_radius_m: f64,
    /// Verankerungsart des Grids.
    pub anchor_mode: GridAnchorMode,
    /// Art des Objekts.
    pub kind: SpaceObjectKind,
}

impl SpaceObject {
    /// Kernposition als `glam::DVec3`.
    pub fn position_vec(&self) -> DVec3 {
        DVec3::from(self.position_m)
    }

    /// Empfohlener Grid-Radius pro Art (Grid-Anker-Leitlinie Stufe 6).
    pub fn default_grid_radius_for_kind(kind: &SpaceObjectKind) -> f64 {
        match kind {
            SpaceObjectKind::Star { .. } => 0.0,
            SpaceObjectKind::Stargate { .. } => 5_000.0,
            SpaceObjectKind::Station => 10_000.0,
            SpaceObjectKind::Beacon => 20_000.0,
            SpaceObjectKind::AsteroidBelt { .. } => 25_000.0,
            SpaceObjectKind::Planet { .. } => 30_000.0,
            SpaceObjectKind::Moon { .. } => 30_000.0,
        }
    }

    /// Minimaler Sicherheitsabstand vom Kern (Grenze der Grid-Annäherung).
    pub fn min_standoff_m(&self) -> f64 {
        match &self.kind {
            SpaceObjectKind::Star { corona_m } => self.radius_m + corona_m + 10_000.0,
            SpaceObjectKind::Planet { atmosphere_m, .. } => self.radius_m + atmosphere_m + 5_000.0,
            SpaceObjectKind::Moon { .. }
            | SpaceObjectKind::Station
            | SpaceObjectKind::Beacon
            | SpaceObjectKind::Stargate { .. }
            | SpaceObjectKind::AsteroidBelt { .. } => self.radius_m + 2_500.0,
        }
    }

    /// Zentrum des Objekt-Grids: bei [`GridAnchorMode::Centered`] die
    /// Kernposition, bei `Surface` außerhalb der Oberfläche entlang
    /// `offset_dir` im Abstand `min_standoff_m() + margin_m`.
    pub fn grid_center_m(&self) -> DVec3 {
        match &self.anchor_mode {
            GridAnchorMode::Centered => self.position_vec(),
            GridAnchorMode::Surface {
                offset_dir,
                margin_m,
            } => {
                let dir = DVec3::new(
                    f64::from(offset_dir[0]),
                    f64::from(offset_dir[1]),
                    f64::from(offset_dir[2]),
                );
                let dir_norm = if dir.length_squared() < 1e-12 {
                    DVec3::Y
                } else {
                    dir.normalize()
                };
                self.position_vec() + dir_norm * (self.min_standoff_m() + *margin_m)
            }
        }
    }
}

/// Schiebt `p` aus der Exklusions-Sphäre (`r_min` um `center`) heraus;
/// Punkte außerhalb (inkl. Rand) bleiben unverändert. Degradation: liegt
/// `p` näher als ~32 µm am Zentrum (undefinierte Richtung), zeigt der
/// Push-out auf `DVec3::Y`.
pub fn clamp_outside_exclusion(p: DVec3, center: DVec3, r_min: f64) -> DVec3 {
    let delta = p - center;
    if delta.length() >= r_min {
        return p;
    }
    if delta.length_squared() < 1e-9 {
        return center + DVec3::Y * r_min;
    }
    center + delta.normalize() * r_min
}

/// Fail-fast-Validierung der Welt-Objekte (Prompt 6.0c.2 verdrahtet sie in
/// den Katalog; hier bewusst rein, ohne Server-/Katalog-Kopplung).
///
/// Geprüft: leere/doppelte `id`s, `radius_m > 0.0` (finite), Stern ohne Grid
/// (`grid_radius_m == 0.0`), alle anderen mit Grid (`> 0.0`), Centered-Grids
/// außerhalb `radius_m + 1_000.0`, Mond-Parent im selben System sowie das
/// Stargate-Ziel-Tuple `(target_system_id, target_object_id)`. Querverweise
/// werden erst nach dem gesamten Slice geprüft (katalogweite Auflösungen wie
/// [`crate::templates::GameCatalog::validate_systems`]).
pub fn validate_space(objects: &[SpaceObject]) -> Result<(), String> {
    let mut ids: BTreeSet<&str> = BTreeSet::new();
    for obj in objects {
        if obj.id.is_empty() {
            return Err(format!("Space-Objekt {:?} hat eine leere id", obj.name));
        }
        if !ids.insert(obj.id.as_str()) {
            return Err(format!("Space-Objekt-id {:?} ist doppelt", obj.id));
        }
        if !obj.radius_m.is_finite() || obj.radius_m <= 0.0 {
            return Err(format!(
                "Space-Objekt {:?} hat ungültigen radius_m {}",
                obj.id, obj.radius_m
            ));
        }
        let ist_stern = matches!(obj.kind, SpaceObjectKind::Star { .. });
        if ist_stern && obj.grid_radius_m != 0.0 {
            return Err(format!(
                "Stern {:?} darf kein Grid haben (grid_radius_m muss 0.0 sein)",
                obj.id
            ));
        }
        if !ist_stern && obj.grid_radius_m <= 0.0 {
            return Err(format!(
                "Space-Objekt {:?} braucht ein Grid (grid_radius_m muss > 0.0 sein)",
                obj.id
            ));
        }
        if matches!(obj.anchor_mode, GridAnchorMode::Centered)
            && obj.grid_radius_m <= obj.radius_m + 1_000.0
        {
            return Err(format!(
                "Space-Objekt {:?} (Centered) braucht grid_radius_m > radius_m + 1000 m",
                obj.id
            ));
        }
    }
    // Querverweise erst nach vollständigem Slice (systemübergreifende Ziele).
    for obj in objects {
        match &obj.kind {
            SpaceObjectKind::Moon { parent_id } => {
                let parent_ok = objects
                    .iter()
                    .any(|o| o.id == *parent_id && o.system_id == obj.system_id);
                if !parent_ok {
                    return Err(format!(
                        "Mond {:?} verweist auf unbekannten Parent {:?} im selben System",
                        obj.id, parent_id
                    ));
                }
            }
            SpaceObjectKind::Stargate {
                target_system_id,
                target_object_id,
            } => {
                let ziel_ok = objects
                    .iter()
                    .any(|o| o.id == *target_object_id && o.system_id == *target_system_id);
                if !ziel_ok {
                    return Err(format!(
                        "Sprungtor {:?} verweist auf unbekanntes Ziel ({:?}, {:?})",
                        obj.id, target_system_id, target_object_id
                    ));
                }
            }
            // Übrige Arten haben keine Querverweise.
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Test-Builder: Surface-Verankerung (taugt für alle Arten inkl. Stern),
    /// Grid-Radius = Art-Voreinstellung.
    fn objekt(id: &str, system_id: &str, kind: SpaceObjectKind, radius_m: f64) -> SpaceObject {
        SpaceObject {
            id: id.to_string(),
            name: format!("Objekt {id}"),
            system_id: system_id.to_string(),
            position_m: [0.0, 0.0, 0.0],
            radius_m,
            grid_radius_m: SpaceObject::default_grid_radius_for_kind(&kind),
            anchor_mode: GridAnchorMode::Surface {
                offset_dir: [0.0, 1.0, 0.0],
                margin_m: 0.0,
            },
            kind,
        }
    }

    #[test]
    fn target_ref_ron_roundtrip() {
        for ziel in [
            TargetRef::Object("sol_alpha_station".to_string()),
            TargetRef::Entity(42),
            // v0.1.6.61: Positions-Variante (f64-Array). NaN bewusst
            // NICHT hier — ein RON-Roundtrip mit NaN wäre wegen der
            // Gleichheitsregel kaputt; der Finite-Check lebt in
            // `net/warp.rs::validate_target_finite`.
            TargetRef::Position([1.5e11, -2.0, 3.25]),
        ] {
            let text = ron::to_string(&ziel).expect("RON-Serialisierung");
            let zurueck: TargetRef = ron::from_str(&text).expect("RON-Deserialisierung");
            assert_eq!(zurueck, ziel);
        }
    }

    #[test]
    fn au_umrechnung_ist_reziprok() {
        assert_eq!(au_to_meters(1.0), AU_M);
        assert_eq!(meters_to_au(AU_M), 1.0);
        assert_eq!(meters_to_au(0.0), 0.0);
        let au = 2.5;
        let umweg = meters_to_au(au_to_meters(au));
        assert!((umweg - au).abs() < 1e-12, "AU-Roundtrip: {umweg}");
    }

    #[test]
    fn min_standoff_m_pro_arte() {
        let stern = objekt(
            "stern",
            "sys",
            SpaceObjectKind::Star {
                corona_m: 2_000_000.0,
            },
            120_000_000.0,
        );
        assert_eq!(
            stern.min_standoff_m(),
            120_000_000.0 + 2_000_000.0 + 10_000.0
        );
        let planet = objekt(
            "planet",
            "sys",
            SpaceObjectKind::Planet {
                atmosphere_m: 90_000.0,
                color: [0.1; 3],
                has_rings: true,
            },
            6_000_000.0,
        );
        assert_eq!(planet.min_standoff_m(), 6_000_000.0 + 90_000.0 + 5_000.0);
        let mond = objekt(
            "mond",
            "sys",
            SpaceObjectKind::Moon {
                parent_id: "planet".into(),
            },
            1_700_000.0,
        );
        assert_eq!(mond.min_standoff_m(), 1_700_000.0 + 2_500.0);
        let station = objekt("station", "sys", SpaceObjectKind::Station, 400.0);
        assert_eq!(station.min_standoff_m(), 400.0 + 2_500.0);
    }

    #[test]
    fn grid_center_m_bei_centered_ist_position() {
        let mut obj = objekt("station", "sys", SpaceObjectKind::Station, 500.0);
        obj.position_m = [1_000.0, 2_000.0, 3_000.0];
        obj.anchor_mode = GridAnchorMode::Centered;
        assert_eq!(obj.grid_center_m(), obj.position_vec());
        assert_eq!(obj.position_vec(), DVec3::new(1_000.0, 2_000.0, 3_000.0));
    }

    #[test]
    fn grid_center_m_bei_surface_schiebt_aus_der_oberflaeche() {
        let mut obj = objekt(
            "planet",
            "sys",
            SpaceObjectKind::Planet {
                atmosphere_m: 0.0,
                color: [0.5; 3],
                has_rings: false,
            },
            1_000_000.0,
        );
        let standoff = 1_000_000.0 + 5_000.0; // min_standoff_m (Atmosphäre 0)
        obj.anchor_mode = GridAnchorMode::Surface {
            offset_dir: [0.0, 1.0, 0.0],
            margin_m: 2_500.0,
        };
        let erwartet = DVec3::Y * (standoff + 2_500.0);
        assert!((obj.grid_center_m() - erwartet).length() < 1e-6);
        // Schräg-Offset wird normalisiert; Nullvektor fällt auf Y zurück.
        obj.anchor_mode = GridAnchorMode::Surface {
            offset_dir: [1.0, 1.0, 0.0],
            margin_m: 0.0,
        };
        let erwartet_schraeg = DVec3::new(1.0, 1.0, 0.0).normalize() * standoff;
        assert!((obj.grid_center_m() - erwartet_schraeg).length() < 1e-6);
        obj.anchor_mode = GridAnchorMode::Surface {
            offset_dir: [0.0, 0.0, 0.0],
            margin_m: 0.0,
        };
        assert!((obj.grid_center_m() - DVec3::Y * standoff).length() < 1e-6);
    }

    #[test]
    fn clamp_outside_exclusion_schiebt_auf_radius() {
        let center = DVec3::new(10.0, 20.0, 30.0);
        let r_min = 100.0;
        // Außen und exakt auf dem Radius: unverändert.
        let aussen = center + DVec3::X * 150.0;
        assert_eq!(clamp_outside_exclusion(aussen, center, r_min), aussen);
        let rand = center + DVec3::Z * r_min;
        assert_eq!(clamp_outside_exclusion(rand, center, r_min), rand);
        // Innen: auf den Radius schieben, Richtung beibehalten.
        let geschoben = clamp_outside_exclusion(center + DVec3::X * 10.0, center, r_min);
        let delta = geschoben - center;
        assert!((delta.length() - r_min).abs() < 1e-9);
        assert!(delta.normalize().dot(DVec3::X) > 0.999);
        // Zentrum-Degradation (length_squared < 1e-9): Push-out auf Y.
        let im_zentrum = clamp_outside_exclusion(center, center, r_min);
        assert!((im_zentrum - (center + DVec3::Y * r_min)).length() < 1e-9);
        // Knapp über der Degradations-Schwelle: normale Richtungs-Schiebung.
        let fast_zentrum = center + DVec3::X * 1e-3;
        let fast_geschoben = clamp_outside_exclusion(fast_zentrum, center, r_min);
        assert!((fast_geschoben - (center + DVec3::X * r_min)).length() < 1e-9);
    }

    #[test]
    fn validate_space_akzeptiert_gueltiges_system() {
        let mut station = objekt("station", "sys", SpaceObjectKind::Station, 500.0);
        station.anchor_mode = GridAnchorMode::Centered; // Grid 10_000 > 500 + 1_000
        let objekte = vec![
            objekt(
                "sonne",
                "sys",
                SpaceObjectKind::Star {
                    corona_m: 1_000_000.0,
                },
                120_000_000.0,
            ),
            objekt(
                "planet",
                "sys",
                SpaceObjectKind::Planet {
                    atmosphere_m: 80_000.0,
                    color: [0.2; 3],
                    has_rings: false,
                },
                3_000_000.0,
            ),
            objekt(
                "mond",
                "sys",
                SpaceObjectKind::Moon {
                    parent_id: "planet".into(),
                },
                500_000.0,
            ),
            station,
            objekt(
                "gate",
                "sys",
                SpaceObjectKind::Stargate {
                    target_system_id: "fremd".into(),
                    target_object_id: "fremd_gate".into(),
                },
                200.0,
            ),
            objekt(
                "fremd_gate",
                "fremd",
                SpaceObjectKind::Stargate {
                    target_system_id: "sys".into(),
                    target_object_id: "gate".into(),
                },
                200.0,
            ),
        ];
        let ergebnis = validate_space(&objekte);
        assert!(
            ergebnis.is_ok(),
            "gültiges System muss bestehen: {ergebnis:?}"
        );
    }

    #[test]
    fn validate_space_lehnt_fehler_ab() {
        let gut = objekt("station", "sys", SpaceObjectKind::Station, 500.0);
        // Kontrollfall: das einzelne gültige Objekt besteht.
        assert!(validate_space(std::slice::from_ref(&gut)).is_ok());
        // Leere id.
        let leer = objekt("", "sys", SpaceObjectKind::Station, 500.0);
        assert!(validate_space(&[leer]).is_err());
        // Doppelte id.
        assert!(validate_space(&[gut.clone(), gut.clone()]).is_err());
        // radius_m <= 0 bzw. nicht finite.
        let flach = objekt("flach", "sys", SpaceObjectKind::Station, 0.0);
        assert!(validate_space(&[flach]).is_err());
        let unendlich = objekt("unendlich", "sys", SpaceObjectKind::Station, f64::INFINITY);
        assert!(validate_space(&[unendlich]).is_err());
        // Stern mit Grid-Radius != 0.
        let mut stern = objekt("sonne", "sys", SpaceObjectKind::Star { corona_m: 0.0 }, 1.0);
        stern.grid_radius_m = 5_000.0;
        assert!(validate_space(&[stern]).is_err());
        // Centered-Grid zu klein (<= radius_m + 1_000).
        let mut eng = objekt("eng", "sys", SpaceObjectKind::Station, 50_000.0);
        eng.anchor_mode = GridAnchorMode::Centered;
        eng.grid_radius_m = 10_000.0;
        assert!(validate_space(&[eng]).is_err());
        // Mond ohne Parent im selben System.
        let mond = objekt(
            "mond",
            "sys",
            SpaceObjectKind::Moon {
                parent_id: "gibts_nicht".into(),
            },
            500_000.0,
        );
        assert!(validate_space(&[mond]).is_err());
        // Stargate mit unbekanntem Ziel-Tuple.
        let gate = objekt(
            "gate",
            "sys",
            SpaceObjectKind::Stargate {
                target_system_id: "sys".into(),
                target_object_id: "gibts_nicht".into(),
            },
            200.0,
        );
        assert!(validate_space(&[gate]).is_err());
    }
}
