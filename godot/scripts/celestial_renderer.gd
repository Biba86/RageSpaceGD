extends Node3D
## Renderer fuer massstabsgetreue Himmelskoerper aus dem Katalog
## (v0.1.6.46, Roadmap 6.8r) — loest die Sky-Proxye aus v0.1.6.4
## (Prompt 6.1b) ab.
##
## ## Idee (6.8r, Nutzerwunsch)
## Die Katalog-SpaceObjects (Sonne, Planeten, Monde) liegen in Welt-
## koordinaten im AU-Massstab (bis ~1,5e11 m). Statt sie wie bisher als
## Kugeln fester Groesse bei 4000 m vor der Kamera zu projizieren
## (Sky-Proxye — translations- UND rotationsssperrend an der Kamera
## verankert, plus Winkel-Floors), platziert dieser Renderer sie jetzt
## 1:1 MASSSTABSGETREU: echte relative Position zum Beobachter + wahrer
## Katalog-Radius. Damit haben die Koerper die korrekte scheinbare
## Winkelgroesse (Tangenten-Geometrie folgt von selbst), echte Parallax
## beim Flug und wachsen bei Annäherung — wie echte Himmelskoerper.
##
## ## Schalen-Kompression (6.8r-Haertung nach Fenster-Test)
## Godots Light-Culler (create_frustum_points, rendering_light_culler)
## wird bei far/near > ~1e8 numerisch singulaer — dann rendert die
## GESAMTE Szene nicht mehr (verifiziert im Fenster-Lauf: far=1e7 ->
## ~54 Fehler/s, far=1e6 -> 0). Kamera-far bleibt deshalb bei 1e6
## (main.tscn). Himmelskoerper jenseits PROXY_SHELL_M (300 km) werden
## auf diese Schale komprimiert: Richtung exakt (echte Parallax als
## Richtungsaenderung), Winkelgroesse exakt (Radius skaliert mit dem
## selben Faktor mit) — fuer eine Pinhole-Kamera visuell identisch zur
## wahren Position. Erst wenn ein Schiff wirklich nah an einem Koerper
## dran ist (< Schale), greift die wahre Position zurueck.
##
## ## Beobachter (6.8i Floating Origin)
## Die relative Position rechnet der Renderer in f64: Katalog-
## position_m_f64 minus Beobachter-Position. Der Beobachter ist die
## absolute Schiffsweltposition (f64) aus dem Snapshot-`origin_m`
## (6.8i: `snapshot_origin_m` = position_m_f64 des eigenen Schiffs);
## main.gd speist sie pro Snapshot per `set_observer_position_f64()`.
## Die Subtraktion in f64 vermeidet den f32-Abschnitt der 1e10-1e11-m-
## Katalogwerte (Zwei-Ebenen-Regel, ROADMAP Z. 155); danach wird nach
## f32 konvertiert (Godot-Nodes sind f32) — die Quantisierung (ULP
## ~16 km bei 1,5e11 m) ist fuer Himmelskoerper unkritisch. Solange
## kein Snapshot kam (Beobachter = (0,0,0)) stehen die Koerper bei
## ihren absoluten Katalog-Positionen — der erste Snapshot rueckt sie
## zurecht.
##
## ## Licht (Limitierung)
## Die Sonne ist eine sichtbare emittierende Scheibe (HDR-Albedo > 1 →
## Glow bloomt sie) + optionale Korona-Huelle. Die Beleuchtung der
## Koerper uebernimmt weiterhin der DirectionalLight3D „Sun“ aus
## main.tscn (feste Richtung). Eine sonnenstandsabhaengige
## Lichtrichtung waere der naechste Schritt (k.A.).
##
## ## Key-Schema (Stabilitaetsvertrag, space_bridge.rs)
## Konsumiert: id, name, system_id, kind (String), position_m_f64
## (PackedFloat64Array), radius_m (f64); Star: corona_m; Planet:
## color (Color), has_rings (bool). Asteroidengürtel, Stationen und
## Sprungtore rendert space_structure_renderer.gd (6.8r ebenfalls
## beobachter-relativ platziert).
##
## Kein `class_name`: Global-Class-Cache bleibt unveraendert
## (Headless-Tests ohne Re-Import). Godot-4.8-Haertung: add_child()
## VOR dem Setzen von global_position.

## Einheits-Kugel-Tessellation (Segments) — die Koerper skalieren per
## Node-Scale auf den wahren Katalog-Radius.
const SPHERE_RADIAL_SEGMENTS: int = 48
const SPHERE_RING_SEGMENTS: int = 24

## Korona (Stern): Faktor der Stern-Scale + Alpha der additiven Huehle.
## Korona nur wenn corona_m > 0 im Katalog.
const CORONA_SCALE: float = 1.25
const CORONA_ALPHA: float = 0.18

