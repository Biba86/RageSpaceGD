extends Node
## Warp-Effekte (Roadmap 6.8c, v0.1.6.28): steuert den dynamischen
## Kamera-FOV-Kick, Speedlines (GPUParticles3D) und das Warp-Tunnel-Overlay
## (Vignette) fuer den server-authoritaeren Timed-Warp. Exakt dasselbe
## code-seitige FX-Muster wie ship.gd (_build_engine_fx): GPUParticles3D +
## ParticleProcessMaterial + OmniLight3D, `emitting = false` per Default, kein
## .tscn-Edit.
##
## FOV-Kick: dieser Kick ist der EINZIGE FOV-Schreibzugriff im Projekt (kein
## Konflikt mit _update_chase_camera/_update_orbit_camera, die nur Position/
## Blickrichtung setzen) — deshalb sicheres Capture/Restore: start_effect()
## merkt sich camera.fov und setzt WARP_FOV, stop_effect() stellt die Basis
## zurueck. Idempotent (Aktiv-Flag), headless-sicher (Partikel/Licht/Canvas
## funktionieren auch ohne Rendering).
##
## Kein `class_name` (headless-freundlich).

## Ziel-FOV waehrend des Warps (Grad) — ROADMAP 6.8c "65° -> 82°"; die Basis
## kommt aus der Kamera (Capture/Restore), das Ziel ist hart 82°.
const WARP_FOV := 82.0

## Speedline-Partikel (Muster ship.gd::_build_engine_fx): Kugel-Emitter um die
## Kamera, Partikel schiessen rueckwaerts (+Z im Kameraraum = an der Kamera
## vorbei), was ein Tempo-Gefuehlt ergibt. amount >= 1 (Godot-Fehler bei 0,
## wie ship.gd v0.5.7).
const PARTICLE_AMOUNT := 64
const PARTICLE_LIFETIME := 1.2
const PARTICLE_SPHERE_RADIUS := 6.0
const PARTICLE_VELOCITY_MIN := 40.0
const PARTICLE_VELOCITY_MAX := 70.0
const PARTICLE_COLOR := Color(0.70, 0.90, 1.00, 0.80)

## Warp-Glow (OmniLight3D an der Kamera, wie der Triebwerksglow in ship.gd).
const LIGHT_COLOR := Color(0.50, 0.85, 1.00)
const LIGHT_RANGE := 12.0
const LIGHT_ENERGY := 1.6

## Tunnel-Vignette: radialer Gradient (transparente Mitte, dunkler Rand) als
## TextureRect in einem eigenen CanvasLayer (Screen-Space).
const VIGNETTE_INNER := Color(0.00, 0.00, 0.05, 0.00)
## Aussen-Rand alpha 0.75 -> 0.50 (Roadmap 6.8h): mit dem neuen Panorama-
## Hintergrund (BG_SKY in space_environment.gd) war der bisher fast deckende
## Rand zu dominant — der Sternenhimmel soll den Timed-Warp mitbestimmen
## ("Warp gegen Sternenhimmel erlebbar"); die Vignette rahmt nur noch.
const VIGNETTE_OUTER := Color(0.00, 0.00, 0.02, 0.50)
const VIGNETTE_LAYER := 10

## Kamera-Referenz (einmalig via setup()).
var _camera: Camera3D = null
## Basis-FOV der Kamera (bei start_effect() captured).
var _base_fov := 75.0
## Aktiv-Flag (Idempotenz fuer start/stop_effect).
var _active := false
## Gebaute FX-Knoten.
var _particles: GPUParticles3D = null
var _light: OmniLight3D = null
var _vignette_layer: CanvasLayer = null
var _vignette_rect: TextureRect = null


## Einmaliges Verdrahten durch main.gd: Kamera referenzieren + FX bauen.
func setup(cam: Camera3D) -> void:
	_camera = cam
	_build_fx()


