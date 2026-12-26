extends RefCounted
## Prozedurale PBR-Platzhalter fuer lokale Struktur-Weltobjekte
## (Roadmap Prompt 6.1c, v0.1.6.5).
##
## ## Idee
## Die vier lokalen Struktur-Arten (station, stargate, tradelane_ring,
## beacon) erhalten hier Platzhalter-Meshes aus Godot-Primitiven
## (Zylinder, Box, Kugel, Torus) mit PBR-Materialien (Albedo /
## Metallic / Roughness). Echte Assets lassen sich austauschbar
## registrieren (register_asset_override); ohne Registrierung (oder
## bei nicht-ladbarem Pfad) gilt der prozedurale Fallback. Das Skript
## ist ein reiner Logik-Singleton (static var / static func, per
## preload gebunden - Muster wie controls_config.gd / locales.gd).
##
## ## Puls-Metas (Animation ueber den Renderer)
## Builder markieren emittierende Nodes am Root mit den Metas
## pulse_nodes (Array[MeshInstance3D]), pulse_hz (float) und
## pulse_base_energy (float). Der Renderer moduliert in update(delta)
## emission_energy_multiplier = base * (0.6 + 0.4 * sin(2*PI*hz*t)).
##
## ## HDR-Emission und Glow
## Die Emissionsfarben haben Komponenten ueber 1 (HDR) und liegen
## damit ueber dem Glow-Schwellwert (glow_hdr_threshold > 1.2,
## ACES-Tonemapping in space_environment.gd) - sie bloomt sichtbar.
##
## Kein `class_name`: Global-Class-Cache bleibt unveraendert
## (Headless-Tests ohne Re-Import). Kommentare in transliteriertem
## Deutsch (ue/oe/ae), analog celestial_renderer.gd.

## Lokaler Struktur-Radius (m, f64): Asteroidenguertel, deren Zentrum
## innerhalb dieses Radius um den Heim-Anker liegt, werden vom
## Guertel-Renderer uebersprungen (sonst Doppelung mit den
## Zone-Asteroiden der Startzone). Auf sol_alpha ein No-op (naechster
## Guertel ~36 500 km entfernt); die Regel bleibt fuer Robustheit
## zukuenftiger Kataloge bestehen.
const LOCAL_STRUCTURE_RADIUS_M: float = 150000.0

## Rumpf-Material (PBR-Platzhalter): helles, gebuerstetes Metall.
const HULL_ALBEDO: Color = Color(0.60, 0.62, 0.66)
const HULL_METALLIC: float = 0.75
const HULL_ROUGHNESS: float = 0.38

## Dunkel-Material (Solarpaneele, Gerippe, Guertel-Stuetzen).
const DARK_ALBEDO: Color = Color(0.30, 0.31, 0.34)
const DARK_METALLIC: float = 0.85
const DARK_ROUGHNESS: float = 0.45

## HDR-Emissionsfarben (Komponenten > 1 - ueber dem Glow-Threshold).
const STATION_LIGHT_COLOR: Color = Color(1.30, 1.05, 0.55)
const STARGATE_ENERGY_COLOR: Color = Color(0.35, 0.75, 1.40)
const TRADLANE_NAV_COLOR: Color = Color(0.30, 1.30, 0.70)
const BEACON_LIGHT_COLOR: Color = Color(1.50, 0.85, 0.25)

## Puls-Parameter je Art: Frequenz (Hz) und Basis-Energie des
## Emissions-Energie-Multiplikators.
const STATION_PULSE_HZ: float = 0.5
const STATION_PULSE_ENERGY: float = 1.6
const STARGATE_PULSE_HZ: float = 0.8
const STARGATE_PULSE_ENERGY: float = 2.2
const TRADLANE_PULSE_HZ: float = 1.2
const TRADLANE_PULSE_ENERGY: float = 2.0
const BEACON_PULSE_HZ: float = 2.0
const BEACON_PULSE_ENERGY: float = 2.6

## Asset-Registry: kind -> Pfad zu einer PackedScene (leer =
## prozeduraler Fallback).
static var _asset_registry: Dictionary = {}


## Registriert eine Asset-Ueberschreibung fuer `kind` (Pfad zu einer
## PackedScene). build() versucht zuerst dieses Asset und faellt bei
## nicht-ladbarem Pfad auf den prozeduralen Builder zurueck.
static func register_asset_override(kind: String, scene_path: String) -> void:
	_asset_registry[kind] = scene_path


