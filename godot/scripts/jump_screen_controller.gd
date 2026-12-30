extends Node
## Jump-Screen — Schwarzblende-Platzhalter fuer Sprungtor-Spruenge
## (Roadmap 6.9d, v0.1.6.53). Vollbild-Blendung aus (FADE_MS) -> halten bis
## start_ms + JUMP_SEQUENCE_TOTAL_MS -> einblenden (FADE_MS). Platzhalter
## fuer die spaetere Jump-Animation: Der Server teleportiert bei
## ActivateStargate SOFORT (6.9a), die Schwarzblende deckt den
## Snapshot-Switch visuell ab — sie verschiebt nichts (eine spaetere
## Animation ersetzt nur den Tween-Koerper).
##
## WHY Start bei Klick (nicht bei WarpResult): Der Snapshot-Switch
## passiert VOR dem Ergebnis-Eingang — die Blendung muss FRUEHER laufen
## als die Quittung (Verdrahtung in main.gd::_on_jump_requested).
##
## Die Zeit-Semantik lebt in den State-Feldern (_active/_start_ms) als
## Autoritaet; der Tween ist nur der Renderer — so bleibt die Sequenz
## ohne laufenden Tween testbar (Selbst-Test unten) und robust gegen
## Tween-Kill/Pause (_process ist die Zeitsicherheit).
##
## Modul-Muster wie stargate_jump_controller.gd (6.9c): .new() ->
## add_child() -> setup(main); kein `class_name`; main.tscn bleibt
## unangetastet (das Overlay wird per Code erzeugt).

const JUMP_SEQUENCE_TOTAL_MS := 5000
const FADE_MS := 600
## Ueber allem (Hud, Vignette, Warp-Streaks mit Layer 11) — die
## Schwarzblende muss den kompletten Screen decken.
const OVERLAY_LAYER := 100

## Main-Szene (Context) — ungetypt (main.gd hat keinen class_name; Muster
## wie stargate_jump_controller.gd).
var _main = null
## Vollbild-schwarzer ColorRect auf eigener CanvasLayer (baut setup()).
var _overlay: ColorRect = null
## Handle des laufenden Fade-Tweens (wird bei abort/Sequenz-Ende gekillt —
## Tween-Handle-Disziplin, Spec).
var _tween: Tween = null
## True, solange die Schwarzblenden-Sequenz laeuft.
var _active: bool = false
## Sequenz-Start (Epoch-ms) — Zeit-Autoritaet fuer _process.
var _start_ms: int = 0


func _ready() -> void:
	# Selbst-Test (nur mit Env RAGESPACE_JUMPScreen_SELFTEST; Muster
	# cockpit_hud.gd:110). Laeuft VOR setup() — begin() baut das Overlay
	# dann lazy (_ensure_overlay), damit die State-Feld-Autoritaet ohne
	# laufenden Tween testbar bleibt.
	if OS.get_environment("RAGESPACE_JUMPScreen_SELFTEST") != "":
		if self_test() != 0:
			push_warning("RageSpace: Jump-Screen-Selftest fehlgeschlagen.")


## Setzt den Context (main.gd) — wird nach dem add_child() aufgerufen
## (Projekt-Muster: .new() -> add_child -> setup). Baut das Overlay
## (idempotent).
func setup(main_node) -> void:
	_main = main_node
	_ensure_overlay()


## Startet die Schwarzblenden-Sequenz (aufrufend aus main.gd::_on_jump_
## requested — bei Klick, nicht bei WarpResult; WHY oben). Kein Restart
## solange die Sequenz laeuft (Doppel-Klick-Schutz).
func begin() -> void:
	if _active:
		return
	_ensure_overlay()
	_active = true
	_start_ms = Time.get_ticks_msec()
	_overlay.visible = true
	_overlay.modulate.a = 0.0
	_start_tween()


## Harter Abbruch (Server-Ablehnung/Trennung): Schwarzblende SOFORT
## beenden — sonst bliebe der Screen bis zu 5,6 s dunkel, obwohl gar
## nicht gesprungen wurde.
func abort() -> void:
	_reset_state()


## True, solange die Sequenz laeuft (Doppel-Sprung-Schutz in main.gd).
func is_active() -> bool:
	return _active


func _process(_delta: float) -> void:
	if not _active:
		return
	# Sequenz-Ende ueber die State-Felder (Autoritaet), NICHT ueber den
	# Tween-Callback: Der Tween ist nur der Renderer — so bleibt die
	# Zeitsemantik headless/ohne laufenden Tween testbar (Selbst-Test) und
	# ueberlebt Tween-Kill/Pause. Gesamtzeit = Halte-Ende (start + 5000) +
	# Fade-out (600) — identisch zur Tween-Laufzeit.
	if Time.get_ticks_msec() >= _start_ms + JUMP_SEQUENCE_TOTAL_MS + FADE_MS:
		_reset_state()


