extends Control
## Steuerungs-Menü (Prompt 5.5, v0.5.4; v0.1.5.5 = Prompt 5.6:
## Lokalisierung + Sprach-Umschaltung DE/EN).
##
## Modales `Control` (full-rect, unsichtbar bis zum Oeffnen) unter der `Hud`.
## Der Zustand (Bindings + Optionen + Sprache) liegt in
## `scripts/controls_config.gd` (statischer RefCounted, per `preload`
## geladen — kein Autoload). Diese Datei ist nur die View: Zeilen pro
## Aktion (Klick = neu belegen), Slider/Checkboxen fuer die Optionen,
## die Sprach-Umschaltung, Buttons „Speichern" / „Standard (Freelancer)"
## / „Schließen".
##
## Alle sichtbaren Texte kommen aus `scripts/locales.gd` (dieselben
## JSON-Tabellen wie der Server). Bei jedem Oeffnen — und bei jedem
## Sprachwechsel — wird die komplette UI neu aufgebaut (`_rebuild_ui`),
## damit keine Texte veralteter Sprache uebrig bleiben.
##
## Rebind: Klick auf eine Aktions-Zelle -> naechstes Tasten-/Maus-/Joystick-
## Event wirdCapture (ESC bricht ab). While das Menü visible ist, blockiert
## `_unhandled_input` alles (das Spiel darf nicht reagieren).
##
## Kein `class_name` (headless-freundlich, gleiches Muster wie fitting_window.gd).

const CONTROLS := preload("res://scripts/controls_config.gd")
const LOCALES := preload("res://scripts/locales.gd")

## action -> Button der Bindungs-Zelle (fuer Live-Refresh).
var _binding_buttons: Dictionary = {}
var _status_label: Label
## Action, deren naechstes Event gerade capturet wird ("" = kein Rebind).
var _listening_action := ""
## Button der gerade lauschenden Zeile (fuer Text-Reset).
var _listening_button = null


func _ready() -> void:
	visible = false


## Oeffnet das Menü: baut die UI mit der AKTUELLEN Sprache komplett neu
## auf (bei jedem Oeffnen frisch — ein einmaliger Aufbau in `_ready`
## liesse einen Sprachwechsel veralteter Texte Platz greifen) und
## stellt Bindings + Optionen + Sprache aus der Config dar.
func open_menu() -> void:
	CONTROLS.ensure_loaded()
	_rebuild_ui()
	_set_status(LOCALES.t("controls.open_hint"))
	visible = true


## v0.1.5.5 (Prompt 5.6): entfernt alle Kind-Knoten sofort (`free()` statt
## `queue_free()` — deferred liesse einen Sprachwechsel flackern) und
## baut die UI in der aktuellen Sprache neu. Laeuft bei jedem Oeffnen,
## bei jedem Sprachwechsel und nach „Standard (Freelancer)".
func _rebuild_ui() -> void:
	_cancel_listening()
	_binding_buttons.clear()
	for child in get_children():
		remove_child(child)
		child.free()
	_build_ui()


## Schließt das Menü (ungespeicherte Aenderungen bleiben in der Config,
## werden aber erst bei „Speichern" persistent).
func close_menu() -> void:
	_cancel_listening()
	visible = false


func _set_status(text: String) -> void:
	if _status_label != null:
		_status_label.text = text

# ---------------------------------------------------------------------------
# UI-Aufbau
# ---------------------------------------------------------------------------

