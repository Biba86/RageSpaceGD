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
## Repo-Ordner mods/ nachgeladen (connect_controller._load_mod_packs); beim Verbinden werden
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
## v0.1.6.74 (Prompt cinematic_plasma): interaktive Warp-Debug-Vorschau
## (Env-Gate RAGESPACE_WARP_DEBUG=1) — isolierte Layer-Abnahme auf
## DENSELBEN Shadern/Controllern (eigenes Modul wg. 450-Z.-Grenze).
const WARP_DEBUG_PREVIEW_SCRIPT: GDScript = preload("res://scripts/warp_debug_preview.gd")
## v0.1.6.75 (Prompt warp_exit_telemetry): telemetrie-gesteuerter Warp-Exit —
## pure Exit-State-Machine + Env-gated Exit-Preview/Exit-Selftest (eigene
## Module wg. 450-Z.-Grenze; main.gd bleibt Glue, Muster RMB-Selftest).
const WARP_EXIT_SM_SCRIPT: GDScript = preload("res://scripts/warp_exit_state_machine.gd")
const WARP_EXIT_PREVIEW_SCRIPT: GDScript = preload("res://scripts/warp_exit_preview.gd")
const WARP_EXIT_SELFTEST_SCRIPT: GDScript = preload("res://scripts/warp_exit_selftest.gd")
## v0.1.6.71 (Prompt warptunnel): WARP_STREAK_REF_MPS (3-AU/s-Referenz-
## tempo der alten streak_intensity-Skala, v0.1.6.39) ENTFALLEt — die
## Streak-Intensitaet folgt der Huellekurve warp_fx_hull() (warp_fx.gd).
## v0.1.6.71.1 (Prompt warptunnel_timing, Option A): t_frac ist
## ZEIT-normalisiert — warp_fx misst die Warpdauer selbst
## (start_effect/stop_effect); main.gd speist streak_progress nicht mehr
## (Nutzer-Befund: das distanz-normalisierte `progress` => Blitz ~10 s
## zu spaet).
## v0.1.6.31: Permanenter RMB-Regression-Selftest fuer das Zeilen-
## Kontextmenue (Env RAGESPACE_RMB_SELFTEST=1; siehe overview_rmb_selftest.gd).
const OVERVIEW_RMB_SELFTEST_SCRIPT: GDScript = preload("res://scripts/overview_rmb_selftest.gd")

## v0.1.6.49 (Roadmap 6.8t Phase 1a/1b): UI-Smoke-Test- und Connect-
## Controller — Verbatim-Extrakte aus main.gd (Muster ueber PRELOAD:
## keine class_names, wie OVERVIEW_RMB_SELFTEST_SCRIPT).
const UI_SMOKE_TEST_SCRIPT: GDScript = preload("res://scripts/ui_smoke_test.gd")
const CONNECT_CONTROLLER_SCRIPT: GDScript = preload("res://scripts/connect_controller.gd")
## v0.1.6.49 (Roadmap 6.8t Phase 2a): Main-HUD-Controller (HUD-Zeilen,
## Statusbalken, f64-Absolutposition, Maus-Reticle) — Verbatim-Extrakt.
const MAIN_HUD_CONTROLLER_SCRIPT: GDScript = preload("res://scripts/main_hud_controller.gd")
## v0.1.6.49 (Roadmap 6.8t Phase 2b): Flight-Input-Controller (Cruise-
## Sync, 6-DOF-Server-Input, Maus-Steering, Maus-Flug-Toggle) —
## Verbatim-Extrakt.
const FLIGHT_INPUT_CONTROLLER_SCRIPT: GDScript = preload("res://scripts/flight_input_controller.gd")
## v0.1.6.49 (Roadmap 6.8t Phase 3a): Camera-Orbit-Controller (Orbit-
## Zustand, Orbit-/Verfolgekamera) — Verbatim-Extrakt.
const CAMERA_ORBIT_CONTROLLER_SCRIPT: GDScript = preload("res://scripts/camera_orbit_controller.gd")
## v0.1.6.49 (Roadmap 6.8t Phase 3b): Space-Objects-Controller (Bergbau-
## Strahl, Ziel-Overlay, Targeting, Asteroiden-/Wrack-Sync) —
## Verbatim-Extrakt.
const SPACE_OBJECTS_CONTROLLER_SCRIPT: GDScript = preload("res://scripts/space_objects_controller.gd")
## v0.1.6.52 (Roadmap 6.9c): Sprungtor-Jump-Controller (Kontextmenue
## "Springen" -> activate_stargate, Ablehnungs-Klassifizierung,
## Statuszeile) — eigenes Modul wg. 450-Z.-Limit (Muster 6.8t).
const STARGATE_JUMP_CONTROLLER_SCRIPT: GDScript = preload("res://scripts/stargate_jump_controller.gd")
## v0.1.6.53 (Roadmap 6.9d): Jump-Screen-Controller — Schwarzblenden-
## Sequenz beim Sprungtor-Sprung (Platzhalter fuer die spaetere Jump-
## Animation; client-only, Wire byte-identisch). Muster wie
## stargate_jump_controller (6.9c).
const JUMP_SCREEN_CONTROLLER_SCRIPT: GDScript = preload("res://scripts/jump_screen_controller.gd")
## v0.1.6.55 (Roadmap 6.9e): System-Info-Panel — EVE-Stil-Anzeige oben
## links (Katalog-Name + Security-Stufe/Klasse farbig, Zone, Sprungtor-
## Anzahl); client-only, Katalog-Feld via Bridge-Getter, Wire unveraendert.
const SYSTEM_INFO_HUD_SCRIPT: GDScript = preload("res://scripts/system_info_hud.gd")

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

