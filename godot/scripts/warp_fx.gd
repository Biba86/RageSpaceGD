extends Node
## Warp-Effekte (Roadmap 6.8c, v0.1.6.28): steuert den dynamischen
## Kamera-FOV-Kick, Speedlines (GPUParticles3D) und das Warp-Tunnel-Overlay
## (Vignette) fuer den server-authoritaeren Timed-Warp. Exakt dasselbe
## code-seitige FX-Muster wie ship.gd (_build_engine_fx): GPUParticles3D +
## ParticleProcessMaterial + OmniLight3D, `emitting = false` per Default, kein
## .tscn-Edit.
##
## v0.1.6.39 (Roadmap 6.8l): zusaetzlich Screen-Space-Streaks — eigener
## CanvasLayer (Layer 11, ueber der Vignette) mit Full-Rect-ColorRect:
## radiale Strichel, die von der Mitte nach außen fließen. Bewusst KEINE
## 3D-Dome-/Kugel-Geometrie (der 6.8k-Dome-Versuch wurde zurueckgewiesen)
## — reine Screen-Space-Kosten.
##
## v0.1.6.71 (Prompt warptunnel): eigener "Hyperraum"-Look wie
## warptunnel.mp4 — der Shader liegt jetzt in godot/shaders/
## warp_streak.gdshader (blau-weiß, 4K-scharf, alpha_cap-Transparenz,
## Kern-Glow beim Blitz); die Intensitaet folgt der Huellekurve
## warp_fx_hull() ueber dem Gesamtfortschritt des Warps (0-17.5 %
## Anstieg bis Blitz 1, 17.5-75 % Cruise-Flackern respektiert
## alpha_cap, 75-82.5 % Blitz 2, 82.5-100 % Abgang) statt dem Tempo;
## drei Live-Grafikoptionen (warp_fx_enabled/warp_fx_alpha_cap/
## warp_fx_4k_sharp) werden pro Frame aus controls_config.gd in die
## Shader-Uniforms geschrieben (naechster Frame, kein Effekt-Neustart).
## Contract: main.gd setzt streak_progress (0..1), NICHT mehr das alte
## streak_intensity-Schema (Tempo/Referenz). stop_effect() setzt beide
## Groessen auf 0 zurueck (Abbruch-Pfade unangetastet).
##
## FOV-Kick: dieser Kick ist der EINZIGE FOV-Schreibzugriff im Projekt (kein
## Konflikt mit _update_chase_camera/_update_orbit_camera, die nur Position/
## Blickrichtung setzen) — deshalb sicheres Capture/Restore: start_effect()
## merkt sich camera.fov und setzt WARP_FOV, stop_effect() stellt die Basis
## zurueck. Idempotent (Aktiv-Flag), headless-sicher (Partikel/Licht/Canvas
## funktionieren auch ohne Rendering).
##
## Kein `class_name` (headless-freundlich).

## v0.1.6.71 (Prompt warptunnel): Options-Singleton (statisches Skript —
## gleiches Zugriffsmuster wie controls_menu.gd) + der ausgelagerte
## Streak-Shader (Resource-Datei + Preload, im Prompt "BEVORZUGT":
## editierbar ohne Code-Touch, haelt diese Datei unter dem 450-Z.-Limit).
const CONTROLS := preload("res://scripts/controls_config.gd")
const STREAK_SHADER := preload("res://shaders/warp_streak.gdshader")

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

