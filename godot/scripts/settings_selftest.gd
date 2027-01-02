extends RefCounted
## Selbst-Test des tab-basierten Einstellungs-Menüs (v0.1.6.90, Roadmap 6.6u,
## UI-Fahrplan Schritt 5b; v0.1.6.91-Korrektur: Subtitle entfernt;
## v0.1.6.92-Korrektur: Vorschau-Bestaetigung als Popup) — aufgerufen aus
## controls_menu.gd::_ready (Env RAGESPACE_SETTINGS_SELFTEST=1):
## new() -> setup(panel) -> run().
## Ausgabe-Format stabil: "[SETTINGS-SELFTEST] Fehler: N" (Muster wie
## controls_layout_selftest.gd / fitting_layout_selftest.gd).
##
## 4 Szenarien (die Content-Builder selbst sind UI-Verdrahtung — hier steht
## die Menue-Verdrahtung plus die Vorschau-Semantik der Anzeige):
##   1. Kategorie-Wiring: _rebuild_ui liefert fuenf Boxen (eine pro
##      settings_categories.CATEGORIES) + fuenf Tab-Buttons; genau eine Box
##      sichtbar (Default "game"); _on_tab_pressed schaltet exclusive um.
##      v0.1.6.92: kein Subtitle-Label mehr; _preview_popup registriert,
##      initial versteckt, Blocker MOUSE_FILTER_STOP; keine Leiste im Tab.
##   2. Anzeige-Vorschau deterministisch: EIGENSTAENDIGE settings_display-
##      Instanz mit injizierten Applier + Zeitleiste — Preview wirkt sofort,
##      die 10-s-Auto-Revert-Frist rollt auf den Snapshot zurueck,
##      apply_committed persistiert (display.cfg) und uebersteht den Revert.
##      v0.1.6.91: remaining_ms() auf der Deadline (frisch/knapp/abgelaufen,
##      zweite Aenderung startet die Frist neu, Commit loescht sie).
##   3. Panel-Pfad: _on_display_mode_selected setzt Preview (is_dirty),
##      _on_display_reset stellt den Snapshot her + synchronisiert die
##      Widgets (block_signals-Pfad). v0.1.6.92: Popup sichtbar/versteckt
##      ueber Preview/Reset/Apply/Timeout, Countdown-Rundung ("10"),
##      _rebuild_ui rollt eine offene Vorschau zurueck; Re-Arm startet die
##      Frist neu; Live-Smoke: Position == preview_popup_rect() (Bounds nur
##      wenn das Popup in den Viewport passt, sonst nur Position (0,0)).
##      Headless: realer Applier uebersprungen.
##   4. Capture-Kreuzfitze: waehrend eines Rebind-Captures wird ein
##      Mausklick als Bindung geschluckt (die Kategorie bleibt), ESC bricht
##      ab und aendert die Bindung NICHT; der geaenderte Eintrag wird
##      memory-only zurueckgesetzt (KEIN save_config — controls.cfg sauber).
##   5. Popup-Platzierung + Style-Vertrag (v0.1.6.92): preview_popup_rect()
##      auf synthetischer Geometrie — A) exakte Zentrierung auf die Chrome
##      (+ Follow bei Verschiebung), B) nur sicherer Clamp bei uebergrossen
##      Popups (Position (0,0)) und randlagegenden Chromes (KEINE Center-
##      Gold-Werte); dazu der Style-Vertrag der Sensors-Optik (BG #15538294,
##      1 px ACCENT, Radius 4, Margin 10).
##
## Isolation (dreistufig): (a) display.cfg-Bytes zurück bzw. löschen
## (Szenario 2/3 committen), (b) Bindungs-Eintrag aus CONTROLS.bindings
## zurücksetzen (set_binding ersetzt den Eintrag — Referenz-Snapshot sicher),
## (c) Panel-Kategorie + Statuszeile + Vorschau-Popup + _display-Zustand
## neutral zurücksetzen.
## Safety-Net: run() hat EINEN Exit (GDScript kennt kein try/finally).
##
## Kein `class_name` (headless-freundlich, Muster wie controls_layout_selftest).

