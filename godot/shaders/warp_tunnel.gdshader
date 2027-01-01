shader_type spatial;
render_mode unshaded, blend_add, depth_draw_never, cull_front;

// 3D-Warp-Röhre (v0.1.6.74, Prompt cinematic_plasma §3/§4): Plasma-Grund-
// struktur + elektrische Filamente + HDR-Blitze auf dem EVE-Cyan-Indigo-
// Rohr (CylinderMesh 96/64, blend_add, pre-multipliziert).
//
// §3-NEUBAU Plasma: DIESEB PARALLAX-Ebenen (drei unterschiedliche
// Dichtefelder + Tiefen + Bewegungsgeschwindigkeiten, gewichtet
// d0*0.50 + d1*0.32 + d2*0.18) + weiche grossraeumige Luecken-Maske =>
// Volumen-Wolken mit dunklen Zwienscheiben statt transparenter Folie.
// (Fallback falls die Ebenen noch wie Folien wirken: begrenztes
// volumetrisches Raymarching mit adaptiver Sample-Zahl — s. Abschluss-
// bericht; visuell nicht überprüfbar ohne Renderer.)
//
// §3 Filamente: Ridged Noise NUR lokal als elektrisch Verästelung
// (axial gestaucht fq = q*vec2(2.0, 0.42), pow(ridge,6)+0.5*pow(ridge2,8))
// mit weicher lokaler Maske + HDR-Energie-Knoten. KEINE flächendeckenden
// geschlossenen Konturlinien. Das 6.73-Voronoi-F2-F1-Netz entfällt.
//
// §4 Blending: RGB PRE-MULTIPLIZIERT (ALBEDO = col*alpha, ALPHA = 1.0)
// + blend_add => identisch, ob der Treiber src*srcAlpha+dst oder src+dst
// wertet. alpha_cap deckelt das Cruise-Alpha (Sonnensystem durchscheint);
// der Combined-Blitz (flash_intensity) gibt cap_eff auf 1.0 frei. Plasma +
// Filamente werden VOR dem Cap zu EINER Energie kombiniert (keine
// unkontrollierte mehrfache additiv UEberlagerung).
//
// Nahtloser Umfang: CIRC_PERIOD ganzzahlig, x-Frequenzen ganzzahlige
// Multiple, value_noise_p wrappt das Gitter via mod(i.x, px_period),
// fbm_p verdoppelt Periode pro Oktave. Render-Modi wie 6.72 (unshaded/
// blend_add/depth_draw_never/cull_front — WHY im 6.72-Kopf, unveraendert).

uniform float intensity : hint_range(0.0, 1.0) = 0.0;
uniform float alpha_cap : hint_range(0.0, 1.0) = 0.35;
// Oktavenzahl des FBM — warp_fx_4k_sharp (true: 5 cinematic, false: 2).
uniform float octaves : hint_range(1.0, 5.0) = 4.0;
// Rohrlaenge in Metern (muss zu TUNNEL_LENGTH_M in warp_tunnel.gd passen).
uniform float tube_length = 200.0;

// v0.1.6.74 Layer-Gewichte (warp_visual_weights.gd Mode A / Mode B
// Timeline) — speist warp_tunnel.gd::set_hull(..., weights).
uniform float plasma_intensity : hint_range(0.0, 1.0) = 0.0;
uniform float filament_intensity : hint_range(0.0, 1.0) = 0.0;
uniform float flash_intensity : hint_range(0.0, 1.0) = 0.0;

// --- v0.1.6.74 Debug-Preview-Uniforms (Prompt cinematic_plasma, additiv) —
// Defaults halten das Spiel-Verhalten EXAKT (Faktoren 1.0, Seed 0, Zeit aus
// TIME); der reguläre Pfad schreibt sie NIE (nur warp_tunnel.gd::
// set_debug_uniforms via RAGESPACE_WARP_DEBUG-Preview). ---
uniform float plasma_density = 1.0;      // Wolken-Dichte-Skalierung
uniform float plasma_flow = 1.0;         // Ström-Tempo aller Parallax-Ebenen
uniform float plasma_turbulence = 1.0;   // Twist- + Domain-Warp-Amplituden
uniform float filament_density = 1.0;    // Verästelungs-Frequenz (x-periodisch erhalten)
uniform float filament_brightness = 1.0; // Filament-Farbe + HDR-Knoten
uniform float hdr_emission = 1.0;        // C_HDR-Spitzen-Verstärkung
uniform float debug_seed = 0.0;          // fixer Rausch-Versatz (reproduzierbare Screenshots)
uniform float debug_time = -1.0;         // >= 0: feste Animationszeit (Scrub/Step/Pause)

// Axiale Koordinate 0 = fernes Ende (Fluchtpunkt) .. 1 = Nahe Ende
// (Richtung Linse) — aus VERTEX.y (Objektraum).
varying float v_axial;

