extends Control
## Generische Fenster-Chrome (UI-Design-Grundlage Schritt 2, v0.1.6.79) —
## wiederverwendbare Komponente fuer Ingame-Fenster (erster Konsument:
## overview_panel.gd, naechster Kandidat: fitting_window.gd): prozeduraler
## Rahmen (game_frame_builder.gd), 44-px-Titelband mit Titel-Label + den drei
## Referenz-Fenster-Buttons Pin | Minimize | Close (Submodul title_bar.gd;
## Minimize klappt das Fenster auf das Titelband zusammen — v0.1.6.77-Verhalten),
## Drag-Leiste, acht Resize-Hitbereiche an Kanten + Ecken (Submodul
## window_resize_handles.gd; Griff unten rechts = sichtbare Orientierung),
## Content-Container, Default-Platzierung (rechts 1 % / oben 10 %), Pin-Fix-
## State (Viewport-%, session-weit) und Fokus/Z-Reihenfolge (bring_to_front).
##
## Nutzung: new() -> add_child() -> setup(title, width, height); der Konsument
## fuellt `content` und verbindet `close_requested`. Drag/Resize-Motion laeuft
## in _input() (Node-Ebene); Drag wird gegen den Viewport geclampt und rastet
## am rechten Rand ein (EDGE_SNAP_PX); Resize haelt die gegenueberliegende
## Kante/Ecke fest (MIN- + Viewport-Clamps; feste MAX-Obergrenze entfiel v0.1.6.85). Selbst-Test: window_chrome_selftest.gd.
## Kein `class_name` (headless-freundlich, Muster wie overview_panel.gd).

signal close_requested
signal pin_toggled(pinned: bool)
## v0.1.6.87 (UI-Fahrplan Schritt 4a): feuert, wenn der persistierbare
## Layout-Zustand wechselt — Pin-Toggle (nach pin_toggled) und Drag/Resize-
## Ende (LEFT-Release in _input(), das einen Drag/Resize beendet). Der
## Konsument (overview_panel) captured + speichert write-through
## (ui_layout_config.gd); Minimize feuert NICHT (wird nicht persistiert).
signal layout_changed

const TOKENS := preload("res://scripts/ui_tokens.gd")
const GAME_FRAME := preload("res://scripts/game_frame_builder.gd")
const UI_THEME := preload("res://scripts/ui_theme_builder.gd")
## Titelband-Submodul: Label + die drei Referenz-Fenster-Buttons
## Pin | Minimize | Close (Platzierung + Glyphen; Zustand owns die Chrome).
const TITLE_BAR := preload("res://scripts/title_bar.gd")
## Resize-Hitbereich-Submodul (v0.1.6.79): acht Kanten-/Ecken-Flaechen + Cursors; Geometrie owns die Chrome.
const RESIZE_HANDLES := preload("res://scripts/window_resize_handles.gd")

const BAND_H := TOKENS.BAND_H
const BASE_H := 640.0
const GRIP_SIZE := 16.0
## v0.1.6.16 (6.6d): Min-Breite 200 (proportionale Spalten skalieren bis dahin).
const MIN_SIZE := Vector2(200.0, 300.0)
## v0.1.6.85: als feste Obergrenze entfallen (der Viewport begrenzt jetzt,
## siehe _max_size()) — MAX_SIZE bleibt nur Fallback bei degeneriertem Viewport.
const MAX_SIZE := Vector2(900.0, 800.0)
## Default-Platzierung (6.11 Pkt. 5): Rechter Rand 1 % vom Viewport-Rand,
## Oberkante 10 % unten; Startgroesse aus setup()-Args. 1920x1080 =>
## (1141, 108) bei 760x640.
const DEFAULT_RIGHT_MARGIN_FRAC := 0.01
const DEFAULT_TOP_FRAC := 0.10
## v0.1.6.24 (Bugliste 3): Rechts-Snap-Abstand — Drag rastet am rechten Rand
## ein und haelt genau diesen Abstand (nicht buendig, nicht ueber den Rand).
const EDGE_SNAP_PX := 10.0
## Content-Container (MarginContainer mit globalem Theme + Token-Margen); der
## Konsument fuellt ihn — die Chrome owns Geometrie/Theme, nicht die Widgets.
var content: MarginContainer = null
var _title_bar = null
var _strip: Control
var _resize_handles
var _grip: Panel
## Live-Fenster-Groesse (unten MIN_SIZE, oben die Viewport-Obergrenze — v0.1.6.85).
var _panel_w := 500.0
var _panel_h := BASE_H
## Anker-Zustand: CENTER bis zum ersten Drag, danach TOP_LEFT (frei platziert).
var _floating := false
var _pinned := false
## Minimize (Referenz-Set v0.1.6.77): auf das Titelband zusammengeklappt;
## _restore_h = Hoehe vor dem Collapse (Restore stellt sie wieder her).
var _minimized := false
var _restore_h := BASE_H
var _dragging := false
var _resizing := false
var _resize_dir := 0
var _resize_start_mouse := Vector2.ZERO
var _resize_start_rect := Rect2()
## Startgroesse der Default-Platzierung (setup()-Args).
var _default_w := 500.0
var _default_h := BASE_H
## Fix-State (Pin): {x,y,w,h} als Viewport-Prozent (0..1); leer = kein Fix.
var _fixed_state: Dictionary = {}
## Manuelle Geometrie (Drag/Resize/Unpin): pixel-stabil; stirbt beim Oeffnen.
var _manual := false


