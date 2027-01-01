extends RefCounted
## Konfigurierbare Steuerung (Prompt 5.5, v0.5.4; v0.1.5.5 = Prompt 5.6:
## Lokalisierung der Anzeigenamen + persistierte Sprach-Option; v0.1.5.6 =
## Prompt 5.7: Cruise-Aktion "cruise" (Shift+W) inkl. Modifier-Persistenz).
##
## Bewusst ein reiner Logik-Singleton ueber `static var`/`static func`,
## geladen per `preload` — NICHT als Autoload (keine project.godot-Ände-
## rung, headless-sicher, geteilter Zustand zwischen main.gd und
## controls_menu.gd). Verwaltet:
##   * die Belegung der Input-Aktionen (Tastatur/Maus/Joystick) im InputMap,
##   * Persistenz nach `user://controls.cfg` (ConfigFile),
##   * analoge Achsen (Joystick) mit Deadzone,
##   * globale Optionen (Maus-Empfindlichkeit, Deadzone, Y-Inversion,
##     UI-Sprache, ...).
##
## Freelancer-Defaults: Leertaste = Maus-Flug, G+LMB = Feuer, B+M = Bergbau,
## Shift+W = Cruise, T/Y = Ziel, I/Tab = Fitting, O = Uebersicht, W/S = Schub, X = Engine-Kill,
## A/D = Seite, R/F = hoch/runter, Q/E = Roll, Pfeile = Nick/Gier.
##
## Kein `class_name` (headless-freundlich, gleiches Muster wie ship.gd).

const CONFIG_PATH := "user://controls.cfg"

## Lokalisierung (v0.1.5.5, Prompt 5.6): Anzeige-Namen fuer Tasten/Maus/
## Joystick + Aktions-Labels kommen aus den Locale-Tabellen (DE + EN).
const LOCALES := preload("res://scripts/locales.gd")

## Alle Aktions-Namen in fester Reihenfolge (Reihenfolge = Anzeige im Menü).
const ACTIONS := [
	"toggle_mouse_flight",
	"fire",
	"toggle_mining",
	"target_nearest",
	"target_next",
	"toggle_fitting",
	"overview",
	"hud_tactical",
	"throttle_up",
	"throttle_down",
	"engine_kill",
	"cruise",
	"cancel_warp",
	"strafe_left",
	"strafe_right",
	"strafe_up",
	"strafe_down",
	"pitch_up",
	"pitch_down",
	"yaw_left",
	"yaw_right",
	"roll_left",
	"roll_right",
	"orbit_camera",
	"open_controls_menu",
	"joy_pitch",
	"joy_yaw",
	"joy_roll",
	"joy_throttle",
]

## Aktions-Labels: seit v0.1.5.5 (Prompt 5.6) Lokalisierungs-Schluessel
## `controls.action.<aktion>` (assets_data/locales/de.json + en.json,
## ueber scripts/locales.gd) — keine hartkodierten Labels mehr.

## Default-Sprache (v0.1.5.5, Prompt 5.6): "Standard (Freelancer)" in
## reset_to_defaults() laesst die gewaehlte UI-Sprache unangetastet.
const DEFAULT_LANGUAGE := "de"

## Default-Optionen (Vorbelegung fuer load/save + Slider-Grenzen).
const DEFAULT_OPTIONS := {
	"mouse_sensitivity": 0.25,
	"mouse_deadzone": 0.08,
	"invert_y": false,
	"wheel_controls_throttle": false,
	"joy_deadzone": 0.15,
	# v0.1.6.71 (Prompt warptunnel): Warp-FX-Grafikoptionen — Live-Wirkung
	# via Shader-Uniforms in warp_fx.gd::_process (naechster Frame, kein
	# Effekt-Neustart); v0.1.6.72 (Prompt eve_tunnel): warp_fx_4k_sharp
	# steuert zusaetzlich die FBM-Oktavenzahl der 3D-Warp-Röhre (6.73
	# §7: true = 5 cinematic, false = 2). Persistenz laeuft wie bei allen
	# Optionen ueber load/save (DEFAULT_OPTIONS-Iteration). HINWEIS: die
	# Datei liegt mit
	# ~477 Z. ueber dem 450-Z.-Regelwert — dokumentierte Altlast-
	# Ausnahme (Nutzer-Bindung 1, Präzedenz main.gd); ROADMAP-Vermerk.
	"warp_fx_enabled": true,
	"warp_fx_alpha_cap": 0.35,
	"warp_fx_4k_sharp": true,
	# v0.1.5.5 (Prompt 5.6): UI-Sprache ("de"/"en") — live + persistiert.
	"language": DEFAULT_LANGUAGE,
}

