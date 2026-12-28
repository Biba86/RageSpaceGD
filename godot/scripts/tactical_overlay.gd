extends Control
## Tactical-Radar / Entfernungsringe (Roadmap 6.7, v0.1.6.25): Screen-Space-
## Overlay mit Distanzringen und Zielvektoren fuer die Bracket-Ziele des
## Uebersichts-Panels. Exakt dasselbe Muster wie space_brackets.gd (6.6):
## Control + _draw, Full-Rect-Anker im Hud-CanvasLayer, MOUSE_FILTER_IGNORE,
## Datenquelle overview_panel.get_bracket_targets(); geschlossenes Panel —
## leere Liste — nichts gezeichnet.
##
## Pro Ziel: (1) Distanzring um die projizierte Position — der Radius ist
## proportional zur Distanz (logarithmisch skaliert und geklemmt, siehe
## ring_radius_px()), (2) ein Distanz-Label (format_utils.format_distance —
## dieselbe Einheiten-Logik wie 6.6: AU/km/m, keine zweite Formatierung),
## (3) ein gepunkteter Zielvektor vom Screen-Zentrum (Deckkraft <= 0.5,
## damit die Welt dahinter lesbar bleibt). Zielnamen bleiben bewusst weg:
## get_bracket_targets() fuehrt keinen Namen, und rohe row_ids anzuzeigen
## waere schlimmer als gar keine Beschriftung.
##
## Anti-Flicker: Distanzen werden in den 6.6-Stufen quantisiert (50 m
## unter 10 km, 5 km darueber — wie cockpit_sensors.gd), und
## queue_redraw() feuert nur, wenn sich Zielmenge, Auswahl, quantisierte
## Distanz (>= 50 m) oder Screen-Position (px-genau) sichtbar aendert.
## Ziele hinter der Kamera werden wie in space_brackets.gd uebersprungen
## (is_position_behind).
##
## Ein Kind des Hud-CanvasLayers, kein `class_name` (headless-freundlich).
## Selbst-Test: tactical_overlay_selftest.gd, ausgeloest per Env-Variable
## RAGESPACE_TACTICAL_SELFTEST in _ready() (Muster: cockpit_hud.gd).

const LOCALES := preload("res://scripts/locales.gd")
const FORMAT_UTILS := preload("res://scripts/format_utils.gd")
## Selbst-Test-Skript (kein Preload-Zirkel in Gegenrichtung — der Test
## greift Konstanten und Funktionen ueber die Instanz zu, wie das
## cockpit_hud_selftest.gd).
const TACTICAL_SELFTEST_SCRIPT := preload("res://scripts/tactical_overlay_selftest.gd")

## Ringfarben: ausgewaehltes Ziel cyan (wie space_brackets COLOR_SELECTED),
## uebrige Ziele gedempft blau; die Vektoren noch schwuerzer (<= 0.5).
const COLOR_SELECTED := Color(0.35, 0.95, 1.0, 0.95)
const COLOR_DEFAULT := Color(0.55, 0.75, 1.0, 0.80)
const COLOR_VECTOR := Color(0.55, 0.75, 1.0, 0.35)
const COLOR_VECTOR_SELECTED := Color(0.35, 0.95, 1.0, 0.45)

## Ring-Radius in px (pure Funktion ring_radius_px): Radius = RING_BASE_PX
## + RING_SCALE * ln(1 + km), geklemmt auf [RING_MIN_PX, RING_MAX_PX].
## Logarithmisch, damit Nahbereiche nicht explodieren; geklemmt, damit
## ferne Ringe den Screen nicht zudecken.
const RING_BASE_PX := 20.0
const RING_SCALE := 60.0
const RING_MIN_PX := 20.0
const RING_MAX_PX := 180.0
const RING_SEGMENTS := 48
const RING_WIDTH := 1.5

