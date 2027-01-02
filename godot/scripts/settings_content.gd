extends RefCounted
## v0.1.6.90 (Roadmap 6.6u, UI-Fahrplan Schritt 5b): Content-Builder des
## tab-basierten Einstellungs-Menüs — ein VBox pro Kategorie
## (settings_categories.gd: game/grafik/audio/ui/control). Reine UI-
## Verdrahtung; Zustand und Handlers leben in controls_menu.gd. `panel` ist
## bewusst ungetypt (GDScript-Zirkularpreload: das Menü lädt dieses Skript).
##
## Bindungs-ZellenLabels werden über `panel._binding_buttons[action]` am
## Panel registriert, damit der Capture-Status (Speicher-Pfad `_input`) sie
## live aktualisieren kann. Die Anzeige-Widgets (Grafik-Tab) landen in
## `panel._display_widgets` (mode/resolution/vsync) fuer den Auto-Revert-Sync.
##
## Kein `class_name` (headless-freundlich, gleiches Muster wie locales.gd).

const CONTROLS := preload("res://scripts/controls_config.gd")
const LOCALES := preload("res://scripts/locales.gd")
const SETTINGS_CATEGORIES := preload("res://scripts/settings_categories.gd")
const SETTINGS_DISPLAY := preload("res://scripts/settings_display.gd")
const TOKENS := preload("res://scripts/ui_tokens.gd")
const UI_THEME := preload("res://scripts/ui_theme_builder.gd")


## Baut alle Kategorie-Inhalte in `parent` (VBox in chrome.content) und gibt
## id -> VBoxContainer fuer das Ein/Aus-Schalten zurueck.
static func build_all(panel, parent: VBoxContainer) -> Dictionary:
	var boxes := {}
	for category in SETTINGS_CATEGORIES.CATEGORIES:
		var box := VBoxContainer.new()
		box.name = "Category" + category.capitalize()
		box.size_flags_vertical = Control.SIZE_EXPAND_FILL
		parent.add_child(box)
		boxes[category] = box
		_build_category(panel, category, box)
	return boxes


## Bindungs-Liste einer Aktion -> Anzeigetext (leer => Gedankenstrich).
static func binding_text(action: String) -> String:
	var texts := CONTROLS.binding_texts(action)
	if texts.is_empty():
		return "—"
	return ", ".join(texts)


static func _build_category(panel, category: String, box: VBoxContainer) -> void:
	match category:
		"game":
			_build_game(panel, box)
		"grafik":
			_build_grafik(panel, box)
		"audio":
			_build_audio(box)
		"ui":
			_build_ui(panel, box)
		"control":
			_build_control(panel, box)


## "game": die fnuef bestehenden Gameplay-Optionen (controls_config.gd).
static func _build_game(panel, box: VBoxContainer) -> void:
	box.add_child(_section_label("controls.section_options"))
	for key in SETTINGS_CATEGORIES.GAME_OPTION_KEYS:
		_build_option_row(panel, box, key)


## "grafik": drei Warp-FX-Optionen + Anzeige-Optionen (Vorschau-Semantik,
## settings_display.gd). v0.1.6.92-Korrektur: Countdown + Uebernehmen/
## Zuruecksetzen sind hier NICHT mehr — die Bestaetigung laeuft als Popup
## ueber dem ganzen F1-Fenster (build_preview_popup, am Menue-Wurzel-Eltern).
static func _build_grafik(panel, box: VBoxContainer) -> void:
	box.add_child(_section_label("controls.section_options"))
	for key in SETTINGS_CATEGORIES.GRAFIK_OPTION_KEYS:
		_build_option_row(panel, box, key)
	box.add_child(HSeparator.new())
	box.add_child(_section_label("controls.section_display"))
	_build_display_rows(panel, box)


## Panel-Optik der Vorschau-Bestaetigung (v0.1.6.92-Korrektur) — 1:1 das
## Cockpit-Sensors-Panel (cockpit_sensors.gd::build: PANEL_FILL/ACCENT/
## Radius 4/Margin 10, KEIN game_frame_builder-Titelband, KEIN Glow-Layer)
## ueber die aquivalenten ui_tokens: ROW_SELECTED == PANEL_FILL (#155382 @
## 58 %), ACCENT == #29c5ff, FRAME_RADIUS == 4. Cached wie die Token-
## StyleBoxes (read-only Resources — das Override referenziert sie nur).
static var _popup_style: StyleBoxFlat = null


static func preview_popup_style() -> StyleBoxFlat:
	if _popup_style != null:
		return _popup_style
	var style := StyleBoxFlat.new()
	style.bg_color = TOKENS.ROW_SELECTED
	style.border_color = TOKENS.ACCENT
	style.set_border_width_all(1)
	style.set_corner_radius_all(int(TOKENS.FRAME_RADIUS))
	style.set_content_margin_all(10.0)
	_popup_style = style
	return _popup_style


