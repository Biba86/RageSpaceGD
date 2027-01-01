extends RefCounted
## Fenster-Rahmen als 9-Slice-Textur (UI-Design-Grundlage Schritt 5,
## v0.1.6.83): ersetzt den prozeduralen StyleBox-Stack (Glow-Lagen,
## Sheen-Ringe, Innenkanten, Eck-Akzente, Titelband-Panel) durch die
## SVG-Assets `overview_frame_skin.svg` (640x700: Eck-Panzerung, Halo,
## Titelband, flache Body-Fuellung, Bevel-Sheen-Ring) +
## `overview_frame_edge_lights.svg` (120x4, oben/unten).
## 9-Slice-Geometrie: NinePatch-Margen 112 px => Panzerung/Band-Enden/
## Halo bleiben in den Fix-Zellen; nur die flache Mittelzone
## (112..528 x 112..588) wird beim Resize gestreckt. Der Minimiert-
## Zustand nutzt denselben Skin mit Region (48,48,544,54) (Frame-Basis +
## Band = 54 px), nur horizontal gestreckt (Hoehe == Region-Hoehe).
##
## Layer (Reihenfolge = Z-Ordnung): frame_skin, frame_min (initial
## versteckt), frame_ramp (Fortsetzung der Band-Trenner-Rampe),
## 2x Kanten-Hellpunkte. Alle Layer mouse_filter IGNORE; die Layer-
## Namen sind Selbsttest-Vertrag (window_chrome_selftest.gd Szenario 13).
## Muster: locales.gd / tooltip_style.gd (RefCounted + static funcs per
## preload, kein `class_name`). Aufgerufen aus window_chrome.gd.

const TOKENS := preload("res://scripts/ui_tokens.gd")

## SVG-Body-Versatz (Body-Rect startet bei (48,48) auf der 640x700-Flaeche):
## frame_skin ragt so weit ausserhalb der Fenster-Rect, dass Halo/Corner-
## Bloom (Bleed) vollstaendig sichtbar bleiben.
const BLEED := 48.0


## Aufbau: haengt die Rahmen-Layer als Kinder von panel_box ein.
## set_minimized: Skin <-> Band-Zeile tauschen; Rampe + Hellpunkte nur im
## Normalzustand sichtbar (clip_contents ist ueberall aus => ohne
## explizites Verstecken ragten sie ueber die 54-px-Zeile hinaus).
static func build(panel_box: Control) -> void:
	_build_skin(panel_box)
	_build_min_skin(panel_box)
	_build_band_ramp(panel_box)
	_build_edge_lights(panel_box)


## Normalzustand: voller Skin, 48 px ausserhalb der Fenster-Rect,
## NinePatch-Margen 112 (Panzerung + Band-Enden bleiben fix).
static func _build_skin(panel_box: Control) -> void:
	var skin := _make_ninepatch("frame_skin", TOKENS.FRAME_TEXTURE)
	if skin == null:
		return
	skin.region_rect = TOKENS.FRAME_REGION
	skin.patch_margin_left = TOKENS.FRAME_NINEPATCH_MARGIN
	skin.patch_margin_right = TOKENS.FRAME_NINEPATCH_MARGIN
	skin.patch_margin_top = TOKENS.FRAME_NINEPATCH_MARGIN
	skin.patch_margin_bottom = TOKENS.FRAME_NINEPATCH_MARGIN
	panel_box.add_child(skin)
	skin.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	skin.offset_left = -BLEED
	skin.offset_top = -BLEED
	skin.offset_right = BLEED
	skin.offset_bottom = BLEED


## Minimiert-Zustand: 54-px-Band-Zeile aus derselben Textur (Region
## (48,48,544,54): Frame-Basis + Titelband). Margin 64 (Panzerung) nur
## horizontal — Hoehe == Region-Hoehe => Vertikal identitaet. Initial
## versteckt (build() laeuft im Normalzustand).
static func _build_min_skin(panel_box: Control) -> void:
	var min_skin := _make_ninepatch("frame_min", TOKENS.FRAME_TEXTURE)
	if min_skin == null:
		return
	min_skin.region_rect = TOKENS.MIN_REGION
	min_skin.patch_margin_left = TOKENS.MIN_NINEPATCH_MARGIN
	min_skin.patch_margin_right = TOKENS.MIN_NINEPATCH_MARGIN
	panel_box.add_child(min_skin)
	min_skin.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	min_skin.visible = false