// --- Look-Konstanten (EVE-Cyan-Indigo, wie 6.72) ---
const vec3 C_INDOGO   = vec3(0.01, 0.04, 0.12); // tiefer Indigo-Tal-Grund
const vec3 C_ELECTRIC = vec3(0.06, 0.48, 0.98); // elektrisch-blau
const vec3 C_CYAN     = vec3(0.28, 0.92, 1.0);  // Cyan-Wellensaum
const vec3 C_HDR      = vec3(2.3, 2.7, 3.1);    // HDR-Spitzen (Blitz)

// Nahtlose x-Periodik (ganzzahlig => Nahtlosigkeit bleibt).
const float CIRC_PERIOD = 8.0;
const float AXIAL_SCALE = 12.0;
// Parallax-Ebenen: unterschiedliche Ström-Tempi (Tiefe, §3).
const float PLASMA_SPEED0 = 4.0;  // tiefe Wolken (langsam, gross)
const float PLASMA_SPEED1 = 7.0;  // mittlere Ebene
const float PLASMA_SPEED2 = 11.0; // feine Wedges (schnell)
// Doppel-Twist (gegenläufig) + Domain-Warp.
const float TWIST1_K = 9.0; const float TWIST1_W = 1.7; const float TWIST1_AMP = 0.14;
const float TWIST2_K = 5.0; const float TWIST2_W = 1.1; const float TWIST2_AMP = 0.20;
const float WARP1 = 0.55;
const float WARP2 = 0.35;

// --- Selbstgeschriebene GLSL-Standardbausteine (kein externer Code) ---
float hash21(vec2 p) {
	p = fract(p * vec2(123.34, 345.45));
	p += dot(p, p + 34.345);
	return fract(p.x * p.y);
}