const CONTROLS := preload("res://scripts/controls_config.gd")
const SETTINGS_CATEGORIES := preload("res://scripts/settings_categories.gd")
const SETTINGS_DISPLAY := preload("res://scripts/settings_display.gd")
const SETTINGS_CONTENT := preload("res://scripts/settings_content.gd")
const TOKENS := preload("res://scripts/ui_tokens.gd")

## Host-Panel (controls_menu: Tabs/Boxen/_display/_binding_buttons).
var _panel = null
## Backup der Original-display.cfg (Bytes + Existenz) fuer Szenario 2.
var _backup_existed := false
var _backup_bytes := PackedByteArray()
## Szenario 4: gesicherter Bindungs-Eintrag (Memory-Restore).
var _saved_binding_action := ""
var _saved_binding_entry = null


func setup(panel) -> void:
	_panel = panel
	_backup_existed = FileAccess.file_exists(SETTINGS_DISPLAY.CONFIG_PATH)
	if _backup_existed:
		_backup_bytes = FileAccess.get_file_as_bytes(SETTINGS_DISPLAY.CONFIG_PATH)


## Selbst-Test: synchron (kein Frame-Warten noetig — der Auto-Revert ist eine
## Deadline-Pruefung, keine SceneTreeTimer-Wartezeit). EINER Exit: die
## dreistufige Wiederherstellung laeuft vor dem Report.
func run() -> int:
	var errors := 0
	CONTROLS.ensure_loaded()
	errors += _scenario_category_wiring()
	errors += _scenario_display_deterministic()
	errors += _scenario_panel_display()
	errors += _scenario_capture_crossfade()
	errors += _scenario_popup_placement()
	# Safety-Net: Wiederherstellung ist der letzte Schritt vor dem Report.
	if _restore() != 0:
		errors += 1
		print("[SETTINGS-SELFTEST] FEHLER: Isolation-Wiederherstellung fehlgeschlagen")
	print("[SETTINGS-SELFTEST] Fehler: %d" % errors)
	return errors


## Szenario 1: Kategorie-Wiring — build_tab_row + build_all liefern fuenf
## Tabs/Boxen; _rebuild_ui schaltet am Ende genau eine Box ein (Default
## "game"); _on_tab_pressed wechselt exclusiv (Button-Sync + Sichtbarkeit).
func _scenario_category_wiring() -> int:
	var errors := 0
	_panel._rebuild_ui()
	var category_count: int = SETTINGS_CATEGORIES.CATEGORIES.size()
	errors += _check(_panel._category_boxes.size() == category_count, "Settings1: %d Kategorie-Boxen gebaut" % category_count)
	errors += _check(_panel._tab_buttons.size() == category_count, "Settings1: %d Tab-Buttons gebaut" % category_count)
	errors += _check(_panel._status_label != null, "Settings1: Status-Zeile registriert")
	errors += _check(_panel._display_widgets.size() == 3, "Settings1: Anzeige-Widgets registriert (mode/resolution/vsync)")
	# v0.1.6.92: kein Subtitle-Label mehr + Vorschau-Popup am Menue-Wurzel-
	# Eltern (ueberlebt _rebuild_ui), initial versteckt, Blocker ist ein
	# vollflächiger MOUSE_FILTER_STOP; keine Preview-Leiste mehr im Grafik-Tab.
	var has_subtitle := false
	for child in _panel._content_box.get_children():
		if child.name == "Subtitle":
			has_subtitle = true
	errors += _check(not has_subtitle, "Settings1: Subtitle-Label entfernt")
	errors += _check(_panel._preview_popup != null, "Settings1: Vorschau-Popup registriert")
	errors += _check(not bool(_panel._preview_popup.visible), "Settings1: Vorschau-Popup initial versteckt")
	errors += _check(_panel._preview_popup.mouse_filter == Control.MOUSE_FILTER_STOP, "Settings1: Popup-Blocker stoppt Maus-Input")
	var has_bar := false
	for child in _panel._category_boxes["grafik"].get_children():
		if child.name == "PreviewBar":
			has_bar = true
	errors += _check(not has_bar, "Settings1: keine Preview-Leiste mehr im Grafik-Tab")
	errors += _check(_panel._binding_buttons.size() >= CONTROLS.ACTIONS.size(), "Settings1: Bindungs-Zellen registriert")
	# Default-Auswahl: genau eine Box sichtbar, und zwar "game".
	errors += _check(_panel._selected_category == "game", "Settings1: Default-Kategorie game")
	errors += _check(_count_visible_boxes() == 1, "Settings1: genau eine Box sichtbar")
	# Tab-Wechsel: exclusive Umschaltung + Button-Sync.
	_panel._on_tab_pressed("grafik")
	errors += _check(_panel._selected_category == "grafik", "Settings1: Tab-Wechsel waehlt grafik")
	errors += _check(_count_visible_boxes() == 1, "Settings1: nach Wechsel genau eine Box sichtbar")
	errors += _check(bool(_panel._tab_buttons["grafik"].button_pressed), "Settings1: grafik-Tab-Button an")
	errors += _check(not bool(_panel._tab_buttons["game"].button_pressed), "Settings1: game-Tab-Button aus")
	return errors


