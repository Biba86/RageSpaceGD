extends Control
## Generische Fenster-Chrome (UI-Design-Grundlage Schritt 2, v0.1.6.78) —
## wiederverwendbare Komponente fuer Ingame-Fenster (erster Konsument:
## overview_panel.gd, naechster Kandidat: fitting_window.gd): prozeduraler
## Rahmen (game_frame_builder.gd), 44-px-Titelband mit Titel-Label + den drei
## Referenz-Fenster-Buttons Pin | Minimize | Close (Submodul title_bar.gd;
## Minimize klappt das Fenster auf das Titelband zusammen — v0.1.6.77-Verhalten),
## Drag-Leiste, Resize-Grip, Content-Container, Default-Platzierung (rechts
## 1 % / oben 10 %), Pin-Fix-State (Viewport-%, session-weit) und
## Fokus/Z-Reihenfolge (bring_to_front).
##
## Nutzung: new() -> add_child() -> setup(title, width, height); der Konsument
## fuellt `content` und verbindet `close_requested`. Drag/Resize-Motion laeuft
## in _input() (Node-Ebene); Drag wird gegen den Viewport geclampt und rastet
## am rechten Rand ein (EDGE_SNAP_PX). Selbst-Test: window_chrome_selftest.gd.
## Kein `class_name` (headless-freundlich, Muster wie overview_panel.gd).

signal close_requested
signal pin_toggled(pinned: bool)

const TOKENS := preload("res://scripts/ui_tokens.gd")
const GAME_FRAME := preload("res://scripts/game_frame_builder.gd")
const UI_THEME := preload("res://scripts/ui_theme_builder.gd")
## Titelband-Submodul: Label + die drei Referenz-Fenster-Buttons
## Pin | Minimize | Close (Platzierung + Glyphen; Zustand owns die Chrome).
const TITLE_BAR := preload("res://scripts/title_bar.gd")

const BAND_H := TOKENS.BAND_H
const BASE_H := 640.0
const GRIP_SIZE := 16.0
## v0.1.6.16 (6.6d): Min-Breite 200 (proportionale Spalten skalieren bis dahin).
const MIN_SIZE := Vector2(200.0, 300.0)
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
var _grip: Panel
## Live-Fenster-Groesse (auf MIN_SIZE/MAX_SIZE geclampt).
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
var _resize_start_mouse := Vector2.ZERO
var _resize_start_size := Vector2.ZERO
## Startgroesse der Default-Platzierung (setup()-Args).
var _default_w := 500.0
var _default_h := BASE_H
## Fix-State (Pin): {x,y,w,h} als Viewport-Prozent (0..1); leer = kein Fix.
var _fixed_state: Dictionary = {}
## Manuelle Geometrie (Drag/Resize/Unpin): pixel-stabil; stirbt beim Oeffnen.
var _manual := false


## Einmalige Verdrahtung durch den Konsument: baut Rahmen, Content-Container,
## Strip, Titelband-Submodul (Label + Buttons) und Grip und clampet die
## Startgroesse. Reihenfolge: Strip VOR Titelband => die Buttons liegen ueber
## der Drag-Leiste (der Klick geht nie unter; das Label ist IGNORE und laesst
## Drag-Klicks durch zur Leiste).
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
	_build_title_bar(title)
	_build_grip()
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
	_panel_w = clampf(width, MIN_SIZE.x, MAX_SIZE.x)
	_panel_h = clampf(height, MIN_SIZE.y, MAX_SIZE.y)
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


## Platziert Leiste, Titelband-Submodul und Grip: festes 44-px-Band, Buttons
## rechtsbuendig (Pin | Minimize | Close — Positionen liefert title_bar.layout).
func _apply_child_layout() -> void:
	_strip.position = Vector2.ZERO
	_strip.size = Vector2(_panel_w, BAND_H)
	_title_bar.layout(_panel_w)
	_grip.position = Vector2(_panel_w - GRIP_SIZE, _panel_h - GRIP_SIZE)
	_grip.size = Vector2(GRIP_SIZE, GRIP_SIZE)

# ---------------------------------------------------------------------------
# Aufbau: Content, Drag-Leiste, Titelband-Submodul, Resize-Grip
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


func _build_grip() -> void:
	_grip = Panel.new()
	_grip.mouse_filter = Control.MOUSE_FILTER_STOP
	var sb := StyleBoxFlat.new()
	sb.bg_color = Color(0.5, 0.83, 1.0, 0.12)
	sb.set_corner_radius_all(2)
	_grip.add_theme_stylebox_override("panel", sb)
	_grip.gui_input.connect(_on_grip_input)
	_grip.mouse_entered.connect(_on_grip_hover.bind(true))
	_grip.mouse_exited.connect(_on_grip_hover.bind(false))
	add_child(_grip)


func _on_grip_hover(entered: bool) -> void:
	var sb: StyleBoxFlat = _grip.get_theme_stylebox("panel")
	sb.bg_color = Color(0.5, 0.83, 1.0, 0.30) if entered else Color(0.5, 0.83, 1.0, 0.12)

# ---------------------------------------------------------------------------
# Input: Drag (Leiste) + Resize (Grip); Motion/Release faengt _input()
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
	if _pinned:
		# Pin: Fenster verankert — Groesse darf nicht still vom Fix-State abweichen.
		return
	var mb := event as InputEventMouseButton
	if mb == null or mb.button_index != MOUSE_BUTTON_LEFT:
		return
	if mb.pressed:
		bring_to_front()
		_resize_start_mouse = _grip.get_global_mouse_position()
		_resize_start_size = Vector2(_panel_w, _panel_h)
		_resizing = true
		accept_event()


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
	elif _resizing:
		var resize_motion := event as InputEventMouseMotion
		if resize_motion != null:
			var delta := resize_motion.global_position - _resize_start_mouse
			var target := _clamp_resize_target(_resize_start_size + delta, global_position, _viewport_size())
			set_panel_size(target.x, target.y)
			_manual = true
			accept_event()
	var release := event as InputEventMouseButton
	if release != null and release.button_index == MOUSE_BUTTON_LEFT and not release.pressed:
		_dragging = false
		_resizing = false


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
	# Pin blockiert ab 6.11 auch den Resize (6.10: "Resize bleibt aktiv").
	_grip.mouse_filter = Control.MOUSE_FILTER_IGNORE if _pinned else Control.MOUSE_FILTER_STOP
	_title_bar.set_pinned(_pinned)
	pin_toggled.emit(_pinned)


## Minimize (Referenz-Button 2/3, v0.1.6.77): klappt das Fenster auf das
## 44-px-Titelband zusammen (Content + Grip ausgeblendet, Leiste bleibt
## drag-faehig); der zweite Klick stellt die vorige Hoehe wieder her.
## Pin/Resize/Clamp und der Fix-State bleiben unveraendert (bestehendes
## Fensterhalten).
func _toggle_minimize() -> void:
	if _minimized:
		_minimized = false
		content.visible = true
		_grip.visible = true
		set_panel_size(_panel_w, _restore_h)
	else:
		_restore_h = _panel_h
		_minimized = true
		content.visible = false
		_grip.visible = false
		_panel_h = BAND_H
		_apply_panel_box()
		_apply_child_layout()


## Close: setzt Drag/Resize zurueck und emittiert das Signal (Konsument entscheidet).
func _on_close_pressed() -> void:
	_dragging = false
	_resizing = false
	close_requested.emit()