## Einmalige Verdrahtung durch den Konsument: baut Rahmen, Content-Container,
## Strip, Resize-Submodul, Titelband-Submodul (Label + Buttons) und clampet die
## Startgroesse. Reihenfolge: Strip VOR Handles VOR Titelband => die Buttons
## liegen ueber allen Hitflaechen (Klick geht nie unter); das Label ist IGNORE
## und laesst Drag-Klicks durch zur Leiste.
func setup(title: String, width: float, height: float) -> void:
	_default_w = width
	_default_h = height
	# Viewport-Resize: Default + Fix-State folgen proportional (Viewport-%).
	if not get_viewport().size_changed.is_connected(_on_viewport_resized):
		get_viewport().size_changed.connect(_on_viewport_resized)
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	set_anchors_and_offsets_preset(Control.PRESET_CENTER)
	GAME_FRAME.build(self)
	_build_content()
	_build_strip()
	_build_resize_handles()
	_build_title_bar(title)
	set_panel_size(width, height)


## Setzt den Titel-Text (Konsument reicht LOCALES.t(...) — Chrome bleibt locale-frei).
func set_title(text: String) -> void:
	if _title_bar != null:
		_title_bar.set_title(text)


## Fokus/Z-Reihenfolge: hebt das Fenster in der HUD-Ebene nach vorn — laeuft
## die Host-Kette ueber Passthrough-(IGNORE)-Controls nach oben (Uebersichts-
## Panel-Wurzel); CanvasLayer-Kinder heben sich selbst.
func bring_to_front() -> void:
	var node: Control = self
	var parent: Node = node.get_parent()
	while parent is Control and (parent as Control).mouse_filter == Control.MOUSE_FILTER_IGNORE:
		node = parent as Control
		parent = node.get_parent()
	node.move_to_front()

# ---------------------------------------------------------------------------
# Geometrie: Groesse, Clamp, Anker-Switch, Kinder-Layout
# ---------------------------------------------------------------------------

## Setzt die Fenster-Groesse (geclamped) und layoutet Box + Chrome-Kinder neu.
func set_panel_size(width: float, height: float) -> void:
	var max_sz := _max_size()
	_panel_w = clampf(width, MIN_SIZE.x, max_sz.x)
	_panel_h = clampf(height, MIN_SIZE.y, max_sz.y)
	if _minimized:
		# Zusammengeklappt: die Hoehe bleibt band-gebunden (der MIN_SIZE-
		# Clamp greift erst beim Restore wieder).
		_panel_h = BAND_H
	_apply_panel_box()
	_apply_child_layout()
	_sync_fixed_state_if_pinned()


func _apply_panel_box() -> void:
	if _floating:
		# v0.1.6.23: Floating-Offsets relativ zum TOP_LEFT-Anker (right = x + Breite).
		var ox := offset_left
		var oy := offset_top
		offset_right = ox + _panel_w
		offset_bottom = oy + _panel_h
	else:
		offset_left = -_panel_w * 0.5
		offset_top = -_panel_h * 0.5
		offset_right = _panel_w * 0.5
		offset_bottom = _panel_h * 0.5


