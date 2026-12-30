//! Warp-Handler-Kette: `handle_warp_command` /
//! `handle_warp_to_position` (Command-Validität + Ziel-Auflösung),
//! `handle_resolved_warp` (gemeinsamer Instant/Timed-Pfad) und die
//! Ablehnungs-Helfer (`warp_result_err`, `warp_target_missing`,
//! `resolve_warp_aim`, `validate_target_finite`).
//!
//! Rein mechanisch ausgegliedert aus `net.rs` (Prompt v0.1.6.57 —
//! Muster analog `combat/`). v0.1.6.59 (Prompt 6.59): die Kommandos
//! `WarpToCommand`/`WarpToPositionCommand` tragen das Feld `instant`
//! (Sofort-Sprung per Kommando, auch im `Timed`-Modus). Die
//! Warp-Runtime selbst liegt in `crate::warp_runtime` (unangetastet).

use glam::DVec3;
use tracing::debug;

use ragespace_shared::{EntityId, ServerMessage, ShipPhysicsState, TargetRef};

use crate::combat::DEFAULT_SYSTEM_ID;
use crate::warp_mode::WarpMode;
use crate::warp_runtime::{
    default_warp_profile, position_seed, ranged_dropout_position, resolve_object_target,
    target_seed, validate_warp_range, WarpAim, WarpRuntime, WarpRuntimePhase,
};

use super::dispatch::MessageContext;
/// v0.1.6.27 (Prompt 6.8b) / v0.1.6.29 (Prompt 6.8d): Verarbeitet ein
/// Warp-Ziel-Kommando (`WarpToCommand`/`AlignToCommand`) serverautoritär
/// und liefert die `WarpResult`-Antwort zurück (das Senden übernimmt der
/// Caller — gleiches Muster wie [`handle_hangar_transfer`]).
///
/// `range_m` (v0.1.6.29) ist die gewünschte Ankunftsdistanz zum Ziel in
/// Metern. Seit v0.1.6.63 (Prompt 6.63) gilt sie für den GESAMTEN Flug:
/// die Timed-Bahn endet am Standoff-Punkt `Ziel − Richtung × range_m`
/// (der Plan deckt nur die Anflugstrecke `Distanz − range_m` ab; der
/// MIN-Guard prüft die Anflugstrecke), und erst von dort streut der
/// Dropout weiter — der Streu-Punkt liegt mindestens `range_m` vom Ziel
/// (auf diese Distanz addiert die deterministische Streu-Kugel bis zu
/// `DROPOUT_SCATTER_RADIUS_M`). `0.0` reproduziert das Bestandsverhalten
/// (Standoff = Zentrum, der Exklusions-Clamp allein entscheidet).
///
/// `instant` (v0.1.6.59) erzwingt den Sofort-Sprung auch im
/// `Timed`-Modus (siehe [`handle_resolved_warp`]); `AlignToCommand`
/// ruft den Handler immer mit `false` auf.
///
/// [`WarpMode::Instant`]: sofortiger Sprung an den deterministischen
/// Dropout-Streu-Punkt, Physik danach im Ruhezustand — keine Runtime,
/// keine Energie-Abbuchung.
///
/// [`WarpMode::Timed`]: (1) ein laufender Warp in Phase
/// `Warping`/`Dropout` wird nicht überschrieben (erst `CancelWarpCommand`
/// oder Abschluss); (2) Ziel-Auflösung via [`resolve_warp_aim`]; (3)
/// [`WarpRuntime::start`] prüft Reichweite, Mindest-Warprdistanz und —
/// bei `auto_warp` — die Eintrittskosten gegen den Capacitor. Bei einer
/// Ablehnung bleibt kein Registry-Eintrag zurück.
pub(super) fn handle_warp_command(
    ctx: &mut MessageContext<'_>,
    client_id: EntityId,
    target: TargetRef,
    auto_warp: bool,
    range_m: f64,
    instant: bool,
) -> ServerMessage {
    // Command-Validität (v0.1.6.29): Reichweite zuerst prüfen —
    // unabhängig von Ziel, Distanz und Energie.
    if let Err(err) = validate_warp_range(range_m) {
        return warp_result_err(err.message());
    }
    // v0.1.6.61 (Prompt 6.61): Positions-Ziele mit nicht-finiten
    // Koordinaten abgelehnt — Wire-Validität vor Physik (identische
    // Regel wie in [`handle_warp_to_position`]).
    if let Err(message) = validate_target_finite(&target) {
        return warp_result_err(message);
    }
    // Ziel-Auflösung (Katalog bzw. Physik-States) + deterministischer
    // Streu-Seed (wie vor 6.8d aus dem TargetRef abgeleitet).
    let Some(aim) = resolve_warp_aim(ctx, client_id, &target) else {
        return warp_target_missing(&target);
    };
    let seed = target_seed(&target);
    handle_resolved_warp(
        ctx,
        client_id,
        ResolvedWarpPlan {
            aim,
            seed,
            range_m,
            auto_warp,
            instant,
            label: format!("{target:?}"),
        },
    )
}