## Rampe unter dem Band-Trenner: setzt die SVG-Linien (y102/104 =>
## Fenster-y 54..58) fort. Limitiert auf das Mittelsegment x64..W-64 —
## die Eck-Panzerungs-Arme (64 px breit, bis Fenster-y 64) bleiben frei.
static func _build_band_ramp(panel_box: Control) -> void:
	var ramp := Control.new()
	ramp.name = "frame_ramp"
	ramp.mouse_filter = Control.MOUSE_FILTER_IGNORE
	panel_box.add_child(ramp)
	ramp.set_anchors_and_offsets_preset(Control.PRESET_TOP_WIDE)
	ramp.offset_left = float(TOKENS.MIN_NINEPATCH_MARGIN)
	ramp.offset_right = -float(TOKENS.MIN_NINEPATCH_MARGIN)
	ramp.offset_top = TOKENS.BAND_TOP + TOKENS.BAND_H
	ramp.offset_bottom = TOKENS.BAND_TOP + TOKENS.BAND_H + 4.0
	ramp.draw.connect(_draw_band_ramp.bind(ramp))


static func _draw_band_ramp(ramp: Control) -> void:
	var s := ramp.size
	ramp.draw_rect(Rect2(0.0, 0.0, s.x, 2.0), TOKENS.BAND_RAMP_TOP)
	ramp.draw_rect(Rect2(0.0, 2.0, s.x, 2.0), TOKENS.BAND_RAMP_BOTTOM)


## Kanten-Hellpunkte (120x4): oben + unten, horizontal zentriert, ~4 px
## ausserhalb der Fenster-Kante. Punkt-Anker (0.5/0.0 bzw. 0.5/1.0) +
## Offsets => folgen jeder Groessenderung ohne Layout-Code.
static func _build_edge_lights(panel_box: Control) -> void:
	var tex: Texture2D = _load(TOKENS.EDGE_LIGHTS_TEXTURE)
	if tex == null:
		return
	for top_side in [true, false]:
		var light := TextureRect.new()
		light.name = "frame_edge_light_top" if top_side else "frame_edge_light_bottom"
		light.texture = tex
		light.mouse_filter = Control.MOUSE_FILTER_IGNORE
		panel_box.add_child(light)
		light.anchor_left = 0.5
		light.anchor_right = 0.5
		light.anchor_top = 0.0 if top_side else 1.0
		light.anchor_bottom = 0.0 if top_side else 1.0
		light.offset_left = -float(tex.get_width()) * 0.5
		light.offset_right = float(tex.get_width()) * 0.5
		if top_side:
			light.offset_top = -4.0
			light.offset_bottom = 0.0
		else:
			light.offset_top = 0.0
			light.offset_bottom = 4.0
## Minimiert-Umschaltung (Chrome: _toggle_minimize): Skin <-> Band-Zeile;
## Rampe + Hellpunkte nur im Normalzustand sichtbar.
static func set_minimized(panel_box: Control, minimized: bool) -> void:
	var skin := panel_box.get_node_or_null("frame_skin") as Control
	if skin != null:
		skin.visible = not minimized
	var min_skin := panel_box.get_node_or_null("frame_min") as Control
	if min_skin != null:
		min_skin.visible = minimized
	for aux_name in ["frame_ramp", "frame_edge_light_top", "frame_edge_light_bottom"]:
		var aux := panel_box.get_node_or_null(aux_name) as Control
		if aux != null:
			aux.visible = not minimized


## NinePatchRect mit geladener Textur (Name + mouse_filter IGNORE);
## null bei fehlendem Import (siehe _load) — der Rahmen faellt dann
## unsichtbar aus, der Rest der UI bleibt funktionsfaehig.
static func _make_ninepatch(layer_name: String, texture_path: String) -> NinePatchRect:
	var tex: Texture2D = _load(texture_path)
	if tex == null:
		return null
	var patch := NinePatchRect.new()
	patch.name = layer_name
	patch.mouse_filter = Control.MOUSE_FILTER_IGNORE
	patch.texture = tex
	patch.draw_center = true
	return patch


## ResourceLoader mit Diagnose (6.6e-Muster): die SVGs muessen einmal per
## `godot --headless --path godot --import` importiert worden sein.
static func _load(path: String) -> Texture2D:
	var tex: Texture2D = ResourceLoader.load(path)
	if tex == null:
		push_warning("RageSpace: Textur-Import fehlt (%s) — `godot --headless --path godot --import` ausfuehren." % path)
	return tex