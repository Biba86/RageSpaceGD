extends Control
## Fenster-Chrome des Uebersichts-Panels (6.6; Default-Platzierung + Pin-Fix-
## State 6.11) — Subkomponente wie overview_row_list.gd: Drag-Leiste, Pin/
## Close-Buttons, Resize-Grip, Panel-Box-Geometrie (Groesse + Clamp).
##
## Zwei Pfade: Asset-Pfad (SVG ui.svg, Crop Rect2(8,8,494,514), proportional)
## und Prozedural-Pfad (44-px-Band, Buttons rechts). Drag/Resize-Motion laeuft
## in _input() (Node-Ebene); v0.1.6.24 (Bug 2+3): Drag wird gegen den Viewport
## geclampt und rastet am rechten Rand ein (EDGE_SNAP_PX). Gepinnt ignorieren
## Leiste + Grip die Maus; der Fix-State {x,y,w,h} lebt als Viewport-Prozent
## hier und uebersteht Schliessen/Oeffnen session-weit (6.11 Pkt. 5).
##
## Der Selbst-Test lebt in overview_window_chrome_selftest.gd (Dateilimit).
## Kein `class_name` (headless-freundlich, Muster wie overview_panel.gd).

const CROP_SIZE := Vector2(494.0, 514.0)
## Icon-Boxen im Frame-Crop (SVG-Viewbox 510x530 -> Crop-Ursprung 8,8; aus
## ui.svg vermessen): Pin-Gruppe und Close-✕; Klick-Polster skaliert mit.
const PIN_ICON_BOX := Rect2(402.0, 21.0, 32.0, 14.0)
const CLOSE_ICON_BOX := Rect2(453.0, 22.0, 12.0, 12.0)
const ICON_HIT_PADDING := 4.0
## Titelbereich im Crop 0..77 (Frame-Art wird per STRETCH_SCALE gestreckt —
## Balken und Leiste skalieren proportional).
const TITLE_BAND_FRAC := 77.0 / 514.0
## Prozedural-Pfad: festes 44-px-Band + Fallback-Buttons rechts (28x24,
## 40 px Center-Abstand, 10 px Rechter-Polster).
const PROCEDURAL_BAND_H := 44.0
const FALLBACK_BUTTON_SIZE := Vector2(28.0, 24.0)
const FALLBACK_BUTTON_GAP := 40.0
const FALLBACK_BUTTON_MARGIN := 10.0
const BASE_H := 640.0
const GRIP_SIZE := 16.0
## v0.1.6.16 (6.6d): Min-Breite 200 (proportionale Spalten skalieren bis dahin).
const MIN_SIZE := Vector2(200.0, 300.0)
const MAX_SIZE := Vector2(900.0, 800.0)
## Default-Platzierung (6.11 Pkt. 5): Rechter Rand 1 % vom Viewport-Rand,
## Oberkante 10 % unten; Startgroesse aus build()-Args. 1920x1080 => (1381, 108).
const DEFAULT_RIGHT_MARGIN_FRAC := 0.01
const DEFAULT_TOP_FRAC := 0.10
## v0.1.6.24 (Bugliste 3): Rechts-Snap-Abstand — Drag rastet am rechten Rand
## ein und haelt genau diesen Abstand (nicht buendig, nicht ueber den Rand).
const EDGE_SNAP_PX := 10.0

