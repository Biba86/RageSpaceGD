extends Node
## Interaktive Warp-Debug-Vorschau (v0.1.6.74, Prompt cinematic_plasma).
##
## Env-Gate: RAGESPACE_WARP_DEBUG=1 (Hook in main.gd::_ready — Muster wie
## RMB_SELFTEST). Ziel: visuelle Abnahme des Warp-Looks (Streaks + Plasma/
## Filament-Röhre + Portal/Blitze) auf ECHTEM Renderer, isoliert je Layer.
##
## Reuse statt Kopie: DIESELBE Shader/Materialien/Controller wie im Spiel —
## Röhre ueber warp_tunnel.gd (Builder + set_hull), Streak-Shader direkt
## (warp_streak.gdshader), Zeitkurven ueber warp_visual_weights.gd
## (all_weights) + warp_fx.gd (warp_fx_hull, Konstanten). KEINE zweite
## Timeline, KEINE Shader-Kopien, controls_config.gd wird NIE geschrieben.
##
## Bedienung (Panel oben rechts + Tastatur):
##   Layer (1-7): Plasma / Filamente / Streaks / Portal / Entry-Flash /
##                Exit-Flash / Combined
##   P = Play/Pause,  . = Einzelbild-Step, R = Neustart,
##   L = Cruise-Schleife (0.175..0.75), C = Qualitaet Perf/Cinematic
##   Zeit-Slider scrubbt t frei (bei Pause praezise); Tempo 0.1x..3x;
##   Seed = reproduzierbare Screenshots (debug_seed-Uniform beider Shader).
##   12 Live-Parameter (sofort wirkend): Tempo, Plasma-Dichte/Stroemung/
##   Turbulenz, Filament-Dichte/Helligkeit, Streak-Anzahl/Laenge/
##   Geschwindigkeit, HDR-Emission, Flash-Intensitaet, Transparenz-Cap.
##
## FPS-Print alle 2 s auf stdout (GPU-Messwert fuer den Fensterlauf).
## Kein `class_name` (Konvention warp_fx.gd; headless-freundlich).

const WARP_FX := preload("res://scripts/warp_fx.gd")
const TUNNEL_SCRIPT := preload("res://scripts/warp_tunnel.gd")
const STREAK_SHADER := preload("res://shaders/warp_streak.gdshader")
const VISUAL_WEIGHTS := preload("res://scripts/warp_visual_weights.gd")

## Layer-Modi (OptionButton-Index = Konstanten-Index).
const LAYER_NAMES := ["Plasma", "Filamente", "Streaks", "Portal", "Entry-Flash", "Exit-Flash", "Combined"]
## Modus -> zu isolierendes Gewicht (Combined = 6, kein Eintrag noetig).
const LAYER_KEYS := ["plasma_intensity", "filament_intensity", "streak_intensity", "portal_intensity", "flash1_intensity", "flash2_intensity"]
const LAYER_COMBINED := 6
## Canvas-Layer: 12 (Spiel-Streaks liegen auf 11 — Vorschau darueber).
const PREVIEW_STREAK_LAYER := 12
const PREVIEW_UI_LAYER := 20
## Einzelbild-Step = ein 60-FPS-Bild der Timeline.
const STEP_FPS := 60.0

var _camera: Camera3D = null
var _tunnel = null                      # warp_tunnel.gd-Instanz (Kamerakind)
var _streak_layer: CanvasLayer = null
var _streak_rect: ColorRect = null
var _streak_mat: ShaderMaterial = null
var _last_resolution := Vector2.ZERO

var _layer_mode := LAYER_COMBINED
var _t := 0.0                           # Timeline t_frac 0..1 (EINZIGE Quelle)
var _anim_t := 0.0                      # Harness-Animationsuhr (s) -> debug_time
var _playing := false
var _cruise_loop := false
var _cinematic := true
var _seed := 0.0
## Live-Parameter — NUR dieses Panel schreibt hier (nie controls_config).
var _params := {
	"plasma_density": 1.0,
	"plasma_flow": 1.0,
	"plasma_turbulence": 1.0,
	"filament_density": 1.0,
	"filament_brightness": 1.0,
	"streak_count": 48.0,
	"streak_length": 1.0,
	"streak_speed": 1.0,
	"hdr_emission": 1.0,
	"flash_gain": 1.0,
	"alpha_cap": 0.35,
	"speed": 1.0,
}

