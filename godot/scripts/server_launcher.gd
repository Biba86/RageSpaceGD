extends Node
## Startet und beendet den dedizierten RageSpace-Server (ragespace_server)
## automatisch zusammen mit dem Godot-Client (Prompt 3.2, v0.3.1).
##
## Die Server-Binary liegt ausserhalb des Godot-Projektverzeichnisses im
## cargo-Target-Ordner des Workspace-Roots und wird ueber
## ProjectSettings.globalize_path("res://../target/...") in absolute Pfade
## aufgeloest.
##
## Cleanup-Grenze: `stop_server()` laeuft bei normalem Beenden (Fenster-
## Close / `_exit_tree`). Wird Godot jedoch extern getoetet (z. B. SIGKILL
## via `timeout` im Headless-Test), kann dieser Hook nicht laufen: der
## Server ueberlebt dann als Waise und haelt Port 5000 belegt. Abhilfe:
## `pkill -x ragespace_serve` (Linux begrenzt `comm` auf 15 Zeichen,
## `pkill -x ragespace_server` matcht deshalb nie).
##
## Kein `class_name`: vermeidet Aktualisierungen des Global-Class-Caches,
## damit der headless-Test ohne vorgaengigen Re-Import laeuft.

## Pfadkandidaten relativ zum Godot-Projekt-Elternverzeichnis
## (Workspace-Root), in Prioritaetsreihenfolge: Debug-Build zuerst,
## Release-Build als Fallback.
const SERVER_BIN_CANDIDATES: Array[String] = [
	"../target/debug/ragespace_server",
	"../target/release/ragespace_server",
]

## PID des gestarteten Server-Prozesses; -1 = kein bekannter Prozess.
var server_pid: int = -1


## Startet den dedizierten Server unsichtbar im Hintergrund.
## Idempotent: eine bereits laufende Instanz wird nicht doppelt gestartet.
## Returns true, wenn der Server gestartet wurde oder bereits laeuft.
func start_server() -> bool:
	if server_pid != -1 and _process_alive(server_pid):
		print("ServerLauncher: Server laeuft bereits (PID %d)." % server_pid)
		return true
	var bin_path := _resolve_server_binary()
	if bin_path.is_empty():
		push_warning(
			"ServerLauncher: Keine Server-Binary gefunden (target/debug bzw. "
			+ "target/release). Bitte zuerst `cargo build -p ragespace_server` ausfuehren."
		)
		return false
	# open_console=false: kein zusaetzliches Konsolenfenster; der Server
	# erbt die Ausgabe von Godot (Logs bleiben sichtbar).
	var pid := OS.create_process(bin_path, PackedStringArray(), false)
	if pid == 0:
		push_error("ServerLauncher: Server-Prozess konnte nicht gestartet werden.")
		return false
	server_pid = pid
	print("ServerLauncher: Server gestartet (PID %d: %s)." % [pid, bin_path])
	return true


## Beendet den laufenden Server (SIGTERM via OS.kill). Idempotent: ohne
## laufenden Prozess eine No-Op.
func stop_server() -> void:
	if server_pid == -1:
		return
	if _process_alive(server_pid):
		print("ServerLauncher: Beende Server (PID %d)." % server_pid)
		OS.kill(server_pid)
	else:
		print("ServerLauncher: Server (PID %d) war bereits beendet." % server_pid)
	server_pid = -1


func _notification(what: int) -> void:
	# Fenster-Schliessen: Server sauber beenden, bevor der Baum verlaesst
	# wird (Godot quits danach automatisch; _exit_tree bleibt Fallback).
	if what == NOTIFICATION_WM_CLOSE_REQUEST:
		stop_server()


func _exit_tree() -> void:
	stop_server()


## Loest den absoluten Pfad zur Server-Binary auf (erster existierender
## Kandidat). Returns leeren String, wenn keine Kandidatin existiert.
func _resolve_server_binary() -> String:
	for candidate in SERVER_BIN_CANDIDATES:
		var path := _globalize_candidate(candidate)
		if FileAccess.file_exists(path):
			return path
	return ""


func _globalize_candidate(candidate: String) -> String:
	var path := ProjectSettings.globalize_path("res://" + candidate)
	if OS.get_name() == "Windows" and not path.ends_with(".exe"):
		path += ".exe"
	return path


## Prueft, ob eine PID laeuft. Linux: DirAccess.open auf /proc/<pid> (statisch;
## liefert null, wenn das Verzeichnis nicht existiert). Grund nicht
## OS.is_process_running: Das erzeugt auf Unix nach dem Ende eines
## Kindprozesses eine Engine-Fehlermeldung ("does not exist or is not a child")
## statt einfach false zurueckzugeben. Andere Systeme: OS.is_process_running.
func _process_alive(pid: int) -> bool:
	if OS.get_name() == "Linux":
		return DirAccess.open("/proc/%d" % pid) != null
	return OS.is_process_running(pid)
