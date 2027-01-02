extends RefCounted
## Server-Aktionen des Uebersichts-Panels (v0.1.6.94 Zeilenbudget-Split) —
## Bridge-Aufrufe (Lock/Warp/Align/Anflug/Abbruch) fuer Ziel-Zeilen,
## 1:1 aus overview_panel.gd ausgelagert (Dateilimit < 450; Muster wie
## cockpit_sensors.gd: ungetypter Referenz-Node statt Preload-Zirkel).
## Das Panel behaelt Delegatoren mit den Original-Namen (Caller:
## overview_row_list.gd + main.gd). `warp_requested` ist ein EIGENES
## Modulsignal — das Panel verbindet es genau einmal mit seinem eigenen
## Signal (Forwarding-Muster wie stargate_jump_requested, v0.1.6.52).
##
## Kein `class_name` (headless-freundlich); keine Preloads (der
## NetworkNode ist eine GDExtension-Klasse ohne class_name).

## v0.1.6.47 (Roadmap 6.8s): Warp-Ziel wurde erfolgreich angefordert — main.gd
## reicht den Zeilen-Namen an das zentrierte Warp-HUD weiter (Zeile
## "Warp zu: <Name>"). Ergibt sich aus request_warp (Erfolgspfade).
signal warp_requested(target_name: String)

## v0.1.6.95 (Roadmap 6.10): Anflug erfolgreich angefordert — main.gd setzt
## den analogen Throttle zurueck (ein alter Throttle-Halt wuerde den
## server-seitigen Anflug sofort abbrechen). Gleiches Forwarding-Muster wie
## warp_requested; nur der Uebersichts-Pfad emittet (3D-Doppelklick laeuft
## ueber space_objects_controller und bleibt bewusst unangetastet).
signal approach_requested(target_name: String)

## NetworkNode-Referenz (einmalig via setup_network()); ungetypt, weil die
## GDExtension-Klasse keinen class_name hat.
var _network: Node = null


## Setzt die Netzwerk-Referenz (leitet das Panel-Setup einmalig weiter).
func setup_network(network: Node) -> void:
	_network = network


## Einzige live verdrahtete Server-Aktion (ROADMAP 6.6): Ziel ueber die
## Bridge sperren; der Server quittiert per combat_result_received
## (main.gd zeigt die Meldung im HUD).
func request_lock(row: Dictionary) -> void:
	var entity_id := int(row.get("entity_id", -1))
	if _network == null or entity_id < 0:
		print("RageSpace: Ziel-Lock nicht moeglich (kein Netzwerk/Ziel).")
		return
	if _network.lock_target(entity_id):
		print("RageSpace: Ziel-Lock angefordert: entity_id=%d." % entity_id)
	else:
		push_warning("RageSpace: Ziel-Lock fehlgeschlagen (entity_id=%d)." % entity_id)


## v0.1.6.29 (Prompt 6.8d): Warp zu einer Ziel-Zeile ausserhalb des Grids
## mit echter Ankunftsdistanz. Entitaets-Zeilen (Schiff/Asteroid/Wrack,
## entity_id >= 0) -> warp_to_target; Bookmark-Zeilen (category "bookmark")
## -> warp_to_position (reine Welt-Position aus row.pos_f64); Space-Object-
## Zeilen (row_id "obj:<katalog_id>") -> warp_to_object. `range_m` ist die
## gewuenschte Ankunftsdistanz in Metern (0 = direkt am Ziel); der Server
## streut deterministisch um das Ziel und laeuft den 4-Phasen-Warp.
## Quittung/Fehler kommen per warp_result_received bzw. warp_telemetry_
## received (an main.gd gebunden, nicht hier). v0.1.6.47 (6.8s): bei
## Erfolg geht das warp_requested-Signal mit dem Zeilen-Namen raus —
## main.gd reicht ihn an das zentrierte Warp-HUD weiter ("Warp zu: <Name>").
## v0.1.6.59 (Prompt 6.59): `instant` (Default false) erzwingt den
## Sofort-Sprung per Kommando — der Server zweigt auch im Produktions-
## Modus `Timed` auf den Instant-Pfad um. v0.1.6.60 (Prompt 6.60):
## der Doppelklick nutzt nicht mehr diesen Pfad, sondern request_approach;
## das RMB-Kontextmenue bleibt beim Timed-Warp (`false`).
func request_warp(row: Dictionary, range_m: float, instant: bool = false) -> void:
	var entity_id := int(row.get("entity_id", -1))
	var row_id := str(row.get("row_id", ""))
	var category := str(row.get("category", ""))
	## v0.1.6.47 (6.8s): Ziel-Name fuer das Warp-HUD ("Warp zu: <Name>").
	var target_name := str(row.get("name", ""))
	if _network == null:
		print("RageSpace: Warp nicht moeglich (kein Netzwerk).")
		return
	if entity_id >= 0:
		if _network.warp_to_target(entity_id, range_m, instant):
			print("RageSpace: Warp angefordert: entity_id=%d, range_m=%.0f." % [entity_id, range_m])
			warp_requested.emit(target_name)
		else:
			push_warning("RageSpace: Warp fehlgeschlagen (entity_id=%d)." % entity_id)
	elif category == "bookmark":
		var pos: PackedFloat64Array = row.get("pos_f64", PackedFloat64Array([0.0, 0.0, 0.0]))
		if _network.warp_to_position(pos, range_m, instant):
			print("RageSpace: Bookmark-Warp angefordert: row_id=%s, range_m=%.0f." % [row_id, range_m])
			warp_requested.emit(target_name)
		else:
			push_warning("RageSpace: Bookmark-Warp fehlgeschlagen (row_id=%s)." % row_id)
	elif row_id.begins_with("obj:"):
		var object_id := row_id.substr(4)
		if _network.warp_to_object(object_id, range_m, instant):
			print("RageSpace: Warp angefordert: object_id=%s, range_m=%.0f." % [object_id, range_m])
			warp_requested.emit(target_name)
		else:
			push_warning("RageSpace: Warp fehlgeschlagen (object_id=%s)." % object_id)
	else:
		print("RageSpace: Warp nicht moeglich (kein Ziel).")


