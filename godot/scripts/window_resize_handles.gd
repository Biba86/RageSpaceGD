extends Control
## Acht Resize-Hitbereiche (v0.1.6.79, UI-Design-Grundlage Schritt 3) —
## Submodul von window_chrome.gd: links/rechts/oben/unten + vier Ecken, jede
## Flaeche mit passendem Resize-Cursor + dezentem Hover-Hinweis. Der Griff
## unten rechts (16x16, Toene wie der bisherige Grip) bleibt sichtbare
## Orientierung; die sieben uebrigen Hitbereiche sind unsichtbar.
##
## Dieses Submodul owns Hitbereich-Layout + Input-Erkennung; die Fenster-
## Geometrie (Anker, MIN/MAX-/Viewport-Clamps, set_panel_size) bleibt
## Eigentum der Chrome (resize_requested -> _begin_resize).
##
## Z-Ordnung: die Chrome haengt das Submodul ZWISCHEN Drag-Leiste und
## Titelband ein — die Titelband-Buttons (Pin | Minimize | Close) liegen
## immer darueber und werden nie abgefangen. Pin (set_enabled) und Minimize
## (visible) schaltet die Chrome von aussen; die Hover-Toene owns dieses
## Submodul. Nur der Press-Pfad des Griffs unten rechts bleibt Chrome-
## Vertrag (gui_input -> _on_grip_input — Bestandsvertrag inkl. Selbst-Test);
## die sieben uebrigen Hitbereiche emittieren resize_requested(direction, mouse).
##
## Kein `class_name` (headless-freundlich, Muster wie title_bar.gd).

signal resize_requested(direction: int, mouse: Vector2)

## Richtungs-Bitmaske: Horizontal- + Vertikal-Anteil kombinierbar (Ecken =
## zwei Bits); die Chrome leitet daraus den Anker (gegenueberliegende Kante).
const DIR_LEFT := 1
const DIR_RIGHT := 2
const DIR_TOP := 4
const DIR_BOTTOM := 8
const DIR_TOP_LEFT := DIR_TOP | DIR_LEFT
const DIR_TOP_RIGHT := DIR_TOP | DIR_RIGHT
const DIR_BOTTOM_LEFT := DIR_BOTTOM | DIR_LEFT
const DIR_BOTTOM_RIGHT := DIR_BOTTOM | DIR_RIGHT

## Hitbereich-Geometrie (px): Kanten 8 px; Ecken 16 px (= GRIP_SIZE der
## Chrome — der sichtbare Griff unten rechts ist der BR-Handle).
const EDGE_T := 8.0
const CORNER_T := 16.0

## Hover-Toene (Alpha): die sieben unsichtbaren Flaechen blenden dezent hell
## ein; der Griff behaelt die Bestands-Toene des bisherigen Grips.
const GRIP_IDLE := 0.12
const GRIP_HOVER := 0.30
const EDGE_HOVER := 0.16

## direction -> Panel; Einfuege-Reihenfolge = Z-Ordnung (Ecken nach den
## Kanten gebaut => Ecken ueberlagern die Kanten-Ecken).
var handles: Dictionary = {}


## Einmalige Verdrahtung durch die Chrome: baut die acht Hitbereiche.
func setup() -> void:
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	_build_handles()


## Der sichtbare Griff unten rechts (Press-Pfad gui_input verdrahtet die Chrome).
func get_grip() -> Panel:
	return handles[DIR_BOTTOM_RIGHT]


## Ein Hitbereich je Richtung (Selbst-Test: Pin/Minimize-Zustaende).
func get_handle(direction: int) -> Control:
	return handles[direction]


## Pin-Sperre: deaktiviert/aktiviert ALLE acht Hitbereiche (der Griff ist
## der BR-Handle und damit inbegriffen).
func set_enabled(enabled: bool) -> void:
	var filter: int = Control.MOUSE_FILTER_STOP if enabled else Control.MOUSE_FILTER_IGNORE
	for handle: Panel in handles.values():
		handle.mouse_filter = filter


