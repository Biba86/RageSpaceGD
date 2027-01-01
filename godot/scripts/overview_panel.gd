extends Control
## Uebersichts-Panel (Prompt 6.6, v0.1.6.7; Bugfix v0.1.6.9) — zentriert, NON-MODAL
## Zieluebersicht: Filter-Tabs, sortierbare Spalten, Auswahl-Box,
## Kontextmenue + Session-Bookmarks. Zeilenliste + Kontextmenue leben in
## scripts/overview_row_list.gd (Dateiloesen < 450 Zeilen, Muster wie
## fitting_window.gd -> fitting_module_list.gd). Die Fenster-Chrome
## (Drag-Leiste, Pin/Close-Overlay fuer beide Pfade, Resize-
## Grip, Default-Platzierung + Pin-Fix-State) lebt in
## scripts/overview_window_chrome.gd (Nacharbeit 6.6 / 6.6b).
##
## Daten: overview_model.gd (Zeilen/Distanzen/Filter/Bookmarks), gespiest
## von main.gd pro WorldSnapshot (30 Hz); SpaceObjects aus
## `network.get_space_objects()` (space_bridge.rs).
##
## Rahmen (v0.1.6.22, v0.1.6.76): prozeduraler Builder
## (overview_frame_builder.gd) im Look von overview_frame.webp —
## 9-Slice des WebP ist verworfen (Title/Icons/Raster eingebrannt ⇒
## Verzerrung; s. Builder-Kopf). Theme-Grundlage: ui_theme_builder.gd.
## Chrome-Selbst-Test: overview_window_chrome_selftest.gd.
##
## Live verdrahtet (ROADMAP 6.6): nur „Ziel aufschalten"
## (network.lock_target; Server-Quittung per combat_result_received) und
## die Session-Bookmarks. Alle weiteren Aktionen erscheinen disabled mit
## „(demnaechst)""-Suffix (overview.action_soon).
##
## Kein `class_name` (headless-freundlich, gleiches Muster wie
## fitting_window.gd).

const LOCALES := preload("res://scripts/locales.gd")
const OVERVIEW_MODEL_SCRIPT := preload("res://scripts/overview_model.gd")
const OVERVIEW_ROW_LIST_SCRIPT := preload("res://scripts/overview_row_list.gd")
const OVERVIEW_WINDOW_CHROME_SCRIPT := preload("res://scripts/overview_window_chrome.gd")
const OVERVIEW_CHROME_SELFTEST_SCRIPT := preload("res://scripts/overview_window_chrome_selftest.gd")
const OVERVIEW_FRAME_BUILDER_SCRIPT := preload("res://scripts/overview_frame_builder.gd")
const TOOLTIP_STYLE_SCRIPT := preload("res://scripts/tooltip_style.gd")
## v0.1.6.76 (UI-Design-Grundlage): zentrale Tokens + Theme-Builder.
const UI_TOKENS_SCRIPT := preload("res://scripts/ui_tokens.gd")
const UI_THEME_SCRIPT := preload("res://scripts/ui_theme_builder.gd")

## v0.1.6.47 (Roadmap 6.8s): Warp-Ziel wurde erfolgreich angefordert — main.gd
## reicht den Zeilen-Namen an das zentrierte Warp-HUD weiter (Zeile
## "Warp zu: <Name>"). Ergibt sich aus _request_warp (Erfolgspfade).
signal warp_requested(target_name: String)

## v0.1.6.52 (Roadmap 6.9c): "Springen" auf einer Stargate-Zeile wurde im
## Kontextmenue geklickt — main.gd reicht die Katalog-ID an den
## Sprungtor-Jump-Controller (activate_stargate). Forwarding aus dem
## Signal der Zeilenliste (overview_row_list.gd).
signal jump_requested(gate_id: String)

## Rahmen (v0.1.6.22): SVG-Asset verworfen — der Look kommt jetzt vom
## prozeduralen Builder im ZIELENSENSOREN-Stil (dunkelblau + 1-px-Akzentrand).
const PANEL_W := 760.0
const PANEL_H := 640.0

