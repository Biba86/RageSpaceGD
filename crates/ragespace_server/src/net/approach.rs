//! v0.1.6.60 (Prompt 6.60): Serverautoritativer Anflug-Autopilot —
//! der „sichtbare Anflug“ hinter `AlignToCommand { approach: true }`
//! (Doppelklick im Übersichts-Panel; seit v0.1.6.61 zusätzlich der
//! Doppelklick in der Weltraum-Szene (Position-Ziele); User-Wunsch: „NICHT SPRINGEN!“).
//! Das Schiff richtet sich zum Ziel aus (<= 90°/s) und beschleunigt
//! mit [`APPROACH_THROTTLE_FRAC`] Schub, Ankunft bei ~500 m; manuelles `FlightInput` oder
//! `CancelWarpCommand` bricht den Anflug ab.
//!
//! # Unterschied zur Warp-Runtime (`crate::warp_runtime`)
//!
//! Keine 4-Phasen-State-Maschine, kein Energieverbrauch, keine
//! Telemetrie: Der Autopilot synthetisiert pro Tick einen
//! [`FlightInput`] und injiziert ihn VOR dem Physik-Schritt in
//! `pending_flight_inputs` (Runner-Schritt 4a-beta) — das Schiff
//! fliegt mit der regulären 6-DOF-Physik (Trägheitsdämpfer, max.
//! Geschwindigkeit, Kollisionen). Die Warp-Runtime bleibt unangetastet;
//! `AlignToCommand { approach: false }` (Menü „Ausrichten“) läuft
//! weiter wie in 6.8b über die Warp-Runtime.
//!
//! # Ankunft (siehe [`arrival_check`])
//!
//! Der Anflug endet (Eintrag entfernt; seit v0.1.6.69 endet er MIT
//! hartem Bremsstoß, siehe [`arrive_brake_velocity`]), wenn
//!
//! 1. die Distanz zum Ziel <= [`APPROACH_STOP_DISTANCE_M`] (500 m), oder
//! 2. die Distanz <= [`APPROACH_FAR_ARRIVAL_DISTANCE_M`] (2500 m) UND
//!    die Relativgeschwindigkeit <= [`APPROACH_ARRIVAL_REL_SPEED_MPS`]
//!    (0.5 m/s) UND der Bug innerhalb von
//!    [`APPROACH_ARRIVAL_ANGLE_DEG`] (5°) zur Zielrichtung steht.
//!
//! WHY: Eve-Anfluggefühl — Bedingung 1 liefert den sichtbaren
//! Anflug-Radius, Bedingung 2 fängt den Fall „Schiff steht schon
//! nahe am Ziel fast still“ (z. B. langsamer Drift-Start), damit der
//! Autopilot nicht wieder wegbeschleunigt.
//!
//! # v0.1.6.64 (Prompt 6.64): Taumeln-Fix bei der Annäherung
//!
//! Drei Kopplungen gegen das 6.10-Playtest-Taumeln („Kamera
//! taumelt beim Doppelklick-Anflug auf das Sprungtor"):
//!
//! 1. **Winkelrate-Deckel** ([`approach_desired_rate`]): Die Ziel-
//!    Winkelrate darf die reale Kipp-Rate des Ansteuerungsvektors
//!    nicht überholen — der Bug pendelt nicht hinter dem schwenkenden
//!    Vektor (Vorhang-Oszillation). Ab v0.1.6.65 Kontinuierlich und
//!    distanzabhängig (siehe Abschnitt unten).
//! 2. **Bremsprofil** ([`approach_thrust_scale`]): Der Schub rampet
//!    linear gegen die Bremsdistanz statt Vollschub bis 500 m —
//!    sanfter Schub→Bremse-Übergang.
//! 3. **Stabile Drehachse + Schub-Gating** bei Großwinkel: Die Achse
//!    kommt aus einer festen Welt-Referenz statt aus dem
//!    mitrotierenden Bug ([`approach_rotation_axis`]), und der Schub
//!    skaliert mit der Bug-Ausrichtung (erst ausrichten, dann
//!    beschleunigen) — deckt den Leerraum-Nachtrag (~180°-Wende) ab.
//!
//! # v0.1.6.65 (Prompt 6.65): Distanzabhängiger Winkelrate-Deckel
//!
//! Der 6.64-Deckel war statisch auf die Nahzone beschränkt (Konstante
//! `APPROACH_ROT_FREEZE_DIST_M` = 1500 m, entfallen — hier als
//! Historie). Video-Befund (fehler2.webm, 39–46 s): Die Vorhang-
//! Oszillation entsteht schon bei KILOMETER-Distanz — die Kipp-Rate
//! des Ansteuerungsvektors ist `w_dir = |v_perp|/dist` (Distanz im
//! Nenner): 630 m/s Queranteil sind bei 3 km ~12°/s, bei 500 m ~72°/s.
//! Ab 6.65 gilt die Deckelung deshalb KONTINUIERLICH in jeder
//! Distanz: `rate_cap = min(90°/s, max(8°/s, 2·w_dir))` — der Bug
//! überholt den Vektor nirgends (K = 2 wie 6.64); der Floor (8°/s)
//! hält small w_dir nicht unnötig träge.
//!
//! # Abbruch (Kontrolle geht zurück an den Spieler)
//!
//! - Manuelles `FlightInput` mit `thrust != 0` ODER `rotation != 0`
//!   (Null-Input = Schweben läuft weiter) — Abbruch im Dispatch,
//!   derselbe Tick fliegt noch manuell.
//! - `CancelWarpCommand` (Ctrl+Space) — wie beim Warp.
//! - Warp-/Align-Start (`handle_resolved_warp`): der Warp hat Vorrang.
//! - Zonen-Sprung / Sprungtor / Disconnect / Zerstörung: wie beim Warp.

