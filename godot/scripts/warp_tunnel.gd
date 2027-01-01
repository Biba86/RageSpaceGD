extends Node3D
## 3D-Warp-Röhre (v0.1.6.72, Prompt eve_tunnel): der EVE-Warp-Tunnel als
## echte 3D-Geometrie — offenes CylinderMesh (96 radiale Segmente, 64
## Ringe, KEINE Caps — Nutzer-Vorgabe) mit prozeduralem Multi-
## Layer-Shader (warp_tunnel.gdshader: Deep-Plasma-Feld + elektrische
## Filamente, HDR-Spitzen via flash_intensity-Gewicht — v0.1.6.73).
##
## Architektur (Prompt): dieser Knoten ist der reine BUILDER/BETREUER —
## Mesh + Material + Uniforms. warp_fx.gd bleibt der Hüllen-/Options-
## Dirigent (start/stop_effect, Live-F1-Optionen) und hostet diese
## Röhre als Kind der aktiven Camera3D: die Position synchronisiert
## sich automatisch (der Rohr-Anker bleibt auf der Kamera), die
## Rotation folgt der Flug-/Blickrichtung — keine Tracking-Logik.
##
## Geometrie-WHY (Prompt: "an WARP_FOV=82 anpassen"): halber
## Sichtkegel-Winkel ~41° (vertikal bei FOV 82°) — die Wand (Radius
## 15 m) betritt den Kegel bei |z| > 15/tan(41°) ≈ 17 m (horizontal
## ~7 m): die Röhre spannt als 200-m-Tunnel ab dort bis zum
## Fluchtpunkt und FÜLLT den Sichtkegel, OHNE die Ship-Sicht zu
## verdecken — das Schiff (~10-14 m vor der Kamera, nahe der Achse)
## liegt VOR der gegenüberliegenden Wand (Depth-Test verwirft sie
## dort) und die Wand ist nur im Peripherie-Bild zu sehen. Der
## zentrale Fluchtpunkt bleibt als "Fenster" zum Sonnensystem frei
## (Alpha-Falloff im Shader + Cruise-Deckel alpha_cap).
##
## Kein `class_name` (headless-freundlich, Konvention warp_fx.gd).

const TUNNEL_SHADER := preload("res://shaders/warp_tunnel.gdshader")

## Rohrlaenge/-radius in Metern (WHY oben — an WARP_FOV=82 in
## warp_fx.gd angepasst).
const TUNNEL_LENGTH_M := 200.0
const TUNNEL_RADIUS_M := 15.0
## Netz-Dichte (Nutzer-Vorgabe Prompt 6.72): 96 radiale Segmente für
## glatte Kreisform bei 4K, 64 Ringe für den axialen Verlauf.
const RADIAL_SEGMENTS := 96
const RINGS := 64
## Mitte im Kameraraum: z = -Länge/2 => das Nahe Ende exakt auf der
## Kameraebene (z 0), das Ferne Ende 200 m voraus (Fluchtpunkt).
const MID_OFFSET_Z := -100.0
## Unter diesem Intensitätswert bleibt die Röhre verborgen (spart den
## 3D-Draw im Idle) — gleiche Semantik wie STREAK_HIDE_BELOW in
## warp_fx.gd (dort 0.003; bewusst eigene Konstante — kein Zirkel-
## Preload warp_fx <-> warp_tunnel).
const HIDE_BELOW := 0.003

## ShaderMaterial der Röhre (nach build()).
var _mat: ShaderMaterial = null
## MeshInstance3D mit dem CylinderMesh (nach build()); vom Selftest
## (Check 13) direkt inspiziert.
var _mesh_instance: MeshInstance3D = null