## Entfernt die Asset-Ueberschreibung fuer `kind` wieder (zurueck zum
## prozeduralen Fallback).
static func clear_asset_override(kind: String) -> void:
	_asset_registry.erase(kind)


## Baut die Struktur der Art `kind` als Node3D-Root (prozedural oder
## aus der Asset-Registry). Unbekannte Arten liefern null +
## push_warning (kein Crash - Kosmetik darf das Spiel nicht kippen).
static func build(kind: String) -> Node3D:
	var override_path := str(_asset_registry.get(kind, ""))
	if override_path != "":
		if ResourceLoader.exists(override_path):
			var packed: Resource = ResourceLoader.load(override_path)
			if packed is PackedScene:
				var instance: Node = (packed as PackedScene).instantiate()
				if instance is Node3D:
					return instance as Node3D
		push_warning("ProceduralStructures: Asset-Override fuer '%s' nicht ladbar (%s) - prozeduraler Fallback." % [kind, override_path])
	match kind:
		"station":
			return _build_station()
		"stargate":
			return _build_stargate()
		"tradelane_ring":
			return _build_tradelane_ring()
		"beacon":
			return _build_beacon()
	push_warning("ProceduralStructures: Unbekannter Struktur-Typ '%s' - kein Mesh erzeugt." % kind)
	return null


## PBR-Material fuer Platzhalter-Rumpfe (Albedo / Metallic /
## Roughness - keine Texturen, bewusste Platzhalter-Qualitaet).
static func _pbr_material(albedo: Color, metallic: float, roughness: float) -> StandardMaterial3D:
	var material := StandardMaterial3D.new()
	material.albedo_color = albedo
	material.metallic = metallic
	material.roughness = roughness
	return material


## Emittierendes Material: HDR-Emission (bloomt ueber dem Glow-
## Threshold); die Albedo wird abgedunkelt, damit die Node im nicht
## emittierenden Zustand nicht aus der Role faellt.
static func _emissive_material(color: Color, energy: float) -> StandardMaterial3D:
	var material := StandardMaterial3D.new()
	material.albedo_color = Color(color.r * 0.25, color.g * 0.25, color.b * 0.25)
	material.metallic = 0.2
	material.roughness = 0.6
	material.emission_enabled = true
	material.emission = color
	material.emission_energy_multiplier = energy
	return material


## Erzeugt eine MeshInstance3D (Mesh + Material-Override) und haengt
## sie an `parent`. Schatten bleiben aus (Weltraum-Platzhalter,
## Performance - analog celestial_renderer.gd).
static func _attach(parent: Node3D, mesh: Mesh, material: Material) -> MeshInstance3D:
	var instance := MeshInstance3D.new()
	instance.mesh = mesh
	instance.material_override = material
	instance.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	parent.add_child(instance)
	return instance


## Markiert die emittierenden Nodes als Puls-Gruppe (Metas fuer den
## Renderer - siehe update() in space_structure_renderer.gd).
static func _mark_pulse(root: Node3D, nodes: Array, hz: float, base_energy: float) -> void:
	root.set_meta("pulse_nodes", nodes)
	root.set_meta("pulse_hz", hz)
	root.set_meta("pulse_base_energy", base_energy)