# UI-Referenzen.
var _play_btn: Button = null
var _cruise_btn: Button = null
var _quality_btn: Button = null
var _layer_btn: OptionButton = null
var _time_slider: HSlider = null
var _status_lbl: Label = null
var _status_accum := 0.0
var _fps_accum := 0.0


func setup(cam: Camera3D) -> void:
	_camera = cam
	if _camera == null:
		return
	_build_fx()
	_build_ui()
	_playing = true
	_sync_play_button()


## --- FX-Aufbau (spiegelt warp_fx.gd::_build_fx — keine neuen Pfade) ---

func _build_fx() -> void:
	# 3D-Röhre: DERSELBE Builder wie im Spiel (warp_tunnel.gd), Kind der
	# Kamera (wie warp_fx) — Position/Rotation erbt die Kamera automatisch.
	_tunnel = TUNNEL_SCRIPT.new()
	_camera.add_child(_tunnel)
	_tunnel.build()
	# Screen-Layer: derselbe Streak-Shader wie im Spiel (CanvasLayer ueber
	# dem Spiel-Layer 11 + full-rect ColorRect, warp_fx.gd-Muster).
	_streak_layer = CanvasLayer.new()
	_streak_layer.name = "WarpDebugStreaks"
	_streak_layer.layer = PREVIEW_STREAK_LAYER
	add_child(_streak_layer)
	_streak_rect = ColorRect.new()
	_streak_rect.name = "DebugRect"
	_streak_rect.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_streak_layer.add_child(_streak_rect)
	_streak_rect.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	_streak_mat = ShaderMaterial.new()
	_streak_mat.shader = STREAK_SHADER
	_streak_rect.material = _streak_mat
	_streak_layer.visible = false


## --- UI (Panel oben rechts; ScrollContainer gegen kleine Fenster) ---