## Freelancer-Throttle: W/S/Joystick rampen `_throttle` in [0, 1]
## (Einheiten pro Sekunde); X = Engine-Kill setzt sie sofort auf 0.
## Nutzer-Entscheidung 31.12. (nach 6.67-Abnahme, Prompt 6.68):
## (a) volle Achse 0->100 % in 3 s (analoges Gefuehl) => RATE = 1/3
## (vorher 0.7 ~ 1,4 s); (b) S ist REINE BREMSE (KEIN Rueckwaertsschub):
## Achsbereich [-1, 1] -> [0, 1] — W/S-Rampen, Mausrad-Clamp und
## Joystick-Clamp (flight_input_controller.gd); der Server-Pfad fuer
## negativen Schub (physics.rs, Clamp je Achse [-1, 1]) bleibt
## UNVERAENDERT — nur der Client liefert ueber W/S kein Negatives
## mehr; (c) beim Loslassen von W/S haelt der Throttle AUF DER
## AKTUELLEN STUFE (analoge Achse, keine Feder rueck auf 0) — der
## Per-Frame-Reset aus v0.1.6.47 entfaellt; Reset nur noch bei
## Disconnect/Neuladen (`_clear_ships`) + Engine-Kill (X). Der
## Server-Bremse-Zustand (Schub == 0, `physics::BRAKE_STOP_SECONDS`)
## greift damit erst nach echter Bremsung auf 0 / Engine-Kill, nicht
## mehr beim Tasten-Loss. Ausnahme: Mausrad-Modus
## (`wheel_controls_throttle`) setzt den Schub absolut (jetzt 0..1) —
## Bewahren dort gewollt.
const THROTTLE_RATE: float = 1.0 / 3.0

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
## v0.1.6.75: Exit-State-Machine (telemetrie-gesteuerter Warp-Exit; pure
## RefCounted, ungetypt wie die uebrigen Controller).
var warp_exit_sm = null

## v0.1.6.49 (Roadmap 6.8t): Connect-Controller (Mod-Pack-Lader, Retry-
## Schedule, Verbindungs-Callbacks), UI-Smoke-Test-Controller und
## Main-HUD-Controller (HUD-Zeilen, Statusbalken, f64-Absolutposition,
## Maus-Reticle) — werden in _ready erzeugt, ungetypt wie die uebrigen
## Controller.
var connect_controller = null
var ui_smoke_test = null
var main_hud_controller = null
## v0.1.6.49 (Roadmap 6.8t Phase 2b): Flight-Input-Controller (Cruise-
## Sync, 6-DOF-Input, Maus-Steering/-Flug) — werden in _ready erzeugt.
var flight_input_controller = null
## v0.1.6.49 (Roadmap 6.8t Phase 3a): Camera-Orbit-Controller (Orbit-/
## Verfolgekamera) — wird in _ready erzeugt.
var camera_orbit_controller = null
## v0.1.6.49 (Roadmap 6.8t Phase 3b): Space-Objects-Controller
## (Bergbau-/Ziel-/Spawn-Sync) — wird in _ready erzeugt.
var space_objects_controller = null
## v0.1.6.52 (Roadmap 6.9c): Sprungtor-Jump-Controller (RMB "Springen" ->
## activate_stargate + klassifizierte Ablehnungs-Statuszeile) — wird in
## _ready erzeugt (nach dem Uebersichts-Panel, dessen Signal er nutzt).
var _stargate_jump_controller = null
## v0.1.6.53 (Roadmap 6.9d): Jump-Screen-Controller (Schwarzblenden-Sequenz
## beim Sprung — Platzhalter fuer die spaetere Jump-Animation) + System-
## wechsel-Statuszeile (4-s-Fenster, gesetzt im Snapshot-Diff in
## _on_world_snapshot — exaktes _warp_status-Muster). _prev_system_id
## spiegelt die system_id des VORHERIGEN Snapshots: der erste (Connect-)
## Snapshot ist der Startzustand, kein Wechsel.
var _jump_screen_controller = null
var _prev_system_id: String = ""
var _system_change_status: String = ""
var _system_change_status_until_ms: int = 0
## v0.1.6.55 (Roadmap 6.9e): System-Info-Panel (EVE-Stil: Katalog-Name +
## Security-Stufe/Klasse farbig, Zone, Sprungtor-Anzahl) — oben links,
## transparent; wird in _ready erzeugt und pro Snapshot gespeist.
var _system_info_hud = null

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

