extends RefCounted
## v0.1.6.73 (Prompt cinematic_plasma, Section 8): PURE visuelle Layer-
## Gewichte auf GEMEINSAMER Zeitbasis t_frac — keine voneinander
## unabhaengigen, unkoordinierten Effekt-Timer (Section 8).
## warp_fx_hull() (warp_fx.gd) bleibt die ZENTRALE AUTORITAET fuer die
## Effektintensitaet; diese Gewichte formen die einzelnen Layer
## (Portal/Plasma/Filamente/Streaks/Blitze) auf die Referenz-Timeline
## (warptunnel.mp4 = 10,125 s, normiert auf t_frac):
##
## | t_frac      | Effekt (Section-8-Matrix)                     |
## |-------------|-----------------------------------------------|
## | 0,00-0,10   | Aufbau des Energieportals (Portal steigt)     |
## | 0,10-0,175  | Verdichtung + Ausdehnung des Plasmas          |
## | 0,175-0,21  | Erster HDR-Eintrittsblitz (flash1-Peak)       |
## | 0,21-0,75   | Vollstaendig ausgebildeter Warp-Tunnel        |
## | 0,75-0,825  | Zweiter HDR-Austrittsblitz (flash2-Peak)      |
## | 0,825-0,95  | Aufloesung von Plasma + Streaks               |
## | 0,95-1,00   | Uebergang zum normalen Weltraum (alle = 0)    |
##
## Alle Funktionen sind PURE (headless-testbar; Selftest-Checks
## (16)-(18)): t_frac ausserhalb (0,1) => 0 (idle/done/Abbruch),
## Rueckgabe 0..1. Die Filamente behalten ein schwaches Rest-Leben
## (~0,15) bis ~0,97 (Referenz-Frame 8,8 s: feine Filament-Reste vor
## der klaren Planeten-Ansicht).
##
## Kein `class_name` (headless-freundlich, Konvention warp_fx.gd).

## Portal (Layer D): Aufbau 0-0,10, Halt bis Blitz 1, Auslauf bis
## 0,26; kleiner Exit-Echo 0,83-0,96 (organische Aufloesung beim
## Warp-Austritt, Section 4D — keine geschlossene Scheibe, Zentrum
## bleibt offen).
const PORTAL_RISE_END := 0.10
const PORTAL_HOLD_END := 0.175
const PORTAL_FADE_END := 0.26
const PORTAL_ECHO_START := 0.83
const PORTAL_ECHO_PEAK := 0.87
const PORTAL_ECHO_END := 0.96
const PORTAL_ECHO_LEVEL := 0.25

## Plasma (Layer A): startet mit dem Verdichtungsfenster (0,10-0,175,
## Section-8-Matrix), laeuft bis 0,825 und lost sich mit der Matrix
## auf (0,825-0,95). Die DUNKEN ZWISCHENRAUME zwischen den Wolken
## sind STRUKTURELL (Wolken-Maske im Shader, Section 4A), nicht
## gewichtet.
const PLASMA_RISE_START := 0.10
const PLASMA_RISE_END := 0.175
const PLASMA_DISSOLVE_START := 0.825
const PLASMA_DISSOLVE_END := 0.95

## Filamente (Layer B): bauen mit dem Tunnel auf (0,12-0,21),
## Auslauf 0,84-0,94 + schwaches Rest-Leben bis 0,97 (Referenz:
## feine Filament-Reste bei 8,8 s).
const FILAMENT_RISE_START := 0.12
const FILAMENT_RISE_END := 0.21
const FILAMENT_DISSOLVE_START := 0.84
const FILAMENT_DISSOLVE_END := 0.94
const FILAMENT_REMNANT := 0.15

## Streaks (Layer C): Anstieg mit dem Portal-Aufbau (0-0,10), Auslauf
## 0,825-0,93 (die quadratische Huelle-Abdecay deckt 0,825-1,0 mit
## ab — Produkt bleibt weich).
const STREAK_RISE_END := 0.10
const STREAK_DISSOLVE_START := 0.825
const STREAK_DISSOLVE_END := 0.93

## Blitze (Layer E): Attack/Halt/Fade-Fenster um die Matrix-Fenster
## (0,175-0,21 / 0,75-0,825) — die Peaks liegen INSIDE der
## Matrix-Fenster (Selftest-Check 17). Blitz 1 weiss-cyan, Blitz 2
## weiss-violett (Section 4E); einzeln an den Screen-Layer gespiesst,
## combined ueber flash_intensity (cap_eff-Freigabe).
const FLASH1_ATTACK_START := 0.155
const FLASH1_ATTACK_END := 0.19
const FLASH1_HOLD_END := 0.21
const FLASH1_FADE_END := 0.28
const FLASH2_ATTACK_START := 0.735
const FLASH2_ATTACK_END := 0.78
const FLASH2_HOLD_END := 0.825
const FLASH2_FADE_END := 0.90