## Baut Mesh + Material als Kinder dieses Knotens. MUSS nach
## add_child() in den SceneTree aufgerufen werden (Konvention: Nodes
## erst einhängen, dann Transforme setzen — .clinerules).
func build() -> void:
	var mesh := CylinderMesh.new()
	mesh.top_radius = TUNNEL_RADIUS_M
	mesh.bottom_radius = TUNNEL_RADIUS_M
	mesh.height = TUNNEL_LENGTH_M
	mesh.radial_segments = RADIAL_SEGMENTS
	mesh.rings = RINGS
	# Nutzer-Vorgabe (Prompt 6.72): KEINE Deckel — offene Röhre, der
	# Blick geht durch das ferne Ende zum Fluchtpunkt/Sonnensystem.
	mesh.cap_top = false
	mesh.cap_bottom = false
	_mat = ShaderMaterial.new()
	_mat.shader = TUNNEL_SHADER
	_mesh_instance = MeshInstance3D.new()
	_mesh_instance.name = "WarpTunnelMesh"
	_mesh_instance.mesh = mesh
	_mesh_instance.material_override = _mat
	_mesh_instance.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	add_child(_mesh_instance)
	# Orientierung: lokales +Y (Zylinder-"oben") zeigt zu Kamera +Z
	# (hinten, zur Linse) => das Nahe Ende (v_axial 1 im Shader) liegt
	# Richtung Kamera, lokales -Y (= Kamera -Z) zum fernen Fluchtpunkt.
	# Der Shader leitet v_axial aus VERTEX.y ab (Objektraum-Garantie,
	# unabhängig von Godots UV-V-Konvention). Die Basis-Matrix ist die
	# 90°-Drehung um x: x->x, y->z, z->-y (det = +1, proper).
	_mesh_instance.transform = Transform3D(
		Basis(Vector3(1.0, 0.0, 0.0), Vector3(0.0, 0.0, 1.0), Vector3(0.0, -1.0, 0.0)),
		Vector3(0.0, 0.0, MID_OFFSET_Z))
	# Start verborgen — warp_fx::_process() speist die Huelle pro Frame.
	visible = false


## Treibt die Röhre pro Frame (Aufrufer: warp_fx.gd::_process). Die
## Intensitaet ist DIESELBE geglättete Hüllenkurve wie die Screen-
## Streaks (Prompt: "KEINE neue Timing-Logik"); alpha_cap deckelt das
## Cruise-Alpha (Flash-Peaks: cap_eff -> 1.0 im Shader — 6.71.1-
## Design), octaves = FBM-Oktavenzahl aus warp_fx_4k_sharp (v0.1.6.73
## §7: true = 5 cinematic, false = 2 performance).
## v0.1.6.73 (Prompt cinematic_plasma, §8): weights = Dictionary der
## visuellen Layer-Gewichte (plasma_intensity/filament_intensity/
## flash_intensity — GEMEINSAME Zeitbasis t_frac via
## warp_visual_weights.gd, KEINE eigenen Effekt-Timer); fehlende Keys
## defaulten auf 0.0 (Rückwärtsverträglichkeit).
func set_hull(intensity: float, alpha_cap: float, octaves: float = 4.0, weights: Dictionary = {}) -> void:
	if _mat == null:
		return
	_mat.set_shader_parameter("intensity", intensity)
	_mat.set_shader_parameter("alpha_cap", alpha_cap)
	_mat.set_shader_parameter("octaves", octaves)
	_mat.set_shader_parameter("plasma_intensity", float(weights.get("plasma_intensity", 0.0)))
	_mat.set_shader_parameter("filament_intensity", float(weights.get("filament_intensity", 0.0)))
	_mat.set_shader_parameter("flash_intensity", float(weights.get("flash_intensity", 0.0)))
	visible = intensity >= HIDE_BELOW


## v0.1.6.74 (Prompt cinematic_plasma, Debug-Preview): schreibt Tuning-/
## Debug-Uniforms (plasma_density, plasma_flow, plasma_turbulence,
## filament_density, filament_brightness, hdr_emission, debug_seed,
## debug_time) in DAS Röhren-Material. Keys = Shader-Uniform-Namen. Nur
## das Debug-Preview (RAGESPACE_WARP_DEBUG) ruft das auf — der reguläre
## Spiel-Pfad nie (Uniform-Defaults bleiben dann im Spiel-Zustand).
func set_debug_uniforms(values: Dictionary) -> void:
	if _mat == null:
		return
	for key in values:
		_mat.set_shader_parameter(key, values[key])