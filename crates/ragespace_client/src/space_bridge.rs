//! SpaceObject-Brücke: Katalog-Objekte als Godot-Dictionaries
//! (Prompt 6.1a.2, v0.1.6.3).
//!
//! ## Warum dieses Submodul?
//! `godot_bridge.rs` trägt bereits über 1000 Zeilen Produktionscode; das
//! SpaceObject-Mapping (Key-Schema + art-spezifische Felder) lebt hier als
//! fokussiertes Submodul. Der `#[func]`-Einstieg
//! (`NetworkNode::get_space_objects` in `godot_bridge.rs`) bleibt eine
//! dünne Delegation auf [`space_objects_to_var_array`].
//!
//! ## Testbarkeit ohne Engine
//! `VarDictionary`/`VarArray`/`PackedArray` sind FFI-gestützt (godot-core
//! 0.5.6: `OpaqueDictionary`, `builtin_fn!`) und damit ohne laufende
//! Godot-Engine nicht konstruierbar. Deshalb projiziert
//! [`space_object_fields`] die Objekte in ein engineunabhängiges
//! [`BridgeValue`]-Schema (daran hängen die Unit-Tests), und
//! [`space_object_dictionary`] baut daraus erst in der Engine die
//! Dictionaries (dünne, mechanische Shell).
//!
//! ## Key-Schema (Stabilitätsvertrag für GDScript ab Prompt 6.1b)
//! Gemeinsam (alle Arten): `id`, `name`, `system_id`, `kind` (String),
//! `position_m` (Vector3, f32), `position_m_f64` (PackedFloat64Array —
//! volle Weltkoordinaten-Präzision), `radius_m`, `grid_radius_m`,
//! `min_standoff_m`, `grid_center_m` (Vector3, f32),
//! `grid_center_m_f64` (PackedFloat64Array), `anchor_mode`
//! (`"centered"`/`"surface"`, String).
//! Art-spezifisch: Star → `corona_m` (f64); Planet → `atmosphere_m`
//! (f64), `color` (Color), `has_rings` (bool); Moon → `parent_id`
//! (String); AsteroidBelt → `asteroid_count` (i64), `ore_focus`
//! (PackedStringArray); Stargate → `target_system_id`,
//! `target_object_id` (String); Station/Beacon → keine zusätzlichen.
//! `offset_dir`/`margin_m` werden bewusst nicht gespiegelt —
//! `grid_center_m_f64` kodiert Standoff + Margin bereits vollständig.

use godot::prelude::*;

use ragespace_shared::{GridAnchorMode, SpaceObject, SpaceObjectKind};

/// Engineunabhängiger Wert der Bridge-Projektion (siehe
/// [`space_object_fields`]).
///
/// Ermöglicht Unit-Tests des Key-Schemas ohne laufende Godot-Engine, da
/// `Variant`-Collections (Dictionary/Array/PackedArray) FFI-konstruiert
/// sind.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum BridgeValue {
    /// String-Wert (IDs, Namen, Ziel-Referenzen, Art-/Anker-Name).
    Str(String),
    /// f64-Wert (Radien, Abstände, Corona-Höhe).
    F64(f64),
    /// i64-Wert (Zähler, z. B. Asteroiden-Anzahl).
    I64(i64),
    /// Bool-State (z. B. Ring-Flag eines Planeten).
    Bool(bool),
    /// f32-Dreierpass für `Vector3` (Position/Grid-Zentrum).
    Vec3([f32; 3]),
    /// f32-Dreierpass für `Color` (Planetfarbe für den Sky-Renderer).
    Color([f32; 3]),
    /// f64-Dreierpass für `PackedFloat64Array` (Position/Grid-Zentrum
    /// mit voller Weltkoordinaten-Präzision).
    F64Triplet([f64; 3]),
    /// String-Liste für `PackedStringArray` (Erz-Schwerpunkte).
    StrList(Vec<String>),
}

