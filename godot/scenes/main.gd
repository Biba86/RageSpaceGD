extends Node3D
## Client-Einstiegspunkt (Prompt 3.3, v0.3.2; v0.4.2 = Prompt 4.3;
## v0.5.4 = Prompt 5.5 Freelancer-Steuerung; v0.1.5.5 = Prompt 5.6
## Lokalisierung DE/EN; v0.1.6.7 = Prompt 6.6 Uebersichts-Panel;
## v0.1.6.8 = Nacharbeit 6.6: O-Taste als rebinding-faehige Input-Aktion):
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
## Steuerung (v0.5.4, Prompt 5.5 — konfigurierbar via `scripts/controls_config.gd`;
## lokal -> serverseitige Physik, siehe ragespace_shared::physics;
## -Z = Bug, +X = Steuerbord, +Y = oben):
##   W/S                    Schub hoch/runter (Freelancer-Throttle in [-1, 1])
##   A/D                    Seitenschub backbord/steuerbord (thrust.x)
##   R/F                    Auf-/Abwaerts (thrust.y +1/-1)
##   Pfeil hoch/runter      Nick   (rotation.x; + = Nase hoch)
##   Pfeil links/rechts     Gier   (rotation.y; + = Nase backbord)
##   Q/E                    Roll   (rotation.z; + = Roll backbord)
##   X                      Engine-Kill (Throttle sofort 0)
##   Leertaste              Maus-Flug (Twin-Stick) ein/aus
##   Rechte Maustaste       Orbit-Kamera um das eigene Schiff (halten + ziehen)
##   Mausrad                Zoom (beide Kameramodi, immer) bzw. Throttle (Optional)
##   Linksklick             Ziel unter dem Cursor sperren (Raycast; nur im
##                          Tastatur-Modus — im Maus-Flug feuert LMB statt)
##
## Kampf/Fitting (v0.4.2, Prompt 4.3; v0.5.4: Tasten neubelegbar):
##   T                      Naechstgelegenes Ziel sperren (Schiff oder
##                          Asteroid aus dem letzten Snapshot)
##   Y                      Auf das naechstgelegene ANDERE Ziel wechseln
##   G / LMB                Waffen feuern (Salve; serverautoritativ,
##                          Quittung per combat_result_received-Signal)
##   B / M                  Bergbau ein/aus (Ziel muss ein Asteroid sein)
##   I / Tab                Fitting-Fenster ein/aus (Drag-and-drop)
##   F1                     Steuerungs-Menü (Belegung + Optionen)
##   O                      Uebersichts-Panel ein/aus (Prompt 6.6)
##   ESC                    Fitting-Fenster / Steuerungs-Menü / Overview zu
##   ENTER                  Verbindung toggeln (im Fitting-Fenster: zu)
##
## Joystick (Twin-Stick, Deadzone konfigurierbar): linker Stick = Schub +
## Roll, rechter Stick = Nick + Gier. Alle Tasten/Maus-/Joystick-Bindungen
## sind im Steuerungs-Menü neubelegbar und werden in `user://controls.cfg`
## persistiert.
##
## Lokalisierung (v0.1.5.5, Prompt 5.6): Alle SICHTBAREN UI-Texte (HUD,
## Fitting-Fenster, Steuerungs-Menue) stammen aus `scripts/locales.gd`
## (assets_data/locales/{de,en}.json + Mod-Overlays); die Sprache kommt
## aus der Option `language` in `user://controls.cfg`. Die `print()`-/
## push_warning-Diagnostik bleibt bewusst Deutsch (Entwickler-Konsole,
## keine UI) — analog bleiben auch Server-Meldungen/-Logs Deutsch (das
## Wire-Protokoll traegt keine Lokalisierungscodes, ROADMAP Prompt 5.6).

## Platzhalter-Schiff, das pro `entity_id` im Snapshot instanziiert wird.
const SHIP_SCENE: PackedScene = preload("res://scenes/ship.tscn")
## v0.1.6.4 (Prompt 6.1b): Sky-Renderer — projiziert die Katalog-SpaceObjects
## (Stern/Planeten/Monde) als Himmels-Proxye vor die Kamera.
const CELESTIAL_RENDERER_SCRIPT: GDScript = preload("res://scripts/celestial_renderer.gd")
## v0.1.6.5 (Prompt 6.1c): Struktur-Renderer - prozedurale PBR-
## Platzhalter fuer Stationen/Sprungtore/Bojen + MultiMeshInstance3D-
## Asteroidenguertel an den Katalog-Positionen.
const SPACE_STRUCTURE_RENDERER_SCRIPT: GDScript = preload("res://scripts/space_structure_renderer.gd")
## v0.1.6.7 (Prompt 6.6): Uebersichts-Panel + 3D-Ziel-Brackets.
const OVERVIEW_PANEL_SCRIPT: GDScript = preload("res://scripts/overview_panel.gd")
const SPACE_BRACKETS_SCRIPT: GDScript = preload("res://scripts/space_brackets.gd")
## v0.1.6.25 (Roadmap 6.7): Tactical-Radar — Entfernungsringe + Zielvektoren
## fuer die Bracket-Ziele des Uebersichts-Panels (Muster: space_brackets.gd).
const TACTICAL_OVERLAY_SCRIPT: GDScript = preload("res://scripts/tactical_overlay.gd")
## v0.1.6.12 (Prompt 6.7): Cockpit-HUD-Kern; v0.1.6.13 (Prompt 6.13):
## Vektor-Konsole res://assets/ui/hud_console.svg statt ui2.png, Sensors-
## Panel + Selbst-Test in eigenen Dateien (cockpit_sensors/selftest.gd).
const COCKPIT_HUD_SCRIPT: GDScript = preload("res://scripts/cockpit_hud.gd")
## v0.1.6.28 (Roadmap 6.8c): Warp-FX (Kamera-FOV-Kick + Speedlines + Tunnel-
## Vignette) und Warp-HUD (Phasen/Tempo/Distanz/Fortschritt, Top-Center).
## Muster wie tactical_overlay.gd (6.7); Datenquelle warp_telemetry_received.
const WARP_FX_SCRIPT: GDScript = preload("res://scripts/warp_fx.gd")
const WARP_HUD_SCRIPT: GDScript = preload("res://scripts/warp_hud.gd")
## v0.1.6.39 (Roadmap 6.8l): Referenz-Tempo fuer die Warp-Streak-Intensitaet
## — das Cruise-Tempo des Default-WarpProfils (3 AU/s, `warp_speed_au_s` in
## crates/ragespace_server/src/warp_runtime/cost.rs) in m/s (3 * AU_M mit
## AU_M = 149597870700.0). Cruising => Intensitaet ~1.
const WARP_STREAK_REF_MPS: float = 448793612100.0
## v0.1.6.31: Permanenter RMB-Regression-Selftest fuer das Zeilen-
## Kontextmenue (Env RAGESPACE_RMB_SELFTEST=1; siehe overview_rmb_selftest.gd).
const OVERVIEW_RMB_SELFTEST_SCRIPT: GDScript = preload("res://scripts/overview_rmb_selftest.gd")

const CONNECT_INITIAL_DELAY_S: float = 0.25
const CONNECT_RETRY_INTERVAL_S: float = 1.0
const CONNECT_MAX_ATTEMPTS: int = 15

## Snapshot-Logs drosseln: 30 Snapshots/s -> 1 Log-Zeile/s.
const SNAPSHOT_LOG_INTERVAL: int = 30

## Nachlauf-Glaettung der Verfolgekamera (1/s), frame-ratenunabhaengig.
const CAMERA_POSITION_RATE: float = 6.0
const CAMERA_ROTATION_RATE: float = 5.0

## Versatz der Verfolgekamera im lokalen Schiffsraum: hinter (+Z) und
## ueber (+Y) dem Bug, mit der Schiffsausrichtung ausgerichtet. Nur die
## RICHTUNG zaehlt — der Abstand skaliert mit `_orbit_distance`, damit
## beide Kameramodi dieselbe (Mausrad-)Distanz nutzen.
const CAMERA_OFFSET: Vector3 = Vector3(0, 3.5, 12)

## v0.5.3 (Prompt 5.4): Repo-Mods-Ordner relativ zum Godot-Projekt
## (res:// == godot/, also eine Ebene ueber dem Projektverzeichnis).
const MODS_DIR: String = "../mods"

## v0.5.4 (Prompt 5.5): konfigurierbare Steuerung (Freelancer-Stil).
## Statischer Logik-Singleton (kein Autoload, kein class_name) — siehe
## scripts/controls_config.gd; Bindungen/Optionen werden aus
## user://controls.cfg geladen und im Steuerungs-Menü (F1) editiert.
const CONTROLS := preload("res://scripts/controls_config.gd")

## v0.1.5.5 (Prompt 5.6): Lokalisierung — sichtbare UI-Texte aus den
## JSON-Tabellen (assets_data/locales/{de,en}.json + Mod-Overlays);
## Sprache = Option `language` aus user://controls.cfg.
const LOCALES := preload("res://scripts/locales.gd")

## Freelancer-Throttle: W/S/Joystick rampen `_throttle` in [-1, 1]
## (Einheiten pro Sekunde); X = Engine-Kill setzt sie sofort auf 0.
## v0.1.6.47 (Roadmap 6.8s): Ohne Schub-Eingabe (beide Tasten los /
## Stick in der Deadzone) faellt `_throttle` auf 0 zurueck — der
## Server-Bremse-Zustand (Schub == 0, `physics::BRAKE_STOP_SECONDS`)
## stoppt das Schiff dann aktiv. Ausnahme: Mausrad-Modus
## (`wheel_controls_throttle`) setzt den Schub absolut — Bewahren dort
## gewollt (siehe `_physics_frame`).
const THROTTLE_RATE: float = 0.7

