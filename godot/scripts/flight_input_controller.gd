extends Node
## Flight-Input-Controller — v0.1.6.49 / Roadmap 6.8t Phase 2b: Verbatim-
## Extrakt aus main.gd (Funktionen `_sync_cruise_input`,
## `_send_flight_input_if_connected`, `_mouse_steering`,
## `_set_mouse_flight`); Koerper byte-identisch — nur die Zugriffe auf
## main's Variablen/Knoten (`network`, `fitting_window`, `controls_menu`,
## `_cruise_wanted`, `_throttle`, `_mouse_flight_active`, `_aim_reticle`)
## sind mit `_main.` praefixiert; weil `_main.`-Ketten fuer den Compiler
## Variant sind, steht bei Viewport-Size, Reticle-Offset und
## Sensitivity der Typ jetzt explizit (`: Vector2`/`: float`) statt `:=`.
## CONTROLS folgt dem Preload-Konstanten-Muster (eigene Instanz wie in
## main.gd); THROTTLE_RATE und MOUSE_STEER_SCALE bleiben main's
## Konstanten und werden ueber `_main.` gelesen. Wird in main.gd's
## `_ready` erzeugt; `_process` bleibt der Orchestrator.
## v0.1.6.68 (Nutzer 31.12.): Analog-Throttle — `_throttle`-Bereich
## [0, 1] (S ist reine Bremse), HALT beim Loslassen (Per-Frame-Reset
## entfallen); Details in `_send_flight_input_if_connected`.

const CONTROLS := preload("res://scripts/controls_config.gd")

## Main-Szene (Context) — ungetypt (main.gd hat keinen class_name;
## Muster wie overview_rmb_selftest.gd, das main ebenfalls ueber eine
## Instanz-Reference ansteuert).
var _main = null


## Setzt den Context (main.gd) — wird nach dem add_child() aufgerufen
## (Projekt-Muster: .new() -> add_child -> setup).
func setup(main_node) -> void:
	_main = main_node


## v0.1.5.6 (Prompt 5.7): Cruise-Engine ist eine Halte-Aktion (Shift+W):
## Halten = ToggleCruise(true) (Ladeverzögerung, dann Schub-Boost),
## Loslassen = ToggleCruise(false) (Entladeverzögerung). Autorität für die
## Phasen (0 = aus, 1 = lädt auf, 2 = aktiv, 3 = entlädt) hat der Server;
## der Client bekommt die Phase im Snapshot zurück (`cruise_state`,
## HUD-Zeile + Engine-FX in ship.gd). Bewusst Zustands-Spiegelung statt
## Flanken-Event: `is_action_pressed` korrigiert auch dann, wenn ein
## modales Fenster dazwischengekommen ist.
func _sync_cruise_input() -> void:
	var cruise_held := CONTROLS.is_action_pressed("cruise")
	if cruise_held == _main._cruise_wanted:
		return
	_main._cruise_wanted = cruise_held
	if not _main.network.is_server_connected():
		return
	if _main.network.toggle_cruise(cruise_held):
		print("RageSpace: Cruise %s." % ["eingeleitet (Shift+W halten)" if cruise_held else "ausgeschaltet"])
	else:
		push_warning("RageSpace: Cruise-Befehl nicht gesendet (keine Verbindung?).")


