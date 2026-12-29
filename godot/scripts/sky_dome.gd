extends MeshInstance3D
## Umkehrkugel-Skydome mit Tiefen-Shader (Roadmap 6.8j, Prompt v0.1.6.37).
##
## Wird von `space_environment.gd` per Code reingehaengt (kein .tscn-
## Edit — Muster warp_fx.gd): folgt der aktuellen Camera3D pro Frame,
## texturiert das 8K-Panorama (6.8h) ueber `shaders/sky_depth.gdshader`
## mit Pseudo-Parallaxe (zwei UV-Verschiebe-Ebenen), Sternentwinkle,
## Nebula-Glow und Tiefen-Grading. Schlaegt Textur- oder Shader-Load
## fehl, gibt sich der Dome auf (push_warning + queue_free) — dann
## bleibt der 6.8h-BG_SKY-Himmel als Fallback sichtbar.
##
## Koordinaten: Der Dome ist kamera-zentriert und wird NIE gedreht —
## damit ist die model-space-Vertexrichtung (VERTEX im Shader)
## deckungsgleich mit der Weltrichtung; kein `world_vertex_coords`
## noetig. Die Parallaxe akkumuliert f32-Kamera-Deltas (Floating-
## Origin-Relativierung 6.8i: die Scene-Position bleibt nah am
## Ursprung — keine f64-Weltkoordinaten im Uniform, ULP-Verlust ab
## ~1e8 m, vgl. v0.1.6.36).

const SHADER_PATH := "res://shaders/sky_depth.gdshader"

## Radius 18000 = Camera-far (20000.0, main.tscn `Camera`) x 0.9. WHY:
## - wuerde der Radius groesser als `far`, wurde der Dome komplett
##   weggeclippt (schwarzer Himmel statt Kulisse);
## - die 0.9x-Marge faengt f32-Tiefenrundung bei ~18 km;
## - die Starfield-Schale (3000-7000 WE, starfield.gd) liegt innerhalb:
##   normale Tiefentest-Ueberlappung okkuliert korrekt — kein
##   render_priority-Jonglieren noetig;
## - Verworfen: Radius ~450 + `depth_test_disabled`/`depth_draw_never`
##   — mit deaktiviertem Tiefentest muesste der Dome zwingend per
##   render_priority ZUERST gezeichnet werden (sonst uebermalt er
##   Planeten/Sterne), und die Pseudo-Parallaxe verliere jede
##   Skalen-Anbindung an die reale Welt.
const DOME_RADIUS := 18000.0

## Parallaxe: Dreieckwellen-Phase pro akkumuliertem Kameraweg in
## Metern. WHY klein: Die Floating-Origin-Kamera bewegt sich im
## Scene-Raum nur wenig (Orbit/Chase in zweistelligen Metern) — der
## Dome ist die FERNE Kulisse und soll sich minimal gegen die Bewegung
## schieben; der echte Parallax-Foreground bleibt die Starfield-
## Schale. Ein voller Dreieck-Zyklus ~= 6283 m Weg; eine Orbit-Runde
## (~300 m) ergibt ~0.2 Uniform-Ausschlag -> ~2-3 px relativer
## Versatz der Stern-Ebene gegen den Nebula-Hintergrund.
const PARALLAX_SCALE := 0.001

## Panorama-Textur (8K-PNG). Wird von space_environment.gd per set()
## gesetzt, BEVOR der Dome in den Baum haengt (statischer Typ
## MeshInstance3D kennt die Script-Property nicht).
var panorama_tex: ImageTexture

var _mat: ShaderMaterial
var _cam: Camera3D
var _last_pos := Vector3.ZERO
var _parallax := Vector2.ZERO
var _warp_intensity := 0.0


func _ready() -> void:
	if panorama_tex == null:
		push_warning("RageSpace: Skydome ohne Panorama-Textur — uebersprungen, 6.8h-Himmel bleibt.")
		queue_free()
		return
	if not ResourceLoader.exists(SHADER_PATH):
		push_warning("RageSpace: Shader '%s' fehlt — Skydome uebersprungen, 6.8h-Himmel bleibt." % SHADER_PATH)
		queue_free()
		return
	var shader := load(SHADER_PATH) as Shader
	if shader == null:
		push_warning("RageSpace: Shader '%s' unladbar — Skydome uebersprungen, 6.8h-Himmel bleibt." % SHADER_PATH)
		queue_free()
		return
	var sphere := SphereMesh.new()
	sphere.radius = DOME_RADIUS
	sphere.height = DOME_RADIUS * 2.0
	sphere.radial_segments = 64
	sphere.rings = 32
	mesh = sphere
	_mat = ShaderMaterial.new()
	_mat.shader = shader
	_mat.set_shader_parameter("panorama_tex", panorama_tex)
	_mat.set_shader_parameter("u_warp_intensity", _warp_intensity)
	material_override = _mat
	# Erste aktive Camera sofort mitnehmen. Beim Tree-Eintritt kann sie
	# noch null sein (main.gd setzt `current` spaeter) — dann snappt
	# _process im naechsten Frame; ein Frame ohne Artefakt, denn der
	# Dome ist 18 km gross und umspannt die Kamera in jedem Fall.
	var vp := get_viewport()
	if vp != null:
		_cam = vp.get_camera_3d()
		if _cam != null:
			global_position = _cam.global_position
			_last_pos = _cam.global_position


func _process(_delta: float) -> void:
	if _mat == null:
		return
	# Kamera je Frame neu holen: main.gd wechselt Orbit/Chase; beim
	# Wechsel Delta-Basis und Parallaxe zuruecksetzen (kein Sprung).
	var vp := get_viewport()
	if vp == null:
		return
	var cam := vp.get_camera_3d()
	if cam == null:
		return
	if cam != _cam:
		_cam = cam
		_last_pos = cam.global_position
		_parallax = Vector2.ZERO
	global_position = cam.global_position
	# Parallaxe: f32-Deltas (Floating Origin — s. Kopf-Doku), dann
	# Dreieckwelle: begrenzt, stetig (auch ueber den Wrap), f32-
	# praezise im Uniform.
	var d := cam.global_position - _last_pos
	_last_pos = cam.global_position
	_parallax += Vector2(d.x, d.y)
	_mat.set_shader_parameter(
		"u_parallax_offset",
		Vector2(_triangle(_parallax.x * PARALLAX_SCALE), _triangle(_parallax.y * PARALLAX_SCALE)))


## Warp-Intensitaets-Hook (6.8j, Teil C): 0..1, Default 0. Bewusst
## NICHT an warp_fx.gd verdrahtet — der Prompt verlangt den Anschluss
## erst mit einem spaeteren Warp-Visual-Prompt; Aufruf z. B. aus
## main.gd bei Warp-Telemetrie.
func set_warp_intensity(v: float) -> void:
	_warp_intensity = clampf(v, 0.0, 1.0)
	if _mat != null:
		_mat.set_shader_parameter("u_warp_intensity", _warp_intensity)


## Stetige Dreieckwelle, Periode 1, Bereich [-1, 1]: tri(0) = tri(1) =
## -1, damit auch unter fposmod-Wrapping stetig bleibt (kein Pop an den
## Periodengrenzen wie bei naiven fmod-Varianten).
func _triangle(x: float) -> float:
	return 1.0 - 4.0 * abs(fposmod(x, 1.0) - 0.5)