## Erster Drag: Anker CENTER -> TOP_LEFT (globalRect bleibt); danach frei.
func _float_panel_box() -> void:
	if _floating:
		return
	var global_rect := get_global_rect()
	set_anchors_and_offsets_preset(Control.PRESET_TOP_LEFT)
	global_position = global_rect.position
	_floating = true


# ---------------------------------------------------------------------------
# Platzierung beim Oeffnen (Prompt 6.11 Pkt. 5): Default-Formel + Pin-Fix-State
# ---------------------------------------------------------------------------

## Viewport-Groesse in px (Wurzel-Viewport; ZERO bei degeneriertem Zustand).
func _viewport_size() -> Vector2:
	var vp := get_viewport()
	if vp == null:
		return Vector2.ZERO
	return vp.get_visible_rect().size


## Viewport-Obergrenze (v0.1.6.85): die feste MAX_SIZE-Obergrenze entfaellt —
## begrenzt wird jetzt vom Viewport. Kleinst-Viewport-Regel: liegt ein
## Achsmaß unter MIN_SIZE, gewinnt MIN_SIZE (clampf bleibt definiert, min <=
## max; das Fenster darf dann ueber den Viewport hinausragen — Headless 64x64).
## Degenerierter Viewport (<= 0): Fallback MAX_SIZE.
func _max_size() -> Vector2:
	var vp := _viewport_size()
	if vp.x <= 0.0 or vp.y <= 0.0:
		return MAX_SIZE
	return Vector2(maxf(vp.x, MIN_SIZE.x), maxf(vp.y, MIN_SIZE.y))


## Default-Formel (pur, testbar): 1 % rechter Rand, 10 % oben, Startgroesse.
func _default_rect_for(vp: Vector2) -> Rect2:
	var x := vp.x - _default_w - DEFAULT_RIGHT_MARGIN_FRAC * vp.x
	return Rect2(x, DEFAULT_TOP_FRAC * vp.y, _default_w, _default_h)


## Fix-State (Viewport-%) -> Pixel-Rekt (gerundet: Groesse round-tript exakt).
func _fixed_rect_for(vp: Vector2) -> Rect2:
	var f: Dictionary = _fixed_state
	var pos := Vector2(round(float(f.get("x", 0.0)) * vp.x), round(float(f.get("y", 0.0)) * vp.y))
	var size := Vector2(round(float(f.get("w", 0.0)) * vp.x), round(float(f.get("h", 0.0)) * vp.y))
	return Rect2(pos, size)


## Pixel-Rekt -> Fix-State (Viewport-%); leeres Dictionary bei degeneriertem Viewport.
func _rect_to_fixed(rect: Rect2, vp: Vector2) -> Dictionary:
	if vp.x <= 0.0 or vp.y <= 0.0:
		return {}
	return {"x": rect.position.x / vp.x, "y": rect.position.y / vp.y, "w": rect.size.x / vp.x, "h": rect.size.y / vp.y}


## Aktuelle Geometrie als Rekt: Floating => Offsets (autoritativ), sonst global.
func _current_rect() -> Rect2:
	if _floating:
		return Rect2(Vector2(offset_left, offset_top), Vector2(_panel_w, _panel_h))
	return Rect2(global_position, Vector2(_panel_w, _panel_h))


## Platzierung beim Oeffnen (open_window): Pin => Fix-State, sonst Default-Formel; manuelle Geometrie endet.
func apply_open_geometry() -> void:
	_manual = false
	var vp := _viewport_size()
	if vp.x <= 0.0 or vp.y <= 0.0:
		return
	if _pinned and not _fixed_state.is_empty():
		_place_rect(_fixed_rect_for(vp))
	else:
		_place_rect(_default_rect_for(vp))


## Setzt die Box auf das Rekt: Anker TOP_LEFT + Groesse via set_panel_size (Clamp; Pin => Fix-State).
func _place_rect(rect: Rect2) -> void:
	if not _floating:
		set_anchors_and_offsets_preset(Control.PRESET_TOP_LEFT)
		_floating = true
	offset_left = rect.position.x
	offset_top = rect.position.y
	set_panel_size(rect.size.x, rect.size.y)