## Mausrad: Zoom-Staerke (m pro Kerbe, beide Kameramodi) bzw.
## Throttle-Schritt (Optional, wenn `wheel_controls_throttle` aktiv ist).
const WHEEL_ZOOM_STEP: float = 2.0
const WHEEL_THROTTLE_STEP: float = 0.1

## Orbit-Kamera (rechter Mausbutton halten): Drehgeschwindigkeit pro
## Pixel Mauszeiger-Bewegung und erlaubter Distanzbereich (m). Die
## Distanz teilt sich die Orbit-Kamera mit der Verfolgekamera (siehe
## `_orbit_distance`): das Mausrad zoomt in BEIDEN Kameramodi.
const ORBIT_ROTATE_SPEED: float = 0.005
const ORBIT_MIN_DIST: float = 6.0
const ORBIT_MAX_DIST: float = 45.0

## Maus-Flug: volle Reticle-Auslenkung (Offset 1.0) * Empfindlichkeit *
## diesem Scale ergibt Rotations-Input 1.0.
const MOUSE_STEER_SCALE: float = 4.0

## Raycast-Pick-Radien (m) fuer das Klick-Targeting.
const SHIP_PICK_RADIUS: float = 4.5
const WRECK_PICK_RADIUS: float = 3.0

## Asteroiden-Sichtgroesse (m): deterministisch aus der entity_id abge-
## leitet (der Snapshot traegt keinen Radius — reine Kosmetik).
const ASTEROID_MIN_RADIUS: float = 3.0
const ASTEROID_MAX_RADIUS: float = 11.0

@onready var network: NetworkNode = $Network
## Ungetypt (statisch Node): ServerLauncher hat keinen class_name, daher
## sind start_server()/stop_server() am Basistyp nicht erkennbar.
@onready var server_launcher = $ServerLauncher
@onready var camera: Camera3D = $Camera
@onready var ships_root: Node3D = $Ships
## v0.1.6.39 (Roadmap 6.8l): Starfield-Schale aus main.tscn. Ungetypt:
## starfield.gd hat keinen class_name, follow_absolute_position() ist am
## Basistyp MultiMeshInstance3D nicht statisch erkennbar (dynamische
## Aufloesung zur Laufzeit — Muster wie fitting_window/server_launcher).
@onready var starfield = $Starfield
@onready var info_label: Label = $Hud/InfoLabel
## v0.4.2 (Prompt 4.3): Kampf-HUD — Statusbalken fuer die drei
## Kampfschichten des eigenen Schiffs (Schild/Panzerung/Rumpf).
@onready var shield_label: Label = $Hud/StatusPanel/ShieldLabel
@onready var shield_bar: ProgressBar = $Hud/StatusPanel/ShieldBar
@onready var armor_label: Label = $Hud/StatusPanel/ArmorLabel
@onready var armor_bar: ProgressBar = $Hud/StatusPanel/ArmorBar
@onready var hull_label: Label = $Hud/StatusPanel/HullLabel
@onready var hull_bar: ProgressBar = $Hud/StatusPanel/HullBar
## v0.4.2 (Prompt 4.3): Drag-and-drop-Fitting-Fenster (unsichtbar bis I/Tab).
## Ungetypt: fitting_window.gd hat keinen class_name.
@onready var fitting_window = $Hud/FittingWindow

## v0.5.4 (Prompt 5.5): Asteroiden-/Wrack-Visuals, Bergbau-Strahl,
## Ziel-Overlay und Steuerungs-Menü. Alle ungetypt (keine class_names).
@onready var asteroids_root: Node3D = $Asteroids
@onready var wrecks_root: Node3D = $Wrecks
@onready var mining_beam = $MiningBeam
@onready var aim_overlay = $Hud/AimOverlay
@onready var controls_menu = $Hud/ControlsMenu
## v0.1.6.4 (Prompt 6.1b): Sky-Renderer-Instanz (wird in _ready erzeugt).
var celestial_renderer = null
## v0.1.6.5 (Prompt 6.1c): Struktur-Renderer-Instanz (wird in _ready erzeugt).
var space_structure_renderer = null
## v0.1.6.7 (Prompt 6.6): Uebersichts-Panel (non-modal) + 3D-Ziel-Brackets.
var overview_panel = null
var space_brackets = null
## v0.1.6.25: Tactical-Radar-Overlay (vor den Brackets eingehaengt, Default AN).
var tactical_overlay = null
# v0.1.6.12 (Prompt 6.7): Cockpit-HUD-Instanz (CanvasLayer unter $Hud).
var cockpit_hud = null
## v0.1.6.28 (Roadmap 6.8c): Warp-FX (Node, mit Kamera verdrahtet) und
## Warp-HUD (Control unter $Hud). Alle ungetypt (keine class_names).
var warp_fx = null
var warp_hud = null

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

## v0.1.6.6 (Prompt 6.4a): aktuelle objekt-abgeleitete Grid-Zuordnung
## aus dem Snapshot (AOI-Basis des serverseitigen Filters; "deepspace"
## = kein Anker-Objekt in Reichweite). Leer = Snapshot fehlt/Trennung.
var _current_grid_id: String = ""

## v0.4.2: Snapshot-Eintrag des eigenen Schiffs (HP-Kaskade fuer die
## Statusbalken); leer = noch kein eigener Schiffseintrag gesehen.
var _own_hp: Dictionary = {}

## v0.4.2: lokales Bergbau-Flag (B-Taste toggelt; die Autoritaet hat der
## Server — das Flag dient nur der Tasten-Logik).
var _mining_active: bool = false

## v0.1.5.6 (Prompt 5.7): gewünschter Cruise-Haltezustand (Shift+W). Der
## Server ist Autorität über die Lade-/Aktiv-/Entlade-Phasen; das Flag
## dient nur der Flankenerkennung, damit pro Haltevorgang genau einmal
## ToggleCruise gesendet wird (siehe _sync_cruise_input).
var _cruise_wanted: bool = false

## v0.4.2: letzte Kampf-Rueckmeldung fuer das HUD (Text + Ablaufzeit in
## ms seit Start, damit die Zeile nach kurzer Zeit wieder verschwindet).
var _combat_status: String = ""
var _combat_status_until_ms: int = 0

## v0.1.6.28 (Roadmap 6.8c): letzte Warp-Rueckmeldung fuer das HUD (Text +
## Ablaufzeit in ms), 4 s sichtbar wie die Kampf-Zeile (Quote/Absturz).
var _warp_status: String = ""
var _warp_status_until_ms: int = 0

## v0.4.2: Headless-Smoke-Test der UI (Env RAGESPACE_UI_SMOKE=1): oeffnet
## automatisch das Fitting-Fenster, weist Module zu, sendet, sperrt ein
## Ziel und feuert — jeder Schritt wird als "[UI-SMOKE]" geloggt.
var _ui_smoke: bool = false

## v0.5.4 (Prompt 5.5): entity_id -> Asteroiden-/Wrack-Knoten (determi-
## nistische Kosmetik-Visuals aus dem Snapshot).
var asteroids: Dictionary = {}
var wrecks: Dictionary = {}

## v0.5.4: Freelancer-Throttle in [-1, 1] (W/S/Joystick rampen, X = 0).
## v0.1.6.47 (6.8s): Ohne Schub-Eingabe => 0 (Server-Bremse-Zustand).
var _throttle: float = 0.0

## v0.5.4: Maus-Flug (Twin-Stick) aktiv? Dann steuert die Maus ueber das
## Reticle (capturet), LMB feuert; sonst Tastatur + Klick-Targeting.
var _mouse_flight_active: bool = false
## Virtuelles Maus-Reticle in Viewport-Koordinaten (Maus-Flug).
var _aim_reticle: Vector2 = Vector2.ZERO

## v0.5.4: Orbit-Kamera (rechter Mausbutton halten + ziehen) um das
## gefolgte Schiff; Yaw/Pitch/Distanz in Kugelkoordinaten.
## `_orbit_distance` ist die GEMEINSAME Kameradistanz beider Modi
## (Chase + Orbit) — per Mausrad in [ORBIT_MIN_DIST, ORBIT_MAX_DIST].
var _orbiting: bool = false
var _orbit_yaw: float = 0.0
var _orbit_pitch: float = 0.25
var _orbit_distance: float = 14.0


