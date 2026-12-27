extends Control
## Fenster-Chrome des Uebersichts-Panels (Nacharbeit zu Prompt 6.6, v0.1.6.10) —
## Subkomponente wie overview_row_list.gd: Drag-Leiste ueber dem eingebrannten
## Titelbalken, transparente Pin/Close-Overlay-Buttons ueber den eingebrannten
## Icons (Boxen gemessen an overview_frame.png; Crop Rect2(392,75,561,607)),
## Resize-Grip unten-rechts sowie Besitze der Panel-Box-Geometrie (Groesse +
## Clamp + Anker-Switch CENTER->TOP_LEFT beim ersten Drag, ohne Sprung).
##
## Drag/Resize-Motion laeuft in _input() (Node-Ebene), damit die Geste auch
## dann laeuft, wenn der Zeiger Leiste/Grip verlaesst. Gepinnt: die Leiste
## ignoriert die Maus (Drag aus), Resize bleibt aktiv.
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
			accept_event()
	elif _resizing:
		var resize_motion := event as InputEventMouseMotion
		if resize_motion != null:
			var delta := resize_motion.global_position - _resize_start_mouse
			set_panel_size(_resize_start_size.x + delta.x, _resize_start_size.y + delta.y)
			accept_event()
	var release := event as InputEventMouseButton
	if release != null and release.button_index == MOUSE_BUTTON_LEFT and not release.pressed:
		_dragging = false
		_resizing = false


func _toggle_pin() -> void:
	_pinned = not _pinned
	_strip.mouse_filter = Control.MOUSE_FILTER_IGNORE if _pinned else Control.MOUSE_FILTER_STOP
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

func self_test() -> int:
	var errors := 0
	set_panel_size(100.0, 100.0)
	errors += _check(_panel_w == MIN_SIZE.x and _panel_h == MIN_SIZE.y, "Chrome: Min-Clamp")
	set_panel_size(5000.0, 5000.0)
	errors += _check(_panel_w == MAX_SIZE.x and _panel_h == MAX_SIZE.y, "Chrome: Max-Clamp")
	_toggle_pin()
	errors += _check(_pinned and _strip.mouse_filter == Control.MOUSE_FILTER_IGNORE, "Chrome: Pin sperrt Drag")
	_toggle_pin()
	errors += _check(not _pinned, "Chrome: Pin gelöst")
	_float_panel_box()
	errors += _check(_floating, "Chrome: Floating (TOP_LEFT)")
	set_panel_size(500.0, BASE_H)
	return errors


func _check(condition: bool, label: String) -> int:
	if not condition:
		print("[OVERVIEW-CHROME-SELFTEST] FEHLER: %s" % label)
		return 1
	return 0