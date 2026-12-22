extends Node3D
## Client-Einstiegspunkt (Prompt 3.3, v0.3.2): startet beim Spielstart den
## dedizierten Server ueber den ServerLauncher, verbindet sich mit Retry-
## Logik, visualisiert die 30-Hz-World-Snapshots als 3D-Szene (Sternen-
## himmel, Verfolgekamera, Platzhalter-Schiffe aus scenes/ship.tscn mit
## Interpolation/Dead Reckoning) und leitet den 6-DOF-Steuer-Input als
## FlightInput an den Server weiter. ENTER = Verbindung toggeln.
##
## Steuerung (lokal -> serverseitige Physik, siehe ragespace_shared::
## physics; -Z = Bug, +X = Steuerbord, +Y = oben):
##   W/S                    Schub vorwaerts/rueckwaerts (thrust.z -1/+1)
##   A/D                    Seitenschub backbord/steuerbord (thrust.x)
##   R/F                    Auf-/Abwaerts (thrust.y +1/-1)
##   Pfeil hoch/runter      Nick   (rotation.x; + = Nase hoch)
##   Pfeil links/rechts     Gier   (rotation.y; + = Nase backbord)
##   Q/E                    Roll   (rotation.z; + = Roll backbord)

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

@onready var network: NetworkNode = $Network
## Ungetypt (statisch Node): ServerLauncher hat keinen class_name, daher
## sind start_server()/stop_server() am Basistyp nicht erkennbar.
@onready var server_launcher = $ServerLauncher
@onready var camera: Camera3D = $Camera
@onready var ships_root: Node3D = $Ships
@onready var info_label: Label = $Hud/InfoLabel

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


func _ready() -> void:
	network.connected.connect(_on_connected)
	network.disconnected.connect(_on_disconnected)
	network.world_snapshot_received.connect(_on_world_snapshot)
	print("RageSpace: Starte dedizierten Server ...")
	server_launcher.start_server()
	print("RageSpace: Verbinde mit 127.0.0.1:5000 (max. %d Versuche)." % CONNECT_MAX_ATTEMPTS)
	_start_connect_with_retry()
	_update_hud()


func _exit_tree() -> void:
	# Reihenfolge: erst Netzwerk-Verbindung trennen, dann Server-Prozess
	# beenden (stop_server ist idempotent; _exit_tree laeuft auch bei
	# headless --quit-after, wo kein WM_CLOSE_REQUEST feuern kann).
	if network.is_server_connected():
		network.disconnect_from_server()
	server_launcher.stop_server()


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
## Schiffsanzahl, Tempo/Position des gefolgten Schiffs + Tastenuebersicht.
func _update_hud() -> void:
	var connection_state: String
	if network.is_server_connected():
		connection_state = "verbunden (eigene entity_id=%d)" % own_entity_id
	else:
		connection_state = "NICHT verbunden (ENTER = verbinden/trennen)"
	var lines: PackedStringArray = [
		"RageSpace v0.3.2 - Probeflug",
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
	lines.append("W/S Schub | A/D Seitenschub | R/F hoch/runter | Pfeile Nick/Gier | Q/E Roll")
	info_label.text = "\n".join(lines)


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


func _unhandled_input(event: InputEvent) -> void:
	if event is InputEventKey and event.pressed and not event.echo:
		if event.keycode == KEY_ENTER:
			if network.is_server_connected():
				network.disconnect_from_server()
			else:
				network.connect_to_server()


func _on_connected() -> void:
	# Die renet-Client-ID ist gleichzeitig die serverseitige entity_id
	# (der Server schluesselt Schiffszustaende unter genau dieser ID auf);
	# so findet main.gd das eigene Schiff im Snapshot wieder.
	own_entity_id = network.get_client_id()
	print("RageSpace: verbunden mit dem Server (eigene entity_id=%d)." % own_entity_id)


func _on_disconnected() -> void:
	print("RageSpace: keine Verbindung zum Server.")
	_clear_ships()


func _on_world_snapshot(snapshot: Dictionary) -> void:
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