func _ready() -> void:
	# v0.5.3 (Prompt 5.4): Mod-Packs vor allem anderen nachladen. Die
	# Daten-Kataloge (Rust: Server + Bridge) lesen mods/ unabhaengig davon.
	_load_mod_packs()
	# v0.5.4 (Prompt 5.5): Steuerungs-Bindungen in die InputMap ueber-
	# nehmen (aus user://controls.cfg oder Freelancer-Defaults) — muss
	# vor dem ersten _process-/Input-Poll laufen.
	CONTROLS.ensure_loaded()
	# v0.1.5.5 (Prompt 5.6): Sprache aus der Controls-Konfig holen und
	# Locale-Basis + Mod-Overlays sicherstellen. `get_option` faellt auf
	# DEFAULT_OPTIONS ("de") zurueck; die Mod-Liste liefert die Bridge
	# (dieselbe validierte Rust-Quelle wie der Server). Laeuft NACH den
	# Kind-_ready()s (die koennen t() bereits lazy ausgeloest haben) —
	# ensure_loaded ist idempotent und zieht die Overlays hier nach.
	LOCALES.set_language(str(CONTROLS.get_option("language")))
	LOCALES.ensure_loaded(network.get_loaded_mods())
	network.connected.connect(_on_connected)
	network.disconnected.connect(_on_disconnected)
	network.world_snapshot_received.connect(_on_world_snapshot)
	# v0.4.2 (Prompt 4.3): Serverantworten auf Fitting-/Kampfbefehle.
	network.fitting_result_received.connect(_on_fitting_result)
	network.combat_result_received.connect(_on_combat_result)
	# v0.1.6.28 (Roadmap 6.8c): Server-Quittung auf Warp-/Align-Befehle +
	# laufende Warp-Telemetrie (Phase/Tempo/Distanz/Fortschritt, ~5 Hz).
	network.warp_result_received.connect(_on_warp_result)
	network.warp_telemetry_received.connect(_on_warp_telemetry)
	# Fitting-Fenster an das Netzwerk knueten (Katalog/Slot-Anzahlen/
	# send_fitting); "Anwenden" sendet direkt ueber die Bridge.
	fitting_window.setup(network)
	# v0.1.6.4 (Prompt 6.1b): Sky-Renderer erzeuge und mit Netzwerk +
	# Weltumgebung verdrahten. v0.1.6.46 (Roadmap 6.8r): keine Kamera-
	# Verdrahtung mehr — der Renderer platziert die massstabsgetreuen
	# Koerper jetzt beobachter-relativ (Snapshot-`origin_m`, siehe
	# Snapshot-Handler unten); die Kamera-Heftung der 6.1b-Sky-Proxye
	# ist damit bewusst abgeschaltet.
	celestial_renderer = CELESTIAL_RENDERER_SCRIPT.new()
	add_child(celestial_renderer)
	celestial_renderer.setup(network, $SpaceEnvironment)
	# v0.1.6.5 (Prompt 6.1c): Struktur-Renderer (prozedurale PBR-
	# Platzhalter + MultiMesh-Guertel) erzeugen, einhaengen und
	# verdrahten (add_child VOR jeder Positionssetzung).
	space_structure_renderer = SPACE_STRUCTURE_RENDERER_SCRIPT.new()
	add_child(space_structure_renderer)
	space_structure_renderer.setup(network, $SpaceEnvironment)
	# v0.1.6.7 (Prompt 6.6): Uebersichts-Panel (NON-MODAL) + 3D-Ziel-
	# Brackets erzeugen und UNTERS Hud-CanvasLayer haengen (wie AimOverlay —
	# Full-Rect-Anker gelten dann fuer den Viewport) und verdrahten.
	overview_panel = OVERVIEW_PANEL_SCRIPT.new()
	$Hud.add_child(overview_panel)
	overview_panel.setup(network)
	overview_panel.visible = false
	# v0.1.6.47 (Roadmap 6.8s): Warp-Ziel der Uebersicht an das zentrierte
	# Warp-HUD reichen (Zeile "Warp zu: <Name>").
	overview_panel.warp_requested.connect(_on_warp_requested)
	# v0.1.6.25 (Roadmap 6.7): Tactical-Radar-Overlay — bewusst VOR den
	# Brackets eingehaengt, damit die Ringe unter den Klammern liegen;
	# Default AN (Toggle per "N"-Aktion hud_tactical, rebindingfaehig).
	tactical_overlay = TACTICAL_OVERLAY_SCRIPT.new()
	$Hud.add_child(tactical_overlay)
	tactical_overlay.setup(overview_panel, camera)
	tactical_overlay.visible = true
	space_brackets = SPACE_BRACKETS_SCRIPT.new()
	$Hud.add_child(space_brackets)
	space_brackets.setup(overview_panel, camera)
	# v0.1.6.12 (Prompt 6.7): Cockpit-HUD (CanvasLayer) UNTERS Hud-
	# CanvasLayer haengen; wird pro Snapshot gespeist (feed_snapshot).
	cockpit_hud = COCKPIT_HUD_SCRIPT.new()
	cockpit_hud.name = "HudCanvas"
	$Hud.add_child(cockpit_hud)
	# v0.1.6.28 (Roadmap 6.8c): Warp-FX (Node; add_child VOR setup, weil
	# _build_fx den Vignette-CanvasLayer als eigenes Kind haengt) + Warp-HUD
	# (Control UNTERS Hud-CanvasLayer wie tactical_overlay, per Telemetrie
	# gespeist, kein setup() noetig).
	warp_fx = WARP_FX_SCRIPT.new()
	add_child(warp_fx)
	warp_fx.setup(camera)
	warp_hud = WARP_HUD_SCRIPT.new()
	$Hud.add_child(warp_hud)
	# v0.4.2: Headless-Smoke-Test (nur mit RAGESPACE_UI_SMOKE=1).
	_ui_smoke = OS.get_environment("RAGESPACE_UI_SMOKE") != ""
	print("RageSpace: Starte dedizierten Server ...")
	server_launcher.start_server()
	print("RageSpace: Verbinde mit 127.0.0.1:5000 (max. %d Versuche)." % CONNECT_MAX_ATTEMPTS)
	_start_connect_with_retry()
	_update_hud()
	if _ui_smoke:
		_run_ui_smoke_test()
	# v0.1.6.31: Permanenter RMB-Regression-Selftest fuer das Zeilen-
	# Kontextmenue (Env RAGESPACE_RMB_SELFTEST=1). Logik lebt in
	# scripts/overview_rmb_selftest.gd — main.gd liegt weit ueber dem
	# 450-Z.-Limit, daher hier bewusst nur Glue (Muster wie _ui_smoke).
	if OS.get_environment("RAGESPACE_RMB_SELFTEST") != "":
		var rmb_selftest = OVERVIEW_RMB_SELFTEST_SCRIPT.new()
		add_child(rmb_selftest)
		rmb_selftest.run(self, overview_panel)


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
	_handle_gameplay_actions()
	_send_flight_input_if_connected(delta)
	_update_orbit_state()
	if _orbiting:
		_update_orbit_camera()
	else:
		_update_chase_camera(delta)
	_update_mining_beam()
	_update_aim_overlay()
	_update_hud()
	_update_celestial_bodies()
	_update_space_structures()


## v0.5.4 (Prompt 5.5): verarbeitete Einmal-Aktionen aus der
## konfigurierbaren Belegung (Steuerungs-Menü, F1). Laeuft pro Frame;
## solange ein modales Fenster offen ist, wird nichts verarbeitet.
func _handle_gameplay_actions() -> void:
	# F1 toggelt das Steuerungs-Menü (ueberall, auch aus dem Fitting).
	if CONTROLS.is_action_just_pressed("open_controls_menu"):
		if controls_menu.visible:
			controls_menu.close_menu()
		elif not fitting_window.visible:
			_set_mouse_flight(false)
			controls_menu.open_menu()
		return
	# v0.1.5.6 (Prompt 5.7): Cruise-Haltezustand spiegeln — bewusst VOR den
	# Modal-Guards, damit ein verpasstes Loslassen Cruise nicht hängen lässt.
	_sync_cruise_input()
	if controls_menu.visible:
		return
	if CONTROLS.is_action_just_pressed("toggle_fitting"):
		_toggle_fitting_window()
	if fitting_window.visible:
		return
	# v0.1.6.25 (T2.2): "N" toggelt das Tactical-Radar-Overlay (Distanzringe
	# + Zielvektoren); Polling wie die übrigen Aktionen — erst nach den
	# Modal-Guards, damit ein offenes Fenster die Eingabe nicht frisst.
	if CONTROLS.is_action_just_pressed("hud_tactical"):
		tactical_overlay.visible = not tactical_overlay.visible
	# v0.1.6.8 (Nacharbeit zu Prompt 6.6): "O" toggelt das Uebersichts-Panel
	# als echte, rebinding-faehige Input-Aktion (Polling-Muster wie
	# toggle_fitting). Die Guards oben haben Steuerungs-Menue und
	# Fitting-Fenster bereits ausgefiltert; beim Oeffnen wird der Maus-Flug
	# beendet (wie beim Oeffnen des Steuerungs-Menues).
	if CONTROLS.is_action_just_pressed("overview"):
		if overview_panel.visible:
			overview_panel.close_window()
		else:
			_set_mouse_flight(false)
			overview_panel.open_window()
	# v0.1.6.28 (Roadmap 6.8c): Ctrl+Space ist der cancel_warp-Akkord. Godot
	# matcht Aktionen non-exact, daher feuerte Ctrl+Space ZUSAETZLICH die
	# schlichte Space-Bindung hier. Bei gehaltenem Ctrl also ueberspringen.
	if CONTROLS.is_action_just_pressed("toggle_mouse_flight") and not Input.is_key_pressed(KEY_CTRL):
		_set_mouse_flight(not _mouse_flight_active)
	if CONTROLS.is_action_just_pressed("target_nearest"):
		_lock_nearest_target(-1)
	if CONTROLS.is_action_just_pressed("target_next"):
		_lock_nearest_target(network.get_locked_target())
	if CONTROLS.is_action_just_pressed("toggle_mining"):
		_toggle_mining()
	if CONTROLS.is_action_just_pressed("engine_kill"):
		_throttle = 0.0
	if CONTROLS.is_action_just_pressed("fire"):
		if network.fire_weapons():
			print("RageSpace: Feuerbefehl gesendet (Salve).")
		else:
			push_warning("RageSpace: Feuerbefehl nicht gesendet (keine Verbindung?).")
	# v0.1.6.28 (Roadmap 6.8c): laufenden Timed-Warp abbrechen (Ctrl+Space).
	# Expliziter Ctrl-Check: non-exact Matching wuerde reines Space sonst
	# ebenfalls als Akkord werten. Der Server ist idempotent (kein laufender
	# Warp = No-op); der Abbruch endet mit Idle-Telemetrie (FX/HUD aus).
	if CONTROLS.is_action_just_pressed("cancel_warp") and Input.is_key_pressed(KEY_CTRL):
		overview_panel._request_cancel_warp()