use glam::{DVec3, Vec3};
use tracing::debug;

use ragespace_shared::{
    physics::BRAKE_STOP_SECONDS, EntityId, FlightInput, ServerMessage, ShipPhysicsState,
    ShipTemplate, TargetRef,
};

use super::dispatch::MessageContext;
use super::warp::{resolve_warp_aim, validate_target_finite, warp_result_err, warp_target_missing};

/// Anflug-Radius (m): Distanz zum Ziel, bei der der Anflug endet
/// („Ankunft“). WHY: Eve-Anfluggefühl — das Schiff soll sichtbar zum
/// Ziel fliegen und dort stoppen statt zu teleportieren; 500 m sind
/// der Balancing-Punkt zwischen „Anflug sichtbar“ und „nicht ewig“.
pub(super) const APPROACH_STOP_DISTANCE_M: f64 = 500.0;

/// Sekundäre Ankunfts-Distanz (m): Zusammen mit Relativgeschwindigkeit
/// und Bug-Ausrichtung (siehe [`arrival_check`]). WHY: Ein Schiff, das
/// innerhalb von 2500 m schon fast still steht, zählt als angekommen —
/// der Autopilot soll nicht wieder wegbeschleunigen.
const APPROACH_FAR_ARRIVAL_DISTANCE_M: f64 = 2500.0;

/// Ankunfts-Relativgeschwindigkeit (m/s). WHY: 0.5 m/s ≈ „Schweben“ —
/// das Schiff steht praktisch still relativ zum Zielpunkt.
const APPROACH_ARRIVAL_REL_SPEED_MPS: f32 = 0.5;

/// Ankunfts-Bug-Ausrichtung (Grad). WHY: „Angekommen“ soll nur zählen,
/// wenn das Schiff tatsächlich zum Ziel zeigt (Eve-Gefühl); 5°
/// entspricht der Warp-Align-Schwelle (`align_angle_deg`).
pub(super) const APPROACH_ARRIVAL_ANGLE_DEG: f32 = 5.0;

/// Schub-Anteil des Anflugs — 75 % des Schub-Bereichs (User-Wunsch
/// 6.10: „wir machen 75 % Schub“). WHY: 75 % ist zugleich die Eve-
/// Warp-Bereitschaftsschwelle („aligned“ = 75 % Max-Speed in Ziel-
/// richtung) — der Anflug ueberspielt damit direkt in den Warp-
/// einsteigenden Timed-Flow.
pub(super) const APPROACH_THROTTLE_FRAC: f32 = 0.75;

