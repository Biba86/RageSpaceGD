extends VBoxContainer
## Zeilenliste des Uebersichts-Panels (Prompt 6.6, v0.1.6.7) — Subkomponente
## wie fitting_module_list.gd fuer das Fitting-Fenster: baut die Zeilen aus
## den Sichtzeilen des Modells, faengt Zeilen-Eingaben (LMB = waehlen,
## RMB = Kontextmenue) und gehoert das Popup-Menue mit den Grid-Lage-
## Abhaengigen Aktionen (ROADMAP 6.6: im Grid Approach/Orbit/Keep/Jump/
## Dock, darueber Warp/Align; Live nur Ziel-Lock + Bookmarks).
##
## Kein `class_name` (headless-freundlich, gleiches Muster wie
## fitting_module_list.gd / fitting_slot.gd).

const LOCALES := preload("res://scripts/locales.gd")
const MODEL_SCRIPT := preload("res://scripts/overview_model.gd")

## Spaltenbreiten (px) fuer Zeilen.
const COL_DIST_W := 92.0
const COL_SPEED_W := 74.0

## Zeilen-Glyphe je Art (Fallback fuer unbekannte Arten: "?").
const GLYPHS := {
	"ship": "▲", "asteroid": "●", "wreck": "✕", "station": "▣",
	"stargate": "◈", "planet": "●", "moon": "○", "star": "☀",
	"asteroid_belt": "≋", "beacon": "◇", "bookmark": "★",
}

## Popup-Menue-ID`s nur fuer die LEBENDEN Aktionen (Rest disabled).
const MENU_LOCK := 100
const MENU_BM_ADD := 101
const MENU_BM_REMOVE := 102

## Kontextmenue-Reichweiten (m) + Locale-Schluessel je Position.
const ORBIT_RANGES := [500.0, 1000.0, 2500.0, 5000.0, 10_000.0, 20_000.0]
const ORBIT_RANGE_KEYS := ["range_500m", "range_1km", "range_2_5km", "range_5km", "range_10km", "range_20km"]
const KEEP_RANGES := [1000.0, 2500.0, 5000.0, 10_000.0, 20_000.0]
const KEEP_RANGE_KEYS := ["range_1km", "range_2_5km", "range_5km", "range_10km", "range_20km"]
const WARP_RANGES := [10_000.0, 20_000.0, 30_000.0, 50_000.0, 70_000.0, 100_000.0]
const WARP_RANGE_KEYS := ["range_10km", "range_20km", "range_30km", "range_50km", "range_70km", "range_100km"]

## Uebersichts-Panel (ungetypt, kein class_name) + Datenmodell.
var _panel = null
var _model = null
## Leer-Hinweis-Label des Panels (sichtbar, wenn keine Zeile uebrig ist).
var _empty_label: Label = null
## Zeilen-ID -> Zeilenknoten ( fuer Auswahl-Hervorhebung).
var _row_nodes: Dictionary = {}
## Zeile, fuer die das Kontextmenue geoeffnet wurde.
var _menu_row: Dictionary = {}
var _popup: PopupMenu


## Einmalige Verdrahtung durch das Panel (in dessen _build_ui).
func setup(panel, model) -> void:
	_panel = panel
	_model = model


func set_empty_label(label: Label) -> void:
	_empty_label = label


## Baut die Zeilenliste aus den Sichtzeilen des Modells neu auf.
func refresh() -> void:
	for child in get_children():
		remove_child(child)
		child.free()
	_row_nodes.clear()
	for row in _model.visible_rows:
		add_child(_make_row_node(row))
	if _empty_label != null:
		_empty_label.visible = _model.visible_rows.is_empty()


## Auswahl-Hervorhebung der Zeilen (ruft das Panel bei jeder Auswahl).
func style_selected(row_id: String) -> void:
	for node_id in _row_nodes:
		var panel: Control = _row_nodes[node_id]
		panel.modulate = Color(0.55, 0.85, 1.0) if node_id == row_id else Color.WHITE


## Eine Zeile: Glyphe | Distanz | Name | Typ | Tempo. LMB waehlt,
## RMB oeffnet das Kontextmenue; Hover pausiert den Re-Sort.
func _make_row_node(row: Dictionary) -> Control:
	var panel := PanelContainer.new()
	panel.mouse_filter = Control.MOUSE_FILTER_STOP
	var row_id := str(row.get("row_id", ""))
	panel.gui_input.connect(_on_row_input.bind(row))
	panel.mouse_entered.connect(_panel._on_row_hover.bind(row_id))
	panel.mouse_exited.connect(_panel._on_row_hover.bind(""))
	var hbox := HBoxContainer.new()
	panel.add_child(hbox)
	var glyph := Label.new()
	glyph.text = str(GLYPHS.get(str(row.get("kind", "")), "?"))
	glyph.custom_minimum_size.x = 20.0
	hbox.add_child(glyph)
	var dist := Label.new()
	dist.text = _model.format_distance(float(row.get("dist_m", 0.0)))
	dist.custom_minimum_size.x = COL_DIST_W
	dist.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
	hbox.add_child(dist)
	var name_label := Label.new()
	name_label.text = str(row.get("name", ""))
	name_label.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	name_label.clip_text = true
	hbox.add_child(name_label)
	var type_label := Label.new()
	type_label.text = LOCALES.t("overview." + str(row.get("type_key", "type_bookmark")))
	type_label.custom_minimum_size.x = 90.0
	hbox.add_child(type_label)
	var speed := Label.new()
	var speed_mps := float(row.get("speed_mps", -1.0))
	if speed_mps < 0.0:
		speed.text = LOCALES.t("overview.speed_static")
	else:
		speed.text = "%.0f m/s" % speed_mps
	speed.custom_minimum_size.x = COL_SPEED_W
	speed.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
	hbox.add_child(speed)
	_row_nodes[row_id] = panel
	return panel


