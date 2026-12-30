extends RefCounted
## Geteilte Einheiten-Formatierung (Prompt 6.7, v0.1.6.12) — Distanz und
## Tempo fuer Cockpit-HUD und Uebersichts-Panel. Die Distanz-Formatierung
## wurde aus overview_model.gd hierher extrahiert (Dateilimit 450 Zeilen,
## .clinerules); overview_model.gd delegiert weiter (1-zeilige FuSSs-
## funktionen bleiben dort fuer Panel + Selbst-Test stabil).
##
## Zwei-Ebenen-Regel: Formatierung passiert NACH der f64-Distanzberechnung
## (reine Anzeige, keine Physik). Locale-Schluessel: overview.dist_* fuer
## Distanz, hud.speed_* fuer Tempo.
##
## v0.1.6.66 (Prompt 6.66, User-Wunsch 6.10): Tempo bekommt einen EIGENEN
## AU-Schwellwert (SPEED_AU_THRESHOLD_MPS = 0,001 AU/s) + adaptive AU/s-
## Nachkommastellen — die Warpphase zeigt keine langen km/s-Rohzahlen mehr.
##
## Kein `class_name` (headless-freundlich, Muster wie locales.gd).

const LOCALES := preload("res://scripts/locales.gd")

## Astronomische Einheit in Metern (Spiegel von ragespace_shared::space).
const AU_M := 149_597_870_700.0
## Untergrenze fuer das AU-Format: 0,1 AU (ROADMAP 6.6).
const AU_THRESHOLD_M := 0.1 * AU_M
## Untergrenze fuer das km-Format (darunter Meter).
const KM_THRESHOLD_M := 10_000.0
## Untergrenze fuer das km/s-Format (darunter m/s).
const SPEED_KM_THRESHOLD_MPS := 1_000.0
## Untergrenze fuer das AU/s-Format (v0.1.6.66): EIGENER Tempo-Schwellwert,
## getrennt von der Distanz-Schwelle AU_THRESHOLD_M (0,1 AU — fuer die
## Distanz unveraendert, User-Bestaetigung: kein Laengen-Problem dort).
## Balancing 0,001 AU/s ~= 149.598 km/s: darunter bleibt die km/s-Anzeige
## mit Hoechstwert ~149.598 km/s ("149597.8 km/s") noch kompakt; darueber
## uebernimmt AU/s mit adaptiven Nachkommastellen ("0.004 AU/s" ... "3 AU/s")
## — dort lagen die vom User beanstandeten 7+stelligen km/s-Rohzahlen
## (Warp-Acceleration bis ~15M km/s). Ein hoeherer Schwellwert waere zu
## spaet: die 3-AU/s-Cruise des Default-WarpProfils wird im
## Accelerationsteil schnell erreicht.
const SPEED_AU_THRESHOLD_MPS := 0.001 * AU_M


## Feste Einheiten-Reihenfolge (ROADMAP 6.6): AU -> km -> m, keine
## Schwellen-Luecken. Aus overview_model.gd extrahiert (6.7).
static func format_distance(meters: float) -> String:
	if meters >= AU_THRESHOLD_M:
		return LOCALES.t("overview.dist_au", [meters / AU_M])
	if meters >= KM_THRESHOLD_M:
		return LOCALES.t("overview.dist_km", [meters / 1000.0])
	return LOCALES.t("overview.dist_m", [meters])


## Tempo-Format mit fester Reihenfolge (ROADMAP 6.7: m/s -> km/s -> AU/s;
## v0.1.6.66: AU/s-Grenze ist EIGEN — SPEED_AU_THRESHOLD_MPS (0,001 AU/s),
## nicht die Distanz-Schwelle AU_THRESHOLD_M — + adaptive Nachkommastellen):
## >= 0,001 AU/s -> AU/s, >= 1 km/s -> km/s, sonst m/s.
static func format_speed(mps: float) -> String:
	if mps >= SPEED_AU_THRESHOLD_MPS:
		return LOCALES.t("hud.speed_au", [_format_au_number(mps / AU_M)])
	if mps >= SPEED_KM_THRESHOLD_MPS:
		return LOCALES.t("hud.speed_km", [mps / 1000.0])
	return LOCALES.t("hud.speed_m", [mps])


## AU/s-Zahl mit adaptiven Nachkommastellen (v0.1.6.66): maximal 3 Stellen,
## nachgestellte Nullen entfallen ("0.001" / "0.004" / "0.1" / "3"). WHY
## Helper statt Locale-Wert: locales.gd t() kann nur `text % args` mit
## festen Platzhaltern (z. B. %.2f) — eine adaptive Dezimalzahl kann kein
## Locale-Wert ausdruecken, daher hier minimal vorformatiert und als
## %s-Parameter eingesetzt (Key hud.speed_au = "%s AU/s"; de/en-JSON +
## Cockpit-Fallback-Paritaet).
static func _format_au_number(value_au: float) -> String:
	var text := "%.3f" % value_au
	text = text.rstrip("0")
	if text.ends_with("."):
		text = text.substr(0, text.length() - 1)
	return text