extends RefCounted
## Overview-Modell (Prompt 6.6, v0.1.6.7) — reine Datenlogik fuer das
## Uebersichts-Panel (overview_panel.gd) und die 3D-Brackets
## (space_brackets.gd); keine Node-/GUI-Abhaengigkeit. v0.1.6.24 (Bug 4):
## Distanz-Update-Gate (0,5 s) — frische Werte kommen aus _dist_cache.
##
## Datenquellen: WorldSnapshot (30 Hz: ships/asteroids/wrecks; ab v0.1.6.36
## (6.8i) `position` als f32 RELATIV zum Snapshot-`origin_m` (f64-Meter),
## Schiffe zusaetzlich `velocity`) + `network.get_space_objects()` (Katalog-
## Objekte, f64: `position_m_f64`, Fallback `grid_center_m_f64`) + Session-
## Bookmarks (client-lokal, speicherbasiert).
##
## Zwei-Ebenen-Regel: Zeilen-`pos_f64` und Distanzen bleiben absolute f64-
## Weltpositionen (GDScript-`float` == f64; Bookmark-Warps verlangen absolute
## Meter). Relative Snapshot-Positionen werden mit `origin_m` wieder absolut
## rekonstruiert — die f32-Quantisierung wirkt nur noch auf die kleine
## Relativ-Distanz, nicht mehr auf Katalog-Meter (~1,5e11). Brackets rechnen
## via `scene_position_f64()` f64-relativ -> f32-Szenenraum fuer
## `unproject_position()` (explizite Floating-Origin-Transformation).
## Anti-Jitter: Re-Sort fruehestens nach RESORT_INTERVAL_S, pausiert bei Hover
## oder offenem Menue. Distanz-Format: >= 0,1 AU -> AU, >= 10 km -> km, sonst m.
##
## Kein `class_name` (headless-freundlich, Muster wie locales.gd).

const LOCALES := preload("res://scripts/locales.gd")
## v0.1.6.12 (Prompt 6.7): Einheiten-Formatierung lebt jetzt in
## format_utils.gd (Dateilimit 450; geteilt mit cockpit_hud.gd). Re-Export
## haelt den Selbst-Test (unten) und overview_panel.gd unveraendert.
const FORMAT_UTILS := preload("res://scripts/format_utils.gd")
const AU_M := FORMAT_UTILS.AU_M
## Untergrenzen: 0,1 AU fuer das AU-Format, 10 km fuer das km-Format.
const AU_THRESHOLD_M := FORMAT_UTILS.AU_THRESHOLD_M
const KM_THRESHOLD_M := FORMAT_UTILS.KM_THRESHOLD_M

## Unter dieser Distanz bietet das Kontextmenue die "im Grid"-Aktionen
## (Approach/Orbit/Keep/Jump/Dock), darueber die Warp-Aktionen.
const GRID_MENU_THRESHOLD_M := 150_000.0
## Jump/Dock-Gate (ROADMAP 6.6): nur unterhalb dieser Distanz angeboten.
const DOCK_JUMP_GATE_M := 2_500.0

## Mindest-Abstand zweier automatischer Re-Sorts (Anti-Jitter; v0.1.6.10:
## 0.5 s -> 2.0 s). Distanz-Quantisierung (50 m unter 10 km, 5 km darueber)
## haelt formatierten Wert und Sortierordnung jitter-frei.
const RESORT_INTERVAL_S := 2.0
const QUANTUM_NEAR_M := 50.0
const QUANTUM_FAR_M := 5_000.0
## v0.1.6.24 (Bugliste 4): Distanz-Werte nur alle 0,5 s neu berechnen
## (Variant A: msec-Gate, kein Timer-Knoten); dazwischen zaehlt der Cache.
const DIST_REFRESH_MS := 500

## Filter-Tabs (Reihenfolge = Anzeige im Panel).
const FILTERS := ["all", "combat", "mining", "navigation", "bookmarks"]
## Arten unter "Navigation" (Stationen/Gates/Planeten + Monde/Bojen).
const NAVIGATION_KINDS := ["station", "stargate", "planet", "moon", "beacon"]

