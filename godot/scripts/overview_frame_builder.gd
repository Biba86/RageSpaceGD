extends RefCounted
## Prozeduraler Fenster-Rahmen des Uebersichts-Panels (Prompt 6.11 Follow-
## up, v0.1.6.11; v0.1.6.22: ZIELENSENSOREN-Look) — StyleBoxFlat-Rahmen
## im Stil des HUD-Sensors-Panels: dunkelblaue Fläche + feiner
## Akzentrand (1 px). Baut Haupt-Panel + festes 44-px-Titelband
## (skaliert NICHT mit der Panel-Hoehe) + OVERVIEW-Label.
## Aufgerufen aus overview_panel.gd::_build_frame (SVG-Asset verworfen).
##
## Farbschema: gespiegelt aus cockpit_hud.gd (PANEL_FILL/ACCENT), damit
## Uebersicht + Sensoren denselben Look tragen. Muster: locales.gd /
## procedural_structures.gd (RefCounted + static funcs per preload,
## kein `class_name`).

const LOCALES := preload("res://scripts/locales.gd")

## Farbschema (ZIELENSENSOREN-Look; Werte = cockpit_hud PANEL_FILL/ACCENT).
const CONTENT_FILL := Color(0.082, 0.325, 0.510, 0.58) ## #155382 @ 58 %
const BAND_FILL := Color(0.082, 0.325, 0.510, 0.78) ## Titelband, etwas dichter
const EDGE := Color(0.161, 0.773, 1.0) ## #29c5ff (1-px-Rahmen)
## Geometrie: Bandhoehe fest.
const BAND_H := 44.0
const FRAME_RADIUS := 4.0
const LABEL_PADDING := 14.0


## Baut den prozeduralen Rahmen als Kinder von panel_box (Reihenfolge =
## Z-Reihenfolge: Haupt-Panel, Titelband) und gibt das Haupt-Panel zurueck
## (Full-Rect, mouse_filter IGNORE).
static func build(panel_box: Control) -> Control:
	var frame := Panel.new()
	var sb := StyleBoxFlat.new()
	sb.bg_color = CONTENT_FILL
	sb.border_color = EDGE
	sb.set_border_width_all(1)
	sb.set_corner_radius_all(int(FRAME_RADIUS))
	frame.add_theme_stylebox_override("panel", sb)
	frame.mouse_filter = Control.MOUSE_FILTER_IGNORE
	panel_box.add_child(frame)
	frame.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	_build_title_band(panel_box)
	return frame


## Titelband: fest 44 px hoch (oben, volle Breite), EIGENES Kind von
## panel_box (nicht im Content) — die Chrome legt ihre Drag-Leiste darueber
## (MOUSE_FILTER_STOP), das Band selbst ignoriert die Maus. Untere Kante
## 1 px EDGE (#29c5ff); OVERVIEW-Label links (~14 px Padding, vertikal
## zentriert).
static func _build_title_band(panel_box: Control) -> void:
	var band := Panel.new()
	var sb := StyleBoxFlat.new()
	sb.bg_color = BAND_FILL
	sb.border_color = EDGE
	sb.border_width_bottom = 1
	sb.corner_radius_top_left = int(FRAME_RADIUS)
	sb.corner_radius_top_right = int(FRAME_RADIUS)
	band.add_theme_stylebox_override("panel", sb)
	band.mouse_filter = Control.MOUSE_FILTER_IGNORE
	panel_box.add_child(band)
	band.set_anchors_and_offsets_preset(Control.PRESET_TOP_WIDE)
	band.offset_bottom = BAND_H
	var label := Label.new()
	label.text = LOCALES.t("overview.title")
	label.add_theme_font_size_override("font_size", 14)
	label.horizontal_alignment = HORIZONTAL_ALIGNMENT_LEFT
	label.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	band.add_child(label)
	label.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	label.offset_left = LABEL_PADDING

