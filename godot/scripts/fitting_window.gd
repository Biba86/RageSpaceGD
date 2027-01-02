extends Control
## Fitting-Fenster (Prompt 4.3, v0.4.2; v0.1.5.5 = Prompt 5.6: alle
## sichtbaren Texte aus den Locale-Tabellen).
##
## Datenquellen (`NetworkNode`-GDExtension, siehe godot_bridge.rs):
##   * `get_module_catalog()`      — alle Modul-Vorlagen (id, name,
##                                   slot_type, module_kind,
##                                   powergrid_usage_mw, cpu_usage_tf,
##                                   capacitor_cost_gj, mass_kg,
##                                   damage, range_m),
##   * `get_ship_slot_counts(id)`  — Slot-Anzahlen je Kategorie für
##                                   ein Schiff-Template,
##   * `send_fitting(high, mid, low)` — sendet das Fitting; der Server
##                                   validiert serverautoritär und
##                                   antwortet per `fitting_result_
##                                   received`-Signal (das Fenster zeigt
##                                   das Ergebnis via
##                                   `show_fitting_result()`).
##
## Bedienung:
##   * Modul aus dem Katalog per Linksklick-Drag auf einen passenden
##     Slot ziehen (Godot-4-Drag-and-drop-Protokoll),
##   * Doppelklick auf ein Modul = erster freier Slot,
##   * Rechtsklick auf einen Slot = Feld räumen,
##   * „Anwenden" sendet alle Slots (`""` = freier Slot) an den Server.
##
## Kein Server-Spiegel des aktuellen Fittings im Snapshot: Das Fenster
## startet bei jedem Öffnen leer; der Server ist die Autorität und
## übernimmt das Fitting erst nach „Anwenden".
##
## v0.1.6.88 (Roadmap 6.6s, UI-Fahrplan Schritt 4b): Chrome-Migration +
## Layout-Persistenz — Titel/Fenster-Buttons im 44-px-Band der Chrome
## (window_chrome.gd), Geometrie write-through nach user://ui_layout.cfg
## (Sektion window:fitting). Die Modal-Dimnung bleibt bewusst erhalten
## (main.gd-Guards hängen an `visible`; Backdrop dämpft Welt-Klicks) —
## Unterschied zur non-modalen Overview-Chrome.
##
## Kein `class_name` (headless-freundlich, gleiches Muster wie
## ship.gd / server_launcher.gd).

const MODULE_LIST_SCRIPT := preload("res://scripts/fitting_module_list.gd")
const SLOT_SCRIPT := preload("res://scripts/fitting_slot.gd")
const LOCALES := preload("res://scripts/locales.gd")
const WINDOW_CHROME_SCRIPT := preload("res://scripts/window_chrome.gd")
const UI_LAYOUT_CONFIG := preload("res://scripts/ui_layout_config.gd")
const WINDOW_LAYOUT_STATE := preload("res://scripts/window_layout_state.gd")
const FITTING_LAYOUT_SELFTEST_SCRIPT := preload("res://scripts/fitting_layout_selftest.gd")

const CATEGORIES := ["high", "mid", "low"]

## Fenster-Default-Größe der Chrome (Migration: das bisher zentrierte
## 840x560-Panel). WINDOW_ID = Sektions-Key des Layout-Caches.
const PANEL_W := 840.0
const PANEL_H := 560.0
const WINDOW_ID := "fitting"

## `NetworkNode`-Referenz (einmalig via `setup()`); ungetypt, weil die
## GDExtension-Klasse in GDScript keinen `class_name` hat.
var _network: Node = null

## Template-Id des Schiffes, für das das Fenster gebaut wurde.
var _template_id: String = ""
## Slot-Anzahlen: {"high": int, "mid": int, "low": int}.
var _slot_counts: Dictionary = {}
## Katalog-Cache: id -> Eintrag (Dictionary), für Zuweisung & Summen.
var _catalog_by_id: Dictionary = {}
## Aktuelle Belegung: Kategorie -> Array[String] (`""` = freier Slot).
var _fitting: Dictionary = {}
## Kategorie+Index -> Slot-Button (für visuelle Updates).
var _slot_buttons: Dictionary = {}

