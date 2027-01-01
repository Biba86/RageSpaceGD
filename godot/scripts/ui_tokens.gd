extends RefCounted
## Zentrale Design-Tokens der In-Game-UI (v0.1.6.76, Schritt 1 der UI-
## Design-Grundlage) — Single Source of Truth fuer Farben, Abstaende,
## Rahmen-Geometrie und Zustands-Farben, damit keine Hex-Werte mehr
## verstreut werden. Muster: tooltip_style.gd / locales.gd (RefCounted +
## static funcs per preload, kein `class_name`, headless-sicher).
##
## Referenz-Bild: `godot/assets/ui/overview_frame.webp` (1344x756) — die
## visuelle Referenz. Der Fenster-Rahmen kommt seit v0.1.6.83 als 9-Slice-
## Textur aus `overview_frame_skin.svg` + `overview_frame_edge_lights.svg`
## (game_frame_builder.gd): Eck-Panzerung, Halo und Titelband bleiben fest,
## nur die flache Mittelzone wird beim Resize gestreckt. Akzent-/Text-Werte:
## bestehende Cockpit-Palette (cockpit_hud.gd, tooltip_style.gd).
## HUD-Konsole bleibt an hud_console.svg ausgerichtet.

# ---------------------------------------------------------------------------
# Text (Bestands-Palette cockpit_hud.gd — unveraendert uebernommen)
# ---------------------------------------------------------------------------
const TEXT_PRIMARY := Color("#d8ecf8")
## Titelband-Label ("OVERVIEW") — Referenz-Abtastung: gedaempftes Hellgrau.
const TEXT_TITLE := Color("#a9c2d0")
## Deutliche Sekundaer-/Disabled-Texte (abgeleitet aus TEXT_PRIMARY).
const TEXT_DISABLED := Color("#5d7280")

# ---------------------------------------------------------------------------
# Akzente (Bestands-Palette cockpit_hud.gd / tooltip_style.gd)
# ---------------------------------------------------------------------------
const ACCENT := Color("#29c5ff")
const ACCENT_SOFT := Color("#8ce4ff")
## Auswahl-/Sekundaerflaeche (cockpit_hud PANEL_FILL, 58 % Deckkraft).
const ACCENT_DEEP := Color("#155382")
const WARN := Color("#ff9a3c")
const OK := Color("#7ce87c")

# ---------------------------------------------------------------------------
# Fensterrahmen (Referenz-Abtastung overview_frame.webp; v0.1.6.81 nachgemessen)
# ---------------------------------------------------------------------------
## 2-px-Aussenkante des Rahmens (Referenz y=92/93; SVG: 2.5-px-Stroke).
## Vom Theme-Builder weitergenutzt — der Fenster-Rahmen selbst traegt
## seine Kanten seit v0.1.6.83 als Textur (FRAME_TEXTURE unten).
const FRAME_OUTER_LINE := Color("#296f9c")

# ---------------------------------------------------------------------------
# Flachen (Referenz-Abtastung; Alpha-Bytes = 0.92/0.97/0.96/0.95/0.55/0.58/
# 0.85/0.16/0.07/0.04/0.35 gerundet auf Hex)
# ---------------------------------------------------------------------------
## Content-Grundflaeche des Fensters. v0.1.6.80 (Design-Entscheidung):
## Alpha 0.92 -> 0.96 + Ton leicht gedunkelt (#0e2231 -> #102635) —
## Referenz-Zonen 0.91-0.95, dichter gegen den HDR-Himmel. Bei der
## Fenster-Lauf-Abnahme gegen den Spielhintergrund pruefen!
## v0.1.6.81: Referenz-Zone (30,48,62)-(31,50,69) bei Alpha ~0.94.
const BG_CONTENT := Color("#1e3040f0")
## Titelband (Referenz TITEL-PROFIL y=106..136; v0.1.6.80 nachgemessen:
## Band-Flaeche (24-33,53-76,72-98) bestaetigt den Token — keine Aenderung).
const BG_TITLE := Color("#1a4258f7")
## Kopfzeilen-Streifen der Tabelle (Referenz header_strip y=130).
const BG_HEADER := Color("#183549f5")
## Zeilen-Trennlinie (Referenz: Zeilenlinien dunkler als die Content-Basis,
## (8,37,56)/(14,40,61) — v0.1.6.81).
const ROW_LINE := Color("#0a2538e6")
## Zeilen-Trennlinie im Hellpunkt (Referenz y=185/137).
const ROW_LINE_PEAK := Color("#4a697c")
## Zeilen-Hover-Flaeche (Referenz content_top als Hover-Ton).
const ROW_HOVER := Color("#1d384c8c")
## Zeilen-Auswahl-Flaeche (cockpit ACCENT_DEEP, 58 %).
const ROW_SELECTED := Color("#15538294")
## Button-Grundflaeche (abgeleitet: BG_TITLE gedimmpt).
const BG_BUTTON := Color("#16283ad9")
## Button-Hover-Flaeche (Referenz Hover-Ton wie ROW_HOVER, dichter).
const BG_BUTTON_HOVER := Color("#1d384cd9")
## Button-Disabled-Flaeche (abgeleitet: BG_CONTENT gedimmpt).
const BG_BUTTON_DISABLED := Color("#0d182699")
## Button-Disabled-Rand (v0.1.6.82: eigener Token — bisheriger Ton #1a394e
## bleibt erhalten; der historische Konflikt mit dem Eck-Platten-Ton ist
## seit v0.1.6.83 erledigt — der prozedurale Eck-Stack ist raus).
const BUTTON_BORDER_DISABLED := Color("#1a394e")

