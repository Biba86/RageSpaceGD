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
//! Der Anflug endet (Eintrag entfernt; das Schiff bremst danach per
//! Trägheitsdämpfer aus), wenn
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
    EntityId, FlightInput, ServerMessage, ShipPhysicsState, ShipTemplate, TargetRef,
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
    /// Anflug beendet (Ankunft) — Eintrag wird entfernt; das Schiff
    /// bremst danach per Trägheitsdämpfer aus.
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

/// Ein Autopilot-Tick: Rotationsregelung (Stopp-Gesetz <= 90°/s) +
/// Schub [`APPROACH_THROTTLE_FRAC`] in Zielrichtung; danach
/// Ankunftsprüfung.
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

    let rotation = approach_rotation_input(state, dir, template, dt);
    // Schub: 75 % des Bereichs in WELTRAUM-Richtung Ziel. Die Physik
    // rechnet `rotation * (thrust * max_thrust)` (siehe
    // `step_ship_physics`), daher muss der Input in Schiffs-LOKAL
    // vorliegen: `conjugate * dir` (bei Einheits-Quaternionen:
    // conjugate = inverse). Die per-Achse-Clamp der Physik (±1) ist
    // hier ein No-op (Komponenten <= 0.75).
    let local_thrust = state.rotation.conjugate() * dir * APPROACH_THROTTLE_FRAC;
    ApproachStep::Flying(FlightInput {
        thrust: local_thrust,
        rotation,
    })
}

/// Rotationsregelung: Stopp-Gesetz `omega_des = min(sqrt(2·A·angle),
/// 90°/s)` mit Feedforward gegen die aktuelle Winkelgeschwindigkeit.
/// WHY: Der Bug beschleunigt in Zielrichtung und bremst exakt auf Ziel
/// aus (kein Überschwinger); der Feedforward-Term dämpft Rest-
/// Winkelgeschwindigkeit, sobald die Totzone erreicht ist.
fn approach_rotation_input(
    state: &ShipPhysicsState,
    dir: Vec3,
    template: &ShipTemplate,
    dt: f32,
) -> Vec3 {
    let forward = state.rotation * Vec3::NEG_Z;
    let angle = forward.dot(dir).clamp(-1.0, 1.0).acos();
    let accel = template.angular_accel_rad_s2;
    let max_rate = (APPROACH_ROTATION_RATE_DEG_S as f32).to_radians();

    // Ziel-Winkelgeschwindigkeit: 0 in der Totzone (nur Dämpfung
    // bleibt übrig), sonst Stopp-Gesetz gedeckelt auf 90°/s.
    let desired_rate = if angle <= APPROACH_ANGLE_DEADZONE_RAD {
        0.0
    } else {
        (2.0 * accel * angle).sqrt().min(max_rate)
    };

    let desired_w = if desired_rate <= 0.0 {
        Vec3::ZERO
    } else {
        let mut axis = forward.cross(dir);
        if axis.length_squared() < 1e-8 {
            // Ziel fast direkt hinter dem Bug (Winkel ≈ π): Die Drehachse
            // ist nicht definiert — eine beliebige lotrechte Hilfsachse
            // wählen (deterministisch, wie im Warp-Align).
            let helper = if forward.y.abs() < 0.9 {
                Vec3::Y
            } else {
                Vec3::X
            };
            axis = forward.cross(helper);
        }
        axis.normalize() * desired_rate
    };

    // Feedforward: Der Input gleicht den Winkelgeschwindigkeits-Fehler
    // innerhalb eines Ticks aus (omega_err / (A·dt)); Clamp ±1 = volles
    // Drehmoment.
    let err = desired_w - state.angular_velocity;
    (err / (accel * dt)).min(Vec3::ONE).max(Vec3::NEG_ONE)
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
