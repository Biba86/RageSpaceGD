extends MultiMeshInstance3D
## Sternenhimmel (Prompt 3.3, v0.3.2): deterministisches Feld aus
## STAR_COUNT kleinen, welt-statischen Wuerfeln auf einer grossen
## Kugelschale um den Ursprung.
##
## Motion Cues (v0.1.6.39, Roadmap 6.8l): die Schale bleibt im
## schiff-zentrierten Frame stehen — die Szene ist seit 6.8i am eigenen
## Schiff verankert (Floating Origin), follow_absolute_position() laesst
## den Knoten deshalb am Szenen-Ursprung und setzt nur einen
## geschwindigkeitsgetriebenen, HARD GECAPPTEN Parallax-Lead in
## `position`. Fester Seed => identisches Sternfeld bei jedem Start
## (reproduzierbar in den Headless-Tests).
##
## Skybox-Tiefe (v0.1.6.48, Roadmap 6.8k): Twinkle im bestehenden
## Material — Inline-Shader (TIME-Phase pro Stern ueber MultiMesh-Custom-
## Data, Alpha-Klemme 0.55), KEIN Dome, keine zweite Panorama-Textur
## (6.8j-Dome-Versuch reverted, 2e65af9). HQ: Sterngroessen 10-26 m
## (1-px-Untergrenze) + 3D-MSAA 4x in project.godot.
##
## Mesh + Material werden im Code erzeugt (die Szene bleibt dadurch
## schlank, es gibt keine tscn-Subressourcen zu warten). Gerendert
## wird unshaded: die Sterne erscheinen konstant hell, unabhaengig
## von der Sonnenrichtung.
##
## Kein `class_name`: Global-Class-Cache bleibt unveraendert (Headless-
## Tests ohne Re-Import).

## Anzahl Sterne im Feld.
const STAR_COUNT: int = 1200

## Kugelschale um den Ursprung: minimaler/maximaler Sternabstand in
## Welteinheiten.
const SHELL_MIN_RADIUS: float = 3000.0
const SHELL_MAX_RADIUS: float = 7000.0

## Kantenlaenge der Stern-Wuerfel (minimal/maximal) - bestimmt die
## scheinbare Sterngroesse (Winkelabstand) im Bild.
## HQ (6.8k, v0.1.6.48): Minimum 4 -> 10 m — bei 7 km Schalenradius sind
## 4 m nur ~0.4 px (world-units-per-pixel ~9.9 m/px bei 1080p/75-Grad-
## FOV): subpixel-Geometrie aliert und flackert. Ab 10 m ist jeder Stern
## >= 1 px (~2.8 px bei 3 km) — zusammen mit 3D-MSAA 4x (project.godot)
## scharfe Sterne. Maximum mitgezogen (14 -> 26), damit das Feld nicht
## heller wirkt als bei der 6.8l-Abnahme; STAR_COUNT bleibt 1200.
const STAR_SIZE_MIN: float = 10.0
const STAR_SIZE_MAX: float = 26.0

## Fester Seed fuer ein deterministisches, startuebergleiches Feld.
const FIELD_SEED: int = 20261222

## Parallax-Lead (Motion Cues, v0.1.6.39): die Schale verschiebt sich
## entlang des eigenen Geschwindigkeitsvektors um `velocity *
## PARALLAX_LEAD_S` — Subwarp (<= 250 m/s => 500 m) bleibt unter dem Cap.
const PARALLAX_LEAD_S: float = 2.0

## Harte Cap fuer den Lead (m). WHY: der Timed-Warp ist superluminal —
## v_max = 3 AU/s * AU_M ~= 4,5e11 m/s (warp_runtime/cost.rs); ein
## ungecappter Lead (~9e11 m) wuerde die Schale (3000-7000 m, Camera-far
## 20000 m) fuer die ganze Warpdauer aus dem Sichtkegel werfen. 600 m
## halten sie im Frustum (naechste Sterne ~2400 m).
const PARALLAX_LEAD_MAX_M: float = 600.0

## Twinkle-Amplitude (6.8k, v0.1.6.48): 0 = ruhiger Himmel, 0.35 =
## dezentes Auf-und-ab-Dimmern. WHY Cap: die Shader-Seite klemmt ALPHA
## bei 0.55 (harte Untergrenze — kein Stern verschwindet komplett). Der
## Wert ist auch Default im Inline-Shader unten und wird einmalig beim
## Build eingespeist — kein Runtime-Setter (der Parallax-Lead aus 6.8l
## bleibt der einzige Bewegungs-Pfad).
const TWINKLE_AMOUNT: float = 0.35