/// Art-Name im Dictionary-Key `kind` (Stabilitätsvertrag für GDScript;
/// spiegelt die RON-Variantennamen in snake_case).
pub(crate) fn kind_name(kind: &SpaceObjectKind) -> &'static str {
    match kind {
        SpaceObjectKind::Star { .. } => "star",
        SpaceObjectKind::Planet { .. } => "planet",
        SpaceObjectKind::Moon { .. } => "moon",
        SpaceObjectKind::AsteroidBelt { .. } => "asteroid_belt",
        SpaceObjectKind::Station => "station",
        SpaceObjectKind::Stargate { .. } => "stargate",
        SpaceObjectKind::Beacon => "beacon",
    }
}

/// Anker-Modus-Name im Dictionary-Key `anchor_mode`.
pub(crate) fn anchor_mode_name(mode: &GridAnchorMode) -> &'static str {
    match mode {
        GridAnchorMode::Centered => "centered",
        GridAnchorMode::Surface { .. } => "surface",
    }
}

/// Reine Key/Value-Projektion eines [`SpaceObject`] für
/// [`space_object_dictionary`].
///
/// Reihenfolge ist stabil (gemeinsame Felder zuerst, dann art-spezifische)
/// und wird von den Unit-Tests festgenagelt.
pub(crate) fn space_object_fields(obj: &SpaceObject) -> Vec<(&'static str, BridgeValue)> {
    let grid_center = obj.grid_center_m();
    let mut felder: Vec<(&'static str, BridgeValue)> = vec![
        ("id", BridgeValue::Str(obj.id.clone())),
        ("name", BridgeValue::Str(obj.name.clone())),
        ("system_id", BridgeValue::Str(obj.system_id.clone())),
        ("kind", BridgeValue::Str(kind_name(&obj.kind).to_owned())),
        (
            "position_m",
            BridgeValue::Vec3([
                obj.position_m[0] as f32,
                obj.position_m[1] as f32,
                obj.position_m[2] as f32,
            ]),
        ),
        ("position_m_f64", BridgeValue::F64Triplet(obj.position_m)),
        ("radius_m", BridgeValue::F64(obj.radius_m)),
        ("grid_radius_m", BridgeValue::F64(obj.grid_radius_m)),
        ("min_standoff_m", BridgeValue::F64(obj.min_standoff_m())),
        (
            "grid_center_m",
            BridgeValue::Vec3([
                grid_center.x as f32,
                grid_center.y as f32,
                grid_center.z as f32,
            ]),
        ),
        (
            "grid_center_m_f64",
            BridgeValue::F64Triplet([grid_center.x, grid_center.y, grid_center.z]),
        ),
        (
            "anchor_mode",
            BridgeValue::Str(anchor_mode_name(&obj.anchor_mode).to_owned()),
        ),
    ];
    match &obj.kind {
        SpaceObjectKind::Star { corona_m } => {
            felder.push(("corona_m", BridgeValue::F64(*corona_m)));
        }
        SpaceObjectKind::Planet {
            atmosphere_m,
            color,
            has_rings,
        } => {
            felder.push(("atmosphere_m", BridgeValue::F64(*atmosphere_m)));
            felder.push(("color", BridgeValue::Color(*color)));
            felder.push(("has_rings", BridgeValue::Bool(*has_rings)));
        }
        SpaceObjectKind::Moon { parent_id } => {
            felder.push(("parent_id", BridgeValue::Str(parent_id.clone())));
        }
        SpaceObjectKind::AsteroidBelt {
            asteroid_count,
            ore_focus,
        } => {
            felder.push((
                "asteroid_count",
                BridgeValue::I64(i64::from(*asteroid_count)),
            ));
            felder.push(("ore_focus", BridgeValue::StrList(ore_focus.clone())));
        }
        SpaceObjectKind::Stargate {
            target_system_id,
            target_object_id,
        } => {
            felder.push((
                "target_system_id",
                BridgeValue::Str(target_system_id.clone()),
            ));
            felder.push((
                "target_object_id",
                BridgeValue::Str(target_object_id.clone()),
            ));
        }
        SpaceObjectKind::Station | SpaceObjectKind::Beacon => {}
    }
    felder
}

