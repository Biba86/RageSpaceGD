extends RefCounted
## Selbst-Test fuer die telemetrie-gesteuerte Exit-State-Machine
## (warp_exit_state_machine.gd; v0.1.6.75, Prompt warp_exit_telemetry).
## Env-Gate RAGESPACE_WARP_EXIT_SELFTEST=1 (Hook main.gd::_ready, Muster
## RAGESPACE_WARP_SELFTEST in warp_hud.gd). Aufruf: new() -> run() — rein
## synchron + deterministisch (alle Zeiten als Parameter gereicht, keine
## Wanduhr ausser der Integrations-Gruppe 11, die die warp_fx-Clock wie
## warp_hud_selftest Gruppe (12) injiziert). KEIN add_child noetig
## (RefCounted). Preload-Vertraeglichkeit: KEIN der Module unter Test
## preloaded diesen Selbst-Test (der Zirkel-Grund bei warp_hud_selftest
## entfaellt) — SM/Weights/FX/Preview werden direkt geladen.
## Ausgabeformat stabil: "[WARP-EXIT-SELFTEST] Fehler: N" (0 = alles gruen,
## Log-Scraping wie bei den uebrigen Selbst-Tests).

const EXIT_SM := preload("res://scripts/warp_exit_state_machine.gd")
const WARP_FX := preload("res://scripts/warp_fx.gd")
const WARP_EXIT_PREVIEW := preload("res://scripts/warp_exit_preview.gd")
const VISUAL_WEIGHTS := preload("res://scripts/warp_visual_weights.gd")

## Warp-Tempo der Simulation: dieselbe 3-AU/s-Referenz wie das Preview.
const SIM_V_WARP_MPS := WARP_EXIT_PREVIEW.SIM_V_MAX_MPS

## Tick-Marge (s): Rand-Ticks (bu/ru landen GENAU auf 1,0) sind f64-
## unsicher (z. B. ist (2.4+0.35+0.15)-2.75 != 0.15 exakt) — 1 ms Marge
## garantiert Blend-/Sequenz-Completion. In Produktion bekommt die SM
## Frame-Ticks der Wanduhr, dort sind Randfaelle egal.
const T_EPS := 0.001

var _errors := 0


## Laeuft alle Pruef-Gruppen durch; Rueckgabe = Fehleranzahl (0 = gruen).
func run() -> int:
	_errors = 0
	_group1_fresh()
	_group2_buildup()
	_group3_cruise_hold()
	_group4_speed_confirm()
	_group5_single_exit()
	_group6_seamless_gates()
	_group7_stale_timeout()
	_group8_second_warp()
	_group9_fadeout_takeover()
	_group10_reset()
	_group11_external_timing_fx()
	_group12_preview_sim()
	_group13_determinism()
	print("[WARP-EXIT-SELFTEST] Fehler: %d" % _errors)
	return _errors


func _check(condition: bool, label: String) -> int:
	if not condition:
		print("[WARP-EXIT-SELFTEST] FEHLER: %s" % label)
		return 1
	return 0


## (1) Frischer Zustand + idle/''/aligning-Feeds starten nichts.
func _group1_fresh() -> void:
	var sm = EXIT_SM.new()
	_errors += _check(sm.state_name() == EXIT_SM.STATE_IDLE, "(1) frischer Zustand = idle")
	_errors += _check(sm.t_frac() == 0.0, "(1) t_frac startet bei 0")
	_errors += _check(not sm.is_active(), "(1) frischer Zustand ist nicht aktiv")
	_errors += _check(not sm.consume_stop(), "(1) kein Stop-Pending")
	_errors += _check(sm.remaining_delay_s() == 0.0, "(1) keine Rest-Verzoegerung")
	sm.feed("idle", 0.0, 0.0)
	sm.feed("", 0.0, 1.0)
	sm.feed("aligning", 0.0, 1.5)
	sm.tick(2.0)
	_errors += _check(sm.state_name() == EXIT_SM.STATE_IDLE, "(1) idle/''/aligning-Feeds starten keinen Warp")
	_errors += _check(sm.t_frac() == 0.0, "(1) idle-Feed laedt t_frac nicht")