## Szenario 2: Anzeige-Vorschau deterministisch — eigenstaendige Instanz mit
## aufgezeichnetem Applier + injizierten Zeitstempeln (keine 10-s-Wartezeit,
## kein echtes Fenster). begin_menu liest den Disk-Stand (relativ asserten).
func _scenario_display_deterministic() -> int:
	var errors := 0
	var display := SETTINGS_DISPLAY.new()
	var applied: Array = []
	display.use_applier(func(values: Dictionary) -> void: applied.append(values))
	display.begin_menu()
	var base_mode: int = display.get_int(SETTINGS_DISPLAY.KEY_MODE)
	var preview_mode: int = (base_mode + 1) % 3
	# Preview: wirkt sofort (Applier), startet die 10-s-Frist (t=1000).
	display.set_option(SETTINGS_DISPLAY.KEY_MODE, preview_mode, 1000)
	errors += _check(display.get_int(SETTINGS_DISPLAY.KEY_MODE) == preview_mode, "Settings2: Preview wirkt")
	errors += _check(applied.size() == 1 and int(applied[0][SETTINGS_DISPLAY.KEY_MODE]) == preview_mode, "Settings2: Applier mit Preview-Werten")
	errors += _check(display.is_dirty(), "Settings2: Preview => dirty")
	# v0.1.6.91: remaining_ms spiegelt die Deadline exakt.
	errors += _check(display.remaining_ms(1000) == 10000, "Settings2: Restzeit frische Deadline")
	# Auto-Revert: Frueh-Check vor Frist, Revert exakt bei t=11000.
	errors += _check(display.remaining_ms(10999) == 1, "Settings2: Restzeit knapp vor Frist")
	errors += _check(not display.tick(10999), "Settings2: kein Revert vor Frist")
	errors += _check(display.tick(11000), "Settings2: Revert bei Fristablauf")
	errors += _check(display.get_int(SETTINGS_DISPLAY.KEY_MODE) == base_mode, "Settings2: Snapshot wiederhergestellt")
	errors += _check(applied.size() == 2 and int(applied[1][SETTINGS_DISPLAY.KEY_MODE]) == base_mode, "Settings2: Applier mit Snapshot-Werten")
	errors += _check(not display.is_dirty(), "Settings2: nach Revert clean")
	errors += _check(display.remaining_ms(11000) == 0, "Settings2: Restzeit nach Revert 0")
	# Commit-Pfad: Vorschau persistieren (schreibt display.cfg — Isolation (a)).
	var committed_vsync: bool = not display.get_bool(SETTINGS_DISPLAY.KEY_VSYNC)
	display.set_option(SETTINGS_DISPLAY.KEY_VSYNC, committed_vsync, 20000)
	errors += _check(display.remaining_ms(20000) == 10000, "Settings2: zweite Aenderung startet Frist neu")
	display.apply_committed()
	errors += _check(not display.is_dirty(), "Settings2: nach Commit clean")
	errors += _check(display.remaining_ms(20000) == 0, "Settings2: Commit loescht die Frist")
	# Eine spaetere Frist darf am Commit nichts aendern (Snapshot == Commit).
	display.tick(999999)
	errors += _check(display.get_bool(SETTINGS_DISPLAY.KEY_VSYNC) == committed_vsync, "Settings2: spaeter Revert aendert am Commit nichts")
	# Reload: frische Instanz liest den Commit von Disk.
	var reloaded := SETTINGS_DISPLAY.new()
	reloaded.begin_menu()
	errors += _check(reloaded.get_bool(SETTINGS_DISPLAY.KEY_VSYNC) == committed_vsync, "Settings2: Commit von Disk gelesen")
	return errors


