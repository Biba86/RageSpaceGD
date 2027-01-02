extends RefCounted
## Selbsttest-Orchestrierung des Uebersichts-Panels (v0.1.6.94
## Zeilenbudget-Split) — 1:1 aus dem _ready-Block von overview_panel.gd
## ausgelagert (Dateilimit < 450; gleicher Grund wie der Datei-Split von
## window_chrome_selftest.gd). Aktiv nur bei Env
## RAGESPACE_OVERVIEW_SELFTEST (Panel::_ready wartet hier via await).
##
## Die Panel-Mitglieder werden direkt angesteuert (GDScript-Privat ist
## Konvention, keine Sperre — Muster wie overview_rmb_selftest.gd).
##
## Kein `class_name` (headless-freundlich).

const WINDOW_CHROME_SELFTEST_SCRIPT := preload("res://scripts/window_chrome_selftest.gd")
const WINDOW_LAYOUT_SELFTEST_SCRIPT := preload("res://scripts/window_layout_selftest.gd")


## Einstieg aus overview_panel.gd::_ready. Bewusst STATIC func (das Panel
## preloadet dieses Skript — `await RUNNER.run(self)` braucht keinen
## Instance). Coroutine: wartet Frames, damit global_position nach dem
## Layout valide ist (6.11).
static func run(panel) -> void:
	# uebt die Panel-Pfade headless (Zeilenbau, Tabs, Menue, oeffnen/schliessen).
	if panel._model.self_test() != 0:
		push_warning("RageSpace: Overview-Selftest fehlgeschlagen.")
	if panel._window_chrome != null:
		# Chrome-Selftest ist eine Coroutine (wartet Frames, damit
		# global_position nach dem Layout valide ist; 6.11) und lebt
		# seit dem Datei-Split in window_chrome_selftest.gd.
		panel._layout_cache_suspended = true
		var chrome_selftest := WINDOW_CHROME_SELFTEST_SCRIPT.new()
		chrome_selftest.setup(panel._window_chrome, panel)
		var chrome_errors: int = await chrome_selftest.run()
		panel._layout_cache_suspended = false
		if chrome_errors != 0:
			push_warning("RageSpace: Overview-Chrome-Selftest fehlgeschlagen.")
		# v0.1.6.87 (UI-Fahrplan Schritt 4a): Layout-Cache-Selbsttest (Env
		# RAGESPACE_LAYOUT_SELFTEST) — nach dem Chrome-Selbsttest; die
		# Isolation (Datei + Memory) gehoert in window_layout_selftest.gd.
		if OS.get_environment("RAGESPACE_LAYOUT_SELFTEST") != "":
			var layout_selftest := WINDOW_LAYOUT_SELFTEST_SCRIPT.new()
			layout_selftest.setup(panel)
			var layout_errors: int = await layout_selftest.run()
			if layout_errors != 0:
				push_warning("RageSpace: Layout-Selftest fehlgeschlagen.")
	panel.open_window()
	panel.close_window()
	# WHY bedingtes Re-Open (v0.1.6.54): im kombinierten Lauf
	# (RAGESPACE_RMB_SELFTEST=1) haengt der RMB-Selbsttest parallel in
	# main._ready und wartet auf Zeilen — feed_snapshot() fuettert nur bei
	# Sichtbarkeit. Das obige close_window() (Bestands-Verhalten fuer den
	# Einzel-Lauf) liesse seinen Zeilen-Wait verhungern ("keine Zeilen
	# nach 15000 ms", v0.1.6.53-Bekannterbefund) — bei gesetztem RMB-Flag
	# bleibt das Panel deshalb offen.
	if OS.get_environment("RAGESPACE_RMB_SELFTEST") != "":
		panel.open_window()