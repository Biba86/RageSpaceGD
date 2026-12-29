//! Kollision Schiff ↔ Welt-Objekt (v0.1.6.47, Roadmap 6.8s).
//!
//! Reine, deterministische `f64`-Meter-Mathematik: ein Schiff (Kugel,
//! `f64`-Position [`DVec3`] + `f32`-Geschwindigkeit [`Vec3`], wie sie
//! die Flugphysik führt) wird gegen die [`SpaceObject`]-Standoff-Radien
//! des eigenen Sonnensystems geprüft — dieselbe Exklusions-Geometrie
//! wie Warp-Dropout und Grid-Annäherung ([`clamp_outside_exclusion`],
//! [`SpaceObject::min_standoff_m`]).
//!
//! **Sterne und Sprungtore sind bewusst keine Hindernisse** (siehe
//! [`resolve_ship_collisions`]): ihre Exklusion (Radius + Korona +
//! 10 km bzw. Radius + 2,5 km) ist Warp-/Grid-Grenze, keine
//! Oberfläche. Ein Push-out am Sprungtor würde Schiffe zwangsläufig
//! aus der 2500-m-Jump-Proximity (Roadmap 6.9a) herausdrücken.
//!
//! Modell pro Objekt (in Slice-Reihenfolge, deterministisch):
//! 1. **Überlappung**: Schiffskern näher am Objekt-Kern als dessen
//!    [`min_standoff_m`](SpaceObject::min_standoff_m) ⇒ Kontakt.
//! 2. **Push-out**: Position wird auf die Exklusions-Grenze geklemmt
//!    (Degeneration im Objekt-Zentrum fällt wie in
//!    `clamp_outside_exclusion` auf +Y zurück).
//! 3. **Slide**: der Normalanteil der Geschwindigkeit wird entfernt —
//!    das Schiff streift an der Oberfläche entlang statt hindurchzufliegen;
//!    wegfliegende Schiffe behalten ihre Geschwindigkeit.
//! 4. **Schaden**: proportional zur Anpress-Geschwindigkeit (Anteil der
//!    Geschwindigkeit entgegen dem Normalvektor), ab
//!    [`MIN_IMPACT_MPS`] mit [`DAMAGE_PER_IMPACT_MPS`] Schaden pro m/s.
//!
//! Die Funktion ist bewusst zustandsfrei: der Aufrufer (Tick-Loop des
//! Servers, Schritt 4b-ter) entscheidet, was mit dem Schaden passiert
//! (Kampfschaden-Welt), und bekommt die Ergebnisse als [`CollisionEvent`]
//! zurück. Schiff-gegen-Schiff-Kollision ist bewusst NICHT Teil — die
//! Kampfschaden-Welt führt keine Schiffs-Treffer-Geometrie.

use glam::{DVec3, Vec3};

use crate::space::{clamp_outside_exclusion, SpaceObject, SpaceObjectKind};

/// Mindest-Anpress-Geschwindigkeit (m/s) für Kollisions-Schaden —
/// langsames Andocken/Drängeln bleibt heil.
pub const MIN_IMPACT_MPS: f64 = 10.0;

/// Schaden pro m/s Anpress-Geschwindigkeit ab [`MIN_IMPACT_MPS`]
/// (100 m/s Volllast-Anpresser ⇒ 200 Schaden; die Fregatte hat 1800
/// EHP über drei Schichten — ein voll krachender Aufprall wiegt
/// dauerhaft, mehrere sind tödlich).
pub const DAMAGE_PER_IMPACT_MPS: f32 = 2.0;

/// Ein Kollisions-Ereignis eines Schiffes gegen ein Welt-Objekt.
#[derive(Debug, Clone, PartialEq)]
pub struct CollisionEvent {
    /// ID des getroffenen [`SpaceObject`].
    pub object_id: String,
    /// Anpress-Geschwindigkeit in m/s (≥ 0; 0 bei Tangential-Kontakt
    /// oder reinem Push-out).
    pub impact_mps: f64,
    /// Schaden (> 0 nur ab [`MIN_IMPACT_MPS`] Anpress-Geschwindigkeit).
    pub damage: f32,
}

