extends RefCounted
## Prozeduraler Fenster-Rahmen des Uebersichts-Panels (Prompt 6.11
## Follow-up, v0.1.6.11; v0.1.6.22: ZIELENSENSOREN-Look; v0.1.6.76:
## Neubau nach `godot/assets/ui/overview_frame.webp`).
##
## 9-Slice-Pruefung (v0.1.6.76): das Referenz-WebP ist NICHT als
## NinePatch-Textur tauglich — Titeltext ("OVERVIEW"), Pin/Min/Close-
## Icons und das Zeilenraster sind ins Bild eingebrannt und wuerden
## beim Strecken der Mittelzone verzerren (Prompt-Auflage: keine
## verzerrten Ecken, kein Strecken des ganzen Bildes). Der Rahmen wird
## deshalb prozedural im Stil des Referenz-Bildes aufgebaut:
##
##   1. Aussenglow   — weicher Cyan-Halo ausserhalb der harten Kante
##   2. Body-Panel   — dunkle Flaeche + 2-px-Aussenkante (#296f9c)
##   3. Bevel-Sheen  — 6-px-halftransparentes Lichtband (#5796b7)
##   4. Innenkante   — 1 px hell (#79b7d4, Referenz y=103/104)
##   5. Eck-Akzente  — 45-Grad-Fase-Highlight + Eckwinkel-Aeste
##   6. Titelband    — fest 44 px (skaliert NICHT mit der Panel-Hoehe)
##
## Alle Farben/Geometrien stammen aus ui_tokens.gd (zentrale Tokens,
## Pixel-Abtastung des Referenz-Bildes). Muster: locales.gd /
## tooltip_style.gd (RefCounted + static funcs per preload, kein
## `class_name`). Aufgerufen aus overview_panel.gd::_build_frame.

const LOCALES := preload("res://scripts/locales.gd")
const TOKENS := preload("res://scripts/ui_tokens.gd")


## Baut den prozeduralen Rahmen als Kinder von panel_box (Reihenfolge =
## Z-Reihenfolge: Glow, Body, Sheen, Innenkante, Ecken, Titelband) und
## gibt das Body-Panel zurueck (Full-Rect, mouse_filter IGNORE).
static func build(panel_box: Control) -> Control:
	var glow := _layer(panel_box)
	var glow_sb := StyleBoxFlat.new()
	glow_sb.bg_color = Color(TOKENS.FRAME_GLOW, 0.04)
	glow_sb.border_color = Color(TOKENS.FRAME_GLOW, 0.07)
	glow_sb.set_border_width_all(int(TOKENS.GLOW_W))
	glow_sb.set_corner_radius_all(int(TOKENS.FRAME_RADIUS) + 3)
	glow.add_theme_stylebox_override("panel", glow_sb)
	glow.offset_left = -TOKENS.GLOW_W
	glow.offset_top = -TOKENS.GLOW_W
	glow.offset_right = TOKENS.GLOW_W
	glow.offset_bottom = TOKENS.GLOW_W
	var body := _layer(panel_box)
	var body_sb := StyleBoxFlat.new()
	body_sb.bg_color = TOKENS.BG_CONTENT
	body_sb.border_color = TOKENS.FRAME_OUTER_LINE
	body_sb.set_border_width_all(int(TOKENS.BORDER_OUTER_W))
	body_sb.set_corner_radius_all(int(TOKENS.FRAME_RADIUS))
	body.add_theme_stylebox_override("panel", body_sb)
	var sheen := _layer(panel_box)
	_inset(sheen, TOKENS.BORDER_OUTER_W)
	var sheen_sb := StyleBoxFlat.new()
	sheen_sb.bg_color = Color(0.0, 0.0, 0.0, 0.0)
	sheen_sb.border_color = Color(TOKENS.FRAME_SHEEN, 0.16)
	sheen_sb.set_border_width_all(int(TOKENS.BORDER_SHEEN_W))
	sheen_sb.set_corner_radius_all(int(TOKENS.FRAME_RADIUS))
	sheen.add_theme_stylebox_override("panel", sheen_sb)
	var inner := _layer(panel_box)
	_inset(inner, TOKENS.BORDER_OUTER_W + TOKENS.BORDER_SHEEN_W)
	var inner_sb := StyleBoxFlat.new()
	inner_sb.bg_color = Color(0.0, 0.0, 0.0, 0.0)
	inner_sb.border_color = Color(TOKENS.FRAME_INNER_LINE, 0.55)
	inner_sb.set_border_width_all(int(TOKENS.BORDER_INNER_W))
	inner_sb.set_corner_radius_all(int(TOKENS.FRAME_RADIUS))
	inner.add_theme_stylebox_override("panel", inner_sb)
	var corners := Control.new()
	corners.mouse_filter = Control.MOUSE_FILTER_IGNORE
	panel_box.add_child(corners)
	corners.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	corners.draw.connect(_draw_corner_accents.bind(corners))
	_build_title_band(panel_box)
	return body


