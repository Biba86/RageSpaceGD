extends Control
## Warp-HUD (Roadmap 6.8c, v0.1.6.28): Panel waehrend des
## server-authoritaeren Timed-Warps mit Phasen-Name (5 aktive Phasen), Warp-
## Ziel-Zeile (v0.1.6.47, Roadmap 6.8s), aktuellem Tempo
## (format_utils.format_speed), Restdistanz (format_utils.format_distance)
## und Fortschritts-Balken. Seit v0.1.6.47 (6.8s) MITTE-zentriert (statt
## Top-Center) — das Panel liegt waehrend des Warps im Blickfeld. Exakt
## dasselbe Muster wie tactical_overlay.gd (6.7): Control + _draw,
## Full-Rect-Anker im Hud-CanvasLayer, MOUSE_FILTER_IGNORE; Datenquelle ist
## warp_telemetry_received (main.gd fuehrt feed() pro Snapshot) + das Warp-
## Ziel via set_target() (overview_panel.warp_requested -> main.gd).
##
## Anti-Flicker: Tempo/Distanz werden quantisiert (50 m/s bzw. 50-m/5-km-Stufen,
## siehe _quantize_*), und queue_redraw() feuert nur, wenn sich Phase,
## quantisiertes Tempo, quantisierte Distanz oder Fortschritt (Prozent) sichtbar
## aendert.
##
## Geschlossenes Panel: Phase "idle"/"done" (oder leer) steht nicht in
## PHASE_KEYS => es wird nichts gezeichnet (main.gd fuehrt JEDE Phase, kein
## Visible-Toggling noetig — wie tactical_overlay mit leerer Zielliste).
##
## Ein Kind des Hud-CanvasLayers, kein `class_name` (headless-freundlich).
## Selbst-Test: warp_hud_selftest.gd, ausgeloest per Env-Variable
## RAGESPACE_WARP_SELFTEST in _ready() (Muster: tactical_overlay.gd).

const LOCALES := preload("res://scripts/locales.gd")
const FORMAT_UTILS := preload("res://scripts/format_utils.gd")
## Selbst-Test-Skript (kein Preload-Zirkel in Gegenrichtung — der Test greift
## Konstanten und Funktionen ueber die Instanz-Referenz zu).
const WARP_HUD_SELFTEST_SCRIPT := preload("res://scripts/warp_hud_selftest.gd")

## Phasen-Name -> Locale-Schluessel (Wire-Phase ist der Kleinbuchstaben-Name,
## siehe godot_bridge.rs WarpTelemetry). "idle"/"done" haben keinen HUD-Text
## (geschlossenes Panel), deshalb nur die 5 aktiven Phasen aligning..dropout.
const PHASE_KEYS := {
	"aligning": "hud.warp.phase_aligning",
	"accelerating": "hud.warp.phase_accelerating",
	"cruising": "hud.warp.phase_cruising",
	"decelerating": "hud.warp.phase_decelerating",
	"dropout": "hud.warp.phase_dropout",
}

## Panel-Farben (gedempftes Cyan wie tactical_overlay, dunkler Grund).
const COLOR_PANEL := Color(0.02, 0.05, 0.09, 0.72)
const COLOR_BORDER := Color(0.35, 0.95, 1.00, 0.85)
const COLOR_PHASE := Color(0.35, 0.95, 1.00, 0.95)
const COLOR_TEXT := Color(0.80, 0.88, 0.95, 0.95)
const COLOR_BAR_BG := Color(0.10, 0.16, 0.22, 0.85)
const COLOR_BAR_FILL := Color(0.35, 0.95, 1.00, 0.90)

## Panel-Layout (px): mittig zentriert (v0.1.6.47, 6.8s — vorher Top-Center
## mit PANEL_TOP = 16), feste Breite/Hoehe, innerer Rand. Hoehe 90 statt 84:
## zusaetzliche Ziel-Zeile ("Warp zu: <Name>") zwischen Phase und Values.
const PANEL_WIDTH := 380.0
const PANEL_HEIGHT := 90.0
const PANEL_PAD := 12.0

