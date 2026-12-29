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
//! 4. Trägheitsdämpfer: `angular_velocity` wird **kontinuierlich**
//!    gedämpft (Faktor `1 - inertia_damping * dt`, abgesichert auf
//!    `>= 0`); die Lineargeschwindigkeit ist davon entkoppert
//!    (v0.1.6.47, Roadmap 6.8s) — mit Schub bleibt sie ungedämpft
//!    (Beschleunigung bis zum strikten Limit `max_speed_m_s`,
//!    v0.1.6.43 / Roadmap 6.8p), **ohne Schub** greift der explizite
//!    Bremszustand mit konstanter Verzögerung aus [`BRAKE_STOP_SECONDS`]
//!    gegen Stillstand (vorher exponentielle Dämpfung, die immer
//!    schwächer bremste, je langsamer das Schiff wurde),
//! 5. Geschwindigkeitslimit `max_speed_m_s * speed_multiplier` strikt
//!    einhalten (`clamp_length_max`) — der Multiplikator stammt aus der
//!    Cruise-Engine (v0.1.5.6, Prompt 5.7),
//! 6. Position integrating (semi-implizit: erst `velocity`, dann
//!    `position`).
//!
//! ## Cruise-Engine (v0.1.5.6, Prompt 5.7)
//!
//! [`CruiseController`] modelliert den serverautoriteten Boost-Zustand
//! pro Schiff (aus → lädt → aktiv → entlädt → aus). Solange die Phase
//! [`CruisePhase::Active`] ist, multipliziert Schritt 5 das Limit um
//! [`CRUISE_SPEED_MULTIPLIER`]; die Lade-/Entlade-Verzögerungen laufen
//! deterministisch über [`CruiseController::update`] pro Tick.

use glam::{DVec3, Quat, Vec3};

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
    /// oben. Throttle-Semantik (v0.1.6.47, Roadmap 6.8s): eine
    /// Komponenten-Null bedeutet exakt „kein Schub" — danach greift
    /// der explizite Bremszustand in [`step_ship_physics`].
    pub thrust: Vec3,
    /// Lokaler Rotations-Input: `x` = Pitch, `y` = Yaw, `z` = Roll
    /// (Right-Hand-Regel um die jeweilige lokale Achse).
    pub rotation: Vec3,
}

