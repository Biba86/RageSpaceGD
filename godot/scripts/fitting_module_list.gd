extends ItemList
## Modul-Katalog-Liste im Fitting-Fenster (Prompt 4.3, v0.4.2) —
## Drag-Quelle.
##
## Jeder Eintrag ist das Katalog-Dictionary aus `NetworkNode::
## get_module_catalog()` (id, name, slot_type, module_kind,
## powergrid_usage_mw, cpu_usage_tf, capacitor_cost_gj, mass_kg,
## damage, range_m) und wird als Item-Metadatum abgelegt. Das
## Ziehen nutzt das Godot-4-Drag-and-drop-Protokoll
## (`_get_drag_data`); die Drop-Ziele (`scripts/fitting_slot.gd`)
## filtern per `slot_type`.
##
## Kein `class_name` (headless-freundlich, gleiches Muster wie ship.gd).
##
## v0.1.5.5-Hinweis (Prompt 5.6): Die Item-Labels zeigen Katalog-DATEN
## (Name/Slot-Typ/Modul-Art aus `get_module_catalog()`), keine UI-Chrome
## — deshalb keine Locale-Keys (Daten bleiben, wie der Katalog sie
## liefert).

## Feuert bei Doppelklick/Enter: `entry` = das Katalog-Dictionary
## des Items (das Fenster weist es dem ersten freien Slot zu).
signal module_activated(entry: Dictionary)


func _ready() -> void:
	item_activated.connect(_on_item_activated)


## Fügt einen Katalog-Eintrag zur Liste hinzu (Label: Name + Slot-Typ
## + Modul-Art).
func add_module_entry(entry: Dictionary) -> void:
	var label := "%s  [%s · %s]" % [
		entry.get("name", entry.get("id", "?")),
		entry.get("slot_type", "?"),
		entry.get("module_kind", "?"),
	]
	var index := add_item(label)
	set_item_metadata(index, entry)


func _on_item_activated(index: int) -> void:
	var entry: Variant = get_item_metadata(index)
	if entry is Dictionary:
		module_activated.emit(entry)


## Drag-Quelle (Godot-4-Protokoll): Bei linksgedrücktem Move ruft die
## Engine diese Methode auf; das zurückgegebene Dictionary wird allen
## Drop-Zielen unter dem Cursor angeboten. `null` = kein Drag (z. B.
## Klick auf Leerraum).
func _get_drag_data(at_position: Vector2) -> Variant:
	var index := get_item_at_position(at_position)
	if index < 0:
		return null
	var entry: Variant = get_item_metadata(index)
	if not (entry is Dictionary):
		return null
	# Drag-Vorschau: kleines Label mit dem Modul-Namen.
	var preview := Label.new()
	preview.text = str(entry.get("name", "?"))
	set_drag_preview(preview)
	return entry