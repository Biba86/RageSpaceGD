//! Positions- und Strukturtests für das Nachbarsystem
//! `assets_data/systems/sirius_prime.ron` (Roadmap Prompt 6.1a.2, v0.1.6.3).
//!
//! Spiegelt `sol_alpha_space.rs`: echter `assets_data/`-Katalog,
//! festgenagelte Objektzahlen, komprimierter AU-Maßstab, Kollisionsfreiheit
//! und Surface-Grid-Verankerung — plus die bidirektionale Tor-Kette
//! `sol_alpha_gate_outer` <-> `sirius_prime_gate_sol_alpha`.

use ragespace_shared::{GameCatalog, GridAnchorMode, SpaceObject, SpaceObjectKind, AU_M};

/// Pfad zum Workspace-Root-`assets_data/` (CWD-unabhängig über
/// CARGO_MANIFEST_DIR; identisches Muster wie `sol_alpha_space.rs`).
const ASSETS_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets_data");

/// Alle SpaceObjects des Systems `sirius_prime` aus dem echten Katalog.
fn sirius_prime_objekte() -> Vec<SpaceObject> {
    GameCatalog::load_from_dir(ASSETS_DIR)
        .expect("assets_data/ muss ladbar sein (inkl. validate_space)")
        .all_space_objects()
        .into_iter()
        .filter(|o| o.system_id == "sirius_prime")
        .collect()
}

