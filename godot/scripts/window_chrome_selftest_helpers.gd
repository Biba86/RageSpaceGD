extends RefCounted
## Ausgelagerte Selbst-Test-Szenarien der Fenster-Chrome (v0.1.6.85) —
## Submodul von window_chrome_selftest.gd (450-Zeilen-Budget des Hauptmoduls;
## Aufruf: check_tooltips mitten in run() (Szenario 7), am Ende von run():
## check_resize_with_synthetic_viewport -> check_handles_at_fullsize ->
## check_fix_state_scaling). Deckt ab:
##   7: Tooltip-Optik der Schnellaktionen (Helper-Konstanten, StyleBox-Vertrag,
##      Button-Overrides, Schriftgroesse) — unveraendert aus dem Hauptmodul
##      ausgelagert (450-Zeilen-Budget),
##   14: Viewport-Obergrenze statt fester MAX_SIZE (synthetische Viewports,
##       pure _anchored_resize_rect()) — Wachsen ueber 900x800, Viewport-Clamp
##       bei großem Viewport, Kleinst-Viewport-Regel (Achsmaß < MIN_SIZE =>
##       MIN_SIZE gewinnt, Fenster darf ueberstehen; Grenzfall >= nailt die
##       Schwelle),
##   15: Handle-Geometrie bei synthetischer Vollgroesse 1920x1080 (eigenes
##       RESIZE_HANDLES-Modul — das Layout der Live-Chrome bleibt unangetastet),
##   16: Fix-State (Pin) skaliert proportional bei Viewport-Verkleinerung.
## Das Ausgabe-Format bleibt der stabile Vertrag "[OVERVIEW-CHROME-SELFTEST]".
##
## Kein `class_name` (headless-freundlich, Muster wie window_chrome_selftest.gd).

const CHROME := preload("res://scripts/window_chrome.gd")
const RESIZE_HANDLES := preload("res://scripts/window_resize_handles.gd")
const TOOLTIP_STYLE := preload("res://scripts/tooltip_style.gd")


## Szenario 14: _anchored_resize_rect() gegen synthetische Viewports (pure
## Funktion — headless-stabil, unabhaengig vom echten 64x64-Viewport).
func check_resize_with_synthetic_viewport(chrome) -> int:
	var errors := 0
	var R := RESIZE_HANDLES
	var big_vp := Vector2(2560.0, 1440.0)
	var start := Rect2(500.0, 400.0, 400.0, 300.0)
	# 14a: Wachsen ueber die alte feste MAX_SIZE (900x800) hinaus — nur der
	# Viewport begrenzt; y bleibt an der Viewport-Kante (1440 - 400 = 1040).
	var grown: Rect2 = chrome._anchored_resize_rect(start, Vector2.ZERO, Vector2(1500.0, 900.0), R.DIR_BOTTOM_RIGHT, big_vp)
	errors += _check(grown == Rect2(500.0, 400.0, 1900.0, 1040.0), "Chrome14a: Resize waechst ueber alte MAX_SIZE (Goldwert 1900x1040 @ QHD)")
	# 14b: Riesiges Delta — der Viewport-Clamp bleibt die Obergrenze.
	var clamped: Rect2 = chrome._anchored_resize_rect(start, Vector2.ZERO, Vector2(5000.0, 5000.0), R.DIR_BOTTOM_RIGHT, big_vp)
	errors += _check(clamped.end.x == big_vp.x and clamped.end.y == big_vp.y and clamped.size.x >= CHROME.MIN_SIZE.x and clamped.size.y >= CHROME.MIN_SIZE.y, "Chrome14b: Viewport-Clamp haelt die Obergrenze (end == 2560x1440)")
	# 14c: Kleinst-Viewport-Regel — Achsmaß < MIN_SIZE (headlesstypisch 64x64):
	# der Viewport-Clamp greift NICHT, MIN_SIZE gewinnt (ein alter Clamp haette
	# w auf 64 - 10 = 54 gezogen); das Fenster ragt ueber den Viewport hinaus.
	var tiny := Rect2(10.0, 10.0, 300.0, 300.0)
	var tiny_resized: Rect2 = chrome._anchored_resize_rect(tiny, Vector2.ZERO, Vector2(-250.0, -250.0), R.DIR_BOTTOM_RIGHT, Vector2(64.0, 64.0))
	errors += _check(tiny_resized.size == CHROME.MIN_SIZE and tiny_resized.end.x > 64.0 and tiny_resized.end.y > 64.0, "Chrome14c: Kleinst-Viewport => MIN_SIZE gewinnt, ohne Viewport-Clamp (Ueberstand ok)")
	# 14d: Grenzfall der Schwelle — Achsmaß == MIN_SIZE clamped, darunter nicht.
	var edge_start := Rect2(10.0, 10.0, 50.0, 50.0)
	var at_min: Rect2 = chrome._anchored_resize_rect(edge_start, Vector2.ZERO, Vector2(1000.0, 0.0), R.DIR_BOTTOM_RIGHT, Vector2(200.0, 400.0))
	var below_min: Rect2 = chrome._anchored_resize_rect(edge_start, Vector2.ZERO, Vector2(1000.0, 0.0), R.DIR_BOTTOM_RIGHT, Vector2(199.0, 400.0))
	errors += _check(at_min.size.x == 190.0 and below_min.size.x == 1050.0, "Chrome14d: Schwelle >= MIN_SIZE (200 clamped, 199 nicht)")
	return errors


