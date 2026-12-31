extends CanvasLayer
## Cockpit-HUD (Roadmap Prompt 6.7/6.13, v0.1.6.13) — die Cockpit-Konsole
## ist das Vektor-Asset `res://assets/ui/hud_console.svg` (aus
## assets_data/ui/hud/hud.svg verschoben, ViewBox 1040x116, res://-Import
## via ResourceLoader). Konsole = CONSOLE_W_FRAC (62 %) der Viewport-
## Breite, unten zentriert (pure Funktion console_rect). Anzeigen in den
## vermessenen SVG-Regionen: SHO/ARM/HUL links (echte Werte + %-Anzeige),
## PWR/SYS rechts (Platzhalter "(demnächst)" — kein Capacitor im Snapshot,
## Entscheidung v0.1.6.13), Velocity-/Thrust-Zentrum Mitte, 6 Slot-Platten
## 1:1 auf die SVG-Slots (Key/Name/Status; Leer-Zustand bis Server-
## Fitting-Spiegel). Sensors-Panel → cockpit_sensors.gd (Dateilimit).
##
## Daten: World-Snapshot (30 Hz) ueber main.gd::feed_snapshot — Felder
## gemaess godot_bridge.rs::snapshot_dictionary (shield_hp/max_shield_hp,
## armor_hp/max_armor_hp, hull_hp/max_hull_hp, cruise_state, locked_target).
## Distanz in f64 (Zwei-Ebenen-Regel) mit der 6.6-Quantisierung; Einheiten
## via format_utils.gd. Texte ueber LOCALES (hud.*-Schluessel; de/en-JSON +
## cockpit_locale_fallback.gd). Palette = SVG-Farben (#29c5ff/#8ce4ff/
## #9be8ff/#155382; Text #D8ECF8, Warn #FF9A3C, Gut #7CE87C). Selbst-Test:
## Env RAGESPACE_HUD_SELFTEST -> cockpit_hud_selftest.gd.
##
## Kein `class_name` (headless-freundlich, Muster wie overview_panel.gd).

const LOCALES := preload("res://scripts/locales.gd")
const FORMAT_UTILS := preload("res://scripts/format_utils.gd")
## v0.1.6.13: Sensors-Panel + Selbst-Test als eigene Dateien (450-Zeilen-
## Limit). Der Selbst-Test preloadet NICHT zurueck (Zirkel-Schutz).
const COCKPIT_SENSORS_SCRIPT := preload("res://scripts/cockpit_sensors.gd")
const COCKPIT_HUD_SELFTEST_SCRIPT := preload("res://scripts/cockpit_hud_selftest.gd")

## Konsolen-Asset: Vektor-HUD (ViewBox 1040x116) als res://-Import.
const CONSOLE_TEX_PATH := "res://assets/ui/hud_console.svg"
const TEX_W := 1040.0
const TEX_H := 116.0
## Konsolen-Breite als Anteil der Viewport-Breite (monoton skalierend).
const CONSOLE_W_FRAC := 0.62
## v0.1.6.18 (6.7b/T2): Unterrand-Marge — hebt die Konsole vom Viewport-Boden
## (vorher buendig; bei 1080p: 21,6 px Luft unter der Konsole).
const CONSOLE_BOTTOM_MARGIN_FRAC := 0.02
## SVG-Regionen der hud.svg: Inhalt-Boxen (Sicherheitsrechtecke in den
## schraegen Trapazen — die volle BBox 226-406 / 634-814 liesse Text aus
## dem Rand laufen) + Hauptpanel (Velocity-/Thrust-Zentrum, Text zentriert).
const REGION_LEFT := Rect2(260, 28, 130, 43)
const REGION_RIGHT := Rect2(650, 28, 130, 43)
const REGION_MAIN := Rect2(401, 10, 238, 63)
## Die 6 Konsolen-Slots der hud.svg (translate(148|273|398|523|648|773,
## 83), Polygon 119x27) — Platten 1:1 hierauf, Textzeile darin.
const SLOT_RECTS := [
	Rect2(148, 83, 119, 27), Rect2(273, 83, 119, 27), Rect2(398, 83, 119, 27),
	Rect2(523, 83, 119, 27), Rect2(648, 83, 119, 27), Rect2(773, 83, 119, 27),
]

