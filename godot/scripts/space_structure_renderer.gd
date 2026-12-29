extends Node3D
## Renderer fuer lokale Struktur-Weltobjekte (Roadmap Prompt 6.1c,
## v0.1.6.5).
##
## ## Idee
## Koppelt die Katalog-SpaceObjects der lokalen Arten (station,
## stargate, beacon) und die Asteroidenguertel an ihre
## position_m_f64. Die Meshes kommen prozedural aus
## scripts/procedural_structures.gd (PBR-Platzhalter) oder aus
## registrierten Asset-Ueberschreibungen. Die API spiegelt
## celestial_renderer.gd: setup() / set_system_context() / update() -
## main.gd steuert den Aufruf ueber _process (kein Godot-_process-
## Callback in diesem Skript).
##
## ## Beobachter-Mathematik (f64 -> f32, explizite Floating-Origin-
## Transformation)
## v0.1.6.46 (Roadmap 6.8r): Alle Positionen werden relativ zum
## Beobachter = absolute Schiffsweltposition (f64) aus dem Snapshot-
## `origin_m` (6.8i) gerechnet: Katalog-Koordinate minus Beobachter in
## f64, danach Konvertierung nach f32 (Godot-Nodes sind f32). Der
## fruehere Anker = „erste Station des Systems“ (6.1c) fiel damit weg:
## er legte die Heim-Station auf lokal (0,0,0) — dokumentiertes
## Artefakt, das der Nutzer als „Testobjekt am Schiff“ meldete. Die
## Station steht jetzt an ihrer echten Position (z. B. ~3 km vor dem
## Spawn) und zieht beim Flug parallaxenrichtig vorbei; main.gd
## speist `origin_m` pro Snapshot per `set_observer_position_f64()`.
## Der Ankerbegriff bleibt nur noch als Skip-Regel fuer Guertel
## bestehen (Zentrum <= LOCAL_STRUCTURE_RADIUS_M um die Heim-Station).

## ## Guertel (MultiMeshInstance3D)
## Pro Guertel eine MultiMeshInstance3D mit einem gemeinsamen
## Low-Poly-SphereMesh (radial_segments 7, rings 4 - Asteroiden sind
## winzige Kosmetik-Objekte). Die Instanz-Anzahl kommt aus
## asteroid_count, geklemmt auf [12, 64] (Safety-Net; die Katalogwerte
## 18/28/22 liegen innerhalb). Die Streuung ist id-gesetzt
## (deterministisch, reproduzierbar in den Headless-Tests). Guertel
## deren Zentrum <= LOCAL_STRUCTURE_RADIUS_M um den Anker liegen,
## werden uebersprungen (Doppelung mit Zone-Asteroiden; auf sol_alpha
## ein No-op). Godot-4.8-Haertung: MultiMeshInstance3D hat KEIN
## `mesh`-Property - das Mesh gehoert in die MultiMesh-Ressource, das
## Material kommt ueber material_override (analog starfield.gd).
##
## ## Key-Schema (Stabilitaetsvertrag, space_bridge.rs)
## Konsumiert: id, system_id, kind (String), position_m_f64
## (PackedFloat64Array), radius_m (f64); AsteroidBelt zusaetzlich
## asteroid_count (i64).
##
## Kein `class_name`: Global-Class-Cache bleibt unveraendert
## (Headless-Tests ohne Re-Import). Godot-4.8-Haertung: add_child()
## VOR dem Setzen von global_position.

const PROCEDURAL_STRUCTURES: GDScript = preload("res://scripts/procedural_structures.gd")

## Arten, die aus dem Katalog als Struktur gerendert werden.
## tradelane_ring ist kein Katalog-Kind (nur Asset-Override /
## Selbst-Test - siehe procedural_structures.gd).
const RENDERED_KINDS: Array[String] = ["station", "stargate", "beacon"]

## Art-Name der Asteroidenguertel im Katalog (Bridge-Key `kind`).
const BELT_KIND: String = "asteroid_belt"

## System-ID bis der erste Snapshot eine andere meldet.
const SYSTEM_ID_DEFAULT: String = "sol_alpha"

## Guertel-Instanz-Klemme (Safety-Net fuer zukuenftige/defekte
## Kataloge; die aktuellen Werte 18/28/22 bleiben innerhalb).
const BELT_MIN_INSTANCES: int = 12
const BELT_MAX_INSTANCES: int = 64

## Fallback-Guertelradius (m), falls radius_m fehlt oder 0 ist.
const BELT_FALLBACK_RADIUS_M: float = 20000.0

## Low-Poly-Asteroiden-Mesh (Tessellation - Kosmetik, kein Close-up).
const BELT_SPHERE_RADIAL_SEGMENTS: int = 7
const BELT_SPHERE_RINGS: int = 4