func _build_ui() -> void:
	var ui_layer := CanvasLayer.new()
	ui_layer.name = "WarpDebugUI"
	ui_layer.layer = PREVIEW_UI_LAYER
	add_child(ui_layer)
	var scroll := ScrollContainer.new()
	scroll.set_anchors_and_offsets_preset(Control.PRESET_TOP_RIGHT)
	scroll.grow_horizontal = Control.GROW_DIRECTION_BEGIN
	scroll.offset_left = -368.0
	scroll.offset_right = -8.0
	scroll.offset_top = 8.0
	scroll.offset_bottom = 704.0
	scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	ui_layer.add_child(scroll)
	var panel := PanelContainer.new()
	panel.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	scroll.add_child(panel)
	var box := VBoxContainer.new()
	box.add_theme_constant_override("separation", 3)
	panel.add_child(box)

	var title := Label.new()
	title.text = "Warp-Debug-Preview (RAGESPACE_WARP_DEBUG)"
	box.add_child(title)

	# Layer-Auswahl (Tasten 1-7).
	var layer_row := HBoxContainer.new()
	box.add_child(layer_row)
	layer_row.add_child(_row_label("Layer"))
	_layer_btn = OptionButton.new()
	for layer_name in LAYER_NAMES:
		_layer_btn.add_item(layer_name)
	_layer_btn.selected = _layer_mode
	_layer_btn.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	layer_row.add_child(_layer_btn)
	_layer_btn.item_selected.connect(_on_layer_selected)

	# Wiedergabe.
	var play_row := HBoxContainer.new()
	box.add_child(play_row)
	_play_btn = Button.new()
	_play_btn.pressed.connect(_toggle_play)
	play_row.add_child(_play_btn)
	var step_btn := Button.new()
	step_btn.text = "Step (.)"
	step_btn.pressed.connect(_step_frame)
	play_row.add_child(step_btn)
	var restart_btn := Button.new()
	restart_btn.text = "Neustart (R)"
	restart_btn.pressed.connect(_restart)
	play_row.add_child(restart_btn)

	# Toggles.
	var toggle_row := HBoxContainer.new()
	box.add_child(toggle_row)
	_cruise_btn = Button.new()
	_cruise_btn.text = "Cruise-Schleife: AUS (L)"
	_cruise_btn.pressed.connect(_toggle_cruise)
	toggle_row.add_child(_cruise_btn)
	_quality_btn = Button.new()
	_quality_btn.text = "Qualitaet: Cinematic (C)"
	_quality_btn.pressed.connect(_toggle_quality)
	toggle_row.add_child(_quality_btn)

	# Zeit-Scrubbing.
	box.add_child(_row_label("Zeitpunkt t (Scrub)"))
	_time_slider = HSlider.new()
	_time_slider.min_value = 0.0
	_time_slider.max_value = 1.0
	_time_slider.step = 0.0005
	_time_slider.value = _t
	_time_slider.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	_time_slider.value_changed.connect(_on_time_scrub)
	box.add_child(_time_slider)

	# Seed (reproduzierbare Screenshots).
	var seed_row := HBoxContainer.new()
	box.add_child(seed_row)
	seed_row.add_child(_row_label("Seed"))
	var seed_spin := SpinBox.new()
	seed_spin.min_value = 0.0
	seed_spin.max_value = 999.0
	seed_spin.value = _seed
	seed_spin.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	seed_spin.value_changed.connect(_on_seed)
	seed_row.add_child(seed_spin)

	# Live-Parameter (sofort wirkend — _process schreibt pro Frame).
	_add_param_slider(box, "Tempo", "speed", 0.1, 3.0, 0.05)
	_add_param_slider(box, "Plasma-Dichte", "plasma_density", 0.0, 2.0, 0.01)
	_add_param_slider(box, "Plasma-Stroemung", "plasma_flow", 0.0, 3.0, 0.01)
	_add_param_slider(box, "Plasma-Turbulenz", "plasma_turbulence", 0.0, 2.0, 0.01)
	_add_param_slider(box, "Filament-Dichte", "filament_density", 0.25, 3.0, 0.01)
	_add_param_slider(box, "Filament-Helligk.", "filament_brightness", 0.0, 3.0, 0.01)
	_add_param_slider(box, "Streak-Anzahl", "streak_count", 1.0, 48.0, 1.0)
	_add_param_slider(box, "Streak-Laenge", "streak_length", 0.2, 3.0, 0.01)
	_add_param_slider(box, "Streak-Geschw.", "streak_speed", 0.0, 3.0, 0.01)
	_add_param_slider(box, "HDR-Emission", "hdr_emission", 0.0, 3.0, 0.01)
	_add_param_slider(box, "Flash-Intensitaet", "flash_gain", 0.0, 2.0, 0.01)
	_add_param_slider(box, "Transparenz (Cap)", "alpha_cap", 0.0, 1.0, 0.01)

	_status_lbl = Label.new()
	_status_lbl.text = "t=0.000 | Combined | Play"
	box.add_child(_status_lbl)


func _row_label(text: String) -> Label:
	var lbl := Label.new()
	lbl.text = text
	lbl.custom_minimum_size = Vector2(150.0, 0.0)
	return lbl


## Eine Parameterzeile (Label + Slider + Wert) — Aenderungen laufen ueber
## _on_param (Lambda-Muster wie controls_menu.gd:243).
func _add_param_slider(box: VBoxContainer, label_text: String, key: String, min_value: float, max_value: float, step: float) -> void:
	var row := HBoxContainer.new()
	box.add_child(row)
	row.add_child(_row_label(label_text))
	var slider := HSlider.new()
	slider.min_value = min_value
	slider.max_value = max_value
	slider.step = step
	slider.value = float(_params[key])
	slider.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	row.add_child(slider)
	var value_lbl := Label.new()
	value_lbl.custom_minimum_size = Vector2(46.0, 0.0)
	value_lbl.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
	row.add_child(value_lbl)
	value_lbl.text = _fmt_param(key, slider.value)
	slider.value_changed.connect(func(v: float) -> void: _on_param(key, v, value_lbl))


func _fmt_param(key: String, value: float) -> String:
	if key == "streak_count":
		return "%d" % int(value)
	return "%.2f" % value


