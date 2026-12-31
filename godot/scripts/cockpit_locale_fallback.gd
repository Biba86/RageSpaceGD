extends RefCounted
## Built-in Cockpit-HUD-Texte (Prompt 6.7, v0.1.6.12) — Fallback-Tabelle,
## falls die Basis-JSONs (`assets_data/locales/*.json`) fehlen/defekt sind.
## locales.gd merged diese Tabelle NACH den JSON-Tabellen (Muster wie
## overview_locale_fallback.gd, Prompt 6.6). WICHTIG: Das Merge ueberschreibt
## (merge(..., true)) — die Werte hier MUSS die JSON-Paritaet behalten
## (Selbst-Test prueft das), sonst laeuft die Fallback-Kopie ins Leere.
##
## Kein `class_name` (headless-freundlich, gleiches Muster wie locales.gd).

## Einmalige Kopie pro Sprache (wird von locales.gd per merge gefuettert).
static var _applied: Dictionary = {}

## v0.1.6.71 (Prompt warptunnel): zusaetzlich die Labels der drei
## Warp-FX-Grafikoptionen (controls.opt.warp_fx_*) — Paritaet 4/4 mit
## de.json/en.json wie hud.speed_pct (6.66/6.69-Präzedenz). Sortierung
## bleibt ASCII-alphabetisch (controls.* vor hud.*).
const TABLES := {
	"de": {
		"controls.opt.warp_fx_4k_sharp": "Warp-Streaks 4K-scharf",
		"controls.opt.warp_fx_alpha_cap": "Warp-Effekt Deckkraft",
		"controls.opt.warp_fx_enabled": "Warp-Effekt (Streaks) aktiv",
		"hud.bar_armor": "ARM",
		"hud.bar_hull": "HUL",
		"hud.bar_power": "PWR",
		"hud.bar_shield": "SHO",
		"hud.bar_systems": "SYS",
		"hud.sensors_distance": "Distanz: %s",
		"hud.sensors_header": "ZIELSENSOREN",
		"hud.sensors_none": "Kein Ziel gesperrt",
		"hud.sensors_speed": "Tempo: %s",
		"hud.sensors_type": "Typ: %s",
		"hud.speed_au": "%s AU/s",
		"hud.speed_km": "%.1f km/s",
		"hud.speed_m": "%.0f m/s",
		"hud.speed_pct": "Tempo %d %%",
		"hud.tactical_locked": "GESPERRT",
		"hud.tactical_range": "Reichweite",
		"hud.thrust": "Schub",
		"hud.thrust_active": "aktiv",
		"hud.thrust_cooldown": "lädt ab",
		"hud.thrust_ready": "bereit",
		"hud.thrust_spool": "lädt auf",
		"hud.velocity": "Tempo",
		"hud.warp.gate_out_of_range": "✗ Sprungtor außer Reichweite (%s > %s)",
		"hud.warp.gate_weapon_timer": "✗ Sprungtor durch Weapon-Timer gesperrt (%s s)",
		"hud.warp.phase_aligning": "Ausrichtung",
		"hud.warp.phase_accelerating": "Beschleunigung",
		"hud.warp.phase_cruising": "Cruise",
		"hud.warp.phase_decelerating": "Abbremsung",
		"hud.warp.phase_dropout": "Austritt",
		"hud.warp.result_ok": "✓ Warp abgeschlossen.",
		"hud.warp.result_rejected": "✗ Warp abgelehnt: %s",
		"hud.warp.system_change": "Systemwechsel: %s",
	},
	"en": {
		"controls.opt.warp_fx_4k_sharp": "Warp streaks 4K sharp",
		"controls.opt.warp_fx_alpha_cap": "Warp effect opacity",
		"controls.opt.warp_fx_enabled": "Warp effect (streaks) enabled",
		"hud.bar_armor": "ARM",
		"hud.bar_hull": "HUL",
		"hud.bar_power": "PWR",
		"hud.bar_shield": "SHD",
		"hud.bar_systems": "SYS",
		"hud.sensors_distance": "Distance: %s",
		"hud.sensors_header": "TARGET SENSORS",
		"hud.sensors_none": "No target locked",
		"hud.sensors_speed": "Speed: %s",
		"hud.sensors_type": "Type: %s",
		"hud.speed_au": "%s AU/s",
		"hud.speed_km": "%.1f km/s",
		"hud.speed_m": "%.0f m/s",
		"hud.speed_pct": "%d %%",
		"hud.tactical_locked": "LOCKED",
		"hud.tactical_range": "Range",
		"hud.thrust": "Thrust",
		"hud.thrust_active": "active",
		"hud.thrust_cooldown": "spooling down",
		"hud.thrust_ready": "ready",
		"hud.thrust_spool": "spooling up",
		"hud.velocity": "Velocity",
		"hud.warp.gate_out_of_range": "✗ Stargate out of range (%s > %s)",
		"hud.warp.gate_weapon_timer": "✗ Stargate locked by weapon timer (%s s)",
		"hud.warp.phase_aligning": "Aligning",
		"hud.warp.phase_accelerating": "Accelerating",
		"hud.warp.phase_cruising": "Cruising",
		"hud.warp.phase_decelerating": "Decelerating",
		"hud.warp.phase_dropout": "Dropout",
		"hud.warp.result_ok": "✓ Warp complete.",
		"hud.warp.result_rejected": "✗ Warp rejected: %s",
		"hud.warp.system_change": "System change: %s",
	},
}


## Merged die Fallback-Texte der aktiven Sprache in `table` (Ueberschreiben
## erlaubt — die JSON-Keys existieren normalerweise nicht).
static func apply_for(lang: String, table: Dictionary) -> void:
	if not _applied.has(lang):
		var fallback: Dictionary = TABLES.get(lang, {})
		if not fallback.is_empty():
			table.merge(fallback, true)
			_applied[lang] = true