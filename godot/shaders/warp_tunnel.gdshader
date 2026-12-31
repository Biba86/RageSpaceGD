shader_type spatial;
render_mode unshaded, blend_add, depth_draw_never, cull_front;

// 3D-Warp-Röhre (v0.1.6.72, Prompt eve_tunnel): der EVE-Warp-Tunnel als
// echtes 3D-Zylinderrohr (CylinderMesh 96/64, KEINE Caps — Nutzer-
// Vorgabe) mit prozeduralem Domain-Warping-FBM. Farbrampe: EVE-Cyan-
// Indigo-HDR (Nutzer-Entscheidung 31.12. — ersetzt das 6.71-blau-weisse
// Schema; warptunnel.mp4 ist nur noch die Zeit-Referenz fuer die Huelle
// in warp_fx.gd, nicht die Farbvorgabe).
//
// Render-Modi (Prompt-Nutzer-Vorgabe):
// - unshaded:  keine Beleuchtung — das Rohr ist reines Leuchtmittel.
// - blend_add: additiv ueber dem Weltraum (Sternenhimmel bleibt durch).
// - depth_draw_never: das Rohr schreibt KEINE Tiefenwerte. Begruendung
//   (Prompt-Frage): der Depth-TEST bleibt AKTIV (Standard) — deckende
//   Objekte (Schiff, Planeten davor) verwerfen die Rohr-Fragmente
//   korrekt dahinter; das Rohr selbst deckt nichts ab (additiv).
//   depth_draw_ok waere falsch: es wuerde die Speedline-Partikel +
//   das Warp-Licht hinter der Wand verdecken. Die Prompt-Fallback-
//   Empfehlung depth_test_disabled + render_priority ist bewusst
//   NICHT uebernommen: ohne Depth-Test wurde die FERNE Wand (hinter
//   dem Schiff) das Schiff additive ueberwaschen — das Schiff muss
//   sauber bleiben. Kein Skybox-Trick noetig: BG_SKY laeuft immer
//   zuerst (tieftestlos), die additiv gezeichnete Rohr liegt darueber.
// - cull_front: von INNEN sind nur Rueckseiten sichtbar — die
//   Frontseiten (Aussenwand) werden verworfen.
//
// Alpha-Semantik (robust gegen beide blend_add-Treiber-Varianten):
// RGB ist PREMULTIPLIERT (col * alpha), ALPHA = 1.0 — damit gilt das
// Ergebnis identisch, ob der Treiber blend_add als src*srcAlpha + dst
// oder als src + dst wertet. Der alpha_cap-Deckel wirkt so in beiden
// Faellen (Transparenz-Pflicht 6.71: Sonnensystem muss durchscheinen).

uniform float intensity : hint_range(0.0, 1.0) = 0.0;
uniform float alpha_cap : hint_range(0.0, 1.0) = 0.35;
// Oktavenzahl des FBM — von warp_fx_4k_sharp gesteuert (true: 4,
// false: 2 — Bestands-Option wiederverwendet, Prompt-Perf-Wache).
uniform float octaves : hint_range(1.0, 4.0) = 4.0;
// Rohrlaenge in Metern (muss zu TUNNEL_LENGTH_M in warp_tunnel.gd
// passen — dort der WHY-Wert).
uniform float tube_length = 200.0;

// Axiale Koordinate 0 = fernes Ende (Fluchtpunkt) .. 1 = Nahe Ende
// (Richtung Linse) — aus VERTEX.y (Objektraum) statt UV.y: Garantie
// unabhaengig von Godots UV-V-Konvention auf CylinderMesh.
varying float v_axial;

// --- Look-Konstanten (Prompt-Farbwerte, EVE-Cyan-Indigo) ---
const vec3 C_INDOGO   = vec3(0.01, 0.04, 0.12); // tiefer Indigo-Tal-Grund
const vec3 C_ELECTRIC = vec3(0.06, 0.48, 0.98); // elektrisch-blau
const vec3 C_CYAN     = vec3(0.28, 0.92, 1.0);  // Cyan-Wellensaum
const vec3 C_HDR      = vec3(2.3, 2.7, 3.1);    // HDR-Spitzen (Blitz)

