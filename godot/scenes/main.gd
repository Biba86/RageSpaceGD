extends Node3D
## Client-Einstiegspunkt (Prompt 3.3, v0.3.2; v0.4.2 = Prompt 4.3):
## startet beim Spielstart den dedizierten Server ueber den ServerLauncher,
## verbindet sich mit Retry-Logik, visualisiert die 30-Hz-World-Snapshots
## als 3D-Szene (Sternenhimmel, Verfolgekamera, Platzhalter-Schiffe aus
## scenes/ship.tscn mit Interpolation/Dead Reckoning), leitet den 6-DOF-
## Steuer-Input als FlightInput an den Server weiter und stellt das
## Kampf-HUD (Ziel-Lock, Schild-/Panzerungs-/Rumpf-Anzeige) sowie das
## Drag-and-drop-Fitting-Fenster (scripts/fitting_window.gd) bereit.
##
## Modding (v0.5.3, Prompt 5.4): Beim Start werden .pck-Mod-Packs aus dem
## Repo-Ordner mods/ nachgeladen (_load_mod_packs); beim Verbinden werden
## die gefundenen Daten-Mods geloggt (client-seitiger Handshake-Check via
## network.get_loaded_mods()). Client und Server lesen dasselbe mods/ —
## die vollständige Liste zeigt zusaetzlich das Admin-Dashboard des
## Servers (GET /api/mods).
##
## Steuerung (lokal -> serverseitige Physik, siehe ragespace_shared::
## physics; -Z = Bug, +X = Steuerbord, +Y = oben):
##   W/S                    Schub vorwaerts/rueckwaerts (thrust.z -1/+1)
##   A/D                    Seitenschub backbord/steuerbord (thrust.x)
##   R/F                    Auf-/Abwaerts (thrust.y +1/-1)
##   Pfeil hoch/runter      Nick   (rotation.x; + = Nase hoch)
##   Pfeil links/rechts     Gier   (rotation.y; + = Nase backbord)
##   Q/E                    Roll   (rotation.z; + = Roll backbord)
##
## Kampf/Fitting (v0.4.2, Prompt 4.3):
##   T                      Naechstgelegenes Ziel sperren (Schiff oder
##                          Asteroid aus dem letzten Snapshot)
##   Y                      Auf das naechstgelegene ANDERE Ziel wechseln
##   G                      Waffen feuern (Salve; serverautoritativ,
##                          Quittung per combat_result_received-Signal)
##   B                      Bergbau ein/aus (Ziel muss ein Asteroid sein)
##   N                      Fitting-Fenster ein/aus (Drag-and-drop)
##   ESC                    Fitting-Fenster schliessen
##   ENTER                  Verbindung toggeln (im Fitting-Fenster: zu)

## Platzhalter-Schiff, das pro `entity_id` im Snapshot instanziiert wird.
const SHIP_SCENE: PackedScene = preload("res://scenes/ship.tscn")

const CONNECT_INITIAL_DELAY_S: float = 0.25
const CONNECT_RETRY_INTERVAL_S: float = 1.0
const CONNECT_MAX_ATTEMPTS: int = 15

## Snapshot-Logs drosseln: 30 Snapshots/s -> 1 Log-Zeile/s.
const SNAPSHOT_LOG_INTERVAL: int = 30

## Nachlauf-Glaettung der Verfolgekamera (1/s), frame-ratenunabhaengig.
const CAMERA_POSITION_RATE: float = 6.0
const CAMERA_ROTATION_RATE: float = 5.0

## Versatz der Verfolgekamera im lokalen Schiffsraum: hinter (+Z) und
## ueber (+Y) dem Bug, mit der Schiffsausrichtung ausgerichtet.
const CAMERA_OFFSET: Vector3 = Vector3(0, 3.5, 12)

## v0.5.3 (Prompt 5.4): Repo-Mods-Ordner relativ zum Godot-Projekt
## (res:// == godot/, also eine Ebene ueber dem Projektverzeichnis).
const MODS_DIR: String = "../mods"

