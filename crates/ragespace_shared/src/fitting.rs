//! Fitting-Logik: Ausrüstung von Schiffen mit Modul-Vorlagen
//! (Prompt 4.1, v0.4.0).
//!
//! Ein [`ShipFitting`] belegt die High-/Mid-/Low-Slots eines
//! [`ShipTemplate`](crate::templates::ShipTemplate) mit Modul-IDs aus dem
//! [`GameCatalog`](crate::templates::GameCatalog). [`validate_fitting`] ist
//! eine **reine, deterministische** Funktion: sie prüft Slot-Grenzen,
//! Slot-Typen, unbekannte Modul-IDs sowie die Ressourcen-Limits Powergrid,
//! CPU und Capacitor — und berechnet daraus die [`EffectiveShipStats`]
//! (inkl. Effective-Masse = Leermasse + Summe der Modulmassen).
//!
//! Die Validierung ist strikt serverautoritär: `ragespace_server` wendet
//! sie auf [`crate::messages::ClientMessage::UpdateFitting`] an und
//! antwortet mit [`crate::messages::ServerMessage::FittingResult`];
//! der Client validiert nie selbst.

use serde::{Deserialize, Serialize};

use crate::templates::{GameCatalog, ShipTemplate, SlotType};

/// Ein Fitting: welche Module in welchen Slots sitzen.
//
/// Pro Slot-Kategorie eine Liste, deren Index die Slot-Nummer ist;
/// `None` = Slot bleibt frei. Eine Liste darf **kürzer** sein als die
/// Slot-Anzahl der Schiffsvorlage (die übrigen Slots gelten dann als
/// frei); eine **längere** Liste ist ungültig und wird von
/// [`validate_fitting`] mit [`FittingError::SlotOutOfBounds`] abgelehnt.
/// (Schutz gegen manipulierte Clients: es wird nie über die Liste
/// hinweggegriffen, bevor ihre Länge geprüft ist.)
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ShipFitting {
    /// High-Slots (Index 0..=Anzahl High-Slots der Vorlage).
    pub high: Vec<Option<String>>,
    /// Mid-Slots.
    pub mid: Vec<Option<String>>,
    /// Low-Slots.
    pub low: Vec<Option<String>>,
}

impl ShipFitting {
    /// `true`, wenn kein einziger Slot mit einem Modul belegt ist.
    pub fn is_empty(&self) -> bool {
        self.high
            .iter()
            .chain(self.mid.iter())
            .chain(self.low.iter())
            .all(|slot| slot.is_none())
    }

    /// Anzahl belegter Slots über alle Kategorien.
    pub fn filled_count(&self) -> usize {
        fn filled(slots: &[Option<String>]) -> usize {
            slots.iter().filter(|slot| slot.is_some()).count()
        }
        filled(&self.high) + filled(&self.mid) + filled(&self.low)
    }
}

/// Fehler einer ungültigen Fitting-Validierung (Prompt 4.1).
//
/// Wird serverseitig erzeugt und als `String` (via [`std::string::ToString`])
/// im [`crate::messages::ServerMessage::FittingResult`] an den Client
/// übermittelt — das Wire-Format trägt deshalb keine strukturierten
/// Fehlerdaten.
#[derive(Debug, Clone, PartialEq)]
pub enum FittingError {
    /// In einem Slot sitzt eine Modul-ID, die nicht im Katalog existiert.
    UnknownModule {
        /// Slot-Kategorie des Problems.
        slot: SlotType,
        /// Slot-Index (0-basiert).
        index: usize,
        /// Die unbekannte Modul-ID.
        module_id: String,
    },
    /// Die Fitting-Liste einer Kategorie ist länger als die Slot-Anzahl
    /// der Schiffsvorlage (manipulierte oder fehlerhafte Daten).
    SlotOutOfBounds {
        /// Slot-Kategorie des Problems.
        slot: SlotType,
        /// Erster nicht mehr existenter Index (0-basiert).
        index: usize,
        /// Verfügbare Slots dieser Kategorie laut Vorlage.
        available: u8,
    },
    /// Das Modul passt laut [`SlotType`] nicht in den belegten Slot.
    InvalidSlotType {
        /// Die versuchte Modul-ID.
        module_id: String,
        /// Kategorie, für die das Modul laut Vorlage gebaut ist.
        found: SlotType,
        /// Kategorie des tatsächlich belegten Slots.
        required: SlotType,
    },
    /// Die Summe des Powergrid-Verbrauchs übersteigt die Erzeugung.
    InsufficientPowerGrid {
        /// Benötigte Leistung in MW.
        used_mw: f32,
        /// Verfügbare Leistung in MW.
        max_mw: f32,
    },
    /// Die Summe der CPU-Belegung übersteigt die Leistung.
    InsufficientCpu {
        /// Benötigte CPU in TeraFLOPS.
        used_tf: f32,
        /// Verfügbare CPU in TeraFLOPS.
        max_tf: f32,
    },
    /// Die Summe der Capacitor-Kosten übersteigt den Puffer.
    InsufficientCapacitor {
        /// Benötigte Energie in GJ.
        used_gj: f32,
        /// Verfügbare Energie in GJ.
        max_gj: f32,
    },
}
/// Slot-Name für Fehlermeldungen (High/Mid/Low).
fn slot_name(slot: SlotType) -> &'static str {
    match slot {
        SlotType::High => "High",
        SlotType::Mid => "Mid",
        SlotType::Low => "Low",
    }
}

