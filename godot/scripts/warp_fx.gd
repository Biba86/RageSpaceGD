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
## warp_fx_hull() (0-17.5 % Anstieg bis Blitz 1, 17.5-75 % Cruise-
## Flackern respektiert alpha_cap, 75-82.5 % Blitz 2, 82.5-100 %
## Abgang) statt dem Tempo; drei Live-Grafikoptionen (warp_fx_enabled/
## warp_fx_alpha_cap/warp_fx_4k_sharp) werden pro Frame aus
## controls_config.gd in die Shader-Uniforms geschrieben (naechster
## Frame, kein Effekt-Neustart).
## v0.1.6.71.1 (Prompt warptunnel_timing, Option A): die Huelle laeuft
## ZEIT-normiert statt distanz-normiert — start_effect()/stop_effect()
## messen die Warpdauer, t_frac = vergangene Sekunden / Gesamtdauer
## (WHY bei warp_fx_hull(): das Server-Feld `progress` ist
## distanz-normiert => Blitz ~10 s zu spaet, Nutzer-Befund
## warpfx.webm). streak_progress bleibt der Fallback-Pfad fuer
## inaktive Warps + den Selftest; stop_effect() setzt ihn auf 0.
## v0.1.6.72 (Prompt eve_tunnel): 3D-Warp-Röhre als eigener Builder-
## Knoten (warp_tunnel.gd — Kind der Kamera): CylinderMesh + Spatial-
## Shader (Domain-Warping-FBM, Cyan-Indigo-HDR, additiv). warp_fx bleibt
## der Hüllen-/Options-Dirigent: _process() speist DIESELBE geglättete
## Huelle + alpha_cap + 4k_sharp-Oktaven in die Röhren-Uniforms (keine
## eigene Timing-Logik). Der Screen-Space-Streak-Layer BLEIBT (MISCHUNG
## — Prompt-Entscheidung): er trägt Kern-Glow + Bildmitte (die Röhre
## lässt den Fluchtpunkt als Sonnensystem-Fenster frei), die Röhre die
## Tunnelwände. Recoupling: das 6.71-blau-Weiß-Schema weicht Cyan-Indigo
## (Nutzer-Entscheidung 31.12.; warptunnel.mp4 bleibt nur Zeit-Referenz).
## v0.1.6.73 (Prompt cinematic_plasma): mehrschichtiger Warp-Look —
## Plasmawolken/Filamente (Röhre) + Lichtstreifen/Energie-Wirbel/
## HDR-Blitze (Screen-Layer). Die Layer-Gewichte liegen in
## warp_visual_weights.gd (GEMEINSAME Zeitbasis t_frac, §8: keine
## unabhängigen Effekt-Timer; warp_fx_hull() bleibt die Autorität).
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
## v0.1.6.72 (Prompt eve_tunnel): Builder/Betreuer der 3D-Warp-Röhre
## (eigener Node3D — hält diese Datei unter dem 450-Z.-Limit).
const TUNNEL_SCRIPT := preload("res://scripts/warp_tunnel.gd")
## v0.1.6.73 (Prompt cinematic_plasma, §8): PURE visuelle Layer-
## Gewichte (portal/plasma/filament/streak/flash) auf GEMEINSAMER
## Zeitbasis t_frac — haelt diese Datei unter dem 450-Z.-Limit.
const VISUAL_WEIGHTS := preload("res://scripts/warp_visual_weights.gd")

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
## t_frac seit v0.1.6.71.1: die von start_effect()/stop_effect()
## gemessene Warpdauer (ZEIT, nicht Distanz — WHY bei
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

## v0.1.6.73 (§7): FBM-Oktavenzahl der 3D-Röhre — cinematic
## (warp_fx_4k_sharp true): bis zu 5 Oktaven + volle Filament-/
## Domain-Warp-Details; performance (false): 2 Oktaven + reduzierte
## Domain-Warping-Komplexität (identische Farbe/Animation).
const OCTAVES_SHARP := 5.0
const OCTAVES_PERF := 2.0
## v0.1.6.73: Uniform-Keys, die der Screen-Layer pro Frame aus
## VISUAL_WEIGHTS.all_weights() bekommt (Layer-C/D/E-Hüllen); die
## Röhren-Keys gehen direkt an set_hull(..., weights).
const STREAK_WEIGHT_KEYS := ["portal_intensity", "streak_intensity", "flash1_intensity", "flash2_intensity"]

