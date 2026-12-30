extends Node
## System-Info-Panel — EVE-Stil oben links, rahmenlos (6.9e, v0.1.6.55; Stacking
## ueber info_panel_bottom_y(), v0.1.6.56). Reine Env-Funktionen; kein Wire-Change.

const LOCALES := preload("res://scripts/locales.gd")
## Rand wie das ZIELSENSOREN-Panel (24/24); Tor-Zaehler alle 1 s (Spec).
const MARGIN_PX := 24.0
const BOX_WIDTH_PX := 296.0
const INFO_LAYER := 12
const GATE_REFRESH_S := 1.0
const TEXT_C := Color(0.847, 0.925, 0.973) ## Cockpit-Palette #d8ecf8 (Kopie).

var _main = null ## Main-Szene (Context) — ungetypt (main.gd ohne class_name).
var _root: Control = null
var _box: VBoxContainer = null
var _name_label: Label = null
var _level_label: Label = null
var _class_label: Label = null
var _zone_label: Label = null
var _gates_label: Label = null
## Spiegel des Snapshot-Kontexts — feed_snapshot() diffed dagegen.
var _system_id: String = ""
var _zone_id: String = ""


func _ready() -> void:
	# Selbst-Test nur mit Env RAGESPACE_SYSINFO_SELFTEST (Muster 6.9d).
	if OS.get_environment("RAGESPACE_SYSINFO_SELFTEST") != "":
		if self_test() != 0:
			push_warning("RageSpace: System-Info-Selftest fehlgeschlagen.")


## Setzt den Context (main.gd) nach dem add_child(); Overlay + Tor-Timer.
func setup(main_node) -> void:
	_main = main_node
	_ensure_overlay()
	var timer := Timer.new()
	timer.wait_time = GATE_REFRESH_S
	timer.autostart = true
	timer.timeout.connect(_refresh)
	add_child(timer)
	_refresh()


## Aus main.gd pro Snapshot: Diff gegen system_id/zone_id (Tor-Zahl: Timer).
func feed_snapshot(snapshot: Dictionary) -> void:
	var new_system_id := str(snapshot.get("system_id", ""))
	var new_zone_id := str(snapshot.get("zone_id", ""))
	if new_system_id == _system_id and new_zone_id == _zone_id:
		return
	_system_id = new_system_id
	_zone_id = new_zone_id
	_refresh()


## Trennung (main.gd::_clear_ships): Panel verbergen + Spiegel zuruecksetzen.
func clear() -> void:
	_system_id = ""
	_zone_id = ""
	if _root != null:
		_root.visible = false


## Viewport-Unterseite der Info-Box — Stacking-Anker (v0.1.6.56), siehe cockpit_sensors.gd.
func info_panel_bottom_y() -> float:
	return _box.offset_bottom if _box != null else MARGIN_PX


## Zeilen neu aufbauen (Timer + Snapshot-Diff); altes .so/kein system_id: aus.
func _refresh() -> void:
	var net = _main.network if _main != null else null
	if net == null or not net.has_method("get_system_name") or _system_id == "":
		_root.visible = false
		return
	_root.visible = true
	var system_name := str(net.get_system_name(_system_id))
	if system_name.is_empty(): system_name = _system_id  # ID-Fallback (Muster 6.9d).
	var status := float(net.get_security_status(_system_id))
	var level := round_security(status)
	if level == 0.0: level = 0.0  # -0.0 -> +0.0 ("%.1f" zeigt sonst "-0.0").
	var color := security_color(status)
	_name_label.text = system_name
	_level_label.text = "%.1f" % level
	_level_label.add_theme_color_override("font_color", color)
	_class_label.text = LOCALES.t("hud.system_class_" + security_class(status))
	_class_label.add_theme_color_override("font_color", color)
	# Zonen-Zeile: zone_id -> Katalog-Name (leer = Zeile verbergen).
	var zone_name := ""
	if not _zone_id.is_empty() and net.has_method("get_zone_name"):
		zone_name = str(net.get_zone_name(_zone_id))
	_zone_label.text = zone_name
	_zone_label.visible = not zone_name.is_empty()
	# Sprungtor-Anzahl: Katalog-Objekte kind == "stargate" im System.
	var gates := 0
	if net.has_method("get_space_objects"):
		for obj in net.get_space_objects():
			if obj is Dictionary and str(obj.get("kind", "")) == "stargate" \
					and str(obj.get("system_id", "")) == _system_id:
				gates += 1
	_gates_label.text = LOCALES.t("hud.system_gates", [gates])