## Vorschau-Bestaetigung als In-Game-Popup (v0.1.6.92-Korrektur): haengt am
## MENUE-WURZEL-Eltern (nicht in _content_box — ueberlebt _rebuild_ui/
## Sprachwechsel), initial versteckt. Aufbau: vollflächig transparenter
## Blocker (MOUSE_FILTER_STOP — blockiert die Maus gegen das F1-Popup UND
## andere Spielfenster; die Tastatur-Blockade bleibt controls_menu.
## _unhandled_input) + zentriertes PreviewPanel (Sensors-Optik via
## preview_popup_style) mit Countdown + Apply/Reset. Sichtbarkeit/Countdown/
## Zentrierung setzt update_preview_popup(). Referenz landet in
## `panel._preview_popup` (bewusst NICHT in _display_widgets — dessen
## size()==3-Vertrag im Selbsttest bleibt gueltig).
static func build_preview_popup(panel) -> void:
	var blocker := Control.new()
	blocker.name = "PreviewPopup"
	blocker.visible = false
	blocker.mouse_filter = Control.MOUSE_FILTER_STOP
	blocker.theme = UI_THEME.build()
	blocker.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	panel.add_child(blocker)
	var popup := PanelContainer.new()
	popup.name = "PreviewPanel"
	popup.add_theme_stylebox_override("panel", preview_popup_style())
	blocker.add_child(popup)
	var box := VBoxContainer.new()
	box.name = "Box"
	box.add_theme_constant_override("separation", 4)
	popup.add_child(box)
	var countdown := Label.new()
	countdown.name = "Countdown"
	countdown.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	countdown.add_theme_color_override("font_color", TOKENS.TEXT_PRIMARY)
	countdown.add_theme_color_override("font_outline_color", Color(0, 0, 0, 0.85))
	countdown.add_theme_constant_override("outline_size", 3)
	countdown.add_theme_font_size_override("font_size", 15)
	box.add_child(countdown)
	var row := HBoxContainer.new()
	row.name = "Row"
	row.alignment = BoxContainer.ALIGNMENT_CENTER
	row.add_theme_constant_override("separation", 12)
	box.add_child(row)
	var apply_btn := Button.new()
	apply_btn.text = LOCALES.t("controls.display_apply")
	apply_btn.pressed.connect(panel._on_display_apply)
	row.add_child(apply_btn)
	var reset_btn := Button.new()
	reset_btn.text = LOCALES.t("controls.display_reset")
	reset_btn.pressed.connect(panel._on_display_reset)
	row.add_child(reset_btn)
	panel._preview_popup = blocker


## Pure (Selbsttest-Szenario 5, synthetische Geometrie — ohne echtes Fenster):
## Ziel-Rechteck des Popups — exakt auf das Chrome-Rechteck zentriert (beide
## Achsen), dann pro Achse in den Viewport geclampt. Passt das Popup nicht in
## den Viewport, klemmt die Achse auf 0 (keine negativen Offsets — fuer
## uebergrosse Faelle gibt es bewusst KEINE Center-Gold-Werte).
static func preview_popup_rect(chrome_rect: Rect2, popup_size: Vector2, viewport_size: Vector2) -> Rect2:
	var top_left := chrome_rect.get_center() - popup_size * 0.5
	top_left.x = clampf(top_left.x, 0.0, maxf(0.0, viewport_size.x - popup_size.x))
	top_left.y = clampf(top_left.y, 0.0, maxf(0.0, viewport_size.y - popup_size.y))
	return Rect2(top_left, popup_size)


## Haelt das Vorschau-Popup konsistent: sichtbar genau bei is_dirty() (nach
## apply_committed/restore_snapshot/begin_menu false). Solange sichtbar:
## einmal move_to_front() beim Einblenden (Z-Order gegen andere Fenster im
## $Hud) + Zentrierung JEDEM Frame aus dem AKTUELLEN Chrome-Rechteck (deckt
## Aufloesung/Fenstermodus-Wechsel => Viewport-Aenderung => Chrome-Clamp
## generisch ab) + Viewport-Clamp (preview_popup_rect). Der Countdown rundet
## die Restzeit AUF (ceili): frische Deadline => "10 s", nie "9 s" oder
## "0 s" (laeuft die Deadline ab, klemmt die Anzeige auf "1 s", bis der
## naechste Tick revertet — "0 s" ist damit nie sichtbar).
static func update_preview_popup(panel) -> void:
	var blocker = panel._preview_popup
	if blocker == null:
		return
	if not panel._display.is_dirty():
		if blocker.visible:
			blocker.visible = false
			blocker.get_node("PreviewPanel/Box/Countdown").text = ""
		return
	if not blocker.visible:
		blocker.visible = true
		panel.move_to_front()
	var popup: Control = blocker.get_node("PreviewPanel")
	var secs: int = maxi(1, int(ceili(panel._display.remaining_ms(Time.get_ticks_msec()) / 1000.0)))
	blocker.get_node("PreviewPanel/Box/Countdown").text = LOCALES.t("controls.display_revert_in", [secs])
	var popup_size := popup.size
	if popup_size.x <= 0.0:
		popup_size = popup.get_combined_minimum_size()
	var target := preview_popup_rect(panel._window_chrome.get_global_rect(), popup_size, panel.get_viewport_rect().size)
	popup.position = target.position