@onready var network: NetworkNode = $Network
## Ungetypt (statisch Node): ServerLauncher hat keinen class_name, daher
## sind start_server()/stop_server() am Basistyp nicht erkennbar.
@onready var server_launcher = $ServerLauncher
@onready var camera: Camera3D = $Camera
@onready var ships_root: Node3D = $Ships
@onready var info_label: Label = $Hud/InfoLabel
## v0.4.2 (Prompt 4.3): Kampf-HUD — Statusbalken fuer die drei
## Kampfschichten des eigenen Schiffs (Schild/Panzerung/Rumpf).
@onready var shield_label: Label = $Hud/StatusPanel/ShieldLabel
@onready var shield_bar: ProgressBar = $Hud/StatusPanel/ShieldBar
@onready var armor_label: Label = $Hud/StatusPanel/ArmorLabel
@onready var armor_bar: ProgressBar = $Hud/StatusPanel/ArmorBar
@onready var hull_label: Label = $Hud/StatusPanel/HullLabel
@onready var hull_bar: ProgressBar = $Hud/StatusPanel/HullBar
## v0.4.2 (Prompt 4.3): Drag-and-drop-Fitting-Fenster (unsichtbar bis N).
## Ungetypt: fitting_window.gd hat keinen class_name.
@onready var fitting_window = $Hud/FittingWindow

## entity_id -> Schiffsknoten (Instanz von scenes/ship.tscn mit
## scripts/ship.gd).
var ships: Dictionary = {}

## Eigene entity_id (== renet-Client-ID, die der Server als entity_id
## broadcastet); -1 solange keine Verbindung.
var own_entity_id: int = -1

## Das eigene (oder erste) Schiff, dem die Kamera folgt; null = keines.
## Ungetypt: ship.gd hat keinen class_name.
var followed_ship = null

## Zaehler fuer die gedrosselten Snapshot-Logs.
var _snapshot_counter: int = 0

## v0.4.2 (Prompt 4.3): letzter empfangener Snapshot (Rohes Dictionary) —
## Grundlage fuer Ziel-Lock (naechstes Ziel) und HUD-Entfernungen.
var _last_snapshot: Dictionary = {}

## v0.4.2: Snapshot-Eintrag des eigenen Schiffs (HP-Kaskade fuer die
## Statusbalken); leer = noch kein eigener Schiffseintrag gesehen.
var _own_hp: Dictionary = {}

## v0.4.2: lokales Bergbau-Flag (B-Taste toggelt; die Autoritaet hat der
## Server — das Flag dient nur der Tasten-Logik).
var _mining_active: bool = false

## v0.4.2: letzte Kampf-Rueckmeldung fuer das HUD (Text + Ablaufzeit in
## ms seit Start, damit die Zeile nach kurzer Zeit wieder verschwindet).
var _combat_status: String = ""
var _combat_status_until_ms: int = 0

## v0.4.2: Headless-Smoke-Test der UI (Env RAGESPACE_UI_SMOKE=1): oeffnet
## automatisch das Fitting-Fenster, weist Module zu, sendet, sperrt ein
## Ziel und feuert — jeder Schritt wird als "[UI-SMOKE]" geloggt.
var _ui_smoke: bool = false


func _ready() -> void:
	# v0.5.3 (Prompt 5.4): Mod-Packs vor allem anderen nachladen. Die
	# Daten-Kataloge (Rust: Server + Bridge) lesen mods/ unabhaengig davon.
	_load_mod_packs()
	network.connected.connect(_on_connected)
	network.disconnected.connect(_on_disconnected)
	network.world_snapshot_received.connect(_on_world_snapshot)
	# v0.4.2 (Prompt 4.3): Serverantworten auf Fitting-/Kampfbefehle.
	network.fitting_result_received.connect(_on_fitting_result)
	network.combat_result_received.connect(_on_combat_result)
	# Fitting-Fenster an das Netzwerk knueten (Katalog/Slot-Anzahlen/
	# send_fitting); "Anwenden" sendet direkt ueber die Bridge.
	fitting_window.setup(network)
	# v0.4.2: Headless-Smoke-Test (nur mit RAGESPACE_UI_SMOKE=1).
	_ui_smoke = OS.get_environment("RAGESPACE_UI_SMOKE") != ""
	print("RageSpace: Starte dedizierten Server ...")
	server_launcher.start_server()
	print("RageSpace: Verbinde mit 127.0.0.1:5000 (max. %d Versuche)." % CONNECT_MAX_ATTEMPTS)
	_start_connect_with_retry()
	_update_hud()
	if _ui_smoke:
		_run_ui_smoke_test()