## Auswahl-Box Schnellaktionen (Reihenfolge) + Basis-Locale-Schluessel.
const QUICK_BASE_KEYS := ["menu_align", "menu_approach", "menu_orbit", "menu_keep", "menu_lock", "menu_jump"]

## Sortierbare Kopfzeilen-Spalten: [Schluessel, Locale-Schluessel].
const HEADER_COLUMNS := [
	["dist_m", "col_distance"],
	["name", "col_name"],
	["type_key", "col_type"],
	["speed_mps", "col_speed"],
]

## NetworkNode-Referenz (einmalig via setup()); ungetypt, weil die
## GDExtension-Klasse keinen class_name hat.
var _network: Node = null
var _model = OVERVIEW_MODEL_SCRIPT.new()
var _row_list
## Fenster-Chrome (Drag/Pin/Close/Resize) — wird in _build_ui erzeugt.
var _window_chrome = null
## Zuletzt empfangener Snapshot ( fuer Re-Feed beim Oeffnen des Panels).
var _snapshot: Dictionary = {}
var _own_entity_id: int = -1
## Hover-Quellen fuer den Anti-Jitter (Zeile und Bracket getrennt).
var _hover_row: String = ""
var _hover_bracket: String = ""

# --- UI-Referenzen (werden in _ready aufgebaut) ---
## Zentrierte Panel-Box (Bugfix v0.1.6.9): traegt Rahmen + Content.
var _panel_box: Control
var _frame_bg: Control
var _selected_label: Label
var _tab_buttons: Array = []
var _quick_buttons: Array = []
## Kopfzeilen-Spalten breiten sich proportional zur Zeilenliste auf (6.6d).
var _header_spacer: Control
var _header_buttons: Array = []
## Layout-Nacharbeit (Screenshot-Abnahme): Kopfzeile + Zeilenliste leben im
## gemeinsamen table_box-VBox-Kind des Tabellen-Scrollcontainers.
var _header_row: HBoxContainer
var _table_scroll: ScrollContainer
var _empty_label: Label


func _ready() -> void:
	# Full-Rect im Parent (Hud-CanvasLayer) + Mouse-Passthrough: das Panel ist
	# NON-MODAL (ROADMAP 6.6) — leere/flaechige Bereiche lassen Klicks zum
	# 3D-Raum durch, nur Widgets (Buttons/Zeilen) fangen Input. Anker auf
	# Viewport, damit die zentrierte Frame-Box korrekt layoutet (wie AimOverlay).
	set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	_build_frame()
	_build_ui()
	# Selbst-Test (nur mit Env RAGESPACE_OVERVIEW_SELFTEST): uebt die
	# Panel-Pfade headless (Zeilenbau, Tabs, Menue, oeffnen/schliessen).
	if OS.get_environment("RAGESPACE_OVERVIEW_SELFTEST") != "":
		if _model.self_test() != 0:
			push_warning("RageSpace: Overview-Selftest fehlgeschlagen.")
		if _window_chrome != null:
			# Chrome-Selftest ist eine Coroutine (wartet Frames, damit
			# global_position nach dem Layout valide ist; 6.11) und lebt
			# seit dem Datei-Split in overview_window_chrome_selftest.gd.
			var chrome_selftest := OVERVIEW_CHROME_SELFTEST_SCRIPT.new()
			chrome_selftest.setup(_window_chrome)
			var chrome_errors: int = await chrome_selftest.run()
			if chrome_errors != 0:
				push_warning("RageSpace: Overview-Chrome-Selftest fehlgeschlagen.")
		open_window()
		close_window()
		# WHY bedingtes Re-Open (v0.1.6.54): im kombinierten Lauf
		# (RAGESPACE_RMB_SELFTEST=1) haengt der RMB-Selbsttest parallel in
		# main._ready und wartet auf Zeilen — feed_snapshot() fuettert nur bei
		# Sichtbarkeit. Das obige close_window() (Bestands-Verhalten fuer den
		# Einzel-Lauf) liesse seinen Zeilen-Wait verhungern ("keine Zeilen
		# nach 15000 ms", v0.1.6.53-Bekannterbefund) — bei gesetztem RMB-Flag
		# bleibt das Panel deshalb offen.
		if OS.get_environment("RAGESPACE_RMB_SELFTEST") != "":
			open_window()