## Alle Zeilen (Unsortiert), pro Feed neu aufgebaut.
var rows: Array = []
## Sichtbare Zeilen (gefiltert + sortiert) — lesen Panel und Brackets.
var visible_rows: Array = []
## Filter-/Sortier-/Auswahl-Zustand.
var filter_name: String = "all"
var sort_column: String = "dist_m"
var sort_asc: bool = true
var selected_row_id: String = ""
## Hover-/Menue-Pausen-Flags (Anti-Jitter).
var hover_paused: bool = false
var menu_open: bool = false
## Session-Bookmarks (speicherbasiert): [{row_id, name, kind, pos_f64}].
var bookmarks: Array = []
## Ursprung (eigene Position, f64) des letzten Feeds — add_bookmark materialisiert
## die Bookmark-Zeile sofort mit diesem Ursprung (Distanz).
var _last_origin: PackedFloat64Array = PackedFloat64Array([0.0, 0.0, 0.0])

var _last_sort_ms: int = 0
## Anti-Jitter-Zustand (v0.1.6.10): quantisierte Distanz je Zeile (Gate) + letzte Sichtreihenfolge.
var _sort_dists: Dictionary = {}
var _order_index: Dictionary = {}
## Distanz-Cache je row_id + Zeitstempel des letzten Updates (v0.1.6.24 Bug 4).
## v0.1.6.41 (6.8n): Cache-Wert als Dictionary {value, timestamp} statt flachem
## float — das globale `_last_dist_ms` wurde pro Zeile ueberschrieben und gateete
## damit alle Folgezilen falsch aus (nur die erste Zeile bekam frische Werte).
var _dist_cache: Dictionary = {}


## Baut die Zeilen aus Snapshot + SpaceObjects neu auf; das eigene Schiff
## (own_entity_id) und Objekte fremder Systeme werden uebersprungen.
func feed(system_id: String, snapshot: Dictionary, space_objects: Array, own_entity_id: int) -> void:
	rows.clear()
	var origin := _own_position_f64(snapshot, own_entity_id)
	# 6.8i: `origin_m` vorhanden => `position` ist bereits relativ zum
	# Ursprung (nur noch additiv absolut rekonstruieren); sonst alter Pfad.
	var relative_wire := snapshot.has("origin_m")
	_last_origin = origin
	for entry in snapshot.get("ships", []):
		var entity_id := int(entry.get("entity_id", -1))
		if entity_id == own_entity_id:
			continue
		var velocity: Vector3 = entry.get("velocity", Vector3.ZERO)
		rows.append(_make_row(
			"ship:%d" % entity_id, "ship", "ship",
			str(entry.get("ship_template_id", "")),
			_snapshot_position_f64(entry, origin, relative_wire), origin,
			velocity.length(), entity_id, true))
	for entry in snapshot.get("asteroids", []):
		var entity_id := int(entry.get("entity_id", -1))
		rows.append(_make_row(
			"asteroid:%d" % entity_id, "asteroid", "asteroid",
			LOCALES.t("overview.name_asteroid", [entity_id]),
			_snapshot_position_f64(entry, origin, relative_wire), origin,
			-1.0, entity_id, true))
	for entry in snapshot.get("wrecks", []):
		var entity_id := int(entry.get("entity_id", -1))
		rows.append(_make_row(
			"wreck:%d" % entity_id, "wreck", "wreck",
			LOCALES.t("overview.name_wreck", [entity_id]),
			_snapshot_position_f64(entry, origin, relative_wire), origin,
			-1.0, entity_id, true))
	for obj in space_objects:
		if str(obj.get("system_id", "")) != system_id:
			continue
		rows.append(_make_row(
			"obj:%s" % str(obj.get("id", "")), "space", str(obj.get("kind", "")),
			str(obj.get("name", "")), _object_position_f64(obj), origin,
			-1.0, -1, false))
	for bookmark in bookmarks:
		rows.append(_make_row(
			str(bookmark.get("row_id", "")), "bookmark", "bookmark",
			str(bookmark.get("name", "")),
			bookmark.get("pos_f64", PackedFloat64Array([0.0, 0.0, 0.0])),
			origin, -1.0, -1, false))
	_rebuild_visible(false)