/// Baut das Godot-Dictionary eines [`SpaceObject`] (FFI-Shell — läuft nur
/// in der Engine; die Projektionslogik liegt in [`space_object_fields`]).
pub fn space_object_dictionary(obj: &SpaceObject) -> VarDictionary {
    let mut dict = VarDictionary::new();
    for (schluessel, bridge_wert) in space_object_fields(obj) {
        match bridge_wert {
            BridgeValue::Str(text) => {
                dict.set(schluessel, text.as_str());
            }
            BridgeValue::F64(wert) => {
                dict.set(schluessel, wert);
            }
            BridgeValue::I64(wert) => {
                dict.set(schluessel, wert);
            }
            BridgeValue::Bool(wert) => {
                dict.set(schluessel, wert);
            }
            BridgeValue::Vec3([x, y, z]) => {
                dict.set(schluessel, Vector3::new(x, y, z));
            }
            BridgeValue::Color([r, g, b]) => {
                dict.set(schluessel, Color::from_rgb(r, g, b));
            }
            BridgeValue::F64Triplet(werte) => {
                // PackedArray<T> hat `ToGodot::Pass = ByRef` (godot-core
                // 0.5.6) -> als `&T` in das Dictionary legen.
                dict.set(schluessel, &PackedFloat64Array::from(werte.to_vec()));
            }
            BridgeValue::StrList(liste) => {
                let werte: Vec<GString> = liste
                    .into_iter()
                    .map(|text| GString::from(text.as_str()))
                    .collect();
                dict.set(schluessel, &PackedStringArray::from(werte));
            }
        }
    }
    dict
}

