extends VBoxContainer
## Zeilenliste des Uebersichts-Panels (Prompt 6.6, v0.1.6.7) — Subkomponente
## wie fitting_module_list.gd fuer das Fitting-Fenster: baut die Zeilen aus
## den Sichtzeilen des Modells, faengt Zeilen-Eingaben (LMB = waehlen,
## RMB = Kontextmenue) und gehoert das Popup-Menue mit den Grid-Lage-
## Abhaengigen Aktionen (ROADMAP 6.6: im Grid Approach/Orbit/Keep/Jump/
## Dock, darueber Warp/Align; Live nur Ziel-Lock + Bookmarks).
##
## v0.1.6.10: feste Spaltenbreiten; v0.1.6.16 (6.6d): proportionale
## Fraktionen statt fixer px (Name bleibt die einzige expandierende
## Spalte, clip_text verhindert Ueberstehung ueber den Rahmen) und
## In-Place-Refresh (Zeilenknoten werden pro row_id wiederverwendet, nur
## Label-Texte aktualisiert, Reihenfolge per move_child korrigiert — kein
## Free/Rebuild pro 30-Hz-Snapshot mehr => kein Flackern).
##
## Kein `class_name` (headless-freundlich, gleiches Muster wie
## fitting_module_list.gd / fitting_slot.gd).

const LOCALES := preload("res://scripts/locales.gd")
const MODEL_SCRIPT := preload("res://scripts/overview_model.gd")
## v0.1.6.76 (UI-Design-Grundlage): zentrale Theme-Builder-Tokens fuer
## die Zeilen-Zustaende (normal/hover/selected) + Kontextmenue-Optik.
const UI_THEME_SCRIPT := preload("res://scripts/ui_theme_builder.gd")

## v0.1.6.16 (Prompt 6.6d): Die Zeilenliste teilt ihre Live-Breite der
## Panel-Kopfzeile mit (Spalten bleiben beim Fenster-Resize deckungsgleich).
signal columns_resized(avail: float)
## v0.1.6.52 (Roadmap 6.9c): "Springen" auf einer Stargate-Zeile — die
## Uebergabe geht ans Panel (Signal-Forwarding) und von dort an den
## Sprungtor-Jump-Controller (main.gd), der activate_stargate aufruft.
signal stargate_jump_requested(gate_id: String)

## Spaltenbreiten als Anteile der Listenbreite: proportional statt fixer
## px — die Zeilen skalieren mit der Fensterbreite (Chrome-Clamp 400-900),
## der Name federt als einzige expandierende Spalte. COL_SEP matched den
## HBox-Separation von Zeilen UND Kopfzeile, damit die Summe exakt die
## Listenbreite fuellt — kein Ueberstehen bei jeder Breite.
const COL_GLYPH_FRAC := 0.06
const COL_DIST_FRAC := 0.19
const COL_TYPE_FRAC := 0.15
const COL_SPEED_FRAC := 0.13
const COL_DIST_MIN_W := 56.0
const COL_SEP := 4.0
## Layout-Nacharbeit (Screenshot-Abnahme): Mindestbreite der Tabelle
## (Kopfzeile + Zeilenliste). Darunter scrollt der Tabellen-Scroll-
## container horizontal, statt Spalten/Rahmen zu ueberstrahlen.
const TABLE_MIN_W := 480.0

