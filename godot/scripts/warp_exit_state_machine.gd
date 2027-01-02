extends RefCounted
## v0.1.6.75 (Prompt warp_exit_telemetry): PURE, telemetrie-getriebene
## Exit-State-Machine fuer den Warp-FX. Env-Gate-Logik + FX-Schaltung leben
## in main.gd (Glue) bzw. warp_exit_preview.gd (Debug) — diese Datei ist
## bewusst NETZFREI (extends RefCounted, kein class_name, keine Knoten,
## keine Wanduhr: alle Zeiten werden als `now_s`-Parameter gereicht =>
## deterministisch headless-testbar, Selftest warp_exit_selftest.gd).
##
## WHY (Nutzer-Ziel): der visuelle Warp-Exit soll NUR feuern, wenn echte
## Server-Telemetrie den Abfall von Warp-Tempo auf Sub-Warp BESTAETIGT
## (plus kurz konfigurierbare Verzoegerung) — Tunnel bleibt während des
## Warps bestehen, GENAU EIN Exit-Blitz am tatsaechlichen Dropout, danach
## volles Reset. Die fruehere Wanduhr-Schaltung (6.71.1: t_frac =
## elapsed/gemessene Dauer) bildet den Exit-Blitz (Matrix-Fenster
## 0,75-0,825) damit auf eine starre Wanduhr-Zeit ab — bei distanzabhaengig
## langer Warpdauer landete der Blitz weit nach dem echten Dropout.
##
## Server-Semantik (crates/ragespace_shared/src/warp.rs + warp_runtime/
## tick.rs, verifiziert 01.01.2027): der Plan endet mit
## v = k_decel·exit_radius = MAX(0, v_dropout) — beim Default-Fregatten-
## Profil (250 m/s Subwarp) also exakt 100 m/s; das Tempo FAELLT also
## niemals UNTER 100 m/s, es erreicht sie erst am Plan-Ende. Darum:
## (a) Phasen-Bestätigung dropout/done ist der Primaer-Pfad (der Server
## sendet bei jedem Phasenwechsel SOFORT Telemetrie, ~5 Hz dazwischen),
## (b) der Tempo-Pfad (speed_mps <= EXIT_THRESHOLD_MPS) ist die
## Robustanz-Schicht fuer Profile, deren Dropout-Tempo unter der Schwelle
## liegt — und braucht den `was_fast`-Latch (bei Warp-Beginn ist das Tempo
## erst ~0: ohne Latch wurde der Exit sofort faelsch-bestätigt).
##
## Zustandskette: idle -> buildup -> cruise -> cooldown -> fadeout ->
## done (oder aborted bei Stale-Timeout — CancelWarpCommand sendet KEINE
## End-Telemetrie, Präzedenz warp_hud.gd IDLE_TIMEOUT_S = 3.0).
##
## Zeitbasis-Kopplung an warp_visual_weights.gd (KONSTANTIERT abgeleitet,
## keine zweite Timeline — §8-Vertrag): CRUISE_T = FLASH1_FADE_END (0,28:
## hier ist Blitz 1 voellig abgeklungen) und FADE_GATE_T =
## FLASH2_ATTACK_START (0,735: hier beginnt Blitz 2 gerade erst —
## Gewicht exakt 0). Alle sieben Layer-Gewichte + warp_fx_hull() sind bei
## 0,28 und 0,735 IDENTISCH (beide < HULL_CRUISE_END 0,75 => Cruise-
## Huelle; Plasma/Filamente/Streaks voll; Portal/Blitze 0) => der Sprung
## CRUISE_T -> FADE_GATE_T zu Exit-Beginn ist VISUELL NAHTLOS.
## warp_fx_hull() bleibt die single FX-Intensitaets-Autoritaet (wird NIE
## angefasst).

