extends Node
## Jump-Screen — SystemSprung-Sequenz (Roadmap 6.9d, v0.1.6.53; Nutzer-
## Video seit v0.1.6.70). Vollbild-Blendung aus (FADE_MS) -> halten bis
## start_ms + JUMP_SEQUENCE_TOTAL_MS -> einblenden (FADE_MS).
##
## v0.1.6.70: Die 6.9d-Schwarzblende ist jetzt ein Nutzer-Video
## (Hyperraum-Streaks; systemsprung.mp4 -> Theora-.ogv — Godot kann kein
## H.264!) als VideoStreamPlayer-Overlay. Der schwarze ColorRect bleibt
## als Fallback UNTERLIEGEN liegen: kann das Video keine Frames liefern
## (fehlt/defekt/Dekodier-Fehler), bleibt der Screen schwarz wie in 6.9d
## — das Spiel darf nie ohne Blendung hängen. (Godot 4.8 hat KEIN
## Loading-Fehler-Signal am VideoStreamPlayer — per ClassDB verifiziert,
## nur `finished`/`ready`; der Fallback ist daher strukturell: die
## Video-Ebene bleibt einfach transparent über dem Schwarz.) Der Server
## teleportiert bei ActivateStargate SOFORT (6.9a); das Overlay deckt den
## Snapshot-Switch visuell ab — es verschiebt nichts.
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
## Blendung muss den kompletten Screen decken.
const OVERLAY_LAYER := 100
## Nutzer-Video (v0.1.6.70): Theora-Konvertierung der Nutzer-Quelle
## systemsprung.mp4 (H.264 — Godot kann das nicht abspielen):
## ffmpeg -t 5 -c:v libtheora -q:v 7 -b:v 3M -vf "scale=1280:-2"
## -c:a libvorbis -b:a 128k. Exakt 5 s = Halte-Phase 1:1 — kein Loop,
## keine Laufzeit-Trim-Logik.
## WHY Pfad-Konstante + Runtime-Load (Exists-Guard in _ensure_overlay)
## statt preload(): ein preload() auf eine fehlende/defekte Datei liesse
## das Skript bereits am Parse-Tag scheitern (Start-Crash) — der Prompt
## verlangt aber "das Spiel darf nicht ohne Blendung hängen" + den
## Fallback-Testcase "Datei testweise weg -> schwarzer Screen wie 6.9d".
## Mit ResourceLoader.exists() bleibt das Spiel bei fehlender .ogv
## bootfaehig: die Video-Ebene bleibt ohne Stream (play()/stop() = No-op)
## und der schwarze ColorRect-Fallback unten traegt die Sequenz. Der
## Asset-Pfad ist committet (godot/assets/video/systemsprung.ogv), im
## Normalpfad laedt der Load immer.
const JUMP_VIDEO_PATH := "res://assets/video/systemsprung.ogv"

## Main-Szene (Context) — ungetypt (main.gd hat keinen class_name; Muster
## wie stargate_jump_controller.gd).
var _main = null
## Vollbild-schwarzer Fallback (Original 6.9d) — UNTERE Ebene der
## CanvasLayer; bleibt als Blendungs-Koerper stehen, wenn das Video keine
## Frames liefert (struktureller Fallback, siehe Header).
var _fallback: ColorRect = null
## Video-Overlay (Theora-Hyperraum-Streaks, v0.1.6.70) — OBERE Ebene;
## wird von setup() gebaut (idempotent ueber _ensure_overlay).
var _video: VideoStreamPlayer = null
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
	_fallback.visible = true
	_fallback.modulate.a = 0.0
	_video.visible = true
	_video.modulate.a = 0.0
	# Video startet mit dem Halte-Beginn (Sequenz-Start); 5-s-Clip und
	# 5-s-Halte sind 1:1 — kein Loop. Wiederholte Spruenge: stop()
	# (Wiedergabe + Audio aus) + Reset auf 0:00 + play() — der explizite
	# Positions-Reset garantiert den Neustart ab Anfang, unabhaengig von
	# den play()/stop()-Neustart-Semantics von Godot 4.8. Ohne Stream
	# (fehlende .ogv, Exists-Guard) uebersprungen: der schwarze Fallback
	# traegt die Sequenz, der 5000-ms-Timer laeuft unabhaengig davon.
	if _video.stream != null:
		_video.stop()
		_video.stream_position = 0.0
		_video.play()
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
	if _video != null:
		return
	var layer := CanvasLayer.new()
	layer.name = "JumpScreenLayer"
	layer.layer = OVERLAY_LAYER
	add_child(layer)
	# Fallback (UNTERE Ebene, Original 6.9d): schwarze Vollflaeche — bleibt
	# als Blendungs-Koerper stehen, wenn das Video keine Frames liefern kann
	# (struktureller Fallback; Godot 4.8 hat kein Loading-Fehler-Signal,
	# WHY im Header).
	_fallback = ColorRect.new()
	_fallback.name = "JumpScreenFade"
	_fallback.color = Color(0, 0, 0, 1)
	# Darf die UI waehrend der Sequenz NICHT blockieren (keine
	# klick-schluckende Flaeche).
	_fallback.mouse_filter = Control.MOUSE_FILTER_IGNORE
	layer.add_child(_fallback)
	_fallback.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	_fallback.visible = false
	_fallback.modulate.a = 0.0
	# Video (OBERE Ebene): Theora-.ogv. expand=true streckt den 16:9-Clip
	# ueber die Vollbild-Rect (Cover-Skalierung fuer 16:9-/16:10-Fenster —
	# Minimalvariante gem. Prompt; die Streaks sind abstrakt, leichte
	# Aspect-Verzerrung ist vertretbar). loop=false: 5-s-Clip + 5-s-Halte
	# ist 1:1, kein Loop.
	_video = VideoStreamPlayer.new()
	_video.name = "JumpScreenVideo"
	# Runtime-Load mit Exists-Guard (WHY JUMP_VIDEO_PATH): fehlt/defekt die
	# .ogv, bleibt der Stream null — der schwarze Fallback unten uebernimmt.
	if ResourceLoader.exists(JUMP_VIDEO_PATH):
		_video.stream = load(JUMP_VIDEO_PATH)
	_video.expand = true
	_video.loop = false
	_video.mouse_filter = Control.MOUSE_FILTER_IGNORE
	layer.add_child(_video)
	_video.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	_video.visible = false
	_video.modulate.a = 0.0


