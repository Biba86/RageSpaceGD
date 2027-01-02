extends RefCounted
## Selbst-Test des Fenster-Layout-Caches (UI-Fahrplan Schritt 4a, v0.1.6.87) —
## aufgerufen aus overview_panel.gd::_ready (Env RAGESPACE_LAYOUT_SELFTEST):
## preload -> new() -> setup(panel) -> await run(). Das Ausgabe-Format ist
## stabil: "[LAYOUT-SELFTEST] Fehler: N" (Muster wie window_chrome_selftest.gd).
##
## 13 Szenarien (Plan v2): 1 sanitise-Pure-Checks; 2 Persist-/Reload-Roundtrip
## mit Memory-Reset; 3 korrupte Datei/Teil-Sektion => {}; 4 apply(pinned) via
## Toggle-Pfad; 5 Unpin-Roundtrip (Goldwerte + kontaminiertes _fixed_state);
## 6 Emissions-Härtung (Probe-Listener; Datei während apply unverändert);
## 7 E2E open_window; 8 Drag/Resize-Ende-Emit via synthetischem Release in
## chrome._input(); 9 Pin-Toggle emittiert genau einmal; 10 minimized nicht
## persistiert; 11 dreistufige Isolation (beide Datei-Fälle); 12 Idempotenz
## (doppeltes apply/open_window); 13 Folge-Änderung nach Restore persistiert.
##
## Isolation (dreistufig, Plan v2 Punkt 5): (a) Datei-Bytes zurück bzw.
## löschen (fehlte sie ursprünglich), (b) UI_LAYOUT_CONFIG.reset()
## (Memory-Verwurf + Reload von Disk), (c) Verifikation gegen den
## semantischen Prüf-Snapshot aus setup(). Safety-Net: run() hat EINEN
## Exit — die Wiederherstellung ist die letzte Anweisung vor der
## Zusammenfassung (GDScript kennt kein try/finally).
##
## Viewport-Robustheit: Live-Assertions verzweigen in "Viewport passt"
## (>= VP_FITS => strenger Roundtrip) und "degeneriert" (Headless 64x64 mit
## MIN_SIZE-Überstand => Capture wird von sanitise abgelehnt; Clamps wie
## _assert_default) — Gleiche Konvention wie window_chrome_selftest.gd.
##
## Kein `class_name` (headless-freundlich, Muster wie window_chrome_selftest.gd).

const CHROME := preload("res://scripts/window_chrome.gd")
const UI_LAYOUT_CONFIG := preload("res://scripts/ui_layout_config.gd")
const LAYOUT_STATE := preload("res://scripts/window_layout_state.gd")

## Viewport-Schwelle, ab der ein 0.3/0.4-State ohne MIN_SIZE-Clamp passt
## (0.3 * vp.x >= 200 bzw. 0.4 * vp.y >= 300).
const VP_FITS := Vector2(667.0, 750.0)

## Host-Panel (Chrome + open_window-Pfad + WINDOW_ID).
var _panel = null
## Backup der Original-Datei (Bytes + Existenz) und semantischer Snapshot.
var _backup_existed := false
var _backup_bytes := PackedByteArray()
var _snapshot_state: Dictionary = {}


func setup(panel) -> void:
	_panel = panel
	_backup_existed = FileAccess.file_exists(UI_LAYOUT_CONFIG.CONFIG_PATH)
	if _backup_existed:
		_backup_bytes = FileAccess.get_file_as_bytes(UI_LAYOUT_CONFIG.CONFIG_PATH)
	_snapshot_state = UI_LAYOUT_CONFIG.get_window_state(_panel.WINDOW_ID)


## Selbst-Test: Coroutine (Szenario 7/12 warten Frames für global_position).
## EINER Exit: die dreistufige Wiederherstellung läuft vor dem Report.
func run() -> int:
	var errors := 0
	errors += _scenario_sanitise()
	errors += _scenario_persist_roundtrip()
	errors += _scenario_corrupt_file()
	errors += _apply_scenarios()
	var e67: int = await _emit_and_e2e_scenarios()
	errors += e67
	errors += _chrome_emit_scenarios()
	errors += _scenario_isolation()
	var e12: int = await _scenario_idempotency()
	errors += e12
	errors += _scenario_followup_change()
	# Safety-Net: Wiederherstellung ist der letzte Schritt vor dem Report.
	if _restore_backup(_backup_existed, _backup_bytes, _snapshot_state) != 0:
		errors += 1
		print("[LAYOUT-SELFTEST] FEHLER: Isolation-Wiederherstellung fehlgeschlagen")
	print("[LAYOUT-SELFTEST] Fehler: %d" % errors)
	return errors


