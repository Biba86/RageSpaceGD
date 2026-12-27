extends Control
## 3D-Ziel-Brackets fuer das Uebersichts-Panel (Prompt 6.6, v0.1.6.7) —
## Screen-Space-Overlay (Control + _draw) nach dem Muster von aim_overlay.gd:
## projiziert die Bracket-Ziele des Panels per `Camera3D.unproject_position()`
## und zeichnet Eck-Klammern um jedes Ziel.
##
## Datenquelle: overview_panel.get_bracket_targets() (row_id + f32-Weltpositon
## + selected); geschlossenes Panel -> leere Liste -> keine Marker. Hover-
## Erkennung laeuft screen-space (Maus vs. projizierte Position, fester
## Pixel-Radius = keine perspektivische Stauchung) und wird per
## set_bracket_hover() an das Panel gemeldet (pausiert den Re-Sort, Anti-Jitter).
##
## Ein Kind des Hud-CanvasLayers (Full-Rect-Anker, MOUSE_FILTER_IGNORE) — wie
## AimOverlay; kein `class_name` (headless-freundlich).

const COLOR_SELECTED := Color(0.35, 0.95, 1.0, 0.95)
const COLOR_DEFAULT := Color(0.55, 0.75, 1.0, 0.80)
const COLOR_HOVER := Color(1.0, 0.85, 0.35, 0.95)
## Halbe Seitenlaenge der Eck-Klammer (px) + Arm-Laenge (px).
const BRACKET_HALF := 14.0
const BRACKET_ARM := 6.0
## Hover-Treffer-Radius (Screen-px).
const HOVER_RADIUS_PX := 24.0

## Uebersichts-Panel (untyped, kein class_name; liest get_bracket_targets()).
var _panel = null
## Kamera-Referenz fuer unproject_position (einmalig via setup()).
var _camera: Camera3D = null
## Projizierte Screen-Positionen (1:1 zu den Panel-Zeilen), in update() frisch.
var _screen_positions: Array = []
## Row-ID, ueber der gerade gehovert wird (Screen-Space-Hit-Test).
var _hover_row := ""


func _ready() -> void:
	# Darf keine Maus-Events verschlucken (Targeting-/Bergbau-Klicks muessen
	# zu main.gd durchgehen) — wie aim_overlay.gd. Full-Rect im Hud-CanvasLayer.
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)


## Einmaliges Verdrahten durch main.gd (Panel + Kamera).
func setup(panel, cam: Camera3D) -> void:
	_panel = panel
	_camera = cam


## Wird jeden Frame von main.gd aufgerufen: Ziele projizieren, Hover-Hit-Test,
## neu zeichnen. Leere Ziel-Liste (Panel zu) -> keine Marker, Hover geloescht.
func update() -> void:
	if _panel == null or _camera == null:
		return
	var targets: Array = _panel.get_bracket_targets()
	_screen_positions.clear()
	var mouse := get_viewport().get_mouse_position()
	var hover_row := ""
	var hover_dist := INF
	for i in targets.size():
		var target: Dictionary = targets[i]
		var pos: Vector3 = target.get("pos", Vector3.ZERO)
		if _camera.is_position_behind(pos):
			continue
		var screen := _camera.unproject_position(pos)
		_screen_positions.append({
			"row_id": str(target.get("row_id", "")),
			"pos": screen,
			"selected": bool(target.get("selected", false)),
		})
		var dist := mouse.distance_to(screen)
		if dist < HOVER_RADIUS_PX and dist < hover_dist:
			hover_dist = dist
			hover_row = str(target.get("row_id", ""))
	if hover_row != _hover_row:
		_hover_row = hover_row
		_panel.set_bracket_hover(hover_row)
	queue_redraw()


func _draw() -> void:
	for entry in _screen_positions:
		var screen: Vector2 = entry.get("pos", Vector2.ZERO)
		var color: Color = COLOR_DEFAULT
		if bool(entry.get("selected", false)):
			color = COLOR_SELECTED
		if str(entry.get("row_id", "")) == _hover_row:
			color = COLOR_HOVER
		_draw_bracket(screen, color)


## Vier Eck-Klammern (Eckwinkel) um `pos` — wie aim_overlay.gd.
func _draw_bracket(pos: Vector2, color: Color) -> void:
	for dx in [-1.0, 1.0]:
		for dy in [-1.0, 1.0]:
			var corner := pos + Vector2(dx * BRACKET_HALF, dy * BRACKET_HALF)
			draw_line(corner, corner + Vector2(-dx * BRACKET_ARM, 0.0), color, 2.0)
			draw_line(corner, corner + Vector2(0.0, -dy * BRACKET_ARM), color, 2.0)