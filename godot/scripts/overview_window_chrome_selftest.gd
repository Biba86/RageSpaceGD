extends RefCounted
## Selbst-Test der Fenster-Chrome (godot/scripts/overview_window_chrome.gd;
## Prompt 6.11 Follow-up, v0.1.6.11) — ausgelagert wegen des 450-Zeilen-
## Dateilimits. Aufgerufen aus overview_panel.gd::_ready (Env
## RAGESPACE_OVERVIEW_SELFTEST): preload -> new() -> setup(chrome) ->
## await run(). Die Chrome-Instanz wird direkt angesteuert (GDScript
## -Member sind Konvention, keine Sperre); Konstanten kommen per preload.
##
## Das Ausgabe-Format ist stabil: "[OVERVIEW-CHROME-SELFTEST] Fehler: N"
## (Bestandenes Log-Scraping). Deckt ab: Clamp/Pin-Logik, Default-
## Platzierung, Fix-State-Roundtrip, Drag/Resize-Simulation, den
## Prozedural-Pfad-Smoke, Asset-Pfad-Checks, Tooltip-Optik (Szenario 7)
## sowie v0.1.6.24: Drag-Clamp + Rechts-Snap (8) und Pin/✕ end-to-end (9).
## Layout-Nacharbeit (Screenshot-Abnahme): Minimize-Collapse (10) und
## Tabelle-im-Rahmen (11).
## v0.1.6.54: Das Ende ist wieder OFFEN (Re-Open + Model-Reset) — im
## kombinierten Lauf mit RAGESPACE_RMB_SELFTEST braucht dessen Zeilen-Wartung
## ein sichtbares Panel (feed_snapshot fuettert nur bei Sichtbarkeit).
##
## Kein `class_name` (headless-freundlich, Muster wie overview_model.gd).

const CHROME := preload("res://scripts/overview_window_chrome.gd")
const TOOLTIP_STYLE := preload("res://scripts/tooltip_style.gd")

## Die unter Test stehende Chrome-Instanz (via setup).
var _chrome = null


func setup(chrome) -> void:
	_chrome = chrome