## Uebersichts-Panel (ungetypt, kein class_name) + Panel-Box + Content.
var _panel = null
var _panel_box: Control = null
var _content: Control = null
var _content_margin_top_base := 100
## Live-Panel-Groesse (die alten PANEL_W/PANEL_H-Konstanten sind hier Variablen).
var _panel_w := 500.0
var _panel_h := BASE_H
## Anker-Zustand: CENTER bis zum ersten Drag, danach TOP_LEFT (frei platziert).
var _floating := false
var _pinned := false
var _dragging := false
var _resizing := false
var _resize_start_mouse := Vector2.ZERO
var _resize_start_size := Vector2.ZERO
## Startgroesse der Default-Platzierung (build()-Args = PANEL_W/PANEL_H).
var _default_w := 500.0
var _default_h := BASE_H
## Fix-State (Pin): {x,y,w,h} als Viewport-Prozent (0..1); leer = kein Fix.
var _fixed_state: Dictionary = {}
## Manuelle Geometrie (Drag/Resize/Unpin): pixel-stabil; stirbt beim Oeffnen.
var _manual := false
## Prozedural-Pfad (kein Frame-Asset): festes 44-px-Band, Buttons rechts.
var _procedural_frame := false
var _strip: Control
var _pin_button: Button
## Referenz-Abgleich (overview_frame.webp): dritte Fensterbuttons-Reihe
## Pin | Minimize | Close — Minimize klappt das Fenster auf das Titelband.
var _min_button: Button
var _minimized := false
var _restore_h := BASE_H
var _close_button: Button
var _grip: Panel


## Einmalige Verdrahtung durch das Panel (in dessen _build_ui).
func build(panel, panel_box: Control, content: Control, width: float, height: float, content_margin_top: int, asset_path: bool) -> void:
	_panel = panel
	_panel_box = panel_box
	_content = content
	_content_margin_top_base = content_margin_top
	_procedural_frame = not asset_path
	_default_w = width
	_default_h = height
	# Viewport-Resize: Default + Fix-State folgen proportional (Viewport-%).
	if not get_viewport().size_changed.is_connected(_on_viewport_resized):
		get_viewport().size_changed.connect(_on_viewport_resized)
	set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	_build_strip()
	_build_buttons()
	_build_grip()
	if not asset_path:
		# Fallback (kein Frame-Asset): Overlay-Buttons zeigen eigene Glyphen
		# (Reihenfolge wie Referenz: Pin | Minimize | Close).
		_pin_button.text = "📌"
		_min_button.text = "—"
		_close_button.text = "✕"
	else:
		# Asset-Pfad: keine Icon-Box im SVG-Crop fuer Minimize => verbergen.
		_min_button.visible = false
	set_panel_size(width, height)


# ---------------------------------------------------------------------------
# Geometrie: Groesse, Clamp, Anker-Switch, Kinder-Layout
# ---------------------------------------------------------------------------

## Setzt die Panel-Groesse (geclamped) und layoutet Box, Content-Margin und Chrome neu.
func set_panel_size(width: float, height: float) -> void:
	_panel_w = clampf(width, MIN_SIZE.x, MAX_SIZE.x)
	_panel_h = clampf(height, MIN_SIZE.y, MAX_SIZE.y)
	if _minimized:
		# Zusammengefasst bleibt die Hoehe ans Titelband gebunden (der
		# MIN_SIZE-Clamp greift erst beim Restore wieder).
		_panel_h = PROCEDURAL_BAND_H
	_apply_panel_box()
	_apply_content_margin()
	_apply_child_layout()
	_sync_fixed_state_if_pinned()


func _apply_panel_box() -> void:
	if _floating:
		# v0.1.6.23: Floating-Offsets relativ zum TOP_LEFT-Anker (right = x + Breite).
		var ox := _panel_box.offset_left
		var oy := _panel_box.offset_top
		_panel_box.offset_right = ox + _panel_w
		_panel_box.offset_bottom = oy + _panel_h
	else:
		_panel_box.offset_left = -_panel_w * 0.5
		_panel_box.offset_top = -_panel_h * 0.5
		_panel_box.offset_right = _panel_w * 0.5
		_panel_box.offset_bottom = _panel_h * 0.5


## Erster Drag: Anker CENTER -> TOP_LEFT (globalRect bleibt); danach frei.
func _float_panel_box() -> void:
	if _floating:
		return
	var global_rect := _panel_box.get_global_rect()
	_panel_box.set_anchors_and_offsets_preset(Control.PRESET_TOP_LEFT)
	_panel_box.global_position = global_rect.position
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
		return Rect2(Vector2(_panel_box.offset_left, _panel_box.offset_top), Vector2(_panel_w, _panel_h))
	return Rect2(_panel_box.global_position, Vector2(_panel_w, _panel_h))