/// Dynamischer Zustand eines Schiffes (6-DOF): Position,
/// Geschwindigkeit, Orientierung und Winkelgeschwindigkeit.
#[derive(Debug, Clone, PartialEq)]
pub struct ShipPhysicsState {
    /// Welt-Position in Metern — **f64** (v0.1.6.42, Roadmap 6.8o):
    /// die Zwei-Ebenen-Regel verlangt f64-Meter für Welt-/Navigations-
    /// koordinaten. mit f32 wäre die Position ab ~1e8 m quantisiert
    /// (ULP ≈ 16 m); bei Anker-Distanzen ~3e10 m (Raumstation) liegt
    /// der ULP bei ~2 km und die Sublight-Physik (≤ 8 m pro Tick) würde
    /// komplett abgeschnitten — das Schiff friert ein.
    pub position: DVec3,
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
            position: DVec3::ZERO,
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
///   nutzt den festen 30-Hz-Tick),
/// * `speed_multiplier` — Boost-Faktor auf `max_speed_m_s` (v0.1.5.6,
///   Prompt 5.7; `1.0` = kein Boost). Der Server ermittelt ihn aus
///   [`CruiseController::speed_multiplier`].
pub fn step_ship_physics(
    state: &mut ShipPhysicsState,
    template: &ShipTemplate,
    input: &FlightInput,
    dt: f32,
    speed_multiplier: f32,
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

    // 4) Trägheitsdämpfer: Die Winkelgeschwindigkeit wird kontinuierlich
    //    gedämpft (nach Input-Stopp muss sie abbauen). Die Linear-
    //    geschwindigkeit ist davon entkoppert (v0.1.6.47, Roadmap
    //    6.8s): Unter Schub wirkt KEINE Lineardämpfung mehr (v0.1.6.43,
    //    Roadmap 6.8p — der Dämpfer würde sonst die Endgeschwindigkeit
    //    auf a / inertia_damping ~5,9 m/s begrenzen statt des Limits
    //    `max_speed_m_s` = 250 m/s); ohne Schub greift der explizite
    //    Bremszustand mit KONSTANTER Verzögerung (move_towards-Null) —
    //    die vorherige exponentielle Dämpfung wurde immer schwächer,
    //    je langsamer das Schiff wurde.
    if thrust == Vec3::ZERO {
        let brake_deceleration_mps2 =
            template.inertia_damping * template.max_speed_m_s / BRAKE_STOP_SECONDS;
        state.velocity = state
            .velocity
            .move_towards(Vec3::ZERO, brake_deceleration_mps2 * dt);
    }

    // 5) Geschwindigkeitslimit strikt einhalten — mit Cruise-Boost
    //    (v0.1.5.6, Prompt 5.7) wird das Limit um den Faktor
    //    `speed_multiplier` angehoben.
    state.velocity = state
        .velocity
        .clamp_length_max(template.max_speed_m_s * speed_multiplier);

    // 6) Position integrating (f64-Akkumulation — siehe Feld-Doku).
    state.position += state.velocity.as_dvec3() * f64::from(dt);
}

/// Phase der Cruise-Engine (v0.1.5.6, Prompt 5.7).
///
/// Serverautoritete Zustandsmaschine pro Schiff: Der Client sendet nur
/// den rohen Tasten-Zustand ([`CruiseController::request`]); sämtliche
/// Timings laufen deterministisch über [`CruiseController::update`] im
/// Server-Tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CruisePhase {
    /// Aus — kein Boost, Waffen und Bergbau freigegeben.
    Off,
    /// lädt — Taste wird gehalten; nach [`CRUISE_CHARGE_DELAY_S`] geht
    /// automatisch in [`CruisePhase::Active`] über.
    Charging,
    /// aktiv — [`CRUISE_SPEED_MULTIPLIER`] auf `max_speed_m_s`; Waffen
    /// und Bergbau sind gesperrt.
    Active,
    /// entlädt — Taste nach [`CruisePhase::Active`] gelöst; nach
    /// [`CRUISE_DISCHARGE_DELAY_S`] geht die Phase wieder auf
    /// [`CruisePhase::Off`] über. Boost und Sperre sind bereits beendet.
    Discharging,
}

impl CruisePhase {
    /// Stabile Nummer für Wire/Snapshot/HUD (0 = aus, 1 = lädt,
    /// 2 = aktiv, 3 = entlädt).
    pub const fn as_u8(self) -> u8 {
        match self {
            CruisePhase::Off => 0,
            CruisePhase::Charging => 1,
            CruisePhase::Active => 2,
            CruisePhase::Discharging => 3,
        }
    }

    /// Umkehrung von [`CruisePhase::as_u8`]; unbekannte Werte bilden
    /// deterministisch auf [`CruisePhase::Off`] ab.
    pub const fn from_u8(value: u8) -> Self {
        match value {
            1 => CruisePhase::Charging,
            2 => CruisePhase::Active,
            3 => CruisePhase::Discharging,
            _ => CruisePhase::Off,
        }
    }
}

/// Minimale Haltezeit, bevor die Cruise-Engine durchlädt (Sekunden).
pub const CRUISE_CHARGE_DELAY_S: f32 = 1.5;

/// Verzögerung vom Lösen der Taste bis zum abgeschlossenen Entladen (s).
pub const CRUISE_DISCHARGE_DELAY_S: f32 = 2.0;

