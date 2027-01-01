extends Node
## v0.1.6.75 (Prompt warp_exit_telemetry): Exit-Preview — simulierte
## Warp-Telemetrie-Szenarien gegen DIESELBE Exit-State-Machine wie das
## echte Spiel (warp_exit_state_machine.gd). Env-Gate
## RAGESPACE_WARP_EXIT_PREVIEW=1 (Hook main.gd::_ready, Muster
## RAGESPACE_WARP_DEBUG). Ziel: Abnahme der Exit-Logik OHNE echten Warp —
## Schwellwert-Durchstieg (m/s), Einwege-Trigger (was_fast-Latch),
## Exit-Verzoegerung, dropout/done-Prioritaet, Jitter + Paketluecken,
## Stale-Abbruch bei Cancel, GENAU-EIN-Blitz + Reset.
##
## Bedienung: 1 = Normalwarp, 2 = Dropout direkt (Phase ohne Tempoweg),
## 3 = Jitter + Paketluecke, 4 = Abbruch (Telemetrie stoppt), R = neu
## starten. Anzeige: Tempo (format_utils, mit Einheit), Phase,
## State-Machine-Zustand, Rest-Verzoegerung, t_frac + Blitz-/Plasma-
## Gewichte (Zahlen-Beobachtung des Exits).
##
## Kein `class_name` (Konvention warp_fx.gd); _sim_at() ist PURE
## (headless-testbar, Selftest-Gruppe 12 fuellt sie ohne UI).

const EXIT_SM := preload("res://scripts/warp_exit_state_machine.gd")
const FORMAT_UTILS := preload("res://scripts/format_utils.gd")
const VISUAL_WEIGHTS := preload("res://scripts/warp_visual_weights.gd")

## Sim-Warp-Tempo: 3 AU/s in m/s — Cruise des Default-WarpProfils
## (siehe format_utils.gd SPEED_AU_THRESHOLD_MPS-Kommentar).
const SIM_V_MAX_MPS := 3.0 * FORMAT_UTILS.AU_M
## Telemetrie-Rate der Bridge (~5 Hz); Phasenwechsel werden sofort
## gefeuert (Server-Verhalten warp_runtime/telemetry.rs).
const TELEMETRY_STEP_S := 0.2
## Szenario-Kurznamen (Label-Kopfzeile).
const SCENARIO_NAMES := {
	1: "Normalwarp aligning->...->dropout->done",
	2: "Dropout direkt (Phase ohne Tempoweg)",
	3: "Jitter + Paketluecke (Einwege-Trigger)",
	4: "Abbruch (Telemetrie stoppt -> Stale)",
}

var _sm = null
var _sim_t := 0.0
var _next_feed_t := 0.0
var _last_emitted := ""
var _scenario := 1
var _running := false
var _lbl: Label = null


## Einmaliges Verdrahten durch main.gd (Node-zuerst-Regel: add_child
## VOR setup). Kein setup(camera) noetig — der Preview rendert keine
## 3D-Layer, nur Zahlen.
func setup() -> void:
	_sm = EXIT_SM.new()
	var layer := CanvasLayer.new()
	layer.layer = 20
	add_child(layer)
	_lbl = Label.new()
	_lbl.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_lbl.set_anchors_and_offsets_preset(Control.PRESET_BOTTOM_LEFT)
	_lbl.offset_left = 16.0
	_lbl.offset_top = -150.0
	_lbl.offset_right = 660.0
	_lbl.offset_bottom = -16.0
	_lbl.vertical_alignment = VERTICAL_ALIGNMENT_BOTTOM
	layer.add_child(_lbl)
	_start_scenario(1)


func _unhandled_input(event: InputEvent) -> void:
	if not (event is InputEventKey) or not event.pressed or event.echo:
		return
	if event.keycode == KEY_1:
		_start_scenario(1)
	elif event.keycode == KEY_2:
		_start_scenario(2)
	elif event.keycode == KEY_3:
		_start_scenario(3)
	elif event.keycode == KEY_4:
		_start_scenario(4)
	elif event.keycode == KEY_R:
		_start_scenario(_scenario)


func _start_scenario(n: int) -> void:
	_scenario = n
	_sim_t = 0.0
	_next_feed_t = 0.0
	_last_emitted = ""
	_running = true
	_sm.reset()


func _process(delta: float) -> void:
	if _sm == null:
		return
	if _running:
		_sim_t += delta
		var telem: Array = _sim_at(_scenario, _sim_t)
		if not telem.is_empty():
			# ~5-Hz-Raster ODER sofort bei Phasenwechsel (Server-Verhalten).
			if _sim_t >= _next_feed_t or String(telem[0]) != _last_emitted:
				_sm.feed(String(telem[0]), float(telem[1]), _sim_t)
				_last_emitted = String(telem[0])
				_next_feed_t = _sim_t + TELEMETRY_STEP_S
	_sm.tick(_sim_t)
	_update_label()