## Szenario 1: sanitise() ist pur — gültig bleibt gültig, jeder Defekt => {}.
func _scenario_sanitise() -> int:
	var errors := 0
	var valid := {"version": 1, "x": 0.25, "y": 0.2, "w": 0.5, "h": 0.6, "pinned": true}
	errors += _check(LAYOUT_STATE.sanitise(valid) == valid, "Layout1: gültiger State unverändert")
	errors += _check(LAYOUT_STATE.sanitise({}).is_empty(), "Layout1: leer => {}")
	var wrong_version: Dictionary = valid.duplicate()
	wrong_version["version"] = 2
	errors += _check(LAYOUT_STATE.sanitise(wrong_version).is_empty(), "Layout1: falsche Version => {}")
	var missing: Dictionary = valid.duplicate()
	missing.erase("w")
	errors += _check(LAYOUT_STATE.sanitise(missing).is_empty(), "Layout1: fehlender Key => {}")
	var nan_state: Dictionary = valid.duplicate()
	nan_state["x"] = NAN
	errors += _check(LAYOUT_STATE.sanitise(nan_state).is_empty(), "Layout1: NAN => {}")
	var range_bad: Dictionary = valid.duplicate()
	range_bad["h"] = 1.5
	errors += _check(LAYOUT_STATE.sanitise(range_bad).is_empty(), "Layout1: außerhalb 0..1 => {}")
	var wrong_type: Dictionary = valid.duplicate()
	wrong_type["x"] = "0.25"
	errors += _check(LAYOUT_STATE.sanitise(wrong_type).is_empty(), "Layout1: Typfehler => {}")
	var wrong_pinned: Dictionary = valid.duplicate()
	wrong_pinned["pinned"] = 1
	errors += _check(LAYOUT_STATE.sanitise(wrong_pinned).is_empty(), "Layout1: pinned kein bool => {}")
	var int_state: Dictionary = valid.duplicate()
	int_state["x"] = 1
	var cleaned: Dictionary = LAYOUT_STATE.sanitise(int_state)
	errors += _check(cleaned["x"] is float and cleaned["x"] == 1.0, "Layout1: int wird zu float normalisiert")
	return errors


## Szenario 2: Persist-/Reload-Roundtrip mit Memory-Reset; invalider Write
## überschreibt den gültigen Zustand NICHT.
func _scenario_persist_roundtrip() -> int:
	var errors := 0
	var state := {"version": 1, "x": 0.3, "y": 0.15, "w": 0.4, "h": 0.5, "pinned": true}
	errors += _check(UI_LAYOUT_CONFIG.set_window_state(_panel.WINDOW_ID, state), "Layout2: set_window_state true")
	errors += _check(FileAccess.file_exists(UI_LAYOUT_CONFIG.CONFIG_PATH), "Layout2: Datei geschrieben")
	UI_LAYOUT_CONFIG.reset()
	errors += _check(UI_LAYOUT_CONFIG.get_window_state(_panel.WINDOW_ID) == state, "Layout2: Reload-Roundtrip identisch")
	UI_LAYOUT_CONFIG.set_window_state(_panel.WINDOW_ID, {"version": 99})
	errors += _check(UI_LAYOUT_CONFIG.get_window_state(_panel.WINDOW_ID) == state, "Layout2: invalider Write überschreibt nicht")
	return errors


## Szenario 3: korrupte Datei => {}; Teil-Sektion (fehlende Keys) => {}.
func _scenario_corrupt_file() -> int:
	var errors := 0
	var file := FileAccess.open(UI_LAYOUT_CONFIG.CONFIG_PATH, FileAccess.WRITE)
	if file == null:
		return 1
	file.store_string("KEIN CONFIGFILE")
	UI_LAYOUT_CONFIG.reset()
	errors += _check(UI_LAYOUT_CONFIG.get_window_state(_panel.WINDOW_ID).is_empty(), "Layout3: korrupte Datei => {}")
	var file2 := FileAccess.open(UI_LAYOUT_CONFIG.CONFIG_PATH, FileAccess.WRITE)
	if file2 != null:
		file2.store_string("[window:%s]\nversion=1\n" % _panel.WINDOW_ID)
	UI_LAYOUT_CONFIG.reset()
	errors += _check(UI_LAYOUT_CONFIG.get_window_state(_panel.WINDOW_ID).is_empty(), "Layout3: Teil-Sektion (Keys fehlen) => {}")
	return errors