## Fontgroessen (px) fuer die Phasen-(gross) und Value-(klein)-Zeile.
const FONT_PHASE := 15
const FONT_VALUE := 12
## Fortschritts-Balken: Hoehe (px) + vertikaler Abstand zur Value-Zeile (px).
const BAR_HEIGHT := 8.0
const BAR_GAP := 8.0

## Quantisierung (Anti-Flicker, wie tactical_overlay): Tempo 50-m/s-Stufen,
## Distanz 50-m-Stufen unter 10 km / 5-km-Stufen darueber; Fortschritt in
## Prozent.
const QUANTUM_SPEED_MPS := 50.0
const QUANTUM_DIST_NEAR_M := 50.0
const QUANTUM_DIST_FAR_M := 5000.0
const PROGRESS_STEPS := 100

## Aktuelle Anzeigewerte (roh von der Bridge, via feed() aktualisiert).
var _phase := ""
var _speed_mps := 0.0
var _remaining_m := 0.0
var _progress := 0.0
## Warp-Ziel-Name (v0.1.6.47, 6.8s) — via set_target() gesetzt (Uebersichts-
## Panel: overview_panel.warp_requested -> main.gd); leer = keine Ziel-Zeile.
var _target_label := ""
## Quantisierte Signatur des zuletzt gezeichneten Zustands — Redraw nur bei
## Aenderung.
var _last_sig := ""


func _ready() -> void:
	# Darf keine Maus-Events verschlucken (Targeting-Klicks muessen zu main.gd
	# durchgehen) — wie tactical_overlay.gd. Full-Rect im Hud-Layer.
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	# Selbst-Test (nur mit Env RAGESPACE_WARP_SELFTEST) — Muster wie
	# tactical_overlay.gd; der Test ist rein synchron (keine Frame-Wartezeiten).
	if OS.get_environment("RAGESPACE_WARP_SELFTEST") != "":
		var hud_selftest := WARP_HUD_SELFTEST_SCRIPT.new()
		hud_selftest.setup(self)
		var errors: int = hud_selftest.run()
		if errors != 0:
			push_warning("RageSpace: Warp-HUD-Selftest fehlgeschlagen.")


## Pro Telemetrie-Snapshot von main.gd aufgerufen (~5 Hz): legt die rohen
## Wire-Werte ab und zeichnet nur bei sichtbarer Aenderung (quantisierte
## Signatur) neu.
func feed(phase: String, speed_mps: float, remaining_m: float, progress: float) -> void:
	_phase = phase
	_speed_mps = speed_mps
	_remaining_m = remaining_m
	_progress = progress
	var sig := _signature()
	if sig != _last_sig:
		_last_sig = sig
		queue_redraw()


## v0.1.6.47 (Roadmap 6.8s): Warp-Ziel-Name setzen ("Warp zu: <Name>").
## main.gd leitet das aus overview_panel.warp_requested weiter; leer =>
## keine Ziel-Zeile. Der Name ist Teil der Redraw-Signatur, damit ein
## Zielwechsel auch ohne Telemetrie-Aenderung sichtbar wird.
func set_target(target_name: String) -> void:
	_target_label = target_name
	var sig := _signature()
	if sig != _last_sig:
		_last_sig = sig
		queue_redraw()


## Redraw-Gate-Signatur: Phase + Warp-Ziel + quantisiertes Tempo +
## quantisierte Distanz + Fortschritt (Prozent). Pure Funktion (Selbst-Test).
func _signature() -> String:
	return "%s|%s|%d|%d|%d" % [
		_phase,
		_target_label,
		int(round(_quantize_speed(_speed_mps))),
		int(round(_quantize_distance(_remaining_m))),
		int(round(clampf(_progress, 0.0, 1.0) * float(PROGRESS_STEPS))),
	]


## Tempo-Quantisierung (Anti-Flicker): uniforme 50-m/s-Stufen — genug fuer die
## km/s-Anzeige (format_speed), ohne Flackern bei Telemetrie-Jitter.
static func _quantize_speed(mps: float) -> float:
	return floorf(mps / QUANTUM_SPEED_MPS) * QUANTUM_SPEED_MPS