## Raumstation: Zylinder-Rumpf + Docking-Ring + Solarpaneele +
## Antenne mit Lichterkopf; funf pulsierende Nav-Lichter.
static func _build_station() -> Node3D:
	var root := Node3D.new()
	root.name = "procedural_station"
	var hull_material := _pbr_material(HULL_ALBEDO, HULL_METALLIC, HULL_ROUGHNESS)
	var dark_material := _pbr_material(DARK_ALBEDO, DARK_METALLIC, DARK_ROUGHNESS)
	# Zentraler Rumpf (Achse Y).
	var hull := CylinderMesh.new()
	hull.top_radius = 120.0
	hull.bottom_radius = 120.0
	hull.height = 600.0
	hull.radial_segments = 24
	_attach(root, hull, hull_material)
	# Docking-Ring um den Rumpf (Torus liegt in XZ, Oeffnung +Y -
	# passt zur Y-Achse des Zylinders ohne Rotation).
	var dock_ring := TorusMesh.new()
	dock_ring.inner_radius = 150.0
	dock_ring.outer_radius = 190.0
	dock_ring.ring_segments = 32
	dock_ring.rings = 12
	_attach(root, dock_ring, dark_material)
	# Solarpaneele seitlich am Rumpf.
	var panel := BoxMesh.new()
	panel.size = Vector3(520.0, 6.0, 180.0)
	var panel_left := _attach(root, panel, dark_material)
	panel_left.position = Vector3(-390.0, 140.0, 0.0)
	var panel_right := _attach(root, panel, dark_material)
	panel_right.position = Vector3(390.0, 140.0, 0.0)
	# Antennen-Mast + Lichterkopf.
	var mast := CylinderMesh.new()
	mast.top_radius = 4.0
	mast.bottom_radius = 6.0
	mast.height = 220.0
	mast.radial_segments = 8
	var mast_instance := _attach(root, mast, dark_material)
	mast_instance.position = Vector3(0.0, 410.0, 0.0)
	# Nav-Lichter: Lichterkopf auf dem Mast + vier Aquator-Lichter.
	var light_material := _emissive_material(STATION_LIGHT_COLOR, STATION_PULSE_ENERGY)
	var bulb := SphereMesh.new()
	bulb.radius = 12.0
	bulb.height = 24.0
	bulb.radial_segments = 12
	bulb.rings = 8
	var pulse_nodes: Array = []
	var bulb_instance := _attach(root, bulb, light_material)
	bulb_instance.position = Vector3(0.0, 528.0, 0.0)
	pulse_nodes.append(bulb_instance)
	var equatorial := SphereMesh.new()
	equatorial.radius = 8.0
	equatorial.height = 16.0
	equatorial.radial_segments = 10
	equatorial.rings = 6
	for direction in [Vector3(126.0, 0.0, 0.0), Vector3(-126.0, 0.0, 0.0), Vector3(0.0, 0.0, 126.0), Vector3(0.0, 0.0, -126.0)]:
		var light_instance := _attach(root, equatorial, light_material)
		light_instance.position = direction
		pulse_nodes.append(light_instance)
	_mark_pulse(root, pulse_nodes, STATION_PULSE_HZ, STATION_PULSE_ENERGY)
	return root


## Sprungtor: stehender Haupt-Ring (Torus in XY) + Energiescheibe +
## Stuetz-Pylonen mit Basis-Platte; vier pulsierende Ring-Nav-Lichter.
static func _build_stargate() -> Node3D:
	var root := Node3D.new()
	root.name = "procedural_stargate"
	var hull_material := _pbr_material(HULL_ALBEDO, HULL_METALLIC, HULL_ROUGHNESS)
	var dark_material := _pbr_material(DARK_ALBEDO, DARK_METALLIC, DARK_ROUGHNESS)
	# Haupt-Ring: der Torus liegt in XZ (Oeffnung +Y); um X um 90 Grad
	# gedreht steht er in XY - als Tor durchfahrbar.
	var ring := TorusMesh.new()
	ring.inner_radius = 240.0
	ring.outer_radius = 300.0
	ring.ring_segments = 48
	ring.rings = 16
	var ring_instance := _attach(root, ring, dark_material)
	ring_instance.rotation_degrees = Vector3(90.0, 0.0, 0.0)
	# Energiescheibe im Tor (duenn, halbtransparent, emittierend).
	var disc := CylinderMesh.new()
	disc.top_radius = 232.0
	disc.bottom_radius = 232.0
	disc.height = 8.0
	disc.radial_segments = 32
	var disc_material := _emissive_material(STARGATE_ENERGY_COLOR, STARGATE_PULSE_ENERGY)
	disc_material.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
	disc_material.albedo_color = Color(STARGATE_ENERGY_COLOR.r, STARGATE_ENERGY_COLOR.g, STARGATE_ENERGY_COLOR.b, 0.35)
	disc_material.cull_mode = BaseMaterial3D.CULL_DISABLED
	var disc_instance := _attach(root, disc, disc_material)
	disc_instance.rotation_degrees = Vector3(90.0, 0.0, 0.0)
	# Stuetz-Pylonen + Basis-Platte.
	var pylon := BoxMesh.new()
	pylon.size = Vector3(70.0, 260.0, 90.0)
	var pylon_left := _attach(root, pylon, hull_material)
	pylon_left.position = Vector3(-300.0, -260.0, 0.0)
	var pylon_right := _attach(root, pylon, hull_material)
	pylon_right.position = Vector3(300.0, -260.0, 0.0)
	var base_plate := BoxMesh.new()
	base_plate.size = Vector3(760.0, 50.0, 220.0)
	var base_instance := _attach(root, base_plate, dark_material)
	base_instance.position = Vector3(0.0, -410.0, 0.0)
	# Nav-Lichter an den vier Ring-Flankelpunkten (pulsierend).
	var nav := SphereMesh.new()
	nav.radius = 9.0
	nav.height = 18.0
	nav.radial_segments = 10
	nav.rings = 6
	var nav_material := _emissive_material(STARGATE_ENERGY_COLOR, STARGATE_PULSE_ENERGY)
	var pulse_nodes: Array = []
	for offset in [Vector3(270.0, 0.0, 0.0), Vector3(-270.0, 0.0, 0.0), Vector3(0.0, 270.0, 0.0), Vector3(0.0, -270.0, 0.0)]:
		var nav_instance := _attach(root, nav, nav_material)
		nav_instance.position = offset
		pulse_nodes.append(nav_instance)
	_mark_pulse(root, pulse_nodes, STARGATE_PULSE_HZ, STARGATE_PULSE_ENERGY)
	return root


