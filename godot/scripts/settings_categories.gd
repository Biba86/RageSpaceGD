extends RefCounted
## v0.1.6.90 (Roadmap 6.6u, UI-Fahrplan Schritt 5b): Kategorien-Tabelle des
## tab-basierten Einstellungs-Menüs (F1). Reine Daten (keine Szenen-Knoten) —
## Menü (controls_menu.gd), Content-Builder (settings_content.gd) und
## Selbst-Test (settings_selftest.gd) lesen hierher, damit Tab-Reihenfolge
## und Options-Zuordnung genau EINE Quelle haben.
##
## Kein `class_name` (headless-freundlich, gleiches Muster wie controls_config.gd).

## Tab-Reihenfolge (links nach rechts) + stabile IDs (Locale-Key-Suffix:
## controls.tab.<id>).
const CATEGORIES: Array[String] = ["game", "grafik", "audio", "ui", "control"]

## Nicht-Bindings-Optionen pro Kategorie (Kern: controls_config.gd). Der
## UI-Key "language" ist sonderfall: der UI-Tab baut ihn als OptionButton
## (Live-Schalter + Rebuild), nicht als Checkbox.
const GAME_OPTION_KEYS := ["mouse_sensitivity", "mouse_deadzone", "joy_deadzone", "invert_y", "wheel_controls_throttle"]
const GRAFIK_OPTION_KEYS := ["warp_fx_enabled", "warp_fx_alpha_cap", "warp_fx_4k_sharp"]
const UI_OPTION_KEYS := ["language"]

## Slider-Bereiche pro Float-Option (Key -> [min, max, step]) — die Werte-
## tabelle, die das alte controls_menu.gd (v0.1.6.89) so nutzt.
const FLOAT_RANGES := {
	"mouse_sensitivity": [0.02, 0.60, 0.01],
	"mouse_deadzone": [0.0, 0.30, 0.01],
	"joy_deadzone": [0.05, 0.50, 0.01],
	"warp_fx_alpha_cap": [0.10, 1.00, 0.05],
}


## Locale-Key des Tab-Titels.
static func title_key(category: String) -> String:
	return "controls.tab." + category


## Options-Keys (controls_config) einer Kategorie — leer fuer audio/control
## (control owns die Bindings, audio ist der ehrliche Platzhalter).
static func option_keys_for(category: String) -> Array:
	match category:
		"game":
			return GAME_OPTION_KEYS
		"grafik":
			return GRAFIK_OPTION_KEYS
		"ui":
			return UI_OPTION_KEYS
	return []