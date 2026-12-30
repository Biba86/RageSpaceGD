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

## ── v0.1.6.67 (Prompt camerafollow) — adaptive Verfolgekamera ──────────
## Video-Befund fehler3.webm: die fixen Raten CAMERA_POSITION_RATE (6.0,
## main.gd:137) / CAMERA_ROTATION_RATE (5.0, main.gd:138) liessen beim
## Anflug das Schiff aus dem Bild rutschen — stationärer Rueckstand
## v/rate (≈ 42 m bei 250 m/s) gegen nur 14 m Orbit-Distanz, dazu
## slerp-verzögerte Orientierung bei Drehmanövern. Alle Tuning-
## Konstanten des adaptiven Trackings leben HIER (main.gd bleibt
## unveraendert; GDScript-only, kein Wire-Change, PROTOCOL_ID bleibt 9).

## Skaliert die Positions-Rate mit der Schiffsgeschwindigkeit:
## eff_rate = max(CAMERA_POSITION_RATE, speed / _orbit_distance * LAG_SAFETY).
## WHY 2.0: der stationäre Rückstand ist speed/eff_rate — mit der
## Skalierung ≤ _orbit_distance / LAG_SAFETY (halbe Orbit-Distanz bei
## Volllast) bleibt das Schiff im Bild, statt ~3× der Orbit-Distanz
## hinter der Kamera zu verschwinden (Video fehler3.webm).
const LAG_SAFETY: float = 2.0

## Harter Snap-Schwellwert: Rueckstand > _orbit_distance * SNAP_FACTOR
## (bei 14 m Orbit-Distanz: > 84 m) setzt die Position pro Frame hart
## auf die Wunschposition (kein Lerp). WHY: better snap als Schiff
## verloren — nach Warp-Dropout/Standoff-Wechsel ist das Schiff sofort
## wieder sichtbar, statt hinterherzufliegen.
const SNAP_FACTOR: float = 6.0

## Skaliert die Rotations-Rate analog mit der Winkelgeschwindigkeit des
## Schiffs (ship.gd::angular_velocity — client-seitige Finite-Differenz-
## Schaetzung, der Wire traegt kein Angular-Velocity-Feld):
## eff_rot_rate = max(CAMERA_ROTATION_RATE, |omega| * ROT_SAFETY).
## WHY 1.5: die Kamera slerpt mit Reserve hinter der Schiffsdrehung her,
## statt das Schiff bei Drehmanoevern aus dem Bild gleiten zu lassen.
const ROT_SAFETY: float = 1.5

## v0.1.6.42 (6.8o, 5d0e38d) Lag-Werte — S unveraendert uebernommen, MAX
## auf Nutzer-Wunsch (31.12.) von 45.0 auf 20.0 gesenkt: Motion-Cue
## (Kamera zieht max. 20 m hinter die Schiffshinterkante) ohne
## Schiffsverlust. Die alte WHY-Notiz aus daea1e5 ("nicht backen") ist
## durch den Video-Befund + Nutzer-Entscheidung 31.12. ersetzt.
const CAMERA_SPEED_LAG_S: float = 0.35
const CAMERA_SPEED_LAG_MAX_M: float = 20.0