## Handels-Ring (tradelane_ring): stehender Ring + Nabe + sechs
## pulsierende Nav-Lichter. Kein Katalog-Kind - wird kuenftig ueber
## die Asset-Registry (z. B. Handelsrouten-Marker) erzeugt; hier schon
## vom Selbst-Test des Renderers abgedeckt.
static func _build_tradelane_ring() -> Node3D:
	var root := Node3D.new()
	root.name = "procedural_tradelane_ring"
	var hull_material := _pbr_material(HULL_ALBEDO, HULL_METALLIC, HULL_ROUGHNESS)
	var dark_material := _pbr_material(DARK_ALBEDO, DARK_METALLIC, DARK_ROUGHNESS)
	var ring := TorusMesh.new()
	ring.inner_radius = 160.0
	ring.outer_radius = 200.0
	ring.ring_segments = 40
	ring.rings = 12
	var ring_instance := _attach(root, ring, dark_material)
	ring_instance.rotation_degrees = Vector3(90.0, 0.0, 0.0)
	# Zentrale Nabe.
	var hub := SphereMesh.new()
	hub.radius = 34.0
	hub.height = 68.0
	hub.radial_segments = 16
	hub.rings = 10
	_attach(root, hub, hull_material)
	# Sechs Nav-Lichter gleichmaessig um den Ring (pulsierend).
	var nav := SphereMesh.new()
	nav.radius = 7.0
	nav.height = 14.0
	nav.radial_segments = 10
	nav.rings = 6
	var nav_material := _emissive_material(TRADLANE_NAV_COLOR, TRADLANE_PULSE_ENERGY)
	var pulse_nodes: Array = []
	for index in 6:
		var angle := TAU * float(index) / 6.0
		var nav_instance := _attach(root, nav, nav_material)
		nav_instance.position = Vector3(cos(angle) * 180.0, sin(angle) * 180.0, 0.0)
		pulse_nodes.append(nav_instance)
	_mark_pulse(root, pulse_nodes, TRADLANE_PULSE_HZ, TRADLANE_PULSE_ENERGY)
	return root


## Boje (beacon): Fuss + Mast + pulsierender Leuchtkopf - die kleinste
## der vier Arten (Orientierungsmarke in der Deep-Space-Naehe).
static func _build_beacon() -> Node3D:
	var root := Node3D.new()
	root.name = "procedural_beacon"
	var hull_material := _pbr_material(HULL_ALBEDO, HULL_METALLIC, HULL_ROUGHNESS)
	var dark_material := _pbr_material(DARK_ALBEDO, DARK_METALLIC, DARK_ROUGHNESS)
	# Mast + Fuss.
	var pole := CylinderMesh.new()
	pole.top_radius = 3.0
	pole.bottom_radius = 5.0
	pole.height = 36.0
	pole.radial_segments = 8
	var pole_instance := _attach(root, pole, dark_material)
	pole_instance.position = Vector3(0.0, -12.0, 0.0)
	var foot := CylinderMesh.new()
	foot.top_radius = 12.0
	foot.bottom_radius = 14.0
	foot.height = 6.0
	foot.radial_segments = 12
	var foot_instance := _attach(root, foot, hull_material)
	foot_instance.position = Vector3(0.0, -27.0, 0.0)
	# Leuchtkopf (pulsierend, HDR).
	var head := SphereMesh.new()
	head.radius = 8.0
	head.height = 16.0
	head.radial_segments = 12
	head.rings = 8
	var head_material := _emissive_material(BEACON_LIGHT_COLOR, BEACON_PULSE_ENERGY)
	var head_instance := _attach(root, head, head_material)
	head_instance.position = Vector3(0.0, 12.0, 0.0)
	_mark_pulse(root, [head_instance], BEACON_PULSE_HZ, BEACON_PULSE_ENERGY)
	return root