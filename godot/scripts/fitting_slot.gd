extends Button
## Einzelner Fitting-Slot im Fitting-Fenster (Prompt 4.3, v0.4.2) —
## Drop-Ziel.
##
## * Linksgedrückter Drag aus dem Modul-Katalog
##   (`fitting_module_list.gd`): droppt das Katalog-Dictionary nur,
##   wenn dessen `slot_type` zur Kategorie dieses Slots passt
##   (`_can_drop_data`).
## * Rechtsklick: räumt den Slot (`slot_cleared`).
##
## Kein `class_name` (headless-freundlich, gleiches Muster wie ship.gd).

const LOCALES := preload("res://scripts/locales.gd")

## Feuert, wenn ein Modul auf diesen Slot gedroppt wurde.
signal slot_dropped(category: String, index: int, entry: Dictionary)
## Feuert, wenn der Slot per Rechtsklick geräumt wurde.
signal slot_cleared(category: String, index: int)

## Slot-Kategorie: "high" / "mid" / "low" (vom Fenster vor dem
## `add_child` gesetzt).
var category: String = ""
## Slot-Nummer innerhalb der Kategorie (0-basiert; Anzeige ist +1).
var slot_index: int = 0

## Zugewiesenes Katalog-Dictionary ({} = freier Slot).
var entry: Dictionary = {}


func _ready() -> void:
	custom_minimum_size = Vector2(360, 34)
	_refresh()


## Setzt den Slot-Zustand (leeres Dictionary = frei).
func set_entry(new_entry: Dictionary) -> void:
	entry = new_entry
	_refresh()


## Räumt den Slot (Rechtsklick) und informiert das Fenster.
func clear_slot() -> void:
	if entry.is_empty():
		return
	entry = {}
	_refresh()
	slot_cleared.emit(category, slot_index)


func _refresh() -> void:
	# v0.1.5.5 (Prompt 5.6): "(frei)" kommt aus den Locale-Tabellen.
	# Die Kategorie-Kurznamen (High/Mid/Low) sind technische Bezeichner
	# (wie der Bridge-`slot_type_name`) und bleiben sprachneutral.
	var prefix := "%d. %s: " % [slot_index + 1, category.capitalize()]
	if entry.is_empty():
		text = prefix + LOCALES.t("fitting.slot_free")
		modulate = Color(1, 1, 1, 0.55)
	else:
		text = prefix + "%s [%s]" % [entry.get("name", "?"), entry.get("module_kind", "?")]
		modulate = Color(1, 1, 1, 1)


func _gui_input(event: InputEvent) -> void:
	if (
		event is InputEventMouseButton
		and event.pressed
		and event.button_index == MOUSE_BUTTON_RIGHT
	):
		clear_slot()
		accept_event()


## Drop-Protokoll (Godot 4): nur Dictionaries mit passendem
## `slot_type` annehmen.
func _can_drop_data(_at_position: Vector2, data: Variant) -> bool:
	return data is Dictionary and str(data.get("slot_type", "")).to_lower() == category


func _drop_data(_at_position: Vector2, data: Variant) -> void:
	if not (data is Dictionary):
		return
	entry = data
	_refresh()
	slot_dropped.emit(category, slot_index, data)