## v0.1.6.69 (Prompt 6.69): Template-Limitspeed (m/s) fuer das HUD-Velocity-
## Prozent. Template-ID ist konstant pro Verbindung, der Bridge-Aufruf wird
## daher nur bei Template-Wechsel erneut ausgefuehrt (Snapshot laeuft 30 Hz).
var _own_template_id := ""
var _own_max_speed_m_s := 0.0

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

## v0.1.6.51 (Roadmap 6.9b): Ms-Zeitstempel (Time.get_ticks_msec) des
## letzten eigenen Feuerbefehls — lokale Naeherung des server-seitigen
## Weapon-Timers (Sprungtor-Sperre) fuer den HUD-Countdown. 0 = nie /
## zurueckgesetzt (Trennung).
var _last_fire_ticks_ms: int = 0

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
	# v0.1.6.49 (Roadmap 6.8t Phase 1b): Connect-Controller erzeugen —
	# Mod-Pack-Lader, Retry-Schedule und Verbindungs-Callbacks sind als
	# Verbatim-Extrakte dorthin gewandert. Muss VOR dem Mod-Pack-Lauf
	# stehen (Muster: .new() -> add_child -> setup).
	connect_controller = CONNECT_CONTROLLER_SCRIPT.new()
	add_child(connect_controller)
	connect_controller.setup(self)
	# v0.1.6.49 (Roadmap 6.8t Phase 2a): Main-HUD-Controller erzeugen —
	# HUD-Zeilen, Statusbalken, f64-Absolutposition und Maus-Reticle sind
	# als Verbatim-Extrakte dorthin gewandert (Muster: .new() ->
	# add_child -> setup). Die Reihenfolge ist unkritisch: setup() lagert
	# nur die Context-Referenz ab (kein Side Effect zur Erzeugung).
	main_hud_controller = MAIN_HUD_CONTROLLER_SCRIPT.new()
	add_child(main_hud_controller)
	main_hud_controller.setup(self)
	# v0.1.6.49 (Roadmap 6.8t Phase 2b): Flight-Input-Controller erzeugen —
	# Cruise-Sync, 6-DOF-Server-Input und Maus-Flug sind als Verbatim-
	# Extrakte dorthin gewandert (Muster: .new() -> add_child -> setup).
	flight_input_controller = FLIGHT_INPUT_CONTROLLER_SCRIPT.new()
	add_child(flight_input_controller)
	flight_input_controller.setup(self)
	# v0.1.6.49 (Roadmap 6.8t Phase 3a): Camera-Orbit-Controller erzeugen —
	# Orbit-Zustand und Orbit-/Verfolgekamera sind als Verbatim-Extrakte
	# dorthin gewandert (Muster: .new() -> add_child -> setup).
	camera_orbit_controller = CAMERA_ORBIT_CONTROLLER_SCRIPT.new()
	add_child(camera_orbit_controller)
	camera_orbit_controller.setup(self)
	# v0.1.6.49 (Roadmap 6.8t Phase 3b): Space-Objects-Controller erzeugen —
	# Bergbau-Strahl, Ziel-Overlay, Klick-Targeting und der Asteroiden-/-
	# Wrack-Sync sind als Verbatim-Extrakte dorthin gewandert
	# (Muster: .new() -> add_child -> setup).
	space_objects_controller = SPACE_OBJECTS_CONTROLLER_SCRIPT.new()
	add_child(space_objects_controller)
	space_objects_controller.setup(self)
	# v0.5.3 (Prompt 5.4): Mod-Packs vor allem anderen nachladen. Die
	# Daten-Kataloge (Rust: Server + Bridge) lesen mods/ unabhaengig davon.
	connect_controller._load_mod_packs()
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
	# v0.1.6.49 (Roadmap 6.8t): Die beiden Callbacks leben im
	# connect_controller (Verbatim-Extrakt); Signale sonst unveraendert.
	network.connected.connect(connect_controller._on_connected)
	network.disconnected.connect(connect_controller._on_disconnected)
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
	# v0.1.6.95 (Roadmap 6.10): Anflug-Anfrage aus der Uebersicht —
	# Throttle-Reset gegen den server-seitigen Anflug-Abbruch (dispatch).
	overview_panel.approach_requested.connect(_on_approach_requested)
	# v0.1.6.52 (Roadmap 6.9c): Sprungtor-Jump-Controller — das Panel
	# forwarded die Kontextmenue-Aktion "Springen" (Stargate-Zeilen im
	# 2,5-km-Jump-Gate) an den Controller, der activate_stargate auf der
	# Bridge aufruft und die Server-Quittung klassifiziert.
	_stargate_jump_controller = STARGATE_JUMP_CONTROLLER_SCRIPT.new()
	add_child(_stargate_jump_controller)
	_stargate_jump_controller.setup(self)
	# v0.1.6.53 (Roadmap 6.9d): Jump-Screen-Controller (Schwarzblenden-
	# Platzhalter) — add_child VOR setup (Node-zuerst-Regel); das Panel
	# "Springen" geht jetzt an den neuen Handler statt direkt an den
	# Controller (Doppel-Sprung-Schutz + Blendung startet beim Klick,
	# siehe _on_jump_requested).
	_jump_screen_controller = JUMP_SCREEN_CONTROLLER_SCRIPT.new()
	add_child(_jump_screen_controller)
	_jump_screen_controller.setup(self)
	# v0.1.6.55 (Roadmap 6.9e): System-Info-Panel (EVE-Stil, oben links,
	# transparent) — add_child VOR setup (Node-zuerst-Regel); Snapshot-
	# Speisung in _on_world_snapshot, Tor-Anzahl per 1-s-Timer.
	_system_info_hud = SYSTEM_INFO_HUD_SCRIPT.new()
	add_child(_system_info_hud)
	_system_info_hud.setup(self)
	overview_panel.jump_requested.connect(_on_jump_requested)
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
	# v0.1.6.90 (Roadmap 6.6u): Einstellungs-Menü — Sprachwechsel live in die
	# offenen Fenster spiegeln (Signal aus controls_menu) + persistierte
	# Anzeige-Optionen (display.cfg) beim Start direkt auf die Fenster-Instanz.
	controls_menu.language_changed.connect(_on_controls_language_changed)
	controls_menu.apply_persisted_display()
	# v0.1.6.12 (Prompt 6.7): Cockpit-HUD (CanvasLayer) UNTERS Hud-
	# CanvasLayer haengen; wird pro Snapshot gespeist (feed_snapshot).
	cockpit_hud = COCKPIT_HUD_SCRIPT.new()
	cockpit_hud.name = "HudCanvas"
	# v0.1.6.56 (6.9e-Fix): HUD-Stacking — Sensors-Panel unter die System-Info;
	# Referenz VOR dem add_child() (cockpit_hud._ready baut das Sensors-Panel).
	cockpit_hud.system_info_panel = _system_info_hud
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
	# v0.1.6.75 (Prompt warp_exit_telemetry): Exit-State-Machine (pure —
	# kein add_child noetig) + externe Zeitbasis fuer warp_fx: streak_progress
	# (gespeist aus _warp_exit_tick) wird zur einzigen t_frac-Autoritaet.
	warp_exit_sm = WARP_EXIT_SM_SCRIPT.new()
	warp_fx.external_timing = true

	# v0.1.6.74 (Prompt cinematic_plasma): Env-gated interaktive Warp-Debug-
	# Vorschau (RAGESPACE_WARP_DEBUG=1) — isolierte Layer + Timeline + Live-
	# Parameter (warp_debug_preview.gd). main.gd bleibt Glue-only (Muster
	# RMB-Selftest unten); add_child VOR setup (Node-zuerst-Regel).
	if OS.get_environment("RAGESPACE_WARP_DEBUG") != "":
		var warp_debug_preview = WARP_DEBUG_PREVIEW_SCRIPT.new()
		add_child(warp_debug_preview)
		warp_debug_preview.setup(camera)
	# v0.4.2: Headless-Smoke-Test (nur mit RAGESPACE_UI_SMOKE=1).
	_ui_smoke = OS.get_environment("RAGESPACE_UI_SMOKE") != ""
	print("RageSpace: Starte dedizierten Server ...")
	server_launcher.start_server()
	print("RageSpace: Verbinde mit 127.0.0.1:5000 (max. %d Versuche)." % CONNECT_MAX_ATTEMPTS)
	# v0.1.6.49 (Roadmap 6.8t): Retry-Logik lebt im connect_controller
	# (Verbatim-Extrakt); die CONNECT_*-Konstanten bleiben in main.gd.
	connect_controller._start_connect_with_retry()
	main_hud_controller._update_hud()
	if _ui_smoke:
		# v0.1.6.49 (Roadmap 6.8t Phase 1a): Smoke-Test-Logik ist ein
		# Verbatim-Extrakt in scripts/ui_smoke_test.gd (Muster wie der
		# RMB-Selftest unten: .new() -> add_child -> Context -> Start).
		ui_smoke_test = UI_SMOKE_TEST_SCRIPT.new()
		add_child(ui_smoke_test)
		ui_smoke_test.setup(self)
		ui_smoke_test._run_ui_smoke_test()
	# v0.1.6.31: Permanenter RMB-Regression-Selftest fuer das Zeilen-
	# Kontextmenue (Env RAGESPACE_RMB_SELFTEST=1). Logik lebt in
	# scripts/overview_rmb_selftest.gd — main.gd liegt weit ueber dem
	# 450-Z.-Limit, daher hier bewusst nur Glue (Muster wie _ui_smoke).
	if OS.get_environment("RAGESPACE_RMB_SELFTEST") != "":
		var rmb_selftest = OVERVIEW_RMB_SELFTEST_SCRIPT.new()
		add_child(rmb_selftest)
		rmb_selftest.run(self, overview_panel)
	# v0.1.6.75: Env-gated Exit-Preview (simulierte Telemetrie-Szenarien
	# gegen DIESELBE State-Machine; Tasten 1-4/R) + Exit-Selftest (Muster
	# Warp-HUD-Selftest: .new() -> run(); main.gd bleibt Glue-only).
	if OS.get_environment("RAGESPACE_WARP_EXIT_PREVIEW") != "":
		var warp_exit_preview = WARP_EXIT_PREVIEW_SCRIPT.new()
		add_child(warp_exit_preview)
		warp_exit_preview.setup()
	if OS.get_environment("RAGESPACE_WARP_EXIT_SELFTEST") != "":
		var warp_exit_selftest = WARP_EXIT_SELFTEST_SCRIPT.new()
		var warp_exit_errors: int = warp_exit_selftest.run()
		if warp_exit_errors != 0:
			push_warning("RageSpace: Warp-Exit-Selftest fehlgeschlagen.")


