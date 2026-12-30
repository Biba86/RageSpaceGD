extends Node
## Space-Objects-Controller — v0.1.6.49 / Roadmap 6.8t Phase 3b: Verbatim-
## Extrakt aus main.gd (Funktionen `_update_mining_beam`, `_is_asteroid`,
## `_update_aim_overlay`, `_pick_target_at_cursor`, `_ray_sphere`, `_hash01`,
## `_asteroid_radius`, `_asteroid_scale`, `_spawn_asteroid`, `_spawn_wreck`,
## `_sync_asteroids`, `_sync_wrecks`); Koerper byte-identisch — der
## deterministische Hash-Fluss (`_hash01` mit den Offsets 7/13/29 bzw.
## 3/11/29) bleibt unangetastet. Nur die Zugriffe auf main's
## Variablen/Knoten (`mining_beam`, `asteroids_root`, `wrecks_root`,
## `asteroids`, `wrecks`, `ships`, `aim_overlay`, `camera`,
## `followed_ship`, `network`, `_last_snapshot`, `_mining_active`,
## `_mouse_flight_active`, `_aim_reticle`, `own_entity_id`), main's
## Methode `_find_entity_position` und die Konstanten SHIP_PICK_RADIUS,
## WRECK_PICK_RADIUS, ASTEROID_MIN_RADIUS, ASTEROID_MAX_RADIUS sind mit
## `_main.` praefixiert; das Snapshot-Schluessel-Literal "asteroids"
## bleibt unpraefixiert. Weil `_main.`-Ketten fuer den Compiler Variant
## sind, steht bei locked_id, mouse_pos, ray_origin und ray_dir der Typ
## jetzt explizit (`: int`/`: Vector2`/`: Vector3`) statt `:=`. CONTROLS
## wird hier nicht benoetigt (kein Bindungs-/Options-Zugriff in den
## verschobenen Funktionen). Wird in main.gd's `_ready` erzeugt;
## `_process` bleibt der Orchestrator.

## Main-Szene (Context) — ungetypt (main.gd hat keinen class_name;
## Muster wie overview_rmb_selftest.gd, das main ebenfalls ueber eine
## Instanz-Reference ansteuert).
var _main = null

## v0.1.6.61 (Prompt 6.61): Leerraum-Anflug-Distanz in Metern — trifft
## der Doppelklick ins Leere, wird der Cursor-Ray um diese Distanz in
## die Welt verlängert (Anflug-Autopilot; ~50 km).
const ALIGN_FAR_M := 50_000.0


## Setzt den Context (main.gd) — wird nach dem add_child() aufgerufen
## (Projekt-Muster: .new() -> add_child -> setup).
func setup(main_node) -> void:
	_main = main_node



## Bergbau-Strahl: kosmetischer Puls-Zylinder vom eigenen Schiff zum
## abgebauten Asteroiden. Nur wenn aktiv + Ziel ein Asteroid ist; die
## Autoritaet liegt beim Server (start_mining/stop_mining).
func _update_mining_beam() -> void:
	if _main.mining_beam == null:
		return
	var show_beam := false
	if _main._mining_active and _main.followed_ship != null:
		var locked_id: int = _main.network.get_locked_target()
		if locked_id >= 0 and _is_asteroid(locked_id):
			var target_pos = _main._find_entity_position(locked_id)
			if target_pos != null:
				_main.mining_beam.update_beam(_main.followed_ship.global_position, target_pos, true)
				show_beam = true
	if not show_beam:
		_main.mining_beam.update_beam(Vector3.ZERO, Vector3.ZERO, false)


## true, wenn `entity_id` ein Asteroid aus dem letzten Snapshot ist
## (Bergbau nur auf Asteroiden; der Server prueft das autoritativ).
func _is_asteroid(entity_id: int) -> bool:
	for entry in _main._last_snapshot.get("asteroids", []):
		if int(entry.get("entity_id", -1)) == entity_id:
			return true
	return false