// Value-Noise mit x-Periodik: das Gitter wird modulo px_period gewrappt
// => nahtlos am Zylinder-Naht (UV.x 0 == 1).
float value_noise_p(vec2 p, float px_period) {
	vec2 i = floor(p);
	vec2 f = fract(p);
	f = f * f * (3.0 - 2.0 * f);
	float i0 = mod(i.x, px_period);
	float i1 = mod(i.x + 1.0, px_period);
	float a = hash21(vec2(i0, i.y));
	float b = hash21(vec2(i1, i.y));
	float c = hash21(vec2(i0, i.y + 1.0));
	float d = hash21(vec2(i1, i.y + 1.0));
	return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

// FBM mit LAUFX OKTAVENZAHL. Normalisierte Amplituden => Ergebnis ~0..1;
// jede Oktave verdoppelt Frequenz UND x-Periode (ganzzahlig).
float fbm_p(vec2 p, int n_oct, float px_period) {
	float sum = 0.0;
	float amp = 0.5;
	float norm = 0.0;
	for (int i = 0; i < 5; i++) {
		if (i >= n_oct) {
			break;
		}
		sum += value_noise_p(p, px_period) * amp;
		norm += amp;
		p *= 2.0;
		px_period *= 2.0;
		amp *= 0.5;
	}
	return sum / max(norm, 0.001);
}

void vertex() {
	// v: 0 = fernes Ende (Fluchtpunkt), 1 = Nahe Ende (Linse). Aus
	// VERTEX.y (Objektraum, garantiert) statt UV.y.
	v_axial = clamp(VERTEX.y / tube_length + 0.5, 0.0, 1.0);
}

void fragment() {
	float v = v_axial;
	float circ = UV.x;

	// Debug-Preview-Zeitbasis: debug_time >= 0 friert/scrubbt die Animation
	// (Harness-Uhr), sonst wandelt TIME weiter. plasma_flow skaliert ALLE
	// Ström-Tempi; plasma_turbulence die Verformung; debug_seed verschiebt
	// die Rausch-Realisationen (Nahtlosigkeit bleibt erhalten).
	float at = (debug_time >= 0.0 ? debug_time : TIME) * plasma_flow;
	vec2 sd = vec2(debug_seed * 7.31, debug_seed * 3.97);

	// Fluchtpunkt-Tiefe: fernes Ende eng gebündelt (v->0), Nahes Ende
	// weit aufgefächert (v->1). Nahtlose x-Periodik: ganzzahlige x-Freq.
	float radial = 1.0 / (v + 0.12);
	vec2 q = vec2(circ * CIRC_PERIOD, v * AXIAL_SCALE * radial);

	int n_oct = int(round(clamp(octaves, 1.0, 5.0)));

	// --- §3 Plasma: DREI PARALLAX-Ebenen, je eigenes Dichtefeld +
	// Ström-Tempo + Tiefe (differenzielle Bewegung erzeugt echtes
	// Parallax-Tiefen-Gefuehl). Doppel-Twist + Domain-Warp verweben
	// die Felder zu grossraeumigen weichen Gebilden. ---
	float w1 = TWIST1_AMP * sin(TWIST1_K * v + at * TWIST1_W);
	float w2 = -TWIST2_AMP * sin(TWIST2_K * v - at * TWIST2_W);
	float tw = (w1 + w2) * plasma_turbulence;
	float warp_x = (WARP1 * sin(at * 0.7 + v * 5.0) + WARP2 * sin(at * 0.4 - v * 11.0)) * plasma_turbulence;
	vec2 q0 = vec2((circ + tw * 1.0 + warp_x * 0.05) * CIRC_PERIOD, q.y) + vec2(0.0, at * PLASMA_SPEED0) + sd;
	vec2 q1 = vec2((circ + tw * 1.6 + warp_x * 0.08) * CIRC_PERIOD, q.y) + vec2(at * 0.6, at * PLASMA_SPEED1) + sd;
	vec2 q2 = vec2((circ + tw * 2.3) * CIRC_PERIOD, q.y) + vec2(-at * 1.1, at * PLASMA_SPEED2) + sd;

	float d0 = fbm_p(q0, n_oct, CIRC_PERIOD);
	float d1 = fbm_p(q1, n_oct, CIRC_PERIOD);
	float d2 = fbm_p(q2, n_oct, CIRC_PERIOD);
	float density = d0 * 0.50 + d1 * 0.32 + d2 * 0.18;

	// Weiche grossraeumige Luecken-Maske: dunkle Zwienscheiben zwischen
	// hellen Gebilden => Volumen-Wolken-Optik statt flacher Folie.
	float gap = smoothstep(0.34, 0.62, fbm_p(vec2(circ * 3.0, q.y * 0.6 + at * 0.5), 2, 3.0));
	float cloud = density * (0.45 + 0.55 * gap) * 1.5 * plasma_density;

	// Plasma-Farbe: Indigo-Tal -> elektrisch-blau -> Cyan-Saum (HDR-Spitzen).
	vec3 pcol = C_INDOGO;
	pcol = mix(pcol, C_ELECTRIC, smoothstep(0.15, 0.55, cloud));
	pcol = mix(pcol, C_CYAN, smoothstep(0.50, 0.90, cloud));

	// --- §3 Filamente: Ridged Noise NUR lokal (axial gestaucht, weiche
	// Maske, HDR-Knoten) — elektrisch Verästelung, keine flächendeckenden
	// Konturlinien. ---
	vec2 fq = q * vec2(2.0, 0.42) * filament_density + sd;
	float rg = fbm_p(fq, n_oct, CIRC_PERIOD * 2.0 * filament_density);
	float ridge = pow(1.0 - abs(rg * 2.0 - 1.0), 6.0) + 0.5 * pow(1.0 - abs(fbm_p(fq + vec2(3.7, 1.9), n_oct, CIRC_PERIOD * 2.0 * filament_density) * 2.0 - 1.0), 8.0);
	// Weiche lokale Maske: Filamente nur in einzelnen Wolken-Schleiern
	// (kein flächendeckendes Netz).
	float fm = smoothstep(0.55, 0.85, fbm_p(vec2(circ * 4.0, q.y * 1.3 - at * 0.4), 2, 4.0));
	float filament = clamp(ridge * fm, 0.0, 1.0);
	// HDR-Energie-Knoten an den hellsten Verästelungen.
	float knot = smoothstep(0.82, 1.0, ridge);

	// --- §4 Blending: Plasma + Filamente VOR dem Cap zu EINER Energie
	// kombiniert (keine mehrfache additiv UEberlagerung). Pre-multipliziert:
	// RGB = col*alpha, ALPHA = 1.0, blend_add => treiberunabhaengig korrekt. ---
	float plasma_w = plasma_intensity;
	float filam_w = filament_intensity;
	float base_a = clamp(cloud * plasma_w + filament * 0.9 * filam_w, 0.0, 1.0);
	vec3 base_col = (pcol * cloud * plasma_w + (C_CYAN * 1.2 + C_HDR * 0.6 * knot * hdr_emission) * filament * filam_w * filament_brightness)
		/ max(base_a, 0.001);

	// --- §5 Blitze (flash_intensity): Helligkeit + Cap-Freigabe, ohne
	// eigenes Alpha-Overlay (keine unkontrollierte additiv UEberlagerung). ---
	float flash = clamp(flash_intensity, 0.0, 1.0);
	vec3 energy_col = mix(base_col, C_HDR * hdr_emission, flash * 0.6);
	float energy_a = clamp(base_a * (1.0 + flash * 0.3), 0.0, 1.0);

	// alpha_cap deckelt das Cruise-Alpha (Sonnensystem durchscheint);
	// der Combined-Blitz hebt den Deckel auf 1.0 (Flash = Moment, kein
	// Cruise-Zustand). Falloff (6.72-Design): der ferne Fluchtpunkt
	// bleibt als "Fenster" zum Sonnensystem frei, das Nahe Ende weicht
	// weich vor der Linse aus.
	float cap_eff = mix(alpha_cap, 1.0, flash);
	float falloff = smoothstep(0.0, 0.22, v) * (1.0 - smoothstep(0.78, 1.0, v));
	float a = clamp(min(energy_a, cap_eff) * intensity * falloff, 0.0, 1.0);

	// Pre-multipliziert: RGB = col*alpha, ALPHA = 1.0 => treiben-
	// unabhaengig identisch zu src*srcAlpha+dst und src+dst (§4).
	ALBEDO = clamp(energy_col * a, 0.0, 8.0);
	ALPHA = 1.0;
}