## Platzierung beim Oeffnen (open_window): Pin => Fix-State, sonst Default-
## Formel. Manuelle Geometrie der letzten Oeffnung endet hier.
func apply_open_geometry() -> void:
	_manual = false
	if _panel_box == null:
		return
	var vp := _viewport_size()
	if vp.x <= 0.0 or vp.y <= 0.0:
		return
	if _pinned and not _fixed_state.is_empty():
		_place_rect(_fixed_rect_for(vp))
	else:
		_place_rect(_default_rect_for(vp))


## Setzt die Box auf das Rekt: Anker TOP_LEFT (Offsets = Viewport-px) +
## Groesse via set_panel_size (Clamp; bei Pin zurueck in den Fix-State).
func _place_rect(rect: Rect2) -> void:
	if not _floating:
		_panel_box.set_anchors_and_offsets_preset(Control.PRESET_TOP_LEFT)
		_floating = true
	_panel_box.offset_left = rect.position.x
	_panel_box.offset_top = rect.position.y
	set_panel_size(rect.size.x, rect.size.y)


## v0.1.6.24 (Bugliste 2+3): Drag-Ziel gegen den Viewport clampen (das Fenster
## bleibt komplett sichtbar) und am rechten Rand einrasten: liegt die rechte
## Kante nach dem Clamp innerhalb EDGE_SNAP_PX, wird der Abstand exakt dafuer
## gesetzt (nicht buendig, nicht ueber den Rand).
func _move_panel_box_clamped(target: Vector2) -> void:
	var vp := _viewport_size()
	if vp.x <= 0.0 or vp.y <= 0.0:
		_panel_box.global_position = target
		return
	target.x = clampf(target.x, 0.0, maxf(0.0, vp.x - _panel_w))
	target.y = clampf(target.y, 0.0, maxf(0.0, vp.y - _panel_h))
	var right_gap := vp.x - (target.x + _panel_w)
	if right_gap >= 0.0 and right_gap <= EDGE_SNAP_PX:
		target.x = vp.x - _panel_w - EDGE_SNAP_PX
	_panel_box.global_position = target


## v0.1.6.24 (Bug 2): Resize-Ziel gegen die Viewport-Grenzen (pure Funktion,
## damit der Selbst-Test sie viewport-unabhaengig deterministisch pruefen kann).
func _clamp_resize_target(target: Vector2, pos: Vector2, vp: Vector2) -> Vector2:
	if vp.x > 0.0 and vp.y > 0.0:
		target.x = floorf(minf(target.x, vp.x - pos.x))
		target.y = floorf(minf(target.y, vp.y - pos.y))
	return target


## Bei Pin schreiben sich programmatische Groessenderungen in den Fix-State
## zurueck (Viewport-%), damit Fix == Ist bleibt (auch durch den Clamp).
func _sync_fixed_state_if_pinned() -> void:
	if not _pinned or _fixed_state.is_empty() or _panel_box == null:
		return
	var synced := _rect_to_fixed(_current_rect(), _viewport_size())
	if not synced.is_empty():
		_fixed_state = synced


## Viewport-Resize: DEFAULT + PINNED (Viewport-%) wandern proportional mit;
## MANUAL bleibt pixel-stabil. Geschlossen: nichts zu tun (naechste Oeffnung).
func _on_viewport_resized() -> void:
	if not is_visible_in_tree() or _manual or _panel_box == null:
		return
	var vp := _viewport_size()
	if vp.x <= 0.0 or vp.y <= 0.0:
		return
	if _pinned and not _fixed_state.is_empty():
		_place_rect(_fixed_rect_for(vp))
	else:
		_place_rect(_default_rect_for(vp))


## Content-margin_top: Asset-Pfad skaliert mit der Hoehe; Prozedural bleibt fix.
func _apply_content_margin() -> void:
	if _content == null:
		return
	var margin := _content_margin_top_base
	if not _procedural_frame:
		margin = int(round(float(margin) * _panel_h / BASE_H))
	_content.add_theme_constant_override("margin_top", margin)