## Aktuelle Belegung: action -> Array[InputEvent] (geteilter Zustand).
static var bindings: Dictionary = {}
## Aktuelle Optionen (geteilter Zustand).
static var options: Dictionary = {}

## true, sobald `ensure_loaded()` lief (Idempotenz).
static var _loaded: bool = false

## Buchstaben/Ziffern fuer die Key-Anzeige (KEY_A..KEY_Z bzw. KEY_0..KEY_9
## sind fortlaufend wie ASCII — per Sonde verifiziert: 65..90 / 48..57).
const _ALPHABET := "ABCDEFGHIJKLMNOPQRSTUVWXYZ"
const _DIGITS := "0123456789"

## Sonder-Tasten (alles ausser Buchstaben/Ziffern) fuer die Key-Anzeige.
## v0.1.5.5 (Prompt 5.6): Werte sind Lokalisierungs-Schluessel
## (controls.key.*), keine hartkodierten deutschen Namen mehr.
const _SPECIAL_KEY_LOCALES := {
	KEY_SPACE: "controls.key.space",
	KEY_TAB: "controls.key.tab",
	KEY_ENTER: "controls.key.enter",
	KEY_ESCAPE: "controls.key.escape",
	KEY_BACKSPACE: "controls.key.backspace",
	KEY_DELETE: "controls.key.delete",
	KEY_UP: "controls.key.up",
	KEY_DOWN: "controls.key.down",
	KEY_LEFT: "controls.key.left",
	KEY_RIGHT: "controls.key.right",
	KEY_SHIFT: "controls.key.shift",
	KEY_CTRL: "controls.key.ctrl",
	KEY_ALT: "controls.key.alt",
	KEY_HOME: "controls.key.home",
	KEY_END: "controls.key.end",
	KEY_PAGEUP: "controls.key.pageup",
	KEY_PAGEDOWN: "controls.key.pagedown",
}

## Stellt sicher, dass die Konfiguration genau einmal geladen wurde.
static func ensure_loaded() -> void:
	if _loaded:
		return
	_loaded = true
	load_config()


## Laedt Bindings + Optionen aus `user://controls.cfg`; fehlt die Datei
## (oder ist sie unlesbar), gelten die Defaults. Apply auf die InputMap.
static func load_config() -> void:
	bindings = _default_bindings()
	options = DEFAULT_OPTIONS.duplicate(true)
	var cfg := ConfigFile.new()
	if cfg.load(CONFIG_PATH) == OK:
		_load_from_config(cfg)
	apply_to_input_map()


## Uebertraegt Werte aus einer ConfigFile in `bindings`/`options`.
static func _load_from_config(cfg: ConfigFile) -> void:
	for key in DEFAULT_OPTIONS.keys():
		if cfg.has_section_key("options", key):
			options[key] = cfg.get_value("options", key, DEFAULT_OPTIONS[key])
	if cfg.has_section("bindings"):
		for action in cfg.get_section_keys("bindings"):
			if not (action in ACTIONS):
				continue
			var events := _deserialize_events(str(cfg.get_value("bindings", action, "")))
			if not events.is_empty():
				bindings[action] = events


## Schreibt `bindings` + `options` nach `user://controls.cfg`.
static func save_config() -> bool:
	var cfg := ConfigFile.new()
	for key in options.keys():
		cfg.set_value("options", key, options[key])
	for action in bindings.keys():
		cfg.set_value("bindings", action, _serialize_events(bindings[action]))
	return cfg.save(CONFIG_PATH) == OK


## Setzt Bindings + Optionen zurueck und wendet sie sofort an.
static func reset_to_defaults() -> void:
	# v0.1.5.5 (Prompt 5.6): Die Sprach-Option ist eine UI-Praeferenz und
	# kein Steuerungs-Default — "Standard (Freelancer)" laesst sie unangetastet.
	var current_language := str(options.get("language", DEFAULT_LANGUAGE))
	bindings = _default_bindings()
	options = DEFAULT_OPTIONS.duplicate(true)
	options["language"] = current_language
	apply_to_input_map()