## Exit-Schwelle (m/s) — Spiegelt die Server-Konstante
## ragespace_shared::warp::MAX_WARP_DROPOUT_MPS (100.0); v_dropout des
## Default-Profills = (250·0.5).min(100) = 100 m/s. ACHTUNG: keine
## Wire-Verdrahtung (Wire byte-identisch) — bei einer Server-Aenderung von
## MAX_WARP_DROPOUT_MPS muss dieser Wert manuell nachgezogen werden.
const EXIT_THRESHOLD_MPS := 100.0
## Konfigurierbare Exit-Verzoegerung (s): Bestätigung -> Exit-Start. Der
## Nutzer-Wunsch "plus eine kurz konfigurierbare Verzoegerung" lebt
## HIER (einzige Stelle) und wird im Exit-Preview als Rest-Verzoegerung
## angezeigt.
const EXIT_DELAY_S := 0.35
## Aufbau-Zeit (s) der Huelle von t_frac 0 auf CRUISE_T (Blitz 1 bei
## t_frac 0,175 => bei BUILDUP_S·0,175/0,28 = 1,25 s — Abnahmekriterium
## "Anstieg->Blitz in den ersten ~2 s" aus 6.71.1 bleibt erfuellt).
const BUILDUP_S := 2.0
## Cruise-Halt (t_frac): Blitz-1-Ausklang zu Ende (aus den Weights
## abgeleitet — keine zweite Timeline).
const CRUISE_T := preload("res://scripts/warp_visual_weights.gd").FLASH1_FADE_END
## Exit-Gate (t_frac): Blitz-2-Attacken-Start (aus den Weights abgeleitet;
## dort ist flash2 exakt 0 und die Huelle noch Cruise => nahtloser Sprung).
const FADE_GATE_T := preload("res://scripts/warp_visual_weights.gd").FLASH2_ATTACK_START
## Blend-Zeit (s) vom aktuellen t_frac auf FADE_GATE_T (safety-net: bei
## abgeleiteten Gates visuell ein No-op — alle Gewichte identisch).
const FADE_BLEND_S := 0.15
## Exit-Sequenz (s): t_frac FADE_GATE_T -> 1,0 (Blitz-2-Fenster
## 0,735-0,90 bekommt ~0,87 s — Referenzvideo: ~0,76 s).
const EXIT_SEQ_S := 1.4
## Stale-Timeout (s) fuer NICHT bestaetigte aktive Zustaende — gleiches
## Vorbild wie warp_hud.gd IDLE_TIMEOUT_S (Cancel sendet keine End-
## Telemetrie). Bestaetigte Exits (cooldown/fadeout) laufen zu Ende.
const STALE_TIMEOUT_S := 3.0

## Zustaende (Strings — Debug-Anzeige im Exit-Preview).
const STATE_IDLE := "idle"
const STATE_BUILDUP := "buildup"
const STATE_CRUISE := "cruise"
const STATE_COOLDOWN := "cooldown"
const STATE_FADEOUT := "fadeout"
const STATE_DONE := "done"
const STATE_ABORTED := "aborted"

## Wire-Phasen (messages.rs::WarpTelemetryPhase, Kleinbuchstaben am Wire).
## v0.1.6.95 (Roadmap 6.10): "aligning" bewusst NICHT aktiv — der Server
## sendet die Align-Phase sofort bei Warp-Bestellung, das Schiff dreht sich
## aber erst. Der Tunnel soll exakt beim echten Warp-Start (erste aktive
## Phase = "accelerating") laufen, nicht schon waehrend des Ausrichtens;
## ein reines Align-Manöver (auto_warp = false) bekommt dadurch ueberhaupt
## keinen Tunnel mehr (es folgt kein Warp).
const PHASES_ACTIVE := ["accelerating", "cruising", "decelerating", "dropout"]
## Phasen mit Tempo-Pflicht (das Schiff muss schon Warp-Tempo gehabt haben,
## bevor ein Fall UNTER die Schwelle als Dropout zaehlen darf).
const PHASES_SPEED_CHECK := ["cruising", "decelerating"]
## Phasen, die den Dropout PRIMAER bestaetigen (Server-Autoritaet).
const PHASES_CONFIRM := ["dropout", "done"]