## Drei Anzeige-Zeilen (Fenstermodus/Aufloesung/VSync); Widget-Referenzen
## fuer den Auto-Revert-Sync gehen nach `panel._display_widgets`.
static func _build_display_rows(panel, box: VBoxContainer) -> void:
	var widgets := {}
	# Fenstermodus (Fenster/Randlos/Vollbild).
	var mode_btn := OptionButton.new()
	for label_key in ["controls.window_mode.windowed", "controls.window_mode.borderless", "controls.window_mode.fullscreen"]:
		mode_btn.add_item(LOCALES.t(label_key))
	mode_btn.select(clampi(panel._display.get_int(SETTINGS_DISPLAY.KEY_MODE), 0, mode_btn.item_count - 1))
	mode_btn.item_selected.connect(panel._on_display_mode_selected)
	widgets["mode"] = _add_row(box, LOCALES.t("controls.opt.window_mode"), mode_btn)
	# Aufloesung (Preset-Leiter, settings_display.RESOLUTIONS).
	var res_btn := OptionButton.new()
	for res in SETTINGS_DISPLAY.RESOLUTIONS:
		res_btn.add_item("%d × %d" % [res.x, res.y])
	res_btn.select(clampi(panel._display.get_int(SETTINGS_DISPLAY.KEY_RESOLUTION), 0, res_btn.item_count - 1))
	res_btn.item_selected.connect(panel._on_display_resolution_selected)
	widgets["resolution"] = _add_row(box, LOCALES.t("controls.opt.resolution"), res_btn)
	# VSync.
	var vsync_chk := CheckBox.new()
	vsync_chk.button_pressed = panel._display.get_bool(SETTINGS_DISPLAY.KEY_VSYNC)
	vsync_chk.toggled.connect(panel._on_display_vsync_toggled)
	widgets["vsync"] = _add_row(box, LOCALES.t("controls.opt.vsync"), vsync_chk)
	panel._display_widgets = widgets
## "audio": ehrlicher Platzhalter — es gibt noch keine Audio-Optionen.
static func _build_audio(box: VBoxContainer) -> void:
	var label := Label.new()
	label.name = "Placeholder"
	label.text = LOCALES.t("controls.tab.audio_placeholder")
	label.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	label.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	label.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	label.size_flags_vertical = Control.SIZE_EXPAND_FILL
	box.add_child(label)


## "ui": Sprachwahl (Schalter baut das Menue neu + textet offene Fenster via
## `language_changed`-Signal des Menüs neu).
static func _build_ui(panel, box: VBoxContainer) -> void:
	var lang_btn := OptionButton.new()
	lang_btn.add_item(LOCALES.t("controls.lang_de"), 0)
	lang_btn.add_item(LOCALES.t("controls.lang_en"), 1)
	lang_btn.selected = 1 if LOCALES.language == "en" else 0
	lang_btn.item_selected.connect(panel._on_language_selected)
	_add_row(box, LOCALES.t("controls.language"), lang_btn)


## "control": alle Bindings + Rebind-Capture (Hinweis oben, Zeilen scrollen).
static func _build_control(panel, box: VBoxContainer) -> void:
	var hint := Label.new()
	hint.name = "OpenHint"
	hint.text = LOCALES.t("controls.open_hint")
	hint.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	box.add_child(hint)
	var scroll := ScrollContainer.new()
	scroll.size_flags_vertical = Control.SIZE_EXPAND_FILL
	box.add_child(scroll)
	var rows := VBoxContainer.new()
	rows.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	rows.add_theme_constant_override("separation", 4)
	scroll.add_child(rows)
	for action in CONTROLS.ACTIONS:
		_build_binding_row(panel, rows, str(action))


## Options-Zeile: Slider (FLOAT_RANGES) oder Checkbox — Live in die Config,
## Persistenz via "Speichern"-Button des Menüs (controls.cfg-Vertrag).
static func _build_option_row(panel, box: VBoxContainer, key: String) -> void:
	if SETTINGS_CATEGORIES.FLOAT_RANGES.has(key):
		box.add_child(_build_float_option(box, key))
	else:
		var check := CheckBox.new()
		check.text = LOCALES.t("controls.opt." + key)
		check.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		check.button_pressed = bool(CONTROLS.get_option(key))
		check.toggled.connect(func(on: bool) -> void: panel._on_game_option_changed(key, on))
		box.add_child(check)


