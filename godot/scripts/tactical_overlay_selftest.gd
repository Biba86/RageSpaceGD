extends RefCounted
## Selbst-Test fuer das Tactical-Radar-Overlay (godot/scripts/tactical_overlay.gd;
## Roadmap 6.7, v0.1.6.25) — Env-Gate RAGESPACE_TACTICAL_SELFTEST in
## tactical_overlay.gd::_ready. Aufruf wie der HUD-Selbst-Test: new() ->
## setup(overlay) -> run(). Wichtig: KEIN Preload von tactical_overlay.gd
## (Zirkel — das Overlay preloads dieses Skript); Konstanten und Funktionen
## werden ueber die Instanz-Referenz erreicht (_overlay.ring_radius_px usw.).
##
## Ausgabeformat stabil: "[TACTICAL-SELFTEST] Fehler: N" (Log-Scraping wie
## bei den Uebersicht-/HUD-Selbst-Tests). Abdeckung: (1) update() ohne
## Verdrahtung ist ein No-op, auch mit Stubb-Panel ohne Ziele (nichts
## crasht, keine Eintraege), (2) ring_radius_px() als pure Funktion:
## monoton steigend, geklemmt auf [20, 180], 0 km = Minimum, negative
## Werte bleiben logarithmisch sicher, (3) Setup-Vertrag: beide Referenzen
## gesetzt, (3b) Startzustand-Vertrag (T2.3/T2.5): frische Instanz startet
## sichtbar (Default AN; der Toggle-Polling-Zweig selbst liegt in main.gd
## und wird im Fensterlauf manuell geprueft).
##
## Kein `class_name` (headless-freundlich).


## Stubb-Panel: liefert eine leere Zielliste (Vertrag von
## get_bracket_targets(), wie ein geschlossenes Uebersichts-Panel).
class StubPanel:
	extends RefCounted

	func get_bracket_targets() -> Array:
		return []


## Die getestete Tactical-Overlay-Instanz (via setup()).
var _overlay = null


func setup(overlay) -> void:
	_overlay = overlay


func run() -> int:
	var errors := 0
	# (1) No-op ohne Verdrahtung (main.gd verdrahtet nach add_child — im
	# Selbst-Test sind beide Referenzen noch null).
	errors += _check(_overlay._panel == null and _overlay._camera == null, "TACTICAL: frische Instanz hat keine Panel-/Kamera-Referenz")
	_overlay.update()
	errors += _check(_overlay._entries.is_empty(), "TACTICAL: update() ohne setup ist ein No-op (keine Eintraege)")
	# (1b) Setup mit Stubb-Panel (keine Ziele): update() laeuft, erzeugt
	# aber keine Eintraege (und ruehrt die Kamera nicht).
	var stub = StubPanel.new()
	var cam := Camera3D.new()
	_overlay._panel = stub
	_overlay._camera = cam
	_overlay.update()
	errors += _check(_overlay._entries.is_empty(), "TACTICAL: update() mit ziellosem Stubb-Panel => keine Eintraege")
	# (3) Setup-Vertrag: beide Referenzen werden gesetzt.
	_overlay.setup(stub, cam)
	errors += _check(_overlay._panel == stub, "TACTICAL: setup() setzt die Panel-Referenz")
	errors += _check(_overlay._camera == cam, "TACTICAL: setup() setzt die Kamera-Referenz")
	# (3b) Startzustand-Vertrag (T2.3/T2.5): sichtbar = Default AN.
	errors += _check(_overlay.visible, "TACTICAL: Overlay startet sichtbar (Default AN)")
	cam.free()
	_overlay._panel = null
	_overlay._camera = null
	# (2) ring_radius_px(): Klemmung, Monotonie, striktes Steigen unterhalb
	# der Klemmung, Logarithmus-Sicherheit bei null/negativen Werten.
	errors += _check(_overlay.ring_radius_px(0.0) == _overlay.RING_MIN_PX, "TACTICAL: ring_radius_px(0 km) = RING_MIN_PX (20)")
	errors += _check(_overlay.ring_radius_px(1.0e9) == _overlay.RING_MAX_PX, "TACTICAL: ring_radius_px(far) = RING_MAX_PX (180)")
	errors += _check(_overlay.ring_radius_px(-5.0) == _overlay.RING_MIN_PX, "TACTICAL: ring_radius_px(negativ) => geklemmt auf Minimum")
	var samples := [0.0, 0.5, 1.0, 2.0, 5.0]
	var monotonic := true
	var strict := true
	for i in range(1, samples.size()):
		var before: float = _overlay.ring_radius_px(samples[i - 1])
		var after: float = _overlay.ring_radius_px(samples[i])
		monotonic = monotonic and after >= before
		strict = strict and after > before
	errors += _check(monotonic, "TACTICAL: ring_radius_px ist monoton steigend")
	errors += _check(strict, "TACTICAL: ring_radius_px steigt streng unterhalb der Klemmung (0..5 km)")
	print("[TACTICAL-SELFTEST] Fehler: %d" % errors)
	return errors


func _check(condition: bool, label: String) -> int:
	if not condition:
		print("[TACTICAL-SELFTEST] FEHLER: %s" % label)
		return 1
	return 0