// sky_depth.gdshader — Umkehrkugel-Skydome "Skybox-Tiefe"
// (Roadmap 6.8j, Prompt v0.1.6.37). Auf einer nach innen sichtbaren
// SphereMesh-Kugel (render_mode cull_front + unshaded — Kulisse, kein
// Licht) erzeugt der Shader aus demselben 8K-Panorama wie das 6.8h-
// PanoramaSkyMaterial drei Tiefenebenen:
//
//   1. Fern-Ebene  (far_col):  Panorama roh, minimale Parallaxe, kuehler Tint.
//   2. Stern-Ebene (near_col): groesserer Parallax-Versatz, waermer Tint,
//                              nur wo die Luminance Stern-Helligkeit erreicht.
//   3. Glow-Ebene:             4-Tap-Bleed der Nebula + Twinkle-Modulation.
//
// KEYSTONE (Engine-Quellcode shader_language.cpp / Doku-Cache):
// - `source_color` am Sampler wirkt nur auf die Default-Typisierung,
//   nicht auf die Abtastung -> das Panorama bleibt roh (deckt sich mit
//   dem 6.8h-Pfad); `repeat_enable` fuer UV-Naete bleibt.
// - `VERTEX` ist model-space und wird in den Fragment-Shader
//   durchgereicht (Doku: "the value passed to the fragment shader still
//   comes from VERTEX"); der Dome ist kamera-zentriert und wird nie
//   gedreht -> VERTEX-Richtung == Weltrichtung, kein world_vertex_coords.
// - Ein `luminance()`-builtin gibt es in der Shader-Sprache NICHT ->
//   Luminance manuell aus vec3(0.2126, 0.7152, 0.0722) (Rec. 709).
// - `TIME` laeuft nach 3600 s auf 0 zurueck (dokumentiert) -> der
//   Twinkle macht genau einmal pro Stunde einen Phasensprung (ein Frame).

shader_type spatial;

render_mode unshaded, cull_front;

uniform sampler2D panorama_tex : repeat_enable;

/// Parallax-Versatz, von sky_dome.gd pro Frame gesetzt (Dreieckwelle
/// ueber [-1, 1], f32-sicher — WHY dort).
uniform vec2 u_parallax_offset = vec2(0.0);
/// Master-Skalierung der Parallaxe (Tuning-Knob, 0 = keine).
uniform float u_parallax_strength = 1.0;
/// Twinkle-Staerke (Tuning-Knob, 0 = ruhiger Himmel).
uniform float u_twinkle = 1.0;
/// Warp-Intensitaet 0..1 (Hook, Teil C): Nebula-Glow und Twinkle
/// bekommen einen Schub, die Panorama-Basis bleibt unangetastet.
uniform float u_warp_intensity = 0.0;
/// Glow-Farben der Nebula-Ebene (warm = Rot-Anteil, cool = Blau-Anteil).
uniform vec3 u_glow_warm = vec3(1.0, 0.62, 0.32);
uniform vec3 u_glow_cool = vec3(0.35, 0.55, 1.0);

/// Dimmt die Panorama-Basis auf den 6.8h-Wert (PANORAMA_ENERGY 0.85 in
/// space_environment.gd), damit der Dome nicht heller wirkt als die in
/// 6.8h abgenommene Kulisse. Der Glow wird DANACH additiv obendrauf
/// gelegt — sonst versaeufe das ganze Feature im Dimm-Faktor.
const float PANORAMA_DIM = 0.85;
/// UV-Versatz pro Einheit u_parallax_offset: Fern-Ebene minimal, Stern-
/// Ebene groesser — die Differenz beider ist die eigentliche Tiefen-
/// wirkung (Sterne wandern sichtbar gegen den Nebula-Hintergrund).
const float FAR_SHIFT = 0.0006;
const float NEAR_SHIFT = 0.0022;
/// Luminance-Fenster (roh, kein sRGB-Decode — s. Header) fuer die
/// Stern-Maske: unter STAR_LO = Nebula/Basis, ueber STAR_HI = Sterne.
const float STAR_LO = 0.52;
const float STAR_HI = 0.80;
/// Twinkle-Zellgitter in UV-Einheiten (8192x4096-Quelle -> ~16x16-px-Zellen).
const float TWINKLE_U_CELLS = 512.0;
const float TWINKLE_V_CELLS = 256.0;