static func _build_float_option(box: VBoxContainer, key: String) -> HBoxContainer:
	var ranges: Array = SETTINGS_CATEGORIES.FLOAT_RANGES[key]
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 12)
	var label := Label.new()
	label.text = LOCALES.t("controls.opt." + key)
	label.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	row.add_child(label)
	var value_label := Label.new()
	value_label.custom_minimum_size = Vector2(64, 0)
	value_label.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
	row.add_child(value_label)
	var slider := HSlider.new()
	slider.min_value = float(ranges[0])
	slider.max_value = float(ranges[1])
	slider.step = float(ranges[2])
	slider.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	slider.value = float(CONTROLS.get_option(key))
	slider.value_changed.connect(func(v: float) -> void:
		CONTROLS.set_option(key, v)
		value_label.text = "%.2f" % v)
	row.add_child(slider)
	value_label.text = "%.2f" % float(CONTROLS.get_option(key))
	return row


## Bindungs-Zeile (Control-Tab): Label + Capture-Button; der Button landet in
## `panel._binding_buttons` (Live-Refresh via `_input`-Pfad des Menüs).
static func _build_binding_row(panel, box: VBoxContainer, action: String) -> void:
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 12)
	box.add_child(row)
	var label := Label.new()
	label.text = LOCALES.t("controls.action." + action)
	label.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	row.add_child(label)
	var btn := Button.new()
	btn.text = binding_text(action)
	btn.custom_minimum_size = Vector2(280, 32)
	btn.pressed.connect(panel._on_binding_cell_pressed.bind(action))
	row.add_child(btn)
	panel._binding_buttons[action] = btn


## Options-Zeilen-Helfer: Label links, Control rechts.
static func _add_row(box: VBoxContainer, label_text: String, control: Control) -> Control:
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 12)
	box.add_child(row)
	var label := Label.new()
	label.text = label_text
	label.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	row.add_child(label)
	row.add_child(control)
	return control


static func _section_label(key: String) -> Label:
	var label := Label.new()
	label.text = LOCALES.t(key)
	label.add_theme_font_size_override("font_size", 16)
	return label


## Tab-Zeile (fuenf zentrierte Toggle-Buttons, exklusiv via ButtonGroup)
## direkt unter dem Titelband; Referenzen landen in `panel._tab_buttons`
## (Ein/Aus-Schalten via controls_menu._select_category). v0.1.6.91-
## Korrektur (Desktop-Befund): das Subtitle-Label entfaellt — der Locale-
## Key `controls.subtitle` bleibt bewusst stehen (keine Bereinigung).
static func build_tab_row(panel, parent: VBoxContainer) -> void:
	var tabs := HBoxContainer.new()
	tabs.name = "Tabs"
	tabs.alignment = BoxContainer.ALIGNMENT_CENTER
	tabs.add_theme_constant_override("separation", 6)
	parent.add_child(tabs)
	var group := ButtonGroup.new()
	for category in SETTINGS_CATEGORIES.CATEGORIES:
		var button := Button.new()
		button.name = "Tab" + category.capitalize()
		button.text = LOCALES.t(SETTINGS_CATEGORIES.title_key(category))
		button.toggle_mode = true
		button.button_group = group
		button.pressed.connect(panel._on_tab_pressed.bind(category))
		tabs.add_child(button)
		panel._tab_buttons[category] = button


## Status-Zeile + Speichern/Standard-Buttons (unten, zentriert); die
## Status-Referenz landet in `panel._status_label`. Schließen läuft über
## das Chrome-✕ (close_requested => close_menu) oder ESC.
static func build_status_buttons(panel, parent: VBoxContainer) -> void:
	var status := Label.new()
	status.name = "Status"
	status.text = ""
	status.add_theme_font_size_override("font_size", 13)
	status.modulate = Color(0.6, 0.95, 0.7)
	status.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	status.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	parent.add_child(status)
	panel._status_label = status
	var buttons := HBoxContainer.new()
	buttons.name = "Buttons"
	buttons.alignment = BoxContainer.ALIGNMENT_CENTER
	buttons.add_theme_constant_override("separation", 16)
	parent.add_child(buttons)
	var save_btn := Button.new()
	save_btn.text = LOCALES.t("controls.save")
	save_btn.custom_minimum_size = Vector2(150, 40)
	save_btn.pressed.connect(panel._on_save)
	buttons.add_child(save_btn)
	var reset_btn := Button.new()
	reset_btn.text = LOCALES.t("controls.save_defaults")
	reset_btn.custom_minimum_size = Vector2(190, 40)
	reset_btn.pressed.connect(panel._on_reset_defaults)
	buttons.add_child(reset_btn)