## v0.1.6.24 (Bugliste 2+3): Drag-Ziel gegen den Viewport clampen (Fenster bleibt sichtbar)
## und am rechten Rand einrasten: rechte Kante innerhalb EDGE_SNAP_PX => Abstand exakt gesetzt.
func _move_panel_box_clamped(target: Vector2) -> void:
	var vp := _viewport_size()
	if vp.x <= 0.0 or vp.y <= 0.0:
		global_position = target
		return
	target.x = clampf(target.x, 0.0, maxf(0.0, vp.x - _panel_w))
	target.y = clampf(target.y, 0.0, maxf(0.0, vp.y - _panel_h))
	var right_gap := vp.x - (target.x + _panel_w)
	if right_gap >= 0.0 and right_gap <= EDGE_SNAP_PX:
		target.x = vp.x - _panel_w - EDGE_SNAP_PX
	global_position = target


## v0.1.6.24 (Bug 2): Resize-Ziel gegen die Viewport-Grenzen (pure Funktion — headless deterministisch testbar).
func _clamp_resize_target(target: Vector2, pos: Vector2, vp: Vector2) -> Vector2:
	if vp.x > 0.0 and vp.y > 0.0:
		target.x = floorf(minf(target.x, vp.x - pos.x))
		target.y = floorf(minf(target.y, vp.y - pos.y))
	return target


## Bei Pin: programmatische Groessenderungen schreiben sich in den Fix-State zurueck (Fix == Ist).
func _sync_fixed_state_if_pinned() -> void:
	if not _pinned or _fixed_state.is_empty():
		return
	var synced := _rect_to_fixed(_current_rect(), _viewport_size())
	if not synced.is_empty():
		_fixed_state = synced


## Viewport-Resize: DEFAULT + PINNED (Viewport-%) wandern mit; MANUAL bleibt pixel-stabil.
func _on_viewport_resized() -> void:
	if not is_visible_in_tree() or _manual:
		return
	var vp := _viewport_size()
	if vp.x <= 0.0 or vp.y <= 0.0:
		return
	if _pinned and not _fixed_state.is_empty():
		_place_rect(_fixed_rect_for(vp))
	else:
		_place_rect(_default_rect_for(vp))


## Platziert Leiste, Titelband-Submodul und die acht Resize-Hitbereiche:
## festes 44-px-Band; Buttons/Handles via title_bar.layout/_resize_handles.layout.
func _apply_child_layout() -> void:
	_strip.position = Vector2.ZERO
	_strip.size = Vector2(_panel_w, BAND_H)
	_title_bar.layout(_panel_w)
	_resize_handles.layout(_panel_w, _panel_h)

# ---------------------------------------------------------------------------
# Aufbau: Content, Drag-Leiste, Resize-Hitbereiche, Titelband-Submodul
# ---------------------------------------------------------------------------

## Titelband-Submodul (title_bar.gd): Label + Fenster-Buttons Pin | Minimize |
## Close. Wird NACH dem Strip eingehaengt => Buttons zeichnen/empfangen ueber
## der Drag-Leiste; Zustand + Geometrie owns die Chrome (Pin/Minimize/Close).
func _build_title_bar(title: String) -> void:
	_title_bar = TITLE_BAR.new()
	add_child(_title_bar)
	_title_bar.setup(title)
	_title_bar.pin_pressed.connect(_toggle_pin)
	_title_bar.minimize_pressed.connect(_toggle_minimize)
	_title_bar.close_pressed.connect(_on_close_pressed)


## Content-Container: MarginContainer mit globalem Theme + Token-Margen (oben = Band + 8 px Puffer).
## Der Konsument fuellt ihn (Widgets); die Chrome owns nur Geometrie + Theme.
func _build_content() -> void:
	content = MarginContainer.new()
	content.theme = UI_THEME.build()
	add_child(content)
	content.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	# Godot 4: MarginContainerInsets laufen ueber Theme-Konstanten (wie controls_menu.gd).
	content.add_theme_constant_override("margin_left", int(TOKENS.CONTENT_MARGIN_SIDE))
	content.add_theme_constant_override("margin_top", int(TOKENS.CONTENT_MARGIN_TOP))
	content.add_theme_constant_override("margin_right", int(TOKENS.CONTENT_MARGIN_SIDE))
	content.add_theme_constant_override("margin_bottom", int(TOKENS.CONTENT_MARGIN_BOTTOM))