func _exit_tree() -> void:
	# Reihenfolge: erst Netzwerk-Verbindung trennen, dann Server-Prozess
	# beenden (stop_server ist idempotent; _exit_tree laeuft auch bei
	# headless --quit-after, wo kein WM_CLOSE_REQUEST feuern kann).
	if network.is_server_connected():
		network.disconnect_from_server()
	server_launcher.stop_server()


## v0.5.3 (Prompt 5.4): Laedt gebaute Mod-Packs (.pck) beim Start nach —
## Kandidaten sind .pck-Dateien direkt in mods/ und eine Ebene tiefer
## (mods/<mod_id>/<pack>.pck), alphabetisch sortiert (deterministisch).
## Ein Fehler beim Laden eines Packs ist nicht fatal (push_warning): die
## Daten-Kataloge (Rust-Server + Bridge) bleiben die fail-fast-Autoritaet.
## Hinweis: Ressourcen, die per `preload` in Skripten gebunden sind (z. B.
## SHIP_SCENE), werden nicht durch Packs ersetzt — Mod-Scenes muessen zur
## Laufzeit ueber Pfade aus dem Pack geladen werden.
func _load_mod_packs() -> void:
	var mods_dir := ProjectSettings.globalize_path("res://" + MODS_DIR)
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


func _process(delta: float) -> void:
	_send_flight_input_if_connected()
	_update_chase_camera(delta)
	_update_hud()


## Leitet den aus den gedueckten Tasten gebildeten 6-DOF-Input pro Frame
## an den Server weiter. Der Server legt ihn in einen Einzel-Slot pro
## Client ("letzter Wert gewinnt", siehe net.rs) und wendet ihn genau
## einmal pro Tick an - jedes Frame senden ist daher korrekt und deckt
## Tastentaps zwischen zwei Ticks lueckenlos ab.
func _send_flight_input_if_connected() -> void:
	# v0.4.2: solange das Fitting-Fenster offen ist, wird kein Flug-Input
	# gesendet (das Fenster ist modal — Flugtasten sollen nicht ins
	# Schiff laufen, waehrend gefittet wird).
	if fitting_window.visible:
		return
	if not network.is_server_connected():
		return
	var thrust := Vector3.ZERO
	var rotation_input := Vector3.ZERO
	# Schub/Seitenschub/Hoehe (lokal: -Z vorwaerts, +X steuerbord, +Y oben).
	if Input.is_key_pressed(KEY_W):
		thrust.z -= 1.0
	if Input.is_key_pressed(KEY_S):
		thrust.z += 1.0
	if Input.is_key_pressed(KEY_A):
		thrust.x -= 1.0
	if Input.is_key_pressed(KEY_D):
		thrust.x += 1.0
	if Input.is_key_pressed(KEY_R):
		thrust.y += 1.0
	if Input.is_key_pressed(KEY_F):
		thrust.y -= 1.0
	# Nick/Gier/Roll (Vorzeichen gem. ragespace_shared::physics: positives
	# Gier dreht die Nase backbord, positives Roll rollt backbord).
	if Input.is_key_pressed(KEY_UP):
		rotation_input.x += 1.0
	if Input.is_key_pressed(KEY_DOWN):
		rotation_input.x -= 1.0
	if Input.is_key_pressed(KEY_LEFT):
		rotation_input.y += 1.0
	if Input.is_key_pressed(KEY_RIGHT):
		rotation_input.y -= 1.0
	if Input.is_key_pressed(KEY_Q):
		rotation_input.z += 1.0
	if Input.is_key_pressed(KEY_E):
		rotation_input.z -= 1.0
	network.send_flight_input(thrust, rotation_input)