/// Equirectangular-UV aus der Richtung im Modellraum — deckungsgleich
/// zur Panorama-Projektion des BG_SKY-Pfads (6.8h), damit Dome und
/// Fallback-Himmel zur Deckung kommen.
vec2 equirect_uv(vec3 dir) {
	float u = atan(dir.z, dir.x) / TAU + 0.5;
	float v = acos(clamp(dir.y, -1.0, 1.0)) / PI;
	return vec2(u, v);
}

/// Rec.-709-Luminance — Godot kennt kein luminance()-builtin.
float luma(vec3 c) {
	return dot(c, vec3(0.2126, 0.7152, 0.0722));
}

/// Sinus-basierter 2D-Hash fuer die Twinkle-Zellenphase.
float hash12(vec2 p) {
	return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453);
}

void fragment() {
	vec3 dir = normalize(VERTEX);
	vec2 uv = equirect_uv(dir);
	vec2 off = u_parallax_offset * u_parallax_strength;

	// Zwei Abtast-Ebenen mit unterschiedlichem Parallax-Versatz.
	vec3 far_col = texture(panorama_tex, uv + off * FAR_SHIFT).rgb;
	vec3 near_col = texture(panorama_tex, uv + off * NEAR_SHIFT).rgb;

	// Stern-Maske aus der Fern-Ebene (konsistent fuer beide Schichten).
	float star_mask = smoothstep(STAR_LO, STAR_HI, luma(far_col));

	// Twinkle: pro ~16x16-px-Zelle eigene Phase, sterngewichtet; der
	// Warp-Hook hebt die Amplitude, ohne die Basis anzutasten.
	float phase = hash12(floor(uv * vec2(TWINKLE_U_CELLS, TWINKLE_V_CELLS))) * TAU;
	float twinkle = 1.0 + u_twinkle * 0.45 * sin(TIME * 2.2 + phase) * star_mask;
	twinkle *= 1.0 + u_warp_intensity * 0.35;

	// Nebula-Glow: 4-Tap-Bleed (+/-0.0016 UV ~= 13 px der 8K-Quelle),
	// warm/cool nach Rot-Blau-Verhaeltnis, warp-gesteuert.
	vec3 bleed = texture(panorama_tex, uv + vec2(0.0016, 0.0)).rgb
		+ texture(panorama_tex, uv + vec2(-0.0016, 0.0)).rgb
		+ texture(panorama_tex, uv + vec2(0.0, 0.0016)).rgb
		+ texture(panorama_tex, uv + vec2(0.0, -0.0016)).rgb;
	float glow_amt = smoothstep(0.30, 0.75, luma(bleed)) * (1.0 - star_mask);
	float warm_w = clamp((bleed.r - bleed.b) * 3.0 + 0.5, 0.0, 1.0);
	vec3 glow_col = mix(u_glow_cool, u_glow_warm, warm_w) * glow_amt
		* (0.55 + u_warp_intensity * 0.65);

	// Komposition: Stern-Ebene mal Twinkle, Tiefen-Tint (fern kuehler /
	// nah waermer), 6.8h-Dimm, Glow additiv obendrauf — die Spitzen
	// ueberschreiten 1.0, damit der Umgebungs-Glow aus Teil A die
	// hellsten Sterne weich aufleuchten laesst.
	vec3 col = mix(far_col, near_col, star_mask) * twinkle;
	col = mix(col * vec3(0.90, 0.94, 1.06), col * vec3(1.06, 1.02, 0.97), star_mask);
	col *= PANORAMA_DIM;
	col += glow_col;

	ALBEDO = col;
}