func _build_strip() -> void:
	_strip = Control.new()
	_strip.mouse_filter = Control.MOUSE_FILTER_STOP
	_strip.gui_input.connect(_on_strip_input)
	add_child(_strip)


## Acht Resize-Hitbereiche (v0.1.6.79): Submodul ZWISCHEN Strip und Titelband
## einhaengen (Buttons bleiben darueber => nie abgefangen). Hover-Toene owns
## das Submodul; nur der Press-Pfad des Griffs bleibt Chrome-Vertrag.
func _build_resize_handles() -> void:
	_resize_handles = RESIZE_HANDLES.new()
	add_child(_resize_handles)
	_resize_handles.setup()
	_resize_handles.resize_requested.connect(_begin_resize)
	_grip = _resize_handles.get_grip()
	_grip.gui_input.connect(_on_grip_input)

# ---------------------------------------------------------------------------
# Input: Drag (Leiste) + Resize (acht Richtungen); Motion/Release faengt _input()
# ---------------------------------------------------------------------------

func _on_strip_input(event: InputEvent) -> void:
	if _pinned:
		return
	var mb := event as InputEventMouseButton
	if mb != null and mb.button_index == MOUSE_BUTTON_LEFT and mb.pressed:
		bring_to_front()
		_float_panel_box()
		_dragging = true
		accept_event()


func _on_grip_input(event: InputEvent) -> void:
	var mb := event as InputEventMouseButton
	if mb != null and mb.button_index == MOUSE_BUTTON_LEFT and mb.pressed:
		_begin_resize(RESIZE_HANDLES.DIR_BOTTOM_RIGHT, _grip.get_global_mouse_position())
		accept_event()


## Resize-Start fuer eine der acht Richtungen (v0.1.6.79): Anker-Switch wie
## Drag + Startrect notieren; Pin/Minimize sperren (IGNORE bzw. ausgeblendet).
func _begin_resize(direction: int, start_mouse: Vector2) -> void:
	if _pinned or _minimized:
		return
	bring_to_front()
	_float_panel_box()
	_resize_dir = direction
	_resize_start_rect = _current_rect()
	_resize_start_mouse = start_mouse
	_resizing = true


## v0.1.6.79: Resize-Ziel fuer eine der acht Richtungen (pure Funktion): die
## gegenueberliegende Kante/Ecke bleibt fest; Clamps wirken pro Achse.
## v0.1.6.85: feste MAX_SIZE-Obergrenze entfaellt; der Viewport-Clamp wirkt
## pro Achse nur, wenn deren Viewportmaß >= MIN_SIZE ist (Kleinst-Viewport-
## Regel: darunter bleibt MIN_SIZE bestehen — das Fenster darf ueberstehen).
func _anchored_resize_rect(start_rect: Rect2, start_mouse: Vector2, mouse: Vector2, dir: int, vp: Vector2) -> Rect2:
	var delta := mouse - start_mouse
	var w := start_rect.size.x
	var h := start_rect.size.y
	if dir & RESIZE_HANDLES.DIR_LEFT:
		w -= delta.x
	elif dir & RESIZE_HANDLES.DIR_RIGHT:
		w += delta.x
	if dir & RESIZE_HANDLES.DIR_TOP:
		h -= delta.y
	elif dir & RESIZE_HANDLES.DIR_BOTTOM:
		h += delta.y
	w = maxf(w, MIN_SIZE.x)
	h = maxf(h, MIN_SIZE.y)
	# Viewport-Clamps pro Achse: fixe Kante bleibt fix, ruhende Achse unangetastet;
	# Kleinst-Viewport-Regel (v0.1.6.85): greift nur, wenn das Viewportmaß der
	# Achse >= MIN_SIZE ist — darunter bleibt MIN_SIZE bestehen (Fenster darf ueberstehen).
	if vp.x >= MIN_SIZE.x and (dir & RESIZE_HANDLES.DIR_RIGHT) != 0: w = minf(w, vp.x - start_rect.position.x)
	elif vp.x >= MIN_SIZE.x and (dir & RESIZE_HANDLES.DIR_LEFT) != 0: w = minf(w, start_rect.end.x)
	if vp.y >= MIN_SIZE.y and (dir & RESIZE_HANDLES.DIR_BOTTOM) != 0: h = minf(h, vp.y - start_rect.position.y)
	elif vp.y >= MIN_SIZE.y and (dir & RESIZE_HANDLES.DIR_TOP) != 0: h = minf(h, start_rect.end.y)
	# Position erst NACH allen Groessen-Clamps ableiten (fixe Kante = Anker).
	var x := start_rect.position.x
	var y := start_rect.position.y
	if dir & RESIZE_HANDLES.DIR_LEFT: x = start_rect.end.x - w
	if dir & RESIZE_HANDLES.DIR_TOP: y = start_rect.end.y - h
	return Rect2(x, y, w, h)


