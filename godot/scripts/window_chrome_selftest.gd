extends RefCounted
## Selbst-Test der generischen Fenster-Chrome (godot/scripts/window_chrome.gd;
## UI-Design-Grundlage Schritt 2, v0.1.6.78) — ausgelagert wegen des
## 450-Zeilen-Dateilimits. Aufgerufen aus overview_panel.gd::_ready (Env
## RAGESPACE_OVERVIEW_SELFTEST): preload -> new() -> setup(chrome, panel) ->
## await run(). Die Chrome-Instanz wird direkt angesteuert (GDScript-Member
## sind Konvention, keine Sperre); Konstanten kommen per preload.
##
## Das Ausgabe-Format ist stabil: "[OVERVIEW-CHROME-SELFTEST] Fehler: N"
## (Bestandenes Log-Scraping). Deckt ab: Clamp/Pin-Logik, Default-Platzierung,
## Fix-State-Roundtrip, Drag/Resize-Simulation, Buttons im Titelband
## (Pin | Minimize | Close), Tooltip-Optik (Szenario 7), Drag-Clamp +
## Rechts-Snap (8), Pin/✕ end-to-end (9), Minimize-Collapse + Button-Anzahl
## (10), Tabelle-im-Rahmen (11), acht-Richtungs-Resize (12) und der
## SVG-Textur-Rahmen (13, v0.1.6.83). Szenario 6 (Asset-Pfad) entfiel
## in v0.1.6.78 mit der Verallgemeinerung der Chrome.
## v0.1.6.54: Das Ende ist wieder OFFEN (Re-Open + Model-Reset) — im
## kombinierten Lauf mit RAGESPACE_RMB_SELFTEST braucht dessen Zeilen-Wartung
## ein sichtbares Panel (feed_snapshot fuettert nur bei Sichtbarkeit).
##
## Kein `class_name` (headless-freundlich, Muster wie overview_model.gd).

const CHROME := preload("res://scripts/window_chrome.gd")
const TOKENS := preload("res://scripts/ui_tokens.gd")
const TOOLTIP_STYLE := preload("res://scripts/tooltip_style.gd")

## Die unter Test stehende Chrome-Instanz (via setup).
var _chrome = null
## Host-Panel (Oeffen/Schliessen-Pfad + Member-Checks); null bei reinen
## Chrome-Laeufen ohne Panel.
var _panel = null


func setup(chrome, panel) -> void:
	_chrome = chrome
	_panel = panel


