extends WorldEnvironment
## Welt-Umgebung fuer den Weltraum-Look (Prompt 3.3, v0.3.2).
##
## Bewusst per Skript statt als tscn-Subressource: die Enum-Konstanten
## von Godot 4.8 heissen fuer `background_mode` `BG_COLOR` (nicht das
## aelter dokumentierte `BG_MODE_COLOR`) - benannte Konstanten bleiben
## bei API-Drift nachvollziehbar und schlagen laut fehl (Parse-Fehler)
## statt still falsch zu rendern.
##
## Aufbau: fast schwarzer Hintergrund (BG_COLOR), kaltes gedaempftes
## Ambient-Licht (AMBIENT_SOURCE_COLOR) als Fuelllicht neben der
## DirectionalLight3D ("Sun") und dezentes Glow, damit die orangen
## Antriebs-Gloehe der Schiffe weich aufleuchten.


func _ready() -> void:
	var env := Environment.new()

	# Hintergrund: fast schwarzes Blau (Weltraum) - kein Sky-Material;
	# das Sternfeld (starfield.gd) liefert die Sterne.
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