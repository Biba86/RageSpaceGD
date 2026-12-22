//! Deterministische 6-DOF-Flugphysik (Schritt 2.2, v0.2.1).
//!
//! Reine, serverseitige Simulation: [`step_ship_physics`] treibt den
//! dynamischen Zustand eines Schiffes ([`ShipPhysicsState`]) auf Basis
//! seiner [`ShipTemplate`]-Stammwerte (Masse, Schub, Trägheitsdämpfer)
//! und des Steuer-Inputs ([`FlightInput`]) um einen festen Zeitschritt
//! `dt` weiter. Dieselbe Funktion nutzen den Tick-Loop des Servers und
//! die Unit-Tests — dadurch ist die Simulation deterministisch und
//! reproduzierbar.
//!
//! ## Koordinatensystem (rechtshändig, wie in Godot/Glam)
//!
//! - `-Z` = Bug-/Vorwärts-Richtung des Schiffes,
//! - `+X` = Steuerbord (rechts),
//! - `+Y` = oben (Himmel).
//!
//! Der Input-Vektor [`FlightInput::rotation`] steuert die
//! Rotations**beschleunigung** im lokalen Schiffsraum (Achswerte in
//! `[-1, 1]`): `x` = Pitch, `y` = Yaw, `z` = Roll. Die Vorzeichen
//! folgen der Right-Hand-Regel um die jeweilige lokale Achse —
//! positives Gier dreht die Bugspitze z. B. nach Backbord (Richtung
//! `-X`), da die Rotation per Post-Multiplikation
//! (`rotation * Quat::from_scaled_axis(...)`) im lokalen Raum wirkt.
//!
//! ## Integrationsreihenfolge (pro Zeitschritt `dt > 0`)
//!
//! 1. Input beikomponentenweise auf `[-1, 1]` klemmen (Schutz gegen
//!    ungültige Client-Werte — eine einzige Wahrheit für Server und
//!    Tests; der Server muss also nicht vorab validieren),
//! 2. Winkelbeschleunigung aus `angular_accel_rad_s2` bilden,
//!    Dämpfung anwenden und den Quaternionen integrieren,
//! 3. Schub im lokalen Raum in die Weltrichtung drehen,
//!    `a = F / mass_kg`, Geschwindigkeit semi-implizit integrating,
//! 4. Trägheitsdämpfer **kontinuierlich** auf `velocity` und
//!    `angular_velocity` wirken lassen (Faktor
//!    `1 - inertia_damping * dt`, abgesichert auf `>= 0`),
//! 5. Geschwindigkeitslimit `max_speed_m_s` strikt einhalten
//!    (`clamp_length_max`),
//! 6. Position integrating (semi-implizit: erst `velocity`, dann
//!    `position`).

use glam::{Quat, Vec3};

use crate::templates::ShipTemplate;

/// Steuer-Input eines Clients für einen Physik-Schritt (Schritt 2.2).
///
/// Alle sechs Achswerte werden von [`step_ship_physics`]
/// beikomponentenweise auf `[-1.0, 1.0]` geklemmt; Aufrufer müssen
/// nicht vorab validieren.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FlightInput {
    /// Lokaler Schubvektor: `z = -1` fährt vorwärts (Bug Richtung
    /// `-Z`), `x = +1` beschleunigt nach Steuerbord, `y = +1` nach
    /// oben.
    pub thrust: Vec3,
    /// Lokaler Rotations-Input: `x` = Pitch, `y` = Yaw, `z` = Roll
    /// (Right-Hand-Regel um die jeweilige lokale Achse).
    pub rotation: Vec3,
}

/// Dynamischer Zustand eines Schiffes (6-DOF): Position,
/// Geschwindigkeit, Orientierung und Winkelgeschwindigkeit.
#[derive(Debug, Clone, PartialEq)]
pub struct ShipPhysicsState {
    /// Welt-Position in Metern.
    pub position: Vec3,
    /// Welt-Geschwindigkeit in m/s.
    pub velocity: Vec3,
    /// Orientierung als Einheits-Quaternion
    /// (`Quat::IDENTITY` = Bug zeigt Richtung `-Z`).
    pub rotation: Quat,
    /// Winkelgeschwindigkeit in rad/s — im **lokalen** Schiffsraum
    /// (die Rotations-Integration multipliziert den Quaternion von
    /// rechts, s. Modul-Doku).
    pub angular_velocity: Vec3,
}

impl ShipPhysicsState {
    /// Ruhezustand: Nullort, keine Bewegung, keine Rotation.
    pub fn new() -> Self {
        Self {
            position: Vec3::ZERO,
            velocity: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            angular_velocity: Vec3::ZERO,
        }
    }
}

