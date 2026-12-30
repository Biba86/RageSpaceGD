extends Node
## Sprungtor-Spiel-Trigger (Roadmap 6.9c, v0.1.6.52) — Client-Verdrahtung
## zwischen Uebersichts-Kontextmenue ("Springen" auf Stargate-Zeilen) und
## der Bridge (`activate_stargate`). Wire unveraendert (PROTOCOL_ID bleibt
## 6): die Server-Quittung kommt wie beim Warp per `warp_result_received`.
##
## WHY eigenes Controller-Modul statt main.gd: main.gd liegt weit ueber dem
## 450-Z.-Limit (6.8t) — neue Features gehen in fokussierte Submodule
## (.clinerules). Muster wie die 6.8t-Controller: .new() -> add_child() ->
## setup(main); kein `class_name`.
##
## Zustand:
## * `_pending` — ein Sprung ist angefordert; das naechste Warp-Ergebnis
##   gehoert zum Sprung (wird hier konsumiert, statt ueber den generischen
##   Warp-Statuszeilen-Pfad in main.gd zu laufen).
## * `_status` / `_status_until_ms` — Server-Ablehnung als HUD-Statuszeile
##   (4-s-Fenster, Muster wie main's `_warp_status`).
##
## Ablehnungs-Klassifizierung (Server-Display-Strings, combat.rs
## CombatError-Display):
## * GateOutOfRange ("Sprungtor <id> außer Reichweite (<distanz> m >
##   <max> m)") — beide Distanzen per RegEx parsen und lokalisiert
##   mitechoen. Das "Sprungtor"-Pruefzeichen grenzt sie vom Waffen-
##   Modul-OutOfRange ("Ziel außer Reichweite (...)") ab.
## * WeaponTimerActive ("Sprungtor durch Weapon-Timer gesperrt (nach
##   letztem PvP-Feuer)") — der Server-String traegt KEINE Restsekunden;
##   der Restwert wird lokal aus `_main._last_fire_ticks_ms` +
##   WEAPON_TIMER_MS gespiegelt (identische Naherung wie das 6.9b-HUD-
##   Countdown; Autoritaet bleibt der Server).
## * GateTargetUnresolved ("Ziel-Objekt ... von Sprungtor ... existiert
##   nicht ...") — laut ROADMAP-Spec nur Fehler-Log; die Server-Meldung
##   bleibt zusaetzlich in der generischen Zeile sichtbar.
## * Rest (UnknownGate/GateNotInCurrentZone) — generische Ablehnungszeile.

const LOCALES := preload("res://scripts/locales.gd")
const FORMAT_UTILS := preload("res://scripts/format_utils.gd")

## Main-Szene (Context) — ungetypt (main.gd hat keinen class_name; Muster
## wie main_hud_controller.gd).
var _main = null
## True, solange ein Sprung angefordert ist und auf die Server-Quittung wartet.
var _pending: bool = false
## Statuszeilen-Text der letzten Sprungtor-Ablehnung (leer = keine).
var _status: String = ""
## Ablaufzeitpunkt der Statuszeile (Epoch-ms; 4-s-Fenster wie _warp_status).
var _status_until_ms: int = 0
## RegEx-Cache fuer die beiden Distanzen aus "<distanz> m > <max> m".
static var _dist_regex: RegEx = null


## Setzt den Context (main.gd) — wird nach dem add_child() aufgerufen
## (Projekt-Muster: .new() -> add_child -> setup).
func setup(main_node) -> void:
	_main = main_node


## Uebersichts-Panel forderte "Springen" auf einer Stargate-Zeile an.
## `gate_id` ist die Katalog-ID (row_id ohne "obj:"-Praefix, siehe
## overview_row_list.gd). Die Server-Checks (Zone/Reichweite/Timer/Ziel)
## laufen asynchron — das Urteil kommt per warp_result_received.
func request_jump(gate_id: String) -> void:
	if _main == null:
		return
	var network = _main.network
	if network == null or not network.has_method("activate_stargate"):
		push_warning("RageSpace: Sprungtor nicht verfuegbar (kein Netzwerk).")
		return
	_pending = network.activate_stargate(gate_id)
	if not _pending:
		push_warning("RageSpace: Sprungtor-Anfrage fehlgeschlagen (%s)." % gate_id)


