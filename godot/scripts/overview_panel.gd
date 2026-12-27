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
## Rahmen: Default ist der PROZEDURALE StyleBoxFlat-Rahmen aus
## overview_frame_builder.gd (6.11 Follow-up; USE_FRAME_ASSET=false — der
## PNG-Rahmen via STRETCH_SCALE verzerrte beim Resize/Drag). Der Asset-
## Lade-Zweig fuer `assets_data/ui/hud/overview_frame.png` (1344x756 RGBA;
## Pfad liegt außerhalb von res://, deshalb FileAccess.file_exists +
## Image.load_from_file + ImageTexture.create_from_image, Bugfix v0.1.6.9;
## FRAME_REGION = gemessene Alpha-BBox) bleibt fuer den SVG-Nachfolger
## erhalten. Chrome-Selbst-Test: overview_window_chrome_selftest.gd.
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

## Rahmen-Asset + Region auf dem Canvas; Panel-Innenmass matcht das Crop-
## Aspekt (561:607 = gemessene Alpha-BBox) — kein Letterboxing, keine
## Verzerrung bei STRETCH_SCALE. PANEL_W/PANEL_H sind die Start- und
## Default-Groesse (v0.1.6.11: Default-Platzierung); die live Groesse
## (+ Clamp/Resize/Fix-State) owns die Fenster-Chrome (v0.1.6.10/6.11).
## PNG-Rahmen deaktiviert (6.11 Follow-up): Default ist der prozedurale
## StyleBoxFlat-Rahmen (overview_frame_builder.gd); Asset-Zweig bleibt.
const USE_FRAME_ASSET := false
const FRAME_PATH := "../assets_data/ui/hud/overview_frame.png"
const FRAME_REGION := Rect2(392.0, 75.0, 561.0, 607.0)
const PANEL_W := 500.0
const PANEL_H := 541.0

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
var _title_label: Label
var _selected_label: Label
var _tab_buttons: Array = []
var _quick_buttons: Array = []
var _header_buttons: Array = []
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


## Bracket-Ziele (liest space_brackets.gd pro Frame): Zeilen-ID +
## Weltposition. Die f64->f32-Umrechnung passiert hier (explizite
## Floating-Origin-Transformation; unproject_position verlangt f32).
## Leeres Array, solange das Panel geschlossen ist.
func get_bracket_targets() -> Array:
	var targets: Array = []
	if not visible:
		return targets
	for row in _model.visible_rows:
		var pos: PackedFloat64Array = row.get("pos_f64", PackedFloat64Array())
		var row_id := str(row.get("row_id", ""))
		targets.append({
			"row_id": row_id,
			"pos": Vector3(float(pos[0]), float(pos[1]), float(pos[2])),
			"selected": row_id == _model.selected_row_id,
		})
	return targets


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


## Rahmen: Prozedural-Pfad ist Default (overview_frame_builder.gd,
## USE_FRAME_ASSET=false); Asset-first bleibt als Zweig erhalten.
## mouse_filter IGNORE, damit der Rahmen nie die Maus blockiert.
func _build_frame() -> void:
	# Zentrierte Panel-Box (Muster fitting_window.gd: zentrale Box mit
	# PRESET_CENTER + Offsets; Rahmen und Content haengen als FULL_RECT-
	# Kinder DARINN). Bugfix v0.1.6.9: content haengte bisher an der
	# Fullscreen-Wurzel und layoutete viewport-weit oben-links am leeren
	# Rahmen vorbei. mouse_filter IGNORE wie die Wurzel (NON-MODAL).
	_panel_box = Control.new()
	_panel_box.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(_panel_box)
	_panel_box.set_anchors_and_offsets_preset(Control.PRESET_CENTER)
	_panel_box.offset_left = -PANEL_W * 0.5
	_panel_box.offset_top = -PANEL_H * 0.5
	_panel_box.offset_right = PANEL_W * 0.5
	_panel_box.offset_bottom = PANEL_H * 0.5
	# Asset-Ladung (nur mit USE_FRAME_ASSET=true): FRAME_PATH liegt
	# außerhalb von res:// — ResourceLoader exists()/load() kennen solche
	# Pfade nicht (Bugfix v0.1.6.9). Deshalb globalize_path +
	# FileAccess.file_exists; in Godot 4.8 gibt Image.load_from_file das
	# geladene Image zurueck (bei Fehler null/leer) => Guards, dann
	# ImageTexture als Atlas-Quelle. Fallback bleibt für fehlende/
	# beschaedigte PNGs.
	var tex: Texture2D = null
	if USE_FRAME_ASSET:
		var abs_path := ProjectSettings.globalize_path("res://" + FRAME_PATH)
		if FileAccess.file_exists(abs_path):
			var img := Image.new()
			var loaded: Image = img.load_from_file(abs_path)
			if loaded != null and not loaded.is_empty():
				tex = ImageTexture.create_from_image(loaded)
	if tex != null:
		var atlas := AtlasTexture.new()
		atlas.atlas = tex
		atlas.region = FRAME_REGION
		var rect := TextureRect.new()
		rect.texture = atlas
		# Aspect der Box == Aspect des Crops: STRETCH_SCALE fuellt exakt,
		# ohne Letterboxing und ohne Verzerrung.
		rect.stretch_mode = TextureRect.STRETCH_SCALE
		rect.expand = true
		_frame_bg = rect
	else:
		# Prozedural-Pfad (Default): Builder haengt Haupt-Rahmen + 44-px-
		# Titelband + Eckwinkel an _panel_box; das Haupt-Panel kommt zurueck
		# (Full-Rect + mouse_filter IGNORE setzt der Builder selbst).
		_frame_bg = OVERVIEW_FRAME_BUILDER_SCRIPT.build(_panel_box)