## Node-Ebenen-Fang: haelt Drag/Resize am Leben, wenn der Zeiger das Widget verlaesst.
func _input(event: InputEvent) -> void:
	if not is_visible_in_tree():
		_dragging = false
		_resizing = false
		return
	if _dragging:
		var drag_motion := event as InputEventMouseMotion
		if drag_motion != null:
			_move_panel_box_clamped(global_position + drag_motion.relative)
			_manual = true
			accept_event()
	elif _resizing and event is InputEventMouseMotion:
		var resize_motion := event as InputEventMouseMotion
		_place_rect(_anchored_resize_rect(_resize_start_rect, _resize_start_mouse, resize_motion.global_position, _resize_dir, _viewport_size()))
		_manual = true
		accept_event()
	var release := event as InputEventMouseButton
	if release != null and release.button_index == MOUSE_BUTTON_LEFT and not release.pressed:
		# v0.1.6.87 (UI-Fahrplan Schritt 4a): Drag/Resize-Ende => der
		# persistierbare Zustand kann wechseln; Flags VOR dem Löschen sichern.
		var was_active := _dragging or _resizing
		_dragging = false
		_resizing = false
		if was_active:
			layout_changed.emit()


func _toggle_pin() -> void:
	bring_to_front()
	_pinned = not _pinned
	if _pinned:
		# Pin an: Position + Groesse als Fix-State festhalten (Viewport-%).
		var captured := _rect_to_fixed(_current_rect(), _viewport_size())
		if not captured.is_empty():
			_fixed_state = captured
		_manual = false  # Gepinnt folgt Viewport-Resizes wieder (Fix-State).
	else:
		# Pin aus: Fix-State stirbt; ab der naechsten Oeffnung gilt die Default-Platzierung.
		_fixed_state = {}
		_manual = true
	_strip.mouse_filter = Control.MOUSE_FILTER_IGNORE if _pinned else Control.MOUSE_FILTER_STOP
	# Pin sperrt ab v0.1.6.79 ALLE acht Resize-Hitbereiche (Grip inbegriffen).
	_resize_handles.set_enabled(not _pinned)
	_title_bar.set_pinned(_pinned)
	pin_toggled.emit(_pinned)
	# v0.1.6.87 (UI-Fahrplan Schritt 4a): persistierbarer Zustand gewechselt.
	layout_changed.emit()


## Minimize (Referenz-Button 2/3, v0.1.6.77): klappt das Fenster auf das
## 44-px-Titelband zusammen (Content + Resize-Hitbereiche ausgeblendet,
## Leiste bleibt drag-faehig); der zweite Klick stellt die Hoehe wieder her.
## Pin/Resize/Clamp und der Fix-State bleiben unveraendert (bestehendes
## Fensterhalten).
func _toggle_minimize() -> void:
	if _minimized:
		_minimized = false
		content.visible = true
		_resize_handles.visible = true
		set_panel_size(_panel_w, _restore_h)
	else:
		_restore_h = _panel_h
		_minimized = true
		content.visible = false
		_resize_handles.visible = false
		_panel_h = BAND_H
		_apply_panel_box()
		_apply_child_layout()
	# v0.1.6.83: Skin <-> Minimiert-Band-Zeile (frame_skin/frame_min
	# sichtbar); Rampe + Hellpunkte nur im Normalzustand (sie ragten sonst
	# ueber die 54-px-Zeile hinaus — clip_contents ist ueberall aus).
	GAME_FRAME.set_minimized(self, _minimized)


## Close: setzt Drag/Resize zurueck und emittiert das Signal (Konsument entscheidet).
func _on_close_pressed() -> void:
	_dragging = false
	_resizing = false
	close_requested.emit()