## Ringe (Planet mit has_rings): Faktor der Planeten-Scale + Neigung.
const RING_SCALE: float = 2.3
const RING_TILT_DEG: float = 24.0

## Kompressions-Schale (6.8r-Haertung): Himmelskoerper jenseits dieser
## Distanz werden auf die Schale komprimiert (Richtung + Winkelgroesse
## bleiben exakt — s. „Schalen-Kompression" im Kopf-Kommentar).
const PROXY_SHELL_M: float = 300000.0

## Eigenrotation der Planeten/Monde (rad/s) — Kosmetik, vorbereitet
## fuer zukuenftige Texturen.
const PLANET_SPIN_RAD_PER_S: float = 0.02

## Stern-Albedo als HDR (> 1), damit Glow (Schwellwert 1,25) bloomt.
const STAR_ALBEDO: Color = Color(1.7, 1.55, 1.15)
## Mond-Albedo (grauer Fels).
const MOON_ALBEDO: Color = Color(0.62, 0.60, 0.58)
## Fallback-Albedo fuer Planeten ohne verwertbare Katalog-Farbe.
const PLANET_FALLBACK_ALBEDO: Color = Color(0.55, 0.58, 0.62)

## System-ID bis der erste Snapshot eine andere meldet.
const SYSTEM_ID_DEFAULT: String = "sol_alpha"

## Arten, die als massstabsgetreue Koerper gerendert werden.
const RENDERED_KINDS: Array[String] = ["star", "planet", "moon"]

## Aktive Netzwerk-Bridge (NetworkNode) — liefert get_space_objects().
var _network = null
## Weltumgebung (WorldEnvironment) — reserviert (Ambient-Anpassung).
var _environment = null
## Beobachter-Ursprung (absolute Weltkoordinaten, f64 Meter): das
## eigene Schiff aus Snapshot-`origin_m`. (0,0,0) bis der erste
## Snapshot eintrifft.
var _observer := PackedFloat64Array([0.0, 0.0, 0.0])
## True, sobald der erste Snapshot `origin_m` geliefert hat (6.8r):
## Solange der Beobachter unbekannt ist, werden KEINE Koerper gebaut —
## sonst stünde die Sonne (Katalog-Position (0,0,0)) im Szenen-Ursprung,
## also IM Beobachter (Kamera in der Korona-Huelle = weisser Schleier
## ueber dem ganzen Bild; Degradations-Fall ohne Verbindung).
var _observer_ready := false
## Aktive System-ID (Filterkriterium fuer die Katalog-Objekte).
var system_id: String = SYSTEM_ID_DEFAULT
## Gerenderte Koerper: je Eintrag root/spin_node/id/pos_f64.
var _bodies: Array[Dictionary] = []


## Setzt die Netzwerk-Bridge und die Weltumgebung (WorldEnvironment,
## reserviert fuer Ambient-Anpassung).
func setup(network_node, world_environment) -> void:
	_network = network_node
	_environment = world_environment


## Beobachter-Ursprung (absolute Schiffsweltposition, f64) aus dem
## Snapshot-`origin_m` (6.8i). Der erste Aufruf baut die Koerper
## (Lazy-Build — frueher uebernommen von set_camera, das 6.8r entfaellt).
func set_observer_position_f64(pos: PackedFloat64Array) -> void:
	if pos.size() != 3:
		return
	_observer = pos
	_observer_ready = true
	if _bodies.is_empty():
		_build_bodies()


## Aktuellen System-Kontext uebernehmen und bei Bedarf neu aufbauen.
## Ohne Beobachter (kein Snapshot) wird nicht gebaut — siehe
## `_observer_ready`-Doku.
func set_system_context(new_system_id: String) -> void:
	if new_system_id == system_id:
		if _bodies.is_empty() and _observer_ready:
			_build_bodies()
		return
	system_id = new_system_id
	_clear_bodies()
	if _observer_ready:
		_build_bodies()


## Pro Frame (von main.gd aufgerufen): Koerper auf die beobachter-
## relative Position nachziehen (f64-Subtraktion → f32) und Planeten/
## Monde eigenrotieren. Kein Godot-_process-Callback (main.gd steuert
## den Aufruf ueber _update_celestial_bodies, um Doppel-Ausfuehrung
## zu vermeiden).
func update(delta: float) -> void:
	if _bodies.is_empty():
		return
	for entry in _bodies:
		var root: Node3D = entry["root"]
		if not is_instance_valid(root):
			continue
		var projected := _project_body(entry["pos_f64"])
		root.global_position = projected[0]
		var scale_m := float(entry["radius_m"]) * float(projected[1])
		root.scale = Vector3(scale_m, scale_m, scale_m)
		var spin_node: Node3D = entry["spin_node"]
		if spin_node != null:
			spin_node.rotate_y(PLANET_SPIN_RAD_PER_S * delta)


