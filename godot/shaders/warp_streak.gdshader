shader_type canvas_item;

// Warp-Streaks (v0.1.6.71, Prompt warptunnel): blau-weisse radiale
// "Hyperraum"-Strichel vom Bildzentrum nach aussen — 4K-scharf und
// transparent (alpha_cap), damit das Sonnensystem durchscheint.
//
// 4K-Schaerfe: REIN ANALYTISCHES Muster (Hash + smoothstep-Fenster,
// keine Bitmap-Textur) => aufloesungsunabhaengig — Dash-Kanten bleiben
// bei 3840x2160 subpixel-scharf (200 Winkelsegmente ~ 68 px Breite bei
// 4K, Dichte 9 Zyklen ueber die halbe Bildhoehe ~ 240 px pro Dash).
// filter_linear_mipmap am screen_tex verhindert Aliasing der
// Hintergrund-Probe; sharp_4k steuert das harte (0.10) vs. weiche
// (0.26) smoothstep-Fenster fuer schwache GPUs (Option warp_fx_4k_sharp).

uniform sampler2D screen_tex : hint_screen_texture, filter_linear_mipmap;

// Huelle-Kurve 0..1 (warp_fx.gd::warp_fx_hull, pro Frame geglaettet).
uniform float intensity : hint_range(0.0, 1.0) = 0.0;

// Cruise-Deckel (Grafik-Option warp_fx_alpha_cap): Strichel-Alpha im
// Cruise-Bereich wird darauf begrenzt — Sonnensystem-Sichtbarkeit.
// Flash-Peaks duerfen darueber hinaus (Design-Entscheidung v0.1.6.71).
uniform float alpha_cap : hint_range(0.0, 1.0) = 0.35;

// 1.0 = harte Dash-Kanten (4K-scharf); 0.0 = weichere Filterung.
uniform float sharp_4k : hint_range(0.0, 1.0) = 1.0;

// Viewport-Groesse in Pixeln (setzt warp_fx.gd bei Aenderung) —
// aspect-korrigierte Radialkoordinaten halten den Tunnel auf jedem
// Display kreisruend (1.0 = halbe Bildhoehe).
uniform vec2 resolution = vec2(1920.0, 1080.0);

float hash11(float p) {
	return fract(sin(p * 12.9898) * 43758.5453);
}

// Eine Strichel-Lage: Winkelsegmente, pro Segment ein Hash => Variety in
// Dichte/Tempo/Helligkeit. Dashes fließen vom Zentrum nach aussen
// (fract(radius*dichte - TIME*tempo)). window = harte Kantenbreite,
// duty = Dash-Anteil des Zyklus (der Rest ist Luecke).
float streak_layer(float radius, float angle, float segments, float density, float speed, float seed, float window, float duty) {
	float seg = floor((angle / TAU) * segments);
	float h1 = hash11(seg * 1.73 + seed);
	float h2 = hash11(seg * 3.17 + seed + 17.0);
	float dash = fract(radius * density - TIME * speed * (0.5 + h1));
	float shape = smoothstep(0.0, window, dash) * (1.0 - smoothstep(duty, duty + window, dash));
	return shape * (0.35 + 0.65 * h2);
}

void fragment() {
	// Aspect-korrigierte Radialkoordinaten (resolution-Uniform):
	// 1.0 = halbe Bildhoehe => zirkulärer Tunnel auf jedem Display.
	vec2 p = (SCREEN_UV - vec2(0.5)) * vec2(resolution.x / max(resolution.y, 1.0), 1.0);
	float radius = length(p);
	float angle = atan(p.y, p.x);

	// Zweilagig (Prompt: "Segment-Anzahl 96 -> ~200, ZWEITELAGERIG"):
	// feine + grobe Strichel fuer Variety in Lange/Helligkeit.
	float fine = streak_layer(radius, angle, 200.0, 9.0, 1.9, 0.0, mix(0.26, 0.10, sharp_4k), mix(0.55, 0.35, sharp_4k));
	float coarse = streak_layer(radius, angle, 90.0, 4.0, 1.1, 41.0, mix(0.30, 0.16, sharp_4k), mix(0.60, 0.42, sharp_4k));

	// Sichtkegel frei halten; zum Screen-Rand hin ausblenden.
	float band = smoothstep(0.22, 0.55, radius);
	float edge = 1.0 - smoothstep(0.95, 1.45, radius);

	// Kern-Glow am Bildzentrum — leuchtet NUR beim Blitz-Peak auf
	// (Prompt: "Kern-Glow <= 0.5, nur beim Blitz"; Halo ~radius 0.11,
	// halb so gross wie der Sichtkegel-Freihalt bei 0.22).
	float flash = smoothstep(0.60, 0.95, intensity);
	float glow = (1.0 - smoothstep(0.0, 0.22, radius)) * flash * 0.5;

	// Transparenz (Kern des Wunsches): Strichel-Alpha im Cruise-Bereich
	// auf alpha_cap deckeln; cap_eff -> 1.0 beim Blitz, damit die
	// Flash-Peaks (1.0/0.9, laut Huellekurve ungedeckelt) wirken duerfen.
	float cap_eff = mix(alpha_cap, 1.0, flash);
	float streaks = fine * 0.75 + coarse * 0.45;
	float alpha = min(intensity * streaks, cap_eff) * band * edge;

	// Blau-weisser radialer Gradient (Prompt-Farbwerte: Kern
	// vec3(0.85,0.92,1.0), Aussenkante kuehler blau vec3(0.35,0.55,
	// 1.0)) + dezenter Anteil des Screen-Inhalts dahinter
	// (Sonnensystem) als Farbstimmung. Kein `return` in fragment()
	// (GDShader-Verbot) — intensity 0 => alpha 0 ergibt sich aus min().
	vec3 behind = texture(screen_tex, SCREEN_UV).rgb;
	vec3 grad = mix(vec3(0.85, 0.92, 1.0), vec3(0.35, 0.55, 1.0), smoothstep(0.15, 1.05, radius));
	vec3 col = grad * (0.9 + 0.35 * flash) + behind * 0.12;

	COLOR = vec4(col, clamp(alpha + glow, 0.0, 1.0));
}