## Inline-Twinkle-Shader (6.8k): KEIN Dome, KEINE zweite Panorama-Textur
## (6.8j-Dome-Versuch zurueckgewiesen, Revert 2e65af9) — das Twinkle-
## Leben steckt im BESTEHENDEN Sternfeld-Material. Muster warp_fx.gd:
## Shader.new() + code-String (kein load() => kein Lade-Fehlerpfad).
## Built-ins gegen die Godot-4.8-Doku verifiziert: TIME/TAU global,
## INSTANCE_CUSTOM Vertex-Builtin (per varying an fragment()
## weitergereicht). fragment() bleibt return-frei (GDShader-Regel).
const TWINKLE_SHADER_CODE := """
shader_type spatial;
// Unshaded wie das bisherige StandardMaterial3D (Sterne erstrahlen
// eigenstaendig hell); blend_mix, damit ALPHA die Deckkraft steuert -
// ueber dem dunklen Himmel visuell deckungsgleich zum bisherigen
// deckenden Look (Alpha ueber Schwarz == Helligkeitsskalierung).
render_mode unshaded, cull_disabled, blend_mix;

// Twinkle-Amplitude (0 = ruhiger Himmel); Spiegel von TWINKLE_AMOUNT.
uniform float u_twinkle_amount : hint_range(0.0, 1.0) = 0.35;

// Twinkle-Winkel vom Vertex- in den Fragment-Shader (TIME und
// INSTANCE_CUSTOM sind Vertex-Builtins, in fragment() nicht sichtbar).
varying float v_twinkle_angle;

void vertex() {
	// Phase pro Stern: INSTANCE_CUSTOM.x traegt den normierten Hash der
	// lokalen Position (starfield.gd, FIELD_SEED-deterministisch -
	// statisch pro Stern => kein Flackern; moduliert NUR Opazitaet, nie
	// Position - Floating-Origin-Disziplin). TIME wrappt nach 3600 s auf
	// 0 => exakt ein Phasensprung pro Stunde (ein Frame), wie im
	// 6.8j-Dome-Shader dokumentiert.
	v_twinkle_angle = TIME * 2.2 + INSTANCE_CUSTOM.x * TAU;
}

void fragment() {
	// Amplituden-Cap: bei 0.35 liegt ALPHA in [0.65, 1.0]; die 0.55-
	// Klemme ist die harte Untergrenze, damit kein Stern komplett
	// verschwindet (6.8k-Akzeptanz). Stufenlos (sin, kein floor/step) -
	// die RGBA8-Quantisierung sitzt nur auf der statischen Phase, nie
	// auf dem Animationssignal.
	float twinkle = 1.0 - u_twinkle_amount * 0.5 * (1.0 - sin(v_twinkle_angle));
	ALPHA = clamp(twinkle, 0.55, 1.0);
	// Sternfarbe wie das bisherige StandardMaterial3D.albedo_color.
	ALBEDO = vec3(0.92, 0.94, 1.0);
}
"""