## v0.1.5.6 (Prompt 5.7): Cruise-Engine ist eine Halte-Aktion (Shift+W):
## Halten = ToggleCruise(true) (Ladeverzögerung, dann Schub-Boost),
## Loslassen = ToggleCruise(false) (Entladeverzögerung). Autorität für die
## Phasen (0 = aus, 1 = lädt auf, 2 = aktiv, 3 = entlädt) hat der Server;
## der Client bekommt die Phase im Snapshot zurück (`cruise_state`,
## HUD-Zeile + Engine-FX in ship.gd). Bewusst Zustands-Spiegelung statt
## Flanken-Event: `is_action_pressed` korrigiert auch dann, wenn ein
## modales Fenster dazwischengekommen ist.
func _sync_cruise_input() -> void:
	var cruise_held := CONTROLS.is_action_pressed("cruise")
	if cruise_held == _cruise_wanted:
		return
	_cruise_wanted = cruise_held
	if not network.is_server_connected():
		return
	if network.toggle_cruise(cruise_held):
		print("RageSpace: Cruise %s." % ["eingeleitet (Shift+W halten)" if cruise_held else "ausgeschaltet"])
	else:
		push_warning("RageSpace: Cruise-Befehl nicht gesendet (keine Verbindung?).")


## Leitet den 6-DOF-Input pro Frame an den Server weiter. Der Server
## legt ihn in einen Einzel-Slot pro Client ("letzter Wert gewinnt",
## siehe net.rs) und wendet ihn genau einmal pro Tick an — jedes Frame
## senden ist daher korrekt und deckt Tastentaps zwischen zwei Ticks
## lueckenlos ab. Bleibt das Senden aus (modales Fenster offen),
## entfernt der Server den Slot pro Tick und wendet dann von selbst
## Null-Input an (das Schiff gleitet aus) — genau das gewollte Modell
## fuer das Steuerungs-Menü: kein veralteter Schub aus dem Spiel.
func _send_flight_input_if_connected(delta: float) -> void:
	# v0.4.2/v0.5.4: solange ein modales Fenster offen ist, wird kein
	# Flug-Input gesendet (Fitting/Steuerung soll nicht ins Schiff
	# laufen); der Server applied in diesem Fall automatisch Null-Input.
	if fitting_window.visible or controls_menu.visible:
		return
	if not network.is_server_connected():
		return
	var thrust := Vector3.ZERO
	var rotation_input := Vector3.ZERO

	# --- Schub (Freelancer-Throttle; lokal: -Z vorwaerts). ---
	# W/S rampen `_throttle` in [-1, 1]; der linke Joystick-Stick setzt
	# den Vorschub waehrend des Ausschlags direkt analog (Twin-Stick)
	# und schreibt den Wert fuer diesen Frame zurueck.
	# v0.1.6.47 (Roadmap 6.8s): Ohne jede Schub-Eingabe (beide Tasten
	# los, Stick in der Deadzone — `get_axis_strength` wendet die
	# Deadzone bereits an) => `_throttle = 0` — der Server-Bremse-
	# Zustand (Schub == 0, `physics::BRAKE_STOP_SECONDS`) stoppt das
	# Schiff dann aktiv statt es treiben zu lassen. Ausnahme: der
	# Mausrad-Modus (`wheel_controls_throttle`) setzt den Schub absolut
	# ueber das Mausrad — dessen Erhalten ist dort gewollt.
	var thrust_input := false
	if CONTROLS.is_action_pressed("throttle_up"):
		_throttle = minf(_throttle + THROTTLE_RATE * delta, 1.0)
		thrust_input = true
	if CONTROLS.is_action_pressed("throttle_down"):
		_throttle = maxf(_throttle - THROTTLE_RATE * delta, -1.0)
		thrust_input = true
	var joy_throttle := CONTROLS.get_axis_strength("joy_throttle")
	if abs(joy_throttle) > 0.0:
		_throttle = clampf(joy_throttle, -1.0, 1.0)
		thrust_input = true
	if not thrust_input and not bool(CONTROLS.get_option("wheel_controls_throttle")):
		_throttle = 0.0
	thrust.z -= _throttle

	# --- Seitenschub/Hoehe (digital; +X steuerbord, +Y oben). ---
	if CONTROLS.is_action_pressed("strafe_left"):
		thrust.x -= 1.0
	if CONTROLS.is_action_pressed("strafe_right"):
		thrust.x += 1.0
	if CONTROLS.is_action_pressed("strafe_up"):
		thrust.y += 1.0
	if CONTROLS.is_action_pressed("strafe_down"):
		thrust.y -= 1.0

	# --- Nick/Gier/Roll (Vorzeichen gem. ragespace_shared::physics:
	# positives Gier dreht die Nase backbord, positives Roll rollt
	# backbord). Im Maus-Flug steuert das Reticle Nick/Gier. ---
	if _mouse_flight_active:
		rotation_input += _mouse_steering()
	else:
		if CONTROLS.is_action_pressed("pitch_up"):
			rotation_input.x += 1.0
		if CONTROLS.is_action_pressed("pitch_down"):
			rotation_input.x -= 1.0
		if CONTROLS.is_action_pressed("yaw_left"):
			rotation_input.y += 1.0
		if CONTROLS.is_action_pressed("yaw_right"):
			rotation_input.y -= 1.0
	if CONTROLS.is_action_pressed("roll_left"):
		rotation_input.z += 1.0
	if CONTROLS.is_action_pressed("roll_right"):
		rotation_input.z -= 1.0
	# Twin-Stick (Deadzone via CONTROLS-Konfig): linker Stick X = Roll,
	# rechter Stick = Nick/Gier — additiv, auch im Maus-Flug.
	rotation_input.z += CONTROLS.get_axis_strength("joy_roll")
	rotation_input.x += CONTROLS.get_axis_strength("joy_pitch")
	rotation_input.y += CONTROLS.get_axis_strength("joy_yaw")

	# Serverseitig wird nicht begrenzt: hier auf [-1, 1] klemmen,
	# damit Maus + Joystick + Tastatur sich nicht unkontrolluell
	# uebersteuern.
	thrust = thrust.clamp(Vector3(-1.0, -1.0, -1.0), Vector3(1.0, 1.0, 1.0))
	rotation_input = rotation_input.clamp(Vector3(-1.0, -1.0, -1.0), Vector3(1.0, 1.0, 1.0))
	network.send_flight_input(thrust, rotation_input)


# ---------------------------------------------------------------------------
# v0.5.4 (Prompt 5.5): Freelancer-Steuerung — Maus-Flug (Twin-Stick),
# Orbit-Kamera, Bergbau-Strahl und Ziel-Overlay.
# ---------------------------------------------------------------------------

## Maus-Flug-Steuervektor: Offset des virtuellen Reticles zum
## Viewport-Zentrum -> Nick/Gier-Input. Volle Auslenkung (Offset 1.0) *
## Empfindlichkeit * MOUSE_STEER_SCALE ergibt Rotation 1.0; innerhalb der
## Maus-Deadzone (Option `mouse_deadzone`) wird nicht gesteuert.
func _mouse_steering() -> Vector3:
	var viewport_size := get_viewport().get_visible_rect().size
	var center := viewport_size * 0.5
	if center.x <= 0.0 or center.y <= 0.0:
		return Vector3.ZERO
	var offset := (_aim_reticle - center) / center # [-1, 1] pro Achse
	if offset.length() < float(CONTROLS.get_option("mouse_deadzone")):
		return Vector3.ZERO
	var sensitivity := float(CONTROLS.get_option("mouse_sensitivity")) * MOUSE_STEER_SCALE
	# Maus oben (offset.y < 0) -> Nase hoch (rotation.x +); `invert_y` dreht.
	var invert := -1.0 if bool(CONTROLS.get_option("invert_y")) else 1.0
	return Vector3(-offset.y * sensitivity * invert, -offset.x * sensitivity, 0.0)


## Maus-Flug (Twin-Stick) ein/aus. Aktiv => die Maus wird capturet
## (MOUSE_MODE_CAPTURED) und steuert ueber das Reticle, LMB feuert.
## Inaktiv => Tastatur-/Pfeil-Steuerung, LMB pickt Ziele per Raycast.
## Modale Fenster (Fitting/Steuerung) rufen das ebenfalls auf.
func _set_mouse_flight(active: bool) -> void:
	if active == _mouse_flight_active:
		return
	_mouse_flight_active = active
	if active:
		_aim_reticle = get_viewport().get_mouse_position()
		Input.mouse_mode = Input.MOUSE_MODE_CAPTURED
		print("RageSpace: Maus-Flug AKTIV (Leertaste = aus, LMB = Feuer).")
	else:
		Input.mouse_mode = Input.MOUSE_MODE_VISIBLE
		print("RageSpace: Maus-Flug AUS (Tastatur-Steuerung).")


## Verschiebt das (virtuelle) Maus-Reticle waehrend des Maus-Flugs;
## begrenzt auf den Viewport mit Randabstand (Margin).
func _update_aim_reticle(relative: Vector2) -> void:
	var viewport_size := get_viewport().get_visible_rect().size
	var margin := 30.0
	_aim_reticle.x = clampf(_aim_reticle.x + relative.x, margin, maxf(margin, viewport_size.x - margin))
	_aim_reticle.y = clampf(_aim_reticle.y + relative.y, margin, maxf(margin, viewport_size.y - margin))


## Orbit-Kamera-Modus verwalten: RMB halten = Orbit um das gefolgte
## Schiff; loslassen = zurueck zur (gegaetteten) Verfolgekamera.
## v0.1.6.30 (Bugfix): Zeiger ueber dem Uebersichts-Panel (oder dessen
## Kontextmenue offen) sperrt das Orbit. WHY: der Input-Singleton setzt den
## Aktions-Zustand UNABHAENGIG von der GUI-Acceptance — Control::accept_event
## wirkt nur auf das GUI-Flag (Input::_parse_input_event_impl), die Poll-
## Abfrage hierueber sieht die RMB einer Zeile trotzdem und _start_orbit
## schwenkte die Kamera weg, statt das Kontextmenue der Zeile zu bedienen.
func _update_orbit_state() -> void:
	var ui_busy := _pointer_over_overview_panel() or _overview_menu_open()
	var want_orbit := (not ui_busy) and CONTROLS.is_action_pressed("orbit_camera") and followed_ship != null
	if want_orbit and not _orbiting:
		_start_orbit()
	elif not want_orbit:
		_orbiting = false