## Szenarien 4+5: apply() auf einer Standalone-Chrome (KEIN Panel-Handler
## connected => Emitter allein schreibt nie in die Datei). 4: pinned ueber den
## Toggle-Pfad (Fix-State aus dem platzierten Rekt nachsynchronisiert). 5:
## Unpin-Roundtrip mit kontaminiertem _fixed_state (Regressions-Guard fuer die
## apply-Reihenfolge: Fix-State wird VOR _fixed_rect_for(vp) gesetzt).
func _apply_scenarios() -> int:
	var errors := 0
	var vp: Vector2 = _panel._window_chrome._viewport_size()
	# --- Szenario 4: apply(pinned=true) via Toggle-Pfad.
	var chrome4 = CHROME.new()
	_panel.add_child(chrome4)
	chrome4.setup("layout4", 500.0, 640.0)
	var pin_state := {"version": 1, "x": 0.25, "y": 0.2, "w": 0.5, "h": 0.6, "pinned": true}
	errors += _check(LAYOUT_STATE.apply(chrome4, pin_state), "Layout4: apply(pinned) true")
	errors += _check(chrome4._pinned, "Layout4: Chrome nach apply gepinnt")
	errors += _check(chrome4._fixed_state.has("x") and chrome4._fixed_state.has("h"), "Layout4: Fix-State vorhanden")
	if vp.x >= VP_FITS.x and vp.y >= VP_FITS.y:
		var placed4: Rect2 = chrome4._current_rect()
		errors += _check(absf(placed4.position.x - 0.25 * vp.x) <= 1.0, "Layout4: x = 0.25 * Viewport (<= 1 px)")
		errors += _check(absf(placed4.position.y - 0.2 * vp.y) <= 1.0, "Layout4: y = 0.2 * Viewport (<= 1 px)")
		errors += _check(absf(placed4.size.x - 0.5 * vp.x) <= 1.0, "Layout4: w = 0.5 * Viewport (<= 1 px)")
		errors += _check(absf(placed4.size.y - 0.6 * vp.y) <= 1.0, "Layout4: h = 0.6 * Viewport (<= 1 px)")
		var fs4: Dictionary = chrome4._fixed_state
		errors += _check(absf(float(fs4["x"]) - 0.25) * vp.x <= 1.0 and absf(float(fs4["y"]) - 0.2) * vp.y <= 1.0 and absf(float(fs4["w"]) - 0.5) * vp.x <= 1.0 and absf(float(fs4["h"]) - 0.6) * vp.y <= 1.0, "Layout4: Toggle hat Fix-State nachgesynchronisiert (<= 1 px)")
	else:
		# Degenerierter Viewport (Headless 64x64): MIN_SIZE-Clamp verfaelscht die
		# Geometrie; es gilt nur der Vertrag "apply true + gepinnt + Fix-State da".
		errors += _check(not chrome4._fixed_state.is_empty(), "Layout4: Fix-State nicht leer (degenerierter Viewport)")
	_panel.remove_child(chrome4)
	chrome4.free()
	# --- Szenario 5: Unpin-Roundtrip + kontaminiertes _fixed_state.
	var chrome5 = CHROME.new()
	_panel.add_child(chrome5)
	chrome5.setup("layout5", 500.0, 640.0)
	# Kontamination: apply MUSS den fremden Fix-State ueberschreiben.
	chrome5._fixed_state = {"x": 0.05, "y": 0.05, "w": 0.05, "h": 0.05}
	var unpin_state := {"version": 1, "x": 0.5, "y": 0.2, "w": 0.3, "h": 0.4, "pinned": false}
	var unpin_fix := {"x": 0.5, "y": 0.2, "w": 0.3, "h": 0.4}
	errors += _check(LAYOUT_STATE.apply(chrome5, unpin_state), "Layout5: apply(unpinned) true")
	errors += _check(not chrome5._pinned, "Layout5: Chrome bleibt unpinned")
	errors += _check(chrome5._fixed_state == unpin_fix, "Layout5: kontaminierter Fix-State ueberschrieben (apply-Reihenfolge)")
	if vp.x >= VP_FITS.x and vp.y >= VP_FITS.y:
		var placed5: Rect2 = chrome5._current_rect()
		errors += _check(absf(placed5.position.x - 0.5 * vp.x) <= 1.0 and absf(placed5.position.y - 0.2 * vp.y) <= 1.0, "Layout5: pos = (0.5, 0.2) * Viewport (<= 1 px)")
		errors += _check(absf(placed5.size.x - 0.3 * vp.x) <= 1.0 and absf(placed5.size.y - 0.4 * vp.y) <= 1.0, "Layout5: size = (0.3, 0.4) * Viewport (<= 1 px)")
		if vp == Vector2(1920.0, 1080.0):
			# Goldwerte (Plan, 1920x1080): pos (960, 216), size (576, 432).
			errors += _check(absf(placed5.position.x - 960.0) <= 1.0 and absf(placed5.position.y - 216.0) <= 1.0 and absf(placed5.size.x - 576.0) <= 1.0 and absf(placed5.size.y - 432.0) <= 1.0, "Layout5: Goldwerte 960/216/576/432 @ 1920x1080")
		var cap5: Dictionary = LAYOUT_STATE.capture(chrome5)
		errors += _check(not cap5.is_empty(), "Layout5: capture nach apply nicht leer")
		errors += _check(absf(float(cap5["x"]) - 0.5) * vp.x <= 1.0 and absf(float(cap5["y"]) - 0.2) * vp.y <= 1.0 and absf(float(cap5["w"]) - 0.3) * vp.x <= 1.0 and absf(float(cap5["h"]) - 0.4) * vp.y <= 1.0, "Layout5: capture-Roundtrip (<= 1 px)")
	else:
		errors += _check(not chrome5._fixed_state.is_empty(), "Layout5: Fix-State nicht leer (degenerierter Viewport)")
	_panel.remove_child(chrome5)
	chrome5.free()
	return errors