## Platziert Leiste, Buttons und Grip: Asset-Pfad proportional ueber den
## eingebrannten Titelbalken; Prozedural im festen 44-px-Band rechts.
func _apply_child_layout() -> void:
	var band_h := _panel_h * TITLE_BAND_FRAC
	if _procedural_frame:
		band_h = PROCEDURAL_BAND_H
	_strip.position = Vector2.ZERO
	_strip.size = Vector2(_panel_w, band_h)
	if _procedural_frame:
		_place_fallback_buttons()
	else:
		var sx := _panel_w / CROP_SIZE.x
		var sy := _panel_h / CROP_SIZE.y
		_place_icon_button(_pin_button, PIN_ICON_BOX, sx, sy)
		_place_icon_button(_close_button, CLOSE_ICON_BOX, sx, sy)
	_grip.position = Vector2(_panel_w - GRIP_SIZE, _panel_h - GRIP_SIZE)
	_grip.size = Vector2(GRIP_SIZE, GRIP_SIZE)


## Prozedural-Pfad: Pin/Min/✕ rechts im 44-px-Band (28x24, zentriert,
## 40 px Gap — Reihenfolge wie die Referenz: Pin | Minimize | Close).
func _place_fallback_buttons() -> void:
	var y := (PROCEDURAL_BAND_H - FALLBACK_BUTTON_SIZE.y) * 0.5
	var close_x := _panel_w - FALLBACK_BUTTON_SIZE.x - FALLBACK_BUTTON_MARGIN
	_close_button.size = FALLBACK_BUTTON_SIZE
	_close_button.position = Vector2(close_x, y)
	_min_button.size = FALLBACK_BUTTON_SIZE
	_min_button.position = Vector2(close_x - FALLBACK_BUTTON_GAP, y)
	_pin_button.size = FALLBACK_BUTTON_SIZE
	_pin_button.position = Vector2(close_x - FALLBACK_BUTTON_GAP * 2.0, y)


func _place_icon_button(button: Button, box: Rect2, sx: float, sy: float) -> void:
	var padded := box.grow(ICON_HIT_PADDING)
	button.position = Vector2(padded.position.x * sx, padded.position.y * sy)
	button.size = Vector2(padded.size.x * sx, padded.size.y * sy)


# ---------------------------------------------------------------------------
# Aufbau: Drag-Leiste, Overlay-Buttons, Resize-Grip
# ---------------------------------------------------------------------------

func _build_strip() -> void:
	_strip = Control.new()
	_strip.mouse_filter = Control.MOUSE_FILTER_STOP
	_strip.gui_input.connect(_on_strip_input)
	add_child(_strip)


func _build_buttons() -> void:
	_pin_button = _make_icon_button()
	_pin_button.pressed.connect(_toggle_pin)
	_min_button = _make_icon_button()
	_min_button.pressed.connect(_toggle_minimize)
	_close_button = _make_icon_button()
	_close_button.pressed.connect(_on_close_pressed)
	# Dezente Hover-Toene, damit die transparenten Buttons auffindbar bleiben.
	var pin_hover := StyleBoxFlat.new()
	pin_hover.bg_color = Color(0.75, 0.9, 1.0, 0.10)
	pin_hover.set_corner_radius_all(3)
	_pin_button.add_theme_stylebox_override("hover", pin_hover)
	_min_button.add_theme_stylebox_override("hover", pin_hover)
	var close_hover := StyleBoxFlat.new()
	close_hover.bg_color = Color(0.95, 0.35, 0.35, 0.18)
	close_hover.set_corner_radius_all(3)
	_close_button.add_theme_stylebox_override("hover", close_hover)
	add_child(_pin_button)
	add_child(_min_button)
	add_child(_close_button)


