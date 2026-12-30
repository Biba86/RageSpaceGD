extends Node3D
## Platzhalter-Schiff (Prompt 3.3, v0.3.2): stellt den serverseitigen
## Physik-Zustand eines `entity_id`-Schiffs weich zwischen den 30-Hz-
## Snapshots dar und rechnet zwischen zwei Snapshots kurz blind mit der
## gemeldeten Geschwindigkeit weiter (Dead Reckoning).
##
## Koordinaten 1:1 vom Server uebernommen: rechtshaendiger Weltraum mit
## -Z = Bug (siehe `ragespace_shared::physics` und `godot_bridge.rs`).
## Instanziert wird das Schiff von `main.gd` (Container `$Ships`), wenn
## im WorldSnapshot eine neue `entity_id` erscheint.
##
## Kein `class_name`: vermeidet Aktualisierungen des Global-Class-Caches,
## damit der Headless-Test ohne vorgaengigen Re-Import laeuft.

## Glaettungsrate fuer die Position (1/s): hoeher = straffer am Snapshot.
## Bei 30-Hz-Snapshots (~33 ms Abstand) und 60+ FPS ergibt das eine
## weiche, aber reaktionsfaehige Bewegung.
const POSITION_SMOOTH_RATE: float = 12.0

## Glaettungsrate fuer die Rotation (1/s) - Slerp statt Lerp, damit die
## Orientierung kurzeste Wege nimmt.
const ROTATION_SMOOTH_RATE: float = 14.0

## Maximal Zeitspanne (s), fuer die zwischen zwei Snapshots blind mit
## der letzten Geschwindigkeit weitergerechnet wird; danach bleibt das
## Ziel das fixe Snapshot-Ergebnis (kein Driften bei Pakverlust).
const MAX_DEAD_RECKONING_S: float = 0.25

## Zielzustand aus dem neuesten Snapshot. Seit 6.8i schiff-zentriert:
## die Bridge relativiert alle Positionen gegen `origin_m` (eigenes
## Schiff) — fuer das eigene Schiff ist das Ziel permanent ~(0,0,0).
var target_position: Vector3 = Vector3.ZERO

## Ziel-Orientierung aus dem neuesten Snapshot.
var target_rotation: Quaternion = Quaternion.IDENTITY

## Vom Server gemeldete Geschwindigkeit (Welt-Koordinaten) -
## Grundlage des Dead Reckonings.
var velocity: Vector3 = Vector3.ZERO

## v0.1.6.67 (Prompt camerafollow): geschaetzte WINKELgeschwindigkeit
## (rad/s, Welt-Koordinaten) — der Snapshot/Wire traegt KEIN
## angular_velocity-Feld (`ShipSnapshot` in messages.rs); die Schaetzung
## kommt aus der Rotations-Differ in `_process` (Finite-Differenz,
## reine Client-Seite, keine Physik-Aenderung). Grundlage der adaptiven
## Rotations-Rate der Verfolgekamera (camera_orbit_controller.gd);
## im Ruhezustand (kein Rotations-Delta) Vector3.ZERO.
var angular_velocity: Vector3 = Vector3.ZERO

## v0.1.6.38 (Roadmap 6.8j): Welt-Geschwindigkeit des EIGENEN Schiffs
## (aus dessen Snapshot-Eintrag). Remote-Schiffe driften mit der
## RELATIVEN Geschwindigkeit (`velocity - _own_velocity`), weil der
## Szenen-Frame selbst mit dem eigenen Schiff mitwandert (6.8i).
var _own_velocity: Vector3 = Vector3.ZERO

## v0.1.6.38 (Roadmap 6.8j): True, wenn dieser Knoten das eigene Schiff
## ist — dann KEIN Dead-Reckoning-Drift: das relative Ziel ist bereits
## fest am Szenen-Ursprung verankert; Welt-Drift liesse den Knoten
## cm-umher zittern, statt ruhig verankert zu sein.
var _is_own: bool = false

## Schiffstyp-Bezeichner aus dem Snapshot (z. B. "frigate_01") -
## reine Info fuer HUD/Logs, ohne Physik-Wirkung.
var template_id: String = ""

## v0.1.5.6 (Prompt 5.7): Cruise-Phase aus dem Snapshot-Eintrag
## (`cruise_state`: 0 = aus, 1 = lädt auf, 2 = aktiv, 3 = entlädt —
## gesetzt in godot_bridge.rs). Treibt die Engine-FX am Heck an.
var _cruise_state: int = 0

