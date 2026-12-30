extends RefCounted
## Target-Sensors-Panel des Cockpit-HUDs (Roadmap Prompt 6.7/6.13,
## v0.1.6.13) — ausgelagert aus cockpit_hud.gd wegen des 450-Zeilen-
## Dateilimits (Muster: overview_window_chrome.gd). Oben links zeigt das
## Panel das gesperrte Ziel: Name, Typ, Distanz in f64 (Zwei-Ebenen-Regel,
## Vector3 aus dem Snapshot) mit der 6.6-Quantisierung (50 m / 5 km) und
## Tempo, plus Ziel-Schild/-Hull-Balken im Steps-Look. Palette, Label- und
## Balken-Helfer kommen per Hud-Referenz ("GDScript-Member sind Konvention,
## keine Sperre" — so dokumentiert im Chrome-Selbsttest); daher KEIN
## Preload-Zirkel (cockpit_hud.gd preloadet dieses Skript, nicht umgekehrt).
##
## Kein `class_name` (headless-freundlich).

const LOCALES := preload("res://scripts/locales.gd")
const FORMAT_UTILS := preload("res://scripts/format_utils.gd")

## Distanz-Quantisierung (Anti-Flicker, wie overview_model 6.10).
const QUANTUM_NEAR_M := 50.0
const QUANTUM_FAR_M := 5000.0
## HUD-Stacking (6.9e-Fix v0.1.6.56): Top dynamisch unter der System-Info
## (info_panel_bottom_y() + GAP), Hoehe wie 6.12 (268 - 24); Fallback 24 px.
const STACK_GAP_PX := 8.0
const PANEL_HEIGHT_PX := 244.0
const PANEL_TOP_FALLBACK_PX := 24.0

## Die Cockpit-HUD-Wirt-Instanz (ungetypt: Palette + Helfer + Konstanten).
var _hud = null
var _sensors: Dictionary = {}
var _sensor_hidden: Array = []
var _sensor_bars: Dictionary = {}
var _panel: PanelContainer = null ## Gestacked in _apply_stacking() (v0.1.6.56).


func setup(hud) -> void:
	_hud = hud


## Baut das Panel oben links als Kind von `root` — Top dynamisch unter der
## System-Info (HUD-Stacking v0.1.6.56), Breite/Hoehe fix wie 6.12 (24..320).
func build(root: Control) -> void:
	var panel := PanelContainer.new()
	panel.name = "SensorsPanel"
	panel.mouse_filter = Control.MOUSE_FILTER_IGNORE
	var sb := StyleBoxFlat.new()
	sb.bg_color = _hud.PANEL_FILL
	sb.border_color = _hud.ACCENT
	sb.set_border_width_all(1)
	sb.set_corner_radius_all(4)
	sb.set_content_margin_all(10.0)
	panel.add_theme_stylebox_override("panel", sb)
	root.add_child(panel)
	panel.anchor_top = 0.0
	panel.anchor_bottom = 0.0
	panel.anchor_left = 0.0
	panel.anchor_right = 0.0
	panel.offset_left = 24.0
	panel.offset_right = 320.0
	_panel = panel
	_apply_stacking()
	var box := VBoxContainer.new()
	box.mouse_filter = Control.MOUSE_FILTER_IGNORE
	box.add_theme_constant_override("separation", 4)
	panel.add_child(box)
	_sensors["header"] = _hud._make_label(LOCALES.t("hud.sensors_header"), _hud.ACCENT2, 15)
	box.add_child(_sensors["header"])
	for spec in [["name", 14], ["type", 13], ["dist", 13], ["speed", 13]]:
		# Expliziter Typ statt `:=` — _hud ist ungetypt (Variant-Rueckgabe).
		var label: Label = _hud._make_label("", _hud.TEXT_C, int(spec[1]))
		box.add_child(label)
		_sensors[spec[0]] = label
		_sensor_hidden.append(label)
	_sensors["none"] = _hud._make_label(LOCALES.t("hud.sensors_none"), _hud.WARN, 13)
	box.add_child(_sensors["none"])
	for key in ["shield", "hull"]:
		var row := HBoxContainer.new()
		row.mouse_filter = Control.MOUSE_FILTER_IGNORE
		row.add_theme_constant_override("separation", 6)
		box.add_child(row)
		# Expliziter Typ statt `:=` — _hud ist ungetypt (Variant-Rueckgabe).
		var label: Label = _hud._make_label(LOCALES.t("hud.bar_" + key), _hud.ACCENT2, 11)
		row.add_child(label)
		_sensor_bars[key + "_label"] = label
		var bar := TextureProgressBar.new()
		bar.mouse_filter = Control.MOUSE_FILTER_IGNORE
		bar.custom_minimum_size = Vector2(180, 8)
		bar.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		row.add_child(bar)
		_sensor_hidden.append(row)
		_sensor_bars[key] = {"bar": bar, "label": label, "segments": 0}
	# v0.1.6.18 (6.7b/T3): Initialzustand = Leerzustand (kein Ziel) — sonst
	# waeren vor dem ersten feed() alle Detailzeilen + Balken leer sichtbar.
	clear()