# --- Handler ---

func _on_layer_selected(index: int) -> void:
	_layer_mode = index


func _on_time_scrub(value: float) -> void:
	_t = clampf(value, 0.0, 1.0)


func _on_seed(value: float) -> void:
	_seed = value


func _on_param(key: String, value: float, value_lbl: Label) -> void:
	_params[key] = value
	value_lbl.text = _fmt_param(key, value)


func _toggle_play() -> void:
	_playing = not _playing
	_sync_play_button()


func _step_frame() -> void:
	if _playing:
		return
	var dt_s := (1.0 / STEP_FPS) * float(_params["speed"])
	_anim_t += dt_s
	_advance_t(dt_s)


func _restart() -> void:
	_t = 0.0
	_anim_t = 0.0
	_playing = true
	_sync_play_button()


func _toggle_cruise() -> void:
	_cruise_loop = not _cruise_loop
	_cruise_btn.text = "Cruise-Schleife: %s (L)" % ("AN" if _cruise_loop else "AUS")


func _toggle_quality() -> void:
	_cinematic = not _cinematic
	_quality_btn.text = "Qualitaet: %s (C)" % ("Cinematic" if _cinematic else "Performance")


func _sync_play_button() -> void:
	if _play_btn != null:
		_play_btn.text = "Pause (P)" if _playing else "Play (P)"


## Zeit vorschalten (Play + Step): Cruise-Schleife wrappt auf 0.175..0.75
## (HULL_RAMP_END..HULL_CRUISE_END wie warp_fx.gd); Timeline-Ende (1.0)
## pausiert (die Sequenz ist keine Endlosschleife).
func _advance_t(dt_s: float) -> void:
	_t += dt_s / WARP_FX.DEFAULT_TOTAL_WARP_S
	if _cruise_loop and _t > WARP_FX.HULL_CRUISE_END:
		_t = WARP_FX.HULL_RAMP_END
	elif _t >= 1.0:
		_t = 1.0
		_playing = false
		_sync_play_button()


## Gewichte je Modus: Combined = VISUAL_WEIGHTS.all_weights(t) (DIESELBE
## Matrix wie das Spiel); isoliert = nur das gewaehlte Layer auf 1, alle
## anderen auf 0. flash_gain skaliert alle Blitz-Gewichte (Live-Parameter);
## Flash-Modi heben zusaetzlich das Röhren-Flash-Cap auf 1 (Blitze duerfen).
func _weights_for(t: float) -> Dictionary:
	var weights: Dictionary
	if _layer_mode == LAYER_COMBINED:
		weights = VISUAL_WEIGHTS.all_weights(t)
	else:
		weights = {
			"portal_intensity": 0.0,
			"plasma_intensity": 0.0,
			"filament_intensity": 0.0,
			"streak_intensity": 0.0,
			"flash_intensity": 0.0,
			"flash1_intensity": 0.0,
			"flash2_intensity": 0.0,
		}
		weights[LAYER_KEYS[_layer_mode]] = 1.0
		if _layer_mode >= 4:
			weights["flash_intensity"] = 1.0
	var gain := clampf(float(_params["flash_gain"]), 0.0, 2.0)
	for flash_key in ["flash_intensity", "flash1_intensity", "flash2_intensity"]:
		weights[flash_key] = clampf(float(weights[flash_key]) * gain, 0.0, 1.0)
	return weights