/// v0.1.6.29 (Prompt 6.8d): Verarbeitet `WarpToPositionCommand` — einen
/// Warp zu einer reinen Welt-Position (f64-Meter, z. B. aus einem
/// Bookmark) ohne [`TargetRef`].
///
/// Nicht-finite Koordinaten werden abgelehnt (Wire-Validität vor Physik).
/// Die Exklusions-Sphäre ist `0.0` (eine reine Position hat keinen
/// Standoff-Radius); der Streu-Seed stammt aus [`position_seed`], damit
/// Bookmark-Warps deterministisch reproduzierbar streuen.
///
/// `instant` (v0.1.6.59): Sofort-Sprung per Kommando, analog
/// [`handle_warp_command`].
pub(super) fn handle_warp_to_position(
    ctx: &mut MessageContext<'_>,
    client_id: EntityId,
    position_m_f64: [f64; 3],
    range_m: f64,
    instant: bool,
) -> ServerMessage {
    if let Err(err) = validate_warp_range(range_m) {
        return warp_result_err(err.message());
    }
    if !position_m_f64.iter().all(|value| value.is_finite()) {
        return warp_result_err(
            "Warp-Position muss finite Koordinaten (f64-Meter) enthalten".to_string(),
        );
    }
    let aim = WarpAim {
        target_position_m: DVec3::new(position_m_f64[0], position_m_f64[1], position_m_f64[2]),
        exclusion_radius_m: 0.0,
    };
    let seed = position_seed(aim.target_position_m);
    handle_resolved_warp(
        ctx,
        client_id,
        ResolvedWarpPlan {
            aim,
            seed,
            range_m,
            auto_warp: true,
            instant,
            label: format!("Position {:?}", aim.target_position_m),
        },
    )
}

/// v0.1.6.29 (Prompt 6.8d): Einheits-Helfer für eine abgelehnte
/// `WarpResult`-Antwort (vermeidet wiederholtes Inline-Konstruieren).
/// v0.1.6.60: `pub(super)` — auch der Anflug-Autopilot
/// (`net/approach.rs`) lehnt damit ab.
pub(super) fn warp_result_err(error: String) -> ServerMessage {
    ServerMessage::WarpResult {
        ok: false,
        error: Some(error),
    }
}

/// v0.1.6.59 (Prompt 6.59): Bundle für [`handle_resolved_warp`] — die
/// gemeinsame Instant/Timed-Signatur hätte sonst 8 Parameter (Clippy-
/// Limit `too_many_arguments` = 7). Rein mechanisch, keine
/// Semantik-Änderung.
struct ResolvedWarpPlan {
    aim: WarpAim,
    seed: u64,
    range_m: f64,
    auto_warp: bool,
    instant: bool,
    label: String,
}