## Baut die InputMap-Aktionen aus `bindings` neu auf (erase + add).
static func apply_to_input_map() -> void:
	for action in ACTIONS:
		if not InputMap.has_action(action):
			InputMap.add_action(action)
		else:
			InputMap.action_erase_events(action)
		for ev in bindings.get(action, []):
			InputMap.action_add_event(action, ev)


## Ersetzt die Bindung einer Action durch `events` und wendet sie an.
static func set_binding(action: String, events: Array) -> void:
	bindings[action] = events
	apply_to_input_map()


## Option lesen (mit Default-Fallback).
static func get_option(name: String):
	return options.get(name, DEFAULT_OPTIONS.get(name))


## Option schreiben (Live-Effekt; Persistenz via `save_config`).
static func set_option(name: String, value) -> void:
	options[name] = value


## Aktion gerade gedrueckt (delegiert an die von uns befuellte InputMap).
static func is_action_pressed(action: String) -> bool:
	return Input.is_action_pressed(action)


static func is_action_just_pressed(action: String) -> bool:
	return Input.is_action_just_pressed(action)


static func is_action_just_released(action: String) -> bool:
	return Input.is_action_just_released(action)


## True, wenn `event` zur Action `action` gehoert (fuer Rebind-Diagnose).
static func matches_event(event: InputEvent, action: String) -> bool:
	return event.is_action(action)


## Vorzeichen-behaftete Axis-Staerke fuer eine Aktion in [-1, 1]. Liest die
## gebundene Joystick-Achse, wendet die Deadzone an und multipliziert mit
## dem Sinnes-Sinn des Bindings (`axis_value`). Ohne Joystick: 0.0.
static func get_axis_strength(action: String, device: int = -1) -> float:
	var dev := _resolve_joy_device(device)
	if dev < 0:
		return 0.0
	var deadzone := float(options.get("joy_deadzone", 0.15))
	var total := 0.0
	for ev in bindings.get(action, []):
		if ev is InputEventJoypadMotion:
			var raw := Input.get_joy_axis(dev, ev.axis)
			if abs(raw) < deadzone:
				raw = 0.0
			var dir := signf(ev.axis_value)
			if dir == 0.0:
				dir = 1.0
			total += raw * dir
	return clampf(total, -1.0, 1.0)


## Erste angeschlossene Joystick-ID, oder -1 (keine). `device >= 0` = fest.
static func _resolve_joy_device(device: int) -> int:
	if device >= 0:
		return device
	var joylist := Input.get_connected_joypads()
	if joylist.is_empty():
		return -1
	return joylist[0]

# ---------------------------------------------------------------------------
# Default-Belegung (Freelancer-Stil)
# ---------------------------------------------------------------------------

static func _default_bindings() -> Dictionary:
	var b: Dictionary = {}
	b["toggle_mouse_flight"] = [_key(KEY_SPACE)]
	b["fire"] = [_key(KEY_G), _mouse(MOUSE_BUTTON_LEFT)]
	b["toggle_mining"] = [_key(KEY_B), _key(KEY_M)]
	b["target_nearest"] = [_key(KEY_T)]
	b["target_next"] = [_key(KEY_Y)]
	b["toggle_fitting"] = [_key(KEY_I), _key(KEY_TAB)]
	b["overview"] = [_key(KEY_O)]
	b["hud_tactical"] = [_key(KEY_N)]
	b["throttle_up"] = [_key(KEY_W)]
	b["throttle_down"] = [_key(KEY_S)]
	b["engine_kill"] = [_key(KEY_X)]
	# v0.1.5.6 (Prompt 5.7): Cruise = Shift+W (Halten lädt auf, Loslassen entlädt; Autorität für die Phasen hat der Server). Godot 4.8 gleicht
	# die Modifier-Maske des Events ab — ein schlichtes W triggert diese Aktion nicht (empirisch gemessen).
	b["cruise"] = [_key(KEY_W, true)]
	# v0.1.6.28 (Roadmap 6.8c): laufenden Timed-Warp abbrechen = Ctrl+Space.
	# Godot matcht Aktionen non-exact: Ctrl+Space feuert ZUSAETZLICH die
	# schlichte Space-Bindung (toggle_mouse_flight); main.gd sperrt die
	# Maus-Flug-Toggle bei gehaltenem Ctrl deshalb explizit.
	b["cancel_warp"] = [_key(KEY_SPACE, false, true)]
	b["strafe_left"] = [_key(KEY_A)]
	b["strafe_right"] = [_key(KEY_D)]
	b["strafe_up"] = [_key(KEY_R)]
	b["strafe_down"] = [_key(KEY_F)]
	b["pitch_up"] = [_key(KEY_UP)]
	b["pitch_down"] = [_key(KEY_DOWN)]
	b["yaw_left"] = [_key(KEY_LEFT)]
	b["yaw_right"] = [_key(KEY_RIGHT)]
	b["roll_left"] = [_key(KEY_Q)]
	b["roll_right"] = [_key(KEY_E)]
	b["orbit_camera"] = [_mouse(MOUSE_BUTTON_RIGHT)]
	b["open_controls_menu"] = [_key(KEY_F1)]
	# Twin-Stick: rechter Stick = Nick/Gier, linker Stick X = Roll,
	# linker Stick Y = Schub. `axis_value` = positiver Action-Sinn.
	b["joy_pitch"] = [_joy_motion(JOY_AXIS_RIGHT_Y, -1.0)]
	b["joy_yaw"] = [_joy_motion(JOY_AXIS_RIGHT_X, -1.0)]
	b["joy_roll"] = [_joy_motion(JOY_AXIS_LEFT_X, -1.0)]
	b["joy_throttle"] = [_joy_motion(JOY_AXIS_LEFT_Y, -1.0)]
	return b