## Selbst-Test: Coroutine (wartet Frames, damit global_position nach dem
## Layout valide ist). Szenarien (Prompt 6.11 Pkt. 5): Goldwerte-Formel,
## Default-Platzierung (live), Drag -> zu -> auf => Default, Drag+Resize+Pin
## -> zu -> auf => exakter Fix-State (Grip/Leiste gesperrt), Unpin -> auf;
## danach synthetische Instanz (Strip 44 px fix, Buttons im Band).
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
	if _panel != null:
		_panel.open_window()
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
	var pos: Vector2 = _chrome.global_position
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

	# Szenario 5 (v0.1.6.78): generischer Smoke auf einer zweiten Chrome-
	# Instanz — Strip = 44 px fest, Buttons (Pin | Minimize | Close) im
	# Band-Rechteck geclampt (auch bei Min/Max), margin_top des Contents fix.
	# Die Chrome baut Rahmen + Content selbst (keine externe Box/Content-Wahl
	# wie bei der alten Uebersichts-Chrome).
	var proc := CHROME.new()
	_chrome.add_child(proc)
	proc.setup("SELFTEST", 520.0, CHROME.BASE_H)
	proc.set_panel_size(700.0, 700.0)
	errors += _check(proc._strip.size.y == TOKENS.BAND_H, "Chrome: Strip 44 px fest")
	errors += _check(_buttons_inside_band(proc), "Chrome: Buttons im Titelband (700 px)")
	var margin_fixed: int = proc.content.get_theme_constant("margin_top")
	proc.set_panel_size(CHROME.MIN_SIZE.x, CHROME.MIN_SIZE.y)
	errors += _check(_buttons_inside_band(proc), "Chrome: Buttons im Titelband (Min-Clamp)")
	proc.set_panel_size(CHROME.MAX_SIZE.x, CHROME.MAX_SIZE.y)
	errors += _check(_buttons_inside_band(proc), "Chrome: Buttons im Titelband (Max-Clamp)")
	errors += _check(proc.content.get_theme_constant("margin_top") == margin_fixed, "Chrome: margin_top fix (kein Resize-Skalen)")
	_chrome.remove_child(proc)
	proc.free()
	# Szenario 7 (v0.1.6.21): Tooltip-Optik der Schnellaktionen der
	# Auswahl-Box — Helper-Konstanten + StyleBox-Vertrag, tooltip_panel-
	# Override je Button, tooltip_label == aktuelle Panel-Schriftgroesse.
	if _panel != null:
		errors += _check_tooltips(_panel)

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
	var pos8: Vector2 = _chrome.global_position
	var snap_x: float = vp8.x - _chrome._panel_w - CHROME.EDGE_SNAP_PX
	errors += _check(absf(pos8.x - snap_x) <= 1.0 and pos8.y <= maxf(0.0, vp8.y - _chrome._panel_h) + 1.0, "Chrome: Drag-Clamp + Rechts-Snap (10 px)")
	# Resize-Clamp als pure Funktion (viewport-unabhaengig deterministisch):
	var t8: Vector2 = _chrome._clamp_resize_target(Vector2(5000.0, 5000.0), Vector2(100.0, 50.0), Vector2(800.0, 600.0))
	errors += _check(t8 == Vector2(700.0, 550.0), "Chrome: Resize-Clamp (pure, 800x600 @ 100/50)")

	# Szenario 9 (v0.1.6.24 Bug 5): Pin/✕ end-to-end — das pressed-Signal
	# treibt den Zustand: Pin fixiert/entfixiert (Strip+Grip), ✕ emittiert
	# close_requested (das Panel schliesst sich ueber das Signal).
	# (_reopen verwirft die Szenario-8-Chirurgie und stellt die Default-
	# Geometrie her.)
	_reopen()
	await _chrome.get_tree().process_frame
	_chrome._title_bar._pin_button.pressed.emit()
	errors += _check(_chrome._pinned and _chrome._strip.mouse_filter == Control.MOUSE_FILTER_IGNORE and _chrome._grip.mouse_filter == Control.MOUSE_FILTER_IGNORE, "Chrome: Pin-Button pressed => fixiert")
	_chrome._title_bar._pin_button.pressed.emit()
	errors += _check(not _chrome._pinned and _chrome._fixed_state.is_empty() and _chrome._strip.mouse_filter == Control.MOUSE_FILTER_STOP, "Chrome: Pin-Button pressed (2.) => entfixiert")
	_chrome._title_bar._close_button.pressed.emit()
	errors += _check(_panel != null and not _panel.visible, "Chrome: Close-Button pressed => Fenster zu")

	# Szenario 10 (Layout-Nacharbeit, Referenz-Set v0.1.6.77): genau drei
	# Fenster-Buttons im Titelband (Pin | Minimize | Close) + gefuelltes
	# Titel-Label; Minimize klappt das Fenster auf das Titelband zusammen,
	# der zweite Klick stellt die Hoehe wieder her (Pin/Resize/Clamp unberuehrt).
	var buttons := 0
	for child in _chrome._title_bar.get_children():
		if child is Button:
			buttons += 1
	errors += _check(buttons == 3, "Chrome: genau 3 Fenster-Buttons (Pin | Minimize | Close)")
	errors += _check(not _chrome._title_bar._title_label.text.is_empty(), "Chrome: Titel-Label gefuellt")
	var h10: float = _chrome._panel_h
	_chrome._title_bar._min_button.pressed.emit()
	errors += _check(_chrome._minimized and not _chrome.content.visible and _chrome._panel_h == TOKENS.BAND_H, "Chrome: Minimize => Titelband")
	_chrome._title_bar._min_button.pressed.emit()
	errors += _check(not _chrome._minimized and _chrome.content.visible and _chrome._panel_h == h10, "Chrome: MinimizeRestore => Hoehe zurueck")

	# Szenario 11 (Layout-Nacharbeit): Tabelle bleibt im Rahmen — der
	# Tabellen-Scrollcontainer liegt vollstaendig in der Chrome (Default UND
	# Min-Clamp) und Kopfzeile/Zeilenliste teilen die gemeinsame Breite
	# (1:1-Alignment der Spalten). Szenario 9 liess das Panel zu — fuer die
	# Live-Layout-Checks wieder oeffnen (sonst prueften wir tote Rects).
	if _panel != null:
		_reopen()
		await _chrome.get_tree().process_frame
		errors += _check_table_inside(_panel, "Chrome: Tabelle im Rahmen (Default)")
		_chrome.set_panel_size(CHROME.MIN_SIZE.x, CHROME.MIN_SIZE.y)
		await _chrome.get_tree().process_frame
		errors += _check_table_inside(_panel, "Chrome: Tabelle im Rahmen (Min)")
	# Szenario 12 (v0.1.6.79): Resize aus acht Richtungen (Submodul
	# window_resize_handles.gd). (a) Pure Anker-Mathematik fuer alle acht
	# Richtungen (Gegenstueck bleibt fest), (b) MIN/MAX- + Viewport-Clamps,
	# (c) Pin sperrt alle acht Hitbereiche (Filter + Live-Block), (d)
	# Minimize blendet alle aus / Restore aktiviert sie wieder, (e) Struktur:
	# Hitbereiche UNTER dem Titelband (Buttons nie abgefangen), (f) Live-Pfad
	# ueber das Modul-Signal (Anker-Startrect + feste Position).
	var R12 := CHROME.RESIZE_HANDLES
	var dirs12 := [R12.DIR_LEFT, R12.DIR_RIGHT, R12.DIR_TOP, R12.DIR_BOTTOM, R12.DIR_TOP_LEFT, R12.DIR_TOP_RIGHT, R12.DIR_BOTTOM_LEFT, R12.DIR_BOTTOM_RIGHT]
	var start12 := Rect2(400.0, 300.0, 400.0, 300.0)
	var vp12 := Vector2(2000.0, 2000.0)
	for case12 in [["LEFT", R12.DIR_LEFT, Vector2(-80.0, 0.0), Rect2(320.0, 300.0, 480.0, 300.0)], ["RIGHT", R12.DIR_RIGHT, Vector2(80.0, 0.0), Rect2(400.0, 300.0, 480.0, 300.0)], ["TOP", R12.DIR_TOP, Vector2(0.0, -60.0), Rect2(400.0, 240.0, 400.0, 360.0)], ["BOTTOM", R12.DIR_BOTTOM, Vector2(0.0, 60.0), Rect2(400.0, 300.0, 400.0, 360.0)], ["TOP_LEFT", R12.DIR_TOP_LEFT, Vector2(-80.0, -60.0), Rect2(320.0, 240.0, 480.0, 360.0)], ["TOP_RIGHT", R12.DIR_TOP_RIGHT, Vector2(80.0, -60.0), Rect2(400.0, 240.0, 480.0, 360.0)], ["BOTTOM_LEFT", R12.DIR_BOTTOM_LEFT, Vector2(-80.0, 60.0), Rect2(320.0, 300.0, 480.0, 360.0)], ["BOTTOM_RIGHT", R12.DIR_BOTTOM_RIGHT, Vector2(80.0, 60.0), Rect2(400.0, 300.0, 480.0, 360.0)]]:
		var got12: Rect2 = _chrome._anchored_resize_rect(start12, Vector2.ZERO, case12[2], case12[1], vp12)
		errors += _check(got12 == case12[3], "Chrome: Resize-Anker %s (Gegenstueck fest)" % case12[0])
	# Clamps: MIN links/oben (Delta nach innen), MAX (raus), Viewport links @0 / rechts @vp.
	var cl12: Rect2 = _chrome._anchored_resize_rect(start12, Vector2.ZERO, Vector2(350.0, 0.0), R12.DIR_LEFT, vp12)
	errors += _check(cl12.size.x == CHROME.MIN_SIZE.x and cl12.end.x == 800.0, "Chrome: Resize MIN-Clamp (links)")
	var ct12: Rect2 = _chrome._anchored_resize_rect(start12, Vector2.ZERO, Vector2(0.0, 350.0), R12.DIR_TOP, vp12)
	errors += _check(ct12.size.y == CHROME.MIN_SIZE.y and ct12.end.y == 600.0, "Chrome: Resize MIN-Clamp (oben)")
	var cx12: Rect2 = _chrome._anchored_resize_rect(start12, Vector2.ZERO, Vector2(2000.0, 2000.0), R12.DIR_BOTTOM_RIGHT, vp12)
	errors += _check(cx12.size == CHROME.MAX_SIZE, "Chrome: Resize MAX-Clamp (BR)")
	var vpc12 := Vector2(1000.0, 800.0)
	var vl12: Rect2 = _chrome._anchored_resize_rect(start12, Vector2.ZERO, Vector2(-900.0, 0.0), R12.DIR_LEFT, vpc12)
	errors += _check(vl12.position.x == 0.0 and vl12.end.x == 800.0, "Chrome: Resize Viewport-Clamp (links @0)")
	var vr12: Rect2 = _chrome._anchored_resize_rect(start12, Vector2.ZERO, Vector2(2000.0, 0.0), R12.DIR_RIGHT, vpc12)
	errors += _check(vr12.end.x == 1000.0, "Chrome: Resize Viewport-Clamp (rechts @vp)")
	# Pin sperrt alle acht Hitbereiche (Filter) und blockiert den Live-Resize.
	var size12 := Vector2(_chrome._panel_w, _chrome._panel_h)
	_chrome._toggle_pin()
	var locked12 := true
	for dir12 in dirs12:
		if _chrome._resize_handles.get_handle(dir12).mouse_filter != Control.MOUSE_FILTER_IGNORE:
			locked12 = false
	errors += _check(locked12 and _chrome._grip.mouse_filter == Control.MOUSE_FILTER_IGNORE, "Chrome: Pin sperrt alle 8 Hitbereiche")
	_simulate_handle(R12.DIR_BOTTOM_RIGHT, Vector2(50.0, 50.0), Vector2(60.0, 60.0))
	errors += _check(Vector2(_chrome._panel_w, _chrome._panel_h) == size12, "Chrome: Pin blockiert Live-Resize")
	_chrome._toggle_pin()
	var freed12 := true
	for dir12 in dirs12:
		if _chrome._resize_handles.get_handle(dir12).mouse_filter != Control.MOUSE_FILTER_STOP:
			freed12 = false
	errors += _check(freed12, "Chrome: Unpin gibt alle 8 Hitbereiche frei")
	# Minimize blendet alle Hitbereiche aus; Restore blendet sie wieder ein.
	_chrome._toggle_minimize()
	errors += _check(not _chrome._resize_handles.visible, "Chrome: Minimize blendet Hitbereiche aus")
	_chrome._toggle_minimize()
	errors += _check(_chrome._resize_handles.visible, "Chrome: Restore blendet Hitbereiche ein")
	# Struktur: Hitbereiche unter dem Titelband => Buttons werden nie abgefangen.
	var kids12: Array = _chrome.get_children()
	errors += _check(kids12.find(_chrome._resize_handles) < kids12.find(_chrome._title_bar), "Chrome: Hitbereiche unter dem Titelband")
	# Live-Pfad ueber das Modul-Signal: BOTTOM-Drag — Oberkante bleibt fest.
	var rect12: Rect2 = _chrome._current_rect()
	_simulate_handle(R12.DIR_BOTTOM, rect12.position + Vector2(rect12.size.x * 0.5, rect12.size.y), Vector2(0.0, 40.0))
	errors += _check(_chrome._current_rect().position == rect12.position and _chrome._resize_start_rect == rect12, "Chrome: Live-Resize unten (Anker-Startrect)")

	# Szenario 13 (v0.1.6.83): SVG-Textur-Rahmen (UI-Design-Grundlage
	# Schritt 5) — 9-Slice-Layer (frame_skin/frame_min) + Hellpunkte,
	# Minimiert-Umschaltung der Layer-Sichtbarkeit, UpperCase-Titel und
	# die gezeichnete Pin-Klammerfassung (keine zusaetzliche Node, keine
	# Input-Flaeche, resize-stabil um den Pin verankert).
	# Synthetische Instanz wie Szenario 5 (unabhaengig vom Live-Panel).
	var proc13 = CHROME.new()
	_chrome.add_child(proc13)
	proc13.setup("abc", 520.0, CHROME.BASE_H)
	var skin13: NinePatchRect = proc13.get_node_or_null("frame_skin")
	var min_skin13: NinePatchRect = proc13.get_node_or_null("frame_min")
	var light_top13: Control = proc13.get_node_or_null("frame_edge_light_top")
	var light_bottom13: Control = proc13.get_node_or_null("frame_edge_light_bottom")
	var ramp13: Control = proc13.get_node_or_null("frame_ramp")
	var patch_ok13: bool = skin13 != null and min_skin13 != null \
		and light_top13 != null and light_bottom13 != null and ramp13 != null
	if patch_ok13:
		patch_ok13 = skin13.texture != null and min_skin13.texture != null \
			and skin13.region_rect == TOKENS.FRAME_REGION \
			and min_skin13.region_rect == TOKENS.MIN_REGION \
			and skin13.patch_margin_left == TOKENS.FRAME_NINEPATCH_MARGIN \
			and absf(skin13.offset_left + 48.0) < 0.01 \
			and skin13.visible and not min_skin13.visible \
			and light_top13.visible and light_bottom13.visible and ramp13.visible
	errors += _check(patch_ok13, "Chrome13: 9-Slice-Layer (Textur, Regionen, Margen, 48-px-Bleed, Initial-Sichtbarkeit)")
	errors += _check(ramp13 != null and absf(ramp13.offset_left - 64.0) < 0.01, "Chrome13: Rampe im Mittelsegment (x64..W-64)")
	proc13._toggle_minimize()
	var min_swap13: bool = not skin13.visible and min_skin13.visible \
		and not light_top13.visible and not light_bottom13.visible and not ramp13.visible
	proc13._toggle_minimize()
	var restore_swap13: bool = skin13.visible and not min_skin13.visible \
		and light_top13.visible and light_bottom13.visible and ramp13.visible
	errors += _check(min_swap13 and restore_swap13, "Chrome13: Minimiert-Swap Skin <-> Band-Zeile (+ Rampe/Hellpunkte)")
	var tb13 = proc13._title_bar
	errors += _check(tb13.get_child_count() == 4 and tb13._pin_bracket_polys().size() == 2, "Chrome13: Pin-Klammer gezeichnet, keine zusaetzliche Node")
	errors += _check(_pin_flank_ok(tb13), "Chrome13: Klammer flankt Pin (klar zum Min-Button)")
	proc13.set_panel_size(700.0, 700.0)
	errors += _check(tb13._pin_button.position.x > 500.0 and _pin_flank_ok(tb13), "Chrome13: Klammer resize-stabil um den Pin")
	_chrome.remove_child(proc13)
	proc13.free()

	# WHY Re-Open + Model-Reset statt close_window() (v0.1.6.54): Szenario 9
	# laesst das Panel bewusst zu — im Einzel-Lauf ist das gleichgueltig, im
	# KOMBINIerten Lauf (zusaetzlich RAGESPACE_RMB_SELFTEST=1) haengt der RMB-
	# Selbsttest parallel und wartet auf Zeilen; feed_snapshot() fuettert nur
	# bei Sichtbarkeit, ein zurueckgelassenes geschlossenes Panel liess den
	# RMB-Zeilen-Wait verhungern ("keine Zeilen nach 15000 ms", v0.1.6.53-
	# Bekannterbefund). Derselbe _reopen()-Pfad wie Szenario 2-4/8 + Model-
	# Reset (menu_open=false, Zeilen leer), damit der naechste Selbsttest in
	# derselben Prozess-Session sauber startet.
	if _panel != null:
		_reopen()
		_panel._model.reset()
	print("[OVERVIEW-CHROME-SELFTEST] Fehler: %d" % errors)
	return errors