## Verfolgekamera: hinter (+Z) und ueber (+Y) dem Schiff, mit dessen
## Orientierung ausgerichtet (rollt bei 6-DOF-Manoevern mit - lebendiger
## Bildaufbau). Exponentielle, frame-ratenunabhaengige Glaettung.
func _update_chase_camera(delta: float) -> void:
	if followed_ship == null:
		return
	var ship_basis: Basis = followed_ship.global_basis
	var desired_position: Vector3 = followed_ship.global_position + ship_basis * CAMERA_OFFSET
	var pos_weight: float = 1.0 - exp(-CAMERA_POSITION_RATE * delta)
	camera.global_position = camera.global_position.lerp(desired_position, pos_weight)
	var desired_rotation: Quaternion = ship_basis.get_rotation_quaternion()
	var current_rotation: Quaternion = camera.global_basis.get_rotation_quaternion()
	var rot_weight: float = 1.0 - exp(-CAMERA_ROTATION_RATE * delta)
	camera.global_basis = Basis(current_rotation.slerp(desired_rotation, rot_weight))


## HUD (CanvasLayer/InfoLabel): Verbindungsstatus, eigene entity_id,
## Schiffsanzahl, Tempo/Position des gefolgten Schiffs, Ziel-Lock,
## Kampf-Statuszeile + Tastenuebersicht; dazu die Statusbalken fuer
## Schild/Panzerung/Rumpf des eigenen Schiffs (v0.4.2, Prompt 4.3).
func _update_hud() -> void:
	var connection_state: String
	if network.is_server_connected():
		connection_state = "verbunden (eigene entity_id=%d)" % own_entity_id
	else:
		connection_state = "NICHT verbunden (ENTER = verbinden/trennen)"
	var lines: PackedStringArray = [
		"RageSpace v0.4.2 - Kampf & Fitting",
		"Verbindung: %s" % connection_state,
		"Schiffe im Snapshot: %d" % ships.size(),
	]
	if followed_ship != null:
		lines.append(
			"Gefolgt: %s | %.1f m/s | (%.1f, %.1f, %.1f)"
			% [
				followed_ship.template_id,
				followed_ship.velocity.length(),
				followed_ship.global_position.x,
				followed_ship.global_position.y,
				followed_ship.global_position.z,
			]
		)
	# v0.4.2: Ziel-Lock-Zeile (client-lokaler Zustand der Bridge).
	var locked_id: int = network.get_locked_target()
	if locked_id >= 0:
		lines.append("Ziel-Lock: entity_id=%d%s" % [locked_id, _target_distance_text(locked_id)])
	else:
		lines.append("Ziel-Lock: kein Ziel (T = naechstgelegenes, Y = wechseln)")
	# v0.4.2: Kampf-Statuszeile (nur solange gueltig, 4 s).
	if _combat_status != "" and Time.get_ticks_msec() < _combat_status_until_ms:
		lines.append(_combat_status)
	lines.append("W/S Schub | A/D Seitenschub | R/F hoch/runter | Pfeile Nick/Gier | Q/E Roll")
	lines.append("T/Y Ziel | G Feuer | B Bergbau | N Fitting | ESC/Fenster zu")
	info_label.text = "\n".join(lines)
	_update_status_bars()


## v0.4.2: Entfernungs-Anhaengsel fuer die Ziel-Lock-Zeile (z. B.
## " (512 m)"); leer, wenn eigenes Ziel/Entfernung nicht ermittelbar.
func _target_distance_text(target_entity_id: int) -> String:
	var own_pos = _get_own_position()
	if own_pos == null:
		return ""
	var target_pos = _find_entity_position(target_entity_id)
	if target_pos == null:
		return ""
	return " (%.0f m)" % own_pos.distance_to(target_pos)


## v0.4.2: Statusbalken Schild/Panzerung/Rumpf aus dem letzten
## Snapshot-Eintrag des eigenen Schiffs ("—" falls noch keiner da ist).
func _update_status_bars() -> void:
	if _own_hp.is_empty():
		shield_label.text = "Schild: —"
		shield_bar.value = 0.0
		armor_label.text = "Panzerung: —"
		armor_bar.value = 0.0
		hull_label.text = "Rumpf: —"
		hull_bar.value = 0.0
		return
	var shield_hp := float(_own_hp.get("shield_hp", 0.0))
	var shield_max := float(_own_hp.get("max_shield_hp", 0.0))
	var armor_hp := float(_own_hp.get("armor_hp", 0.0))
	var armor_max := float(_own_hp.get("max_armor_hp", 0.0))
	var hull_hp := float(_own_hp.get("hull_hp", 0.0))
	var hull_max := float(_own_hp.get("max_hull_hp", 0.0))
	shield_label.text = "Schild: %.0f / %.0f" % [shield_hp, shield_max]
	shield_bar.value = shield_hp / shield_max if shield_max > 0.0 else 0.0
	armor_label.text = "Panzerung: %.0f / %.0f" % [armor_hp, armor_max]
	armor_bar.value = armor_hp / armor_max if armor_max > 0.0 else 0.0
	hull_label.text = "Rumpf: %.0f / %.0f" % [hull_hp, hull_max]
	hull_bar.value = hull_hp / hull_max if hull_max > 0.0 else 0.0