## Setzt die Netzwerk-Referenz (main.gd ruft das einmalig in _ready).
func setup(network: Node) -> void:
	_network = network


## main.gd speist pro WorldSnapshot: solange das Panel offen ist, wird das
## Modell gefuettert und die Liste neu gebaut; sonst nur zwischengelegt
## (das Oeffnen selbst feedet).
func feed_snapshot(snapshot: Dictionary, own_entity_id: int) -> void:
	_snapshot = snapshot
	_own_entity_id = own_entity_id
	if not visible:
		return
	_feed_model()
	_refresh()


func _feed_model() -> void:
	var space_objects: Array = []
	if _network != null:
		space_objects = _network.get_space_objects()
	_model.feed(str(_snapshot.get("system_id", "")), _snapshot, space_objects, _own_entity_id)


func open_window() -> void:
	visible = true
	# Platzierung beim Oeffnen (Prompt 6.11 Pkt. 5): Pin => Fix-State
	# (Viewport-% -> px), sonst Default-Formel (rechts 1 % / oben 10 %,
	# 500x541). Manuelle Geometrie der letzten Oeffnung endet hier; die
	# Geometrie owns die Fenster-Chrome.
	if _window_chrome != null:
		_window_chrome.apply_open_geometry()
	_feed_model()
	_refresh()


func close_window() -> void:
	visible = false
	_model.set_menu_open(false)
	_model.set_hover("")
	_hover_row = ""
	_hover_bracket = ""


## Verbindung getrennt (main._clear_ships): Zeilen leer, Auswahl zurueck;
## Bookmarks bleiben (Session-Wissen).
func reset() -> void:
	_model.reset()
	_snapshot = {}
	_own_entity_id = -1
	if visible:
		_refresh()


## Bracket-Ziele (liest space_brackets.gd pro Frame): Zeilen-ID + Szenen-
## Position. v0.1.6.36 (6.8i): Zeilen-`pos_f64` bleibt absolute Weltposition
## (Bookmark-Warp-Ziel!), die Brackets brauchen jedoch den schiffszentrierten
## Szenenraum — `scene_position_f64()` liefert f64-relativ zum letzten
## Feed-Ursprung; die f64->f32-Umrechnung hier ist die explizite
## Floating-Origin-Transformation (unproject_position verlangt f32).
## Leeres Array, solange das Panel geschlossen ist.
func get_bracket_targets() -> Array:
	var targets: Array = []
	if not visible:
		return targets
	for row in _model.visible_rows:
		var pos: PackedFloat64Array = _model.scene_position_f64(row)
		var row_id := str(row.get("row_id", ""))
		targets.append({
			"row_id": row_id,
			"pos": Vector3(float(pos[0]), float(pos[1]), float(pos[2])),
			"selected": row_id == _model.selected_row_id,
			"entity_id": int(row.get("entity_id", -1)),
		})
	return targets


## v0.1.6.16 (Prompt 6.6d): Weltraumbereich des Fensters (Viewport-Px) —
## main.gd clamped das Mausrad daran: Zeiger ueber dem Panel => GUI scrollt.
func window_rect() -> Rect2:
	if _panel_box == null:
		return Rect2()
	return _panel_box.get_global_rect()


## Hover-Melden (Zeilen per Signal, Brackets per Aufruf bei Wechsel):
## beide Quellen pausieren den Re-Sort, solange irgendwo gehovert wird.
func _on_row_hover(row_id: String) -> void:
	_hover_row = row_id
	_update_hover_pause()


func set_bracket_hover(row_id: String) -> void:
	_hover_bracket = row_id
	_update_hover_pause()


## Aggregat beider Hover-Quellen (Zeilenliste + Bracket) ins Modell spiegeln.
func _update_hover_pause() -> void:
	_model.set_hover_paused(not _hover_row.is_empty() or not _hover_bracket.is_empty())


## v0.1.6.30 (Bugfix): main.gd sperrt die Orbit-Kamera-Poll-Schleife, solange
## das Zeilen-Kontextmenue offen ist (RMB gehoert dann dem Menue, nicht der
## Kamera). Reicht das Modell-Flag der Zeilenliste defensiv durch.
func is_context_menu_open() -> bool:
	return _model != null and _model.menu_open


