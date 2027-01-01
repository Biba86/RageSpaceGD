extends RefCounted
## Zentrale Design-Tokens der In-Game-UI (v0.1.6.76, Schritt 1 der UI-
## Design-Grundlage) — Single Source of Truth fuer Farben, Abstaende,
## Rahmen-Geometrie und Zustands-Farben, damit keine Hex-Werte mehr
## verstreut werden. Muster: tooltip_style.gd / locales.gd (RefCounted +
## static funcs per preload, kein `class_name`, headless-sicher).
##
## Referenz-Bild: `godot/assets/ui/overview_frame.webp` (1344x756,
## Fenster-BBox 559x606 inkl. Glow). Die Rahmen-Werte unten sind
## Pixel-Abtastungen dieses Bildes (headless via Image.load_from_file),
## die Akzent-/Text-Werte die bestehende Cockpit-Palette (cockpit_hud.gd,
## tooltip_style.gd). WICHTIG (9-Slice-Pruefung): das WebP ist NICHT als
## NinePatch-Textur tauglich — Titeltext, Pin/Min/Close-Icons und das
## Zeilenraster sind INS Bild eingebrannt und wuerden beim Strecken
## verzerren (Prompt: "verzerrte Ecken oder einfaches Strecken sind nicht
## akzeptabel"). Der Rahmen wird deshalb prozedural in diesem Stil
## nachgebaut (overview_frame_builder.gd); das WebP bleibt die visuelle
## Referenz. HUD-Konsole bleibt an hud_console.svg ausgerichtet.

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
# Fensterrahmen (Referenz-Abtastung overview_frame.webp)
# ---------------------------------------------------------------------------
## Weicher Aussenglow (~10 px) um den harten Fensterrand.
const FRAME_GLOW := Color("#5ca7bb")
## 2-px-Aussenkante des Rahmens (Referenz y=92/93).
const FRAME_OUTER_LINE := Color("#296f9c")
## Bevel-Sheen-Band (~6 px) zwischen Aussen- und Innenkante.
const FRAME_SHEEN := Color("#5796b7")
## Helle Innenkante (Referenz y=103/104, unten y=650).
const FRAME_INNER_LINE := Color("#79b7d4")
## Eckwinkel-Flaeche (Referenz Diagonalscan, dunkles Metall).
const CORNER_BRACKET := Color("#1a394e")
## Eckwinkel-Kante (Referenz i=18/21 bzw. Bl_bracket).
const CORNER_EDGE := Color("#5a96af")
## 45-Grad-Fase-Highlight an den Ecken (Referenz i=42, Chamfer-Spike).
const CHAMFER_HI := Color("#bfe0f5")

# ---------------------------------------------------------------------------
# Flachen (Referenz-Abtastung; Alpha-Bytes = 0.92/0.97/0.96/0.95/0.55/0.58/
# 0.85/0.16/0.07/0.04/0.35 gerundet auf Hex)
# ---------------------------------------------------------------------------
## Content-Grundflaeche des Fensters (Referenz content_mid/bot).
const BG_CONTENT := Color("#0e2231eb")
## Titelband (Referenz TITEL-PROFIL y=106..136, Mittelwert).
const BG_TITLE := Color("#1a4258f7")
## Kopfzeilen-Streifen der Tabelle (Referenz header_strip y=130).
const BG_HEADER := Color("#183549f5")
## Zeilen-Trennlinie (Referenz Zeilenlinien, Grundton).
const ROW_LINE := Color("#243345f2")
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

# ---------------------------------------------------------------------------
# Geometrie: Rahmen-Schichten (Referenz-Stack oben/unten gemessen)
# ---------------------------------------------------------------------------
const GLOW_W := 10.0
const BORDER_OUTER_W := 2.0
const BORDER_SHEEN_W := 6.0
const BORDER_INNER_W := 1.0
## Leichte Eckrundung — die harten 45-Grad-Fasen der Referenz-Ecken
## zeichnet overview_frame_builder.gd zusaetzlich als Akzent-Layer.
const FRAME_RADIUS := 3.0

# ---------------------------------------------------------------------------
# Geometrie: Layout / Abstaende (Px-Basis; das Fenster selbst skaliert
# nicht mit der DPI — Geometry owns die overview_window_chrome.gd)
# ---------------------------------------------------------------------------
## Titelband-Hoehe (fix, wie bisher; Chrome-Content-Top = Band + 8).
const BAND_H := 44.0
## Rechts-Versatz des Titel-Labels: Platz fuer die drei Referenz-Fenster-
## buttons (Pin | Minimize | Close) des Titelbands — der Titel laeuft nie
## unter die Buttons.
const TITLE_BUTTON_RESERVE := 120.0
const CONTENT_MARGIN_TOP := 52
const CONTENT_MARGIN_SIDE := 14
const CONTENT_MARGIN_BOTTOM := 12
const LABEL_PADDING := 14.0
## Basis-Schriftgroesse fuer Labels/Buttons (Referenz-Dichte; das
## bestehende Titelband nutzt ebenfalls 14 px).
const FONT_SIZE := 14

# ---------------------------------------------------------------------------
# Geometrie: Zeilen / Buttons / Eckwinkel
# ---------------------------------------------------------------------------
const ROW_SEP_W := 1.0
## Linke Akzentleiste der ausgewaehlten Zeile.
const ROW_ACCENT_W := 2.0
const ROW_PAD_H := 6.0
const ROW_PAD_V := 3.0
const BUTTON_PAD_H := 8.0
const BUTTON_PAD_V := 4.0
const BUTTON_RADIUS := 2.0
## Lange der Eckwinkel-Akzent-Aeste (Px) und Fase-Abstand der Ecke.
const CORNER_ARM := 26.0
const CORNER_CHAMFER := 14.0