## Konsumiert das naechste Warp-Ergebnis, WENN ein Sprung pending ist.
## True = verbraucht (main.gd ueberspringt dann seine generischen
## Warp-Statuszeilen). Bei Erfolg laeuft die normale result_ok-Zeile;
## Ablehnungen werden klassifiziert (Modul-Doku oben).
func handle_warp_result(success: bool, message: String) -> bool:
	if not _pending:
		return false
	_pending = false
	if success:
		return false
	# GateOutOfRange: "Sprungtor <id> außer Reichweite (<distanz> m >
	# <max> m)" — beide Werte parsen und lokalisiert mitechoen.
	if message.contains("Sprungtor") and message.contains("außer Reichweite"):
		var parsed := _parse_range_pair(message)
		if parsed.size() == 2:
			_set_status(LOCALES.t("hud.warp.gate_out_of_range", [
				FORMAT_UTILS.format_distance(parsed[0]),
				FORMAT_UTILS.format_distance(parsed[1]),
			]))
			return true
	# WeaponTimerActive: "Sprungtor durch Weapon-Timer gesperrt (...)".
	if message.contains("Weapon-Timer"):
		var remaining_s := _weapon_timer_remaining_s()
		if remaining_s > 0:
			_set_status(LOCALES.t("hud.warp.gate_weapon_timer", [remaining_s]))
			return true
	# GateTargetUnresolved: "Ziel-Objekt ... von Sprungtor ... existiert
	# nicht ..." — ROADMAP-Spec verlangt das Fehler-Log; die Server-
	# Meldung bleibt ueber die generische Zeile sichtbar (return false).
	if message.contains("Ziel-Objekt") and message.contains("existiert nicht"):
		push_warning("RageSpace: Sprungtor-Ziel nicht im Katalog: %s" % message)
	return false


## Statuszeile fuer das HUD (main_hud_controller): Text der Sprungtor-
## Ablehnung, solange das 4-s-Fenster laeuft; sonst leer.
func status_line() -> String:
	if _status.is_empty():
		return ""
	if Time.get_ticks_msec() >= _status_until_ms:
		_status = ""
		return ""
	return _status


## Trennungs-Reset (main.gd): pending-Sprung und Statuszeile verwerfen —
## nach der Trennung gilt der Server-Zustand ohnehin neu.
func reset() -> void:
	_pending = false
	_status = ""
	_status_until_ms = 0


## Die beiden Distanzen aus dem Server-String "Sprungtor <id> außer
## Reichweite (<distanz> m > <max> m)" (combat.rs GateOutOfRange).
## Leeres Array = nicht parsebar -> aufruefer faellt auf die generische
## Zeile zurueck.
func _parse_range_pair(message: String) -> Array:
	if _dist_regex == null:
		_dist_regex = RegEx.new()
		if _dist_regex.compile("(\\d+) m > (\\d+) m") != OK:
			_dist_regex = null
			return []
	var hit := _dist_regex.search(message)
	if hit == null:
		return []
	return [float(hit.get_string(1)), float(hit.get_string(2))]


## Restsekunden des Weapon-Timers (lokale Naherung ab dem letzten eigenen
## Feuerbefehl — Spiegel des Server-Werts; 0 = nicht ermittelbar, dann
## laeuft die generische Zeile). WEAPON_TIMER_MS kommt aus dem
## main_hud_controller (Runtime-Referenz, kein Preload-Zyklus).
func _weapon_timer_remaining_s() -> int:
	if _main == null:
		return 0
	var last_fire: int = _main._last_fire_ticks_ms
	if last_fire <= 0:
		return 0
	var timer_ms: int = int(_main.main_hud_controller.WEAPON_TIMER_MS)
	var elapsed: int = Time.get_ticks_msec() - last_fire
	if elapsed >= timer_ms:
		return 0
	return int(ceil((timer_ms - elapsed) / 1000.0))


## Setzt die 4-s-Statuszeile (Muster wie main's _warp_status).
func _set_status(text: String) -> void:
	_status = text
	_status_until_ms = Time.get_ticks_msec() + 4000