## Rahmen (v0.1.6.76): prozedural im Look von overview_frame.webp (siehe
## overview_frame_builder.gd — 9-Slice des Webp verworfen). mouse_filter IGNORE.
func _build_frame() -> void:
	_panel_box = Control.new()
	_panel_box.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(_panel_box)
	_panel_box.set_anchors_and_offsets_preset(Control.PRESET_CENTER)
	_panel_box.offset_left = -PANEL_W * 0.5
	_panel_box.offset_top = -PANEL_H * 0.5
	_panel_box.offset_right = PANEL_W * 0.5
	_panel_box.offset_bottom = PANEL_H * 0.5
	# Builder haengt Haupt-Rahmen + 44-px-Titelband an _panel_box; das
	# Haupt-Panel kommt zurueck (Full-Rect + mouse_filter IGNORE setzt der
	# Builder selbst).
	_frame_bg = OVERVIEW_FRAME_BUILDER_SCRIPT.build(_panel_box)


## Content (v0.1.6.76 Margen aus ui_tokens.gd): Tabs, Auswahl-Box,
## Kopfzeile, Zeilenliste. Haengt als FULL_RECT-Kind an der zentrierten
## _panel_box (Bugfix v0.1.6.9: bisher an der Fullscreen-Wurzel ⇒ Layout
## oben-links). Oben = 44-px-Band + 8 Puffer (fix, an Chrome-Marge gebunden).
func _build_ui() -> void:
	# v0.1.6.76: gemeinsames Theme (cached) — Label-/Button-Zustaende +
	# PanelContainer-Standard (Zeilen) kommen aus den zentralen Tokens.
	var theme := UI_THEME_SCRIPT.build()
	var content := MarginContainer.new()
	content.theme = theme
	content.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	# Godot 4: MarginContainerInsets laufen ueber Theme-Konstanten (wie in
	# controls_menu.gd) — direkte margin_*-Properties gibt es hier nicht.
	# Oben = 44-px-Titelband + 8 px Puffer (fix).
	content.add_theme_constant_override("margin_left", int(UI_TOKENS_SCRIPT.CONTENT_MARGIN_SIDE))
	content.add_theme_constant_override("margin_top", 52)
	content.add_theme_constant_override("margin_right", int(UI_TOKENS_SCRIPT.CONTENT_MARGIN_SIDE))
	content.add_theme_constant_override("margin_bottom", int(UI_TOKENS_SCRIPT.CONTENT_MARGIN_BOTTOM))
	_panel_box.add_child(content)
	var vbox := VBoxContainer.new()
	vbox.add_theme_constant_override("separation", 6)
	content.add_child(vbox)
	# Titel lebt im 44-px-Band des Frame-Builders (kein zweites Titel-Label
	# im Content — v0.1.6.23: Doppel-Titel raus).
	# Filter-Tabs (exklusive Gruppe; umbrechen bei Enge — bleiben so immer
	# innerhalb des Fensters, Layout-Nacharbeit nach 1920x1080-Screenshot).
	var tab_row := HFlowContainer.new()
	tab_row.add_theme_constant_override("h_separation", 4)
	tab_row.add_theme_constant_override("v_separation", 4)
	var group := ButtonGroup.new()
	for filter_name in OVERVIEW_MODEL_SCRIPT.FILTERS:
		var button := Button.new()
		button.text = LOCALES.t("overview.tab_" + filter_name)
		button.toggle_mode = true
		button.button_group = group
		button.pressed.connect(_on_tab_pressed.bind(filter_name))
		tab_row.add_child(button)
		_tab_buttons.append(button)
	vbox.add_child(tab_row)
	_tab_buttons[0].button_pressed = true
	# Auswahl-Box: Zielname + Distanz + Schnellaktionen.
	_selected_label = Label.new()
	_selected_label.text = LOCALES.t("overview.selected_none")
	_selected_label.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	vbox.add_child(_selected_label)
	var quick_row := HBoxContainer.new()
	quick_row.add_theme_constant_override("separation", 4)
	# Tooltips (v0.1.6.21): Aktions-Name + Klammer nur bei menu_lock (echtes Binding); Font live vom Panel-Theme.
	var tip_font := get_theme_font_size("font_size")
	var lock_hint := TOOLTIP_STYLE_SCRIPT.binding_hint("target_nearest")
	for i in QUICK_BASE_KEYS.size():
		var button := Button.new()
		button.disabled = true
		button.text = LOCALES.t("overview." + QUICK_BASE_KEYS[i])
		# v0.1.6.23: Buttons dürfen schrumpfen (kein Min-Overrun des Rahmens):
		# clip_text lässt den Button unter seiner Textbreite wachsen/schrumpfen
		# (Godot 4.8: ohne clip_text ist der Button immer textbreit); der volle
		# Text bleibt im Tooltip.
		button.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		button.custom_minimum_size = Vector2.ZERO
		button.clip_text = true
		button.pressed.connect(_on_quick_pressed.bind(i))
		button.tooltip_text = button.text + (lock_hint if QUICK_BASE_KEYS[i] == "menu_lock" else "")
		TOOLTIP_STYLE_SCRIPT.apply(button, tip_font)
		quick_row.add_child(button)
		_quick_buttons.append(button)
	vbox.add_child(quick_row)
	# Tabelle: Kopfzeile + Zeilenliste in EINEM ScrollContainer (horizontal
	# und vertikal AUTO): gemeinsame Breite = 1:1-Alignment von Spalten und
	# Kopfzeile; bei Enge Scrollbalken statt Ueberlauf ueber den Rahmen
	# (clip_contents); der ScrollContainer kapselt ausserdem die
	# Min-Size-Feedback-Schleife aus 6.6c/6.6e strukturell ab.
	var table_scroll := ScrollContainer.new()
	table_scroll.size_flags_vertical = Control.SIZE_EXPAND_FILL
	table_scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_AUTO
	table_scroll.vertical_scroll_mode = ScrollContainer.SCROLL_MODE_AUTO
	table_scroll.clip_contents = true # v0.1.6.19: nichts ueber den Rahmen
	vbox.add_child(table_scroll)
	_table_scroll = table_scroll
	var table_box := VBoxContainer.new()
	# Mindestbreite der Tabelle: darunter scrollt horizontal (Zeilen/
	# Spalten bleiben lesbar), statt den Rahmen zu ueberstrahlen.
	table_box.custom_minimum_size.x = OVERVIEW_ROW_LIST_SCRIPT.TABLE_MIN_W
	table_box.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	table_scroll.add_child(table_box)
	# Kopfzeile: vier sortierbare Spalten + Glyph-Spacer der Zeilenliste.
	var header_row := HBoxContainer.new()
	header_row.add_theme_constant_override("separation", OVERVIEW_ROW_LIST_SCRIPT.COL_SEP)
	_header_spacer = Control.new()
	header_row.add_child(_header_spacer)
	for i in HEADER_COLUMNS.size():
		var button := Button.new()
		button.text = LOCALES.t("overview." + HEADER_COLUMNS[i][1])
		# v0.1.6.23: clip_text — sonst propapiert der Button seine TEXT-min
		# zusaetzlich zur Spaltenbreite und der Content ueberlaeuft den
		# Rahmen um wenige px.
		button.clip_text = true
		button.pressed.connect(_on_header_pressed.bind(HEADER_COLUMNS[i][0]))
		header_row.add_child(button)
		_header_buttons.append(button)
	table_box.add_child(header_row)
	_header_row = header_row
	# Zeilenliste + Leer-Hinweis.
	_row_list = OVERVIEW_ROW_LIST_SCRIPT.new()
	_row_list.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	_row_list.setup(self, _model)
	_row_list.columns_resized.connect(_on_row_list_columns_resized)
	# v0.1.6.52 (Roadmap 6.9c): Sprungtor-Sprung an main.gd forwarden
	# (dort verdrahtet der Jump-Controller das Signal mit request_jump).
	_row_list.stargate_jump_requested.connect(jump_requested.emit)
	table_box.add_child(_row_list)
	_empty_label = Label.new()
	_empty_label.text = LOCALES.t("overview.empty")
	# Layout-Nacharbeit: umbrechen statt 221-px-Minumbreite — sonst treibt
	# der Leer-Hinweis bei schmalem Fenster die ganze Content-Spalte ueber
	# den Rahmen (Min-Size-Feedback via MarginContainer).
	_empty_label.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	_empty_label.visible = false
	vbox.add_child(_empty_label)
	_row_list.set_empty_label(_empty_label)
	# Fenster-Chrome (v0.1.6.10) zuletzt erzeugt (Input-Prioritaet).
	_window_chrome = OVERVIEW_WINDOW_CHROME_SCRIPT.new()
	_panel_box.add_child(_window_chrome)
	_window_chrome.build(self, _panel_box, content, PANEL_W, PANEL_H, 52, false)


