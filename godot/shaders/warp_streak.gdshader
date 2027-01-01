shader_type canvas_item;

// Warp-Streaks Layer-C-NEUBAU (v0.1.6.74, Prompt cinematic_plasma §2):
// Echte perspektivische Lichtpartikel mit kontinuierlichen Bewegungsbahnen
// — KEINE Winkelsonnenraster-Zellen mehr. Der 6.71/72-Hash layer_teilte
// den Umfang in `floor((angle/TAU)*segments)` diskrete Zellen und hash-te
// PRO ZELLE => sichtbare Barcode-/Kamm-Periodik (Nutzer-Befund). Diese
// Fassung entfernt die Winkelperiodik STRUKTURELL: jede der ~48 Partikel
// hat eine EINZARTIGE Hash-Winkel-Position (kein Gitter), eine eigene
// Tiefe und ein eigenes Tempo, und zieht einen langen zusammenhaengenden
// Schweif (Perspektive: nah = lang + heiß, fern = kurz + kuehl).
//
// Pflicht-Ergaenzungen (Nutzer-Freigabe 6.74 §2): lange zusammenhaengende
// Streifen, unterschiedliche Tiefen/Geschwindigkeiten, helle cyan-weiße
// Kerne, weiche laengliche Schweife, KEINE periodischen Unterbrechungen
// (Tiefes-Wrap per Depth-Fade unsichtbar gemacht), kein Raster/Kamm,
// keine erkennbare Winkelperiodik.
//
// Dieser Screen-Layer traegt ZUSAETZLICH das Energie-Portal (Layer D,
// portal_intensity — offener Wirbel, Zentrum frei) und die Kern-Blitze
// (Layer E: flash1 weiss-cyan Eintritt / flash2 weiss-violett Austritt).
// alpha_cap deckelt das Cruise-Alpha (Sonnensystem durchscheint); der
// Combined-Blitz gibt cap_eff auf 1.0 frei (6.71.1-Design). Blend:
// canvas_item Standard (COLOR = vec4(col, alpha)) — der 3D-Rohr-Layer
// (warp_tunnel.gdshader, blend_add) übernimmt die additative Wand.
//
// 4K-Schaerfe: rein ANALYTISCH (Hash + Distanz-Fenster, keine Bitmap).
// Pixel-AB am Schweif/Kern aus `resolution` (kein fwidth — das war auf
// CanvasItem unzuverlaessig); sharp_4k haertet das Kern-Fenster.
// debug_seed: fixe Seeds fuer reproduzierbare Screenshots (Debug-Preview).

uniform float intensity : hint_range(0.0, 1.0) = 0.0;

// Cruise-Deckel (Grafik-Option warp_fx_alpha_cap): Streifen-Alpha im
// Cruise-Bereich darauf begrenzt — Sonnensystem-Sichtbarkeit.
uniform float alpha_cap : hint_range(0.0, 1.0) = 0.35;

// 1.0 = harte Kern-Kanten (4K-scharf); 0.0 = weichere Filterung.
uniform float sharp_4k : hint_range(0.0, 1.0) = 1.0;

// Viewport-Groesse in Pixeln (setzt warp_fx.gd) — aspect-korrigierte
// Radialkoordinaten halten den Tunnel auf jedem Display kreisruend.
uniform vec2 resolution = vec2(1920.0, 1080.0);

// v0.1.6.74 Layer-Gewichte (warp_visual_weights.gd Mode A / Mode B
// Timeline). portal/streak/flash1/flash2 + warp_phase speist warp_fx.gd
// pro Frame (STREAK_WEIGHT_KEYS).
uniform float portal_intensity : hint_range(0.0, 1.0) = 0.0;
uniform float streak_intensity : hint_range(0.0, 1.0) = 0.0;
uniform float flash1_intensity : hint_range(0.0, 1.0) = 0.0;
uniform float flash2_intensity : hint_range(0.0, 1.0) = 0.0;
uniform float warp_phase : hint_range(0.0, 1.0) = 0.0;
// Fixe Seeds fuer reproduzierbare Screenshots (Debug-Preview §6); 0.0 =
// natuerliche Hash-Seeds (TIME-getrieben).
uniform float debug_seed = 0.0;

// --- v0.1.6.74 Debug-Preview-Uniforms (additiv; Defaults = 6.74-Look) ---
uniform float streak_count = 48.0;   // aktive Partikelanzahl (1..PARTICLES)
uniform float streak_length = 1.0;   // Schweif-Längen-Skalierung
uniform float streak_speed = 1.0;    // Bewegungs-Tempo-Multiplikator
uniform float hdr_emission = 1.0;    // HDR-Kern-Helligkeit (C_CORE)
uniform float debug_time = -1.0;     // >= 0: feste Animationszeit (Scrub/Step)