## Content: Titelzeile (nur Asset-Pfad), Tabs, Auswahl-Box, Kopfzeile,
## Zeilenliste. Haengt als FULL_RECT-Kind an der zentrierten _panel_box
## (Bugfix v0.1.6.9: bisher an der Fullscreen-Wurzel => Layout oben-links).
## Insets: Asset-Pfad meidet den eingebrannten Titelbalken (im Crop bis
## y~186 => ~100 px bei Panel-Hoehe 541); Prozedural: oben 52 px (44-px-
## Band + 8 Puffer, fix).
func _build_ui() -> void:
	var content := MarginContainer.new()
	content.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	var asset_path: bool = _frame_bg is TextureRect
	# Godot 4: MarginContainerInsets laufen ueber Theme-Konstanten (wie in
	# controls_menu.gd) — direkte margin_*-Properties gibt es hier nicht.
	if asset_path:
		content.add_theme_constant_override("margin_left", 26)
		content.add_theme_constant_override("margin_top", 100)
		content.add_theme_constant_override("margin_right", 26)
		content.add_theme_constant_override("margin_bottom", 22)
	else:
		# Prozedural: oben = 44-px-Titelband + 8 px Puffer (fix, kein
		# Resize-Skalen; das skaliert nur den Asset-Pfad).
		content.add_theme_constant_override("margin_left", 14)
		content.add_theme_constant_override("margin_top", 52)
		content.add_theme_constant_override("margin_right", 14)
		content.add_theme_constant_override("margin_bottom", 12)
	_panel_box.add_child(content)
	var vbox := VBoxContainer.new()
	vbox.add_theme_constant_override("separation", 6)
	content.add_child(vbox)
	if asset_path:
		# Titelzeile nur im Asset-Pfad (unsichtbar — der Titel ist ins PNG
		# eingebrannt; das ✕ sitzt als Overlay-Button der Chrome; ESC/O
		# schliessen). Im Prozedural-Pfad lebt das OVERVIEW-Label im
		# Titelband des Frame-Builders.
		var title_row := HBoxContainer.new()
		_title_label = Label.new()
		_title_label.text = LOCALES.t("overview.title")
		_title_label.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		_title_label.add_theme_font_size_override("font_size", 16)
		_title_label.visible = false
		title_row.add_child(_title_label)
		vbox.add_child(title_row)
	# Filter-Tabs (exklusive Gruppe).
	var tab_row := HBoxContainer.new()
	tab_row.add_theme_constant_override("separation", 4)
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
	for i in QUICK_BASE_KEYS.size():
		var button := Button.new()
		button.disabled = true
		button.text = LOCALES.t("overview." + QUICK_BASE_KEYS[i])
		button.pressed.connect(_on_quick_pressed.bind(i))
		quick_row.add_child(button)
		_quick_buttons.append(button)
	vbox.add_child(quick_row)
	# Kopfzeile: vier sortierbare Spalten.
	var header_row := HBoxContainer.new()
	for i in HEADER_COLUMNS.size():
		var button := Button.new()
		button.text = LOCALES.t("overview." + HEADER_COLUMNS[i][1])
		button.pressed.connect(_on_header_pressed.bind(HEADER_COLUMNS[i][0]))
		header_row.add_child(button)
		_header_buttons.append(button)
	vbox.add_child(header_row)
	# Zeilenliste (ScrollContainer) + Leer-Hinweis.
	var scroll := ScrollContainer.new()
	scroll.size_flags_vertical = Control.SIZE_EXPAND_FILL
	scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	vbox.add_child(scroll)
	_row_list = OVERVIEW_ROW_LIST_SCRIPT.new()
	_row_list.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	_row_list.setup(self, _model)
	scroll.add_child(_row_list)
	_empty_label = Label.new()
	_empty_label.text = LOCALES.t("overview.empty")
	_empty_label.visible = false
	vbox.add_child(_empty_label)
	_row_list.set_empty_label(_empty_label)
	# Fenster-Chrome (v0.1.6.10): Drag-Leiste, Pin/Close-Overlay, Resize-
	# Grip — zuletzt erzeugt, damit sie ueber dem Content liegen (Input-
	# Prioritaet). Margin-Base: Asset 100 (skalierend), Prozedural 52 (fix).
	_window_chrome = OVERVIEW_WINDOW_CHROME_SCRIPT.new()
	_panel_box.add_child(_window_chrome)
	_window_chrome.build(self, _panel_box, content, PANEL_W, PANEL_H, 100 if asset_path else 52, asset_path)


# ---------------------------------------------------------------------------
# Refresh + Eingaben (Tabs, Kopfzeile, Schnellaktionen)
# ---------------------------------------------------------------------------

func _refresh() -> void:
	# Defensiv (Bugfix v0.1.6.9): feed_snapshot/open_window koennten vor
	# _ready laufen — ohne Guard crasht _row_list.refresh() auf Nil.
	if _row_list == null:
		return
	_row_list.refresh()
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