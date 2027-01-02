extends Control
## Steuerungs- / Einstellungs-Menü (F1; Prompt 5.5, v0.5.4; v0.1.5.5 =
## Prompt 5.6: Lokalisierung + Sprach-Umschaltung DE/EN).
##
## v0.1.6.90 (Roadmap 6.6u, UI-Fahrplan Schritt 5b): tab-basiertes
## Einstellungs-Menü — Game / Grafik / Audio / UI / Steuerung auf dem
## generischen Fenster-Chrome. KEIN dimmer Vollbild-Backdrop mehr
## (MOUSE_FILTER_IGNORE am Wurzel-Control, kein ColorRect): Klicks
## ausserhalb des Fensters laufen an das HUD durch (nicht-modal wie das
## Overview); die Tastatur-Blockade ueber _unhandled_input bleibt (ESC
## schliesst, das Spiel reagiert nicht parallel). Der Content wird von
## scripts/settings_content.gd gebaut (eine VBox pro Kategorie,
## settings_categories.gd als Single Source of Truth).
##
## Anzeige-Optionen (Grafik-Tab) laufen als LIVE-Vorschau ueber
## scripts/settings_display.gd: sofort wirksam, Snapshot beim Oeffnen,
## 10-s-Auto-Revert ohne Uebernahme, Persistenz nur via "Uebernehmen"
## nach user://display.cfg — bewusst getrennt von controls.cfg, damit
## "Speichern" der Bindungen keinen ungeprüften Vorschau-Stand
## mitschleppt. Schliessen/ESC setzen nur die Vorschau zurueck.
##
## Layout-Cache: user://ui_layout.cfg, Sektion "window:settings"
## (write-through bei Drag/Resize/Pin). Legacy-Fallback "window:controls"
## (v0.1.6.89): beim ersten Oeffnen nach dem Update wird die alte
## Geometrie uebernommen, geschrieben wird ausschliesslich in die neue
## Sektion.
##
## v0.1.6.74/76: Tasten-Maus- und Tasten-Tastatur-Capture + Slider.
## v0.1.6.66: Layout-Selbsttest (Env RAGESPACE_CONTROLS_LAYOUT_SELFTEST=1,
## siehe controls_layout_selftest.gd); v0.1.6.90 zusaetzlich ein
## Content-Selbsttest (Env RAGESPACE_SETTINGS_SELFTEST=1, siehe
## scripts/settings_selftest.gd).
##
## Der Zustand (Bindings + Optionen + Sprache) liegt in
## `scripts/controls_config.gd` (statischer RefCounted, per `preload`
## geladen — kein Autoload). Diese Datei ist nur die View + das
## Fenster-Layout.
##
## Kein `class_name` (headless-freundlich, gleiches Muster wie
## fitting_window.gd).

const CONTROLS := preload("res://scripts/controls_config.gd")
const LOCALES := preload("res://scripts/locales.gd")
const UI_LAYOUT_CONFIG := preload("res://scripts/ui_layout_config.gd")
const WINDOW_LAYOUT_STATE := preload("res://scripts/window_layout_state.gd")
const WINDOW_CHROME_SCRIPT := preload("res://scripts/window_chrome.gd")
const SETTINGS_CONTENT := preload("res://scripts/settings_content.gd")
const SETTINGS_DISPLAY := preload("res://scripts/settings_display.gd")
const CONTROLS_LAYOUT_SELFTEST_SCRIPT := preload("res://scripts/controls_layout_selftest.gd")
const SETTINGS_SELFTEST_SCRIPT := preload("res://scripts/settings_selftest.gd")

signal close_requested

# v0.1.6.90: Sprachwechsel (UI-Tab) — main.gd hört darauf und textet die
# offenen Fenster (Overview/Fitting) live neu.
signal language_changed

## Fenster-Default-Groesse der Chrome. WINDOW_ID = Sektions-Key des
## Layout-Caches (v0.1.6.90: "settings"); LEGACY_WINDOW_ID = alter Key
## "controls" (v0.1.6.89) — nur Lese-Fallback beim ersten Oeffnen.
const PANEL_W := 760.0
const PANEL_H := 680.0
const WINDOW_ID := "settings"
const LEGACY_WINDOW_ID := "controls"