## Ziel-Overlay pro Frame speisen: Maus-Flug-Reticle, Flugrichtungs-
## Vektor (wohin das Schiff fliegt) und Ziel-Backen um den Lock.
func _update_aim_overlay() -> void:
	if _main.aim_overlay == null:
		return
	_main.aim_overlay.aim_active = _main._mouse_flight_active
	_main.aim_overlay.reticle_pos = _main._aim_reticle
	# Flugrichtungs-Vektor: nur bei nennenswertem Tempo sichtbar.
	var show_flight := false
	if _main.followed_ship != null:
		var velocity: Vector3 = _main.followed_ship.velocity
		if velocity.length() > 0.5:
			var ship_screen: Vector2 = _main.camera.unproject_position(_main.followed_ship.global_position)
			var ahead_screen: Vector2 = _main.camera.unproject_position(
				_main.followed_ship.global_position + velocity.normalized() * 60.0)
			_main.aim_overlay.flight_dir_start = ship_screen
			_main.aim_overlay.flight_dir_end = ahead_screen
			show_flight = true
	_main.aim_overlay.flight_dir_visible = show_flight
	# Ziel-Backen um das gesperrte Ziel (Schiff/Asteroid/Wrack).
	var locked_id: int = _main.network.get_locked_target()
	_main.aim_overlay.target_locked = false
	if locked_id >= 0:
		var target_pos = _main._find_entity_position(locked_id)
		if target_pos != null:
			_main.aim_overlay.target_screen_pos = _main.camera.unproject_position(target_pos)
			_main.aim_overlay.target_locked = true
	_main.aim_overlay.queue_redraw()


## Linksklick-Targeting: Raycast von der Kamera durch die Cursor-
## Position; pickt das naechste Schiff / einen Asteroiden / ein Wrack
## (Kugel-Intersection — die Visuals haben keine Collision-Shapes).
## v0.1.6.61 (Prompt 6.61): Pick-Kern ist nach `_pick_entity_at_cursor`
## ausgelagert (Wiederverwendung durch den Doppelklick-Anflug).
func _pick_target_at_cursor() -> void:
	if not _main.network.is_server_connected():
		return
	var hit := _pick_entity_at_cursor()
	if hit.is_empty():
		print("RageSpace: Kein Ziel unter dem Cursor.")
		return
	var best_id: int = hit["id"]
	if _main.network.lock_target(best_id):
		print("RageSpace: Ziel per Klick gesperrt: entity_id=%d." % best_id)
	else:
		push_warning("RageSpace: Ziel-Lock fehlgeschlagen (entity_id=%d)." % best_id)


## v0.1.6.61 (Prompt 6.61): Gemeinsamer Pick-Kern — Raycast von der
## Kamera durch die Cursor-Position gegen Schiff/Asteroid/Wrack.
## Liefert ein Dictionary `{ "kind": "ship"/"asteroid"/"wreck", "id":
## int, "dist": float, "position": Vector3 (client-lokal), "ray_origin":
## Vector3, "ray_dir": Vector3 }` oder ein leeres Dictionary, wenn keine
## Verbindung besteht oder nichts unter dem Cursor ist.
func _pick_entity_at_cursor() -> Dictionary:
	if not _main.network.is_server_connected():
		return {}
	var mouse_pos: Vector2 = _main.get_viewport().get_mouse_position()
	var ray_origin: Vector3 = _main.camera.project_ray_origin(mouse_pos)
	var ray_dir: Vector3 = _main.camera.project_ray_normal(mouse_pos)
	var best_id := -1
	var best_dist := INF
	var best_kind := ""
	var best_pos := Vector3.ZERO
	for entity_id in _main.ships:
		var ship_node = _main.ships[entity_id]
		if ship_node == null or not is_instance_valid(ship_node) or entity_id == _main.own_entity_id:
			continue
		var hit := _ray_sphere(ray_origin, ray_dir, ship_node.global_position, _main.SHIP_PICK_RADIUS)
		if hit >= 0.0 and hit < best_dist:
			best_dist = hit
			best_id = entity_id
			best_kind = "ship"
			best_pos = ship_node.global_position
	for entity_id in _main.asteroids:
		var ast = _main.asteroids[entity_id]
		if ast == null or not is_instance_valid(ast):
			continue
		var hit := _ray_sphere(ray_origin, ray_dir, ast.global_position, _asteroid_radius(entity_id))
		if hit >= 0.0 and hit < best_dist:
			best_dist = hit
			best_id = entity_id
			best_kind = "asteroid"
			best_pos = ast.global_position
	for entity_id in _main.wrecks:
		var wr = _main.wrecks[entity_id]
		if wr == null or not is_instance_valid(wr):
			continue
		var hit := _ray_sphere(ray_origin, ray_dir, wr.global_position, _main.WRECK_PICK_RADIUS)
		if hit >= 0.0 and hit < best_dist:
			best_dist = hit
			best_id = entity_id
			best_kind = "wreck"
			best_pos = wr.global_position
	if best_id < 0:
		return {}
	return {
		"kind": best_kind,
		"id": best_id,
		"dist": best_dist,
		"position": best_pos,
		"ray_origin": ray_origin,
		"ray_dir": ray_dir,
	}