## Selbst-Test: Coroutine (wartet Frames, damit global_position nach dem
## Layout valide ist). Szenarien (Prompt 6.11 Pkt. 5): Goldwerte-Formel,
## Default-Platzierung (live), Drag -> zu -> auf => Default, Drag+Resize+Pin
## -> zu -> auf => exakter Fix-State (Grip/Leiste gesperrt), Unpin -> auf;
## danach Prozedural-Pfad-Smoke (synthetische Instanz) + Asset-Checks.
func run() -> int:
	var errors := 0
	_chrome.set_panel_size(100.0, 100.0)
	errors += _check(_chrome._panel_w == CHROME.MIN_SIZE.x and _chrome._panel_h == CHROME.MIN_SIZE.y, "Chrome: Min-Clamp")
	_chrome.set_panel_size(5000.0, 5000.0)
	errors += _check(_chrome._panel_w == CHROME.MAX_SIZE.x and _chrome._panel_h == CHROME.MAX_SIZE.y, "Chrome: Max-Clamp")
	_chrome._toggle_pin()
	errors += _check(_chrome._pinned and _chrome._strip.mouse_filter == Control.MOUSE_FILTER_IGNORE and _chrome._grip.mouse_filter == Control.MOUSE_FILTER_IGNORE, "Chrome: Pin sperrt Drag + Grip")
	_chrome._toggle_pin()
	errors += _check(not _chrome._pinned and _chrome._fixed_state.is_empty(), "Chrome: Pin geloest (Fix-State leer)")
	_chrome._float_panel_box()
	errors += _check(_chrome._floating, "Chrome: Floating (TOP_LEFT)")
	var golden: Rect2 = _chrome._default_rect_for(Vector2(1920.0, 1080.0))
	errors += _check(round(golden.position.x) == 1141.0 and round(golden.position.y) == 108.0 and golden.size == Vector2(760.0, 640.0), "Chrome: Goldwerte 1920x1080 -> (1141, 108) + 760x640")

	# 1920x1080 erzwingen (headless kann es ignorieren — dann laufen die Live-
	# Checks mit dem echten Viewport; die Goldwerte oben nailen die Formel ab).
	DisplayServer.window_set_size(Vector2i(1920, 1080))
	await _chrome.get_tree().process_frame
	await _chrome.get_tree().process_frame
	var vp: Vector2 = _chrome._viewport_size()
	var expected: Rect2 = _chrome._default_rect_for(vp)
	print("[OVERVIEW-CHROME-SELFTEST] Viewport: %dx%d" % [int(vp.x), int(vp.y)])
	if vp == Vector2(1920.0, 1080.0):
		errors += _check(round(expected.position.x) == 1141.0 and round(expected.position.y) == 108.0, "Chrome: Live-Viewport 1920x1080")

	# Szenario 1: Oeffnen => Default-Platzierung (Pos ±2 px, Groesse 760x640).
	if _chrome._panel != null:
		_chrome._panel.open_window()
	await _chrome.get_tree().process_frame
	errors += _assert_default("Chrome: Default-Platzierung (live)", expected)

	# Szenario 2: Drag -> zu -> auf => wieder Default (Manual stirbt).
	_simulate_drag(Vector2(37.0, -21.0))
	await _chrome.get_tree().process_frame
	errors += _check(_chrome._manual, "Chrome: Drag setzt Manual-Modus")
	_reopen()
	await _chrome.get_tree().process_frame
	errors += _assert_default("Chrome: Reopen nach Drag => Default", expected)

	# Szenario 3: Drag+Resize+Pin => Fix-State; zu -> auf => exakt zurueck.
	_simulate_drag(Vector2(-60.0, 40.0))
	_simulate_grip(Vector2(60.0, 30.0))
	await _chrome.get_tree().process_frame
	var pinned_rect: Rect2 = _chrome._current_rect()
	_chrome._toggle_pin()
	errors += _check(_chrome._pinned and not _chrome._fixed_state.is_empty(), "Chrome: Pin capturiert Fix-State")
	errors += _check(_chrome._strip.mouse_filter == Control.MOUSE_FILTER_IGNORE and _chrome._grip.mouse_filter == Control.MOUSE_FILTER_IGNORE, "Chrome: Pin sperrt Strip + Grip")
	var restored: Rect2 = _chrome._fixed_rect_for(_chrome._viewport_size())
	errors += _check(restored.size == pinned_rect.size and restored.position.distance_to(pinned_rect.position) <= 1.0, "Chrome: Fix-State Roundtrip (% -> px)")
	_reopen()
	await _chrome.get_tree().process_frame
	var pos: Vector2 = _chrome._panel_box.global_position
	errors += _check(absf(pos.x - pinned_rect.position.x) <= 2.0 and absf(pos.y - pinned_rect.position.y) <= 2.0 and _chrome._panel_w == pinned_rect.size.x and _chrome._panel_h == pinned_rect.size.y, "Chrome: Reopen bei Pin => exakter Fix-State")
	var size_before := Vector2(_chrome._panel_w, _chrome._panel_h)
	_simulate_grip(Vector2(50.0, 50.0))
	_simulate_drag(Vector2(10.0, 10.0))
	errors += _check(Vector2(_chrome._panel_w, _chrome._panel_h) == size_before and not _chrome._manual, "Chrome: Pin => Grip + Strip IGNORE")

	# Szenario 4: Unpin -> zu -> auf => wieder Default.
	_chrome._toggle_pin()
	errors += _check(not _chrome._pinned and _chrome._fixed_state.is_empty(), "Chrome: Unpin loescht Fix-State")
	errors += _check(_chrome._strip.mouse_filter == Control.MOUSE_FILTER_STOP and _chrome._grip.mouse_filter == Control.MOUSE_FILTER_STOP, "Chrome: Unpin gibt Strip + Grip frei")
	_reopen()
	await _chrome.get_tree().process_frame
	errors += _assert_default("Chrome: Reopen nach Unpin => Default", expected)

	# Szenario 5 (6.11 Follow-up, seit 6.6c synthetisch): Prozedural-Pfad-
	# Smoke auf einer zweiten Chrome-Instanz (asset_path=false) — unabhaengig
	# vom aktiven Pfad der Live-Chrome. Strip = 44 px fest, Fallback-Buttons
	# im Band-Rechteck geclampt (auch bei Min/Max), margin_top fix.
	var proc := CHROME.new()
	var proc_box := Control.new()
	var proc_content := MarginContainer.new()
	_chrome.add_child(proc)
	proc.build(null, proc_box, proc_content, 520.0, CHROME.BASE_H, 52, false)
	proc.set_panel_size(700.0, 700.0)
	errors += _check(proc._strip.size.y == CHROME.PROCEDURAL_BAND_H, "Chrome: Prozedural-Strip 44 px fest")
	errors += _check(_buttons_inside_band(proc), "Chrome: Fallback-Buttons im Titelband (700 px)")
	var margin_fixed: int = proc_content.get_theme_constant("margin_top")
	proc.set_panel_size(CHROME.MIN_SIZE.x, CHROME.MIN_SIZE.y)
	errors += _check(_buttons_inside_band(proc), "Chrome: Fallback-Buttons im Titelband (Min-Clamp)")
	proc.set_panel_size(CHROME.MAX_SIZE.x, CHROME.MAX_SIZE.y)
	errors += _check(_buttons_inside_band(proc), "Chrome: Fallback-Buttons im Titelband (Max-Clamp)")
	errors += _check(proc_content.get_theme_constant("margin_top") == margin_fixed, "Chrome: Prozedural margin_top fix (kein Resize-Skalen)")
	_chrome.remove_child(proc)
	proc.free()
	# build() parentet Box/Content nicht — die Orphans hier selbst freeen.
	proc_box.free()
	proc_content.free()

	# Szenario 6 (v0.1.6.16/6.6c): Asset-Pfad — der Drag-Strip folgt der
	# Titelband-Fraktion (skaliert mit der Hoehe), die Icon-Buttons liegen
	# vollstaendig darin. Laeuft nur, wenn das SVG-Asset wirklich lud.
	if not _chrome._procedural_frame:
		errors += _check(absf(_chrome._strip.size.y - _chrome._panel_h * CHROME.TITLE_BAND_FRAC) < 0.5, "Chrome: Asset-Strip = Titelband-Fraktion")
		errors += _check(_chrome._pin_button.position.y + _chrome._pin_button.size.y <= _chrome._strip.size.y + 0.5 and _chrome._close_button.position.y + _chrome._close_button.size.y <= _chrome._strip.size.y + 0.5, "Chrome: Icon-Buttons im Asset-Titelband")
	else:
		print("[OVERVIEW-CHROME-SELFTEST] Hinweis: SVG-Frame nicht geladen (Import fehlt?) — Szenario 6 (Asset-Pfad) uebersprungen")

	# Szenario 7 (v0.1.6.21): Tooltip-Optik der Schnellaktionen der
	# Auswahl-Box — Helper-Konstanten + StyleBox-Vertrag, tooltip_panel-
	# Override je Button, tooltip_label == aktuelle Panel-Schriftgroesse.
	if _chrome._panel != null:
		errors += _check_tooltips(_chrome._panel)

	# Szenario 8 (v0.1.6.24 Bug 2+3): Drag-Clamp + Rechts-Snap ueber den
	# realen _input()-Pfad. Headless meldet 64x64 (kleiner als das Panel) —
	# Test-Chirurgie: _panel_w/_panel_h temporär unter die Viewport-Grenze,
	# damit Clamp-/Snap-Schienen auch headless laufen (im echten Fenster
	# passt das Panel ohnehin hinein).
	var vp8: Vector2 = _chrome._viewport_size()
	_reopen()
	await _chrome.get_tree().process_frame
	_chrome._panel_w = 40.0
	_chrome._panel_h = 40.0
	_simulate_drag(Vector2(5000.0, 0.0))
	await _chrome.get_tree().process_frame
	var pos8: Vector2 = _chrome._panel_box.global_position
	var snap_x: float = vp8.x - _chrome._panel_w - CHROME.EDGE_SNAP_PX
	errors += _check(absf(pos8.x - snap_x) <= 1.0 and pos8.y <= maxf(0.0, vp8.y - _chrome._panel_h) + 1.0, "Chrome: Drag-Clamp + Rechts-Snap (10 px)")
	# Resize-Clamp als pure Funktion (viewport-unabhaengig deterministisch):
	var t8: Vector2 = _chrome._clamp_resize_target(Vector2(5000.0, 5000.0), Vector2(100.0, 50.0), Vector2(800.0, 600.0))
	errors += _check(t8 == Vector2(700.0, 550.0), "Chrome: Resize-Clamp (pure, 800x600 @ 100/50)")

	# Szenario 9 (v0.1.6.24 Bug 5): Pin/✕ end-to-end — das pressed-Signal
	# treibt den Zustand: Pin fixiert/entfixiert (Strip+Grip), ✕ schliesst.
	# (_reopen verwirft die Szenario-8-Chirurgie und stellt die Default-Geometrie her.)
	_reopen()
	await _chrome.get_tree().process_frame
	_chrome._pin_button.pressed.emit()
	errors += _check(_chrome._pinned and _chrome._strip.mouse_filter == Control.MOUSE_FILTER_IGNORE and _chrome._grip.mouse_filter == Control.MOUSE_FILTER_IGNORE, "Chrome: Pin-Button pressed => fixiert")
	_chrome._pin_button.pressed.emit()
	errors += _check(not _chrome._pinned and _chrome._fixed_state.is_empty() and _chrome._strip.mouse_filter == Control.MOUSE_FILTER_STOP, "Chrome: Pin-Button pressed (2.) => entfixiert")
	_chrome._close_button.pressed.emit()
	errors += _check(_chrome._panel != null and not _chrome._panel.visible, "Chrome: Close-Button pressed => Fenster zu")
	# Szenario 10 (Layout-Nacharbeit): Minimize (Referenz-Button 2/3) klappt
	# das Fenster auf das Titelband zusammen; der zweite Klick stellt die
	# Hoehe wieder her (Pin/Resize/Clamp bleiben unangetastet).
	_reopen()
	await _chrome.get_tree().process_frame
	var h10: float = _chrome._panel_h
	_chrome._min_button.pressed.emit()
	errors += _check(_chrome._minimized and not _chrome._content.visible and _chrome._panel_h == CHROME.PROCEDURAL_BAND_H, "Chrome: Minimize => Titelband")
	_chrome._min_button.pressed.emit()
	errors += _check(not _chrome._minimized and _chrome._content.visible and _chrome._panel_h == h10, "Chrome: MinimizeRestore => Hoehe zurueck")
	# Szenario 11 (Layout-Nacharbeit): Tabelle bleibt im Rahmen — der
	# Tabellen-Scrollcontainer liegt vollstaendig in der Panel-Box
	# (Default UND Min-Clamp) und Kopfzeile/Zeilenliste teilen die
	# gemeinsame Breite (1:1-Alignment der Spalten).
	if _chrome._panel != null:
		errors += _check_table_inside(_chrome._panel, "Chrome: Tabelle im Rahmen (Default)")
		_chrome.set_panel_size(CHROME.MIN_SIZE.x, CHROME.MIN_SIZE.y)
		await _chrome.get_tree().process_frame
		errors += _check_table_inside(_chrome._panel, "Chrome: Tabelle im Rahmen (Min)")

	# WHY Re-Open + Model-Reset statt close_window() (v0.1.6.54): Szenario 9
	# laesst das Panel bewusst zu — im Einzel-Lauf ist das gleichgueltig, im
	# KOMBINIerten Lauf (zusaetzlich RAGESPACE_RMB_SELFTEST=1) haengt der RMB-
	# Selbsttest parallel und wartet auf Zeilen; feed_snapshot() fuettert nur
	# bei Sichtbarkeit, ein zurueckgelassenes geschlossenes Panel liess den
	# RMB-Zeilen-Wait verhungern ("keine Zeilen nach 15000 ms", v0.1.6.53-
	# Bekannterbefund). Derselbe _reopen()-Pfad wie Szenario 2-4/8 + Model-
	# Reset (menu_open=false, Zeilen leer), damit der naechste Selbsttest in
	# derselben Prozess-Session sauber startet.
	if _chrome._panel != null:
		_reopen()
		_chrome._panel._model.reset()
	_chrome.set_panel_size(520.0, CHROME.BASE_H)
	print("[OVERVIEW-CHROME-SELFTEST] Fehler: %d" % errors)
	return errors


