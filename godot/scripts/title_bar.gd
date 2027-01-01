extends Control
## Interaktives Titelband (UI-Design-Grundlage Schritt 2, v0.1.6.78) — Submodul
## von window_chrome.gd: Titel-Label + die drei Referenz-Fenster-Buttons
## Pin | Minimize | Close (Referenz-Set aus v0.1.6.77, Glyphen 📌 / — / ✕).
## Die Chrome owns Geometrie + Zustand (Pin-Fix-State, Minimize-Collapse,
## Drag/Resize); diese Komponente owns nur Label + Buttons + deren
## rechtsbuendige Platzierung im Band.
##
## mouse_filter = IGNORE: Klicks auf freie Band-Flaechen fallen durch zur
## Drag-Leiste der Chrome; die Buttons sind explizit STOP (v0.1.6.24 Bug 5).
## Die Chrome haengt das Submodul NACH dem Strip ein => Buttons zeichnen und
## empfangen ueber der Leiste.
##
## Kein `class_name` (headless-freundlich, Muster wie window_chrome.gd).

signal pin_pressed
signal minimize_pressed
signal close_pressed

const TOKENS := preload("res://scripts/ui_tokens.gd")

## Fenster-Buttons rechts im Titelband (28x24, 40 px Center-Abstand, 10 px
## Rechter-Polster) — Referenz-Set: Pin | Minimize | Close (v0.1.6.77).
const BUTTON_SIZE := Vector2(28.0, 24.0)
const BUTTON_GAP := 40.0
const BUTTON_MARGIN := 10.0

var _title_label: Label
var _pin_button: Button
var _min_button: Button
var _close_button: Button


## Einmalige Verdrahtung durch die Chrome: baut Label + drei Buttons; das Band
## spannt die volle Breite (TOP_WIDE) bei fester Hoehe (TOKENS.BAND_H).
func setup(title: String) -> void:
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	set_anchors_and_offsets_preset(Control.PRESET_TOP_WIDE)
	offset_bottom = TOKENS.BAND_H
	_build_title(title)
	_build_buttons()


## Setzt den Titel-Text (die Chrome reicht LOCALES.t(...) — bleibt locale-frei).
## v0.1.6.80: UpperCase-Darstellung im Band (Referenz "ÜBERSICHT"); der
## Locale-Wert selbst bleibt normal geschrieben (uebersetzbar).
func set_title(text: String) -> void:
	_title_label.text = text.to_upper()


## Platziert die Buttons rechts im Band (bei jeder Groessenderung aufrufen):
## Close am rechten Rand, Minimize und Pin nach links (40 px Abstand),
## vertikal im Band zentriert.
func layout(panel_w: float) -> void:
	var y := (TOKENS.BAND_H - BUTTON_SIZE.y) * 0.5
	var close_x := panel_w - BUTTON_SIZE.x - BUTTON_MARGIN
	_close_button.size = BUTTON_SIZE
	_close_button.position = Vector2(close_x, y)
	_min_button.size = BUTTON_SIZE
	_min_button.position = Vector2(close_x - BUTTON_GAP, y)
	_pin_button.size = BUTTON_SIZE
	_pin_button.position = Vector2(close_x - BUTTON_GAP * 2.0, y)
	queue_redraw()


## Gepinnt: Pin-Button faerbt Bernstein (Zustand sichtbar); sonst stillos.
func set_pinned(pinned: bool) -> void:
	if pinned:
		var sb := StyleBoxFlat.new()
		sb.bg_color = Color(1.0, 0.78, 0.35, 0.30)
		sb.set_corner_radius_all(3)
		_pin_button.add_theme_stylebox_override("normal", sb)
	else:
		_pin_button.add_theme_stylebox_override("normal", StyleBoxEmpty.new())


## Pin-Klammerfassung (v0.1.6.80): prozedurale "[ ]"-Striche um den Pin-
## Button (Referenz zeigt den Pin in einer Klammer-Markierung). Reine
## Zeichnung im eigenen _draw() — keine zusaetzliche Node (der Button-Zaehl-
## vertrag des Selbsttests bleibt 3), keine Input-Flaeche; die Geometrie
## folgt _pin_button.position/size und damit automatisch Resize/Relayout.
const BRACKET_GAP := 5.0
const BRACKET_HALF_H := 8.0
const BRACKET_TICK := 4.0


