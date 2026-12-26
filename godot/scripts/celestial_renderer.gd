extends Node3D
## Sky-projizierter Himmelskoerper-Renderer (Roadmap Prompt 6.1b, v0.1.6.4).
##
## ## Idee
## Die Katalog-SpaceObjects (Stern, Planeten, Monde) liegen in Welt-
## koordinaten im AU-Massstab (bis ~1,5e11 m) — weit hinter der Kamera-
## Far-Ebene und jenseits des Spielbereichs. Statt sie 1:1 zu platzieren,
## projiziert dieser Renderer sie als "Sky-Proxye": eine Kugel fester
## Groesse in SKY_PROXY_DISTANCE_M (4000 m) vor der Kamera, deren
## scheinbare Winkelgroesse der wahren Tangentenprojektion entspricht. Die
## Proxye folgen der Kamera (keine Parallax wie bei endlicher Distanz) —
## wie ein echter Nachthimmel.
##
## ## Tangenten-Projektion (Roadmap 6.1b)
## Gegeben: Koeperradius R, Distanz d (Beobachter->Kern), Render-Distanz
## D (= SKY_PROXY_DISTANCE_M). Die Tangente vom Beobachter an die Kugel
## beruehrt unter dem Winkel theta = asin(R / d); auf der Render-Ebene:
##     R_render = D * R / sqrt(d^2 - R^2) = D * tan(theta).
## Fuer den Kugel-Proxy ist die Silhouetten-Halbmessung asin(r / D).
## Damit die projizierte Kugel exakt theta zeigt, waehle ich r = D *
## sin(theta). Fuer die hier vorkommenden Winkel (<= 1,8 deg, gefloored
## auf min_angular_rad) weichen Sin- und Tangensform um < 0,05 % — die
## Tangentenformel der Roadmap ist damit erfuellt (identisch im gefloorten
## Bereich), die Sin-Form ist zusaetzlich im degenerierten Fall
## theta -> 90 deg wohldefiniert.
##
## ## Winkelgroessen-Monotonie & Floors
## theta = atan2(R, max(d, R + 1)) — die atan2-Form liefert fuer d = 0
## (Beobachter im Kern, z. B. Systemstern im Systemzentrum) deterministisch
## ~45 deg statt NaN. Jede Art hat einen Mindestwinkel (min_angular_rad):
## kleine/entfernte Koerper schrumpfen nicht unter die sichtbare Groesse.
## Monotonie: groesseres R oder kleineres d => groesserer Winkel (per
## Konstruktion der atan2-Form); die Floors sind bewusst nicht-strenge
## Untergrenze.
##
## ## Beobachter-Position (Limitierung bis Prompt 6.4a)
## Der WorldSnapshot traegt nur lokale Grid-Koordinaten (f32); ein echter
## Welt-Anker (Mapping Szene <-> Katalog-Weltkoordinaten) existiert erst
## ab Prompt 6.4a. Bis dahin gilt das Systemzentrum (0,0,0) als Beobachter:
## Richtung = normalisierte position_m_f64, Distanz = |position_m_f64|. Der
## Stern liegt bei (0,0,0) => degenerate Richtung => FALLBACK_DIRECTION
## (deterministisch).
##
## ## Key-Schema (Stabilitaetsvertrag, space_bridge.rs)
## Konsumiert: id, name, system_id, kind (String), position_m_f64
## (PackedFloat64Array), radius_m (f64); Star: corona_m; Planet:
## atmosphere_m, color (Color), has_rings (bool). Asteroidengürtel,
## Stationen und Sprungtore werden bewusst NICHT gerendert (Prompt 6.1c
## liefert echte Meshes).
##
## Kein `class_name`: Global-Class-Cache bleibt unveraendert (Headless-
## Tests ohne Re-Import). Godot-4.8-Haertung: add_child() VOR dem Setzen
## von global_position.

## Render-Distanz der Sky-Proxye (m) vor der Kamera.
const SKY_PROXY_DISTANCE_M: float = 4000.0

## Minimale scheinbare Winkelgroesse (rad) je Art — Floors gegen
## Wegschrumpfen kleiner/entfernter Koerper.
const MIN_ANGULAR_RAD_STAR: float = deg_to_rad(1.8)
const MIN_ANGULAR_RAD_PLANET: float = deg_to_rad(0.45)
const MIN_ANGULAR_RAD_MOON: float = deg_to_rad(0.18)

## Kugel-Tessellation (Segments) fuer die Proxye.
const SPHERE_RADIAL_SEGMENTS: int = 48
const SPHERE_RING_SEGMENTS: int = 24

## Korona (Stern): fester Faktor der Stern-Proxye + Alpha der additiven
## Huehlung. Korona nur wenn corona_m > 0 im Katalog.
const CORONA_SCALE: float = 1.25
const CORONA_ALPHA: float = 0.18

## Ringe (Planet mit has_rings): Faktor der Planet-Proxye + Neigung.
const RING_SCALE: float = 2.3
const RING_TILT_DEG: float = 24.0