/// v0.1.6.29 (Prompt 6.8d): Gemeinsamer Instant/Timed-Codepfad für einen
/// aufgelösten Warp-Zielpunkt (`aim` + deterministischer `seed` +
/// gewünschte `range_m`). `label` dient nur dem Logging (TargetRef bzw.
/// Position).
///
/// v0.1.6.59 (Prompt 6.59): `instant` erzwingt den Instant-Zweig auch im
/// `Timed`-Modus (per-Kommando-Sofort-Sprung, z. B. Doppelklick im
/// Übersichtspanel); der Modus selbst bleibt unverändert (`Timed` bleibt
/// Produktions-Default).
///
/// Invariante: im `Instant`-Modus (und bei `instant == true`) wird
/// `auto_warp == true` erwartet (Align wird von [`handle_warp_command`]
/// schon abgefangen); die defensive Prüfung unten bleibt als Schutz vor
/// künftigen Callern.
fn handle_resolved_warp(
    ctx: &mut MessageContext<'_>,
    client_id: EntityId,
    plan: ResolvedWarpPlan,
) -> ServerMessage {
    let ResolvedWarpPlan {
        aim,
        seed,
        range_m,
        auto_warp,
        instant,
        label,
    } = plan;
    // Zweig Instant: sofortiger Positionswechsel (Bestandsverhalten).
    // v0.1.6.59: `instant` betreibt denselben Zweig auch im `Timed`-Modus.
    if ctx.warp_mode == WarpMode::Instant || instant {
        if !auto_warp {
            return warp_result_err(
                "Align-Manöver erfordert WarpMode::Timed (Instant-Modus: kein Align-Fenster)"
                    .to_string(),
            );
        }
        // v0.1.6.59: Ein im `Timed`-Modus noch laufender Warp wird
        // verworfen — sonst würde der Runtime-Tick die Sprung-Position
        // sofort wieder überschreiben. Im reinen `Instant`-Modus ist die
        // Registry leer (No-op).
        ctx.warp_runtimes.remove(&client_id);
        // v0.1.6.60 (Prompt 6.60): Sofort-Sprung bricht einen laufenden
        // Anflug ab — das Schiff steht am Sprung-Ziel im Ruhezustand.
        ctx.approaches.remove(&client_id);
        // v0.1.6.29: Reichweiten-Offset — Ankunft in
        // [range_m, range_m + DROPOUT_SCATTER_RADIUS_M] um das Ziel.
        let scatter_m =
            ranged_dropout_position(seed, aim.target_position_m, aim.exclusion_radius_m, range_m);
        if let Some(state) = ctx.ship_states.get_mut(&client_id) {
            *state = ShipPhysicsState::new();
            // v0.1.6.42 (Roadmap 6.8o): Position ist direkt f64;
            // Ruhezustand (Geschwindigkeit/Rotation) aus `new()`.
            state.position = scatter_m;
        }
        debug!(
            client_id,
            %label,
            range_m,
            "Instant-Warp: Sprung an den deterministischen Streu-Punkt"
        );
        return ServerMessage::WarpResult {
            ok: true,
            error: None,
        };
    }

    // Zweig Timed: 4-Phasen-Runtime starten.
    // 1) Laufender Warp in Flug-Phase: erst abbrechen oder abwarten.
    let busy = matches!(
        ctx.warp_runtimes.get(&client_id).map(WarpRuntime::phase),
        Some(WarpRuntimePhase::Warping(_)) | Some(WarpRuntimePhase::Dropout)
    );
    if busy {
        return warp_result_err(
            "Warp läuft bereits — erst CancelWarpCommand senden oder Abschluss abwarten"
                .to_string(),
        );
    }
    // 2) Eigenen Physik-Zustand + Capacitorstand lesen.
    let ship_position_m = match ctx.ship_states.get(&client_id) {
        Some(state) => state.position,
        None => {
            return warp_result_err("Eigenes Schiff fehlt in der Physik-Registry".to_string());
        }
    };
    let capacitor_gj = ctx.combat.capacitor_gj(client_id).map_or(0.0, f64::from);
    // Start prüfen + Runtime (ein-)legen; bei Ablehnung den Registry-
    // Eintrag wieder entfernen (keine Zombie-Runtimes).
    let started = {
        let runtime = ctx.warp_runtimes.entry(client_id).or_default();
        runtime.start(
            default_warp_profile(),
            // v0.1.6.29: `start` besitzt den Streu-Seed (u64, Copy) statt
            // des TargetRef; `range_m` wurde bereits validiert (siehe
            // `validate_warp_range`) und geht vor Distanz/Energie in die
            // Start-Prüfung.
            seed,
            aim,
            range_m,
            ship_position_m,
            capacitor_gj,
            auto_warp,
        )
    };
    if let Err(err) = started {
        ctx.warp_runtimes.remove(&client_id);
        debug!(
            client_id,
            %label,
            range_m,
            error = %err.message(),
            "Warp-Start abgelehnt"
        );
        return warp_result_err(err.message());
    }
    // v0.1.6.60 (Prompt 6.60): Ein akzeptierter Warp hat Vorrang — ein
    // laufender Anflug wird verworfen (der Runtime-Tick überschreibt
    // den Flug deterministisch; beide Autopiloten würden kollidieren).
    ctx.approaches.remove(&client_id);
    debug!(
        client_id,
        %label,
        range_m,
        auto_warp,
        "Warp-Runtime gestartet (Phase Aligning)"
    );
    ServerMessage::WarpResult {
        ok: true,
        error: None,
    }
}