## Huellekurven-Steuerung (v0.1.6.71, Prompt warptunnel): Intensitaets-
## Huelle ueber dem GESAMT-fortschritt des Warps — die Prozent-Punkte
## sind die an warptunnel.mp4 gemessene Helligkeits-Huelle (10-s-
## Referenz): 0-17.5 % Anstieg bis Blitz 1, 17.5-75 % Cruise mit
## +-10 %-Flackern, 75-82.5 % Blitz 2, 82.5-100 % Abgang. Quelle von
## t_frac: das `progress`-Feld der Server-Telemetrie (WHY bei
## warp_fx_hull()). Der fruehere Inline-Shader (STREAK_SHADER_CODE,
## v0.1.6.39) entfällt — der Shader liegt in
## godot/shaders/warp_streak.gdshader (Preload STREAK_SHADER).
const HULL_RAMP_END := 0.175 # 0-1.75 s Video-Referenz: Anstieg -> Blitz 1
const HULL_CRUISE_END := 0.75 # 7.5 s: Ende des Cruise-Segments
const HULL_FLASH_END := 0.825 # 8.25 s: Ende des Blitz-2-Segments
const BLITZ_PEAK := 1.0 # Peak der Anstiegs-Rampe (erster Flash)
const CRUISE_LEVEL := 0.5 # Cruise-Alpha ungekappt
const CRUISE_FLICKER_AMP := 0.10 # +-10 % Flacker-Amplitude
const CRUISE_FLICKER_F1 := 7.3 # Flacker-Frequenzen (rad/s)
const CRUISE_FLICKER_F2 := 3.1 # — Produkt zweier Sinus => unregelm.
const CRUISE_FLICKER_PHASE := 1.7 # Phasenverschiebung des zweiten
const HULL_FLASH2_PEAK := 0.9 # Spike des zweiten Blitzes (Sprung-Moment)

## Huelle-Kurve (PURE Funktion — headless-testbar, Checks (10) in
## warp_hud_selftest.gd). t_frac = Gesamtfortschritt 0..1, t_sec =
## Wanduhr-Zeit fuer das Flackern (bei 0.0 deterministisch — das
## Flicker-Produkt ist exakt 0), alpha_cap = Cruise-Deckel. Rueckgabe
## 0..1; t_frac ausserhalb [0,1] => 0 (idle/done/Abbruch).
##
## Quelle von t_frac (Prompt: "verfuegbare Phase-Duration der Server-
## Telemetrie"): das `progress`-Feld der Warp-Telemetrie
## (crates/ragespace_server/src/warp_runtime/tick.rs:276:
## (1.0 - rest_m/distance_m).clamp(0,1), Dropout = 1.0, monoton) —
## die einzige server-seitige Dauer-Normalisierung am Wire. WHY NICHT
## die Prompt-Fallback-Option "feste Sekunden-Annahme": Warps laufen
## distanzabhaengig ueber viele Sekunden; progress skaliert die Kurve
## auf JEDE Warpdauer. Approximation: distanz- statt zeit-normiert —
## im cruise-dominierten Abschnitt (der laengste) ist beides
## ~proportional. alpha_cap deckelt NUR das Cruise-Segment (Prompt:
## "RESPEKTIERT alpha_cap"); die Blitz-Peaks (1.0/0.9) sind bewusst
## UNGEDECKELT — Design-Entscheidung v0.1.6.71 (kurze Flash-Momente;
## das Cruise-Cap 0.35 ist die lange sonnensystem-sichtbare Phase).
static func warp_fx_hull(t_frac: float, t_sec: float = 0.0, alpha_cap: float = 1.0) -> float:
	if t_frac <= 0.0 or t_frac >= 1.0:
		return 0.0
	if t_frac <= HULL_RAMP_END:
		return BLITZ_PEAK * smoothstep(0.0, HULL_RAMP_END, t_frac)
	if t_frac < HULL_CRUISE_END:
		var flicker := 1.0 + CRUISE_FLICKER_AMP * sin(t_sec * CRUISE_FLICKER_F1) * sin(t_sec * CRUISE_FLICKER_F2 + CRUISE_FLICKER_PHASE)
		return minf(CRUISE_LEVEL * flicker, alpha_cap)
	if t_frac < HULL_FLASH_END:
		var u_flash := (t_frac - HULL_CRUISE_END) / (HULL_FLASH_END - HULL_CRUISE_END)
		return lerpf(minf(CRUISE_LEVEL, alpha_cap), HULL_FLASH2_PEAK, smoothstep(0.0, 0.45, u_flash))
	var u_decay := (t_frac - HULL_FLASH_END) / (1.0 - HULL_FLASH_END)
	return HULL_FLASH2_PEAK * (1.0 - u_decay) * (1.0 - u_decay)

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
## v0.1.6.71: Gesamtfortschritt des Warps (0..1) — main.gd speist ihn aus
## dem `progress`-Feld der Server-Telemetrie; _process() rechnet daraus
## per Huellekurve warp_fx_hull() das Intensitaets-Ziel und glättet es in
## die Shader-Uniforms. stop_effect() setzt ihn + die geglättete
## Intensität auf 0 und verbirgt den Layer. (Ersetzt das alte
## streak_intensity-Tempo/Referenz-Schema aus v0.1.6.39 — WHY bei
## warp_fx_hull().)
var streak_progress := 0.0
var _streak_layer: CanvasLayer = null
var _streak_rect: ColorRect = null
var _streak_mat: ShaderMaterial = null
## Geglättete Intensität (der gerenderte Wert).
var _streak_smooth := 0.0
## Zuletztgesetzte resolution-Uniform (Aenderungs-Guard in _process;
## losgelöste Recte im Selftest haben Size 0 => Guard ueberspringt).
var _last_resolution := Vector2.ZERO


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
	# Screen-Space-Streaks (v0.1.6.39, v0.1.6.71): CanvasLayer +
	# Full-Rect-ColorRect mit ausgelagertem Shader (STREAK_SHADER);
	# Intensität 0 => Layer verborgen (kein Full-Screen-Draw im Idle —
	# _process schaltet).
	_streak_layer = CanvasLayer.new()
	_streak_layer.layer = STREAK_LAYER
	_streak_layer.name = "WarpStreaks"
	add_child(_streak_layer)
	_streak_rect = ColorRect.new()
	_streak_rect.name = "StreakRect"
	_streak_rect.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	_streak_rect.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_streak_mat = ShaderMaterial.new()
	_streak_mat.shader = STREAK_SHADER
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


