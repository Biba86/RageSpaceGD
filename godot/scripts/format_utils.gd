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


## Feste Einheiten-Reihenfolge (ROADMAP 6.6): AU -> km -> m, keine
## Schwellen-Luecken. Aus overview_model.gd extrahiert (6.7).
static func format_distance(meters: float) -> String:
	if meters >= AU_THRESHOLD_M:
		return LOCALES.t("overview.dist_au", [meters / AU_M])
	if meters >= KM_THRESHOLD_M:
		return LOCALES.t("overview.dist_km", [meters / 1000.0])
	return LOCALES.t("overview.dist_m", [meters])


## Tempo-Format mit fester Reihenfolge (ROADMAP 6.7: m/s -> km/s -> AU/s):
## >= 0,1 AU/s -> AU/s, >= 1 km/s -> km/s, sonst m/s.
static func format_speed(mps: float) -> String:
	if mps >= AU_THRESHOLD_M:
		return LOCALES.t("hud.speed_au", [mps / AU_M])
	if mps >= SPEED_KM_THRESHOLD_MPS:
		return LOCALES.t("hud.speed_km", [mps / 1000.0])
	return LOCALES.t("hud.speed_m", [mps])