## Layout-Nacharbeit: der Tabellen-Scrollcontainer liegt vollstaendig in der
## Chrome (nichts wird ueber den Rahmen gezeichnet), und Kopfzeile +
## Zeilenliste teilen die gemeinsame Breite des table_box.
func _check_table_inside(panel, label: String) -> int:
	var box: Rect2 = panel._window_chrome.get_global_rect()
	var scroll: Rect2 = panel._table_scroll.get_global_rect()
	var inside: bool = scroll.position.x >= box.position.x - 0.5 \
		and scroll.end.x <= box.end.x + 0.5 \
		and scroll.end.y <= box.end.y + 0.5
	var aligned: bool = absf(panel._header_row.size.x - panel._row_list.size.x) < 1.0
	return _check(inside and aligned, label)


## Oeffnungs-Zyklus ueber den realen Panel-Pfad (open_window platziert neu).
func _reopen() -> void:
	if _panel != null:
		_panel.close_window()
		_panel.open_window()


## Prueft: Position ~= Default-Formel-Position (±2 px) und Groesse ~= Formel.
func _assert_default(label: String, expected: Rect2) -> int:
	var pos: Vector2 = _chrome.global_position
	var near := absf(pos.x - expected.position.x) <= 2.0 and absf(pos.y - expected.position.y) <= 2.0
	var sized := absf(_chrome._panel_w - expected.size.x) <= 0.5 and absf(_chrome._panel_h - expected.size.y) <= 0.5
	return _check(near and sized, label)