# --- UI-Referenzen (werden in `_ready` aufgebaut) ---
## v0.1.6.88 (Roadmap 6.6s): Chrome ersetzt zentriertes Panel + Titel-Label
## + Schließen-Button (ungetypt wie overview_panel.gd — Typableitung schwach).
var _window_chrome = null
var _module_list
var _slots_box: VBoxContainer
var _totals_label: Label
var _status_label: Label
# Statische Texte (v0.1.5.5): werden bei jedem `open_window` in der
# aktuellen Sprache neu gesetzt (`_refresh_static_texts`).
var _catalog_hint_label: Label
var _slots_hint_label: Label
var _reset_button: Button
var _apply_button: Button
## Unterdrückt Write-Through während Restore (_apply_open_geometry) und
## Layout-Selbsttest — Contract wie overview_panel.gd.
var _layout_cache_suspended := false


func _ready() -> void:
	_build_ui()
	# v0.1.6.88 (Roadmap 6.6s): Layout-Persistenz-Selbsttest (Env
	# RAGESPACE_FITTING_LAYOUT_SELFTEST=1) — dreistufige Isolation
	# (Datei + Memory + Snapshot) lebt in fitting_layout_selftest.gd.
	if OS.get_environment("RAGESPACE_FITTING_LAYOUT_SELFTEST") != "":
		var layout_selftest := FITTING_LAYOUT_SELFTEST_SCRIPT.new()
		layout_selftest.setup(self)
		var layout_errors: int = await layout_selftest.run()
		if layout_errors != 0:
			push_warning("RageSpace: Fitting-Layout-Selbsttest fehlgeschlagen.")


## Setzt die Netzwerk-Referenz (ruft main.gd einmalig in `_ready`).
func setup(network: Node) -> void:
	_network = network


## Öffnet das Fenster: lädt Katalog + Slot-Anzahlen für `template_id`
## und baut die Slot-Zeilen neu auf.
func open_window(template_id: String) -> void:
	if _network == null:
		_set_status(LOCALES.t("fitting.no_network"), false)
		return
	_template_id = template_id
	# v0.1.5.5 (Prompt 5.6): statische Texte in der aktuellen Sprache
	# neu setzen (Sprachwechsel waehrend geschlossenen Fensters).
	_refresh_static_texts()
	if _window_chrome != null:
		_window_chrome.set_title(LOCALES.t("fitting.title_template", [template_id]))

	# Katalog -> Modul-Liste.
	_module_list.clear()
	_catalog_by_id.clear()
	var catalog: Array = _network.get_module_catalog()
	for entry_variant in catalog:
		var entry: Dictionary = entry_variant
		_catalog_by_id[str(entry.get("id", ""))] = entry
		_module_list.add_module_entry(entry)

	# Slot-Anzahlen -> Slot-Zeilen.
	_slot_counts = _network.get_ship_slot_counts(template_id)
	_rebuild_slots()
	_reset_fitting()
	visible = true
	# v0.1.6.88 (Roadmap 6.6s): gecachtes Layout NACH der Default-Platzierung
	# der Chrome wiederherstellen (der Restore unterdrückt Write-Through).
	_apply_open_geometry()
	_set_status(LOCALES.t("fitting.open_hint"), true)


## Schließt das Fenster (State bleibt erhalten, bis zum nächsten Öffnen
## wird neu aufgebaut).
func close_window() -> void:
	visible = false


## v0.1.6.88 (Roadmap 6.6s): Stellt das gecachte Layout wieder her — läuft
## in open_window() NACH der Default-Platzierung der Chrome. Der Restore
## unterdrückt Write-Through (Cache bleibt beim Öffnen byte-stabil).
func _apply_open_geometry() -> void:
	if _window_chrome == null:
		return
	_window_chrome.apply_open_geometry()
	if _layout_cache_suspended:
		return
	var cached := UI_LAYOUT_CONFIG.get_window_state(WINDOW_ID)
	if cached.is_empty():
		return
	_layout_cache_suspended = true
	WINDOW_LAYOUT_STATE.apply(_window_chrome, cached)
	_layout_cache_suspended = false