## Overlay-Aufbau (Projekt-Regel: add_child VOR Anker/Offsets).
func _ensure_overlay() -> void:
	var layer := CanvasLayer.new()
	layer.layer = INFO_LAYER
	add_child(layer)
	_root = Control.new()
	_root.mouse_filter = Control.MOUSE_FILTER_IGNORE
	layer.add_child(_root)
	_root.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	_box = VBoxContainer.new()
	_box.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_root.add_child(_box)
	_box.set_anchors_and_offsets_preset(Control.PRESET_TOP_LEFT)
	_box.offset_left = MARGIN_PX
	_box.offset_top = MARGIN_PX
	_box.offset_right = MARGIN_PX + BOX_WIDTH_PX
	_box.offset_bottom = MARGIN_PX + 120.0
	var head := HBoxContainer.new()  # Zeile 1: Name + Stufe (Stufe = Security-Farbe).
	head.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_box.add_child(head)
	_name_label = _make_label("", TEXT_C, 15)
	_level_label = _make_label("", TEXT_C, 15)
	_class_label = _make_label("", TEXT_C, 13)
	_zone_label = _make_label("", TEXT_C, 13)
	_gates_label = _make_label("", TEXT_C, 13)
	for label in [_name_label, _level_label]:
		head.add_child(label)
	for label in [_class_label, _zone_label, _gates_label]:
		_box.add_child(label)
	_root.visible = false  # Bis zum ersten Snapshot mit system_id.


## Label wie im Cockpit (cockpit_hud::_make_label): klein + Outline.
func _make_label(text: String, color: Color, font_px: int) -> Label:
	var label := Label.new()
	label.text = text
	label.mouse_filter = Control.MOUSE_FILTER_IGNORE
	label.add_theme_color_override("font_color", color)
	label.add_theme_color_override("font_outline_color", Color(0, 0, 0, 0.85))
	label.add_theme_constant_override("outline_size", 3)
	label.add_theme_font_size_override("font_size", font_px)
	return label


## EVE-Rundungsregel (Spec 6.9e); Godot round() rundet .5 von null weg.
func round_security(status: float) -> float:
	if status == 0.0: return 0.0
	if status > 0.0 and status < 0.05: return 0.1
	return round(status * 10.0) / 10.0


## EVE-Klassen (ROHWERT): High >= 0.45, Low 0 < x < 0.45, Null <= 0.0.
func security_class(status: float) -> String:
	if status >= 0.45: return "high"
	if status > 0.0: return "low"
	return "null"


## EVE-Farbtabelle (Hex 1:1, Spec) auf der GERUNDETEN Stufe; hoechste zuerst.
func security_color(status: float) -> Color:
	var level := round_security(status)
	var table := [
		[1.0, 0x2C75E1], [0.9, 0x399AEB], [0.8, 0x4ECEF8], [0.7, 0x60DBA3],
		[0.6, 0x71E754], [0.5, 0xF5FF83], [0.4, 0xDC6C06], [0.3, 0xCE440F],
		[0.2, 0xBB1116], [0.1, 0x731F1F],
	]
	for entry in table:
		if level >= entry[0]:
			return _hex_color(entry[1])
	return _hex_color(0x8D3163)


## Hex (0xRRGGBB) -> Color: Kanaele /255 wie die Cockpit-Palette.
func _hex_color(rgb: int) -> Color:
	return Color(float((rgb >> 16) & 0xFF) / 255.0, float((rgb >> 8) & 0xFF) / 255.0, float(rgb & 0xFF) / 255.0)


## Selbst-Test (env-gated): alle Spec-6.9e-Cases (Rundung, Klassen, 0.95-Farbe).
func self_test() -> int:
	var errors := 0
	errors += _check(round_security(0.0) == 0.0 and security_class(0.0) == "null", "0.0 -> 0.0 / null")
	errors += _check(absf(round_security(0.03) - 0.1) < 1e-6, "0.03 -> 0.1")
	errors += _check(absf(round_security(0.04) - 0.1) < 1e-6, "0.04 -> 0.1")
	errors += _check(absf(round_security(0.06) - 0.1) < 1e-6, "0.06 -> 0.1")
	errors += _check(absf(round_security(0.44) - 0.4) < 1e-6 and security_class(0.44) == "low", "0.44 -> 0.4 / low")
	errors += _check(absf(round_security(0.45) - 0.5) < 1e-6 and security_class(0.45) == "high", "0.45 -> 0.5 / high")
	errors += _check(round_security(-0.04) == 0.0 and security_class(-0.04) == "null", "-0.04 -> -0.0 / null")
	errors += _check(security_color(0.95) == _hex_color(0x2C75E1), "0.95 -> 1.0 -> #2C75E1")
	print("[SYSINFO-SELFTEST] Fehler: %d" % errors)
	return errors


func _check(condition: bool, label: String) -> int:
	if not condition:
		print("[SYSINFO-SELFTEST] FEHLER: %s" % label)
		return 1
	return 0
