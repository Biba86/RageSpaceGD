extends RefCounted
## Selbst-Test des Steuerungs-Menü-Layouts (v0.1.6.89, Roadmap 6.6t, UI-Fahrplan
## Schritt 5) — aufgerufen aus controls_menu.gd::_ready (Env
## RAGESPACE_CONTROLS_LAYOUT_SELFTEST=1): new() -> setup(panel) -> await run().
## Ausgabe-Format stabil: "[CONTROLS-LAYOUT-SELFTEST] Fehler: N" (Muster wie
## fitting_layout_selftest.gd / window_layout_selftest.gd).
##
## 6 Szenarien (die Chrome-Migration selbst deckt window_chrome_selftest.gd ab —
## hier steht nur die controls_menu.gd-Verdrahtung):
##   1. Chrome-Vertrag: _window_chrome + gefüllter Content (_content_box),
##      Band-Titel = controls.title (UpperCase via _refresh_chrome_title).
##   2. Write-Through-Pfad: Fenster verschieben => Handler schreibt einen
##      sanitise-sauberen Zustand; Pin-Toggle feuert layout_changed =>
##      pinned landet mit (echter Emissionspfad).
##   3. Suspended-Guard: _layout_cache_suspended unterdrückt Writes
##      (Datei-Bytes unverändert, auch bei Toggle-Emission).
##   4. Restore-E2E: _apply_open_geometry() stellt gecachte Position/Größe
##      wieder her und schreibt NICHTS zurück (Cache byte-stabil beim
##      Öffnen); Suspended-Flag wieder frei.
##   5. Close-Wiring: Chrome close_requested => Menü zu.
##   6. Legacy-Fallback (v0.1.6.90): ist "window:settings" leer, fällt der
##      Restore auf den v0.1.6.89-Key "window:controls" zurück — und schreibt
##      danach weiterhin NUR nach "window:settings" (Legacy bleibt unangetastet).
##
## Degenerierter Viewport (Headless 64x64): sanitise lehnt Werte außerhalb
## 0..1 korrekt ab => Szenario 2/4 verzweigen crash-frei (Konvention wie
## window_layout_selftest.gd, VP_FITS-Schwelle).
##
## Isolation (dreistufig): (a) Datei-Bytes zurück bzw. löschen, (b)
## UI_LAYOUT_CONFIG.reset(), (c) Snapshot-Vergleich der getesteten Sektion.
## Safety-Net: run() hat EINEN Exit (GDScript kennt kein try/finally).
##
## Kein `class_name` (headless-freundlich, Muster wie fitting_layout_selftest).

const LOCALES := preload("res://scripts/locales.gd")
const UI_LAYOUT_CONFIG := preload("res://scripts/ui_layout_config.gd")

## Viewport-Schwelle, ab der Positions-Goldwerte sinnvoll sind (0.15*vp.x
## >= 200 bzw. 0.1*vp.y >= 300 bei den genutzten Fraktionen).
const VP_FITS := Vector2(667.0, 750.0)

## Host-Panel (controls_menu: Chrome + _apply_open_geometry + WINDOW_ID).
var _panel = null
## Backup der Original-Datei (Bytes + Existenz) und Sektions-Snapshots.
var _backup_existed := false
var _backup_bytes := PackedByteArray()
var _snapshot_state: Dictionary = {}
## v0.1.6.90: Snapshot der LEGACY-Sektion ("window:controls") — Szenario 6
## beschreibt sie, die dreistufige Wiederherstellung muss sie zurücksetzen.
var _legacy_snapshot_state: Dictionary = {}


func setup(panel) -> void:
	_panel = panel
	_backup_existed = FileAccess.file_exists(UI_LAYOUT_CONFIG.CONFIG_PATH)
	if _backup_existed:
		_backup_bytes = FileAccess.get_file_as_bytes(UI_LAYOUT_CONFIG.CONFIG_PATH)
	_snapshot_state = UI_LAYOUT_CONFIG.get_window_state(_panel.WINDOW_ID)
	_legacy_snapshot_state = UI_LAYOUT_CONFIG.get_window_state(_panel.LEGACY_WINDOW_ID)


