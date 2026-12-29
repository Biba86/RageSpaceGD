extends WorldEnvironment
## Welt-Umgebung fuer den Weltraum-Look (Prompt 3.3, v0.3.2; Panorama-
## Hintergrund mit Roadmap 6.8h, v0.1.6.35).
##
## Bewusst per Skript statt als tscn-Subressource: die Enum-Konstanten
## von Godot 4.8 heissen fuer `background_mode` `BG_COLOR`/`BG_SKY` (nicht
## das aelter dokumentierte `BG_MODE_COLOR`) - benannte Konstanten bleiben
## bei API-Drift nachvollziehbar und schlagen laut fehl (Parse-Fehler)
## statt still falsch zu rendern.
##
## Aufbau (6.8h): Das 8K-Equirectangular-Panorama
## (assets_data/environment/space_panorama.png) laeuft als BG_SKY-Hintergrund
## - der server-authoritaere Timed-Warp (6.8a-c) zieht dadurch gegen einen
## echten Sternenhimmel statt gegen eine flache Farbe. `starfield.gd` bleibt
## bewusst bestehen: seine 1200 welt-statischen Wuerfel (Kugelschale
## 3000-7000 WE) sind der naehe Parallax-Foreground, das Panorama die ferne
## Kulisse. Fehlt die PNG, faellt der Hintergrund exakt auf den alten
## BG_COLOR-Pfad zurueck (headless-sichtbar per push_warning, Konvention
## locales.gd). Ambient-Licht bleibt unveraendert (Prompt 3.3).
##
## 6.8j (v0.1.6.37): Glow-/Adjustment-Feinabstimmung (unten) + Umkehr-
## kugel-Skydome (`scripts/sky_dome.gd` + `shaders/sky_depth.gdshader`)
## mit Pseudo-Parallaxe, Twinkle, Nebula-Glow und Tiefen-Grading. Der
## 6.8h-Himmel bleibt der Fallback, sobald Dome-Textur oder -Shader
## fehlen — deshalb wird der Dome per load() (nicht preload()) gezeugt:
## ein Dome-Fehler darf die Umgebungskette nicht abreissen.


## Panorama-Pfad RELATIV zum Projektordner (godot/) - die Assets liegen in
## der Repo-Wurzel ausserhalb von res:// (gleiches Muster wie
## server_launcher.gd mit "../target/...").
const PANORAMA_REL := "../assets_data/environment/space_panorama.png"

## Helligkeits-Dimmung der Panorama-Kulisse. WHY: der 6.8h-Prompt sprach
## von "energy = 0.85" - Godot 4.8 kennt auf PanoramaSkyMaterial KEIN
## `energy`-Property (empirisch via PropertyList bestaetigt: SCRIPT ERROR
## "Invalid assignment"), das reale Dimming-Property heisst dort
## `energy_multiplier` (Float, Default 1.0 - "The sky's overall brightness
## multiplier"). 0.85 dimmt die Kulisse leicht, damit sie die Schiffs-
## Effect-Gloehe nicht ueberstrahlt, die Sterne aber sichtbar bleiben.
const PANORAMA_ENERGY := 0.85

## Glow-Konstanten (6.8j). WHY API-MAPPING: der 6.8j-Prompt nannte
## `glow_threshold`/`glow_softness` — Godot 4.8 kennt diese Properties
## NICHT (empirisch via get_property_list() bestaetigt; gleiches Drift-
## Muster wie energy_multiplier aus 6.8h). Reale 4.8-Ahnen laut Doku:
## `glow_hdr_threshold` ("The lower threshold of the HDR glow") und
## `glow_hdr_scale` ("Smooths the transition between values that are
## below and above glow_hdr_threshold") — das klassische Threshold+Knee-
## Paar. `glow_intensity` ist 1:1 ("overall brightness multiplier ...
## just before it is blended with the scene"); `glow_strength` (Blur-
## Weite) bleibt beim Default 1.0. Hinweis: Der Compatibility-Renderer
## verbirgt laut Doku einen Teil der Glow-API (glow_levels/*,
## glow_strength, glow_mix …) — gesetzt werden nur Properties, die dort
## ebenfalls existieren.
const GLOW_INTENSITY := 0.7
const GLOW_THRESHOLD := 0.85
const GLOW_SOFTNESS := 0.3

## Farbkorrektur (6.8j): adjustment_* sind multiplikativ (Default je
## 1.0) und wirken nur mit adjustment_enabled — die Prompt-Werte
## "+0.05 Sättigung / +0.03 Kontrast" heissen hier 1.05 bzw. 1.03.
const ADJUST_SATURATION := 1.05
const ADJUST_CONTRAST := 1.03