## Ursprung des Feeds als absolute f64-Weltposition: bevorzugt `origin_m`
## (6.8i, exakt); Fallback (alter Bridge-Pfad ohne origin_m) ist die eigene
## Position aus den Schiffen, Nullort wenn das eigene Schiff fehlt.
func _own_position_f64(snapshot: Dictionary, own_entity_id: int) -> PackedFloat64Array:
	var origin: Variant = snapshot.get("origin_m", null)
	if origin != null:
		return _to_f64(origin)
	for entry in snapshot.get("ships", []):
		if int(entry.get("entity_id", -1)) == own_entity_id:
			return _to_f64(entry.get("position", Vector3.ZERO))
	return PackedFloat64Array([0.0, 0.0, 0.0])


## SpaceObject-Position in f64: `position_m_f64`, Fallback `grid_center_m_f64`.
func _object_position_f64(obj: Dictionary) -> PackedFloat64Array:
	var pos: Variant = obj.get("position_m_f64", null)
	if pos == null:
		pos = obj.get("grid_center_m_f64", PackedFloat64Array([0.0, 0.0, 0.0]))
	return _to_f64(pos)


func _to_f64(v: Variant) -> PackedFloat64Array:
	if v is Vector3:
		var vec: Vector3 = v
		return PackedFloat64Array([vec.x, vec.y, vec.z])
	if v is PackedFloat64Array:
		return v
	if v is Array:
		var src: Array = v
		var arr := PackedFloat64Array()
		arr.resize(src.size())
		for i in src.size():
			arr[i] = float(src[i])
		return arr
	return PackedFloat64Array([0.0, 0.0, 0.0])


## v0.1.6.36 (6.8i): Snapshot-Position als absolute f64-Weltposition. Seit
## 6.8i liefert der Bridge `position` f32-relativ zum `origin_m`; plus
## origin_m (f64) wieder absolut rekonstruiert. Ohne `origin_m` (alter
## Bridge-Pfad, handgebaute Snapshots) ist `position` bereits absolut.
func _snapshot_position_f64(entry: Dictionary, origin: PackedFloat64Array, relative_wire: bool) -> PackedFloat64Array:
	var pos := _to_f64(entry.get("position", Vector3.ZERO))
	if relative_wire:
		return _add_f64(pos, origin)
	return pos


## v0.1.6.36 (6.8i): f64-Vektorarithmetik (Zwei-Ebenen-Regel: Weltdistanzen
## bleiben f64; GDScript-`float` == f64).
func _add_f64(a: PackedFloat64Array, b: PackedFloat64Array) -> PackedFloat64Array:
	return PackedFloat64Array([
		float(a[0]) + float(b[0]),
		float(a[1]) + float(b[1]),
		float(a[2]) + float(b[2]),
	])


func _subtract_f64(a: PackedFloat64Array, b: PackedFloat64Array) -> PackedFloat64Array:
	return PackedFloat64Array([
		float(a[0]) - float(b[0]),
		float(a[1]) - float(b[1]),
		float(a[2]) - float(b[2]),
	])


## v0.1.6.36 (6.8i): Zeilenposition in den schiffszentrierten Szenenraum
## (f64-relativ zum Ursprung des letzten Feeds) — fuer die 3D-Brackets: die
## Jagdkamera folgt dem eigenen Schiff (floating origin nahe [0,0,0]),
## `unproject_position()` verlangt Szenenkoordinaten in f32.
func scene_position_f64(row: Dictionary) -> PackedFloat64Array:
	return _subtract_f64(row.get("pos_f64", PackedFloat64Array([0.0, 0.0, 0.0])), _last_origin)


## v0.1.6.24 (Bugliste 4): Distanz nur alle DIST_REFRESH_MS neu berechnen.
func _make_row(
	row_id: String, category: String, kind: String, display_name: String,
	pos_f64: PackedFloat64Array, origin: PackedFloat64Array,
	speed_mps: float, entity_id: int, lockable: bool
) -> Dictionary:
	var now_ms := Time.get_ticks_msec()
	var cache_entry: Dictionary = _dist_cache.get(row_id, {})
	var dist: float = float(cache_entry.get("value", -1.0))
	var cached_ms: int = int(cache_entry.get("timestamp", 0))
	if dist < 0.0 or now_ms - cached_ms >= DIST_REFRESH_MS:
		dist = _quantize_distance(_distance_m(origin, pos_f64))
		_dist_cache[row_id] = {"value": dist, "timestamp": now_ms}
	return {
		"row_id": row_id,
		"category": category,
		"kind": kind,
		"name": display_name,
		"type_key": "type_" + kind,
		"pos_f64": pos_f64,
		"dist_m": dist,
		"speed_mps": speed_mps,
		"entity_id": entity_id,
		"lockable": lockable,
	}