## action -> Button der Bindungs-Zelle (fuer Live-Refresh).
var _binding_buttons: Dictionary = {}
var _status_label: Label
## Action, deren naechstes Event gerade capturet wird ("" = kein Rebind).
var _listening_action := ""
## Button der gerade lauschenden Zeile (fuer Text-Reset).
var _listening_button = null
## v0.1.6.89 (6.6t): Chrome ersetzt das zentrierte Panel (ungetypt wie
## fitting_window.gd). _content_box wird bei jedem Oeffnen/Sprachwechsel
## neu gefüllt; die Chrome selbst bleibt erhalten.
var _window_chrome = null
var _content_box: VBoxContainer
## Unterdrueckt Write-Through während Restore (_apply_open_geometry) und
## Layout-Selbsttest — Contract wie fitting_window.gd / overview_panel.gd.
var _layout_cache_suspended := false

# v0.1.6.90 (6.6u): Tab-State — aktive Kategorie, Tab-Buttons, Kategorie-
# Boxen, Anzeige-Widgets (Grafik-Tab) und der Vorschau-Singleton.
var _selected_category := "game"
var _tab_buttons: Dictionary = {}
var _category_boxes: Dictionary = {}
var _display_widgets: Dictionary = {}
## v0.1.6.92-Korrektur: Vorschau-Popup der Display-Bestaetigung (gebaut von
## settings_content.build_preview_popup am Menue-Wurzel-Eltern; Sichtbarkeit/
## Countdown/Zentrierung setzt SETTINGS_CONTENT.update_preview_popup — nur
## bei aktiver Vorschau sichtbar, Sensors-Optik 1:1).
var _preview_popup = null
var _display = SETTINGS_DISPLAY.new()


func _ready() -> void:
	visible = false
	_build_root()
	# v0.1.6.89 (6.6t): Layout-Selbsttest (Env RAGESPACE_CONTROLS_LAYOUT_SELFTEST=1),
	# dreistufige Isolation (Datei + Memory + Snapshot) im Submodul.
	# v0.1.6.90 (6.6u): Settings-Selbsttest (Env RAGESPACE_SETTINGS_SELFTEST=1;
	# Kategorien / Anzeige-Vorschau / Tab-Klick-Waehrend-Capture), eigene
	# Isolation im Submodul. BEIDE laufen deferred: im _ready ist der Tree
	# noch "busy setting up children" — bring_to_front/move_child (Pin-Toggle,
	# Layout-Anwenden) inside der Selbst-Tests wuerde sonst mit ERROR
	# fehlschlagen (4-Takt-Gate: 0 ERROR).
	if OS.get_environment("RAGESPACE_CONTROLS_LAYOUT_SELFTEST") != "" or OS.get_environment("RAGESPACE_SETTINGS_SELFTEST") != "":
		_run_selftests.call_deferred()


## Beide Selbst-Tests der Reihenfolge nach (Layout zuerst — async, dann
## Settings — synchron). Laeuft deferred (siehe _ready-Kommentar).
func _run_selftests() -> void:
	if OS.get_environment("RAGESPACE_CONTROLS_LAYOUT_SELFTEST") != "":
		var layout_selftest := CONTROLS_LAYOUT_SELFTEST_SCRIPT.new()
		layout_selftest.setup(self)
		var layout_errors: int = await layout_selftest.run()
		if layout_errors != 0:
			push_warning("RageSpace: Controls-Layout-Selbsttest fehlgeschlagen.")
	if OS.get_environment("RAGESPACE_SETTINGS_SELFTEST") != "":
		var settings_selftest := SETTINGS_SELFTEST_SCRIPT.new()
		settings_selftest.setup(self)
		var settings_errors: int = settings_selftest.run()
		if settings_errors != 0:
			push_warning("RageSpace: Settings-Selbsttest fehlgeschlagen.")


