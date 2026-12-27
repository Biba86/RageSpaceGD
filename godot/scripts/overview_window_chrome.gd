extends Control
## Fenster-Chrome des Uebersichts-Panels (Nacharbeit zu Prompt 6.6, v0.1.6.10;
## Default-Platzierung + Pin-Fix-State v0.1.6.11) — Subkomponente wie
## overview_row_list.gd: Drag-Leiste ueber dem eingebrannten Titelbalken,
## transparente Pin/Close-Overlay-Buttons ueber den eingebrannten Icons (Boxen
## gemessen an overview_frame.png; Crop Rect2(392,75,561,607)), Resize-Grip
## unten-rechts sowie Besitze der Panel-Box-Geometrie (Groesse + Clamp +
## Platzierung beim Oeffnen).
##
## Drag/Resize-Motion laeuft in _input() (Node-Ebene), damit die Geste auch
## dann laeuft, wenn der Zeiger Leiste/Grip verlaesst. Gepinnt: Leiste UND
## Resize-Grip ignorieren die Maus (Fenster verankert); der Fix-State
## {x,y,w,h} lebt hier als Viewport-Prozent, uebersteht Schliessen/Oeffnen
## session-weit und folgt Viewport-Resizes proportional (Prompt 6.11 Pkt. 5).
##
## Kein `class_name` (headless-freundlich, gleiches Muster wie overview_panel.gd).

const CROP_SIZE := Vector2(561.0, 607.0)
## Icon-Boxen im Frame-Crop (PNG -> Crop-Ursprung 392,75): Pin-Gruppe und
## Close-✕. Das eingebrannte Minus bleibt Deko (kein Button darauf).
const PIN_ICON_BOX := Rect2(408.0, 31.0, 48.0, 26.0)
const CLOSE_ICON_BOX := Rect2(502.0, 33.0, 20.0, 22.0)
## Klick-Polster um die Icon-Boxen (Crop-px, skaliert mit dem Panel mit).
const ICON_HIT_PADDING := 4.0
## Der Titelbalken belegt ~100 px bei Panel-Hoehe 541; die Frame-Art wird per
## STRETCH_SCALE gestreckt, daher skaliert Balken (und Leiste) proportional.
const TITLE_BAND_FRAC := 100.0 / 541.0
const BASE_H := 541.0
const GRIP_SIZE := 16.0
const MIN_SIZE := Vector2(400.0, 360.0)
const MAX_SIZE := Vector2(900.0, 800.0)
## Default-Platzierung (Prompt 6.11 Pkt. 5): Rechter Rand 1 % der Viewport-
## Breite vom rechten Rand entfernt, Oberkante 10 % der Viewport-Hoehe unter
## der Oberkante; Startgroesse aus den build()-Args (500x541). Bei 1920x1080:
## x = 1920 - 500 - 19,2 = 1400,8 (~1401), y = 108.
const DEFAULT_RIGHT_MARGIN_FRAC := 0.01
const DEFAULT_TOP_FRAC := 0.10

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
## Fix-State (Pin): {x,y,w,h} als Viewport-Prozent (0..1), damit Viewport-
## Resizes den Fix nicht verzerren. Leeres Dictionary = kein Fix.
var _fixed_state: Dictionary = {}
## Manuelle Geometrie fuer die aktuelle Oeffnung (Drag/Resize/Unpin): folgt
## Viewport-Resizes nicht (Pixel-Position); wird beim naechsten Oeffnen
## zurueckgesetzt (Prompt 6.11 Pkt. 5).
var _manual := false
var _strip: Control
var _pin_button: Button
var _close_button: Button
var _grip: Panel


## Einmalige Verdrahtung durch das Panel (in dessen _build_ui).
func build(panel, panel_box: Control, content: Control, width: float, height: float, content_margin_top: int, asset_path: bool) -> void:
	_panel = panel
	_panel_box = panel_box
	_content = content
	_content_margin_top_base = content_margin_top
	_default_w = width
	_default_h = height
	# Viewport-Resize: Default- und Fix-State-Geometrie folgen proportional
	# (beide in Viewport-%), manuelle nicht (siehe _on_viewport_resized).
	if not get_viewport().size_changed.is_connected(_on_viewport_resized):
		get_viewport().size_changed.connect(_on_viewport_resized)
	set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	_build_strip()
	_build_buttons()
	_build_grip()
	if not asset_path:
		# Fallback-Pfad (kein Frame-Asset): keine eingebrannten Icons — die
		# Overlay-Buttons zeigen eigene Glyphen, damit die Aktionen auffindbar bleiben.
		_pin_button.text = "📌"
		_close_button.text = "✕"
	set_panel_size(width, height)