## (2) Aufbau-Rampe erreicht Cruise exakt auf CRUISE_T; Blitz-1-Fenster
## (6.71.1-Abnahmekriterium: Anstieg->Blitz in den ersten ~2 s).
func _group2_buildup() -> void:
	var sm = EXIT_SM.new()
	sm.feed("accelerating", 0.0, 0.0)
	_errors += _check(sm.state_name() == EXIT_SM.STATE_BUILDUP, "(2) erste aktive Phase -> buildup")
	_errors += _check(sm.is_active(), "(2) buildup ist aktiv (Glue startet den Effekt)")
	sm.tick(0.0)
	_errors += _check(sm.t_frac() == 0.0, "(2) buildup startet bei t_frac 0")
	sm.tick(EXIT_SM.BUILDUP_S * 0.5)
	_errors += _check(absf(sm.t_frac() - EXIT_SM.CRUISE_T * 0.5) < 1e-6, "(2) Rampe ist linear zur halben BUILDUP_S")
	sm.tick(EXIT_SM.BUILDUP_S)
	_errors += _check(sm.state_name() == EXIT_SM.STATE_CRUISE, "(2) nach BUILDUP_S -> cruise")
	_errors += _check(sm.t_frac() == EXIT_SM.CRUISE_T, "(2) cruise haelt exakt auf CRUISE_T")
	# Blitz-1-Peak-Scan ueber die ersten 2 s (frame-genau getaktet — die
	# 5-Hz-Telemetrie des echten Spiels ist hier bewusst nicht beteiligt).
	var sm2 = EXIT_SM.new()
	sm2.feed("accelerating", 0.0, 0.0)
	var peak := 0.0
	var peak_t := -1.0
	for i in range(41):
		var t := float(i) * 0.05
		sm2.tick(t)
		var w1 := VISUAL_WEIGHTS.flash1_intensity(sm2.t_frac())
		if w1 > peak:
			peak = w1
			peak_t = t
	_errors += _check(peak > 0.9, "(2) Blitz-1-Peak wird im Aufbau erreicht (%.2f)" % peak)
	_errors += _check(peak_t >= 0.0 and peak_t <= 2.0, "(2) Blitz-1-Peak in den ersten 2 s (t=%.2f s)" % peak_t)


## (3) 20 s Cruise mit 5-Hz-Telemetrie: t_frac driftet NICHT, kein frueher
## Blitz 2, Plasma voll — der Tunnel besteht, der Exit kommt nur von feed().
func _group3_cruise_hold() -> void:
	var sm = EXIT_SM.new()
	sm.feed("cruising", SIM_V_WARP_MPS, 0.0)
	sm.tick(EXIT_SM.BUILDUP_S)
	_errors += _check(sm.state_name() == EXIT_SM.STATE_CRUISE, "(3) Test-Praemisse: cruise nach BUILDUP_S")
	for i in range(100):
		var t := EXIT_SM.BUILDUP_S + float(i) * 0.2
		sm.feed("cruising", SIM_V_WARP_MPS, t)
		sm.tick(t)
	_errors += _check(sm.state_name() == EXIT_SM.STATE_CRUISE, "(3) 20 s Cruise -> bleibt cruise")
	_errors += _check(sm.t_frac() == EXIT_SM.CRUISE_T, "(3) t_frac driftet nicht (Tunnel besteht)")
	_errors += _check(VISUAL_WEIGHTS.flash2_intensity(sm.t_frac()) == 0.0, "(3) kein frueher Blitz 2 waehrend cruise")
	_errors += _check(VISUAL_WEIGHTS.plasma_intensity(sm.t_frac()) > 0.9, "(3) Plasma voll im Tunnel (Layer bleibt)")


