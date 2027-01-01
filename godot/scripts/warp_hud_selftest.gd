extends RefCounted
## Selbst-Test fuer das Warp-HUD (godot/scripts/warp_hud.gd; Roadmap 6.8c,
## v0.1.6.28) — Env-Gate RAGESPACE_WARP_SELFTEST in warp_hud.gd::_ready.
## Aufruf wie der Tactical-Selbst-Test: new() -> setup(hud) -> run() (rein
## synchron). Wichtig: KEIN Preload von warp_hud.gd (Zirkel — das HUD preloads
## dieses Skript); Konstanten und Funktionen werden ueber die
## Instanz-Referenz erreicht (_hud.PHASE_KEYS, _hud._quantize_speed ...), wie
## tactical_overlay_selftest.gd. Locales laufen ueber _hud.LOCALES (das HUD
## preloads locales.gd) — kein eigener Preload noetig.
##
## Ausgabeformat stabil: "[WARP-SELFTEST] Fehler: N" (Log-Scraping wie bei den
## Uebersicht-/HUD-Selbst-Tests). Abdeckung: (1) frische Instanz startet leer
## (keine Phase/Signatur), (2) feed() legt Werte ab und die Signatur aendert
## sich mit der Phase, bleibt aber bei unveraenderten Werten stabil
## (Anti-Flicker), (3) Pure Funktionen _quantize_speed/_quantize_distance:
## 0/Stufen/monoton/negativ-sicher, (4) Locale-Vertrag: jeder Phasen-
## Schluessel loest auf (t(key) != key — siehe locales.gd-Rueckfall),
## (5) geschlossenes Panel: "idle" ist keine gezeichnete Phase,
## (6) Warp-Ziel (v0.1.6.47, 6.8s): set_target() merkt sich den Namen, die
## Signatur reagiert darauf, und der Locale-Schluessel hud.warp.target
## loest auf und formatiert den Namen.
## (7) HUD-Zaehler-Timeout (v0.1.6.65, Prompt 6.65): eine aktive Phase
## ohne frischen Feed schliesst das Panel nach IDLE_TIMEOUT_S selbst
## (idle + leere Ziel-Zeile); unter dem Timeout und bei inaktiver Phase
## passiert nichts (Deckung fuer abgebrochene Warps — CancelWarpCommand
## sendet keine End-Telemetrie).
## (8) Tempo-Format (v0.1.6.66, Prompt 6.66): format_speed ueber
## FORMAT_UTILS — eigener AU-Schwellwert (0,001 AU/s) + adaptive AU/s-
## Nachkommastellen; km/s-/m/s-Zweige unveraendert; format_distance als
## Gegenprobe unveraendert. (9) Pruef-Nebenaufgabe 6.66: die 50-m/s-Tempo-
## Quantisierung ist bei AU-Groezahlen ein Anzeige-No-op.
## (10) Huellekurve (v0.1.6.71, Prompt warptunnel): warp_fx_hull als PURE
## Funktion — die 4 Stuetzzeiten des Prompts (t=0 => ~0, t=17.5 % => ~1,
## t=50 % => Cruise um Cap, t=100 % => 0) + Cap-Semantik + Flacker-
## Grenze +-10 % + monotone Anstiegs-Rampe.
## (11) FX-Layer (v0.1.6.71): Wegwerf-warp_fx-Instanz headless — Layer/
## Rect/Material/Shader existieren, der Shader-Quelltext deklariert die
## alpha_cap/sharp_4k-Uniforms, die Layer-Sichtbarkeit folgt Huelle +
## Live-Option warp_fx_enabled.
## (12) Zeit-Huelle (v0.1.6.71.1, Prompt warptunnel_timing, Option A):
## start_effect() setzt _warp_start_ms; _process() normiert die Huelle
## ZEIT (aktiv: t_frac = elapsed/_total_warp_s; abgelaufen: Layer weg);
## stop_effect() notiert die gemessene Dauer + resetet die Clock.
## (13) 3D-Warp-Röhre (v0.1.6.72, Prompt eve_tunnel): der Builder-
## Knoten existiert nach setup() (Kind der Kamera), das CylinderMesh
## hat die Nutzer-Kennzahlen 96/64 ohne Caps, die Sichtbarkeit folgt
## Huelle + Live-Option + stop_effect(); der neue Shader-Quelltext
## deklariert intensity/alpha_cap/octaves.
## (14) 6.73-Uniforms (Prompt cinematic_plasma): beide Shader-
## Quelltexte deklarieren die neuen Layer-Uniforms (Röhre:
## plasma/filament/flash_intensity; Streak: portal/streak/
## flash1/flash2_intensity + warp_phase).
## (15) Gewichte-Vertrag (warp_visual_weights.gd): all_weights()
## liefert genau die 7 Uniform-Keys, alle Werte endlich in 0..1
## über die ganze Timeline.
## (16) Blitz-Peaks INSIDE der Section-8-Matrix-Fenster (Timeline-
## Scan: Argmax in 0.175-0.21 bzw. 0.75-0.825, Hoehe ~1; 0
## ausserhalb der Blitz-Fenster).
## (17) Layer-Fenster + Monotonie: Portal-Aufbau 0-0.10 + Exit-Echo
## ~0.25 bei 0.87; Plasma/Filamente/Streaks voll in der Cruise;
## Filamente monoton abklingend.
## (18) t_frac ausserhalb (0,1) => alle Gewichte exakt 0.
## (19) Integration: _process() speist die Gewichte in BEIDE
## Shader-Materials auf gemeinsamer Zeitbasis (§8).
## (20) Option AUS tötet ALLE 6.73-Layer (verborgen + Gewichte 0 —
## Prompt-Pflicht).
## (21) Oktaven-Schalter: warp_fx_4k_sharp true => 5, false => 2.
##
## Kein `class_name` (headless-freundlich).