## Tasten-Event; `shift`/`ctrl = true` erzeugen das Akkord-Event
## Shift/Ctrl+Taste (v0.1.5.6: Cruise-Default Shift+W; v0.1.6.28:
## cancel_warp-Default Ctrl+Space).
static func _key(keycode: int, shift: bool = false, ctrl: bool = false) -> InputEventKey:
	var ev := InputEventKey.new()
	ev.keycode = keycode
	ev.physical_keycode = keycode
	ev.shift_pressed = shift
	ev.ctrl_pressed = ctrl
	return ev


static func _mouse(button: int) -> InputEventMouseButton:
	var ev := InputEventMouseButton.new()
	ev.button_index = button
	return ev


static func _joy_motion(axis: int, axis_value: float) -> InputEventJoypadMotion:
	var ev := InputEventJoypadMotion.new()
	ev.axis = axis
	ev.axis_value = axis_value
	return ev


# ---------------------------------------------------------------------------
# Serialisierung (InputEvent <-> String) fuer ConfigFile
# ---------------------------------------------------------------------------

static func _serialize_events(events: Array) -> String:
	var parts := PackedStringArray()
	for ev in events:
		if ev is InputEventKey:
			# v0.1.5.6: Modifier-Maske muss die Persistenz überstehen —
			# Akkorde wie Shift+W werden als "k:87+shift" gespeichert; das
			# Alt-Format "k:87" (ohne Modifier) bleibt lesbar.
			var modifier_suffix := ""
			if ev.shift_pressed:
				modifier_suffix += "+shift"
			if ev.ctrl_pressed:
				modifier_suffix += "+ctrl"
			parts.append("k:%d%s" % [ev.keycode, modifier_suffix])
		elif ev is InputEventMouseButton:
			parts.append("m:%d" % ev.button_index)
		elif ev is InputEventJoypadButton:
			parts.append("b:%d" % ev.button_index)
		elif ev is InputEventJoypadMotion:
			parts.append("a:%d:%.2f" % [ev.axis, ev.axis_value])
	return "|".join(parts)


static func _deserialize_events(raw: String) -> Array:
	var events: Array = []
	if raw.is_empty():
		return events
	for token in raw.split("|"):
		var ev := _event_from_token(token)
		if ev != null:
			events.append(ev)
	return events