## Asteroiden-Groesse (m) + Ring-Streuung (Anteile des Guertel-
## Radius): Streuung des Ringhalbmessers + y-Jitter.
const BELT_ASTEROID_SIZE_MIN: float = 20.0
const BELT_ASTEROID_SIZE_MAX: float = 80.0
const BELT_RING_THICKNESS: float = 0.15
const BELT_RING_Y_JITTER: float = 0.06

## Guertel-Material (PBR: dunkler, matter Gesteins-Fels).
const BELT_ALBEDO: Color = Color(0.42, 0.40, 0.38)
const BELT_METALLIC: float = 0.08
const BELT_ROUGHNESS: float = 0.92

## Puls-Kurve: energy = base * (PULSE_FLOOR + (1 - PULSE_FLOOR) *
## sin(2*PI*hz*t)) - sanftes Atmen, nie aus.
const PULSE_FLOOR: float = 0.6

## Aktive Netzwerk-Bridge (NetworkNode) - liefert get_space_objects().
var _network = null
## Weltumgebung/Wurzel (reserviert fuer Prompt 6.4a: Floating Origin).
var _world_root = null
## Aktive System-ID (Filterkriterium fuer die Katalog-Objekte).
var system_id: String = SYSTEM_ID_DEFAULT
## Gerenderte Strukturen: je Eintrag root/id/pos_f64 (Katalog-
## Position in f64 fuer das beobachter-relative Nachziehen in update).
var _structures: Array[Dictionary] = []
## Gerenderte Guertel: je Eintrag node/id/pos_f64.
var _belts: Array[Dictionary] = []
## Beobachter-Ursprung (absolute Weltkoordinaten, f64 Meter): das
## eigene Schiff aus Snapshot-`origin_m` (6.8r). (0,0,0) bis der erste
## Snapshot eintrifft — dann stehen die Objekte bei ihren absoluten
## Katalog-Positionen (hinter der Fernebene; der erste Snapshot
## rueckt sie zurecht).
var _observer := PackedFloat64Array([0.0, 0.0, 0.0])
## Geteilter Asteroiden-Mesh + Material (eine Ressource fuer alle
## Guertel; die individuelle Groesse steckt pro Instanz in der
## Basis-Skalierung des MultiMesh).
var _belt_mesh: SphereMesh = null
var _belt_material: StandardMaterial3D = null
## Puls-Zeitgeber (s) fuer update().
var _pulse_time: float = 0.0


## Setzt die Netzwerk-Bridge (+ Weltumgebung, reserviert fuer 6.4a),
## fuehrt den Selbst-Test aus und baut den ersten Stand.
func setup(network_node, world_root) -> void:
	_network = network_node
	_world_root = world_root
	_self_test()
	_build_all()


## Selbst-Test (Spawn-Stichprobe, ROADMAP 6.1c Auto-Check): baut alle
## vier prozeduralen Arten - inklusive tradelane_ring, den der Katalog
## nicht liefert - und prueft Root, Mesh-Kinder und Puls-Metas. Die
## Proben werden sofort wieder freigegeben (free, nicht im Tree).
func _self_test() -> void:
	var failures: Array[String] = []
	for kind in ["station", "stargate", "tradelane_ring", "beacon"]:
		var root: Node3D = PROCEDURAL_STRUCTURES.build(kind)
		if root == null:
			failures.append("%s: build() lieferte null" % kind)
			continue
		var mesh_children := 0
		for child in root.get_children():
			if child is MeshInstance3D:
				mesh_children += 1
		if mesh_children == 0:
			failures.append("%s: keine MeshInstance3D-Kinder" % kind)
		if not root.has_meta("pulse_nodes"):
			failures.append("%s: keine pulse_nodes-Meta" % kind)
		root.free()
	if failures.is_empty():
		print("SpaceStructureRenderer: Selbst-Test OK - 4/4 Arten gebaut (station, stargate, tradelane_ring, beacon).")
	else:
		push_warning("SpaceStructureRenderer: Selbst-Test fehlgeschlagen: %s" % failures)


## Aktuellen System-Kontext uebernehmen; bei Systemwechsel neu bauen.
## Solange der Katalog (noch) leer ist, wird bei jedem Aufruf erneut
## versucht zu bauen - der erste Snapshot kommt nach dem Katalog-Laden.
func set_system_context(new_system_id: String) -> void:
	if new_system_id != system_id:
		system_id = new_system_id
		_clear_all()
		_build_all()
		return
	if _structures.is_empty() and _belts.is_empty():
		_build_all()


## Beobachter-Ursprung (absolute Schiffsweltposition, f64) aus dem
## Snapshot-`origin_m` (6.8i/6.8r). Die Positionen werden pro Frame in
## `update()` nachgezogen (der Beobachter aendert sich bei jedem
## Snapshot; ~10 Knoten sind trivial).
func set_observer_position_f64(pos: PackedFloat64Array) -> void:
	if pos.size() == 3:
		_observer = pos