## Szenario 15: alle acht Hitbereiche liegen bei synthetischer Vollgroesse
## 1920x1080 vollstaendig im Fenster-Rekt (0,0)-(1920,1080). Eigenes
## RESIZE_HANDLES-Modul (das Layout der Live-Chrome bleibt unangetastet);
## reiner Geometriepfad, kein _place_rect(), kein DisplayServer.
func check_handles_at_fullsize(chrome) -> int:
	var errors := 0
	var synth := Vector2(1920.0, 1080.0)
	var handles_mod = RESIZE_HANDLES.new()
	chrome.add_child(handles_mod)
	handles_mod.setup()
	handles_mod.layout(synth.x, synth.y)
	errors += _check(_handles_inside_rect(Rect2(Vector2.ZERO, synth), handles_mod), "Chrome15: Alle 8 Resize-Handles im Fenster bei 1920x1080")
	var grip: Control = handles_mod.get_handle(RESIZE_HANDLES.DIR_BOTTOM_RIGHT)
	errors += _check(absf(grip.position.x + grip.size.x - synth.x) < 0.01 and absf(grip.position.y + grip.size.y - synth.y) < 0.01, "Chrome15: BR-Griff buendig mit der Ecke (1920,1080)")
	chrome.remove_child(handles_mod)
	handles_mod.free()
	return errors


## Szenario 16: Pin-Fix-State (Viewport-%) skaliert proportional — Fix bei
## 1920x1080, Wiederherstellung bei 1280x720 (Toleranz 2 px-Rounding).
## _fixed_state wird VOR dem einzigen _fixed_rect_for()-Aufruf gesetzt und
## danach auf den vorherigen Wert zurueckgesetzt (guarantierte
## Wiederherstellung — unabhaengig davon, ob vorher ein Fix-State lief).
func check_fix_state_scaling(chrome) -> int:
	var vp_a := Vector2(1920.0, 1080.0)
	var vp_b := Vector2(1280.0, 720.0)
	var rect_a := Rect2(Vector2(vp_a.x * 0.25, vp_a.y * 0.2), Vector2(vp_a.x * 0.5, vp_a.y * 0.6))
	var fixed: Dictionary = chrome._rect_to_fixed(rect_a, vp_a)
	var prev_fixed: Dictionary = chrome._fixed_state
	chrome._fixed_state = fixed
	var restored: Rect2 = chrome._fixed_rect_for(vp_b)
	chrome._fixed_state = prev_fixed
	var ok := absf(restored.position.x - vp_b.x * 0.25) <= 2.0 and absf(restored.position.y - vp_b.y * 0.2) <= 2.0 \
			and absf(restored.size.x - vp_b.x * 0.5) <= 2.0 and absf(restored.size.y - vp_b.y * 0.6) <= 2.0
	return _check(ok, "Chrome16: Fix-State skaliert proportional (1920x1080 -> 1280x720)")