## f64-Distanz (Zwei-Ebenen-Regel: Distanzberechnung bleibt f64).
func _distance_m(a: PackedFloat64Array, b: PackedFloat64Array) -> float:
	var dx := float(a[0]) - float(b[0])
	var dy := float(a[1]) - float(b[1])
	var dz := float(a[2]) - float(b[2])
	return sqrt(dx * dx + dy * dy + dz * dz)


## Quantisiert die Distanz auf die naechste Anzeige-Stufe (v0.1.6.10):
## 50 m unter 10 km, 5 km darueber — Anti-Flicker fuer Werte und Ordnung.
func _quantize_distance(meters: float) -> float:
	if meters < KM_THRESHOLD_M:
		return floor(meters / QUANTUM_NEAR_M) * QUANTUM_NEAR_M
	return floor(meters / QUANTUM_FAR_M) * QUANTUM_FAR_M


## Feste Einheiten-Reihenfolge (ROADMAP 6.6): AU -> km -> m (format_utils.gd).
func format_distance(meters: float) -> String:
	return FORMAT_UTILS.format_distance(meters)


## True, wenn die Zeile unterhalb der Grid-Menu-Schwelle liegt (Kontextmenue).
func is_in_grid(row: Dictionary) -> bool:
	return float(row.get("dist_m", 0.0)) < GRID_MENU_THRESHOLD_M


func _matches_filter(row: Dictionary) -> bool:
	match filter_name:
		"combat":
			return str(row.get("category", "")) == "ship"
		"mining":
			var category := str(row.get("category", ""))
			return category == "asteroid" or category == "wreck"
		"navigation":
			return str(row.get("category", "")) == "space" and \
				NAVIGATION_KINDS.has(str(row.get("kind", "")))
		"bookmarks":
			return str(row.get("category", "")) == "bookmark"
	return true


## Sichtbare Menge neu aufbauen; Sortieren nur wenn erlaubt (Anti-Jitter)
## oder erzwungen (force_sort) — sonst bleibt die Sichtreihenfolge.
func _rebuild_visible(force_sort: bool = false) -> void:
	var filtered: Array = rows.filter(_matches_filter)
	var now_ms := Time.get_ticks_msec()
	var may_sort: bool = force_sort or (
		not hover_paused and not menu_open
		and now_ms - _last_sort_ms >= int(RESORT_INTERVAL_S * 1000.0)
		and _sort_due()
	)
	if not may_sort:
		visible_rows = _keep_order(filtered)
		return
	filtered.sort_custom(_row_less)
	_last_sort_ms = now_ms
	_sort_dists.clear()
	for row in filtered:
		_sort_dists[str(row.get("row_id", ""))] = float(row.get("dist_m", 0.0))
	visible_rows = filtered


## True, wenn ein Re-Sort sich lohnt (v0.1.6.10): Distanzspalte nur bei
## geaenderter quantisierter Distanz; fuer andere Spalten das Intervall.
func _sort_due() -> bool:
	if sort_column != "dist_m":
		return true
	for row in rows:
		var row_id := str(row.get("row_id", ""))
		var dist := float(row.get("dist_m", 0.0))
		if not _sort_dists.has(row_id) or float(_sort_dists[row_id]) != dist:
			return true
	return false


## Erhaelt die vorherige Sichtreihenfolge (neue Zeilen ans Ende, Tie-Break
## row_id) — kein Zurueckspringen in die Snapshot-Reihenfolge (v0.1.6.10).
func _keep_order(filtered: Array) -> Array:
	_order_index.clear()
	for i in visible_rows.size():
		_order_index[str(visible_rows[i].get("row_id", ""))] = i
	filtered.sort_custom(_keep_order_less)
	return filtered


func _keep_order_less(a: Dictionary, b: Dictionary) -> bool:
	var ia: int = _order_index.get(str(a.get("row_id", "")), 1 << 30)
	var ib: int = _order_index.get(str(b.get("row_id", "")), 1 << 30)
	if ia != ib:
		return ia < ib
	return str(a.get("row_id", "")) < str(b.get("row_id", ""))