## Spaltenbreiten (px) fuer eine Listenbreite — Reihenfolge: Glyph |
## Distanz | Name | Typ | Tempo. Geteilt mit der Panel-Kopfzeile (6.6d).
## Der Name federt: Summe = avail - 4 Separationen; negative Restbreiten
## (unterhalb ~110 px) klemmen auf 0.
static func column_widths(avail: float) -> Array:
	var glyph := avail * COL_GLYPH_FRAC
	var dist := maxf(avail * COL_DIST_FRAC, COL_DIST_MIN_W)
	var type_w := avail * COL_TYPE_FRAC
	var speed_w := avail * COL_SPEED_FRAC
	var name_w := avail - 4.0 * COL_SEP - glyph - dist - type_w - speed_w
	# v0.1.6.19 (6.6e): Harte Obergrenze — falls die Summe (z. B. weil
	# COL_DIST_MIN_W bei sehr schmaler Breite uebersteht) groesser als avail
	# ist, alle Spalten proportional skalieren: Zeilen ueberstehen NIE.
	name_w = maxf(name_w, 0.0)
	var total := glyph + dist + type_w + speed_w + name_w + 4.0 * COL_SEP
	if total > avail and total > 0.0:
		var k := avail / total
		glyph *= k
		dist *= k
		type_w *= k
		speed_w *= k
		name_w *= k
	# Layout-Nacharbeit: floor — Container runden Kinder-Minima nach oben
	# (ceil); mit Float-Breiten ueberstroegen Kopfzeilen-/Zeilen-Minima
	# `avail` um wenige px und ein horizontaler Scrollbalken (bzw. eine
	# ueberstehende table_box) erschiene bei passender Breite.
	return [floorf(glyph), floorf(dist), floorf(name_w), floorf(type_w), floorf(speed_w)]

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
## v0.1.6.28 (Prompt 6.8c): Warp/Align live (ausserhalb des Grids).
## v0.1.6.29 (Prompt 6.8d): Warp uebergibt die echte Reichweite ans Wire
## (range_m). Das 0-m-Item ("direkt am Ziel") traegt MENU_WARP_ZERO; die
## WARP_RANGES[i]-Items tragen die Id MENU_WARP_BASE + i (Reichweite im
## Id-Offset, dekodiert in _on_menu_action). Align bleibt eigene Aktion.
const MENU_WARP_ZERO := 105
const MENU_WARP_BASE := 110
const MENU_ALIGN := 104
## v0.1.6.52 (Roadmap 6.9c): Sprungtor-Sprung live (nur Stargate-Zeilen
## unter dem 2,5-km-Jump-Gate; Id-Decode in _on_menu_action).
const MENU_JUMP := 103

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
## Zeilen-ID -> Knoten-Dict {"panel", "glyph", "dist", "name", "type",
## "speed"} — Wiederverwendung beim In-Place-Refresh + Auswahl-Hervorhebung.
var _row_nodes: Dictionary = {}
## Zeile, fuer die das Kontextmenue geoeffnet wurde.
var _menu_row: Dictionary = {}
var _popup: PopupMenu
## v0.1.6.76: visuelle Zeilen-Zustaende — gehovert + ausgewaehlt; beide
## fliessen in _restyle_rows() (Token-Styleboxes, kein modulate-Tint).
var _style_hover := ""
var _style_selected := ""


## Einmalige Verdrahtung durch das Panel (in dessen _build_ui).
func setup(panel, model) -> void:
	_panel = panel
	_model = model


func set_empty_label(label: Label) -> void:
	_empty_label = label


func _ready() -> void:
	# v0.1.6.16 (6.6d): proportionale Spalten bei Breitenanderung nachziehen
	# (Resize/Clamp des Fensters) — Zellen + Kopfzeile ohne Rebuild.
	resized.connect(_relayout_columns)


## Setzt die Fixzellen-Breiten neu und meldet die Live-Breite der Kopfzeile.
func _relayout_columns() -> void:
	if size.x <= 0.0:
		return
	var widths: Array = column_widths(size.x)
	for node_id in _row_nodes:
		var nodes: Dictionary = _row_nodes[node_id]
		nodes["glyph"].custom_minimum_size.x = float(widths[0])
		nodes["dist"].custom_minimum_size.x = float(widths[1])
		nodes["type"].custom_minimum_size.x = float(widths[3])
		nodes["speed"].custom_minimum_size.x = float(widths[4])
		# v0.1.6.24 (Bugliste 1): row_panel.custom_minimum_size.x wird NICHT
		# mehr gesetzt — 6.6e setzte das Minimum auf die gemessene Breite und
		# trieb damit die Scrollbreite selbst (Feedback-Loop wie der Kopf-
		# zeilen-Bug in 6.6c): beim Fenster-Schrumpfen ragte die Tabelle
		# rechts ueber den Rahmen. Die Zeile schmiegt sich jetzt frei an die
		# Scrollbreite; einzige Breitenquelle bleiben die Spaltenzellen oben.
	columns_resized.emit(size.x)


## In-Place-Refresh (v0.1.6.10): vorhandene Zeilenknoten pro row_id
## wiederverwenden (nur Label-Texte aktualisieren), Reihenfolge per
## move_child() korrigieren, nur unbekannte Zeilen neu bauen und
## verschwundene freigeben — kein Free/Rebuild pro Snapshot (Flackern).
func refresh() -> void:
	var seen := {}
	var index := 0
	for row in _model.visible_rows:
		var row_id := str(row.get("row_id", ""))
		seen[row_id] = true
		var nodes: Dictionary = _row_nodes.get(row_id, {})
		if nodes.is_empty():
			nodes = _make_row_nodes(row)
			_row_nodes[row_id] = nodes
			add_child(nodes["panel"])
		_update_row_nodes(nodes, row)
		if get_child_count() <= index or get_child(index) != nodes["panel"]:
			move_child(nodes["panel"], index)
		index += 1
	for node_id in _row_nodes.keys():
		if not seen.has(node_id):
			_row_nodes[node_id]["panel"].free()
			_row_nodes.erase(node_id)
	if _empty_label != null:
		_empty_label.visible = _model.visible_rows.is_empty()