## v0.1.6.39 + v0.1.6.71: treibt die Streaks pro Frame — liest die drei
## Grafikoptionen LIVE aus controls_config.gd (Wirkung ab dem nächsten
## Frame via Uniforms, kein Effekt-Neustart — Prompt warptunnel), rechnet
## das Intensitäts-Ziel aus der Huellekurve warp_fx_hull(streak_progress,
## ...) und glättet exponentiell in die Uniforms (Telemetrie trifft nur
## ~5 Hz ein). Unter dem Schwellwert bleibt der Layer verborgen (kein
## Full-Screen-Draw im Idle).
func _process(delta: float) -> void:
	if _streak_mat == null:
		return
	# Option "warp_fx_enabled" AUS verbirgt nur den Streak-Layer —
	# FOV/Speedlines/Vignette bleiben (Prompt "Manuell offen" 4 vermerkt
	# das Verhalten: klassischer Look ohne Streaks).
	if not bool(CONTROLS.get_option("warp_fx_enabled")):
		_streak_smooth = 0.0
		_streak_layer.visible = false
		return
	var cap := clampf(float(CONTROLS.get_option("warp_fx_alpha_cap")), 0.1, 1.0)
	var sharp := 1.0 if bool(CONTROLS.get_option("warp_fx_4k_sharp")) else 0.0
	var target := warp_fx_hull(streak_progress, Time.get_ticks_msec() * 0.001, cap)
	var k := 1.0 - exp(-delta / STREAK_SMOOTH_S)
	_streak_smooth = lerpf(_streak_smooth, target, k)
	if _streak_smooth < STREAK_HIDE_BELOW and target <= STREAK_HIDE_BELOW:
		_streak_smooth = 0.0
		_streak_layer.visible = false
		return
	_streak_layer.visible = true
	# resolution-Uniform nur bei Änderung setzen (aspect-korrigierte
	# Radialkoordinaten im Shader; Size 0 = losgelöster Rect im Selftest).
	var vp_size := _streak_rect.size
	if vp_size.x > 0.0 and vp_size.y > 0.0 and vp_size != _last_resolution:
		_last_resolution = vp_size
		_streak_mat.set_shader_parameter("resolution", vp_size)
	_streak_mat.set_shader_parameter("intensity", _streak_smooth)
	_streak_mat.set_shader_parameter("alpha_cap", cap)
	_streak_mat.set_shader_parameter("sharp_4k", sharp)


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
## aus, Glow aus, Vignette versteckt; v0.1.6.39: Streak auf 0;
## v0.1.6.71: streak_progress + geglättete Intensität auf 0 und
## Streak-Layer verborgen (Abbruch-Pfade unangetastet).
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
	streak_progress = 0.0
	_streak_smooth = 0.0
	if _streak_layer != null:
		_streak_layer.visible = false
	_active = false