func _exit_tree() -> void:
	# Reihenfolge: erst Netzwerk-Verbindung trennen, dann Server-Prozess
	# beenden (stop_server ist idempotent; _exit_tree laeuft auch bei
	# headless --quit-after, wo kein WM_CLOSE_REQUEST feuern kann).
	if network.is_server_connected():
		network.disconnect_from_server()
	server_launcher.stop_server()


func _process(delta: float) -> void:
	_handle_gameplay_actions()
	flight_input_controller._send_flight_input_if_connected(delta)
	camera_orbit_controller._update_orbit_state()
	if _orbiting:
		camera_orbit_controller._update_orbit_camera()
	else:
		camera_orbit_controller._update_chase_camera(delta)
	space_objects_controller._update_mining_beam()
	space_objects_controller._update_aim_overlay()
	main_hud_controller._update_hud()
	_update_celestial_bodies()
	_update_space_structures()
	_warp_exit_tick()


## v0.5.4 (Prompt 5.5): verarbeitete Einmal-Aktionen aus der
## konfigurierbaren Belegung (Steuerungs-Menü, F1). Laeuft pro Frame;
## solange ein modales Fenster offen ist, wird nichts verarbeitet.
func _handle_gameplay_actions() -> void:
	# F1 toggelt das Steuerungs-Menü (ueberall, auch aus dem Fitting).
	if CONTROLS.is_action_just_pressed("open_controls_menu"):
		if controls_menu.visible:
			controls_menu.close_menu()
		elif not fitting_window.visible:
			flight_input_controller._set_mouse_flight(false)
			controls_menu.open_menu()
		return
	# v0.1.5.6 (Prompt 5.7): Cruise-Haltezustand spiegeln — bewusst VOR den
	# Modal-Guards, damit ein verpasstes Loslassen Cruise nicht hängen lässt.
	flight_input_controller._sync_cruise_input()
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
			flight_input_controller._set_mouse_flight(false)
			overview_panel.open_window()
	# v0.1.6.28 (Roadmap 6.8c): Ctrl+Space ist der cancel_warp-Akkord. Godot
	# matcht Aktionen non-exact, daher feuerte Ctrl+Space ZUSAETZLICH die
	# schlichte Space-Bindung hier. Bei gehaltenem Ctrl also ueberspringen.
	if CONTROLS.is_action_just_pressed("toggle_mouse_flight") and not Input.is_key_pressed(KEY_CTRL):
		flight_input_controller._set_mouse_flight(not _mouse_flight_active)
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
			# v0.1.6.51 (Roadmap 6.9b): Weapon-Timer-Spiegel fuer den HUD-
			# Countdown (lokale Naeherung; die Autoritaet hat der Server).
			_last_fire_ticks_ms = Time.get_ticks_msec()
			print("RageSpace: Feuerbefehl gesendet (Salve).")
		else:
			push_warning("RageSpace: Feuerbefehl nicht gesendet (keine Verbindung?).")
	# v0.1.6.28 (Roadmap 6.8c): laufenden Timed-Warp abbrechen (Ctrl+Space).
	# Expliziter Ctrl-Check: non-exact Matching wuerde reines Space sonst
	# ebenfalls als Akkord werten. Der Server ist idempotent (kein laufender
	# Warp = No-op); der Abbruch endet mit Idle-Telemetrie (FX/HUD aus).
	if CONTROLS.is_action_just_pressed("cancel_warp") and Input.is_key_pressed(KEY_CTRL):
		overview_panel._request_cancel_warp()