## v0.1.6.30: Zeiger liegt auf der Uebersichts-Panel-Box — gleiches Gate wie
## der Mausrad-Handler in _input (window_rect().has_point): dann gehoert die
## RMB dem Panel, nicht der Orbit-Kamera.
func _pointer_over_overview_panel() -> bool:
	if overview_panel == null or not overview_panel.visible:
		return false
	return overview_panel.window_rect().has_point(get_viewport().get_mouse_position())


## v0.1.6.30: Das Zeilen-Kontextmenue ist offen — RMB gehoert dann dem Menue
## (das Menue kann ausserhalb der Panel-Box liegen, z. B. am unteren Rand).
func _overview_menu_open() -> bool:
	return overview_panel != null and overview_panel.is_context_menu_open()


## Initialisiert Yaw/Pitch/Distanz aus der aktuellen Kameraposition
## relativ zum Schiff — sanfter Übergang von der Verfolgekamera.
func _start_orbit() -> void:
	_orbiting = true
	if followed_ship == null:
		return
	var offset: Vector3 = camera.global_position - followed_ship.global_position
	var length := offset.length()
	if length < 0.001:
		_orbit_distance = CAMERA_OFFSET.z
		_orbit_yaw = 0.0
		_orbit_pitch = 0.25
		return
	_orbit_distance = clampf(length, ORBIT_MIN_DIST, ORBIT_MAX_DIST)
	_orbit_pitch = clampf(asin(clampf(offset.y / length, -1.0, 1.0)), -1.45, 1.45)
	_orbit_yaw = atan2(offset.x, offset.z)


## Positioniert die Kamera kugelkoordinaten-basiert um das gefolgte
## Schiff (Yaw/Pitch/Distanz); Blick stets zum Schiff.
func _update_orbit_camera() -> void:
	if followed_ship == null:
		_orbiting = false
		return
	var target: Vector3 = followed_ship.global_position
	var cos_pitch := cos(_orbit_pitch)
	var direction := Vector3(cos_pitch * sin(_orbit_yaw), sin(_orbit_pitch), cos_pitch * cos(_orbit_yaw))
	camera.global_position = target + direction * _orbit_distance
	camera.look_at(target, Vector3.UP)


## Bergbau-Strahl: kosmetischer Puls-Zylinder vom eigenen Schiff zum
## abgebauten Asteroiden. Nur wenn aktiv + Ziel ein Asteroid ist; die
## Autoritaet liegt beim Server (start_mining/stop_mining).
func _update_mining_beam() -> void:
	if mining_beam == null:
		return
	var show_beam := false
	if _mining_active and followed_ship != null:
		var locked_id := network.get_locked_target()
		if locked_id >= 0 and _is_asteroid(locked_id):
			var target_pos = _find_entity_position(locked_id)
			if target_pos != null:
				mining_beam.update_beam(followed_ship.global_position, target_pos, true)
				show_beam = true
	if not show_beam:
		mining_beam.update_beam(Vector3.ZERO, Vector3.ZERO, false)


## true, wenn `entity_id` ein Asteroid aus dem letzten Snapshot ist
## (Bergbau nur auf Asteroiden; der Server prueft das autoritativ).
func _is_asteroid(entity_id: int) -> bool:
	for entry in _last_snapshot.get("asteroids", []):
		if int(entry.get("entity_id", -1)) == entity_id:
			return true
	return false


## Ziel-Overlay pro Frame speisen: Maus-Flug-Reticle, Flugrichtungs-
## Vektor (wohin das Schiff fliegt) und Ziel-Backen um den Lock.
func _update_aim_overlay() -> void:
	if aim_overlay == null:
		return
	aim_overlay.aim_active = _mouse_flight_active
	aim_overlay.reticle_pos = _aim_reticle
	# Flugrichtungs-Vektor: nur bei nennenswertem Tempo sichtbar.
	var show_flight := false
	if followed_ship != null:
		var velocity: Vector3 = followed_ship.velocity
		if velocity.length() > 0.5:
			var ship_screen: Vector2 = camera.unproject_position(followed_ship.global_position)
			var ahead_screen: Vector2 = camera.unproject_position(
				followed_ship.global_position + velocity.normalized() * 60.0)
			aim_overlay.flight_dir_start = ship_screen
			aim_overlay.flight_dir_end = ahead_screen
			show_flight = true
	aim_overlay.flight_dir_visible = show_flight
	# Ziel-Backen um das gesperrte Ziel (Schiff/Asteroid/Wrack).
	var locked_id := network.get_locked_target()
	aim_overlay.target_locked = false
	if locked_id >= 0:
		var target_pos = _find_entity_position(locked_id)
		if target_pos != null:
			aim_overlay.target_screen_pos = camera.unproject_position(target_pos)
			aim_overlay.target_locked = true
	aim_overlay.queue_redraw()


## Linksklick-Targeting: Raycast von der Kamera durch die Cursor-
## Position; pickt das naechste Schiff / einen Asteroiden / ein Wrack
## (Kugel-Intersection — die Visuals haben keine Collision-Shapes).
func _pick_target_at_cursor() -> void:
	if not network.is_server_connected():
		return
	var mouse_pos := get_viewport().get_mouse_position()
	var ray_origin := camera.project_ray_origin(mouse_pos)
	var ray_dir := camera.project_ray_normal(mouse_pos)
	var best_id := -1
	var best_dist := INF
	for entity_id in ships:
		var ship_node = ships[entity_id]
		if ship_node == null or not is_instance_valid(ship_node) or entity_id == own_entity_id:
			continue
		var hit := _ray_sphere(ray_origin, ray_dir, ship_node.global_position, SHIP_PICK_RADIUS)
		if hit >= 0.0 and hit < best_dist:
			best_dist = hit
			best_id = entity_id
	for entity_id in asteroids:
		var ast = asteroids[entity_id]
		if ast == null or not is_instance_valid(ast):
			continue
		var hit := _ray_sphere(ray_origin, ray_dir, ast.global_position, _asteroid_radius(entity_id))
		if hit >= 0.0 and hit < best_dist:
			best_dist = hit
			best_id = entity_id
	for entity_id in wrecks:
		var wr = wrecks[entity_id]
		if wr == null or not is_instance_valid(wr):
			continue
		var hit := _ray_sphere(ray_origin, ray_dir, wr.global_position, WRECK_PICK_RADIUS)
		if hit >= 0.0 and hit < best_dist:
			best_dist = hit
			best_id = entity_id
	if best_id < 0:
		print("RageSpace: Kein Ziel unter dem Cursor.")
		return
	if network.lock_target(best_id):
		print("RageSpace: Ziel per Klick gesperrt: entity_id=%d." % best_id)
	else:
		push_warning("RageSpace: Ziel-Lock fehlgeschlagen (entity_id=%d)." % best_id)


## Ray-Kugel-Intersection (`ray_dir` normiert): gibt die Distanz zum
## ersten Treffer zurueck, -1 wenn kein Treffer vor dem Ursprung.
func _ray_sphere(ray_origin: Vector3, ray_dir: Vector3, center: Vector3, radius: float) -> float:
	var oc := ray_origin - center
	var half_b := oc.dot(ray_dir)
	var c := oc.length_squared() - radius * radius
	var disc := half_b * half_b - c
	if disc < 0.0:
		return -1.0
	var sq := sqrt(disc)
	var t := -half_b - sq
	if t < 0.0:
		t = -half_b + sq
	if t < 0.0:
		return -1.0
	return t


## Deterministischer Pseudo-Zufall (0..1) aus einer entity_id — fuer
## stabile Asteroiden-Groessen/Form ohne Snapshot-Radius (reine Kosmetik).
func _hash01(entity_id: int) -> float:
	var x := entity_id * 1103515245 + 12345
	x = posmod(x, 2147483647)
	return float(x % 10000) / 10000.0


## Asteroiden-Radius in Metern (deterministisch aus der entity_id).
func _asteroid_radius(entity_id: int) -> float:
	return lerpf(ASTEROID_MIN_RADIUS, ASTEROID_MAX_RADIUS, _hash01(entity_id))


## Asteroiden-Skalvektor: Radius * deterministische Form-Streuung *
## HP-Verhaeltnis (schrumpft sichtbar, waehrend der Asteroid abgebaut wird).
func _asteroid_scale(entity_id: int, hp_ratio: float) -> Vector3:
	var radius := _asteroid_radius(entity_id)
	return Vector3(
		radius * lerpf(0.75, 1.25, _hash01(entity_id + 7)),
		radius * lerpf(0.75, 1.25, _hash01(entity_id + 13)),
		radius * lerpf(0.75, 1.25, _hash01(entity_id + 29))
	) * hp_ratio


## Spawnet ein Asteroiden-Visual (facettierter, unregelmassiger
## Grauellipsoid) unter $Asteroids; `hp_ratio` skaliert die Groesse.
func _spawn_asteroid(entity_id: int, pos: Vector3, hp_ratio: float) -> void:
	var mesh := SphereMesh.new()
	mesh.radius = 1.0
	mesh.height = 2.0
	mesh.radial_segments = 8
	mesh.rings = 6
	var mat := StandardMaterial3D.new()
	mat.albedo_color = Color(0.46, 0.43, 0.39)
	mat.roughness = 1.0
	var mi := MeshInstance3D.new()
	mi.mesh = mesh
	mi.material_override = mat
	mi.scale = _asteroid_scale(entity_id, hp_ratio)
	asteroids_root.add_child(mi)
	mi.global_position = pos
	asteroids[entity_id] = mi


