extends Node
## Camera-Orbit-Controller — v0.1.6.49 / Roadmap 6.8t Phase 3a: Verbatim-
## Extrakt aus main.gd (Funktionen `_update_orbit_state`,
## `_pointer_over_overview_panel`, `_start_orbit`, `_update_orbit_camera`,
## `_update_chase_camera`); Koerper byte-identisch — nur die Zugriffe auf
## main's Variablen/Knoten (`followed_ship`, `camera`, `overview_panel`,
## `_orbiting`, `_orbit_yaw`, `_orbit_pitch`, `_orbit_distance`) und
## Konstanten (`CAMERA_OFFSET`, `CAMERA_POSITION_RATE`,
## `CAMERA_ROTATION_RATE`, `ORBIT_MIN_DIST`, `ORBIT_MAX_DIST`) sind mit
## `_main.` praefixiert. `_overview_menu_open` bleibt main's Methode
## (overview_rmb_selftest greift ueber `_host.` darauf zu); weil
## `_main.`-Ketten fuer den Compiler Variant sind, steht bei ui_busy,
## want_orbit, cos_pitch und direction der Typ jetzt explizit
## (`: bool`/`: float`/`: Vector3`) statt `:=`. CONTROLS folgt dem
## Preload-Konstanten-Muster (eigene Instanz wie in main.gd). Wird in
## main.gd's `_ready` erzeugt; `_process` bleibt der Orchestrator.

const CONTROLS := preload("res://scripts/controls_config.gd")

## Main-Szene (Context) — ungetypt (main.gd hat keinen class_name;
## Muster wie overview_rmb_selftest.gd, das main ebenfalls ueber eine
## Instanz-Reference ansteuert).
var _main = null


## Setzt den Context (main.gd) — wird nach dem add_child() aufgerufen
## (Projekt-Muster: .new() -> add_child -> setup).
func setup(main_node) -> void:
	_main = main_node



## Orbit-Kamera-Modus verwalten: RMB halten = Orbit um das gefolgte
## Schiff; loslassen = zurueck zur (gegaetteten) Verfolgekamera.
## v0.1.6.30 (Bugfix): Zeiger ueber dem Uebersichts-Panel (oder dessen
## Kontextmenue offen) sperrt das Orbit. WHY: der Input-Singleton setzt den
## Aktions-Zustand UNABHAENGIG von der GUI-Acceptance — Control::accept_event
## wirkt nur auf das GUI-Flag (Input::_parse_input_event_impl), die Poll-
## Abfrage hierueber sieht die RMB einer Zeile trotzdem und _start_orbit
## schwenkte die Kamera weg, statt das Kontextmenue der Zeile zu bedienen.
func _update_orbit_state() -> void:
	var ui_busy: bool = _pointer_over_overview_panel() or _main._overview_menu_open()
	var want_orbit: bool = (not ui_busy) and CONTROLS.is_action_pressed("orbit_camera") and _main.followed_ship != null
	if want_orbit and not _main._orbiting:
		_start_orbit()
	elif not want_orbit:
		_main._orbiting = false


## v0.1.6.30: Zeiger liegt auf der Uebersichts-Panel-Box — gleiches Gate wie
## der Mausrad-Handler in _input (window_rect().has_point): dann gehoert die
## RMB dem Panel, nicht der Orbit-Kamera.
func _pointer_over_overview_panel() -> bool:
	if _main.overview_panel == null or not _main.overview_panel.visible:
		return false
	return _main.overview_panel.window_rect().has_point(_main.get_viewport().get_mouse_position())


## Initialisiert Yaw/Pitch/Distanz aus der aktuellen Kameraposition
## relativ zum Schiff — sanfter Übergang von der Verfolgekamera.
func _start_orbit() -> void:
	_main._orbiting = true
	if _main.followed_ship == null:
		return
	var offset: Vector3 = _main.camera.global_position - _main.followed_ship.global_position
	var length := offset.length()
	if length < 0.001:
		_main._orbit_distance = _main.CAMERA_OFFSET.z
		_main._orbit_yaw = 0.0
		_main._orbit_pitch = 0.25
		return
	_main._orbit_distance = clampf(length, _main.ORBIT_MIN_DIST, _main.ORBIT_MAX_DIST)
	_main._orbit_pitch = clampf(asin(clampf(offset.y / length, -1.0, 1.0)), -1.45, 1.45)
	_main._orbit_yaw = atan2(offset.x, offset.z)


## Positioniert die Kamera kugelkoordinaten-basiert um das gefolgte
## Schiff (Yaw/Pitch/Distanz); Blick stets zum Schiff.
func _update_orbit_camera() -> void:
	if _main.followed_ship == null:
		_main._orbiting = false
		return
	var target: Vector3 = _main.followed_ship.global_position
	var cos_pitch: float = cos(_main._orbit_pitch)
	var direction: Vector3 = Vector3(cos_pitch * sin(_main._orbit_yaw), sin(_main._orbit_pitch), cos_pitch * cos(_main._orbit_yaw))
	_main.camera.global_position = target + direction * _main._orbit_distance
	_main.camera.look_at(target, Vector3.UP)


## Verfolgekamera: hinter (+Z) und ueber (+Y) dem Schiff, mit dessen
## Orientierung ausgerichtet (rollt bei 6-DOF-Manoevern mit - lebendiger
## Bildaufbau). Exponentielle, frame-ratenunabhaengige Glaettung.
## Der Abstand zum Schiff ist `_orbit_distance` — dieselbe Mausrad-Distanz
## wie in der Orbit-Kamera; CAMERA_OFFSET liefert nur die Richtung.
func _update_chase_camera(delta: float) -> void:
	if _main.followed_ship == null:
		return
	var ship_basis: Basis = _main.followed_ship.global_basis
	var chase_direction: Vector3 = _main.CAMERA_OFFSET.normalized()
	var desired_position: Vector3 = _main.followed_ship.global_position + ship_basis * chase_direction * _main._orbit_distance
	# v0.1.6.44 (6.8o-Followup): Der Geschwindigkeits-Lag gegen den Flugvektor
	# aus v0.1.6.42 ist auf Wunsch des Nutzers WIEDER ABGESCHALTET und
	# wurde entfernt — bitte nicht backen: die Verfolgekamera ist ein
	# reiner Lock auf die Schiffshinterkante (Motion-Cues kommen aus
	# Landmarken/Starfield, 6.8m).
	var pos_weight: float = 1.0 - exp(-_main.CAMERA_POSITION_RATE * delta)
	_main.camera.global_position = _main.camera.global_position.lerp(desired_position, pos_weight)
	var desired_rotation: Quaternion = ship_basis.get_rotation_quaternion()
	var current_rotation: Quaternion = _main.camera.global_basis.get_rotation_quaternion()
	var rot_weight: float = 1.0 - exp(-_main.CAMERA_ROTATION_RATE * delta)
	_main.camera.global_basis = Basis(current_rotation.slerp(desired_rotation, rot_weight))