/// Rotations-Raten-Limit (Grad/s). WHY: Duplikat von
/// `ALIGN_ROTATION_RATE_DEG_S` in `crate::warp_runtime::tick` (dort
/// privat, nicht re-exportiert — der Prompt erlaubt Duplikation mit
/// WHY); der Wert hält beide Manöver (Align und Anflug) visuell
/// identisch.
const APPROACH_ROTATION_RATE_DEG_S: f64 = 90.0;

/// Winkel-Totzone (rad): Bis zum Erreichen dieser Totzone regelt der
/// Autopilot den Bug an; innerhalb der Totzone bleibt nur die
/// Dämpfung der Rest-Winkelgeschwindigkeit.
/// WHY: 0.02 rad ≈ 1.1° — unterhalb der Ankunfts-Ausrichtung (5°),
/// damit Bedingung 2 von [`arrival_check`] überhaupt feuern kann.
const APPROACH_ANGLE_DEADZONE_RAD: f32 = 0.02;

/// Winkelrate-Deckel-Faktor K (v0.1.6.65): Cap = max(Floor, K·w_dir).
/// WHY: Wie der 6.64-Deckel — der Bug darf dem kippenden
/// Ansteuerungsvektor mit Reserve folgen (2×), ohne ihn zu überholen;
/// Überholen ist die Pendel-Quelle der Vorhang-Oszillation.
const APPROACH_ROT_CAP_FACTOR: f32 = 2.0;

/// Winkelrate-Deckel-Floor (Grad/s, v0.1.6.65). WHY: Bei small w_dir
/// (Geradsflug auf das Ziel) würde der Deckel sonst gegen 0 streben
/// und der Anflug für den Menschen unnötig träge — der Floor hält die
/// Nachführ-Rate lesbar; Balancing-Punkt (6.65-Prompt-Vorschlag).
const APPROACH_ROT_CAP_FLOOR_DEG_S: f64 = 8.0;

/// Großwinkel-Schwelle (Grad): Ab hier leitet [`approach_rotation_axis`]
/// die Drehachse aus einer festen Welt-Referenz ab statt aus
/// `forward × dir`. WHY: ~150° ist der Bereich, in dem `forward × dir`
/// fast entartet und die bisherige Hilfsachsen-Wahl (Y/X je
/// `forward.y`) während der Wende diskontinuierlich springt (6.10-
/// Nachtrag: Leerraum-Taumeln bei ~180°-Wende).
pub(super) const APPROACH_STABLE_AXIS_ANGLE_DEG: f32 = 150.0;

/// Zustand des Anflug-Autopiloten pro Client: die (feste) Zielposition
/// in f64-Metern. WHY fest: Der Anflug nutzt [`resolve_warp_aim`] —
/// dieselbe Ziel-Auflösung wie der Warp (Entity-Position zum
/// Kommando-Zeitpunkt bzw. Katalog-Objekt-Position). Ein bewegtes Ziel
/// wird nicht nachverfolgt (der Anflug ist ein Nah-Manöver; Eve-
/// Autopilot peilt ebenfalls die zuletzt bekannte Position an).
pub(super) struct Approach {
    pub(super) target_position_m: DVec3,
}

/// Ergebnis eines Autopilot-Ticks.
pub(super) enum ApproachStep {
    /// Das Schiff soll in diesem Tick mit diesem Input fliegen
    /// (Injektion in `pending_flight_inputs` VOR dem Physik-Schritt).
    Flying(FlightInput),
    /// Anflug beendet (Ankunft) — Eintrag wird entfernt; der Caller
    /// bremst nach Arrived mit [`arrive_brake_velocity`] hart.
    Arrived,
}