## v0.1.6.88 (Roadmap 6.6s): Write-Through bei Drag/Resize/Pin-Ende. Während
## Restore/Selbsttest ist _layout_cache_suspended gesetzt => keine Writes.
func _on_chrome_layout_changed() -> void:
	if _layout_cache_suspended or _window_chrome == null:
		return
	var state := WINDOW_LAYOUT_STATE.capture(_window_chrome)
	if state.is_empty():
		return
	UI_LAYOUT_CONFIG.set_window_state(WINDOW_ID, state)


## Weist das Modul mit `module_id` dem ersten freien Slot seines
## Slot-Typs zu. `true` = zugewiesen (wird auch vom Headless-Smoke-Test
## in main.gd genutzt).
func assign_module_by_id(module_id: String) -> bool:
	var entry: Dictionary = _catalog_by_id.get(module_id, {})
	if entry.is_empty():
		return false
	var category := str(entry.get("slot_type", "")).to_lower()
	if not _fitting.has(category):
		return false
	var arr: Array = _fitting[category]
	for i in arr.size():
		if arr[i] == "":
			_assign(category, i, entry)
			return true
	return false



# ---------------------------------------------------------------------------
# Intern: UI-Aufbau (einmalig in `_ready`, komplett in Code)
# ---------------------------------------------------------------------------

func _build_ui() -> void:
	# Modal: klickt man auf den Hintergrund, passiert nichts — das
	# Fenster deckt die gesamte Viewport-Fläche ab (Anchors aus .tscn).
	mouse_filter = Control.MOUSE_FILTER_STOP

	# Dunkler Hintergrund (dunkelt die Szene ab, solange das Fenster
	# sichtbar ist).
	var backdrop := ColorRect.new()
	backdrop.color = Color(0, 0, 0, 0.55)
	backdrop.set_anchors_preset(Control.PRESET_FULL_RECT)
	add_child(backdrop)

	# v0.1.6.88 (Roadmap 6.6s): generische Fenster-Chrome statt zentriertem
	# PanelContainer — Titel + Pin/Minimize/Close im 44-px-Band, Drag/Resize/
	# Snap owned die Chrome (Verdrahtungsmuster overview_panel.gd::_build_ui).
	_window_chrome = WINDOW_CHROME_SCRIPT.new()
	add_child(_window_chrome)
	_window_chrome.setup(LOCALES.t("fitting.title"), PANEL_W, PANEL_H)
	_window_chrome.close_requested.connect(close_window)
	_window_chrome.layout_changed.connect(_on_chrome_layout_changed)
	# Expliziter Typ: `content` ist in der Chrome ungetypt (wie overview_panel).
	var content: MarginContainer = _window_chrome.content
	# Kein zweites Titel-Label im Content: der Titel lebt im Band (v0.1.6.23).
	var vbox := VBoxContainer.new()
	vbox.add_theme_constant_override("separation", 8)
	content.add_child(vbox)

	var body := HBoxContainer.new()
	body.size_flags_vertical = Control.SIZE_EXPAND_FILL
	body.add_theme_constant_override("separation", 16)
	vbox.add_child(body)

	# Links: Modul-Katalog (Drag-Quelle).
	var left := VBoxContainer.new()
	left.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	body.add_child(left)
	_catalog_hint_label = Label.new()
	_catalog_hint_label.text = LOCALES.t("fitting.catalog_hint")
	_catalog_hint_label.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	left.add_child(_catalog_hint_label)
	_module_list = MODULE_LIST_SCRIPT.new()
	_module_list.size_flags_vertical = Control.SIZE_EXPAND_FILL
	left.add_child(_module_list)
	_module_list.module_activated.connect(_on_module_activated)

	# Rechts: Slot-Zeilen (Drop-Ziele, dynamisch aus den Slot-Anzahlen).
	var right := VBoxContainer.new()
	right.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	body.add_child(right)
	_slots_hint_label = Label.new()
	_slots_hint_label.text = LOCALES.t("fitting.slots_hint")
	right.add_child(_slots_hint_label)
	var scroll := ScrollContainer.new()
	scroll.size_flags_vertical = Control.SIZE_EXPAND_FILL
	right.add_child(scroll)
	_slots_box = VBoxContainer.new()
	_slots_box.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	scroll.add_child(_slots_box)

	_totals_label = Label.new()
	vbox.add_child(_totals_label)

	_status_label = Label.new()
	_status_label.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	vbox.add_child(_status_label)

	var buttons := HBoxContainer.new()
	buttons.alignment = BoxContainer.ALIGNMENT_END
	buttons.add_theme_constant_override("separation", 8)
	vbox.add_child(buttons)
	_reset_button = Button.new()
	_reset_button.text = LOCALES.t("fitting.reset")
	_reset_button.pressed.connect(_reset_fitting)
	buttons.add_child(_reset_button)
	_apply_button = Button.new()
	_apply_button.text = LOCALES.t("fitting.apply")
	_apply_button.pressed.connect(_apply)
	buttons.add_child(_apply_button)
	# Schließen läuft seit v0.1.6.88 über den Chrome-✕ (close_requested =>
	# close_window). Locale-Key fitting.close bleibt (Mod-Overlays).