## Auswahl-Hervorhebung der Zeilen (ruft das Panel bei jeder Auswahl) —
## v0.1.6.76: Token-Stylebox je Zustand statt modulate-Tint.
func style_selected(row_id: String) -> void:
	_style_selected = row_id
	_restyle_rows()


## Visuelles Hover (mouse_entered/exited am Zeilen-Panel) — getrennt von
## der Modell-Hover-Pause (_on_row_hover), damit der Style dem Pointer
## folgt ohne die Re-Sort-Logik anzufassen.
func _on_row_visual_hover(row_id: String, entering: bool) -> void:
	_style_hover = row_id if entering else ""
	_restyle_rows()


## Setzt je Zeile die Stylebox des aktuellen Zustands: selected vor
## hover, hover vor normal (Styleboxen sind cached geteilt).
func _restyle_rows() -> void:
	for node_id in _row_nodes:
		var panel: Control = _row_nodes[node_id]["panel"]
		var kind := "normal"
		if node_id == _style_selected:
			kind = "selected"
		elif node_id == _style_hover:
			kind = "hover"
		panel.add_theme_stylebox_override("panel", UI_THEME_SCRIPT.row_style(kind))


## Eine Zeile: Glyphe | Distanz | Name | Typ | Tempo. LMB waehlt,
## RMB oeffnet das Kontextmenue; Hover pausiert den Re-Sort. Die Fixzellen
## bekommen clip_text (v0.1.6.10: kein Ueberstehen ueber den Rahmen).
func _make_row_nodes(row: Dictionary) -> Dictionary:
	var panel := PanelContainer.new()
	panel.mouse_filter = Control.MOUSE_FILTER_STOP
	var row_id := str(row.get("row_id", ""))
	panel.gui_input.connect(_on_row_input.bind(row_id))
	panel.mouse_entered.connect(_panel._on_row_hover.bind(row_id))
	panel.mouse_exited.connect(_panel._on_row_hover.bind(""))
	# v0.1.6.76: visueller Zeilen-Hover (Token-Stylebox).
	panel.mouse_entered.connect(_on_row_visual_hover.bind(row_id, true))
	panel.mouse_exited.connect(_on_row_visual_hover.bind(row_id, false))
	var hbox := HBoxContainer.new()
	hbox.add_theme_constant_override("separation", COL_SEP)
	panel.add_child(hbox)
	var widths: Array = column_widths(size.x)
	var glyph := _make_cell(hbox, float(widths[0]), false)
	var dist := _make_cell(hbox, float(widths[1]), true)
	var name_label := Label.new()
	name_label.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	name_label.clip_text = true
	hbox.add_child(name_label)
	var type_label := _make_cell(hbox, float(widths[3]), false)
	var speed := _make_cell(hbox, float(widths[4]), true)
	return {"panel": panel, "glyph": glyph, "dist": dist, "name": name_label, "type": type_label, "speed": speed}


## Fixspalten-Zelle: Breite aus column_widths + clip_text + SHRINK_BEGIN,
## damit die Zeile innerhalb des Rahmens bleibt (nur der Name expandiert).
func _make_cell(hbox: HBoxContainer, width: float, right_aligned: bool) -> Label:
	var label := Label.new()
	label.custom_minimum_size.x = width
	label.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
	label.clip_text = true
	if right_aligned:
		label.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
	hbox.add_child(label)
	return label


## Aktualisiert nur die Label-Texte einer vorhandenen Zeile (kein Rebuild).
func _update_row_nodes(nodes: Dictionary, row: Dictionary) -> void:
	nodes["glyph"].text = str(GLYPHS.get(str(row.get("kind", "")), "?"))
	nodes["dist"].text = _model.format_distance(float(row.get("dist_m", 0.0)))
	nodes["name"].text = str(row.get("name", ""))
	nodes["type"].text = LOCALES.t("overview." + str(row.get("type_key", "type_bookmark")))
	var speed_mps := float(row.get("speed_mps", -1.0))
	if speed_mps < 0.0:
		nodes["speed"].text = LOCALES.t("overview.speed_static")
	else:
		nodes["speed"].text = "%.0f m/s" % speed_mps