func _ready() -> void:
	var rng := RandomNumberGenerator.new()
	rng.seed = FIELD_SEED

	# Einheits-Wuerfel als Stern-Mesh; die individuelle Groesse steckt
	# pro Instanz in der Basis-Skalierung (TRANSFORM_3D-Format).
	var star_mesh := BoxMesh.new()
	star_mesh.size = Vector3.ONE

	# 6.8k: Inline-Shader-Material statt StandardMaterial3D — Twinkle
	# (TIME) + Alpha-Klemme, unshaded wie bisher (Muster warp_fx.gd:
	# Shader.new() + code, kein load() => kein Lade-Fehlerpfad).
	var star_material := ShaderMaterial.new()
	var twinkle_shader := Shader.new()
	twinkle_shader.code = TWINKLE_SHADER_CODE
	star_material.shader = twinkle_shader
	# Einmalige Einspeisung der Amplitude (Quelle: TWINKLE_AMOUNT) —
	# kein Runtime-Setter.
	star_material.set_shader_parameter("u_twinkle_amount", TWINKLE_AMOUNT)
	# Hinweis Godot 4.8: MultiMeshInstance3D hat KEIN `mesh`-Property -
	# das Mesh gehoert in die MultiMesh-Ressource, das Material kommt
	# ueber material_override hier.
	material_override = star_material

	var multi_mesh := MultiMesh.new()
	multi_mesh.transform_format = MultiMesh.TRANSFORM_3D
	multi_mesh.mesh = star_mesh
	# 6.8k: pro Stern eine Twinkle-Phase via Custom-Data — API gemäss
	# Runtime-Sonde (Godot 4.8): use_custom_data (Bool) ist der einzige
	# Enabler; ein custom_data_format/CUSTOM_DATA_FORMAT_* existiert in
	# diesem Build NICHT (Headless-Parse-Fehler + Property-Listen-Sonde
	# haben das gezeigt). WICHTIG: use_custom_data muss vor
	# instance_count > 0 gesetzt sein (Doku: "can only be set when
	# instance_count is 0 or less"). Die Phase (0..1) liegt im
	# Rotationskanal; eine RGBA8-Quantisierung (1/255) der STATISCHEN
	# Phase ist harmlos und deterministisch (nie auf dem Animationssignal).
	multi_mesh.use_custom_data = true
	multi_mesh.instance_count = STAR_COUNT
	multimesh = multi_mesh

	for index in STAR_COUNT:
		# Gleichmaessige Verteilung auf der Kugel (Archimedes):
		# die y-Komponente = cos(theta) ist gleichmaessig in [-1, 1].
		var cos_theta: float = rng.randf_range(-1.0, 1.0)
		var sin_theta: float = sqrt(1.0 - cos_theta * cos_theta)
		var phi: float = rng.randf_range(0.0, TAU)
		var radius: float = rng.randf_range(SHELL_MIN_RADIUS, SHELL_MAX_RADIUS)
		var direction := Vector3(sin_theta * cos(phi), cos_theta, sin_theta * sin(phi))
		var size: float = rng.randf_range(STAR_SIZE_MIN, STAR_SIZE_MAX)
		# Skalierung des Einheits-Wuerfels ueber die Basisspalten.
		var star_basis := Basis(Vector3(size, 0, 0), Vector3(0, size, 0), Vector3(0, 0, size))
		var position_on_shell := direction * radius
		multi_mesh.set_instance_transform(index, Transform3D(star_basis, position_on_shell))
		# Twinkle-Phase (6.8k): deterministischer Sin-Hash der LOKALEN
		# Position (gleiche Hash-Familie wie warp_fx.gd::STREAK_SHADER_CODE)
		# — f64-seitig (GDScript-float), reproduzierbar wie FIELD_SEED.
		# abs() vor fmod haelt den Wert in [0, 1): negatives sin wuerde
		# das RGBA8-Format auf 0 klemmen. Weltkoordinaten gelangen nie in
		# den Shader — nur dieser normierte Phasenwert (Zwei-Ebenen-
		# Disziplin wie beim Parallax-Lead, 6.8l).
		var phase := fmod(abs(sin(position_on_shell.x * 12.9898 + position_on_shell.y * 78.233 + position_on_shell.z * 37.719)) * 43758.5453, 1.0)
		multi_mesh.set_instance_custom_data(index, Color(phase, 0.0, 0.0, 0.0))


## Letzte absolute eigene Position (f64 m) aus follow_absolute_position()
## — Diagnose-Hook (und Startpunkt fuer eine spaetere 6.8k-Sub-Parallaxe);
## wird BEWUSST NICHT gerendert: f32 wuerde Katalogdistanzen (~1e11 m) in
## ~16-km-Schritte quantisieren (Zwei-Ebenen-Regel, ROADMAP Z. 155).
var _last_abs_pos_m := PackedFloat64Array()


## v0.1.6.39 (Roadmap 6.8l): Motion-Cues-Einstieg — main.gd ruft die
## Methode pro Welt-Snapshot mit dem Floating-Origin (origin_m) und der
## eigenen Geschwindigkeit auf. (1) Merkt sich die absolute Position;
## (2) setzt die Knoten-Translation auf den hart gecappten Parallax-Lead.
func follow_absolute_position(abs_pos_m: PackedFloat64Array, velocity: Vector3) -> void:
	_last_abs_pos_m = abs_pos_m
	var lead := Vector3.ZERO
	if velocity.length_squared() > 0.0 and PARALLAX_LEAD_MAX_M > 0.0:
		lead = velocity * PARALLAX_LEAD_S
		var lead_len := lead.length()
		if lead_len > PARALLAX_LEAD_MAX_M:
			lead = lead / lead_len * PARALLAX_LEAD_MAX_M
	position = lead


## Diagnose-Zugriff: die letzte von follow_absolute_position() gemerkte
## absolute Position (f64 m; leer vor dem ersten Aufruf).
func last_absolute_position() -> PackedFloat64Array:
	return _last_abs_pos_m