## Layout-Nacharbeit: der Tabellen-Scrollcontainer liegt vollstaendig in
## der Panel-Box (nichts wird ueber den Rahmen gezeichnet), und Kopfzeile +
## Zeilenliste teilen die gemeinsame Breite des table_box.
func _check_table_inside(panel, label: String) -> int:
	var box: Rect2 = panel._panel_box.get_global_rect()
	var scroll: Rect2 = panel._table_scroll.get_global_rect()
	var inside: bool = scroll.position.x >= box.position.x - 0.5 \
		and scroll.end.x <= box.end.x + 0.5 \
		and scroll.end.y <= box.end.y + 0.5
	var aligned: bool = absf(panel._header_row.size.x - panel._row_list.size.x) < 1.0
	return _check(inside and aligned, label)


## Oeffnungs-Zyklus ueber den realen Panel-Pfad (open_window platziert neu).
func _reopen() -> void:
	if _chrome._panel != null:
		_chrome._panel.close_window()
		_chrome._panel.open_window()


## Prueft: Position ~= Default-Formel-Position (±2 px) und Groesse ~= Formel.
func _assert_default(label: String, expected: Rect2) -> int:
	var pos: Vector2 = _chrome._panel_box.global_position
	var near := absf(pos.x - expected.position.x) <= 2.0 and absf(pos.y - expected.position.y) <= 2.0
	var sized := absf(_chrome._panel_w - expected.size.x) <= 0.5 and absf(_chrome._panel_h - expected.size.y) <= 0.5
	return _check(near and sized, label)