## v0.1.5.6: Heck-Offsets der beiden Triebwerke (lokal: -Z = Bug,
## +Z = Heck; EngineMesh sitzt bei z=2.9, Rueckseite bei ~3.35).
## Partikel + Glow werden in _ready() code-seitig erzeugt (kein
## .tscn-Edit — die Platzhalter-Szene bleibt stabil).
const ENGINE_FX_OFFSETS: Array[Vector3] = [Vector3(-0.75, 0.0, 3.4), Vector3(0.75, 0.0, 3.4)]

## Erzeugte FX-Knoten (pro Triebwerk: GPUParticles3D + OmniLight3D).
var _engine_particles: Array = []
var _engine_lights: Array = []

## Seit dem letzten Snapshot vergangene Zeit (s), begrenzt durch
## MAX_DEAD_RECKONING_S.
var _age_s: float = 0.0


## Uebernimmt den Physik-Zustand aus einem Snapshot-Eintrag (Keys laut
## `snapshot_dictionary` in godot_bridge.rs: entity_id,
## ship_template_id, position, rotation, velocity, sowie v0.1.5.6:
## cruise_state) und setzt das Dead-Reckoning-Alter zurueck.
## v0.1.6.38 (Roadmap 6.8j): `own_velocity` = Welt-Geschwindigkeit des
## eigenen Schiffs (Basis der relativen Drift von Remote-Schiffen);
## `is_own` markiert das eigene Schiff (kein Drift — vgl. `_is_own`).
func set_target(entry: Dictionary, own_velocity: Vector3 = Vector3.ZERO, is_own: bool = false) -> void:
	target_position = entry.get("position", Vector3.ZERO)
	target_rotation = entry.get("rotation", Quaternion.IDENTITY)
	velocity = entry.get("velocity", Vector3.ZERO)
	_own_velocity = own_velocity
	_is_own = is_own
	template_id = str(entry.get("ship_template_id", ""))
	_age_s = 0.0
	# v0.1.5.6 (Prompt 5.7): Cruise-Phase uebernehmen; FX nur bei
	# Phasenwechsel neu anwenden (set_target kommt 30 x/s pro Schiff).
	var cruise: int = clampi(int(entry.get("cruise_state", 0)), 0, 3)
	if cruise != _cruise_state:
		_cruise_state = cruise
		_apply_cruise_fx()
	# v0.1.6.51 (Roadmap 6.9b): Gate-Cloak — solange das Schiff getarnt
	# ist (cloak_remaining_ms > 0), verschwindet es komplett (EVE:
	# "not appear visibly on grid"). Gilt fuer eigene UND fremde Schiffe;
	# der eigene Cloak-Countdown im HUD ersetzt die Orientierung.
	visible = int(entry.get("cloak_remaining_ms", 0)) == 0


## Setzt Position/Orientierung sofort auf den Zielzustand - fuer den
## Spawn: ein frisch instanziiertes Schiff soll nicht vom Ursprung
## aus ins Ziel hineingleitern.
func snap_to_target() -> void:
	global_position = target_position
	global_transform = Transform3D(Basis(target_rotation), target_position)


func _process(delta: float) -> void:
	# 1) Dead Reckoning: zwischen zwei Snapshots (30 Hz) blind mit der
	#    gemeldeten Geschwindigkeit weiterrechnen, begrenzt auf
	#    MAX_DEAD_RECKONING_S.
	#    v0.1.6.38 (Roadmap 6.8j) frame-korrekt: Die Szene ist seit 6.8i
	#    schiff-zentriert — das eigene Schiff driftet nicht mit der Welt-
	#    Geschwindigkeit (sonst zou der Knoten um das verankerte Ziel
	#    herum); Remote-Schiffe mit der RELATIVEN Geschwindigkeit.
	_age_s = minf(_age_s + delta, MAX_DEAD_RECKONING_S)
	var drift_target: Vector3 = target_position
	if not _is_own:
		drift_target += (velocity - _own_velocity) * _age_s

	# 2) Frame-Raten-unabhaengige exponentielle Glaettung:
	#    w = 1 - exp(-rate * delta) - pro Frame staerker bei niedriger,
	#    schwaeher bei hoher FPS; gleiches Gesamtverhalten.
	var pos_weight: float = 1.0 - exp(-POSITION_SMOOTH_RATE * delta)
	var rot_weight: float = 1.0 - exp(-ROTATION_SMOOTH_RATE * delta)

	global_position = global_position.lerp(drift_target, pos_weight)
	# Godot 4.8: `global_rotation_quaternion` gibt es nicht - die
	# globale Orientierung kommt aus `global_basis.get_rotation_quaternion()`,
	# das Setzen ueber `Transform3D(Basis(quat), origin)`.
	var current_rotation: Quaternion = global_basis.get_rotation_quaternion()
	var next_rotation: Quaternion = current_rotation.slerp(target_rotation, rot_weight)
	global_transform = Transform3D(Basis(next_rotation), global_position)
	# v0.1.6.67 (Prompt camerafollow): Winkelgeschwindigkeit aus dem
	# gerade angewendeten Rotations-Delta schaetzen (siehe angular_velocity).
	_update_angular_velocity(current_rotation, next_rotation, delta)