# ---------------------------------------------------------------------------
# v0.5.4 (Prompt 5.5): Freelancer-Steuerung — Maus-Flug (Twin-Stick),
# Orbit-Kamera, Bergbau-Strahl und Ziel-Overlay.
# ---------------------------------------------------------------------------

## v0.1.6.30: Das Zeilen-Kontextmenue ist offen — RMB gehoert dann dem Menue
## (das Menue kann ausserhalb der Panel-Box liegen, z. B. am unteren Rand).
func _overview_menu_open() -> bool:
	return overview_panel != null and overview_panel.is_context_menu_open()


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
				# v0.1.6.68 (Nutzer 31.12.): Bereich [0, 1] — Rad runter =
				# bremsen/auf 0 fahren, niemals negativ (S ist reine Bremse,
				# kein Rueckwaertsschub).
				_throttle = clampf(_throttle + direction * WHEEL_THROTTLE_STEP, 0.0, 1.0)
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
			main_hud_controller._update_aim_reticle(motion.relative)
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
				# v0.1.6.61 (Prompt 6.61): Doppelklick = Anflug-Autopilot
				# auf Schiff/Asteroid/Wrack/Leerraum (statt erneutem Lock).
				if button.double_click:
					if not _mouse_flight_active:
						space_objects_controller._on_space_double_click()
				elif not _mouse_flight_active:
					space_objects_controller._pick_target_at_cursor()
		return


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
	space_objects_controller._sync_asteroids(snapshot.get("asteroids", []))
	space_objects_controller._sync_wrecks(snapshot.get("wrecks", []))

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
	# v0.1.6.53 (Roadmap 6.9d): Systemwechsel-Statuszeile — Vorher-/
	# Nachher-Diff der Snapshot-system_id. WHY Skip bei
	# _prev_system_id == "": der erste (Connect-)Snapshot ist der
	# Startzustand, kein Wechsel — sonst staende beim Verbinden sofort
	# "Systemwechsel: ..." im HUD.
	var new_system_id := str(snapshot.get("system_id", ""))
	if _prev_system_id != "" and new_system_id != _prev_system_id:
		_system_change_status = LOCALES.t("hud.warp.system_change", [main_hud_controller.system_name(new_system_id)])
		_system_change_status_until_ms = Time.get_ticks_msec() + 4000
	_prev_system_id = new_system_id
	# v0.1.6.55 (Roadmap 6.9e): System-Info-Panel aus dem Snapshot speisen
	# (system_id/zone_id-Diff -> Zeilen-Refresh; Tor-Anzahl per 1-s-Timer).
	if _system_info_hud != null:
		_system_info_hud.feed_snapshot(snapshot)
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
	# v0.1.6.69 (Prompt 6.69): Cockpit-HUD mit Snapshot + Template-
	# Limitspeed fuer das Velocity-Prozent speisen. Template-ID aus dem
	# eigenen Snapshot-Eintrag (`ship_template_id`); Bridge-Lookup pro
	# Template gecached (Snapshot = 30 Hz, wiederholten Lookup vermeiden).
	var own_template_id := str(_own_hp.get("ship_template_id", ""))
	if own_template_id != _own_template_id:
		_own_template_id = own_template_id
		_own_max_speed_m_s = network.get_ship_max_speed_m_s(own_template_id)
	cockpit_hud.feed_snapshot(snapshot, own_entity_id, _own_max_speed_m_s)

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
			followed_pos = main_hud_controller._absolute_position_f64(ships.find_key(followed_ship))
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
	# v0.1.6.51 (Roadmap 6.9b): Weapon-Timer-Spiegel zuruecksetzen.
	_last_fire_ticks_ms = 0
	# v0.1.6.52 (Roadmap 6.9c): Sprungtor-Jump-Zustaende verwerfen
	# (pending-Sprung + Ablehnungs-Statuszeile).
	if _stargate_jump_controller != null:
		_stargate_jump_controller.reset()
	# v0.1.6.53 (Roadmap 6.9d): Schwarzblenden-Sequenz hart beenden + den
	# system_id-Spiegel zuruecksetzen — der naechste (Re-)Connect-Snapshot
	# ist wieder ein Initial-Snapshot (keine Systemwechsel-Zeile beim
	# Wiederverbinden).
	if _jump_screen_controller != null:
		_jump_screen_controller.abort()
	_prev_system_id = ""
	_system_change_status = ""
	# v0.1.6.55 (Roadmap 6.9e): System-Info-Panel verbergen (Trennung).
	if _system_info_hud != null:
		_system_info_hud.clear()
	# v0.1.6.28 (Roadmap 6.8c): Warp-Zustaende zuruecksetzen (Trennung):
	# FX aus (FOV restore) + HUD-Panel schliessen (idle = kein Zeichenlauf).
	# v0.1.6.47 (6.8s): Warp-Zielzeile mitgeloescht.
	_warp_status = ""
	if warp_fx != null:
		warp_fx.stop_effect()
	# v0.1.6.75: Exit-State-Machine vollstaendig zuruecksetzen (Disconnect
	# waehrend eines Warps/Exits darf keinen Zustandueberlauf hinterlassen).
	if warp_exit_sm != null:
		warp_exit_sm.reset()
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
	flight_input_controller._set_mouse_flight(false)
	fitting_window.open_window(str(followed_ship.template_id))