## Spawnet ein Wrack-Visual (dunkler, metallischer Klotz, deterministisch
## tumblende Rotation) unter $Wrecks.
func _spawn_wreck(entity_id: int, pos: Vector3) -> void:
	var mesh := BoxMesh.new()
	mesh.size = Vector3(3.0, 2.0, 5.0)
	var mat := StandardMaterial3D.new()
	mat.albedo_color = Color(0.30, 0.30, 0.33)
	mat.roughness = 0.85
	mat.metallic = 0.4
	var mi := MeshInstance3D.new()
	mi.mesh = mesh
	mi.material_override = mat
	mi.rotation = Vector3(
		_hash01(entity_id + 3) * TAU,
		_hash01(entity_id + 11) * TAU,
		_hash01(entity_id + 29) * TAU)
	wrecks_root.add_child(mi)
	mi.global_position = pos
	wrecks[entity_id] = mi


## Spiegelt die Asteroiden-Liste des Snapshots (Spawn/Move/Despawn).
## versaesselt/abgebaute Asteroiden (nicht mehr im Snapshot) verschwinden.
func _sync_asteroids(list: Array) -> void:
	var seen := {}
	for entry in list:
		var entity_id := int(entry.get("entity_id", -1))
		if entity_id < 0:
			continue
		var pos: Vector3 = entry.get("position", Vector3.ZERO)
		var hp_ratio := 1.0
		var max_hp := float(entry.get("max_hp", 0.0))
		if max_hp > 0.0:
			hp_ratio = clampf(float(entry.get("hp", 0.0)) / max_hp, 0.2, 1.0)
		if asteroids.has(entity_id):
			var node = asteroids[entity_id]
			node.global_position = pos
			node.scale = _asteroid_scale(entity_id, hp_ratio)
		else:
			_spawn_asteroid(entity_id, pos, hp_ratio)
		seen[entity_id] = true
	for entity_id in asteroids.keys():
		if not seen.has(entity_id):
			asteroids[entity_id].queue_free()
			asteroids.erase(entity_id)


## Spiegelt die Wrack-Liste des Snapshots (Spawn/Move/Despawn).
func _sync_wrecks(list: Array) -> void:
	var seen := {}
	for entry in list:
		var entity_id := int(entry.get("entity_id", -1))
		if entity_id < 0:
			continue
		var pos: Vector3 = entry.get("position", Vector3.ZERO)
		if wrecks.has(entity_id):
			wrecks[entity_id].global_position = pos
		else:
			_spawn_wreck(entity_id, pos)
		seen[entity_id] = true
	for entity_id in wrecks.keys():
		if not seen.has(entity_id):
			wrecks[entity_id].queue_free()
			wrecks.erase(entity_id)


## Verfolgekamera: hinter (+Z) und ueber (+Y) dem Schiff, mit dessen
## Orientierung ausgerichtet (rollt bei 6-DOF-Manoevern mit - lebendiger
## Bildaufbau). Exponentielle, frame-ratenunabhaengige Glaettung.
## Der Abstand zum Schiff ist `_orbit_distance` — dieselbe Mausrad-Distanz
## wie in der Orbit-Kamera; CAMERA_OFFSET liefert nur die Richtung.
func _update_chase_camera(delta: float) -> void:
	if followed_ship == null:
		return
	var ship_basis: Basis = followed_ship.global_basis
	var chase_direction: Vector3 = CAMERA_OFFSET.normalized()
	var desired_position: Vector3 = followed_ship.global_position + ship_basis * chase_direction * _orbit_distance
	# v0.1.6.44 (6.8o-Followup): Der Geschwindigkeits-Lag gegen den Flugvektor
	# aus v0.1.6.42 ist auf Wunsch des Nutzers WIEDER ABGESCHALTET und
	# wurde entfernt — bitte nicht backen: die Verfolgekamera ist ein
	# reiner Lock auf die Schiffshinterkante (Motion-Cues kommen aus
	# Landmarken/Starfield, 6.8m).
	var pos_weight: float = 1.0 - exp(-CAMERA_POSITION_RATE * delta)
	camera.global_position = camera.global_position.lerp(desired_position, pos_weight)
	var desired_rotation: Quaternion = ship_basis.get_rotation_quaternion()
	var current_rotation: Quaternion = camera.global_basis.get_rotation_quaternion()
	var rot_weight: float = 1.0 - exp(-CAMERA_ROTATION_RATE * delta)
	camera.global_basis = Basis(current_rotation.slerp(desired_rotation, rot_weight))


## v0.1.6.38 (Roadmap 6.8j): rekonstruiert die ABSOLUTE Welt-Position
## (f64 Meter) eines Schiffs aus dem schiff-zentrierten Snapshot (6.8i):
## eigenes Schiff -> `origin_m` (der Anker-Punkt selbst); Remote ->
## relative Eintrags-Position + `origin_m` elementweise addiert. Fehlt
## `origin_m` im Snapshot (alter Bridge-Pfad), laeuft `(0,0,0)` — wie
## bisher. Rueckgabe als PackedFloat64Array (f64!): NICHT ueber
## Vector3 rechnen — f32 wuerde Katalogdistanzen ab ~1e8 m
## abschneiden (Zwei-Ebenen-Regel, ROADMAP Z. 155).
func _absolute_position_f64(entity_id: int) -> PackedFloat64Array:
	var origin: PackedFloat64Array = _last_snapshot.get("origin_m", PackedFloat64Array())
	if origin.size() != 3:
		return PackedFloat64Array([0.0, 0.0, 0.0])
	if entity_id == own_entity_id:
		return origin
	for entry in _last_snapshot.get("ships", []):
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
	if network.is_server_connected():
		connection_state = LOCALES.t("hud.connected", [own_entity_id])
	else:
		connection_state = LOCALES.t("hud.disconnected")
	var flight_mode := (
		LOCALES.t("hud.mode_mouse_flight") if _mouse_flight_active else LOCALES.t("hud.mode_keyboard")
	)
	var lines: PackedStringArray = [
		LOCALES.t("hud.title"),
		LOCALES.t("hud.connection", [connection_state]),
		LOCALES.t("hud.entities", [ships.size(), asteroids.size(), wrecks.size()]),
		LOCALES.t("hud.control_mode", [flight_mode, int(round(_throttle * 100.0))]),
	]
	if followed_ship != null:
		# v0.1.6.38 (Roadmap 6.8j): "Gefolgt @" zeigt die ABSOLUTE
		# Welt-Position (f64) — global_position ist schiff-zentriert
		# (fuer das eigene Schiff permanent (0,0,0)). Die f64-
		# Komponenten vermeiden das f32-Abschneiden von
		# Katalogdistanzen (Zwei-Ebenen-Regel); das Tempo bleibt
		# unveraendert (f32-Bereich, Quantisierung unkritisch).
		var followed_pos: PackedFloat64Array = _absolute_position_f64(ships.find_key(followed_ship))
		lines.append(
			LOCALES.t("hud.followed", [
				followed_ship.template_id,
				followed_ship.velocity.length(),
				followed_pos[0],
				followed_pos[1],
				followed_pos[2],
			])
		)
	# v0.4.2: Ziel-Lock-Zeile (client-lokaler Zustand der Bridge).
	var locked_id: int = network.get_locked_target()
	if locked_id >= 0:
		lines.append(LOCALES.t("hud.target_lock", [locked_id, _target_distance_text(locked_id)]))
	else:
		lines.append(LOCALES.t("hud.target_none"))
	# v0.1.5.6 (Prompt 5.7): Cruise-Phase aus dem eigenen Snapshot-Eintrag
	# (`cruise_state`: 0 = aus, 1 = lädt auf, 2 = aktiv, 3 = entlädt).
	lines.append(_cruise_status_text())
	# v0.4.2: Kampf-Statuszeile (nur solange gueltig, 4 s).
	if _combat_status != "" and Time.get_ticks_msec() < _combat_status_until_ms:
		lines.append(_combat_status)
	# v0.1.6.28 (Roadmap 6.8c): Warp-Statuszeile (Quittung/Absturz, 4 s).
	if _warp_status != "" and Time.get_ticks_msec() < _warp_status_until_ms:
		lines.append(_warp_status)
	lines.append(LOCALES.t("hud.keys_flight"))
	lines.append(LOCALES.t("hud.keys_camera"))
	lines.append(LOCALES.t("hud.keys_actions"))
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


## v0.1.5.6 (Prompt 5.7): Cruise-Phasen-Zeile fuer das HUD. Die Phase
## kommt aus dem Snapshot-Eintrag des eigenen Schiffs (`cruise_state`,
## gesetzt in godot_bridge.rs); "—" solange noch kein eigener Eintrag da
## ist (gleicher Zustand wie die HP-Statusbalken).
func _cruise_status_text() -> String:
	if _own_hp.is_empty():
		return LOCALES.t("hud.cruise", [LOCALES.t("hud.cruise_none")])
	var phase := clampi(int(_own_hp.get("cruise_state", 0)), 0, 3)
	var phase_key := "hud.cruise_off"
	match phase:
		1:
			phase_key = "hud.cruise_charging"
		2:
			phase_key = "hud.cruise_active"
		3:
			phase_key = "hud.cruise_discharging"
	return LOCALES.t("hud.cruise", [LOCALES.t(phase_key)])