## Selbst-Test: Coroutine (Szenario 4 wartet Frames). EINER Exit: die
## dreistufige Wiederherstellung läuft vor dem Report.
func run() -> int:
	var errors := 0
	errors += _scenario_chrome_contract()
	errors += _scenario_write_through()
	errors += _scenario_suspended_guard()
	var e4: int = await _scenario_restore_e2e()
	errors += e4
	errors += _scenario_close_wiring()
	errors += _scenario_legacy_fallback()
	# Safety-Net: Wiederherstellung ist der letzte Schritt vor dem Report.
	if _restore_backup(_backup_existed, _backup_bytes, _snapshot_state) != 0:
		errors += 1
		print("[CONTROLS-LAYOUT-SELFTEST] FEHLER: Isolation-Wiederherstellung fehlgeschlagen")
	print("[CONTROLS-LAYOUT-SELFTEST] Fehler: %d" % errors)
	return errors


## Szenario 1: Chrome-Vertrag — Migration statt altem PanelContainer: die
## Chrome owns Titel/Buttons, der Inhalt (_content_box) lebt im Content-Margin.
## Der Content wird via _rebuild_ui() gefüllt (wie beim echten Öffnen).
func _scenario_chrome_contract() -> int:
	var errors := 0
	errors += _check(_panel._window_chrome != null, "Controls1: _window_chrome vorhanden")
	if _panel._window_chrome == null:
		return errors
	# Content fuellen (wie beim Oeffnen), damit _content_box Kinder hat.
	_panel._rebuild_ui()
	var content = _panel._window_chrome.content
	errors += _check(content != null and _panel._content_box.get_child_count() >= 1, "Controls1: Content mit Inhalt gefüllt")
	# Titel lebt im Band: _refresh_chrome_title setzt den Chrome-Titel.
	_panel._refresh_chrome_title()
	var band_title: String = _panel._window_chrome._title_bar._title_label.text
	errors += _check(band_title == LOCALES.t("controls.title").to_upper(), "Controls1: Band-Titel = controls.title (UpperCase)")
	return errors


## Szenario 2: Write-Through-Pfad — (a) Fenster verschieben => Handler
## schreibt viewport-relativ korrekt; (b) Pin-Toggle => layout_changed =>
## Handler schreibt pinned mit (Emissionsetest). Degenerierter Viewport =>
## sanitise lehnt ab, kein Write, keine FAILs.
func _scenario_write_through() -> int:
	var errors := 0
	var vp: Vector2 = _panel._window_chrome._viewport_size()
	_panel._layout_cache_suspended = false
	if not _vp_fits(vp):
		return 0
	var moved := Rect2(vp.x * 0.15, vp.y * 0.10, vp.x * 0.50, vp.y * 0.60)
	_panel._window_chrome._place_rect(moved)
	_panel._on_chrome_layout_changed()
	var state := UI_LAYOUT_CONFIG.get_window_state(_panel.WINDOW_ID)
	errors += _check(not state.is_empty(), "Controls2: Handler hat geschrieben")
	errors += _check(int(state.get("version", -1)) == 1 and state.get("pinned") is bool, "Controls2: State mit version+pinned")
	if not state.is_empty():
		errors += _check(absf(float(state["x"]) - 0.15) < 0.01 and absf(float(state["y"]) - 0.10) < 0.01, "Controls2: Position viewport-relativ korrekt")
	# (b) Emissionsetest: der Pin-Toggle der Chrome feuert layout_changed.
	_panel._window_chrome._toggle_pin()
	var pinned_state := UI_LAYOUT_CONFIG.get_window_state(_panel.WINDOW_ID)
	errors += _check(bool(pinned_state.get("pinned", false)), "Controls2: Pin-Toggle über layout_changed persistiert")
	return errors