/// Pure Ankunfts-Prüfung (WHY: ohne Physik-Zustand testbar — der
/// Prompt verlangt explizit eine pure Funktion).
///
/// - Bedingung 1: Distanz <= [`APPROACH_STOP_DISTANCE_M`].
/// - Bedingung 2: Distanz <= [`APPROACH_FAR_ARRIVAL_DISTANCE_M`] UND
///   Relativgeschwindigkeit <= [`APPROACH_ARRIVAL_REL_SPEED_MPS`] UND
///   Bug-Winkel <= [`APPROACH_ARRIVAL_ANGLE_DEG`].
pub(super) fn arrival_check(distance_m: f64, rel_speed_mps: f32, angle_rad: f32) -> bool {
    if distance_m <= APPROACH_STOP_DISTANCE_M {
        return true;
    }
    distance_m <= APPROACH_FAR_ARRIVAL_DISTANCE_M
        && rel_speed_mps <= APPROACH_ARRIVAL_REL_SPEED_MPS
        && angle_rad <= APPROACH_ARRIVAL_ANGLE_DEG.to_radians()
}

/// v0.1.6.69 (Nutzer 31.12.): Stopp-Fenster (s) des Arrived-Bremsstoßes
/// („EVE-Approach = Anflug UND HALTEN"). WHY: Der alte Zustand ließ das
/// Schiff mit Restgeschwindigkeit gleiten (Trägheitsdämpfer ≈ 2,9 s aus
/// 250 m/s); der Nutzer will „Anflug endet MIT HALTEN" — der Stoß ist
/// auf die Verzögerung `|v| / ARRIVE_BRAKE_S` ausgelegt (Stopp in 0,2 s);
/// Ankunftsschwellen/Abbruch-Pfade unverändert.
pub(super) const ARRIVE_BRAKE_S: f32 = 0.2;

/// v0.1.6.69: Bremsstoß für den Arrived-Tick — PUR; der Caller (Runner)
/// wendet ihn an, damit [`approach_step`] pure bleibt. `move_towards`
/// klemmt auf Null (kein Überschwingen); der Impuls trägt auf dem
/// Arrived-Tick den vollen Betrag (Ein-Tick-Stopp ⊂ [`ARRIVE_BRAKE_S`]).
pub(super) fn arrive_brake_velocity(velocity: Vec3) -> Vec3 {
    let stop_decel_mps2 = velocity.length() / ARRIVE_BRAKE_S;
    velocity.move_towards(Vec3::ZERO, stop_decel_mps2 * ARRIVE_BRAKE_S)
}

/// Ein Autopilot-Tick: Rotationsregelung (Stopp-Gesetz <= 90°/s,
/// v0.1.6.65: distanzabhängiger Winkelrate-Deckel) + Schub in
/// Zielrichtung skaliert nach Bremsprofil und Bug-Ausrichtung
/// (v0.1.6.64, [`approach_thrust_scale`]); danach Ankunftsprüfung.
///
/// `state.velocity.length()` ist hier die „Relativgeschwindigkeit“:
/// Das Ziel ist ein fester Zielpunkt (siehe [`Approach`]), die
/// Geschwindigkeit des Schiffes relativ zu diesem Punkt ist damit der
/// Betrag der Schiffsgeschwindigkeit.
pub(super) fn approach_step(
    state: &ShipPhysicsState,
    target_position_m: DVec3,
    template: &ShipTemplate,
    dt: f32,
) -> ApproachStep {
    let to_target = target_position_m - state.position;
    let distance_m = to_target.length();
    // Zielrichtung (Einheitsvektor). Bei Distanz 0 ist das Schiff
    // bereits „angekommen“ (Bedingung 1) — die Richtung ist egal.
    let dir = if distance_m > f64::EPSILON {
        (to_target / distance_m).as_vec3()
    } else {
        Vec3::NEG_Z
    };
    let forward = state.rotation * Vec3::NEG_Z;
    let angle_rad = forward.dot(dir).clamp(-1.0, 1.0).acos();

    if arrival_check(distance_m, state.velocity.length(), angle_rad) {
        return ApproachStep::Arrived;
    }

    // v0.1.6.64/6.65: Kipp-Rate des Ansteuerungsvektors
    // (distanzabhängiger Deckel, siehe [`approach_desired_rate`]):
    // v_perp ist der Geschwindigkeitsanteil SENKRECHT zu dir;
    // Winkelrate = |v_perp| / Distanz. Die Distanz ist hier strikt >
    // [`APPROACH_STOP_DISTANCE_M`] (sonst wäre oben bereits
    // `Arrived` zurückgegeben worden).
    let v_perp = state.velocity - dir * state.velocity.dot(dir);
    let dir_rate_rad_s = v_perp.length() / (distance_m as f32);
    let rotation = approach_rotation_input(state, dir, template, dt, dir_rate_rad_s);
    // Schub (v0.1.6.64): [`approach_thrust_scale`] (Bremsprofil ×
    // Schub-Gating × [`APPROACH_THROTTLE_FRAC`]) in WELTRAUM-Richtung
    // Ziel. Die Physik rechnet `rotation * (thrust * max_thrust)`
    // (siehe `step_ship_physics`), daher muss der Input in Schiffs-
    // LOKAL vorliegen: `conjugate * dir` (bei Einheits-Quaternionen:
    // conjugate = inverse). Die per-Achse-Clamp der Physik (±1) ist
    // hier ein No-op (Skalar <= 0.75).
    let thrust_scale =
        approach_thrust_scale(distance_m, state.velocity.length(), angle_rad, template);
    let local_thrust = state.rotation.conjugate() * dir * thrust_scale;
    ApproachStep::Flying(FlightInput {
        thrust: local_thrust,
        rotation,
    })
}