// --- Perspektiv-Konstanten (Layer-C) ---
const float DEPTH_SPAN = 6.0;   // Tiefen-Fenster (z 0..DEPTH_SPAN, zyklisch)
const float Z_NEAR = 0.22;      // Naehere-Achse (vermeidet /0 am Nahesten)
const float PROJ = 0.34;        // R*FOCAL — projected radius = PROJ/(z+Z_NEAR)
const float TRAIL_SCREEN = 0.30; // Schweif-Laenge in Bild-Radius-Einheiten
const float HALO_MAX = 0.22;    // Halo-Weite + Early-Out-Schwelle
const int PARTICLES = 48;       // Ausgangswert (kein festes Limit, §2)

// --- Farbring (EVE-Cyan-Indigo, wie warp_tunnel.gdshader) ---
const vec3 C_CORE = vec3(0.82, 0.96, 1.00);  // cyan-weisser Kern (HDR)
const vec3 C_CYAN = vec3(0.30, 0.86, 1.00);  // Cyan-Mittel
const vec3 C_BLUE = vec3(0.16, 0.48, 1.00);  // Blau kuehler Schweif
const vec3 C_VIOLET = vec3(0.44, 0.26, 0.95); // Violett (kaltes Schweif-Ende)
const vec3 C_INDOGO = vec3(0.05, 0.07, 0.17); // Hintergrund-Schleier

float hash11(float p) {
	return fract(sin(p * 12.9898) * 43758.5453);
}


// Projektion: Bild-Radius aus Tiefe z (Perspektive). Nah (z->0) =>
// grosser Radius (raus aus dem Bild), fern (z->DEPTH_SPAN) => near the core.
float project_radius(float z) {
	return PROJ / (z + Z_NEAR);
}

// Ein Partikel (Layer C): Rueckgabe vec4(rgb = Farbe*Distanzprofil,
// a = Deckung). Radialer Schweif bei Winkel theta von rs_tail..rs_head,
// runde Kopfkugel an rs_head. Guenstiger radialer Early-Out skips ferne
// Pixel. KEINE Winkelsonnenraster-Zellen (§2): theta ist ein einzigartiger
// Hash pro Partikel (kein Gitter => keine Barcode-/Kamm-Periodik).
vec4 streak_particle(vec2 p, float r, int idx, float drive, float seed, float anim_t) {
	float fi = float(idx);
	float h_ang = hash11(fi * 1.17 + seed * 13.0 + 0.5);
	float h_dep = hash11(fi * 2.31 + seed * 7.0 + 3.1);
	float h_vel = hash11(fi * 3.71 + seed * 5.0 + 11.0);
	float h_tem = hash11(fi * 5.13 + seed * 3.0 + 23.0);

	float theta = h_ang * TAU;            // einzigartige Winkel-Position
	float speed = 0.55 + 0.90 * h_vel;    // unterschiedliche Geschw. (§2)

	// Kontinuierliche Bewegungsbahn: z laeuft von DEPTH_SPAN (fern) nach
	// 0 (nah) und wrappt. drive = globaler Antrieb (Intensität).
	float z = mod(h_dep * DEPTH_SPAN - anim_t * speed * (2.0 + 4.0 * drive) * streak_speed, DEPTH_SPAN);
	float rs_head = project_radius(z);
	float trail = TRAIL_SCREEN * (0.45 + 0.75 * h_vel) * (0.4 + 0.6 * drive) * streak_length;
	float rs_tail = max(rs_head - trail, 0.0);

	// Depth-Fade: am fernen Ende EINblenden, am nahen Ende AUSblenden =>
	// der mod()-Wrap ist unsichtbar (keine periodischen Unterbrechungen).
	float fade = (1.0 - smoothstep(DEPTH_SPAN * 0.72, DEPTH_SPAN, z)) * smoothstep(0.0, 0.55, z);

	// Guenstiger Early-Out (kein Trig): Radius-Abstand vom Schweif-Segment.
	float radial_off = max(0.0, max(r - rs_head, rs_tail - r));

	vec4 result = vec4(0.0);
	if (radial_off <= HALO_MAX) {
		// Radial-Segment in Karteesia (Winkel theta): A = Schweif-ende,
		// B = Kopf. Punkt-zu-Strecke-Distanz vom Pixel p.
		float ct = cos(theta);
		float st = sin(theta);
		vec2 A = rs_tail * vec2(ct, st);
		vec2 B = rs_head * vec2(ct, st);
		vec2 ab = B - A;
		float ab_len2 = max(dot(ab, ab), 0.0001);
		float t = clamp(dot(p - A, ab) / ab_len2, 0.0, 1.0);
		float dist = length(p - (A + t * ab));
		float head_dist = length(p - B);

		// Kern (cyan-weiss, HDR) + Halo (blau->violett nach Temperatur).
		// Weiche Gauß-Falloffs => von Haus aus pixel-antialiased.
		float core_w = mix(0.020, 0.011, sharp_4k);
		float halo_w = mix(0.080, 0.058, sharp_4k);
		float core = exp(-(dist * dist) / (core_w * core_w)) + exp(-(head_dist * head_dist) / (core_w * core_w * 2.5));
		float halo = exp(-(dist * dist) / (halo_w * halo_w));

		// Temperatur: heiss (cyan-weiss) nah/schnell, kuehl (violett) fern.
		float temp = clamp(h_tem * 0.55 + (rs_head / 1.5) * 0.45, 0.0, 1.0);
		vec3 halo_col = mix(C_VIOLET, mix(C_BLUE, C_CYAN, temp), temp);

		vec3 pc = (C_CORE * core * 1.8 * hdr_emission + halo_col * halo * 0.85) * fade;
		float contrib = clamp(core + halo * 0.7, 0.0, 1.0) * fade;
		result = vec4(pc, contrib);
	}
	return result;
}