## (4) Tempo-Bestaetigung: was_fast-Latch (bei Warp-Beginn ist v ~0),
## Phasen-Gate (aligning/accelerating bestaetigen nie), Commitment.
func _group4_speed_confirm() -> void:
	# (a) Latch: erst NACH einem Sample ueber der Schwelle darf ein Sample
	# <= Schwelle den Dropout bestaetigen.
	var sm = EXIT_SM.new()
	sm.feed("cruising", 90.0, 0.0)
	sm.tick(EXIT_SM.BUILDUP_S)
	_errors += _check(sm.state_name() == EXIT_SM.STATE_CRUISE, "(4) cruise ohne was_fast-Latch")
	sm.feed("cruising", 90.0, 2.2)
	_errors += _check(sm.state_name() == EXIT_SM.STATE_CRUISE, "(4) 90 m/s ohne was_fast -> KEIN Exit (Latch greift)")
	sm.feed("cruising", SIM_V_WARP_MPS, 2.4)
	_errors += _check(sm.state_name() == EXIT_SM.STATE_CRUISE, "(4) Warp-Tempo -> kein Exit")
	sm.feed("cruising", 95.0, 2.6)
	_errors += _check(sm.state_name() == EXIT_SM.STATE_COOLDOWN, "(4) <=100 m/s NACH was_fast -> cooldown")
	# (b) Phasen-Gate: accelerating bestaetigt NIE ueber Tempo.
	var sm2 = EXIT_SM.new()
	sm2.feed("accelerating", 50.0, 0.0)
	sm2.feed("accelerating", 50.0, 0.5)
	_errors += _check(sm2.state_name() == EXIT_SM.STATE_BUILDUP, "(4) accelerating@50 m/s -> kein Exit (Phasen-Gate)")
	sm2.tick(EXIT_SM.BUILDUP_S)
	sm2.feed("cruising", SIM_V_WARP_MPS, 2.2)
	sm2.feed("decelerating", 90.0, 2.4)
	_errors += _check(sm2.state_name() == EXIT_SM.STATE_COOLDOWN, "(4) decelerating@90 nach was_fast -> cooldown")
	# (c) Commitment: Jitter um die Schwelle pfeift den Exit nicht zurueck.
	sm.feed("cruising", 110.0, 2.8)
	sm.feed("cruising", 90.0, 3.0)
	_errors += _check(sm.state_name() == EXIT_SM.STATE_COOLDOWN, "(4) cooldown ist commited (Jitter pfeift nicht zurueck)")
## (5) Kern: dropout/done-Bestaetigung loest GENAU EINEN Exit aus;
## t_frac friert im Cooldown ein; der Stop-Vertrag feuert genau einmal
## am Sequenz-Ende.
func _group5_single_exit() -> void:
	var sm = EXIT_SM.new()
	sm.feed("cruising", SIM_V_WARP_MPS, 0.0)
	sm.tick(EXIT_SM.BUILDUP_S)
	sm.feed("cruising", SIM_V_WARP_MPS, 2.2)
	var t_confirm := 2.4
	sm.feed("decelerating", 95.0, t_confirm)
	_errors += _check(sm.state_name() == EXIT_SM.STATE_COOLDOWN, "(5) decelerating@95 nach was_fast -> cooldown")
	_errors += _check(not sm.consume_stop(), "(5) kein Stop-Pending im Cooldown")
	sm.tick(t_confirm)
	_errors += _check(sm.t_frac() == EXIT_SM.CRUISE_T, "(5) t_frac friert im Cooldown ein")
	_errors += _check(absf(sm.remaining_delay_s() - EXIT_SM.EXIT_DELAY_S) < 1e-6, "(5) Rest-Verzoegerung = EXIT_DELAY_S direkt nach der Bestaetigung")
	sm.tick(t_confirm + EXIT_SM.EXIT_DELAY_S * 0.5)
	_errors += _check(absf(sm.remaining_delay_s() - EXIT_SM.EXIT_DELAY_S * 0.5) < 1e-6, "(5) Rest-Verzoegerung zaehlt herunter")
	_errors += _check(sm.state_name() == EXIT_SM.STATE_COOLDOWN, "(5) Mid-Delay bleibt Cooldown")
	sm.tick(t_confirm + EXIT_SM.EXIT_DELAY_S)
	_errors += _check(sm.state_name() == EXIT_SM.STATE_FADEOUT, "(5) nach EXIT_DELAY_S -> fadeout (DER eine Exit)")
	_errors += _check(sm.remaining_delay_s() == 0.0, "(5) Delay aufgebraucht (0 ausserhalb Cooldown)")
	var t_ramp0 := t_confirm + EXIT_SM.EXIT_DELAY_S + EXIT_SM.FADE_BLEND_S + T_EPS
	sm.tick(t_ramp0)
	_errors += _check(sm.t_frac() == EXIT_SM.FADE_GATE_T, "(5) Blend landet exakt auf FADE_GATE_T")
	sm.tick(t_ramp0 + EXIT_SM.EXIT_SEQ_S * 0.5)
	_errors += _check(sm.state_name() == EXIT_SM.STATE_FADEOUT, "(5) Sequenz laeuft, noch nicht done")
	_errors += _check(not sm.consume_stop(), "(5) Stop mid-Sequenz nicht faellig")
	sm.tick(t_ramp0 + EXIT_SM.EXIT_SEQ_S + T_EPS)
	_errors += _check(sm.state_name() == EXIT_SM.STATE_DONE, "(5) nach EXIT_SEQ_S -> done")
	_errors += _check(sm.consume_stop(), "(5) Stop faellig genau einmal am Sequenz-Ende")
	_errors += _check(not sm.consume_stop(), "(5) Stop consumed (kein zweiter Stop)")
	# Phasen-Bestaetigung (done) ist der Primaer-Pfad: die Server-Semantik
	# sagt, das Tempo faellt nicht UNTER die Schwelle — es erreicht sie nur.
	var sm2 = EXIT_SM.new()
	sm2.feed("cruising", SIM_V_WARP_MPS, 0.0)
	sm2.tick(EXIT_SM.BUILDUP_S)
	sm2.feed("done", 100.0, 2.2)
	_errors += _check(sm2.state_name() == EXIT_SM.STATE_COOLDOWN, "(5) done@100 m/s -> cooldown (Phasen-Pfad, ohne was_fast)")
	sm2.tick(2.2 + EXIT_SM.EXIT_DELAY_S)
	var t2 := 2.2 + EXIT_SM.EXIT_DELAY_S + EXIT_SM.FADE_BLEND_S + T_EPS
	sm2.tick(t2)
	sm2.tick(t2 + EXIT_SM.EXIT_SEQ_S + T_EPS)
	_errors += _check(sm2.state_name() == EXIT_SM.STATE_DONE, "(5) done-Pfad laeuft durch")
	_errors += _check(sm2.consume_stop(), "(5) done-Pfad endet im Stop-Vertrag")