## v0.1.6.61 (Prompt 6.61): Doppelklick in der Weltraum-Szene —
## serverautoritativer Anflug-Autopilot (v0.1.6.60; User-Wunsch
## „NICHT SPRINGEN!“): Treffer auf ein Schiff → Anflug per Entity-ID
## (der Server kennt die aktuelle Position und folgt dem fliegenden
## Ziel); Treffer auf Asteroid/Wrack → Anflug auf die absolute Welt-
## Position (statische Objekte ohne Server-Physik); Leerraum → Anflug
## entlang des Cursor-Rays (eigener Standort aus Snapshot-`origin_m` +
## `ray_dir * ALIGN_FAR_M`). Wire: `TargetRef::Entity` bzw. NEU
## `TargetRef::Position` (f64-Meter, Prompt 6.61).
func _on_space_double_click() -> void:
	if not _main.network.is_server_connected():
		return
	# Absolute Weltkoordinaten: Floating-Origin-Ursprung des letzten
	# Snapshots (`origin_m` = eigene absolute Schiff-Position, f64).
	var origin_m: PackedFloat64Array = _main._last_snapshot.get("origin_m", PackedFloat64Array())
	if origin_m.size() < 3:
		return
	var ox: float = origin_m[0]
	var oy: float = origin_m[1]
	var oz: float = origin_m[2]
	var hit := _pick_entity_at_cursor()
	if hit.is_empty():
		# Leerraum: Cursor-Ray um ALIGN_FAR_M in die Welt verlängern.
		var ray_dir: Vector3 = _main.camera.project_ray_normal(
			_main.get_viewport().get_mouse_position())
		if _main.network.align_to_position(
				ox + ray_dir.x * ALIGN_FAR_M,
				oy + ray_dir.y * ALIGN_FAR_M,
				oz + ray_dir.z * ALIGN_FAR_M):
			print("RageSpace: Anflug auf Leerraum-Position gestartet.")
		return
	if str(hit["kind"]) == "ship":
		var entity_id: int = hit["id"]
		if _main.network.align_to_target(entity_id, true):
			print("RageSpace: Anflug auf Schiff entity_id=%d gestartet." % entity_id)
		return
	# Asteroid/Wrack (statisch): absolute Welt-Position des Visuals.
	var pos: Vector3 = hit["position"]
	if _main.network.align_to_position(ox + pos.x, oy + pos.y, oz + pos.z):
		print("RageSpace: Anflug auf %s entity_id=%d gestartet." % [str(hit["kind"]), hit["id"]])


## Ray-Kugel-Intersection (`ray_dir` normiert): gibt die Distanz zum
## ersten Treffer zurueck, -1 wenn kein Treffer vor dem Ursprung.
func _ray_sphere(ray_origin: Vector3, ray_dir: Vector3, center: Vector3, radius: float) -> float:
	var oc := ray_origin - center
	var half_b := oc.dot(ray_dir)
	var c := oc.length_squared() - radius * radius
	var disc := half_b * half_b - c
	if disc < 0.0:
		return -1.0
	var sq := sqrt(disc)
	var t := -half_b - sq
	if t < 0.0:
		t = -half_b + sq
	if t < 0.0:
		return -1.0
	return t


## Deterministischer Pseudo-Zufall (0..1) aus einer entity_id — fuer
## stabile Asteroiden-Groessen/Form ohne Snapshot-Radius (reine Kosmetik).
func _hash01(entity_id: int) -> float:
	var x := entity_id * 1103515245 + 12345
	x = posmod(x, 2147483647)
	return float(x % 10000) / 10000.0


## Asteroiden-Radius in Metern (deterministisch aus der entity_id).
func _asteroid_radius(entity_id: int) -> float:
	return lerpf(_main.ASTEROID_MIN_RADIUS, _main.ASTEROID_MAX_RADIUS, _hash01(entity_id))