## Stacking (6.9e-Fix v0.1.6.56): Top = tatsaechliche Unterseite der System-Info
## + GAP (dynamisch via info_panel_bottom_y(), Single Source of Truth); ohne
## Info-Context (nicht verdrahtet) Fallback auf den bisherigen 24-px-Anker.
func _apply_stacking() -> void:
	var info = _hud.system_info_panel if _hud != null else null
	var top := PANEL_TOP_FALLBACK_PX
	if info != null and info.has_method("info_panel_bottom_y"):
		top = float(info.info_panel_bottom_y()) + STACK_GAP_PX
	_panel.offset_top = top
	_panel.offset_bottom = top + PANEL_HEIGHT_PX


## Statische Locale-Texte neu setzen (Sprachwechsel live, wie 6.12).
func refresh_static() -> void:
	_sensors["header"].text = LOCALES.t("hud.sensors_header")
	_sensors["none"].text = LOCALES.t("hud.sensors_none")
	for key in ["shield", "hull"]:
		_sensor_bars[key + "_label"].text = LOCALES.t("hud.bar_" + key)


## Zeigt das gesperrte Ziel `target` relativ zum eigenen Schiff `own`.
func feed(target: Dictionary, own: Dictionary) -> void:
	_sensors["none"].visible = false
	for node in _sensor_hidden:
		node.visible = true
	_sensors["name"].text = str(target.get("ship_template_id", ""))
	_sensors["type"].text = LOCALES.t("hud.sensors_type", [LOCALES.t("overview.type_ship")])
	var own_pos: PackedFloat64Array = _to_f64(own.get("position", Vector3.ZERO))
	var tgt_pos: PackedFloat64Array = _to_f64(target.get("position", Vector3.ZERO))
	_sensors["dist"].text = LOCALES.t("hud.sensors_distance", [FORMAT_UTILS.format_distance(_quantize_distance(_distance_m(own_pos, tgt_pos)))])
	var tv: Vector3 = target.get("velocity", Vector3.ZERO)
	_sensors["speed"].text = LOCALES.t("hud.sensors_speed", [FORMAT_UTILS.format_speed(tv.length())])
	_hud._configure_bar("t_shield", _sensor_bars["shield"], _hud._segments_for(float(target.get("max_shield_hp", 0.0))), _hud.ACCENT)
	_hud._configure_bar("t_hull", _sensor_bars["hull"], _hud._segments_for(float(target.get("max_hull_hp", 0.0))), _hud.GOOD)
	_hud._apply_bar(_sensor_bars["shield"], _hud._hp_fraction(target, "shield_hp", "max_shield_hp"))
	_hud._apply_bar(_sensor_bars["hull"], _hud._hp_fraction(target, "hull_hp", "max_hull_hp"))


## Kein Ziel (oder Verbindung getrennt): Detailzeilen ausblenden.
func clear() -> void:
	_sensors["none"].visible = true
	for node in _sensor_hidden:
		node.visible = false


## Snapshot-Position (Vector3) als f64 — Zwei-Ebenen-Regel wie overview_model.gd.
func _to_f64(v: Variant) -> PackedFloat64Array:
	if v is Vector3:
		var vec: Vector3 = v
		return PackedFloat64Array([vec.x, vec.y, vec.z])
	return PackedFloat64Array([0.0, 0.0, 0.0])


func _distance_m(a: PackedFloat64Array, b: PackedFloat64Array) -> float:
	var dx := float(a[0]) - float(b[0])
	var dy := float(a[1]) - float(b[1])
	var dz := float(a[2]) - float(b[2])
	return sqrt(dx * dx + dy * dy + dz * dz)


## Quantisiert auf die Anzeige-Stufen (50 m unter 10 km, 5 km darueber).
func _quantize_distance(meters: float) -> float:
	if meters < FORMAT_UTILS.KM_THRESHOLD_M:
		return floorf(meters / QUANTUM_NEAR_M) * QUANTUM_NEAR_M
	return floorf(meters / QUANTUM_FAR_M) * QUANTUM_FAR_M