extends RefCounted
## Fenster-Layout-Zustands-Adapter (UI-Fahrplan Schritt 4a, v0.1.6.87) —
## übersetzt zwischen der Fenster-Chrome (Pixel-Geometrie, window_chrome.gd)
## und der Persistenz-Schicht (ui_layout_config.gd, user://ui_layout.cfg).
## Pure Funktionen, headless deterministisch testbar (window_layout_selftest.gd).
##
## State-Vertrag (Dictionary): `version:int == VERSION`, `x/y/w/h: float`
## in 0..1 (Viewport-Prozent), `pinned: bool`. `minimized` wird bewusst NICHT
## persistiert (Öffnen => Normalzustand; Roadmap-Entscheidung); Bookmarks
## außerhalb des Scopes. Defekt (falsche Version, fehlender Key, non-finit,
## außerhalb 0..1, Typfehler) => sanitise() liefert {} — Aufrufer überspringt
## (Fehlerpfad nur push_warning, nie ERROR: — Headless-Gate).
##
## apply()-Reihenfolge (fix, Plan v2 Punkt 2): normalisierter Zustand ->
## chrome._fixed_state (VOR _fixed_rect_for(vp), das diese Methode liest),
## dann _place_rect(rect), DANACH das Pin-Ziel über den bestehenden
## _toggle_pin() — keine doppelte Pin-Logik (Nebeneffekte Strip/Handles/
## Titelband kommen mit dem Toggle). Idempotent über Ist-Zustands-Prüfung;
## Rounding-Toleranz <= 1 px.
##
## Kein `class_name` (headless-freundlich, Muster wie controls_config.gd).

const VERSION := 1

## Numerische Keys des State (sanitise prüft alle vier; Reihenfolge egal).
const NUM_KEYS := ["x", "y", "w", "h"]


## Validiert/normalisiert (rein): {} bei JEDEM Defekt. Bereich 0..1 =
## Produktions-Invariante (Drag/Resize clampt das Fenster in den Viewport);
## degenerierte Viewports (Headless 64x64 mit MIN_SIZE-Überstand) können
## darüber liegen — beim Lesen ablehnen statt stillschweigend clamping.
static func sanitise(state: Dictionary) -> Dictionary:
	if state.is_empty():
		return {}
	if int(state.get("version", -1)) != VERSION:
		return {}
	var pinned = state.get("pinned")
	if not (pinned is bool):
		return {}
	var out := {"version": VERSION, "pinned": pinned}
	for key in NUM_KEYS:
		var raw = state.get(key)
		if not (raw is float or raw is int):
			return {}
		var num := float(raw)
		if not is_finite(num) or num < 0.0 or num > 1.0:
			return {}
		out[key] = num
	return out


## Aktuelle Chrome-Geometrie als persistierbarer Zustand (Viewport-Prozent +
## pinned; `minimized` gemäß Vertrag). Degenerierter Viewport (<= 0) => {} —
## Aufrufer überspringt das Speichern. Werte dürfen bei degenerierten
## Viewports außerhalb 0..1 liegen (ehrliche Capture); sanitise() filtert
## beim Schreiben.
static func capture(chrome) -> Dictionary:
	var vp: Vector2 = chrome._viewport_size()
	if vp.x <= 0.0 or vp.y <= 0.0:
		return {}
	var fixed: Dictionary = chrome._rect_to_fixed(chrome._current_rect(), vp)
	if fixed.is_empty():
		return {}
	fixed["version"] = VERSION
	fixed["pinned"] = chrome._pinned
	return fixed


## Stellt den gecachten Zustand her (fixe Reihenfolge, siehe Kopf). Ungültiger
## State oder degenerierter Viewport => false (Chrome unberührt). true =
## angewandt; idempotent: doppeltes apply => identischer Zustand (Schritt 3
## prüft das Ist-Target vor dem Toggle).
static func apply(chrome, state: Dictionary) -> bool:
	var clean := sanitise(state)
	if clean.is_empty():
		return false
	var vp: Vector2 = chrome._viewport_size()
	if vp.x <= 0.0 or vp.y <= 0.0:
		return false
	# 1. Fix-State VOR _fixed_rect_for(vp) (die Methode liest _fixed_state).
	chrome._fixed_state = {
		"x": clean["x"],
		"y": clean["y"],
		"w": clean["w"],
		"h": clean["h"],
	}
	# 2. Platzierung: Anker TOP_LEFT + set_panel_size (Clamps; bei Pin synced
	#    _fixed_state aus dem platzierten Rekt — degenerierte Viewports
	#    speichern dann die platzierte Geometrie).
	chrome._place_rect(chrome._fixed_rect_for(vp))
	# 3. Pin-Ziel über den bestehenden Toggle (UI-Nebeneffekte kommen mit);
	#    nur bei Abweichung vom Ist-Zustand (Idempotenz).
	if bool(clean["pinned"]) != chrome._pinned:
		chrome._toggle_pin()
	return true