## v0.1.6.90 (Roadmap 6.6u): Sprachwechsel aus dem Einstellungs-Menü (UI-Tab)
## — offene Fenster live nachtexten. Overview/Fitting bauen ihre statischen
## Texte erst beim naechsten Oeffnen neu; das Menü emittiert `language_changed`.
func _on_controls_language_changed() -> void:
	if overview_panel != null and overview_panel.visible:
		overview_panel._refresh()
	if fitting_window != null and fitting_window.visible:
		fitting_window._refresh_static_texts()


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


## v0.1.6.95 (Roadmap 6.10): Uebersichts-Zeile per Doppelklick zum Anflug
## angefordert. Der analoge Throttle (6.68: haelt beim Loslassen) wird hier
## zurueckgesetzt, BEVOR der naechste FlightInput das Alt-Statement senden
## wuerde — der Server bricht einen laufenden Anflug bei thrust != 0 ab
## (net/dispatch.rs). Die Signal-Kette laeuft synchron im Input-Event, der
## Reset landet damit vor dem FlightInput-Send dieses Frames. Nebeneffekt
## (dokumentiert, gewollt): Bei Server-Ablehnung ("Ziel bereits < 500 m")
## bremst das Schiff statt zu gleiten; W halten ramped den Throttle wieder
## hoch = Manual-Override.
func _on_approach_requested(target_name: String) -> void:
	_throttle = 0.0
	print("RageSpace: Anflug '%s' angefordert — Throttle zurueckgesetzt." % target_name)