## Szenario 3: Panel-Pfad — die echten Handler des Menüs (Grafik-Tab) mit
## Snapshot-Semantik; headless ueberspringt der echte Applier selbst.
func _scenario_panel_display() -> int:
	var errors := 0
	_panel._display.begin_menu()
	var base_mode: int = _panel._display.get_int(SETTINGS_DISPLAY.KEY_MODE)
	var preview_mode: int = (base_mode + 1) % 3
	_panel._on_display_mode_selected(preview_mode)
	errors += _check(_panel._display.is_dirty(), "Settings3: Handler setzt Preview (dirty)")
	errors += _check(_panel._display.get_int(SETTINGS_DISPLAY.KEY_MODE) == preview_mode, "Settings3: Preview-Wert gesetzt")
	_panel._on_display_reset()
	errors += _check(not _panel._display.is_dirty(), "Settings3: Reset stellt Snapshot her")
	errors += _check(_panel._display.get_int(SETTINGS_DISPLAY.KEY_MODE) == base_mode, "Settings3: Snapshot-Wert nach Reset")
	# Widget-Sync: die OptionButton-Selektion folgt dem Snapshot.
	var mode_opt: OptionButton = _panel._display_widgets.get("mode")
	errors += _check(mode_opt != null and mode_opt.selected == base_mode, "Settings3: Widget-Sync nach Reset")
	# v0.1.6.92: Vorschau-Popup — sichtbar bei aktiver Vorschau (Countdown
	# rundet auf: frische Deadline => "10"), versteckt bei Reset/Apply/
	# Timeout; _rebuild_ui (Sprachwechsel/"Standard") rollt eine offene
	# Vorschau zurueck und verbirgt das Popup.
	_panel._on_display_mode_selected(preview_mode)
	var popup = _panel._preview_popup
	errors += _check(popup != null and bool(popup.visible), "Settings3: Popup bei Vorschau sichtbar")
	var countdown_text: String = str(popup.get_node("PreviewPanel/Box/Countdown").text)
	errors += _check(countdown_text.contains("10"), "Settings3: Countdown rundet auf 10 s auf")
	errors += _check(bool(popup.get_node("PreviewPanel").has_theme_stylebox_override("panel")), "Settings3: PreviewPanel hat Style-Override")
	# v0.1.6.92 (Req. 5): Re-Arm — bei sichtbarem Popup startet eine weitere
	# Handler-Aenderung die 10-s-Frist NEU, das Popup BLEIBT sichtbar.
	_panel._on_display_mode_selected((preview_mode + 1) % 3)
	errors += _check(bool(popup.visible), "Settings3: Popup bleibt bei Re-Arm sichtbar")
	var rearm_left: int = _panel._display.remaining_ms(Time.get_ticks_msec())
	errors += _check(rearm_left >= 9900, "Settings3: Re-Arm startet die Frist neu")
	# v0.1.6.92 Live-Smoke (analog Szenario B): die Live-Position muss dem
	# Ergebnis von preview_popup_rect() fuer DIESELBEN Inputs entsprechen —
	# IMMER geprueft. Nur wenn das Popup in den Viewport passt, zusaetzlich
	# volle Bounds (Rechteck im Viewport); ist es zu gross, nur Position
	# (0,0) — wie Szenario B1, ohne Center-Anspruch.
	var live_popup: Control = popup.get_node("PreviewPanel")
	var live_size := live_popup.size
	if live_size.x <= 0.0:
		live_size = live_popup.get_combined_minimum_size()
	var vp_size: Vector2 = _panel.get_viewport_rect().size
	var expected := SETTINGS_CONTENT.preview_popup_rect(_panel._window_chrome.get_global_rect(), live_size, vp_size)
	errors += _check(live_popup.position.distance_to(expected.position) <= 0.5, "Settings3: Live-Position == preview_popup_rect()")
	if live_size.x <= vp_size.x and live_size.y <= vp_size.y:
		errors += _check(live_popup.position.x >= 0.0 and live_popup.position.y >= 0.0
			and live_popup.position.x + live_size.x <= vp_size.x + 0.5
			and live_popup.position.y + live_size.y <= vp_size.y + 0.5, "Settings3: Popup innerhalb der Viewport-Bounds")
	else:
		errors += _check(live_popup.position == Vector2.ZERO, "Settings3: uebergrosses Popup klemmt auf (0,0)")
	_panel._rebuild_ui()
	errors += _check(not _panel._display.is_dirty(), "Settings3: Rebuild rollt Vorschau zurueck")
	errors += _check(_panel._display.get_int(SETTINGS_DISPLAY.KEY_MODE) == base_mode, "Settings3: Snapshot-Wert nach Rebuild")
	errors += _check(not bool(_panel._preview_popup.visible), "Settings3: Popup nach Rebuild versteckt")
	var mode_opt_rebuilt: OptionButton = _panel._display_widgets.get("mode")
	errors += _check(mode_opt_rebuilt != null and mode_opt_rebuilt.selected == base_mode, "Settings3: Widget-Sync nach Rebuild")
	# Reset versteckt das Popup wieder.
	_panel._on_display_mode_selected(preview_mode)
	errors += _check(bool(_panel._preview_popup.visible), "Settings3: Popup nach zweitem Preview sichtbar")
	_panel._on_display_reset()
	errors += _check(not bool(_panel._preview_popup.visible), "Settings3: Popup nach Reset versteckt")
	# Apply-Pfad: Commit => Popup weg (display.cfg-Write faengt Isolation (a)).
	_panel._on_display_mode_selected(preview_mode)
	_panel._on_display_apply()
	errors += _check(not bool(_panel._preview_popup.visible), "Settings3: Popup nach Apply versteckt")
	errors += _check(not _panel._display.is_dirty(), "Settings3: nach Apply clean")
	# Timeout-Pfad: Frist in die Vergangenheit zwingen (injizierte Zeit —
	# keine 10-s-Wartezeit) und die extrahierte Revert-Reaktion direkt ausloesen.
	var other_mode: int = (preview_mode + 1) % 3
	_panel._display.set_option(SETTINGS_DISPLAY.KEY_MODE, other_mode, 0)
	errors += _check(_panel._display.is_dirty(), "Settings3: Preview vor Timeout dirty")
	errors += _check(_panel._display.tick(999999999), "Settings3: Frist nach injizierter Zeit abgelaufen")
	_panel._on_display_auto_reverted()
	errors += _check(not _panel._display.is_dirty(), "Settings3: Timeout stellt Snapshot her")
	errors += _check(_panel._display.get_int(SETTINGS_DISPLAY.KEY_MODE) == preview_mode, "Settings3: Snapshot-Wert nach Timeout")
	errors += _check(not bool(_panel._preview_popup.visible), "Settings3: Popup nach Timeout versteckt")
	return errors