func _on_row_input(event: InputEvent, row_id: String) -> void:
	if not (event is InputEventMouseButton):
		return
	var button := event as InputEventMouseButton
	if not button.pressed:
		return
	match button.button_index:
		MOUSE_BUTTON_LEFT:
			_model.select_row(row_id)
			_panel._refresh_selected()
			if button.double_click:
				# v0.1.6.60 (Prompt 6.60): Doppelklick = sichtbarer Anflug-
				# autopilot (_request_approach) statt Sofort-Sprung — der Server
				# fliegt zum Ziel (50 % Schub, Ankunft bei ~500 m; Abbruch per
				# manuellem FlightInput oder Ctrl+Space). User-Wunsch: "NICHT
				# SPRINGEN!". Das RMB-Kontextmenue bleibt bewusst beim Timed-
				# Warp; Auswahl (select_row + _refresh_selected) bleibt
				# unveraendert erhalten. Zeile live nachschlagen
				# (v0.1.6.10-Muster, expliziter Typ weil _model ungetypt ist);
				# leere Zeile = kein Ziel. double_click ist in Godot nur beim
				# 2. Klick des Paares true (kein Doppel-Anflug).
				var row: Dictionary = _model.row_by_id(row_id)
				if not row.is_empty():
					_panel._request_approach(row)
			accept_event()
		MOUSE_BUTTON_RIGHT:
			# Zeile live nachschlagen (v0.1.6.10): kein veraltetes Dictionary
			# mehr im Input-Handler gebunden. Expliziter Typ, weil _model
			# ungetypt ist (:= kann von dort nicht inferieren).
			var row: Dictionary = _model.row_by_id(row_id)
			if not row.is_empty():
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
		# v0.1.6.29 (Prompt 6.8d): Warp live mit echter Reichweite. Entitaets-
		# (entity_id >= 0) und Space-Object-Zeilen (row_id "obj:...") ->
		# warp_to_target/warp_to_object; Bookmark-Zeilen (category "bookmark")
		# -> warp_to_position (reine Welt-Position aus pos_f64). Align nur fuer
		# Entitaet/Object (Bookmarks haben kein Zielpeilungs-Objekt). Die
		# Reichweite steckt im Id-Offset (MENU_WARP_BASE + i), siehe
		# _on_menu_action; 0 m = MENU_WARP_ZERO.
		var entity_id := int(row.get("entity_id", -1))
		var row_id := str(row.get("row_id", ""))
		var category := str(row.get("category", ""))
		var warpable := entity_id >= 0 or row_id.begins_with("obj:") or category == "bookmark"
		if warpable:
			_popup.add_item(LOCALES.t("overview.menu_warp_zero"), MENU_WARP_ZERO)
			for i in WARP_RANGES.size():
				_popup.add_item(LOCALES.t("overview.menu_warp_range", [LOCALES.t("overview." + WARP_RANGE_KEYS[i])]), MENU_WARP_BASE + i)
		if entity_id >= 0 or row_id.begins_with("obj:"):
			_popup.add_item(LOCALES.t("overview.menu_align"), MENU_ALIGN)
	var dist := float(row.get("dist_m", 0.0))
	var kind := str(row.get("kind", ""))
	if dist <= MODEL_SCRIPT.DOCK_JUMP_GATE_M:
		if kind == "stargate":
			# v0.1.6.52 (Roadmap 6.9c): live statt Platzhalter — Klick
			# emittiert stargate_jump_requested mit der Katalog-ID.
			_popup.add_item(LOCALES.t("overview.menu_jump"), MENU_JUMP)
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
## v0.1.6.31 (Bugfix): add_child() VOR die Signal-Verbindungen — die
## Baum-Mitgliedschaft muss zuerst stehen, damit das Popup auch dann
## zeichnet, wenn eine Verbindung spaeter fehlschlaegt. Und: `about_to_hide`
## gibt es in Godot 4.8 NICHT (PopupMenu-Signale: popup_hide,
## about_to_popup, id_pressed, visibility_changed, close_requested) — der
## Alte Script-Error "Invalid access to property or key 'about_to_hide'"
## brach _ensure_popup VOR add_child ab => das Popup haengte nie im
## Szenenbaum ("Parameter data.tree is null"; es blieb effektiv unsichtbar) und
## menu_open fiel nie zurueck => das Orbit-Gate aus 6.8e
## (main._update_orbit_state: ui_busy) sperrte die Kamera dauerhaft.
func _ensure_popup() -> void:
	if _popup != null:
		return
	_popup = PopupMenu.new()
	add_child(_popup)
	_popup.id_pressed.connect(_on_menu_action)
	_popup.popup_hide.connect(_on_menu_popup_hide)
	# v0.1.6.76: Token-Optik (Popups erben das Control-Theme nicht).
	UI_THEME_SCRIPT.style_popup(_popup)