impl Default for ShipPhysicsState {
    /// Entspricht [`ShipPhysicsState::new`] — Ruhezustand.
    fn default() -> Self {
        Self::new()
    }
}

/// Treibt den Physik-Zustand [`state`] um einen festen Zeitschritt
/// `dt` Sekunden weiter (deterministisch, semi-implizite Euler-
/// Integration — die exakte Reihenfolge steht in der Modul-Doku).
///
/// * `template` — statische Stammwerte des Schiffstyps (Masse, Schub,
///   Trägheitsdämpfer, Limit),
/// * `input` — Steuer-Input des Clients (wird hier absichernd geklemmt),
/// * `dt` — Zeitschritt in Sekunden; muss positiv sein (der Server
///   nutzt den festen 30-Hz-Tick).
pub fn step_ship_physics(
    state: &mut ShipPhysicsState,
    template: &ShipTemplate,
    input: &FlightInput,
    dt: f32,
) {
    debug_assert!(
        dt > 0.0,
        "dt muss positiv sein (Server: fester Tick-Schritt)"
    );

    // 1) Input absichern: beikomponentenweise auf [-1, 1] klemmen.
    let thrust = input.thrust.map(|axis| axis.clamp(-1.0, 1.0));
    let rotation = input.rotation.map(|axis| axis.clamp(-1.0, 1.0));

    // Dämpfungsfaktor pro Schritt (inertia_damping = 1.0 wäre reibungsfrei;
    // bei sehr großem dt greift die Absicherung auf 0).
    let damping = (1.0 - template.inertia_damping * dt).max(0.0);

    // 2) Rotation: lokale Winkelbeschleunigung -> Winkelgeschwindigkeit
    //    (semi-implizit) -> Dämpfung -> Quaternion-Integration.
    state.angular_velocity += rotation * template.angular_accel_rad_s2 * dt;
    state.angular_velocity *= damping;
    state.rotation =
        (state.rotation * Quat::from_scaled_axis(state.angular_velocity * dt)).normalize();

    // 3) Translation: Schub im lokalen Raum in die Weltrichtung drehen,
    //    a = F / m, Geschwindigkeit semi-implizit integrating.
    let force = state.rotation * (thrust * template.max_thrust_n);
    state.velocity += (force / template.mass_kg) * dt;

    // 4) Trägheitsdämpfer wirkt kontinuierlich (auch unter Schub) —
    //    ohne ihn würde das Schiff im Vakuum für immer beschleunigen.
    state.velocity *= damping;

    // 5) Geschwindigkeitslimit strikt einhalten.
    state.velocity = state.velocity.clamp_length_max(template.max_speed_m_s);

    // 6) Position integrating.
    state.position += state.velocity * dt;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::templates::ShipSlots;
    use std::path::Path;

    /// Fester Zeitschritt wie im Server-Tick (30 Hz); identische Basis
    /// für Physik und Referenzintegration.
    const DT: f32 = 1.0 / 30.0;

    /// 3 Sekunden bei 30 Hz = 90 Ticks (Anforderung aus Roadmap 2.2).
    const TICKS_3S: u32 = 90;

    /// Workspace-Root-Assets; deterministisch, unabhängig vom CWD des
    /// Test-Läufers (gleiches Muster wie in `templates::tests`).
    const ASSETS_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets_data");

    /// Echtes Startschiff (`frigate_01`: 120 t, 600 kN Schub => 5 m/s²,
    /// Dämpfung 0,85, Limit 250 m/s).
    fn frigate() -> ShipTemplate {
        ShipTemplate::load_from_file(Path::new(ASSETS_DIR).join("ships/frigate_01.ron"))
            .expect("assets_data/ships/frigate_01.ron muss parsebar sein")
    }

    /// Synthetisches Testschiff ohne Dämpfung und mit niedrigem Limit:
    /// erzwingt das Aktivwerden der Geschwindigkeitsbegrenzung
    /// (a = 50 m/s², Limit 10 m/s => ab Tick 6 am Limit).
    fn fast_test_ship() -> ShipTemplate {
        ShipTemplate {
            id: "speed_limit_test".to_string(),
            name: "Speed Limit Test".to_string(),
            // v0.5.2: Frachtraum für den Physik-Test irrelevant.
            cargo_capacity_kg: 0.0,
            mass_kg: 1_000.0,
            max_thrust_n: 50_000.0,
            angular_accel_rad_s2: 1.5,
            max_speed_m_s: 10.0,
            inertia_damping: 0.0,
            powergrid_mw: 0.0,
            cpu_tf: 0.0,
            capacitor_gj: 0.0,
            // Die Kampfschicht-Werte sind für den Physik-Test irrelevant.
            max_shield_hp: 0.0,
            max_armor_hp: 0.0,
            max_hull_hp: 0.0,
            slots: ShipSlots {
                high: 0,
                mid: 0,
                low: 0,
            },
        }
    }

    /// Unabhängige Referenzintegration (f64) des Szenarios „3 s
    /// Volllast vorwärts": dieselbe Rekursion wie [`step_ship_physics`],
    /// nur in doppelter Präzision — Kalibrierungsbasis für den
    /// f32-Test. Vorwärts ist im Koordinatensystem `-Z`, die Referenz
    /// integriert daher die **vorzeichenbehaftete** Z-Achse (Beschleu-
    /// nigung negativ), nicht den Betrag.
    fn reference_3s_forward(tpl: &ShipTemplate) -> (f64, f64) {
        let dt = DT as f64;
        let damping = 1.0 - tpl.inertia_damping as f64 * dt;
        // Voller Schub Richtung -Z => signed Beschleunigung negativ.
        let accel = -(tpl.max_thrust_n as f64 / tpl.mass_kg as f64);
        let (mut velocity, mut position) = (0.0_f64, 0.0_f64);
        for _ in 0..TICKS_3S {
            velocity = (velocity + accel * dt) * damping;
            position += velocity * dt;
        }
        (position, velocity)
    }

    #[test]
    fn drei_sekunden_vorwaertsschub_erreicht_die_soll_position() {
        let tpl = frigate();
        let mut state = ShipPhysicsState::new();
        let input = FlightInput {
            thrust: Vec3::new(0.0, 0.0, -1.0),
            rotation: Vec3::ZERO,
        };
        for _ in 0..TICKS_3S {
            step_ship_physics(&mut state, &tpl, &input, DT);
        }

        // Reine -Z-Bewegung: die Querachsen exakt bei Null (kein Drift).
        assert_eq!(state.position.x, 0.0);
        assert_eq!(state.position.y, 0.0);
        assert_eq!(state.velocity.x, 0.0);
        assert_eq!(state.velocity.y, 0.0);

        // Vorwärts bedeutet negatives -Z …
        assert!(
            state.position.z < 0.0,
            "Schiff muss unter Volllast vorwärts (-Z) fliegen, war z={}",
            state.position.z
        );
        // … und geflossene Strecke wie Geschwindigkeit müssen der
        // unabhängigen f64-Referenzintegration entsprechen (f32-
        // Akkumulationsfehler nach 90 Schritten liegen weit unter 1e-3).
        let (soll_position, soll_velocity) = reference_3s_forward(&tpl);
        assert!(
            (state.position.z as f64 - soll_position).abs() < 1e-3,
            "Soll-Position verfehlt: ist {} m, soll {soll_position} m",
            state.position.z
        );
        assert!(
            (state.velocity.z as f64 - soll_velocity).abs() < 1e-3,
            "Soll-Geschwindigkeit verfehlt: ist {} m/s, soll {soll_velocity} m/s",
            state.velocity.z
        );

        // Plausibilität: Dämpfungslimit a/d ≈ 5,88 m/s, also nach 3 s
        // ~5,4 m/s — deutlich unter dem Template-Limit von 250 m/s.
        assert!(state.velocity.z.abs() <= tpl.max_speed_m_s);
        assert!(
            state.position.z.abs() < 20.0,
            "Strecke unplausibel: {} m",
            state.position.z.abs()
        );
    }

    #[test]
    fn geschwindigkeitslimit_wird_nicht_ueberschritten() {
        let input = FlightInput {
            thrust: Vec3::new(0.0, 0.0, -1.0),
            rotation: Vec3::ZERO,
        };

        // a) Fregatte unter Volllast für 20 s: jedes Tick muss unter
        //    (oder auf) dem Limit von 250 m/s bleiben.
        let tpl = frigate();
        let mut state = ShipPhysicsState::new();
        for tick in 1..=600 {
            step_ship_physics(&mut state, &tpl, &input, DT);
            assert!(
                state.velocity.length() <= tpl.max_speed_m_s,
                "Geschwindigkeitslimit in Tick {tick} verletzt: {:?}",
                state.velocity
            );
        }

        // b) Synthetisches Schiff ohne Dämpfung, Limit 10 m/s: die
        //    Begrenzung muss exakt greifen und danach auf dem Limit
        //    „reiten" (a = 50 m/s² addiert ~1,67 m/s pro Tick; nach
        //    6 Ticks wäre die rohe Geschwindigkeit > 10 m/s).
        let fast = fast_test_ship();
        let mut state = ShipPhysicsState::new();
        for tick in 1..=30 {
            step_ship_physics(&mut state, &fast, &input, DT);
            assert!(
                state.velocity.length() <= fast.max_speed_m_s + 1e-4,
                "Clamp in Tick {tick} verletzt: {:?}",
                state.velocity
            );
            if tick >= 6 {
                assert!(
                    (state.velocity.length() - fast.max_speed_m_s).abs() < 1e-3,
                    "Geschwindigkeit muss ab Tick 6 auf dem Limit liegen, war {}",
                    state.velocity.length()
                );
            }
        }
    }

    #[test]
    fn traegheitsdaempfer_bremst_ohne_schub_ab() {
        let tpl = frigate();
        let mut state = ShipPhysicsState::new();
        // Start mit 10 m/s Richtung -Z, danach kein Input mehr.
        state.velocity = Vec3::new(0.0, 0.0, -10.0);
        let input = FlightInput::default();

        let mut previous_speed = state.velocity.length();
        for _ in 0..300 {
            step_ship_physics(&mut state, &tpl, &input, DT);
            let speed = state.velocity.length();
            assert!(
                speed <= previous_speed + 1e-9,
                "Dämpfung muss monoton bremsen, war {previous_speed} -> {speed}"
            );
            previous_speed = speed;
        }

        // Theoretische Restgeschwindigkeit nach 10 s:
        // 10 * (1 - 0.85/30)^300 ≈ 0.002 m/s — praktisch Stillstand.
        assert!(
            state.velocity.length() < 0.1,
            "Dämpfer muss nach 10 s nahezu Stillstand erzeugt haben, war {:?}",
            state.velocity
        );
        // Während des Ausbremsens fließt das Schiff weiter in -Z
        // (Strecke ~11,8 m), die Querachsen bleiben exakt bei Null.
        assert_eq!(state.position.x, 0.0);
        assert_eq!(state.position.y, 0.0);
        assert!(state.position.z < -10.0);
    }

    #[test]
    fn input_clamping_deckt_achswerte_auf_eins_ab() {
        let tpl = frigate();
        let mut wild = ShipPhysicsState::new();
        let mut bounded = ShipPhysicsState::new();
        // Outside-of-range values (50/-50/7) must behave exactly like the
        // clamped reference values (1/-1/1) — the clamping happens inside
        // step_ship_physics and protects both the server and the tests.
        let wild_input = FlightInput {
            thrust: Vec3::new(50.0, -50.0, 0.5),
            rotation: Vec3::new(7.0, -7.0, 0.0),
        };
        let bounded_input = FlightInput {
            thrust: Vec3::new(1.0, -1.0, 0.5),
            rotation: Vec3::new(1.0, -1.0, 0.0),
        };
        for _ in 0..30 {
            step_ship_physics(&mut wild, &tpl, &wild_input, DT);
            step_ship_physics(&mut bounded, &tpl, &bounded_input, DT);
        }
        assert_eq!(
            wild, bounded,
            "Input outside the range must behave exactly like the clamped values"
        );
    }

    #[test]
    fn rotation_integriert_und_wird_nach_input_stopp_gedaempft() {
        let tpl = frigate();
        let mut state = ShipPhysicsState::new();
        // 2 s full-load yaw (positive = right-hand rule around +Y).
        let yaw = FlightInput {
            thrust: Vec3::ZERO,
            rotation: Vec3::new(0.0, 1.0, 0.0),
        };
        for _ in 0..60 {
            step_ship_physics(&mut state, &tpl, &yaw, DT);
        }
        assert!(
            state.angular_velocity.y > 0.0,
            "Yaw input must produce positive angular velocity, got {:?}",
            state.angular_velocity
        );
        assert_ne!(
            state.rotation,
            Quat::IDENTITY,
            "Ship must have rotated after 2 s of yaw input"
        );
        assert!(
            (state.rotation.length() - 1.0).abs() < 1e-5,
            "Quaternion must remain normalized (drift protection), was {}",
            state.rotation.length()
        );

        // Release input: damping must reduce the angular velocity
        // monotonically (after 4 s almost completely braked; terminal
        // ω ≈ 1.5/0.85 ≈ 1.76 rad/s).
        let idle = FlightInput::default();
        let mut previous = state.angular_velocity.length();
        for _ in 0..120 {
            step_ship_physics(&mut state, &tpl, &idle, DT);
            let speed = state.angular_velocity.length();
            assert!(
                speed <= previous + 1e-9,
                "Damping must brake monotonically after input release, was {previous} -> {speed}"
            );
            previous = speed;
        }
        assert!(
            state.angular_velocity.length() < 0.1,
            "Damping must nearly bring the angular velocity to a stop after 4 s, got {:?}",
            state.angular_velocity
        );
    }
}