## Szenario 4: Capture-Kreuzfitze — ein Mausklick während des Rebind-Captures
## wird als Bindung geschluckt (Kategorie bleibt; im echten Lauf fängt
## _input das Event VOR den Tab-Buttons ab), ESC bricht ab und aendert
## nichts. Der geaenderte Eintrag wird memory-only zurueckgesetzt.
func _scenario_capture_crossfade() -> int:
	var errors := 0
	var action := str(CONTROLS.ACTIONS[0])
	_saved_binding_action = action
	_saved_binding_entry = CONTROLS.bindings.get(action)
	var before_texts := CONTROLS.binding_texts(action)
	_panel._select_category("game")
	# (a) Klick wird als Bindung geschluckt.
	_panel._on_binding_cell_pressed(action)
	errors += _check(_panel.is_listening(), "Settings4: Capture gestartet")
	var click := InputEventMouseButton.new()
	click.button_index = MOUSE_BUTTON_LEFT
	click.pressed = true
	var consumed: bool = _panel._capture_input(click)
	errors += _check(consumed, "Settings4: Klick als Bindung geschluckt")
	errors += _check(not _panel.is_listening(), "Settings4: Capture nach Bindung beendet")
	errors += _check(_panel._selected_category == "game", "Settings4: Kategorie bleibt beim Capture")
	# Eintrag aus (a) memory-only zuruecksetzen, damit (b) isoliert prueft:
	# ESC darf die Bindung NICHT aendern — Vergleichsbasis ist der Original-
	# Stand. Der Safety-Net in _restore faengt zusaetzlich einen Mid-Abort.
	CONTROLS.bindings[_saved_binding_action] = _saved_binding_entry
	# (b) ESC bricht ab — Bindung bleibt unveraendert.
	_panel._on_binding_cell_pressed(action)
	errors += _check(_panel.is_listening(), "Settings4: Capture (ESC-Test) gestartet")
	var esc := InputEventKey.new()
	esc.keycode = KEY_ESCAPE
	esc.pressed = true
	_panel._capture_input(esc)
	errors += _check(not _panel.is_listening(), "Settings4: ESC bricht Capture ab")
	errors += _check(CONTROLS.binding_texts(action) == before_texts, "Settings4: ESC aendert die Bindung nicht")
	# Memory-Restore des Eintrags aus (a) — KEIN save_config (controls.cfg
	# bleibt byte-stabil; set_binding ersetzt den Eintrag, Referenz sicher).
	if not _saved_binding_action.is_empty():
		CONTROLS.bindings[_saved_binding_action] = _saved_binding_entry
		_saved_binding_action = ""
	return errors


