extends Node
## Permanenter Regression-Selftest fuer das Zeilen-Kontextmenue des
## Uebersichts-Panels (v0.1.6.31; Env RAGESPACE_RMB_SELFTEST=1).
##
## WHY permanent: Seit Godot 4.8 oeffnete das Menue nicht mehr —
## overview_row_list.gd verband das nicht existierende Signal
## `about_to_hide` (korrekt: `popup_hide`) VOR add_child, der Script-
## Error brach _ensure_popup ab, das Popup haengte nie im Szenenbaum
## und das menu_open-Flag fiel nie zurueck => das Orbit-Gate aus 6.8e
## (main._update_orbit_state: ui_busy) sperrte die Kamera dauerhaft.
## Der Selftest pinnt die korrigierte Kette ab: Panel oeffnen -> Zeilen
## warten -> synthetischer RMB-PRESS auf die Mitte der ersten Zeile
## (Input.parse_input_event routed gui_input, headless verifiziert) ->
## Popup im Baum + sichtbar + menu_open -> hide() -> Flag faellt
## zurueck (popup_hide-Signal oder Safety-Net im Refresh).
##
## Aufruf: main.gd::_ready (Glue <= 5 Zeilen, Muster wie _ui_smoke):
## new() -> add_child -> run(main, overview_panel). Am Ende quit().
## Ausgabe-Format stabil (scrapable): "[RMB-SELFTEST] PASS/FAIL: ..."
## + Summen-Zeile "[RMB-SELFTEST] Fehler: N".
##
## Kein `class_name` (headless-freundlich, Muster wie
## window_chrome_selftest.gd). Die Panel-Mitglieder werden
## direkt angesteuert (GDScript-Privat ist Konvention, keine Sperre).

## Max. Wartezeit auf die ersten Zeilen (Server-Boot + Verbindung +
## erster Snapshot) — danach FAIL statt haengendem Selftest.
const ROWS_TIMEOUT_MS := 15000
## Max. Wartezeit auf das Zurueckfallen von menu_open nach hide().
const MENU_CLOSE_TIMEOUT_MS := 1500

## Main-Szene (fuer get_tree() + _overview_menu_open()).
var _host = null
## Uebersichts-Panel (fuer open_window + die Sub-Komponenten).
var _panel = null
## Zeilenliste (Zeilenknoten + lazyes Popup-Menue).
var _row_list = null
## Datenmodell (menu_open-Flag + Zeilen).
var _model = null
## Anzahl fehlgeschlagener Asserts (fuer die Summen-Zeile).
var _errors := 0


## Einstieg (aus main.gd::_ready). Coroutine: wartet Frames; das Tree-
## quit am Ende beendet den Headless-Lauf (Exit-Code irrelevant —
## ausgewertet wird das Log-Format "[RMB-SELFTEST] ...").
func run(host, panel) -> void:
	_host = host
	_panel = panel
	_row_list = panel._row_list
	_model = panel._model
	print("[RMB-SELFTEST] Start: oeffne Uebersichts-Panel, warte auf Zeilen (max. %d ms) ..." % ROWS_TIMEOUT_MS)
	_panel.open_window()
	if not await _wait_for_rows():
		_finish()
		return
	await _rmb_press_and_assert()
	await _gate_jump_menu_assert()
	_finish()


## Wartet auf die ersten Zeilen (Verbindung + Snapshot + Refresh); true
## bei Erfolg. Massstab ist das Modell (visible_rows) plus die gebauten
## Panel-Nodes — _first_row_panel() liefert genau dann null, wenn noch
## keine Zeile existiert oder refresh() die Nodes noch nicht gebaut hat.
func _wait_for_rows() -> bool:
	var deadline := Time.get_ticks_msec() + ROWS_TIMEOUT_MS
	while _first_row_panel() == null:
		if Time.get_ticks_msec() >= deadline:
			_errors += 1
			print("[RMB-SELFTEST] FAIL: keine Zeilen nach %d ms (Verbindung/Snapshot?)" % ROWS_TIMEOUT_MS)
			return false
		await _host.get_tree().process_frame
	print("[RMB-SELFTEST] PASS: %d Zeilen im Modell, Panel-Nodes gebaut" % _model.visible_rows.size())
	return true


