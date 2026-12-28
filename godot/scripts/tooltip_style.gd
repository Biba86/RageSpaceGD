extends RefCounted
## Gemeinsame Tooltip-Optik (Nacharbeit zu Roadmap 6.6, v0.1.6.21) — ein
## StyleBoxFlat-Helper fuer die Tooltips der Uebersicht-Schnellaktionen
## (und spaeterer Panels): dunkle Flaeche, cyaner Feinrand, Eckradius und
## Innenabstand zentral als Design-Werte. Bewusst ein reiner Logik-
## Singleton ueber `static func` — wie controls_config.gd/locales.gd per
## `preload` geladen (kein Autoload, kein `class_name`, headless-sicher).
##
## Die Schriftgroesse kommt nie aus diesem Skript, sondern als Argument
## vom aufrufenden Control (`get_theme_font_size("font_size")`) — der
## Tooltip folgt damit live der Panel-Textgroesse (nie hartkodiert).

## Flaeche + Rand des Tooltip-Fensters (Design-Werte, v0.1.6.21).
const TOOLTIP_BG := Color("#1d2c3a")
const TOOLTIP_BORDER := Color("#8ce4ff")

## Randbreite (px), Eckradius (px) und Innenabstand (px) des Tooltip-Rahmens.
const TOOLTIP_BORDER_W := 1
const TOOLTIP_RADIUS := 2
const TOOLTIP_MARGIN := 6

## Steuerungs-Konfig fuer `binding_hint` (rebinding-faehige Aktionen;
## `ensure_loaded()` ist idempotent — siehe controls_config.gd).
const CONTROLS := preload("res://scripts/controls_config.gd")


## Baut den StyleBoxFlat fuer das Theme-Override "tooltip_panel". Pro
## Aufruf eine neue Instanz: Theme-Overrides gehoeren pro Control, ein
## geteiltes StyleBox-Objekt waere hier falsch.
static func make_stylebox() -> StyleBoxFlat:
	var box := StyleBoxFlat.new()
	box.bg_color = TOOLTIP_BG
	box.border_color = TOOLTIP_BORDER
	box.set_border_width_all(TOOLTIP_BORDER_W)
	box.set_corner_radius_all(TOOLTIP_RADIUS)
	box.content_margin_left = TOOLTIP_MARGIN
	box.content_margin_top = TOOLTIP_MARGIN
	box.content_margin_right = TOOLTIP_MARGIN
	box.content_margin_bottom = TOOLTIP_MARGIN
	return box


## Verdrahtet beide Tooltip-Overrides auf `target`: das Fenster
## ("tooltip_panel" = StyleBoxFlat) und die Schrift ("tooltip_label" =
## Groesse vom Aufrufer, s. Header). Nach dem Build des Controls rufen.
static func apply(target: Control, font_size: int) -> void:
	target.add_theme_stylebox_override("tooltip_panel", make_stylebox())
	target.add_theme_font_size_override("tooltip_label", font_size)


## Eckige Tasten-Klammer fuer eine rebinding-faehige Aktion (" [T]");
## leer, wenn die Aktion keine Bindung hat — nie leere Klammern im Tooltip.
static func binding_hint(action: String) -> String:
	CONTROLS.ensure_loaded()
	var keys: PackedStringArray = CONTROLS.binding_texts(action)
	if keys.is_empty():
		return ""
	return " [%s]" % keys[0]