## Themen-Palette (ROADMAP 6.7/6.13, exakt aus der hud.svg).
const PANEL_FILL := Color(0.082, 0.325, 0.510, 0.58) ## #155382 @ 58 %
const ACCENT := Color(0.161, 0.773, 1.0) ## #29c5ff
const ACCENT2 := Color(0.549, 0.894, 1.0) ## #8ce4ff
const GLOW2 := Color(0.608, 0.910, 1.0) ## #9be8ff
const TEXT_C := Color(0.847, 0.925, 0.973) ## #d8ecf8
const WARN := Color(1.0, 0.604, 0.235) ## #ff9a3c
const GOOD := Color(0.486, 0.910, 0.486) ## #7ce87c

## Zustands-Balken: Segmente aus max HP (50 HP/Segment, geklemmt); Puls.
const HP_PER_SEGMENT := 50.0
const MIN_SEGMENTS := 4
const MAX_SEGMENTS := 12
const HULL_PULSE_FRACTION := 0.25
const PULSE_HZ := 1.5
const PULSE_PEAK := 1.3

## Cruise-Phase (godot_bridge: 0 aus, 1 laedt auf, 2 aktiv, 3 entlaedt)
## -> Thrust-Status-Schluessel.
const THRUST_STATUS_KEYS := ["thrust_ready", "thrust_spool", "thrust_active", "thrust_cooldown"]

# --- Laufzeit-Zustand ---
var _root: Control
var _console_bg: TextureRect
var _bars: Dictionary = {}
var _tex_cache: Dictionary = {}
var _center_box: Control
var _vel_label: Label
var _thrust_label: Label
var _sensors_mod = null ## cockpit_sensors.gd (setup/build/feed/clear)
## v0.1.6.56 (6.9e-Fix, HUD-Stacking): Referenz auf das System-Info-Panel
## (system_info_hud.gd) — main.gd setzt sie VOR dem add_child(), damit das
## Sensors-Panel in cockpit_sensors.gd dynamisch darunter stapeln kann.
var system_info_panel = null
var _slot_plates: Array = []
var _slot_labels: Array = [] ## je Platte ein zentrales Label (Inhalt folgt mit dem Server-Fitting-Spiegel)
var _bar_boxes: Array = [] ## VBox je Trapez-Spalte (links/rechts)
var _scaled_labels: Array = [] ## {"label","base","min_w"} — Schrift skaliert mit s
var _pulse_t := 0.0
var _hull_frac := -1.0


func _ready() -> void:
	_root = Control.new()
	_root.name = "CockpitRoot"
	_root.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(_root)
	_root.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	_root.resized.connect(_relayout)
	_build_console()
	_build_bars()
	_build_rack()
	_build_center()
	# v0.1.6.13: Sensors-Panel ausgelagert (Dateilimit); Helfer/Palette
	# kommen per Referenz (kein Preload-Zirkel).
	_sensors_mod = COCKPIT_SENSORS_SCRIPT.new()
	_sensors_mod.setup(self)
	_sensors_mod.build(_root)
	_refresh_static()
	_relayout()
	# Selbst-Test (nur mit Env RAGESPACE_HUD_SELFTEST), Muster wie
	# overview_panel.gd: Coroutine wartet Frames fuer das Live-Layout.
	if OS.get_environment("RAGESPACE_HUD_SELFTEST") != "":
		var hud_selftest := COCKPIT_HUD_SELFTEST_SCRIPT.new()
		hud_selftest.setup(self)
		var hud_errors: int = await hud_selftest.run()
		if hud_errors != 0:
			push_warning("RageSpace: Cockpit-HUD-Selftest fehlgeschlagen.")


## Konsolen-Hintergrund: hud.svg als res://-Import (STRETCH_SCALE — die
## Geometrie setzt _relayout 1:1 auf console_rect). Fehlt der Import,
## bleibt die TextureRect leer — alle Panels funktionieren weiter.
func _build_console() -> void:
	_console_bg = TextureRect.new()
	_console_bg.name = "ConsoleBg"
	_console_bg.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_console_bg.stretch_mode = TextureRect.STRETCH_SCALE
	_console_bg.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	if ResourceLoader.exists(CONSOLE_TEX_PATH):
		_console_bg.texture = ResourceLoader.load(CONSOLE_TEX_PATH)
	else:
		push_warning("RageSpace: Cockpit-Konsole: %s fehlt (godot --import?)." % CONSOLE_TEX_PATH)
	_root.add_child(_console_bg)