/// `max_speed_m_s`-Multiplikator, solange [`CruisePhase::Active`] ist.
pub const CRUISE_SPEED_MULTIPLIER: f32 = 1.5;

/// Brems-Zeit in Sekunden für den expliziten Bremszustand (v0.1.6.47,
/// Roadmap 6.8s): Ohne Schub bremst das Schiff mit der konstanten
/// Verzögerung `inertia_damping * max_speed_m_s / BRAKE_STOP_SECONDS`
/// (Fregatte: 0,85 · 250 / 2,5 = 85 m/s² — Stillstand aus 250 m/s in
/// ~2,9 s). Vorher dämpfte die Trägheit exponentiell (immer schwächer,
/// je langsamer das Schiff wurde — „bremst nicht mehr ohne Schub").
pub const BRAKE_STOP_SECONDS: f32 = 2.5;

/// Serverautoriteter Cruise-Zustand pro Schiff (v0.1.5.6, Prompt 5.7).
///
/// Lebenszyklus: `Off` → `Charging` (1,5 s) → `Active` → `Discharging`
/// (2,0 s) → `Off`. Ein Abbruch während `Charging` geht sofort auf `Off`
/// zurück (ohne Entladephase); ein erneutes Drücken während
/// `Discharging` startet einen neuen Ladezyklus.
#[derive(Debug, Clone, PartialEq)]
pub struct CruiseController {
    phase: CruisePhase,
    /// Sekunden, die die aktuelle Phase bereits läuft (bei jedem
    /// Übergang auf 0 zurückgesetzt).
    phase_time: f32,
}

impl CruiseController {
    /// Frischer Controller — Phase [`CruisePhase::Off`], kein Boost.
    pub const fn new() -> Self {
        Self {
            phase: CruisePhase::Off,
            phase_time: 0.0,
        }
    }

    /// Aktuelle Phase (für Snapshot/HUD).
    pub const fn phase(&self) -> CruisePhase {
        self.phase
    }

    /// `true`, solange [`CruisePhase::Charging`] oder
    /// [`CruisePhase::Active`] — in genau diesen Phasen sperrt der
    /// Server Waffen und Bergbau.
    pub const fn is_engaged(&self) -> bool {
        matches!(self.phase, CruisePhase::Charging | CruisePhase::Active)
    }

    /// Limit-Multiplikator der aktuellen Phase:
    /// [`CRUISE_SPEED_MULTIPLIER`] in [`CruisePhase::Active`], sonst
    /// `1.0`.
    pub fn speed_multiplier(&self) -> f32 {
        if self.phase == CruisePhase::Active {
            CRUISE_SPEED_MULTIPLIER
        } else {
            1.0
        }
    }

    /// Roher Tasten-Zustand vom Client
    /// ([`ClientMessage::ToggleCruise`](crate::messages::ClientMessage::ToggleCruise)).
    ///
    /// * `true` ab `Off`/`Discharging`: startet den Lade-Vorgang; in
    ///   `Charging`/`Active` ein No-Op.
    /// * `false` ab `Active`: Übergang zu `Discharging`; ab `Charging`:
    ///   sofortiger Abbruch auf `Off`; in `Off`/`Discharging` ein No-Op.
    pub fn request(&mut self, active: bool) {
        match (active, self.phase) {
            (true, CruisePhase::Off) | (true, CruisePhase::Discharging) => {
                self.phase = CruisePhase::Charging;
                self.phase_time = 0.0;
            }
            (false, CruisePhase::Active) => {
                self.phase = CruisePhase::Discharging;
                self.phase_time = 0.0;
            }
            (false, CruisePhase::Charging) => {
                self.phase = CruisePhase::Off;
                self.phase_time = 0.0;
            }
            _ => {}
        }
    }