## Das Popup ist weg (Klick ausserhalb / Auswahl / hide) — das Orbit-Gate
## wieder freiraeumen. Gemeinsames Ziel mit dem Safety-Net
## sync_menu_open_flag() (eine Source of Truth fuer menu_open).
## v0.1.6.32 (Bugfix): `_menu_row` wird hier bewusst NICHT mehr geleert.
## WHY: Godot 4.8 `PopupMenu::activate_item()` ruft `hide()` (-> `popup_hide`)
## VOR dem Emit von `id_pressed`. Wuerde `_menu_row` hier geleert, saehe der
## Aktions-Handler (`_on_menu_action`) eine leere Zeile und feeschlnuege mit
## "kein Ziel" (Warp/Align/Lock/Bookmark waaren alle tot). `_menu_row` wird
## bei jedem `_open_context_menu` neu gesetzt; `id_pressed` feuert nur bei
## offenem Menue — ein veralteter Wert ist harmlos (nur bei offenem Menue
## lesbar, und das Menue ist nur via `_open_context_menu` offenbar).
func _on_menu_popup_hide() -> void:
	_model.set_menu_open(false)


## v0.1.6.31 (Bugfix, Safety-Net): Orbit-Gate nachziehen — laeuft aus
## overview_panel._refresh() (Snapshot-Zyklus). WHY: menu_open muss
## zurueckfallen, sobald das Kontextmenue nicht mehr sichtbar ist —
## sonst bleibt main._update_orbit_state (ui_busy) dauerhaft gesperrt und
## die Orbit-Kamera gelahmt; der 4.8-Bug (Signal-Fehler VOR add_child)
## liess genau diesen Zustand haengen. Godot 4.8: Window/PopupMenu hat
## KEIN is_visible_in_tree() (empirisch geprueft, v0.1.6.31) — hier
## is_inside_tree() + visible als Pruefpaar.
func sync_menu_open_flag() -> void:
	if not _model.menu_open:
		return
	if _popup == null or not _popup.is_inside_tree() or not _popup.visible:
		_on_menu_popup_hide()


func _on_menu_action(id: int) -> void:
	# v0.1.6.29 (Prompt 6.8d): Warp-Items dekodieren die Reichweite aus dem
	# Id-Offset (MENU_WARP_ZERO = 0 m; MENU_WARP_BASE + i = WARP_RANGES[i]).
	# v0.1.6.59 (Prompt 6.59): instant=false — das Kontextmenue bleibt
	# bewusst beim Timed-Warp (Sofort-Sprung nur per Doppelklick).
	if id == MENU_WARP_ZERO:
		_panel._request_warp(_menu_row, 0.0, false)
	elif id >= MENU_WARP_BASE and id < MENU_WARP_BASE + WARP_RANGES.size():
		_panel._request_warp(_menu_row, WARP_RANGES[id - MENU_WARP_BASE], false)
	elif id == MENU_JUMP:
		# v0.1.6.52 (Roadmap 6.9c): Katalog-ID aus der Zeilen-ID
		# ("obj:<katalog_id>" — baugt overview_model.feed; dasselbe
		# trim_prefix-Muster wie _request_warp fuer Warp-Ziele).
		var row_id := str(_menu_row.get("row_id", ""))
		stargate_jump_requested.emit(row_id.trim_prefix("obj:"))
	else:
		match id:
			MENU_LOCK:
				_panel._request_lock(_menu_row)
			MENU_ALIGN:
				_panel._request_align(_menu_row)
			MENU_BM_ADD:
				if not _menu_row.is_empty():
					_model.add_bookmark(_menu_row)
					print("RageSpace: ", LOCALES.t("overview.bookmark_added", [_menu_row.get("name", "")]))
			MENU_BM_REMOVE:
				_model.remove_bookmark(str(_menu_row.get("row_id", "")))
				print("RageSpace: ", LOCALES.t("overview.bookmark_removed", [_menu_row.get("name", "")]))
	_panel._refresh()