## Szenarien 6+7: 6 = Emissions-Haertung (Probe-Listener; jeder Emit
## sanitise-gueltig; Datei bleibt WAHREND von apply unveraendert — ohne
## Panel-Handler schreibt nichts). 7 = E2E open_window (Cache wird gelesen
## und angewandt; der Restore selbst schreibt nicht zurueck).
func _emit_and_e2e_scenarios() -> int:
	var errors := 0
	var vp: Vector2 = _panel._window_chrome._viewport_size()
	# --- Szenario 6: Probe auf Standalone-Chrome.
	_probe_emits = 0
	_probe_pin = 0
	_probe_cap = {}
	_probe_chrome = null
	var chrome6 = CHROME.new()
	_panel.add_child(chrome6)
	chrome6.setup("layout6", 500.0, 640.0)
	_probe_chrome = chrome6
	chrome6.layout_changed.connect(_on_probe_layout)
	var bytes_before := _read_cfg_bytes()
	# (a) Ungueltiger apply => false, 0 Emissionen, Datei unveraendert.
	errors += _check(not LAYOUT_STATE.apply(chrome6, {"version": 99}), "Layout6: invalider apply => false")
	errors += _check(_probe_emits == 0, "Layout6: invalider apply => keine Emission")
	errors += _check(_read_cfg_bytes() == bytes_before, "Layout6: Datei waehrend invalidem apply unveraendert")
	# (b) Gueltiger pinned apply => genau 1 Emit (Toggle-Pfad), Capture gueltig.
	var ok6 := LAYOUT_STATE.apply(chrome6, {"version": 1, "x": 0.3, "y": 0.2, "w": 0.4, "h": 0.5, "pinned": true})
	errors += _check(ok6, "Layout6: gueltiger apply true")
	errors += _check(_probe_emits == 1, "Layout6: pinned apply => genau 1 Emission")
	errors += _check(not _probe_cap.is_empty(), "Layout6: Emit-Capture nicht leer")
	if vp.x >= VP_FITS.x and vp.y >= VP_FITS.y:
		errors += _check(not LAYOUT_STATE.sanitise(_probe_cap).is_empty(), "Layout6: jeder Emit-Capture sanitise-gueltig")
	errors += _check(_read_cfg_bytes() == bytes_before, "Layout6: Emitter allein schreibt nicht in die Datei")
	_probe_chrome = null
	chrome6.layout_changed.disconnect(_on_probe_layout)
	_panel.remove_child(chrome6)
	chrome6.free()
	# --- Szenario 7: E2E open_window — gecachter Zustand wird angewandt.
	var e2e_state := {"version": 1, "x": 0.35, "y": 0.15, "w": 0.4, "h": 0.5, "pinned": true}
	errors += _check(UI_LAYOUT_CONFIG.set_window_state(_panel.WINDOW_ID, e2e_state), "Layout7: E2E-State geschrieben")
	_panel.open_window()
	# Layout abwarten (global_position valide; Muster wie der Chrome-Selbsttest).
	await _panel.get_tree().process_frame
	await _panel.get_tree().process_frame
	await _panel.get_tree().process_frame
	var chrome7 = _panel._window_chrome
	errors += _check(chrome7._pinned, "Layout7: E2E pinned wiederhergestellt")
	if vp.x >= VP_FITS.x and vp.y >= VP_FITS.y:
		var placed7: Rect2 = chrome7._current_rect()
		errors += _check(absf(placed7.position.x - 0.35 * vp.x) <= 1.0 and absf(placed7.position.y - 0.15 * vp.y) <= 1.0, "Layout7: E2E pos wiederhergestellt (<= 1 px)")
		errors += _check(absf(placed7.size.x - 0.4 * vp.x) <= 1.0 and absf(placed7.size.y - 0.5 * vp.y) <= 1.0, "Layout7: E2E size wiederhergestellt (<= 1 px)")
	return errors