## Simulierte Server-Telemetrie fuer Szenario `scenario` zur Sim-Zeit `t`.
## Rueckgabe: [phase, speed_mps] oder [] = Paketluecke (kein Snapshot).
## PURE — der Selbst-Test (Gruppe 12) fuellt diese Funktion ohne UI/Knoten.
func _sim_at(scenario: int, t: float) -> Array:
	if scenario == 1:
		# Normalwarp: aligning -> accelerating (exp) -> cruising ->
		# decelerating (log-linear auf 100 m/s = Server-Endtempo) ->
		# dropout (haelt 100 m/s) -> done.
		if t < 1.0:
			return ["aligning", 30.0 * t]
		if t < 2.5:
			return ["accelerating", _accel_v(t)]
		if t < 8.0:
			return ["cruising", _accel_v(2.5)]
		if t < 10.0:
			return ["decelerating", _decel_v(t, 8.0, 10.0, _accel_v(2.5), 100.0)]
		if t < 11.0:
			return ["dropout", 100.0]
		if t < 11.6:
			return ["done", 100.0]
		return []
	if scenario == 2:
		# Dropout direkt: nach der Acceleration SPRINGT die Phase auf
		# dropout (Tempo-Pfadueberbrueckt) — prueft die Prioritaet der
		# Phasen-Bestaetigung; die Luecke dazwischen ist Absicht.
		if t < 1.0:
			return ["aligning", 30.0 * t]
		if t < 2.0:
			return ["accelerating", _accel_v(t)]
		if t < 2.5:
			return []
		if t < 3.5:
			return ["dropout", 100.0]
		if t < 4.1:
			return ["done", 100.0]
		return []
	if scenario == 3:
		# Jitter + Paketluecke: decelerating mit +-10 %-Jitter um die
		# Schwelle + 0,3-s-Luecke (innerhalb STALE_TIMEOUT_S — darf
		# keinen Abbruch ausloesen).
		if t < 1.0:
			return ["aligning", 30.0 * t]
		if t < 2.5:
			return ["accelerating", _accel_v(t)]
		if t < 5.0:
			return ["cruising", _accel_v(2.5)]
		if t >= 6.2 and t < 6.5:
			return []
		if t < 7.0:
			var base := _decel_v(t, 5.0, 7.0, _accel_v(2.5), 95.0)
			return ["decelerating", base * (1.0 + 0.10 * sin(13.0 * t))]
		return []
	# Szenario 4: Abbruch — Telemetrie stoppt nach dem Cruise
	# (CancelWarpCommand-Aehnliches: keine End-Phasen-Telemetrie).
	if t < 1.0:
		return ["aligning", 30.0 * t]
	if t < 2.5:
		return ["accelerating", _accel_v(t)]
	if t < 3.0:
		return ["cruising", _accel_v(2.5)]
	return []


## Exponentielle Acceleration ab t=1,0 s (k=3/s): v(t) = VMAX·(1-e^-3(t-1)).
func _accel_v(t: float) -> float:
	return SIM_V_MAX_MPS * (1.0 - exp(-3.0 * (t - 1.0)))


## Log-linearer Tempo-Fall v_start -> v_end ueber [t0, t1] (aehnlich der
## Server-Abbremskurve — fuer die Schwellwert-Dynamik identisch relevant).
func _decel_v(t: float, t0: float, t1: float, v_start: float, v_end: float) -> float:
	var u := clampf((t1 - t) / (t1 - t0), 0.0, 1.0)
	return v_end * pow(v_start / v_end, u)


func _update_label() -> void:
	if _lbl == null:
		return
	var tf: float = _sm.t_frac()
	var w: Dictionary = VISUAL_WEIGHTS.all_weights(tf)
	var lines := PackedStringArray([
		"Exit-Preview — Szenario %d: %s" % [_scenario, SCENARIO_NAMES[_scenario]],
		"Tasten 1-4 = Szenario, R = neu | Sim-Zeit %.1f s" % _sim_t,
		"Tempo: %s   Phase: %s" % [FORMAT_UTILS.format_speed(_sm._last_speed_mps), _sm._last_phase],
		"State: %s   Rest-Verzoegerung: %.2f s   t_frac: %.3f" % [_sm.state_name(), _sm.remaining_delay_s(), tf],
		"flash1: %.2f   flash2: %.2f   plasma: %.2f" % [w["flash1_intensity"], w["flash2_intensity"], w["plasma_intensity"]],
	])
	_lbl.text = "\n".join(lines)