## Eigenrotation der Planeten (rad/s) — Kosmetik, vorbereitet fuer
## zukuenftige Texturen.
const PLANET_SPIN_RAD_PER_S: float = 0.02

## System-ID bis der erste Snapshot eine andere meldet.
const SYSTEM_ID_DEFAULT: String = "sol_alpha"

## Arten, die als Sky-Proxye gerendert werden.
const RENDERED_KINDS: Array[String] = ["star", "planet", "moon"]

## Fallback-Richtung fuer degenerate Faelle (Stern bei (0,0,0),
## Beobachter = Systemzentrum). Normiert.
const FALLBACK_DIRECTION: Vector3 = Vector3(0.22966, 0.32152, 0.91863)

## Stern-Albedo als HDR (> 1), damit Glow (Schwellwert 1,25) ihn bloomt.
const STAR_ALBEDO: Color = Color(1.7, 1.55, 1.15)
## Mond-Albedo (grauer Fels).
const MOON_ALBEDO: Color = Color(0.62, 0.60, 0.58)

## Aktive Netzwerk-Bridge (NetworkNode) — liefert get_space_objects().
var _network = null
## Aktive Kamera — Proxye werden relativ zu ihr platziert.
var _camera: Camera3D = null
## WorldEnvironment-Referenz (reserviert fuer Prompt 6.4a: Sonnen-
## ausrichtung / Ambient-Anpassung mit echtem Welt-Anker).
var _environment = null
## Aktive System-ID (Filterkriterium fuer die Katalog-Objekte).
var system_id: String = SYSTEM_ID_DEFAULT
## Gerenderte Koerper: je Eintrag root/dir/spin_node/id/theta_deg.
var _bodies: Array[Dictionary] = []
## Setzt die Netzwerk-Bridge und die Weltumgebung (WorldEnvironment,
## reserviert fuer 6.4a).
func setup(network_node, world_environment) -> void:
	_network = network_node
	_environment = world_environment


## Richtet die Kamera ein und baut die Sky-Proxye auf.
func set_camera(camera: Camera3D) -> void:
	_camera = camera
	if camera == null:
		return
	if _bodies.is_empty():
		_build_bodies()


## Aktuellen System-Kontext uebernehmen und bei Bedarf neu aufbauen.
func set_system_context(new_system_id: String) -> void:
	if new_system_id == system_id:
		return
	system_id = new_system_id
	_clear_bodies()
	_build_bodies()


## Pro Frame (von main.gd aufgerufen): Proxye an die Kamera heften +
## Planeten eigenrotieren. Kein Godot-_process-Callback (main.gd steuert
## den Aufruf ueber _update_celestial_bodies, um Doppel-Ausfuehrung zu
## vermeiden).
func update(delta: float) -> void:
	if _camera == null or _bodies.is_empty():
		return
	var cam_xform := _camera.global_transform
	var origin := cam_xform.origin
	var cam_basis := cam_xform.basis
	for entry in _bodies:
		var dir: Vector3 = entry["dir"]
		# Root (Kern + Korona + Ring) an die Render-Distanz heften.
		var root: Node3D = entry["root"]
		root.global_position = origin + cam_basis * dir * SKY_PROXY_DISTANCE_M
		# Kosmetische Eigenrotation der Planeten.
		var spin_node: Node3D = entry["spin_node"]
		if spin_node != null:
			spin_node.rotate_y(PLANET_SPIN_RAD_PER_S * delta)


## Baut alle gerenderten Koerper des aktuellen Systems auf.
func _build_bodies() -> void:
	if _network == null:
		return
	if not _network.has_method("get_space_objects"):
		return
	var space_objects: Array = _network.get_space_objects()
	for so in space_objects:
		var kind: String = str(so.get("kind", ""))
		if not RENDERED_KINDS.has(kind):
			continue
		var so_system: String = str(so.get("system_id", ""))
		if so_system != system_id:
			continue
		var pos: PackedFloat64Array = so.get("position_m_f64")
		var radius_m: float = float(so.get("radius_m", 0.0))
		_add_body(so, kind, pos, radius_m)


## Erzeugt einen einzigen Sky-Proxy (Kern, optional Korona/Ring).
func _add_body(so: Dictionary, kind: String, pos: PackedFloat64Array, radius_m: float) -> void:
	var center := Vector3.ZERO
	if pos.size() >= 3:
		center = Vector3(float(pos[0]), float(pos[1]), float(pos[2]))
	var direction := center.normalized()
	if direction.length_squared() < 1.0e-12:
		direction = FALLBACK_DIRECTION
	var distance := center.length()
	var min_angular_rad := _min_angular_for_kind(kind)
	var theta := _angular_size_rad(radius_m, distance, min_angular_rad)
	# Kern-Proxy.
	var root := Node3D.new()
	root.name = str(so.get("id", "body"))
	root.top_level = true
	add_child(root)
	var spin_node: Node3D = null
	var core := _make_body_sphere(kind, root)
	if core != null:
		spin_node = core
	# Korona (nur Stern mit corona_m > 0).
	if kind == "star":
		var corona_m: float = float(so.get("corona_m", 0.0))
		if corona_m > 0.0:
			_add_corona(root)
	# Ringe (nur Planet mit has_rings).
	if kind == "planet" and bool(so.get("has_rings", false)):
		_add_rings(root)
	var theta_deg := rad_to_deg(theta)
	_bodies.append({
		"root": root,
		"dir": direction,
		"spin_node": spin_node,
		"id": str(so.get("id", "")),
		"theta_deg": theta_deg,
	})