// Nahtlose x-Periodik: CIRC_PERIOD ist GANZZahlig und das Value-Noise-
// Gitter wird pro Oktave modulo Periode gewrappt => das Rausch wieder-
// holt sich exakt am Naht-Segment (UV.x 0 == 1). Jede FBM-Oktave
// verdoppelt Frequenz UND Periode (8 -> 16 -> 32 -> 64, ganzzahlig).
const float CIRC_PERIOD = 8.0;
// Axiale Rausch-Skalierung + Stoem-Tempo (Prompt: "hohe
// Laeingeschwindigkeit uv.y - TIME*speed"): Merkmale laufen vom
// fernen Fluchtpunkt (v=0) zur Linse (v=1); 7/12 ~= 0.58 Rohrlaengen/s
// => ein Merkmal durchlaeuft die 200-m-Roehre in ~1.7 s (kein
// strobe-artiges Aliasing bei 60 fps).
const float AXIAL_SCALE = 12.0;
const float FLOW_SPEED  = 7.0;
// Gegenlaeufiger Doppel-Twist (Prompt: uv.x + sin(uv.y*k + TIME*w) mit
// zweitem Sinus UMGEKEHRTEM Vorzeichen) — feine, fluessige Rippen.
const float TWIST1_K = 9.0; const float TWIST1_W = 1.7; const float TWIST1_AMP = 0.30;
const float TWIST2_K = 5.0; const float TWIST2_W = 1.1; const float TWIST2_AMP = 0.45;
// Duenne Laengs-Filamente ("warptunnel.mp4-Seel"): FIL_LINES Zellen pro
// Circuits-Periode => 8*96 = 768 Linien-Zellen ueber den Voll-
// umfang (~12 cm/Zelle bei 15-m-Radius). Die Lagen-Hashes werden
// modulo 768 gewrappt => auch die Filamente sind nahtlos.
const float FIL_LINES = 96.0;
const float FIL_CELLS = CIRC_PERIOD * FIL_LINES; // 768 — Naht-Periode
const float FIL_SEGMENTS = 5.0; // Dash-Zyklen entlang der Achse

// --- Selbstgeschriebene GLSL-Standardbausteine (Prompt: KEIN externer
// Code — Lizenz) — klassisches Hash-/Value-Noise-Rezept ---
float hash21(vec2 p) {
	p = fract(p * vec2(123.34, 345.45));
	p += dot(p, p + 34.345);
	return fract(p.x * p.y);
}