/// Euklidische Kern-Distanz zweier Objekte in Metern.
fn distanz_m(a: &SpaceObject, b: &SpaceObject) -> f64 {
    let dx = a.position_m[0] - b.position_m[0];
    let dy = a.position_m[1] - b.position_m[1];
    let dz = a.position_m[2] - b.position_m[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}

#[test]
fn sirius_prime_katalog_laedt_und_besteht_validate_space() {
    // load_from_dir hat validate_space_objects fail-fast schon passiert
    // (Stern ohne Grid, Mond-Parents, Tor-Ziel-Tupel) — der zweite
    // Aufruf macht die Absicht über die Gesamtkarte sichtbar.
    let katalog = GameCatalog::load_from_dir(ASSETS_DIR).expect("assets_data/ muss ladbar sein");
    katalog
        .validate_space_objects()
        .expect("validate_space_objects muss über den Gesamtkatalog bestehen");
    let objekte = katalog.all_space_objects();
    assert_eq!(
        objekte.len(),
        29,
        "18 sol_alpha + 8 sirius_prime + 3 tau_ceti SpaceObjects"
    );
    assert_eq!(
        objekte
            .iter()
            .filter(|o| o.system_id == "sirius_prime")
            .count(),
        8,
        "sirius_prime trägt 8 Objekte"
    );
    // Bidirektionale Tor-Kette Sol Alpha <-> Sirius Prime (Prompt 6.1a.2).
    let sol_tor = objekte
        .iter()
        .find(|o| o.id == "sol_alpha_gate_outer")
        .expect("sol_alpha_gate_outer muss im Katalog stehen");
    assert_eq!(
        sol_tor.kind,
        SpaceObjectKind::Stargate {
            target_system_id: "sirius_prime".to_string(),
            target_object_id: "sirius_prime_gate_sol_alpha".to_string(),
        },
        "sol_alpha_gate_outer zeigt auf das falsche Ziel"
    );
    let sirius_tor = objekte
        .iter()
        .find(|o| o.id == "sirius_prime_gate_sol_alpha")
        .expect("sirius_prime_gate_sol_alpha muss im Katalog stehen");
    assert_eq!(
        sirius_tor.kind,
        SpaceObjectKind::Stargate {
            target_system_id: "sol_alpha".to_string(),
            target_object_id: "sol_alpha_gate_outer".to_string(),
        },
        "sirius_prime_gate_sol_alpha zeigt auf das falsche Ziel"
    );
}

#[test]
fn sirius_prime_enthaelt_exakte_objektzahlen() {
    let objekte = sirius_prime_objekte();
    assert_eq!(objekte.len(), 8, "sirius_prime muss 8 SpaceObjects tragen");
    let stern = objekte
        .iter()
        .filter(|o| matches!(o.kind, SpaceObjectKind::Star { .. }))
        .count();
    let planeten = objekte
        .iter()
        .filter(|o| matches!(o.kind, SpaceObjectKind::Planet { .. }))
        .count();
    let monde = objekte
        .iter()
        .filter(|o| matches!(o.kind, SpaceObjectKind::Moon { .. }))
        .count();
    let stationen = objekte
        .iter()
        .filter(|o| matches!(o.kind, SpaceObjectKind::Station))
        .count();
    let guertel = objekte
        .iter()
        .filter(|o| matches!(o.kind, SpaceObjectKind::AsteroidBelt { .. }))
        .count();
    let tore = objekte
        .iter()
        .filter(|o| matches!(o.kind, SpaceObjectKind::Stargate { .. }))
        .count();
    assert_eq!(
        (stern, planeten, monde, stationen, guertel, tore),
        (1, 2, 2, 1, 1, 1),
        "1 Stern, 2 Planeten, 2 Monde, 1 Station, 1 Gürtel, 1 Sprungtor"
    );
}

#[test]
fn sirius_prime_planeten_und_monde_liegen_im_komprimierten_au_massstab() {
    let objekte = sirius_prime_objekte();
    let stern = objekte
        .iter()
        .find(|o| matches!(o.kind, SpaceObjectKind::Star { .. }))
        .expect("sirius_prime braucht einen Stern");
    for planet in objekte
        .iter()
        .filter(|o| matches!(o.kind, SpaceObjectKind::Planet { .. }))
    {
        let distanz_au = distanz_m(planet, stern) / AU_M;
        assert!(
            (0.05..=1.20).contains(&distanz_au),
            "{} liegt außerhalb des komprimierten Maßbands: {distanz_au:.4} AU",
            planet.id
        );
        assert!(planet.radius_m <= 5_000_000.0, "{} zu groß", planet.id);
    }
    for mond in objekte
        .iter()
        .filter(|o| matches!(o.kind, SpaceObjectKind::Moon { .. }))
    {
        let SpaceObjectKind::Moon { parent_id } = &mond.kind else {
            panic!("Filterfehler: {} ist kein Mond", mond.id);
        };
        let parent = objekte
            .iter()
            .find(|o| o.id == *parent_id)
            .unwrap_or_else(|| panic!("Parent {parent_id} fehlt"));
        let distanz = distanz_m(mond, parent);
        assert!(
            distanz > parent.min_standoff_m(),
            "{} liegt innerhalb der Exklusion von {parent_id}",
            mond.id
        );
        assert!(
            (15_000_000.0..=65_000_000.0).contains(&distanz),
            "{} orbitiert zu weit oder zu nah: {distanz:.0} m",
            mond.id
        );
        assert!(mond.radius_m <= 800_000.0, "{} zu groß", mond.id);
    }
}

#[test]
fn sirius_prime_keine_objekt_kollisionen() {
    let objekte = sirius_prime_objekte();
    for (index, a) in objekte.iter().enumerate() {
        for b in &objekte[index + 1..] {
            let distanz = distanz_m(a, b);
            let minimal = a.min_standoff_m() + b.min_standoff_m();
            assert!(
                distanz > minimal,
                "Exklusions-Sphären überlappen: {} <-> {} ({distanz:.0} m <= {minimal:.0} m)",
                a.id,
                b.id
            );
        }
    }
}

#[test]
fn sirius_prime_surface_anker_liegen_ausserhalb_min_standoff() {
    let objekte = sirius_prime_objekte();
    let surface_objekte: Vec<&SpaceObject> = objekte
        .iter()
        .filter(|o| matches!(o.anchor_mode, GridAnchorMode::Surface { .. }))
        .collect();
    // Stern + 2 Planeten + 2 Monde tragen Surface-Anker (5);
    // Gürtel, Station und Sprungtor sind Centered.
    assert_eq!(surface_objekte.len(), 5);
    for o in &surface_objekte {
        let GridAnchorMode::Surface { margin_m, .. } = &o.anchor_mode else {
            panic!("Filterfehler bei {}", o.id);
        };
        let center = o.grid_center_m();
        let pos = o.position_vec();
        let distanz =
            ((center.x - pos.x).powi(2) + (center.y - pos.y).powi(2) + (center.z - pos.z).powi(2))
                .sqrt();
        let erwartet = o.min_standoff_m() + *margin_m;
        assert!(
            (distanz - erwartet).abs() < 1e-3,
            "{}: Grid-Zentrum liegt nicht auf standoff+margin ({distanz} != {erwartet})",
            o.id
        );
        assert!(
            distanz + 1e-9 >= o.min_standoff_m(),
            "{}: Grid-Zentrum liegt innerhalb der Exklusion",
            o.id
        );
    }
}