## Pro Frame (von main.gd aufgerufen): Strukturen/Guertel auf die
## aktuelle Beobachter-Position nachziehen + Puls-Animation der
## emittierenden Struktur-Nodes (Metas aus procedural_structures.gd).
## Kein Godot-_process-Callback (main.gd steuert den Aufruf, analog
## celestial_renderer.gd).
func update(delta: float) -> void:
	_pulse_time += delta
	for entry in _structures:
		var root: Node3D = entry["root"]
		if not is_instance_valid(root):
			continue
		root.global_position = _to_local(entry["pos_f64"], _observer)
		if not root.has_meta("pulse_nodes"):
			continue
		var hz := float(root.get_meta("pulse_hz"))
		var base_energy := float(root.get_meta("pulse_base_energy"))
		var energy := base_energy * (PULSE_FLOOR + (1.0 - PULSE_FLOOR) * sin(TAU * hz * _pulse_time))
		var nodes: Array = root.get_meta("pulse_nodes")
		for node in nodes:
			if not is_instance_valid(node):
				continue
			var instance := node as MeshInstance3D
			if instance == null or instance.material_override == null:
				continue
			var material := instance.material_override as StandardMaterial3D
			if material != null:
				material.emission_energy_multiplier = energy
	# Guertel: MultiMesh-Knoten auf die aktuelle Beobachter-Position
	# (die Streuung der Einzel-Asteroiden haengt am Knoten und zieht
	# mit).
	for entry in _belts:
		var node: Node3D = entry["node"]
		if not is_instance_valid(node):
			continue
		node.global_position = _to_local(entry["pos_f64"], _observer)


## Baut alle Strukturen + Guertel des aktuellen Systems aus dem
## Katalog. Der Anker (f64 = Position der ersten `station`) dient nur
## noch der Guertel-Skip-Regel; die Platzierung selbst ist
## beobachter-relativ (6.8r).
func _build_all() -> void:
	if _network == null:
		return
	if not _network.has_method("get_space_objects"):
		return
	var space_objects: Array = _network.get_space_objects()
	if space_objects.is_empty():
		return
	var anchor := _find_anchor(space_objects)
	for so in space_objects:
		var so_system: String = str(so.get("system_id", ""))
		if so_system != system_id:
			continue
		var kind: String = str(so.get("kind", ""))
		if RENDERED_KINDS.has(kind):
			_add_structure(so, kind)
		elif kind == BELT_KIND:
			_add_belt(so, anchor)


## Heim-Anker (f64): Position der ersten `station` des aktiven
## Systems (katalogweit deterministische Reihenfolge); Fallback
## (0,0,0), falls das System keine Station hat. Seit 6.8r nur noch
## Skip-Referenz fuer Guertel (Platzierung = Beobachter-relativ).
func _find_anchor(space_objects: Array) -> PackedFloat64Array:
	for so in space_objects:
		if str(so.get("system_id", "")) != system_id:
			continue
		if str(so.get("kind", "")) != "station":
			continue
		var pos := _position_f64(so)
		if pos.size() >= 3:
			return pos
		break
	return PackedFloat64Array([0.0, 0.0, 0.0])


## position_m_f64 des Objekts (leer, falls der Key fehlt/defekt ist -
## Defensive gegen Katalog-Drift, analog celestial_renderer.gd aber
## mit explizitem Guard statt typisierter Direkt-Konvertierung).
func _position_f64(so: Dictionary) -> PackedFloat64Array:
	var raw: Variant = so.get("position_m_f64")
	if raw is PackedFloat64Array:
		return raw
	return PackedFloat64Array()


## Lokale f32-Position: f64-Koordinate minus f64-Ursprung (explizite
## Floating-Origin-Transformation; seit 6.8r ist der Ursprung der
## Beobachter/`_observer`), danach Konvertierung nach f32
## (Godot-Nodes sind f32; die Subtraktion in f64 vermeidet
## Kanten-Loss bei den 1e10-1e11-m-Katalogwerten).
func _to_local(position_m_f64: PackedFloat64Array, origin: PackedFloat64Array) -> Vector3:
	if position_m_f64.size() < 3:
		return Vector3.ZERO
	var dx: float = float(position_m_f64[0]) - float(origin[0])
	var dy: float = float(position_m_f64[1]) - float(origin[1])
	var dz: float = float(position_m_f64[2]) - float(origin[2])
	return Vector3(dx, dy, dz)