## Szenario 3: Suspended-Guard — während _layout_cache_suspended darf KEIN
## Write durchgehen (weder Handler-Direktaufruf noch Toggle-Emission).
func _scenario_suspended_guard() -> int:
	var errors := 0
	var bytes_before := _read_cfg_bytes()
	_panel._layout_cache_suspended = true
	_panel._on_chrome_layout_changed()
	_panel._window_chrome._toggle_pin()
	errors += _check(_read_cfg_bytes() == bytes_before, "Controls3: suspended => keine Datei-Änderung")
	_panel._layout_cache_suspended = false
	return errors


## Szenario 4: Restore-E2E — Roundtrip über _apply_open_geometry(): der
## Restore stellt die gecachte Geometrie her, schreibt aber NICHTS zurück
## (Bytes vor/nach identisch) und gibt das Suspended-Flag wieder frei.
func _scenario_restore_e2e() -> int:
	var errors := 0
	_panel._layout_cache_suspended = false
	var vp: Vector2 = _panel._window_chrome._viewport_size()
	if not _vp_fits(vp):
		# Degeneriert: Restore-Pfad crashfrei + Flag-Freigabe prüfen.
		_panel._apply_open_geometry()
		errors += _check(not _panel._layout_cache_suspended, "Controls4: suspended-Flag frei (degeneriert)")
		return errors
	# Ausgangslage: Fenster verschieben und schreiben.
	var moved := Rect2(vp.x * 0.20, vp.y * 0.12, vp.x * 0.55, vp.y * 0.62)
	_panel._window_chrome._place_rect(moved)
	_panel._on_chrome_layout_changed()
	var written := UI_LAYOUT_CONFIG.get_window_state(_panel.WINDOW_ID)
	errors += _check(not written.is_empty(), "Controls4: Ausgangszustand geschrieben")
	if written.is_empty():
		return errors
	var bytes_after_write := _read_cfg_bytes()
	_panel._apply_open_geometry()
	await _panel.get_tree().process_frame
	await _panel.get_tree().process_frame
	await _panel.get_tree().process_frame
	errors += _check(not _panel._layout_cache_suspended, "Controls4: suspended-Flag nach Restore frei")
	errors += _check(_read_cfg_bytes() == bytes_after_write, "Controls4: Restore hat nichts zurückgeschrieben")
	var rect: Rect2 = _panel._window_chrome._current_rect()
	errors += _check(absf(rect.position.x - moved.position.x) <= 2.0 and absf(rect.position.y - moved.position.y) <= 2.0, "Controls4: Position wiederhergestellt")
	errors += _check(absf(rect.size.x - moved.size.x) <= 2.0 and absf(rect.size.y - moved.size.y) <= 2.0, "Controls4: Größe wiederhergestellt")
	errors += _check(bool(_panel._window_chrome._pinned) == bool(written.get("pinned", false)), "Controls4: Pin-Zustand übereinstimmend")
	return errors


## Szenario 5: Close-Wiring — die Chrome emittiert close_requested, das
## Menü geht unsichtbar (close_menu-Pfad wie der Chrome-✕-Button).
func _scenario_close_wiring() -> int:
	var errors := 0
	_panel.visible = true
	_panel._window_chrome.close_requested.emit()
	errors += _check(not _panel.visible, "Controls5: close_requested => Menü zu")
	return errors


