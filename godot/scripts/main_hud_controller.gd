extends Node
## Main-HUD-Controller — v0.1.6.49 / Roadmap 6.8t Phase 2a: Verbatim-
## Extrakt aus main.gd (Funktionen `_update_aim_reticle`,
## `_absolute_position_f64`, `_update_hud`, `_target_distance_text`,
## `_cruise_status_text`, `_update_status_bars`); Koerper byte-identisch
## — nur die Zugriffe auf main's Variablen/Knoten (`network`,
## `own_entity_id`, `_mouse_flight_active`, `ships`, `asteroids`,
## `wrecks`, `followed_ship`, `_throttle`, `_combat_status`,
## `_combat_status_until_ms`, `_last_fire_ticks_ms`, `_warp_status`,
## `_warp_status_until_ms`,
## `info_label`, die sechs Status-Balken-Labels/-Bars, `_own_hp`,
## `_last_snapshot`, `_aim_reticle` sowie die Methoden `_get_own_position`
## und `_find_entity_position`) sind mit `_main.` praefixiert; weil
## `_main.`-Ketten fuer den Compiler Variant sind, steht bei der
## Viewport-Size der Typ jetzt explizit (`: Vector2`) statt `:=`. LOCALES
## folgt dem Preload-Konstanten-Muster (wie warp_hud.gd). Wird in
## main.gd's `_ready` erzeugt; `_process` bleibt der Orchestrator.

const LOCALES := preload("res://scripts/locales.gd")

## v0.1.6.51 (Roadmap 6.9b): Weapon-Timer-Dauer (Sprungtor-Sperre nach
## eigenem PvP-Feuer) in ms — Spiegel des Server-Werts (combat.rs
## WEAPON_TIMER_MS). Der HUD-Countdown zaehlt lokal ab dem letzten
## Feuerbefehl (_main._last_fire_ticks_ms); Autoritaet bleibt der Server.
const WEAPON_TIMER_MS := 60000

## v0.1.6.52 (Roadmap 6.9c): Sprungtor-Proximitaet — Grid-Radius, in dem
## die HUD-Proximitaets-Zeile das naechste Sprungtor zeigt, und
## Sprung-Reichweite, in der das Tor "bereit" ist (Spiegel des
## Server-Werts STARGATE_JUMP_PROXIMITY_M, combat.rs; Das RMB-Menue
## "Springen" gibt es bereits innerhalb der Sprung-Reichweite —
## overview_row_list.gd / DOCK_JUMP_GATE_M).
const GATE_GRID_RADIUS_M := 5000.0
const GATE_JUMP_RANGE_M := 2500.0

## Main-Szene (Context) — ungetypt (main.gd hat keinen class_name;
## Muster wie overview_rmb_selftest.gd, das main ebenfalls ueber eine
## Instanz-Reference ansteuert).
var _main = null


## Setzt den Context (main.gd) — wird nach dem add_child() aufgerufen
## (Projekt-Muster: .new() -> add_child -> setup).
func setup(main_node) -> void:
	_main = main_node


## Verschiebt das (virtuelle) Maus-Reticle waehrend des Maus-Flugs;
## begrenzt auf den Viewport mit Randabstand (Margin).
func _update_aim_reticle(relative: Vector2) -> void:
	var viewport_size: Vector2 = _main.get_viewport().get_visible_rect().size
	var margin := 30.0
	_main._aim_reticle.x = clampf(_main._aim_reticle.x + relative.x, margin, maxf(margin, viewport_size.x - margin))
	_main._aim_reticle.y = clampf(_main._aim_reticle.y + relative.y, margin, maxf(margin, viewport_size.y - margin))


## v0.1.6.38 (Roadmap 6.8j): rekonstruiert die ABSOLUTE Welt-Position
## (f64 Meter) eines Schiffs aus dem schiff-zentrierten Snapshot (6.8i):
## eigenes Schiff -> `origin_m` (der Anker-Punkt selbst); Remote ->
## relative Eintrags-Position + `origin_m` elementweise addiert. Fehlt
## `origin_m` im Snapshot (alter Bridge-Pfad), laeuft `(0,0,0)` — wie
## bisher. Rueckgabe als PackedFloat64Array (f64!): NICHT ueber
## Vector3 rechnen — f32 wuerde Katalogdistanzen ab ~1e8 m
## abschneiden (Zwei-Ebenen-Regel, ROADMAP Z. 155).
func _absolute_position_f64(entity_id: int) -> PackedFloat64Array:
	var origin: PackedFloat64Array = _main._last_snapshot.get("origin_m", PackedFloat64Array())
	if origin.size() != 3:
		return PackedFloat64Array([0.0, 0.0, 0.0])
	if entity_id == _main.own_entity_id:
		return origin
	for entry in _main._last_snapshot.get("ships", []):
		if int(entry.get("entity_id", -1)) == entity_id:
			var rel: Vector3 = entry.get("position", Vector3.ZERO)
			return PackedFloat64Array([origin[0] + rel.x, origin[1] + rel.y, origin[2] + rel.z])
	return PackedFloat64Array([0.0, 0.0, 0.0])