func _build_ui() -> void:
	# Full-Rect + volle Mousefilter, damit das Menü modal ist.
	set_anchors_preset(Control.PRESET_FULL_RECT)
	mouse_filter = Control.MOUSE_FILTER_STOP

	var dim := ColorRect.new()
	dim.color = Color(0.02, 0.03, 0.06, 0.92)
	dim.set_anchors_preset(Control.PRESET_FULL_RECT)
	dim.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(dim)

	var margin := MarginContainer.new()
	margin.set_anchors_preset(Control.PRESET_FULL_RECT)
	margin.add_theme_constant_override("margin_left", 48)
	margin.add_theme_constant_override("margin_right", 48)
	margin.add_theme_constant_override("margin_top", 32)
	margin.add_theme_constant_override("margin_bottom", 32)
	add_child(margin)

	var vbox := VBoxContainer.new()
	vbox.add_theme_constant_override("separation", 10)
	margin.add_child(vbox)

	var title := Label.new()
	title.text = LOCALES.t("controls.title")
	title.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	title.add_theme_font_size_override("font_size", 26)
	vbox.add_child(title)

	var sub := Label.new()
	sub.text = LOCALES.t("controls.subtitle")
	sub.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	sub.add_theme_font_size_override("font_size", 13)
	sub.modulate = Color(0.7, 0.75, 0.85)
	vbox.add_child(sub)

	# --- Bindungs-Tabelle (in einem ScrollContainer). ---
	var scroll := ScrollContainer.new()
	scroll.size_flags_vertical = Control.SIZE_EXPAND_FILL
	vbox.add_child(scroll)

	var table := VBoxContainer.new()
	table.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	table.add_theme_constant_override("separation", 4)
	scroll.add_child(table)
	_build_binding_rows(table)

	# --- Optionen. ---
	table.add_child(HSeparator.new())
	var opt_label := Label.new()
	opt_label.text = LOCALES.t("controls.section_options")
	opt_label.add_theme_font_size_override("font_size", 16)
	table.add_child(opt_label)
	_build_options(table)

	# --- Status + Buttons. ---
	_status_label = Label.new()
	_status_label.text = ""
	_status_label.add_theme_font_size_override("font_size", 13)
	_status_label.modulate = Color(0.6, 0.95, 0.7)
	_status_label.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	vbox.add_child(_status_label)

	var buttons := HBoxContainer.new()
	buttons.alignment = BoxContainer.ALIGNMENT_CENTER
	buttons.add_theme_constant_override("separation", 16)
	vbox.add_child(buttons)

	var save_btn := Button.new()
	save_btn.text = LOCALES.t("controls.save")
	save_btn.custom_minimum_size = Vector2(150, 40)
	save_btn.pressed.connect(_on_save)
	buttons.add_child(save_btn)

	var reset_btn := Button.new()
	reset_btn.text = LOCALES.t("controls.save_defaults")
	reset_btn.custom_minimum_size = Vector2(190, 40)
	reset_btn.pressed.connect(_on_reset_defaults)
	buttons.add_child(reset_btn)

	var close_btn := Button.new()
	close_btn.text = LOCALES.t("controls.close")
	close_btn.custom_minimum_size = Vector2(150, 40)
	close_btn.pressed.connect(_on_close)
	buttons.add_child(close_btn)


## Eine Zeile (Label + Bindungs-Button) pro Aktion.
func _build_binding_rows(table: VBoxContainer) -> void:
	for action in CONTROLS.ACTIONS:
		var row := HBoxContainer.new()
		row.add_theme_constant_override("separation", 12)
		table.add_child(row)

		var label := Label.new()
		label.text = LOCALES.t("controls.action." + str(action))
		label.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		row.add_child(label)

		var btn := Button.new()
		btn.text = _binding_text(action)
		btn.custom_minimum_size = Vector2(280, 32)
		btn.pressed.connect(_on_binding_cell_pressed.bind(action))
		row.add_child(btn)
		_binding_buttons[action] = btn