## Szenario 5: Popup-Platzierung + Style-Vertrag (v0.1.6.92) — REINE Funktion
## preview_popup_rect() auf synthetischer Geometrie (kein echtes Fenster):
## A) Zentrierung — exakt auf das Chrome-Rechteck (beide Achsen), im
##    Viewport, und folgt einer verschobenen Chrome; B) kleiner/uebergrosser
##    Viewport — NUR sicherer Clamp: uebergrosse Popups klemmen auf (0,0),
##    randlagegende Chromes werden geclampt (KEINE Center-Gold-Werte).
##    Dazu der Style-Vertrag der Sensors-Optik (1:1 cockpit_sensors.gd).
func _scenario_popup_placement() -> int:
	var errors := 0
	# A) Zentrierung: Chrome 500x540 bei (300,200), Popup 400x110, VP 1920x1080.
	var vp_big := Vector2(1920, 1080)
	var chrome_a := Rect2(300, 200, 500, 540)
	var popup_size := Vector2(400, 110)
	var rect_a := SETTINGS_CONTENT.preview_popup_rect(chrome_a, popup_size, vp_big)
	errors += _check(rect_a.get_center().distance_to(chrome_a.get_center()) <= 0.5, "Settings5: Popup exakt auf der Chrome zentriert")
	errors += _check(rect_a.position.x >= 0.0 and rect_a.position.y >= 0.0
		and rect_a.end.x <= vp_big.x and rect_a.end.y <= vp_big.y, "Settings5: zentriertes Popup liegt im Viewport")
	# Chrome wandert (Drag/Resize/Viewport-Aenderung) — die Zentrierung folgt.
	var chrome_b := Rect2(900, 400, 600, 400)
	var rect_b := SETTINGS_CONTENT.preview_popup_rect(chrome_b, popup_size, vp_big)
	errors += _check(rect_b.get_center().distance_to(chrome_b.get_center()) <= 0.5, "Settings5: Zentrierung folgt der verschobenen Chrome")
	# B1) Uebergross fuer den Viewport: beide Achsen klemmen auf (0,0).
	var rect_small := SETTINGS_CONTENT.preview_popup_rect(Rect2(100, 50, 200, 150), popup_size, Vector2(300, 80))
	errors += _check(rect_small.position == Vector2.ZERO, "Settings5: uebergrosses Popup klemmt auf (0,0)")
	# B2) Chrome ragt aus dem Viewport: nur sicherer Clamp (nie negativ, ganz
	#     im Viewport) — bewusst KEINE exakte Zentrierung verlangt.
	var vp_mid := Vector2(500, 300)
	var rect_edge := SETTINGS_CONTENT.preview_popup_rect(Rect2(350, 200, 400, 300), popup_size, vp_mid)
	errors += _check(rect_edge.position.x >= 0.0 and rect_edge.position.y >= 0.0
		and rect_edge.end.x <= vp_mid.x and rect_edge.end.y <= vp_mid.y, "Settings5: randlagegende Chrome wird sicher geclampt")
	# Style-Vertrag: preview_popup_style() == Sensors-Optik (Token-Aequivalente).
	var style := SETTINGS_CONTENT.preview_popup_style()
	errors += _check(style.bg_color == TOKENS.ROW_SELECTED and style.bg_color == Color("#15538294"), "Settings5: Style-BG == ROW_SELECTED (#15538294)")
	errors += _check(style.border_color == TOKENS.ACCENT, "Settings5: Style-Rahmen == ACCENT")
	errors += _check(style.border_width_left == 1 and style.corner_radius_top_left == 4, "Settings5: Style 1 px Rahmen / Radius 4")
	errors += _check(style.content_margin_left == 10.0 and style.content_margin_top == 10.0, "Settings5: Style-Margin 10 px")
	return errors