## (6) Nahtlose Gates: CRUISE_T/FADE_GATE_T sind aus den Weights
## abgeleitet (§8-Vertrag — keine zweite Timeline); ALLE 7 Layer-
## Gewichte sind an beiden Gates IDENTISCH => der Blend ist visuell
## ein No-op; die Exit-Sequenz laeuft FADE_GATE_T -> 1,0.
func _group6_seamless_gates() -> void:
	_errors += _check(EXIT_SM.CRUISE_T == VISUAL_WEIGHTS.FLASH1_FADE_END, "(6) CRUISE_T-Anker = FLASH1_FADE_END")
	_errors += _check(EXIT_SM.FADE_GATE_T == VISUAL_WEIGHTS.FLASH2_ATTACK_START, "(6) FADE_GATE_T-Anker = FLASH2_ATTACK_START")
	var w_cruise: Dictionary = VISUAL_WEIGHTS.all_weights(EXIT_SM.CRUISE_T)
	var w_gate: Dictionary = VISUAL_WEIGHTS.all_weights(EXIT_SM.FADE_GATE_T)
	var seamless_ok := true
	for key in w_cruise:
		seamless_ok = seamless_ok and is_equal_approx(float(w_cruise[key]), float(w_gate[key]))
	_errors += _check(seamless_ok, "(6) alle 7 Gewichte an beiden Gates identisch (nahtloser Blend)")
	var sm = EXIT_SM.new()
	sm.feed("cruising", SIM_V_WARP_MPS, 0.0)
	sm.tick(EXIT_SM.BUILDUP_S)
	_errors += _check(sm.t_frac() == EXIT_SM.CRUISE_T, "(6) Cruise haelt auf CRUISE_T")
	_errors += _check(VISUAL_WEIGHTS.flash2_intensity(sm.t_frac()) == 0.0, "(6) Blitz 2 exakt 0 in der Cruise")
	sm.feed("dropout", 100.0, 2.2)
	sm.tick(2.2 + EXIT_SM.EXIT_DELAY_S)
	_errors += _check(sm.t_frac() >= EXIT_SM.CRUISE_T, "(6) Fadeout startet bei/frueher als CRUISE_T")
	var t_blend := 2.2 + EXIT_SM.EXIT_DELAY_S + EXIT_SM.FADE_BLEND_S + T_EPS
	sm.tick(t_blend)
	_errors += _check(sm.t_frac() == EXIT_SM.FADE_GATE_T, "(6) Blend landet exakt auf FADE_GATE_T")
	sm.tick(t_blend + EXIT_SM.EXIT_SEQ_S + T_EPS)
	_errors += _check(sm.t_frac() == 1.0, "(6) Exit-Sequenz endet bei 1,0")