## v0.4.2: Statusbalken Schild/Panzerung/Rumpf aus dem letzten
## Snapshot-Eintrag des eigenen Schiffs ("—" falls noch keiner da ist).
func _update_status_bars() -> void:
	if _own_hp.is_empty():
		shield_label.text = LOCALES.t("hud.bar_empty", [LOCALES.t("hud.shield_label")])
		shield_bar.value = 0.0
		armor_label.text = LOCALES.t("hud.bar_empty", [LOCALES.t("hud.armor_label")])
		armor_bar.value = 0.0
		hull_label.text = LOCALES.t("hud.bar_empty", [LOCALES.t("hud.hull_label")])
		hull_bar.value = 0.0
		return
	var shield_hp := float(_own_hp.get("shield_hp", 0.0))
	var shield_max := float(_own_hp.get("max_shield_hp", 0.0))
	var armor_hp := float(_own_hp.get("armor_hp", 0.0))
	var armor_max := float(_own_hp.get("max_armor_hp", 0.0))
	var hull_hp := float(_own_hp.get("hull_hp", 0.0))
	var hull_max := float(_own_hp.get("max_hull_hp", 0.0))
	shield_label.text = LOCALES.t("hud.bar_value", [LOCALES.t("hud.shield_label"), shield_hp, shield_max])
	shield_bar.value = shield_hp / shield_max if shield_max > 0.0 else 0.0
	armor_label.text = LOCALES.t("hud.bar_value", [LOCALES.t("hud.armor_label"), armor_hp, armor_max])
	armor_bar.value = armor_hp / armor_max if armor_max > 0.0 else 0.0
	hull_label.text = LOCALES.t("hud.bar_value", [LOCALES.t("hud.hull_label"), hull_hp, hull_max])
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


## Mausrad (Zoom/Throttle): laeuft bewusst in `_input` — VOR der GUI-
## Verarbeitung — und wirkt UNBEDINGT: ohne gedrückte rechte Maustaste
## und ohne Orbit-Modus, solange weder das Fitting-Fenster noch das
## Steuerungs-Menü sichtbar ist. Die geklemmte Distanz `_orbit_distance`
## teilen sich Orbit- und Verfolgekamera, daher zoomt das Rad in beiden
## Kameramodi sichtbar. v0.1.6.16 (6.6d): Zeiger ueber dem Uebersichts-
## Panel => das Rad scrollt die Zeilenliste (GUI), nicht mehr zoomen.
func _input(event: InputEvent) -> void:
	# Modale Fenster haben das Eingabe-Fokus — dort soll das GUI scrollen.
	if controls_menu.visible or fitting_window.visible:
		return
	if not (event is InputEventMouseButton):
		return
	var button := event as InputEventMouseButton
	if not button.pressed:
		return
	match button.button_index:
		MOUSE_BUTTON_WHEEL_UP, MOUSE_BUTTON_WHEEL_DOWN:
			# v0.1.6.16 (6.6d): Zeiger im Panel-Rect => GUI-Scroll. Event
			# NICHT konsumieren — die Control-Kette scrollt die Zeilenliste.
			var over_panel: bool = overview_panel != null and overview_panel.visible and overview_panel.window_rect().has_point(button.global_position)
			if over_panel:
				return
			var direction := 1.0 if button.button_index == MOUSE_BUTTON_WHEEL_UP else -1.0
			if bool(CONTROLS.get_option("wheel_controls_throttle")):
				# Optional-Modus (Option im Steuerungs-Menü, F1): Rad = Throttle.
				_throttle = clampf(_throttle + direction * WHEEL_THROTTLE_STEP, -1.0, 1.0)
			else:
				# Zoom: gemeinsame Kameradistanz beider Modi anpassen (die
				# Kameras werden pro Frame aus `_orbit_distance` neu aufgebaut —
				# hier nicht manuell positionieren).
				_orbit_distance = clampf(_orbit_distance - direction * WHEEL_ZOOM_STEP, ORBIT_MIN_DIST, ORBIT_MAX_DIST)
			# Event konsumieren, damit es nicht zusaetzlich sonstig läuft.
			get_viewport().set_input_as_handled()


## v0.5.4 (Prompt 5.5): Maus-Events (Reticle-Motion im Maus-Flug,
## Orbit-Drag, Linksklick-Targeting) + die systemnahen Tasten ENTER
## (Verbindung) und ESC (Fenster zu). Das Mausrad (Zoom/Throttle) wird
## bereits in `_input` verarbeitet. Die Spiel-Aktionen (Feuer, Ziel,
## Bergbau, ...) werden pro Frame in `_handle_gameplay_actions`
## abgefragt — nicht mehr hier.
func _unhandled_input(event: InputEvent) -> void:
	# Das modale Steuerungs-Menü hat das Eingabe-Fokus (es markiert
	# Events als handled); main reagiert solange auf nichts.
	if controls_menu.visible:
		return
	# System-Tasten (ENTER/ESC) — auch bei offenem Fitting-Fenster.
	# v0.1.6.7 (Prompt 6.6): ESC schliesst das Uebersichts-Panel (letzter
	# Rang hinter Steuerungs-Menue und Fitting-Fenster).
	if event is InputEventKey and event.pressed and not event.echo:
		match (event as InputEventKey).keycode:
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
				elif overview_panel.visible:
					overview_panel.close_window()
		return
	# Das (modale) Fitting-Fenster frisst die Maus ohnehin ueber sein
	# GUI; hier zusaetzlich absichernd keine Flug-/Kamera-Steuerung.
	if fitting_window.visible:
		return
	if event is InputEventMouseMotion:
		var motion := event as InputEventMouseMotion
		if _mouse_flight_active:
			_update_aim_reticle(motion.relative)
			return
		if CONTROLS.is_action_pressed("orbit_camera"):
			_orbit_yaw -= motion.relative.x * ORBIT_ROTATE_SPEED
			_orbit_pitch = clampf(_orbit_pitch - motion.relative.y * ORBIT_ROTATE_SPEED, -1.45, 1.45)
		return
	if event is InputEventMouseButton:
		var button := event as InputEventMouseButton
		if not button.pressed:
			return
		match button.button_index:
			MOUSE_BUTTON_LEFT:
				# Linksklick: Ziel unter dem Cursor sperren (Raycast). Im
				# Maus-Flug feuert LMB (fire-Action) statt zu picken.
				if not _mouse_flight_active:
					_pick_target_at_cursor()
		return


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
	# v0.5.4: Maus-Zugriff zurueckgeben, falls der Maus-Flug lief.
	_set_mouse_flight(false)
	_clear_ships()


func _on_world_snapshot(snapshot: Dictionary) -> void:
	# v0.4.2: Roh-Snapshot fuer Ziel-Lock/Entfernungen cachen; eigenen
	# Schiffseintrag (HP-Kaskade) fuer die Statusbalken mitfuehren.
	_last_snapshot = snapshot
	_own_hp = {}
	var snapshot_ships: Array = snapshot.get("ships", [])
	# v0.1.6.38 (Roadmap 6.8j): ZUERST die eigene Welt-Geschwindigkeit
	# extrahieren — Remote-Schiffe betreiben ihr Dead Reckoning mit der
	# RELATIVEN Geschwindigkeit (`v_remote - v_own`), weil der Snapshot-
	# Frame seit 6.8i am eigenen Schiff verankert ist (Floating Origin).
	var own_velocity := Vector3.ZERO
	for entry in snapshot_ships:
		if int(entry.get("entity_id", -1)) == own_entity_id:
			own_velocity = entry.get("velocity", Vector3.ZERO)
			break
	# v0.1.6.39 (Roadmap 6.8l): Motion Cues — der Schale die eigene
	# Geschwindigkeit fuer den Parallax-Lead mitgeben (hart gecappt in
	# starfield.gd: Warp ist superluminal ~4,5e11 m/s, ein ungecappter
	# Lead wuerde die Schale aus dem Sichtkegel werfen). Die absolute
	# Position wird NICHT auf den Knoten gerechnet — der schiff-
	# zentrierte Frame (6.8i Floating Origin) verankert die Schale
	# bereits am Szenen-Ursprung, und f32 wuerde Katalogdistanzen in
	# ~16-km-Schritte quantisieren.
	if starfield != null:
		starfield.follow_absolute_position(
			snapshot.get("origin_m", PackedFloat64Array()), own_velocity
		)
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
		# v0.1.6.38 (Roadmap 6.8j): eigene Geschwindigkeit + is_own
		# durchreichen — eigenes Schiff ohne Dead-Reckoning-Drift (ruhig
		# am relativen Ziel verankert), Remote mit relativer Drift.
		ship_node.set_target(entry, own_velocity, entity_id == own_entity_id)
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

	# v0.5.4 (Prompt 5.5): Asteroiden- und Wrack-Visuals aus dem Snapshot
	# spiegeln (Spawn/Despawn unter $Asteroids/$Wrecks; deterministische
	# Kosmetik-Groesse, da der Snapshot keinen Radius traegt).
	_sync_asteroids(snapshot.get("asteroids", []))
	_sync_wrecks(snapshot.get("wrecks", []))

	# v0.1.6.6 (Prompt 6.4a): Grid-Zuordnung aus dem Snapshot (AOI-Basis
	# des serverseitigen Filters); Spiegel fuer Debug/HUD.
	_current_grid_id = str(snapshot.get("grid_id", ""))

	# v0.1.6.4 (Prompt 6.1b): System-Kontext fuer den Sky-Renderer aus dem
	# Snapshot uebernehmen (der Snapshot traegt system_id/zone_id der
	# v0.1.6.7 (Prompt 6.6): Uebersichts-Panel mit dem Snapshot fuettern
	# (non-modal; Tab/ESC/„X" schliessen es).
	overview_panel.feed_snapshot(snapshot, own_entity_id)
	# AOI-Zone; die Renderer filtern ihre Koerper/Strukturen daraufhin).
	if celestial_renderer != null:
		celestial_renderer.set_system_context(str(snapshot.get("system_id", "sol_alpha")))
	if space_structure_renderer != null:
		space_structure_renderer.set_system_context(str(snapshot.get("system_id", "sol_alpha")))
	# v0.1.6.46 (Roadmap 6.8r): absolute Schiffsweltposition (f64) als
	# Beobachter-Ursprung fuer die massstabsgetreuen Himmelskoerper UND
	# die beobachter-relative Platzierung der Strukturen (Floating
	# Origin, 6.8i: `origin_m` = position_m_f64 des eigenen Schiffs).
	# Ohne diese Speisung staeßen die Renderer bei den 1e10-1e11-m-
	# Katalogwerten direkt in den f32-Bereich (Zwei-Ebenen-Regel).
	var observer_m: PackedFloat64Array = snapshot.get("origin_m", PackedFloat64Array())
	if celestial_renderer != null:
		celestial_renderer.set_observer_position_f64(observer_m)
	if space_structure_renderer != null:
		space_structure_renderer.set_observer_position_f64(observer_m)
	# v0.1.6.12 (Prompt 6.7): Cockpit-HUD mit Snapshot + lokalem
	# Throttle-Spiegel (W/S) speisen.
	cockpit_hud.feed_snapshot(snapshot, own_entity_id, _throttle)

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
		# v0.1.6.38 (Roadmap 6.8j): absolute Welt-Position (f64) statt
		# der schiff-zentrierten global_position — fuer das eigene
		# Schiff waere diese permanent (0,0,0) (Anzeige luege sonst).
		var followed_pos := PackedFloat64Array([0.0, 0.0, 0.0])
		if followed_ship != null:
			followed_pos = _absolute_position_f64(ships.find_key(followed_ship))
		print(
			"RageSpace: Snapshot #%d, %d Schiff(e), Grid %s, gefolgt @ (%.1f, %.1f, %.1f)"
			% [
				_snapshot_counter,
				count,
				_current_grid_id,
				followed_pos[0],
				followed_pos[1],
				followed_pos[2]
			]
		)


