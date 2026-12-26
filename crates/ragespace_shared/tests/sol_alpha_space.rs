//! Positions- und Strukturtests für das vollständige Sonnensystem
//! `assets_data/systems/sol_alpha.ron` (Roadmap Prompt 6.1a.1, v0.1.6.2).
//!
//! Bewusst als eigene Integrations-Testdatei (neues Verzeichnis
//! `crates/ragespace_shared/tests/`): `templates.rs` trägt bereits
//! Produktionscode nahe am Größenlimit. Diese Tests laden den echten
//! `assets_data/`-Katalog und nageln Objektzahlen, den komprimierten
//! AU-Maßstab, Kollisionsfreiheit und die Surface-Grid-Verankerung fest.

use ragespace_shared::{GameCatalog, GridAnchorMode, SpaceObject, SpaceObjectKind, AU_M};

/// Pfad zum Workspace-Root-`assets_data/` (CWD-unabhängig über
/// CARGO_MANIFEST_DIR; identisches Muster wie die `templates.rs`-Tests).
const ASSETS_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets_data");

/// Alle SpaceObjects des Systems `sol_alpha` aus dem echten Katalog.
fn sol_alpha_objekte() -> Vec<SpaceObject> {
    GameCatalog::load_from_dir(ASSETS_DIR)
        .expect("assets_data/ muss ladbar sein (inkl. validate_space)")
        .all_space_objects()
        .into_iter()
        .filter(|o| o.system_id == "sol_alpha")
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
fn sol_alpha_katalog_laedt_und_besteht_validate_space() {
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
        objekte.iter().filter(|o| o.system_id == "tau_ceti").count(),
        3,
        "tau_ceti bleibt unverändert bei 3 Objekten"
    );
    // Das innere Sol-Alpha-Tor zeigt weiter auf das Tau-Ceti-Gegenstück
    // (unverändert); das äußere Tor wurde in Prompt 6.1a.2 auf Sirius
    // Prime re-gepointet.
    let tor_innen = objekte
        .iter()
        .find(|o| o.id == "sol_alpha_gate_tau_ceti")
        .expect("sol_alpha_gate_tau_ceti muss im Katalog stehen");
    assert_eq!(
        tor_innen.kind,
        SpaceObjectKind::Stargate {
            target_system_id: "tau_ceti".to_string(),
            target_object_id: "tau_ceti_gate_sol_alpha".to_string(),
        },
        "sol_alpha_gate_tau_ceti zeigt auf das falsche Ziel"
    );
    let tor_aussen = objekte
        .iter()
        .find(|o| o.id == "sol_alpha_gate_outer")
        .expect("sol_alpha_gate_outer muss im Katalog stehen");
    assert_eq!(
        tor_aussen.kind,
        SpaceObjectKind::Stargate {
            target_system_id: "sirius_prime".to_string(),
            target_object_id: "sirius_prime_gate_sol_alpha".to_string(),
        },
        "sol_alpha_gate_outer zeigt auf das falsche Ziel"
    );
}

#[test]
fn sol_alpha_enthaelt_exakte_objektzahlen() {
    let objekte = sol_alpha_objekte();
    assert_eq!(objekte.len(), 18, "sol_alpha muss 18 SpaceObjects tragen");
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
        (1, 4, 7, 1, 3, 2),
        "1 Stern, 4 Planeten, 7 Monde, 1 Station, 3 Gürtel, 2 Sprungtore"
    );
}

#[test]
fn sol_alpha_planeten_und_monde_liegen_im_komprimierten_au_massstab() {
    let objekte = sol_alpha_objekte();
    let stern = objekte
        .iter()
        .find(|o| matches!(o.kind, SpaceObjectKind::Star { .. }))
        .expect("sol_alpha braucht einen Stern");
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
fn sol_alpha_keine_objekt_kollisionen() {
    let objekte = sol_alpha_objekte();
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
fn sol_alpha_surface_anker_liegen_ausserhalb_min_standoff() {
    let objekte = sol_alpha_objekte();
    let surface_objekte: Vec<&SpaceObject> = objekte
        .iter()
        .filter(|o| matches!(o.anchor_mode, GridAnchorMode::Surface { .. }))
        .collect();
    // Stern + 4 Planeten + 7 Monde tragen Surface-Anker (12);
    // Station, Gürtel und Tore sind Centered.
    assert_eq!(surface_objekte.len(), 12);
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