func _ready() -> void:
	var env := Environment.new()

	# Hintergrund (6.8h): 8K-Equirectangular-Panorama als BG_SKY - der
	# Timed-Warp zieht gegen echten Sternenhimmel. Bei fehlender/defekter
	# Datei greift exakt der alte BG_COLOR-Pfad (Fallback im Helper).
	var panorama_tex := _load_panorama_texture()
	if panorama_tex != null:
		var sky_mat := PanoramaSkyMaterial.new()
		sky_mat.panorama = panorama_tex
		sky_mat.energy_multiplier = PANORAMA_ENERGY
		var sky := Sky.new()
		sky.sky_material = sky_mat
		env.sky = sky
		env.background_mode = Environment.BG_SKY
	else:
		# Fallback (v0.1.6.34-Verhalten): fast schwarzes Blau (Weltraum);
		# das Sternfeld (starfield.gd) liefert weiterhin die Sterne.
		env.background_mode = Environment.BG_COLOR
		env.background_color = Color(0.004, 0.005, 0.012)

	# Ambient-Licht: dunkles Blau als sanftes Fuelllicht, damit die
	# Schattenseiten der Schiffe nicht komplett schwarz werden.
	env.ambient_light_source = Environment.AMBIENT_SOURCE_COLOR
	env.ambient_light_color = Color(0.32, 0.38, 0.52)
	env.ambient_light_energy = 0.35

	# Dekoraives Glow + Farbkorrektur (6.8j): Glow auf den realen 4.8-
	# Properties gemappt (Mapping-WHY s. Konstanten oben). glow_bloom =
	# 0.1 laesst auch Bereiche unterhalb des Thresholds sanft
	# aufleuchten — das frisst sich mit der Dome-Nebel-Glow-Aesthetik
	# deckungsgleich; glow_mix bleibt beim Default 0.05 (laut Doku
	# "best used with glow_bloom to avoid darkening" — mit aktivem
	# bloom noetig). Wechselwirkung beachten: ein glow_hdr_threshold
	# unter dem Default 1.0 laesst auch glaenzende Schiffsrumpf-
	# Highlights aufleuchten — gegen die 6.8h-Abnahme im Fenster-Lauf
	# pruefen.
	env.glow_enabled = true
	env.glow_intensity = GLOW_INTENSITY
	env.glow_hdr_threshold = GLOW_THRESHOLD
	env.glow_hdr_scale = GLOW_SOFTNESS
	env.glow_bloom = 0.1
	env.adjustment_enabled = true
	env.adjustment_saturation = ADJUST_SATURATION
	env.adjustment_contrast = ADJUST_CONTRAST

	environment = env

	# 6.8j: Umkehrkugel-Skydome nur bei erfolgreicher Panorama-Textur
	# zeugen — sonst bleibt der 6.8h-BG_SKY-Himmel sichtbar (Fallback).
	if panorama_tex != null:
		_spawn_sky_dome(panorama_tex)


## Haengt den 6.8j-Skydome (Umkehrkugel + Tiefen-Shader) als
## Geschwister-Node unter der Main-Wurzel ein (kein .tscn-Edit — Muster
## warp_fx.gd). WHY load() statt preload(): schlaegt der Script-Load
## fehl, uebersteht NUR der Dome (push_warning + frueher Abbruch) —
## der 6.8h-Himmel bleibt unversehrt. Ein preload() in DIESER Datei
## nueterte bei einer fehlenden Datei einen Parse-Fehler der GESAMTEN
## Umgebungskette inklusive BG_COLOR-Fallback.
## Die Textur wird per set() uebergeben, BEVOR der Dome in den Baum
## haengt (statischer Typ MeshInstance3D kennt die Script-Property
## nicht; das _ready des Domes liest sie danach).
func _spawn_sky_dome(panorama_tex: ImageTexture) -> void:
	if not ResourceLoader.exists("res://scripts/sky_dome.gd"):
		push_warning("RageSpace: sky_dome.gd fehlt — Skydome uebersprungen, 6.8h-Himmel bleibt.")
		return
	var dome_script := load("res://scripts/sky_dome.gd") as Script
	if dome_script == null:
		push_warning("RageSpace: sky_dome.gd unladbar — Skydome uebersprungen, 6.8h-Himmel bleibt.")
		return
	var dome := MeshInstance3D.new()
	dome.set_script(dome_script)
	dome.set("panorama_tex", panorama_tex)
	dome.name = "SkyDome"
	# Eine 18-km-Kugel darf weder Schatten werfen noch GI-Flaeche belegen:
	dome.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	dome.gi_mode = GeometryInstance3D.GI_MODE_DISABLED
	# call_deferred (Godot-4.8-Haertung): Dieses _ready laeuft, waehrend
	# die Main-Wurzel noch ihre Kindknoten aufbaut. Ein direktes add_child()
	# auf den dann noch "busy" Parent scheitert ("Parent node is busy
	# setting up children", node.cpp) und liesse den Dome als nicht
	# eingefuegten Waisen-Knoten zurueck. Die verzoegerte Einfuegung laeuft
	# nach dem Setup-Durchlauf; panorama_tex ist schon gesetzt, das _ready
	# des Domes liest sie dann.
	get_parent().add_child.call_deferred(dome)


## Laedt das 8K-Panorama (8192x4096) als ImageTexture und gibt null zurueck,
## wenn die Datei fehlt oder unlesbar ist - der Aufrufer faellt dann auf
## BG_COLOR zurueck (altes v0.1.6.34-Verhalten).
##
## WHY globalize_path statt res://: die Assets liegen ausserhalb des
## Projektordners (godot/), und ResourceLoader kennt Pfade ausserhalb
## res:// nicht (verifiziert in der 6.8h-Sonde) - deshalb das etablierte
## Muster aus locales.gd/server_launcher.gd: globalize_path ->
## FileAccess.file_exists -> Image.load_from_file ->
## ImageTexture.create_from_image.
func _load_panorama_texture() -> ImageTexture:
	var abs_path := ProjectSettings.globalize_path("res://" + PANORAMA_REL)
	if not FileAccess.file_exists(abs_path):
		push_warning("RageSpace: Panorama-Datei '%s' fehlt — Hintergrund faellt auf BG_COLOR zurueck." % abs_path)
		return null
	var img := Image.load_from_file(abs_path)
	if img == null or img.is_empty():
		push_warning("RageSpace: Panorama-Datei '%s' unlesbar — Hintergrund faellt auf BG_COLOR zurueck." % abs_path)
		return null
	return ImageTexture.create_from_image(img)