## Szenario 6 (v0.1.6.90): Legacy-Fallback — ist die aktive Sektion
## ("window:settings") leer, stellt _apply_open_geometry() die Geometrie aus
## der v0.1.6.89-Sektion ("window:controls") wieder her; der Write-Aftermath
## geht danach weiterhin NUR nach "window:settings" (Legacy byte-stabil).
func _scenario_legacy_fallback() -> int:
	var errors := 0
	_panel._layout_cache_suspended = false
	# Legacy-Sektion mit gueltigem Zustand beschriften (Echtpfad ueber
	# set_window_state; sanitise laesst 0..1-Werte durch).
	var legacy := {
		"version": 1,
		"x": 0.30, "y": 0.14,
		"w": 0.46, "h": 0.52,
		"pinned": false,
	}
	errors += _check(UI_LAYOUT_CONFIG.set_window_state(_panel.LEGACY_WINDOW_ID, legacy), "Controls6: Legacy-Sektion geschrieben")
	# Aktive Sektion leeren: set_window_state kann nicht loeschen (leerer
	# State => kein Write), also die Sektion direkt entfernen + speichern.
	UI_LAYOUT_CONFIG.ensure_loaded()
	if UI_LAYOUT_CONFIG._cfg != null:
		# Nur leeren, was existiert (frische user:// hat keine aktive
		# Sektion — erase_section auf fehlende Sektion erzeugt ein ERROR).
		if UI_LAYOUT_CONFIG._cfg.has_section("window:" + _panel.WINDOW_ID):
			UI_LAYOUT_CONFIG._cfg.erase_section("window:" + _panel.WINDOW_ID)
			UI_LAYOUT_CONFIG._cfg.save(UI_LAYOUT_CONFIG.CONFIG_PATH)
	errors += _check(UI_LAYOUT_CONFIG.get_window_state(_panel.WINDOW_ID).is_empty(), "Controls6: aktive Sektion leer (Fallback-Voraussetzung)")
	_panel._apply_open_geometry()
	# Kern-Invariante (viewport-unabhaengig): der Fallback-Restore schreibt
	# NICHT nach window:settings — die Legacy-Sektion bleibt die einzige
	# Quelle (apply_open_geometry emittiert layout_changed nicht, verifiziert
	# in window_chrome.gd).
	errors += _check(UI_LAYOUT_CONFIG.get_window_state(_panel.WINDOW_ID).is_empty(), "Controls6: Restore hat window:settings nicht beschrieben")
	var vp: Vector2 = _panel._window_chrome._viewport_size()
	if _vp_fits(vp):
		# Platzierung: _place_rect laeuft VOR jedem Pin-Toggle in apply() —
		# die Geometrie entspricht auch bei Pin-Wechsel den Legacy-Werten.
		var rect: Rect2 = _panel._window_chrome._current_rect()
		errors += _check(absf(rect.position.x - vp.x * 0.30) <= 2.0 and absf(rect.position.y - vp.y * 0.14) <= 2.0, "Controls6: Legacy-Position wiederhergestellt")
		errors += _check(absf(rect.size.x - vp.x * 0.46) <= 2.0 and absf(rect.size.y - vp.y * 0.52) <= 2.0, "Controls6: Legacy-Groesse wiederhergestellt")
	return errors


func _vp_fits(vp: Vector2) -> bool:
	return vp.x >= VP_FITS.x and vp.y >= VP_FITS.y


## Check-Helfer (Muster wie window_layout_selftest.gd).
func _check(cond: bool, label: String) -> int:
	if not cond:
		print("[CONTROLS-LAYOUT-SELFTEST] FAIL: ", label)
	return 0 if cond else 1


## Datei-Bytes des Cache-File (leeres PackedByteArray, wenn er fehlt).
func _read_cfg_bytes() -> PackedByteArray:
	if not FileAccess.file_exists(UI_LAYOUT_CONFIG.CONFIG_PATH):
		return PackedByteArray()
	return FileAccess.get_file_as_bytes(UI_LAYOUT_CONFIG.CONFIG_PATH)


## Dreistufige Wiederherstellung (Muster window_layout_selftest.gd):
## (a) Datei-Bytes zurück bzw. löschen (fehlte sie ursprünglich), (b)
## UI_LAYOUT_CONFIG.reset(), (c) Snapshot-Check der getesteten Sektion.
## Idempotent — run() ruft sie zum Schluss als Safety-Net erneut auf.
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
	# v0.1.6.90: auch die Legacy-Sektion muss zurück sein (Szenario 6).
	if UI_LAYOUT_CONFIG.get_window_state(_panel.LEGACY_WINDOW_ID) != _legacy_snapshot_state:
		return 1
	return 0