## v0.1.6.71.1 (Prompt warptunnel_timing, Option A): Gesamtdauer (s) fuer
## die Zeit-Normierung der Huelle — Nenner von t_frac. WHY Default 10.0:
## Nutzer-Referenz warptunnel.mp4 = 10 s; der ERSTE Warp nach dem Update
## nutzt diese Schaetzung, ab dem zweiten Warp setzt stop_effect() die
## exakt gemessene Dauer ein (Clock von start_effect() bis stop_effect()).
const DEFAULT_TOTAL_WARP_S := 10.0

## Huelle-Kurve (PURE Funktion — headless-testbar, Checks (10) in
## warp_hud_selftest.gd). t_frac = Gesamtfortschritt 0..1, t_sec =
## Wanduhr-Zeit fuer das Flackern (bei 0.0 deterministisch — das
## Flicker-Produkt ist exakt 0), alpha_cap = Cruise-Deckel. Rueckgabe
## 0..1; t_frac ausserhalb [0,1] => 0 (idle/done/Abbruch).
##
## Quelle von t_frac seit v0.1.6.71.1 (Prompt warptunnel_timing,
## Option A): ZEIT-normalisiert — vergangene Sekunden seit start_effect()
## geteilt durch die gemessene Gesamtdauer (_total_warp_s; erster Warp:
## DEFAULT_TOTAL_WARP_S-Schaetzung). WHY: das Server-Feld `progress` ist
## DISTANZ-normalisiert (1 - rest_m/distance_m, warp_runtime/tick.rs) —
## Nutzer-Befund warpfx.webm: bei langen Warps dauert die Huelle viel
## laenger als die Video-Referenz (Blitz 1 bei sec ~21 statt 1-1.75).
## Die Zeit-Normierung bildet die Huelle 1:1 auf die Video-Sekunden ab
## (warptunnel.mp4 = 10 s), unabhaengig von der Distanz; ab dem zweiten
## Warp ist die Dauer exakt gemessen. alpha_cap deckelt NUR das Cruise-
## Segment (Prompt 6.71: "RESPEKTIERT alpha_cap"); die Blitz-Peaks
## (1.0/0.9) sind bewusst UNGEDECKELT — Design-Entscheidung v0.1.6.71
## (kurze Flash-Momente; das Cruise-Cap 0.35 ist die lange
## sonnensystem-sichtbare Phase).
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
## v0.1.6.71: Huellen-Parameter (0..1). Seit v0.1.6.71.1 speist main.gd
## ihn NICHT mehr aus dem distanz-normalisierten `progress`-Feld —
## _process() berechnet t_frac aktiv ZEIT-normalisiert (Clock von
## start_effect()); streak_progress bleibt der Fallback-Pfad fuer
## inaktive Warps und fuer den Selftest (Checks (10)/(12)).
## stop_effect() setzt ihn + die geglättete Intensität auf 0 und
## verbirgt den Layer.
var streak_progress := 0.0
## v0.1.6.71.1 (Option A): Wanduhr-Zeitstempel (ms) des Effekt-Starts —
## gesetzt von start_effect(), 0 = inaktiv. _process() leitet daraus
## t_frac = vergangene Sekunden / _total_warp_s ab (WHY bei
## warp_fx_hull()).
var _warp_start_ms := 0
## Gesamtdauer (s) der Zeit-Normierung — erster Warp:
## DEFAULT_TOTAL_WARP_S (Schaetzung), ab dem zweiten Warp: von
## stop_effect() exakt gemessen.
var _total_warp_s := DEFAULT_TOTAL_WARP_S
## v0.1.6.75 (Prompt warp_exit_telemetry): EXTERNE Zeitbasis — true =>
## _process() nimmt streak_progress als t_frac (Autoritaet: Exit-State-
## Machine via main.gd) statt der Wanduhr-Clock. Default false = 6.71.1
## unveraendert (Wanduhr bleibt die einzige Autoritaet).
var external_timing := false
var _streak_layer: CanvasLayer = null
var _streak_rect: ColorRect = null
var _streak_mat: ShaderMaterial = null
## Geglättete Intensität (der gerenderte Wert).
var _streak_smooth := 0.0
## Zuletztgesetzte resolution-Uniform (Aenderungs-Guard in _process;
## losgelöste Recte im Selftest haben Size 0 => Guard ueberspringt).
var _last_resolution := Vector2.ZERO
## v0.1.6.72: die 3D-Warp-Röhre (Node3D aus warp_tunnel.gd; Kind der
## Kamera). Uniforms werden pro Frame aus derselben geglätteten Huelle
## gespiesst wie die Screen-Streaks (keine eigene Timing-Logik).
var _tunnel = null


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
	# 3D-Warp-Röhre (v0.1.6.72, Prompt eve_tunnel): Builder-Knoten als
	# Kind der Kamera (Position/Rotation folgen automatisch); starts
	# verborgen — _process() speist Huelle/Optionen pro Frame.
	_tunnel = TUNNEL_SCRIPT.new()
	_camera.add_child(_tunnel)
	_tunnel.build()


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