/// v0.1.6.27 (Prompt 6.8b): Einheitliche Ablehnung, wenn ein Warp-Ziel
/// nicht aufgelöst werden kann (Objekt außerhalb des aktuellen Systems
/// bzw. Entity nicht in der Physik-Registry). v0.1.6.60: `pub(super)` —
/// auch der Anflug-Autopilot (`net/approach.rs`) lehnt damit ab.
pub(super) fn warp_target_missing(target: &TargetRef) -> ServerMessage {
    ServerMessage::WarpResult {
        ok: false,
        error: Some(format!("Warp-Ziel '{target:?}' nicht gefunden")),
    }
}

/// v0.1.6.61 (Prompt 6.61): Finite-Check für [`TargetRef::Position`] —
/// nicht-finite Koordinaten (NaN/±Inf) werden abgelehnt, BEVOR sie in
/// Seed/Physik laufen (Wire-Validität vor Physik; identische Meldung wie
/// der Inline-Check in [`handle_warp_to_position`]).
/// [`TargetRef::Object`] und [`TargetRef::Entity`] sind immer gültig.
///
/// `Err` trägt die Ablehnungs-Meldung als `String` (kleiner Err-Typ —
/// `ServerMessage` wäre zu groß für `Result`; Clippy `result_large_err`);
/// der Caller wrappt sie in [`warp_result_err`].
pub(super) fn validate_target_finite(target: &TargetRef) -> Result<(), String> {
    if let TargetRef::Position(coords) = target {
        if !coords.iter().all(|value| value.is_finite()) {
            return Err("Warp-Position muss finite Koordinaten (f64-Meter) enthalten".to_string());
        }
    }
    Ok(())
}

/// v0.1.6.27 (Prompt 6.8b): Löst ein Warp-Ziel in [`WarpAim`] auf.
///
/// [`TargetRef::Object`]: Katalog des Systems, in dem das Schiff gerade
/// steht (authoritative Zone via [`CombatWorld::ship_zone`], Fallback
/// Startzone). [`TargetRef::Entity`]: Position aus den Physik-States,
/// Exklusionsradius `0.0` (Schiffe haben keinen Standoff-Radius).
/// [`TargetRef::Position`] (v0.1.6.61): die Ziel-Position selbst,
/// Exklusionsradius `0.0`; nicht-finite Koordinaten liefern `None`
/// (Defense-in-depth — die Caller lehnen vorher via
/// [`validate_target_finite`] mit präziser Meldung ab).
///
/// v0.1.6.60 (Prompt 6.60): `pub(super)` — der Anflug-Autopilot
/// (`net/approach.rs`) nutzt dieselbe Ziel-Auflösung.
pub(super) fn resolve_warp_aim(
    ctx: &MessageContext<'_>,
    client_id: EntityId,
    target: &TargetRef,
) -> Option<WarpAim> {
    match target {
        TargetRef::Object(_) => {
            let system_id = ctx
                .combat
                .ship_zone(client_id)
                .map(|zone| zone.system_id.clone())
                .unwrap_or_else(|| DEFAULT_SYSTEM_ID.to_string());
            let system = ctx.catalog.system(&system_id)?;
            resolve_object_target(&system.space_objects, target)
        }
        TargetRef::Entity(entity_id) => {
            let state = ctx.ship_states.get(entity_id)?;
            Some(WarpAim {
                target_position_m: state.position,
                exclusion_radius_m: 0.0,
            })
        }
        // v0.1.6.61 (Prompt 6.61): reines Positions-Ziel (Leerraum-
        // Doppelklick / Asteroiden- & Wrack-Anflug). Exklusion 0.0 wie
        // bei Entity/Bookmark-Warps (Muster `handle_warp_to_position`).
        TargetRef::Position([x, y, z]) => {
            if !(x.is_finite() && y.is_finite() && z.is_finite()) {
                return None;
            }
            Some(WarpAim {
                target_position_m: DVec3::new(*x, *y, *z),
                exclusion_radius_m: 0.0,
            })
        }
    }
}
