extends RefCounted
## Fenster-Rahmen als 9-Slice-Textur (UI-Design-Grundlage Schritt 5,
## v0.1.6.84): Referenz-Skins als NinePatch. `overview_frame_skin.svg`
## (640x700: Eck-Panzerung, Glow-Halo, Titelband + Separator, flache
## Body-Fuellung) + `overview_frame_min.svg` (640x102: 48 px oberer Bleed
## + 54 px Band-Zeile fuer den Mini-Zustand). Die prozeduralen Zusatz-
## Layer `frame_ramp` + `frame_edge_light_top/bottom` entfallen — die
## neue Skin traegt Separator + Lichtkanten selbst (keine Doppel-Zeichnung).
## 9-Slice-Geometrie: die Frame-Box liegt im Canvas nicht zentriert
## (rechts 79 / unten 83 Rand vs. links 48 / oben 48) => asymmetrische
## Bleed-Offsets; Margen 112 (unten 116: Panzerung bis y585) halten
## Panzerung/Band-Enden in den Fix-Zellen, nur die flache Mittelzone
## (112..528 x 112..584, Alpha 229-231) wird beim Resize gestreckt.
##
## Layer (Reihenfolge = Z-Ordnung): frame_skin, frame_min (initial
## versteckt). Alle Layer mouse_filter IGNORE; die Layer-Namen sind
## Selbsttest-Vertrag (window_chrome_selftest.gd Szenario 13).
## Muster: locales.gd / tooltip_style.gd (RefCounted + static funcs per
## preload, kein `class_name`). Aufgerufen aus window_chrome.gd.

const TOKENS := preload("res://scripts/ui_tokens.gd")

## Aufbau: haengt die Rahmen-Layer als Kinder von panel_box ein.
## set_minimized: Skin <-> Band-Zeile tauschen.
static func build(panel_box: Control) -> void:
	_build_skin(panel_box)
	_build_min_skin(panel_box)


## Normalzustand: voller Skin mit asymmetrischem Bleed (links/oben 48,
## rechts 79, unten 83 = Textur-Hard-Box-Abstaende zu den Canvas-Raendern),
## NinePatch-Margen 112 (unten 116) => native Groesse 513x569 (Textur 1:1),
## nur die flache Mittelzone wird beim Resize gestreckt.
static func _build_skin(panel_box: Control) -> void:
	var skin := _make_ninepatch("frame_skin", TOKENS.FRAME_TEXTURE)
	if skin == null:
		return
	skin.region_rect = TOKENS.FRAME_REGION
	skin.patch_margin_left = TOKENS.FRAME_NINEPATCH_MARGIN
	skin.patch_margin_right = TOKENS.FRAME_NINEPATCH_MARGIN
	skin.patch_margin_top = TOKENS.FRAME_NINEPATCH_MARGIN
	skin.patch_margin_bottom = TOKENS.FRAME_PATCH_MARGIN_BOTTOM
	panel_box.add_child(skin)
	skin.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	skin.offset_left = -TOKENS.FRAME_BLEED_LEFT
	skin.offset_top = -TOKENS.FRAME_BLEED_TOP
	skin.offset_right = TOKENS.FRAME_BLEED_RIGHT
	skin.offset_bottom = TOKENS.FRAME_BLEED_BOTTOM


## Minimiert-Zustand: eigene Band-Textur (640x102), Region (0,48,640,54)
## => 54 px sichtbares Band vertikal 1:1 (Margin T/B = 0, Hoehen gleich);
## horizontal wie Skin (Margin 112, Bleed 48/79). Initial versteckt
## (build() laeuft im Normalzustand).
static func _build_min_skin(panel_box: Control) -> void:
	var min_skin := _make_ninepatch("frame_min", TOKENS.MIN_TEXTURE)
	if min_skin == null:
		return
	min_skin.region_rect = TOKENS.MIN_REGION
	min_skin.patch_margin_left = TOKENS.MIN_NINEPATCH_MARGIN
	min_skin.patch_margin_right = TOKENS.MIN_NINEPATCH_MARGIN
	panel_box.add_child(min_skin)
	min_skin.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	min_skin.offset_left = -TOKENS.FRAME_BLEED_LEFT
	min_skin.offset_right = TOKENS.FRAME_BLEED_RIGHT
	min_skin.visible = false


## Minimiert-Umschaltung (Chrome: _toggle_minimize): Skin <-> Band-Zeile.
static func set_minimized(panel_box: Control, minimized: bool) -> void:
	var skin := panel_box.get_node_or_null("frame_skin") as Control
	if skin != null:
		skin.visible = not minimized
	var min_skin := panel_box.get_node_or_null("frame_min") as Control
	if min_skin != null:
		min_skin.visible = minimized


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