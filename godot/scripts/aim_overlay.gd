extends Control
## Ziel-Overlay (Prompt 5.5, v0.5.4): Fadenkreuz-Reticle + Flugrichtungs-
## Vektor + Ziel-Backen, gezeichnet als `Control` ueber der 3D-Szene.
##
## `main.gd` setzt pro Frame die Eigenschaften (`reticle_pos`,
## `flight_dir_*`, `target_*`) und ruft `queue_redraw()` auf.
## `mouse_filter = IGNORE`, damit das Overlay keine Klicks abfaengt —
## der Linksklick fuer Raycast-Targeting erreicht main.gd durch.
##
## Kein `class_name` (headless-freundlich, gleiches Muster wie ship.gd).

## true, wenn der Maus-Flug aktiv ist (Reticle + Steuervektor sichtbar).
var aim_active := false
## Mouseposition in Viewport-Koordinaten (Anker des Reticles).
var reticle_pos := Vector2.ZERO
## Flugrichtungs-Vektor in Bildschirm-Koordinaten (solar, wenn sichtbar).
var flight_dir_start := Vector2.ZERO
var flight_dir_end := Vector2.ZERO
var flight_dir_visible := false
## Ziel-Indikator (Backen um das gesperrte Ziel).
var target_locked := false
var target_screen_pos := Vector2.ZERO

const RETICLE_COLOR := Color(0.35, 0.9, 1.0, 0.95)
const STEER_COLOR := Color(0.35, 0.9, 1.0, 0.30)
const FLIGHT_DIR_COLOR := Color(1.0, 0.85, 0.25, 0.95)
const TARGET_COLOR := Color(1.0, 0.45, 0.30, 0.95)
const RETICLE_ARM := 16.0
const RETICLE_GAP := 6.0
const RETICLE_RING := 22.0


func _ready() -> void:
	# Das Overlay darf keine Maus-Events verschlucken (Targeting-Klicks
	# muessen zu main.gd durchreichen).
	mouse_filter = Control.MOUSE_FILTER_IGNORE


func _draw() -> void:
	var center := size / 2.0
	# 1) Flugrichtungs-Vektor (unter dem Reticle, damit dieses oben liegt).
	if flight_dir_visible:
		_draw_arrow(flight_dir_start, flight_dir_end, FLIGHT_DIR_COLOR, 2.0)
	# 2) Maus-Flug: Steuervektor (Zentrum -> Reticle) + Fadenkreuz.
	if aim_active:
		draw_line(center, reticle_pos, STEER_COLOR, 1.0)
		_draw_reticle(reticle_pos)
	# 3) Ziel-Backen um das gesperrte Ziel.
	if target_locked:
		_draw_target_brackets(target_screen_pos)


## Freelancer-artiges Fadenkreuz: vier Striche, Mittelpunkt, duennener Ring.
func _draw_reticle(pos: Vector2) -> void:
	draw_line(pos + Vector2(-RETICLE_ARM, 0), pos + Vector2(-RETICLE_GAP, 0), RETICLE_COLOR, 2.0)
	draw_line(pos + Vector2(RETICLE_GAP, 0), pos + Vector2(RETICLE_ARM, 0), RETICLE_COLOR, 2.0)
	draw_line(pos + Vector2(0, -RETICLE_ARM), pos + Vector2(0, -RETICLE_GAP), RETICLE_COLOR, 2.0)
	draw_line(pos + Vector2(0, RETICLE_GAP), pos + Vector2(0, RETICLE_ARM), RETICLE_COLOR, 2.0)
	draw_circle(pos, 2.0, RETICLE_COLOR)
	_draw_ring(pos, RETICLE_RING, Color(RETICLE_COLOR.r, RETICLE_COLOR.g, RETICLE_COLOR.b, 0.5), 1.0)


## Duennener Kreis (Polyline) um `pos`.
func _draw_ring(pos: Vector2, radius: float, color: Color, width: float) -> void:
	var points := PackedVector2Array()
	var segments := 28
	for i in segments + 1:
		var a := TAU * float(i) / float(segments)
		points.append(pos + Vector2(cos(a), sin(a)) * radius)
	draw_polyline(points, color, width)


## Pfeil von `from` nach `to` mit Pfeilspitze (Flugrichtungs-Vektor).
func _draw_arrow(from: Vector2, to: Vector2, color: Color, width: float) -> void:
	draw_line(from, to, color, width)
	var dir := to - from
	var length := dir.length()
	if length < 1.0:
		return
	dir = dir / length
	var side := dir.orthogonal().normalized()
	var head_len := 11.0
	var head_w := 5.0
	draw_line(to, to - dir * head_len + side * head_w, color, width)
	draw_line(to, to - dir * head_len - side * head_w, color, width)


## Vier Ziel-Backen (Eckwinkel) um `pos`.
func _draw_target_brackets(pos: Vector2) -> void:
	var h := 22.0
	var arm := 9.0
	for dx in [-1.0, 1.0]:
		for dy in [-1.0, 1.0]:
			var corner := pos + Vector2(dx * h, dy * h)
			draw_line(corner, corner + Vector2(-dx * arm, 0), TARGET_COLOR, 2.0)
			draw_line(corner, corner + Vector2(0, -dy * arm), TARGET_COLOR, 2.0)