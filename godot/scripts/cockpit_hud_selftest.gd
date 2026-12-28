extends RefCounted
## Selbst-Test des Cockpit-HUDs (godot/scripts/cockpit_hud.gd; Roadmap
## Prompt 6.13, v0.1.6.13) — Env-Gate RAGESPACE_HUD_SELFTEST in
## cockpit_hud.gd::_ready. Aufruf wie der Chrome-Selbsttest: new() ->
## setup(hud) -> await run(). WICHTIG: KEIN Preload von cockpit_hud.gd
## (Zirkel — das HUD preloadet dieses Skript); Konstanten kommen per
## Instanz-Zugriff (_hud.SLOT_RECTS etc.).
##
## Das Ausgabe-Format ist stabil: "[HUD-SELFTEST] Fehler: N" (Log-Scraping
## wie beim Overview-Selbsttest). Deckt ab: (1) Slot-/Regions-Konstanten
## exakt auf den Messwerten der hud.svg und vollstaendig im ViewBox-Rechteck
## 1040x116, (2) Konsolen-Geometrie-Goldwerte (CONSOLE_W_FRAC 0.62, Hoehe
## aus dem SVG-Aspekt, unten zentriert), (3) Palette = SVG-Hex-Werte,
## (4) SVG-Import-Smoke (Textur 1040x116), (5) Live-Transform nach einem
## Frame (Konsole + Slot-Platte 0 auf console_rect(viewport)).
##
## Kein `class_name` (headless-freundlich).

## Die unter Test stehende HUD-Instanz (via setup).
var _hud = null


func setup(hud) -> void:
	_hud = hud