## Einmaliger Aufbau der persistenten Wurzel: Fenster-Chrome + persistenter
## Content-Container. v0.1.6.90 (6.6u): kein dimmer ColorRect mehr und
## MOUSE_FILTER_IGNORE — nicht-modal wie das Overview; die Tastatur-Blockade
## laeuft weiterhin ueber _unhandled_input. Laeuft nur in `_ready` —
## `_rebuild_ui` fuellt allein `_content_box` (Chrome bleibt erhalten).
func _build_root() -> void:
	set_anchors_preset(Control.PRESET_FULL_RECT)
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	_window_chrome = WINDOW_CHROME_SCRIPT.new()
	add_child(_window_chrome)
	_window_chrome.setup(LOCALES.t("controls.title"), PANEL_W, PANEL_H)
	_window_chrome.close_requested.connect(close_menu)
	_window_chrome.layout_changed.connect(_on_chrome_layout_changed)
	# Expliziter Typ: `content` ist in der Chrome ungetypt (wie fitting_window).
	var content: MarginContainer = _window_chrome.content
	_content_box = VBoxContainer.new()
	_content_box.add_theme_constant_override("separation", 10)
	content.add_child(_content_box)
	# v0.1.6.92: Das Display-Vorschau-Popup haengt am Menue-WURZEL-Eltern
	# (ueberlebt _rebuild_ui), initial versteckt — visibility/Countdown/
	# Zentrierung setzt SETTINGS_CONTENT.update_preview_popup.
	SETTINGS_CONTENT.build_preview_popup(self)


## Oeffnet das Menue: baut den Content in der AKTUELLEN Sprache neu auf,
## zieht den Anzeige-Snapshot frisch (Live-Vorschau-Basis) und stellt das
## gecachte Layout her (v0.1.6.89/90: "window:settings" mit Legacy-Fallback).
func open_menu() -> void:
	CONTROLS.ensure_loaded()
	_display.begin_menu()
	_rebuild_ui()
	_refresh_chrome_title()
	visible = true
	# v0.1.6.89: gecachtes Layout NACH der Default-Platzierung der Chrome
	# wiederherstellen (der Restore unterdrueckt Write-Through).
	_apply_open_geometry()
	_set_status(LOCALES.t("controls.open_hint"))


## v0.1.5.5 (Prompt 5.6): entfernt den gesamten Content sofort (`free()` statt
## `queue_free()` — deferred liesse einen Sprachwechsel flackern) und baut ihn
## in der aktuellen Sprache neu. v0.1.6.90 (6.6u): Tab-Zeile, Kategorie-Boxen
## und Status/Buttons kommen aus settings_content.gd.
func _rebuild_ui() -> void:
	# v0.1.6.91-Korrektur: _rebuild_ui laeuft auch bei Sprachwechsel und
	# "Standard (Freelancer)" — eine offene Display-Vorschau wird VOR dem
	# Teardown zurueckgerollt (Snapshot wirkt, Deadline geloescht), damit der
	# Neu-Aufbau die Widgets aus dem snapshot-korrekten Stand baut und die
	# Bestaetigungsleiste nicht im Vorschauzustand haengen bleibt. Beim
	# Oeffnen ist es ein No-op (begin_menu hat bereits values == snapshot).
	_display.restore_snapshot()
	_cancel_listening()
	_binding_buttons.clear()
	if _content_box == null:
		return
	for child in _content_box.get_children():
		_content_box.remove_child(child)
		child.free()
	_display_widgets = {}
	SETTINGS_CONTENT.build_tab_row(self, _content_box)
	_category_boxes = SETTINGS_CONTENT.build_all(self, _content_box)
	SETTINGS_CONTENT.build_status_buttons(self, _content_box)
	_select_category(_selected_category)
	SETTINGS_CONTENT.update_preview_popup(self)