## Baut Speedlines (Kind der Kamera), Glow + Tunnel-Vignette. Bewusst
## code-seitig (kein .tscn-Edit), wie ship.gd::_build_engine_fx.
func _build_fx() -> void:
	if _camera == null:
		return
	# Speedlines: GPUParticles3D als Kind der Kamera (Kameraraeume, folgt der
	# Kamera), Kugel-Emitter, Rueckwaerts-Streaks.
	_particles = GPUParticles3D.new()
	var process_mat := ParticleProcessMaterial.new()
	process_mat.emission_shape = ParticleProcessMaterial.EMISSION_SHAPE_SPHERE
	process_mat.emission_sphere_radius = PARTICLE_SPHERE_RADIUS
	process_mat.direction = Vector3(0.0, 0.0, 1.0)
	process_mat.spread = 25.0
	process_mat.gravity = Vector3.ZERO
	process_mat.initial_velocity_min = PARTICLE_VELOCITY_MIN
	process_mat.initial_velocity_max = PARTICLE_VELOCITY_MAX
	process_mat.scale_min = 0.05
	process_mat.scale_max = 0.18
	process_mat.color = PARTICLE_COLOR
	_particles.process_material = process_mat
	_particles.amount = PARTICLE_AMOUNT
	_particles.lifetime = PARTICLE_LIFETIME
	_particles.emitting = false
	_camera.add_child(_particles)
	# Glow an der Kamera (wie Triebwerksglow in ship.gd, Energie 0 = aus).
	_light = OmniLight3D.new()
	_light.light_color = LIGHT_COLOR
	_light.omni_range = LIGHT_RANGE
	_light.light_energy = 0.0
	_camera.add_child(_light)
	# Tunnel-Vignette: eigener CanvasLayer (Screen-Space) + TextureRect mit
	# radialem GradientTexture2D (transparente Mitte, dunkler Rand).
	_vignette_layer = CanvasLayer.new()
	_vignette_layer.layer = VIGNETTE_LAYER
	add_child(_vignette_layer)
	_vignette_rect = TextureRect.new()
	_vignette_rect.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	_vignette_rect.texture = _build_vignette_texture()
	_vignette_rect.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	_vignette_rect.stretch_mode = TextureRect.STRETCH_SCALE
	_vignette_rect.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_vignette_layer.add_child(_vignette_rect)
	_vignette_layer.visible = false


## Baut den radialen Vignetten-Gradienten (transparente Mitte, dunkler Rand).
func _build_vignette_texture() -> GradientTexture2D:
	var grad := Gradient.new()
	grad.offsets = PackedFloat32Array([0.0, 0.55, 1.0])
	grad.colors = PackedColorArray([VIGNETTE_INNER, VIGNETTE_INNER, VIGNETTE_OUTER])
	var tex := GradientTexture2D.new()
	tex.gradient = grad
	tex.fill = GradientTexture2D.FILL_RADIAL
	tex.fill_from = Vector2(0.5, 0.5)
	tex.width = 256
	tex.height = 256
	return tex


## Warp-Effekte einschalten (idempotent): FOV captured + auf WARP_FOV gesetzt,
## Partikel emittieren, Glow an, Vignette sichtbar.
func start_effect() -> void:
	if _camera == null or _active:
		return
	_base_fov = _camera.fov
	_camera.fov = WARP_FOV
	if _particles != null:
		_particles.emitting = true
	if _light != null:
		_light.light_energy = LIGHT_ENERGY
	if _vignette_layer != null:
		_vignette_layer.visible = true
	_active = true


## Warp-Effekte ausschalten (idempotent): FOV zurueck auf die Basis, Partikel
## aus, Glow aus, Vignette versteckt.
func stop_effect() -> void:
	if _camera == null or not _active:
		return
	_camera.fov = _base_fov
	if _particles != null:
		_particles.emitting = false
	if _light != null:
		_light.light_energy = 0.0
	if _vignette_layer != null:
		_vignette_layer.visible = false
	_active = false