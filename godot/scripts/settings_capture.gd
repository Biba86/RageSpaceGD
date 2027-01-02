extends RefCounted
## v0.1.6.93 (Refactoring-Folge-Prompt aus v0.1.6.90/91/92 — `controls_menu.gd`
## 499 Z. > 450-Budget): Rebind-Capture des Einstellungs-Menüs — 1:1 aus
## controls_menu.gd ausgelagert (Verhaltens neutral). Der Zustand
## (`_listening_action`, `_listening_button`, `_binding_buttons`) bleibt am
## Panel; `panel` ist bewusst ungetypt (GDScript-Zirkularpreload: das Menü
## lädt dieses Skript — gleiches Muster wie settings_content.gd).
##
## Hinweis: Das Markieren der Events als „behandelt"
## (`get_viewport().set_input_as_handled()`) bleibt bewusst im Panel-`_input`
## — die Helfer hier markieren NICHT selbst (1:1-Erhalt der originalen
## Call-Sites in controls_menu.gd).
##
## Kein `class_name` (headless-freundlich, gleiches Muster wie locales.gd).

const CONTROLS := preload("res://scripts/controls_config.gd")
const LOCALES := preload("res://scripts/locales.gd")
const SETTINGS_CONTENT := preload("res://scripts/settings_content.gd")


## Klick auf eine Bindungs-Zelle: startet das Capture; ein erneuter Klick auf
## dieselbe Zelle bricht ab (Toggle).
static func toggle_listening(panel, action: String) -> void:
	# Ein Klick auf die Zelle startet das Capture; ein erneuter Klick auf
	# dieselbe Zelle bricht ab. v0.1.6.90: laeuft im Control-Tab — ein Klick
	# auf eine ANDERE Zelle wechselt nicht den Tab (der Button faengt das
	# Event), ausserhalb des Captures schalten die Tab-Buttons.
	if panel._listening_action == action:
		cancel(panel)
		panel._set_status(LOCALES.t("controls.cancelled"))
		return
	cancel(panel)
	panel._listening_action = action
	panel._listening_button = panel._binding_buttons.get(action)
	if panel._listening_button != null:
		panel._listening_button.text = LOCALES.t("controls.listening_button")
	panel._set_status(LOCALES.t("controls.listening", [LOCALES.t("controls.action." + action)]))


## True, wenn gerade ein Rebind lauscht (fuer main.gd: keine Flug-Tasten).
static func is_listening(panel) -> bool:
	return not panel._listening_action.is_empty()


## Lauschen beenden (ohne Bindung zu aendern) — z.B. ESC oder Rebuild.
static func cancel(panel) -> void:
	if panel._listening_button != null:
		panel._listening_button.text = SETTINGS_CONTENT.binding_text(panel._listening_action)
	panel._listening_button = null
	panel._listening_action = ""


## Capturet das naechste Tasten-/Maus-/Joystick-Event als neue Bindung.
## Wird aus dem Panel-`_input` gerufen (Blockade, wenn sichtbar) — dessen
## Event-Markierung als „behandelt" bleibt dort (siehe Header-Hinweis).
static func capture(panel, event: InputEvent) -> bool:
	if panel._listening_action.is_empty():
		return false
	# ESC bricht ab.
	if event is InputEventKey and event.pressed and not event.echo and event.keycode == KEY_ESCAPE:
		cancel(panel)
		panel._set_status(LOCALES.t("controls.cancelled"))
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
	# Explizite Annotation: `panel` ist ungetypt => Member-Zugriff ist Variant,
	# `:=` kann den Typ nicht ableiten (Godot-4.8-Gotcha, s. v0.1.6.88/6.8a).
	var action: String = panel._listening_action
	CONTROLS.set_binding(action, [event])
	refresh_row(panel, action)
	panel._set_status(LOCALES.t("controls.rebound", [LOCALES.t("controls.action." + action), CONTROLS.binding_display_name(event)]))
	cancel(panel)
	return true


## Eine Bindungs-Zeile neu zeichnen (nach Capture/Cancel/Reset).
static func refresh_row(panel, action: String) -> void:
	var btn = panel._binding_buttons.get(action)
	if btn != null:
		btn.text = SETTINGS_CONTENT.binding_text(action)