## Schliesst das Menue (ungespeicherte Bindungs-Aenderungen bleiben in der
## Config, werden aber erst bei „Speichern" persistent). v0.1.6.90 (6.6u):
## ausserdem nur die Anzeige-Vorschau zuruecksetzen (kein Speichern); die
## Fenster-Geometrie bleibt write-through in ui_layout.cfg liegt.
func close_menu() -> void:
	_cancel_listening()
	visible = false
	_display.restore_snapshot()
	# v0.1.6.92: Restore => is_dirty() false => Popup verschwindet sofort.
	SETTINGS_CONTENT.update_preview_popup(self)


func _process(_delta: float) -> void:
	# v0.1.6.90: 10-s-Auto-Revert der Anzeige-Vorschau — tick() ist eine reine
	# Deadline-Pruefung (kein SceneTreeTimer), dadurch deterministisch headless
	# testbar (settings_selftest injiziert eine Zeitleiste). v0.1.6.91: zusaetzlich
	# laeuft hier der Countdown-Text des Vorschau-Popups (ceili-Aufrundung).
	if not visible:
		return
	if _display.tick(Time.get_ticks_msec()):
		_on_display_auto_reverted()
	else:
		SETTINGS_CONTENT.update_preview_popup(self)


## v0.1.6.91-Korrektur: Timeout-Reaktion des Auto-Reverts — aus _process
## extrahiert, damit der Selbst-Test den Pfad ohne 10-s-Wartezeit direkt
## aufrufen kann (die Deadline-Pruefung selbst bleibt tick()'s Aufgabe).
func _on_display_auto_reverted() -> void:
	_sync_display_controls()
	SETTINGS_CONTENT.update_preview_popup(self)
	_set_status(LOCALES.t("controls.display_reverted"))


## v0.1.6.90: persistierte Anzeige-Optionen (user://display.cfg) direkt auf
## die Fenster-Instanz anwenden — main.gd ruft das beim Start auf. Erststart-
## Safety: OHNE display.cfg wird NICHTS erzwungen (sonst zieht der Default-
## Stand 1920x1080-windowed das Fenster beim ersten Lauf weg).
func apply_persisted_display() -> void:
	if not FileAccess.file_exists(SETTINGS_DISPLAY.CONFIG_PATH):
		return
	_display.begin_menu()
	_display.apply_current()


func _set_status(text: String) -> void:
	if _status_label != null:
		_status_label.text = text


## v0.1.6.90 (6.6u): Tab-Wechsel — die ButtonGroup der Tab-Zeile garantiert
## exklusive Auswahl; _select_category schaltet nur die Box-Sichtbarkeit
## (Content bleibt gebaut, Tab-Wechsel ist damit frei von Reload-Flackern).
func _on_tab_pressed(category: String) -> void:
	_select_category(category)


## v0.1.6.90: aktive Kategorie umschalten — genau eine Box sichtbar, der
## zugehoerige Tab-Button an (ButtonGroup-Sync), Statuszeile zuruecksetzen.
func _select_category(category: String) -> void:
	if not _category_boxes.has(category):
		return
	_selected_category = category
	for id in _category_boxes:
		_category_boxes[id].visible = id == category
	if _tab_buttons.has(category):
		_tab_buttons[category].button_pressed = true
	_set_status("")


# ---------------------------------------------------------------------------
# v0.1.6.90 (6.6u): Anzeige-Optionen (Grafik-Tab) — Live-Vorschau ueber
# settings_display (sofort wirksam, 10-s-Auto-Revert, Persistenz nur via
# "Uebernehmen"); die Widget-Referenzen schreibt settings_content in
# panel._display_widgets ("mode"/"resolution"/"vsync").
# ---------------------------------------------------------------------------

func _on_display_mode_selected(index: int) -> void:
	_display.set_option(SETTINGS_DISPLAY.KEY_MODE, index)
	_display.apply_current()
	SETTINGS_CONTENT.update_preview_popup(self)


func _on_display_resolution_selected(index: int) -> void:
	_display.set_option(SETTINGS_DISPLAY.KEY_RESOLUTION, index)
	_display.apply_current()
	SETTINGS_CONTENT.update_preview_popup(self)


func _on_display_vsync_toggled(pressed: bool) -> void:
	_display.set_option(SETTINGS_DISPLAY.KEY_VSYNC, pressed)
	_display.apply_current()
	SETTINGS_CONTENT.update_preview_popup(self)


