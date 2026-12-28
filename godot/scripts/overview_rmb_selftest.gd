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
## overview_window_chrome_selftest.gd). Die Panel-Mitglieder werden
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
func _rmb_press_and_assert() -> void:
	var row_node := _first_row_panel()
	if row_node == null:
		_errors += 1
		print("[RMB-SELFTEST] FAIL: erste Zeile hat kein Panel-Node")
		return
	var pos := row_node.get_global_rect().get_center()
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