# ---------------------------------------------------------------------------
# Geometrie: Groesse, Clamp, Anker-Switch, Kinder-Layout
# ---------------------------------------------------------------------------

## Setzt die Panel-Groesse (geclamped) und layoutet Box, Content-Margin und Chrome neu.
func set_panel_size(width: float, height: float) -> void:
	_panel_w = clampf(width, MIN_SIZE.x, MAX_SIZE.x)
	_panel_h = clampf(height, MIN_SIZE.y, MAX_SIZE.y)
	_apply_panel_box()
	_apply_content_margin()
	_apply_child_layout()
	_sync_fixed_state_if_pinned()


func _apply_panel_box() -> void:
	if _floating:
		_panel_box.offset_right = _panel_w
		_panel_box.offset_bottom = _panel_h
	else:
		_panel_box.offset_left = -_panel_w * 0.5
		_panel_box.offset_top = -_panel_h * 0.5
		_panel_box.offset_right = _panel_w * 0.5
		_panel_box.offset_bottom = _panel_h * 0.5


## Erster Drag: Anker CENTER -> TOP_LEFT, globalRect bleibt erhalten (kein
## Sprung). Danach liegt die Box frei; Resize waechst nach unten-rechts.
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


## Default-Formel (pur, testbar): Rechter Rand 1 % vom rechten Viewport-Rand,
## Oberkante 10 % unter der Oberkante, Startgroesse. 1920x1080 => (1400,8; 108).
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


## Aktuelle Geometrie als Rekt. Floating: die Offsets sind die autoritative
## Quelle (Viewport-px, unabhaengig vom layouteten Zustand); sonst global.
func _current_rect() -> Rect2:
	if _floating:
		return Rect2(Vector2(_panel_box.offset_left, _panel_box.offset_top), Vector2(_panel_w, _panel_h))
	return Rect2(_panel_box.global_position, Vector2(_panel_w, _panel_h))


## Platzierung beim Oeffnen (panel.open_window): Pin => Fix-State (Viewport-%
## -> px), sonst Default-Formel. Manuelle Geometrie der letzten Oeffnung
## endet hier (session-weit fixiert wird nur per Pin).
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


## Setzt die Box auf das Rekt: Anker TOP_LEFT (Offsets = Viewport-px; der
## Parent liegt auf (0,0)) + Groesse via set_panel_size (Clamp; bei Pin wird
## der geclampte Wert zurueck in den Fix-State geschrieben — Fix == Ist).
func _place_rect(rect: Rect2) -> void:
	if not _floating:
		_panel_box.set_anchors_and_offsets_preset(Control.PRESET_TOP_LEFT)
		_floating = true
	_panel_box.offset_left = rect.position.x
	_panel_box.offset_top = rect.position.y
	set_panel_size(rect.size.x, rect.size.y)


## Bei Pin: Groessenderungen (hier nur programmatisch — die UI ist gesperrt)
## schreiben sich in den Fix-State zurueck (Viewport-%), damit der Fix nicht
## still vom Ist-Wert abweicht (z. B. durch den Clamp in set_panel_size).
func _sync_fixed_state_if_pinned() -> void:
	if not _pinned or _fixed_state.is_empty() or _panel_box == null:
		return
	var synced := _rect_to_fixed(_current_rect(), _viewport_size())
	if not synced.is_empty():
		_fixed_state = synced


## Viewport-Resize: DEFAULT und PINNED (beide Viewport-%) wandern proportional
## mit; MANUAL (Drag/Resize in der aktuellen Oeffnung) bleibt pixel-stabil.
## Geschlossenes Panel: nichts zu tun — die naechste Oeffnung leitet die
## Geometrie frisch ab.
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


