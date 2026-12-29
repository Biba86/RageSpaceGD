extends Node
## Warp-Effekte (Roadmap 6.8c, v0.1.6.28): steuert den dynamischen
## Kamera-FOV-Kick, Speedlines (GPUParticles3D) und das Warp-Tunnel-Overlay
## (Vignette) fuer den server-authoritaeren Timed-Warp. Exakt dasselbe
## code-seitige FX-Muster wie ship.gd (_build_engine_fx): GPUParticles3D +
## ParticleProcessMaterial + OmniLight3D, `emitting = false` per Default, kein
## .tscn-Edit.
##
## v0.1.6.39 (Roadmap 6.8l): zusaetzlich Screen-Space-Streaks — eigener
## CanvasLayer (Layer 11, ueber der Vignette) mit Full-Rect-ColorRect +
## Inline-Shader (hint_screen_texture): radiale Strichel, die von der Mitte
## nach außen fließen. Gesteuert ueber streak_intensity (0..1-Ziel aus der
## Warp-Telemetrie; _process glättet exponentiell), stop_effect() setzt auf
## 0 zurueck. Bewusst KEINE 3D-Dome-/Kugel-Geometrie (der 6.8k-Dome-
## Versuch wurde zurueckgewiesen) — reine Screen-Space-Kosten.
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

## Screen-Space-Streaks (v0.1.6.39, Roadmap 6.8l): eigener CanvasLayer ueber
## der Vignette (10 -> 11); Full-Rect-ColorRect mit Inline-Shader — keine
## Dome-/3D-Geometrie (6.8k-Dome-Versuch zurueckgewiesen).
const STREAK_LAYER := 11

## Exponentielle Glättungskonstante (s) der Intensität — die Telemetrie
## trifft nur ~5 Hz ein, das Ziel wird pro Frame geglättet (sonst sichtbare
## Alphasprünge in 200-ms-Schritten).
const STREAK_SMOOTH_S := 0.15

## Unter diesem Intensitätswert bleibt der Layer verborgen (spart den
## Full-Screen-Draw im Idle).
const STREAK_HIDE_BELOW := 0.003

## Inline-Shader-Quelle (canvas_item): pro Winkelsegment ein gehashtes
## Tempo/Alpha, nach außen fließende Strichel (fract(radius*k - TIME*speed));
## der Sichtkegel bleibt frei, der Screen-Rand blendet aus. Die Strichel
## werden vom Screen-Inhalt dahinter (Panorama/Sternfeld) eingefärbt.
const STREAK_SHADER_CODE := """
shader_type canvas_item;

uniform sampler2D screen_tex : hint_screen_texture, filter_linear_mipmap;
uniform float intensity : hint_range(0.0, 1.0) = 0.0;

void fragment() {
	vec2 centered = SCREEN_UV - vec2(0.5);
	float radius = length(centered);
	float angle = atan(centered.y, centered.x);
	// Pro Winkelsegment ein eigener Hash => unterschiedliche Strichel.
	float segment = floor((angle / TAU) * 96.0);
	float hash = fract(sin(segment * 12.9898) * 43758.5453);
	// Strichel, die von der Mitte nach außen fließen.
	float dash = fract(radius * 5.0 - TIME * (0.8 + 1.6 * hash));
	float dash_shape = smoothstep(0.0, 0.2, dash) * (1.0 - smoothstep(0.45, 0.95, dash));
	// Sichtkegel frei halten; zum Screen-Rand hin ausblenden.
	float band = smoothstep(0.16, 0.42, radius);
	float edge = 1.0 - smoothstep(0.52, 0.80, radius);
	// intensity 0 => alpha 0 (vollstaendig transparent; der Layer ist
	// unterhalb der Schwelle ohnehin verborgen — kein Früh-Return nötig,
	// GDShader verbietet `return` in fragment()).
	float alpha = intensity * band * edge * dash_shape * (0.06 + 0.22 * hash);
	// Vom Screen-Inhalt dahinter einfärben + additive Aufhellung.
	vec3 behind = texture(screen_tex, SCREEN_UV).rgb;
	vec3 tint = behind * 0.5 + vec3(0.40, 0.50, 0.70);
	COLOR = vec4(tint, alpha);
}
"""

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
## v0.1.6.39: Streak-Intensität (0..1-Ziel) — main.gd setzt sie pro Warp-
## Telemetrie; _process() glättet sie in den Shader. stop_effect() setzt
## Ziel + Glättung auf 0 und verbirgt den Layer.
var streak_intensity := 0.0
var _streak_layer: CanvasLayer = null
var _streak_rect: ColorRect = null
var _streak_mat: ShaderMaterial = null
## Geglättete Intensität (der gerenderte Wert).
var _streak_smooth := 0.0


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
	# Screen-Space-Streaks (v0.1.6.39): CanvasLayer + Full-Rect-ColorRect mit
	# Inline-Shader; Intensität 0 => Layer verborgen (kein Full-Screen-Draw
	# im Idle — _process schaltet).
	_streak_layer = CanvasLayer.new()
	_streak_layer.layer = STREAK_LAYER
	_streak_layer.name = "WarpStreaks"
	add_child(_streak_layer)
	_streak_rect = ColorRect.new()
	_streak_rect.name = "StreakRect"
	_streak_rect.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	_streak_rect.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_streak_mat = ShaderMaterial.new()
	var streak_shader := Shader.new()
	streak_shader.code = STREAK_SHADER_CODE
	_streak_mat.shader = streak_shader
	_streak_rect.material = _streak_mat
	_streak_layer.add_child(_streak_rect)
	_streak_layer.visible = false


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


## v0.1.6.39: glättet die Streak-Intensität pro Frame (Telemetrie trifft nur
## ~5 Hz) und treibt den Shader; unter dem Schwellwert bleibt der Layer
## verborgen (kein Full-Screen-Draw im Idle).
func _process(delta: float) -> void:
	if _streak_mat == null:
		return
	var target := clampf(streak_intensity, 0.0, 1.0)
	var k := 1.0 - exp(-delta / STREAK_SMOOTH_S)
	_streak_smooth = lerpf(_streak_smooth, target, k)
	if _streak_smooth < STREAK_HIDE_BELOW and target <= STREAK_HIDE_BELOW:
		_streak_smooth = 0.0
		_streak_layer.visible = false
		return
	_streak_layer.visible = true
	_streak_mat.set_shader_parameter("intensity", _streak_smooth)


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
## aus, Glow aus, Vignette versteckt; v0.1.6.39: Streak-Intensität (Ziel +
## geglättet) auf 0 und Streak-Layer verborgen.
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
	streak_intensity = 0.0
	_streak_smooth = 0.0
	if _streak_layer != null:
		_streak_layer.visible = false
	_active = false