## Probe fuer die Emission-Szenarien (6/8/9): zaehlt layout_changed und
## pin_toggled und merkt sich den letzten Capture der Probe-Chrome.
var _probe_emits := 0
var _probe_pin := 0
var _probe_chrome = null
var _probe_cap: Dictionary = {}


func _on_probe_layout() -> void:
	_probe_emits += 1
	if _probe_chrome != null:
		_probe_cap = LAYOUT_STATE.capture(_probe_chrome)


func _on_probe_pin(_pinned: bool) -> void:
	_probe_pin += 1


## Szenarien 8-10: Chrome-Emit-Pfad auf Standalone-Chrome. 8: LEFT-Release in
## chrome._input() emittiert nach Drag UND nach Resize genau einmal (und null,
## wenn nichts aktiv). 9: Pin-Toggle emittiert pin_toggled und layout_changed
## jeweils genau einmal. 10: minimized wird nicht persistiert (capture hat
## keinen Key; sanitise verwirft Fremdschluessel).
func _chrome_emit_scenarios() -> int:
	var errors := 0
	var chrome8 = CHROME.new()
	_panel.add_child(chrome8)
	chrome8.setup("layout8", 500.0, 640.0)
	_probe_emits = 0
	_probe_pin = 0
	_probe_cap = {}
	_probe_chrome = null
	chrome8.layout_changed.connect(_on_probe_layout)
	chrome8.pin_toggled.connect(_on_probe_pin)
	# (a) Leerlauf-Release (kein Drag/Resize) => keine Emission.
	var release := InputEventMouseButton.new()
	release.button_index = MOUSE_BUTTON_LEFT
	release.pressed = false
	chrome8._input(release)
	errors += _check(_probe_emits == 0, "Layout8: Leerlauf-Release => keine Emission")
	# (b) Drag-Ende => genau einmal.
	chrome8._dragging = true
	chrome8._input(release)
	errors += _check(_probe_emits == 1, "Layout8: Drag-Ende => genau einmal")
	errors += _check(not chrome8._dragging, "Layout8: Drag-Flag geloescht")
	# (c) Resize-Ende => noch einmal.
	chrome8._resizing = true
	chrome8._input(release)
	errors += _check(_probe_emits == 2, "Layout8: Resize-Ende => Emit Nr. 2")
	# (d) Pin-Toggle => pin_toggled + layout_changed jeweils genau einmal.
	_probe_pin = 0
	chrome8._toggle_pin()
	errors += _check(_probe_pin == 1, "Layout9: Pin-Toggle => pin_toggled genau einmal")
	errors += _check(_probe_emits == 3, "Layout9: Pin-Toggle => layout_changed genau einmal (total)")
	chrome8._toggle_pin()
	errors += _check(_probe_pin == 2 and _probe_emits == 4, "Layout9: zweiter Toggle => Zaehler erneut")
	chrome8.layout_changed.disconnect(_on_probe_layout)
	chrome8.pin_toggled.disconnect(_on_probe_pin)
	_panel.remove_child(chrome8)
	chrome8.free()
	# --- Szenario 10: minimized wird nicht persistiert.
	var chrome10 = CHROME.new()
	_panel.add_child(chrome10)
	chrome10.setup("layout10", 500.0, 640.0)
	chrome10._toggle_minimize()
	errors += _check(chrome10._minimized, "Layout10: Chrome minimiert")
	var cap10: Dictionary = LAYOUT_STATE.capture(chrome10)
	errors += _check(not cap10.is_empty(), "Layout10: capture bei minimiert nicht leer")
	errors += _check(not cap10.has("minimized"), "Layout10: capture ohne minimized-Key")
	var polluted: Dictionary = cap10.duplicate()
	polluted["minimized"] = true
	errors += _check(not LAYOUT_STATE.sanitise(polluted).has("minimized"), "Layout10: sanitise verwirft minimized-Key")
	_panel.remove_child(chrome10)
	chrome10.free()
	return errors