## v0.1.6.67 (Prompt camerafollow): schaetzt die Winkelgeschwindigkeit
## (rad/s) aus der Rotations-Differ zwischen zwei Frames (Finite-
## Differenz) — der Wire traegt kein angular_velocity-Feld, die
## Schaetzung ist bewusst reine Client-Seite (keine Physik-Aenderung).
## WHY Welt-Koordinaten: Godot multiplies Quaternion right-to-left
## (a * b = erst b, dann a — headless verifiziert), dq = next *
## prev.inverse() ist damit der Welt-Frame-Delta; die Verfolgekamera
## braucht allein die Groesse (rad/s) dafuer — Achse + Betrag sind
## korrekt extrahiert (kuerzester Weg via Vorzeichen-Normalisierung,
## Near-Identitaet und delta <= 0 ergeben ZERO statt Rauschen/NaN).
func _update_angular_velocity(previous: Quaternion, next: Quaternion, delta: float) -> void:
	if delta <= 0.0:
		return
	var step: Quaternion = next * previous.inverse()
	if step.w < 0.0:
		# q und -q beschreiben dieselbe Rotation; mit w >= 0 zaehlt der
		# Winkel nie ~360 Grad (kuerzester Weg).
		step = Quaternion(-step.x, -step.y, -step.z, -step.w)
	var sin_half: float = sqrt(step.x * step.x + step.y * step.y + step.z * step.z)
	if sin_half < 0.0000001:
		# (Near-)Identische Rotation — kein Rauschen im Ruhezustand.
		angular_velocity = Vector3.ZERO
		return
	# Achse = (x,y,z)/sin_half (normiert), Winkel = 2*atan2(sin_half, w);
	# omega = Achse * Winkel / delta.
	angular_velocity = Vector3(step.x, step.y, step.z) * (2.0 * atan2(sin_half, step.w) / (sin_half * delta))


## v0.1.5.6 (Prompt 5.7): baut die Cruise-Engine-FX (Partikel + Glow
## fuer beide Triebwerke) und wendet die Start-Phase (0 = aus) an.
func _ready() -> void:
	_build_engine_fx()
	_apply_cruise_fx()


## Baut pro Triebwerk ein GPUParticles3D (Schubkegel nach hinten, +Z)
## und ein OmniLight3D (Cruise-Glühen). Bewusst code-seitig: kein
## .tscn-Edit, damit die Platzhalter-Szene stabil bleibt.
func _build_engine_fx() -> void:
	for offset in ENGINE_FX_OFFSETS:
		var particles := GPUParticles3D.new()
		var process_mat := ParticleProcessMaterial.new()
		process_mat.direction = Vector3(0.0, 0.0, 1.0)
		process_mat.spread = 14.0
		process_mat.gravity = Vector3.ZERO
		process_mat.initial_velocity_min = 5.0
		process_mat.initial_velocity_max = 9.0
		process_mat.scale_min = 0.10
		process_mat.scale_max = 0.26
		process_mat.color = Color(1.0, 0.55, 0.18, 0.85)
		particles.process_material = process_mat
		particles.amount = 32
		particles.lifetime = 0.35
		particles.position = offset
		particles.emitting = false
		add_child(particles)
		_engine_particles.append(particles)

		var light := OmniLight3D.new()
		light.position = offset
		light.light_color = Color(1.0, 0.45, 0.12)
		light.omni_range = 5.0
		light.light_energy = 0.0
		add_child(light)
		_engine_lights.append(light)


## Setzt Partikel + Glow gemäss Cruise-Phase ("Cruise-Stärke"):
## 0 = aus, 1 = lädt auf (halb), 2 = aktiv (voll), 3 = entlädt (schwach).
func _apply_cruise_fx() -> void:
	var strength := 0.0
	match _cruise_state:
		1:
			strength = 0.5
		2:
			strength = 1.0
		3:
			strength = 0.25
	for particles in _engine_particles:
		particles.emitting = strength > 0.0
		# Godot erzwingt amount >= 1: Phase 0 (strength = 0.0) setzte sonst
		# amount = 0 und die Engine meldet pro Triebwerk "Amount of particles
		# cannot be smaller than 1." (2 Fehler pro Schiff — Fix v0.1.5.7).
		particles.amount = maxi(1, int(round(32.0 * strength)))
	for light in _engine_lights:
		light.light_energy = 2.2 * strength