    /// Treibt die Zustandsmaschine um `dt` Sekunden weiter (Server-Tick).
    ///
    /// Übergänge: `Charging` + [`CRUISE_CHARGE_DELAY_S`] ⇒
    /// [`CruisePhase::Active`]; `Discharging` +
    /// [`CRUISE_DISCHARGE_DELAY_S`] ⇒ [`CruisePhase::Off`].
    pub fn update(&mut self, dt: f32) {
        debug_assert!(dt >= 0.0, "dt darf nicht negativ sein");
        self.phase_time += dt;
        match self.phase {
            CruisePhase::Charging if self.phase_time >= CRUISE_CHARGE_DELAY_S => {
                self.phase = CruisePhase::Active;
                self.phase_time = 0.0;
            }
            CruisePhase::Discharging if self.phase_time >= CRUISE_DISCHARGE_DELAY_S => {
                self.phase = CruisePhase::Off;
                self.phase_time = 0.0;
            }
            _ => {}
        }
    }

    /// Setzt den Controller sofort auf [`CruisePhase::Off`] zurück
    /// (z. B. bei Zerstörung oder Verlassen der Zone).
    pub fn reset(&mut self) {
        self.phase = CruisePhase::Off;
        self.phase_time = 0.0;
    }
}

impl Default for CruiseController {
    fn default() -> Self {
        Self::new()
    }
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