## Prueft: alle drei Fenster-Buttons (Pin | Minimize | Close) der uebergebenen
## Chrome liegen vollstaendig im Titelband-Rechteck (0..Panelbreite x 0..44 px;
## rechtsbuendig + zentriert).
func _buttons_inside_band(chrome) -> bool:
	var width: float = chrome._panel_w
	for button in [chrome._title_bar._pin_button, chrome._title_bar._min_button, chrome._title_bar._close_button]:
		if button.position.x < 0.0 or button.position.y < 0.0:
			return false
		if button.position.x + button.size.x > width + 0.5:
			return false
		if button.position.y + button.size.y > TOKENS.BAND_H + 0.5:
			return false
	return true


## Szenario 13: die Pin-Klammer-Polylinien flanken den Pin-Button (linke
## Klammer links vom Pin, rechte rechts) und bleiben klar zum Minimize-
## Button (reiner Geometriepfad, resize-unabhaengig).
func _pin_flank_ok(tb) -> bool:
	var polys: Array = tb._pin_bracket_polys()
	if polys.size() != 2:
		return false
	var lmax := -1e9
	var rmin := 1e9
	var rmax := -1e9
	for p in polys[0]:
		lmax = maxf(lmax, p.x)
	for p in polys[1]:
		rmin = minf(rmin, p.x)
		rmax = maxf(rmax, p.x)
	var pin: Control = tb._pin_button
	var mn: Control = tb._min_button
	return lmax <= pin.position.x and rmin >= pin.position.x + pin.size.x and rmax < mn.position.x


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


## Simuliert einen Resize ueber einen der acht Hitbereiche (v0.1.6.79): Press
## via gui_input des Submoduls (Signalpfad -> Chrome), absolute Motion, Release.
func _simulate_handle(direction: int, press: Vector2, delta: Vector2) -> void:
	var mb := _mb(true)
	mb.global_position = press
	_chrome._resize_handles.get_handle(direction).gui_input.emit(mb)
	var motion := InputEventMouseMotion.new()
	motion.global_position = press + delta
	_chrome._input(motion)
	_chrome._input(_mb(false))


func _check(condition: bool, label: String) -> int:
	if not condition:
		print("[OVERVIEW-CHROME-SELFTEST] FEHLER: %s" % label)
		return 1
	return 0