## Szenario 7 (v0.1.6.21): Tooltip-Checks fuer die Schnellaktionen. (1)
## Helper-Konstanten = Design-Vertrag, (2) make_stylebox() erfuellt ihn
## (Flaeche #1d2c3a, 1-px-Rand #8ce4ff, Radius 2, Innenabstand 6), (3)
## jeder Schnellaktions-Button traegt ein tooltip_panel-Override mit
## Flaeche + Rand, (4) sein tooltip_label-Override entspricht der
## aktuellen Panel-Schriftgroesse (nie hartkodiert). Unveraendert aus
## window_chrome_selftest.gd ausgelagert (450-Zeilen-Budget).
func check_tooltips(panel) -> int:
	var errors := 0
	errors += _check(TOOLTIP_STYLE.TOOLTIP_BG == Color("#1d2c3a") and TOOLTIP_STYLE.TOOLTIP_BORDER == Color("#8ce4ff") and TOOLTIP_STYLE.TOOLTIP_BORDER_W == 1 and TOOLTIP_STYLE.TOOLTIP_RADIUS == 2 and TOOLTIP_STYLE.TOOLTIP_MARGIN == 6, "Tooltip: Helper-Konstanten (#1d2c3a/#8ce4ff/1/2/6)")
	var box: StyleBoxFlat = TOOLTIP_STYLE.make_stylebox()
	errors += _check(box.bg_color == Color("#1d2c3a") and box.border_color == Color("#8ce4ff") and box.border_width_left == 1 and box.border_width_top == 1 and box.border_width_right == 1 and box.border_width_bottom == 1 and box.corner_radius_top_left == 2 and box.corner_radius_top_right == 2 and box.corner_radius_bottom_left == 2 and box.corner_radius_bottom_right == 2 and box.content_margin_left == 6 and box.content_margin_top == 6 and box.content_margin_right == 6 and box.content_margin_bottom == 6, "Tooltip: make_stylebox()-Vertrag")
	var font_size: int = panel.get_theme_font_size("font_size")
	for button in panel._quick_buttons:
		var sb: StyleBox = button.get_theme_stylebox("tooltip_panel")
		var flat := sb as StyleBoxFlat
		var styled: bool = button.has_theme_stylebox_override("tooltip_panel") and flat != null
		if styled:
			styled = flat.bg_color == Color("#1d2c3a") and flat.border_color == Color("#8ce4ff") and flat.border_width_left == 1 and flat.border_width_top == 1 and flat.border_width_right == 1 and flat.border_width_bottom == 1
		errors += _check(styled, "Tooltip: tooltip_panel-Override (Flaeche + 1-px-Rand)")
		errors += _check(button.has_theme_font_size_override("tooltip_label") and button.get_theme_font_size("tooltip_label") == font_size, "Tooltip: tooltip_label == Panel-Schriftgroesse")
	return errors


## Prueft (rein): alle acht Hitbereiche des Moduls liegen im Rekt.
func _handles_inside_rect(rect: Rect2, handles_mod) -> bool:
	for direction: int in [RESIZE_HANDLES.DIR_LEFT, RESIZE_HANDLES.DIR_RIGHT, RESIZE_HANDLES.DIR_TOP, RESIZE_HANDLES.DIR_BOTTOM, RESIZE_HANDLES.DIR_TOP_LEFT, RESIZE_HANDLES.DIR_TOP_RIGHT, RESIZE_HANDLES.DIR_BOTTOM_LEFT, RESIZE_HANDLES.DIR_BOTTOM_RIGHT]:
		var handle: Control = handles_mod.get_handle(direction)
		if handle.position.x < rect.position.x - 0.01 or handle.position.y < rect.position.y - 0.01:
			return false
		if handle.position.x + handle.size.x > rect.end.x + 0.01 or handle.position.y + handle.size.y > rect.end.y + 0.01:
			return false
	return true


func _check(condition: bool, label: String) -> int:
	if not condition:
		print("[OVERVIEW-CHROME-SELFTEST] FEHLER: %s" % label)
		return 1
	return 0