## Content-margin_top skaliert mit der Hoehe (der Titelbalken waechst mit
## STRETCH_SCALE; die Tabs duerfen ihn nicht mehr ueberlagern).
func _apply_content_margin() -> void:
	if _content == null:
		return
	var scaled := int(round(float(_content_margin_top_base) * _panel_h / BASE_H))
	_content.add_theme_constant_override("margin_top", scaled)


## Platziert Leiste, Overlay-Buttons (proportional ueber den eingebrannten
## Icons) und Grip.
func _apply_child_layout() -> void:
	var sx := _panel_w / CROP_SIZE.x
	var sy := _panel_h / CROP_SIZE.y
	_strip.position = Vector2.ZERO
	_strip.size = Vector2(_panel_w, _panel_h * TITLE_BAND_FRAC)
	_place_icon_button(_pin_button, PIN_ICON_BOX, sx, sy)
	_place_icon_button(_close_button, CLOSE_ICON_BOX, sx, sy)
	_grip.position = Vector2(_panel_w - GRIP_SIZE, _panel_h - GRIP_SIZE)
	_grip.size = Vector2(GRIP_SIZE, GRIP_SIZE)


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
	_close_button = _make_icon_button()
	_close_button.pressed.connect(_on_close_pressed)
	# Dezente Hover-Toene, damit die transparenten Buttons auffindbar bleiben.
	var pin_hover := StyleBoxFlat.new()
	pin_hover.bg_color = Color(0.75, 0.9, 1.0, 0.10)
	pin_hover.set_corner_radius_all(3)
	_pin_button.add_theme_stylebox_override("hover", pin_hover)
	var close_hover := StyleBoxFlat.new()
	close_hover.bg_color = Color(0.95, 0.35, 0.35, 0.18)
	close_hover.set_corner_radius_all(3)
	_close_button.add_theme_stylebox_override("hover", close_hover)
	add_child(_pin_button)
	add_child(_close_button)


## Button ohne Stil/Text (die Icons sind eingebrannt); Fokus aus, damit Tab
## niemals darauf landet.
func _make_icon_button() -> Button:
	var button := Button.new()
	button.text = ""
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
		# Pin: Fenster verankert — die Groesse darf nicht still vom Fix-State
		# abweichen. (Desgleichen ist der Grip auf MOUSE_FILTER_IGNORE; das ist
		# die Absicherung gegen direkte Aufrufe.)
		return
	var mb := event as InputEventMouseButton
	if mb == null or mb.button_index != MOUSE_BUTTON_LEFT:
		return
	if mb.pressed:
		_resize_start_mouse = _grip.get_global_mouse_position()
		_resize_start_size = Vector2(_panel_w, _panel_h)
		_resizing = true
		accept_event()


## Node-Ebenen-Fang: haelt Drag/Resize am Leben, wenn der Zeiger Leiste/Grip
## verlaesst (gui_input liefert Events nur ueber dem Widget).
func _input(event: InputEvent) -> void:
	if not is_visible_in_tree():
		_dragging = false
		_resizing = false
		return
	if _dragging:
		var drag_motion := event as InputEventMouseMotion
		if drag_motion != null:
			_panel_box.global_position += drag_motion.relative
			_manual = true
			accept_event()
	elif _resizing:
		var resize_motion := event as InputEventMouseMotion
		if resize_motion != null:
			var delta := resize_motion.global_position - _resize_start_mouse
			set_panel_size(_resize_start_size.x + delta.x, _resize_start_size.y + delta.y)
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
		# (Viewport-%, damit Viewport-Resizes den Fix nicht verzerren).
		# Funktioniert auch ohne vorherigen Drag (dann wird die gerade
		# zentrale Position festgehalten).
		var captured := _rect_to_fixed(_current_rect(), _viewport_size())
		if not captured.is_empty():
			_fixed_state = captured
		_manual = false  # Gepinnt folgt Viewport-Resizes wieder (Fix-State).
	else:
		# Pin aus: Fix-State stirbt; die aktuelle Oeffnung behaelt ihre
		# Pixel-Geometrie (kein Sprung), ab der naechsten Oeffnung gilt
		# wieder die freie Default-Platzierung.
		_fixed_state = {}
		_manual = true
	_strip.mouse_filter = Control.MOUSE_FILTER_IGNORE if _pinned else Control.MOUSE_FILTER_STOP
	# Pin blockiert ab 6.11 auch den Resize (6.10: "Resize bleibt aktiv").
	_grip.mouse_filter = Control.MOUSE_FILTER_IGNORE if _pinned else Control.MOUSE_FILTER_STOP
	_apply_pin_visual()