## v0.1.6.71 (Prompt warptunnel): Checks (10)/(11) unten. Der Preload von
## warp_fx.gd ist ZYKELFREI (warp_fx -> controls_config -> locales; das
## Zirkel-Verbot oben gilt nur fuer warp_hud.gd selbst) — gleiches Muster
## wie der CONTROLS-Zugriff in controls_menu.gd.
const WARP_FX := preload("res://scripts/warp_fx.gd")
const CONTROLS := preload("res://scripts/controls_config.gd")
## v0.1.6.73 (Prompt cinematic_plasma): die PUREn visuellen Layer-
## Gewichte — zyklfreier Preload (warp_visual_weights.gd hat KEINE
## Preloads; Checks (15)-(18)).
const VISUAL_WEIGHTS := preload("res://scripts/warp_visual_weights.gd")
## v0.1.6.74 (Prompt cinematic_plasma): Debug-Preview (Env-Gate
## RAGESPACE_WARP_DEBUG) — Check (23) instantiiert sie headless.
const WARP_DEBUG_PREVIEW := preload("res://scripts/warp_debug_preview.gd")

## Die getestete Warp-HUD-Instanz (via setup()).
var _hud = null


func setup(hud) -> void:
	_hud = hud


func run() -> int:
	var errors := 0
	# (1) Frische Instanz: keine Phase, keine Signatur, genau 5 aktive Phasen.
	errors += _check(_hud._phase == "", "WARP: frische Instanz hat keine Phase")
	errors += _check(_hud._last_sig == "", "WARP: frische Instanz hat keine Signatur")
	errors += _check(_hud.PHASE_KEYS.size() == 5, "WARP: PHASE_KEYS hat 5 aktive Phasen (aligning..dropout)")
	# (2) feed() legt Werte ab; Signatur reagiert auf den Phasenwechsel.
	_hud.feed("cruising", 12000.0, 50000.0, 0.4)
	errors += _check(_hud._phase == "cruising", "WARP: feed() setzt die Phase")
	var sig_cruise: String = _hud._signature()
	_hud.feed("decelerating", 8000.0, 20000.0, 0.7)
	errors += _check(_hud._signature() != sig_cruise, "WARP: Signatur aendert sich mit der Phase")
	# (2b) Identische Werte => identische Signatur (Anti-Flicker-Gate).
	var sig_a: String = _hud._signature()
	_hud.feed("decelerating", 8000.0, 20000.0, 0.7)
	errors += _check(_hud._signature() == sig_a, "WARP: Signatur stabil bei unveraenderten Werten")
	# (3) _quantize_speed: 0 => 0, 50-m-Stufen, monoton, negativ-sicher.
	errors += _check(_hud._quantize_speed(0.0) == 0.0, "WARP: _quantize_speed(0) = 0")
	errors += _check(_hud._quantize_speed(1234.0) == 1200.0, "WARP: _quantize_speed(1234) = 1200 (50-m-Stufe)")
	errors += _check(is_finite(_hud._quantize_speed(-50.0)), "WARP: _quantize_speed(negativ) bleibt endlich (kein Crash)")
	var speed_samples := [0.0, 100.0, 500.0, 1200.0, 5000.0]
	var speed_monotonic := true
	for i in range(1, speed_samples.size()):
		if _hud._quantize_speed(speed_samples[i]) < _hud._quantize_speed(speed_samples[i - 1]):
			speed_monotonic = false
	errors += _check(speed_monotonic, "WARP: _quantize_speed ist monoton steigend")
	# (3b) _quantize_distance: wie tactical_overlay (50 m < 10 km, 5 km darueber).
	errors += _check(_hud._quantize_distance(0.0) == 0.0, "WARP: _quantize_distance(0) = 0")
	errors += _check(_hud._quantize_distance(9999.0) == 9950.0, "WARP: _quantize_distance(9999) = 9950 (50-m-Stufe)")
	errors += _check(_hud._quantize_distance(12345.0) == 10000.0, "WARP: _quantize_distance(12345) = 10000 (5-km-Stufe)")
	# (4) Locale-Vertrag: jeder Phasen-Schluessel loest auf (nicht = Schluessel;
	# locales.gd gibt fehlende Schluessel als Schluessel zurueck).
	for phase in _hud.PHASE_KEYS:
		var key: String = _hud.PHASE_KEYS[phase]
		errors += _check(_hud.LOCALES.t(key) != key, "WARP: Locale-Schluessel %s loest auf" % key)
	# (5) Geschlossenes Panel: "idle" ist keine gezeichnete Phase (nicht in
	# PHASE_KEYS) — main.gd fuehrt idle/done, _draw bleibt dann leer.
	_hud.feed("idle", 0.0, 0.0, 0.0)
	errors += _check(not _hud.PHASE_KEYS.has(_hud._phase), "WARP: idle-Phase nicht in PHASE_KEYS (Panel bleibt zu)")
	# (6) Warp-Ziel (v0.1.6.47, 6.8s): frische Instanz ohne Ziel; set_target
	# merkt sich den Namen und die Signatur reagiert darauf (Redraw-Gate).
	errors += _check(_hud._target_label == "", "WARP: frische Instanz hat kein Warp-Ziel")
	_hud.feed("cruising", 12000.0, 50000.0, 0.4)
	var sig_without_target: String = _hud._signature()
	_hud.set_target("Sol Alpha")
	errors += _check(_hud._target_label == "Sol Alpha", "WARP: set_target() merkt sich den Namen")
	errors += _check(_hud._signature() != sig_without_target, "WARP: Signatur aendert sich mit dem Warp-Ziel")
	# Locale-Vertrag: Schluessel loest auf und %s-Formatierung nimmt den Namen an.
	var target_key := "hud.warp.target"
	errors += _check(_hud.LOCALES.t(target_key) != target_key, "WARP: Locale-Schluessel %s loest auf" % target_key)
	errors += _check(_hud.LOCALES.t(target_key, ["Sol Alpha"]).contains("Sol Alpha"), "WARP: Ziel-Zeile formatiert den Namen")
	# (7) HUD-Zaehler-Timeout (v0.1.6.65, Prompt 6.65): aktive Phase ohne
	# frischen Feed schliesst das Panel nach IDLE_TIMEOUT_S selbst — pure
	# Funktion _expire_if_stale_at(now_ms), jetzt injizierbar.
	_hud.feed("cruising", 12000.0, 50000.0, 0.4)
	_hud.set_target("Sol Alpha")
	# Unter dem Timeout: keine Aenderung (Panel bleibt offen).
	_hud._expire_if_stale_at(_hud._last_active_feed_ms + 1000)
	errors += _check(_hud._phase == "cruising", "WARP: Timeout unter IDLE_TIMEOUT_S laesst die Phase")
	# Nach Ablauf: Panel schliesst selbst (idle) + Ziel-Zeile leer.
	_hud._expire_if_stale_at(_hud._last_active_feed_ms + int(_hud.IDLE_TIMEOUT_S * 1000.0) + 1)
	errors += _check(_hud._phase == "idle", "WARP: Timeout schliesst das Panel (idle)")
	errors += _check(_hud._target_label == "", "WARP: Timeout leert die Ziel-Zeile")
	# Inaktive Phase ("idle") laeuft nicht ab (kein Reset-Spam pro Frame).
	_hud._expire_if_stale_at(_hud._last_active_feed_ms + 999999)
	errors += _check(_hud._phase == "idle", "WARP: idle-Phase laeuft nicht ab")
	# (8) Tempo-Format (v0.1.6.66, Prompt 6.66): format_speed ueber das
	# HUD-preloadete FORMAT_UTILS — AU/s-Grenze ist EIGEN
	# (SPEED_AU_THRESHOLD_MPS = 0,001 AU/s) und die AU/s-Nachkommastellen
	# adaptiv (Nullen abgeschnitten). Additionsfrei: 3-AU/s-Cruise =>
	# "3 AU/s"; 660.000 km/s (0,0044 AU/s) => "0.004 AU/s" (<= 12 Zeichen
	# — der User-Befund waren die langen km/s-Rohzahlen); 660.000 m/s =>
	# km/s-Zweig "660.0 km/s" (weit unter der AU-Schwelle); 629 m/s =>
	# "629 m/s"; exakt an der Schwelle => "0.001 AU/s".
	var fu = _hud.FORMAT_UTILS
	var three_au_mps := 448_793_612_100.0 # 3 AU/s (altes Warp-Cruise-Tempo, vormals WARP_STREAK_REF_MPS in main.gd)
	var au_cruise_str: String = fu.format_speed(three_au_mps)
	errors += _check(au_cruise_str == "3 AU/s", "FORMAT: 3 AU/s => '3 AU/s' (adaptiv, ist '%s')" % au_cruise_str)
	var au_small_str: String = fu.format_speed(660_000_000.0) # 660.000 km/s = 0,0044 AU/s
	errors += _check(au_small_str == "0.004 AU/s" and au_small_str.length() <= 12, "FORMAT: 0,0044 AU/s => '0.004 AU/s' (<= 12 Zeichen, ist '%s')" % au_small_str)
	errors += _check(fu.format_speed(660_000.0) == "660.0 km/s", "FORMAT: 660.000 m/s => '660.0 km/s' (km/s-Zweig)")
	errors += _check(fu.format_speed(629.0) == "629 m/s", "FORMAT: 629 m/s => '629 m/s' (m/s-Zweig)")
	errors += _check(fu.format_speed(fu.SPEED_AU_THRESHOLD_MPS) == "0.001 AU/s", "FORMAT: exakt an der AU-Schwelle => '0.001 AU/s'")
	# Gegenprobe: die Distanz-Formatierung bleibt unangetastet (0,1-AU-Schwelle).
	errors += _check(fu.format_distance(three_au_mps) == _hud.LOCALES.t("overview.dist_au", [3.0]), "FORMAT: format_distance unveraendert (AU-Zweig)")
	# (9) Pruef-Nebenaufgabe (v0.1.6.66): die 50-m/s-Tempo-Quantisierung ist
	# bei AU-Groezahlen ein No-op fuer die Anzeige — die feinste AU/s-
	# Anzeigestufe (0,001 AU/s ~ 1,5e8 m/s) liegt ~3 Mio. Mal ueber dem
	# Quantum. 3 AU/s ist ein exaktes 50er-Vielfaches => identisches Resultat.
	errors += _check(_hud._quantize_speed(three_au_mps) == three_au_mps, "QUANT: 3 AU/s bleibt bei 50-m/s-Quantisierung exakt gleich (No-op)")
	errors += _check(absf(_hud._quantize_speed(three_au_mps + 23.0) - (three_au_mps + 23.0)) <= _hud.QUANTUM_SPEED_MPS, "QUANT: Fehler <= 50 m/s << 0,001-AU/s-Anzeigestufe")
	# (10) Huellekurve (v0.1.6.71, Prompt warptunnel): warp_fx_hull als
	# PURE Funktion — die 4 Stuetzzeiten des Prompts + Cap-Semantik +
	# Flacker-Grenze (bei t_sec = 0 deterministisch: Flicker-Produkt = 0).
	errors += _check(absf(WARP_FX.warp_fx_hull(0.0)) <= 0.001, "HULL: t=0 => ~0")
	errors += _check(absf(WARP_FX.warp_fx_hull(0.175) - 1.0) <= 0.01, "HULL: t=17.5% => ~1 (erster Blitz)")
	errors += _check(absf(WARP_FX.warp_fx_hull(0.5, 0.0, 0.35) - 0.35) <= 0.01, "HULL: t=50% => Cruise um Cap (0.35)")
	errors += _check(WARP_FX.warp_fx_hull(1.0) == 0.0, "HULL: t=100% => 0")
	errors += _check(absf(WARP_FX.warp_fx_hull(0.5, 0.0, 1.0) - 0.5) <= 0.01, "HULL: ungekapptes Cruise = CRUISE_LEVEL (0.5)")
	var flicker_ok := true
	for flicker_t in [0.37, 1.1, 2.9, 5.5]:
		var fv: float = WARP_FX.warp_fx_hull(0.5, flicker_t, 1.0)
		flicker_ok = flicker_ok and fv >= 0.45 - 0.001 and fv <= 0.55 + 0.001
	errors += _check(flicker_ok, "HULL: Cruise-Flackern bleibt in +-10 % um 0.5")
	var ramp_ok := true
	for ramp_t in [0.04, 0.08, 0.12, 0.16]:
		ramp_ok = ramp_ok and WARP_FX.warp_fx_hull(ramp_t) < WARP_FX.warp_fx_hull(ramp_t + 0.01)
	errors += _check(ramp_ok, "HULL: Anstiegs-Rampe ist monoton steigend")
	# (11) FX-Layer (v0.1.6.71): Wegwerf-Instanz headless (GPUParticles3D-
	# Instanziierung ist headless-bewiesen sicher — das Headless-Gate baut
	# warp_fx ja bereits zurueck); alpha_cap/sharp_4k-Uniforms ueber den
	# Shader-QUELLTEXT geprueft (ein Datei-Shader exponiert .code nicht).
	var fx = WARP_FX.new()
	var fx_cam := Camera3D.new() # Referenz halten — wird separat befreit (unten)
	fx.setup(fx_cam)
	errors += _check(fx._streak_layer != null and fx._streak_rect != null and fx._streak_mat != null and fx._streak_mat.shader != null, "FX: Streak-Layer/Rect/Material/Shader gebaut")
	var shader_src := ""
	var shader_file := FileAccess.open("res://shaders/warp_streak.gdshader", FileAccess.READ)
	if shader_file != null:
		shader_src = shader_file.get_as_text()
	errors += _check(shader_src.contains("uniform float alpha_cap") and shader_src.contains("uniform float sharp_4k"), "FX: Shader deklariert alpha_cap/sharp_4k-Uniforms")
	errors += _check(fx._streak_layer.visible == false, "FX: Layer startet verborgen")
	fx.streak_progress = 0.5
	fx._process(0.016)
	errors += _check(fx._streak_layer.visible == true, "FX: Layer sichtbar bei Cruise-Intensitaet")
	CONTROLS.set_option("warp_fx_enabled", false)
	fx._process(0.016)
	errors += _check(fx._streak_layer.visible == false, "FX: Option AUS verbirgt den Layer (live)")
	CONTROLS.set_option("warp_fx_enabled", true)
	# (12) Zeit-Huelle (v0.1.6.71.1, Option A): start_effect() setzt die
	# Clock; _process() normiert die Huelle ZEIT (nicht das distanz-
	# normalisierte Server-`progress`); stop_effect() notiert die
	# gemessene Dauer fuer den naechsten Warp + resetet die Clock.
	fx.start_effect()
	errors += _check(fx._warp_start_ms > 0, "FX: start_effect() setzt _warp_start_ms (Option A)")
	# Mitten im Warp (5 s von DEFAULT_TOTAL_WARP_S 10 s => Cruise): sichtbar.
	fx._warp_start_ms = Time.get_ticks_msec() - 5000
	for _i in range(30):
		fx._process(0.05)
	errors += _check(fx._streak_layer.visible == true, "FX: Zeit-Huelle t_frac ~0.5 macht den Layer sichtbar")
	# Abgelaufen (11 s > 10 s => Huelle = 0): Layer wieder verborgen.
	fx._warp_start_ms = Time.get_ticks_msec() - 11000
	for _i in range(40):
		fx._process(0.05)
	errors += _check(fx._streak_layer.visible == false, "FX: abgelaufene Zeit-Huelle verbirgt den Layer")
	fx.stop_effect()
	errors += _check(fx._warp_start_ms == 0, "FX: stop_effect() resetet _warp_start_ms")
	errors += _check(fx._total_warp_s > 10.5, "FX: stop_effect() notiert die gemessene Dauer (~11 s)")
	# (13) 3D-Warp-Röhre (v0.1.6.72, Prompt eve_tunnel): nach setup()
	# gebaut (Kind der Kamera — Position/Rotation folgen automatisch),
	# CylinderMesh-Kennzahlen = Nutzer-Vorgabe (96/64, ohne Caps),
	# sichtbar bei Huelle > 0, verborgen bei enable-off + stop_effect();
	# der NEUE Shader deklariert seine Uniforms (Textcheck wie bei (11)).
	errors += _check(fx._tunnel != null, "TUNNEL: Röhren-Knoten nach setup() existiert")
	if fx._tunnel != null:
		var tun = fx._tunnel
		var tun_mesh = tun._mesh_instance.mesh if tun._mesh_instance != null else null
		errors += _check(tun.get_parent() == fx_cam, "TUNNEL: Röhre hängt an der Kamera (folgt Position/Rotation)")
		errors += _check(tun_mesh != null and tun_mesh.radial_segments == 96 and tun_mesh.rings == 64 and not tun_mesh.cap_top and not tun_mesh.cap_bottom, "TUNNEL: CylinderMesh 96/64 ohne Caps (Nutzer-Vorgabe)")
		# Aktive Huelle (Cruise): sichtbar. Option zuvor explizit auf
		# true (Checks 11/12 koennen sie umgeschaltet haben).
		CONTROLS.set_option("warp_fx_enabled", true)
		fx.start_effect()
		fx._warp_start_ms = Time.get_ticks_msec() - 5000
		for _i in range(30):
			fx._process(0.05)
		errors += _check(tun.visible == true, "TUNNEL: sichtbar bei Huelle > 0 (Cruise)")
		CONTROLS.set_option("warp_fx_enabled", false)
		fx._process(0.016)
		errors += _check(tun.visible == false, "TUNNEL: Option AUS verbirgt die Röhre (live)")
		CONTROLS.set_option("warp_fx_enabled", true)
		fx.stop_effect()
		errors += _check(tun.visible == false, "TUNNEL: stop_effect() verbirgt die Röhre")
	var tunnel_src := ""
	var tunnel_file := FileAccess.open("res://shaders/warp_tunnel.gdshader", FileAccess.READ)
	if tunnel_file != null:
		tunnel_src = tunnel_file.get_as_text()
	errors += _check(tunnel_src.contains("uniform float intensity") and tunnel_src.contains("uniform float alpha_cap") and tunnel_src.contains("uniform float octaves"), "TUNNEL: Shader deklariert intensity/alpha_cap/octaves")
	# (14) 6.73-Uniforms (Prompt cinematic_plasma): beide Shader
	# deklarieren ihre neuen Layer-Uniforms (Textcheck wie (11)/(13) —
	# shader_src/tunnel_src sind oben schon geladen).
	errors += _check(
			tunnel_src.contains("uniform float plasma_intensity")
			and tunnel_src.contains("uniform float filament_intensity")
			and tunnel_src.contains("uniform float flash_intensity"),
			"PLASMA: Röhren-Shader deklariert plasma/filament/flash_intensity")
	errors += _check(
			shader_src.contains("uniform float portal_intensity")
			and shader_src.contains("uniform float streak_intensity")
			and shader_src.contains("uniform float flash1_intensity")
			and shader_src.contains("uniform float flash2_intensity")
			and shader_src.contains("uniform float warp_phase"),
			"PLASMA: Streak-Shader deklariert portal/streak/flash1/flash2/warp_phase")
	# (15) Gewichte-Vertrag (warp_visual_weights.gd): all_weights()
	# liefert GENAU die 7 Shader-Uniform-Keys; alle Werte endlich und
	# in 0..1 — über die ganze Timeline (0..1 in 0.05-Schritten).
	var w_contract_ok := true
	var w_keys_ok := true
	for wt in range(0, 21):
		var w: Dictionary = VISUAL_WEIGHTS.all_weights(wt * 0.05)
		w_keys_ok = w_keys_ok and w.size() == 7
		for wkey in w:
			var wv: float = w[wkey]
			w_contract_ok = w_contract_ok and is_finite(wv) and wv >= 0.0 and wv <= 1.0
	errors += _check(w_keys_ok, "WEIGHTS: all_weights() hat genau 7 Uniform-Keys")
	errors += _check(w_contract_ok, "WEIGHTS: alle Gewichte endlich und in 0..1 (ganze Timeline)")
	# (16) Blitz-Peaks INSIDE der Section-8-Matrix-Fenster: Scan über
	# die Timeline — das Argmax jedes Blitzes liegt in 0.175-0.21
	# (Blitz 1) bzw. 0.75-0.825 (Blitz 2), Hoehe ~1; 0 ausserhalb der
	# Blitz-Fenster.
	var f1_best_t := 0.0
	var f1_best := -1.0
	var f2_best_t := 0.0
	var f2_best := -1.0
	var scan_t := 0.0
	while scan_t < 1.0:
		var f1v: float = VISUAL_WEIGHTS.flash1_intensity(scan_t)
		if f1v > f1_best:
			f1_best = f1v
			f1_best_t = scan_t
		var f2v: float = VISUAL_WEIGHTS.flash2_intensity(scan_t)
		if f2v > f2_best:
			f2_best = f2v
			f2_best_t = scan_t
		scan_t += 0.005
	errors += _check(f1_best_t >= 0.175 and f1_best_t <= 0.21 and f1_best >= 0.99, "WEIGHTS: Blitz-1-Peak (%.3f) inside Matrix-Fenster 0.175-0.21" % f1_best_t)
	errors += _check(f2_best_t >= 0.75 and f2_best_t <= 0.825 and f2_best >= 0.99, "WEIGHTS: Blitz-2-Peak (%.3f) inside Matrix-Fenster 0.75-0.825" % f2_best_t)
	errors += _check(VISUAL_WEIGHTS.flash1_intensity(0.15) == 0.0 and VISUAL_WEIGHTS.flash1_intensity(0.30) == 0.0 and VISUAL_WEIGHTS.flash2_intensity(0.70) == 0.0 and VISUAL_WEIGHTS.flash2_intensity(0.95) == 0.0, "WEIGHTS: Blitze 0 ausserhalb ihrer Fenster")
	# (17) Layer-Fenster + Monotonie: Portal steigt 0-0.10, in der
	# Cruise 0, Exit-Echo ~0.25 bei 0.87; Plasma/Filamente/Streaks 0
	# im Portal-Aufbau, voll in der Cruise, 0 nach Dissolve;
	# Filamente klingen monoton ab (Rest-Leben inklusive).
	errors += _check(VISUAL_WEIGHTS.portal_intensity(0.0) == 0.0 and VISUAL_WEIGHTS.portal_intensity(0.05) > 0.0 and VISUAL_WEIGHTS.portal_intensity(0.10) >= 0.99, "WEIGHTS: Portal steigt 0-0.10 (Aufbau)")
	errors += _check(VISUAL_WEIGHTS.portal_intensity(0.5) == 0.0 and VISUAL_WEIGHTS.portal_intensity(0.87) >= 0.24 and VISUAL_WEIGHTS.portal_intensity(0.87) <= 0.26 and VISUAL_WEIGHTS.portal_intensity(0.98) == 0.0, "WEIGHTS: Portal Cruise 0 + Exit-Echo ~0.25 bei 0.87")
	errors += _check(VISUAL_WEIGHTS.plasma_intensity(0.05) == 0.0 and VISUAL_WEIGHTS.plasma_intensity(0.5) >= 0.99 and VISUAL_WEIGHTS.plasma_intensity(0.96) == 0.0, "WEIGHTS: Plasma 0 im Aufbau, voll in Cruise, 0 nach Dissolve")
	errors += _check(VISUAL_WEIGHTS.filament_intensity(0.05) == 0.0 and VISUAL_WEIGHTS.filament_intensity(0.5) >= 0.99 and VISUAL_WEIGHTS.filament_intensity(0.75) > VISUAL_WEIGHTS.filament_intensity(0.90) and VISUAL_WEIGHTS.filament_intensity(0.90) > VISUAL_WEIGHTS.filament_intensity(0.93) and VISUAL_WEIGHTS.filament_intensity(0.98) == 0.0, "WEIGHTS: Filamente voll in Cruise, monoton abklingend, 0 nach 0.97")
	errors += _check(VISUAL_WEIGHTS.streak_intensity(0.0) == 0.0 and VISUAL_WEIGHTS.streak_intensity(0.5) >= 0.99 and VISUAL_WEIGHTS.streak_intensity(0.95) == 0.0, "WEIGHTS: Streaks 0 bei t=0, voll in Cruise, 0 nach Dissolve")
	# (18) t_frac ausserhalb (0,1) (idle/done/Abbruch) => ALLE Gewichte
	# exakt 0 (PURE-Vertrag, Kopf von warp_visual_weights.gd).
	var out_weights_ok := true
	for out_t in [-0.5, 0.0, 1.0, 1.5]:
		var ow: Dictionary = VISUAL_WEIGHTS.all_weights(out_t)
		for owkey in ow:
			out_weights_ok = out_weights_ok and ow[owkey] == 0.0
	errors += _check(out_weights_ok, "WEIGHTS: t ausserhalb (0,1) => alle Gewichte 0")
	# (19) Integration (warp_fx.gd::_process, §8): bei t_frac ~0.5
	# speist _process() die GEWICHTE in BEIDE Shader-Materials —
	# Streak-Material: streak ~1, portal 0 (nur Aufbau/Exit), warp_phase
	# ~0.5; Röhren-Material: plasma/filament ~1, flash 0. Gemeinsame
	# Zeitbasis (keine unabhängigen Effekt-Timer).
	CONTROLS.set_option("warp_fx_enabled", true)
	## Check (13)'s stop_effect() hat ~5 s gemessen (Clock stand auf
	## now-5000) => _total_warp_s ~ 5.0; fest auf 10.0 pinned, damit
	## t_frac = 5 s / 10 s = 0.5 (Cruise) DETERMINISTISCH bleibt.
	fx._total_warp_s = 10.0
	fx.start_effect()
	fx._warp_start_ms = Time.get_ticks_msec() - 5000
	for _i in range(30):
		fx._process(0.05)
	errors += _check(float(fx._streak_mat.get_shader_parameter("streak_intensity")) >= 0.99, "FX73: streak_intensity ~1 bei t_frac 0.5")
	errors += _check(float(fx._streak_mat.get_shader_parameter("portal_intensity")) == 0.0, "FX73: portal_intensity 0 in der Cruise")
	errors += _check(absf(float(fx._streak_mat.get_shader_parameter("warp_phase")) - 0.5) <= 0.02, "FX73: warp_phase folgt t_frac (~0.5)")
	var tun73 = fx._tunnel
	if tun73 != null:
		errors += _check(float(tun73._mat.get_shader_parameter("plasma_intensity")) >= 0.99 and float(tun73._mat.get_shader_parameter("filament_intensity")) >= 0.99 and float(tun73._mat.get_shader_parameter("flash_intensity")) == 0.0, "TUNNEL73: plasma/filament ~1, flash 0 bei t_frac 0.5")
		# (20) Option AUS tötet ALLE 6.73-Layer (Prompt-Pflicht):
		# _process() fährt in den Früh-Abzweig — beide Layer verborgen,
		# Röhren-Uniforms plasma/filament/flash exakt 0 (set_hull ohne
		# Weights-Dictionary).
		CONTROLS.set_option("warp_fx_enabled", false)
		fx._process(0.016)
		errors += _check(fx._streak_layer.visible == false and tun73.visible == false, "FX73: Option AUS verbirgt Streak-Layer + Röhre")
		errors += _check(float(tun73._mat.get_shader_parameter("plasma_intensity")) == 0.0 and float(tun73._mat.get_shader_parameter("filament_intensity")) == 0.0 and float(tun73._mat.get_shader_parameter("flash_intensity")) == 0.0, "FX73: Option AUS => alle Röhren-Layer-Gewichte 0")
		CONTROLS.set_option("warp_fx_enabled", true)
		# (21) Oktaven-Schalter (§7): warp_fx_4k_sharp true => 5
		# Oktaven (cinematic), false => 2 (performance) — landet als
		# Uniform "octaves" in der Röhre.
		CONTROLS.set_option("warp_fx_4k_sharp", true)
		fx._process(0.016)
		errors += _check(float(tun73._mat.get_shader_parameter("octaves")) == 5.0, "FX73: 4k_sharp AN => octaves 5")
		CONTROLS.set_option("warp_fx_4k_sharp", false)
		fx._process(0.016)
		errors += _check(float(tun73._mat.get_shader_parameter("octaves")) == 2.0, "FX73: 4k_sharp AUS => octaves 2")
		CONTROLS.set_option("warp_fx_4k_sharp", true)
	fx.stop_effect()
	# (22) Section-11-Punkt 8 (Prompt 6.73): Nach Warp-Ende sind ALLE
	# neuen Layer vollständig zurückgesetzt — beide Layer verborgen
	# und die Röhren-Layer-Gewichte exakt 0. stop_effect() ruft
	# set_hull() OHNE Weights-Dict auf (Dictionary-Defaults 0.0);
	# die Folgetakt-_process()-Frames laufen mit t_frac 0
	# (streak_progress resetet) => stabiler Ruhestand. (Die Streak-
	# Material-Uniforms werden im verborgenen Zustand nicht mehr
	# gezeichnet; ab dem ersten sichtbaren Frame des nächsten Warps
	# speist _process() sie frisch aus all_weights(t_frac) — keine
	# Sicht-Auswirkung.)
	for _i in range(5):
		fx._process(0.05)
	errors += _check(fx._streak_layer.visible == false, "RESET: Streak-Layer nach Warp-Ende verborgen")
	if fx._tunnel != null:
		var tun_reset = fx._tunnel
		errors += _check(tun_reset.visible == false, "RESET: Röhre nach Warp-Ende verborgen")
		errors += _check(float(tun_reset._mat.get_shader_parameter("plasma_intensity")) == 0.0 and float(tun_reset._mat.get_shader_parameter("filament_intensity")) == 0.0 and float(tun_reset._mat.get_shader_parameter("flash_intensity")) == 0.0, "RESET: Röhren-Layer-Gewichte (plasma/filament/flash) exakt 0 nach Warp-Ende")
	# Wegwerf-Instanz sofort freigeben (Node.free) — INKLUSIVE der losen
	# Kamera (Eltern der Partikel/Licht; fx.free erreicht sie nicht),
	# sonst leiden am Prozess-Exit RIDs (DummyShader/DummyMaterial/
	# Instance/Camera im Gate-Log).
	# (23) Debug-Preview (v0.1.6.74, Env RAGESPACE_WARP_DEBUG): Wegwerf-
	# Instanz headless — Röhre (DIESELBE warp_tunnel.gd) + Streak-Material
	# (DERSELBE warp_streak.gdshader) + UI existieren; Isolations-Modus
	# setzt genau EIN Layer-Gewicht auf 1; set_debug_uniforms schreibt die
	# Tuning-Uniforms; Combined nutzt DIESELBE all_weights-Matrix wie das
	# Spiel (keine zweite Timeline).
	var preview = WARP_DEBUG_PREVIEW.new()
	var preview_cam := Camera3D.new()
	preview.setup(preview_cam)
	errors += _check(preview._tunnel != null and preview._tunnel._mesh_instance != null and preview._streak_mat != null and preview._streak_mat.shader != null, "PREVIEW: Röhre + Streak-Material nach setup() gebaut")
	preview._playing = false
	preview._layer_mode = 0
	var iso_w: Dictionary = preview._weights_for(0.5)
	errors += _check(float(iso_w["plasma_intensity"]) == 1.0 and float(iso_w["streak_intensity"]) == 0.0 and float(iso_w["flash1_intensity"]) == 0.0 and float(iso_w["portal_intensity"]) == 0.0, "PREVIEW: Plasma-Isolation setzt nur plasma_intensity auf 1")
	preview._params["flash_gain"] = 0.0
	var iso_flash: Dictionary = preview._weights_for(0.19)
	errors += _check(float(iso_flash["flash1_intensity"]) == 0.0 and float(iso_flash["flash_intensity"]) == 0.0, "PREVIEW: flash_gain=0 dämpft alle Blitz-Gewichte")
	preview._params["flash_gain"] = 1.0
	preview._tunnel.set_debug_uniforms({"plasma_density": 1.5, "debug_time": 2.5})
	errors += _check(float(preview._tunnel._mat.get_shader_parameter("plasma_density")) == 1.5 and float(preview._tunnel._mat.get_shader_parameter("debug_time")) == 2.5, "PREVIEW: set_debug_uniforms schreibt Tuning-Uniforms")
	preview._layer_mode = preview.LAYER_COMBINED
	preview._t = 0.5
	preview._process(0.016)
	errors += _check(float(preview._streak_mat.get_shader_parameter("streak_intensity")) >= 0.99 and float(preview._streak_mat.get_shader_parameter("debug_time")) == 0.0, "PREVIEW: Combined-Modus speist all_weights (streak ~1 bei t 0.5)")
	preview.free()
	preview_cam.free()

	fx.free()
	fx_cam.free()
	print("[WARP-SELFTEST] Fehler: %d" % errors)
	return errors


func _check(condition: bool, label: String) -> int:
	if not condition:
		print("[WARP-SELFTEST] FEHLER: %s" % label)
		return 1
	return 0