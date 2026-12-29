extends Node
## Connect-Controller (Mod-Pack-Lader, Retry-Schedule, Verbindungs-
## Callbacks, Mod-Log) — v0.1.6.49 / Roadmap 6.8t Phase 1b: Verbatim-
## Extrakt aus main.gd (Funktionen `_load_mod_packs`,
## `_start_connect_with_retry`, `_schedule_connect_attempt`,
## `_try_connect`, `_on_connected`, `_log_loaded_mods`,
## `_on_disconnected`); Koerper byte-identisch — nur die Zugriffe auf
## main's Variablen/Konstanten/Knoten (`network`, `own_entity_id`,
## `MODS_DIR`, `CONNECT_*`, `_set_mouse_flight`, `_clear_ships`) sind
## mit `_main.` praefixiert. Wird in main.gd's `_ready` erzeugt (VOR
## dem Mod-Pack-Lauf); die network-Signale `connected`/`disconnected`
## laufen hierher.

## Main-Szene (Context) — ungetypt (main.gd hat keinen class_name;
## Muster wie overview_rmb_selftest.gd, das main ebenfalls ueber eine
## Instanz-Reference ansteuert).
var _main = null


## Setzt den Context (main.gd) — wird nach dem add_child() aufgerufen
## (Projekt-Muster: .new() -> add_child -> setup).
func setup(main_node) -> void:
	_main = main_node


## v0.5.3 (Prompt 5.4): Laedt gebaute Mod-Packs (.pck) beim Start nach —
## Kandidaten sind .pck-Dateien direkt in mods/ und eine Ebene tiefer
## (mods/<mod_id>/<pack>.pck), alphabetisch sortiert (deterministisch).
## Ein Fehler beim Laden eines Packs ist nicht fatal (push_warning): die
## Daten-Kataloge (Rust-Server + Bridge) bleiben die fail-fast-Autoritaet.
## Hinweis: Ressourcen, die per `preload` in Skripten gebunden sind (z. B.
## SHIP_SCENE), werden nicht durch Packs ersetzt — Mod-Scenes muessen zur
## Laufzeit ueber Pfade aus dem Pack geladen werden.
func _load_mod_packs() -> void:
	var mods_dir := ProjectSettings.globalize_path("res://" + _main.MODS_DIR)
	var dir := DirAccess.open(mods_dir)
	if dir == null:
		print("RageSpace: Keine Mod-Packs (Ordner '%s' fehlt — optionales Plug-and-play)." % mods_dir)
		return
	var packs: Array = []
	dir.list_dir_begin()
	var entry := dir.get_next()
	while entry != "":
		var entry_path := mods_dir.path_join(entry)
		if dir.current_is_dir():
			# Eine Ebene tiefer: mods/<mod_id>/*.pck
			var sub := DirAccess.open(entry_path)
			if sub != null:
				sub.list_dir_begin()
				var sub_entry := sub.get_next()
				while sub_entry != "":
					if not sub.current_is_dir() and sub_entry.get_extension() == "pck":
						packs.append(entry_path.path_join(sub_entry))
					sub_entry = sub.get_next()
				sub.list_dir_end()
		elif entry.get_extension() == "pck":
			packs.append(entry_path)
		entry = dir.get_next()
	dir.list_dir_end()
	packs.sort()
	for pack_path in packs:
		# embed_pck=false: Das Pack bleibt als separate Datei erkennbar.
		# Godot 4.8: load_resource_pack gibt bool zurueck (true = Erfolg,
		# false = Fehler) — kein Error-Enum wie in frueheren 4.x-Versionen.
		if not ProjectSettings.load_resource_pack(pack_path, false):
			push_warning("RageSpace: Mod-Pack '%s' konnte nicht geladen werden." % pack_path)
		else:
			print("RageSpace: Mod-Pack geladen: %s" % pack_path)


## Verbindet sich mit Retry: erster Versuch nach CONNECT_INITIAL_DELAY_S
## (Bootzeit des gerade gestarteten Servers), danach im Sekundentakt, bis
## CONNECT_MAX_ATTEMPTS Erschoepft oder die Verbindung steht.
func _start_connect_with_retry() -> void:
	_schedule_connect_attempt(1, _main.CONNECT_INITIAL_DELAY_S)


func _schedule_connect_attempt(attempt: int, delay_s: float) -> void:
	var timer := get_tree().create_timer(delay_s)
	timer.timeout.connect(_try_connect.bind(attempt))


## Ein einzelner Verbindungsversuch; der naechste folgt im Intervall,
## sofern noch nicht verbunden bzw. die Versuche nicht aufgebraucht sind.
func _try_connect(attempt: int) -> void:
	if _main.network.is_server_connected():
		return
	if attempt > _main.CONNECT_MAX_ATTEMPTS:
		push_warning("RageSpace: Verbindung nach %d Versuchen fehlgeschlagen." % _main.CONNECT_MAX_ATTEMPTS)
		return
	print("RageSpace: Verbindungsversuch %d/%d ..." % [attempt, _main.CONNECT_MAX_ATTEMPTS])
	# connect_to_server() meldet nur "Handshake initiiert" (asynchron);
	# der Abschluss kommt als connected-Signal. Laeuft ein Versuch ins
	# Leere (Server bootet noch), ersetzt der naechste Aufruf den
	# inaktiven Client - lokal unbedenklich (Handshake dauert ms).
	_main.network.connect_to_server()
	_schedule_connect_attempt(attempt + 1, _main.CONNECT_RETRY_INTERVAL_S)


func _on_connected() -> void:
	# Die renet-Client-ID ist gleichzeitig die serverseitige entity_id
	# (der Server schluesselt Schiffszustaende unter genau dieser ID auf);
	# so findet main.gd das eigene Schiff im Snapshot wieder.
	_main.own_entity_id = _main.network.get_client_id()
	print("RageSpace: verbunden mit dem Server (eigene entity_id=%d)." % _main.own_entity_id)
	# v0.5.3 (Prompt 5.4): client-seitiger Handshake-Check — die Bridge
	# listet die im mods/-Overlay gefundenen Manifeste (dieselbe Quelle
	# wie der Server; das Admin-Dashboard zeigt dieselbe Liste via
	# GET /api/mods).
	_log_loaded_mods()


## v0.5.3 (Prompt 5.4): Loggt die vom Bridge-Katalog gefundenen Mods
## (Handshake-Check). Deaktivierte Mods werden als solche gekennzeichnet.
func _log_loaded_mods() -> void:
	var mods: Array = _main.network.get_loaded_mods()
	if mods.is_empty():
		print("RageSpace: Keine Mods geladen (mods/-Overlay leer oder fehlend).")
		return
	for mod in mods:
		var state: String = "aktiv" if bool(mod.get("enabled", false)) else "deaktiviert"
		print(
			"RageSpace: Mod '%s' v%s (%s, Ladereihenfolge %d) — %s."
			% [
				mod.get("id", "?"),
				mod.get("version", "?"),
				mod.get("name", "?"),
				int(mod.get("load_order", 0)),
				state,
			]
		)


func _on_disconnected() -> void:
	print("RageSpace: keine Verbindung zum Server.")
	# v0.5.4: Maus-Zugriff zurueckgeben, falls der Maus-Flug lief.
	_main._set_mouse_flight(false)
	_main._clear_ships()