## Eine Struktur (Mesh aus procedural_structures.gd) an ihrer
## beobachter-relativen Position platzieren (6.8r). add_child() VOR
## global_position (Godot 4.8).
func _add_structure(so: Dictionary, kind: String) -> void:
	var pos := _position_f64(so)
	if pos.size() < 3:
		return
	var root: Node3D = PROCEDURAL_STRUCTURES.build(kind)
	if root == null:
		return
	root.name = str(so.get("id", kind))
	var local_position := _to_local(pos, _observer)
	add_child(root)
	root.global_position = local_position
	_structures.append({"root": root, "id": str(so.get("id", "")), "pos_f64": pos})


## Ein Guertel als MultiMeshInstance3D: deterministische Streuung
## (id-Seed) von `asteroid_count` (geklemmt auf 12..64) Low-Poly-
## Asteroiden auf einen Ring vom Katalog-Radius um die lokale Mitte.
## Skip-Regel: Guertel mit Zentrum <= LOCAL_STRUCTURE_RADIUS_M um den
## Heim-Anker werden uebersprungen (Doppelung mit Zone-Asteroiden;
## auf sol_alpha ein No-op).
func _add_belt(so: Dictionary, anchor: PackedFloat64Array) -> void:
	var pos := _position_f64(so)
	if pos.size() < 3:
		return
	# Skip-Regel: Distanz Guertel-Zentrum <-> Anker in f64.
	var dx: float = float(pos[0]) - float(anchor[0])
	var dy: float = float(pos[1]) - float(anchor[1])
	var dz: float = float(pos[2]) - float(anchor[2])
	var distance_to_anchor := sqrt(dx * dx + dy * dy + dz * dz)
	if distance_to_anchor <= PROCEDURAL_STRUCTURES.LOCAL_STRUCTURE_RADIUS_M:
		return
	var count := clampi(int(so.get("asteroid_count", 0)), BELT_MIN_INSTANCES, BELT_MAX_INSTANCES)
	var radius_m := maxf(float(so.get("radius_m", 0.0)), BELT_FALLBACK_RADIUS_M)
	var local_center := _to_local(pos, _observer)
	var multi_mesh := MultiMesh.new()
	multi_mesh.transform_format = MultiMesh.TRANSFORM_3D
	multi_mesh.mesh = _shared_belt_mesh()
	multi_mesh.instance_count = count
	var rng := RandomNumberGenerator.new()
	rng.seed = absi(str(so.get("id", "belt")).hash())
	for index in count:
		var angle := rng.randf_range(0.0, TAU)
		var ring_radius: float = radius_m * rng.randf_range(1.0 - BELT_RING_THICKNESS, 1.0 + BELT_RING_THICKNESS)
		var y_offset: float = rng.randf_range(-radius_m * BELT_RING_Y_JITTER, radius_m * BELT_RING_Y_JITTER)
		var size := rng.randf_range(BELT_ASTEROID_SIZE_MIN, BELT_ASTEROID_SIZE_MAX)
		var basis := Basis(Vector3(size, 0.0, 0.0), Vector3(0.0, size, 0.0), Vector3(0.0, 0.0, size))
		var offset := Vector3(cos(angle) * ring_radius, y_offset, sin(angle) * ring_radius)
		multi_mesh.set_instance_transform(index, Transform3D(basis, offset))
	var node := MultiMeshInstance3D.new()
	node.name = str(so.get("id", "belt")) + "_belt"
	node.multimesh = multi_mesh
	node.material_override = _shared_belt_material()
	node.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	add_child(node)
	node.global_position = local_center
	_belts.append({"node": node, "id": str(so.get("id", "")), "pos_f64": pos})


## Geteilter Low-Poly-Asteroiden-Mesh (eine Ressource fuer alle
## Guertel; die individuelle Groesse steckt pro Instanz in der
## Basis-Skalierung des MultiMesh - analog starfield.gd).
func _shared_belt_mesh() -> SphereMesh:
	if _belt_mesh == null:
		_belt_mesh = SphereMesh.new()
		_belt_mesh.radial_segments = BELT_SPHERE_RADIAL_SEGMENTS
		_belt_mesh.rings = BELT_SPHERE_RINGS
	return _belt_mesh


## Geteiltes Guertel-Material (PBR: dunkler, matter Gesteins-Fels).
func _shared_belt_material() -> StandardMaterial3D:
	if _belt_material == null:
		_belt_material = StandardMaterial3D.new()
		_belt_material.albedo_color = BELT_ALBEDO
		_belt_material.metallic = BELT_METALLIC
		_belt_material.roughness = BELT_ROUGHNESS
	return _belt_material


## Entfernt alle Struktur- und Guertel-Knoten (bei Systemwechsel).
func _clear_all() -> void:
	for entry in _structures:
		var root: Node3D = entry["root"]
		if is_instance_valid(root):
			root.queue_free()
	_structures.clear()
	for entry in _belts:
		var node: Node3D = entry["node"]
		if is_instance_valid(node):
			node.queue_free()
	_belts.clear()