## Konsolen-Rect fuer einen Viewport (PURE Funktion — nutzt _relayout und
## der Selbst-Test): Breite = CONSOLE_W_FRAC * viewport.x, Hoehe aus dem
## SVG-Aspekt 1040:116, horizontal zentriert, mit Unterrand-Marge (6.7b).
func console_rect(viewport: Vector2) -> Rect2:
	var w := viewport.x * CONSOLE_W_FRAC
	var h := w * TEX_H / TEX_W
	var margin := viewport.y * CONSOLE_BOTTOM_MARGIN_FRAC
	return Rect2(Vector2((viewport.x - w) * 0.5, viewport.y - margin - h), Vector2(w, h))


## Viewport-Resize: Konsolen-Rect (console_rect) + Trapez-Spalten, Zentrum
## und Slot-Platten 1:1 transformiert (SVG-Koordinate * Scale s, Ursprung
## console_rect.position); Schriftegroessen skalieren mit s (Basis in
## _scaled_labels, Clamp >= 8 px). Anker bleiben (0,0): Offsets = Px.
func _relayout() -> void:
	if _root == null or _console_bg == null or _root.size.x <= 0.0:
		return
	var vp: Vector2 = _root.size
	var r: Rect2 = console_rect(vp)
	var s := r.size.x / TEX_W
	_place(_console_bg, r)
	if _bar_boxes.size() > 1:
		_place(_bar_boxes[0], _svg_rect(REGION_LEFT, r, s))
		_place(_bar_boxes[1], _svg_rect(REGION_RIGHT, r, s))
	if _center_box != null:
		_place(_center_box, _svg_rect(REGION_MAIN, r, s))
	for i in _slot_plates.size():
		_place(_slot_plates[i], _svg_rect(SLOT_RECTS[i], r, s))
	for entry in _scaled_labels:
		var px := maxi(8, int(round(float(entry["base"]) * s)))
		entry["label"].add_theme_font_size_override("font_size", px)
		var factor := float(entry["min_w"])
		if factor > 0.0:
			entry["label"].custom_minimum_size = Vector2(round(px * factor), 0)


## SVG-Region -> Viewport-Rect (Ursprung Konsole, Scale s).
func _svg_rect(region: Rect2, r: Rect2, s: float) -> Rect2:
	return Rect2(r.position + region.position * s, region.size * s)


## Setzt die Offsets eines Controls auf ein Viewport-Rect (Anker (0,0)).
func _place(node: Control, rect: Rect2) -> void:
	node.anchor_left = 0.0
	node.anchor_top = 0.0
	node.anchor_right = 0.0
	node.anchor_bottom = 0.0
	node.offset_left = rect.position.x
	node.offset_top = rect.position.y
	node.offset_right = rect.position.x + rect.size.x
	node.offset_bottom = rect.position.y + rect.size.y


## Fuenf Zustands-Balken in die Trapez-Regionen: SHO/ARM/HUL links (echte
## Werte + %-Anzeige), PWR/SYS rechts (reiner Platzhalter — der Snapshot
## traegt keinen Capacitor, Entscheidung v0.1.6.13: Zeile vollstaendig,
## Balken leer/gedimmt, Wert "(demnächst)"). Zeile = Label + Steps-Balken
## + Wert; die Geometrie setzt _relayout (REGION_LEFT/RIGHT).
func _build_bars() -> void:
	# v0.1.6.17 (6.7c): linke Spalte "dicht" — 3 Zeilen (SHO/ARM/HUL) müssen in
	# die SVG-Trapez-Region (REGION_LEFT, Hoehe 43) passen; ohne verdichtung
	# (Font 12 + Sep 3 + Balken 10) uebersteht HUL die Region unten.
	_bar_boxes.append(_bar_column(["shield", "armor", "hull"], 3.4, true))
	_bar_boxes.append(_bar_column(["power", "systems"], 5.6, false))
	# Platzhalter-Balken einmalig konfigurieren (gedimmte Steps-Zellen;
	# Value bleibt 0 — _apply_bar laeuft fuer PWR/SYS nie).
	_configure_bar("power", _bars["power"], 8, ACCENT2)
	_configure_bar("systems", _bars["systems"], 4, TEXT_C)