## Baut die Slot-Zeilen aus `_slot_counts` neu auf (High/Mid/Low,
## jeweils `count` Slot-Buttons).
func _rebuild_slots() -> void:
	for child in _slots_box.get_children():
		_slots_box.remove_child(child)
		child.queue_free()
	_slot_buttons.clear()
	for category in CATEGORIES:
		var header := Label.new()
		header.text = _category_label(category)
		_slots_box.add_child(header)
		var count := int(_slot_counts.get(category, 0))
		for index in count:
			var slot = SLOT_SCRIPT.new()
			slot.category = category
			slot.slot_index = index
			slot.slot_dropped.connect(_on_slot_dropped)
			slot.slot_cleared.connect(_on_slot_cleared)
			_slots_box.add_child(slot)
			_slot_buttons[category + str(index)] = slot



# ---------------------------------------------------------------------------
# Intern: Fitting-Logik
# ---------------------------------------------------------------------------

## Setzt alle Slots auf leer ("") und aktualisiert Buttons + Summen.
func _reset_fitting() -> void:
	_fitting.clear()
	for category in CATEGORIES:
		var count := int(_slot_counts.get(category, 0))
		var arr: Array[String] = []
		for _i in count:
			arr.append("")
		_fitting[category] = arr
		for index in count:
			var button = _slot_buttons.get(category + str(index))
			if button != null:
				button.set_entry({})
	_update_totals()


## Weist `entry` dem Slot (Kategorie, Index) zu und aktualisiert
## Button + Summen + Statuszeile.
func _assign(category: String, index: int, entry: Dictionary) -> void:
	var arr: Array = _fitting[category]
	arr[index] = str(entry.get("id", ""))
	var button = _slot_buttons.get(category + str(index))
	if button != null:
		button.set_entry(entry)
	_set_status(LOCALES.t("fitting.assigned", [_category_label(category), entry.get("name", "?")]), true)
	_update_totals()


## Doppelklick/Enter im Katalog: erster freier Slot des passenden
## Slot-Typs.
func _on_module_activated(entry: Dictionary) -> void:
	var category := str(entry.get("slot_type", "")).to_lower()
	if not _fitting.has(category):
		_set_status(LOCALES.t("fitting.unknown_slot", [category]), false)
		return
	var arr: Array = _fitting[category]
	for index in arr.size():
		if arr[index] == "":
			_assign(category, index, entry)
			return
	_set_status(LOCALES.t("fitting.no_free_slot", [category]), false)