var _state := STATE_IDLE
var _t_frac := 0.0
var _now_s := 0.0
var _last_feed_s := -1.0
var _last_phase := ""
var _last_speed_mps := 0.0
var _buildup_start_s := 0.0
var _confirm_at_s := 0.0
var _fade_t0_s := 0.0
var _fade_from_t := 0.0
var _fade_ramping := false
## Latch (Einwege-Hysterese): das Schiff hatte schon ueber der Exit-
## Schwelle gelegen (ein echter Warp tut das fast sofort — v(t)
## ueberschreitet 100 m/s in Millisekunden). Ohne diesen Latch wurde
## der Exit faelsch_bestaetigt, weil bei Warp-Beginn das Tempo erst ~0
## ist. Lost werden kann der Latch nicht (bewusst). Zusammen mit dem
## Cooldown-Commitment (bestaetigte Laeufe ignorieren weitere Feeds)
## ist der Tempo-Exit damit EINWEG — Jitter um die Schwelle und spaete
## Pakete koennen einen einmal bestaetigten Exit nicht mehr
## zurueckpfeifen.
var _was_fast := false
## Einmal-Flag fuer die Glue (main.gd::_warp_exit_tick): stop_effect()
## aufrufen, wenn die Exit-Sequenz fertig ist ODER der Stale-Timeout
## abgebrochen hat.
var _stop_pending := false


## Vollstaendiger Reset (Disconnect-Pfad main.gd::_clear_ships).
func reset() -> void:
	_state = STATE_IDLE
	_t_frac = 0.0
	_now_s = 0.0
	_last_feed_s = -1.0
	_last_phase = ""
	_last_speed_mps = 0.0
	_was_fast = false
	_stop_pending = false
	_fade_ramping = false


## Eine Telemetrie-Snapshot (Bridge warp_telemetry_received, ~5 Hz +
## sofort bei Phasenwechsel). `now_s` muss DIESELBE Zeitbasis wie tick()
## haben (main.gd: Time.get_ticks_msec()·0.001; das Preview: Sim-Uhr).
func feed(phase: String, speed_mps: float, now_s: float) -> void:
	_last_feed_s = now_s
	_last_phase = phase
	_last_speed_mps = speed_mps
	if _state == STATE_IDLE or _state == STATE_DONE or _state == STATE_ABORTED:
		# Neuer Warp (oder Uebernahme aus einer alten Exit-Sequenz).
		if _is_active_phase(phase):
			_begin_warp(now_s)
		return
	if _state == STATE_FADEOUT:
		# Exit-Lauf ist committed — nur ein NEUER Warp darf uebernehmen
		# (Edge-Case: Sofort-Warp innerhalb ~2 s; sonst Ende abwarten).
		if _is_active_phase(phase):
			_begin_warp(now_s)
		return
	# buildup / cruise / cooldown:
	if _is_confirm_phase(phase):
		# dropout/done = Server-Autoritaet: Bestätigung sofort (Priority
		# ueber den Tempo-Pfad); cooldown laeuft bereits => kein Doppel-
		# Exit (GENAU-EIN-Blitz-Vertrag).
		if _state != STATE_COOLDOWN:
			_confirm_exit(now_s)
		return
	if _state == STATE_COOLDOWN:
		return  # Bestaetigung eingegangen — Warten auf die Verzoegerung.
	if not PHASES_SPEED_CHECK.has(phase):
		return  # aligning/accelerating/idle/"": kein Tempo-Pfad.
	if not is_finite(speed_mps):
		return
	# Einwege-Trigger (Hysterese): erst wenn das Schiff einmal ueber der
	# Schwelle war (_was_fast), darf ein Sample <= Schwelle den Dropout
	# bestaetigen; danach ist der Lauf ueber cooldown commited (Jitter/
	# spaete Pakete pfeifen den Exit nicht zurueck).
	if speed_mps > EXIT_THRESHOLD_MPS:
		_was_fast = true
	elif _was_fast:
		_confirm_exit(now_s)