## (7) Stale-Timeout: nur NICHT bestaetigte aktive Zustaende brechen ab
## (CancelWarpCommand sendet keine End-Telemetrie); bestaetigte Laeufe
## (cooldown/fadeout) werden nie abgebrochen.
func _group7_stale_timeout() -> void:
	var sm = EXIT_SM.new()
	sm.feed("cruising", SIM_V_WARP_MPS, 0.0)
	sm.tick(EXIT_SM.BUILDUP_S)
	_errors += _check(sm.state_name() == EXIT_SM.STATE_CRUISE, "(7) Test-Praemisse: cruise")
	sm.tick(2.9)
	_errors += _check(sm.state_name() == EXIT_SM.STATE_CRUISE, "(7) 2,9 s ohne Feed -> noch cruise (unter 3 s)")
	sm.tick(3.1)
	_errors += _check(sm.state_name() == EXIT_SM.STATE_ABORTED, "(7) >3 s ohne Feed -> aborted")
	_errors += _check(sm.consume_stop(), "(7) Abbruch feuert den Stop-Vertrag")
	_errors += _check(sm.t_frac() == 0.0, "(7) aborted => t_frac 0 (Huelle 0)")
	# Bestaetigter Lauf: Stille waehrend Cooldown/Fadeout/Done.
	var sm2 = EXIT_SM.new()
	sm2.feed("cruising", SIM_V_WARP_MPS, 0.0)
	sm2.tick(EXIT_SM.BUILDUP_S)
	sm2.feed("cruising", SIM_V_WARP_MPS, 2.0)
	sm2.feed("decelerating", 95.0, 2.2)
	_errors += _check(sm2.state_name() == EXIT_SM.STATE_COOLDOWN, "(7) Test-Praemisse: cooldown")
	sm2.tick(2.2 + EXIT_SM.EXIT_DELAY_S)
	sm2.tick(2.2 + EXIT_SM.EXIT_DELAY_S + EXIT_SM.FADE_BLEND_S + T_EPS)
	sm2.tick(20.0)
	_errors += _check(sm2.state_name() == EXIT_SM.STATE_DONE, "(7) bestaetigter Lauf endet in done (kein Stale-Abbruch)")


## (8) Zweiter Warp nach done: vollstaendiger Neustart (Buildup ab 0,
## was_fast-Reset); der zweite Exit feuert ebenso GENAU EINMAL.
func _group8_second_warp() -> void:
	var sm = EXIT_SM.new()
	sm.feed("accelerating", 0.0, 0.0)
	sm.tick(EXIT_SM.BUILDUP_S)
	sm.feed("cruising", SIM_V_WARP_MPS, 2.0)
	sm.feed("decelerating", 95.0, 2.2)
	_errors += _check(sm.state_name() == EXIT_SM.STATE_COOLDOWN, "(8) Test-Praemisse: erster Warp bestaetigt")
	sm.tick(2.2 + EXIT_SM.EXIT_DELAY_S)
	var t_blend := 2.2 + EXIT_SM.EXIT_DELAY_S + EXIT_SM.FADE_BLEND_S + T_EPS
	sm.tick(t_blend)
	sm.tick(t_blend + EXIT_SM.EXIT_SEQ_S + T_EPS)
	_errors += _check(sm.state_name() == EXIT_SM.STATE_DONE, "(8) Test-Praemisse: erster Warp done")
	_errors += _check(sm.consume_stop(), "(8) Test-Praemisse: Stop consumed")
	sm.feed("accelerating", 0.0, 5.0)
	_errors += _check(sm.state_name() == EXIT_SM.STATE_BUILDUP, "(8) neuer Warp aus done -> buildup")
	sm.tick(5.0)
	_errors += _check(sm.t_frac() == 0.0, "(8) Buildup startet wieder bei t_frac 0")
	sm.tick(5.0 + EXIT_SM.BUILDUP_S)
	sm.feed("cruising", SIM_V_WARP_MPS, 7.0)
	sm.feed("decelerating", 95.0, 7.2)
	_errors += _check(sm.state_name() == EXIT_SM.STATE_COOLDOWN, "(8) zweiter Warp bestaetigt")
	# f64: 7.2+0.35-7.2 = 0.34999999999999964 < 0.35 — Entry-Tick braucht T_EPS-Marge
	var t_exit2 := 7.2 + EXIT_SM.EXIT_DELAY_S + T_EPS
	sm.tick(t_exit2)
	sm.tick(t_exit2 + EXIT_SM.FADE_BLEND_S + T_EPS)
	sm.tick(t_exit2 + EXIT_SM.FADE_BLEND_S + EXIT_SM.EXIT_SEQ_S + 2.0 * T_EPS)
	_errors += _check(sm.consume_stop(), "(8) zweiter Exit feuert den Stop-Vertrag")
	_errors += _check(not sm.consume_stop(), "(8) kein doppelter Stop (GENAU-EIN-Vertrag)")