## Schub-Gate fuer den Lag (Prompt 6.67, woertlich): main.gd::_throttle
## ([-1, 1]; W-Rampe hoch, S-Rampe runter, Reset ohne Input) muss
## GROESSER als das Gate sein — nur Vorwaertsschub bekommt den
## Motion-Cue. Im Ruhezustand (0) und bei Rueckwaertsschub (negativ)
## KEIN Lag — das 6.8o-Verhalten fuer stehende/cruisende Schiffe bleibt
## exakt gewaehrt (Nutzer-Entscheidung 31.12.). Falls Rueckwaertsschub
## spaeter auch einen Cue bekommen soll: Gate auf
## absf(_throttle) > THROTTLE_LAG_GATE umstellen (1 Zeile).
const THROTTLE_LAG_GATE: float = 0.05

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
## v0.1.6.67 (Prompt camerafollow): ADAPTIVES Tracking — die Positions-
## Rate skaliert mit der Schiffsgeschwindigkeit (LAG_SAFETY), ab einem
## Rueckstand > SNAP_FACTOR × Orbit-Distanz wird hart gesnappt, die
## Rotations-Rate skaliert mit der Winkelgeschwindigkeit (ROT_SAFETY),
## und der 6.8o-Geschwindigkeits-Lag (5d0e38d) ist NUR bei aktivem
## Vorwaertsschub mit reduzierter Decke (20 m statt 45 m) wieder aktiv.
## Im Ruhezustand (kein Schub, langsames Schiff, kleiner Rueckstand) ist
## das Verhalten EXAKT das vorherige (eff_rate == CAMERA_POSITION_RATE,
## kein Lag) — Anti-Flicker/Aesthetik unveraendert (Prompt-Punkt 4).
func _update_chase_camera(delta: float) -> void:
	if _main.followed_ship == null:
		return
	var ship_basis: Basis = _main.followed_ship.global_basis
	var chase_direction: Vector3 = _main.CAMERA_OFFSET.normalized()
	var desired_position: Vector3 = _main.followed_ship.global_position + ship_basis * chase_direction * _main._orbit_distance
	var velocity: Vector3 = _main.followed_ship.velocity
	var speed: float = velocity.length()
	# v0.1.6.67 (3): 6.8o-Lag (git show 5d0e38d) WIEDER AKTIV — nur bei
	# aktivem Vorwaertsschub (_throttle > Gate) und mit reduzierter Decke
	# (20 m). Formel wie 6.8o: Lag gegen den Flugvektor. Im Ruhezustand:
	# kein Lag (Nutzer-Entscheidung 31.12.).
	if _main._throttle > THROTTLE_LAG_GATE and speed > 0.5:
		var lag_m: float = minf(speed * CAMERA_SPEED_LAG_S, CAMERA_SPEED_LAG_MAX_M)
		desired_position -= velocity.normalized() * lag_m
	# v0.1.6.67 (1): adaptive Positions-Rate — der stationäre Rueckstand
	# ist speed/eff_rate; die Skalierung begrenzt ihn auf ≤ Orbit-
	# Distanz/LAG_SAFETY (halbe Orbit-Distanz bei Volllast) statt der
	# alten ~42 m bei 250 m/s (Video fehler3.webm). Bei langsamem Schiff
	# greift max() → exakt die alte Fixrate (Prompt-Punkt 4).
	var eff_rate: float = maxf(_main.CAMERA_POSITION_RATE, speed / maxf(_main._orbit_distance, 1.0) * LAG_SAFETY)
	# Harter Snap: bei Rueckstand > SNAP_FACTOR × Orbit-Distanz (z. B.
	# nach Warp-Dropout/Standoff-Wechsel) lieber hart setzen als das
	# Schiff verlieren.
	var lag: float = (desired_position - _main.camera.global_position).length()
	if lag > _main._orbit_distance * SNAP_FACTOR:
		_main.camera.global_position = desired_position
	else:
		var pos_weight: float = 1.0 - exp(-eff_rate * delta)
		_main.camera.global_position = _main.camera.global_position.lerp(desired_position, pos_weight)
	# v0.1.6.67 (2): adaptive Rotations-Rate — Quelle ist
	# ship.gd::angular_velocity (client-seitige Finite-Differenz-
	# Schaetzung; der Wire traegt kein Angular-Velocity-Feld). Im
	# Ruhezustand 0 → eff_rot_rate == CAMERA_ROTATION_RATE (exakt
	# bisheriges Verhalten).
	var angular_speed: float = _main.followed_ship.angular_velocity.length()
	var eff_rot_rate: float = maxf(_main.CAMERA_ROTATION_RATE, angular_speed * ROT_SAFETY)
	var desired_rotation: Quaternion = ship_basis.get_rotation_quaternion()
	var current_rotation: Quaternion = _main.camera.global_basis.get_rotation_quaternion()
	var rot_weight: float = 1.0 - exp(-eff_rot_rate * delta)
	_main.camera.global_basis = Basis(current_rotation.slerp(desired_rotation, rot_weight))
