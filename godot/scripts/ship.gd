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

## Zielzustand aus dem neuesten Snapshot (Welt-Koordinaten).
var target_position: Vector3 = Vector3.ZERO

## Ziel-Orientierung aus dem neuesten Snapshot.
var target_rotation: Quaternion = Quaternion.IDENTITY

## Vom Server gemeldete Geschwindigkeit (Welt-Koordinaten) -
## Grundlage des Dead Reckonings.
var velocity: Vector3 = Vector3.ZERO

## Schiffstyp-Bezeichner aus dem Snapshot (z. B. "frigate_01") -
## reine Info fuer HUD/Logs, ohne Physik-Wirkung.
var template_id: String = ""

## Seit dem letzten Snapshot vergangene Zeit (s), begrenzt durch
## MAX_DEAD_RECKONING_S.
var _age_s: float = 0.0


## Uebernimmt den Physik-Zustand aus einem Snapshot-Eintrag (Keys laut
## `snapshot_dictionary` in godot_bridge.rs: entity_id,
## ship_template_id, position, rotation, velocity) und setzt das
## Dead-Reckoning-Alter zurueck.
func set_target(entry: Dictionary) -> void:
	target_position = entry.get("position", Vector3.ZERO)
	target_rotation = entry.get("rotation", Quaternion.IDENTITY)
	velocity = entry.get("velocity", Vector3.ZERO)
	template_id = str(entry.get("ship_template_id", ""))
	_age_s = 0.0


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
	_age_s = minf(_age_s + delta, MAX_DEAD_RECKONING_S)
	var drift_target: Vector3 = target_position + velocity * _age_s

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