void fragment() {
	// Aspect-korrigierte Radialkoordinaten (1.0 = halbe Bildhoehe).
	vec2 p = (SCREEN_UV - vec2(0.5)) * vec2(resolution.x / max(resolution.y, 1.0), 1.0);
	float r = length(p);
	float seed = debug_seed;
	float drive = clamp(intensity + streak_intensity, 0.0, 1.0);
	// Debug-Preview: feste Animationszeit (debug_time >= 0), sonst TIME.
	float anim_t = debug_time >= 0.0 ? debug_time : TIME;

	// Stationäre Layer (Streaks + Portal + Schleier) — werden von
	// alpha_cap gedeckelt (Sonnensystem-Sichtbarkeit).
	vec3 steady_col = vec3(0.0);
	float steady_a = 0.0;

	// --- Layer C: perspektivische Lichtpartikel (Streaks) ---
	if (streak_intensity > 0.001) {
		vec3 s_col = vec3(0.0);
		float s_a = 0.0;
		for (int i = 0; i < PARTICLES; i++) {
			if (float(i) >= streak_count) {
				break;
			}
			vec4 pc = streak_particle(p, r, i, drive, seed, anim_t);
			s_col += pc.rgb;
			s_a += pc.a;
		}
		steady_col += s_col * streak_intensity;
		steady_a += s_a * streak_intensity;
	}

	// --- Layer D: Energie-Portal (offener Wirbel, Zentrum frei) ---
	if (portal_intensity > 0.001) {
		float ang = atan(p.y, p.x);
		float swirl = sin(ang * 3.0 + anim_t * 2.2 - r * 9.0);
		float ring = smoothstep(0.015, 0.09, r) * (1.0 - smoothstep(0.16, 0.34, r));
		float p_shape = ring * (0.55 + 0.45 * swirl);
		vec3 p_col = mix(vec3(0.10, 0.42, 1.0), vec3(0.42, 0.90, 1.0), 0.5 + 0.5 * swirl);
		steady_col += p_col * p_shape * portal_intensity * 1.3;
		steady_a += p_shape * portal_intensity * 0.85;
	}

	// --- Hintergrund-Schleier (selectiv, statt Per-Partikel-Schwarz) ---
	float veil_a = intensity * 0.10 * (1.0 - 0.5 * smoothstep(0.0, 1.0, r));
	steady_col += C_INDOGO * veil_a;
	steady_a += veil_a;

	// --- Layer E: Blitze (flash1 Eintritt cyan-weiss / flash2 Austritt
	// violett-weiss) — OBENAUF (unbekappt, duerfen cap_eff ueber-
	// schreiten; 6.71.1-Design). Leichte radiale Betonung. ---
	float f1 = flash1_intensity;
	float f2 = flash2_intensity;
	float flash_focus = 0.75 + 0.25 * (1.0 - smoothstep(0.0, 1.1, r));
	vec3 flash_col = (vec3(0.80, 0.95, 1.00) * f1 + vec3(0.86, 0.76, 1.00) * f2) * flash_focus;
	float flash_a = (f1 + f2) * 0.92 * flash_focus;

	// Cap: alpha_cap deckelt das Cruise-Alpha (Sonnensystem durchscheint);
	// der Combined-Blitz gibt cap_eff auf 1.0 frei (6.71.1-Design). Die
	// Farben BLEIBEN voll — heisse Ueberlappungen darf der HDR-Frame-
	// buffer (Glow-Schwelle > 1.2) bloom-en: das sind die gewuenschten
	// hellen cyan-weissen Kerne (§2). Kein cap_ratio-Zurueckdimmen (das
	// wuerde gesaettigte Bereiche quadratisch abdunkeln).
	float cap_eff = mix(alpha_cap, 1.0, clamp(f1 + f2, 0.0, 1.0));
	float steady_capped = min(steady_a, cap_eff);

	vec3 col = steady_col + flash_col;
	float alpha = clamp(steady_capped + flash_a, 0.0, 1.0);
	COLOR = vec4(col, alpha);
}
