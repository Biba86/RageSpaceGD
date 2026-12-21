extends Node3D
## Smoke-Test-Skript fuer Schritt 3.1 (v0.3.0): verbindet die drei Signale
## der NetworkNode und prueft, dass World-Snapshots als Dictionary in
## GDScript ankommen. ENTER = Verbindung zum Server (127.0.0.1:5000) toggeln.


@onready var network: NetworkNode = $Network


func _ready() -> void:
	network.connected.connect(_on_connected)
	network.disconnected.connect(_on_disconnected)
	network.world_snapshot_received.connect(_on_world_snapshot)
	print("RageSpace: NetworkNode bereit. ENTER druecken, um 127.0.0.1:5000 zu verbinden.")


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