## Verbindet sich mit Retry: erster Versuch nach CONNECT_INITIAL_DELAY_S
## (Bootzeit des gerade gestarteten Servers), danach im Sekundentakt, bis
## CONNECT_MAX_ATTEMPTS Erschoepft oder die Verbindung steht.
func _start_connect_with_retry() -> void:
	_schedule_connect_attempt(1, CONNECT_INITIAL_DELAY_S)


func _schedule_connect_attempt(attempt: int, delay_s: float) -> void:
	var timer := get_tree().create_timer(delay_s)
	timer.timeout.connect(_try_connect.bind(attempt))


## Ein einzelner Verbindungsversuch; der naechste folgt im Intervall,
## sofern noch nicht verbunden bzw. die Versuche nicht aufgebraucht sind.
func _try_connect(attempt: int) -> void:
	if network.is_server_connected():
		return
	if attempt > CONNECT_MAX_ATTEMPTS:
		push_warning("RageSpace: Verbindung nach %d Versuchen fehlgeschlagen." % CONNECT_MAX_ATTEMPTS)
		return
	print("RageSpace: Verbindungsversuch %d/%d ..." % [attempt, CONNECT_MAX_ATTEMPTS])
	# connect_to_server() meldet nur "Handshake initiiert" (asynchron);
	# der Abschluss kommt als connected-Signal. Laeuft ein Versuch ins
	# Leere (Server bootet noch), ersetzt der naechste Aufruf den
	# inaktiven Client - lokal unbedenklich (Handshake dauert ms).
	network.connect_to_server()
	_schedule_connect_attempt(attempt + 1, CONNECT_RETRY_INTERVAL_S)


## v0.4.2 (Prompt 4.3): ENTER togglet die Verbindung (bzw. schliesst das
## Fitting-Fenster), ESC schliesst das Fenster, T/Y zielen, G feuert, B
## toggelt den Bergbau, N oeffnet/schliesst das Fitting-Fenster.
func _unhandled_input(event: InputEvent) -> void:
	if not (event is InputEventKey) or not event.pressed or event.echo:
		return
	match event.keycode:
		KEY_ENTER:
			if fitting_window.visible:
				fitting_window.close_window()
			elif network.is_server_connected():
				network.disconnect_from_server()
			else:
				network.connect_to_server()
		KEY_ESCAPE:
			if fitting_window.visible:
				fitting_window.close_window()
		KEY_N:
			_toggle_fitting_window()
		KEY_T:
			_lock_nearest_target(-1)
		KEY_Y:
			_lock_nearest_target(network.get_locked_target())
		KEY_G:
			if network.fire_weapons():
				print("RageSpace: Feuerbefehl gesendet (Salve).")
			else:
				push_warning("RageSpace: Feuerbefehl nicht gesendet (keine Verbindung?).")
		KEY_B:
			_toggle_mining()


func _on_connected() -> void:
	# Die renet-Client-ID ist gleichzeitig die serverseitige entity_id
	# (der Server schluesselt Schiffszustaende unter genau dieser ID auf);
	# so findet main.gd das eigene Schiff im Snapshot wieder.
	own_entity_id = network.get_client_id()
	print("RageSpace: verbunden mit dem Server (eigene entity_id=%d)." % own_entity_id)
	# v0.5.3 (Prompt 5.4): client-seitiger Handshake-Check — die Bridge
	# listet die im mods/-Overlay gefundenen Manifeste (dieselbe Quelle
	# wie der Server; das Admin-Dashboard zeigt dieselbe Liste via
	# GET /api/mods).
	_log_loaded_mods()