## Leitet den 6-DOF-Input pro Frame an den Server weiter. Der Server
## legt ihn in einen Einzel-Slot pro Client ("letzter Wert gewinnt",
## siehe net.rs) und wendet ihn genau einmal pro Tick an — jedes Frame
## senden ist daher korrekt und deckt Tastentaps zwischen zwei Ticks
## lueckenlos ab. Bleibt das Senden aus (modales Fenster offen),
## entfernt der Server den Slot pro Tick und wendet dann von selbst
## Null-Input an (das Schiff gleitet aus) — genau das gewollte Modell
## fuer das Steuerungs-Menü: kein veralteter Schub aus dem Spiel.
func _send_flight_input_if_connected(delta: float) -> void:
	# v0.4.2/v0.5.4: solange ein modales Fenster offen ist, wird kein
	# Flug-Input gesendet (Fitting/Steuerung soll nicht ins Schiff
	# laufen); der Server applied in diesem Fall automatisch Null-Input.
	if _main.fitting_window.visible or _main.controls_menu.visible:
		return
	if not _main.network.is_server_connected():
		return
	var thrust := Vector3.ZERO
	var rotation_input := Vector3.ZERO

	# --- Schub (Freelancer-Throttle; lokal: -Z vorwaerts). ---
	# W/S rampen `_throttle` in [0, 1]; der linke Joystick-Stick setzt
	# den Vorschub waehrend des Ausschlags direkt analog (Twin-Stick)
	# und schreibt den Wert fuer diesen Frame zurueck.
	# v0.1.6.68 (Nutzer-Entscheidung 31.12.): (a) S ist REINE BREMSE
	# (kein Rueckwaertsschub) — Untergrenze 0.0 (vorher -1.0),
	# Joystick-Clamp entsprechend [0, 1]; der Server-Pfad fuer
	# negativen Schub (physics.rs, Clamp je Achse [-1, 1]) bleibt
	# UNVERAENDERT — nur der Client liefert ueber W/S kein Negatives
	# mehr. (b) Beim Loslassen von W/S haelt der Throttle AUF DER
	# AKTUELLEN STUFE (analoge Achse, keine Feder rueck auf 0) — der
	# Per-Frame-Reset aus v0.1.6.47 (und das `thrust_input`-Flag, das
	# ihn bediente) entfallen; Reset nur noch bei Disconnect/Neuladen
	# (`main.gd::_clear_ships`) + Engine-Kill (X). Ausnahme: der
	# Mausrad-Modus (`wheel_controls_throttle`) setzt den Schub
	# absolut (jetzt 0..1) — dessen Erhalten ist dort gewollt.
	if CONTROLS.is_action_pressed("throttle_up"):
		_main._throttle = minf(_main._throttle + _main.THROTTLE_RATE * delta, 1.0)
	if CONTROLS.is_action_pressed("throttle_down"):
		_main._throttle = maxf(_main._throttle - _main.THROTTLE_RATE * delta, 0.0)
	var joy_throttle := CONTROLS.get_axis_strength("joy_throttle")
	if abs(joy_throttle) > 0.0:
		_main._throttle = clampf(joy_throttle, 0.0, 1.0)
	thrust.z -= _main._throttle

	# --- Seitenschub/Hoehe (digital; +X steuerbord, +Y oben). ---
	if CONTROLS.is_action_pressed("strafe_left"):
		thrust.x -= 1.0
	if CONTROLS.is_action_pressed("strafe_right"):
		thrust.x += 1.0
	if CONTROLS.is_action_pressed("strafe_up"):
		thrust.y += 1.0
	if CONTROLS.is_action_pressed("strafe_down"):
		thrust.y -= 1.0

	# --- Nick/Gier/Roll (Vorzeichen gem. ragespace_shared::physics:
	# positives Gier dreht die Nase backbord, positives Roll rollt
	# backbord). Im Maus-Flug steuert das Reticle Nick/Gier. ---
	if _main._mouse_flight_active:
		rotation_input += _mouse_steering()
	else:
		if CONTROLS.is_action_pressed("pitch_up"):
			rotation_input.x += 1.0
		if CONTROLS.is_action_pressed("pitch_down"):
			rotation_input.x -= 1.0
		if CONTROLS.is_action_pressed("yaw_left"):
			rotation_input.y += 1.0
		if CONTROLS.is_action_pressed("yaw_right"):
			rotation_input.y -= 1.0
	if CONTROLS.is_action_pressed("roll_left"):
		rotation_input.z += 1.0
	if CONTROLS.is_action_pressed("roll_right"):
		rotation_input.z -= 1.0
	# Twin-Stick (Deadzone via CONTROLS-Konfig): linker Stick X = Roll,
	# rechter Stick = Nick/Gier — additiv, auch im Maus-Flug.
	rotation_input.z += CONTROLS.get_axis_strength("joy_roll")
	rotation_input.x += CONTROLS.get_axis_strength("joy_pitch")
	rotation_input.y += CONTROLS.get_axis_strength("joy_yaw")

	# Serverseitig wird nicht begrenzt: hier auf [-1, 1] klemmen,
	# damit Maus + Joystick + Tastatur sich nicht unkontrolluell
	# uebersteuern.
	thrust = thrust.clamp(Vector3(-1.0, -1.0, -1.0), Vector3(1.0, 1.0, 1.0))
	rotation_input = rotation_input.clamp(Vector3(-1.0, -1.0, -1.0), Vector3(1.0, 1.0, 1.0))
	_main.network.send_flight_input(thrust, rotation_input)


## Maus-Flug-Steuervektor: Offset des virtuellen Reticles zum
## Viewport-Zentrum -> Nick/Gier-Input. Volle Auslenkung (Offset 1.0) *
## Empfindlichkeit * MOUSE_STEER_SCALE ergibt Rotation 1.0; innerhalb der
## Maus-Deadzone (Option `mouse_deadzone`) wird nicht gesteuert.
func _mouse_steering() -> Vector3:
	var viewport_size: Vector2 = _main.get_viewport().get_visible_rect().size
	var center := viewport_size * 0.5
	if center.x <= 0.0 or center.y <= 0.0:
		return Vector3.ZERO
	var offset: Vector2 = (_main._aim_reticle - center) / center # [-1, 1] pro Achse
	if offset.length() < float(CONTROLS.get_option("mouse_deadzone")):
		return Vector3.ZERO
	var sensitivity: float = float(CONTROLS.get_option("mouse_sensitivity")) * _main.MOUSE_STEER_SCALE
	# Maus oben (offset.y < 0) -> Nase hoch (rotation.x +); `invert_y` dreht.
	var invert := -1.0 if bool(CONTROLS.get_option("invert_y")) else 1.0
	return Vector3(-offset.y * sensitivity * invert, -offset.x * sensitivity, 0.0)


## Maus-Flug (Twin-Stick) ein/aus. Aktiv => die Maus wird capturet
## (MOUSE_MODE_CAPTURED) und steuert ueber das Reticle, LMB feuert.
## Inaktiv => Tastatur-/Pfeil-Steuerung, LMB pickt Ziele per Raycast.
## Modale Fenster (Fitting/Steuerung) rufen das ebenfalls auf.
func _set_mouse_flight(active: bool) -> void:
	if active == _main._mouse_flight_active:
		return
	_main._mouse_flight_active = active
	if active:
		_main._aim_reticle = _main.get_viewport().get_mouse_position()
		Input.mouse_mode = Input.MOUSE_MODE_CAPTURED
		print("RageSpace: Maus-Flug AKTIV (Leertaste = aus, LMB = Feuer).")
	else:
		Input.mouse_mode = Input.MOUSE_MODE_VISIBLE
		print("RageSpace: Maus-Flug AUS (Tastatur-Steuerung).")
