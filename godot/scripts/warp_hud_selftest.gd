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
##
## Kein `class_name` (headless-freundlich).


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
	var three_au_mps := 448_793_612_100.0 # 3 AU/s = overview_panel.WARP_STREAK_REF_MPS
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
	print("[WARP-SELFTEST] Fehler: %d" % errors)
	return errors


func _check(condition: bool, label: String) -> int:
	if not condition:
		print("[WARP-SELFTEST] FEHLER: %s" % label)
		return 1
	return 0