/// Rotationsregelung: Ziel-Winkelrate aus [`approach_desired_rate`]
/// (Stopp-Gesetz <= 90°/s, v0.1.6.65 distanzabhängiger Deckel) über
/// die Drehachse aus [`approach_rotation_axis`], mit Feedforward
/// gegen die aktuelle Winkelgeschwindigkeit. WHY Feedforward: Der Input
/// gleicht den Winkelgeschwindigkeits-Fehler innerhalb eines Ticks
/// aus (omega_err / (A·dt)); der Bug beschleunigt in Zielrichtung
/// und bremst exakt auf Ziel aus (kein Überschwinger); in der
/// Totzone dampft nur der Feedforward-Term die Rest-Winkel-
/// geschwindigkeit.
fn approach_rotation_input(
    state: &ShipPhysicsState,
    dir: Vec3,
    template: &ShipTemplate,
    dt: f32,
    dir_rate_rad_s: f32,
) -> Vec3 {
    let forward = state.rotation * Vec3::NEG_Z;
    let angle = forward.dot(dir).clamp(-1.0, 1.0).acos();
    let accel = template.angular_accel_rad_s2;

    let desired_rate = approach_desired_rate(angle, accel, dir_rate_rad_s);
    let desired_w = if desired_rate <= 0.0 {
        Vec3::ZERO
    } else {
        approach_rotation_axis(forward, dir, angle) * desired_rate
    };

    // Feedforward: Der Input gleicht den Winkelgeschwindigkeits-Fehler
    // innerhalb eines Ticks aus (omega_err / (A·dt)); Clamp ±1 = volles
    // Drehmoment.
    let err = desired_w - state.angular_velocity;
    (err / (accel * dt)).min(Vec3::ONE).max(Vec3::NEG_ONE)
}