static func _event_from_token(token: String) -> InputEvent:
	var pieces := token.split(":")
	if pieces.is_empty():
		return null
	match pieces[0]:
		"k":
			if pieces.size() < 2:
				return null
			# v0.1.5.6: "k:87" (ohne Modifier, Alt-Format) oder "k:87+shift".
			var key_pieces: PackedStringArray = str(pieces[1]).split("+")
			var ev := InputEventKey.new()
			ev.keycode = int(key_pieces[0])
			ev.physical_keycode = int(key_pieces[0])
			for mod_index in range(1, key_pieces.size()):
				match key_pieces[mod_index]:
					"shift":
						ev.shift_pressed = true
					"ctrl":
						ev.ctrl_pressed = true
			return ev
		"m":
			if pieces.size() < 2:
				return null
			var ev := InputEventMouseButton.new()
			ev.button_index = int(pieces[1])
			return ev
		"b":
			if pieces.size() < 2:
				return null
			var ev := InputEventJoypadButton.new()
			ev.button_index = int(pieces[1])
			return ev
		"a":
			if pieces.size() < 3:
				return null
			var ev := InputEventJoypadMotion.new()
			ev.axis = int(pieces[1])
			ev.axis_value = float(pieces[2])
			return ev
	return null

# ---------------------------------------------------------------------------
# Anzeige-Namen (fuer das Steuerungs-Menue)
# ---------------------------------------------------------------------------

static func binding_texts(action: String) -> PackedStringArray:
	var out := PackedStringArray()
	for ev in bindings.get(action, []):
		out.append(binding_display_name(ev))
	return out


static func binding_display_name(event: InputEvent) -> String:
	if event is InputEventKey:
		# v0.1.5.6: Akkorde als "Shift+W" anzeigen (Locale-Schlüssel
		# controls.key.shift existiert bereits für die Sonder-Tasten).
		var modifiers := PackedStringArray()
		if event.ctrl_pressed:
			modifiers.append(LOCALES.t("controls.key.ctrl"))
		if event.shift_pressed:
			modifiers.append(LOCALES.t("controls.key.shift"))
		var key_name := _key_display_name(event.keycode)
		if modifiers.is_empty():
			return key_name
		return "+".join(modifiers) + "+" + key_name
	elif event is InputEventMouseButton:
		return _mouse_display_name(event.button_index)
	elif event is InputEventJoypadButton:
		return LOCALES.t("controls.joy.button", [event.button_index])
	elif event is InputEventJoypadMotion:
		return _joy_motion_display_name(event.axis, event.axis_value)
	return "?"


static func _key_display_name(keycode: int) -> String:
	if keycode >= KEY_A and keycode <= KEY_Z:
		return _ALPHABET[keycode - KEY_A]
	if keycode >= KEY_0 and keycode <= KEY_9:
		return _DIGITS[keycode - KEY_0]
	if _SPECIAL_KEY_LOCALES.has(keycode):
		return LOCALES.t(str(_SPECIAL_KEY_LOCALES[keycode]))
	return LOCALES.t("controls.key.generic", [keycode])


static func _mouse_display_name(button: int) -> String:
	match button:
		MOUSE_BUTTON_LEFT:
			return LOCALES.t("controls.mouse.left")
		MOUSE_BUTTON_RIGHT:
			return LOCALES.t("controls.mouse.right")
		MOUSE_BUTTON_MIDDLE:
			return LOCALES.t("controls.mouse.middle")
		MOUSE_BUTTON_WHEEL_UP:
			return LOCALES.t("controls.mouse.wheel_up")
		MOUSE_BUTTON_WHEEL_DOWN:
			return LOCALES.t("controls.mouse.wheel_down")
		_:
			return LOCALES.t("controls.mouse.generic", [button])


static func _joy_motion_display_name(axis: int, axis_value: float) -> String:
	# v0.1.5.5 (Prompt 5.6): Achsen-Namen aus den Locale-Tabellen; die
	# Richtungs-Klammer (+/-) ist sprachneutral und bleibt.
	var axis_name := LOCALES.t("controls.joy.axis_generic", [axis])
	match axis:
		JOY_AXIS_LEFT_X:
			axis_name = LOCALES.t("controls.joy.axis_left_x")
		JOY_AXIS_LEFT_Y:
			axis_name = LOCALES.t("controls.joy.axis_left_y")
		JOY_AXIS_RIGHT_X:
			axis_name = LOCALES.t("controls.joy.axis_right_x")
		JOY_AXIS_RIGHT_Y:
			axis_name = LOCALES.t("controls.joy.axis_right_y")
		JOY_AXIS_TRIGGER_LEFT:
			axis_name = LOCALES.t("controls.joy.trigger_left")
		JOY_AXIS_TRIGGER_RIGHT:
			axis_name = LOCALES.t("controls.joy.trigger_right")
	var dir := "+" if axis_value >= 0.0 else "-"
	return "%s (%s)" % [axis_name, dir]