func _on_display_apply() -> void:
	_display.apply_committed()
	SETTINGS_CONTENT.update_preview_popup(self)
	_set_status(LOCALES.t("controls.display_applied"))


## v0.1.6.90: "Zuruecksetzen" in der Vorschau-Leiste stellt den Snapshot HER
## (gespeicherter Stand bzw. Oeffnen-Zustand) zurueck — kein Loeschen der
## display.cfg.
func _on_display_reset() -> void:
	_display.restore_snapshot()
	_sync_display_controls()
	SETTINGS_CONTENT.update_preview_popup(self)
	_set_status(LOCALES.t("controls.display_reset_done"))


## Widget-Zustaende aus dem Snapshot neu setzen — ohne Emit (blockierte
## Signale), damit ein Auto-Revert oder Reset die Handler nicht rekursiv
## triggert.
func _sync_display_controls() -> void:
	if _display_widgets.is_empty():
		return
	var mode_opt: OptionButton = _display_widgets.get("mode")
	var res_opt: OptionButton = _display_widgets.get("resolution")
	var vsync_chk: CheckBox = _display_widgets.get("vsync")
	if mode_opt != null:
		mode_opt.set_block_signals(true)
		mode_opt.selected = _display.get_int(SETTINGS_DISPLAY.KEY_MODE)
		mode_opt.set_block_signals(false)
	if res_opt != null:
		res_opt.set_block_signals(true)
		res_opt.selected = _display.get_int(SETTINGS_DISPLAY.KEY_RESOLUTION)
		res_opt.set_block_signals(false)
	if vsync_chk != null:
		vsync_chk.set_block_signals(true)
		vsync_chk.button_pressed = _display.get_bool(SETTINGS_DISPLAY.KEY_VSYNC)
		vsync_chk.set_block_signals(false)


## v0.1.6.90 (6.6u): Spiel-Optionen (Game-Tab) — sofort in die Config
## (write-through, wie bisherige Toggle-Optionen); Bindung und Anzeige
## bleiben davon unberuehrt. Slider schreiben direkt ueber
## CONTROLS.set_option (settings_content); hier landen nur die Toggles
## (bool — set_option ist untypisiert und nimmt ihn direkt an).
func _on_game_option_changed(key: String, value: bool) -> void:
	CONTROLS.set_option(key, value)


# ---------------------------------------------------------------------------
# Interaktion / Rebind (v0.1.6.74/76/89 — Logik unveraendert; die
# Label-Texte kommen jetzt aus SETTINGS_CONTENT.binding_text).
# ---------------------------------------------------------------------------

func _on_binding_cell_pressed(action: String) -> void:
	# Ein Klick auf die Zelle startet das Capture; ein erneuter Klick auf
	# dieselbe Zelle bricht ab. v0.1.6.90: laeuft im Control-Tab — ein Klick
	# auf eine ANDERE Zelle wechselt nicht den Tab (der Button faengt das
	# Event), ausserhalb des Captures schalten die Tab-Buttons.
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
		_listening_button.text = SETTINGS_CONTENT.binding_text(_listening_action)
	_listening_button = null
	_listening_action = ""


## Capturet das naechste Tasten-/Maus-/Joystick-Event als neue Bindung.
## Wird aus `_input` gerufen (Blockade, wenn sichtbar).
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
	# Taste druecken; deren Event traegt shift_pressed = true.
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
		btn.text = SETTINGS_CONTENT.binding_text(action)


func _on_save() -> void:
	var ok := CONTROLS.save_config()
	_set_status(LOCALES.t("controls.saved") if ok else LOCALES.t("controls.save_failed"))


func _on_reset_defaults() -> void:
	CONTROLS.reset_to_defaults()
	_rebuild_ui()
	_set_status(LOCALES.t("controls.reset_done"))