    /// Echtes Startschiff (`frigate_01`: 120 t, 6 MN Schub => 50 m/s²,
    /// Dämpfung 0,85 (nur ohne Schub), Limit 250 m/s — v0.1.6.45:
    /// 0 → 250 m/s in 5 s).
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
        // Voller Schub Richtung -Z => signed Beschleunigung negativ.
        // v0.1.6.43: Unter Schub wirkt keine Trägheitsdämpfung mehr —
        // die Referenz integriert daher ungedämpft (das Limit von
        // 250 m/s wird bei a = 50 m/s² erst nach 5 s = 150 Ticks
        // erreicht; das Szenario endet mit 90 Ticks bei 150 m/s).
        let accel = -(tpl.max_thrust_n as f64 / tpl.mass_kg as f64);
        let (mut velocity, mut position) = (0.0_f64, 0.0_f64);
        for _ in 0..TICKS_3S {
            velocity += accel * dt;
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
            step_ship_physics(&mut state, &tpl, &input, DT, 1.0);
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
        // unabhängigen f64-Referenzintegration entsprechen (Integrations-
        // Fehler nach 90 Schritten liegen weit unter 1e-3).
        let (soll_position, soll_velocity) = reference_3s_forward(&tpl);
        assert!(
            (state.position.z - soll_position).abs() < 1e-3,
            "Soll-Position verfehlt: ist {} m, soll {soll_position} m",
            state.position.z
        );
        assert!(
            (state.velocity.z as f64 - soll_velocity).abs() < 1e-3,
            "Soll-Geschwindigkeit verfehlt: ist {} m/s, soll {soll_velocity} m/s",
            state.velocity.z
        );

        // Plausibilität: ungedämpft unter Schub gilt v = a·t = 50·3 =
        // 150 m/s und Strecke ≈ a·t²/2 ≈ 225 m — unter dem Template-
        // Limit von 250 m/s (exakt nach 5 s erreichbar, v0.1.6.45).
        assert!(state.velocity.z.abs() <= tpl.max_speed_m_s);
        assert!(
            (state.velocity.z.abs() - 150.0).abs() < 5.0,
            "Volllast 3 s ohne Dämpfung: v muss ~150 m/s sein, war {}",
            state.velocity.z.abs()
        );
        assert!(
            state.position.z.abs() < 300.0,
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
            step_ship_physics(&mut state, &tpl, &input, DT, 1.0);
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
            step_ship_physics(&mut state, &fast, &input, DT, 1.0);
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
    fn bremszustand_bremst_ohne_schub_mit_konstanter_verzoegerung_ab() {
        let tpl = frigate();
        let mut state = ShipPhysicsState::new();
        // Start mit 10 m/s Richtung -Z, danach kein Input mehr: der
        // explizite Bremszustand (v0.1.6.47, Roadmap 6.8s) bremst mit
        // KONSTANTER Verzögerung `inertia_damping * max_speed_m_s /
        // BRAKE_STOP_SECONDS` (Fregatte: 85 m/s²) gegen Stillstand —
        // nicht mehr die exponentielle Trägheitsdämpfung, die immer
        // schwächer bremste, je langsamer das Schiff wurde.
        state.velocity = Vec3::new(0.0, 0.0, -10.0);
        let input = FlightInput::default();

        let mut previous_speed = state.velocity.length();
        for _ in 0..300 {
            step_ship_physics(&mut state, &tpl, &input, DT, 1.0);
            let speed = state.velocity.length();
            assert!(
                speed <= previous_speed + 1e-9,
                "Bremszustand muss monoton bremsen, war {previous_speed} -> {speed}"
            );
            previous_speed = speed;
        }

        // Konstante Verzögerung: 10 m/s / 85 m/s² ≈ 0,12 s ≈ 4 Ticks
        // bis zum Stillstand — nach 10 s ist exakt Null erreicht
        // (move_towards klemmt auf den Zielvektor).
        assert_eq!(
            state.velocity.length(),
            0.0,
            "Bremszustand muss exakten Stillstand erreichen, war {:?}",
            state.velocity
        );
        // Bremsstrecke ≈ v²/(2a) ≈ 0,59 m (die exponentielle Dämpfung
        // schaffte ~11,8 m): das Schiff fließt weiter in -Z, die
        // Querachsen bleiben exakt bei Null.
        assert_eq!(state.position.x, 0.0);
        assert_eq!(state.position.y, 0.0);
        assert!(
            state.position.z < 0.0 && state.position.z > -2.0,
            "Bremsstrecke ~0,59 m erwartet, war {}",
            state.position.z
        );
    }

    #[test]
    fn unter_volllast_wird_linear_nicht_gebremst() {
        // v0.1.6.43/v0.1.6.45 (Roadmap 6.8p/q, Nutzerwunsch) bleibt
        // gepinnt: Unter Schub wirkt KEINE Lineardämpfung — die
        // Fregatte beschleunigt ungebremst auf ~150 m/s in 3 s
        // (a = 50 m/s²). v0.1.6.47 (Roadmap 6.8s) ersetzt nur den
        // Zweig OHNE Schub (expliziter Bremszustand); der Schub-Zweig
        // bleibt unverändert.
        let tpl = frigate();
        let mut state = ShipPhysicsState::new();
        let input = FlightInput {
            thrust: Vec3::new(0.0, 0.0, -1.0),
            rotation: Vec3::ZERO,
        };
        for _ in 0..90 {
            step_ship_physics(&mut state, &tpl, &input, DT, 1.0);
        }
        assert!(
            (state.velocity.z.abs() - 150.0).abs() < 1.0,
            "Volllast 3 s ungebremst: v muss ~150 m/s sein, war {}",
            state.velocity.z.abs()
        );
    }

    #[test]
    fn bremsen_stoppt_aus_hoechster_geschwindigkeit_in_kurzer_zeit() {
        // Brems-Test aus der Höchstgeschwindigkeit: 250 m/s (Limit der
        // Fregatte) erreichen Stillstand in v/a = 250/85 ≈ 2,94 s —
        // planbar und exakt null, wie es die alte exponentielle
        // Dämpfung (asymptotisch, „praktischer" Stillstand erst nach
        // vielen Sekunden) nie konnte.
        let tpl = frigate();
        let mut state = ShipPhysicsState::new();
        state.velocity = Vec3::new(0.0, 0.0, -tpl.max_speed_m_s);
        let input = FlightInput::default();

        let mut ticks_to_stop: Option<u32> = None;
        for tick in 1..=600 {
            step_ship_physics(&mut state, &tpl, &input, DT, 1.0);
            if state.velocity.length() == 0.0 {
                ticks_to_stop = Some(tick);
                break;
            }
        }
        let ticks = ticks_to_stop.expect("250 m/s müssen innerhalb von 20 s bremsen");
        // 250 m/s / 85 m/s² ≈ 2,94 s ≈ 88 Ticks; Toleranzfenster.
        assert!(
            (60..=120).contains(&ticks),
            "Bremsung aus Limit-Tempo erwartet in ~88 Ticks (2,9 s), war {ticks}"
        );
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
            step_ship_physics(&mut wild, &tpl, &wild_input, DT, 1.0);
            step_ship_physics(&mut bounded, &tpl, &bounded_input, DT, 1.0);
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
            step_ship_physics(&mut state, &tpl, &yaw, DT, 1.0);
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
            step_ship_physics(&mut state, &tpl, &idle, DT, 1.0);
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

    // ------------------------------------------------------------------
    // v0.1.5.6 (Prompt 5.7): Cruise-Engine — Zustandsmaschine + Boost.
    // ------------------------------------------------------------------

    #[test]
    fn cruise_phase_wire_umbralaeuft_verlustfrei() {
        assert_eq!(CruisePhase::Off.as_u8(), 0);
        assert_eq!(CruisePhase::Charging.as_u8(), 1);
        assert_eq!(CruisePhase::Active.as_u8(), 2);
        assert_eq!(CruisePhase::Discharging.as_u8(), 3);
        let alle = [
            CruisePhase::Off,
            CruisePhase::Charging,
            CruisePhase::Active,
            CruisePhase::Discharging,
        ];
        for phase in &alle {
            assert_eq!(CruisePhase::from_u8(phase.as_u8()), *phase);
        }
        // Unbekannte Werte fallen sicher auf Off zurück.
        assert_eq!(CruisePhase::from_u8(4), CruisePhase::Off);
        assert_eq!(CruisePhase::from_u8(255), CruisePhase::Off);
    }

    #[test]
    fn cruise_durchoeufuehrt_lade_und_entladezyklus() {
        let mut cruise = CruiseController::new();
        assert_eq!(cruise.phase(), CruisePhase::Off);
        assert!(!cruise.is_engaged());
        assert_eq!(cruise.speed_multiplier(), 1.0);

        // Taste halten => Laden; Waffen/Bergbau sind sofort gesperrt,
        // der Boost greift aber erst in Phase Active.
        cruise.request(true);
        assert_eq!(cruise.phase(), CruisePhase::Charging);
        assert!(cruise.is_engaged());
        assert_eq!(cruise.speed_multiplier(), 1.0);

        // Ladeverzögerung 1,5 s = 45 Ticks à 30 Hz. Nach 40 Ticks
        // (~1,33 s) muss noch geladen werden; nach 50 Ticks (~1,67 s)
        // ist Active erreicht — Toleranzfenster statt Float-Grenze.
        for _ in 0..40 {
            cruise.update(DT);
        }
        assert_eq!(cruise.phase(), CruisePhase::Charging);
        for _ in 0..10 {
            cruise.update(DT);
        }
        assert_eq!(cruise.phase(), CruisePhase::Active);
        assert!(cruise.is_engaged());
        assert_eq!(cruise.speed_multiplier(), CRUISE_SPEED_MULTIPLIER);

        // Loslassen => Entladen: Boost und Sperre enden sofort, die
        // Phase bleibt 2,0 s (= 60 Ticks) als Discharging sichtbar.
        cruise.request(false);
        assert_eq!(cruise.phase(), CruisePhase::Discharging);
        assert!(!cruise.is_engaged());
        assert_eq!(cruise.speed_multiplier(), 1.0);
        for _ in 0..50 {
            cruise.update(DT);
        }
        assert_eq!(cruise.phase(), CruisePhase::Discharging);
        for _ in 0..20 {
            cruise.update(DT);
        }
        assert_eq!(cruise.phase(), CruisePhase::Off);
    }

    #[test]
    fn cruise_abbruch_waehrend_des_ladens_geht_sofort_aus() {
        let mut cruise = CruiseController::new();
        cruise.request(true);
        for _ in 0..30 {
            cruise.update(DT); // ~1,0 s — noch unter der Ladeverzögerung.
        }
        assert_eq!(cruise.phase(), CruisePhase::Charging);
        cruise.request(false);
        assert_eq!(
            cruise.phase(),
            CruisePhase::Off,
            "Abbruch vor Active muss ohne Entladephase sofort auf Off gehen"
        );
        // Auch nach weiter verstrichener Zeit bleibt Off (kein Übergang).
        for _ in 0..120 {
            cruise.update(DT);
        }
        assert_eq!(cruise.phase(), CruisePhase::Off);
    }

    #[test]
    fn cruise_reaktivierung_waehrend_des_entladens_laeedt_neu() {
        let mut cruise = CruiseController::new();
        cruise.request(true);
        for _ in 0..50 {
            cruise.update(DT);
        }
        assert_eq!(cruise.phase(), CruisePhase::Active);
        cruise.request(false);
        assert_eq!(cruise.phase(), CruisePhase::Discharging);
        // Erneutes Drücken während des Entladens startet einen neuen
        // Ladezyklus (nicht sprungartig zurück auf Active).
        cruise.request(true);
        assert_eq!(cruise.phase(), CruisePhase::Charging);
        assert!(cruise.is_engaged());
        for _ in 0..50 {
            cruise.update(DT);
        }
        assert_eq!(cruise.phase(), CruisePhase::Active);
    }

    #[test]
    fn cruise_reset_bringt_jeden_zustand_sofort_aus() {
        let mut cruise = CruiseController::new();
        cruise.request(true);
        for _ in 0..50 {
            cruise.update(DT);
        }
        assert_eq!(cruise.phase(), CruisePhase::Active);
        cruise.reset();
        assert_eq!(cruise.phase(), CruisePhase::Off);
        assert!(!cruise.is_engaged());
        assert_eq!(cruise.speed_multiplier(), 1.0);
        // Gelöste Taste in Off ist ein No-Op.
        cruise.request(false);
        assert_eq!(cruise.phase(), CruisePhase::Off);
    }

    #[test]
    fn cruise_boost_erhoeht_das_geschwindigkeitslimit_um_den_faktor() {
        let fast = fast_test_ship(); // Limit 10 m/s, Dämpfung 0, a = 50 m/s².
        let input = FlightInput {
            thrust: Vec3::new(0.0, 0.0, -1.0),
            rotation: Vec3::ZERO,
        };
        let mut cruise = CruiseController::new();
        let mut state = ShipPhysicsState::new();
        cruise.request(true);
        // 2 s Volllast: ab ~1,5 s Active => Limit 10 * 1,5 = 15 m/s.
        for _ in 0..60 {
            cruise.update(DT);
            step_ship_physics(&mut state, &fast, &input, DT, cruise.speed_multiplier());
            assert!(
                state.velocity.length() <= fast.max_speed_m_s * cruise.speed_multiplier() + 1e-4,
                "Clamp mit Cruise-Faktor verletzt: {:?}",
                state.velocity
            );
        }
        assert_eq!(cruise.phase(), CruisePhase::Active);
        assert!(
            state.velocity.length() > fast.max_speed_m_s,
            "Boost muss über das Basis-Limit hinaus beschleunigen, war {}",
            state.velocity.length()
        );
        assert!(
            state.velocity.length() <= fast.max_speed_m_s * CRUISE_SPEED_MULTIPLIER + 1e-4,
            "Boost darf das um den Faktor erhöhte Limit nicht reißen, war {}",
            state.velocity.length()
        );
    }
}