## v0.5.3 (Prompt 5.4): Loggt die vom Bridge-Katalog gefundenen Mods
## (Handshake-Check). Deaktivierte Mods werden als solche gekennzeichnet.
func _log_loaded_mods() -> void:
	var mods: Array = network.get_loaded_mods()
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
	_clear_ships()


func _on_world_snapshot(snapshot: Dictionary) -> void:
	# v0.4.2: Roh-Snapshot fuer Ziel-Lock/Entfernungen cachen; eigenen
	# Schiffseintrag (HP-Kaskade) fuer die Statusbalken mitfuehren.
	_last_snapshot = snapshot
	_own_hp = {}
	var snapshot_ships: Array = snapshot.get("ships", [])
	var seen: Dictionary = {}
	for entry in snapshot_ships:
		var entity_id: int = int(entry.get("entity_id", -1))
		# Ungetypt: ship.gd hat keinen class_name; set_target()/
		# snap_to_target()/template_id sind am Basistyp Node3D nicht
		# statisch erkennbar (dynamische Aufloesung zur Laufzeit).
		var ship_node = ships.get(entity_id)
		var is_new: bool = ship_node == null
		if is_new:
			ship_node = SHIP_SCENE.instantiate()
			ships_root.add_child(ship_node)
			ships[entity_id] = ship_node
		ship_node.set_target(entry)
		# v0.4.2: HP-Kaskade des eigenen Schiffs fuer die Balken cachen.
		if entity_id == own_entity_id:
			_own_hp = entry
		if is_new:
			# Frisch gespawnt: sofort auf den Snapshot-Zustand setzen,
			# damit das Schiff nicht vom Ursprung aus hineingleitet.
			ship_node.snap_to_target()
			print("RageSpace: Schiff entity_id=%d (%s) gespawnt." % [entity_id, ship_node.template_id])
		seen[entity_id] = ship_node

	# Im Snapshot nicht mehr enthaltene Schiffe entfernen.
	for entity_id in ships.keys():
		if not seen.has(entity_id):
			ships[entity_id].queue_free()
			ships.erase(entity_id)
			print("RageSpace: Schiff entity_id=%d entfernt." % entity_id)

	# Kamera-Ziel: eigenes Schiff bevorzugen (entity_id == Client-ID),
	# sonst das erste im Snapshot (Einzelspieler-Szenario).
	if ships.has(own_entity_id):
		followed_ship = ships[own_entity_id]
	elif not ships.is_empty():
		followed_ship = ships[ships.keys()[0]]
	else:
		followed_ship = null

	# Snapshot-Log drosseln (30 Hz -> 1 Hz).
	_snapshot_counter += 1
	if _snapshot_counter % SNAPSHOT_LOG_INTERVAL == 0:
		var count: int = int(snapshot.get("ship_count", 0))
		var followed_pos := Vector3.ZERO
		if followed_ship != null:
			followed_pos = followed_ship.global_position
		print(
			"RageSpace: Snapshot #%d, %d Schiff(e), gefolgt @ (%.1f, %.1f, %.1f)"
			% [_snapshot_counter, count, followed_pos.x, followed_pos.y, followed_pos.z]
		)


## Entfernt alle Schiffsknoten (bei Verbindungsabbruch ist der Weltzustand
## nicht mehr aktuell) und setzt die Auswahl zurueck.
func _clear_ships() -> void:
	for entity_id in ships.keys():
		ships[entity_id].queue_free()
	ships.clear()
	followed_ship = null
	own_entity_id = -1
	# v0.4.2: Weltzustand ist nicht mehr aktuell — auch die HUD-Zustaende
	# (Snapshot-Cache, HP, Bergbau-Flag, Kampf-Statuszeile) zuruecksetzen.
	_last_snapshot = {}
	_own_hp = {}
	_mining_active = false
	_combat_status = ""


# ---------------------------------------------------------------------------
# v0.4.2 (Prompt 4.3): Zielerfassung, Bergbau, Fitting-Fenster
# ---------------------------------------------------------------------------