## Stabiler Comparator: aktivierte Spalte (Tie-Break row_id lexikalisch).
func _row_less(a: Dictionary, b: Dictionary) -> bool:
	var va: Variant = a.get(sort_column, 0)
	var vb: Variant = b.get(sort_column, 0)
	if typeof(va) == TYPE_STRING and typeof(vb) == TYPE_STRING:
		var cmp: int = (va as String).nocasecmp_to(vb as String)
		if cmp != 0:
			return (cmp < 0) == sort_asc
	elif va != vb:
		return (va < vb) == sort_asc
	return str(a.get("row_id", "")) < str(b.get("row_id", ""))


func set_filter(name: String) -> void:
	filter_name = name
	_rebuild_visible(true)


## Klick auf eine Kopfzeilen-Spalte: gleicher Spaltenwechsel dreht die Richtung.
func set_sort(column: String) -> void:
	if sort_column == column:
		sort_asc = not sort_asc
	else:
		sort_column = column
		sort_asc = true
	_rebuild_visible(true)


func select_row(row_id: String) -> void:
	selected_row_id = row_id


## Zeile per ID (leer wenn nicht gefunden) — IDs statt veralteter Dictionaries (v0.1.6.10).
func row_by_id(row_id: String) -> Dictionary:
	for row in rows:
		if str(row.get("row_id", "")) == row_id:
			return row
	return {}


func set_hover(row_id: String) -> void:
	set_hover_paused(not row_id.is_empty())


## Pausiert das Re-Sortieren, solange irgendetwo gehovert wird (Zeilenliste
## ODER 3D-Bracket); das Panel ruft das mit dem Aggregat beider Hover-Quellen auf.
func set_hover_paused(paused: bool) -> void:
	hover_paused = paused


func set_menu_open(open: bool) -> void:
	menu_open = open


## Ausgewaehlte Zeile (auch wenn der Filter sie versteckt); leer = keine Auswahl.
func selected_row() -> Dictionary:
	for row in rows:
		if str(row.get("row_id", "")) == selected_row_id:
			return row
	return {}


## Session-Bookmark aus einer Zeile anlegen (speicherbasiert). Die Zeile wird
## sofort in `rows` materialisiert (Distanz gegen den letzten Ursprung), damit
## der Bookmarks-Tab sie ohne den naechsten Feed zeigt.
func add_bookmark(row: Dictionary) -> void:
	var bm_id := "bm:%d" % bookmarks.size()
	var bm_pos: PackedFloat64Array = row.get("pos_f64", PackedFloat64Array([0.0, 0.0, 0.0]))
	bookmarks.append({
		"row_id": bm_id,
		"name": str(row.get("name", "")),
		"kind": str(row.get("kind", "")),
		"pos_f64": bm_pos,
	})
	rows.append(_make_row(
		bm_id, "bookmark", "bookmark",
		str(row.get("name", "")), bm_pos, _last_origin, -1.0, -1, false))
	_rebuild_visible(true)


func remove_bookmark(row_id: String) -> void:
	for i in range(bookmarks.size() - 1, -1, -1):
		if str(bookmarks[i].get("row_id", "")) == row_id:
			bookmarks.remove_at(i)
	for i in range(rows.size() - 1, -1, -1):
		if str(rows[i].get("row_id", "")) == row_id:
			rows.remove_at(i)
	_dist_cache.erase(row_id)  # v0.1.6.24: Cache-Eintrag der Zeile verwerfen
	_rebuild_visible(true)


## Verbindung getrennt: Zeilen leeren (Bookmarks bleiben — Session-Wissen).
func reset() -> void:
	rows.clear()
	visible_rows.clear()
	selected_row_id = ""
	hover_paused = false
	menu_open = false
	_sort_dists.clear()
	_dist_cache.clear()


# ---------------------------------------------------------------------------
# Selbst-Test (Env RAGESPACE_OVERVIEW_SELFTEST=1): Zeilenbau, Distanz-Format,
# Filter, Sortierung, Gates, Bookmarks und das Distanz-Gate (v0.1.6.24 Bug 4).
# ---------------------------------------------------------------------------