/// Projiziert alle [`SpaceObject`]s in ein Godot-VarArray aus
/// Dictionaries (Reihenfolge wie `GameCatalog::all_space_objects`:
/// sortiert nach `(system_id, id)`).
pub fn space_objects_to_var_array(objekte: &[SpaceObject]) -> VarArray {
    let mut array = VarArray::new();
    for obj in objekte {
        array.push(&space_object_dictionary(obj));
    }
    array
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Testobjekt (Centered-Anker, Radius 1_000, Grid der Art-Leitlinie).
    fn objekt(id: &str, kind: SpaceObjectKind, position_m: [f64; 3]) -> SpaceObject {
        SpaceObject {
            id: id.to_owned(),
            name: format!("Objekt {id}"),
            system_id: "sirius_prime".to_owned(),
            position_m,
            radius_m: 1_000.0,
            grid_radius_m: SpaceObject::default_grid_radius_for_kind(&kind),
            anchor_mode: GridAnchorMode::Centered,
            kind,
        }
    }

    /// Wert eines Keys (Panik, wenn er in der Projektion fehlt).
    fn wert<'a>(felder: &'a [(&'static str, BridgeValue)], key: &str) -> &'a BridgeValue {
        felder
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| v)
            .unwrap_or_else(|| panic!("Key {key} fehlt"))
    }

    #[test]
    fn kind_und_anker_namen_sind_vollstaendig() {
        assert_eq!(kind_name(&SpaceObjectKind::Star { corona_m: 0.0 }), "star");
        let planet = SpaceObjectKind::Planet {
            atmosphere_m: 0.0,
            color: [0.0; 3],
            has_rings: false,
        };
        assert_eq!(kind_name(&planet), "planet");
        let mond = SpaceObjectKind::Moon {
            parent_id: String::new(),
        };
        assert_eq!(kind_name(&mond), "moon");
        let guertel = SpaceObjectKind::AsteroidBelt {
            asteroid_count: 0,
            ore_focus: Vec::new(),
        };
        assert_eq!(kind_name(&guertel), "asteroid_belt");
        assert_eq!(kind_name(&SpaceObjectKind::Station), "station");
        let tor = SpaceObjectKind::Stargate {
            target_system_id: String::new(),
            target_object_id: String::new(),
        };
        assert_eq!(kind_name(&tor), "stargate");
        assert_eq!(kind_name(&SpaceObjectKind::Beacon), "beacon");
        assert_eq!(anchor_mode_name(&GridAnchorMode::Centered), "centered");
        let surface = GridAnchorMode::Surface {
            offset_dir: [0.0, 1.0, 0.0],
            margin_m: 0.0,
        };
        assert_eq!(anchor_mode_name(&surface), "surface");
    }

    #[test]
    fn stern_projiziert_gemeinsame_und_art_spezifische_schluessel() {
        // 1.5e11 + 12345.0 ist in f32 nicht darstellbar — der f64-Triplet
        // muss die Weltkoordinate bit-identisch tragen.
        let position = [1.5e11 + 12345.0, -2.0e9, 7.0];
        let stern = SpaceObjectKind::Star {
            corona_m: 2_000_000.0,
        };
        let obj = objekt("sirius_prime_star", stern, position);
        let felder = space_object_fields(&obj);
        let schluessel: Vec<&str> = felder.iter().map(|(k, _)| *k).collect();
        assert_eq!(
            schluessel,
            [
                "id",
                "name",
                "system_id",
                "kind",
                "position_m",
                "position_m_f64",
                "radius_m",
                "grid_radius_m",
                "min_standoff_m",
                "grid_center_m",
                "grid_center_m_f64",
                "anchor_mode",
                "corona_m",
            ]
        );
        assert_eq!(
            wert(&felder, "id"),
            &BridgeValue::Str("sirius_prime_star".to_owned())
        );
        assert_eq!(
            wert(&felder, "name"),
            &BridgeValue::Str("Objekt sirius_prime_star".to_owned())
        );
        assert_eq!(
            wert(&felder, "system_id"),
            &BridgeValue::Str("sirius_prime".to_owned())
        );
        assert_eq!(wert(&felder, "kind"), &BridgeValue::Str("star".to_owned()));
        assert_eq!(
            wert(&felder, "position_m_f64"),
            &BridgeValue::F64Triplet(position)
        );
        assert_eq!(
            wert(&felder, "position_m"),
            &BridgeValue::Vec3([position[0] as f32, position[1] as f32, position[2] as f32])
        );
        assert_eq!(wert(&felder, "radius_m"), &BridgeValue::F64(1_000.0));
        // Stern: kein Grid (default_grid_radius_for_kind == 0.0).
        assert_eq!(wert(&felder, "grid_radius_m"), &BridgeValue::F64(0.0));
        assert_eq!(
            wert(&felder, "min_standoff_m"),
            &BridgeValue::F64(1_000.0 + 2_000_000.0 + 10_000.0)
        );
        // Centered-Anker: Grid-Zentrum == Position (auch in f64).
        assert_eq!(
            wert(&felder, "grid_center_m_f64"),
            &BridgeValue::F64Triplet(position)
        );
        assert_eq!(
            wert(&felder, "anchor_mode"),
            &BridgeValue::Str("centered".to_owned())
        );
        assert_eq!(wert(&felder, "corona_m"), &BridgeValue::F64(2_000_000.0));
    }

    #[test]
    fn planet_mond_guertel_und_tor_bringen_ihre_spezifischen_felder() {
        let planet = objekt(
            "sirius_prime_p1",
            SpaceObjectKind::Planet {
                atmosphere_m: 80_000.0,
                color: [0.45, 0.6, 0.95],
                has_rings: false,
            },
            [3.0e10, 0.0, 0.0],
        );
        let felder = space_object_fields(&planet);
        assert_eq!(
            wert(&felder, "kind"),
            &BridgeValue::Str("planet".to_owned())
        );
        assert_eq!(wert(&felder, "atmosphere_m"), &BridgeValue::F64(80_000.0));
        assert_eq!(
            wert(&felder, "color"),
            &BridgeValue::Color([0.45, 0.6, 0.95])
        );
        assert_eq!(wert(&felder, "has_rings"), &BridgeValue::Bool(false));
        let mond = objekt(
            "sirius_prime_p1_m1",
            SpaceObjectKind::Moon {
                parent_id: "sirius_prime_p1".to_owned(),
            },
            [3.0e10, 0.0, 0.0],
        );
        let felder = space_object_fields(&mond);
        assert_eq!(wert(&felder, "kind"), &BridgeValue::Str("moon".to_owned()));
        assert_eq!(
            wert(&felder, "parent_id"),
            &BridgeValue::Str("sirius_prime_p1".to_owned())
        );
        let guertel = objekt(
            "sirius_prime_belt",
            SpaceObjectKind::AsteroidBelt {
                asteroid_count: 10,
                ore_focus: Vec::new(),
            },
            [5.2e10, 0.0, 0.0],
        );
        let felder = space_object_fields(&guertel);
        assert_eq!(
            wert(&felder, "kind"),
            &BridgeValue::Str("asteroid_belt".to_owned())
        );
        assert_eq!(wert(&felder, "asteroid_count"), &BridgeValue::I64(10));
        assert_eq!(
            wert(&felder, "ore_focus"),
            &BridgeValue::StrList(Vec::new())
        );
        let tor = objekt(
            "sirius_prime_gate_sol_alpha",
            SpaceObjectKind::Stargate {
                target_system_id: "sol_alpha".to_owned(),
                target_object_id: "sol_alpha_gate_outer".to_owned(),
            },
            [-1.4e11, 0.0, 0.0],
        );
        let felder = space_object_fields(&tor);
        assert_eq!(
            wert(&felder, "kind"),
            &BridgeValue::Str("stargate".to_owned())
        );
        assert_eq!(
            wert(&felder, "target_system_id"),
            &BridgeValue::Str("sol_alpha".to_owned())
        );
        assert_eq!(
            wert(&felder, "target_object_id"),
            &BridgeValue::Str("sol_alpha_gate_outer".to_owned())
        );
    }

    #[test]
    fn station_und_beacon_ohne_zusatzfelder() {
        for kind in [SpaceObjectKind::Station, SpaceObjectKind::Beacon] {
            let obj = objekt("test_objekt", kind, [0.0, 0.0, 0.0]);
            let felder = space_object_fields(&obj);
            assert_eq!(felder.len(), 12, "{} trägt Zusatzfelder", obj.id);
        }
    }

    #[test]
    fn surface_anker_grid_center_f64_exakt() {
        // Planet-Standoff = 1_000 (Radius) + 80_000 (Atmo) + 5_000 (fest);
        // Grid-Zentrum exakt auf standoff + margin = 91_000 über dem Kern.
        let mut obj = objekt(
            "sirius_prime_p1",
            SpaceObjectKind::Planet {
                atmosphere_m: 80_000.0,
                color: [0.0, 0.0, 0.0],
                has_rings: false,
            },
            [1.0e11, 2.0e9, 3.0e9],
        );
        obj.anchor_mode = GridAnchorMode::Surface {
            offset_dir: [0.0, 1.0, 0.0],
            margin_m: 5_000.0,
        };
        let felder = space_object_fields(&obj);
        assert_eq!(
            wert(&felder, "anchor_mode"),
            &BridgeValue::Str("surface".to_owned())
        );
        assert_eq!(
            wert(&felder, "grid_center_m_f64"),
            &BridgeValue::F64Triplet([1.0e11, 2.0e9 + 91_000.0, 3.0e9])
        );
        // Selbstkonsistenz mit der geteilten Berechnung in space.rs.
        let center = obj.grid_center_m();
        assert_eq!(
            wert(&felder, "grid_center_m_f64"),
            &BridgeValue::F64Triplet([center.x, center.y, center.z])
        );
    }
}