## Ein Simulationstick — wird von der Glue PRO FRAME mit der aktuellen
## Zeit getaktet (feed() trifft nur ~5 Hz ein; die Rampen brauchen
## Frame-Genauigkeit fuer weiche Blitze).
func tick(now_s: float) -> void:
	_now_s = now_s
	if _state == STATE_BUILDUP:
		var u := (now_s - _buildup_start_s) / BUILDUP_S
		if u >= 1.0:
			_state = STATE_CRUISE
			_t_frac = CRUISE_T
		else:
			_t_frac = CRUISE_T * u
	elif _state == STATE_CRUISE:
		# Tunnel DAUERT: t_frac bleibt auf CRUISE_T (kein Drift ins
		# Blitz-2-Fenster — der Exit kommt ausschliesslich von feed()).
		_t_frac = CRUISE_T
	elif _state == STATE_COOLDOWN:
		_t_frac = CRUISE_T
		if now_s - _confirm_at_s >= EXIT_DELAY_S:
			_state = STATE_FADEOUT
			_fade_t0_s = now_s
			_fade_from_t = _t_frac
			_fade_ramping = false
	elif _state == STATE_FADEOUT:
		_tick_fadeout(now_s)
	# Stale-Timeout NUR fuer nicht bestaetigte aktive Zustaende — ein
	# bestaetigter Exit (cooldown/fadeout) laeuft immer zu Ende.
	if _state == STATE_BUILDUP or _state == STATE_CRUISE:
		if _last_feed_s >= 0.0 and now_s - _last_feed_s > STALE_TIMEOUT_S:
			_state = STATE_ABORTED
			_stop_pending = true


## Fortschritt 0..1 fuer warp_fx.streak_progress (external_timing).
## idle/aborted => 0.0 (Huelle 0, Layer verborgen); done => 1.0
## (Sequenz komplett — Huelle/Gewichte dort ohnehin 0).
func t_frac() -> float:
	if _state == STATE_IDLE or _state == STATE_ABORTED:
		return 0.0
	return _t_frac


## wahr in buildup/cruise/cooldown/fadeout (Glue: Effekt an +
## streak_progress speisen).
func is_active() -> bool:
	return _state == STATE_BUILDUP or _state == STATE_CRUISE \
		or _state == STATE_COOLDOWN or _state == STATE_FADEOUT


## Einmal-Vertrag fuer die Glue: true genau einmal, wenn stop_effect()
## faellig ist (Exit-Sequenz fertig ODER Stale-Abbruch).
func consume_stop() -> bool:
	var pending := _stop_pending
	_stop_pending = false
	return pending


## Rest-Verzoegerung bis Exit-Start (s) — 0 ausserhalb cooldown
## (Debug-Anzeige im Exit-Preview).
func remaining_delay_s() -> float:
	if _state != STATE_COOLDOWN:
		return 0.0
	return maxf(0.0, _confirm_at_s + EXIT_DELAY_S - _now_s)


## Name des aktuellen Zustands (Debug/Preview/Log).
func state_name() -> String:
	return _state


func _begin_warp(now_s: float) -> void:
	_state = STATE_BUILDUP
	_t_frac = 0.0
	_buildup_start_s = now_s
	_was_fast = false
	_stop_pending = false


func _confirm_exit(now_s: float) -> void:
	_state = STATE_COOLDOWN
	_confirm_at_s = now_s


func _tick_fadeout(now_s: float) -> void:
	if not _fade_ramping:
		# Phase 1 (Blend): aktueller t_frac -> FADE_GATE_T. Bei den
		# abgeleiteten Gates (CRUISE_T) visuell ein No-op.
		var bu := (now_s - _fade_t0_s) / FADE_BLEND_S
		if bu < 1.0:
			_t_frac = lerpf(_fade_from_t, FADE_GATE_T, bu)
			return
		_t_frac = FADE_GATE_T
		_fade_ramping = true
		_fade_t0_s = now_s
	# Phase 2 (Rampe): FADE_GATE_T -> 1,0 (Blitz 2 + Aufloesung).
	var ru := (now_s - _fade_t0_s) / EXIT_SEQ_S
	if ru >= 1.0:
		_t_frac = 1.0
		_state = STATE_DONE
		_stop_pending = true
	else:
		_t_frac = lerpf(FADE_GATE_T, 1.0, ru)


func _is_active_phase(phase: String) -> bool:
	return PHASES_ACTIVE.has(phase)


func _is_confirm_phase(phase: String) -> bool:
	return PHASES_CONFIRM.has(phase)