func self_test() -> int:
	var errors := 0
	var snapshot := {
		"system_id": "selftest",
		# 6.8i: neuer Bridge-Pfad — Null-Ursprung haelt die Distanz-
		# Erwartungen unten unveraendert (relativ == absolut).
		"origin_m": PackedFloat64Array([0.0, 0.0, 0.0]),
		"ships": [
			{"entity_id": 1, "ship_template_id": "own", "position": Vector3.ZERO, "velocity": Vector3.ZERO},
			{"entity_id": 2, "ship_template_id": "test_hauler", "position": Vector3(1000.0, 0.0, 0.0), "velocity": Vector3(30.0, 0.0, 0.0)},
		],
		"asteroids": [{"entity_id": 3, "position": Vector3(0.0, 0.0, 200_000.0)}],
		"wrecks": [{"entity_id": 4, "position": Vector3(0.0, 0.0, 0.0)}],
	}
	var objects := [
		{"id": "st_station", "name": "Test Station", "system_id": "selftest", "kind": "station", "position_m_f64": PackedFloat64Array([1.6e9, 0.0, 0.0])},
		{"id": "other_sys", "name": "Fremd", "system_id": "anders", "kind": "station", "position_m_f64": PackedFloat64Array([0.0, 0.0, 0.0])},
	]
	feed("selftest", snapshot, objects, 1)
	# Eigenes Schiff (id 1) und Fremd-System-Objekt ausgeschlossen -> 4 Zeilen.
	errors += _check(rows.size() == 4, "Zeilenanzahl 4")
	# Distanz-Format an den Grenzen (0,1 AU / 10 km).
	errors += _check(format_distance(AU_THRESHOLD_M).ends_with("AU"), "AU-Format an 0,1 AU")
	errors += _check(format_distance(AU_THRESHOLD_M - 1.0).ends_with("km"), "km-Format unter 0,1 AU")
	errors += _check(format_distance(KM_THRESHOLD_M).ends_with("km"), "km-Format an 10 km")
	errors += _check(format_distance(9999.0).ends_with("m"), "m-Format unter 10 km")
	# Distanz-Quantisierung (v0.1.6.10): 50-m-Schritte unter 10 km, 5 km darueber.
	errors += _check(_quantize_distance(9_999.0) == 9_950.0, "Quantisierung 50 m")
	errors += _check(_quantize_distance(11_942_047_600.0) == 11_942_045_000.0, "Quantisierung 5 km")
	errors += _check(format_distance(_quantize_distance(9_900.0)) == format_distance(_quantize_distance(9_910.0)), "Jitter unterhalb der Quantisierungs-Schwelle")
	# Filter-Zaehler.
	set_filter("combat")
	errors += _check(visible_rows.size() == 1, "Kampf-Filter = 1 Schiff")
	set_filter("mining")
	errors += _check(visible_rows.size() == 2, "Mining-Filter = 2")
	set_filter("navigation")
	errors += _check(visible_rows.size() == 1, "Navigations-Filter = 1 Station")
	set_filter("all")
	errors += _check(visible_rows.size() == 4, "Alle-Filter = 4")
	# Sortierung Distanz aufsteigend: engstes Ziel (Wrack, 0 m) zuerst.
	errors += _check(str(visible_rows[0].get("row_id", "")) == "wreck:4", "Sortierung Distanz")
	# Grid-Gates.
	set_filter("mining")
	errors += _check(is_in_grid(visible_rows[0]), "Wrack im Grid (<150 km)")
	set_filter("all")
	var station_row: Dictionary = {}
	for row in rows:
		if str(row.get("row_id", "")) == "obj:st_station":
			station_row = row
	errors += _check(not is_in_grid(station_row), "Station ausserhalb Grid (1,6e9 m)")
	# Bookmarks: setzen + eigener Tab-Zeiger + entfernen.
	add_bookmark(station_row)
	set_filter("bookmarks")
	errors += _check(visible_rows.size() == 1, "Bookmark-Tab = 1")
	remove_bookmark("bm:0")
	errors += _check(visible_rows.is_empty(), "Bookmark entfernt")
	# Distanz-Gate (v0.1.6.24 Bug 4): zweiter Aufruf < 0,5 s nutzt den Cache.
	var probe_origin := PackedFloat64Array([0.0, 0.0, 0.0])
	var probe_a: Dictionary = _make_row("probe", "ship", "ship", "P", probe_origin, probe_origin, -1.0, -1, false)
	var probe_b: Dictionary = _make_row("probe", "ship", "ship", "P", PackedFloat64Array([100_000.0, 0.0, 0.0]), probe_origin, -1.0, -1, false)
	errors += _check(float(probe_b.get("dist_m", -1.0)) == float(probe_a.get("dist_m", -1.0)), "Distanz-Gate: Cache unter 0,5 s")
	_dist_cache.erase("probe")
	# 6.8n Regression (Bug: Distanzen frieren ein): nach Gate-Ablauf müssen
	# ALLE Zeilen frische Werte bekommen — nicht nur die erste pro Feed.
	# Der alte Code gateete mit einem globalen `_last_dist_ms`, das die erste
	# Zeile pro Feed zuruecksetzte => Folgezeilen blieben im Alt-Cache.
	OS.delay_msec(DIST_REFRESH_MS + 20)
	var gate_origin := PackedFloat64Array([0.0, 0.0, 0.0])
	var gate_a1: Dictionary = _make_row("gate:a", "ship", "ship", "A", PackedFloat64Array([1_000.0, 0.0, 0.0]), gate_origin, -1.0, -1, false)
	var gate_b1: Dictionary = _make_row("gate:b", "ship", "ship", "B", PackedFloat64Array([2_000.0, 0.0, 0.0]), gate_origin, -1.0, -1, false)
	OS.delay_msec(DIST_REFRESH_MS + 20)
	var gate_a2: Dictionary = _make_row("gate:a", "ship", "ship", "A", PackedFloat64Array([1_000.0, 0.0, 0.0]), gate_origin, -1.0, -1, false)
	var gate_b2: Dictionary = _make_row("gate:b", "ship", "ship", "B", PackedFloat64Array([9_000.0, 0.0, 0.0]), gate_origin, -1.0, -1, false)
	errors += _check(float(gate_a2.get("dist_m", -1.0)) == 1_000.0, "6.8n: erste Zeile nach Gate-Ablauf frisch")
	errors += _check(float(gate_b2.get("dist_m", -1.0)) == 9_000.0, "6.8n: Folgezeile nach Gate-Ablauf frisch (kein Alt-Cache-Freeze)")
	_dist_cache.erase("gate:a")
	_dist_cache.erase("gate:b")
	set_filter("all")
	# 6.8i: f64-Add/Sub-Roundtrip im Katalog-Bereich (1,5e11 m) verlustfrei —
	# Testspiegel zum Rust-Roundtrip snapshot_position_m_f64_roundtrip_...
	var probe_rel := PackedFloat64Array([123_456.0, 91_000.0, -250.0])
	var probe_org := PackedFloat64Array([1.5e11, 2.0e9, -3.7e9])
	var probe_back := _subtract_f64(_add_f64(probe_rel, probe_org), probe_org)
	errors += _check(
		probe_back[0] == probe_rel[0] and probe_back[1] == probe_rel[1]
		and probe_back[2] == probe_rel[2],
		"6.8i: f64-Add/Sub-Roundtrip verlustfrei")
	# 6.8i: Fallback ohne origin_m (alter Bridge-Pfad) — Ursprung = eigene Position.
	var legacy := {"ships": [{"entity_id": 7, "position": Vector3(10.0, 0.0, 0.0)}]}
	var legacy_origin := _own_position_f64(legacy, 7)
	errors += _check(
		legacy_origin[0] == 10.0 and legacy_origin[1] == 0.0 and legacy_origin[2] == 0.0,
		"6.8i: Fallback-Ursprung ohne origin_m")
	# 6.9c (Roadmap): Stargate-Zeile — row_id "obj:<katalog_id>" (das
	# trim_prefix-Parsing des Sprung-Triggers in overview_row_list.gd),
	# kind "stargate" (Glyph + Jump-Gate im Kontextmenue) und Distanz im
	# 5-km-Grid. Die Locale-Keys der HUD-Proximitaets-/Ablehnungs-Zeilen
	# werden direkt in _tables geprueft: t() faellt pro Schluessel auf DE
	# zurueck, die EN-Paritaet darf also nicht ueber t() laufen.
	var gate_snapshot := {
		"system_id": "selftest",
		"origin_m": PackedFloat64Array([0.0, 0.0, 0.0]),
		"ships": [{"entity_id": 1, "ship_template_id": "own", "position": Vector3.ZERO, "velocity": Vector3.ZERO}],
	}
	var gate_objects := [
		{"id": "selftest_gate", "name": "Test Gate", "system_id": "selftest", "kind": "stargate", "position_m_f64": PackedFloat64Array([2_000.0, 0.0, 0.0])},
	]
	feed("selftest", gate_snapshot, gate_objects, 1)
	var gate_row: Dictionary = {}
	for row in rows:
		if str(row.get("row_id", "")) == "obj:selftest_gate":
			gate_row = row
	errors += _check(not gate_row.is_empty(), "6.9c: Stargate-Zeile gebaut (obj:<id>)")
	errors += _check(str(gate_row.get("kind", "")) == "stargate", "6.9c: Stargate-Zeile kind == stargate")
	errors += _check(
		float(gate_row.get("dist_m", -1.0)) == 2_000.0,
		"6.9c: Stargate-Distanz 2000 m (im 5-km-Grid)")
	var gate_id := str(gate_row.get("row_id", "")).trim_prefix("obj:")
	errors += _check(gate_id == "selftest_gate", "6.9c: row_id-Parsing -> Katalog-ID")
	# 6.9d (Roadmap): Uebersichts-Filter "nur Ziel-System" (seit 5.1
	# vorhanden — SPEC sagt "nur testen, nicht neu bauen"): feed mit
	# Objekten aus ZWEI Systemen liefert nur Zeilen des Ziel-Systems
	# (feed ueberspringt Fremd-system_id-Zeilen).
	var sys_snapshot := {
		"system_id": "selftest",
		"origin_m": PackedFloat64Array([0.0, 0.0, 0.0]),
		"ships": [{"entity_id": 1, "ship_template_id": "own", "position": Vector3.ZERO, "velocity": Vector3.ZERO}],
	}
	var sys_objects := [
		{"id": "gate_home", "name": "Heimtor", "system_id": "selftest", "kind": "stargate", "position_m_f64": PackedFloat64Array([1_000.0, 0.0, 0.0])},
		{"id": "gate_foreign", "name": "Fremdtor", "system_id": "anders", "kind": "stargate", "position_m_f64": PackedFloat64Array([2_000.0, 0.0, 0.0])},
	]
	feed("selftest", sys_snapshot, sys_objects, 1)
	var foreign_rows := 0
	var home_rows := 0
	for row in rows:
		var row_id := str(row.get("row_id", ""))
		if row_id == "obj:gate_foreign":
			foreign_rows += 1
		elif row_id == "obj:gate_home":
			home_rows += 1
	errors += _check(foreign_rows == 0, "6.9d: Fremd-System-Zeile gefiltert (nur Ziel-System)")
	errors += _check(home_rows == 1, "6.9d: Ziel-System-Zeile vorhanden (Heimtor)")
	# 6.9d: System-Anzeigename — Locale-Key "system.<id>" mit Key-Echo-
	# Fallback auf die rohe ID (Katalog hat keine Namen). Der Helper lebt
	# im main_hud_controller — load() statt preload (die Test-Abhaengigkeit
	# soll keinen Parse-Zyklus riskieren; runtime-Load reicht hier).
	var hud_probe = load("res://scripts/main_hud_controller.gd").new()
	errors += _check(hud_probe.system_name("sol_alpha") == "Sol", "6.9d: system_name(sol_alpha) == Sol")
	errors += _check(hud_probe.system_name("unbekannt_x") == "unbekannt_x", "6.9d: system_name-Fallback (Key-Echo -> rohe ID)")
	hud_probe.free()
	for lang in ["de", "en"]:
		var table: Dictionary = LOCALES._tables.get(lang, {})
		for key in ["hud.gate_ready", "hud.gate_far", "hud.warp.gate_out_of_range", "hud.warp.gate_weapon_timer", "hud.system_current", "hud.warp.system_change", "system.sol_alpha", "system.tau_ceti", "system.sirius_prime"]:
			errors += _check(table.has(key), "6.9c/6.9d: Locale-Key %s (%s)" % [key, lang])
	print("[OVERVIEW-SELFTEST] Fehler: %d" % errors)
	return errors


func _check(condition: bool, label: String) -> int:
	if not condition:
		print("[OVERVIEW-SELFTEST] FEHLER: %s" % label)
		return 1
	return 0