# ---------------------------------------------------------------------------
# Refresh + Eingaben (Tabs, Kopfzeile, Schnellaktionen)
# ---------------------------------------------------------------------------

func _refresh() -> void:
	# Defensiv (Bugfix v0.1.6.9): feed_snapshot/open_window koennten vor
	# _ready laufen — ohne Guard crasht _row_list.refresh() auf Nil.
	if _row_list == null:
		return
	_row_list.refresh()
	# v0.1.6.31 (Bugfix, Safety-Net): Orbit-Gate re-synchronisieren — faellt
	# menu_open zurueck, sobald das Zeilen-Kontextmenue nicht mehr sichtbar
	# ist (sonst sperrt main._update_orbit_state die Orbit-Kamera dauerhaft;
	# der 4.8-Bug liess genau diesen Zustand haengen).
	_row_list.sync_menu_open_flag()
	_refresh_selected()
	_refresh_header()


func _refresh_selected() -> void:
	var row := _model.selected_row()
	if row.is_empty():
		_selected_label.text = LOCALES.t("overview.selected_none")
	else:
		_selected_label.text = "%s — %s" % [
			str(row.get("name", "")),
			_model.format_distance(float(row.get("dist_m", 0.0))),
		]
	# Schnellaktionen: nur "Ziel aufschalten" ist live (ROADMAP 6.6),
	# der Rest bleibt disabled mit "(demnaechst)"-Suffix.
	var lockable: bool = not row.is_empty() and bool(row.get("lockable", false))
	var soon := " " + LOCALES.t("overview.action_soon")
	for i in _quick_buttons.size():
		var button: Button = _quick_buttons[i]
		if i == 4:
			button.disabled = not lockable
			button.text = LOCALES.t("overview.menu_lock")
		else:
			button.disabled = true
			button.text = LOCALES.t("overview." + QUICK_BASE_KEYS[i]) + soon
	_row_list.style_selected(_model.selected_row_id)