func _bar_column(keys: Array, value_min_w: float, dense := false) -> VBoxContainer:
	var box := VBoxContainer.new()
	box.mouse_filter = Control.MOUSE_FILTER_IGNORE
	# v0.1.6.17 (6.7c): dichte Variante — kleiner Separation + Font, damit alle
	# Zeilen in die SVG-Region passen (siehe _build_bars).
	box.add_theme_constant_override("separation", 1 if dense else 3)
	_root.add_child(box)
	for key in keys:
		var row := HBoxContainer.new()
		row.mouse_filter = Control.MOUSE_FILTER_IGNORE
		row.add_theme_constant_override("separation", 6)
		box.add_child(row)
		var label := _scaled_label(LOCALES.t("hud.bar_" + key), ACCENT2, 10 if dense else 12, 2.4)
		label.clip_text = true
		row.add_child(label)
		var bar := TextureProgressBar.new()
		bar.mouse_filter = Control.MOUSE_FILTER_IGNORE
		bar.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		bar.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		bar.custom_minimum_size = Vector2(20.0 if dense else 24.0, 8.0 if dense else 10.0)
		row.add_child(bar)
		var value := _scaled_label("", TEXT_C, 10 if dense else 11, value_min_w)
		value.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
		value.clip_text = true
		row.add_child(value)
		_bars[key] = {"bar": bar, "label": label, "value": value, "segments": 0}
	return box


## Sechs Rack-Platten 1:1 auf die SVG-Slots (SLOT_RECTS; Geometrie in
## _relayout). Die SVG zeichnet bereits Slot-Rahmen + Eckschuhe, daher nur
## dezenter Inhalts-Anker (Fill 0.16); das zentrale Label bleibt im
## Leerzustand leer, bis der Server-Fitting-Spiegel kommt (Roadmap 6.13).
func _build_rack() -> void:
	for _i in SLOT_RECTS.size():
		var plate := Panel.new()
		plate.mouse_filter = Control.MOUSE_FILTER_IGNORE
		var sb := StyleBoxFlat.new()
		sb.bg_color = Color(PANEL_FILL.r, PANEL_FILL.g, PANEL_FILL.b, 0.16)
		sb.border_color = GLOW2
		sb.set_border_width_all(1)
		sb.set_corner_radius_all(3)
		plate.add_theme_stylebox_override("panel", sb)
		_root.add_child(plate)
		_slot_plates.append(plate)
		var label := _make_label("", ACCENT2, 11)
		label.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
		label.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
		label.clip_text = true
		plate.add_child(label)
		label.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
		_slot_labels.append(label)


## Velocity-/Thrust-Zentrum im Hauptpanel (REGION_MAIN; Geometrie in
## _relayout). Die Schrift skaliert mit dem Konsolen-Scale (_scaled_label).
func _build_center() -> void:
	_center_box = VBoxContainer.new()
	_center_box.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_center_box.alignment = BoxContainer.ALIGNMENT_CENTER
	_root.add_child(_center_box)
	_vel_label = _scaled_label("", TEXT_C, 22)
	_vel_label.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	_center_box.add_child(_vel_label)
	_thrust_label = _scaled_label("", ACCENT2, 15)
	_thrust_label.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	_center_box.add_child(_thrust_label)


func _make_label(text: String, color: Color, font_px: int) -> Label:
	var label := Label.new()
	label.text = text
	label.mouse_filter = Control.MOUSE_FILTER_IGNORE
	label.add_theme_color_override("font_color", color)
	label.add_theme_color_override("font_outline_color", Color(0, 0, 0, 0.85))
	label.add_theme_constant_override("outline_size", 3)
	label.add_theme_font_size_override("font_size", font_px)
	return label