## (9) Takeover: ein NEUER Warp (active Phase) waehrend eines laufenden
## Exits unterbricht den alten und startet frisch — der alte
## Stop-Vertrag wird verworfen (kein Doppel-Stop, kein Zombi-Effekt).
func _group9_fadeout_takeover() -> void:
	var sm = EXIT_SM.new()
	sm.feed("cruising", SIM_V_WARP_MPS, 0.0)
	sm.tick(EXIT_SM.BUILDUP_S)
	sm.feed("cruising", SIM_V_WARP_MPS, 2.2)
	sm.feed("dropout", 100.0, 2.4)
	_errors += _check(sm.state_name() == EXIT_SM.STATE_COOLDOWN, "(9) Test-Praemisse: cooldown")
	sm.tick(2.4 + EXIT_SM.EXIT_DELAY_S)
	_errors += _check(sm.state_name() == EXIT_SM.STATE_FADEOUT, "(9) Test-Praemisse: fadeout laeuft")
	sm.feed("accelerating", 0.0, 2.4 + EXIT_SM.EXIT_DELAY_S + 0.05)
	_errors += _check(sm.state_name() == EXIT_SM.STATE_BUILDUP, "(9) Takeover: neuer Warp -> buildup")
	_errors += _check(sm.t_frac() == 0.0, "(9) Takeover startet die Rampe wieder bei 0")
	sm.tick(2.4 + EXIT_SM.EXIT_DELAY_S + 0.05 + EXIT_SM.BUILDUP_S)
	_errors += _check(not sm.consume_stop(), "(9) Takeover verwirft den alten Stop-Vertrag")
	sm.feed("cruising", SIM_V_WARP_MPS, 5.0)
	sm.feed("decelerating", 95.0, 7.0)
	_errors += _check(sm.state_name() == EXIT_SM.STATE_COOLDOWN, "(9) uebernommener Warp bestaetigt normal")


## (10) Reset (Disconnect-Pfad main.gd::_clear_ships): vollstaendiger
## Zurueck in den Idle-Zustand — auch mitten im abgeschlossenen Exit;
## der alte Stop-Vertrag darf danach nicht mehr feuern.
func _group10_reset() -> void:
	var sm = EXIT_SM.new()
	sm.feed("cruising", SIM_V_WARP_MPS, 0.0)
	sm.tick(EXIT_SM.BUILDUP_S)
	sm.feed("cruising", SIM_V_WARP_MPS, 2.2)
	sm.feed("dropout", 100.0, 2.4)
	sm.tick(2.4 + EXIT_SM.EXIT_DELAY_S)
	var t_blend := 2.4 + EXIT_SM.EXIT_DELAY_S + EXIT_SM.FADE_BLEND_S + T_EPS
	sm.tick(t_blend)
	sm.tick(t_blend + EXIT_SM.EXIT_SEQ_S + T_EPS)
	_errors += _check(sm.state_name() == EXIT_SM.STATE_DONE, "(10) Test-Praemisse: Exit abgeschlossen (Stop-Pending)")
	sm.reset()
	_errors += _check(sm.state_name() == EXIT_SM.STATE_IDLE, "(10) reset -> idle")
	_errors += _check(sm.t_frac() == 0.0, "(10) reset -> t_frac 0")
	_errors += _check(not sm.is_active(), "(10) reset -> nicht aktiv")
	_errors += _check(not sm.consume_stop(), "(10) reset verwirft jeden Stop-Vertrag")
	_errors += _check(sm.remaining_delay_s() == 0.0, "(10) reset -> keine Rest-Verzoegerung")
	sm.tick(100.0)
	_errors += _check(sm.state_name() == EXIT_SM.STATE_IDLE, "(10) Tick nach Reset bleibt idle (kein Stale-Abbruch)")


