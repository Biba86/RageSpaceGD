extends RefCounted
## Lokalisierung (Prompt 5.6, v0.1.5.5) — Client-Seite.
##
## Dieselben JSON-Tabellen wie der Server (`assets_data/locales/de.json` +
## `en.json`, flache Objekte `"schlüssel": "Text"`) — bewusst KEIN
## Godot-`TranslationServer` und kein CSV: Rust (`ragespace_shared::locales`,
## ausgeliefert via `GET /api/locales/{lang}`) und Godot lesen dieselben
## Dateien, damit beide Seiten identische Texte sehen.
##
## Muster wie `controls_config.gd`: reiner Logik-Singleton ueber
## `static var`/`static func`, per `preload` geladen (kein Autoload, kein
## `class_name`, headless-sicher).
##
## * Basistabellen: `../assets_data/locales/<code>.json` (res:// == godot/).
## * Mod-Overlays: `mods/<mod_id>/locales/<lang>.json` — Mod-Erkennung +
##   Reihenfolge identisch zu `LocaleCatalog::load_from_dir_with_mods`
##   (nur `enabled`-Mods, `(load_order, id)`, letzter gewinnt pro
##   Schluessel). Die Manifest-Daten kommen aus der Bridge
##   (`network.get_loaded_mods()`) — dieselbe validierte Rust-Quelle wie
##   der Server, hier wird kein `mod.ron` geparst.
## * Fallback: pro Schluessel auf `DEFAULT_LANGUAGE` ("de"); unbekannte
##   Schluessel werden als Schluessel selbst zurueckgegeben (sichtbarer
##   Fehler statt stiller Default-Texte).
##
## Abweichung zum Server (bewusst): Der Server ist die fail-fast-Autoritaet
## (`LocaleError` beim Start). Der Client meldet fehlende/defekte Dateien
## nur per push_warning und laeuft mit Schluessel-Anzeige weiter — ein
## kosmetischer Text darf das Spiel nicht zum Absturz bringen.
##
## Kein `class_name` (headless-freundlich, gleiches Muster wie
## controls_config.gd).

## Fallback-Sprache (Spiegel von `ragespace_shared::DEFAULT_LANGUAGE`).
const DEFAULT_LANGUAGE := "de"

## Ausgelieferte Basissprachen (Spiegel von `SUPPORTED_LANGUAGES`).
const SUPPORTED_LANGUAGES := ["de", "en"]

## Unterverzeichnis der Lokalisierungs-Dateien (relativ zu `assets_data/`
## bzw. zu `mods/<mod_id>/`).
const LOCALES_SUBDIR := "locales"

## v0.1.6.7 (Prompt 6.6): Built-in Uebersichts-Texte (Fallback, falls die
## Basis-JSONs fehlen/defekt sind) — separates Skript, damit locales.gd
## unter dem 450-Zeilen-Limit bleibt.
const OVERVIEW_FALLBACK_SCRIPT := preload("res://scripts/overview_locale_fallback.gd")
## v0.1.6.12 (Prompt 6.7): Built-in Cockpit-HUD-Texte (gleicher Fallback).
const COCKPIT_FALLBACK_SCRIPT := preload("res://scripts/cockpit_locale_fallback.gd")

## Basistabellen: eine Ebene ueber dem Godot-Projekt (res:// == godot/,
## gleiche Pfad-Aufloesung wie MODS_DIR in main.gd).
const BASE_DIR := "../assets_data/locales"
const MODS_DIR := "../mods"

## Aktuelle Sprache (per `set_language` gesetzt; persistiert liegt sie in
## `user://controls.cfg` — siehe controls_config.gd).
static var language: String = DEFAULT_LANGUAGE

## Geladene Tabellen: lang -> {schluessel: text}.
static var _tables: Dictionary = {}

## Idempotenz-Marker fuer Basis / Overlays getrennt: `t()` darf die Basis
## lazy nachladen (die Kind-Skripte laufen in `_ready` VOR main._ready),
## main.gd reicht die Mod-Liste der Bridge spaeter nach.
static var _base_loaded: bool = false
static var _overlays_applied: bool = false


## Stellt sicher, dass Basistabellen + Mod-Overlays geladen wurden.
## `mods` = Array aus `network.get_loaded_mods()` (Dictionarys mit
## `id`/`load_order`/`enabled`); leer = keine Overlays (Plug-and-play).
static func ensure_loaded(mods: Array = []) -> void:
	_ensure_base()
	if _overlays_applied:
		return
	_overlays_applied = true
	_apply_mod_overlays(mods)


## Laedt die Basistabellen de.json/en.json (idempotent; wird auch lazy
## vom ersten `t()`-Aufruf ausgeloest).
static func _ensure_base() -> void:
	if _base_loaded:
		return
	_base_loaded = true
	var dir_path := ProjectSettings.globalize_path("res://" + BASE_DIR)
	var dir := DirAccess.open(dir_path)
	if dir == null:
		push_warning("RageSpace: Verzeichnis '%s' fehlt — UI-Texte werden als Schluessel angezeigt." % dir_path)
		return
	for lang in SUPPORTED_LANGUAGES:
		var path := dir_path.path_join(lang + ".json")
		var table: Variant = _parse_table_file(path)
		if table == null:
			push_warning("RageSpace: Lokalisierung '%s' fehlt/defekt — Fallback auf Schluessel-Anzeige." % path)
			continue
		_tables[lang] = table
	# v0.1.6.7 (Prompt 6.6): Built-in Uebersichts-Texte nachreichen — deckt
	# fehlende/defekte Basis-Keys ab; Mod-Overlays mergen spaeter drauf.
	# v0.1.6.12 (Prompt 6.7): zusaetzlich die Cockpit-HUD-Texte.
	for lang in SUPPORTED_LANGUAGES:
		if not _tables.has(lang):
			_tables[lang] = {}
		OVERVIEW_FALLBACK_SCRIPT.apply_for(lang, _tables[lang])
		COCKPIT_FALLBACK_SCRIPT.apply_for(lang, _tables[lang])
	print("RageSpace: Lokalisierung geladen — Sprachen: %s" % (", ".join(languages())))