## Sperrt das naechstgelegene Ziel (Schiff oder Asteroid) aus dem letzten
## Snapshot. `exclude_entity_id` (= aktueller Lock bei Y) wird
## uebersprungen; -1 = kein Ausschluss. Die Autoritaet liegt beim Server:
## bestaetigt wird die Annahme uebers combat_result_received-Signal.
func _lock_nearest_target(exclude_entity_id: int) -> void:
	if not network.is_server_connected():
		print("RageSpace: Kein Ziel-Lock ohne Serververbindung.")
		return
	var target := _nearest_target_id(exclude_entity_id)
	if target < 0:
		print("RageSpace: Kein Ziel im letzten Snapshot (Schiff/Asteroid).")
		return
	if network.lock_target(target):
		print("RageSpace: Ziel-Lock angefordert: entity_id=%d." % target)
	else:
		push_warning("RageSpace: Ziel-Lock fehlgeschlagen (entity_id=%d)." % target)


## Naechstgelegenes Ziel (Schiffe zuerst, dann Asteroiden) relativ zur
## eigenen Position; `exclude_entity_id` wird ignoriert. -1 = keines.
func _nearest_target_id(exclude_entity_id: int) -> int:
	if _last_snapshot.is_empty():
		return -1
	var origin := Vector3.ZERO
	var own_pos = _get_own_position()
	if own_pos != null:
		origin = own_pos
	var best_id := -1
	var best_dist := INF
	for entry in _last_snapshot.get("ships", []):
		var entity_id := int(entry.get("entity_id", -1))
		if entity_id == own_entity_id or entity_id == exclude_entity_id:
			continue
		var dist: float = origin.distance_to(entry.get("position", Vector3.ZERO))
		if dist < best_dist:
			best_dist = dist
			best_id = entity_id
	for entry in _last_snapshot.get("asteroids", []):
		var entity_id := int(entry.get("entity_id", -1))
		if entity_id == exclude_entity_id:
			continue
		var dist: float = origin.distance_to(entry.get("position", Vector3.ZERO))
		if dist < best_dist:
			best_dist = dist
			best_id = entity_id
	return best_id


## Position eines Snapshot-Entities (Schiff oder Asteroid); null = nicht
## im letzten Snapshot enthalten.
func _find_entity_position(entity_id: int):
	for entry in _last_snapshot.get("ships", []):
		if int(entry.get("entity_id", -1)) == entity_id:
			return entry.get("position", Vector3.ZERO)
	for entry in _last_snapshot.get("asteroids", []):
		if int(entry.get("entity_id", -1)) == entity_id:
			return entry.get("position", Vector3.ZERO)
	return null


## Eigene Position aus dem letzten Snapshot; null = kein eigener
## Schiffseintrag bisher gesehen.
func _get_own_position():
	if _own_hp.is_empty():
		return null
	return _own_hp.get("position", Vector3.ZERO)


## B-Taste: Bergbau ein/aus. Startet nur mit gesperrtem Ziel (der Server
## verlangt einen Asteroiden-Lock); stop_mining ist idempotent.
func _toggle_mining() -> void:
	if not network.is_server_connected():
		print("RageSpace: Bergbau ohne Serververbindung nicht moeglich.")
		return
	if _mining_active:
		_mining_active = false
		network.stop_mining()
		print("RageSpace: Bergbau gestoppt.")
		return
	if network.get_locked_target() < 0:
		print("RageSpace: Bergbau braucht ein Ziel (T/Y druecken, Asteroid sperren).")
		return
	_mining_active = network.start_mining()
	if _mining_active:
		print("RageSpace: Bergbau gestartet (Ziel-Lock entity_id=%d)." % network.get_locked_target())
	else:
		push_warning("RageSpace: Bergbau-Start fehlgeschlagen.")


## N-Taste: Fitting-Fenster fuer das Template des gefolgten Schiffs
## ein/aus (Drag-and-drop, siehe scripts/fitting_window.gd).
func _toggle_fitting_window() -> void:
	if fitting_window.visible:
		fitting_window.close_window()
		return
	if followed_ship == null:
		print("RageSpace: Kein Schiff im Snapshot — Fitting-Fenster nicht oeffenbar.")
		return
	fitting_window.open_window(str(followed_ship.template_id))