impl std::fmt::Display for FittingError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownModule {
                slot,
                index,
                module_id,
            } => write!(
                f,
                "Unbekanntes Modul '{module_id}' in {}-Slot #{index} — nicht im Katalog gefunden",
                slot_name(*slot),
            ),
            Self::SlotOutOfBounds {
                slot,
                index,
                available,
            } => write!(
                f,
                "{}-Slot #{index} existiert nicht — die Vorlage bietet nur {available} Slots",
                slot_name(*slot),
            ),
            Self::InvalidSlotType {
                module_id,
                found,
                required,
            } => write!(
                f,
                "Modul '{module_id}' passt nicht in den {}-Slot (gehört zu {}-Slots)",
                slot_name(*required),
                slot_name(*found),
            ),
            Self::InsufficientPowerGrid { used_mw, max_mw } => write!(
                f,
                "Powergrid-Überlast: {used_mw} MW benötigt, nur {max_mw} MW verfügbar"
            ),
            Self::InsufficientCpu { used_tf, max_tf } => write!(
                f,
                "CPU-Überlast: {used_tf} TFLOPS benötigt, nur {max_tf} TFLOPS verfügbar"
            ),
            Self::InsufficientCapacitor { used_gj, max_gj } => write!(
                f,
                "Capacitor-Überlast: {used_gj} GJ Kosten, nur {max_gj} GJ Puffer verfügbar"
            ),
        }
    }
}

impl std::error::Error for FittingError {}