## (11) Externe Zeitbasis (v0.1.6.75): external_timing=true deaktiviert
## die Wanduhr in warp_fx._process — streak_progress (SM-Autoritaet) ist
## die SINGLE t_frac-Quelle; die Wanduhr-Clock hat dann KEINE Wirkung.
## Headless-Muster wie warp_hud_selftest (11)/(12): Wegwerf-Instanz +
## Camera3D-Referenz, am Ende beides befreien (Ridge-Leaks im Gate-Log).
func _group11_external_timing_fx() -> void:
	var fx = WARP_FX.new()
	var fx_cam := Camera3D.new()
	fx.setup(fx_cam)
	fx.external_timing = true
	fx.start_effect()
	# Cruise-t_frac (0,28): Huelle auf Cap => Layer sichtbar.
	fx.streak_progress = EXIT_SM.CRUISE_T
	for _i in range(10):
		fx._process(0.05)
	_errors += _check(fx._streak_layer.visible, "(11) Cruise-t_frac macht den Layer sichtbar")
	# Vergangen-datierte Wanduhr (100 s bei DEFAULT_TOTAL_WARP_S ~10 s):
	# unter external_timing IGNORIERT — die Wanduhr wuerde t_frac ~10
	# recken => Huelle 0 => Layer verborgen (nach Abklang).
	fx._warp_start_ms = Time.get_ticks_msec() - 100000
	for _i in range(40):
		fx._process(0.05)
	_errors += _check(fx._streak_layer.visible, "(11) vergangen-datierte Clock ohne Wirkung (externe Autoritaet)")
	# t_frac 0 => Huelle 0 => Layer verborgen (Glaettung braucht Frames).
	fx.streak_progress = 0.0
	for _i in range(40):
		fx._process(0.05)
	_errors += _check(not fx._streak_layer.visible, "(11) t_frac 0 verbirgt den Layer (nach Abklang)")
	# Stop-Reset wirkt unter external_timing (doppelt aufrufen = idempotent).
	fx.stop_effect()
	fx.stop_effect()
	_errors += _check(fx.streak_progress == 0.0, "(11) stop_effect() resetet streak_progress")
	_errors += _check(not fx._streak_layer.visible, "(11) stop_effect() verbirgt den Layer")
	fx.free()
	fx_cam.free()