# ---------------------------------------------------------------------------
# Geometrie: Rahmen (Px)
# ---------------------------------------------------------------------------
## v0.1.6.83: 9-Slice-Textur-Rahmen (game_frame_builder.gd)
## Skin (640x700): Body (48,48,544,604) rx5, 64-px-Eck-Panzerung, Halo +
## Corner-Bloom, Titelband, Bevel-Sheen-Ring. NinePatch-Margen 112 =>
## Panzerung/Band-Enden in den Fix-Zellen; Mittelzelle (112..528 x
## 112..588) = flache Body-Fuellung (reiner Streck-Kandidat).
const FRAME_TEXTURE := "res://assets/ui/overview_frame_skin.svg"
const FRAME_REGION := Rect2(0, 0, 640, 700)
const FRAME_NINEPATCH_MARGIN := 112
## Minimiert-Zustand: 54-px-Band-Zeile (Frame-Basis + Band) aus derselben
## Textur; Margin 64 (Panzerung) nur horizontal — Hoehe == Region-Hoehe
## => Vertikal identitaet (nine_patch ohne Margin-Validierung, verifiziert).
const MIN_REGION := Rect2(48, 48, 544, 54)
const MIN_NINEPATCH_MARGIN := 64
## Kanten-Hellpunkte (120x4, ~4 px ausserhalb Ober-/Unter-Kante, zentriert).
const EDGE_LIGHTS_TEXTURE := "res://assets/ui/overview_frame_edge_lights.svg"
## Aussenkanten-Breite des frueheren prozeduralen Stacks — bleibt als
## Referenzwert bestehen (der Textur-Rahmen traegt seine Kanten selbst).
const BORDER_OUTER_W := 2.0
## Eckrundung fuer Theme-Bausteine (Popups; der Textur-Rahmen hat rx=5).
const FRAME_RADIUS := 4.0

# ---------------------------------------------------------------------------
# Geometrie: Layout / Abstaende (Px-Basis; das Fenster selbst skaliert
# nicht mit der DPI — Geometry owns die window_chrome.gd)
# ---------------------------------------------------------------------------
## Titelband-Geometrie: Band 44 px hoch bei y=10 (SVG-Band (58,58)-
## (582,102): ueber + unter dem Band bleibt die 10-px-Fenster-Basis
## sichtbar); Chrome-Band-Offset = BAND_TOP, Band-Hoehe = BAND_H.
const BAND_TOP := 10.0
const BAND_H := 44.0
## Rampe unter dem Band-Trenner (SVG-Linien y102 #b6e4f5@.62 + y104
## #85bcd9@.34, je 2 px): der Builder zeichnet sie im Mittelsegment
## x64..W-64 (Eck-Panzerungs-Arme bleiben frei), Fenster-Y 54..58.
const BAND_RAMP_TOP := Color("#b6e4f59e")
const BAND_RAMP_BOTTOM := Color("#85bcd957")
# ---------------------------------------------------------------------------
# Geometrie: Layout / Abstaende (Px-Basis; das Fenster selbst skaliert
## buttons (Pin | Minimize | Close) des Titelbands — der Titel laeuft nie
## unter die Buttons. v0.1.6.80: 120 -> 128, damit die Pin-Klammerfassung
## (draw_polyline im Titelband, ~6 px links vom Pin-Button) frei bleibt.
const TITLE_BUTTON_RESERVE := 128.0
## Content-Oberrand: BAND_TOP(10) + BAND_H(44) + 8 px Puffer = 62.
const CONTENT_MARGIN_TOP := 62
const CONTENT_MARGIN_SIDE := 14
const CONTENT_MARGIN_BOTTOM := 12
const LABEL_PADDING := 14.0
## Basis-Schriftgroesse fuer Labels/Buttons (Referenz-Dichte; das
## bestehende Titelband nutzt ebenfalls 14 px).
const FONT_SIZE := 14

# ---------------------------------------------------------------------------
# Geometrie: Zeilen / Buttons
# ---------------------------------------------------------------------------
const ROW_SEP_W := 1.0
## Linke Akzentleiste der ausgewaehlten Zeile.
const ROW_ACCENT_W := 2.0
const ROW_PAD_H := 6.0
const ROW_PAD_V := 3.0
const BUTTON_PAD_H := 8.0
const BUTTON_PAD_V := 4.0
const BUTTON_RADIUS := 2.0