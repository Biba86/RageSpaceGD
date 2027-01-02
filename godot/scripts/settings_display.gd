extends RefCounted
## v0.1.6.90 (Roadmap 6.6u, UI-Fahrplan Schritt 5b): Anzeige-Optionen des
## Einstellungs-Menüs ("Grafik"-Tab) — Fenstermodus, Auflösung, VSync.
## Bewusst GETRENNT von controls_config.gd: diese Optionen haben
## Vorschau-Semantik (Live-Wirkung + Auto-Revert nach 10 s + Snapshot/
## Uebernehmen) und werden erst bei "Uebernehmen" nach user://display.cfg
## persistiert — ein Bindungs-Speichern (controls.cfg) darf keinen
## Vorschau-Zustand mitreißen.
##
## Testbarkeit: der Applier ist ein injizierbares Callable (Default = echte
## DisplayServer-Aufrufe, headless uebersprungen); der Auto-Revert-Deadline
## treibt ein injizierbares `tick(now_ms)` (KEIN SceneTreeTimer — der
## Selbst-Test braucht keine 10-s-Wartezeit).
##
## Kein `class_name` (headless-freundlich, gleiches Muster wie locales.gd).

const CONFIG_PATH := "user://display.cfg"
const SECTION := "display"

## Fenstermodi (Werterkanntung; _apply_to_window mappt auf DisplayServer).
const MODE_WINDOWED := 0
const MODE_BORDERLESS := 1
const MODE_FULLSCREEN := 2

## Preset-Auflösungs-Leiter (Index = gespeicherter Wert). Default 1920x1080
## (Index 2) — projekt-naher Standard.
const RESOLUTIONS: Array[Vector2i] = [
	Vector2i(1280, 720),
	Vector2i(1600, 900),
	Vector2i(1920, 1080),
	Vector2i(2560, 1440),
	Vector2i(3840, 2160),
]

## Auto-Revert-Frist nach der letzten Aenderung (ms) — Plan v2: "nach zehn
## Sekunden automatisch zuruecksetzen".
const AUTO_REVERT_MS := 10000

const KEY_MODE := "window_mode"
const KEY_RESOLUTION := "resolution"
const KEY_VSYNC := "vsync"

const _KEYS := [KEY_MODE, KEY_RESOLUTION, KEY_VSYNC]

## Injizierter Applier (Selbst-Test); leer => _apply_to_window (Default).
var _applier: Callable = Callable()
## Aktuelle (auch ungespeicherte) Vorschau-Werte.
var _values: Dictionary = {}
## Snapshot: Stand beim Menue-Oeffnen bzw. letztem "Uebernehmen".
var _snapshot: Dictionary = {}
## Auto-Revert-Deadline in Millisekunden (0 = keine ausstehend).
var _revert_deadline_ms := 0


## Liest persistierte Werte (oder Defaults) als Menue-Start: values ==
## snapshot, kein ausstehender Auto-Revert.
func begin_menu() -> void:
	_values = _load_from_disk()
	_snapshot = _values.duplicate(true)
	_revert_deadline_ms = 0


## Setzt einen Vorschau-Wert: wirkt SOFORT + startet den 10-s-Auto-Revert
## neu. `now_ms` < 0 => Systemuhr (der Selbst-Test injiziert Zeitstempel).
func set_option(key: String, value, now_ms: int = -1) -> void:
	_values[key] = value
	_apply_current()
	var now := now_ms if now_ms >= 0 else Time.get_ticks_msec()
	_revert_deadline_ms = now + AUTO_REVERT_MS


## Prueft den Auto-Revert; laeuft die Frist ab, stellt sich der Snapshot
## wieder her (und wirkt). Rueckgabe: true = in diesem Aufruf zurueckgerollt.
func tick(now_ms: int) -> bool:
	if _revert_deadline_ms <= 0 or now_ms < _revert_deadline_ms:
		return false
	restore_snapshot()
	return true


## "Uebernehmen": Vorschau-Werte persistieren + zum neuen Snapshot machen
## (Schliessen/Auto-Revert sind danach No-ops bzw. folgen dem neuen Stand).
func apply_committed() -> void:
	_save_to_disk(_values)
	_snapshot = _values.duplicate(true)
	_revert_deadline_ms = 0


## "Zuruecksetzen" / Menue-Schliessen: Snapshot wiederherstellen + wirken.
func restore_snapshot() -> void:
	_values = _snapshot.duplicate(true)
	_apply_current()
	_revert_deadline_ms = 0


## Wirkt die aktuellen Werte OHNE zu persistieren (main.gd-Nutzung beim
## Spielstart: begin_menu() + apply_current()).
func apply_current() -> void:
	_apply_current()