## v0.1.6.4 (Prompt 6.1b): Aktualisiert den Renderer der Himmelskoerper;
## v0.1.6.46 (Roadmap 6.8r): die Koerper folgen NICHT mehr der Kamera,
## sondern liegen massstabsgetreu an ihrer beobachter-relativen Position
## (Beobachter = Snapshot-`origin_m`, Snapshothandler); die System-
## Kontext-Umstellung erfolgt im Snapshot-Handler. Solange kein Renderer
## existiert (headless-Test ohne Kamera/Netzwerk), ist die Methode ein
## No-op.
func _update_celestial_bodies() -> void:
	if celestial_renderer == null:
		return
	celestial_renderer.update(get_process_delta_time())


## v0.1.6.5 (Prompt 6.1c): Aktualisiert den Struktur-Renderer (Puls-
## Animation der emittierenden Nodes). Die System-Kontext-Umstellung
## erfolgt im Snapshot-Handler. Solange kein Renderer existiert, ist
## die Methode ein No-op.
func _update_space_structures() -> void:
	if space_structure_renderer == null:
		return
	space_structure_renderer.update(get_process_delta_time())
	# v0.1.6.7 (Prompt 6.6): Ziel-Brackets nachziehen (liest das Panel;
	# No-op, solange das Panel geschlossen ist).
	space_brackets.update()
	tactical_overlay.update()  # v0.1.6.25: Tactical-Radar folgt denselben Zielen.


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
	# v0.1.6.6 (Prompt 6.4a): Grid-Spiegel zuruecksetzen (Weltzustand
	# ist nicht mehr aktuell).
	_current_grid_id = ""
	# v0.1.6.7 (Prompt 6.6): Uebersichts-Zeilen leeren (Bookmarks bleiben).
	overview_panel.reset()
	# v0.1.6.12 (Prompt 6.7): Cockpit-Balken zuruecksetzen.
	cockpit_hud.reset()
	_own_hp = {}
	_mining_active = false
	# v0.1.5.6: Cruise-Spiegelung zuruecksetzen — haelt die Taste nach der
	# Trennung weiter, sendet _sync_cruise_input beim naechsten Frame
	# erneut (sobald wieder verbunden).
	_cruise_wanted = false
	_combat_status = ""
	# v0.1.6.28 (Roadmap 6.8c): Warp-Zustaende zuruecksetzen (Trennung):
	# FX aus (FOV restore) + HUD-Panel schliessen (idle = kein Zeichenlauf).
	# v0.1.6.47 (6.8s): Warp-Zielzeile mitgeloescht.
	_warp_status = ""
	if warp_fx != null:
		warp_fx.stop_effect()
	if warp_hud != null:
		warp_hud.feed("idle", 0.0, 0.0, 0.0)
		warp_hud.set_target("")
	# v0.1.6.39 (Roadmap 6.8l): Parallax-Lead zurueck auf 0 (die Schale
	# steht wieder still, bis neue Snapshots eintreffen).
	if starfield != null:
		starfield.position = Vector3.ZERO
	# v0.5.4: Asteroiden-/Wrack-Visuals entfernen, Throttle/Strahl
	# zuruecksetzen (die Welt ist leer, bis wieder Snapshots eintreffen).
	for entity_id in asteroids.keys():
		asteroids[entity_id].queue_free()
	asteroids.clear()
	for entity_id in wrecks.keys():
		wrecks[entity_id].queue_free()
	wrecks.clear()
	_throttle = 0.0
	if mining_beam != null:
		mining_beam.visible = false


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
	for entry in _last_snapshot.get("wrecks", []):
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
		print("RageSpace: Bergbau braucht ein Ziel (T/Y oder Linksklick — Asteroid sperren).")
		return
	_mining_active = network.start_mining()
	if _mining_active:
		print("RageSpace: Bergbau gestartet (Ziel-Lock entity_id=%d)." % network.get_locked_target())
	else:
		push_warning("RageSpace: Bergbau-Start fehlgeschlagen.")


## I/Tab-Taste: Fitting-Fenster fuer das Template des gefolgten Schiffs
## ein/aus (Drag-and-drop, siehe scripts/fitting_window.gd). v0.5.4:
## schaltet den Maus-Flug ab, damit die Maus im Fenster frei ist.
func _toggle_fitting_window() -> void:
	if fitting_window.visible:
		fitting_window.close_window()
		return
	if followed_ship == null:
		print("RageSpace: Kein Schiff im Snapshot — Fitting-Fenster nicht oeffenbar.")
		return
	_set_mouse_flight(false)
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
	# v0.1.5.5 (Prompt 5.6): nur der sichtbare Prefix kommt aus der
	# Locale-Tabelle; `message` selbst ist ein Server-Text und bleibt
	# bewusst Deutsch (das Wire-Protokoll traegt keine Locale-Codes).
	_combat_status = LOCALES.t("hud.combat", [message])
	_combat_status_until_ms = Time.get_ticks_msec() + 4000
	if not success and _mining_active:
		# Das Signal traegt keinen Befehls-Typ: konservativ das lokale
		# Bergbau-Flag loeschen, damit der naechste B-Druck neu startet.
		_mining_active = false
	if _ui_smoke:
		print("[UI-SMOKE] combat_result_received ok=%s message=%s" % [success, message])


## v0.1.6.47 (Roadmap 6.8s): Warp-Ziel aus dem Uebersichts-Panel — setzt die
## Ziel-Zeile des zentrierten Warp-HUD ("Warp zu: <Name>"). Wird bei jedem
## neuen Warp-Wunsch ueberschrieben; geleert wird das Ziel beim Trennen
## (Idle-Telemetrie schliesst das Panel, die Zeile ist dann nicht sichtbar).
func _on_warp_requested(target_name: String) -> void:
	if warp_hud != null:
		warp_hud.set_target(target_name)


## Serverantwort auf Warp-/Align-Befehle (Bridge-Signal warp_result_received;
## Quittung fuer warp_to_target/warp_to_object/warp_to_position/align_to_*/cancel_warp).
## Zeigt die Meldung 4 s lang im HUD (gleiche Rolle wie _on_combat_result).
## Ein Abbruch (Ctrl+Space) endet dagegen ueber Idle-Telemetrie, nicht hier.
func _on_warp_result(success: bool, message: String) -> void:
	print("RageSpace: WarpResult ok=%s (%s)." % [success, message])
	# v0.1.5.5 (Prompt 5.6): nur der sichtbare Prefix kommt aus der
	# Locale-Tabelle; `message` selbst ist ein Server-Text (Deutsch).
	if success:
		_warp_status = LOCALES.t("hud.warp.result_ok")
	else:
		_warp_status = LOCALES.t("hud.warp.result_rejected", [message])
	_warp_status_until_ms = Time.get_ticks_msec() + 4000


## Laufende Warp-Telemetrie (Bridge-Signal warp_telemetry_received, ~5 Hz):
## speist das Warp-HUD (Phase/Tempo/Distanz/Fortschritt) und schaltet die
## Warp-FX. Aktive Phasen (aligning..dropout) = FX an; idle/done = FX aus.
## start_effect/stop_effect sind idempotent, daher pro Snapshot sicher.
## v0.1.6.39 (Roadmap 6.8l): zusaetzlich die Streak-Intensitaet aus Phase +
## Tempo ableiten (siehe warp_fx.gd::streak_intensity).
func _on_warp_telemetry(phase: String, speed_mps: float, remaining_m: float, progress: float) -> void:
	if warp_hud != null:
		warp_hud.feed(phase, speed_mps, remaining_m, progress)
	if warp_fx == null:
		return
	var active := phase != "idle" and phase != "done" and phase != ""
	# v0.1.6.39: Aligning ist Vor-Warp (keine Streaks); alles andere =
	# Tempo/Referenz-Tempo (3 AU/s) geklemmt auf 0..1 — die echte
	# Server-Tempo-Kurve liefert den natuerlichen Ramp-up
	# (Accelerating) und Abklang (Decelerating); `progress` ist als
	# Rampe unbrauchbar, weil global ueber den ganzen Warp.
	# idle/done laufen ueber stop_effect() zurueck auf 0.
	var streak := 0.0
	if active and phase != "aligning":
		streak = clampf(speed_mps / WARP_STREAK_REF_MPS, 0.0, 1.0)
	warp_fx.streak_intensity = streak
	if active:
		warp_fx.start_effect()
	else:
		warp_fx.stop_effect()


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