func _refresh_header() -> void:
	for i in _header_buttons.size():
		var button: Button = _header_buttons[i]
		var column: String = HEADER_COLUMNS[i][0]
		var suffix := ""
		if _model.sort_column == column:
			suffix = " ▲" if _model.sort_asc else " ▼"
		button.text = LOCALES.t("overview." + HEADER_COLUMNS[i][1]) + suffix


func _on_tab_pressed(filter_name: String) -> void:
	_model.set_filter(filter_name)
	_refresh()


func _on_header_pressed(column: String) -> void:
	_model.set_sort(column)
	_refresh()


func _on_quick_pressed(index: int) -> void:
	# Nur Index 4 ("Ziel aufschalten") ist live; der Rest ist disabled.
	if index != 4:
		return
	var row := _model.selected_row()
	if not row.is_empty():
		_request_lock(row)


## Einzige live verdrahtete Server-Aktion (ROADMAP 6.6): Ziel ueber die
## Bridge sperren; der Server quittiert per combat_result_received
## (main.gd zeigt die Meldung im HUD).
func _request_lock(row: Dictionary) -> void:
	var entity_id := int(row.get("entity_id", -1))
	if _network == null or entity_id < 0:
		print("RageSpace: Ziel-Lock nicht moeglich (kein Netzwerk/Ziel).")
		return
	if _network.lock_target(entity_id):
		print("RageSpace: Ziel-Lock angefordert: entity_id=%d." % entity_id)
	else:
		push_warning("RageSpace: Ziel-Lock fehlgeschlagen (entity_id=%d)." % entity_id)