## True, wenn Vorschau-Werte vom Snapshot abweichen (etwas zu ruecksetzen).
func is_dirty() -> bool:
	return not _values == _snapshot


## v0.1.6.91-Korrektur: Restzeit der Auto-Revert-Deadline in Millisekunden
## (EXAKT — reine Lese-Funktion auf der bestehenden Deadline, keine eigene
## Timer-Logik): 0 = keine ausstehend bzw. abgelaufen. Das Vorschau-Popup
## rundet fuer die Anzeige auf ganze Sekunden auf (siehe
## settings_content.update_preview_popup).
func remaining_ms(now_ms: int) -> int:
	if _revert_deadline_ms <= 0:
		return 0
	return maxi(0, _revert_deadline_ms - now_ms)


func get_int(key: String) -> int:
	return int(_values.get(key, 0))


func get_bool(key: String) -> bool:
	return bool(_values.get(key, true))


## Kopie der aktuellen Werte (Test-Assertions / Doku).
func current_values() -> Dictionary:
	return _values.duplicate(true)


## Injiziert den Applier (Selbst-Test); leeres Callable => Default.
func use_applier(applier: Callable) -> void:
	_applier = applier


## v0.1.6.93 (Refactoring): Widget-Zustaende aus dem Snapshot neu setzen —
## ohne Emit (blockierte Signale), damit ein Auto-Revert oder Reset die
## Handler nicht rekursiv triggert. 1:1 aus controls_menu.gd
## (`_sync_display_controls`) ausgelagert; `widgets` = `panel._display_widgets`
## (mode/resolution/vsync, geschrieben von settings_content). `display` ist
## bewusst ungetypt (kein `class_name` — Zirkularpreload).
static func sync_widgets(widgets: Dictionary, display) -> void:
	if widgets.is_empty():
		return
	var mode_opt: OptionButton = widgets.get("mode")
	var res_opt: OptionButton = widgets.get("resolution")
	var vsync_chk: CheckBox = widgets.get("vsync")
	if mode_opt != null:
		mode_opt.set_block_signals(true)
		mode_opt.selected = display.get_int(KEY_MODE)
		mode_opt.set_block_signals(false)
	if res_opt != null:
		res_opt.set_block_signals(true)
		res_opt.selected = display.get_int(KEY_RESOLUTION)
		res_opt.set_block_signals(false)
	if vsync_chk != null:
		vsync_chk.set_block_signals(true)
		vsync_chk.button_pressed = display.get_bool(KEY_VSYNC)
		vsync_chk.set_block_signals(false)


static func default_values() -> Dictionary:
	return {
		KEY_MODE: MODE_WINDOWED,
		KEY_RESOLUTION: 2,
		KEY_VSYNC: true,
	}


func _apply_current() -> void:
	var applier := _applier if _applier.is_valid() else Callable(self, "_apply_to_window")
	applier.call(_values.duplicate(true))


## Echter Applier — headless uebersprungen (Gate/Selbst-Tests laufen ohne
## Fenster). Reihenfolge: Groesse VOR Modus (Vollbild ignoriert die Groesse).
func _apply_to_window(values: Dictionary) -> void:
	if OS.has_feature("headless"):
		return
	var res: Vector2i = RESOLUTIONS[clampi(int(values.get(KEY_RESOLUTION, 2)), 0, RESOLUTIONS.size() - 1)]
	DisplayServer.window_set_size(res)
	match int(values.get(KEY_MODE, MODE_WINDOWED)):
		MODE_BORDERLESS:
			DisplayServer.window_set_mode(DisplayServer.WINDOW_MODE_MAXIMIZED)
		MODE_FULLSCREEN:
			DisplayServer.window_set_mode(DisplayServer.WINDOW_MODE_FULLSCREEN)
		_:
			DisplayServer.window_set_mode(DisplayServer.WINDOW_MODE_WINDOWED)
	DisplayServer.window_set_vsync_mode(DisplayServer.VSYNC_ENABLED if bool(values.get(KEY_VSYNC, true)) else DisplayServer.VSYNC_DISABLED)


func _load_from_disk() -> Dictionary:
	var values := default_values()
	var cfg := ConfigFile.new()
	if cfg.load(CONFIG_PATH) != OK:
		return values
	for key in _KEYS:
		if cfg.has_section_key(SECTION, key):
			values[key] = cfg.get_value(SECTION, key)
	return values


func _save_to_disk(values: Dictionary) -> void:
	var cfg := ConfigFile.new()
	for key in _KEYS:
		if values.has(key):
			cfg.set_value(SECTION, key, values[key])
	cfg.save(CONFIG_PATH)