## Full-Rect-Layer-Kind: add_child VOR den Offsets (Node-zuerst-Regel),
## mouse_filter IGNORE (der Rahmen faengt keinen Input).
static func _layer(panel_box: Control) -> Panel:
	var p := Panel.new()
	p.mouse_filter = Control.MOUSE_FILTER_IGNORE
	panel_box.add_child(p)
	p.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	return p


## Insets ein Full-Rect-Layer auf allen Seiten um `w` px.
static func _inset(layer: Control, w: float) -> void:
	layer.offset_left += w
	layer.offset_top += w
	layer.offset_right -= w
	layer.offset_bottom -= w


## Eck-Akzente nach Referenz: je Ecke eine 45-Grad-Fase (helles
## Highlight, Referenz-Diagonalscan i=42) + zwei Eckwinkel-Aeste
## (CORNER_EDGE) entlang beider Kanten hinter der Fase.
static func _draw_corner_accents(layer: Control) -> void:
	var s := layer.size
	var inset := TOKENS.BORDER_OUTER_W + TOKENS.BORDER_INNER_W + 2.0
	var arm_from := TOKENS.CORNER_CHAMFER + 4.0
	var arm_to := arm_from + TOKENS.CORNER_ARM
	for corner in [[0, 0], [1, 0], [0, 1], [1, 1]]:
		var sx: int = corner[0]
		var sy: int = corner[1]
		var ox := s.x if sx == 1 else 0.0
		var oy := s.y if sy == 1 else 0.0
		var dx := -1.0 if sx == 1 else 1.0
		var dy := -1.0 if sy == 1 else 1.0
		layer.draw_line(
			Vector2(ox + dx * TOKENS.CORNER_CHAMFER, oy),
			Vector2(ox, oy + dy * TOKENS.CORNER_CHAMFER),
			TOKENS.CHAMFER_HI, 2.0
		)
		layer.draw_line(
			Vector2(ox + dx * arm_from, oy + dy * inset),
			Vector2(ox + dx * arm_to, oy + dy * inset),
			TOKENS.CORNER_EDGE, 2.0
		)
		layer.draw_line(
			Vector2(ox + dx * inset, oy + dy * arm_from),
			Vector2(ox + dx * inset, oy + dy * arm_to),
			TOKENS.CORNER_EDGE, 2.0
		)


## Titelband: fest 44 px hoch (oben, volle Breite), EIGENES Kind von
## panel_box (nicht im Content) — die Chrome legt ihre Drag-Leiste
## darueber (MOUSE_FILTER_STOP), das Band selbst ignoriert die Maus.
## Flaeche BG_TITLE (Referenz TITEL-PROFIL), untere Kante 1 px dunkle
## Aussenkanten-Trennung; OVERVIEW-Label links (TEXT_TITLE, 14 px).
static func _build_title_band(panel_box: Control) -> void:
	var band := Panel.new()
	var sb := StyleBoxFlat.new()
	sb.bg_color = TOKENS.BG_TITLE
	sb.border_color = TOKENS.FRAME_OUTER_LINE
	sb.border_width_bottom = 1
	sb.corner_radius_top_left = int(TOKENS.FRAME_RADIUS)
	sb.corner_radius_top_right = int(TOKENS.FRAME_RADIUS)
	band.add_theme_stylebox_override("panel", sb)
	band.mouse_filter = Control.MOUSE_FILTER_IGNORE
	panel_box.add_child(band)
	band.set_anchors_and_offsets_preset(Control.PRESET_TOP_WIDE)
	band.offset_bottom = TOKENS.BAND_H
	var label := Label.new()
	label.text = LOCALES.t("overview.title")
	label.add_theme_font_size_override("font_size", TOKENS.FONT_SIZE)
	label.add_theme_color_override("font_color", TOKENS.TEXT_TITLE)
	label.horizontal_alignment = HORIZONTAL_ALIGNMENT_LEFT
	label.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	band.add_child(label)
	label.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	label.offset_left = TOKENS.LABEL_PADDING
	# Referenz-Abgleich: rechts Platz fuer Pin/Minimize/Close reservieren.
	label.offset_right = -TOKENS.TITLE_BUTTON_RESERVE