## HUD (CanvasLayer/InfoLabel): Verbindungsstatus, eigene entity_id,
## Schiffsanzahl, Tempo/Position des gefolgten Schiffs, Ziel-Lock,
## Kampf-Statuszeile + Tastenuebersicht; dazu die Statusbalken fuer
## Schild/Panzerung/Rumpf des eigenen Schiffs (v0.4.2, Prompt 4.3).
## v0.1.5.5 (Prompt 5.6): alle Zeilen laufen durch `LOCALES.t` — pro
## Frame in der AKTUELLEN Sprache (ein Sprachwechsel wirkt ab dem
## naechsten Frame, kein UI-Neuaufbau noetig).
func _update_hud() -> void:
	var connection_state: String
	if _main.network.is_server_connected():
		connection_state = LOCALES.t("hud.connected", [_main.own_entity_id])
	else:
		connection_state = LOCALES.t("hud.disconnected")
	var flight_mode := (
		LOCALES.t("hud.mode_mouse_flight") if _main._mouse_flight_active else LOCALES.t("hud.mode_keyboard")
	)
	var lines: PackedStringArray = [
		LOCALES.t("hud.title"),
		LOCALES.t("hud.connection", [connection_state]),
		LOCALES.t("hud.entities", [_main.ships.size(), _main.asteroids.size(), _main.wrecks.size()]),
		LOCALES.t("hud.control_mode", [flight_mode, int(round(_main._throttle * 100.0))]),
	]
	if _main.followed_ship != null:
		# v0.1.6.38 (Roadmap 6.8j): "Gefolgt @" zeigt die ABSOLUTE
		# Welt-Position (f64) — global_position ist schiff-zentriert
		# (fuer das eigene Schiff permanent (0,0,0)). Die f64-
		# Komponenten vermeiden das f32-Abschneiden von
		# Katalogdistanzen (Zwei-Ebenen-Regel); das Tempo bleibt
		# unveraendert (f32-Bereich, Quantisierung unkritisch).
		var followed_pos: PackedFloat64Array = _absolute_position_f64(_main.ships.find_key(_main.followed_ship))
		lines.append(
			LOCALES.t("hud.followed", [
				_main.followed_ship.template_id,
				_main.followed_ship.velocity.length(),
				followed_pos[0],
				followed_pos[1],
				followed_pos[2],
			])
		)
	# v0.4.2: Ziel-Lock-Zeile (client-lokaler Zustand der Bridge).
	var locked_id: int = _main.network.get_locked_target()
	if locked_id >= 0:
		lines.append(LOCALES.t("hud.target_lock", [locked_id, _target_distance_text(locked_id)]))
	else:
		lines.append(LOCALES.t("hud.target_none"))
	# v0.1.5.6 (Prompt 5.7): Cruise-Phase aus dem eigenen Snapshot-Eintrag
	# (`cruise_state`: 0 = aus, 1 = lädt auf, 2 = aktiv, 3 = entlädt).
	lines.append(_cruise_status_text())
	# v0.4.2: Kampf-Statuszeile (nur solange gueltig, 4 s).
	if _main._combat_status != "" and Time.get_ticks_msec() < _main._combat_status_until_ms:
		lines.append(_main._combat_status)
	# v0.1.6.28 (Roadmap 6.8c): Warp-Statuszeile (Quittung/Absturz, 4 s).
	if _main._warp_status != "" and Time.get_ticks_msec() < _main._warp_status_until_ms:
		lines.append(_main._warp_status)
	# v0.1.6.51 (Roadmap 6.9b): Gate-Cloak-Countdown (aus dem eigenen
	# Snapshot-Eintrag `cloak_remaining_ms`); nur solange gecloakt.
	var cloak_ms: int = int(_main._own_hp.get("cloak_remaining_ms", 0))
	if cloak_ms > 0:
		lines.append(LOCALES.t("hud.cloak", [int(ceil(cloak_ms / 1000.0))]))
	# v0.1.6.51 (Roadmap 6.9b): Weapon-Timer / Sprungtor-Sperre (lokale
	# Naeherung ab dem letzten Feuerbefehl); nur solange aktiv.
	var last_fire: int = _main._last_fire_ticks_ms
	if last_fire > 0:
		var fire_elapsed: int = Time.get_ticks_msec() - last_fire
		if fire_elapsed < WEAPON_TIMER_MS:
			lines.append(LOCALES.t("hud.weapon_timer", [int(ceil((WEAPON_TIMER_MS - fire_elapsed) / 1000.0))]))
	# v0.1.6.52 (Roadmap 6.9c): Sprungtor-Statuszeile — eine Server-
	# Ablehnung (4 s, vom Jump-Controller) hat Vorrang; v0.1.6.53
	# (Roadmap 6.9d) reiht sich dahinter ein: Ablehnung > Systemwechsel
	# (4-s-Fenster, gesetzt im Snapshot-Diff in main.gd — exakt das
	# _warp_status-Muster) > Proximitaets-Hinweis; danach folgt die
	# System-Zeile.
	var gate_status: String = ""
	if _main._stargate_jump_controller != null:
		gate_status = _main._stargate_jump_controller.status_line()
	if gate_status != "":
		lines.append(gate_status)
	elif _main._system_change_status != "" and Time.get_ticks_msec() < _main._system_change_status_until_ms:
		lines.append(_main._system_change_status)
	else:
		var gate_hint := _stargate_proximity_text()
		if gate_hint != "":
			lines.append(gate_hint)
	# v0.1.6.53 (Roadmap 6.9d): aktuelle System-Zeile — leer solange kein
	# Snapshot da ist (Trennung: keine Zeile statt "System: ").
	var system_id := str(_main._last_snapshot.get("system_id", ""))
	if system_id != "":
		lines.append(LOCALES.t("hud.system_current", [system_name(system_id)]))
	lines.append(LOCALES.t("hud.keys_flight"))
	lines.append(LOCALES.t("hud.keys_camera"))
	lines.append(LOCALES.t("hud.keys_actions"))
	_main.info_label.text = "\n".join(lines)
	_update_status_bars()