/// v0.1.6.65 (Prompt 6.65): Ziel-Winkelrate des Autopiloten (rad/s).
///
/// Unverändert zu 6.60/6.62/6.64: 0 in der Totzone
/// ([`APPROACH_ANGLE_DEADZONE_RAD`]), sonst Stopp-Gesetz
/// `sqrt(2·A·angle)` gedeckelt auf 90°/s. **Zusätzlich** (ersetzt den
/// statischen 6.64-Nahzone-Deckel) greift der kontinuierliche,
/// distanzabhängige Deckel `min(90°/s, max(8°/s, 2·w_dir))` (mit
/// `w_dir = dir_rate_rad_s = |v_perp|/dist`): Der Bug darf den
/// kippenden Ansteuerungsvektor in jeder Distanz nicht überholen —
/// Überholen ist die Pendel-Quelle der Vorhang-Oszillation (Video-
/// Befund 6.65: Pendeln schon bei Kilometer-Distanz). Der Deckel
/// wirkt NUR als Obergrenze; Stopp-Gesetz/Deadzone unverändert.
pub(super) fn approach_desired_rate(angle_rad: f32, accel_rad_s2: f32, dir_rate_rad_s: f32) -> f32 {
    if angle_rad <= APPROACH_ANGLE_DEADZONE_RAD {
        return 0.0;
    }
    let max_rate = (APPROACH_ROTATION_RATE_DEG_S as f32).to_radians();
    let stop_law = (2.0 * accel_rad_s2 * angle_rad).sqrt().min(max_rate);
    // v0.1.6.65: Die Distanzabhängigkeit steckt in w_dir (der Caller
    // rechnet |v_perp|/dist); der Floor hält small w_dir lesbar,
    // MAX_RATE bleibt die absolute Obergrenze.
    let cap = (dir_rate_rad_s * APPROACH_ROT_CAP_FACTOR)
        .max((APPROACH_ROT_CAP_FLOOR_DEG_S as f32).to_radians())
        .min(max_rate);
    stop_law.min(cap)
}

/// v0.1.6.64 (Prompt 6.64): Drehachse (Einheitsvektor) für die
/// Bug-Ausrichtung zum Ziel.
///
/// Normalwinkel (<= [`APPROACH_STABLE_AXIS_ANGLE_DEG`]) und nicht-
/// degeneriert: `forward × dir` (unverändert zu 6.60/6.62 — der Bug
/// folgt dem kürzesten Weg).
///
/// Degeneriert (Winkel ≈ π) ODER Großwinkel: Die Achse wird aus
/// `dir` + FESTER Welt-Referenz abgeleitet — `dir × UP` (Y),
/// Fallback `dir × X` wenn `dir` fast vertikal ist (`|dir.y| > 0.99`).
/// WHY: `forward` rotiert während der Wende mit; die bisherige
/// Hilfsachsen-Wahl (Y/X je `forward.y < 0.9`) sprang beim
/// Überschreiten der Schwelle diskontinuierlich, das Feedforward
/// sättigte auf ±1 → das Schiff stolperte bei der Wende (6.10-
/// Nachtrag: Leerraum-Klick ~180°). Da das Ziel ein Fixpunkt ist,
/// bleibt `dir` (und damit die Achse) konstant. WHY Vorzeichen: Bei
/// ≈ π sind beide Drehsinne gleichwertig; die feste Regel wechselt
/// NIE pro Tick (kein Oszillieren der Wendrichtung).
pub(super) fn approach_rotation_axis(forward: Vec3, dir: Vec3, angle_rad: f32) -> Vec3 {
    let cross = forward.cross(dir);
    let degenerate = cross.length_squared() < 1e-8;
    if !degenerate && angle_rad <= APPROACH_STABLE_AXIS_ANGLE_DEG.to_radians() {
        return cross.normalize();
    }
    if dir.y.abs() > 0.99 {
        dir.cross(Vec3::X).normalize()
    } else {
        dir.cross(Vec3::Y).normalize()
    }
}