## Szenario 11: dreistufige Isolation — Cache mit Junk verunreinigen, dann
## Wiederherstellung: (a) Datei-Bytes zurueck/löschen, (b) reset(), (c) semantischer
## Snapshot-Check. Der synthetische Fall "Datei fehlte" laeuft nur, wenn der
## Original-Snapshot leer war (sonst wuerde er korrekt fehlschlagen).
func _scenario_isolation() -> int:
	var errors := 0
	var junk := {"version": 1, "x": 0.99, "y": 0.99, "w": 0.01, "h": 0.01, "pinned": false}
	errors += _check(UI_LAYOUT_CONFIG.set_window_state(_panel.WINDOW_ID, junk), "Layout11: Junk geschrieben")
	errors += _check(UI_LAYOUT_CONFIG.get_window_state(_panel.WINDOW_ID) == junk, "Layout11: Junk lesbar (Verunreinigung aktiv)")
	errors += _check(_restore_backup(_backup_existed, _backup_bytes, _snapshot_state) == 0, "Layout11: restore => Snapshot identisch")
	if _snapshot_state.is_empty():
		# Synthetischer Fall "Datei fehlte": restore(false) muss die Datei löschen
		# und {} uebrig lassen (nur bei leerem Original-Snapshot hoerscharft pruefbar).
		errors += _check(_restore_backup(false, PackedByteArray(), _snapshot_state) == 0, "Layout11: Fall fehlte => Datei geloescht + {} uebrig")
		errors += _check(not FileAccess.file_exists(UI_LAYOUT_CONFIG.CONFIG_PATH), "Layout11: Fall fehlte => Datei weg")
	errors += _check(FileAccess.file_exists(UI_LAYOUT_CONFIG.CONFIG_PATH) == _backup_existed, "Layout11: Datei-Existenz passt zum Backup")
	errors += _check(_restore_backup(_backup_existed, _backup_bytes, _snapshot_state) == 0, "Layout11: restore idempotent (Safety-Net)")
	return errors


## Szenario 12: Idempotenz — doppeltes apply laesst identischen Zustand,
## doppeltes open_window identische Geometrie (E2E-Cache-Pfad; der Restore
## schreibt nichts zurueck).
func _scenario_idempotency() -> int:
	var errors := 0
	var st := {"version": 1, "x": 0.3, "y": 0.2, "w": 0.4, "h": 0.5, "pinned": true}
	# (a) Doppeltes apply auf Standalone-Chrome => Geometrie + Fix-State identisch.
	var chrome12 = CHROME.new()
	_panel.add_child(chrome12)
	chrome12.setup("layout12", 500.0, 640.0)
	errors += _check(LAYOUT_STATE.apply(chrome12, st), "Layout12: erster apply true")
	var rect_a: Rect2 = chrome12._current_rect()
	var fixed_a: Dictionary = chrome12._fixed_state
	errors += _check(LAYOUT_STATE.apply(chrome12, st), "Layout12: zweiter apply true")
	errors += _check(chrome12._current_rect() == rect_a, "Layout12: doppeltes apply => Geometrie identisch")
	errors += _check(chrome12._fixed_state == fixed_a, "Layout12: doppeltes apply => Fix-State identisch")
	_panel.remove_child(chrome12)
	chrome12.free()
	# (b) Doppeltes open_window => identische Geometrie + Pin-Zustand stabil.
	var e12 := {"version": 1, "x": 0.35, "y": 0.15, "w": 0.4, "h": 0.5, "pinned": true}
	errors += _check(UI_LAYOUT_CONFIG.set_window_state(_panel.WINDOW_ID, e12), "Layout12: E2E-State geschrieben")
	_panel.open_window()
	await _panel.get_tree().process_frame
	await _panel.get_tree().process_frame
	await _panel.get_tree().process_frame
	var rect_b: Rect2 = _panel._window_chrome._current_rect()
	_panel.open_window()
	await _panel.get_tree().process_frame
	await _panel.get_tree().process_frame
	await _panel.get_tree().process_frame
	errors += _check(_panel._window_chrome._current_rect() == rect_b, "Layout12: doppeltes open_window => Geometrie identisch")
	errors += _check(_panel._window_chrome._pinned, "Layout12: pinned ueber doppeltes open stabil")
	return errors


