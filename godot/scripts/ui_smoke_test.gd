extends Node
## UI-Smoke-Test-Controller (v0.4.2: Env RAGESPACE_UI_SMOKE=1) —
## v0.1.6.49 / Roadmap 6.8t Phase 1a: Verbatim-Extrakt aus main.gd
## (Funktionen `_run_ui_smoke_test`, `_ui_smoke_step_fitting`,
## `_ui_smoke_step_combat`, `_ui_smoke_step_done`); Koerper byte-
## identisch — nur die Zugriffe auf main's Variablen/Knoten
## (`followed_ship`, `fitting_window`, `network`, `_lock_nearest_target`)
## sind mit `_main.` praefixiert. Wird in main.gd's `_ready` erzeugt
## (nur wenn RAGESPACE_UI_SMOKE gesetzt ist); die Schritt-Kette laeuft
## ueber SceneTree-Timer (der Controller haengt im SceneTree).

## Main-Szene (Context) — ungetypt (main.gd hat keinen class_name;
## Muster wie overview_rmb_selftest.gd, das main ebenfalls ueber eine
## Instanz-Reference ansteuert).
var _main = null


## Setzt den Context (main.gd) — wird nach dem add_child() aufgerufen
## (Projekt-Muster: .new() -> add_child -> setup).
func setup(main_node) -> void:
	_main = main_node


## Kettet die Smoke-Testschritte: 2 s Bootzeit -> Fitting -> Kampf.
func _run_ui_smoke_test() -> void:
	print("[UI-SMOKE] Smoke-Test aktiv (RAGESPACE_UI_SMOKE=1).")
	var timer := get_tree().create_timer(2.0)
	timer.timeout.connect(_ui_smoke_step_fitting)


## Schritt 1: Fitting-Fenster oeffnen, zwei Module zuweisen, anwenden.
func _ui_smoke_step_fitting() -> void:
	print("[UI-SMOKE] Schritt 1: Fitting-Fenster oeffnen + Module zuweisen + senden.")
	if _main.followed_ship == null:
		print("[UI-SMOKE] FEHLER: kein Schiff im Snapshot.")
		return
	_main.fitting_window.open_window(str(_main.followed_ship.template_id))
	# v0.5.3 (Prompt 5.4): Auto-Check — das Modul des Beispiel-Mods muss
	# im (mod-geladenen) Fitting-Katalog auftauchen (die Bridge liest
	# assets_data/ + mods/ wie der Server).
	var catalog: Array = _main.network.get_module_catalog()
	var heavy_plasma_im_katalog := false
	for catalog_entry in catalog:
		if str(catalog_entry.get("id", "")) == "heavy_plasma_01":
			heavy_plasma_im_katalog = true
			break
	print("[UI-SMOKE] heavy_plasma_01 (Beispiel-Mod) im Fitting-Katalog: %s" % heavy_plasma_im_katalog)
	# Expliziter Typ: fitting_window ist ungetypt (kein class_name), daher
	# kann `:=` den Rueckgabetyp nicht ableiten.
	var ok_laser: bool = _main.fitting_window.assign_module_by_id("laser_01")
	var ok_mining: bool = _main.fitting_window.assign_module_by_id("mining_laser_01")
	print("[UI-SMOKE] laser_01 zugewiesen=%s, mining_laser_01 zugewiesen=%s" % [ok_laser, ok_mining])
	_main.fitting_window.apply_fitting()
	var timer := get_tree().create_timer(2.0)
	timer.timeout.connect(_ui_smoke_step_combat)


## Schritt 2: Ziel-Lock (T-Pfad) + Feuer (G-Pfad) anfordern.
func _ui_smoke_step_combat() -> void:
	print("[UI-SMOKE] Schritt 2: Ziel-Lock + Feuer.")
	_main._lock_nearest_target(-1)
	_main.network.fire_weapons()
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