## Prueft: alle drei Fallback-Buttons (Pin | Min | Close) der uebergebenen
## Chrome liegen vollstaendig im Titelband-Rechteck (0..Panelbreite x
## 0..44 px; rechtsbuendig + zentriert).
func _buttons_inside_band(chrome) -> bool:
	var width: float = chrome._panel_w
	for button in [chrome._pin_button, chrome._min_button, chrome._close_button]:
		if button.position.x < 0.0 or button.position.y < 0.0:
			return false
		if button.position.x + button.size.x > width + 0.5:
			return false
		if button.position.y + button.size.y > CHROME.PROCEDURAL_BAND_H + 0.5:
			return false
	return true


## Szenario 7 (v0.1.6.21): Tooltip-Checks fuer die Schnellaktionen. (1)
## Helper-Konstanten = Design-Vertrag, (2) make_stylebox() erfuellt ihn
## (Flaeche #1d2c3a, 1-px-Rand #8ce4ff, Radius 2, Innenabstand 6), (3)
## jeder Schnellaktions-Button traegt ein tooltip_panel-Override mit
## Flaeche + Rand, (4) sein tooltip_label-Override entspricht der
## aktuellen Panel-Schriftgroesse (nie hartkodiert).
func _check_tooltips(panel) -> int:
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


## Synthetic-Event-Helfer: LEFT-Press/Release-Fabric.
func _mb(pressed: bool) -> InputEventMouseButton:
	var mb := InputEventMouseButton.new()
	mb.button_index = MOUSE_BUTTON_LEFT
	mb.pressed = pressed
	return mb


## Simuliert einen Leisten-Drag: Press, relative Motion, Release.
func _simulate_drag(delta: Vector2) -> void:
	_chrome._on_strip_input(_mb(true))
	var motion := InputEventMouseMotion.new()
	motion.relative = delta
	_chrome._input(motion)
	_chrome._input(_mb(false))


## Simuliert einen Grip-Resize: Press, absolute Motion (Start + Delta), Release.
func _simulate_grip(delta: Vector2) -> void:
	_chrome._on_grip_input(_mb(true))
	var motion := InputEventMouseMotion.new()
	motion.global_position = _chrome._grip.get_global_mouse_position() + delta
	_chrome._input(motion)
	_chrome._input(_mb(false))


func _check(condition: bool, label: String) -> int:
	if not condition:
		print("[OVERVIEW-CHROME-SELFTEST] FEHLER: %s" % label)
		return 1
	return 0