## Slider (Float) + Checkboxen fuer die globalen Optionen + Sprach-Umschaltung.
func _build_options(table: VBoxContainer) -> void:
	# Maus-Empfindlichkeit (Float 0.02..0.6).
	table.add_child(_build_float_option(
		"mouse_sensitivity", LOCALES.t("controls.opt.mouse_sensitivity"), 0.02, 0.60, 0.01))
	# Maus-Deadzone (Float 0.0..0.3).
	table.add_child(_build_float_option(
		"mouse_deadzone", LOCALES.t("controls.opt.mouse_deadzone"), 0.0, 0.30, 0.01))
	# Joystick-Deadzone (Float 0.05..0.5).
	table.add_child(_build_float_option(
		"joy_deadzone", LOCALES.t("controls.opt.joy_deadzone"), 0.05, 0.50, 0.01))
	# Y-Achse invertieren.
	table.add_child(_build_toggle_option("invert_y", LOCALES.t("controls.opt.invert_y")))
	# Mausrad = Schub.
	table.add_child(_build_toggle_option(
		"wheel_controls_throttle", LOCALES.t("controls.opt.wheel_controls_throttle")))
	# v0.1.6.71 (Prompt warptunnel): Warp-FX-Grafikoptionen — Live-Wirkung
	# via Shader-Uniforms in warp_fx.gd::_process (naechster Frame;
	# Persistenz wie bei allen Optionen ueber den Speichern-Button).
	table.add_child(_build_toggle_option("warp_fx_enabled", LOCALES.t("controls.opt.warp_fx_enabled")))
	table.add_child(_build_float_option("warp_fx_alpha_cap", LOCALES.t("controls.opt.warp_fx_alpha_cap"), 0.10, 1.00, 0.05))
	table.add_child(_build_toggle_option("warp_fx_4k_sharp", LOCALES.t("controls.opt.warp_fx_4k_sharp")))
	# Sprache (v0.1.5.5, Prompt 5.6): live + persistiert in user://controls.cfg.
	# Das Signal wird nach `selected` verbunden — programmatisches Setzen
	# lost `item_selected` nicht aus, absichernd keine Round-Trips.
	var lang_row := HBoxContainer.new()
	lang_row.add_theme_constant_override("separation", 12)
	var lang_label := Label.new()
	lang_label.text = LOCALES.t("controls.language")
	lang_label.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	lang_row.add_child(lang_label)
	var lang_option := OptionButton.new()
	lang_option.add_item(LOCALES.t("controls.lang_de"), 0)
	lang_option.add_item(LOCALES.t("controls.lang_en"), 1)
	lang_option.selected = 1 if LOCALES.language == "en" else 0
	lang_option.item_selected.connect(_on_language_selected)
	lang_row.add_child(lang_option)
	table.add_child(lang_row)


func _build_float_option(key: String, label_text: String, min_val: float, max_val: float, step: float) -> HBoxContainer:
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 12)
	var label := Label.new()
	label.text = label_text
	label.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	row.add_child(label)
	var value_label := Label.new()
	value_label.custom_minimum_size = Vector2(64, 0)
	value_label.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
	row.add_child(value_label)
	var slider := HSlider.new()
	slider.min_value = min_val
	slider.max_value = max_val
	slider.step = step
	slider.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	slider.value = float(CONTROLS.get_option(key))
	slider.value_changed.connect(func(v: float) -> void:
		CONTROLS.set_option(key, v)
		value_label.text = "%.2f" % v)
	row.add_child(slider)
	value_label.text = "%.2f" % float(CONTROLS.get_option(key))
	return row


func _build_toggle_option(key: String, label_text: String) -> HBoxContainer:
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 12)
	var check := CheckBox.new()
	check.text = label_text
	check.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	check.button_pressed = bool(CONTROLS.get_option(key))
	check.toggled.connect(func(on: bool) -> void: CONTROLS.set_option(key, on))
	row.add_child(check)
	return row

# ---------------------------------------------------------------------------
# Interaktion / Rebind
# ---------------------------------------------------------------------------

func _binding_text(action: String) -> String:
	var texts := CONTROLS.binding_texts(action)
	if texts.is_empty():
		return "—"
	return ", ".join(texts)


func _on_binding_cell_pressed(action: String) -> void:
	# Ein Klick auf die Zelle startet das Capture; ein erneuter Klick auf
	# dieselbe Zelle bricht ab.
	if _listening_action == action:
		_cancel_listening()
		_set_status(LOCALES.t("controls.cancelled"))
		return
	_cancel_listening()
	_listening_action = action
	_listening_button = _binding_buttons.get(action)
	if _listening_button != null:
		_listening_button.text = LOCALES.t("controls.listening_button")
	_set_status(LOCALES.t("controls.listening", [LOCALES.t("controls.action." + action)]))


