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
## locales.gd). Ambient-Licht bleibt unveraendert (Prompt 3.3); Glow und
## Farbkorrektur kamen in 6.8k (v0.1.6.48) dazu — kein Dome, keine zweite
## Panorama-Textur.


## Panorama-Pfade RELATIV zum Projektordner (godot/) - die Assets liegen in
## der Repo-Wurzel ausserhalb von res:// (gleiches Muster wie
## server_launcher.gd mit "../target/..."). v0.1.6.73: 16K-EXR
## (Weltraum_Skybox_16K.exr, 16384x8192, Float16-Equirectangular) ist
## primaere Kulisse; das alte 8K-PNG bleibt Fallback-Stufe 2 (falls die
## EXR fehlt/unlesbar ist), BG_COLOR bleibt die letzte Stufe.
const PANORAMA_REL := "../Weltraum_Skybox_16K.exr"
const PANORAMA_REL_FALLBACK := "../assets_data/environment/space_panorama.png"

## Helligkeits-Dimmung der Panorama-Kulisse. WHY: der 6.8h-Prompt sprach
## von "energy = 0.85" - Godot 4.8 kennt auf PanoramaSkyMaterial KEIN
## `energy`-Property (empirisch via PropertyList bestaetigt: SCRIPT ERROR
## "Invalid assignment"), das reale Dimming-Property heisst dort
## `energy_multiplier` (Float, Default 1.0 - "The sky's overall brightness
## multiplier"). 0.85 dimmt die Kulisse leicht, damit sie die Schiffs-
## Effect-Gloehe nicht ueberstrahlt, die Sterne aber sichtbar bleiben.
const PANORAMA_ENERGY := 0.85

## Glow-Feinabstimmung (6.8k, v0.1.6.48). WHY Mapping: der revertete
## 6.8j-Versuch (v0.1.6.37, Revert 2e65af9) mappete die Prompt-Namen
## glow_threshold/glow_softness auf glow_hdr_threshold/glow_hdr_scale mit
## 0.85/0.3 — ein Threshold UNTER dem Engine-Default 1.0 laesst auch
## gaenzlich glimmende Reflekte auf glatten Schiffsrumpfen aufleuchten
## (altes WHY im Revert-Diff). 6.8k pinnt den Threshold deshalb
## explizit auf 1.0 (Engine-Default — kein Rumpf-Highlight-Bloom) und
## verjuengt das Knie: glow_hdr_scale glaettet den Uebergang ueber dem
## Threshold, 0.1 begrenzt den Glow auf die hellsten Kanten (6.8j hatte
## 0.3). glow_intensity bleibt 0.7 (6.8h-Abnahme).
const GLOW_HDR_THRESHOLD := 1.0
const GLOW_HDR_SCALE := 0.1

## Farbkorrektur (6.8k): adjustment_* sind multiplikativ (Engine-Default
## je 1.0) und wirken nur mit adjustment_enabled — die Prompt-Werte
## 1.06/1.03 geben Himmel/Panorama dezent mehr Saettigung und Kontrast,
## ohne den 6.8h-Look zu kippen. Bewusst KEIN tonemap_mode-Wechsel: ACES
## wuerde den Gesamt-Look filmisch abdunkeln — nicht Teil dieses Prompts
## (der Projekt-Vermerk "ACES + glow_hdr_threshold > 1.2" waere erst mit
## einem eigenen Tonemapping-Prompt zu ziehen).
const ADJUSTMENT_SATURATION := 1.06
const ADJUSTMENT_CONTRAST := 1.03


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

	# Dekoraives Glow: laesst die Emissions-Flaechen der Schiffe
	# (Antriebsgloehe, Cockpit) weich aufleuchten.
	env.glow_enabled = true
	env.glow_intensity = 0.7

	# Glow-Feinabstimmung + Farbkorrektur (6.8k): Threshold bleibt am
	# Engine-Default 1.0 (kein Rumpf-Highlight-Bloom wie beim 6.8j-Versuch
	# mit 0.85), Knie verjuengt auf 0.1. adjustment_enabled ist der
	# Enabler — ohne ihn waeren Saettigung/Kontrast No-ops.
	env.glow_hdr_threshold = GLOW_HDR_THRESHOLD
	env.glow_hdr_scale = GLOW_HDR_SCALE
	env.adjustment_enabled = true
	env.adjustment_saturation = ADJUSTMENT_SATURATION
	env.adjustment_contrast = ADJUSTMENT_CONTRAST

	environment = env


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
	# v0.1.6.73: Zwei-Stufen-Fallback (16K-EXR -> altes 8K-PNG).
	for rel in [PANORAMA_REL, PANORAMA_REL_FALLBACK]:
		var abs_path := ProjectSettings.globalize_path("res://" + rel)
		if not FileAccess.file_exists(abs_path):
			continue
		var img := Image.load_from_file(abs_path)
		if img == null or img.is_empty():
			push_warning("RageSpace: Panorama-Datei '%s' unlesbar — naechste Stufe wird probiert." % abs_path)
			continue
		return ImageTexture.create_from_image(img)
	push_warning("RageSpace: Keine Panorama-Datei gefunden — Hintergrund faellt auf BG_COLOR zurueck.")
	return null