## Button ohne Stil/Text (Icons eingebrannt); Fokus aus; mouse_filter explizit
## STOP (v0.1.6.24 Bug 5: der Klick darf niemals am Button vorbeigehen).
func _make_icon_button() -> Button:
	var button := Button.new()
	button.text = ""
	button.mouse_filter = Control.MOUSE_FILTER_STOP
	button.focus_mode = Control.FOCUS_NONE
	button.add_theme_stylebox_override("normal", StyleBoxEmpty.new())
	button.add_theme_stylebox_override("pressed", StyleBoxEmpty.new())
	button.add_theme_stylebox_override("disabled", StyleBoxEmpty.new())
	return button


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
		_float_panel_box()
		_dragging = true
		accept_event()


func _on_grip_input(event: InputEvent) -> void:
	if _pinned:
		# Pin: Fenster verankert — Groesse darf nicht still vom Fix-State
		# abweichen (Grip ist bereits IGNORE; das ist die Absicherung).
		return
	var mb := event as InputEventMouseButton
	if mb == null or mb.button_index != MOUSE_BUTTON_LEFT:
		return
	if mb.pressed:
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
			_move_panel_box_clamped(_panel_box.global_position + drag_motion.relative)
			_manual = true
			accept_event()
	elif _resizing:
		var resize_motion := event as InputEventMouseMotion
		if resize_motion != null:
			var delta := resize_motion.global_position - _resize_start_mouse
			var target := _clamp_resize_target(_resize_start_size + delta, _panel_box.global_position, _viewport_size())
			set_panel_size(target.x, target.y)
			_manual = true
			accept_event()
	var release := event as InputEventMouseButton
	if release != null and release.button_index == MOUSE_BUTTON_LEFT and not release.pressed:
		_dragging = false
		_resizing = false


func _toggle_pin() -> void:
	_pinned = not _pinned
	if _pinned:
		# Pin an: aktuelle Position + Groesse als Fix-State festhalten
		# (Viewport-%); funktioniert auch ohne vorherigen Drag.
		var captured := _rect_to_fixed(_current_rect(), _viewport_size())
		if not captured.is_empty():
			_fixed_state = captured
		_manual = false  # Gepinnt folgt Viewport-Resizes wieder (Fix-State).
	else:
		# Pin aus: Fix-State stirbt; diese Oeffnung behaelt ihre Pixel-
		# Geometrie, ab der naechsten gilt die freie Default-Platzierung.
		_fixed_state = {}
		_manual = true
	_strip.mouse_filter = Control.MOUSE_FILTER_IGNORE if _pinned else Control.MOUSE_FILTER_STOP
	# Pin blockiert ab 6.11 auch den Resize (6.10: "Resize bleibt aktiv").
	_grip.mouse_filter = Control.MOUSE_FILTER_IGNORE if _pinned else Control.MOUSE_FILTER_STOP
	_apply_pin_visual()


## Gepinnt: Pin-Button faerbt Bernstein (Zustand sichtbar); Leiste ignoriert die Maus.
func _apply_pin_visual() -> void:
	if _pinned:
		var sb := StyleBoxFlat.new()
		sb.bg_color = Color(1.0, 0.78, 0.35, 0.30)
		sb.set_corner_radius_all(3)
		_pin_button.add_theme_stylebox_override("normal", sb)
	else:
		_pin_button.add_theme_stylebox_override("normal", StyleBoxEmpty.new())


## Minimize (Referenz-Button 2/3): klappt das Fenster auf das 44-px-Titel-
## band zusammen (Content + Grip ausgeblendet, Leiste bleibt drag-faehig);
## der zweite Klick stellt die vorige Hoehe wieder her. Pin/Resize/Clamp
## und der Fix-State bleiben unveraendert (bestehendes Fensterhalten).
func _toggle_minimize() -> void:
	if _minimized:
		_minimized = false
		_content.visible = true
		_grip.visible = true
		set_panel_size(_panel_w, _restore_h)
	else:
		_restore_h = _panel_h
		_minimized = true
		_content.visible = false
		_grip.visible = false
		_panel_h = PROCEDURAL_BAND_H
		_apply_panel_box()
		_apply_child_layout()


func _on_close_pressed() -> void:
	_dragging = false
	_resizing = false
	if _panel != null:
		_panel.close_window()