/// v0.1.6.64 (Prompt 6.64): Schub-Skalierung (Faktor, multiplikativ
/// mit [`APPROACH_THROTTLE_FRAC`]) aus **Bremsprofil** und **Schub-
/// Gating**.
///
/// Bremsprofil: Bremsdistanz `brake_dist = v² / (2·a_brake)` mit
/// `a_brake = inertia_damping · max_speed / BRAKE_STOP_SECONDS` —
/// dieselbe Formel wie der explizite Physik-Bremszustand (siehe
/// `step_ship_physics` Schritt 4; [`BRAKE_STOP_SECONDS`] ist der
/// exportierte Physik-Konstanten-Bezug, physics.rs bleibt
/// unverändert). Der Schub rampet linear mit `dist / brake_dist` auf
/// 0, sobald die Bremsdistanz erreicht ist (vorher: Vollschub bis
/// 500 m, dann harte Schub→Bremse-Umstellung in
/// Vollgeschwindigkeit — das Taumeln-Moment, 6.10-Befund).
///
/// Schub-Gating: `(1 − angle/π)` skaliert den Schub nach der Bug-
/// ausrichtung — das Schiff richtet sich ERST aus und beschleu-
/// nigert dann (Original-Wunsch „align then throttle"); verhindert
/// das Wegfegen der velocity-ausgerichteten Chase-Cam bei
/// Großdrehungen (6.10-Nachtrag).
pub(super) fn approach_thrust_scale(
    distance_m: f64,
    speed_mps: f32,
    angle_rad: f32,
    template: &ShipTemplate,
) -> f32 {
    let brake_decel = template.inertia_damping * template.max_speed_m_s / BRAKE_STOP_SECONDS;
    let brake_dist_m = f64::from(speed_mps * speed_mps) / (2.0 * f64::from(brake_decel));
    // v ≈ 0 => brake_dist ≈ 0 => kein Bremsbedarf, voller Schub.
    let brake_scale = if brake_dist_m <= f64::EPSILON {
        1.0
    } else {
        // Dimensionsloses Verhältnis: f64→f32 wandelt safe (clamp
        // auf [0, 1] schließt Inf/NaN aus).
        ((distance_m / brake_dist_m).clamp(0.0, 1.0)) as f32
    };
    let align_scale = (1.0 - angle_rad / std::f32::consts::PI).clamp(0.0, 1.0);
    brake_scale * align_scale * APPROACH_THROTTLE_FRAC
}

/// v0.1.6.60 (Prompt 6.60): `AlignToCommand { approach: true }` —
/// startet den Anflug-Autopiloten (KEINE Warp-Runtime, KEIN
/// Energieverbrauch). Antwort via `WarpResult` (gleiches Muster wie
/// die Warp-Kommandos).
///
/// Abgelehnt wird, wenn
/// - bereits eine Warp-/Align-Runtime läuft (der Autopilot-Injektion
///   würde vom deterministischen Flug der Runtime überschrieben),
/// - das Ziel eine [`TargetRef::Position`] mit nicht-finiten
///   Koordinaten ist (v0.1.6.61; Wire-Validität vor Physik),
/// - das eigene Schiff in der Physik-Registry fehlt,
/// - das Ziel nicht aufgelöst werden kann (gleicher Pfad wie der Warp:
///   [`resolve_warp_aim`]),
/// - das Ziel schon innerhalb von [`APPROACH_STOP_DISTANCE_M`} liegt —
///   „bereits angekommen“ (der Autopilot würde sofort enden).
pub(super) fn handle_approach_command(
    ctx: &mut MessageContext<'_>,
    client_id: EntityId,
    target: TargetRef,
) -> ServerMessage {
    if ctx.warp_runtimes.contains_key(&client_id) {
        return warp_result_err(
            "Warp/Align läuft bereits — erst CancelWarpCommand senden".to_string(),
        );
    }
    // v0.1.6.61 (Prompt 6.61): Positions-Ziele mit nicht-finiten
    // Koordinaten ablehnen — Wire-Validität vor Physik (Muster
    // `handle_warp_to_position`).
    if let Err(message) = validate_target_finite(&target) {
        return warp_result_err(message);
    }
    let Some(aim) = resolve_warp_aim(ctx, client_id, &target) else {
        return warp_target_missing(&target);
    };
    let Some(state) = ctx.ship_states.get(&client_id) else {
        return warp_result_err("Eigenes Schiff fehlt in der Physik-Registry".to_string());
    };
    let distance_m = (aim.target_position_m - state.position).length();
    if distance_m <= APPROACH_STOP_DISTANCE_M {
        return warp_result_err(format!(
            "Ziel '{target:?}' bereits in {distance_m:.0} m Entfernung — Anflug nicht nötig"
        ));
    }
    ctx.approaches.insert(
        client_id,
        Approach {
            target_position_m: aim.target_position_m,
        },
    );
    debug!(
        client_id,
        distance_m,
        "Anflug gestartet (Autopilot, {:.0} % Schub)",
        APPROACH_THROTTLE_FRAC * 100.0
    );
    ServerMessage::WarpResult {
        ok: true,
        error: None,
    }
}