## v0.1.6.53 (Roadmap 6.9d): Das Uebersichts-Panel forderte "Springen" an —
## Doppel-Sprung-Schutz (Schwarzblende laeuft bereits?) und dann Sprung-
## anfrage an den Sprungtor-Controller + Start der Schwarzblenden-Sequenz.
## WHY Start bei Klick (nicht bei WarpResult): Der Server teleportiert
## sofort bei Aktivierung (6.9a); der Snapshot-Switch wäre vor dem
## Ergebnis-Eingang sichtbar — die Blendung muss FRÜHER laufen als die
## Quittung.
func _on_jump_requested(gate_id: String) -> void:
	if _jump_screen_controller != null and _jump_screen_controller.is_active():
		return  # Sequenz laeuft — kein Doppel-Sprung.
	_stargate_jump_controller.request_jump(gate_id)
	if _jump_screen_controller != null:
		_jump_screen_controller.begin()


## Serverantwort auf Warp-/Align-Befehle (Bridge-Signal warp_result_received;
## Quittung fuer warp_to_target/warp_to_object/warp_to_position/align_to_*/cancel_warp).
## Zeigt die Meldung 4 s lang im HUD (gleiche Rolle wie _on_combat_result).
## Ein Abbruch (Ctrl+Space) endet dagegen ueber Idle-Telemetrie, nicht hier.
func _on_warp_result(success: bool, message: String) -> void:
	print("RageSpace: WarpResult ok=%s (%s)." % [success, message])
	# v0.1.6.52 (Roadmap 6.9c): pending-Sprungtor-Sprung? Der Controller
	# konsumiert die Quittung (klassifizierte Ablehnungs-Statuszeile);
	# true = verbraucht, die generischen Warp-Zeilen unten ueberspringen.
	# v0.1.6.53 (Roadmap 6.9d): konsumierte Quittung + Ablehnung => die
	# Schwarzblenden-Sequenz hart beenden (sonst bliebe der Screen bis zu
	# 5,6 s dunkel, obwohl gar nicht gesprungen wurde).
	# Explizite Annotation: _stargate_jump_controller ist ungetypt, die
	# Methoden-Kette ist fuer den Compiler Variant — `:=` koennte den Typ
	# nicht inferieren (Parse-Fehler; Muster 6.8t/6.8s-Typannotationen).
	var jump_receipt_consumed: bool = _stargate_jump_controller != null and _stargate_jump_controller.handle_warp_result(success, message)
	if jump_receipt_consumed:
		if not success and _jump_screen_controller != null:
			_jump_screen_controller.abort()
		return
	# v0.1.5.5 (Prompt 5.6): nur der sichtbare Prefix kommt aus der
	# Locale-Tabelle; `message` selbst ist ein Server-Text (Deutsch).
	if success:
		_warp_status = LOCALES.t("hud.warp.result_ok")
	else:
		_warp_status = LOCALES.t("hud.warp.result_rejected", [message])
	_warp_status_until_ms = Time.get_ticks_msec() + 4000