## (12) Preview-Sim (warp_exit_preview._sim_at ist PURE): die vier
## Szenarien durchlaufen DIESELBE State-Machine — Szenario 1/2 =
## Phasen-Bestaetigung (Primar-Pfad), 3 = Jitter + Paketluecke ohne
## Fehl-Bestaetigung, 4 = Abbruch (Stale-Timeout).
func _group12_preview_sim() -> void:
	var preview = WARP_EXIT_PREVIEW.new()
	# Pure-Rueckgaben direkt (ohne SM).
	_errors += _check(preview._sim_at(1, 0.5) == ["aligning", 15.0], "(12) Szenario 1: aligning@0,5 => [aligning, 15]")
	_errors += _check(preview._sim_at(1, 10.5) == ["dropout", 100.0], "(12) Szenario 1: dropout@10,5 haelt 100 m/s")
	_errors += _check(preview._sim_at(1, 12.0).is_empty(), "(12) Szenario 1: nach done => Paketluecke")
	_errors += _check(preview._sim_at(2, 2.2).is_empty(), "(12) Szenario 2: Luecke 2,0-2,5 => Paketluecke")
	_errors += _check(preview._sim_at(4, 5.0).is_empty(), "(12) Szenario 4: nach Cruise => kein Snapshot (Abbruch)")
	# Szenario 1: volle Fahrt bis done — GENAU EIN Exit.
	var sm1 = EXIT_SM.new()
	_drive_scenario(preview, sm1, 1, 14.0)
	_errors += _check(sm1.state_name() == EXIT_SM.STATE_DONE, "(12) Szenario 1 endet in done")
	_errors += _check(sm1.consume_stop(), "(12) Szenario 1: Stop-Vertrag genau einmal")
	_errors += _check(not sm1.consume_stop(), "(12) Szenario 1: kein zweiter Stop")
	# Szenario 2: Luecke + Direkt-Dropout — was_fast wird NIE gesetzt,
	# nur die Phasen-Bestaetigung kann hier den Exit ausloesen.
	var sm2 = EXIT_SM.new()
	_drive_scenario(preview, sm2, 2, 6.0)
	_errors += _check(sm2.state_name() == EXIT_SM.STATE_DONE, "(12) Szenario 2 endet in done (Phasen-Pfad ohne was_fast)")
	_errors += _check(sm2.consume_stop(), "(12) Szenario 2: Stop-Vertrag feuert")
	# Szenario 3: Jitter um die Schwelle + 0,3-s-Luecke — KEINE
	# Fehl-Bestaetigung, KEIN Abbruch waehrend der Luecke; die
	# anschliessende Stille fuehrt zum Stale-Abbruch.
	var sm3 = EXIT_SM.new()
	_drive_scenario(preview, sm3, 3, 7.2)
	_errors += _check(sm3.state_name() == EXIT_SM.STATE_CRUISE, "(12) Szenario 3: Jitter/Luecke => bleibt cruise")
	var sm4 = EXIT_SM.new()
	_drive_scenario(preview, sm4, 3, 12.0)
	_errors += _check(sm4.state_name() == EXIT_SM.STATE_ABORTED, "(12) Szenario 3: Stille danach => Stale-Abbruch")
	_errors += _check(sm4.consume_stop(), "(12) Szenario 3: Abbruch feuert den Stop-Vertrag")
	# Szenario 4: Abbruch-aehnlich (CancelWarpCommand: keine End-Phasen).
	var sm5 = EXIT_SM.new()
	_drive_scenario(preview, sm5, 4, 8.0)
	_errors += _check(sm5.state_name() == EXIT_SM.STATE_ABORTED, "(12) Szenario 4 endet im Stale-Abbruch")
	_errors += _check(sm5.consume_stop(), "(12) Szenario 4: Abbruch feuert den Stop-Vertrag")
	preview.free()


## Treibt die PURE Preview-Sim durch eine frische SM: 5-Hz-Raster +
## sofort bei Phasenwechsel (dasselbe Feed-Muster wie preview._process,
## hier deterministisch mit fester 60-Hz-Sim-Schleife).
func _drive_scenario(preview, sm, scenario: int, t_end: float) -> void:
	var t := 0.0
	var next_feed := 0.0
	var last_phase := ""
	while t <= t_end:
		var telem: Array = preview._sim_at(scenario, t)
		if not telem.is_empty():
			var phase := String(telem[0])
			if t >= next_feed or phase != last_phase:
				sm.feed(phase, float(telem[1]), t)
				last_phase = phase
				next_feed = t + 0.2
		sm.tick(t)
		t += 1.0 / 60.0


## (13) Determinismus: identischer Feed-/Tick-Zeitplan => identische
## Zustands-Trajektorie (State + t_frac + Stop-Flag) — Grundvertraegen
## fuer Headless-Gates und das Preview (keine Wanduhr, kein Zufall).
func _group13_determinism() -> void:
	var traj_a: Array = []
	var traj_b: Array = []
	for run_index in range(2):
		var sm = EXIT_SM.new()
		var traj: Array = []
		sm.feed("accelerating", 0.0, 0.0)
		for i in range(200):
			var t := float(i) * 0.05
			if i % 10 == 0 and i <= 140:
				sm.feed("cruising", SIM_V_WARP_MPS, t)
			if i == 150:
				sm.feed("decelerating", 95.0, t)
			sm.tick(t)
			traj.append([sm.state_name(), sm.t_frac(), sm.consume_stop()])
		if run_index == 0:
			traj_a = traj
		else:
			traj_b = traj
	_errors += _check(traj_a == traj_b, "(13) identischer Zeitplan => identische Trajektorie")
	_errors += _check(traj_a[199][0] == EXIT_SM.STATE_DONE, "(13) Test-Praemisse: Trajektorie endet in done")