func _on_row_input(event: InputEvent, row: Dictionary) -> void:
	if not (event is InputEventMouseButton):
		return
	var button := event as InputEventMouseButton
	if not button.pressed:
		return
	match button.button_index:
		MOUSE_BUTTON_LEFT:
			_model.select_row(str(row.get("row_id", "")))
			_panel._refresh_selected()
			if button.double_click:
				print("RageSpace: Doppelklick — Standardaktion folgt mit einem spaeteren Prompt.")
			accept_event()
		MOUSE_BUTTON_RIGHT:
			_open_context_menu(row)
			accept_event()


## Kontextmenue je nach Grid-Lage (ROADMAP 6.6): im Grid Approach +
## Orbit/Keep-Reichweiten, darueber Warp-Reichweiten + Align; Jump/Dock
## nur unter dem 2,5-km-Gate. Live: Ziel-Lock + Bookmarks.
func _open_context_menu(row: Dictionary) -> void:
	_menu_row = row
	_model.set_menu_open(true)
	_ensure_popup()
	_popup.clear()
	var soon := " " + LOCALES.t("overview.action_soon")
	if _model.is_in_grid(row):
		_popup.add_item(LOCALES.t("overview.menu_approach") + soon)
		for i in ORBIT_RANGES.size():
			_popup.add_item(LOCALES.t("overview.menu_orbit", [LOCALES.t("overview." + ORBIT_RANGE_KEYS[i])]) + soon)
		for i in KEEP_RANGES.size():
			_popup.add_item(LOCALES.t("overview.menu_keep", [LOCALES.t("overview." + KEEP_RANGE_KEYS[i])]) + soon)
	else:
		_popup.add_item(LOCALES.t("overview.menu_warp_zero") + soon)
		for i in WARP_RANGES.size():
			_popup.add_item(LOCALES.t("overview.menu_warp_range", [LOCALES.t("overview." + WARP_RANGE_KEYS[i])]) + soon)
		_popup.add_item(LOCALES.t("overview.menu_align") + soon)
	var dist := float(row.get("dist_m", 0.0))
	var kind := str(row.get("kind", ""))
	if dist <= MODEL_SCRIPT.DOCK_JUMP_GATE_M:
		if kind == "stargate":
			_popup.add_item(LOCALES.t("overview.menu_jump") + soon)
		elif kind == "station":
			_popup.add_item(LOCALES.t("overview.menu_dock") + soon)
	if bool(row.get("lockable", false)):
		_popup.add_item(LOCALES.t("overview.menu_lock"), MENU_LOCK)
	if str(row.get("category", "")) == "bookmark":
		_popup.add_item(LOCALES.t("overview.menu_bookmark_remove"), MENU_BM_REMOVE)
	else:
		_popup.add_item(LOCALES.t("overview.menu_bookmark_add"), MENU_BM_ADD)
	_popup.popup(Rect2(get_viewport().get_mouse_position(), Vector2.ZERO))


## PopupMenu lazy beim ersten Rechtsklick erzeugen (ein Kind dieser Liste).
func _ensure_popup() -> void:
	if _popup != null:
		return
	_popup = PopupMenu.new()
	_popup.id_pressed.connect(_on_menu_action)
	_popup.about_to_hide.connect(_on_menu_about_to_hide)
	add_child(_popup)


func _on_menu_about_to_hide() -> void:
	_model.set_menu_open(false)
	_menu_row = {}


func _on_menu_action(id: int) -> void:
	match id:
		MENU_LOCK:
			_panel._request_lock(_menu_row)
		MENU_BM_ADD:
			if not _menu_row.is_empty():
				_model.add_bookmark(_menu_row)
				print("RageSpace: ", LOCALES.t("overview.bookmark_added", [_menu_row.get("name", "")]))
		MENU_BM_REMOVE:
			_model.remove_bookmark(str(_menu_row.get("row_id", "")))
			print("RageSpace: ", LOCALES.t("overview.bookmark_removed", [_menu_row.get("name", "")]))
	_panel._refresh()