## Sprach-Umschaltung (v0.1.5.5, Prompt 5.6; v0.1.6.90 im UI-Tab): live
## aktivieren, sofort in `user://controls.cfg` persistieren, die komplette
## UI neu aufbauen und die offenen Fenster (Overview/Fitting) via
## `language_changed`-Signal von main.gd nachtexten lassen.
func _on_language_selected(index: int) -> void:
	var lang := "de" if index == 0 else "en"
	if lang == LOCALES.language:
		return
	LOCALES.set_language(lang)
	CONTROLS.set_option("language", lang)
	CONTROLS.save_config()
	_rebuild_ui()
	_refresh_chrome_title()
	language_changed.emit()


## v0.1.6.89 (Roadmap 6.6t): Stellt das gecachte Layout wieder her — laeuft
## in open_menu() NACH der Default-Platzierung der Chrome. Der Restore
## unterdrueckt Write-Through (Cache bleibt beim Oeffnen byte-stabil).
## v0.1.6.90 (6.6u): Legacy-Fallback — wer das Menue unter v0.1.6.89
## ("window:controls") verschoben hat, findet seine Geometrie wieder; der
## Write-Aftermath geht ausschliesslich nach "window:settings" (die
## Legacy-Sektion bleibt unangetastet, siehe controls_layout_selftest).
func _apply_open_geometry() -> void:
	if _window_chrome == null:
		return
	_window_chrome.apply_open_geometry()
	if _layout_cache_suspended:
		return
	var cached := UI_LAYOUT_CONFIG.get_window_state(WINDOW_ID)
	if cached.is_empty():
		cached = UI_LAYOUT_CONFIG.get_window_state(LEGACY_WINDOW_ID)
	if cached.is_empty():
		return
	_layout_cache_suspended = true
	WINDOW_LAYOUT_STATE.apply(_window_chrome, cached)
	_layout_cache_suspended = false


## v0.1.6.89 (Roadmap 6.6t): Write-Through bei Drag/Resize/Pin-Ende. Waehrend
## Restore/Selbsttest ist _layout_cache_suspended gesetzt => keine Writes.
## v0.1.6.90 (6.6u): Ziel-Sektion ist WINDOW_ID ("settings"), nie das Legacy-Key.
func _on_chrome_layout_changed() -> void:
	if _layout_cache_suspended or _window_chrome == null:
		return
	var state := WINDOW_LAYOUT_STATE.capture(_window_chrome)
	if state.is_empty():
		return
	UI_LAYOUT_CONFIG.set_window_state(WINDOW_ID, state)


## v0.1.6.89 (Roadmap 6.6t): setzt den Chrome-Titel in der AKTUELLEN Sprache
## neu (bei jedem Oeffnen + Sprachwechsel; die Chrome owns das Titelband).
func _refresh_chrome_title() -> void:
	if _window_chrome != null:
		_window_chrome.set_title(LOCALES.t("controls.title"))


## Tastatur-Blockade: waehrend das Menue sichtbar ist, frisst es ALLE Tasten
## (das Spiel darf nicht parallel reagieren; ESC schliesst). Der laufende
## Rebind-Capture wird bereits in `_input` abgefangen (dieser Pfad erreicht
## `_unhandled_input` dann nicht mehr). v0.1.6.90 (6.6u): die MAUS bleibt
## bewusst frei (MOUSE_FILTER_IGNORE, kein Backdrop) — nur die Tastatur
## bleibt modal geblockt.
func _unhandled_input(event: InputEvent) -> void:
	if not visible:
		return
	if event is InputEventKey and event.pressed and not event.echo and event.keycode == KEY_ESCAPE:
		close_menu()
	get_viewport().set_input_as_handled()


## Vor `_unhandled_input`: waehrend des Captures das Event hier schon
## abfangen, damit weder Buttons noch Slider (und seit v0.1.6.90 auch die
## Tab-Buttons) darauf reagieren — ein Mausklick auf eine Tab-Zeile
## während des Captures wird zur Bindung, nicht zum Tab-Wechsel.
func _input(event: InputEvent) -> void:
	if visible and not _listening_action.is_empty():
		if _capture_input(event):
			get_viewport().set_input_as_handled()