## Gepinnt: der Pin-Button faerbt sich dezent Bernstein (Zustand auf einen
## Blick sichtbar); die Drag-Leiste ignoriert vorher schon die Maus.
func _apply_pin_visual() -> void:
	if _pinned:
		var sb := StyleBoxFlat.new()
		sb.bg_color = Color(1.0, 0.78, 0.35, 0.30)
		sb.set_corner_radius_all(3)
		_pin_button.add_theme_stylebox_override("normal", sb)
	else:
		_pin_button.add_theme_stylebox_override("normal", StyleBoxEmpty.new())


func _on_close_pressed() -> void:
	_dragging = false
	_resizing = false
	if _panel != null:
		_panel.close_window()


# ---------------------------------------------------------------------------
# Selbst-Test (Env RAGESPACE_OVERVIEW_SELFTEST, aufgerufen aus dem Panel)
# ---------------------------------------------------------------------------

## Selbst-Test: Coroutine (wartet Frames, damit global_position nach dem
## Layout valide ist). Szenarien (Prompt 6.11 Pkt. 5): Goldwerte-Formel,
## Default-Platzierung (live), Drag -> zu -> auf => Default, Drag+Resize+Pin
## -> zu -> auf => exakter Fix-State (Grip/Leiste gesperrt), Unpin -> auf.
func self_test() -> int:
	var errors := 0
	set_panel_size(100.0, 100.0)
	errors += _check(_panel_w == MIN_SIZE.x and _panel_h == MIN_SIZE.y, "Chrome: Min-Clamp")
	set_panel_size(5000.0, 5000.0)
	errors += _check(_panel_w == MAX_SIZE.x and _panel_h == MAX_SIZE.y, "Chrome: Max-Clamp")
	_toggle_pin()
	errors += _check(_pinned and _strip.mouse_filter == Control.MOUSE_FILTER_IGNORE and _grip.mouse_filter == Control.MOUSE_FILTER_IGNORE, "Chrome: Pin sperrt Drag + Grip")
	_toggle_pin()
	errors += _check(not _pinned and _fixed_state.is_empty(), "Chrome: Pin geloest (Fix-State leer)")
	_float_panel_box()
	errors += _check(_floating, "Chrome: Floating (TOP_LEFT)")
	var golden := _default_rect_for(Vector2(1920.0, 1080.0))
	errors += _check(round(golden.position.x) == 1401.0 and round(golden.position.y) == 108.0 and golden.size == Vector2(500.0, 541.0), "Chrome: Goldwerte 1920x1080 -> (1401, 108) + 500x541")

	# 1920x1080 erzwingen (headless kann es ignorieren — dann laufen die Live-
	# Checks mit dem echten Viewport; die Goldwerte oben nailen die Formel ab).
	DisplayServer.window_set_size(Vector2i(1920, 1080))
	await get_tree().process_frame
	await get_tree().process_frame
	var vp := _viewport_size()
	var expected := _default_rect_for(vp)
	print("[OVERVIEW-CHROME-SELFTEST] Viewport: %dx%d" % [int(vp.x), int(vp.y)])
	if vp == Vector2(1920.0, 1080.0):
		errors += _check(round(expected.position.x) == 1401.0 and round(expected.position.y) == 108.0, "Chrome: Live-Viewport 1920x1080")

	# Szenario 1: Oeffnen => Default-Platzierung (Pos ±2 px, Groesse 500x541).
	if _panel != null:
		_panel.open_window()
	await get_tree().process_frame
	errors += _assert_default("Chrome: Default-Platzierung (live)", expected)

	# Szenario 2: Drag -> zu -> auf => wieder Default (Manual stirbt).
	_simulate_drag(Vector2(37.0, -21.0))
	await get_tree().process_frame
	errors += _check(_manual, "Chrome: Drag setzt Manual-Modus")
	_reopen()
	await get_tree().process_frame
	errors += _assert_default("Chrome: Reopen nach Drag => Default", expected)

	# Szenario 3: Drag+Resize+Pin => Fix-State; zu -> auf => exakt zurueck.
	_simulate_drag(Vector2(-60.0, 40.0))
	_simulate_grip(Vector2(60.0, 30.0))
	await get_tree().process_frame
	var pinned_rect := _current_rect()
	_toggle_pin()
	errors += _check(_pinned and not _fixed_state.is_empty(), "Chrome: Pin capturiert Fix-State")
	errors += _check(_strip.mouse_filter == Control.MOUSE_FILTER_IGNORE and _grip.mouse_filter == Control.MOUSE_FILTER_IGNORE, "Chrome: Pin sperrt Strip + Grip")
	var restored := _fixed_rect_for(_viewport_size())
	errors += _check(restored.size == pinned_rect.size and restored.position.distance_to(pinned_rect.position) <= 1.0, "Chrome: Fix-State Roundtrip (% -> px)")
	_reopen()
	await get_tree().process_frame
	var pos := _panel_box.global_position
	errors += _check(absf(pos.x - pinned_rect.position.x) <= 2.0 and absf(pos.y - pinned_rect.position.y) <= 2.0 and _panel_w == pinned_rect.size.x and _panel_h == pinned_rect.size.y, "Chrome: Reopen bei Pin => exakter Fix-State")
	var size_before := Vector2(_panel_w, _panel_h)
	_simulate_grip(Vector2(50.0, 50.0))
	_simulate_drag(Vector2(10.0, 10.0))
	errors += _check(Vector2(_panel_w, _panel_h) == size_before and not _manual, "Chrome: Pin => Grip + Strip IGNORE")

	# Szenario 4: Unpin -> zu -> auf => wieder Default.
	_toggle_pin()
	errors += _check(not _pinned and _fixed_state.is_empty(), "Chrome: Unpin loescht Fix-State")
	errors += _check(_strip.mouse_filter == Control.MOUSE_FILTER_STOP and _grip.mouse_filter == Control.MOUSE_FILTER_STOP, "Chrome: Unpin gibt Strip + Grip frei")
	_reopen()
	await get_tree().process_frame
	errors += _assert_default("Chrome: Reopen nach Unpin => Default", expected)
	if _panel != null:
		_panel.close_window()
	set_panel_size(500.0, BASE_H)
	print("[OVERVIEW-CHROME-SELFTEST] Fehler: %d" % errors)
	return errors