## Gepunkteter Zielvektor: Strich-/Luecken-Laenge und Breite in px.
const VECTOR_DASH_PX := 10.0
const VECTOR_GAP_PX := 8.0
const VECTOR_WIDTH := 1.0

## Distanz-Label: Fontgroesse (px), Layout-Breite (px), Abstand ueber dem
## Ring (px).
const LABEL_FONT_SIZE := 12
const LABEL_WIDTH := 240.0
const LABEL_OFFSET_PX := 6.0

## Distanz-Quantisierung (Anti-Flicker, wie cockpit_sensors.gd): 50 m
## unter 10 km, 5 km darueber; Redraw-Schwelle >= 50 m.
const QUANTUM_NEAR_M := 50.0
const QUANTUM_FAR_M := 5000.0
const DIST_UPDATE_EPS_M := 50.0

## Uebersichts-Panel (untyped, kein class_name; liest get_bracket_targets()).
var _panel = null
## Kamera-Referenz fuer unproject_position (einmalig via setup()).
var _camera: Camera3D = null
## Aktuelle Zeichen-Daten (1:1 zu den sichtbaren Zielen): row_id, screen,
## dist_m (quantisiert), selected — in update() frisch berechnet.
var _entries: Array = []


func _ready() -> void:
	# Darf keine Maus-Events verschlucken (Targeting-Klicks muessen zu
	# main.gd durchgehen) — wie space_brackets.gd. Full-Rect im Hud-Layer.
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	# Selbst-Test (nur mit Env RAGESPACE_TACTICAL_SELFTEST) — Muster wie
	# cockpit_hud.gd; der Test ist rein synchron (keine Frame-Wartezeiten).
	if OS.get_environment("RAGESPACE_TACTICAL_SELFTEST") != "":
		var overlay_selftest := TACTICAL_SELFTEST_SCRIPT.new()
		overlay_selftest.setup(self)
		var errors: int = overlay_selftest.run()
		if errors != 0:
			push_warning("RageSpace: Tactical-Overlay-Selftest fehlgeschlagen.")


## Einmaliges Verdrahten durch main.gd (Panel + Kamera — dieselbe Instanz
## wie space_brackets/aim_overlay, keine doppelte Referenz-Pflegschaft).
func setup(panel, cam: Camera3D) -> void:
	_panel = panel
	_camera = cam


## Pro Frame von main.gd aufgerufen (direkt nach space_brackets.update()):
## Ziele projizieren, Distanzen quantisieren, nur bei sichtbarer Aenderung
## neu zeichnen. Leere Zielliste (Panel zu) — keine Ringe, kein Redraw.
func update() -> void:
	if _panel == null or _camera == null:
		return
	var targets: Array = _panel.get_bracket_targets()
	var entries: Array = []
	for i in targets.size():
		var target: Dictionary = targets[i]
		var pos: Vector3 = target.get("pos", Vector3.ZERO)
		if _camera.is_position_behind(pos):
			continue
		var screen: Vector2 = _camera.unproject_position(pos)
		# Distanz Kamera -> Ziel in Welt-Metern (f32-Positionen aus dem
		# Panel; reine Anzeige-Genauigkeit, keine Physik), quantisiert (f64).
		var dist_m := _quantize_distance(_camera.global_transform.origin.distance_to(pos))
		entries.append({
			"row_id": str(target.get("row_id", "")),
			"screen": screen,
			"dist_m": dist_m,
			"selected": bool(target.get("selected", false)),
		})
	if _entries_changed(entries):
		_entries = entries
		queue_redraw()


## Ring-Radius in px fuer eine Distanz in km — PURE Funktion (Selbst-Test):
## proportional zur Distanz (logarithmisch skaliert), geklemmt auf
## [RING_MIN_PX, RING_MAX_PX]. 0 km => RING_MIN_PX (20); negative Werte
## bleiben durch maxf(0.0, km) logarithmisch sicher; streng monoton
## steigend bis zum Clamp-Eintritt (ab ca. 1570 km).
static func ring_radius_px(dist_km: float) -> float:
	var km := maxf(0.0, dist_km)
	return clampf(RING_BASE_PX + RING_SCALE * log(1.0 + km), RING_MIN_PX, RING_MAX_PX)