## Panel-Node der ersten Modell-Zeile (ueber _row_nodes; null, wenn das
## Modell noch leer ist oder die Nodes fehlen).
func _first_row_panel() -> Control:
	var rows: Array = _model.visible_rows
	if rows.is_empty():
		return null
	var first_id := str(rows[0].get("row_id", ""))
	var nodes: Dictionary = _row_list._row_nodes.get(first_id, {})
	var panel: Control = nodes.get("panel")
	return panel


## Synthetischer RMB-PRESS auf die Mitte der ersten Zeile + Asserts.
## v0.1.6.86: Klickpunkt = Mitte aus (Zeile ∩ Tabellen-Scroll-Clip). WHY:
## bei schmalen Panels (headless: MIN_SIZE-Clamp) ist die Zeile breiter als
## der horizontale Scroll-Clip (TABLE_MIN_W > Viewport) und clip_contents
## schneidet ab — das geometrische Zeilen-Zentrum kann ausserhalb des Clips
## liegen, dann feuert gui_input nie (4 FAILs trotz korrektem Produktions-
## code). ensure_control_visible() scrollt die Zeile ins Sichtfeld; die
## Intersection-Mitte ist bei jeder Panelbreite trefferbar (Scrollbar-
## Laengen abgezogen, damit der Punkt nie auf einem Scrollbar-State landet).
func _rmb_press_and_assert() -> void:
	var row_node := _first_row_panel()
	if row_node == null:
		_errors += 1
		print("[RMB-SELFTEST] FAIL: erste Zeile hat kein Panel-Node")
		return
	var scroll: ScrollContainer = _panel._table_scroll
	scroll.ensure_control_visible(row_node)
	await _host.get_tree().process_frame
	var clip := scroll.get_global_rect()
	var vbar := scroll.get_v_scroll_bar()
	var hbar := scroll.get_h_scroll_bar()
	if vbar.visible:
		clip.size.x -= vbar.size.x
	if hbar.visible:
		clip.size.y -= hbar.size.y
	var row_rect := row_node.get_global_rect()
	var vis := Rect2(
		maxf(row_rect.position.x, clip.position.x),
		maxf(row_rect.position.y, clip.position.y),
		maxf(0.0, minf(row_rect.end.x, clip.end.x) - maxf(row_rect.position.x, clip.position.x)),
		maxf(0.0, minf(row_rect.end.y, clip.end.y) - maxf(row_rect.position.y, clip.position.y)))
	if vis.size.x <= 1.0 or vis.size.y <= 1.0:
		_errors += 1
		print("[RMB-SELFTEST] FAIL: erste Zeile hat keinen sichtbaren Bereich im Tabellen-Scroll")
		return
	var pos := vis.get_center()
	var ev := InputEventMouseButton.new()
	ev.button_index = MOUSE_BUTTON_RIGHT
	ev.pressed = true
	ev.position = pos
	ev.global_position = pos
	Input.parse_input_event(ev)
	print("[RMB-SELFTEST] synthetischer RMB-PRESS an ", pos, " gesendet")
	# Zustellung kann ueber die Input-Queue frame-verzoegert eintreffen —
	# bis zu ~1 s auf das Popup warten, dann pruefen (ein fester Frame-
	# Offset wuerfe bei Verzoegerung faelschlich Negativ-Tests melden).
	var popup_deadline := Time.get_ticks_msec() + 1000
	while _row_list._popup == null and Time.get_ticks_msec() < popup_deadline:
		await _host.get_tree().process_frame
	var popup: PopupMenu = _row_list._popup
	_check(popup != null and popup.is_inside_tree(), "Popup existiert und haengt im Szenenbaum")
	_check(popup != null and popup.visible, "Popup sichtbar (visible == true)")
	_check(popup != null and popup.item_count > 0, "Menue-Eintraege erzeugt (item_count > 0)")
	_check(_model.menu_open, "Model-Flag menu_open == true")
	if popup == null:
		return
	# Nach hide() muss menu_open zurueckfallen (popup_hide-Signal oder
	# Safety-Net im Refresh-Zyklus) — und main._overview_menu_open()
	# (das Orbit-Gate) muss wieder false liefern.
	popup.hide()
	var deadline := Time.get_ticks_msec() + MENU_CLOSE_TIMEOUT_MS
	while _model.menu_open and Time.get_ticks_msec() < deadline:
		await _host.get_tree().process_frame
	_check(not _model.menu_open, "menu_open nach hide() zurueckgesetzt")
	_check(not _host._overview_menu_open(), "main._overview_menu_open() == false (Orbit-Gate frei)")