## Idempotenter Overlay-Aufbau: setup() (Produktion) und begin() (Selbst-
## Test laeuft vor setup) rufen das auf. Projekt-Regel: add_child VOR der
## Anker-Setzung (Node zuerst im SceneTree).
func _ensure_overlay() -> void:
	if _overlay != null:
		return
	var layer := CanvasLayer.new()
	layer.name = "JumpScreenLayer"
	layer.layer = OVERLAY_LAYER
	add_child(layer)
	_overlay = ColorRect.new()
	_overlay.name = "JumpScreenFade"
	_overlay.color = Color(0, 0, 0, 1)
	# Darf die UI waehrend der Sequenz NICHT blockieren (keine
	# klick-schluckende Flaeche).
	_overlay.mouse_filter = Control.MOUSE_FILTER_IGNORE
	layer.add_child(_overlay)
	_overlay.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	_overlay.visible = false
	_overlay.modulate.a = 0.0


## Fade-Tween: 0 -> 1 ueber FADE_MS, halten bis start +
## JUMP_SEQUENCE_TOTAL_MS, 1 -> 0 ueber FADE_MS. Tween-Handle-Disziplin:
## alte Tweens killen, bevor ein neuer startet (Spec) — sonst liefen
## zwei Blendungen parallel.
func _start_tween() -> void:
	_kill_tween()
	_tween = create_tween()
	_tween.tween_property(_overlay, "modulate:a", 1.0, FADE_MS / 1000.0)
	# Halte-Phase endet bei start + 5000 (User-Vorgabe): die Fade-out-Zeit
	# ist abgezogen — Gesamtlaufzeit 5,6 s (0,6 + 4,4 + 0,6), passend zur
	# _process-Ende-Pruefung.
	_tween.tween_interval(maxf(0.0, (JUMP_SEQUENCE_TOTAL_MS - FADE_MS) / 1000.0))
	_tween.tween_property(_overlay, "modulate:a", 0.0, FADE_MS / 1000.0)
	_tween.tween_callback(_reset_state)


func _kill_tween() -> void:
	if _tween != null:
		_tween.kill()
		_tween = null


## Idempotentes Sequenz-Ende: laeuft per Tween-Callback, _process
## (Zeitsicherheit) und abort() alike — resetzt Zustand UND verbirgt das
## Overlay.
func _reset_state() -> void:
	_kill_tween()
	_active = false
	_start_ms = 0
	if _overlay != null:
		_overlay.visible = false
		_overlay.modulate.a = 0.0


## Selbst-Test (env-gated, siehe _ready): prueft die State-Felder als
## Autoritaet — der Tween laeuft hier zwar parallel, ist fuer die Asserts
## aber egal (Zeitsemantik OHNE Tween: _start_ms in die Vergangenheit
## ruecken und _process direkt aufrufen).
func self_test() -> int:
	var errors := 0
	# begin() setzt den Zustand (Startzeit + aktiv + Overlay sichtbar).
	begin()
	errors += _check(is_active(), "begin(): Sequenz aktiv")
	errors += _check(_start_ms > 0, "begin(): Startzeitpunkt gesetzt")
	errors += _check(_overlay != null and _overlay.visible, "begin(): Overlay sichtbar")
	# begin() bei bereits aktiver Sequenz = No-op (kein Restart/Doppel-Sprung).
	var start_before := _start_ms
	begin()
	errors += _check(is_active(), "begin() #2: bleibt aktiv")
	errors += _check(_start_ms == start_before, "begin() #2: kein Restart (Startzeit stabil)")
	# abort() resetet hart (Server-Ablehnung/Trennung): Overlay sofort aus.
	abort()
	errors += _check(not is_active(), "abort(): Sequenz inaktiv")
	errors += _check(_start_ms == 0, "abort(): Startzeit verworfen")
	errors += _check(_overlay != null and not _overlay.visible, "abort(): Overlay sofort unsichtbar")
	# Zeitsemantik OHNE Tween: _start_ms in die Vergangenheit ruecken —
	# _process muss die Sequenz nach JUMP_SEQUENCE_TOTAL_MS + FADE_MS
	# beenden (State-Felder als Autoritaet).
	begin()
	_start_ms = Time.get_ticks_msec() - (JUMP_SEQUENCE_TOTAL_MS + FADE_MS + 1)
	_process(0.0)
	errors += _check(not is_active(), "Sequenz-Ende: _process beendet nach Totalzeit")
	errors += _check(_overlay != null and not _overlay.visible, "Sequenz-Ende: Overlay unsichtbar")
	# Frueh vor Ende: _process aendert NICHTS (Haltephase).
	begin()
	_process(0.0)
	errors += _check(is_active(), "Haltephase: _process laeuft weiter")
	abort()
	print("[JUMP-SCREEN-SELFTEST] Fehler: %d" % errors)
	return errors


func _check(condition: bool, label: String) -> int:
	if not condition:
		print("[JUMP-SCREEN-SELFTEST] FEHLER: %s" % label)
		return 1
	return 0