## v0.4.2: Entfernungs-Anhaengsel fuer die Ziel-Lock-Zeile (z. B.
## " (512 m)"); leer, wenn eigenes Ziel/Entfernung nicht ermittelbar.
func _target_distance_text(target_entity_id: int) -> String:
	var own_pos = _main._get_own_position()
	if own_pos == null:
		return ""
	var target_pos = _main._find_entity_position(target_entity_id)
	if target_pos == null:
		return ""
	return " (%.0f m)" % own_pos.distance_to(target_pos)


## v0.1.5.6 (Prompt 5.7): Cruise-Phasen-Zeile fuer das HUD. Die Phase
## kommt aus dem Snapshot-Eintrag des eigenen Schiffs (`cruise_state`,
## gesetzt in godot_bridge.rs); "—" solange noch kein eigener Eintrag da
## ist (gleicher Zustand wie die HP-Statusbalken).
func _cruise_status_text() -> String:
	if _main._own_hp.is_empty():
		return LOCALES.t("hud.cruise", [LOCALES.t("hud.cruise_none")])
	var phase := clampi(int(_main._own_hp.get("cruise_state", 0)), 0, 3)
	var phase_key := "hud.cruise_off"
	match phase:
		1:
			phase_key = "hud.cruise_charging"
		2:
			phase_key = "hud.cruise_active"
		3:
			phase_key = "hud.cruise_discharging"
	return LOCALES.t("hud.cruise", [LOCALES.t(phase_key)])


## v0.1.6.52 (Roadmap 6.9c): Sprungtor-Proximitaets-Zeile fuer das HUD —
## das naechste Katalog-Sprungtor innerhalb des 5-km-Grids
## (GATE_GRID_RADIUS_M): innerhalb der Sprung-Reichweite (<= 2,5 km)
## "bereit" (RMB "Springen" in der Uebersicht ist dann live), darueber
## "naeher rankommen"-Hinweis mit Distanz in km. Leerer String = kein Tor
## im Grid / keine Daten (keine Zeile). Datenquelle:
## `get_space_objects()` (has_method-Guard wie celestial_renderer.gd /
## space_structure_renderer.gd); Positionen absolut f64 (Zwei-Ebenen-
## Regel), eigene Position ueber `_absolute_position_f64(own_entity_id)`
## — gleicher Koordinatenrahmen wie `position_m_f64`.
func _stargate_proximity_text() -> String:
	if _main.network == null or not _main.network.has_method("get_space_objects"):
		return ""
	var objects: Array = _main.network.get_space_objects()
	if objects.is_empty():
		return ""
	var system_id := str(_main._last_snapshot.get("system_id", ""))
	var own_pos: PackedFloat64Array = _absolute_position_f64(_main.own_entity_id)
	var nearest_m := -1.0
	for obj in objects:
		if str(obj.get("kind", "")) != "stargate":
			continue
		if str(obj.get("system_id", "")) != system_id:
			continue
		var pos: Variant = obj.get("position_m_f64", null)
		if pos == null:
			pos = obj.get("grid_center_m_f64", null)
		if pos == null:
			continue
		# Euklidische f64-Distanz manuell (PackedFloat64Array hat KEINE
		# distance_to-Methode — gleiches Muster wie overview_model.
		# _distance_m; Godot-4.8-Parse-Fehler sonst hart).
		var gate_pos := _to_f64_array(pos)
		var dx := own_pos[0] - gate_pos[0]
		var dy := own_pos[1] - gate_pos[1]
		var dz := own_pos[2] - gate_pos[2]
		var dist := sqrt(dx * dx + dy * dy + dz * dz)
		if dist <= GATE_GRID_RADIUS_M and (nearest_m < 0.0 or dist < nearest_m):
			nearest_m = dist
	if nearest_m < 0.0:
		return ""
	if nearest_m <= GATE_JUMP_RANGE_M:
		return LOCALES.t("hud.gate_ready")
	return LOCALES.t("hud.gate_far", [_gate_km_text(nearest_m), LOCALES.t("overview.range_2_5km")])