## Platzierung bei jeder Groessenderung (Chrome: _apply_child_layout):
## Kanten (8 px) + Ecken (16 px) — die Ecken ueberlagern die Kantenenden.
func layout(panel_w: float, panel_h: float) -> void:
	_set_rect(DIR_LEFT, 0.0, 0.0, EDGE_T, panel_h)
	_set_rect(DIR_RIGHT, panel_w - EDGE_T, 0.0, EDGE_T, panel_h)
	_set_rect(DIR_TOP, 0.0, 0.0, panel_w, EDGE_T)
	_set_rect(DIR_BOTTOM, 0.0, panel_h - EDGE_T, panel_w, EDGE_T)
	_set_rect(DIR_TOP_LEFT, 0.0, 0.0, CORNER_T, CORNER_T)
	_set_rect(DIR_TOP_RIGHT, panel_w - CORNER_T, 0.0, CORNER_T, CORNER_T)
	_set_rect(DIR_BOTTOM_LEFT, 0.0, panel_h - CORNER_T, CORNER_T, CORNER_T)
	_set_rect(DIR_BOTTOM_RIGHT, panel_w - CORNER_T, panel_h - CORNER_T, CORNER_T, CORNER_T)


func _set_rect(direction: int, x: float, y: float, w: float, h: float) -> void:
	var handle: Panel = handles[direction]
	handle.position = Vector2(x, y)
	handle.size = Vector2(w, h)


## Acht Hitbereiche mit Cursors: H/V-Kanten + Diagonalen (BDIAGSIZE = TL-BR-,
## FDIAGSIZE = TR-BL-Diagonale; Godot-4.8-Namen — frueher CURSOR_*_SIZE).
func _build_handles() -> void:
	_add_handle(DIR_LEFT, Control.CURSOR_HSIZE)
	_add_handle(DIR_RIGHT, Control.CURSOR_HSIZE)
	_add_handle(DIR_TOP, Control.CURSOR_VSIZE)
	_add_handle(DIR_BOTTOM, Control.CURSOR_VSIZE)
	_add_handle(DIR_TOP_LEFT, Control.CURSOR_BDIAGSIZE)
	_add_handle(DIR_TOP_RIGHT, Control.CURSOR_FDIAGSIZE)
	_add_handle(DIR_BOTTOM_LEFT, Control.CURSOR_FDIAGSIZE)
	_add_handle(DIR_BOTTOM_RIGHT, Control.CURSOR_BDIAGSIZE)
	for direction: int in handles:
		var handle: Panel = handles[direction]
		# Hover owns dieses Submodul (alle acht); nur der Press-Pfad des
		# Griffs unten rechts bleibt Chrome-Vertrag (gui_input dort).
		if direction != DIR_BOTTOM_RIGHT:
			handle.gui_input.connect(_on_handle_input.bind(direction))
		handle.mouse_entered.connect(_on_handle_hover.bind(direction, true))
		handle.mouse_exited.connect(_on_handle_hover.bind(direction, false))
		add_child(handle)


func _add_handle(direction: int, cursor: int) -> void:
	var handle := Panel.new()
	handle.mouse_filter = Control.MOUSE_FILTER_STOP
	handle.mouse_default_cursor_shape = cursor
	var sb := StyleBoxFlat.new()
	# Griff-Toene wie der bisherige Grip; Kanten/Ecken idle unsichtbar.
	sb.bg_color = Color(0.5, 0.83, 1.0, GRIP_IDLE if direction == DIR_BOTTOM_RIGHT else 0.0)
	sb.set_corner_radius_all(2)
	handle.add_theme_stylebox_override("panel", sb)
	handles[direction] = handle


## Hover-Hinweis: die sieben unsichtbaren Flaechen blenden dezent hell ein;
## der Griff behaelt die Bestands-Toene des bisherigen Grips (0.12/0.30).
func _on_handle_hover(direction: int, entered: bool) -> void:
	var handle: Panel = handles[direction]
	var alpha := 0.0
	if direction == DIR_BOTTOM_RIGHT:
		alpha = GRIP_HOVER if entered else GRIP_IDLE
	elif entered:
		alpha = EDGE_HOVER
	var sb: StyleBoxFlat = handle.get_theme_stylebox("panel")
	sb.bg_color = Color(0.5, 0.83, 1.0, alpha)


## Press auf einem der sieben unsichtbaren Hitbereiche -> Signal an die
## Chrome (der Griff unten rechts verdrahtet _on_grip_input direkt).
## bind() haengt direction HINTER das Signal-Argument (event, direction).
func _on_handle_input(event: InputEvent, direction: int) -> void:
	var mb := event as InputEventMouseButton
	if mb == null or mb.button_index != MOUSE_BUTTON_LEFT or not mb.pressed:
		return
	resize_requested.emit(direction, mb.global_position)