## v0.1.6.39 + v0.1.6.71 + v0.1.6.71.1: treibt die Streaks pro Frame —
## liest die drei Grafikoptionen LIVE aus controls_config.gd (Wirkung ab
## dem nächsten Frame via Uniforms, kein Effekt-Neustart — Prompt
## warptunnel), rechnet das Intensitäts-Ziel aus der Huellekurve
## warp_fx_hull(t_frac, ...) und glättet exponentiell in die Uniforms.
## t_frac ist seit v0.1.6.71.1 ZEIT-normalisiert (Clock von
## start_effect(), Option A — WHY bei warp_fx_hull()). Unter dem
## Schwellwert bleibt der Layer verborgen (kein Full-Screen-Draw im Idle).
## v0.1.6.72: dieselbe geglättete Huelle speist zusaetzlich die 3D-Warp-
## Röhre (_tunnel.set_hull) — Röhre + Screen-Layer als MISCHUNG.
func _process(delta: float) -> void:
	if _streak_mat == null:
		return
	# Option "warp_fx_enabled" AUS verbirgt nur den Streak-Layer —
	# FOV/Speedlines/Vignette bleiben (Prompt "Manuell offen" 4 vermerkt
	# das Verhalten: klassischer Look ohne Streaks).
	if not bool(CONTROLS.get_option("warp_fx_enabled")):
		_streak_smooth = 0.0
		_streak_layer.visible = false
		if _tunnel != null:
			_tunnel.set_hull(0.0, 1.0, OCTAVES_PERF)
		return
	# v0.1.6.71.1 (Option A): t_frac ist ZEIT-normalisiert (vergangene
	# Sekunden / Gesamtdauer), NICHT das distanz-normalisierte
	# Server-Feld `progress` (Nutzer-Befund warpfx.webm: Blitz ~10 s zu
	# spaet). Solange der Effekt aktiv ist, misst _process() die Huelle
	# selbst (Clock von start_effect()); inaktiv folgt sie
	# streak_progress (nach stop_effect() = 0; der Selftest injiziert
	# sie direkt).
	var t_frac := streak_progress
	# Guard ist != 0 (nicht > 0): 0 ist der Reset-Sentinel (stop_effect),
	# negative Clocks (Selftest injiziert vergangen-datierte Starts,
	# Check (12)) muessen ebenfalls als gesetzt gelten. v0.1.6.75:
	# external_timing deaktiviert die Wanduhr — dann ist streak_progress
	# (Exit-State-Machine) die SINGLE t_frac-Autoritaet.
	if _active and not external_timing and _warp_start_ms != 0 and _total_warp_s > 0.0:
		t_frac = (Time.get_ticks_msec() - _warp_start_ms) * 0.001 / _total_warp_s
	var cap := clampf(float(CONTROLS.get_option("warp_fx_alpha_cap")), 0.1, 1.0)
	var sharp := 1.0 if bool(CONTROLS.get_option("warp_fx_4k_sharp")) else 0.0
	var target := warp_fx_hull(t_frac, Time.get_ticks_msec() * 0.001, cap)
	var k := 1.0 - exp(-delta / STREAK_SMOOTH_S)
	_streak_smooth = lerpf(_streak_smooth, target, k)
	# v0.1.6.73 (§8): PURE visuelle Layer-Gewichte auf DERSELBEN Zeit-
	# basis (t_frac) — keine unabhängigen Effekt-Timer; warp_fx_hull()
	# bleibt die Autorität, die Gewichte formen die einzelnen Layer.
	var weights := VISUAL_WEIGHTS.all_weights(t_frac)
	# v0.1.6.72/73: die Röhre lebt an DERSELBEN geglätteten Huelle;
	# 4k_sharp schaltet die FBM-Oktavenzahl (true: 5, false: 2 — §7).
	if _tunnel != null:
		_tunnel.set_hull(_streak_smooth, cap, OCTAVES_SHARP if sharp > 0.5 else OCTAVES_PERF, weights)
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
	# v0.1.6.73: Layer-C/D/E-Hüllen + gemeinsame Zeitbasis (warp_phase
	# treibt nur die Blitz-Wellen-Progression; t_frac kann bei langen
	# Warps > 1 sein => clamp).
	for key in STREAK_WEIGHT_KEYS:
		_streak_mat.set_shader_parameter(key, weights[key])
	_streak_mat.set_shader_parameter("warp_phase", clampf(t_frac, 0.0, 1.0))