## Distanz in km mit lokaler Dezimal-Trennzeichen (DE: Komma wie die
## Locale-Tabellen; EN: Punkt). format_utils.format_distance rendert
## 2,5-5 km als METER (KM_THRESHOLD_M = 10 km) — die Proximitaets-Zeile
## braucht km auch darunter.
func _gate_km_text(meters: float) -> String:
	var km := meters / 1000.0
	var sep := "," if LOCALES.language == LOCALES.DEFAULT_LANGUAGE else "."
	return ("%.1f" % km).replace(".", sep)


## v0.1.6.53 (Roadmap 6.9d): Anzeigename eines Sternsystems. Der Katalog
## traegt nur IDs (assets_data/systems/*.ron — keine Namen), also laeuft
## der Name ueber den Locale-Key "system.<id>". t() gibt bei fehlendem Key
## den KEY zurueck (locales.gd) — der waere als Systemname unschoen, also
## Key-Echo-Erkennung: Key kommt zurueck => rohe ID anzeigen (nie den
## Key). Genutzt von der HUD-System-Zeile und dem Snapshot-Diff in
## main.gd (Systemwechsel-Statuszeile).
func system_name(system_id: String) -> String:
	var key := "system." + system_id
	var text := LOCALES.t(key)
	if text == key:
		return system_id
	return text


## Vector3/PackedFloat64Array/Array -> PackedFloat64Array (f64, Zwei-
## Ebenen-Regel) — Spiegel von overview_model._to_f64 fuer die
## Space-Objekt-Positionen.
func _to_f64_array(v: Variant) -> PackedFloat64Array:
	if v is Vector3:
		var vec: Vector3 = v
		return PackedFloat64Array([vec.x, vec.y, vec.z])
	if v is PackedFloat64Array:
		return v
	if v is Array:
		var arr: Array = v
		if arr.size() == 3:
			return PackedFloat64Array([float(arr[0]), float(arr[1]), float(arr[2])])
	return PackedFloat64Array([0.0, 0.0, 0.0])


## v0.4.2: Statusbalken Schild/Panzerung/Rumpf aus dem letzten
## Snapshot-Eintrag des eigenen Schiffs ("—" falls noch keiner da ist).
func _update_status_bars() -> void:
	if _main._own_hp.is_empty():
		_main.shield_label.text = LOCALES.t("hud.bar_empty", [LOCALES.t("hud.shield_label")])
		_main.shield_bar.value = 0.0
		_main.armor_label.text = LOCALES.t("hud.bar_empty", [LOCALES.t("hud.armor_label")])
		_main.armor_bar.value = 0.0
		_main.hull_label.text = LOCALES.t("hud.bar_empty", [LOCALES.t("hud.hull_label")])
		_main.hull_bar.value = 0.0
		return
	var shield_hp := float(_main._own_hp.get("shield_hp", 0.0))
	var shield_max := float(_main._own_hp.get("max_shield_hp", 0.0))
	var armor_hp := float(_main._own_hp.get("armor_hp", 0.0))
	var armor_max := float(_main._own_hp.get("max_armor_hp", 0.0))
	var hull_hp := float(_main._own_hp.get("hull_hp", 0.0))
	var hull_max := float(_main._own_hp.get("max_hull_hp", 0.0))
	_main.shield_label.text = LOCALES.t("hud.bar_value", [LOCALES.t("hud.shield_label"), shield_hp, shield_max])
	_main.shield_bar.value = shield_hp / shield_max if shield_max > 0.0 else 0.0
	_main.armor_label.text = LOCALES.t("hud.bar_value", [LOCALES.t("hud.armor_label"), armor_hp, armor_max])
	_main.armor_bar.value = armor_hp / armor_max if armor_max > 0.0 else 0.0
	_main.hull_label.text = LOCALES.t("hud.bar_value", [LOCALES.t("hud.hull_label"), hull_hp, hull_max])
	_main.hull_bar.value = hull_hp / hull_max if hull_max > 0.0 else 0.0