// Value-Noise mit x-Periodik: das Gitter wird modulo px_period
// gewrappt => nahtlos am Zylinder-Naht (UV.x 0 == 1).
float value_noise_p(vec2 p, float px_period) {
	vec2 i = floor(p);
	vec2 f = fract(p);
	f = f * f * (3.0 - 2.0 * f); // smoothstep-Kurve
	float i0 = mod(i.x, px_period);
	float i1 = mod(i.x + 1.0, px_period);
	float a = hash21(vec2(i0, i.y));
	float b = hash21(vec2(i1, i.y));
	float c = hash21(vec2(i0, i.y + 1.0));
	float d = hash21(vec2(i1, i.y + 1.0));
	return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

// FBM mit LAUFX OKTAVENZAHL (warp_fx_4k_sharp: true => 4, false => 2).
// Normalisierte Amplituden (0.5/0.25/...) => das Ergebnis bleibt
// ~0..1 unabhaengig von der Oktavenzahl; jede Oktave verdoppelt
// Frequenz und x-Periode (ganzzahlig => Nahtlosigkeit bleibt).
float fbm_p(vec2 p, int n_oct, float px_period) {
	float sum = 0.0;
	float amp = 0.5;
	float norm = 0.0;
	for (int i = 0; i < 4; i++) {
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
	float u = UV.x; // Umfangs-Richtung (nahtlos via ganzzahlige Perioden)
	float v = v_axial;

	// Doppelte Domain-Warpung mit gegenlaeufigem Twist (Prompt):
	// erster Sinus mit +TIME*w, zweiter mit -TIME*w.
	float twist = sin(v * TWIST1_K + TIME * TWIST1_W) * TWIST1_AMP
		+ sin(v * TWIST2_K - TIME * TWIST2_W) * TWIST2_AMP;
	// Hohe Laeingeschwindigkeit (Prompt): das Feld laeuft vom
	// Fluchtpunkt (v=0) zur Linse (v=1).
	float flow = v * AXIAL_SCALE - TIME * FLOW_SPEED;
	vec2 p = vec2(u * CIRC_PERIOD + twist, flow);

	// Energie-Feld (FBM, Oktavenzahl aus warp_fx_4k_sharp).
	float e = fbm_p(p, int(octaves), CIRC_PERIOD);

	// Duenne helle Laengs-Filamente (Speed-Streaks): feste (getwistete)
	// Umfangs-Lagen, pro Lage ein Hash => Tempo/Phase/Helligkeit;
	// Dashes fliessen axial zur Linse. Breite folgt fwidth =>
	// resolutionsunabhaengig "4K-scharf" (MSAA-geeignet).
	float line_pos = (u * CIRC_PERIOD + twist) * FIL_LINES;
	float line_id = floor(line_pos);
	float line_f = fract(line_pos);
	float h = hash21(vec2(mod(line_id, FIL_CELLS), 17.0));
	float width = clamp(fwidth(line_pos) * 1.2, 0.025, 0.14);
	float core = 1.0 - smoothstep(0.0, width, abs(line_f - 0.5));
	float seg = fract(v * FIL_SEGMENTS - TIME * (2.0 + 4.0 * h) + h * 29.0);
	float seg_shape = smoothstep(0.0, 0.12, seg) * (1.0 - smoothstep(0.50, 0.85, seg));
	float lit = smoothstep(0.25, 0.75, h); // nur ein Teil der Zellen leuchtet
	float fil = core * seg_shape * lit * (0.4 + 0.6 * h);

	// EVE-Cyan-Indigo-Farbrampe (Prompt-Farbwerte): Indigo-Taeler ->
	// elektrisch-blau -> Cyan-Wellekaemmme; Filamente heben Cyan.
	vec3 col = mix(C_INDOGO, C_ELECTRIC, smoothstep(0.10, 0.55, e));
	col = mix(col, C_CYAN, smoothstep(0.55, 0.85, e));
	col += C_CYAN * fil * 0.9;

	// HDR-Spitzen nur beim Blitz (flash = dieselbe Definition wie im
	// Screen-Layer: smoothstep(0.60, 0.95, intensity)); konzentriert
	// auf Kaemme + Filamente. vec3(2.3,2.7,3.1) liegt WEIT ueber dem
	// Glow-Threshold (1.0) => echter Bloom-Lichthof (space_environment).
	float flash = smoothstep(0.60, 0.95, intensity);
	float peak = smoothstep(0.70, 1.0, e) + fil * 0.6;
	col += C_HDR * flash * peak * 0.85;

	// Doppelter Alpha-Falloff (Prompt): ferner Fluchtpunkt frei
	// (Sonnensystem-Fenster) + weiches Auslaufen kurz vor der Linse.
	// (smoothstep(1.0, 0.78, v) der Prompt-Schreibweise ist mirror-
	// definiert; hier als 1.0 - smoothstep(0.78, 1.0, v) — identisch,
	// aber GLSL-sauber.)
	float falloff = smoothstep(0.0, 0.22, v) * (1.0 - smoothstep(0.78, 1.0, v));

	// Transparenz-Pflicht (Nutzer 6.71): alpha_cap deckelt das
	// Cruise-Alpha (Sonnensystem durchscheint); Flash-Peaks duerfen
	// darueber (cap_eff -> 1.0 — Design-Entscheidung 6.71.1).
	float cap_eff = mix(alpha_cap, 1.0, flash);
	float energy = intensity * (0.22 + 0.78 * e + fil * 0.85);
	float alpha = clamp(min(energy, cap_eff) * falloff, 0.0, 1.0);

	// blend_add-robust (Kopf-Kommentar): premultiplied RGB + ALPHA 1.0.
	ALBEDO = col * alpha;
	ALPHA = 1.0;
}