## Asteroiden-Skalvektor: Radius * deterministische Form-Streuung *
## HP-Verhaeltnis (schrumpft sichtbar, waehrend der Asteroid abgebaut wird).
func _asteroid_scale(entity_id: int, hp_ratio: float) -> Vector3:
	var radius := _asteroid_radius(entity_id)
	return Vector3(
		radius * lerpf(0.75, 1.25, _hash01(entity_id + 7)),
		radius * lerpf(0.75, 1.25, _hash01(entity_id + 13)),
		radius * lerpf(0.75, 1.25, _hash01(entity_id + 29))
	) * hp_ratio


## Spawnet ein Asteroiden-Visual (facettierter, unregelmassiger
## Grauellipsoid) unter $Asteroids; `hp_ratio` skaliert die Groesse.
func _spawn_asteroid(entity_id: int, pos: Vector3, hp_ratio: float) -> void:
	var mesh := SphereMesh.new()
	mesh.radius = 1.0
	mesh.height = 2.0
	mesh.radial_segments = 8
	mesh.rings = 6
	var mat := StandardMaterial3D.new()
	mat.albedo_color = Color(0.46, 0.43, 0.39)
	mat.roughness = 1.0
	var mi := MeshInstance3D.new()
	mi.mesh = mesh
	mi.material_override = mat
	mi.scale = _asteroid_scale(entity_id, hp_ratio)
	_main.asteroids_root.add_child(mi)
	mi.global_position = pos
	_main.asteroids[entity_id] = mi


## Spawnet ein Wrack-Visual (dunkler, metallischer Klotz, deterministisch
## tumblende Rotation) unter $Wrecks.
func _spawn_wreck(entity_id: int, pos: Vector3) -> void:
	var mesh := BoxMesh.new()
	mesh.size = Vector3(3.0, 2.0, 5.0)
	var mat := StandardMaterial3D.new()
	mat.albedo_color = Color(0.30, 0.30, 0.33)
	mat.roughness = 0.85
	mat.metallic = 0.4
	var mi := MeshInstance3D.new()
	mi.mesh = mesh
	mi.material_override = mat
	mi.rotation = Vector3(
		_hash01(entity_id + 3) * TAU,
		_hash01(entity_id + 11) * TAU,
		_hash01(entity_id + 29) * TAU)
	_main.wrecks_root.add_child(mi)
	mi.global_position = pos
	_main.wrecks[entity_id] = mi


## Spiegelt die Asteroiden-Liste des Snapshots (Spawn/Move/Despawn).
## versaesselt/abgebaute Asteroiden (nicht mehr im Snapshot) verschwinden.
func _sync_asteroids(list: Array) -> void:
	var seen := {}
	for entry in list:
		var entity_id := int(entry.get("entity_id", -1))
		if entity_id < 0:
			continue
		var pos: Vector3 = entry.get("position", Vector3.ZERO)
		var hp_ratio := 1.0
		var max_hp := float(entry.get("max_hp", 0.0))
		if max_hp > 0.0:
			hp_ratio = clampf(float(entry.get("hp", 0.0)) / max_hp, 0.2, 1.0)
		if _main.asteroids.has(entity_id):
			var node = _main.asteroids[entity_id]
			node.global_position = pos
			node.scale = _asteroid_scale(entity_id, hp_ratio)
		else:
			_spawn_asteroid(entity_id, pos, hp_ratio)
		seen[entity_id] = true
	for entity_id in _main.asteroids.keys():
		if not seen.has(entity_id):
			_main.asteroids[entity_id].queue_free()
			_main.asteroids.erase(entity_id)


## Spiegelt die Wrack-Liste des Snapshots (Spawn/Move/Despawn).
func _sync_wrecks(list: Array) -> void:
	var seen := {}
	for entry in list:
		var entity_id := int(entry.get("entity_id", -1))
		if entity_id < 0:
			continue
		var pos: Vector3 = entry.get("position", Vector3.ZERO)
		if _main.wrecks.has(entity_id):
			_main.wrecks[entity_id].global_position = pos
		else:
			_spawn_wreck(entity_id, pos)
		seen[entity_id] = true
	for entity_id in _main.wrecks.keys():
		if not seen.has(entity_id):
			_main.wrecks[entity_id].queue_free()
			_main.wrecks.erase(entity_id)
