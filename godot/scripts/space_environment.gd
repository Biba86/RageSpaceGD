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
## locales.gd). Ambient-Licht + Glow bleiben unveraendert (Prompt 3.3).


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
	var abs_path := ProjectSettings.globalize_path("res://" + PANORAMA_REL)
	if not FileAccess.file_exists(abs_path):
		push_warning("RageSpace: Panorama-Datei '%s' fehlt — Hintergrund faellt auf BG_COLOR zurueck." % abs_path)
		return null
	var img := Image.load_from_file(abs_path)
	if img == null or img.is_empty():
		push_warning("RageSpace: Panorama-Datei '%s' unlesbar — Hintergrund faellt auf BG_COLOR zurueck." % abs_path)
		return null
	return ImageTexture.create_from_image(img)