## v0.1.6.29 (Prompt 6.8d): Warp zu einer Ziel-Zeile ausserhalb des Grids
## mit echter Ankunftsdistanz. Entitaets-Zeilen (Schiff/Asteroid/Wrack,
## entity_id >= 0) -> warp_to_target; Bookmark-Zeilen (category "bookmark")
## -> warp_to_position (reine Welt-Position aus row.pos_f64); Space-Object-
## Zeilen (row_id "obj:<katalog_id>") -> warp_to_object. `range_m` ist die
## gewuenschte Ankunftsdistanz in Metern (0 = direkt am Ziel); der Server
## streut deterministisch um das Ziel und laeuft den 4-Phasen-Warp.
## Quittung/Fehler kommen per warp_result_received bzw. warp_telemetry_
## received (an main.gd gebunden, nicht hier). v0.1.6.47 (6.8s): bei
## Erfolg geht das warp_requested-Signal mit dem Zeilen-Namen raus —
## main.gd reicht ihn an das zentrierte Warp-HUD weiter ("Warp zu: <Name>").
## v0.1.6.59 (Prompt 6.59): `instant` (Default false) erzwingt den
## Sofort-Sprung per Kommando — der Server zweigt auch im Produktions-
## Modus `Timed` auf den Instant-Pfad um. v0.1.6.60 (Prompt 6.60):
## der Doppelklick nutzt nicht mehr diesen Pfad, sondern
## _request_approach; das RMB-Kontextmenue bleibt beim Timed-Warp
## (`false`).
func _request_warp(row: Dictionary, range_m: float, instant: bool = false) -> void:
	var entity_id := int(row.get("entity_id", -1))
	var row_id := str(row.get("row_id", ""))
	var category := str(row.get("category", ""))
	## v0.1.6.47 (6.8s): Ziel-Name fuer das Warp-HUD ("Warp zu: <Name>").
	var target_name := str(row.get("name", ""))
	if _network == null:
		print("RageSpace: Warp nicht moeglich (kein Netzwerk).")
		return
	if entity_id >= 0:
		if _network.warp_to_target(entity_id, range_m, instant):
			print("RageSpace: Warp angefordert: entity_id=%d, range_m=%.0f." % [entity_id, range_m])
			emit_signal("warp_requested", target_name)
		else:
			push_warning("RageSpace: Warp fehlgeschlagen (entity_id=%d)." % entity_id)
	elif category == "bookmark":
		var pos: PackedFloat64Array = row.get("pos_f64", PackedFloat64Array([0.0, 0.0, 0.0]))
		if _network.warp_to_position(pos, range_m, instant):
			print("RageSpace: Bookmark-Warp angefordert: row_id=%s, range_m=%.0f." % [row_id, range_m])
			emit_signal("warp_requested", target_name)
		else:
			push_warning("RageSpace: Bookmark-Warp fehlgeschlagen (row_id=%s)." % row_id)
	elif row_id.begins_with("obj:"):
		var object_id := row_id.substr(4)
		if _network.warp_to_object(object_id, range_m, instant):
			print("RageSpace: Warp angefordert: object_id=%s, range_m=%.0f." % [object_id, range_m])
			emit_signal("warp_requested", target_name)
		else:
			push_warning("RageSpace: Warp fehlgeschlagen (object_id=%s)." % object_id)
	else:
		print("RageSpace: Warp nicht moeglich (kein Ziel).")