## Label mit mitwachsender Schrift: `base_px` multipliziert _relayout mit
## dem Konsolen-Scale s (Clamp >= 8 px). `min_w_factor` setzt
## custom_minimum_size.x = Pixelhoehe * Faktor — feste Spaltenbreite gegen
## Jitter, damit "100%" / "(demnaechst)" den Balken nicht auffressen.
func _scaled_label(text: String, color: Color, base_px: int, min_w_factor: float = 0.0) -> Label:
	var label := _make_label(text, color, base_px)
	_scaled_labels.append({"label": label, "base": base_px, "min_w": min_w_factor})
	return label


## Segment-Texturen je Balken: Hintergrund (gedimmter Tint) + Fuellung
## (weiss, tint_progress faerbt); 8-px-Zellen mit 2 px durchsichtigem Spalt
## => Steps-Look. Cache pro Schluessel+Segmentzahl (Snapshot kommt 30 Hz).
func _bar_textures(key: String, segments: int, tint: Color) -> Array:
	var cache_key := "%s:%d" % [key, segments]
	if _tex_cache.has(cache_key):
		return _tex_cache[cache_key]
	var cell := 8
	var width := segments * cell
	var bg := Image.create_empty(width, 10, false, Image.FORMAT_RGBA8)
	var fg := Image.create_empty(width, 10, false, Image.FORMAT_RGBA8)
	var dim: Color = tint.darkened(0.65)
	dim.a = 0.45
	bg.fill(dim)
	fg.fill(Color(1, 1, 1, 1))
	for i in range(1, segments):
		for x in range(i * cell - 2, i * cell):
			for y in range(10):
				bg.set_pixel(x, y, Color(dim.r, dim.g, dim.b, 0))
				fg.set_pixel(x, y, Color(1, 1, 1, 0))
	var result := [ImageTexture.create_from_image(bg), ImageTexture.create_from_image(fg)]
	_tex_cache[cache_key] = result
	return result


func _configure_bar(key: String, state: Dictionary, segments: int, tint: Color) -> void:
	if int(state.get("segments", 0)) == segments:
		return
	var texes: Array = _bar_textures(key, segments, tint)
	state["bar"].texture_under = texes[0]
	state["bar"].texture_progress = texes[1]
	state["bar"].tint_progress = tint
	state["segments"] = segments


## Steps-Quantisierung im Code (Value rastet auf Segmentgrenzen ein); der
## Wert-Text zeigt das rohe Prozent (Sensor-Balken haben keinen Wert-Text).
func _apply_bar(state: Dictionary, fraction: float) -> void:
	var bar: TextureProgressBar = state["bar"]
	var segments := maxi(int(state.get("segments", 0)), MIN_SEGMENTS)
	var stepped := clampf(floorf(clampf(fraction, 0.0, 1.0) * float(segments)) / float(segments), 0.0, 1.0)
	bar.value = stepped * 100.0
	var value_label: Label = state.get("value")
	if value_label != null:
		value_label.text = "%d%%" % int(round(clampf(fraction, 0.0, 1.0) * 100.0))


func _segments_for(max_hp: float) -> int:
	if max_hp <= 0.0:
		return MIN_SEGMENTS
	return clampi(int(round(max_hp / HP_PER_SEGMENT)), MIN_SEGMENTS, MAX_SEGMENTS)


func _hp_fraction(entry: Dictionary, hp_key: String, max_key: String) -> float:
	var max_hp := float(entry.get(max_key, 0.0))
	if max_hp <= 0.0:
		return 0.0
	return clampf(float(entry.get(hp_key, 0.0)) / max_hp, 0.0, 1.0)


## Statische Locale-Texte neu setzen (Sprachwechsel live, wie fitting).
## PWR/SYS sind Platzhalter (overview.action_soon = "(demnaechst)"/
## "(coming soon)") — der Snapshot traegt keinen Capacitor (6.13).
func _refresh_static() -> void:
	_sensors_mod.refresh_static()
	for key in _bars:
		_bars[key]["label"].text = LOCALES.t("hud.bar_" + key)
	for key in ["power", "systems"]:
		_bars[key]["value"].text = LOCALES.t("overview.action_soon")