## Beobachter-relativ + Schalen-Kompression: gibt [Szene-Position,
## Scale-Faktor] zurueck. Die Beobachter-Subtraktion rechnet in f64
## (Floating-Origin, Zwei-Ebenen-Regel). Koerper jenseits
## PROXY_SHELL_M rutschen auf die Schale; Faktor = Schale/Distanz
## skaliert den Radius proportional mit, die Winkelgroesse
## (Radius/Distanz) bleibt dabei exakt erhalten.
func _project_body(pos: PackedFloat64Array) -> Array:
	if pos.size() < 3:
		return [Vector3.ZERO, 1.0]
	var dx: float = float(pos[0]) - float(_observer[0])
	var dy: float = float(pos[1]) - float(_observer[1])
	var dz: float = float(pos[2]) - float(_observer[2])
	var dist := sqrt(dx * dx + dy * dy + dz * dz)
	if dist <= PROXY_SHELL_M:
		return [Vector3(dx, dy, dz), 1.0]
	var k: float = PROXY_SHELL_M / dist
	return [Vector3(dx * k, dy * k, dz * k), k]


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


## Erzeugt einen Koerper: Einheitskugel an einem Root-Knoten, dessen
## Scale den wahren Katalog-Radius (× Schalen-Faktor) traegt; optional
## Korona (Stern) und Ringe (Planet) als Kind-Knoten in Radius-
## relativen Einheiten.
func _add_body(so: Dictionary, kind: String, pos: PackedFloat64Array, radius_m: float) -> void:
	if radius_m <= 0.0:
		return
	var root := Node3D.new()
	root.name = str(so.get("id", "body"))
	root.top_level = true
	add_child(root)
	var core := _make_body_sphere(kind, root, so)
	# Korona (nur Stern mit corona_m > 0): additive Huehle um die Scheibe.
	if kind == "star" and float(so.get("corona_m", 0.0)) > 0.0:
		_add_corona(root)
	# Ringe (nur Planet mit has_rings).
	if kind == "planet" and bool(so.get("has_rings", false)):
		_add_rings(root)
	var projected := _project_body(pos)
	root.global_position = projected[0]
	var scale_m := radius_m * float(projected[1])
	root.scale = Vector3(scale_m, scale_m, scale_m)
	_bodies.append({
		"root": root,
		"spin_node": core,
		"id": str(so.get("id", "")),
		"pos_f64": pos,
		"radius_m": radius_m,
	})


## Kern-Mesh + Material je Art; haengt die MeshInstance3D an `parent`
## (Einheitsradius — die Skalierung auf den wahren Radius setzt
## `_add_body`).
func _make_body_sphere(kind: String, parent: Node3D, so: Dictionary) -> MeshInstance3D:
	var mesh := SphereMesh.new()
	mesh.radius = 1.0
	mesh.height = 2.0
	mesh.radial_segments = SPHERE_RADIAL_SEGMENTS
	mesh.rings = SPHERE_RING_SEGMENTS
	var material := StandardMaterial3D.new()
	if kind == "star":
		# HDR-Albedo (> 1) -> Glow (Schwellwert 1,25) blümt den Stern.
		material.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
		material.albedo_color = STAR_ALBEDO
	else:
		# Shaded (DirectionalLight „Sun“): Tag-/Schattenseite der
		# Koerper — die 6.1b-Proxye waren unshaded (reine Dots).
		material.roughness = 1.0
		if kind == "planet":
			var catalog_color: Variant = so.get("color")
			if catalog_color is Color:
				material.albedo_color = catalog_color
			else:
				material.albedo_color = PLANET_FALLBACK_ALBEDO
		else:
			material.albedo_color = MOON_ALBEDO
	var mesh_instance := MeshInstance3D.new()
	mesh_instance.mesh = mesh
	mesh_instance.material_override = material
	mesh_instance.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	parent.add_child(mesh_instance)
	return mesh_instance


## Korona-Huelle um den Stern (additiv; Scale = CORONA_SCALE in Root-
## Radius-Einheiten — die absolute Groesse traegt root.scale).
func _add_corona(parent: Node3D) -> void:
	var mesh := SphereMesh.new()
	mesh.radius = 1.0
	mesh.height = 2.0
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
	mesh_instance.scale = Vector3.ONE * CORONA_SCALE
	parent.add_child(mesh_instance)


## Ring (Torus) um einen Planeten (nur bei has_rings); Einheits-Torus
## in Root-Radius-Einheiten (Aussenradius = RING_SCALE × Planetenradius
## via root.scale).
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
	parent.add_child(mesh_instance)
	mesh_instance.rotation_degrees = Vector3(RING_TILT_DEG, 0.0, 0.0)


## Entfernt alle Koerper-Knoten (bei Systemwechsel).
func _clear_bodies() -> void:
	for entry in _bodies:
		var root: Node3D = entry["root"]
		if is_instance_valid(root):
			root.queue_free()
	_bodies.clear()
