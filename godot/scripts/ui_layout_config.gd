extends RefCounted
## Client-seitiger Fenster-Layout-Cache (UI-Fahrplan Schritt 4a, v0.1.6.87) —
## persistiert Position/Größe/Pinning pro Fenster nach `user://ui_layout.cfg`
## (ConfigFile, eine Sektion "window:<id>" pro Fenster; Keys
## version/x/y/w/h/pinned).
##
## Bewusst ein reiner Logik-Singleton über `static var`/`static func`,
## geladen per `preload` — NICHT als Autoload (Muster wie controls_config.gd;
## keine project.godot-Änderung, headless-sicher, geteilter Zustand zwischen
## Konsumenten).
##
## Scope (Roadmap-Entscheidung): Geometrie als Viewport-Prozent (0..1) +
## pinned. `minimized` wird NICHT persistiert (Öffnen => Normalzustand);
## Bookmarks (Session-Wissen) außerhalb des Scopes.
##
## Write-Through (Plan v2 Punkt 1): set_window_state() sanitisiert und
## speichert SOFORT (cfg.save) — Konsumenten brauchen keine zweite,
## synchron zu haltende Aufrufstelle. get_window_state() sanitisiert beim
## Lesen; fehlende/korrupte Datei oder teil-Sektion => {} => Aufrufer nutzt
## die Default-Platzierung. Fehlerpfad nur push_warning, nie ERROR:
## (Headless-Gate).
##
## Kein `class_name` (headless-freundlich, Muster wie controls_config.gd).

const CONFIG_PATH := "user://ui_layout.cfg"

const WINDOW_LAYOUT_STATE := preload("res://scripts/window_layout_state.gd")

static var _cfg: ConfigFile = null
static var _loaded := false


## Speicher verwerfen + von Disk neu laden (idempotent; Muster wie
## controls_config.load_config()). Fehlende Datei => Default (leer). Wird vom
## window_layout_selftest für die Memory-Isolation genutzt (dreistufige
## Wiederherstellung, Plan v2 Punkt 5).
static func reset() -> void:
	_loaded = false
	ensure_loaded()


static func ensure_loaded() -> void:
	if _loaded:
		return
	# WHY frisches ConfigFile pro Ladeversuch: Godot 4.8 ConfigFile.load()
	# behaelt ALTE Daten bei Ladefehlern bei (gibt trotzdem OK zurueck) —
	# ein wiederverwendetes _cfg koennte so eine korrupte/leere Datei
	# vortaeuschend mit Altdaten bestehen lassen (Szenario 3, v0.1.6.87-
	# Selbsttest-Befund). Neu pro Call => Reset-Garantie.
	_cfg = ConfigFile.new()
	var err := _cfg.load(CONFIG_PATH)
	_loaded = true
	if err != OK:
		# Erststart (fehlt) oder korrupte Datei: frischer Speicher, kein
		# Error-Spam — der Caller bekommt {} und platziert default.
		_cfg = ConfigFile.new()
		return


## Gespeicherter Zustand pro Fenster ({} = keiner/defekt/fehlende Keys). Beim
## Lesen sanitisiert (window_layout_state.sanitise); Sektion ohne Keys => {}.
static func get_window_state(window_id: String) -> Dictionary:
	ensure_loaded()
	var section := "window:" + window_id
	if not _cfg.has_section(section):
		return {}
	var raw := {
		"version": _cfg.get_value(section, "version", -1),
		"x": _cfg.get_value(section, "x", -1.0),
		"y": _cfg.get_value(section, "y", -1.0),
		"w": _cfg.get_value(section, "w", -1.0),
		"h": _cfg.get_value(section, "h", -1.0),
		"pinned": _cfg.get_value(section, "pinned", null),
	}
	return WINDOW_LAYOUT_STATE.sanitise(raw)


## Write-Through: sanitisiert (Defekt => false, KEIN Write) und speichert
## sofort. true = auf Disk geschrieben. `state` muss VERSION tragen (das
## tut capture()); ConfigFile liefert beim Lesen Ints/Booleans zurück —
## sanitise normalisiert.
static func set_window_state(window_id: String, state: Dictionary) -> bool:
	ensure_loaded()
	var clean := WINDOW_LAYOUT_STATE.sanitise(state)
	if clean.is_empty():
		return false
	var section := "window:" + window_id
	_cfg.set_value(section, "version", clean["version"])
	_cfg.set_value(section, "x", clean["x"])
	_cfg.set_value(section, "y", clean["y"])
	_cfg.set_value(section, "w", clean["w"])
	_cfg.set_value(section, "h", clean["h"])
	_cfg.set_value(section, "pinned", clean["pinned"])
	var err := _cfg.save(CONFIG_PATH)
	if err != OK:
		push_warning("RageSpace: UI-Layout konnte nicht gespeichert werden (%s)." % error_string(err))
		return false
	return true