## Laufende Warp-Telemetrie (Bridge-Signal warp_telemetry_received, ~5 Hz):
## speist das Warp-HUD (Phase/Tempo/Distanz/Fortschritt). v0.1.6.75
## (Prompt warp_exit_telemetry): Die Warp-FX-Schaltung läuft NICHT mehr
## direkt hier ("jede aktive Phase => start_effect"), sondern über die
## Exit-State-Machine (warp_exit_sm.feed unten): der visuelle Exit feuert
## erst, wenn Server-Telemetrie den Dropout nach Warp-Tempo bestätigt
## (plus EXIT_DELAY_S Verzögerung). Die Wanduhr-Kopplung aus 6.71.1 weicht
## der externen Zeitbasis (warp_fx.external_timing) — WHY: bei
## distanzabhängig langer Warpdauer landete der Exit-Blitz weit nach dem
## echten Dropout. `progress` bleibt HUD-Datenquelle (feed() unten).
func _on_warp_telemetry(phase: String, speed_mps: float, remaining_m: float, progress: float) -> void:
	if warp_hud != null:
		warp_hud.feed(phase, speed_mps, remaining_m, progress)
	# v0.1.6.75: FX-Schaltung über die Exit-State-Machine (siehe Kopf).
	if warp_exit_sm != null:
		warp_exit_sm.feed(phase, speed_mps, Time.get_ticks_msec() * 0.001)


## v0.1.6.75 (Prompt warp_exit_telemetry): Exit-State-Machine pro Frame
## takten + FX-Glue. feed() trifft nur ~5 Hz + sofort bei Phasenwechseln;
## die Rampen (Buildup/Cooldown/Exit-Sequenz) brauchen Frame-Genauigkeit
## für weiche Blitze. consume_stop() ist der Einmal-Vertrag: stop_effect()
## genau einmal nach der Exit-Sequenz ODER beim Stale-Abbruch
## (CancelWarpCommand sendet keine End-Telemetrie).
func _warp_exit_tick() -> void:
	if warp_exit_sm == null or warp_fx == null:
		return
	warp_exit_sm.tick(Time.get_ticks_msec() * 0.001)
	if warp_exit_sm.is_active():
		warp_fx.start_effect()
		warp_fx.streak_progress = warp_exit_sm.t_frac()
	elif warp_exit_sm.consume_stop():
		warp_fx.stop_effect()
		warp_fx.streak_progress = 0.0