## Oeffnungs-Zyklus ueber den realen Panel-Pfad (open_window platziert neu).
func _reopen() -> void:
	if _panel != null:
		_panel.close_window()
		_panel.open_window()


## Prueft: Position ~= Default-Formel-Position (±2 px) und Groesse ~= Formel.
func _assert_default(label: String, expected: Rect2) -> int:
	var pos := _panel_box.global_position
	var near := absf(pos.x - expected.position.x) <= 2.0 and absf(pos.y - expected.position.y) <= 2.0
	var sized := absf(_panel_w - expected.size.x) <= 0.5 and absf(_panel_h - expected.size.y) <= 0.5
	return _check(near and sized, label)


## Synthetic-Event-Helfer: LEFT-Press/Release-Fabric.
func _mb(pressed: bool) -> InputEventMouseButton:
	var mb := InputEventMouseButton.new()
	mb.button_index = MOUSE_BUTTON_LEFT
	mb.pressed = pressed
	return mb


## Simuliert einen Leisten-Drag: Press, relative Motion, Release.
func _simulate_drag(delta: Vector2) -> void:
	_on_strip_input(_mb(true))
	var motion := InputEventMouseMotion.new()
	motion.relative = delta
	_input(motion)
	_input(_mb(false))


## Simuliert einen Grip-Resize: Press, absolute Motion (Start + Delta), Release.
func _simulate_grip(delta: Vector2) -> void:
	_on_grip_input(_mb(true))
	var motion := InputEventMouseMotion.new()
	motion.global_position = _grip.get_global_mouse_position() + delta
	_input(motion)
	_input(_mb(false))


func _check(condition: bool, label: String) -> int:
	if not condition:
		print("[OVERVIEW-CHROME-SELFTEST] FEHLER: %s" % label)
		return 1
	return 0