## Energie-Portal-/Wirbel-Gewicht (Layer D) — Fenster s. Konstanten
## oben. Eintritt: smoothstep-Anstieg 0-0,10, Halt bis 0,175, Auslauf
## bis 0,26 (Blitz 1 übernimmt). Exit-Echo: schwacher zweiter Gipfel
## (0,25) 0,83-0,96 fuer die organische Aufloesung beim Austritt.
static func portal_intensity(t: float) -> float:
	if t <= 0.0 or t >= 1.0:
		return 0.0
	var entrance := smoothstep(0.0, PORTAL_RISE_END, t)
	if t > PORTAL_RISE_END:
		entrance *= 1.0 - smoothstep(PORTAL_HOLD_END, PORTAL_FADE_END, t)
	var echo := PORTAL_ECHO_LEVEL * smoothstep(PORTAL_ECHO_START, PORTAL_ECHO_PEAK, t) * (1.0 - smoothstep(PORTAL_ECHO_PEAK, PORTAL_ECHO_END, t))
	return clampf(maxf(entrance, echo), 0.0, 1.0)


## Deep-Plasma-Feld-Gewicht (Layer A) — 0 waehrend des Portal-Aufbaus
## (Matrix 0,00-0,10), voll in der Cruise, Auslauf mit der Matrix
## (0,825-0,95).
static func plasma_intensity(t: float) -> float:
	if t <= 0.0 or t >= 1.0:
		return 0.0
	var rise := smoothstep(PLASMA_RISE_START, PLASMA_RISE_END, t)
	var dissolve := 1.0 - smoothstep(PLASMA_DISSOLVE_START, PLASMA_DISSOLVE_END, t)
	return clampf(rise * dissolve, 0.0, 1.0)


## Elektrische-Filamente-Gewicht (Layer B) — volle Maske + schwaches
## Rest-Leben (Referenz-Frame 8,8 s: feine Filament-Reste).
static func filament_intensity(t: float) -> float:
	if t <= 0.0 or t >= 1.0:
		return 0.0
	var full := smoothstep(FILAMENT_RISE_START, FILAMENT_RISE_END, t) * (1.0 - smoothstep(FILAMENT_DISSOLVE_START, FILAMENT_DISSOLVE_END, t))
	var remnant := FILAMENT_REMNANT * smoothstep(0.85, 0.89, t) * (1.0 - smoothstep(0.92, 0.97, t))
	return clampf(maxf(full, remnant), 0.0, 1.0)


## Streak-Gewicht (Layer C) — die Huelle traegt die Rampe (Autoritaet,
## Section 8); dieses Gewicht formt den Auslauf (0,825-0,93) fuer den
## sauberen Uebergang zum Weltraum.
static func streak_intensity(t: float) -> float:
	if t <= 0.0 or t >= 1.0:
		return 0.0
	var rise := smoothstep(0.0, STREAK_RISE_END, t)
	var dissolve := 1.0 - smoothstep(STREAK_DISSOLVE_START, STREAK_DISSOLVE_END, t)
	return clampf(rise * dissolve, 0.0, 1.0)


## Generischer Blitz-Puls: smoothstep-Attacke -> Halt ->
## smoothstep-Auslauf. t ausserhalb [atk_start, fade_end] => 0.
static func _flash_pulse(t: float, atk_start: float, atk_end: float, hold_end: float, fade_end: float) -> float:
	if t <= atk_start or t >= fade_end:
		return 0.0
	if t <= atk_end:
		return smoothstep(atk_start, atk_end, t)
	if t <= hold_end:
		return 1.0
	return 1.0 - smoothstep(hold_end, fade_end, t)


## Erster HDR-Eintrittsblitz (weiss-cyan, Layer E) — Peak bei ~0,19
## (INSIDE des Matrix-Fensters 0,175-0,21).
static func flash1_intensity(t: float) -> float:
	return _flash_pulse(t, FLASH1_ATTACK_START, FLASH1_ATTACK_END, FLASH1_HOLD_END, FLASH1_FADE_END)


## Zweiter HDR-Austrittsblitz (weiss-violett, Layer E) — Peak bei
## ~0,79 (INSIDE des Matrix-Fensters 0,75-0,825).
static func flash2_intensity(t: float) -> float:
	return _flash_pulse(t, FLASH2_ATTACK_START, FLASH2_ATTACK_END, FLASH2_HOLD_END, FLASH2_FADE_END)


## Kombiniertes Blitz-Gewicht (treibt cap_eff -> 1.0 in beiden
## Shadern — 6.71.1-Design-Entscheidung: Blitz-Peaks duerfen ueber
## dem Cruise-Cap hinaus).
static func flash_intensity(t: float) -> float:
	return maxf(flash1_intensity(t), flash2_intensity(t))


## Alle Gewichte auf einmal (EIN Dictionary — warp_fx.gd speist es
## pro Frame in die Uniforms BEIDER Shader; Keys = Shader-Uniform-
## Namen). Gemeinsame Zeitbasis t_frac => keine unkoordinierten Timer.
static func all_weights(t: float) -> Dictionary:
	return {
		"portal_intensity": portal_intensity(t),
		"plasma_intensity": plasma_intensity(t),
		"filament_intensity": filament_intensity(t),
		"streak_intensity": streak_intensity(t),
		"flash_intensity": flash_intensity(t),
		"flash1_intensity": flash1_intensity(t),
		"flash2_intensity": flash2_intensity(t),
	}