/// Prüft ein Schiff gegen alle `objects` und löst Kollisionen auf:
/// Push-out + Slide werden direkt in `position`/`velocity` geschrieben;
/// die Ereignisse (in Slice-Reihenfolge) melden den Schaden an den
/// Aufrufer. Deterministisch: keine Zufallszahlen, Reihenfolge =
/// Eingabe-Reihenfolge. Überlappete Exklusionszonen lösen sequentiell
/// auf (kein iterativer Solver) — der letzte Push-out gewinnt.
///
/// [`SpaceObjectKind::Star`]- und [`SpaceObjectKind::Stargate`]-Objekte
/// werden bewusst übersprungen: ihre Exklusion (Stern: Radius +
/// Korona + 10 km, z. B. 121 Mio. m für `sol_alpha_star`; Sprungtor: Radius +
/// 2,5 km) ist Warp-/Grid-Grenze, keine physikalische Oberfläche — wie
/// Warp-Dropout (nur Ziel-Anker) und Grid-Annäherung (nur Anker-Objekte)
/// nehmen auch hier nur greifbare Körper teil. Ein Push-out am Stern
/// würde Schiffe am System-Nullort (Test-Spawns,
/// `StartWorldContent::DefaultField`) hunderte Millionen Meter
/// teleportieren und die Welt-Zustände zerstören; ein Push-out am
/// Sprungtor (Standoff 2700 m > 2500 m Jump-Proximity) würde jedes
/// Schiff zwangsläufig aus der Jump-Reichweite drängen (Roadmap 6.9a).
pub fn resolve_ship_collisions(
    position: &mut DVec3,
    velocity: &mut Vec3,
    objects: &[SpaceObject],
) -> Vec<CollisionEvent> {
    let mut events = Vec::new();
    for object in objects {
        if matches!(
            object.kind,
            SpaceObjectKind::Star { .. } | SpaceObjectKind::Stargate { .. }
        ) {
            continue;
        }
        let center = object.position_vec();
        let standoff_m = object.min_standoff_m();
        let offset = *position - center;
        let distance_m = offset.length();
        if distance_m >= standoff_m {
            continue;
        }
        // Normalvektor vom Objekt-Kern zum Schiffskern (außen); die
        // Degeneration im Zentrum fällt wie in clamp_outside_exclusion
        // auf +Y zurück (dort ist der Normalvektor ohnehin singular).
        let normal = if distance_m * distance_m < 1e-9 {
            DVec3::Y
        } else {
            offset / distance_m
        };
        // Anpress-Geschwindigkeit: Anteil der Bewegung entgegen dem
        // Normalvektor (wegfliegende/tangential streifende Schiffe:
        // <= 0).
        let velocity_d = velocity.as_dvec3();
        let approach_mps = -(velocity_d.dot(normal));
        // Push-out auf die Exklusions-Grenze + Slide (Normalanteil der
        // Geschwindigkeit entfernen — nur bei Anpressen, sonst bliebe
        // der Flug vom Objekt weg unverändert und der Push-out allein
        // würde nächste Ticks erneut überschritten).
        *position = clamp_outside_exclusion(*position, center, standoff_m);
        if approach_mps > 0.0 {
            let slid_velocity_d = velocity_d - normal * velocity_d.dot(normal);
            *velocity = slid_velocity_d.as_vec3();
        }
        let impact_mps = approach_mps.max(0.0);
        let damage = if impact_mps >= MIN_IMPACT_MPS {
            (impact_mps as f32) * DAMAGE_PER_IMPACT_MPS
        } else {
            0.0
        };
        events.push(CollisionEvent {
            object_id: object.id.clone(),
            impact_mps,
            damage,
        });
    }
    events
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::space::{GridAnchorMode, SpaceObjectKind};

    /// Deterministische Test-Station (Centered-Grid): Radius 400 m ⇒
    /// Standoff = 400 + 2500 = 2900 m (wie `sol_alpha_station`).
    fn station(id: &str, center: [f64; 3]) -> SpaceObject {
        SpaceObject {
            id: id.to_string(),
            name: format!("Station {id}"),
            system_id: "test_system".to_string(),
            position_m: center,
            radius_m: 400.0,
            grid_radius_m: 25_000.0,
            anchor_mode: GridAnchorMode::Centered,
            kind: SpaceObjectKind::Station,
        }
    }

    const STANDOFF_M: f64 = 2900.0;

    #[test]
    fn ausserhalb_standoff_bleibt_alles_unverandert() {
        let objects = [station("s", [0.0, 0.0, 0.0])];
        let mut position = DVec3::new(STANDOFF_M + 1.0, 0.0, 0.0);
        let mut velocity = Vec3::new(0.0, 0.0, -250.0);
        let position_before = position;
        let velocity_before = velocity;
        let events = resolve_ship_collisions(&mut position, &mut velocity, &objects);
        assert!(
            events.is_empty(),
            "1 m vor der Grenze darf kein Kontakt sein"
        );
        assert_eq!(position, position_before);
        assert_eq!(velocity, velocity_before);
    }

    #[test]
    fn rand_genau_ist_kein_kontakt() {
        let objects = [station("s", [0.0, 0.0, 0.0])];
        let mut position = DVec3::new(STANDOFF_M, 0.0, 0.0);
        let mut velocity = Vec3::new(0.0, 0.0, -100.0);
        let events = resolve_ship_collisions(&mut position, &mut velocity, &objects);
        assert!(events.is_empty(), "dist == standoff ist keine Überlappung");
    }

    #[test]
    fn ruhend_im_standoff_wird_heraus_geschoben() {
        let objects = [station("s", [0.0, 0.0, 0.0])];
        let mut position = DVec3::new(1000.0, 0.0, 0.0);
        let mut velocity = Vec3::ZERO;
        let events = resolve_ship_collisions(&mut position, &mut velocity, &objects);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].object_id, "s");
        assert_eq!(events[0].impact_mps, 0.0);
        assert_eq!(
            events[0].damage, 0.0,
            "Ohne Anpressen gibt es keinen Schaden"
        );
        assert_eq!(position, DVec3::new(STANDOFF_M, 0.0, 0.0));
        assert_eq!(velocity, Vec3::ZERO);
    }

    #[test]
    fn anpressen_macht_schaden_und_loscht_den_normalanteil() {
        let objects = [station("s", [0.0, 0.0, 0.0])];
        // Frontal-Anflug aus +Z mit 100 m/s auf den Kern zu.
        let mut position = DVec3::new(0.0, 0.0, 2000.0);
        let mut velocity = Vec3::new(0.0, 0.0, -100.0);
        let events = resolve_ship_collisions(&mut position, &mut velocity, &objects);
        assert_eq!(events.len(), 1);
        assert!((events[0].impact_mps - 100.0).abs() < 1e-9);
        assert!((events[0].damage - 200.0).abs() < 1e-3);
        // Push-out auf die Standoff-Grenze; frontal ⇒ der gesamte
        // Normalanteil verschwindet (Rekollisions-Schutz).
        assert_eq!(position, DVec3::new(0.0, 0.0, STANDOFF_M));
        assert_eq!(velocity, Vec3::ZERO);
    }
    #[test]
    fn tangential_streifkontakt_ohne_schaden_mit_slide() {
        let objects = [station("s", [0.0, 0.0, 0.0])];
        // Reine Tangentialbewegung (+X) in 2000 m Höhe: kein Anpressen.
        let mut position = DVec3::new(0.0, 0.0, 2000.0);
        let mut velocity = Vec3::new(100.0, 0.0, 0.0);
        let events = resolve_ship_collisions(&mut position, &mut velocity, &objects);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].impact_mps, 0.0);
        assert_eq!(events[0].damage, 0.0);
        // Radialer Push-out auf die Grenze; die Tangentialbewegung
        // bleibt unverändert erhalten (kein Normalanteil vorhanden).
        assert_eq!(position, DVec3::new(0.0, 0.0, STANDOFF_M));
        assert_eq!(velocity, Vec3::new(100.0, 0.0, 0.0));
    }

    #[test]
    fn wegfliegen_bremst_nicht_und_aendert_tempo_nicht() {
        let objects = [station("s", [0.0, 0.0, 0.0])];
        // Vom Kern weg (+Z) mit 100 m/s, aber noch im Standoff.
        let mut position = DVec3::new(0.0, 0.0, 2000.0);
        let mut velocity = Vec3::new(0.0, 0.0, 100.0);
        let events = resolve_ship_collisions(&mut position, &mut velocity, &objects);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].impact_mps, 0.0, "Wegfliegen ist kein Anpressen");
        assert_eq!(events[0].damage, 0.0);
        assert_eq!(position, DVec3::new(0.0, 0.0, STANDOFF_M));
        assert_eq!(velocity, Vec3::new(0.0, 0.0, 100.0));
    }

    #[test]
    fn unter_min_impact_mps_ohne_schaden() {
        let objects = [station("s", [0.0, 0.0, 0.0])];
        // Langsames Andocken (5 m/s Anpressen): Push-out + Slide, aber
        // kein Schaden (Schwelle MIN_IMPACT_MPS = 10 m/s).
        let mut position = DVec3::new(0.0, 0.0, 2000.0);
        let mut velocity = Vec3::new(0.0, 0.0, -5.0);
        let events = resolve_ship_collisions(&mut position, &mut velocity, &objects);
        assert_eq!(events.len(), 1);
        assert!((events[0].impact_mps - 5.0).abs() < 1e-9);
        assert_eq!(events[0].damage, 0.0);
        assert_eq!(velocity, Vec3::ZERO);
    }

    #[test]
    fn schaden_waechst_linear_mit_der_anpress_geschwindigkeit() {
        let objects = [station("s", [0.0, 0.0, 0.0])];
        for (speed, expected_damage) in [(50.0, 100.0), (100.0, 200.0), (250.0, 500.0)] {
            let mut position = DVec3::new(0.0, 0.0, 2000.0);
            let mut velocity = Vec3::new(0.0, 0.0, -speed);
            let events = resolve_ship_collisions(&mut position, &mut velocity, &objects);
            assert_eq!(events.len(), 1);
            assert!(
                (events[0].damage - expected_damage).abs() < 1e-3,
                "{speed} m/s Anpressen erwarten {expected_damage} Schaden, war {}",
                events[0].damage
            );
        }
    }

    #[test]
    fn degeneration_im_objekt_zentrum_fallt_auf_plus_y_zurueck() {
        let objects = [station("s", [0.0, 0.0, 0.0])];
        let mut position = DVec3::ZERO;
        let mut velocity = Vec3::ZERO;
        let events = resolve_ship_collisions(&mut position, &mut velocity, &objects);
        assert_eq!(events.len(), 1);
        assert_eq!(position, DVec3::new(0.0, STANDOFF_M, 0.0));
    }

    #[test]
    fn mehrere_objekte_ereignisse_in_slice_reihenfolge() {
        let objects = [
            station("nahe", [0.0, 0.0, 0.0]),
            station("ferne", [5000.0, 0.0, 0.0]),
        ];
        // Zwischen beiden Stationen: im Standoff BEIDER (je 2500 m
        // entfernt). Die sequentielle Auflösung meldet beide Kontakte
        // in Slice-Reihenfolge; der letzte Push-out gewinnt.
        let mut position = DVec3::new(2500.0, 0.0, 0.0);
        let mut velocity = Vec3::ZERO;
        let events = resolve_ship_collisions(&mut position, &mut velocity, &objects);
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].object_id, "nahe");
        assert_eq!(events[1].object_id, "ferne");
        assert_eq!(position, DVec3::new(2100.0, 0.0, 0.0));
    }

    #[test]
    fn leere_objektliste_ist_no_op() {
        let objects: [SpaceObject; 0] = [];
        let mut position = DVec3::new(123.0, 456.0, 789.0);
        let mut velocity = Vec3::new(1.0, 2.0, 3.0);
        let events = resolve_ship_collisions(&mut position, &mut velocity, &objects);
        assert!(events.is_empty());
        assert_eq!(position, DVec3::new(123.0, 456.0, 789.0));
        assert_eq!(velocity, Vec3::new(1.0, 2.0, 3.0));
    }

    /// v0.1.6.47 (Roadmap 6.8s): Sterne sind keine physikalischen
    /// Hindernisse — ihre Riesen-Exklusion (Radius + Korona + 10 km,
    /// wie `sol_alpha_star`: 121 Mio. m bei (0,0,0)) ist Warp-/Grid-
    /// Grenze. Ein Schiff im Nullort (Test-Spawn,
    /// `StartWorldContent::DefaultField`) darf nicht wegepusht werden.
    #[test]
    fn sterne_sind_keine_kollisions_hindernisse() {
        let star = SpaceObject {
            id: "sonne".to_string(),
            name: "Sonne".to_string(),
            system_id: "test_system".to_string(),
            position_m: [0.0, 0.0, 0.0],
            radius_m: 120_000_000.0,
            grid_radius_m: 0.0,
            anchor_mode: GridAnchorMode::Centered,
            kind: SpaceObjectKind::Star {
                corona_m: 1_000_000.0,
            },
        };
        let objects = [star];
        let mut position = DVec3::ZERO;
        let mut velocity = Vec3::new(0.0, 0.0, -250.0);
        let events = resolve_ship_collisions(&mut position, &mut velocity, &objects);
        assert!(events.is_empty(), "Der Stern darf keinen Kontakt melden");
        assert_eq!(position, DVec3::ZERO, "kein Push-out am Stern");
        assert_eq!(velocity, Vec3::new(0.0, 0.0, -250.0), "kein Slide am Stern");
    }

    /// v0.1.6.50 (Roadmap 6.9a): Sprungtore sind Warp-Portale, keine
    /// physischen Hindernisse. Ihr Standoff (Radius + 2,5 km = 2700 m
    /// für `radius_m: 200`) ist größer als die Jump-Proximity (2500 m)
    /// — ein Push-out würde jedes Schiff zwangsläufig aus der
    /// Jump-Reichweite drängen und Sprünge unmöglich machen.
    #[test]
    fn sprungtore_sind_keine_kollisions_hindernisse() {
        let gate = SpaceObject {
            id: "gate".to_string(),
            name: "Sprungtor".to_string(),
            system_id: "test_system".to_string(),
            position_m: [0.0, 0.0, 0.0],
            radius_m: 200.0,
            grid_radius_m: 5_000.0,
            anchor_mode: GridAnchorMode::Centered,
            kind: SpaceObjectKind::Stargate {
                target_system_id: "ziel".to_string(),
                target_object_id: "ziel_gate".to_string(),
            },
        };
        let objects = [gate];
        // 1000 m vom Tor-Kern: innerhalb des 2700-m-Standoffs UND
        // innerhalb der 2500-m-Jump-Proximity — darf unverändert bleiben.
        let mut position = DVec3::new(1_000.0, 0.0, 0.0);
        let mut velocity = Vec3::ZERO;
        let events = resolve_ship_collisions(&mut position, &mut velocity, &objects);
        assert!(events.is_empty(), "Das Tor darf keinen Kontakt melden");
        assert_eq!(
            position,
            DVec3::new(1_000.0, 0.0, 0.0),
            "kein Push-out am Tor"
        );
        assert_eq!(velocity, Vec3::ZERO, "kein Slide am Tor");
    }
}