## main.gd speist pro WorldSnapshot (30 Hz): eigene Balken, Zentrum und
## Sensors-Panel (cockpit_sensors.gd); `max_speed_m_s` ist das Template-
## Limitspeed fuer das Velocity-Prozent im Zentrum (6.69; PWR Platzhalter).
func feed_snapshot(snapshot: Dictionary, own_entity_id: int, max_speed_m_s: float) -> void:
	_refresh_static()
	var ships: Array = snapshot.get("ships", [])
	var own: Dictionary = _find_ship(ships, own_entity_id)
	if own.is_empty():
		_sensors_mod.clear()
		return
	_update_own_bars(own)
	_update_center(own, max_speed_m_s)
	var target: Dictionary = _find_ship(ships, int(snapshot.get("locked_target", -1)))
	if target.is_empty():
		_sensors_mod.clear()
	else:
		_sensors_mod.feed(target, own)

func _find_ship(ships: Array, entity_id: int) -> Dictionary:
	for entry in ships:
		if int(entry.get("entity_id", -1)) == entity_id:
			return entry
	return {}

func _update_own_bars(own: Dictionary) -> void:
	_configure_bar("shield", _bars["shield"], _segments_for(float(own.get("max_shield_hp", 0.0))), ACCENT)
	_configure_bar("armor", _bars["armor"], _segments_for(float(own.get("max_armor_hp", 0.0))), GLOW2)
	_configure_bar("hull", _bars["hull"], _segments_for(float(own.get("max_hull_hp", 0.0))), GOOD)
	_apply_bar(_bars["shield"], _hp_fraction(own, "shield_hp", "max_shield_hp"))
	_apply_bar(_bars["armor"], _hp_fraction(own, "armor_hp", "max_armor_hp"))
	_hull_frac = _hp_fraction(own, "hull_hp", "max_hull_hp")
	_apply_bar(_bars["hull"], _hull_frac)
	# PWR/SYS: keine Applys — Platzhalter (6.13), die Balken bleiben leer.

func _update_center(own: Dictionary, max_speed_m_s: float) -> void:
	var velocity: Vector3 = own.get("velocity", Vector3.ZERO)
	_vel_label.text = "%s  %s" % [LOCALES.t("hud.velocity"), FORMAT_UTILS.format_speed(velocity.length())]
	var phase := clampi(int(own.get("cruise_state", 0)), 0, 3)
	# v0.1.6.69 (Nutzer 31.12.): Prozent = Velocity relativ zum Template-
	# Limitspeed, NICHT die rohe Schubachse. Cruise-Boost (speed_multiplier)
	# bewusst ignoriert (Normallimit). max_speed 0 (unbek. Template) => 0 %.
	var vel_pct := 0.0
	if max_speed_m_s > 0.0:
		vel_pct = clampf(velocity.length() / max_speed_m_s * 100.0, 0.0, 100.0)
	_thrust_label.text = "%s  -  %s" % [LOCALES.t("hud.speed_pct", [int(round(vel_pct))]), LOCALES.t("hud." + THRUST_STATUS_KEYS[phase])]

## Verbindung getrennt (main._clear_ships): echte Balken auf null (PWR/SYS
## bleiben Platzhalter), Sensors leer.
func reset() -> void:
	for key in ["shield", "armor", "hull"]:
		_apply_bar(_bars[key], 0.0)
	_hull_frac = -1.0
	_bars["hull"]["bar"].modulate = Color.WHITE
	_sensors_mod.clear()
	_vel_label.text = ""
	_thrust_label.text = ""

## Hull-Pulse unter 25 %: WARN x sin, Peak 1,3 (HDR ueber der Glow-
## Schwelle 1,2 bei ACES) — Pattern wie procedural_structures.gd.
func _process(delta: float) -> void:
	if _hull_frac < 0.0 or _hull_frac >= HULL_PULSE_FRACTION:
		_pulse_t = 0.0
		_bars["hull"]["bar"].modulate = Color.WHITE
		return
	_pulse_t += delta
	var k := 1.0 + (PULSE_PEAK - 1.0) * (0.5 + 0.5 * sin(TAU * PULSE_HZ * _pulse_t))
	_bars["hull"]["bar"].modulate = WARN * k