func run() -> int:
	var errors := 0
	# (1) Konstanten: SVG-Messwerte + vollstaendig im ViewBox.
	var expected_x := [148.0, 273.0, 398.0, 523.0, 648.0, 773.0]
	var slots_ok: bool = _hud.SLOT_RECTS.size() == 6
	for i in _hud.SLOT_RECTS.size():
		var r: Rect2 = _hud.SLOT_RECTS[i]
		slots_ok = slots_ok and r.position.x == expected_x[i] and r.position.y == 83.0 and r.size == Vector2(119.0, 27.0) and _inside_viewbox(r)
	errors += _check(slots_ok, "HUD: SLOT_RECTS = SVG-Messwerte (148..773 x 83, 119x27), im ViewBox")
	errors += _check(_inside_viewbox(_hud.REGION_LEFT) and _inside_viewbox(_hud.REGION_RIGHT) and _inside_viewbox(_hud.REGION_MAIN), "HUD: TRAPEZ-/MITTE-REGIONEN im ViewBox 1040x116")
	# (2) Geometrie-Goldwerte (pure Funktion, Viewport-unabhaengig).
	var golden: Rect2 = _hud.console_rect(Vector2(1920.0, 1080.0))
	errors += _check(_hud.CONSOLE_W_FRAC == 0.62 and _hud.TEX_W == 1040.0 and _hud.TEX_H == 116.0, "HUD: CONSOLE_W_FRAC 0.62, ViewBox 1040x116")
	errors += _check(absf(golden.size.x - 1190.4) <= 0.01 and absf(golden.position.x - 364.8) <= 0.01, "HUD: Konsole 1920x1080 -> Breite 1190,4, x 364,8 (unten zentriert)")
	errors += _check(absf(golden.size.y - golden.size.x * _hud.TEX_H / _hud.TEX_W) <= 0.001 and absf(golden.position.y - (1080.0 - _hud.CONSOLE_BOTTOM_MARGIN_FRAC * 1080.0 - golden.size.y)) <= 0.001, "HUD: Hoehe = Breite * 116/1040, mit Unterrand-Marge (6.7b)")
	# (3) Palette = hex-Werte aus der hud.svg (Epsilon 1/255 pro Kanal).
	errors += _check(_color_eq(_hud.ACCENT, "#29c5ff"), "HUD: ACCENT = #29c5ff")
	errors += _check(_color_eq(_hud.ACCENT2, "#8ce4ff"), "HUD: ACCENT2 = #8ce4ff")
	errors += _check(_color_eq(_hud.GLOW2, "#9be8ff"), "HUD: GLOW2 = #9be8ff")
	errors += _check(_color_eq(_hud.PANEL_FILL, "#155382") and absf(_hud.PANEL_FILL.a - 0.58) <= 0.005, "HUD: PANEL_FILL = #155382 @ 58 %")
	errors += _check(_color_eq(_hud.TEXT_C, "#d8ecf8"), "HUD: TEXT_C = #d8ecf8")
	errors += _check(_color_eq(_hud.WARN, "#ff9a3c"), "HUD: WARN = #ff9a3c")
	errors += _check(_color_eq(_hud.GOOD, "#7ce87c"), "HUD: GOOD = #7ce87c")
	# (4) SVG-Import-Smoke (res://assets/ui/hud_console.svg).
	errors += _check(ResourceLoader.exists(_hud.CONSOLE_TEX_PATH), "HUD: %s importiert" % _hud.CONSOLE_TEX_PATH)
	var tex: Texture2D = _hud._console_bg.texture
	if tex == null:
		errors += _check(false, "HUD: Konsolen-Textur geladen")
	else:
		errors += _check(tex.get_size() == Vector2(1040.0, 116.0), "HUD: SVG-Textur 1040x116 (ist %s)" % str(tex.get_size()))
	# (5) Live-Transform nach Layout-Frames (headless-fest: echte Viewport-
	# Groesse; die Goldwerte oben nailen die Formel unabhaengig davon ab).
	await _hud.get_tree().process_frame
	await _hud.get_tree().process_frame
	var vp: Vector2 = _hud._root.size
	var rect: Rect2 = _hud.console_rect(vp)
	print("[HUD-SELFTEST] Viewport: %dx%d" % [int(vp.x), int(vp.y)])
	errors += _check(_hud._console_bg.position.distance_to(rect.position) <= 1.0 and _hud._console_bg.size.distance_to(rect.size) <= 1.0, "HUD: Konsole live = console_rect(viewport) (+-1 px)")
	# (6) v0.1.6.18 (6.7b): Sensors-Panel startet im Leerzustand (kein Ziel).
	var sensors_mod = _hud._sensors_mod
	if sensors_mod == null or not sensors_mod._sensors.has("none"):
		errors += _check(false, "HUD: Sensors-Modul initialisiert")
	else:
		errors += _check(bool(sensors_mod._sensors["none"].visible), "HUD: Sensors-Panel im Leerzustand (none-Label sichtbar)")
	var s: float = rect.size.x / _hud.TEX_W
	var slot0: Rect2 = _hud.SLOT_RECTS[0]
	var want: Vector2 = rect.position + slot0.position * s
	# Expliziter Typ statt `:=` — _hud ist ungetypt (Variant-Indexierung).
	var plate: Control = _hud._slot_plates[0]
	errors += _check(plate.position.distance_to(want) <= 1.0, "HUD: Slot-Platte 0 Position auf SVG-Transform (+-1 px)")
	errors += _check(absf(plate.size.x - slot0.size.x * s) <= 1.0 and absf(plate.size.y - slot0.size.y * s) <= 1.0, "HUD: Slot-Platte 0 Groesse = 119x27 * Scale")
	print("[HUD-SELFTEST] Fehler: %d" % errors)
	return errors


func _inside_viewbox(r: Rect2) -> bool:
	return r.position.x >= 0.0 and r.position.y >= 0.0 and r.position.x + r.size.x <= _hud.TEX_W and r.position.y + r.size.y <= _hud.TEX_H


func _color_eq(actual: Color, hex: String) -> bool:
	var expected := Color(hex)
	var eps := 1.0 / 255.0
	return absf(actual.r - expected.r) <= eps and absf(actual.g - expected.g) <= eps and absf(actual.b - expected.b) <= eps


func _check(condition: bool, label: String) -> int:
	if not condition:
		print("[HUD-SELFTEST] FEHLER: %s" % label)
		return 1
	return 0