## True, wenn gerade ein Rebind lauscht (fuer main.gd: keine Flug-Tasten).
func is_listening() -> bool:
	return not _listening_action.is_empty()


func _cancel_listening() -> void:
	if _listening_button != null:
		_listening_button.text = _binding_text(_listening_action)
	_listening_button = null
	_listening_action = ""


## Capturet das naechste Tasten-/Maus-/Joystick-Event als neue Bindung.
## Wird aus `_unhandled_input` gerufen (Blockade, wenn sichtbar).
func _capture_input(event: InputEvent) -> bool:
	if _listening_action.is_empty():
		return false
	# ESC bricht ab.
	if event is InputEventKey and event.pressed and not event.echo and event.keycode == KEY_ESCAPE:
		_cancel_listening()
		_set_status(LOCALES.t("controls.cancelled"))
		return true
	# Modifier-Tasten allein werden nicht capturet (v0.1.5.6): so sind
	# Akkorde wie Shift+W rebindbar — Shift halten, dann die eigentliche
	# Taste drücken; deren Event trägt shift_pressed = true.
	if event is InputEventKey:
		var keycode: int = (event as InputEventKey).keycode
		if keycode == KEY_SHIFT or keycode == KEY_CTRL or keycode == KEY_ALT or keycode == KEY_META:
			return true
	# Nur das "gedrückte" Event beruecksichtigen (Loslassen ignorieren).
	if not (event is InputEventKey or event is InputEventMouseButton or event is InputEventJoypadButton or event is InputEventJoypadMotion):
		return true
	if event is InputEventKey or event is InputEventMouseButton or event is InputEventJoypadButton:
		if not (event as InputEvent).pressed:
			return true
	if event is InputEventKey and (event as InputEventKey).echo:
		return true
	var action := _listening_action
	CONTROLS.set_binding(action, [event])
	_refresh_binding_row(action)
	_set_status(LOCALES.t("controls.rebound", [LOCALES.t("controls.action." + action), CONTROLS.binding_display_name(event)]))
	_cancel_listening()
	return true


func _refresh_binding_row(action: String) -> void:
	var btn = _binding_buttons.get(action)
	if btn != null:
		btn.text = _binding_text(action)


func _on_save() -> void:
	var ok := CONTROLS.save_config()
	_set_status(LOCALES.t("controls.saved") if ok else LOCALES.t("controls.save_failed"))


func _on_reset_defaults() -> void:
	CONTROLS.reset_to_defaults()
	_rebuild_ui()
	_set_status(LOCALES.t("controls.reset_done"))


## Sprach-Umschaltung (v0.1.5.5, Prompt 5.6): live aktivieren, sofort in
## `user://controls.cfg` persistieren und die komplette UI neu aufbauen.
## Hinweis: `save_config` sichert auch offene Bindings-Aenderungen —
## diese sind seit `set_binding` ohnehin live aktiv.
func _on_language_selected(index: int) -> void:
	var lang := "de" if index == 0 else "en"
	if lang == LOCALES.language:
		return
	LOCALES.set_language(lang)
	CONTROLS.set_option("language", lang)
	CONTROLS.save_config()
	_rebuild_ui()


func _on_close() -> void:
	close_menu()


## Modale Blockade: waehrend das Menü sichtbar ist, frisst es ALLES
## (auch Tasten, damit das Spiel nicht parallel reagiert). Der laufende
## Rebind-Capture wird bereits in `_input` abgefangen (dieser Pfad
## erreicht `_unhandled_input` dann nicht mehr).
func _unhandled_input(event: InputEvent) -> void:
	if not visible:
		return
	if event is InputEventKey and event.pressed and not event.echo and event.keycode == KEY_ESCAPE:
		close_menu()
	get_viewport().set_input_as_handled()


## Vor `_unhandled_input`: waehrend des Captures das Event hier schon
## abfangen, damit weder Buttons noch Slider darauf reagieren.
func _input(event: InputEvent) -> void:
	if visible and not _listening_action.is_empty():
		if _capture_input(event):
			get_viewport().set_input_as_handled()