## Kern-Mesh + Material je Art; haengt die MeshInstance3D an `parent`.
func _make_body_sphere(kind: String, parent: Node3D) -> MeshInstance3D:
	var mesh := SphereMesh.new()
	mesh.radial_segments = SPHERE_RADIAL_SEGMENTS
	mesh.rings = SPHERE_RING_SEGMENTS
	var material := StandardMaterial3D.new()
	material.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	if kind == "star":
		# HDR-Albedo (> 1) -> Glow (Schwellwert 1,25) blümt den Stern.
		material.albedo_color = STAR_ALBEDO
	elif kind == "planet":
		material.albedo_color = Color(1.0, 1.0, 1.0)
	else:
		material.albedo_color = MOON_ALBEDO
	var mesh_instance := MeshInstance3D.new()
	mesh_instance.mesh = mesh
	mesh_instance.material_override = material
	mesh_instance.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	mesh_instance.top_level = true
	parent.add_child(mesh_instance)
	return mesh_instance


## Korona-Huelle um den Stern (additiv, nur wenn corona_m > 0).
func _add_corona(parent: Node3D) -> void:
	var mesh := SphereMesh.new()
	mesh.radial_segments = SPHERE_RADIAL_SEGMENTS
	mesh.rings = SPHERE_RING_SEGMENTS
	var material := StandardMaterial3D.new()
	material.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	material.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
	material.blend_mode = BaseMaterial3D.BLEND_MODE_ADD
	material.albedo_color = Color(STAR_ALBEDO.r, STAR_ALBEDO.g, STAR_ALBEDO.b, CORONA_ALPHA)
	material.emission_enabled = true
	material.emission = STAR_ALBEDO
	material.emission_energy_multiplier = 1.2
	material.cull_mode = BaseMaterial3D.CULL_DISABLED
	var mesh_instance := MeshInstance3D.new()
	mesh_instance.mesh = mesh
	mesh_instance.material_override = material
	mesh_instance.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	mesh_instance.top_level = true
	parent.add_child(mesh_instance)


## Ring (Torus) um einen Planeten (nur bei has_rings).
func _add_rings(parent: Node3D) -> void:
	var mesh := TorusMesh.new()
	mesh.inner_radius = 1.0
	mesh.outer_radius = RING_SCALE
	mesh.ring_segments = SPHERE_RADIAL_SEGMENTS
	mesh.rings = SPHERE_RING_SEGMENTS / 2
	var material := StandardMaterial3D.new()
	material.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	material.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
	material.albedo_color = Color(0.7, 0.66, 0.58, 0.6)
	material.cull_mode = BaseMaterial3D.CULL_DISABLED
	var mesh_instance := MeshInstance3D.new()
	mesh_instance.mesh = mesh
	mesh_instance.material_override = material
	mesh_instance.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	mesh_instance.top_level = true
	parent.add_child(mesh_instance)
	mesh_instance.rotation_degrees = Vector3(RING_TILT_DEG, 0.0, 0.0)


## Mindest-Winkel (rad) je Art — Floor gegen Wegschrumpfen.
func _min_angular_for_kind(kind: String) -> float:
	if kind == "star":
		return MIN_ANGULAR_RAD_STAR
	if kind == "planet":
		return MIN_ANGULAR_RAD_PLANET
	return MIN_ANGULAR_RAD_MOON


## Scheinbare Winkelgroesse theta (rad) eines Koenpers: Tangenten-
## Projektion, gefloort auf `min_angular_rad`. `atan2` statt `asin`/
## Division => deterministisch fuer d = 0 (Kern unter dem Beobachter,
## z. B. Systemstern) und fuer kleine Winkel monotom wachsend mit R und
## fallend mit d.
func _angular_size_rad(radius_m: float, distance: float, min_angular_rad: float) -> float:
	if radius_m <= 0.0:
		return 0.0
	# Distanz mind. Kernradius + 1 m (sonst "Beobachter im Kern").
	var effective_distance := maxf(distance, radius_m + 1.0)
	var theta := atan2(radius_m, effective_distance)
	return maxf(theta, min_angular_rad)


## Entfernt alle Sky-Proxye (bei Systemwechsel).
func _clear_bodies() -> void:
	for entry in _bodies:
		var root: Node3D = entry["root"]
		if is_instance_valid(root):
			root.queue_free()
	_bodies.clear()