## Distanz-Quantisierung wie cockpit_sensors.gd (6.6/6.7): 50-m-Stufen
## unter 10 km, 5-km-Stufen darueber — das Redraw-Gate vergleicht die
## quantisierten Werte, damit winzige Positions-/Entfernungs-Drift kein
## Flackern verursacht.
static func _quantize_distance(meters: float) -> float:
	if meters < 10000.0:
		return floorf(meters / QUANTUM_NEAR_M) * QUANTUM_NEAR_M
	return floorf(meters / QUANTUM_FAR_M) * QUANTUM_FAR_M


## Redraw-Gate: Zielmenge/Auswahl geaendert, Distanz-Sprung >= 50 m oder
## Screen-Position px-genau anders => true (dann neu zeichnen).
func _entries_changed(next: Array) -> bool:
	if next.size() != _entries.size():
		return true
	for i in next.size():
		var a: Dictionary = next[i]
		var b: Dictionary = _entries[i]
		if a.get("row_id", "") != b.get("row_id", "") or a.get("selected", false) != b.get("selected", false):
			return true
		if absf(a.get("dist_m", 0.0) - b.get("dist_m", 0.0)) >= DIST_UPDATE_EPS_M:
			return true
		var sa: Vector2 = a.get("screen", Vector2.ZERO)
		var sb: Vector2 = b.get("screen", Vector2.ZERO)
		if sa.x != sb.x or sa.y != sb.y:
			return true
	return false


func _draw() -> void:
	if _entries.is_empty():
		return
	var font := ThemeDB.fallback_font
	if font == null:
		return
	var center: Vector2 = size / 2.0
	for entry in _entries:
		var pos: Vector2 = entry.get("screen", Vector2.ZERO)
		var selected: bool = bool(entry.get("selected", false))
		var dist_km: float = float(entry.get("dist_m", 0.0)) / 1000.0
		var ring_color: Color = COLOR_SELECTED if selected else COLOR_DEFAULT
		# (3) Gepunkteter Zielvektor zwischen Screen-Zentrum und
		# projizierter Position — schwuerzer (Alpha <= 0.5), damit die
		# Welt dahinter lesbar bleibt.
		var vec_color: Color = COLOR_VECTOR_SELECTED if selected else COLOR_VECTOR
		var to_center := center - pos
		var seg_len := to_center.length()
		if seg_len > 1.0:
			var dir := to_center / seg_len
			var t := 0.0
			while t < seg_len:
				var t2 := minf(t + VECTOR_DASH_PX, seg_len)
				draw_line(pos + dir * t, pos + dir * t2, vec_color, VECTOR_WIDTH)
				t = t2 + VECTOR_GAP_PX
		# (1) Distanzring um die projizierte Position (Radius ~ Distanz).
		var radius := ring_radius_px(dist_km)
		var ring := PackedVector2Array()
		ring.resize(RING_SEGMENTS + 1)
		for i in RING_SEGMENTS + 1:
			var a := TAU * float(i) / float(RING_SEGMENTS)
			ring[i] = pos + Vector2(cos(a), sin(a)) * radius
		draw_polyline(ring, ring_color, RING_WIDTH)
		# (2) Distanz-Label unter dem Ring — format_utils-Logik (6.6:
		# AU/km/m), Theme-Fallback-Font, keine zweite Formatierung.
		var label := FORMAT_UTILS.format_distance(float(entry.get("dist_m", 0.0)))
		if label != "":
			var label_y := pos.y + radius + LABEL_OFFSET_PX
			draw_string(font, Vector2(pos.x - LABEL_WIDTH * 0.5, label_y), label, HORIZONTAL_ALIGNMENT_CENTER, LABEL_WIDTH, LABEL_FONT_SIZE, ring_color)