## Fade-Tween: 0 -> 1 ueber FADE_MS, halten bis start +
## JUMP_SEQUENCE_TOTAL_MS, 1 -> 0 ueber FADE_MS. Tween-Handle-Disziplin:
## alte Tweens killen, bevor ein neuer startet (Spec) — sonst liefen
## zwei Blendungen parallel.
func _start_tween() -> void:
	_kill_tween()
	_tween = create_tween()
	# Fade-Logik 1:1 aus 6.9d (ColorRect modulate:a) — jetzt via
	# _apply_fade auf BEIDE Overlay-Ebenen: Der Fallback trug den Fade in
	# 6.9d; bei der Zwei-Ebenen-Struktur (Video ueber Fallback) muessen
	# beide synchron blenden (WHY unten).
	_tween.tween_method(_apply_fade, 0.0, 1.0, FADE_MS / 1000.0)
	# Halte-Phase endet bei start + 5000 (User-Vorgabe): die Fade-out-Zeit
	# ist abgezogen — Gesamtlaufzeit 5,6 s (0,6 + 4,4 + 0,6), passend zur
	# _process-Ende-Pruefung.
	_tween.tween_interval(maxf(0.0, (JUMP_SEQUENCE_TOTAL_MS - FADE_MS) / 1000.0))
	_tween.tween_method(_apply_fade, 1.0, 0.0, FADE_MS / 1000.0)
	_tween.tween_callback(_reset_state)


## Fade-Renderer: wendet Alpha auf BEIDE Ebenen an (Video + schwarzer
## Fallback). WHY Methode statt tween_property auf einen Knoten: 6.9d
## blendete den ColorRect; das Video-Overlay muss identisch mitblenden und
## der Fallback MUSS mit ausblenden (sonst bliebe nach dem Fade der
## schwarze Screen stehen). Eine Autoritaet = ein Callback.
func _apply_fade(alpha: float) -> void:
	if _fallback != null:
		_fallback.modulate.a = alpha
	if _video != null:
		_video.modulate.a = alpha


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
	if _video != null:
		# Wiedergabe + Audio STOPPEN (sonst lief der Streaks-Ton nach dem
		# Fade weiter — abort(), Tween-Ende und _process-Ende laufen hier
		# alle durch).
		_video.stop()
		_video.visible = false
		_video.modulate.a = 0.0
	if _fallback != null:
		_fallback.visible = false
		_fallback.modulate.a = 0.0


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
	errors += _check(_fallback != null and _fallback.visible, "begin(): Fallback sichtbar")
	errors += _check(_video != null and _video.visible, "begin(): Video sichtbar")
	# v0.1.6.70: Overlay-Struktur — VideoStreamPlayer (mit .ogv-Stream)
	# ueber dem schwarzen ColorRect-Fallback (Prompt-Testcase).
	errors += _check(_video != null and _video.stream != null, "Overlay: VideoStreamPlayer mit .ogv-Stream (Runtime-Load)")
	errors += _check(_fallback != null, "Overlay: ColorRect-Fallback existiert")
	# begin() bei bereits aktiver Sequenz = No-op (kein Restart/Doppel-Sprung).
	var start_before := _start_ms
	begin()
	errors += _check(is_active(), "begin() #2: bleibt aktiv")
	errors += _check(_start_ms == start_before, "begin() #2: kein Restart (Startzeit stabil)")
	# abort() resetet hart (Server-Ablehnung/Trennung): Overlay sofort aus.
	abort()
	errors += _check(not is_active(), "abort(): Sequenz inaktiv")
	errors += _check(_start_ms == 0, "abort(): Startzeit verworfen")
	errors += _check(_fallback != null and not _fallback.visible, "abort(): Fallback sofort unsichtbar")
	errors += _check(_video != null and not _video.visible, "abort(): Video sofort unsichtbar")
	# Zeitsemantik OHNE Tween: _start_ms in die Vergangenheit ruecken —
	# _process muss die Sequenz nach JUMP_SEQUENCE_TOTAL_MS + FADE_MS
	# beenden (State-Felder als Autoritaet).
	begin()
	_start_ms = Time.get_ticks_msec() - (JUMP_SEQUENCE_TOTAL_MS + FADE_MS + 1)
	_process(0.0)
	errors += _check(not is_active(), "Sequenz-Ende: _process beendet nach Totalzeit")
	errors += _check(_fallback != null and not _fallback.visible, "Sequenz-Ende: Fallback unsichtbar")
	errors += _check(_video != null and not _video.visible, "Sequenz-Ende: Video unsichtbar")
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