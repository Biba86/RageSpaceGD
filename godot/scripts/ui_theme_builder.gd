extends RefCounted
## Wiederverwendbarer Theme-Builder der In-Game-UI (v0.1.6.76, Schritt 1
## der UI-Design-Grundlage) — baut EIN cached `Theme` aus den zentralen
## Tokens (ui_tokens.gd): Label-/Button-Schriften, Button-Zustaende
## (normal/hover/pressed/disabled/focus), Panel-Grundflaeche, Zeilen-
## Zustaende (normal/hover/selected) und Popup-Optik. Muster wie
## tooltip_style.gd: RefCounted + static funcs per preload, kein
## `class_name`, headless-sicher.
##
## StyleBoxes werden einmalig erzeugt und geteilt (read-only Resources —
## Control-Overrides referenzieren sie nur); das Theme selbst ist ein
## Singleton, damit mehrere Panels (Overview heute, weitere spaeter)
## keine doppelten Themes erzeugen.

const TOKENS := preload("res://scripts/ui_tokens.gd")

## Cached Theme + StyleBox-Fabrik (Key = Name bzw. "row:<zustand>").
static var _theme: Theme = null
static var _boxes: Dictionary = {}


## Das gemeinsame Theme (erzeugt beim ersten Aufruf, danach cached).
static func build() -> Theme:
	if _theme != null:
		return _theme
	var t := Theme.new()
	# Labels: zentrale Textfarbe + Schriftgroesse (Referenz-Dichte 14 px).
	t.set_color("font_color", "Label", TOKENS.TEXT_PRIMARY)
	t.set_font_size("font_size", "Label", TOKENS.FONT_SIZE)
	# Buttons: Schrift + volle Zustands-Kette aus den Tokens.
	t.set_color("font_color", "Button", TOKENS.TEXT_PRIMARY)
	t.set_color("font_disabled_color", "Button", TOKENS.TEXT_DISABLED)
	t.set_font_size("font_size", "Button", TOKENS.FONT_SIZE)
	for state in ["normal", "hover", "pressed", "disabled", "focus"]:
		t.set_stylebox(state, "Button", button_style(state))
	# PanelContainer = Zeilen der Uebersicht: Standardzustand normal.
	t.set_stylebox("panel", "PanelContainer", row_style("normal"))
	# Panel: Grundflaeche fuer kuenftige Panels (Builder override'd einzeln).
	t.set_stylebox("panel", "Panel", panel_style())
	_theme = t
	return t


## Button-Stylebox je Zustand (cached). focus = nur Akzentkontur, keine
## Flaeche (Godot zieht das Fokus-Box ueber die normale Zeile).
static func button_style(state: String) -> StyleBoxFlat:
	var key := "button:" + state
	if _boxes.has(key):
		return _boxes[key]
	var sb := StyleBoxFlat.new()
	sb.bg_color = TOKENS.BG_BUTTON
	sb.border_color = TOKENS.FRAME_OUTER_LINE
	sb.set_border_width_all(1)
	sb.set_corner_radius_all(int(TOKENS.BUTTON_RADIUS))
	sb.content_margin_left = TOKENS.BUTTON_PAD_H
	sb.content_margin_right = TOKENS.BUTTON_PAD_H
	sb.content_margin_top = TOKENS.BUTTON_PAD_V
	sb.content_margin_bottom = TOKENS.BUTTON_PAD_V
	match state:
		"hover":
			sb.bg_color = TOKENS.BG_BUTTON_HOVER
			sb.border_color = TOKENS.ACCENT
		"pressed":
			sb.bg_color = TOKENS.ROW_SELECTED
			sb.border_color = TOKENS.ACCENT
		"disabled":
			sb.bg_color = TOKENS.BG_BUTTON_DISABLED
			sb.border_color = TOKENS.BUTTON_BORDER_DISABLED
		"focus":
			sb.bg_color = Color(0.0, 0.0, 0.0, 0.0)
			sb.border_color = TOKENS.ACCENT_SOFT
	_boxes[key] = sb
	return sb


## Zeilen-Stylebox je Zustand (cached): normal = nur Trennlinie +
## Innenabstand (Flaeche kommt aus dem Fenster-Grundpanel), hover =
## Hover-Ton + helle Trennlinie, selected = Auswahl-Flaeche + linke
## Akzentleiste + untere Akzentkante.
static func row_style(kind: String) -> StyleBoxFlat:
	var key := "row:" + kind
	if _boxes.has(key):
		return _boxes[key]
	var sb := StyleBoxFlat.new()
	sb.bg_color = Color(0.0, 0.0, 0.0, 0.0)
	sb.border_color = TOKENS.ROW_LINE
	sb.border_width_bottom = int(TOKENS.ROW_SEP_W)
	sb.content_margin_left = TOKENS.ROW_PAD_H
	sb.content_margin_right = TOKENS.ROW_PAD_H
	sb.content_margin_top = TOKENS.ROW_PAD_V
	sb.content_margin_bottom = TOKENS.ROW_PAD_V
	match kind:
		"hover":
			sb.bg_color = TOKENS.ROW_HOVER
			sb.border_color = TOKENS.ROW_LINE_PEAK
		"selected":
			sb.bg_color = TOKENS.ROW_SELECTED
			sb.border_color = TOKENS.ACCENT
			sb.border_width_left = int(TOKENS.ROW_ACCENT_W)
	_boxes[key] = sb
	return sb


## Grundflaeche fuer Panel-Knoten (dunkel + feine Aussenkante).
static func panel_style() -> StyleBoxFlat:
	if _boxes.has("panel"):
		return _boxes["panel"]
	var sb := StyleBoxFlat.new()
	sb.bg_color = TOKENS.BG_CONTENT
	sb.border_color = TOKENS.FRAME_OUTER_LINE
	sb.set_border_width_all(1)
	sb.set_corner_radius_all(int(TOKENS.FRAME_RADIUS))
	_boxes["panel"] = sb
	return sb


## Popup-Grundflaeche (Kontextmenue) — dunkle Flaeche wie das Titelband.
static func popup_style() -> StyleBoxFlat:
	if _boxes.has("popup"):
		return _boxes["popup"]
	var sb := StyleBoxFlat.new()
	sb.bg_color = TOKENS.BG_TITLE
	sb.border_color = TOKENS.FRAME_OUTER_LINE
	sb.set_border_width_all(1)
	sb.set_corner_radius_all(int(TOKENS.BUTTON_RADIUS))
	sb.content_margin_top = 4.0
	sb.content_margin_bottom = 4.0
	_boxes["popup"] = sb
	return sb


## Verdrahtet die Token-Optik auf ein PopupMenu (Godot 4: Popups erben
## das Theme des Eltern-Controls NICHT — daher explizite Overrides;
## unbekannte Override-Namen sind in 4.8 gefahrlose No-ops).
static func style_popup(popup: PopupMenu) -> void:
	popup.add_theme_stylebox_override("panel", popup_style())
	popup.add_theme_color_override("font_color", TOKENS.TEXT_PRIMARY)
	popup.add_theme_color_override("font_hover_color", TOKENS.ACCENT_SOFT)
	popup.add_theme_color_override("font_disabled_color", TOKENS.TEXT_DISABLED)