## Serverantwort auf send_fitting (Bridge-Signal fitting_result_received).
## Leitet das Ergebnis an das Fitting-Fenster weiter (Statuszeile).
func _on_fitting_result(success: bool, message: String) -> void:
	print("RageSpace: FittingResult ok=%s (%s)." % [success, message])
	fitting_window.show_fitting_result(success, message)
	if _ui_smoke:
		print("[UI-SMOKE] fitting_result_received ok=%s message=%s" % [success, message])


## Serverantwort auf Kampf-Befehle (Bridge-Signal combat_result_received;
## Quittung fuer lock_target/fire_weapons/start_mining/stop_mining).
## Zeigt die Meldung 4 s lang im HUD.
func _on_combat_result(success: bool, message: String) -> void:
	print("RageSpace: CombatResult ok=%s (%s)." % [success, message])
	_combat_status = "Kampf: %s" % message
	_combat_status_until_ms = Time.get_ticks_msec() + 4000
	if not success and _mining_active:
		# Das Signal traegt keinen Befehls-Typ: konservativ das lokale
		# Bergbau-Flag loeschen, damit der naechste B-Druck neu startet.
		_mining_active = false
	if _ui_smoke:
		print("[UI-SMOKE] combat_result_received ok=%s message=%s" % [success, message])


# ---------------------------------------------------------------------------
# v0.4.2: Headless-Smoke-Test der UI (Env RAGESPACE_UI_SMOKE=1)
# ---------------------------------------------------------------------------

## Kettet die Smoke-Testschritte: 2 s Bootzeit -> Fitting -> Kampf.
func _run_ui_smoke_test() -> void:
	print("[UI-SMOKE] Smoke-Test aktiv (RAGESPACE_UI_SMOKE=1).")
	var timer := get_tree().create_timer(2.0)
	timer.timeout.connect(_ui_smoke_step_fitting)


## Schritt 1: Fitting-Fenster oeffnen, zwei Module zuweisen, anwenden.
func _ui_smoke_step_fitting() -> void:
	print("[UI-SMOKE] Schritt 1: Fitting-Fenster oeffnen + Module zuweisen + senden.")
	if followed_ship == null:
		print("[UI-SMOKE] FEHLER: kein Schiff im Snapshot.")
		return
	fitting_window.open_window(str(followed_ship.template_id))
	# v0.5.3 (Prompt 5.4): Auto-Check — das Modul des Beispiel-Mods muss
	# im (mod-geladenen) Fitting-Katalog auftauchen (die Bridge liest
	# assets_data/ + mods/ wie der Server).
	var catalog: Array = network.get_module_catalog()
	var heavy_plasma_im_katalog := false
	for catalog_entry in catalog:
		if str(catalog_entry.get("id", "")) == "heavy_plasma_01":
			heavy_plasma_im_katalog = true
			break
	print("[UI-SMOKE] heavy_plasma_01 (Beispiel-Mod) im Fitting-Katalog: %s" % heavy_plasma_im_katalog)
	# Expliziter Typ: fitting_window ist ungetypt (kein class_name), daher
	# kann `:=` den Rueckgabetyp nicht ableiten.
	var ok_laser: bool = fitting_window.assign_module_by_id("laser_01")
	var ok_mining: bool = fitting_window.assign_module_by_id("mining_laser_01")
	print("[UI-SMOKE] laser_01 zugewiesen=%s, mining_laser_01 zugewiesen=%s" % [ok_laser, ok_mining])
	fitting_window.apply_fitting()
	var timer := get_tree().create_timer(2.0)
	timer.timeout.connect(_ui_smoke_step_combat)


## Schritt 2: Ziel-Lock (T-Pfad) + Feuer (G-Pfad) anfordern.
func _ui_smoke_step_combat() -> void:
	print("[UI-SMOKE] Schritt 2: Ziel-Lock + Feuer.")
	_lock_nearest_target(-1)
	network.fire_weapons()
	var timer := get_tree().create_timer(2.0)
	timer.timeout.connect(_ui_smoke_step_done)


## Schritt 3: Abschluss — beendet das Spiel selbst (damit die
## Timer-Kette unabhaengig von --quit-after Zuverlaessigkeit hat).
func _ui_smoke_step_done() -> void:
	print(
		(
			"[UI-SMOKE] Abgeschlossen — Logs auf 'FittingResult ok=true' und "
			+ "'CombatResult' pruefen."
		)
	)
	get_tree().quit()