## Anzahl sichtbarer Kategorie-Boxen.
func _count_visible_boxes() -> int:
	var count := 0
	for id in _panel._category_boxes:
		if _panel._category_boxes[id].visible:
			count += 1
	return count


## Check-Helfer (Muster wie controls_layout_selftest.gd).
func _check(cond: bool, label: String) -> int:
	if not cond:
		print("[SETTINGS-SELFTEST] FAIL: ", label)
	return 0 if cond else 1


## Dreistufige Wiederherstellung (Muster controls_layout_selftest.gd):
## (a) display.cfg-Bytes zurück bzw. löschen, (b) Bindungs-Eintrag
## zurücksetzen (faengt auch einen Mid-Test-Abort), (c) Panel-Kategorie +
## Statuszeile neutral zuruecksetzen.
## Idempotent — run() ruft sie zum Schluss als Safety-Net erneut auf.
func _restore() -> int:
	var failed := 0
	if _backup_existed:
		var file := FileAccess.open(SETTINGS_DISPLAY.CONFIG_PATH, FileAccess.WRITE)
		if file == null:
			failed += 1
		else:
			file.store_buffer(_backup_bytes)
	else:
		if FileAccess.file_exists(SETTINGS_DISPLAY.CONFIG_PATH):
			var dir := DirAccess.open("user://")
			var fname := SETTINGS_DISPLAY.CONFIG_PATH.trim_prefix("user://")
			if dir == null or dir.remove(fname) != OK:
				failed += 1
	if not _saved_binding_action.is_empty():
		CONTROLS.bindings[_saved_binding_action] = _saved_binding_entry
		_saved_binding_action = ""
	_panel._select_category("game")
	_panel._set_status("")
	# v0.1.6.92: Panel-Seite neutral — Vorschau-Popup versteckt und der
	# _display-Zustand auf den (gerade wiederhergestellten) Disk-Stand.
	if _panel._preview_popup != null:
		_panel._preview_popup.visible = false
	_panel._display.begin_menu()
	# Verifikation: display.cfg muss dem Backup entsprechen (oder fehlen).
	var now_existed := FileAccess.file_exists(SETTINGS_DISPLAY.CONFIG_PATH)
	if now_existed != _backup_existed:
		failed += 1
	elif _backup_existed and FileAccess.get_file_as_bytes(SETTINGS_DISPLAY.CONFIG_PATH) != _backup_bytes:
		failed += 1
	return failed