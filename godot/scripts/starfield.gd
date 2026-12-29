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
const STAR_SIZE_MIN: float = 4.0
const STAR_SIZE_MAX: float = 14.0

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


func _ready() -> void:
	var rng := RandomNumberGenerator.new()
	rng.seed = FIELD_SEED

	# Einheits-Wuerfel als Stern-Mesh; die individuelle Groesse steckt
	# pro Instanz in der Basis-Skalierung (TRANSFORM_3D-Format).
	var star_mesh := BoxMesh.new()
	star_mesh.size = Vector3.ONE

	# Unshaded-Weiss: die Sterne werden nicht beleuchtet, sondern
	# erstrahlen eigenstaendig hell.
	var star_material := StandardMaterial3D.new()
	star_material.shading_mode = StandardMaterial3D.SHADING_MODE_UNSHADED
	star_material.albedo_color = Color(0.92, 0.94, 1.0)
	# Hinweis Godot 4.8: MultiMeshInstance3D hat KEIN `mesh`-Property -
	# das Mesh gehoert in die MultiMesh-Ressource, das Material kommt
	# ueber material_override hier.
	material_override = star_material

	var multi_mesh := MultiMesh.new()
	multi_mesh.transform_format = MultiMesh.TRANSFORM_3D
	multi_mesh.mesh = star_mesh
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
		multi_mesh.set_instance_transform(index, Transform3D(star_basis, direction * radius))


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