## v0.1.6.28 (Prompt 6.8c): eigenstaendiges Align-Manover zu einer Zeile
## (ohne Warp-Ausloesung); gleiche Entitaets-/Objekt-Unterscheidung wie
## request_warp. Der Server fliegt die Zielpeilung an; Phase via
## warp_telemetry_received, Fehler via warp_result_received.
func request_align(row: Dictionary) -> void:
	var entity_id := int(row.get("entity_id", -1))
	var row_id := str(row.get("row_id", ""))
	if _network == null:
		print("RageSpace: Align nicht moeglich (kein Netzwerk).")
		return
	if entity_id >= 0:
		if _network.align_to_target(entity_id, false):
			print("RageSpace: Align angefordert: entity_id=%d." % entity_id)
		else:
			push_warning("RageSpace: Align fehlgeschlagen (entity_id=%d)." % entity_id)
	elif row_id.begins_with("obj:"):
		var object_id := row_id.substr(4)
		if _network.align_to_object(object_id, false):
			print("RageSpace: Align angefordert: object_id=%s." % object_id)
		else:
			push_warning("RageSpace: Align fehlgeschlagen (object_id=%s)." % object_id)
	else:
		print("RageSpace: Align nicht moeglich (kein Ziel).")


## v0.1.6.60 (Prompt 6.60): sichtbarer Anflug-Autopilot zu einer Zeile
## (Doppelklick im Zeilen-List; User-Wunsch: "NICHT SPRINGEN!"). Der
## Server fliegt mit 50 % Schub zum Ziel (Ankunft bei ~500 m,
## Drehrate <= 90 Grad/s); Abbruch per manuellem FlightInput oder
## Ctrl+Space (request_cancel_warp bricht auch den Anflug). Antwort
## via warp_result_received, Fehler ebenfalls. v0.1.6.95 (Roadmap 6.10): bei
## Erfolg geht approach_requested mit dem Zeilen-Namen raus (Throttle-Reset
## in main.gd gegen den server-seitigen Anflug-Abbruch bei Alt-Throttle).
func request_approach(row: Dictionary) -> void:
	var entity_id := int(row.get("entity_id", -1))
	var row_id := str(row.get("row_id", ""))
	if _network == null:
		print("RageSpace: Anflug nicht moeglich (kein Netzwerk).")
		return
	if entity_id >= 0:
		if _network.align_to_target(entity_id, true):
			print("RageSpace: Anflug angefordert: entity_id=%d." % entity_id)
			approach_requested.emit(str(row.get("name", "")))
		else:
			push_warning("RageSpace: Anflug fehlgeschlagen (entity_id=%d)." % entity_id)
	elif row_id.begins_with("obj:"):
		var object_id := row_id.substr(4)
		if _network.align_to_object(object_id, true):
			print("RageSpace: Anflug angefordert: object_id=%s." % object_id)
			approach_requested.emit(str(row.get("name", "")))
		else:
			push_warning("RageSpace: Anflug fehlgeschlagen (object_id=%s)." % object_id)
	else:
		print("RageSpace: Anflug nicht moeglich (kein Ziel).")


## v0.1.6.28 (Prompt 6.8c): laufenden Warp abbrechen (Ctrl+Space, von main.gd
## gepollt). Idempotent beim Server (kein laufender Warp = No-op); der Abbruch
## endet mit zuverlaessiger Idle-Telemetrie (godot_bridge.rs cancel_warp).
func request_cancel_warp() -> void:
	if _network == null:
		return
	if _network.cancel_warp():
		print("RageSpace: Warp-Abbruch angefordert.")
	else:
		push_warning("RageSpace: Warp-Abbruch fehlgeschlagen.")