func _on_slot_dropped(category: String, index: int, entry: Dictionary) -> void:
	_assign(category, index, entry)


func _on_slot_cleared(category: String, index: int) -> void:
	var arr: Array = _fitting[category]
	arr[index] = ""
	_update_totals()


## Summenzeile: Anzahl belegter Slots + aufsummierte Werte der
## zugewiesenen Module (Anzeige nur — Powergrid/CPU validiert der
## Server serverautoritär beim Anwenden).
func _update_totals() -> void:
	var modules := 0
	var powergrid := 0.0
	var cpu := 0.0
	var mass := 0.0
	for category in CATEGORIES:
		if not _fitting.has(category):
			continue
		for module_id in _fitting[category]:
			if str(module_id) == "":
				continue
			modules += 1
			var entry: Dictionary = _catalog_by_id.get(str(module_id), {})
			powergrid += float(entry.get("powergrid_usage_mw", 0.0))
			cpu += float(entry.get("cpu_usage_tf", 0.0))
			mass += float(entry.get("mass_kg", 0.0))
	_totals_label.text = LOCALES.t("fitting.totals", [modules, powergrid, cpu, mass])


## "Anwenden": baut die drei PackedStringArrays (Slot-Reihenfolge,
## "" = frei) und sendet sie über die Bridge.
func _apply() -> void:
	if _network == null:
		return
	var high_slots := PackedStringArray()
	var mid_slots := PackedStringArray()
	var low_slots := PackedStringArray()
	var arr: Array = _fitting.get("high", [])
	for module_id in arr:
		high_slots.append(str(module_id))
	arr = _fitting.get("mid", [])
	for module_id in arr:
		mid_slots.append(str(module_id))
	arr = _fitting.get("low", [])
	for module_id in arr:
		low_slots.append(str(module_id))
	if _network.send_fitting(high_slots, mid_slots, low_slots):
		_set_status(LOCALES.t("fitting.sent"), true)
	else:
		_set_status(LOCALES.t("fitting.send_failed"), false)


## Zeigt die Server-Antwort auf `send_fitting` (main.gd leitet das
## `fitting_result_received`-Signal hierher weiter).
func show_fitting_result(success: bool, message: String) -> void:
	if success:
		_set_status(LOCALES.t("fitting.result_ok"), true)
	else:
		_set_status(LOCALES.t("fitting.result_rejected", [message]), false)


func _set_status(text: String, ok: bool) -> void:
	if _status_label == null:
		return
	_status_label.text = text
	_status_label.modulate = Color(0.6, 1.0, 0.6) if ok else Color(1.0, 0.6, 0.5)
## Sendet das aktuelle Fitting (gleicher Codepfad wie der
## „Anwenden"-Button).
func apply_fitting() -> void:
	_apply()


## Lokalisierter Kategorie-Name (v0.1.5.5, Prompt 5.6): frueher das
## `CATEGORY_LABELS`-Dictionary, jetzt aus den Locale-Tabellen
## (fitting.category_high/mid/low).
func _category_label(category: String) -> String:
	match category:
		"high":
			return LOCALES.t("fitting.category_high")
		"mid":
			return LOCALES.t("fitting.category_mid")
		"low":
			return LOCALES.t("fitting.category_low")
	return category


## v0.1.5.5 (Prompt 5.6): setzt die statischen Texte (Titel, Hinweise,
## Buttons) in der AKTUELLEN Sprache neu — wird bei jedem `open_window`
## gerufen, damit ein Sprachwechsel im Steuerungs-Menue auch das
## geschlossene Fitting-Fenster aktualisiert.
func _refresh_static_texts() -> void:
	if _window_chrome != null:
		_window_chrome.set_title(LOCALES.t("fitting.title"))
	_catalog_hint_label.text = LOCALES.t("fitting.catalog_hint")
	_slots_hint_label.text = LOCALES.t("fitting.slots_hint")
	_reset_button.text = LOCALES.t("fitting.reset")
	_apply_button.text = LOCALES.t("fitting.apply")