## Uebersetzt `key` in die aktuelle Sprache. Optional `args` (Array)
## werden per `%`-Formatierung eingesetzt (`String % Array`). Pro
## Schluessel Fallback auf DEFAULT_LANGUAGE; unbekannter Schluessel =>
## der Schluessel selbst.
static func t(key: String, args: Array = []) -> String:
	_ensure_base()
	var text := _lookup(key)
	if text.is_empty():
		return key
	if args.is_empty():
		return text
	return text % args


## Tabellen-Nachschlagen: aktuelle Sprache, dann DEFAULT_LANGUAGE,
## sonst "" (=> t() gibt den Schluessel zurueck).
static func _lookup(key: String) -> String:
	var table: Dictionary = _tables.get(language, {})
	if table.has(key):
		return str(table[key])
	if language != DEFAULT_LANGUAGE:
		var fallback: Dictionary = _tables.get(DEFAULT_LANGUAGE, {})
		if fallback.has(key):
			return str(fallback[key])
	return ""


## Setzt die aktive Sprache. Unbekannte Sprachen sind zulaessig — `t()`
## faellt dann pro Schluessel auf DEFAULT_LANGUAGE zurueck (wie der
## Server-Katalog).
static func set_language(lang: String) -> void:
	language = lang


## True, wenn fuer `lang` eine (Teil-)Tabelle geladen ist.
static func has_language(lang: String) -> bool:
	return _tables.has(lang)


## Alle geladenen Sprach-Codes, alphabetisch (Basis + Mod-Overlays).
static func languages() -> PackedStringArray:
	var langs := PackedStringArray()
	for lang in _tables:
		langs.append(str(lang))
	langs.sort()
	return langs


## Wendet Mod-Overlays an (`mods/<mod_id>/locales/<lang>.json`).
## Mod-Erkennung + Reihenfolge exakt wie `LocaleCatalog::
## load_from_dir_with_mods`: nur `enabled`-Mods, Sortierung nach
## `(load_order, id)`, letzter Overlay gewinnt pro Schluessel
## (`Dictionary.merge` mit Ueberschreiben). Fehlendes `mods/` oder ein
## fehlender `locales/`-Unterordner sind kein Fehler (Plug-and-play).
static func _apply_mod_overlays(mods: Array) -> void:
	if mods.is_empty():
		return
	var mods_dir := ProjectSettings.globalize_path("res://" + MODS_DIR)
	if not DirAccess.dir_exists_absolute(mods_dir):
		return
	var active: Array = []
	for mod in mods:
		if bool(mod.get("enabled", false)):
			active.append(mod)
	active.sort_custom(func(a, b) -> bool:
		var order_a := int(a.get("load_order", 0))
		var order_b := int(b.get("load_order", 0))
		if order_a != order_b:
			return order_a < order_b
		return str(a.get("id", "")) < str(b.get("id", "")))
	for mod in active:
		var mod_id := str(mod.get("id", ""))
		var locale_dir := mods_dir.path_join(mod_id).path_join(LOCALES_SUBDIR)
		if not DirAccess.dir_exists_absolute(locale_dir):
			continue
		for file_name in _list_json_files(locale_dir):
			var lang := file_name.get_basename()
			if lang.is_empty():
				continue
			var path := locale_dir.path_join(file_name)
			var table: Variant = _parse_table_file(path)
			if table == null:
				push_warning("RageSpace: Mod-Locale '%s' ungueltig — uebersprungen." % path)
				continue
			if not _tables.has(lang):
				_tables[lang] = {}
			var typed_table: Dictionary = table
			_tables[lang].merge(typed_table, true)


## Alphabetisch sortierte *.json-Dateien eines Verzeichnisses (deter-
## ministische Overlay-Reihenfolge innerhalb eines Mods).
static func _list_json_files(dir_path: String) -> PackedStringArray:
	var files := PackedStringArray()
	var dir := DirAccess.open(dir_path)
	if dir == null:
		return files
	dir.list_dir_begin()
	var entry := dir.get_next()
	while entry != "":
		if not dir.current_is_dir() and entry.get_extension() == "json":
			files.append(entry)
		entry = dir.get_next()
	dir.list_dir_end()
	files.sort()
	return files


## Liest eine flache JSON-Tabelle (`{"schluessel": "text", ...}`).
## null = Datei fehlt/unlesbar/defekt. Nicht-String-Werte werden mit
## push_warning uebersprungen (der Server bleibt die fail-fast-Autoritaet).
static func _parse_table_file(path: String) -> Variant:
	var file := FileAccess.open(path, FileAccess.READ)
	if file == null:
		return null
	var text := file.get_as_text()
	file.close()
	var parsed: Variant = JSON.parse_string(text)
	if typeof(parsed) != TYPE_DICTIONARY:
		return null
	var table: Dictionary = {}
	for key in parsed:
		var value: Variant = parsed[key]
		if typeof(value) != TYPE_STRING:
			push_warning("RageSpace: '%s' in '%s' ist kein String — uebersprungen." % [str(key), path])
			continue
		table[str(key)] = str(value)
	return table