func _process(delta: float) -> void:
	if _tunnel == null or _streak_mat == null:
		return
	if _playing:
		var dt_s := delta * float(_params["speed"])
		_anim_t += dt_s
		_advance_t(dt_s)
	var cap := clampf(float(_params["alpha_cap"]), 0.0, 1.0)
	var octaves := WARP_FX.OCTAVES_SHARP if _cinematic else WARP_FX.OCTAVES_PERF
	var weights := _weights_for(_t)
	# Combined = die SPIEL-Zeitkurve (warp_fx_hull auf demselben t);
	# isolierte Layer = volle Huellen-Intensitaet (Gewichte isolieren).
	var hull := WARP_FX.warp_fx_hull(_t, _anim_t, cap) if _layer_mode == LAYER_COMBINED else 1.0
	_tunnel.set_hull(hull, cap, octaves, weights)
	_tunnel.set_debug_uniforms({
		"plasma_density": float(_params["plasma_density"]),
		"plasma_flow": float(_params["plasma_flow"]),
		"plasma_turbulence": float(_params["plasma_turbulence"]),
		"filament_density": float(_params["filament_density"]),
		"filament_brightness": float(_params["filament_brightness"]),
		"hdr_emission": float(_params["hdr_emission"]),
		"debug_seed": _seed,
		"debug_time": _anim_t,
	})
	# Screen-Layer nur sichtbar, wenn ein Screen-Gewicht wirkt (Streak/
	# Portal/Blitze) — spart sonst den Vollbild-Draw.
	var screen_w := float(weights["streak_intensity"]) + float(weights["portal_intensity"]) + float(weights["flash1_intensity"]) + float(weights["flash2_intensity"])
	_streak_layer.visible = screen_w > 0.003
	if _streak_layer.visible:
		var vp_size := _streak_rect.size
		if vp_size.x > 0.0 and vp_size.y > 0.0 and vp_size != _last_resolution:
			_last_resolution = vp_size
			_streak_mat.set_shader_parameter("resolution", vp_size)
		# Isolations-Modus: kein Huelle-Veiling; Combined wie im Spiel.
		_streak_mat.set_shader_parameter("intensity", hull if _layer_mode == LAYER_COMBINED else 0.0)
		_streak_mat.set_shader_parameter("alpha_cap", cap)
		_streak_mat.set_shader_parameter("sharp_4k", 1.0 if _cinematic else 0.0)
		for key in WARP_FX.STREAK_WEIGHT_KEYS:
			_streak_mat.set_shader_parameter(key, weights[key])
		_streak_mat.set_shader_parameter("warp_phase", clampf(_t, 0.0, 1.0))
		_streak_mat.set_shader_parameter("streak_count", float(_params["streak_count"]))
		_streak_mat.set_shader_parameter("streak_length", float(_params["streak_length"]))
		_streak_mat.set_shader_parameter("streak_speed", float(_params["streak_speed"]))
		_streak_mat.set_shader_parameter("hdr_emission", float(_params["hdr_emission"]))
		_streak_mat.set_shader_parameter("debug_seed", _seed)
		_streak_mat.set_shader_parameter("debug_time", _anim_t)
	# Zeit-Slider folgt der Timeline (ohne Signal-Rueckkopplung).
	if _time_slider != null:
		_time_slider.set_value_no_signal(_t)
	# Status + FPS-Print (gedrosselt; GPU-Messwert fuer den Fensterlauf).
	_status_accum += delta
	if _status_accum >= 0.25:
		_status_accum = 0.0
		if _status_lbl != null:
			_status_lbl.text = "t=%.3f | %s | %s | %.0f fps" % [_t, LAYER_NAMES[_layer_mode], "Play" if _playing else "Pause", Engine.get_frames_per_second()]
	_fps_accum += delta
	if _fps_accum >= 2.0:
		_fps_accum = 0.0
		print("[WARP-PREVIEW] FPS %.1f | t %.3f | %s | %s" % [Engine.get_frames_per_second(), _t, LAYER_NAMES[_layer_mode], "Play" if _playing else "Pause"])


func _unhandled_input(event: InputEvent) -> void:
	if _tunnel == null:
		return
	if not (event is InputEventKey) or not event.pressed or event.echo:
		return
	# keycode existiert erst auf InputEventKey — statischer Cast fuer die
	# Typinferenz (match + index-Berechnung unten).
	var key_event := event as InputEventKey
	match key_event.keycode:
		KEY_P:
			_toggle_play()
		KEY_PERIOD:
			_step_frame()
		KEY_R:
			_restart()
		KEY_L:
			_toggle_cruise()
		KEY_C:
			_toggle_quality()
		KEY_1, KEY_2, KEY_3, KEY_4, KEY_5, KEY_6, KEY_7:
			var index := key_event.keycode - KEY_1
			_layer_btn.selected = index
			_on_layer_selected(index)