/// Effektiv-Werte eines validierten Fittings (Prompt 4.1).
//
/// Rein berechnet aus [`ShipTemplate`] + [`ShipFitting`] +
/// [`GameCatalog`] (siehe [`validate_fitting`]). Der Server nutzt
/// `mass_kg` für die Flugphysik und sendet die Werte im
/// [`crate::messages::ServerMessage::FittingResult`] an den Client
/// (passende UI folgt in Prompt 4.3).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EffectiveShipStats {
    /// `id` der Schiffsvorlage, für die das Fitting gilt.
    pub ship_id: String,
    /// Effective-Masse in kg: Leermasse der Vorlage + Summe der
    /// Modulmassen (fehlende Angaben zählen als 0 kg).
    pub mass_kg: f32,
    /// Summe des Powergrid-Verbrauchs aller montierten Module in MW.
    pub powergrid_used_mw: f32,
    /// Powergrid-Erzeugung der Schiffsvorlage in MW.
    pub powergrid_max_mw: f32,
    /// Summe der CPU-Belegung aller montierten Module in TeraFLOPS.
    pub cpu_used_tf: f32,
    /// CPU-Leistung der Schiffsvorlage in TeraFLOPS.
    pub cpu_max_tf: f32,
    /// Summe der Capacitor-Kosten aller montierten Module in GJ.
    pub capacitor_used_gj: f32,
    /// Capacitor-Puffer der Schiffsvorlage in GJ.
    pub capacitor_max_gj: f32,
    /// Belegte High-Slots.
    pub high_used: u8,
    /// Belegte Mid-Slots.
    pub mid_used: u8,
    /// Belegte Low-Slots.
    pub low_used: u8,
    /// Belegte Slots insgesamt (Summe der drei Kategorien).
    pub total_modules: u8,
}
/// Validiert `fitting` gegen die Schiffsvorlage `template` und den
/// [`GameCatalog`] (Modul-Nachschlage) — reine, deterministische Funktion
/// ohne Seiteneffekte.
//
/// Prüfreihenfolge (deterministisch, hier dokumentiert):
/// 1. Strukturelle Prüfung pro Kategorie in der festen Reihenfolge
///    **High, Mid, Low**, pro Kategorie aufsteigend nach Slot-Index:
///    - Listenlänge > Slot-Anzahl der Vorlage =>
///      [`FittingError::SlotOutOfBounds`],
///    - unbekannte Modul-ID => [`FittingError::UnknownModule`],
///    - Slot-Typ-Abweichung => [`FittingError::InvalidSlotType`].
/// 2. Ressourcen-Limits in der festen Reihenfolge **Powergrid, CPU,
///    Capacitor** (exakte Übereinstimmung gilt als passt).
///
/// Bei Erfolg werden die [`EffectiveShipStats`] berechnet
/// (`mass_kg` = Leermasse + Summe der Modulmassen). Ein leeres Fitting
/// ist gültig (Stammdaten ohne Module).
pub fn validate_fitting(
    template: &ShipTemplate,
    fitting: &ShipFitting,
    catalog: &GameCatalog,
) -> Result<EffectiveShipStats, FittingError> {
    let mut powergrid_used_mw = 0.0_f32;
    let mut cpu_used_tf = 0.0_f32;
    let mut capacitor_used_gj = 0.0_f32;
    let mut module_mass_kg = 0.0_f32;
    let (mut high_used, mut mid_used, mut low_used) = (0_u8, 0_u8, 0_u8);

    // 1) Strukturelle Prüfung aller belegten Slots (feste Kategorien-
    //    Reihenfolge, pro Kategorie aufsteigender Index).
    let categories: [(SlotType, &Vec<Option<String>>, u8); 3] = [
        (SlotType::High, &fitting.high, template.slots.high),
        (SlotType::Mid, &fitting.mid, template.slots.mid),
        (SlotType::Low, &fitting.low, template.slots.low),
    ];
    for (slot_type, slots, available) in categories {
        if slots.len() > available as usize {
            return Err(FittingError::SlotOutOfBounds {
                slot: slot_type,
                index: available as usize,
                available,
            });
        }
        for (index, module_id) in slots.iter().enumerate() {
            let Some(module_id) = module_id else {
                continue; // Slot bleibt frei.
            };
            let module = catalog
                .module(module_id)
                .ok_or_else(|| FittingError::UnknownModule {
                    slot: slot_type,
                    index,
                    module_id: module_id.clone(),
                })?;
            if module.slot_type != slot_type {
                return Err(FittingError::InvalidSlotType {
                    module_id: module_id.clone(),
                    found: module.slot_type,
                    required: slot_type,
                });
            }
            powergrid_used_mw += module.powergrid_usage_mw;
            cpu_used_tf += module.cpu_usage_tf;
            capacitor_used_gj += module.capacitor_cost_gj;
            // Fehlende Angabe = 0 kg (Rückwärtskompatibilität, #[serde(default)]).
            module_mass_kg += module.mass_kg;
            match slot_type {
                SlotType::High => high_used += 1,
                SlotType::Mid => mid_used += 1,
                SlotType::Low => low_used += 1,
            }
        }
    }

    // 2) Ressourcen-Limits (feste Reihenfolge; Gleichheit = passt).
    if powergrid_used_mw > template.powergrid_mw {
        return Err(FittingError::InsufficientPowerGrid {
            used_mw: powergrid_used_mw,
            max_mw: template.powergrid_mw,
        });
    }
    if cpu_used_tf > template.cpu_tf {
        return Err(FittingError::InsufficientCpu {
            used_tf: cpu_used_tf,
            max_tf: template.cpu_tf,
        });
    }
    if capacitor_used_gj > template.capacitor_gj {
        return Err(FittingError::InsufficientCapacitor {
            used_gj: capacitor_used_gj,
            max_gj: template.capacitor_gj,
        });
    }

    Ok(EffectiveShipStats {
        ship_id: template.id.clone(),
        mass_kg: template.mass_kg + module_mass_kg,
        powergrid_used_mw,
        powergrid_max_mw: template.powergrid_mw,
        cpu_used_tf,
        cpu_max_tf: template.cpu_tf,
        capacitor_used_gj,
        capacitor_max_gj: template.capacitor_gj,
        high_used,
        mid_used,
        low_used,
        // Saturating: die Summe darf selbst bei theoretisch riesigen
        // Slot-Anzahlen niemals überlaufen.
        total_modules: high_used.saturating_add(mid_used).saturating_add(low_used),
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec::{decode, encode};
    use crate::templates::{ModuleTemplate, ShipSlots};

    /// Workspace-Root-Assets (`crates/ragespace_shared/../../assets_data`);
    /// deterministisch, unabhängig vom CWD des Test-Läufers.
    const ASSETS_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets_data");

    /// Echtes Startschiff aus `assets_data/` (CWD-unabhängig über
    /// `CARGO_MANIFEST_DIR`): 3 High-/2 Mid-/4 Low-Slots, 120 t Leermasse,
    /// 20 MW, 5 TFLOPS, 40 GJ.
    fn frigate() -> ShipTemplate {
        ShipTemplate::load_from_file(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets_data/ships/frigate_01.ron",
        ))
        .expect("assets_data/ships/frigate_01.ron muss parsebar sein")
    }

    /// Echter Katalog aus `assets_data/` (frigate_01 + laser_01).
    fn katalog() -> GameCatalog {
        GameCatalog::load_from_dir(ASSETS_DIR).expect("assets_data/ muss parsebar sein")
    }

    /// Fitting mit drei Lasern in den High-Slots — das gültige
    /// Voll-Fitting von Prompt 4.1 (3 × 2 MW, 3 × 0,5 TFLOPS, 3 × 1 GJ,
    /// 3 × 2500 kg).
    fn drei_laser() -> ShipFitting {
        ShipFitting {
            high: vec![
                Some("laser_01".to_string()),
                Some("laser_01".to_string()),
                Some("laser_01".to_string()),
            ],
            mid: Vec::new(),
            low: Vec::new(),
        }
    }

    #[test]
    fn gueltiges_fitting_mit_drei_lasern() {
        let fitting = drei_laser();
        let stats =
            validate_fitting(&frigate(), &fitting, &katalog()).expect("3 Laser müssen passen");
        assert_eq!(stats.ship_id, "frigate_01");
        assert_eq!(stats.high_used, 3);
        assert_eq!(stats.mid_used, 0);
        assert_eq!(stats.low_used, 0);
        assert_eq!(stats.total_modules, 3);
        assert_eq!(stats.powergrid_used_mw, 6.0);
        assert_eq!(stats.powergrid_max_mw, 20.0);
        assert_eq!(stats.cpu_used_tf, 1.5);
        assert_eq!(stats.cpu_max_tf, 5.0);
        assert_eq!(stats.capacitor_used_gj, 3.0);
        assert_eq!(stats.capacitor_max_gj, 40.0);
        // Effective-Masse: 120 t Leermasse + 3 × 2,5 t Laser = 127,5 t.
        assert_eq!(stats.mass_kg, 127500.0);
        assert_eq!(fitting.filled_count(), 3);
        assert!(!fitting.is_empty());
    }

    #[test]
    fn leeres_fitting_ist_gueltig_und_liefert_stammdaten() {
        let leer = ShipFitting::default();
        assert!(leer.is_empty());
        assert_eq!(leer.filled_count(), 0);
        let stats = validate_fitting(&frigate(), &leer, &katalog())
            .expect("Ein leeres Fitting muss gültig sein");
        assert_eq!(stats.total_modules, 0);
        assert_eq!(stats.mass_kg, 120000.0);
        assert_eq!(stats.powergrid_used_mw, 0.0);
        assert_eq!(stats.cpu_used_tf, 0.0);
        assert_eq!(stats.capacitor_used_gj, 0.0);
    }

    #[test]
    fn kuerzere_liste_ist_gueltig_frei_slots_bleiben_frei() {
        // Nur 1 von 3 High-Slots belegt — die übrigen gelten als frei.
        let fitting = ShipFitting {
            high: vec![Some("laser_01".to_string())],
            ..Default::default()
        };
        let stats = validate_fitting(&frigate(), &fitting, &katalog())
            .expect("1 von 3 High-Slots belegt muss gültig sein");
        assert_eq!(stats.high_used, 1);
        assert_eq!(stats.total_modules, 1);
        assert_eq!(stats.mass_kg, 122500.0);
    }

    #[test]
    fn falscher_slot_typ_wird_abgelehnt() {
        // laser_01 ist ein High-Modul — in einen Mid-Slot darf es nicht.
        let fitting = ShipFitting {
            mid: vec![Some("laser_01".to_string())],
            ..Default::default()
        };
        match validate_fitting(&frigate(), &fitting, &katalog()) {
            Err(FittingError::InvalidSlotType {
                module_id,
                found,
                required,
            }) => {
                assert_eq!(module_id, "laser_01");
                assert_eq!(found, SlotType::High);
                assert_eq!(required, SlotType::Mid);
            }
            other => panic!("Falsches Ergebnis: {other:?}"),
        }
    }

    #[test]
    fn zu_viele_eintraege_pro_kategorie_wird_abgelehnt() {
        // 4 High-Einträge auf einer Vorlage mit nur 3 High-Slots: die
        // Liste ist länger als die Slot-Anzahl (manipulierter Client).
        let fitting = ShipFitting {
            high: vec![
                Some("laser_01".to_string()),
                Some("laser_01".to_string()),
                Some("laser_01".to_string()),
                Some("laser_01".to_string()),
            ],
            ..Default::default()
        };
        match validate_fitting(&frigate(), &fitting, &katalog()) {
            Err(FittingError::SlotOutOfBounds {
                slot,
                index,
                available,
            }) => {
                assert_eq!(slot, SlotType::High);
                assert_eq!(index, 3);
                assert_eq!(available, 3);
            }
            other => panic!("Falsches Ergebnis: {other:?}"),
        }
    }
    #[test]
    fn unbekanntes_modul_wird_abgelehnt() {
        let fitting = ShipFitting {
            high: vec![Some("gibt_es_nicht".to_string())],
            ..Default::default()
        };
        match validate_fitting(&frigate(), &fitting, &katalog()) {
            Err(FittingError::UnknownModule {
                slot,
                index,
                module_id,
            }) => {
                assert_eq!(slot, SlotType::High);
                assert_eq!(index, 0);
                assert_eq!(module_id, "gibt_es_nicht");
            }
            other => panic!("Falsches Ergebnis: {other:?}"),
        }
    }

    #[test]
    fn powergrid_overload_wird_abgelehnt() {
        // Synthetische Vorlage: 3 Laser = 6 MW > 3 MW Erzeugung.
        let eng = ShipTemplate {
            id: "eng_grid".to_string(),
            // v0.5.2: Frachtraum für den Powergrid-Test irrelevant.
            cargo_capacity_kg: 0.0,
            name: "Enge Powergrid".to_string(),
            mass_kg: 1000.0,
            max_thrust_n: 1000.0,
            angular_accel_rad_s2: 1.0,
            max_speed_m_s: 100.0,
            inertia_damping: 0.9,
            powergrid_mw: 3.0,
            cpu_tf: 10.0,
            capacitor_gj: 10.0,
            max_shield_hp: 100.0,
            max_armor_hp: 200.0,
            max_hull_hp: 300.0,
            slots: ShipSlots {
                high: 3,
                mid: 0,
                low: 0,
            },
        };
        match validate_fitting(&eng, &drei_laser(), &katalog()) {
            Err(FittingError::InsufficientPowerGrid { used_mw, max_mw }) => {
                assert_eq!(used_mw, 6.0);
                assert_eq!(max_mw, 3.0);
            }
            other => panic!("Falsches Ergebnis: {other:?}"),
        }
    }

    #[test]
    fn cpu_overload_wird_abgelehnt() {
        // Synthetische Vorlage: 3 Laser = 1,5 TFLOPS > 1,0 TFLOPS.
        let eng = ShipTemplate {
            id: "eng_cpu".to_string(),
            // v0.5.2: Frachtraum für den CPU-Test irrelevant.
            cargo_capacity_kg: 0.0,
            name: "Enge CPU".to_string(),
            mass_kg: 1000.0,
            max_thrust_n: 1000.0,
            angular_accel_rad_s2: 1.0,
            max_speed_m_s: 100.0,
            inertia_damping: 0.9,
            powergrid_mw: 20.0,
            cpu_tf: 1.0,
            capacitor_gj: 10.0,
            max_shield_hp: 100.0,
            max_armor_hp: 200.0,
            max_hull_hp: 300.0,
            slots: ShipSlots {
                high: 3,
                mid: 0,
                low: 0,
            },
        };
        match validate_fitting(&eng, &drei_laser(), &katalog()) {
            Err(FittingError::InsufficientCpu { used_tf, max_tf }) => {
                assert_eq!(used_tf, 1.5);
                assert_eq!(max_tf, 1.0);
            }
            other => panic!("Falsches Ergebnis: {other:?}"),
        }
    }

    #[test]
    fn capacitor_overload_wird_abgelehnt() {
        // Synthetische Vorlage: 3 Laser = 3 GJ Kosten > 2 GJ Puffer.
        let eng = ShipTemplate {
            id: "eng_cap".to_string(),
            // v0.5.2: Frachtraum für den Capacitor-Test irrelevant.
            cargo_capacity_kg: 0.0,
            name: "Enger Capacitor".to_string(),
            mass_kg: 1000.0,
            max_thrust_n: 1000.0,
            angular_accel_rad_s2: 1.0,
            max_speed_m_s: 100.0,
            inertia_damping: 0.9,
            powergrid_mw: 20.0,
            cpu_tf: 10.0,
            capacitor_gj: 2.0,
            max_shield_hp: 100.0,
            max_armor_hp: 200.0,
            max_hull_hp: 300.0,
            slots: ShipSlots {
                high: 3,
                mid: 0,
                low: 0,
            },
        };
        match validate_fitting(&eng, &drei_laser(), &katalog()) {
            Err(FittingError::InsufficientCapacitor { used_gj, max_gj }) => {
                assert_eq!(used_gj, 3.0);
                assert_eq!(max_gj, 2.0);
            }
            other => panic!("Falsches Ergebnis: {other:?}"),
        }
    }
    #[test]
    fn modul_ohne_masse_traegt_null_bei() {
        // Ein Modul ohne `mass_kg`-Angabe zählt mit 0 kg in die
        // Effective-Masse (Rückwärtskompatibilität für Altdaten).
        let mut catalog = GameCatalog::new();
        catalog.insert_module(
            ModuleTemplate::from_ron_str(
                r#"(id: "schwer_01", name: "Schwer", slot_type: Low, powergrid_usage_mw: 0.0, cpu_usage_tf: 0.0, capacitor_cost_gj: 0.0, mass_kg: 5000.0)"#,
            )
            .expect("RON mit mass_kg muss parsen"),
        );
        catalog.insert_module(
            ModuleTemplate::from_ron_str(
                r#"(id: "leicht_01", name: "Leicht", slot_type: Low, powergrid_usage_mw: 0.0, cpu_usage_tf: 0.0, capacitor_cost_gj: 0.0)"#,
            )
            .expect("RON ohne mass_kg muss parsen"),
        );
        let fitting = ShipFitting {
            low: vec![Some("schwer_01".to_string()), Some("leicht_01".to_string())],
            ..Default::default()
        };
        let stats = validate_fitting(&frigate(), &fitting, &catalog)
            .expect("2 Low-Module auf 4 Low-Slots müssen passen");
        assert_eq!(stats.mass_kg, 125000.0); // nur schwer_01 zählt
        assert_eq!(stats.low_used, 2);
        assert_eq!(stats.total_modules, 2);
    }

    #[test]
    fn fitting_error_formatiert_sich_als_menschlicher_text() {
        // Das Wire-Format trägt nur Strings — das Display muss
        // selbsterklärend sein; zugleich als std::error::Error nutzbar.
        let err = FittingError::UnknownModule {
            slot: SlotType::High,
            index: 2,
            module_id: "gibt_es_nicht".to_string(),
        };
        let text = err.to_string();
        assert!(
            text.contains("gibt_es_nicht"),
            "Display nennt die Modul-ID: {text}"
        );
        assert!(
            text.contains("High"),
            "Display nennt die Slot-Kategorie: {text}"
        );
        let boxed: Box<dyn std::error::Error> = Box::new(err);
        assert!(boxed.to_string().contains("gibt_es_nicht"));
    }

    #[test]
    fn fitting_und_stats_ueberstehen_den_codec_weg() {
        // Server <-> Client teilen sich `crate::codec` — beides muss
        // binär symmetrisch coden/lesbar sein.
        let fitting = drei_laser();
        let bytes = encode(&fitting).expect("encode muss klappen");
        let decoded: ShipFitting = decode(&bytes).expect("decode muss klappen");
        assert_eq!(fitting, decoded);

        let stats =
            validate_fitting(&frigate(), &fitting, &katalog()).expect("3 Laser müssen passen");
        let bytes = encode(&stats).expect("encode muss klappen");
        let decoded: EffectiveShipStats = decode(&bytes).expect("decode muss klappen");
        assert_eq!(stats, decoded);
    }
}