## v0.1.6.52 (Roadmap 6.9c): "Springen" auf Stargate-Zeilen ist LIVE.
## Das Spawn-System garantiert kein Stargate in der aktuellen Zone —
## daher wird das Menue mit einer SYNTHETISCHEN Stargate-Zeile (2000 m =
## im 2,5-km-Jump-Gate) direkt angesteuert (kein Snapshot-Feed-Rennen;
## gleiches "direkte Member-Ansteuern"-Muster wie uebrigens). Asserts:
## * Menuehoehe "Springen" ohne "bald"-Suffix, aktiv, mit MENU_JUMP-Id,
## * Druck emittiert stargate_jump_requested mit der Katalog-ID
##   (row_id ohne "obj:"-Praefix),
## * Negativtest: eine Stations-Zeile bietet KEINEN "Springen"-Eintrag.
func _gate_jump_menu_assert() -> void:
	print("[RMB-SELFTEST] 6.9c: Sprungtor-Menue-Test (synthetische Zeile) ...")
	var gate_row := {
		"row_id": "obj:selftest_gate_rmb", "category": "space", "kind": "stargate",
		"name": "Selftest Gate", "type_key": "type_stargate", "dist_m": 2000.0,
		"pos_f64": PackedFloat64Array([2000.0, 0.0, 0.0]),
		"speed_mps": -1.0, "entity_id": -1, "lockable": false,
	}
	_row_list._open_context_menu(gate_row)
	var popup: PopupMenu = _row_list._popup
	if popup == null or not popup.visible:
		_errors += 1
		print("[RMB-SELFTEST] FAIL: 6.9c: Popup fuer Stargate-Zeile nicht offen")
		return
	var jump_index := -1
	for i in popup.item_count:
		if popup.get_item_id(i) == _row_list.MENU_JUMP:
			jump_index = i
	_check(jump_index >= 0, "6.9c: Menue hat 'Springen'-Eintrag (MENU_JUMP)")
	if jump_index >= 0:
		_check(not popup.get_item_text(jump_index).contains("bald"), "6.9c: 'Springen' ohne 'bald'-Suffix")
		# Godot 4.8: PopupMenu hat kein is_item_enabled() — nur
		# is_item_disabled() (aktiv == nicht deaktiviert).
		_check(not popup.is_item_disabled(jump_index), "6.9c: 'Springen'-Eintrag aktiv (kein Platzhalter)")
	# Druck: Signal mit der Katalog-ID emittieren (row_id ohne "obj:").
	# Die Emission ist synchron — Connect/Dispatch/Disconnect im Frame.
	var captured: Array = []
	var capture := func(gate_id: String) -> void: captured.append(gate_id)
	_row_list.stargate_jump_requested.connect(capture)
	_row_list._on_menu_action(_row_list.MENU_JUMP)
	_row_list.stargate_jump_requested.disconnect(capture)
	_check(captured.size() == 1 and str(captured[0]) == "selftest_gate_rmb", "6.9c: stargate_jump_requested('selftest_gate_rmb') emittiert")
	popup.hide()
	# Negativtest: Stations-Zeile im Grid (2000 m) bietet Dock, kein
	# "Springen" (das Jump-Gate gilt nur fuer kind == "stargate").
	_row_list._open_context_menu({
		"row_id": "obj:selftest_station_rmb", "category": "space", "kind": "station",
		"name": "Selftest Station", "type_key": "type_station", "dist_m": 2000.0,
		"pos_f64": PackedFloat64Array([2000.0, 0.0, 0.0]),
		"speed_mps": -1.0, "entity_id": -1, "lockable": false,
	})
	var station_popup: PopupMenu = _row_list._popup
	var has_jump := false
	if station_popup != null:
		for i in station_popup.item_count:
			if station_popup.get_item_id(i) == _row_list.MENU_JUMP:
				has_jump = true
		station_popup.hide()
	_check(not has_jump, "6.9c: Stations-Zeile ohne 'Springen'-Eintrag")


## Ein Assert: stabile PASS/FAIL-Zeile + Fehlerzaehler.
func _check(condition: bool, label: String) -> void:
	if condition:
		print("[RMB-SELFTEST] PASS: ", label)
	else:
		_errors += 1
		print("[RMB-SELFTEST] FAIL: ", label)


## Summen-Zeile (scrapables End-Format) + Tree-Quit.
func _finish() -> void:
	print("[RMB-SELFTEST] Fehler: ", _errors)
	_host.get_tree().quit()