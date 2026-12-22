extends Node3D
## Bergbau-Laser-Visualisierung (Prompt 5.5, v0.5.4): ein grüner,
## pulsierender Zylinder zwischen eigenem Schiff und dem abgebauten
## Asteroiden. Rein kosmetisch — die Autoritaet liegt beim Server
## (start_mining/stop_mining); main.gd aktualisiert das Ende pro Frame.
##
## Der Zylinder steht in der lokalen +Y-Achse (Godot-Cylinder-Mesh);
## `_update_beam` richtet ihn per Basis senkrecht zwischen zwei Punkten
## aus und skaliert die Laenge.
##
## Kein `class_name` (headless-freundlich, gleiches Muster wie ship.gd).

## Zylinder-Radius in Metern (optisch, unabhaengig von der Reichweite).
const BEAM_RADIUS: float = 0.14

## Pulsierfrequenz (Hz) fuer den Emissions-Welleneffekt.
const PULSE_HZ: float = 6.0

var _mesh_instance: MeshInstance3D
var _material: StandardMaterial3D


func _ready() -> void:
	visible = false
	top_level = true

	var mesh := CylinderMesh.new()
	mesh.top_radius = BEAM_RADIUS
	mesh.bottom_radius = BEAM_RADIUS
	mesh.height = 1.0
	mesh.radial_segments = 8

	_material = StandardMaterial3D.new()
	_material.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	_material.albedo_color = Color(0.3, 1.0, 0.45, 0.85)
	_material.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
	_material.cull_mode = BaseMaterial3D.CULL_DISABLED

	_mesh_instance = MeshInstance3D.new()
	_mesh_instance.mesh = mesh
	_mesh_instance.material_override = _material
	_mesh_instance.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	add_child(_mesh_instance)


## Richtet den Strahl von `from` (Schiff) nach `to` (Asteroid) aus.
## `active = false` blendet den Strahl aus (Bergbau stopped/ziel verloren).
func update_beam(from: Vector3, to: Vector3, active: bool) -> void:
	visible = active
	if not active:
		return
	var direction := to - from
	var length := direction.length()
	if length < 0.01:
		visible = false
		return
	global_position = (from + to) * 0.5
	# Lokale +Y-Achse auf `direction` ausrichten (Gram-Schmidt, damit die
	# Basis auch bei senkrechtem Blick fair bleibt).
	var y_axis := direction / length
	var x_axis := y_axis.cross(Vector3.UP)
	if x_axis.length_squared() < 0.0001:
		x_axis = y_axis.cross(Vector3.RIGHT)
	x_axis = x_axis.normalized()
	var z_axis := x_axis.cross(y_axis)
	global_basis = Basis(x_axis, y_axis, z_axis)
	scale = Vector3(1.0, length, 1.0)
	# Pulsen: Emission staerker/schwaercher (Welleneffekt).
	var pulse := 0.65 + 0.35 * sin(Time.get_ticks_msec() * 0.001 * TAU * PULSE_HZ)
	_material.albedo_color = Color(0.3, 1.0, 0.45, 0.55 + 0.35 * pulse)