## Klammer-Polylinien um den Pin-Button (Selbsttest-Vertrag, reiner
## Geometriepfad): je Klammer eine Polyline [Tick-oben -> Senkrechte ->
## Tick-unten]; die Ticks zeigen nach innen (zum Pin).
func _pin_bracket_polys() -> Array[PackedVector2Array]:
	var out: Array[PackedVector2Array] = []
	if _pin_button == null:
		return out
	var bx := _pin_button.position.x
	var bw := _pin_button.size.x
	var cy := _pin_button.position.y + _pin_button.size.y * 0.5
	var top := cy - BRACKET_HALF_H
	var bot := cy + BRACKET_HALF_H
	var left_x := bx - BRACKET_GAP
	var right_x := bx + bw + BRACKET_GAP
	var left := PackedVector2Array()
	left.append(Vector2(left_x + BRACKET_TICK, top))
	left.append(Vector2(left_x, top))
	left.append(Vector2(left_x, bot))
	left.append(Vector2(left_x + BRACKET_TICK, bot))
	var right := PackedVector2Array()
	right.append(Vector2(right_x - BRACKET_TICK, top))
	right.append(Vector2(right_x, top))
	right.append(Vector2(right_x, bot))
	right.append(Vector2(right_x - BRACKET_TICK, bot))
	out.append(left)
	out.append(right)
	return out


func _draw() -> void:
	var col := Color(TOKENS.TEXT_TITLE, 0.8)
	for poly in _pin_bracket_polys():
		draw_polyline(poly, col, 2.0)


## Titel-Label im Band (links, TEXT_TITLE); der Rechts-Versatz
## (TITLE_BUTTON_RESERVE) haelt es aus den drei Buttons heraus.
func _build_title(title: String) -> void:
	_title_label = Label.new()
	_title_label.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_title_label.add_theme_font_size_override("font_size", TOKENS.FONT_SIZE)
	_title_label.add_theme_color_override("font_color", TOKENS.TEXT_TITLE)
	_title_label.horizontal_alignment = HORIZONTAL_ALIGNMENT_LEFT
	_title_label.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	add_child(_title_label)
	_title_label.set_anchors_and_offsets_preset(Control.PRESET_TOP_WIDE)
	_title_label.offset_bottom = TOKENS.BAND_H
	_title_label.offset_left = TOKENS.LABEL_PADDING
	_title_label.offset_right = -TOKENS.TITLE_BUTTON_RESERVE
	set_title(title)


## Drei Referenz-Buttons (Pin | Minimize | Close); jeder emittiert seine
## Intention — Zustand + Geometrie owns die Chrome (window_chrome.gd).
func _build_buttons() -> void:
	_pin_button = _make_icon_button()
	_pin_button.text = "📌"
	_pin_button.pressed.connect(_on_pin_pressed)
	_min_button = _make_icon_button()
	_min_button.text = "—"
	_min_button.pressed.connect(_on_minimize_pressed)
	_close_button = _make_icon_button()
	_close_button.text = "✕"
	_close_button.pressed.connect(_on_close_pressed)
	# Dezente Hover-Toene, damit die transparenten Buttons auffindbar bleiben;
	# Minimize teilt sich den hellen Ton des Pin-Buttons (v0.1.6.77).
	var pin_hover := StyleBoxFlat.new()
	pin_hover.bg_color = Color(0.75, 0.9, 1.0, 0.10)
	pin_hover.set_corner_radius_all(3)
	_pin_button.add_theme_stylebox_override("hover", pin_hover)
	_min_button.add_theme_stylebox_override("hover", pin_hover)
	var close_hover := StyleBoxFlat.new()
	close_hover.bg_color = Color(0.95, 0.35, 0.35, 0.18)
	close_hover.set_corner_radius_all(3)
	_close_button.add_theme_stylebox_override("hover", close_hover)
	add_child(_pin_button)
	add_child(_min_button)
	add_child(_close_button)


## Button ohne Stil (Glyphen setzt der Aufrufer); mouse_filter explizit STOP
## (v0.1.6.24 Bug 5: der Klick darf niemals am Button vorbeigehen).
func _make_icon_button() -> Button:
	var button := Button.new()
	button.text = ""
	button.mouse_filter = Control.MOUSE_FILTER_STOP
	button.focus_mode = Control.FOCUS_NONE
	button.add_theme_stylebox_override("normal", StyleBoxEmpty.new())
	button.add_theme_stylebox_override("pressed", StyleBoxEmpty.new())
	button.add_theme_stylebox_override("disabled", StyleBoxEmpty.new())
	return button


func _on_pin_pressed() -> void:
	pin_pressed.emit()


func _on_minimize_pressed() -> void:
	minimize_pressed.emit()


func _on_close_pressed() -> void:
	close_pressed.emit()