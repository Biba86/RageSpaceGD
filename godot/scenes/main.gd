extends Node3D
## Client-Einstiegspunkt (Prompt 3.2, v0.3.1): startet beim Spielstart den
## dedizierten Server ueber den ServerLauncher, verbindet sich mit Retry-
## Logik und prueft die NetworkNode-Signale. ENTER = Verbindung zum Server
## (127.0.0.1:5000) toggeln (manuelles Testen aus Schritt 3.1 bleibt).


const CONNECT_INITIAL_DELAY_S: float = 0.25
const CONNECT_RETRY_INTERVAL_S: float = 1.0
const CONNECT_MAX_ATTEMPTS: int = 15

@onready var network: NetworkNode = $Network
## Ungetypt (statisch Node): ServerLauncher hat keinen class_name, daher
## sind start_server()/stop_server() am Basistyp nicht erkennbar.
@onready var server_launcher = $ServerLauncher


func _ready() -> void:
	network.connected.connect(_on_connected)
	network.disconnected.connect(_on_disconnected)
	network.world_snapshot_received.connect(_on_world_snapshot)
	print("RageSpace: Starte dedizierten Server ...")
	server_launcher.start_server()
	print("RageSpace: Verbinde mit 127.0.0.1:5000 (max. %d Versuche)." % CONNECT_MAX_ATTEMPTS)
	_start_connect_with_retry()


func _exit_tree() -> void:
	# Reihenfolge: erst Netzwerk-Verbindung trennen, dann Server-Prozess
	# beenden (stop_server ist idempotent; _exit_tree laeuft auch bei
	# headless --quit-after, wo kein WM_CLOSE_REQUEST feuern kann).
	if network.is_server_connected():
		network.disconnect_from_server()
	server_launcher.stop_server()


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
	print("RageSpace: verbunden mit dem Server.")


func _on_disconnected() -> void:
	print("RageSpace: keine Verbindung zum Server.")


func _on_world_snapshot(snapshot: Dictionary) -> void:
	var ships: Array = snapshot.get("ships", [])
	if ships.is_empty():
		return
	var first: Dictionary = ships[0]
	var pos: Vector3 = first.get("position", Vector3.ZERO)
	var count: int = int(snapshot.get("ship_count", 0))
	print("RageSpace: Snapshot mit %d Schiff(en); erstes Schiff @ (%.1f, %.1f, %.1f)" % [count, pos.x, pos.y, pos.z])