## v0.1.6.28 (Prompt 6.8c): eigenstaendiges Align-Manover zu einer Zeile
## (ohne Warp-Ausloesung); gleiche Entitaets-/Objekt-Unterscheidung wie
## _request_warp. Der Server fliegt die Zielpeilung an; Phase via
## warp_telemetry_received, Fehler via warp_result_received.
func _request_align(row: Dictionary) -> void:
	var entity_id := int(row.get("entity_id", -1))
	var row_id := str(row.get("row_id", ""))
	if _network == null:
		print("RageSpace: Align nicht moeglich (kein Netzwerk).")
		return
	if entity_id >= 0:
		if _network.align_to_target(entity_id, false):
			print("RageSpace: Align angefordert: entity_id=%d." % entity_id)
		else:
			push_warning("RageSpace: Align fehlgeschlagen (entity_id=%d)." % entity_id)
	elif row_id.begins_with("obj:"):
		var object_id := row_id.substr(4)
		if _network.align_to_object(object_id, false):
			print("RageSpace: Align angefordert: object_id=%s." % object_id)
		else:
			push_warning("RageSpace: Align fehlgeschlagen (object_id=%s)." % object_id)
	else:
		print("RageSpace: Align nicht moeglich (kein Ziel).")


## v0.1.6.60 (Prompt 6.60): sichtbarer Anflug-Autopilot zu einer Zeile
## (Doppelklick im Zeilen-List; User-Wunsch: "NICHT SPRINGEN!"). Der
## Server fliegt mit 50 % Schub zum Ziel (Ankunft bei ~500 m,
## Drehrate <= 90 Grad/s); Abbruch per manuellem FlightInput oder
## Ctrl+Space (_request_cancel_warp bricht auch den Anflug). Antwort
## via warp_result_received, Fehler ebenfalls.
func _request_approach(row: Dictionary) -> void:
	var entity_id := int(row.get("entity_id", -1))
	var row_id := str(row.get("row_id", ""))
	if _network == null:
		print("RageSpace: Anflug nicht moeglich (kein Netzwerk).")
		return
	if entity_id >= 0:
		if _network.align_to_target(entity_id, true):
			print("RageSpace: Anflug angefordert: entity_id=%d." % entity_id)
		else:
			push_warning("RageSpace: Anflug fehlgeschlagen (entity_id=%d)." % entity_id)
	elif row_id.begins_with("obj:"):
		var object_id := row_id.substr(4)
		if _network.align_to_object(object_id, true):
			print("RageSpace: Anflug angefordert: object_id=%s." % object_id)
		else:
			push_warning("RageSpace: Anflug fehlgeschlagen (object_id=%s)." % object_id)
	else:
		print("RageSpace: Anflug nicht moeglich (kein Ziel).")


## v0.1.6.28 (Prompt 6.8c): laufenden Warp abbrechen (Ctrl+Space, von main.gd
## gepollt). Idempotent beim Server (kein laufender Warp = No-op); der Abbruch
## endet mit zuverlaessiger Idle-Telemetrie (godot_bridge.rs cancel_warp).
func _request_cancel_warp() -> void:
	if _network == null:
		return
	if _network.cancel_warp():
		print("RageSpace: Warp-Abbruch angefordert.")
	else:
		push_warning("RageSpace: Warp-Abbruch fehlgeschlagen.")


## v0.1.6.16 (6.6d): Kopfzeilen-Spalten proportional — folgt dem Resize live.
func _on_row_list_columns_resized(avail: float) -> void:
	if _header_buttons.is_empty() or _header_spacer == null or avail <= 0.0 or _table_scroll == null:
		return
	# Layout-Nacharbeit (Screenshot-Abnahme): Kopfzeile und Zeilenliste
	# liegen im gemeinsamen table_box (1:1-Alignment). Die Zielbreite leitet
	# sich vom Scroll-Viewport ab (eltern-getrieben, stabil) NICHT von der
	# Zeilenlisten-Messung: sonst feedbackt die Kopfzeilen-Min-Size in die
	# table_box-Breite zurück und bliebe auf der groessten bisherigen avail
	# haengen (Runaway wie 6.6c/6.6e). Unter TABLE_MIN_W zeigt der Scroll
	# einen horizontalen Balken statt zu quetschen.
	var target := maxf(_table_scroll.size.x, OVERVIEW_ROW_LIST_SCRIPT.TABLE_MIN_W)
	var widths: Array = OVERVIEW_ROW_LIST_SCRIPT.column_widths(target)
	_header_spacer.custom_minimum_size.x = float(widths[0])
	for i in _header_buttons.size():
		_header_buttons[i].custom_minimum_size.x = float(widths[i + 1])