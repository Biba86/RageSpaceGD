extends RefCounted
## Prozeduraler Fenster-Rahmen des Uebersichts-Panels (Prompt 6.11 Follow-
## up, v0.1.6.11) — StyleBoxFlat-Ersatz fuer den PNG-Frame
## (overview_frame.png): dessen STRETCH_SCALE-Art verzerrte beim
## Resize/Drag. Baut Haupt-Panel + festes 44-px-Titelband (skaliert NICHT
## mit der Panel-Hoehe) + OVERVIEW-Label + vier Eckwinkel-Akzente.
## Aufgerufen aus overview_panel.gd::_build_frame, solange dort
## USE_FRAME_ASSET=false; der Asset-Lade-Zweig bleibt fuer den kuenftigen
## SVG-Nachfolger erhalten.
##
## Farbschema: aus overview_frame.png gesampelt (hardcoded, bis der
## SVG-Nachfolger liefert). Muster: locales.gd / procedural_structures.gd
## (RefCounted + static funcs per preload, kein `class_name`).

const LOCALES := preload("res://scripts/locales.gd")

## Farbschema (gesampelt aus overview_frame.png).
const CONTENT_FILL := Color(0.047, 0.114, 0.173, 0.92) ## ~#0c1d2c
const BAND_FILL := Color(0.071, 0.176, 0.259, 0.95) ## ~#122d42
const EDGE := Color(0.153, 0.435, 0.608) ## ~#276f9b (Rahmenkanten)
const CORNER_ACCENT := Color(0.498, 0.831, 1.0) ## ~#7fd4ff (Eckwinkel)
## Geometrie: Bandhoehe fest, Eckwinkel = zwei 2 px dicke, 14 px Arme.
const BAND_H := 44.0
const CORNER_ARM := 14.0
const CORNER_THICK := 2.0
const FRAME_RADIUS := 4.0
const LABEL_PADDING := 14.0


## Baut den prozeduralen Rahmen als Kinder von panel_box (Reihenfolge =
## Z-Reihenfolge: Haupt-Panel, Titelband, Eckwinkel) und gibt das
## Haupt-Panel zurueck (Full-Rect, mouse_filter IGNORE).
static func build(panel_box: Control) -> Control:
	var frame := Panel.new()
	var sb := StyleBoxFlat.new()
	sb.bg_color = CONTENT_FILL
	sb.border_color = EDGE
	sb.set_border_width_all(2)
	sb.set_corner_radius_all(int(FRAME_RADIUS))
	frame.add_theme_stylebox_override("panel", sb)
	frame.mouse_filter = Control.MOUSE_FILTER_IGNORE
	panel_box.add_child(frame)
	frame.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	_build_title_band(panel_box)
	_build_corner_accents(panel_box)
	return frame


## Titelband: fest 44 px hoch (oben, volle Breite), EIGENES Kind von
## panel_box (nicht im Content) — die Chrome legt ihre Drag-Leiste darueber
## (MOUSE_FILTER_STOP), das Band selbst ignoriert die Maus. Untere Kante
## 1 px #276f9b; OVERVIEW-Label links (~14 px Padding, vertikal zentriert).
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


## Vier L-Formen (je zwei 2 px dicke, ~14 px lange Panels, #7fd4ff) an den
## Aussenecken; Eck-Anker-Presets => folgen dem Panel-Resize automatisch.
static func _build_corner_accents(panel_box: Control) -> void:
	_corner_bar(panel_box, Control.PRESET_TOP_LEFT, 0.0, 0.0, CORNER_ARM, CORNER_THICK)
	_corner_bar(panel_box, Control.PRESET_TOP_LEFT, 0.0, 0.0, CORNER_THICK, CORNER_ARM)
	_corner_bar(panel_box, Control.PRESET_TOP_RIGHT, -CORNER_ARM, 0.0, 0.0, CORNER_THICK)
	_corner_bar(panel_box, Control.PRESET_TOP_RIGHT, -CORNER_THICK, 0.0, 0.0, CORNER_ARM)
	_corner_bar(panel_box, Control.PRESET_BOTTOM_LEFT, 0.0, -CORNER_THICK, CORNER_ARM, 0.0)
	_corner_bar(panel_box, Control.PRESET_BOTTOM_LEFT, 0.0, -CORNER_ARM, CORNER_THICK, 0.0)
	_corner_bar(panel_box, Control.PRESET_BOTTOM_RIGHT, -CORNER_ARM, -CORNER_THICK, 0.0, 0.0)
	_corner_bar(panel_box, Control.PRESET_BOTTOM_RIGHT, -CORNER_THICK, -CORNER_ARM, 0.0, 0.0)


## Ein Arm eines Eckwinkels: Panel mit fester Fuellung, per Anker-Preset +
## Offsets an der Ecke verankert (add_child VOR dem Setzen der Offsets).
static func _corner_bar(panel_box: Control, preset: int, left: float, top: float, right: float, bottom: float) -> void:
	var bar := Panel.new()
	var sb := StyleBoxFlat.new()
	sb.bg_color = CORNER_ACCENT
	bar.add_theme_stylebox_override("panel", sb)
	bar.mouse_filter = Control.MOUSE_FILTER_IGNORE
	panel_box.add_child(bar)
	bar.set_anchors_and_offsets_preset(preset)
	bar.offset_left = left
	bar.offset_top = top
	bar.offset_right = right
	bar.offset_bottom = bottom