## Szenario 13: Folge-Aenderung nach Isolation wird vollstaendig persistiert —
## Write, Memory-Reset, Reload identisch; der Handler-Pfad (capture ->
## set_window_state) erzeugt einen sanitise-sauberen Zustand.
func _scenario_followup_change() -> int:
	var errors := 0
	var follow := {"version": 1, "x": 0.42, "y": 0.33, "w": 0.21, "h": 0.18, "pinned": false}
	errors += _check(UI_LAYOUT_CONFIG.set_window_state(_panel.WINDOW_ID, follow), "Layout13: Folge-Aenderung geschrieben")
	UI_LAYOUT_CONFIG.reset()
	errors += _check(UI_LAYOUT_CONFIG.get_window_state(_panel.WINDOW_ID) == follow, "Layout13: Folge-Aenderung vollstaendig persistiert (Reload identisch)")
	# Handler-Pfad: capture der aktuellen Chrome-Geometrie => sanitise-sauberer Zustand.
	var vp: Vector2 = _panel._window_chrome._viewport_size()
	_panel._on_chrome_layout_changed()
	var cap13 := UI_LAYOUT_CONFIG.get_window_state(_panel.WINDOW_ID)
	errors += _check(not cap13.is_empty(), "Layout13: Handler-Capture nicht leer")
	if vp.x >= VP_FITS.x and vp.y >= VP_FITS.y:
		errors += _check(LAYOUT_STATE.sanitise(cap13) == cap13, "Layout13: Handler-State sanitise-sauber")
		errors += _check(cap13["version"] == 1 and cap13["pinned"] is bool, "Layout13: Handler-State mit version+pinned")
	return errors


## Check-Helfer (Muster wie window_chrome_selftest.gd): beschriftet jeden Check
## und zaehlt Fehler (0 = ok, 1 = FAIL).
func _check(cond: bool, label: String) -> int:
	if not cond:
		print("[LAYOUT-SELFTEST] FAIL: ", label)
	return 0 if cond else 1


## Datei-Bytes des Cache-File (leeres PackedByteArray, wenn er fehlt).
func _read_cfg_bytes() -> PackedByteArray:
	if not FileAccess.file_exists(UI_LAYOUT_CONFIG.CONFIG_PATH):
		return PackedByteArray()
	return FileAccess.get_file_as_bytes(UI_LAYOUT_CONFIG.CONFIG_PATH)


## Dreistufige Wiederherstellung (Plan v2 Punkt 5): (a) Datei-Bytes zurueck
## bzw. loeschen (fehlte sie urspruenglich), (b) UI_LAYOUT_CONFIG.reset(),
## (c) semantischer Snapshot-Check. 0 = vollstaendig wiederhergestellt;
## idempotent — run() ruft sie zum Schluss als Safety-Net erneut auf.
func _restore_backup(existed: bool, bytes: PackedByteArray, snapshot: Dictionary) -> int:
	if existed:
		var file := FileAccess.open(UI_LAYOUT_CONFIG.CONFIG_PATH, FileAccess.WRITE)
		if file == null:
			return 1
		file.store_buffer(bytes)
	else:
		if FileAccess.file_exists(UI_LAYOUT_CONFIG.CONFIG_PATH):
			var dir := DirAccess.open("user://")
			var fname := UI_LAYOUT_CONFIG.CONFIG_PATH.trim_prefix("user://")
			if dir == null or dir.remove(fname) != OK:
				return 1
	UI_LAYOUT_CONFIG.reset()
	if UI_LAYOUT_CONFIG.get_window_state(_panel.WINDOW_ID) != snapshot:
		return 1
	return 0