## Warp-Effekte einschalten (idempotent): FOV captured + auf WARP_FOV gesetzt,
## Partikel emittieren, Glow an, Vignette sichtbar. v0.1.6.71.1 (Option A):
## setzt die Hullen-Clock _warp_start_ms — main.gd ruft das bei der ersten
## aktiven Telemetrie auf (incl. Aligning); die Huelle laeuft dann ueber
## die gesamte Warp-Erfahrung (Blitz 1 bei ~17.5 % der Dauer, wie
## Video-Referenz — Abnahmekriterium "erste ~2 s").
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
	# v0.1.6.71.1 (Option A): Hullen-Clock — _process() normiert die
	# verstrichene Zeit darauf (Nenner: _total_warp_s).
	_warp_start_ms = Time.get_ticks_msec()
	_active = true


## Warp-Effekte ausschalten (idempotent): FOV zurueck auf die Basis, Partikel
## aus, Glow aus, Vignette versteckt; v0.1.6.39: Streak auf 0;
## v0.1.6.71: streak_progress + geglättete Intensität auf 0 und
## Streak-Layer verborgen (Abbruch-Pfade unangetastet). v0.1.6.71.1
## (Option A): notiert die gemessene Warpdauer fuer den naechsten Warp
## + resetet die Hullen-Clock.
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
	# v0.1.6.71.1 (Option A): gemessene Dauer notieren — der naechste
	# Warp normiert seine Huelle darauf (statt auf die
	# DEFAULT_TOTAL_WARP_S-Schaetzung). Guard != 0 (Sentinel, s.
	# _process); ~0-ms-Messungen werden verworfen (Division-Schutz).
	if _warp_start_ms != 0:
		var measured_s := (Time.get_ticks_msec() - _warp_start_ms) * 0.001
		if measured_s > 0.0:
			_total_warp_s = measured_s
	_warp_start_ms = 0
	streak_progress = 0.0
	_streak_smooth = 0.0
	if _streak_layer != null:
		_streak_layer.visible = false
	# v0.1.6.72: die Röhre sofort verbergen (wie der Streak-Layer).
	if _tunnel != null:
		_tunnel.set_hull(0.0, 1.0, OCTAVES_PERF)
	_active = false