## Distanz-Quantisierung wie tactical_overlay.gd (6.6/6.7): 50-m-Stufen unter
## 10 km, 5-km-Stufen darueber.
static func _quantize_distance(meters: float) -> float:
	if meters < 10000.0:
		return floorf(meters / QUANTUM_DIST_NEAR_M) * QUANTUM_DIST_NEAR_M
	return floorf(meters / QUANTUM_DIST_FAR_M) * QUANTUM_DIST_FAR_M


func _draw() -> void:
	# Geschlossenes Panel: keine Phase oder Phase nicht in PHASE_KEYS
	# (idle/done/unbekannt) — nichts zeichnen.
	if _phase == "" or not PHASE_KEYS.has(_phase):
		return
	var font := ThemeDB.fallback_font
	if font == null:
		return
	# MITTE-zentriertes Panel (v0.1.6.47, 6.8s — vorher Top-Center PANEL_TOP;
	# Grund + Rahmen).
	var panel_x := (size.x - PANEL_WIDTH) * 0.5
	var panel_y := (size.y - PANEL_HEIGHT) * 0.5
	var panel := Rect2(panel_x, panel_y, PANEL_WIDTH, PANEL_HEIGHT)
	draw_rect(panel, COLOR_PANEL, true)
	draw_rect(panel, COLOR_BORDER, false, 1.5)
	var text_w := PANEL_WIDTH - 2.0 * PANEL_PAD
	# (1) Phasen-Name (gross, cyan) — Locale-Schluessel pro Wire-Phase.
	var phase_label: String = LOCALES.t(PHASE_KEYS[_phase])
	draw_string(font, Vector2(panel_x + PANEL_PAD, panel_y + PANEL_PAD), phase_label,
			HORIZONTAL_ALIGNMENT_LEFT, text_w, FONT_PHASE, COLOR_PHASE)
	# (2) Warp-Ziel (v0.1.6.47, 6.8s): "Warp zu: <Name>" — nur wenn ein Ziel
	# gesetzt ist (overview_panel.warp_requested -> main.gd -> set_target).
	# Der Zeilen-Slot bleibt immer reserviert (feste Positionen der Folge-
	# Zeilen => kein Layout-Sprung beim ersten Ziel).
	if _target_label != "":
		var target_y := panel_y + PANEL_PAD + FONT_PHASE + 6.0
		var target_line: String = LOCALES.t("hud.warp.target", [_target_label])
		draw_string(font, Vector2(panel_x + PANEL_PAD, target_y), target_line,
				HORIZONTAL_ALIGNMENT_LEFT, text_w, FONT_VALUE, COLOR_TEXT)
	# (3) Tempo + Restdistanz (format_utils-Logik 6.6/6.7 — keine zweite
	# Formatierung), quantisiert (Anti-Flicker).
	var value_y := panel_y + PANEL_PAD + FONT_PHASE + 6.0 + FONT_VALUE + 4.0
	var value_line := FORMAT_UTILS.format_speed(_quantize_speed(_speed_mps)) + "   |   " + FORMAT_UTILS.format_distance(_quantize_distance(_remaining_m))
	draw_string(font, Vector2(panel_x + PANEL_PAD, value_y), value_line,
			HORIZONTAL_ALIGNMENT_LEFT, text_w, FONT_VALUE, COLOR_TEXT)
	# (4) Fortschritts-Balken (Grund + Fuellung, Fortschritt auf [0, 1] geklemmt).
	var bar_y := value_y + FONT_VALUE + BAR_GAP
	draw_rect(Rect2(panel_x + PANEL_PAD, bar_y, text_w, BAR_HEIGHT), COLOR_BAR_BG, true)
	var fill_w := clampf(_progress, 0.0, 1.0) * text_w
	draw_rect(Rect2(panel_x + PANEL_PAD, bar_y, fill_w, BAR_HEIGHT), COLOR_BAR_FILL, true)