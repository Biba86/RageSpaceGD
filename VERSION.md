# VERSION.md — RageSpace

## v0.1.6.95 — 02.01.2027 (Roadmap 6.10-F1+F4: Anflug-Throttle-Reset (Overview-Doppelklick) + Warp-Tunnel startet erst beim echten Warp — `"aligning"` nicht mehr als aktive Phase; client-only, Wire byte-identisch, `.so` neu verlinkt)

✅ **Abgeschlossen am 02.01.2027** — Nutzer-Prompt (6.10-Folge-Prompt F1+F4): (F1) Doppelklick-Anflug auf eine Übersichtszeile brach den server-seitigen Anflug (`net/approach.rs` bricht bei `thrust != 0` ab) sofort ab, weil der analoge Throttle (6.68: hält beim Loslassen) unverändert weiterlief — der Flug-Input-Slot sendete das Alt-Statement direkt nach der Anflug-Bestellung; (F4) der Warp-Tunnel lief bereits ab der Server-Phase `aligning` (das Schiff dreht sich zu diesem Zeitpunkt erst zum Ziel), statt erst beim echten Warp-Start — ein reines Align-Manöver (`auto_warp = false`) bekam überhaupt einen Tunnel. Fix client-only (kein Rust-/Wire-Change; `crates/` unangetastet — `.so` trotzdem frisch verlinkt, Nutzer-Regel 30.12.):

**(1) F1 — Anflug-Throttle-Reset (Signal-Kette wie `warp_requested`, v0.1.6.94-Muster):** NEU `signal approach_requested(target_name: String)` in `overview_actions.gd` (+6 Z., emittiert in beiden Erfolgspfaden von `request_approach` — `align_to_target` UND `align_to_object`), Forwarding nach `overview_panel.gd` (EXACTLY-ONCE-Connect in `_ready`, wie `warp_requested`) + `main.gd`-Handler `_on_approach_requested` (`_throttle = 0.0` + Log-Zeile). Die Signal-Kette läuft synchron im Input-Event ⇒ der Reset landet VOR dem FlightInput-Send dieses Frames. Nebeneffekt (dokumentiert, gewollt): bei Server-Ablehnung („Ziel bereits < 500 m") bremst das Schiff statt zu gleiten; W halten ramped den Throttle wieder hoch = Manual-Override. Bewusst NICHT verdrahtet: der 3D-Doppelklick-Pfad (`space_objects_controller`) — dort kein Throttle-Kontext, Scope-Halte.

**(2) F4 — Warp-Tunnel erst beim echten Warp-Start:** `warp_exit_state_machine.gd::PHASES_ACTIVE` (284 → 290 Z. < 450): `"aligning"` entfernt — der Server sendet die Align-Phase sofort bei Warp-Bestellung, das Schiff dreht sich aber erst; der Tunnel soll exakt bei der ersten wirklich aktiven Phase (`accelerating`) laufen. NEU Selftest-Probe in Gruppe (1): ein `aligning`-Feed startet NIEMALS einen Exit-Lauf (das ist jetzt die dokumentierte F4-Semantik). Bestands-Selbsttest-Feeds, die `aligning` als Warp-Start nutzen brauchten, auf `accelerating` umgestellt (Gruppen 2/8/9/13) — identische Semantik (erste aktive Phase), da die Selftests `now_s` explizit injizieren und die `aligning`-Feeds nie den Start-Zeitpunkt beeinflusst hätten. `PHASES_SPEED_CHECK` (Tempo-Pfad) und `PHASES_CONFIRM` (dropout/done) unverändert. `warp_hud.gd` blendet „Aligning" weiterhin eigenständig ein (Phase-Anzeige ≠ FX-Auslöser — bewusst getrennt).

**(3) Zeilenzahlen (per `wc -l` gemessen):** `overview_panel.gd` 495 → **499** (≤ 500-Budget, Puffer 1), `overview_actions.gd` 152 → 163, `warp_exit_state_machine.gd` 284 → 290, `warp_exit_selftest.gd` 449 → **450** (exakt am 450-Limit), `main.gd` +17 Z. (Handler + Connect).

**(4) Doku-Sync:** `VERSION.md` (diese Eintragung) + `ROADMAP.md` 6.10-Notiz (Checkbox `6.10` bleibt offen — der große finale Test ist damit NICHT erledigt).

**Gates:** Rust vollständig GELAUFEN (Pflicht nach JEDEM Task, Nutzer-Regel 30.12. — obwohl kein Rust-Source-Change): `cargo fmt --all --check`/`check`/`clippy --workspace --all-targets`/`test` alle grün (0 Warnungen, **302/302 Tests**, 0 failed, keine übersprungenen); `cargo clean -p ragespace_client && cargo build --workspace` + `./scripts/check_gdextension.sh` → „ERGEBNIS: ok" (`.so` MTIME frisch verlinkt, wie in der Nutzer-Regel gefordert); Godot-Headless-Gate (`--quit-after 300`) 0 `ERROR:`/0 `SCRIPT ERROR`; `[WARP-EXIT-SELFTEST] Fehler: 0` (Env `RAGESPACE_WARP_EXIT_SELFTEST=1`). Wire byte-identisch (`PROTOCOL_ID` bleibt 9).

**Offen (manuell):** Fenster-Lauf — (F1) Anflug per Overview-Doppelklick mit laufendem Throttle: Schiff fliegt zum Ziel ohne sofortigen Abbruch, HUD-Throttle-Fahrt auf 0 beim Anfordern; (F4) Warp aus dem HUD: Tunnel startet erst wenn das Schiff sich ausgerichtet hat und beschleunigt (Phase `Accelerating`), NICHT schon während des Drehens; reines Align-Manöver (Menü, `auto_warp = false`) ohne Tunnel.

## v0.1.6.94 — 02.01.2027 (Refactoring: `overview_panel.gd` 623 → 495 Zeilen (< 500-Budget) — Server-Aktionen 1:1 nach `overview_actions.gd`, Selbsttest-Orchestrierung 1:1 nach `overview_selftest_runner.gd`; verhaltens-neutral; client-only, Wire byte-identisch)

✅ **Abgeschlossen am 02.01.2027** — Nutzer-Prompt (Altlast-Folge-Prompt aus 6.6f/6.6j–6.6t): `godot/scripts/overview_panel.gd` vom 500-Z.-Budget runterschrumpfen — zwei 1:1-Extraktionen ohne Verhaltungs- oder Verdrahtungswechsel. Zeilenzahl NACH dem Edit per `wc -l` gemessen (495).

**(1) NEU `godot/scripts/overview_actions.gd` (152 Z.; `extends RefCounted`, KEIN `class_name`):** Die fünf Bridge-Aktionen aus `overview_panel.gd` 1:1 ausgelagert: `_request_lock`/`_request_warp`/`_request_align`/`_request_approach`/`_request_cancel_warp` → `request_lock`/`request_warp`/`request_align`/`request_approach`/`request_cancel_warp` (inkl. Default-Param `instant: bool = false`). NetworkNode-Referenz ungetypt + `setup_network()` (Zirkularpreload-frei, Muster wie `cockpit_sensors.gd`). **Kritischer Punkt `warp_requested`:** ein Modul kann fremde Signale nicht emittieren ⇒ NEU eigenes Modulsignal `signal warp_requested(target_name)` mit EXACTLY-ONCE-Forwarding im Panel (`_ready()`: `_actions.warp_requested.connect(warp_requested.emit)` — Forwarding-Muster wie `stargate_jump_requested`, v0.1.6.52); die drei Erfolgspfade emittieren `warp_requested.emit(target_name)` statt `emit_signal("warp_requested", …)`. Die fünf Funktionen referenzieren im Original AUSSCHLIESSLICH `_network` + das Signal — verifiziert per Volltext (Zeilen 481–607 Altstand); `_network` bleibt am Panel (`_feed_model`-Nutzer) und wird per Setup gespiegelt.

**(2) NEU `godot/scripts/overview_selftest_runner.gd` (54 Z.):** Der Selbsttest-Orchestrierungs-Block aus `_ready()` (Env-Guard, Model-Selftest, Chrome-Selftest mit `_layout_cache_suspended`-Toggle, Layout-Selftest, Open/Close-Zyklus + bedingtes RMB-Re-Open) 1:1 ausgelagert als **`static func run(panel)`** (Nutzer-Wunsch: preloadetes Skript — `await OVERVIEW_SELFTEST_RUNNER_SCRIPT.run(self)` braucht keine Instanz; Coroutine-`await` in static funcs ist in Godot 4 zulässig). Panel-Mitglieder direkt angesteuert (`panel._model`/`_window_chrome`/`_layout_cache_suspended` — GDScript-Privat ist Konvention, Muster wie `overview_rmb_selftest.gd`). Preloadet `window_chrome_selftest.gd`/`window_layout_selftest.gd` (beide preluden das Panel nicht ⇒ kein Zyklus).

**(3) `overview_panel.gd` (623 → 495 Z.):** Die fünf `_request_*` bleiben als Delegatoren mit Original-Namen/Signaturen stehen (Caller unverändert: `overview_row_list.gd:414/416` mit 3 Args, `main.gd` Ctrl+Space); `setup()` spiegelt die Netzwerk-Referenz an das Modul (`_actions` wird bei Deklaration konstruiert — sicher, weil `main.gd:480–481` `add_child` vor `setup()` ruft); die beiden Selbsttest-Preloads entfallen, zwei neue Preloads dafür; Header-Doku + eigene Kommentare gestrafft (Präzedenz v0.1.6.21). **Unverändert:** öffentliche API (`setup`/`feed_snapshot`/`open_window`/`close_window`/`reset`/`get_bracket_targets`/`window_rect`/`set_bracket_hover`/`is_context_menu_open`), Signale `warp_requested`/`jump_requested` (`main.gd:485,507`), Selftest-Lesefelder.

**(4) Doku-Sync:** `VERSION.md` (diese Eintragung) + `ROADMAP.md` 6.6u-Korrektur-2-Folge-Prompts: „`overview_panel.gd`-Split" mit ✅-Vermerk versehen (ein offener Checkbox-Eintrag existierte nicht — Präzedenz v0.1.6.93).

**Gates:** Combined-Selftest `RAGESPACE_OVERVIEW_SELFTEST=1 RAGESPACE_RMB_SELFTEST=1 RAGESPACE_LAYOUT_SELFTEST=1` → `[OVERVIEW-SELFTEST]`/`[OVERVIEW-CHROME-SELFTEST]`/`[LAYOUT-SELFTEST]`/`[RMB-SELFTEST]` alle `Fehler: 0` (RMB 12/12 PASS), 0 `ERROR:`/`SCRIPT ERROR`; Godot-Headless-Gate (`--quit-after 300`) 0 `ERROR:`/0 `SCRIPT ERROR`. Godot-4.8-Gotcha im ersten GATE-Lauf gefasst: überlappende Insert-Punkte bei der Dateianlage erzeugten zwei duplizierte `else`-Zweige in `overview_actions.gd` (Parse Error → Compile-Kaskade über das Preload; Präzedenz v0.1.6.93) — vor den finalen Gates bereinigt. Line-Count-Budget (gemessen via `wc -l`): `overview_panel.gd` 495 < 500 (Puffer 5), `overview_actions.gd` 152, `overview_selftest_runner.gd` 54 (alle < 450).

**Offen (manuell):** Fenster-Lauf — RMB „Warp 10 km" → Warp-HUD zeigt den Zielnamen (validiert das Signal-Forwarding, headless nicht abdeckbar); Doppelklick = Anflug; Ctrl+Space = Abbruch.

## v0.1.6.93 — 02.01.2027 (Refactoring: `controls_menu.gd` 499 → 443 Zeilen (< 450-Budget) — Rebind-Capture 1:1 nach `settings_capture.gd`, Widget-Sync 1:1 nach `settings_display.sync_widgets`; verhaltens-neutral; client-only, Wire byte-identisch)

✅ **Abgeschlossen am 02.01.2027** — Nutzer-Prompt (Folge-Prompt aus v0.1.6.90/91/92): `godot/scenes/controls_menu.gd` vom 450-Z.-Budget runterschrumpfen — zwei 1:1-Extraktionen ohne Verhaltungs- oder Verdrahtungswechsel. Zeilenzahl NACH dem Edit per `wc -l` gemessen (443; die Plan-Projektion 431 wurde bewusst verworfen).

**(1) NEU `godot/scripts/settings_capture.gd` (92 Z.; `extends RefCounted`, KEIN `class_name` — gleiches headless-freundliches Muster wie `locales.gd`/`settings_content.gd`):** Die fünf Capture-Funktionen aus `controls_menu.gd` 1:1 ausgelagert: `_on_binding_cell_pressed` → `toggle_listening(panel, action)`, `is_listening` → `is_listening(panel)`, `_cancel_listening` → `cancel(panel)`, `_capture_input` → `capture(panel, event)`, `_refresh_binding_row` → `refresh_row(panel, action)`. Statische Funktionen mit bewusst ungetyptem `panel`-Parameter (GDScript-Zirkularpreload-Muster wie `settings_content.gd`); preludiert `controls_config.gd`/`locales.gd`/`settings_content.gd` (kein Zyklus — `settings_content` preludiert dieses Modul nicht). Der Zustand (`_listening_action`, `_listening_button`, `_binding_buttons`) bleibt am Panel. **ESC-Abbruch, Modifier-Filter (Shift/Strg/Alt/Meta), Pressed/Echo-Filter, Aufrufreihenfolge (Binding → Zeilen-Refresh → Status → Cancel) und Status-Texte unverändert.** Das Markieren der Events als „behandelt" (`get_viewport().set_input_as_handled()`) sass im Original NICHT in `_capture_input`, sondern in den Panel-Callern `_input`/`_unhandled_input` — beide bleiben unverändert am Panel, die Helfer markieren nicht selbst (expliziter Header-Hinweis im Modul). Godot-4.8-Gotcha im ersten GATE-Lauf gefasst und gefixt: `var action: String = panel._listening_action` — ungetypter Panel-Member-Zugriff ist Variant, `:=` leitet keinen Typ ab (Parse Error → Compile-Error-Kaskade über das Preload; Präzedenz v0.1.6.88/6.8a).

**(2) `settings_display.gd` (181 → 207 Z. < 450):** NEU `static func sync_widgets(widgets: Dictionary, display)` — der Widget-Sync ohne Emit (blockierte Signale gegen rekursive Handler) 1:1 aus `controls_menu._sync_display_controls` (mode/resolution/vsync aus `panel._display_widgets`); `display` bewusst ungetypt (kein `class_name` — Zirkularpreload-Vermeidung).

**(3) `controls_menu.gd` (499 → 443 Z. < 450):** NEU `const SETTINGS_CAPTURE := preload("res://scripts/settings_capture.gd")`; `_sync_display_controls()` wird zu einem Delegator (`SETTINGS_DISPLAY.sync_widgets(_display_widgets, _display)`), die fünf Capture-Funktionen zu Delegatoren (`SETTINGS_CAPTURE.*`); der Abschnitts-Kommentar „Interaktion / Rebind" bleibt stehen (deckt Delegatoren + Save/Reset weiter ab). **Bewusst NICHT ausgelagert:** die drei Display-Option-Handler (ein Rückverlagern nach `settings_content.gd` hätte einen Zirkularpreload erzeugt — die Datei preludiert `settings_display.gd`), `_select_category`/`_on_tab_pressed` (würde `settings_content`'s dokumentierte Builder-only-Rolle verletzen) und sämtliche Layout-/Chrome-Funktionen. **Verträge unverändert:** `main.gd`-API (`$Hud/ControlsMenu`, `open_menu`/`close_menu`/`visible`/`apply_persisted_display`/`language_changed`/`is_listening`), Layout-Cache (`window:settings` + Legacy `window:controls`), `user://display.cfg`, Sprach-Refresh.

**(4) Doku-Sync:** `VERSION.md` (diese Eintragung) + `ROADMAP.md` 6.6u-Korrektur 2: der Folge-Prompt „`controls_menu.gd`-Split (499 Z. > 450)" mit ✅-Vermerk versehen — ein offener Checkbox-Eintrag existierte nicht (der Split stand nur als Notiz im bereits abgehakten Eintrag); keine neue Roadmap-Kennung erfunden.

**Gates:** Baseline VOR dem Edit protokolliert: kombinierter Lauf `[CONTROLS-LAYOUT-SELFTEST] Fehler: 0` + `[SETTINGS-SELFTEST] Fehler: 0` (Exit 0); UI-Smoke Exit 0 (`FittingResult ok=true`, `CombatResult ok=false` — dokumentierter Alt-Bestand, identische Meldung). Nach dem Edit: beide Selbst-Tests `Fehler: 0` (Exit 0, 0 `ERROR:`/`SCRIPT ERROR`); Godot-Headless-Gate (`--quit-after 300`) 0 `ERROR:`/0 `SCRIPT ERROR` (Exit 0); **UI-Smoke** (`RAGESPACE_UI_SMOKE=1`) Exit 0, Ausgang identisch zur Baseline (`FittingResult ok=true`, `CombatResult ok=false` „Kein Ziel erfasst — zuerst LockTarget senden", Kette „Abgeschlossen"); **GDExtension-Doctor**: „ERGEBNIS: GDExtension-Konfiguration ok" — keine Rust-Quelle geändert ⇒ `.so` unverändert, Re-Link entbehrlich; `git diff --check` clean. **Rust-Gates bewusst übersprungen** (kein Rust-Change im Task-Umfang — GDScript-only; Präzedenz v0.1.6.91/v0.1.6.88). Line-Count-Budget (gemessen via `wc -l`): `controls_menu.gd` 443 < 450 (Puffer 7), `settings_capture.gd` 92, `settings_display.gd` 207 < 450.

**Offen (manuell):** Fenster-Lauf — Rebind-Capture unverändert (Klick auf Zelle startet Lauschen; erneuter Klick auf dieselbe Zelle bricht ab; ESC bricht ohne Änderung ab; Modifier-Events werden geschluckt; nach Capture steht der neue Bindungs-Text + Status), Grafik-Tab: Auto-Revert/„Zurücksetzen" synchronisiert die Widgets, Popup-Verhalten unverändert.

## v0.1.6.92 — 02.01.2027 (Korrektur F1-Vorschau: Bestätigung als In-Game-Popup über dem Fenster statt Leiste im Grafik-Tab / Roadmap 6.6u-Korrektur 2; Sensors-Optik 1:1; client-only, Wire byte-identisch)

✅ **Abgeschlossen am 02.01.2027** — Nutzer-Prompt: die Inline-Bestätigungsleiste im Grafik-Tab entfällt; die unverifizierte Anzeige-Vorschau (Countdown + Übernehmen/Zurücksetzen) erscheint stattdessen als **In-Game-Popup, exakt zentriert auf dem F1-Fenster**, optisch 1:1 wie das Cockpit-Target-Sensors-Panel.

**(1) `settings_content.gd` (321 → 386 Z.):** `_build_preview_bar`/`update_preview_bar` ersetzt durch NEU `build_preview_popup(panel)` + `update_preview_popup(panel)`: vollflächig transparenter Blocker (`PreviewPopup`, `MOUSE_FILTER_STOP` — blockiert die Maus gegen das F1-Popup und andere Spielfenster; Tastatur-Blockade bleibt `_unhandled_input`) + `PreviewPanel` (`PanelContainer`). NEU `preview_popup_style()` (cached): `bg = TOKENS.ROW_SELECTED` (≙ Sensors `PANEL_FILL` #155382 @ 58 %), 1-px-`ACCENT`-Rahmen (#29c5ff), Radius `FRAME_RADIUS` (4), Content-Margin 10, VBox `separation = 4` — KEIN `game_frame_builder`-Titelband, KEIN Glow-Layer, KEIN `popup_style()`/`panel_style()` des Theme-Builders (falsche Oberfläche). Label-Rezept wie `cockpit_hud` (`TEXT_PRIMARY`, Outline schwarz 0.85/3, 15 px). Das Popup hängt am **Menü-Wurzel-Eltern** (überlebt `_rebuild_ui`; Referenz `panel._preview_popup`, NICHT `_display_widgets`). NEU pure `preview_popup_rect(chrome_rect, popup_size, viewport_size)` — exakte Zentrierung auf die Chrome, pro AchseViewport-Clamp, uebergross → Achse klemmt auf 0. `update_preview_popup` zentriert JEDEM Frame aus dem liven Chrome-Rechteck (deckt Aufloesung/Fenstermodus-Wechsel generisch ab), `move_to_front()` einmal beim Einblenden; Countdown unverändert (`ceili` ⇒ „10 s").

**(2) `controls_menu.gd` (493 → 499 Z. — ⚠️ über dem 450-Budget, Folge-Prompt wie in v0.1.6.90/91 bereits geplant):** `_preview_bar` → `_preview_popup`; `SETTINGS_CONTENT.build_preview_popup(self)` in `_build_root()` (+1 Zeile Code); `SETTINGS_CONTENT.update_preview_popup(self)` in `close_menu()` (+1); acht Call-Sites umbenannt (`_rebuild_ui`/`_process`/`_on_display_auto_reverted`/die fünf Display-Handler).

**(3) `settings_selftest.gd` (302 → 386 Z.):** S1: Popup registriert + initial versteckt + Blocker `MOUSE_FILTER_STOP` + KEINE `PreviewBar` mehr im Grafik-Tab; S3: Popup sichtbar/versteckt über Preview/Reset/Apply/Timeout + Style-Override + **Re-Arm** (zweite Änderung bei sichtbarem Popup ⇒ Frist neu, Popup bleibt) + **Live-Smoke** (analog Szenario B: Live-Position == `preview_popup_rect()` IMMER; volle Viewport-Bounds NUR wenn das Popup passt, sonst nur Position (0,0)); NEU Szenario 5: Zentrierung auf synthetischer Geometrie (Chrome 500×540 @(300,200), Popup 400×110, VP 1920×1080 ⇒ Center == Chrome-Center ±0.5 px; Follow bei Verschiebung; B1 uebergross ⇒ (0,0); B2 randlagegende Chrome ⇒ nur sicherer Clamp, keine Center-Gold-Werte) + Style-Vertrag (BG #15538294, ACCENT, 1 px, Radius 4, Margin 10). `_restore()`: Popup versteckt.

**(4) `settings_display.gd`:** nur Kommentar (Verweis auf `update_preview_popup`). **Locale-Dateien unverändert** — alle Keys (`controls.display_apply|reset|revert_in|reverted|applied|reset_done`) existierten bereits in DE/EN.

**Gates:** `[SETTINGS-SELFTEST] Fehler: 0` + `[CONTROLS-LAYOUT-SELFTEST] Fehler: 0` (kombinierter Lauf, 0 `ERROR:`/`SCRIPT ERROR`); Godot-Headless-Gate (`--quit-after 300`, ohne Env) Exit 0, 0 `ERROR:`/0 `SCRIPT ERROR`; **Rust-Gates frisch**: fmt/check/clippy/test alle Exit 0 — **302/302 Tests, 0 Warnungen** (kein Rust-Change ⇒ `.so` unverändert); **GDExtension-Doctor**: „ERGEBNIS: GDExtension-Konfiguration ok" (Re-Link entbehrlich). Line-Count-Budget: `settings_content.gd` 386, `settings_selftest.gd` 386, `settings_display.gd` 181 < 450; ⚠️ `controls_menu.gd` 499 > 450 (Folge-Prompt).

**Offen (manuell):** Fenster-Lauf — bei einer Anzeige-Änderung erscheint das Popup exakt zentriert auf dem F1-Fenster (Sensors-Optik, Countdown „10 s" → „1 s"), folgt Drag/Resize/Viewport-Wechsel, „Übernehmen"/„Zurücksetzen"/Timeout/ESC verbergen es; der Blocker schluckt Klicks (kein Durchreichen an Welt/andere Fenster) SOLANGE das Popup sichtbar ist. **Folge-Prompts:** `controls_menu.gd`-Split (499 Z. > 450-Budget); `overview_panel.gd`-Split; ggf. `window_chrome.gd`-Split.

## v0.1.6.91 — 02.01.2027 (Korrektur F1-Einstellungsmenü: Subtitle-Label entfernt + sichtbare Vorschau-Bestätigungsleiste mit Countdown / Roadmap 6.6u-Korrektur; display.cfg-Ablage bestätigt; client-only, Wire byte-identisch)

✅ **Abgeschlossen am 02.01.2027** — Korrektur-Prompt nach der Desktop-Abnahme des v0.1.6.90-F1-Menüs: Tab-Zentrierung, Layout-Persistenz und Klick-Durchleitung abgenommen; zwei Korrekturen umgesetzt: (1) das sichtbare Subtitle-Label unter dem Titelband entfällt, (2) der Grafik-Tab bekommt eine Bestätigungsleiste, die bei aktiver Display-Vorschau mit ablaufendem Countdown sowie „Übernehmen"/„Zurücksetzen" erscheint.

**(1) `settings_content.gd` (283 → 320 Z.):** `build_tab_row()` ohne Subtitle-Label (Locale-Key `controls.subtitle` bleibt bewusst stehen — keine Bereinigung); Apply/Reset-Buttons aus `_build_grafik()` in NEU `_build_preview_bar()` ausgelagert (`PanelContainer` `PreviewBar`, Start `visible = false`, Countdown-Label + Apply + Reset; Referenz in `panel._preview_bar`, NICHT in `_display_widgets` — dessen `size() == 3`-Vertrag im Selbsttest bleibt gültig); NEU static `update_preview_bar(panel)`: sichtbar genau bei `is_dirty()`, Countdown via NEU `settings_display.remaining_ms()` mit **`ceili`-Aufrundung** (frische Deadline ⇒ „10 s", nie „9 s"; bei abgelaufener Deadline klemmt „1 s", bis der nächste Tick revertet — „0 s" ist unsichtbar).

**(2) `settings_display.gd` (170 → 181 Z.):** NEU `remaining_ms(now_ms) -> int` — rein lesend auf der bestehenden `AUTO_REVERT_MS`-Deadline (0 wenn keine/abgelaufen), keine eigene Timer-Logik; die 10-s-Semantik bleibt unverändert.

**(3) `controls_menu.gd` (462 → 492 Z. — ⚠️ über dem 450-Budget, dokumentierter Refactoring-Kandidat seit v0.1.6.90):** NEU Feld `_preview_bar`; **Rebuild-Rollback**: `_rebuild_ui()` ruft `_display.restore_snapshot()` VOR dem Content-Teardown auf (deckt Öffnen — No-op —, Sprachwechsel und „Standard (Freelancer)" ab; der Neu-Aufbau liest sonst den Preview-Stand) + `update_preview_bar(self)` nach dem Rebuild; alle Display-Handler (`_on_display_mode_selected`/`_resolution_selected`/`_vsync_toggled`/`_on_display_apply`/`_on_display_reset`) texten die Leiste nach; Timeout-Reaktion aus `_process` in NEU `_on_display_auto_reverted()` extrahiert (deterministisch headless testbar); `_process` textet den Countdown nach, solange das Menü sichtbar ist.

**(4) Locales (de/en-Parität):** genau ein neuer Key `controls.display_revert_in` (de „Automatische Rücksetzung in %d s", en „Auto-revert in %d s"); `controls.display_apply|display_reset|display_reverted|display_applied|display_reset_done` werden wiederverwendet.

**(5) `settings_selftest.gd` (239 → 302 Z.):** S1: kein `Subtitle`-Node, `_preview_bar` registriert + initial versteckt; S2: `remaining_ms()` frisch=10000 / knapp=1 / abgelaufen=0, zweite Änderung startet die Frist neu, Commit löscht sie; S3: Leiste sichtbar bei Preview + Countdown „10", versteckt nach Reset/Apply/Timeout, `_rebuild_ui()` mit offener Vorschau ⇒ `not is_dirty()` + Snapshot-Wert + Leiste versteckt + Widget-Sync; Timeout-Pfad über injizierte Frist (Deadline in Vergangenheit + direkter `_on_display_auto_reverted()`-Aufruf — keine 10-s-Wartezeit). `_restore()`: zusätzlich Leiste versteckt + `_display.begin_menu()` auf den wiederhergestellten Disk-Stand.

**(6) Doku-Sync:** `VERSION.md` (diese Eintragung) + `ROADMAP.md` 6.6u: die drei Anzeige-Optionen persistieren in `user://display.cfg` — **vom Nutzer bestätigt (02.01.2027)**; `controls.cfg` wird für diese Optionen nicht verändert (Bestandsschutz der Bindungs-Datei).

**Gates:** `[SETTINGS-SELFTEST] Fehler: 0` + `[CONTROLS-LAYOUT-SELFTEST] Fehler: 0` (kombinierter Lauf, Exit 0, 0 `ERROR:`/`SCRIPT ERROR`); Godot-Headless-Gate (`--quit-after 300`, ohne Env) 0 `ERROR:`/0 `SCRIPT ERROR`; **UI-Smoke** (`RAGESPACE_UI_SMOKE=1`) Exit 0 (`FittingResult ok=true`, 0 `ERROR:`); **GDExtension-Doctor**: „ERGEBNIS: ok" — keine Rust-Quelle geändert ⇒ `.so` unverändert, Re-Link entbehrlich; `git diff --check` clean. **Rust-Gates bewusst übersprungen** (kein Rust-Change im Task-Umfang — GDScript/JSON/Doku-only). Line-Count-Budget: `settings_content.gd` 320, `settings_display.gd` 181, `settings_selftest.gd` 302 < 450; ⚠️ `controls_menu.gd` 492 > 450 (Folge-Prompt wie in v0.1.6.90 bereits geplant).

**Offen (manuell):** Fenster-Lauf — im Grafik-Tab erscheint bei einer Anzeige-Änderung die Bestätigungsleiste mit runterzählendem Countdown („10 s" → „1 s"), „Übernehmen" committet nach `display.cfg` (Überleben nach Neustart), „Zurücksetzen" verbirgt die Leiste und stellt den Snapshot her, Timeout revertet sichtbar; kein Subtitle-Label unter dem Titel; Sprachwechsel bei offener Vorschau rolled zurück (Widgets am Snapshot). **Folge-Prompts:** `controls_menu.gd`-Split (492 Z. > 450-Budget); `overview_panel.gd`-Split; ggf. `window_chrome.gd`-Split.

## v0.1.6.90 — 02.01.2027 (UI-Umbau: tabelliertes F1-Einstellungsmenü (Spiel/Grafik/Audio/UI/Steuerung) / Roadmap 6.6u: Live-Anzeige-Vorschau + Übernehmen/Zurücksetzen mit Auto-Revert, Layout-Cache `window:settings` mit Legacy-Fallback, kein dimmes Backdrop; NEU `settings_categories.gd` + `settings_content.gd` + `settings_display.gd` + `settings_selftest.gd` (4 Szenarien); client-only, Wire byte-identisch)

✅ **Abgeschlossen am 02.01.2027** — Nutzer-Prompt (UI-Umbau): Das über `KEY_F1` geöffnete Menü (`godot/scenes/controls_menu.gd`) von der flachen Bindungs-Liste zu einem tabellierten Einstellungs-Menü (Spiel / Grafik / Audio / UI / Steuerung) auf der generischen Fenster-Chrome umbauen — mit Live-Anzeige-Vorschau + Übernehmen/Zurücksetzen, Layout-Cache-Sektion `window:settings` (Legacy-Fallback `window:controls`), Locale-Keys und eigenem Selbst-Test.

**(1) Neue Module (alle < 450 Z.):** `godot/scripts/settings_categories.gd` (45 Z.: `CATEGORIES` = game/grafik/audio/ui/control, `GAME_OPTION_KEYS` (5), `GRAFIK_OPTION_KEYS` (3), `UI_OPTION_KEYS`, `FLOAT_RANGES`, `title_key()`/`option_keys_for()`); `godot/scripts/settings_content.gd` (283 Z.: `build_all`/`build_tab_row`/`build_status_buttons`/`binding_text` + Kategorie-Builder — Spiel: die fünf bestehenden Gameplay-Optionen; Grafik: drei Warp-FX-Optionen + drei Anzeige-Zeilen (Fenstermodus/Auflösung/VSync) + Übernehmen/Zurücksetzen-Buttons; Audio: ehrlicher Platzhalter; UI: Sprachwahl; Steuerung: alle Bindings mit Rebind-Capture); `godot/scripts/settings_display.gd` (170 Z.: Vorschau-Zustandsmaschine — `begin_menu()`/`set_option()`/`tick(now_ms)`/`apply_committed()`/`restore_snapshot()`/`apply_current()`/`is_dirty()`/`use_applier()`; Auto-Revert-Deadline (`AUTO_REVERT_MS = 10000`) mit injizierbarer Zeitquelle statt `SceneTreeTimer`; Persistenz in `user://display.cfg` (Sektion `display`) **getrennt von** `controls.cfg`, damit Bindungs-Saves nie einen unvercommiteten Vorschau-Stand persistieren).

**(2) `controls_menu.gd` (450 → 462 Z. — ⚠️ über dem 450-Budget, ausdrücklicher Refactoring-Kandidat):** Tab-Reihe (5 Buttons, exklusive Umschaltung, Default `game`) + Kategorie-Boxen (`_rebuild_ui` füllt allein `_content_box`; genau eine sichtbar); Display-Handler (`_on_display_mode_selected`/`_on_display_resolution_selected`/`_on_display_vsync_toggled` → Live-Vorschau; `_on_display_apply` commitet nach Disk; `_on_display_reset` stellt den Snapshot her + synchronisiert die Widgets); **Capture-Kreuzfitze**: ein Mausklick während eines aktiven Rebind-Captures wird als Bindung geschluckt (der Tab-Wechsel feuert nicht), ESC bricht ohne Änderung ab; `language_changed`-Signal; `apply_persisted_display()` für den Start. **Kein dimmes Backdrop** mehr (Root `MOUSE_FILTER_IGNORE`, kein dimmender ColorRect — die Welt bleibt klickbar; die `main.gd`-Input-Guards hängen weiter an `visible`). **Deferreder Selbst-Test-Runner** (`_run_selftests.call_deferred()`): die Selbst-Tests liefen bisher synchron in `_ready`, wo der Tree noch „busy setting up children" ist ⇒ `bring_to_front()`/`move_child()` (Pin-Toggle / Layout-Anwenden) scheiterten mit ERROR — das 4-Takt-Gate verlangt 0 ERROR. Layout-Cache: `WINDOW_ID = "settings"` (Write-Through) + `LEGACY_WINDOW_ID = "controls"` nur lesend (unter v0.1.6.89 verschobene Geometrie wird wiedergefunden; die Legacy-Sektion wird nie beschrieben).

**(3) `main.gd` (+15 Z.):** `controls_menu.language_changed` → `_on_controls_language_changed()` textet offene Overview-/Fitting-Fenster live nach; `controls_menu.apply_persisted_display()` wendet `display.cfg` beim Start auf die Fenster-Instanz an.

**(4) `controls_layout_selftest.gd` (211 → 264 Z.):** NEU Legacy-Fallback-Szenario (`window:settings` leer ⇒ `window:controls` wird gelesen, nie beschrieben) + `erase_section`-Guard (`has_section` — `erase_section` auf fehlender Sektion loggte auf frischem `user://` ein ERROR).

**(5) Locales (de/en-Parität, ASCII-Reihenfolge erhalten):** `controls.title` auf `EINSTELLUNGEN`/`SETTINGS` umgestellt (nur dynamisch genutzt — Menü-Chrome + Layout-Selbsttest verifiziert ⇒ Retarget safe); NEU `controls.subtitle`, `controls.tab.game|grafik|audio|ui|control`, `controls.tab.audio_placeholder`, `controls.section_display`, `controls.window_mode.windowed|borderless|fullscreen`, `controls.display_apply|display_reset|display_reverted|display_applied|display_reset_done`, `controls.opt.window_mode|resolution|vsync`. `cockpit_locale_fallback.gd` unberührt (die Fallback-Tabelle trägt nur `controls.opt.warp_fx_*`/`hud.*`/Overview-Keys — die neuen Settings-Keys sind bewusst JSON-only).

**(6) NEU `godot/scripts/settings_selftest.gd` (239 Z.; Env `RAGESPACE_SETTINGS_SELFTEST=1`, 4 Szenarien):** (1) Kategorie-Wiring (5 Boxen + 5 Tab-Buttons, genau eine sichtbar, Default `game`, exklusive Umschaltung); (2) deterministische Anzeige-Vorschau — injizierter Applier + Fake-Uhr, Revert bei t=11000, Commit + Disk-Reload; (3) Panel-Display-Handler Vorschau/Reset + Widget-Sync; (4) Capture-Kreuzfitze (Mausklick als Bindung geschluckt, ESC cancelt ohne Änderung, memory-only Bindungs-Restore). Dreistufige Isolation wie `controls_layout_selftest.gd` (`display.cfg` Bytes/Existenz gesichert + Memory-Reset + Verifikation) + `_restore()`-Safety-Net in `run()`.

**Gates:** `[SETTINGS-SELFTEST] Fehler: 0` und `[CONTROLS-LAYOUT-SELFTEST] Fehler: 0` (kombinierter Lauf, Exit 0, 0 `ERROR:`/`SCRIPT ERROR`); Godot-Headless-Gate (`--quit-after 300`, ohne Env) 0 `ERROR:`/0 `SCRIPT ERROR`; **UI-Smoke** (`RAGESPACE_UI_SMOKE=1`) Exit 0 (`FittingResult ok=true`); **GDExtension-Doctor**: ok — keine Rust-Quelle geändert (`git status`: nur GDScript/JSON/Doku) ⇒ `.so` unverändert, Re-Link entbehrlich; **Rust-Gates frisch ausgeführt**: `cargo fmt --all --check`/`cargo check`/`cargo clippy --workspace --all-targets`/`cargo test --workspace` alle Exit 0 — **302/302 Tests, 0 Warnungen, 0 Failed** (Rust byte-identisch zu v0.1.6.89, GDScript-/Doku-only ⇒ No-Op). Line-Count-Budget: `settings_content.gd` 283, `settings_selftest.gd` 239, `settings_display.gd` 170, `settings_categories.gd` 45 < 450; ⚠️ `controls_menu.gd` 462 > 450 (Folge-Prompt).

**Offen (manuell):** Fenster-Lauf — F1 öffnet das tabellisierte Menü; Tabs schalten Kategorien (genau eine sichtbar); Anzeige-Änderung wird live vorgeschaut und revertet nach Timeout automatisch (Übernehmen commitet, Zurücksetzen stellt den Snapshot her); Fenstermodus/Auflösung/VSync überleben in `display.cfg`; Sprachwechsel textet offene Fenster um; Layout überlebt unter `window:settings` (Legacy-Fallback für alte `window:controls`-Caches); kein dimmes Backdrop — die Welt bleibt bei offenem Menü klickbar (Tastatur weiterhin geblockt). **Folge-Prompts:** `controls_menu.gd`-Split (462 Z. > 450-Budget); `overview_panel.gd`-Split (623 Z. > 500); ggf. `window_chrome.gd`-Split (486 Z. > 450-Budget).

## v0.1.6.89 — 02.01.2027 (UI-Fahrplan Schritt 5: F1-Einstellungsmenü auf die generische Fenster-Chrome migriert / Roadmap 6.6t: `controls_menu.gd` + Layout-Persistenz (Sektion `window:controls`); NEU `controls_layout_selftest.gd` (5 Szenarien, dreistufige Isolation); Modal-Backdrop bewusst erhalten; client-only, Wire byte-identisch)

✅ **Abgeschlossen am 02.01.2027** — Nutzer-Prompt (UI-Fahrplan Schritt 5): Das über `KEY_F1` (`controls_config.gd`-Binding `open_controls_menu`) geöffnete Einstellungsmenü (`godot/scenes/controls_menu.gd`) von seiner eigenen Panel-Struktur auf die generische Fenster-Chrome (`window_chrome.gd`) umstellen und die Fenster-Geometrie analog zum Overview (6.6r) und Fitting (6.6s) write-through in `user://ui_layout.cfg` persistieren.

**(1) `controls_menu.gd` (384 → 450 Z. < 450) — Chrome-Migration:** Das zentrierte Panel mit eingebranntem Titel-Label + Content-Schließen-Button entfällt; stattdessen `WINDOW_CHROME_SCRIPT.new()` → `add_child` → `setup(LOCALES.t("controls.title"), 760, 680)` (`PANEL_W`/`PANEL_H`), `close_requested` → `close_menu`, `layout_changed` → `_on_chrome_layout_changed`; der Content hängt als persistentes `_content_box` (VBoxContainer, Separation 10) in `chrome.content` (`_rebuild_ui` füllt allein diese Box, die Chrome bleibt erhalten). Titel + Pin/Minimize/Close leben jetzt im 44-px-Band der Chrome; `_refresh_chrome_title()` setzt den Titel bei jedem Sprachwechsel neu (`title_bar.set_title()` rendert upper-case). Godot-4.8-Gotcha wie bei fitting_window.gd: `_window_chrome` ungetypt (schwache Typableitung) ⇒ `var content: MarginContainer = _window_chrome.content` braucht die explizite Annotation (`:=` bricht). **Modal-Backdrop bewusst erhalten** (Root `MOUSE_FILTER_STOP`, `dim`-ColorRect dämpft die Welt; `main.gd`-Input-Guards hängen an `visible`) — Muster wie fitting_window.gd (6.6s), Unterschied zur non-modalen Overview-Chrome.

**(2) Layout-Persistenz (Contract wie overview_panel.gd/fitting_window.gd):** `WINDOW_ID = "controls"`. `_apply_open_geometry()` läuft in `open_menu()` direkt nach `visible = true`: erst `chrome.apply_open_geometry()` (Default-/Pin-Platzierung), dann der gecachte Zustand aus `UI_LAYOUT_CONFIG.get_window_state("controls")` — der Restore läuft mit gesetztem `_layout_cache_suspended` (Guard gegen die `layout_changed`-Emission von `window_layout_state.apply()`). `_on_chrome_layout_changed()` speichert bei Drag/Resize/Pin-Ende write-through (`capture` → `set_window_state`), das Suspend-Flag unterdrückt Writes während Restore/Selbsttest ⇒ Nutzer-Cache bleibt in Tests byte-stabil. Env-Gate in `_ready()`: `RAGESPACE_CONTROLS_LAYOUT_SELFTEST=1` startet den Layout-Selbsttest.

**(3) NEU `godot/scripts/controls_layout_selftest.gd` (211 Z. < 450; Env `RAGESPACE_CONTROLS_LAYOUT_SELFTEST=1`, 5 Szenarien):** (1) Chrome-Vertrag + Band-Titel upper-case, (2) Write-Through + Pin-Toggle-Emission, (3) Suspended-Guard (Datei-Bytes unverändert), (4) Restore-E2E-Roundtrip ohne Write-Back + Flag-Release, (5) Close-Wiring. Dreistufige Isolation wie `window_layout_selftest.gd`/`fitting_layout_selftest.gd` (Datei-Bytes zurück/löschen + In-Memory-Reset + Snapshot-Gleichheit), `VP_FITS`-Viewport-Verzweigung: Headless 64×64 (< 667×750) ⇒ Szenario 2/4 laufen crash-frei im assertion-leichten Pfad (die vollen Geometrie-Goldwerte deckt der Fenster-Lauf ab).

**(4) Doku-Sync:** `VERSION.md` hochgezählt (diese Eintragung) + `ROADMAP.md` 6.6t abgehakt.

**Gates:** `[CONTROLS-LAYOUT-SELFTEST] Fehler: 0` (Exit 0, 0 `ERROR:`/`SCRIPT ERROR`); Combined-Selftest-Lauf (`RAGESPACE_OVERVIEW_SELFTEST=1 RAGESPACE_LAYOUT_SELFTEST=1 RAGESPACE_RMB_SELFTEST=1 RAGESPACE_FITTING_LAYOUT_SELFTEST=1 RAGESPACE_CONTROLS_LAYOUT_SELFTEST=1`): `[OVERVIEW-SELFTEST]`/`[OVERVIEW-CHROME-SELFTEST]`/`[LAYOUT-SELFTEST]`/`[RMB-SELFTEST]`/`[FITTING-LAYOUT-SELFTEST]`/`[CONTROLS-LAYOUT-SELFTEST]` alle `Fehler: 0` (RMB 12/12 PASS); Godot-Headless-Gate (`--quit-after 300`) 0 `ERROR:`/0 `SCRIPT ERROR`; **GDExtension-Doctor**: ok — keine Rust-Quelle geändert (`git status`: nur `controls_menu.gd` + `controls_layout_selftest.gd`) ⇒ `.so` unverändert, Re-Link entbehrlich; **Isolation verifiziert:** `ui_layout.cfg` enthält nach allen Läufen KEINE `window:controls`-Sektion (Nutzervorlage `[window:overview]` byte-identisch); Rust-Gates **frisch ausgeführt**: `cargo fmt --all --check`/`cargo check`/`cargo clippy --all-targets`/`cargo test` alle Exit 0 — **302/302 Tests, 0 Warnungen, 0 Failed** (Rust byte-identisch zu v0.1.6.88, GDScript-/Doku-only ⇒ No-Op); `git diff --check` clean. Line-Count-Budget: `controls_menu.gd` 450, `controls_layout_selftest.gd` 211 < 450.

**Hinweis (Cosmetic, nicht task-fremd):** Der Header von `controls_menu.gd` (Z. 34-35) enthält zwei **vorbestehende** Tippfehler („Event wirdCapture", „While das Menü") — bereits im committeten HEAD verifiziert, von diesem Task nicht eingeführt; bleibt bewusst unangetastet (Task-Scope-Disziplin).

**Offen (manuell):** Fenster-Lauf — das F1-Menü öffnet an der zuletzt verschobenen/geänderten/gepinnten Position (Sektion `window:controls`); Layout überlebt Neustart; bei gelöschter Datei Default-Platzierung (760×680); Drag/Resize (8 Richtungen)/Pin/Minimize im Band; ESC & Chrome-✕ schließen; Modal-Backdrop dimmt die Welt weiterhin; Rebinding bleibt während das Menü sichtbar blockiert; Sprachwechsel baut den Content neu auf. **Folge-Prompts:** `overview_panel.gd`-Split (623 Z. > 500); ggf. `window_chrome.gd`-Split (486 Z. > 450-Budget).

## v0.1.6.88 — 02.01.2027 (UI-Fahrplan Schritt 6: Ingame-Fenster einzeln migrieren / Roadmap 6.6s: Fitting-Fenster auf die generische Fenster-Chrome migriert + Layout-Persistenz (Sektion `window:fitting`); NEU `fitting_layout_selftest.gd` (5 Szenarien, dreistufige Isolation); Modal-Backdrop bewusst erhalten; client-only, Wire byte-identisch)

✅ **Abgeschlossen am 02.01.2027** — Nutzer-Prompt (UI-Fahrplan Schritt 6: Ingame-Fenster einzeln migrieren): `fitting_window.gd` von `window_chrome.gd` auf die generische Chrome umstellen (Migration als Folge-Prompt aus 6.6j/6.6r) und die Fenster-Geometrie analog zum Overview (6.6r/v0.1.6.87) write-through in `user://ui_layout.cfg` persistieren.

**(1) `fitting_window.gd` (→ 449 Z. < 450) — Chrome-Migration:** Das zentrierte `PanelContainer` mit eingebranntem Titel-Label + Content-Schließen-Button entfällt; stattdessen `WINDOW_CHROME_SCRIPT.new()` → `add_child` → `setup(LOCALES.t("fitting.title"), 840, 560)` (`PANEL_W`/`PANEL_H`), `close_requested` → `close_window`, `layout_changed` → `_on_chrome_layout_changed`; der bestehende VBox (Separation 8) hängt in `chrome.content`. Godot-4.8-Gotchas wie bei overview_panel.gd: `_window_chrome` ungetypt (Typableitung schwach) ⇒ `var content: MarginContainer = _window_chrome.content` braucht die explizite Annotation (`:=` bricht). Titel lebt jetzt nur im 44-px-Band: `open_window()` setzt `set_title(fitting.title_template)` mit Schiffsname, `_refresh_static_texts()` zurück auf `fitting.title`; der Content-Schließen-Button ist raus (Chrome-✕ schließt), Locale-Key `fitting.close` bleibt bestehen (Scope). **Modal-Backdrop bewusst erhalten** (Design-Unterschied zur non-modalen Overview-Chrome): Root bleibt `MOUSE_FILTER_STOP`, Backdrop-`ColorRect` (0.55) wird VOR der Chrome gehängt (Chrome liegt darüber und bekommt Input) — die `main.gd`-Input-Guards hängen an `visible`, das Backdrop dämpft Welt-Klicks.

**(2) Layout-Persistenz (Contract wie overview_panel.gd):** `WINDOW_ID = "fitting"`. `_apply_open_geometry()` läuft in `open_window()` direkt nach `visible = true`: erst `chrome.apply_open_geometry()` (Default-/Pin-Platzierung), dann der gecachte Zustand aus `UI_LAYOUT_CONFIG.get_window_state("fitting")` — der Restore läuft mit gesetztem `_layout_cache_suspended` (Guard gegen die `_toggle_pin()`-Emission von `window_layout_state.apply()`). `_on_chrome_layout_changed()` speichert bei Drag/Resize/Pin-Ende write-through (`capture` → `set_window_state`), das Suspend-Flag unterdrückt Writes während Restore/Selbsttest ⇒ Nutzer-Cache bleibt in Tests byte-stabil. Env-Gate in `_ready()`: `RAGESPACE_FITTING_LAYOUT_SELFTEST=1` startet den Layout-Selbsttest (`push_warning` bei Fehlern).

**(3) NEU `godot/scripts/fitting_layout_selftest.gd` (206 Z. < 450; Env `RAGESPACE_FITTING_LAYOUT_SELFTEST=1`, 5 Szenarien):** (1) Chrome-Vertrag + Band-Titel upper-case, (2) Write-Through + Pin-Toggle-Emission, (3) Suspended-Guard (Datei-Bytes unverändert), (4) Restore-E2E-Roundtrip ohne Write-Back + Flag-Release, (5) Close-Wiring. Dreistufige Isolation wie `window_layout_selftest.gd` (Datei-Bytes zurück/löschen + In-Memory-Reset + Snapshot-Gleichheit), `VP_FITS`-Viewport-Verzweigung: Headless 64×64 (< 667×750) ⇒ Szenario 2/4 laufen crash-frei im assertion-leichten Pfad (gleiche Konvention wie window_layout_selftest.gd; die vollen Geometrie-Goldwerte deckt der Fenster-Lauf ab).

**(4) Doku-Sync:** `VERSION.md` hochgezählt (diese Eintragung) + `ROADMAP.md` 6.6s abgehakt.

**Gates:** `[FITTING-LAYOUT-SELFTEST] Fehler: 0` (Exit 0, 0 `ERROR:`/`SCRIPT ERROR`); Combined-Selftest-Lauf (`RAGESPACE_OVERVIEW_SELFTEST=1 RAGESPACE_LAYOUT_SELFTEST=1 RAGESPACE_RMB_SELFTEST=1`): `[OVERVIEW-SELFTEST]`/`[OVERVIEW-CHROME-SELFTEST]`/`[LAYOUT-SELFTEST]`/`[RMB-SELFTEST]` alle `Fehler: 0` (RMB 12/12 PASS); Godot-Headless-Gate (`--quit-after 300`) 0 `ERROR:`/0 `SCRIPT ERROR`; **UI-Smoke** (`RAGESPACE_UI_SMOKE=1`): Exit 0, `FittingResult ok=true`; **GDExtension-Doctor**: ok — keine Rust-Quelle geändert (`git status`: nur `fitting_window.gd` + `fitting_layout_selftest.gd`) ⇒ `.so` unverändert, Re-Link entbehrlich; Rust-Gates (fmt/check/clippy/test) über den unveränderten Stand von v0.1.6.87 leer-grün; `git diff --check` clean; keine tote Referenz auf `_title_label`/`_close_button` in `fitting_window.gd` (Repo-Grep: nur Chrome-eigene Dateien + Selbsttest-Vertragschecks); **Isolation verifiziert:** `ui_layout.cfg` enthält nach allen Läufen ausschließlich die Nutzervorlage `[window:overview]` (byte-identisch wiederhergestellt; Headless-Capture würde an `MIN_SIZE` scheitern), KEINE `window:fitting`-Sektion geschrieben. Line-Count-Budget: `fitting_window.gd` 449, `fitting_layout_selftest.gd` 206 < 450.

**Offen (manuell):** Fenster-Lauf — das Fitting-Fenster öffnet an der zuletzt verschobenen/geänderten/gepinnten Position (Sektion `window:fitting`); Layout überlebt Neustart; bei gelöschter Datei Default-Platzierung (840×560); Drag/Resize (8 Richtungen)/Pin/Minimize im Band; Modal-Backdrop dimmt die Welt weiterhin. **Folge-Prompts:** `overview_panel.gd`-Split (623 Z. > 500); ggf. `window_chrome.gd`-Split (486 Z. > 450-Budget).

## v0.1.6.87 — 02.01.2027 (UI-Fahrplan Schritt 4a: Fenster-Layout-Cache — Persistenz der Fenster-Geometrie in `user://ui_layout.cfg`; NEU `window_layout_state.gd` (purer Zustands-Adapter) + `ui_layout_config.gd` (Persistenz-Singleton, inkl. Godot-4.8-ConfigFile-Stale-Data-Bugfix) + `window_layout_selftest.gd` (13 Szenarien); `window_chrome.gd` NEU Signal `layout_changed`; `overview_panel.gd` Restore beim Öffnen + Write-Through-Save; client-only, Wire byte-identisch)

✅ **Abgeschlossen am 02.01.2027** — Nutzer-Prompt (UI-Fahrplan Schritt 4a): Das Overview-Fenster soll seine Geometrie (Position/Größe/Pin) über Sessions hinweg in `user://ui_layout.cfg` persistieren — Drag/Resize/Pin-Ende werden write-through gespeichert, beim Öffnen wiederhergestellt; die Default-Platzierung bleibt der Fallback bei fehlendem/korruptem Cache.

**(1) NEU `godot/scripts/window_layout_state.gd` (95 Z. < 450) — purer Zustands-Adapter.** `capture(chrome)` liest den persistierbaren Zustand (pinned, Position/Größe als Viewport-Relative), `apply(chrome, state)` stellt ihn wieder her (Goldwerte im Selbsttest @1920×1080), `to_section`/`from_section` mappen auf die ConfigFile-Sektion — ohne I/O und ohne Node-Abhängigkeit (headless deterministisch testbar). Godot-4.8-Gotcha: `var x := expr` leitet bei Variant-Ketten (ungetypte Member-Referenzen) keinen Typ ab ⇒ explizite Annotationen (`Vector2`/`Rect2`/`Dictionary`; 2 Stellen hier, 8 im Selbsttest).

**(2) NEU `godot/scripts/ui_layout_config.gd` (97 Z. < 450) — Persistenz-Singleton.** `user://ui_layout.cfg`, Sektion `window:<id>` (Übersicht: `window:overview`), API `get_window_state`/`set_window_state`/`reset` (Write-Through-Save, Lazy-Load). **🐛 Produktiver Bugfix — Godot-4.8-Gotcha (byte-sicher reproduziert):** `ConfigFile.load()` gibt bei LadeFEHLER trotzdem `OK` zurück und behält die ALTDATEN bei — `ensure_loaded()` erzeugte daher bei erneutem Aufruf (nach `reset()`/Löschung/korrupter Datei) ein `ConfigFile`, das die alten Werte „sieht" (Szenario „korrupte Datei => {}" FAILte). **Fix:** frisches `ConfigFile` pro Ladeversuch (WHY-Kommentar im Skript).

**(3) `window_chrome.gd` (473 → 486 Z.; dokumentierte Ausnahme ≤ 500, Split vorgemerkt):** NEU Signal `layout_changed` — feuert bei Pin-Toggle (nach `pin_toggled`) und Drag/Resize-Ende (LEFT-Release in `_input()`; Flags VOR dem Löschen gesichert); Minimize feuert bewusst NICHT (der Minimiert-Zustand wird nicht persistiert). Geometrie/Pin/Clamp-Vertrag unverändert.

**(4) `overview_panel.gd` (571 → 623 Z. — ⚠️ Altlast-Split weiter vorgemerkt):** `WINDOW_ID = "overview"`; `open_window()` stellt das gecachte Layout NACH Default-/Pin-Platzierung her (writes unterdrückt via `_layout_cache_suspended` — Guard gegen Toggle-Emissionen des Restores); NEU `_on_chrome_layout_changed()` (Capture + Write-Through-Save); suspended auch während des Chrome-Selbsttests ⇒ Nutzer-Cache bleibt in Tests byte-stabil; Layout-Selbsttest-Start hinter `RAGESPACE_LAYOUT_SELFTEST`.

**(5) NEU `godot/scripts/window_layout_selftest.gd` (433 Z. < 450; Env `RAGESPACE_LAYOUT_SELFTEST=1`, 13 Szenarien):** pure capture/apply-Goldwerte, Sektions-Mapping, Config-Disk-Roundtrip + Korrupt/Teil-Sektions-Defense, Emissions-Vertrag (Probe-Listener; Datei während apply unverändert), E2E-`open_window`, Backup/Restore-Isolation — dreistufig: Disk-Restore (Datei zurücksetzen/löschen) + In-Memory-Reset (`UI_LAYOUT_CONFIG.reset()` ⇒frischer ConfigFile ⇒Reload) + semantische Snapshot-Gleichheit (`get_window_state(...) == snapshot`). Isolation-Vertrag verifiziert: `ui_layout.cfg` fehlt nach dem Lauf (wie davor).

**Gates:** Combined-Selftest-Lauf (`RAGESPACE_OVERVIEW_SELFTEST=1 RAGESPACE_RMB_SELFTEST=1 RAGESPACE_LAYOUT_SELFTEST=1`): `[OVERVIEW-SELFTEST] Fehler: 0`, `[OVERVIEW-CHROME-SELFTEST] Fehler: 0`, `[LAYOUT-SELFTEST] Fehler: 0`, `[RMB-SELFTEST] Fehler: 0` (12/12 PASS), 0 `ERROR:`/`SCRIPT ERROR`, sauberer Server-Shutdown; Godot-Headless-Gate (`--quit-after 300`) 0 `ERROR:`/0 `SCRIPT ERROR`; **GDExtension-Doctor** (`./scripts/check_gdextension.sh`): `ERGEBNIS: GDExtension-Konfiguration ok` (keine Rust-Quelle geändert ⇒ `.so` unverändert, Re-Link entbehrlich); **UI-Smoke** (`RAGESPACE_UI_SMOKE=1`): Exit 0, 0 `ERROR:`/`SCRIPT ERROR`, sauberer Server-Shutdown; Rust-Gates laufen leer-grün. Line-Count-Budget: `window_layout_state.gd` 95, `ui_layout_config.gd` 97, `window_layout_selftest.gd` 433 < 450; `window_chrome.gd` 486 (dokumentierte Ausnahme ≤ 500), `overview_panel.gd` 623 (Altlast — Split als eigener Refactoring-Prompt).

**Offen (manuell):** Fenster-Lauf — das Overview-Fenster öffnet sich an der zuletzt verschobenen/geänderten/gepinnten Position; Neustart bewahrt das Layout (`user://ui_layout.cfg`); bei Löschung der Datei greift die Default-Platzierung. **Folge-Prompts (unchanged + verschärft):** Migration `fitting_window.gd`; `overview_panel.gd`-Split (623 Z. > 500); ggf. `window_chrome.gd`-Split (486 Z. > 450-Budget).

## v0.1.6.86 — 02.01.2027 (Follow-up zu 6.6p: RMB-Synthetic-Klick-Fehler root-cause-untersucht und behoben (KEINE Umgebungsabweichung) — Klickpunkt = Mitte aus (Zeile ∩ Tabellen-Scroll-Clip) via `ensure_control_visible()`; Helper-Szenario 16 gehärtet (`_fixed_state` Save/Restore); `window_chrome_selftest.gd` 457 → 431 Z. (< 450: Szenario 7 ins Helper-Submodul); client-only, Wire byte-identisch)

✅ **Abgeschlossen am 02.01.2027** — Nutzer-Prompt: prüfen, ob die Szenarien 14–16 den Chrome-Zustand verändern und danach wiederherstellen, den kombinierten Lauf erneut starten und die RMB-Fehler untersuchen statt sie als Umgebungsabweichung abzuhaken; den Zeilen-Überhang von `window_chrome_selftest.gd` erfassen oder beheben.

**(1) Helper-Review (Szenarien 14–16):** 14 = pure `_anchored_resize_rect()`-Aufrufe (seiteneffektfrei, keine Mutation). 15 = eigenes `RESIZE_HANDLES`-Modul (`add_child` → `setup()`/`layout()` wirkt nur auf die eigenen Kinder → `remove_child` + `free()`; dazwischen läuft kein Frame ⇒ kein observabler Side-Effect auf die Live-Chrome). 16 = mutiert `_fixed_state` (der Testzweck) — **gehärtet:** der vorherige Wert wird jetzt gespeichert und wiederhergestellt (zuvor wurde es nur geleert, in der Annahme „vorher leer") ⇒ garantierte Wiederherstellung unabhängig vom Ausgangszustand.

**(2) RMB-Fehler — Root Cause (kein Umgebungsabweichung-Befund):** Die Viewport-Obergrenze aus v0.1.6.85 clampet das headless Panel auf `MIN_SIZE` 200×300 (Kleinst-Viewport-Regel bei 64×64); die Zeilen behalten `TABLE_MIN_W` 480 im horizontalen Scroll-Clip (`clip_contents = true`) ⇒ das geometrische Zeilen-Zentrum liegt außerhalb des Clips (x ≈ −442,64 vs. Clip-Rechtskante ≈ −504) ⇒ `gui_input`/`_on_row_input`/`_open_context_menu` feuern nie ⇒ 4 FAILs. **Beweis-Kette:** RMB-**Einzel-Lauf** ohne Chrome-Selbsttest ⇒ dieselben 4 Fehler an derselben Position (schließt Helper-Wechselwirkung aus); 6.9c (Direktaufruf `_open_context_menu`) besteht ⇒ **Produktionscode korrekt** (im echten Fenster klickt der Nutzer den sichtbaren Teil; schmale Panels scrollen horizontal) — nur die Test-Annahme „geometrisches Zeilen-Zentrum ist anklickbar" war nicht viewport-robust. **Fix (`overview_rmb_selftest.gd`):** Klickpunkt = `ensure_control_visible()` + Mitte aus (Zeile ∩ Scroll-Clip), Scrollbar-Dicken abgezogen (vertikale → Breite `size.x`, horizontale → Höhe `size.y`); Guard: FAIL ohne sichtbaren Bereich. Godot-Gotcha (im ersten Versuch gefangen): die horizontale Scrollbar kostet **Höhe** (`size.y`), nicht Länge (`size.x`) — falsche Dimension subtrahiert ließ die Intersection kollabieren.

**(3) Zeilen-Budget:** `window_chrome_selftest.gd` 457 → 431 (< 450): Szenario 7 (`_check_tooltips`) unverändert nach `window_chrome_selftest_helpers.gd` (100 → 131) ausgelagert, `TOOLTIP_STYLE`-Preload mitumgezogen; Aufrufstelle jetzt Helper-Aufruf.

**(4) Doku-Sync:** `VERSION.md` hochgezählt (diese Eintragung) + `ROADMAP.md` 6.6q abgehakt; die 6.6p-Notiz „4 Fehler akzeptiert … kein Produktionscode-Problem" ist korrigiert (root-cause-erledigt in diesem Schritt).

**Gates:** Combined-Selftest-Lauf (`RAGESPACE_OVERVIEW_SELFTEST=1 RAGESPACE_RMB_SELFTEST=1`): `[OVERVIEW-SELFTEST] Fehler: 0`, `[OVERVIEW-CHROME-SELFTEST] Fehler: 0` (alle 16 Szenarien inkl. gehärtetem 16), `[RMB-SELFTEST] Fehler: 0` (alle 12 PASS — Klick bei (−600,64; 271,4) = sichtbare-Zeilen-Mitte), 0 `ERROR:`/0 `SCRIPT ERROR` im Gesamtlog, sauberer Server-Shutdown; Godot-Headless-Gate (`--quit-after 300`) 0 `ERROR:`/0 `SCRIPT ERROR`; **GDExtension-Doctor** (`./scripts/check_gdextension.sh`, verpflichtendes Gate): `ERGEBNIS: GDExtension-Konfiguration ok`, Exit 0 — Debug-`.so` vorhanden, `gdext_rust_init` exportiert, keine Quelle neuer als `.so` (erwartet, da **keine Rust-Quelle geändert**; `git status`: nur GDScript + Doku ⇒ `.so` unverändert, Re-Link entbehrlich; der Release-`.so`-Hinweis ist Bestand und ohne Bezug zu dieser Änderung); **UI-Smoke** (`RAGESPACE_UI_SMOKE=1`, Headless): Exit 0, 0 `ERROR:`/0 `SCRIPT ERROR`/0 `WARNING` — `FittingResult ok=true` (laser_01 + mining_laser_01 zugewiesen, heavy_plasma_01 im Katalog), `CombatResult`-Roundtrip empfangen — **weiterhin `ok=false`** („Kein Ziel erfasst — zuerst LockTarget senden"); die Ursache ist **nicht abschließend bestätigt** (bewusst keine Ursachen-Annahme — separat zu klären; unabhängig von dieser GDScript-Änderung, die fitting/combat nicht berührt), sauberer Server-Shutdown; Line-Count-Budget: `window_chrome_selftest.gd` 431, Helper 131, `overview_rmb_selftest.gd` 228 < 450; `window_chrome.gd` 473 (dokumentierte Ausnahme ≤ 500 unverändert).

## v0.1.6.85 — 02.01.2027 (UI-Design-Grundlage Schritt 5 Follow-up: feste `MAX_SIZE`-Obergrenze (900×800) entfällt — der Viewport ist jetzt die dynamische Obergrenze; Kleinst-Viewport-Regel documented: Achsmaß < `MIN_SIZE` ⇒ `MIN_SIZE` gewinnt, Fenster darf überstehen; NEU `window_chrome_selftest_helpers.gd` (Szenarien 14–16); client-only, Wire byte-identisch)

✅ **Abgeschlossen am 02.01.2027** — Ziel: das Overview-Fenster soll auf den vollen Viewport wachsen können (bisherhartete 900×800-Decke der generischen Fenster-Chrome).

**(1) `window_chrome.gd` (454 → 473 Z.; dokumentierte Abweichung > 450, Ausnahmen-Grenze 500 eingehalten — kein Mid-Feature-Refactor):** NEU `_max_size()` — Viewport-Obergrenze statt fester `MAX_SIZE`: `maxf(vp, MIN_SIZE)` pro Achse (Obergrenze fällt nie unter `MIN_SIZE` ⇒ `clampf` bleibt definiert, min ≤ max); degenerierter Viewport (≤ 0) fällt auf `MAX_SIZE`-Fallback zurück. `set_panel_size()` clampet gegen `_max_size()`. `_anchored_resize_rect()`: fixe `MAX_SIZE`-Clamps entfallen (nur noch `maxf(MIN_SIZE)`), Viewport-Clamp wirkt pro Achse nur, wenn deren Viewportmaß ≥ `MIN_SIZE` ist (Kleinst-Viewport-Regel: darunter bleibt `MIN_SIZE` bestehen — das Fenster darf überstehen; relevanter Fall: Headless 64×64). Kommentare (Header, `MAX_SIZE`-Doku, `_panel_*`-Doku, `_anchored_resize_rect`-Doc) nachgezogen. `MIN_SIZE`, Pin, Minimize (54-px-Band), Drag/Snap und Input-Verhalten unverändert; Skin-Optik unberührt.

**(2) Selbsttest:** NEU `godot/scripts/window_chrome_selftest_helpers.gd` (100 Z. < 450) — Szenario 14 (Viewport-Obergrenze gegen synthetische Viewports, pure `_anchored_resize_rect()`: 14a Wachsen über alte 900×800 @ QHD-Goldwert 1900×1040, 14b Viewport-Clamp hält die Obergrenze, 14c Kleinst-Viewport-Regel 64×64 ⇒ `MIN_SIZE` gewinnt ohne Viewport-Clamp + Ueberstand, 14d Schwellen-Grenzfall ≥ `MIN_SIZE`), 15 (alle 8 Resize-Handles bei synthetischer Vollgröße 1920×1080 im Fenster-Rekt, eigenes `RESIZE_HANDLES`-Modul — Live-Layout unangetastet, kein `_place_rect()`/`DisplayServer`), 16 (Pin-Fix-State skaliert proportional 1920×1080 → 1280×720, Toleranz 2 px, `_fixed_state` vor dem Aufruf gesetzt + danach geleert). `window_chrome_selftest.gd` (436 → 457 Z. — ⚠️ über dem 450-Budget, in v0.1.6.86 auf 431 gesenkt): veraltete `MAX_SIZE`-Assertions aktualisiert (Kleinst-Viewport-Check headless 64×64 ⇒ `MIN_SIZE`; Szenario-12-BR-Check jetzt Viewport-Goldwert 1600×1700 @ vp12), Label „Max-Clamp" → „Viewport-Clamp", drei Helper-Aufrufe nach Szenario 13.

**(3) Doku-Sync:** `VERSION.md` hochgezählt (diese Eintragung) + `ROADMAP.md` 6.6p abgehakt (siehe dort).

**Gates:** Combined-Selftest-Lauf (`RAGESPACE_OVERVIEW_SELFTEST=1 RAGESPACE_RMB_SELFTEST=1`): `[OVERVIEW-CHROME-SELFTEST] Fehler: 0`, `[RMB-SELFTEST] Fehler: 0`; Godot-Headless-Gate (`--quit-after 300`) 0 `ERROR:`/0 `SCRIPT ERROR`; UI-Smoke (`RAGESPACE_UI_SMOKE=1`) wie dokumentierte Baseline (Schritt 2 `CombatResult ok=false` bei frischer Headless-Welt ohne Ziel — kein Welt-Zustand-Regression, Diff berührt Netzwerk/`crates/` nicht); `./scripts/check_gdextension.sh` ok; **keine Rust-Quelle geändert** (`git diff -- crates/` leer) ⇒ kein Re-Link nötig; `git diff --check` clean. Line-Count-Budget: `window_chrome.gd` 473 (≤ 500 dokumentierte Ausnahme), `window_chrome_selftest.gd` 448, Helper 100.

**Offen (manuell):** Fenster-Lauf — Overview wächst per Resize/Drag bis an die Viewport-Kanten (kein 900×800-Stopp mehr); bei Viewport < `MIN_SIZE` bleibt `MIN_SIZE` bestehen. **Folge-Prompts:** Migration `fitting_window.gd` auf die generische Chrome; `overview_panel.gd`-Split (Altlast); ggf. `window_chrome.gd`-Split (473 Z. > 450-Budget).

## v0.1.6.84 — 02.01.2027 (UI-Design-Grundlage Schritt 5, Follow-up: Referenz-Skin 1:1-Abgleich — NEU `overview_frame_min.svg` (640×102: 48 px oberer Bleed + 54 px Band-Zeile für den Mini-Zustand); `game_frame_builder.gd` 157 → 99 Z. (prozedurale Zusatz-Layer `frame_ramp`/`frame_edge_light_top/bottom` + `EDGE_LIGHTS_TEXTURE` entfallen — die neue Skin trägt Separator + Lichtkanten selbst, keine Doppel-Zeichnung); NEU asymmetrische Bleed-Offsets 48/48/79/83 (Textur-Hard-Box liegt im Canvas nicht zentriert: rechts 79 / unten 83 vs. links 48 / oben 48 — Content-Überstand-Overhang-Fix); `FRAME_PATCH_MARGIN_BOTTOM` 116 (BL/BR-Panzerung bis y585); `MIN_REGION` (0,48,640,54) → 54 px Band vertikal 1:1 (Margin T/B 0, Höhen gleich); Selbsttest-Szenario 13 auf den neuen 9-Slice-Vertrag umgebaut; client-only, Wire byte-identisch)

✅ **Abgeschlossen am 02.01.2027** — Nutzer-Abnahme-Befund zum Fenster-Lauf von v0.1.6.83 (optische Abnahme stand aus): die v0.1.6.83-SVG war zu „schmal/drahtig" gegenüber der Referenz `overview_frame.webp` (Glow/Eckplatten) + Content-Überstand rechts/unten. Fix: die Skin wird 1:1 aus der Referenz nachgebaut (Referenz-Render als Vorlage) und als NinePatch vermessen — die neue Skin trägt Glow-Halo + Eck-Panzerung + Titelband + Separator + Lichtkanten selbst.

**(1) Assets:** `overview_frame_skin.svg` neu vermessen (Referenz-Render, 640×700 — Hard-Frame-Box x 48..561 / y 57..617, Titelband y 58..91 + Separator 92..93, Eck-Panzerung x 37..572 / y 41..622, Glow-Halo ~20-28 px; Mittelzelle 112..528 × 112..584 = flache Body-Füllung, Alpha 229-231, 0 helle Pixel ⇒ nahtfreier Stretch); NEU `overview_frame_min.svg` (640×102 = 48 px oberer Bleed + 54 px sichtbares Band für den Minimiert-Zustand). `godot --headless --path godot --import` regeneriert beide `.ctex` (Skin 110 136 Bytes, Min 33 112 Bytes; Min-`.import` auto-generiert: `uid://3asuovakgp1f`, `vram_texture=false`, `compress/mode=0`, `svg/scale=1.0` — identische Import-Parameter wie die Skin).

**(2) `game_frame_builder.gd` (157 → 99 Z. < 450):** Layer `frame_skin` (Region `(0,0,640,700)`, NinePatch-Margen 112, **unten 116** — die BL/BR-Panzerung reicht bis y585 (= 115 px vom Boden), 112 würde ein 3-px-Sliver in die Streckzelle ziehen) mit **asymmetrischem Bleed** links/oben 48, rechts 79, unten 83 (Native-9-Slice-Größe 513×569 = Textur 1:1); Layer `frame_min` (eigene Band-Textur, Region `(0,48,640,54)` ⇒ 54 px Band vertikal 1:1, Margin T/B 0 + Höhen gleich; horizontal Margin 112 + Bleed 48/79, initial versteckt). Die prozeduralen Zusatz-Layer `frame_ramp`/`frame_edge_light_top/bottom` entfallen — die neue Skin trägt den Separator (y92..93) + die Lichtkanten bereits (keine Doppel-Zeichnung). `set_minimized(panel_box, minimized)` schaltet Skin ↔ Band-Zeile.

**(3) `ui_tokens.gd` (140 → 154 Z. < 450):** NEU `FRAME_PATCH_MARGIN_BOTTOM := 116`, `FRAME_BLEED_LEFT/TOP/RIGHT/BOTTOM := 48/48/79/83`, `MIN_TEXTURE`/`MIN_REGION`/`MIN_NINEPATCH_MARGIN`; `EDGE_LIGHTS_TEXTURE` + `BAND_RAMP_TOP/BOTTOM` + `BAND_TOP_LINE`/`BAND_BOTTOM_LINE`-Folge-Tokens entfernt (tote Referenzen der entfallenen Zusatz-Layer); `FRAME_REGION`/`FRAME_NINEPATCH_MARGIN` 112 bleiben.

**(4) `window_chrome_selftest.gd` (434 → 435 Z. < 450):** Szenario 13 auf den neuen 9-Slice-Vertrag umgebaut — Layer-Existenz (`frame_skin`/`frame_min`) + Regionen/Margen (`FRAME_PATCH_MARGIN_BOTTOM`, `MIN_NINEPATCH_MARGIN`) + asymmetrischer Bleed (alle vier Offsets gegen die `FRAME_BLEED_*`-Tokens) + Initial-Sichtbarkeit + Minimiert-Swap (beidseitig); Pins-Klammer + Flanken + resize-stabil unverändert. Bestandsverträge Szenarien 1–12 unverändert.

**(5) Doku-Sync:** `VERSION.md` hochgezählt (diese Eintragung) + `ROADMAP.md` 6.6o abgehakt (siehe dort).

**Gates:** Combined-Selftest-Lauf (`RAGESPACE_OVERVIEW_SELFTEST=1 RAGESPACE_RMB_SELFTEST=1`): `[OVERVIEW-CHROME-SELFTEST] Fehler: 0` (alle 16 Szenarien inkl. neuem Chrome13), `[RMB-SELFTEST] Fehler: 0`, 0 `ERROR:`/`SCRIPT ERROR`, sauberer Server-Shutdown; Godot-Headless-Gate (`--quit-after 300`) 0 `ERROR:`/0 `SCRIPT ERROR`; **keine Rust-Quelle geändert** (`git diff -- crates/` leer) ⇒ `cargo build`/Re-Link/`check_gdextension.sh`-Doctor entbehrlich, `.so` unverändert/aktuell; Rust-Gates (fmt/check/clippy/test) laufen als Sicherheits-Check leer-grün. `git diff --check` clean. Line-Count-Budget: `game_frame_builder.gd` 99, `ui_tokens.gd` 154, `window_chrome_selftest.gd` 435 < 450; `window_chrome.gd` 453 (vorbestehende dokumentierte Abweichung aus 6.6n — Ausnahmen-Grenze 500 eingehalten, kein Mid-Feature-Refactor).

**Hinweis (Cosmetic, nicht task-fremd):** `ui_tokens.gd` Z. 130-131 enthält eine **vorbestehende** abgeschnittene Sektions-Header-Zeile (`# Geometrie: Layout / Abstaende` direkt über `TITLE_BUTTON_RESERVE`) — bereits im committeten HEAD (v0.1.6.83), von diesem Task nicht eingeführt; bleibt bewusst unangetastet (striulter Task-Scope).

**Offen (manuell):** Fenster-Lauf-Abnahme — der neue 1:1-Referenz-Rahmen (Glow-Halo + Eck-Panzerung + Titelband/Separator/Lichtkanten), der Content-Überstand rechts/unten ist behoben (asymmetrische Bleeds 79/83), der Minimiert-Zustand nutzt die neue Band-Textur. **Folge-Prompts:** Migration `fitting_window.gd` auf die generische Chrome; `overview_panel.gd`-Split (Altlast).

## v0.1.6.83 — 01.01.2027 (UI-Design-Grundlage Schritt 5: SVG-Textur-Rahmen — der prozedurale StyleBox-Stack weicht einem echten 9-Slice-Asset: NEU `overview_frame_skin.svg` (640×700: Eck-Panzerung, Halo, Titelband, Bevel-Sheen-Ring) + `overview_frame_edge_lights.svg` (120×4); `game_frame_builder.gd` 225 → 157 Z. (NinePatchRect statt 8 Layer + Eck-_draw-Hook), Minimiert-Zustand als Band-Zeile derselben Textur; client-only, Wire byte-identisch)

✅ **Abgeschlossen am 01.01.2027** — Nutzer-Entscheidung (Design-Grundlage Schritt 5): der Rahmen wird als echtes 9-Slice-Asset gebaut, nur die flache Mittelzone wird beim Resize gestreckt — „verzerrte Ecken oder einfaches Strecken sind nicht akzeptiert" ist damit strukturell erledigt.

**(1) Assets (NEU):** `godot/assets/ui/overview_frame_skin.svg` (640×700 — Body (48,48,544,604) rx5, 64-px-Eck-Panzerung mit Facette + 2-px-Akzentkante + Bloom, Halo-Ränder, 44-px-Titelband bei y=10 mit Trennlinien y102/104, Bevel-Sheen-Ring, flache Body-Füllung; `.import` regeneriert) + `godot/assets/ui/overview_frame_edge_lights.svg` (120×4, zentrierter Hellpunkt mit weichem Alpha-Rand). NinePatch-Margen 112 ⇒ Panzerung/Band-Enden/Halo in den Fix-Zellen; Mittelzelle (112..528 × 112..588) ist reine, flache Body-Füllung (einwandfreier Streck-Kandidat).

**(2) `game_frame_builder.gd` (225 → 157 Z.):** Layer `frame_skin` (volle Textur, 48-px-Bleed ⇒ Halo vollständig sichtbar), `frame_min` (Minimiert-Zustand: Region (48,48,544,54) = Frame-Basis + Band, Margin 64 nur horizontal — Verifizierung: Godot-4.8-`nine_patch` ohne Margin-Validierung ⇒ vertikale Identität), `frame_ramp` (setzt die SVG-Trennlinien y102/104 → Fenster-y 54..58 fort, limitiert auf x64..W−64 — Eck-Arm-Freiheit), 2× `frame_edge_light_top/bottom` (120×4, ~4 px ausserhalb der Kante, zentriert via Punkt-Anker). Der komplette StyleBox-Stack (Glow-Lagen, Sheen, Innenkante, Innen-Ring, Eck-Akzente, Band-Panel) ist raus; `set_minimized(panel_box, minimized)` schaltet Skin ↔ Band-Zeile + Aux-Sichtbarkeit.

**(3) `window_chrome.gd` (449 → 453 Z. — ⚠️ dokumentierte Abweichung vom 450-Zeilen-Budget, +3 Zeilen; Ausnahmen-Grenze 500 bleibt eingehalten, kein Mid-Feature-Refactor — der Split ist als eigener Refactoring-Prompt in ROADMAP 6.6n verplant):** `_toggle_minimize()` delegiert die Layer-Umschaltung an `GAME_FRAME.set_minimized`. Titelband-Offset 0 → `BAND_TOP` (10 px, SVG-Geometrie). `window_chrome_selftest.gd` (434 Z.): Szenario 13 auf SVG-Vertrag umgebaut (Layer-Existenz + Regionen/Margen/Initial-Sichtbarkeit, Minimiert-Swap beidseitig, UpperCase + Pin-Klammer unverändert); Szenario 10 (Minimize-Collapse) unverändert grün.

**(4) `ui_tokens.gd` (185 → 140 Z.):** 22 tote Rahmen-Tokens entfernt (`FRAME_GLOW`, `GLOW_LAYERS`, `FRAME_SHEEN`, `FRAME_INNER_LINE`, `FRAME_INNER_GAP`, `INNER_LINE_A`, `SHEEN_*`, `BORDER_SHEEN_W`, `BORDER_INNER_W`, `BORDER_INNER_GAP_W`, `BAND_TOP_LINE`, `BAND_BOTTOM_LINE`, `BAND_RAMP_COLOR`, `BAND_RAMP_STEPS`, alle `CORNER_*` + `EDGE_HL_*`; `FRAME_OUTER_LINE`/`BG_CONTENT`/`FRAME_RADIUS` bleiben — Theme-Builder-Konsumenten). NEU: `FRAME_TEXTURE`/`FRAME_REGION`/`FRAME_NINEPATCH_MARGIN`, `MIN_REGION`/`MIN_NINEPATCH_MARGIN`, `EDGE_LIGHTS_TEXTURE`, `BAND_TOP`, `BAND_RAMP_TOP/BOTTOM`; `CONTENT_MARGIN_TOP` 52 → 62 (Band-TOP 10 + Band-H 44 + 8 Puffer).

**Gates (4-Takt, vollständig):** Combined-Selftest-Lauf (`RAGESPACE_OVERVIEW_SELFTEST=1 RAGESPACE_RMB_SELFTEST=1`): `[OVERVIEW-SELFTEST] Fehler: 0`, `[OVERVIEW-CHROME-SELFTEST] Fehler: 0`, `[RMB-SELFTEST] Fehler: 0`, 0 `ERROR:`/`SCRIPT ERROR` im Gesamtlog, Exit 0; Headless-Gate (`--quit-after 300`) 0 `ERROR:`/0 `SCRIPT ERROR`; `./scripts/check_gdextension.sh`: **„ERGEBNIS: GDExtension-Konfiguration ok", Exit 0** (keine Rust-Änderung ⇒ kein Rebuild/Re-Link nötig; Doctor-HINWEIS zum veralteten Release-`.so` betrifft nur Release-Builds, für Debug/Headless irrelevant); **UI-Smoke (`RAGESPACE_UI_SMOKE=1`, 2 Läufe deterministisch identisch): Exit 0, 0 `ERROR:`/`SCRIPT ERROR`, Schritt 1 vollständig grün (`FittingResult ok=true`, beide Module zugewiesen, Mod-Katalog ok), Kette abgeschlossen** — ⚠️ **Abweichung von der historischen Baseline:** Schritt 2 liefert `CombatResult ok=false` („Kein Ziel erfasst — zuerst LockTarget senden") statt `ok=true`. Ursache ist der Welt-Zustand, keine Regression: die frische Headless-Welt enthält ausschließlich das eigene Schiff (alle Snapshots „1 Schiff(e)", keine Asteroiden im Station-Grid) ⇒ `_nearest_target_id` findet korrekt kein Ziel, `LockTarget` wird nie gesendet und der Server lehnt den Schuss korrekt ab; der Diff berührt `main.gd`/Netzwerk/`crates/` nicht (git status: nur UI-Dateien + Assets + Doku); die historischen `ok=true`-Läufe liefen gegen einen Alt-Server mit angereichertem Welt-Zustand (Port-5000-Besicherung, vgl. „Address already in use" im Log). `git diff --check` clean.

**Abnahme-Rückmeldung zum ersten Fenster-Lauf (01.01.2027) — optische Abnahme steht aus:** Der Nutzer hat den Fenster-Lauf gesichtet: Der Rahmen sitzt jetzt 10 px unter der Oberkante (`BAND_TOP`) und wirkt strukturell näher an der Referenz, die **Optik ist aber nicht abgenommen**. Befunde (Detail in ROADMAP 6.6n): (a) Glow + Eckplatten gegenüber der Referenz (`overview_frame.webp`; Direktvergleich bei gleicher 640×700-Proportion) deutlich schmaler/„drahtiger" — SVG-Halo nur `stroke-opacity` .012–.085 (kumulativ ~.16, konzentriert in der dünnen 6-px-Lage), Eck-Panzerung 64 px/flach, vs. Referenz mit breitem, hellen Cyan-Glow an allen Kanten + wuchtigen, nach außen überstehenden gestuften Eckplatten ⇒ SVG-Nachschärfung als Folge-Prompt; (b) Fenster-Default `PANEL_W/H` = 760×640 ≠ native 9-Slice-Größe **544×604** (= 640×700-Textur − 2×48-px-Bleed; der Body spannt die volle Fensterbreite) ⇒ Mittelzone bei 760×640 gestreckt (horizontal 416→536, vertikal 476→416), fairer Referenz-Vergleich nur bei 544×604 ⇒ Default angleichen oder Review-Resize auf 544×604; (c) „blaue Klammerformen über Tabellenzeilen" = `space_brackets.gd` (3D-Ziel-Overlay, `COLOR_DEFAULT` hellblau; in `main.gd` im selben `Hud`-CanvasLayer NACH dem Panel eingehängt ⇒ zeichnet darüber; Bestandsverhalten seit 6.6/6.7, KEINE SVG-Regression; Klammer auf dem Fenster ohnehin nicht klickbar); (d) „kurzer dunkler Strich links außerhalb des Fensters" = nicht aus dem Frame-Code (`window_chrome.gd`/`overview_panel.gd` ohne `draw_`-Aufrufe, `window_resize_handles.gd` zeichnet nur den Griff unten-rechts, natives SVG-Rendering ohne dunklen Strich links) — Ursache offen (3D-Szenenobjekt/Bracket-Arm/Textur-Import-Franse am 48-px-Bleed), genaue Position/Screenshot zur Zuordnung offen; (e) Minimiert-/Resize-Verhalten aus statischem Screenshot nicht beurteilbar (interaktiver Fenster-Lauf nötig). **In diesem Schritt keine Code-Änderung (rein dokumentarisch).**

## v0.1.6.82 — 01.01.2027 (Follow-up zu v0.1.6.81: Disabled-Button-Rand behält den Originalton — NEU `BUTTON_BORDER_DISABLED` #1a394e in `ui_tokens.gd`, `ui_theme_builder.gd` umgestellt; `CORNER_PLATE` bleibt der Eck-Platte vorbehalten; Eckplatte + Fensterrahmen unverändert; client-only, Wire byte-identisch)

✅ **Abgeschlossen am 01.01.2027** — Nutzer-Hinweis: der v0.1.6.81-Umzug des Disabled-Button-Rands auf `CORNER_PLATE` hatte den Ton verändert (#1a394e → #0e1e2a, dunkler).

**(1) `ui_tokens.gd` (181 → 185 Z. < 450):** Neuer eigener Button-Token `BUTTON_BORDER_DISABLED := Color("#1a394e")` — benannter Platz direkt nach `BG_BUTTON_DISABLED`, mit Kommentar warum `CORNER_PLATE` nicht für Buttons wiederverwendet werden darf (Eck-Platte, dunkler).

**(2) `ui_theme_builder.gd` (138 Z.):** Disabled-Zustand nutzt `TOKENS.BUTTON_BORDER_DISABLED` — bisherige Farbe/Optik (#1a394e, deckend) wieder hergestellt. Eckplatte (`CORNER_PLATE` in `game_frame_builder.gd`) und Fensterrahmen bleiben wie in v0.1.6.81 umgesetzt.

**Gates:** Godot-Headless 0 `ERROR:`/0 `SCRIPT ERROR`; `[OVERVIEW-SELFTEST] Fehler: 0`; `[OVERVIEW-CHROME-SELFTEST] Fehler: 0` (ein transienter „Address already in use"-Server-Trace beim ersten Selftest-Lauf = Port-Reuse-Race zwischen zwei direkt hintereinander gestarteten Godot-Läufen; Re-Run clean); `git diff --check` clean; keine Rust-Änderung (`.so` unverändert).

## v0.1.6.81 — 01.01.2027 (UI-Design-Grundlage Schritt 4, Follow-up: Rahmen-Neuvermessung an der Referenz — Eckumbau (D1) als isolierter Schritt, Kanten-Hellpunkte (D4), helle Band-Unterkante + weiche 3-px-Rampe (D5), Glow-/Sheen-/Innenring-Neuvermessung, Content- und Zeilenlinien-Ton nachgeschärft; Selbsttest-Szenario 13 auf 11 Check-Aufrufe erweitert; client-only, Wire byte-identisch)

✅ **Abgeschlossen am 01.01.2027** — Nutzer-Abnahme-Befund zum Fenster-Lauf von v0.1.6.80 (D1–D6): der Eckumbau (riskantester Teil) wurde als isolierter Änderungsschritt behandelt, die hellen Kanten-Segmente als eigenständige Draw-Prüfung.

**(1) `ui_tokens.gd` (147 → 181 Z. < 450) — Neuvermessung der Referenz-Stack-Werte.** Glow-Stack neu kalibriert: `GLOW_LAYERS := [[14, 0.008], [9, 0.015], [5, 0.03], [2, 0.10]]` (steile Rampe, nahe der Kante dunkler als die bisherige 18/13/9/5-Stack-Version; `GLOW_W` 18→14). Sheen verdichtet: `BORDER_SHEEN_W` 7→3, `SHEEN_INNER_W` 3→2 ⇒ helle Innenkante sitzt bei Inset 7 px (Referenz: 2+3+2). NEU dunkler Innen-Ring hinter der Innenkante (`FRAME_INNER_GAP` #224c67, `BORDER_INNER_GAP_W := 3.0`, Layer `frame_inner_gap`). Content-Basis `BG_CONTENT` #102635→#1e3040f0 (Referenz-Zone (30,48,62)); Zeilenlinie `ROW_LINE` #243345→#0a2538e6 (Referenz: Linien dunkler als die Basis). Eck-Tokens ersetzt: `CORNER_RIM`/`CORNER_BRACKET`/`CORNER_RIM_*`/`CORNER_STEP_W` raus, NEU `CORNER_EDGE` #7ab7d6 (Fase-Kante) / `CORNER_PLATE` #0e1e2a (fast schwarze Platte) / `CORNER_LIT` #cfe8f2 (1-px-Innentrennung) + `CORNER_CHAMFER_X/Y`, `CORNER_ARM_INSET`, `CORNER_ARM` 52→44, `CORNER_ARM_W` 16 (messbare Startwerte — Feinabgleich im Fenster-Lauf). Band-Linien NEU: `BAND_TOP_LINE` (2 px), `BAND_BOTTOM_LINE` #d4f1ff (1 px, Reference-Peak), `BAND_RAMP_COLOR` + `BAND_RAMP_STEPS` [[2, 0.8], [2, 0.55], [2, 0.3]] (D5-Rampe). D4-Hellpunkte NEU: `EDGE_HL_FRAC` 0.22 / `EDGE_HL_MIN_W` 120 / `EDGE_HL_H` 2.5 / `EDGE_HL_COLOR`.

**(2) `game_frame_builder.gd` (184 → 225 Z. < 450) — Eckumbau (D1, isolierter Schritt) + Band-Linien + Hellpunkte.** `_draw_corner_accents()` neu: je Ecke ein 45-Grad-Fasen-Keil (helle Kante `CORNER_EDGE`, 2 px) ueber der dunklen L-Plate (`CORNER_PLATE`, Inset 3 px, Arm 44×16 px) mit 1-px-Licht-Innentrennung (`CORNER_LIT`); Helper `_corner_pt()`/`_corner_rect()` (lokale Eck-Koordinaten, gespiegelt je Ecke; Godot-4-Gotcha: `Vector2.minb()` existiert nicht — explizites min/max). Der `frame_corners`-Hook haengt jetzt NACH dem Titelband (die dunkle Platte liegt in der Referenz ueber der Band-Region). NEU Layer `frame_inner_gap` (dunkler Innen-Ring, Z-Order zwischen Innenkante und Band). `_build_title_band()`: untere Kante 1 px helle Trennlinie (`BAND_BOTTOM_LINE`) + NEU `_draw_band_lines()` (StyleBox hat nur EIN `border_color` fuer alle Seiten ⇒ Oberkante 2 px + 3-stufige weiche Rampe im `draw` des Band-Panels). D5-Kollisions-Check dokumentiert: Rampe bei Band-lokal y 37..43, Innenkante y 7..9, Content ab `margin_top` 52 ⇒ ueberlappungsfrei. D4: `_draw_edge_highlights()` — obere + untere Kante je ein zentrales Segment (~22 % der Breite, min. 120 px, 2.5 px hoch), ~4 px AUSSEN der Fenster-Kante, gezeichnet im selben Hook (Draw ausserhalb der Layer-Rect ist proven: Glow-Stack + alter Eck-Rand zeichnen bereits ausserhalb; `clip_contents` ist ueberall aus, keine uebergeordnete Node schneidet ab).

**(3) `window_chrome_selftest.gd` (430 → 439 Z. < 450) — Szenario 13 erweitert.** Glow-Check auf 14/9/5/2 nachgezogen; NEU drei Check-Aufrufe: Innenkante-Inset 7 px (Referenz), Innen-Ring 3 px hinter der Innenkante (Layer `frame_inner_gap`), Band-Unterkante hell (`BAND_BOTTOM_LINE`, 1 px). Godot-4-Gotcha: `StyleBoxFlat` hat KEIN `border_color_bottom` (kein seiten-spezifischer Border-Farbkanal) ⇒ Check prueft `border_color` + `border_width_bottom`. Bestandsvertraege Szenarien 1–12 unveraendert; kein Submodul-Split noetig (439 < 450).

**(4) `ui_theme_builder.gd` (138 Z.) — Token-Nachzug.** Disabled-Button-Rand `CORNER_BRACKET` → `CORNER_PLATE` (Token entfernt; Ton visuell nahezu identisch #1a394e → #0e1e2a) — **in v0.1.6.82 auf den Originalton nachkorrigiert:** eigener Token `BUTTON_BORDER_DISABLED` #1a394e, da `CORNER_PLATE` semantisch die Eck-Platte ist und den Ton veränderte.

**Gates (Prompt-Auflage: ohne Rust-Änderung keine Cargo/Rust-Gates noetig):** Doctor „ERGEBNIS: GDExtension-Konfiguration ok" (`.so` unveraendert — keine Rust-Quelle); Godot-Headless-Gate 0 `ERROR:`/0 `SCRIPT ERROR`; `[OVERVIEW-SELFTEST] Fehler: 0`; `[OVERVIEW-CHROME-SELFTEST] Fehler: 0`; `git diff --check` clean; `godot/project.godot` unangetastet (Diff leer). Line-Count-Budget: `ui_tokens.gd` 181, `game_frame_builder.gd` 225, `window_chrome_selftest.gd` 439, `ui_theme_builder.gd` 138 — alle < 450. D1 isolation: Eckumbau als eigener Änderungsschritt (Tokens → Builder-Hooks → Selbsttest), kein eigener Commit noetig (Arbeitsablaesse bleiben uncommitted bis zum naechsten Meilenstein).

**Offen (manuell):** Fenster-Lauf-Abnahme der neuen Eck-Geometrie (Fase 28×14, Platte 44×16 als messbare Startwerte — Feinabgleich via Tokens), Glow-Rampe, Band-Rampe und Kanten-Hellpunkte. **Folge-Prompts:** Migration `fitting_window.gd`; `overview_panel.gd`-Split (Altlast).

## v0.1.6.80 — 01.01.2027 (UI-Design-Grundlage Schritt 4: Fenster-Rahmen an der Referenz nachgezogen — `ui_tokens.gd` (GLOW_LAYERS: 4-lagiger Halo bis 18 px, zweistufiger Sheen-Stack 7 px @ 0.16 + Innenband 3 px @ 0.30, helle 2-px-Innenkante @ 0.95, gestufte Eck-Akzente `CORNER_RIM`/`CORNER_STEP_W`/`CORNER_BRACKET`/`CORNER_ARM`, tote Fase-Tokens `CORNER_CHAMFER`/`CHAMFER_HI` entfernt) + `game_frame_builder.gd` (Glow-Stack-Builder `_glow_layer()`, Layer `frame_sheen_inner`, Eck-Bänder via `_corner_band()` statt Fase-Linien, Layer-Namen `frame_*` als Selbsttest-Vertrag) + `title_bar.gd` (UpperCase-Titel im Band, Pin-Klammerfassung „[ ]" als reines `_draw()`-Geometrie-Polyline ohne Zusatz-Node, `queue_redraw()` bei Relayout) + `overview.title`-Suffix „(O)" entfernt (de/en-JSON + `overview_locale_fallback.gd`) + Selbsttest-Szenario 13 (8 Checks; Glow-Stack vollstaendig 18/13/9/5 geprueft); client-only, Wire byte-identisch)

✅ **Abgeschlossen am 01.01.2027** — Nutzer-Prompt (UI-Design-Grundlage Schritt 4): der prozedurale Overview-Rahmen soll die Referenz-Optik nachahmen — mehrlagiger Cyan-Aussenglow, zweistufiger Bevel-Sheen, helle Innenkante, gestufte Eck-Akzente und UpperCase-Titel; der Pin bekommt die Referenz-Klammerfassung.

**(1) `ui_tokens.gd` (129 → 147 Z. < 450) — Messwerte der Referenz als Tokens.** `GLOW_LAYERS := [[18, 0.03], [13, 0.03], [9, 0.06], [5, 0.07]]` (weit→schmal, kumulativ ≈ 0.17 an der Kante; `GLOW_W := 18.0` bleibt Selbsttest-Vertrag für die Aussenbreite), Sheen-Stack `SHEEN_OUTER_A := 0.16` / `SHEEN_INNER_W := 3.0` / `SHEEN_INNER_A := 0.30` (Referenz y94–102), Innenkante `BORDER_INNER_W` 1→2 + `INNER_LINE_A := 0.95` + hellerer Ton `FRAME_INNER_LINE` #79b7d4→#85bcd9 (Referenz y103/104), Eck-Akzente `CORNER_RIM` #74abcb / `CORNER_RIM_W` 6.0 / `CORNER_RIM_LEN` 18.0 / `CORNER_STEP_W` 6.0 / `CORNER_BRACKET` (Stufe + Platte) / `CORNER_ARM` 34.0. Tote Fase-Tokens `CORNER_CHAMFER` + `CHAMFER_HI` entfernt (kein Restverwendung im Repo).

**(2) `game_frame_builder.gd` (157 → 184 Z. < 450) — Builder folgt den Tokens.** Glow-Stack: vier Full-Rect-Layer `frame_glow_N` (je eine `GLOW_LAYERS`-Zeile, Ring-Färbung nur über `border_color`, `bg_color` transparent — die Fensterfläche bleibt blickdicht). `frame_sheen` (7 px) + NEU `frame_sheen_inner` (3 px) gestaffelt; `frame_inner` auf Alpha 0.95 gehoben. Eck-Akzente: gestufte Bänder (heller Randstreifen 18 px → dunkle Stufe 6 px → dunkle Platte 34 px, je Kante gleich lang) via neuem `_corner_band()` — ersetzt die 45-Grad-Fase-Linien; die Bänder sitzen mittig auf der 2-px-Aussenkante (ragen 4 px in den Glow-Bereich, `clip_contents` ist aus). Alle Layer benannt (`frame_body`/`frame_sheen`/`frame_sheen_inner`/`frame_inner`/`frame_corners`/`frame_band`) — Selbsttest-Vertrag.

**(3) `title_bar.gd` (152 → 188 Z. < 450) — UpperCase + Pin-Klammer.** `set_title()` rendert `to_upper()` (Referenz „ÜBERSICHT"; der Locale-Wert bleibt normal geschrieben/uebersetzbar). Pin-Klammerfassung: zwei Polylinien (`_pin_bracket_polys()` — reiner Geometriepfad, `[ ]`-Striche 5 px seitlich um den 26-px-Pin, Ticks 4 px nach innen) im bestehenden `_draw()` — KEINE Zusatz-Node (der 3-Button-Zählvertrag des Selbsttests bleibt), keine Input-Flaeche, Geometrie folgt `_pin_button.position/size` ⇒ resize-stabil; `queue_redraw()` im Relayout-Pfad.

**(4) Locales — Suffix „(O)" entfernt.** `overview.title`: „Übersicht (O)" → „Übersicht" (de.json + en.json, beide Zeilen 218) und spiegelbildlich `overview_locale_fallback.gd` (Zeilen 16/71); das Tasten-Hint bleibt via Keybinding-Anzeige erhalten. JSON-Validität beider Dateien verifiziert.

**(5) `window_chrome_selftest.gd` (372 → 430 Z. < 450) — Szenario 13, 8 Check-Aufrufe.** Synthetische Chrome-Instanz (wie Szenario 5): UpperCase-Titel („abc" → „ABC"), Glow-Stack vollstaendig (alle vier Lagen 18/13/9/5: `border_width_left` + negative Offsets `offset_left/top = -w`, `offset_right/bottom = +w`; plus Aussenlayer == `GLOW_W`), Innenkante 2 px @ Alpha ≥ 0.9, Body-Flaeche blickdicht (≥ 0.94), Pin-Klammer gezeichnet (2 Polys, `child_count` bleibt 4), Flanken-Geometrie (`_pin_flank_ok()`: linke Klammer links vom Pin, rechte dazwischen und klar zum Min-Button) + resize-stabil bei 700×700. Bestandsverträge Szenarien 1–12 unveraendert.

**Gates (4-Takt):** keine Rust-Änderung (`git diff -- crates/` leer ⇒ `.so` unveraendert/aktuell; Doctor „ERGEBNIS: GDExtension-Konfiguration ok"); Headless-Gate 0 `ERROR:`/0 `SCRIPT ERROR`; `[OVERVIEW-CHROME-SELFTEST] Fehler: 0` (inkl. Szenario 13), `[OVERVIEW-SELFTEST] Fehler: 0`; Rust-Gates fmt/check/clippy/test 0 Warnungen. Line-Count-Budget: `ui_tokens.gd` 147, `game_frame_builder.gd` 184, `title_bar.gd` 188, `window_chrome_selftest.gd` 430 < 450. Screenshot-Gegenprobe (GUI-Lauf + `spectacle`-Capture, Palette-Scan im Full-Screen): Rahmenfarben nachweisbar im Capture; Panel-Pixel-Lokifikation im Desktop-Screenshot mangels Fenster im Moment des Captures nicht conclusive — visuelle Abnahme bleibt manueller Schritt.

**Offen (manuell):** Fenster-Lauf-Abnahme der Rahmen-Optik (Glow-Stufen, Sheen-Rampe, Eck-Akzente, UpperCase-Titel, Pin-Klammer). **Folge-Prompts:** Migration `fitting_window.gd` auf die generische Chrome; `overview_panel.gd`-Split (Altlast).

## v0.1.6.79 — 01.01.2027 (UI-Design-Grundlage Schritt 3: Resize aus acht Richtungen — NEU `window_resize_handles.gd` (8 Kanten-/Ecken-Hitbereiche, Resize-Cursors, Hover, Pin-Schalter) + `window_chrome.gd`-Geometrie (`_anchored_resize_rect()` pure Funktion: Gegenstueck bleibt fest, MIN/MAX- + Viewport-Clamps pro Achse; Pin sperrt alle 8, Minimize blendet alle aus; Hitbereiche UNTER dem Titelband) + Selbsttest-Szenario 12 (22 Checks); client-only, Wire byte-identisch)

✅ **Abgeschlossen am 01.01.2027** — Nutzer-Prompt (UI-Design-Grundlage Schritt 3): das Overview-Fenster soll sich an allen acht Kanten/Ecken in der Groesse aendern lassen — Gegenstueck bleibt fest, Bestands-Vertrag Grip unten rechts + Pin/Minimize-Verhalten bleiben erhalten.

**(1) NEU `godot/scripts/window_resize_handles.gd` (147 Z. < 450) — Hitbereich-Submodul.** Acht unsichtbare `Panel`-Flaechen (4 Kanten à 8 px + 4 Ecken à 16 px) mit den Built-in-Resize-Cursors (`CURSOR_HSIZE`/`CURSOR_VSIZE`/`CURSOR_BDIAGSIZE`/`CURSOR_FDIAGSIZE` — Godot-4.8-Namen; die alten `CURSOR_*_SIZE` existieren nicht mehr, per `ClassDB`-Sonde am Binary verifiziert), Hover-Hinweis (dezent hell; der Griff behaelt die Bestands-Toene 0.12/0.30), `set_enabled(bool)` als Pin-Schalter, Intention-Signal `resize_requested(direction, mouse)` fuer die sieben unsichtbaren Flaechen; `layout(w, h)` platziert. Der sichtbare Griff unten rechts bleibt Chrome-Vertrag: dessen Press-Pfad (`gui_input` → `_on_grip_input`) verdrahtet die Chrome weiter direkt.

**(2) `window_chrome.gd` (419 → 449 Z. < 450) — Fenster-Geometrie owns die Chrome.** NEU `_anchored_resize_rect()` (pure Funktion, headless deterministisch testbar): die gegenueberliegende Kante/Ecke bleibt fest; MIN/MAX- + Viewport-Clamps wirken pro Achse (die ruhende Achse wird nie angetastet); die Positionen werden erst NACH allen Groessen-Clamps abgeleitet (fixe Kante = Anker — Order-Bug beim LEFT-Viewport-Clamp faengt Szenario 12). `_begin_resize(direction, start_mouse)` als generischer Start (Anker-Switch CENTER→TOP_LEFT wie Drag); Live-Pfad ueber `_input()` mit Anker-Startrect. Struktur in `setup()`: Hitbereiche ZWISCHEN Strip und Titelband einhaengen ⇒ die Buttons Pin | Min | Close liegen ueber allen Hitflaechen (Klick geht nie unter). Pin sperrt jetzt ALLE acht Hitbereiche (`set_enabled(false)` — vorher nur der Grip), Minimize blendet sie aus, Restore aktiviert sie wieder.

**(3) `window_chrome_selftest.gd` (306 → 372 Z. < 450) — Szenario 12, 22 Checks.** (a) Pure Anker-Mathematik fuer alle acht Richtungen (Goldwerte — der Selbsttest faengt seinen eigenen LEFT-Goldwert-Tippfehler), (b) MIN- (links/oben) + MAX- (BR) + Viewport-Clamps (links @0 / rechts @vp), (c) Pin: alle acht Filter IGNORE + Live-Resize blockiert, Unpin gibt frei, (d) Minimize/Restore-Visible-Zyklus, (e) Struktur (Hitbereiche unter dem Titelband), (f) Live-Pfad ueber das Modul-Signal (BOTTOM-Drag — Oberkante bleibt fest, Anker-Startrect). Bestehende Szenarien 1-11 unverandenerte Bestandsvertraege (Grip-Press, Pin/Min/Close, Tabelle im Rahmen).

**Gates (4-Takt):** keine Rust-Änderung (`crates/` unangetastet ⇒ `.so` unveraendert/aktuell; Doctor „ERGEBNIS: GDExtension-Konfiguration ok"); Headless-Gate 0 `ERROR:`/0 `SCRIPT ERROR`; `[OVERVIEW-CHROME-SELFTEST] Fehler: 0` (inkl. Szenario 12), `[OVERVIEW-SELFTEST] Fehler: 0`, `[RMB-SELFTEST] Fehler: 0`, UI-Smoke ohne Fehler; `git diff --check` sauber. Line-Count-Budget: `window_chrome.gd` 449, `window_resize_handles.gd` 147, `window_chrome_selftest.gd` 372 < 450.

**Offen (manuell):** Fenster-Lauf-Abnahme: Resize an Kanten/Ecken (Cursor-Hinweise, Gegenstueck bleibt fest, MIN/MAX-Grenzen), Pin sperrt alle Kanten, Minimize-Resize-Block. **Folge-Prompts:** Migration `fitting_window.gd` auf die generische Chrome; `overview_panel.gd`-Split (571 Z. > 500, Altlast).

## v0.1.6.78 — 01.01.2027 (UI-Design-Grundlage Schritt 2: Fenster-Chrome verallgemeinert — NEU `window_chrome.gd` (generische Fenster-Chrome: `setup(title, w, h)`-API, `content`-Container, Signale `close_requested`/`pin_toggled`, Drag/Resize + Viewport-Clamp/Rechts-Snap, Pin-Fix-State, Default-Platzierung) + `title_bar.gd` (Titelband-Submodul: Label + Pin | Minimize | Close) + `game_frame_builder.gd` (prozeduraler Rahmen, 6 Layer) + `window_chrome_selftest.gd`; `overview_panel.gd` umgestellt (600→571 Z.); Minimize (6.6i) vollständig mitgenommen; `overview_window_chrome.gd`/`overview_frame_builder.gd`/`overview_window_chrome_selftest.gd` gelöscht; client-only, Wire byte-identisch)

✅ **Abgeschlossen am 01.01.2027** — Nutzer-Prompt: die Fenster-Chrome des Overview-Panels verallgemeinern (UI-Design-Grundlage Schritt 2), damit weitere Fenster (nächster Kandidat: `fitting_window.gd`) dieselbe Chrome nutzen können — ohne Verhaltensänderung am Overview-Fenster. Nutzer-Entscheidung zwischenzeitlich: Datei-Split zuerst, dann den von der Generalisierung verschluckten Minimize-Button (Pin | Min | Close) vollständig nachziehen.

**(1) NEU `godot/scripts/window_chrome.gd` (419 Z. < 450) — generische Fenster-Chrome.** `extends Control`, kein `class_name`; owns Rahmen (via `game_frame_builder.gd`), Content-Container (`content`: MarginContainer + Theme + Token-Margen), Drag-Leiste, Titelband-Submodul, Resize-Grip, Default-Platzierung (rechts 1 % / oben 10 %), Pin-Fix-State (Viewport-%, session-weit), Drag-Clamp gegen den Viewport + Rechts-Snap (`EDGE_SNAP_PX`), Fokus/Z-Reihenfolge (`bring_to_front`) und Minimize-Collapse. API: `new()` → `add_child()` → `setup(title, w, h)`; Signale `close_requested`/`pin_toggled`; dazu `set_panel_size`/`set_title`/`apply_open_geometry`. Der Konsument füllt nur `content` und verbindet `close_requested`.

**(2) NEU `godot/scripts/title_bar.gd` (140 Z. < 450) — Titelband-Submodul.** Label + die drei Referenz-Fenster-Buttons Pin (📌) | Minimize (—) | Close (✕) (28×24, Gap 40, rechtsbündig, vertikal im 44-px-Band zentriert — Referenz-Set aus v0.1.6.77); `layout(panel_w)` platziert, `set_pinned()` färbt Bernstein, Intention-Signale `pin_pressed`/`minimize_pressed`/`close_pressed` (Zustand + Geometrie owns die Chrome). Wird NACH dem Strip eingehängt ⇒ Buttons liegen über der Drag-Leiste; freie Band-Fläche ist IGNORE (Drag-Klicks fallen durch zur Leiste).

**(3) `overview_frame_builder.gd` → NEU `game_frame_builder.gd` (155 → 144 Z.).** Umbenannt + entschlackt (Chrome owns die Title-Band-Höhe); 6 Layer prozedural im Referenz-Look (Aussenglow/Body/Bevel-Sheen/Innenkante/Eck-Akzente/Titelband), Signatur `build(panel) -> Control` unverändert.

**(4) `overview_panel.gd` (600 → 571 Z., netto −29) — umgestellt.** `_build_frame()`/`_panel_box`/`_frame_bg` entfallen; `window_rect()` liest `get_global_rect()` der Chrome; Selftest-Aufruf `setup(_window_chrome, self)`. **Zeilen-Count 571 > 500er-Vertrag**: Altlast (war bereits 600 nach 6.6i) — Aufsplittung bleibt eigener Refactoring-Prompt (Kandidaten: Tab-/Schnellaktions- + Tooltip-Setup oder Kopfzeilen-/Tabellen-Bau als Submodul; Prompt-Größenlimit, s. 6.6f-Notiz).

**(5) Minimize (6.6i) vollständig mitgenommen.** Die Generalisierung baute zunächst nur 2 Buttons (Pin | Close) — Nutzer-Entscheidung: JETZT vollständig nachziehen. `_minimized`/`_restore_h`-State + `_toggle_minimize()` 1:1 portiert: Collapse auf das 44-px-Titelband (Content + Grip ausgeblendet, Leiste bleibt drag-fähig), `set_panel_size()` hält die Höhe dann band-gebunden, zweiter Klick stellt die vorige Höhe her — Pin/Resize/Clamp/Fix-State unberührt.

**(6) `window_chrome_selftest.gd` (306 Z. < 450).** Szenarien 5/9/10/11 auf die Submodul-Struktur umgestellt (`_title_bar._pin_button` etc.); Szenario 10 prüft jetzt **3** Buttons + Minimize-Collapse ⇒ Titelband (44 px, Content unsichtbar) + Restore ⇒ Höhe zurück; `_buttons_inside_band()` prüft alle drei Buttons (700/Min/Max).

**(7) Alt-Dateien gelöscht:** `overview_window_chrome.gd` (488 Z.), `overview_frame_builder.gd` (155 Z.), `overview_window_chrome_selftest.gd` (307 Z.); Referenzen in `ui_tokens.gd`/`cockpit_sensors.gd`/`overview_rmb_selftest.gd` nachgezogen (rein kommentar).

**Gates (4-Takt):** 302/302 Rust-Tests, `fmt --check`/`check`/`clippy --all-targets` 0 Warnungen (keine Rust-Änderung — `crates/` unangetastet ⇒ `.so` unverändert/aktuell; Doctor „ERGEBNIS: GDExtension-Konfiguration ok"), Headless-Gate 0 `ERROR:`/0 `SCRIPT ERROR`, `[OVERVIEW-SELFTEST] Fehler: 0`, `[OVERVIEW-CHROME-SELFTEST] Fehler: 0`, `[RMB-SELFTEST] Fehler: 0`, UI-Smoke EXIT=0. Wire byte-identisch (`PROTOCOL_ID` bleibt 9). Line-Count-Budget: `window_chrome.gd` 419, `title_bar.gd` 140, `game_frame_builder.gd` 144, `window_chrome_selftest.gd` 306 < 450.

**Offen (manuell):** Fenster-Lauf-Abnahme: (1) Pin | Min | Close im Titelband + Collapse/Restore, (2) Overview-Verhalten unverändert (Drag/Resize/Pin/Close/Tabelle/Bookmarks). **Folge-Prompts:** Migration `fitting_window.gd` auf die generische Chrome + `overview_panel.gd`-Split (je eigener Prompt).

## v0.1.6.77 — 01.01.2027 (UI-Design-Grundlage Schritt 1.x: Overview-Layout-Nacharbeit — Filter-Tabs brechen um (`HFlowContainer`), Kopfzeile + Zeilenliste in einem gemeinsamen Tabellen-Scrollcontainer (1:1-Spaltenalignment, horizontal/vertikal AUTO, `TABLE_MIN_W` 480), Min-Size-Runaways strukturell erledigt (`column_widths` floor statt Float-Minima, Leer-Hinweis autowrap), Titelband auf Referenz-Full-Set gebracht: dritter Fensterbutton Minimize (Pin | Min | Close) mit Collapse-auf-das-Titelband + Restore; client-only, Wire byte-identisch)

✅ **Abgeschlossen am 01.01.2027** — Nutzer-Prompt: Layout des bestehenden Overview-Fensters so nacharbeiten, dass nichts über den Rahmen läuft (Tabs, Tabellen-Kopfzeile/-Zeilen, Aktions-Buttons responsive/umbrechend/scrollbar) und das Titelband die volle Referenz-Button-Serie aus `godot/assets/ui/overview_frame.webp` bekommt — ohne Fenster-Verhalten, Daten-Logik oder Referenz-Bild zu verzerren.

**(1) `overview_panel.gd` — Tabs + Tabelle.** Filter-Tabs `HBoxContainer` → `HFlowContainer` (umbrechen bei Enge, bleiben im Fenster). Kopfzeile + Zeilenliste wandern in einen gemeinsamen `ScrollContainer table_scroll` (horizontal/vertikal `AUTO`, `clip_contents`) mit `table_box` (VBox, `custom_minimum_size.x = TABLE_MIN_W` 480): Spalten und Kopfzeile teilen dadurch die gemeinsame Breite (1:1-Alignment), bei Enge Scrollbalken statt Überlauf. `_on_row_list_columns_resized()` leitet die Zielbreite jetzt vom Scroll-Viewport ab (eltern-getrieben, stabil) statt aus der Zeilenlisten-Messung — die Kopfzeilen-Min-Size feedbackt nicht mehr in die `table_box`-Breite zurück (Runaway wie 6.6c/6.6e strukturell erledigt); die `-36`-Box-Klammer entfällt. Leer-Hinweis `autowrap_mode = WORD_SMART` (seine 221-px-Minumbreite trieb bei schmalem Fenster die ganze Content-Spalte über den Rahmen — Min-Size-Feedback via MarginContainer).

**(2) `overview_row_list.gd` — `TABLE_MIN_W := 480` + `column_widths()` floor.** Container runden Kinder-Minima nach oben (ceil); mit Float-Breiten überschritten Kopfzeilen-/Zeilen-Minima `avail` um wenige px ⇒ stray horizontaler Scrollbalken bzw. überstehende `table_box` bei passender Breite. `floorf()` auf alle fünf Spaltenbreiten (Summe ≤ avail − Separationen); Refresh-/Input-/Kontextmenü-Logik unverändert.

**(3) `overview_window_chrome.gd` — Titelband-Full-Set (Referenz).** Dritter Fensterbutton Minimize zwischen Pin und Close (28×24, Gap 40, rechts im 44-px-Band; `_place_fallback_buttons()` umgestellt). Minimize klappt das Fenster auf das Titelband zusammen (Content + Grip ausgeblendet, Leiste bleibt drag-fähig; `set_panel_size()` hält die Höhe dann band-gebunden), zweiter Klick stellt die vorige Höhe her — Pin/Resize/Clamp/Fix-State unverändert. Asset-Pfad: Button verborgen (keine Icon-Box im SVG-Crop).

**(4) `ui_tokens.gd` + `overview_frame_builder.gd` — `TITLE_BUTTON_RESERVE := 120`.** Das OVERVIEW-Label bekommt `offset_right = −120` und läuft nie unter die drei Buttons.

**(5) `overview_window_chrome_selftest.gd` — Szenarien 10/11.** `_buttons_inside_band()` prüft alle drei Buttons (700/Min/Max); Szenario 10: Minimize ⇒ Titelband (44 px, Content unsichtbar) + Restore ⇒ Höhe zurück; Szenario 11: Tabellen-Scrollcontainer vollständig in der Panel-Box (Default UND Min-Clamp) + Kopfzeilen-/Zeilen-Breiten identisch (`_check_table_inside`).

**Gates:** Headless-Gate 0 `ERROR:`/0 `SCRIPT ERROR`; `[OVERVIEW-SELFTEST] Fehler: 0`; `[OVERVIEW-CHROME-SELFTEST] Fehler: 0` (Szenario 6 wie gehabt übersprungen — SVG-Asset seit 6.6g verworfen). Keine Rust-Änderung (`crates/` unangetastet ⇒ kein cargo-Relink, `.so` unverändert/aktuell; Rust-Gates laufen leer). Line-Count-Budget: `overview_window_chrome.gd` 488, `overview_row_list.gd` 435, Selftest 306; `overview_panel.gd` 594 = Altlast (war bereits 579) — Aufsplittung bleibt eigener Refactoring-Prompt (Prompt-Größenlimit, s. 6.6f-Notiz).

**Offen (manuell):** Fenster-Lauf-Abnahme mit 1920×1080-Screenshot-Vergleich: (1) nichts überläuft den Rahmen bei Default-/Min-Größe, (2) Tabs brechen sauber um, (3) Pin | Min | Close im Titelband + Collapse/Restore, (4) OVERVIEW-Label nicht unter den Buttons.

## v0.1.6.76 — 01.01.2027 (UI-Design-Grundlage Schritt 1: zentrale Design-Tokens `ui_tokens.gd` (Pixel-Abtastung von `overview_frame.webp` + Bestands-Palette) · wiederverwendbarer Theme-Builder `ui_theme_builder.gd` (Button-Zustaende, Zeilen-Zustaende, Popup, cached Theme) · Overview-Rahmen prozedural im Referenz-Look neu gebaut (Aussenglow/Bevel-Sheen/Innenkante/Eck-Fasen; 9-Slice des Webps BEWUSST verworfen — Titel/Icons/Raster eingebrannt ⇒ Verzerrung) · Zeilen-Hover/-Auswahl + Kontextmenue getoken; client-only, Wire byte-identisch)

✅ **Abgeschlossen am 01.01.2027** — Nutzer-Prompt „RageSpace UI – Schritt 1": verbindliche UI-Design-Grundlage (Farben/Abstände/Rahmen/Zustände zentral) + sichtbare Vorschau am Overview-Fenster. Fensterrahmen-Referenz: `godot/assets/ui/overview_frame.webp` (1344×756; HUD-Konsole bleibt an `hud_console.svg` ausgerichtet — unangetastet).

**(1) NEU `godot/scripts/ui_tokens.gd` (119 Z. < 450) — Single Source of Truth.** `extends RefCounted` + `const`-Palette (Muster `tooltip_style.gd`/`locales.gd`, kein `class_name`, headless-sicher): Text (`TEXT_PRIMARY #d8ecf8`/`TEXT_TITLE #a9c2d0`/`TEXT_DISABLED`), Akzente (`ACCENT #29c5ff`/`ACCENT_SOFT #8ce4ff`/`ACCENT_DEEP #155382`/`WARN`/`OK` — Bestands-Palette `cockpit_hud.gd`), Rahmen-/Flächen-Farben als **Pixel-Abtastungen des Referenz-Webp** (`FRAME_GLOW #5ca7bb`, `FRAME_OUTER_LINE #296f9c`, `FRAME_SHEEN #5796b7`, `FRAME_INNER_LINE #79b7d4`, `CORNER_BRACKET/CORNER_EDGE/CHAMFER_HI`, `BG_CONTENT/BG_TITLE/BG_HEADER/ROW_*` mit Referenz-Alpha-Bytes) + Geometrie-Tokens (Layer-Breiten, `BAND_H 44`, Ränder, Zeilen-/Button-Polster, Eckwinkel-Arme).

**(2) NEU `godot/scripts/ui_theme_builder.gd` (138 Z. < 450) — wiederverwendbarer Theme-Builder.** Cached Singleton-`Theme` (`build()`): Label-/Button-Schrift + `font_color`/`font_disabled_color` aus Tokens; Button-Zustände normal/hover/pressed/disabled/focus als `StyleBoxFlat` (`button_style()`); Zeilen-Zustände normal/hover/selected (`row_style()`: normal = nur Trennlinie, hover = Hover-Ton + helle Linie, selected = Auswahl-Fläche + 2-px-Akzentleiste); `panel_style()`/`popup_style()` + `style_popup(popup)` (Godot-4-Gotcha: Popups erben das Control-Theme NICHT ⇒ explizite Overrides). Alle Styleboxen einmalig erzeugt und geteilt.

**(3) 9-Slice-Prüfung des Referenz-Bildes (Entscheidung: PROZEDURAL, kein Asset-Slice).** Das Webp ist **nicht** als NinePatch-Textur tauglich: Titeltext („OVERVIEW"), Pin/Min/Close-Icons und das Zeilenraster sind INS Bild eingebrannt; ein Mittelzonen-Stretch verzerrt diese Bereiche (Prompt-Auflage: „verzerrte Ecken oder einfaches Strecken des ganzen Bildes sind nicht akzeptabel"). Der Rahmen wird deshalb im Builder **prozedural im Referenz-Look** neu aufgebaut — 6 Layer: (1) weicher Aussenglow (10 px), (2) Body-Panel `BG_CONTENT` + 2-px-Außenkante, (3) 6-px-Bevel-Sheen, (4) 1-px-Innenkante (Referenz y=103/104), (5) Eck-Akzente (45-Grad-Fase-Highlight + Eckwinkel-Äste, per `_draw` auf einem IGNORE-Layer), (6) festes 44-px-Titelband (`BG_TITLE`, Label `TEXT_TITLE`). Das Webp bleibt die visuelle Referenzdatei.

**(4) `overview_frame_builder.gd` (70 → 153 Z.)** — Neubau nach (3); Signature `build(panel_box) -> Control` unverändert (Chrome/Panel unverändert aufrufbar); Titelband-Höhe bleibt `TOKENS.BAND_H = 44` (= `CHROME.PROCEDURAL_BAND_H`, Chrome-Selbsttest-Check „Prozedural-Strip 44 px fest" grün).

**(5) `overview_row_list.gd` (427 Z. < 450) — Zeilen-Zustände + Popup.** `style_selected()` nutzt jetzt Token-Styleboxen statt `modulate`-Tint; NEU visueller Zeilen-Hover (`_on_row_visual_hover` über `mouse_entered/exited`, getrennt von der Re-Sort-Pause `_on_row_hover` — Anycall-Logik unangetastet); `_restyle_rows()` setzt selected > hover > normal; das Kontextmenue bekommt `UI_THEME_SCRIPT.style_popup()`.

**(6) `overview_panel.gd` (+5 Z. netto)** — `content.theme = UI_THEME_SCRIPT.build()` (Tabs/Kopfzeile/Schnellaktionen erben die Button-Zustände; die 5 Schnellaktions-Buttons behalten ihre `tooltip_style.gd`-Overrides wie gehabt), Content-Ränder aus Tokens. **Zeilen-Count: 578** — Altlast (HEAD war bereits 573 nach den Warp-Exit-Tasks; 450er-Notiz in 6.6f ist veraltet); Aufsplittung bleibt eigener Refactoring-Prompt (Prompt-Größenlimit).

**Gates (4-Takt):** 302/302 Rust-Tests, `fmt --check`/`check`/`clippy --all-targets` 0 Warnungen (keine Rust-Änderung; `cargo build` clean, Doctor „ERGEBNIS: GDExtension-Konfiguration ok" — `.so` aktuell, Hinweis `target/release` stale = informativ), Headless-Gate 0 `ERROR:`/0 `SCRIPT ERROR`, `[OVERVIEW-SELFTEST] Fehler: 0`, `[OVERVIEW-CHROME-SELFTEST] Fehler: 0` (Szenario 6 wie gehabt übersprungen — SVG-Asset seit 6.6g verworfen), `[RMB-SELFTEST] Fehler: 0` (alle 12 PASS — Kontextmenue-Aktionen unverändert). Wire byte-identisch (`PROTOCOL_ID` bleibt 9). Line-Count-Budget: `ui_tokens.gd` 119, `ui_theme_builder.gd` 138, `overview_frame_builder.gd` 153, `overview_row_list.gd` 427 < 450.

**Offen (manuell):** Fenster-Lauf-Abnahme — (1) Overview-Rahmen gegen `overview_frame.webp` (Glow/Kanten/Eck-Fasen/Titelband-Dunkelheit), (2) Zeilen-Hover + Auswahl-Look (Akzentleiste), (3) Kontextmenue-Dunkeloptik, (4) Buttons in allen Zuständen (Tabs deaktiviert? — Filter-Tabs sind toggle, Schnellaktionen disabled). Weitere Schritte der UI-Design-Grundlage (andere Fenster, F1-Menü, Adminoberfläche) folgen in separaten Prompts — hier bewusst NICHT angefasst (Task-Scope).

## v0.1.6.75 — 01.01.2027 (Warp-Exit aus Server-Telemetrie statt Wanduhr: PURE Exit-State-Machine `warp_exit_state_machine.gd` — Phasen-Bestätigung `dropout`/`done` + Tempo-Schwelle 100 m/s mit Einwege-Latch `was_fast` + konfigurierbare 0,35-s-Verzögerung · `warp_fx.external_timing` macht `streak_progress` zur einzigen t_frac-Autorität · Exit-Preview (Env `RAGESPACE_WARP_EXIT_PREVIEW`) + Exit-Selftest (13 Gruppen, Env `RAGESPACE_WARP_EXIT_SELFTEST`); client-only, Wire byte-identisch — erledigt den 6.74-Offen-Punkt „§13 serverseitige Zeit-Kopplung")

✅ **Abgeschlossen am 01.01.2027** — Nutzer-Prompt `cline_prompt_v0.1.6.75_warp_exit_telemetry.txt` (archiviert: `docs/prompts/archive/`): Follow-up zur 6.74-Ursachen-Doku (c) — der visuelle Exit-Blitz lief seit 6.71.1 auf eine starre Wanduhr-Zeit (`t_frac` = elapsed/gemessene Dauer, Matrix-Fenster 0,75–0,825); bei distanzabhängig langer Warpdauer landete er weit nach dem echten Dropout. Nutzer-Ziel: der visuelle Warp-Exit feuert NUR, wenn echte Server-Telemetrie den Abfall von Warp-Tempo auf Sub-Warp bestätigt (plus kurz konfigurierbare Verzögerung); Tunnel bleibt während des Warps bestehen, GENAU EIN Exit-Blitz am tatsächlichen Dropout, danach volles Reset. Fix client-only (keine Server-/Protokoll-/Wire-Änderung; `crates/` unangetastet ⇒ `.so` unverändert/aktuell):

**(1) NEU `godot/scripts/warp_exit_state_machine.gd` (284 Z. < 450) — PURE Exit-State-Machine.** `extends RefCounted` (kein `class_name`, keine Knoten, KEINE Wanduhr — alle Zeiten als `now_s`-Parameter gereicht ⇒ deterministisch headless-testbar). Zustandskette idle → buildup → cruise → cooldown → fadeout → done (aborted bei Stale-Timeout). **Bestätigung DUAL:** (a) Primär-Pfad Phasen `dropout`/`done` (Server-Autorität — der Server sendet bei jedem Phasenwechsel sofort Telemetrie, ~5 Hz dazwischen); (b) Robustanz-Pfad Tempo `speed_mps <= EXIT_THRESHOLD_MPS` (100,0 — spiegelt `ragespace_shared::warp::MAX_WARP_DROPOUT_MPS`; verifiziert in `warp.rs`: `v_dropout_mps = (max_subwarp_speed_mps·0,5).min(100)` = exakt 100 m/s beim Default-Fregattenprofil ⇒ das Tempo fällt nie UNTER die Schwelle, es erreicht sie erst am Plan-Ende) mit **Einwege-Latch** `was_fast` (bei Warp-Beginn ist das Tempo erst ~0 — ohne Latch wurde der Exit sofort falsch bestätigt; der Latch lost sich bewusst nie, zusammen mit dem Cooldown-Commitment ⇒ EINWEG: Jitter um die Schwelle und späte Pakete pfeifen einen bestätigten Exit nicht zurück). **Konfigurierbare Verzögerung:** `EXIT_DELAY_S = 0,35` (Bestätigung → Exit-Start; einziger Ort der Definition, im Preview als Rest-Verzögerung angezeigt). **Zeitbasis aus `warp_visual_weights.gd` ABGELEITET (keine zweite Timeline — §8-Vertrag):** `CRUISE_T = FLASH1_FADE_END` (0,28: Blitz 1 voll abgeklungen) und `FADE_GATE_T = FLASH2_ATTACK_START` (0,735: Blitz 2 startet gerade erst, Gewicht exakt 0) — alle sieben Layer-Gewichte + `warp_fx_hull()` sind bei beiden Werten IDENTISCH ⇒ der Sprung zu Exit-Beginn ist visuell nahtlos. Rammen: Buildup 2,0 s (Rampe t_frac 0 → CRUISE_T; Blitz 1 bei t_frac 0,175 ⇒ 1,25 s — das 6.71.1-Abnahmekriterium „Anstieg→Blitz in den ersten ~2 s" bleibt erfüllt), Cruise-Halt (kein Drift ins Blitz-2-Fenster — der Exit kommt ausschließlich von `feed()`), Fadeout = Blend 0,15 s (bei abgeleiteten Gates visuell ein No-op) + Sequenz 1,4 s t_frac 0,735 → 1,0 (Blitz-2-Fenster 0,735–0,90 bekommt ~0,87 s; Referenzvideo ~0,76 s). Stale-Timeout 3,0 s NUR für nicht bestätigte aktive Zustände (`CancelWarpCommand` sendet keine End-Telemetrie — Präzedenz `warp_hud.gd` `IDLE_TIMEOUT_S`); bestätigte Exits (cooldown/fadeout) laufen zu Ende. `consume_stop()` = Einmal-Vertrag für die Glue (`stop_effect()` genau einmal nach Exit-Sequenz ODER Stale-Abbruch); `reset()` für den Disconnect-Pfad.

**(2) `warp_fx.gd` (443 → 450 Z. = exakt am Limit) — NEU `external_timing`.** Bool-Flag deaktiviert die 6.71.1-Wanduhr in `_process()` (die `t_frac`-Berechnung aus `_warp_start_ms`/`_total_warp_s` wird übersprungen) — `streak_progress` wird zur einzigen t_frac-Autorität. `warp_fx_hull()` bleibt die single FX-Intensitäts-Autorität (unverändert).

**(3) `main.gd`-Verdrahtung (Glue-only, 1218 → 1258 Z.).** `_ready`: `warp_exit_sm = WARP_EXIT_SM_SCRIPT.new()` + `warp_fx.external_timing = true`; `_on_warp_telemetry` speist die SM (`feed(phase, speed_mps, Time.get_ticks_msec()·0,001)`) statt der direkten FX-Schaltung („jede aktive Phase ⇒ start_effect" entfällt); `_process` → NEU `_warp_exit_tick()` (SM pro Frame takten — `feed()` trifft nur ~5 Hz + sofort bei Phasenwechseln, die Rampen brauchen Frame-Genauigkeit für weiche Blitze; `is_active()` ⇒ `start_effect()` + `streak_progress = t_frac()`; `consume_stop()` ⇒ `stop_effect()` + `streak_progress = 0`); Disconnect-Pfad (`_clear_ships`) → `reset()`. `progress` bleibt HUD-Datenquelle.

**(4) NEU `godot/scripts/warp_exit_preview.gd` (193 Z. < 450) — Exit-Preview.** Env-Gate `RAGESPACE_WARP_EXIT_PREVIEW=1` (Hook in `_ready`, Node-zuerst-Regel): interaktive Abnahme der Exit-Logik OHNE echten Warp — 4 simulierte Szenarien gegen DIESELBE State-Machine (Tasten 1–4, R = Neustart): (1) volle Fahrt bis done — GENAU EIN Exit; (2) Telemetrie-Lücke + Direkt-Dropout (`was_fast` wird nie gesetzt — der Phasen-Pfad überbrückt); (3) Jitter um die Schwelle + 0,3-s-Lücke — KEIN falscher Exit; (4) Abbruch (Telemetrie stoppt nach dem Cruise ⇒ Stale-Timeout). Sim-Warp-Tempo 3 AU/s; rendert keine eigene FX-Geometrie (kein `setup(camera)`) — Status-Label mit Zustandsname + Rest-Verzögerung; die Szenario-Funktion ist PURE (der Selbsttest speist sie ohne UI/Knoten).

**(5) NEU `godot/scripts/warp_exit_selftest.gd` (449 Z. < 450) — Exit-Selftest.** Env-Gate `RAGESPACE_WARP_EXIT_SELFTEST=1` (Hook `_ready`, `new()` → `run()` — kein `add_child` nötig (RefCounted); der Preload-Zirkel-Grund von `warp_hud_selftest` entfällt — SM/Weights/FX/Preview werden direkt geladen). **13 Prüf-Gruppen:** (1) Frischzustand, idle/''-Feeds starten nichts; (2) Buildup-Rampe; (3) Cruise-Halt; (4) Tempo-Bestätigung; (5) GENAU-EIN-Exit; (6) nahtlose Gates (Identität der Gewichte bei 0,28/0,735); (7) Stale-Timeout; (8) zweiter Warp (Takeover aus laufendem Exit); (9) Takeover aus dem Fadeout; (10) Reset (auch mitten im abgeschlossenen Exit); (11) externe Zeitbasis via `warp_fx` (die Wanduhr wird unter `external_timing` ignoriert); (12) Preview-Sim (alle 4 Szenarien durch dieselbe pure Funktion); (13) Determinismus (State-Trajektorie reproduzierbar). **Lernstelle f64:** dokumentierte Tick-Marge `T_EPS = 0,001` — Rand-Ticks landen in f64 haarscharf VOR der Schwelle (z. B. `(2,4+0,35+0,15)−2,75 ≠ 0,15` exakt; `7,2+0,35−7,2 = 0,34999999999999964 < 0,35`), was Blend-/Sequenz-Completion nie auslösen ließ (12 Fehler → 0 nach dem Fix); Produktion bekommt Wanduhr-Frame-Ticks, dort sind Randfälle egal.

**Gates (4-Takt):** 302/302 Rust-Tests, `fmt --check`/`check`/`clippy --all-targets` 0 Warnungen (keine Rust-Änderung — `crates/` unangetastet; `cargo build` clean, Doctor „ERGEBNIS: GDExtension-Konfiguration ok", Hinweis `target/release/libragespace_client.so` stale = informativ), Headless-Gate 0 `ERROR:`/0 `SCRIPT ERROR`, `[WARP-EXIT-SELFTEST] Fehler: 0` (alle 13 Gruppen), Preview-Headless-Lauf sauber. Wire byte-identisch (`PROTOCOL_ID` bleibt 9). Line-Count-Budget: `warp_exit_state_machine.gd` 284, `warp_exit_preview.gd` 193, `warp_exit_selftest.gd` 449 < 450; `warp_fx.gd` 450 = exakt am Limit (+7 Z. `external_timing` — Aufsplittung als eigener Refactoring-Prompt vorgemerkt); `main.gd` 1258 (Altlast-Glue, +40 Z.).

**Offen (manuell):** Fenster-Lauf-Abnahme — (1) Timed-Warp: Tunnel bleibt während der ganzen Warpdauer bestehen, GENAU EIN Exit-Blitz ~0,35 s nach dem echten Dropout (HUD-Phase `dropout`/`done` bzw. Tempo ≤ 100 m/s), danach komplettes Reset ohne Rest-Layer; (2) Anstieg→Blitz 1 in den ersten ~2 s (Buildup-Rampe); (3) `Ctrl+Space` im Cruise: kein Exit-Blitz, Effekt stoppt ~3 s nach dem letzten Telemetrie-Paket (Stale-Timeout); (4) Sofort-Warp erneut: frischer Buildup ohne Zustandsmüll aus dem alten Lauf; (5) `RAGESPACE_WARP_EXIT_PREVIEW=1`: Szenarien 1–4 verhalten sich wie dokumentiert (Rest-Verzögerung im Label sichtbar). — Zusätzlich bleiben die 6.74-Offen-Punkte (1) visuelle Layer-Abnahme und (3) 60 FPS @ nativem 4K offen (scope-getrennt).

## v0.1.6.74 — 31.12.2026 (Cinematic Warp – Visual-Korrektur & Depth-Reconstruction: Barcode-freie perspektivische Streak-Partikel (Layer C, NEU-Algorithmus) · 3-Parallax-Ebenen-Plasma + lokal begrenzte Ridged-Filamente statt Voronoi-Netz (Layer A/B, 3D-Röhre) · PRE-MULTIPLIZIERTES Einzel-Energie-Blending · NEU interaktives Debug-Preview-Harness `warp_debug_preview.gd` (Env-Gate `RAGESPACE_WARP_DEBUG=1`: 7 Layer-Isolationsmodi, Seed/Scrub/Step, 12 Live-Parameter); client-only, Wire byte-identisch — TECHNISCH abgeschlossen, VISUELLE ABNAHME OFFEN)

✅ **Abgeschlossen (technisch) am 31.12.2026** — Nutzer-Prompt `cline_prompt_v0.1.6.74_visual_correction.txt` (archiviert: `docs/prompts/archive/`): 6.73 war technisch grün, aber die manuelle visuelle Abnahme war NICHT bestanden — SOLL `warptunnel.mp4` vs. IST `Bildschirmaufnahme_20261231_124542.webm`. Fixen client-only (keine Server-/Protokoll-/Wire-/HUD-/Audio-Änderung; `crates/` unangetastet ⇒ `.so` unverändert/aktuell):

**(1) `warp_streak.gdshader` (239 → 218 Z.) — Streak-System vollständig korrigiert (§2/§4).** Root-Cause des Barcode-/Kamm-Musters (IST ~12 s): der 6.71/72-Hash teilte den Umfang in `floor((angle/TAU)*segments)` diskrete Winkel-ZELLEN und hashte PRO ZELLE ⇒ regelmäßige Strich-Periodik. Der Neubau entfernt die Winkelperiodik STRUKTURELL: 48 perspektivische Lichtpartikel mit EINZARTIGER Hash-Winkel-Position (kein Gitter), unabhängige Tiefe (`DEPTH_SPAN` 6,0)/Geschwindigkeit/Temperatur und kontinuierliche Bewegungsbahnen via `z = mod(...)` (KEINE Neuverteilung pro Frame); Depth-Fade an beiden Enden ⇒ der mod()-Wrap ist unsichtbar (keine periodischen Unterbrechungen). Perspektivische Projektion `PROJ/(z+Z_NEAR)`: nah = lang + schnell + heiß, fern = kurz + kühl; Schweif = radiales Segment (Schweif-ende..Kopf + runde Kopfkugel) mit Punkt-zu-Strecke-Distanz + Gauß-Kern/Halo ⇒ von Haus aus pixel-antialiased (analytisches AA — `fwidth` ist auf CanvasItem unzuverlässig); Temperatur-Farbe: heiß = cyan-weißer HDR-Kern (`C_CORE*1,8*hdr_emission`), kühl = violettes Schweif-Ende. Layer D Portal (offener Wirbel, Zentrum frei) + Layer E Blitze (weiß-cyan Eintritt / weiß-violett Austritt) + `alpha_cap`/`cap_eff`-Freigabe (6.71.1-Design) unverändert. NEU Debug-Uniforms `streak_count`/`streak_length`/`streak_speed`/`hdr_emission`/`debug_seed`/`debug_time` (Defaults = exakt Spiel-Verhalten; der reguläre Pfad schreibt sie NIE).

**(2) `warp_tunnel.gdshader` (310 → 215 Z.) — Plasma-Grundstruktur neu aufgebaut (§3/§5/§6A) + Filamente korrigiert (§7).** Root-Cause der flachen „transparenten Folien" (IST 6–8 s): das 6.73 einstufige Domain-Warp-FBM mit harten Smoothstep-Schwellen ⇒ konturlinienartige Flächen. Der Neubau: DREI PARALLAX-Ebenen mit unabhängigen Dichtefeldern + differenziellen axialen Ström-Tempi (4/7/11; Gewichte 0,50/0,32/0,18 ⇒ echte räumliche Tiefe) + weiche großräumige Lücken-Maske (dunkle Zwischenräume ⇒ Volumen-Wolken-Optik statt Folie) + gegenläufiger Doppel-Twist + Domain-Warp. Filamente: das 6.73-Voronoi-F2−F1-Netz geschlossener Konturen ENTFÄLLT → Ridged-Noise NUR lokal (axial gestaucht `q*vec2(2,0.42)`, `pow(ridge,6)+0,5·pow(ridge2,8)`), weiche lokale Maske (nur in einzelnen Wolken-Schleiern — kein flächendeckendes Netz) + HDR-Energie-Knoten an den hellsten Verästelungen. Blending (§4/§10): Plasma + Filamente werden VOR dem Cap zu EINER Energie kombiniert (keine unkontrollierte mehrfache additiv Überlagerung) + PRE-MULTIPLIZIERTER Output (`ALBEDO = col*a`, `ALPHA = 1,0`) ⇒ treiberunabhängig identisch für `src*srcAlpha+dst` UND `src+dst`; `alpha_cap` deckelt das Cruise-Alpha (Sonnensystem durchscheint), der Combined-Blitz gibt `cap_eff` auf 1,0 frei; 6.72-Falloff (fernes Ende = Sonnensystem-Fenster) + CIRC_PERIOD-8-Nahtlosigkeit erhalten. NEU Debug-Uniforms `plasma_density`/`plasma_flow`/`plasma_turbulence`/`filament_density`/`filament_brightness`/`hdr_emission`/`debug_seed`/`debug_time`.

**(3) NEU `godot/scripts/warp_debug_preview.gd` (438 Z. < 450) — Debug-/Vorschaufunktion (§15).** Env-Gate `RAGESPACE_WARP_DEBUG=1` (main.gd bleibt Glue-only: Preload-Konstante + `add_child` VOR `setup()` — Node-zuerst-Regel). Nutzt DIESELBE Spiel-Assets: `warp_tunnel.gd`-Builder (+ NEU `set_debug_uniforms()`, 100 → 121 Z.), DENSELBE `warp_streak.gdshader`, DIESELBE `warp_visual_weights.all_weights()`-Matrix (KEINE zweite Timeline, keine Shader-Kopien), `warp_fx`-Konstanten/Hüllkurve; schreibt NIE `controls_config.gd`, null Spiellogik-Auswirkung. UI: 7 Layer-Isolationsmodi (Keys 1–7: Plasma/Filamente/Streaks/Portal/Entry-Flash/Exit-Flash/Combined), Play/Pause (P), Einzelframe-Step bei 60 FPS (.), Neustart (R), Cruise-Loop 0,175..0,75 (L), Qualität Cinematic/Performance (C), Zeit-Scrub-Slider, deterministischer Seed (Spinbox ⇒ reproduzierbare Vergleichsbilder), 12 Live-Parameter-Slider (inkl. `flash_gain` — §12-Lichtempfindlichkeits-Option im Preview), Status-Label + FPS-Print alle 2 s.

**(4) Selftest NEU Check (23)** (`warp_hud_selftest.gd` 436 Z. < 450): Wegwerf-Preview-Instanz headless — Röhre + Streak-Material nach `setup()` gebaut; Isolations-Modus setzt genau EIN Layer-Gewicht auf 1; `flash_gain=0` dämpft ALLE Blitz-Gewichte; `set_debug_uniforms` schreibt Tuning-Uniforms; Combined-Modus speist `all_weights` (streak ≈ 1 bei t 0,5); Instanz + Kamera `free()` ⇒ keine RID-Lecks.

**Ursachen-Doku (§18):** (a) Barcode/Kamm = diskrete Winkel-Zellen im 6.71/72-Streak-Hash; (b) flache Plasmaflächen = einstufiges FBM + harte Schwellen (6.73); (c) vorzeitiger visueller Austritt (§13: Tunnel weg bei ~14 s, Decelerating bis ~26 s) = die 6.71.1-Option-A-Zeitbasis autorisiert beim ERSTEN Warp die Schätzung `DEFAULT_TOTAL_WARP_S = 10.0` als alleinige `t_frac`-Quelle (gemessene Dauer wirkt erst ab dem zweiten Warp) — 6.74 hat die Zeitsteuerung BEWUSST NICHT umgestellt (Scope: visuelle Korrekturen + Harness); die Kopplung an serverseitige Warp-Zustände (`warp_runtime`-Phasen/Telemetrie statt Wand-Uhr) ist als Follow-up-Artefekt vorgemerkt (§13 erlaubt den Architekturvorschlag; erledigt in v0.1.6.75). Das ungetrackte 6.73-Experiment `warp_server_timeline.gd` wurde ohne Integration entfernt (verifiziert: keine Referenzen mehr).

**Gates (4-Takt):** 302/302 Rust-Tests (erster Lauf environmental — ein verwaister `ragespace_server` hielt UDP 5000; gekillt, Re-Run grün; Präzedenz 6.66/6.67/6.68), `fmt --check`/`check`/`clippy --all-targets` 0 Warnungen, `check_gdextension.sh` „ERGEBNIS: ok" (keine Rust-Änderung ⇒ `.so` unverändert/aktuell), Headless-Gate 0 ERROR/0 SHADER/0 WARNING, `[WARP-SELFTEST] Fehler: 0` inkl. Check (23), `RAGESPACE_WARP_DEBUG=1`-Headless-Lauf ([WARP-PREVIEW] FPS-Print), Fenster-Lauf 30 s @ 1920×1080: steady 60 FPS über t 0,2→1,0, Log sauber. Wire byte-identisch (`PROTOCOL_ID` bleibt 9). Line-Count-Budget: `warp_debug_preview.gd` 438 < 450, `warp_hud_selftest.gd` 436 < 450, `warp_fx.gd` 443 (6.73, unverändert), `controls_config.gd` 482 ≤ 500 (dokumentierte Exception), `main.gd` 1218 (Altlast-Glue, +10 Z.).

**Offen:** (1) VISUELLE Abnahme gemäß §17/§19 (Prompt-Fallback: technisch abgeschlossen, Sichtprüfung OFFEN) — pro Layer (Keys 1–7) + Seed-reproduzierbare Frames gegen `warptunnel.mp4`; das Harness `RAGESPACE_WARP_DEBUG=1` ist genau dafür gebaut. (2) §13 serverseitige Zeit-Kopplung (Follow-up-Prompt) — **erledigt in v0.1.6.75** (telemetrie-gesteuerter Warp-Exit). (3) 60 FPS @ nativem 4K (§16) — in dieser Umgebung nicht GPU-messbar, bewusst NICHT als gemeldet.

## v0.1.6.73 — 31.12.2026 (Cinematic 4K Procedural Warp Tunnel: Deep-Plasma-Feld + Voronoi-Energie-Filamente (Layer A/B, 3D-Röhre) · 4 unabhängige Streak-Ebenen + offener Energie-Wirbel + zwei radiale HDR-Blitze mit Shockwave (Layer C/D/E, Screen-Layer) · PURE Section-8-Gewichtsmatrix `warp_visual_weights.gd` auf gemeinsamer `t_frac`-Zeitbasis · `warp_fx_4k_sharp` = Qualitätsstufe (Oktaven 5/2, Streak-Ebenen 4/2); client-only, Wire byte-identisch)

✅ **Abgeschlossen am 31.12.2026** — Nutzer-Prompt `cline_prompt_v0.1.6.73_cinematic_plasma.txt` umgesetzt (Referenz: `warptunnel.mp4` 720×1280/24 FPS/10,125 s — NUR Parameter-Referenz, KEIN Video-/Textur-Embed): Der Warp-Tunnel wird vom texturierten Cyan-Indigo-Zylinder zum lebendigen, turbulenteren, elektrisch aufgeladenen Plasmatunnel mit HDR-Energieblitzen. Fixen client-only (keine Server-, Protokoll-, Wire-, HUD- oder Audio-Änderung): **(1)** `warp_tunnel.gdshader` (189 → 310 Z.): Layer A Deep-Plasma — mehrskaliges FBM bis 5 Oktaven, DOPPELTE Domain-Warpung (zwei unterschiedlich animierte Verzerrungsebenen), Value-/Gradient- + Ridged-Noise-Kombination, große weiche Wolken + mittlere Wirbel + feine Verästelungen, dunkle Zwischenräume STRUKTURELL (Wolken-Maske), axiale Strömung + gegenläufige Rotation, nahtlose CIRC_PERIOD-8-Umfangsperiodik erhalten; Layer B elektrisch verzweigte Filamente — domain-warped Voronoi-Edge-Noise (F2−F1) + Ridged-FBM-Web, Multi-Skalen-Masken, analytisches AA via `fwidth()` ⇒ auflösungsunabhängig 4K-scharf, weiß-cyan HOT_CORE-Kern `vec3(0.85,0.95,1.0)` + blau/violette Rim-Maske, kontinuierliches Pulsieren OHNE Frame-to-Frame-Flackern; HDR-Peaks via `flash_intensity` (HOT_CORE weit über dem Glow-Threshold ⇒ ACES-Bloom ohne WorldEnvironment-Änderung); NEU Uniforms `plasma_intensity`/`filament_intensity`/`flash_intensity` (Default 0.0), `alpha_cap` 0.35 + `cap_eff = mix(alpha_cap, 1.0, flash_intensity)` (Blitz-Peaks undeckelt — 6.71.1-Design), `octaves` (hint_range 1–5, Default 5, Quality-Branch ab `octaves >= 4.5`). **(2)** `warp_streak.gdshader` (→ 239 Z.): Layer C 4 UNABHÄNGIGE Streak-Lanes (je eigene Geschwindigkeit/Länge/Breite/Helligkeit/Tiefe/Winkel/Lebensdauer; Performance-Modus = 2 von 4 via `sharp_4k`), perspektivische Beschleunigung von der Tiefe nach außen; Layer D offener Energie-Wirbel im Fluchtpunkt (konzentrische unregelmäßig verzerrte Ringe, gegenläufige Rotation, radial wachsender Eintritt, Exit-Echo — KEINE geschlossene Scheibe in der Cruise, Zentrum bleibt Sonnensystem-Fenster); Layer E zwei radiale HDR-Blitze (Kern ≤ 0.38 Radien + Shockwave-Wellenring an der Kante, nie uniform-weiß: weiß-cyan Peak ~0.19 / weiß-violett Peak ~0.79); `warp_phase` = geteilte `t_frac` treibt die Wellen-Progression; NEU Uniforms `portal_intensity`/`streak_intensity`/`flash1_intensity`/`flash2_intensity`/`warp_phase`. **(3)** NEU `warp_visual_weights.gd` (169 Z.): PURE Section-8-Gewichtsmatrix (Portal/Plasma/Filamente/Streaks/Flash1/Flash2 + `all_weights()`, Keys = Uniform-Namen) auf GEMEINSAMER `t_frac`-Zeitbasis — keine voneinander unabhängigen Effekt-Timer (§8); `warp_fx_hull()` bleibt die zentrale Autorität für die Effektintensität; Filamente behalten Rest-Leben ~0.15 bis ~0.97 (Referenz-Frame 8.8 s). **(4)** `warp_fx.gd` (414 → 443 Z. < 450): `_process()` speist `all_weights(t_frac)` pro Frame in BEIDE Shader (Röhre via `set_hull(..., weights)`, Screen-Layer via `STREAK_WEIGHT_KEYS` + `warp_phase`); `warp_fx_enabled` AUS deaktiviert ALLE neuen Layer (getestet). **(5)** `warp_tunnel.gd` (100 → 108 Z.): `set_hull()`-Weights-Dict mit Defaults 0.0 (Rückwärtsverträglichkeit). §7: `warp_fx_4k_sharp` = Qualitätsstufe — cinematic (5 Oktaven, volle Filament-/Domain-Warp-Details, 4 Lanes) vs. performance (2 Oktaven, reduzierte Warp-Komplexität, 2 von 4 Lanes; identische Farbe/Animation/Zeitsequenz). §9-Transparenz: die SUMME aller Layer wird VOR dem Cap über ein einziges `min()` gedeckelt (nicht pro Layer); Sichtkegel (Schiff + Sonnensystem) bleibt über die Band-Maske `smoothstep(0.22, 0.55, radius)` frei; 3D-Röhre behält `depth_draw_never` bei AKTIVEM Depth-Test (Schiff wird nicht additiv überwaschen). `controls_config.gd` 482 Z. (dokumentierte Altlast-Exception, hier nur Kommentar). Selftest NEU Checks (14)–(22) (Uniform-Textchecks beider Shader, Gewichtsmatrix-Monotonie/-fenster, Blitz-Peaks INSIDE der Matrix-Fenster, alpha_cap-Cruise, Qualitätswechsel live, `warp_fx_enabled` deaktiviert alle Layer, Reset nach Warp-Ende: Streaks+Wirbel+Filamente verborgen, Plasma-/Filament-/Flash-Intensitäten exakt 0.0); `_total_warp_s = 10.0` gepinnt ⇒ deterministisches `t_frac = 0.5`. **Gates:** 302/302 Tests, `cargo fmt`/`check`/`clippy` 0 Warnungen, `check_gdextension.sh` „ERGEBNIS: ok" (Debug-`.so` aktuell, `gdext_rust_init` exportiert), Warp-Selftest Fehler: 0, Headless-Gate 0 ERROR / 0 SCRIPT ERROR (Snapshot #30, `msaa_3d=2`), Wire byte-identisch (`PROTOCOL_ID` bleibt 9, keine Logik in `main.gd`, kein `class_name`, keine externe Shader-Bibliothek).

**Offen (manuell):** (1) Visuelle Abnahme (§12): Energie-Wirbel organisch VOR dem Schiff (nicht dahinter/überlagert), Flash 1 Farbe/Dynamik vs. Videovorlage, turbulente Plasma-Wolken, verzweigte räumliche Filamente (nicht flaches Rauschen), Streaks mit variabler Geschwindigkeit/Tiefe, nicht starr/rotierend/zylinderhaft, Schiff sichtbar + scharf, Sonnensystem durch das Zentrum scheinen, Flash 2 führt zum Ausstieg, weiches vollständiges Verschwinden; 4K (3840×2160): keine Mosaik-/Pixelraster/Tunnel-Naht, 1920×1080 gleiche Komposition, Resize ohne Verzerrung, Qualitäts-Optionen live ohne Neustart, Serien-Warps ohne Ressourcen-Lecks/Rest-Layer. (2) 60 FPS @ nativem 4K (§7): offen — in dieser Umgebung nicht GPU-messbar (headless), bewusst NICHT als gemeldet. (3) Shader-Kompilierung auf echter Grafik-Renderer (§13): Headless-Erfolg beweist sie nicht.

## v0.1.6.72 — 31.12.2026 (EVE-Warp-Tunnel: NEU 3D-Cylinder-Röhre (96/64, ohne Caps) mit Domain-Warping-FBM-Shader — EVE-Cyan-Indigo-HDR + doppelter Alpha-Falloff — als MISCHUNG zum bestehenden Screen-Space-Streak-Layer; `warp_fx_4k_sharp` = Oktaven-Schalter (4/2); 6.71.1-Zeit-Hülle unverändert; client-only, Wire byte-identisch)

**Status: ✅ Abgeschlossen (3D-Warp-Tunnel; client-only, Wire byte-identisch, `PROTOCOL_ID` bleibt 9; alle Gates grün: 302/302 Tests, fmt/check/clippy 0 Warnungen, Doctor „ERGEBNIS: ok", Headless-Gate 0 ERROR, Warp-Selftest 0 Fehler inkl. neuem Check (13))** — Nutzer-Entwurf (Prompt `eve_tunnel`, 31.12.): der Warp soll wie in EVE echte 3D-Tunnelwände zeigen statt nur Screen-Space-Streaks. **(1) NEU `godot/shaders/warp_tunnel.gdshader` (189 Z.):** Spatial-Shader (`unshaded, blend_add, depth_draw_never, cull_front`) — selbstgeschriebenes Value-Noise mit x-Periodik + Domain-Warping-FBM mit LAUFOktavenzahl (KEIN externer Code — Lizenz), gegenläufiger Doppel-Twist, axiale Strömung `v*12 - T*7` (ein Merkmal durchläuft die 200-m-Röhre in ~1,7 s), 768-Zellen-nahtlose Längen-Filamente mit `fwidth`-Breite (⇒ auflösungsunabhängig „4K-scharf"), EVE-Cyan-Indigo-Farbrampe (Indigo-Tal `vec3(0.01,0.04,0.12)` → Elektrisch-Blau `vec3(0.06,0.48,0.98)` → Cyan `vec3(0.28,0.92,1.0)`) mit HDR-Spitzen `vec3(2.3,2.7,3.1)` — WEIT über dem Glow-Threshold (1.0) ⇒ echter Bloom-Lichthof ohne Änderung an `space_environment.gd` (Tonemapping bleibt dem eigenen Prompt vorbehalten). Nahtlosigkeit: ganzzahlige `CIRC_PERIOD` 8 + pro-Oktave verdoppelte modulo-gewrappte Periode. Transparenz-Pflicht (6.71): `alpha_cap` deckelt das Cruise-Alpha (Sonnensystem durchscheint), Blitz-Peaks dürfen darüber (`cap_eff` → 1.0); doppelter Alpha-Falloff hält den Fluchtpunkt frei (Sonnensystem-Fenster) und läuft kurz vor der Linse weich aus. Premultiplied-Output (`ALBEDO = col*alpha`, `ALPHA = 1`) ⇒ treiberagnostisch für beide `blend_add`-Varianten. **Depth-Entscheidung:** `depth_draw_never` bei AKTIVEM Depth-Test; der Prompt-Fallback `depth_test_disabled` wurde bewusst verworfen — ohne Depth-Test würde die ferne Wand (hinter dem Schiff) das Schiff additiv überwaschen. **(2) NEU `godot/scripts/warp_tunnel.gd` (100 Z. < 300):** reiner Builder/Supervisor — `CylinderMesh` mit 96 Radial-/64 Ring-Segmenten OHNE Caps (Nutzer-Vorgabe), 200 m Länge × 15 m Radius, Basis-Rotation 90° um X (lokale +Y → Kamera +Z), startet verborgen; `set_hull(intensity, alpha_cap, octaves)` pusht Uniforms + Sichtbarkeit (`HIDE_BELOW` 0.003). **(3) Integration (`warp_fx.gd` 414 Z. < 450):** die Röhre hängt als Kind der `fx_cam` (Position/Rotation folgen automatisch) und empfängt DIESELBE geglättete Hülle wie der Screen-Layer — **Mischung statt Ersatz**: der Screen-Layer bleibt als Kern-Glow/Bildzentrum erhalten, die Röhre liefert die Wände; zusammen bleibt der Fluchtpunkt frei (Sonnensystem-Fenster). **(4) Options-Wiederverwendung:** `warp_fx_4k_sharp` steuert jetzt zusätzlich die FBM-Oktaven (true: 4, false: 2 — Nutzer-Perf-Wache; Kommentar in `controls_config.gd` nachgezogen, 482 Z. < 500 dokumentierte Altlast-Exception). **(5) Look-Kopplung:** `warp_streak.gdshader` (103 Z.) rekoppelt seinen Gradient blau-weiß → Cyan-Indigo — ein Look-Domänen-Upgrade über beide Layer. **(6) Unverändert:** die 6.71.1-Zeit-Hülle (`warp_fx_hull()`, gemessene Warpdauer), `PROTOCOL_ID` 9, Wire, Server.

**Offen (manuell):** Fenster-Lauf-Abnahme (Game NEU starten) — (1) Timed-Warp: 3D-Tunnelwände (Cyan-Indigo-Filamente, gegenläufiger Twist, axiale Strömung) UM den Screen-Layer-Kern-Glow sichtbar, Fluchtpunkt frei (Sonnensystem durchscheint), Blitz-Peaks mit Bloom-Lichthof, sanfter Abgang; (2) F1: `warp_fx_4k_sharp` umschalten ⇒ FBM-Struktur deutlich feiner (4 Oktaven) bzw. gröber (2); (3) `warp_fx_enabled` AUS ⇒ keine Streaks UND keine Röhre; (4) Schiff bleibt sauber (kein additives Waschen — Depth-Test aktiv); (5) kein sichtbarer Nahtstreifen am Zylinder beim Flug/Rotation; (6) `alpha_cap` runter ⇒ Sonnensystem deutlicher sichtbar.

## v0.1.6.71.1 — 31.12.2026 (Warp-FX: Hüllenkurve ZEIT-normalisiert statt distanz-normalisiert (Option A: `warp_fx` misst die Warpdauer selbst — NEU `DEFAULT_TOTAL_WARP_S` 10.0 als Erst-Warp-Schätzung, ab zweitem Warp exakt gemessen) + Streak-Look-Fixes (`screen_tex` `filter_linear` statt `filter_linear_mipmap` => kein blockiges Mosaik; `behind`-Anteil 0.12 → 0.05 => Blau-Weiß statt Lila); client-only, Wire byte-identisch)

**Status: ✅ Abgeschlossen (Warp-FX-Timing- und Look-Fix; client-only, Wire byte-identisch, `PROTOCOL_ID` bleibt 9; alle Gates grün: 302/302 Tests, fmt/check/clippy 0 Warnungen, Doctor „ERGEBNIS: ok", Headless-Gate 0 ERROR, Warp-Selftest 0 Fehler inkl. neuem Check (12))** — Nutzer-Befund aus `warpfx.webm` (zwei Defekte nach 6.71-Abnahme): **(1) Timing — Blitz ~10 s zu spät:** Root-Cause: `main.gd` speiste `warp_fx.streak_progress` aus dem Server-Telemetrie-Feld `progress`, das **distanz-normalisiert** ist (`1 − rest_m/distance_m`, `crates/ragespace_server/src/warp_runtime/tick.rs`), während die Hüllkurve (`warp_fx_hull()`, an `warptunnel.mp4` = 10 s gemessen) **Zeit**-Anteile erwartet (0–17,5 % = erste 1,75 s bis Blitz 1). Bei langen Warps dauert die distanz-normalisierte Rampe entsprechend viel länger (im Video: Blitz 1 bei sec ~21 statt 1–1,75). **Fix (Option A, GDScript-only — kein Wire-Change):** `warp_fx.gd` misst die Warpdauer selbst: NEU `DEFAULT_TOTAL_WARP_S := 10.0` (WHY: Nutzer-Referenz-Video = 10 s; der ERSTE Warp nutzt die Schätzung, ab dem zweiten setzt `stop_effect()` die exakt gemessene Dauer ein), Member `_warp_start_ms`/`_total_warp_s`; `start_effect()` setzt die Hüllen-Clock, `stop_effect()` notiert die gemessene Dauer (Guard `!= 0` = Reset-Sentinel; ~0-ms-Messungen werden verworfen) + resetet die Clock; `_process()` berechnet `t_frac = vergangene Sekunden / Gesamtdauer` (solange der Effekt aktiv ist). `streak_progress` bleibt der Fallback-Pfad (inaktiv = 0; Selftest injiziert ihn direkt). `main.gd::_on_warp_telemetry` speist `streak_progress` NICHT mehr aus `progress` (das Feld bleibt HUD-Quelle via `feed()`). **Verhaltensänderung (dokumentiert):** die Streaks laufen ab der ersten aktiven Telemetrie inkl. `Aligning` (vorher unterdrückt) — so feuert Blitz 1 bei ~17,5 % der Warp-Dauer (Abnahmekriterium „Anstieg→Blitz in den ersten ~2 s"); der Aligning-Autopilot ist per Server-Rate ≤ 90°/s ohnehin auf ~4 s begrenzt. **(2) Look — lila Mosaik statt blau-weißer Streaks:** (a) `warp_streak.gdshader`: `screen_tex` von `filter_linear_mipmap` auf `filter_linear` — die Screen-Textur hat keine Mipmap-Kette, `filter_linear_mipmap` ließ den Treiber bei falschem LOD sampeln => blockige Mosaik-Flecken; (b) `behind`-Anteil `0.12 → 0.05` — der Screen-Inhalts-Anteil wird zusätzlich zum Alpha-Blend über den echten Hintergrund addiert; bei lila Skybox/Nebel überdeckte er das Blau-Weiß der Gradient-Streaks. (c) **`resolution`-Uniform verifiziert (Prompt-Check):** wird in `warp_fx.gd::_process` bereits änderungsgesichert pro Frame gesetzt (Guard `vp_size != _last_resolution`) — kein Code-Change nötig. **(3) Selftest:** NEU Check (12) Zeit-Hülle — `start_effect()` setzt `_warp_start_ms`, `_process()` macht den Layer bei `t_frac ≈ 0.5` sichtbar und bei abgelaufener Hülle (`t_frac > 1`) wieder verborgen, `stop_effect()` notiert die gemessene Dauer + resetet die Clock. Der Check fand dabei einen echten Bug: der initiale Guard `_warp_start_ms > 0` wies vergangen-datierte Test-Clocks (negativ bei Uptime < 11 s) fälschlich als „ungesetzt" ab — auf die dokumentierte Sentinel-Semantik „0 = inaktiv" (`!= 0`) korrigiert. **Hinweis/Trade-off:** Der erste Warp nach dem Update normiert auf die 10-s-Schätzung; bei sehr kurzen Warps (< 10 s) endet die Hülle vor Blitz 2 — ab dem zweiten Warp exakt gemessen. `warp_fx.gd` 325 → 379 Z. (< 450), `warp_hud_selftest.gd` 224 Z., `main.gd` 1205 Z. (netto kleiner).

**Offen (manuell):** Fenster-Lauf-Abnahme (Game NEU starten) — (1) Timed-Warp: Anstieg→Blitz 1 in den **ersten ~2 s** (nicht mehr bei sec ~21), Cruise mit siegbarem Sonnensystem durch die Streaks, zweiter Blitz gegen Ende, sanfter Abgang; (2) Streaks **blau-weiß** (kein lila Mosaik), auch vor lila Skybox/Nebel; (3) zweiter Warp: Hülle exakt über der gemessenen Dauer; (4) Fenster-Resize während des Warps: Tunnel bleibt kreisrund (`resolution`-Uniform).


## v0.1.6.71 — 31.12.2026 (Warp-FX: eigener „Hyperraum"-Streak-Look nach Nutzer-Referenz `warptunnel.mp4` — NEU `godot/shaders/warp_streak.gdshader` (4K-scharf, alpha_cap-Transparenz, Kern-Glow beim Blitz) + Hüllenkurven-Steuerung `warp_fx_hull()` über dem Server-`progress`-Feld statt dem Tempo + drei Live-Grafikoptionen; client-only, Wire byte-identisch)

**Status: ✅ Abgeschlossen (Warp-Tunnel-Look; client-only, Wire byte-identisch, `PROTOCOL_ID` bleibt 9; alle Gates grün)** — Nutzer-Wunsch 31.12. (nach 6.70-Abnahme, Referenzvideo `warptunnel.mp4`): der Warp soll wie im Video aussehen — Anstieg bis zum ersten Blitz, Cruise mit SEEGBAREM Sonnensystem durch die Streaks, zweiter Blitz gegen Ende, sanfter Abgang. **(1) NEU `godot/shaders/warp_streak.gdshader`:** zweilagige analytische Radial-Streaks (200+90 Winkelsegmente, pro Segment ein Hash => Variety; Dashes fließen vom Zentrum nach außen via `fract(radius*dichte - TIME*tempo)`) — REIN analytisch (keine Bitmap-Textur) => 4K-scharf/auflösungsunabhängig (bei 3840×2160 ~68 px pro Segment; `sharp_4k` steuert harte 0.10 vs. weiche 0.26 smoothstep-Fenster + `filter_linear_mipmap` an der Screen-Textur gegen Aliasing). Aspect-korrigierte Radialkoordinaten via `resolution`-Uniform (kreisrunder Tunnel auf jedem Display). Transparenz: `alpha_cap` deckelt das Strichel-Alpha (Cruise => Sonnensystem bleibt sichtbar); blau-weißer Gradient (Kern `vec3(0.85,0.92,1.0)` → Aussenkante `vec3(0.35,0.55,1.0)`) + dezenter Screen-Inhalts-Anteil; Kern-Glow (Halo ~0.11) leuchtet NUR beim Blitz-Peak. **(2) `warp_fx.gd` (259 → 325 Z. < 450):** der 6.8l-Inline-Shader-Code (`STREAK_SHADER_CODE`) entfällt — Preload der Resource-Datei (`STREAK_SHADER`, im Prompt bevorzugt: editierbar ohne Code-Touch); NEU **pure Hüllenkurve `warp_fx_hull(t_frac, t_sec, alpha_cap)`** (headless-testbar): 0–17,5 % Anstieg-Rampe (smoothstep → 1,0 = Blitz 1), 17,5–75 % Cruise (0,5 ± 10 % Flackern als Produkt zweier Sinus, RESPEKTIERT alpha_cap), 75–82,5 % Blitz-2-Spike (→ 0,9), 82,5–100 % quadratischer Abgang → 0; t_frac-Quelle = das `progress`-Feld der Server-Telemetrie (`warp_runtime/tick.rs:276` — `(1 - rest_m/distance_m).clamp(0,1)`, die einzige Dauer-Normalisierung am Wire; WHY NICHT die Prompt-Fallback-Option „feste Sekunden-Annahme": Warps laufen distanzabhängig, `progress` skaliert die Kurve auf JEDE Warpdauer). `streak_intensity` (Tempo/Referenz) → `streak_progress`; `_process` liest die drei Optionen LIVE pro Frame aus `controls_config.gd` und schreibt sie in die Shader-Uniforms (Wirkung ab dem nächsten Frame, kein Effekt-Neustart); `warp_fx_enabled` AUS verbirgt nur den Streak-Layer (FOV/Speedlines/Vignette bleiben); `stop_effect()` setzt `streak_progress` + Glättung auf 0. **(3) `main.gd` (1202 Z.):** `WARP_STREAK_REF_MPS` (3-AU/s-Referenztempo der alten Skala) ENTFALLEt; `_on_warp_telemetry` speist `streak_progress = clampf(progress, 0, 1)` (aligning => 0 wie bisher). **(4) Optionen (F1-Menü):** NEU `warp_fx_enabled` (true), `warp_fx_alpha_cap` (0.35, Slider 0,10–1,00/0,05), `warp_fx_4k_sharp` (true) in `controls_config.gd` `DEFAULT_OPTIONS` + `controls_menu.gd`-Tabelle + Locales `controls.opt.warp_fx_*` (de/en-JSON + `cockpit_locale_fallback.gd` DE/EN — Parität 4/4 wie `hud.speed_pct`). **Design-Entscheidung (Nutzer-Bindung):** die Blitz-Peaks (1,0/0,9) sind bewusst UNGEDECKELT — kurze Flash-Momente; das Cruise-Cap (Default 0,35) ist die lange sonnensystem-sichtbare Phase. **Backlog-Vermerk:** `controls_config.gd` wächst auf 479 Z. über dem 450-Z.-Regelwert — dokumentierte Altlast-Exception (Nutzer-Bindung, Präzedenz `main.gd`; ROADMAP-6.10-Notiz). **(5) Selftest `warp_hud_selftest.gd` (197 Z.):** NEU Check (10) Hüllenkurve (4 Stützzeiten des Prompts + Cap-Semantik + Flacker-Grenze ±10 % + monotone Rampe — bei `t_sec=0` deterministisch) + Check (11) FX-Layer (Existenz Layer/Rect/Material/Shader, Shader-Quelltext deklariert `alpha_cap`/`sharp_4k`, Sichtbarkeit folgt Hülle + Live-Option; Wegwerf-Instanz mit `fx.free()` — sonst RID-Lecks am Exit); veralteter `overview_panel.WARP_STREAK_REF_MPS`-Kommentar korrigiert. **Gates:** `[WARP-SELFTEST] Fehler: 0`; Headless-Gate 0 `ERROR:`; Rust-Gates fmt/check/clippy 0 Warnungen + 302/302 Tests (erster Lauf environmental: Alt-`ragespace_server` hielt UDP 5000 — gekillt, Präzedenz 6.66/6.67/6.68; keine Rust-Änderung, `.so` unverändert, Doctor „ok"); `project.godot` nach jedem Lauf geprüft (md5 + `git diff` — unverändert, `msaa_3d=2` gesetzt). Prompt-Datei → `docs/prompts/archive/`.

**Offen (manuell):** Fenster-Lauf-Abnahme (Game NEU starten) — (1) Timed-Warp: Anstieg 0→Flash in den ersten ~2 s, Cruise mit SEEGBAREM Sonnensystem durch die Streaks, zweiter Blitz gegen Ende, sanfter Abgang (Referenz: `warptunnel.mp4`); (2) F1-Menü: alle drei Optionen vorhanden, Änderung wirkt SOFORT (nächster Frame); (3) `alpha_cap` runter => Sonnensystem deutlicher sichtbar; (4) `warp_fx_enabled` AUS => klassischer 6.8l-Look ohne Streaks (FOV/Speedlines/Vignette bleiben); (5) 4K-Display/Fenster groß: Streaks gestochen scharf, keine Pixelatre.


## v0.1.6.70 — 31.12.2026 (Sprung-Sequenz: Nutzer-Video `systemsprung.ogv` ersetzt die 6.9d-Schwarzblende — Theora-Konvertierung von `systemsprung.mp4` (Godot kann kein H.264), exakt 5,000 s = Halte-Phase 1:1; VideoStreamPlayer-Overlay über schwarzem Fallback-ColorRect, Runtime-Load mit Exists-Guard statt Preload; client-only, Wire byte-identisch)

**Status: ✅ Abgeschlossen (Jump-Video ersetzt den 6.9d-Schwarzblenden-Platzhalter; client-only, Wire byte-identisch, `PROTOCOL_ID` bleibt 9; alle Gates grün)** — Nutzer-Wunsch 31.12.: „systemsprung.mp4 liegt im Projektordner — kann das als Sequenz beim SystemSprung genommen werden?" — JA. **Convertierung (PFLICHT — Godot 4s VideoStreamPlayer kann nur Theora+Vorbis, kein H.264):** `ffmpeg -i systemsprung.mp4 -t 5 -c:v libtheora -q:v 7 -b:v 3M -vf "scale=1280:-2" -c:a libvorbis -b:a 128k godot/assets/video/systemsprung.ogv` — WHY `-t 5`: die Montage zeigt durchgaengige Streaks ohne Szenenbruch, das harte Ende wird vom bestehenden Fade-out ueberblendet; exakt 5 s = Halte-Phase 1:1, also kein Loop und keine Laufzeit-Trim-Logik. WHY `scale=1280:-2`: Halb-HD reicht fuer die Vollbild-Cover-Skalierung und haelt die Dateigroesse im Repo-Rahmen. Ergebnis: **4 074 779 Bytes (~3,9 MB < 10-MB-Ziel)**, exakt 5,000000 s, Theora 1280x720@25 + Vorbis 128k; gemessene Gesamtbitrate ~6,5 Mbit/s (`-q:v 7` priorisiert Qualitaet ueber das 3M-Bitrate-Ziel — bei 3,9 MB unkritisch). **Fix (`jump_screen_controller.gd`, 197 → 290 Z. < 450):** **(1) Zweischichtiges Overlay** auf der bestehenden CanvasLayer (Layer 100): schwarzer `ColorRect`-Fallback (UNTERE Ebene — struktureller Fallback, behaelt die 6.9d-Optik) + `VideoStreamPlayer` (OBERE Ebene; `expand=true` ueber die Vollbild-Rect = Cover-Skalierung, `loop=false`, `MOUSE_FILTER_IGNORE`). **(2) Fade-Logik 1:1 uebertragen (WHY im Kommentar):** die 6.9d-Blende trug den Fade per `ColorRect.modulate` — NEU `_apply_fade(alpha)` als EIN `tween_method`-Callback, der BEIDE Ebenen synchron ein-/ausblendet (Single-Authority-Fade statt zwei getrennter Tweeds). **(3) Neustart-Pfad:** `begin()` setzt bei wiederholten Spruengen `stream_position = 0.0` zwischen `stop()` und `play()` — der explizite Positions-Reset garantiert den Neustart ab Anfang, unabhaengig von den play/stop-Neustart-Semantics (die Quelle `video_stream_player.cpp` existiert im Godot-Tag `4.8-stable` nicht — verifiziert; daher engineinterne-unabhaengige Loesung). **(4) Runtime-Load mit `ResourceLoader.exists()`-Guard STATT `preload()` (bewusste Abweichung vom Prompt-Wortlaut, WHY im Kommentar):** ein `preload()` auf eine fehlende/defekte Datei liesse das Skript bereits am Parse-Tag scheitern (Start-Crash) — dem Prompt-Ziel widersprechend („das Spiel darf nicht ohne Blendung haengen", Prompt Z. 45) und dem manuellen Fallback-Testcase („Datei testweise weg → schwarzer Screen wie 6.9d", Prompt Z. 94) unmöglich. Mit dem Guard bleibt das Spiel bei fehlender `.ogv` bootfaehig: die Video-Ebene bleibt ohne Stream (`play()`/`stop()` = No-ops) und der schwarze Fallback traegt die Sequenz; der 5000-ms-Timer laeuft unabhaengig vom Video. Godot 4.8 hat zudem KEIN `loading_error`-Signal an `VideoStreamPlayer` (ClassDB-verifiziert: nur `finished` + geerbtes `ready`) — Fehlerbehandlung ist daher strukturell. **(5) `_reset_state()`** stoppt das Video bei `abort()`/Sequenz-Ende (kein Audio-Schwanz) und verbirgt beide Ebenen. **Timing unveraendert:** `JUMP_SEQUENCE_TOTAL_MS = 5000`, `FADE_MS = 600` (gesamt 5,6 s wie 6.9d). **Selftest 11 → 16 Checks** (env-gated `RAGESPACE_JUMPScreen_SELFTEST`): begin (beide Ebenen sichtbar, Stream geladen, Fallback-ColorRect existiert), abort & Sequenz-Ende (beide Ebenen unsichtbar). **Audio-Entscheidung (Prompt Z. 29-31): Ton BLEIBT DRAN** (Vorbis 128k, `volume_db` Default 0.0) — Stummschaltung waere ein Einzeiler (`_video.volume_db = -80.0` im Film-Overlay), im Abschlussbericht gemeldet. **mp4-Hygiene (Prompt Z. 61-66): keine Aktion noetig** — `.gitignore` Z. 30 (`*.mp4`) deckt die Quelle bereits ab (`git check-ignore` verifiziert, Exit 0): kein .gitignore-Edit, kein Move, die Nutzer-Quelle bleibt unveraendert erhalten. `.ogv` + `.ogv.uid` committet (46 `.uid`-Dateien bereits getrackt — Godot-4.4+-Konvention). **Rust/Wire unangetastet:** keine `.rs`-Aenderung → kein `.so`-Rebuild (BUILD-FRISCHE-REGEL greift nur bei Rust-Aenderungen); `cargo test --workspace` 302/302 = exakte Baseline.

**Offen (manuell):** Fenster-Lauf-Abnahme (Game NEU starten) — (1) SystemSprung ausloesen (Overview-RMB → „Springen"): die schwarze Blende ist JETZT das Video (Hyperraum-Streaks) — startet synchron mit der Halte-Phase, endet mit dem bestehenden Fade; (2) Video-Audio hoerbar (oder melden — Stummschaltung ist ein Einzeiler, s. Status); (3) Fallback-Test: `.ogv` testweise entfernen → Spiel bootet normal weiter, schwarzer Screen wie 6.9d (KEIN Start-Crash); (4) Sprung-Zeitfuehler/Server-Move unveraendert (5 s wie 6.9d); (5) wiederholte Spruenge: das Video startet jedes Mal bei 0:00.


## v0.1.6.69 — 31.12.2026 (HUD: Thrust-% → Velocity-% relativ zur Template-`max_speed_m_s` (neuer Locale-Key `hud.speed_pct`) + Doppelklick-Approach (6.60) als „EVE-Approach" mit hartem Halt nach Ankunft — Nutzer-Wuensche 31.12. nach 6.68-Abnahme; server + client-HUD, Wire byte-identisch)

**Status: ✅ Abgeschlossen (EVE-Approach + HUD-Velocity-%; Wire byte-identisch, `PROTOCOL_ID` bleibt 9; alle Gates grün)** — Nutzer-Wuensche 31.12. (nach 6.68-Abnahme), drei Punkte: (1) „Die Steuerungsänderung von gerade soll sich auf Velocity 0-100 % beziehen nicht auf Thrust" — die 6.68-Anzeige zeigt die ROHE Schub-Achse (`_throttle`); gewuenscht: die Prozent-Anzeige soll die GESCHWINDIGKEIT in % vom Erreichbaren zeigen; (2) „Kamera ist sehr gut so" — die 6.67/6.68-Kamera ist ABGENOMMEN und wurde NICHT angefasst; (3) Doppelklick (6.60 `_request_approach`) fliegt zum Ziel, endet aber bei ~500 m (`APPROACH_STOP_DISTANCE_M`) und ueberlaesst das Schiff mit Restgeschwindigkeit (Inertia-Gleiten) — EVE-Approach: Anflug UND AN HALTEN. **TEIL 1 — HUD Velocity-% (client-only, 4 Dateien):** **(1a) `cockpit_hud.gd` (435 Z. < 450):** `_update_center(own, max_speed_m_s)` berechnet NEU `vel_pct = clampf(velocity.length() / max_speed_m_s * 100.0, 0.0, 100.0)` (Guard `max_speed_m_s > 0.0`); `_thrust_label` zeigt jetzt `LOCALES.t("hud.speed_pct", [int(round(vel_pct))])` statt `_throttle*100`; Status-Teil (`THRUST_STATUS_KEYS`: Schub-/Bremse-Zustand) BLEIBT; Cruise-Boost (`speed_multiplier`) bewusst NICHT in der %-Berechnung (Normallimit — WHY im Kommentar); Member `_throttle` restlos entfernt. **(1b) `main.gd`:** NEU Member `_own_template_id` / `_own_max_speed_m_s`; in `_on_world_snapshot` wird die Template-ID aus `_own_hp.get("ship_template_id", "")` gelesen und `network.get_ship_max_speed_m_s(template_id)` NUR bei Template-Wechsel gecached (30-Hz-Snapshot — kein Bridge-Call pro Frame); dann `cockpit_hud.feed_snapshot(snapshot, own_entity_id, _own_max_speed_m_s)`. **(1c) Bridge `godot_bridge.rs`:** NEU `#[func] get_ship_max_speed_m_s(template_id) -> f32` (liest denselben `OnceLock`-Template-Katalog wie `get_ship_slot_counts`; unbekanntes Template → 0.0, keine Division durch Null). **Template-Quelle:** der server-lokale Katalog via Bridge — der Client hat KEINE eigene Template-Kopie (`fitting_window` reicht die `max_speed_m_s` durch). **(1d) Locales (Paritaet 4/4):** NEU Key `hud.speed_pct` — DE „Tempo %d %%", EN „%d %%" in `assets_data/locales/de.json` + `en.json` UND `cockpit_locale_fallback.gd` (DE+EN). Key `hud.thrust` bewusst BEHALTEN (strikter Task-Scope — jetzt aber ungenutzt; Removing bei Gelegenheit). **TEIL 2 — EVE-Approach harter Stopp (server-only, Variante A, 3 Dateien):** NEU `ARRIVE_BRAKE_S` (0.2 s) + pure Funktion `arrive_brake_velocity(velocity)` in `net/approach.rs` (Bremse wie 6.64; Stopp in 0.2 s); im `ApproachStep::Arrived`-Arm injiziert der Caller (`net/runner.rs`) den Bremsstoß auf `ship_states.velocity` + Log „Anflug beendet (Ankunft, harter Stopp)". **Variante A gewaehlt, weil `approach_step` eine PURE Funktion (state-Input) bleibt** (Architektur-Regel — der Bremsstoß waere sonst Seiteneffect im Pure-Pfad; der Caller uebernimmt die State-Mutation). Ankunfts-Schwelle bleibt 500 m (Ankunfts-Meldung/fruehe Camera-Snap-Logik unveraendert); Abbruch-Pfade (FlightInput manuell / Ctrl+Space) unveraendert. NEU Test `arrive_brake_bringt_das_schiff_auf_arrived_zum_stehen` (`net/mod.rs`). **Wire byte-identisch** (kein Snapshot-/Message-Change; `PROTOCOL_ID` bleibt 9). **Pruef-Nebenaufgaben:** (a) `hud.thrust` nur in `cockpit_hud.gd` verwendet — der Prompt-Verweis „main_hud_controller.gd:410" ist ein Datei-Vertipper (`_thrust_label` existiert nur in `cockpit_hud.gd`); (b) KEIN Locale-/Paritaets-Selbsttest-Harness vorhanden (wie 6.67) — Vermerk + Headless-Gate; (c) `main_hud_controller.gd:98` (`hud.control_mode` mit `_main._throttle`) bleibt unveraendert (Prompt nennt es nicht; `_throttle` bleibt in `main.gd`). **Gates:** `cargo fmt --all --check` ✓ (erster Lauf fmt-Diff im `net/mod.rs`-Import-Block — `cargo fmt --all` angewendet, danach clean), `cargo check --workspace` ✓, `cargo clippy --workspace --all-targets` ✓ (0 Warnungen), `cargo test --workspace` **302/302** (Baseline 301 + 1 neu; `handshake_binary` gruen — UDP-Port 5000 war frei), `cargo clean -p ragespace_client && cargo build --workspace` + `check_gdextension.sh` „ok" (frischer `.so`-Relink — `get_ship_max_speed_m_s` zur Laufzeit verfuegbar), Godot-Headless 0 `ERROR:` / 0 `SCRIPT ERROR`. **Dateilaengen:** `cockpit_hud.gd` 435 Z. (< 450 ✓); `main.gd` 1191 → 1203 Z. (> 450 — bestehende Schuld, Refactoring-Backlog wie in 6.67/6.68 vermerkt).

**Offen (manuell):** Fenster-Lauf-Abnahme (Game NEU starten) — (1) HUD-Prozent faehrt MIT der Velocity hoch (bei 125 m/s = 50 %), nicht mehr rohe Schubachse; (2) Doppelklick auf Objekt: Anflug endet mit SCHNELLEM Stopp bei ~500 m (kein Weitergleiten); (3) Doppelklick ins ALL (Leerraum 50 km): dito — Anflug endet stehend; (4) Kamera: unveraendert (ABGENOMMEN — nicht anfassen); (5) Abbruch (FlightInput/Ctrl+Space) waehrend Anflug: wie bisher.


## v0.1.6.68 — 31.12.2026 (Analog-Throttle: volle Achse 0→100 % in 3 s (`THROTTLE_RATE` 0.7 → 1/3) + HALT beim Loslassen + S nur noch reine Bremse — Throttle-Bereich [-1, 1] → [0, 1]; Kamera-Lag gedeckelt auf 2 m + symmetrische 1-m/s-Rate — Nutzer-Wuensche 31.12. nach 6.67-Abnahme; client-only (GDScript), Wire byte-identisch)

**Status: ✅ Abgeschlossen (Analog-Throttle + Kamera-Lag-Cap; client-only, Wire byte-identisch, `PROTOCOL_ID` bleibt 9; alle Gates grün)** — Nutzer-Entscheidung 31.12. (nach 6.67-Abnahme), drei Punkte: (1) Throttle fuehlt sich wie eine analoge Achse an — W beschleunigt 0→100 % in 3 s, S bremst 100→0 in 3 s; (2) Kamera-Lag „langsam raus beim Beschleunigen, in gleicher Geschwindigkeit rein beim Abbremsen" — die 6.67-Decke von 20 m war zu gross („Die Kamera soll sich nur 2 m entfernen"); (3) Zusatz: **KEIN Rueckwaertsschub — S ist reine Bremse**, und beim Loslassen haelt der Throttle auf der aktuellen Stufe (Reset nur bei Disconnect/Neuladen). **Fix (GDScript-only, 3 Dateien):** **(1) `main.gd`:** `THROTTLE_RATE` 0.7 → `1.0 / 3.0` (volles Achsen-Spiel 3 s statt ~1,4 s); Mausrad-Clamp `[-1, 1]` → `[0, 1]`; Kommentar-Block umgeschrieben (die 6.8s-„Reset ohne Input"-Notiz ist durch die Hold-Semantik ersetzt). **(2) `flight_input_controller.gd` (170 → 172 Z.):** W/S-Rampen Untergrenze `-1.0` → `0.0` (S reine Bremse); Joystick-Clamp `[-1, 1]` → `[0, 1]`; **Per-Frame-Reset ohne Input entfaellt** (v0.1.6.47) — samt `thrust_input`-Flag; Reset bleibt nur `_clear_ships` (Disconnect/Neuladen) + Engine-Kill (X, `main.gd`). **(3) `camera_orbit_controller.gd` (194 → 217 Z. < 450):** `CAMERA_SPEED_LAG_MAX_M` 20.0 → **2.0**; NEU `CAMERA_LAG_RATE_MPS` 1.0 + State `_lag_m` — der Ziel-Lag oeffnet sich nur bei Vorwaertsschub (`min(speed * 0.35, 2 m)`, Gate `_throttle > 0.05` unveraendert), der aktuelle Lag laeuft per `move_toward` mit 1 m/s dagegen (symmetrisch: raus wie rein; vollstes Herauf-/Hinfahren max. 2 s); kein abrupter Zurueck-Sprung des Ziel-Lags auf 0 beim Wegfall des Schubts (der vom Nutzer stoerende ungleichmaessige Teil). **Server unveraendert:** `physics.rs` Clamp je Achse `[-1, 1]` + Kraft-Formel unangetastet — der Pfad fuer negativen Schub (KI/Autopilot/Docking) bleibt verfuegbar; nur der Client liefert ueber W/S/Mausrad/Joystick keine Negatives mehr. **Pruef-Nebenaufgaben beantwortet:** (a) HUD-Skalierung unveraendert OK — `cockpit_hud.gd` zeigt `absf(_throttle) * 100` (in [0,1] ein No-op), `main_hud_controller.gd:98` `_throttle * 100` (in [0,1] nie negativ); (b) kein Test pinnt `THROTTLE_RATE`/den Mausrad-Clamp (grep verifiziert); (c) KEIN neuer Selftest-Harness — es existiert kein Kamera-Harness und der Scope ist klein (Konstanten + Clamps + `move_toward`), manuelle Fenster-Lauf-Abnahme bleibt wie in 6.67; (d) Engine-Kill (X) + Disconnect-Reset unveraendert (einzige Reset-Pfade). **Gates:** `cargo fmt --all --check` ✓, `cargo check --workspace` ✓, `cargo clippy --workspace --all-targets` ✓ (0 Warnungen), `cargo test --workspace` **301/301** (HINWEIS: erster Lauf environmental fehlgeschlagen — ein verwaister `ragespace_server` (PID 155183, PPID 1) aus einer frueheren Session hielt UDP-Port 5000; `ss -ltn` sieht UDP NICHT, daher war der Vorab-Check „frei"; Process gekillt, danach 301/301; Praezedenz 6.66/6.67), `cargo build --workspace` No-op (KEINE `.rs`-Änderungen → `libragespace_client.so` NICHT relinkt), `check_gdextension.sh` „ERGEBNIS: ok" ✓, Godot-Headless **0 `ERROR:` / 0 `SCRIPT ERROR`** ✓ (erster Lauf hatte 1 environmental ERROR — derselbe Port-Konflikt; Neulauf nach Kill sauber). **Dateilaenge:** `main.gd` 1178 → 1191 Z. (> 450 — bestehende Schuld, Refactoring-Backlog wie in 6.67 vermerkt).

**Offen (manuell):** Fenster-Lauf-Abnahme (Game NEU starten) — (1) W halten: Throttle steigt in ~3 s auf 100 % (HUD), Schiff beschleunigt sanft; (2) S bei 100 % halten: 100→0 % in ~3 s, danach Brems-Zustand (`BRAKE_STOP_SECONDS`) — KEIN Rueckwaertsschub (HUD-Wert nie negativ; Mausrad-Modus ebenso 0..1); (3) W bei ~60 % loslassen: Throttle HAELT bei 60 % (Schiff fliegt weiter) — Reset nur bei Disconnect/Neuladen oder X; (4) Volllast: Kamera-Lag oeffnet sich langsam bis max. 2 m, beim Loslassen/Bremsen faehrt er in gleicher Geschwindigkeit (1 m/s) wieder rein — kein Snap; (5) Stillstand/Cruise: kein Lag wie bisher (Gate `_throttle > 0.05`).


## v0.1.6.67 — 31.12.2026 (Verfolgekamera: adaptives Tracking (Rate skaliert mit Speed/Winkel + harter Snap bei 6× Orbit-Distanz) + Schub-Lag mit reduzierter Decke (20 m statt 45 m) wieder aktiv — Video-Befund fehler3.webm: Kamera verliert Schiff beim Anflug; client-only, Wire byte-identisch)

**Status: ✅ Abgeschlossen (Verfolgekamera-Fix; client-only, Wire byte-identisch, `PROTOCOL_ID` bleibt 9; alle Gates grün)** — User-Befund aus dem Video `fehler3.webm`: Beim Doppelklick-Anflug (t≈4–6 s) rutscht das Schiff aus dem Bildrand und ist ab t≈9 s komplett weg — die Kamera fliegt allein am Planeten vorbei. **Root-Cause (verifiziert, `camera_orbit_controller.gd::_update_chase_camera`):** Fixe Tracking-Raten ohne Lag-Schutz — `CAMERA_POSITION_RATE` 6.0 (main.gd:137) ⇒ stationärer Rückstand `v/rate` ≈ 42 m bei 250 m/s gegen nur 14 m Orbit-Distanz; `CAMERA_ROTATION_RATE` 5.0 (main.gd:138) ⇒ beim Drehmanöver slerpt die Kamera-Orientierung hinterher. **Geschichte (beide Nutzer-Entscheidungen, jetzt KOMBINIERT):** 6.8o (`5d0e38d`) hatte den Lag gegen den Flugvektor (0,35 s, Cap 45 m) als Motion-Cue; das 6.8o-Followup (`daea1e5`) schaltete ihn auf Nutzer-Wunsch ab — ohne ihn verliert die Kamera jetzt das Schiff beim Anflug. Nutzer-Entscheidung 31.12.: Lag **wieder aktivieren**, aber (a) nur bei aktivem Schub und (b) mit reduzierter Decke. **Fix (GDScript-only, 2 Dateien):** **(1) `camera_orbit_controller.gd` (111 → 194 Z. < 450-Limit):** NEU Konstanten `LAG_SAFETY` 2.0 / `SNAP_FACTOR` 6.0 / `ROT_SAFETY` 1.5 / `CAMERA_SPEED_LAG_S` 0.35 (6.8o-Wert unverändert) / `CAMERA_SPEED_LAG_MAX_M` **20.0** (von 45.0 gesenkt — Motion-Cue ohne Schiffsverlust, Kamera zieht max. 20 m hinter die Hinterkante) / `THROTTLE_LAG_GATE` 0.05; `_update_chase_camera`: `eff_rate = max(CAMERA_POSITION_RATE, speed / max(_orbit_distance, 1.0) * LAG_SAFETY)` (begrenzt den stationären Rückstand auf ≤ halbe Orbit-Distanz bei Volllast statt ~42 m), **harter Snap** wenn `lag > _orbit_distance * SNAP_FACTOR` (> 84 m bei 14 m — nach Warp-Dropout/Standoff-Wechsel sofort sichtbares Schiff, „better snap als Schiff verloren"), `eff_rot_rate = max(CAMERA_ROTATION_RATE, |angular_velocity| * ROT_SAFETY)` und der 6.8o-Lag (`desired_position -= velocity.normalized() * min(speed * 0.35, 20)`) nur bei `_throttle > 0.05` **und** `speed > 0.5` (der Speed-Guard war bereits in 6.8o so). **Im Ruhezustand (kein Schub, langsames Schiff) exakt bisheriges Verhalten** (`eff_rate` == alte Fixrate, kein Lag — Anti-Flicker/Aesthetik unverändert, Prompt-Punkt 4). **(2) `ship.gd` (197 → 237 Z.):** Prüf-Nebenaufgabe beantwortet — `velocity` war am Node bereits exponiert (Snapshot-Handler setzt sie; Quelle der Kamera: `followed_ship.velocity`), **Angular Velocity NICHT** (`ShipSnapshot` im Wire trägt nur Position/Rotation/Velocity) ⇒ minimale client-seitige Exponierung `angular_velocity` (rad/s, Welt-Koordinaten) per Finite-Differenz in `_process` (`_update_angular_velocity`: `dq = next * prev.inverse()` — Welt-Frame-Delta, Godot multiplies Quaternion right-to-left; Vorzeichen-Normalisierung für den kürzesten Weg; Near-Identität und `delta <= 0` ⇒ ZERO statt Rauschen/NaN) — reine Client-Seite, keine Physik-Änderung. **Kein Selftest-Harness für `camera_orbit_controller`** (geprüft — Präzedenz: cockpit_hud/overview/warp/tactical haben welchen, die Kamera nicht) ⇒ laut Prompt: Headless-Gate covers Syntax, manueller Fenster-Lauf bleibt. **Gates:** `cargo fmt --all --check` ✓ / `cargo check --workspace` ✓ / `cargo clippy --workspace --all-targets` **0 Warnungen** / `cargo test --workspace --no-fail-fast` — **300/301** (`handshake_gegen_echtes_server_binary` scheiterte an einer Port-5000-Kollision mit einer PARALLEL LAUFENDEN Spiel-Session — rein environmental, Präzedenz 6.66/6.49/6.42; alle übrigen 17 Suiten grün, keine .rs-Datei angefasst); `check_gdextension.sh` „ERGEBNIS: ok" (kein Rebuild nötig — keine .rs-Änderung, `.so` aktuell); Headless `--quit-after 300` EXIT 0, 0 `ERROR:` / 0 `SCRIPT ERROR:`.

**Offen (manuell):** Fenster-Lauf-Abnahme (HINWEIS: die Session vom 00:31 hat die ALTEN Skripte geladen — für die 6.67-Abnahme Game neu starten) — (1) Doppelklick-Anflug (All + Objekt): Schiff BLEIBT während des ganzen Flugs im Bild (Mitte), kein Hinwegrutschen; (2) nach Warp-Dropout/Standoff: Schiff sofort sichtbar (Snap), Kamera nicht verloren; (3) LANGSAM/HOVER (kein Schub): Kameragefühl unverändert ruhig, KEIN Lag; (4) VOLLSCHUB: sichtbarer Motion-Cue (Kamera zieht bis ~20 m hinter die Hinterkante), aber Schiff bleibt im Bild.

## v0.1.6.66 — 31.12.2026 (HUD-Tempo: eigener AU/s-Schwellwert 0,001 AU/s + adaptive Nachkommastellen — die Warpphase zeigt keine 7+stelligen km/s-Rohwerte mehr; client-only, Wire byte-identisch)

**Status: ✅ Abgeschlossen (HUD-Tempo-Fix; client-only, Wire byte-identisch, `PROTOCOL_ID` bleibt 9; alle Gates grün)** — User-Befund aus dem 6.10-Playtest (nur Warpphase): Beim Warpen schießt der Tempo-Wert in den hohen km/s-Bereich (bis nahe 0,1 AU/s ≈ 15 Mio. km/s) — da `format_speed` die AU-Schwelle mit der Distanz teilte (`AU_THRESHOLD_M` = 0,1 AU), zeigt der Bereich zwischen 1 km/s und 0,1 AU/s **rohe km/s-Zahlen mit 7+ Stellen** ("14900000 km/s" ≈ 15 Zeichen, lange HUD-Zeile). Subwarp (m/s) und der Warp-Endbereich (≥ 0,1 AU/s) waren bereits korrekt. **Fix (GDScript-only, 5 Dateien):** **(1) `format_utils.gd`:** NEU `SPEED_AU_THRESHOLD_MPS := 0.001 * AU_M` (~149.598 km/s) — EIGENER Tempo-Schwellwert, getrennt von der Distanz-Schwelle (`AU_THRESHOLD_M` unverändert — User-Bestätigung: Distanz hat kein Längen-Problem); Balancing im Kommentar begründet: darunter bleibt die km/s-Anzeige mit Höchstwert "149597.8 km/s" kompakt, ein höherer Schwellwert wäre zu spät, da die 3-AU/s-Cruise des Default-WarpProfils im Accelerationsteil schnell erreicht wird. `format_speed` zweigt über den neuen Schwellwert ab; NEU Helper `_format_au_number` (max. 3 Nachkommastellen, nachgestellte Nullen abgeschnitten: "0.001"/"0.004"/"0.1"/"3"). **(2) Locales:** Key `hud.speed_au` wiederverwendet, aber `"%.2f AU/s"` → `"%s AU/s"` (`de.json`/`en.json` + `cockpit_locale_fallback.gd` DE/EN) — WHY: `locales.gd::t()` kann nur `text % args` mit festen Platzhaltern, adaptive Dezimalstellen sind kein Locale-Wert ausdrückbar; die Zahl wird zentral in `format_utils.gd` vorformatiert und als `%s` eingesetzt (keine Caller-Duplikation). km/s-/m/s-Zweig und `format_distance` unverändert. **(3) `warp_hud_selftest.gd`:** Fälle (8) Tempo-Format (5 Checks: "3 AU/s" bei 3-AU/s-Cruise, "0.004 AU/s" bei 660 Mio. m/s ≤ 12 Zeichen, "660.0 km/s" bei 660.000 m/s, "629 m/s", exakter Schwellwert 0,001 AU/s) + (9) Quantisierungs-Prüfung (2 Checks) + `format_distance`-Gegenprobe. **Prüf-Nebenaufgabe beantwortet:** die 50-m/s-Quantisierung (`QUANTUM_SPEED_MPS`, `floorf(mps/50)*50`) ist im AU-Bereich ein **Display-No-op** — die feinste AU/s-Anzeigestufe (0,001 AU/s ≈ 1,5·10⁸ m/s) ist ~3 Mio.× das Quantum; kein Fix nötig, per Selftest verankert. **Prompt-Korrektur (Einheiten):** Der Prompt nennt "0,004 AU/s ~ 660.000 km/s" als Testfall — 0,004 AU/s = 660.000 **km**/s (= 660 Mio. m/s); 660.000 m/s = 660,0 km/s. Beide Fälle sind im Selftest abgedeckt. **Gates:** `cargo fmt --all --check` ✓, `cargo check --workspace` ✓, `cargo clippy --workspace --all-targets` 0 Warnungen ✓, `cargo test --workspace` **301/301** (Baseline exakt; `handshake_binary` scheiterte zunächst an einer Port-5000-Kollision mit einer parallel laufenden Spiel-Session — rein environmental, Retry grün), `check_gdextension.sh` „ERGEBNIS: ok" (keine `.rs`-Änderung, `.so` unverändert aktuell — kein Rebuild nötig), Headless 0 `ERROR:`/0 `SCRIPT ERROR`, WARP-SELFTEST **Fehler: 0**.

**Offen (manuell):** Fenster-Lauf-Abnahme — (1) Timed-Warp starten: der Tempo-Wert bleibt in der Warpphase kurz ("0.004 AU/s" … "3 AU/s" mit adaptiven Nachkommastellen), keine 7+stelligen km/s-Rohwerte mehr; (2) Subwarp/Anflug unverändert ("629 m/s", "660.0 km/s"); (3) Distanz-Anzeige unverändert (AU erst ab 0,1 AU).


## v0.1.6.65 — 30.12.2026 (Wackel-Frühabfedern: kontinuierlicher distanzabhängiger Winkelrate-Deckel ersetzt den statischen 1500-m-Nahzone-Deckel (Video-Befund: Vorhang-Oszillation entsteht schon bei Kilometer-Distanz) + Warp-HUD-Zähler läuft zur Idle-Zeit leer; server + client-HUD, Wire byte-identisch)

**Status: ✅ Abgeschlossen (Anflug-Wackel-Fix + HUD-Zaehler-Timeout; Wire byte-identisch, `PROTOCOL_ID` bleibt 9; alle Gates grün)** — User-Befund aus dem Video `fehler2.webm` (39–46 s): Der 6.64-Nahzone-Deckel (statisch, nur Distanz < 1500 m) greift **zu spät** — die Vorhang-Oszillation (Bug pendelt hinter dem kipfenden Ansteuerungsvektor) entsteht schon bei **Kilometer-Distanz**. Mathematik: Die Kipp-Rate des Ansteuerungsvektors ist `w_dir = |v_perp|/dist` (Distanz im Nenner) — 630 m/s Queranteil sind bei 3 km nur ~12°/s, bei 500 m ~72°/s; ein statischer Distanz-Schwellwert kann diese Kontinuität nicht abbilden. **(1) Server (`net/approach.rs`, server-only):** Der statische Deckel wird durch den kontinuierlichen, distanzabhängigen Deckel `rate_cap = min(90°/s, max(8°/s, K·w_dir))` ersetzt (K = `APPROACH_ROT_CAP_FACTOR` 2.0 wie 6.64; Floor `APPROACH_ROT_CAP_FLOOR_DEG_S` 8°/s hält small `w_dir` lesbar) — der Bug überholt den Vektor in **jeder** Distanz nicht; die Distanzabhängigkeit steckt bereits in `w_dir` (Caller rechnet `|v_perp|/dist`), daher entfallen `APPROACH_ROT_FREEZE_DIST_M` (1500 m) + `APPROACH_ROT_FREEZE_MARGIN_DEG_S` (1°/s) und der `distance_m`-Parameter von `approach_desired_rate`/`approach_rotation_input`. **Unverändert:** Stopp-Gesetz `sqrt(2·A·angle)`, Totzone (0,02 rad), 90°/s-Obergrenze, Ankunftsschwellen, Abbruch-Logik, Warp-Runtime; Wire byte-identisch. **(2) Client (`godot/scripts/warp_hud.gd`, client-only):** HUD-Zaehler-Timeout — NEU `IDLE_TIMEOUT_S = 3.0` (~15x das 5-Hz-Telemetrie-Intervall); `feed()` zeitstempelt aktive Phasen (`_last_active_feed_ms`), `_process` → `_expire_if_stale_at(now_ms)`: bleibt eine aktive Phase laenger als 3 s ohne frischen Feed, laeuft das Panel von selbst auf `idle` zurueck + leert die Ziel-Zeile (Reset-Muster wie `main.gd` bei Trennung). WHY: `CancelWarpCommand` (`net/dispatch.rs`) entfernt `warp_runtimes` UND `approaches` und sendet nur `WarpResult` — **keine End-Telemetrie**; ohne das Gate bleibt das HUD mit der letzten aktiven Phase (z. B. „Warping") fest stehen, auch wenn danach ein reiner Anflug laeuft (Video-Befund 39–46 s). **(3) Selbst-Test (`godot/scripts/warp_hud_selftest.gd`, Case 7):** unter dem Timeout keine Aenderung; nach Ablauf `idle` + leere Ziel-Zeile; inaktive Phase laeuft nicht ab (pure injizierbare Funktion `_expire_if_stale_at`). **Tests (300 → 301):** `nahzone_deckt_ziel_winkelrate` → `deckel_deckt_ziel_winkelrate_kontinuierlich` (500 m UND 3 km mit grosser Quer-Geschwindigkeit: rate <= max(Floor, K·w_dir) + 90°-Cap; `w_dir = 0` => Floor; Totzone = 0) + NEU `winkelrate_deckel_skaliert_mit_distanz` (gleiche Quer-Geschwindigkeit 630 m/s bei 500 m vs. 5 km: Cap 90°/s vs. 0,252 rad/s — Monotonie + Fixture). **Gates:** `cargo fmt --all --check`, `cargo check --workspace`, `cargo clippy --workspace --all-targets` (0 Warnungen), `cargo test --workspace` — **301 passed / 0 failed**; `cargo clean -p ragespace_client` + `cargo build --workspace` + `scripts/check_gdextension.sh` ok (Debug-`.so` neu verlinkt — Build-Frische-Regel); `godot --headless --path godot --quit-after 300` Exit 0, 0 `ERROR:`/`SCRIPT ERROR:`, `[WARP-SELFTEST] Fehler: 0`.

**Offen (manuell):** Fenster-Lauf-Abnahme — (1) Doppelklick-Anflug aus Kilometer-Distanz: kein Pendeln/Wackeln mehr (Deckel greift kontinuierlich, auch weit vom Ziel); (2) Warp abbrechen (Ctrl+Space) und danach rein anfliegen: der HUD-Zaehler leert sich innerhalb ~3 s von selbst (keine festgefrorene alte „Warping"-Zeile).

## v0.1.6.64 — 30.12.2026 (Anflug-Taumeln-Fix: Nahzone-Winkelrate-Deckel + Bremsprofil + stabile Drehachse + Schub-Gating — 6.10-Befund „Kamera taumelt beim Doppelklick-Anflug"; server-only, Wire byte-identisch)

**Status: ✅ Abgeschlossen (Anflug-Taumeln-Fix; Wire byte-identisch, `PROTOCOL_ID` bleibt 9; alle Gates grün)** — User-Befund aus dem 6.10-Playtest: Beim Doppelklick-Anflug auf ein Objekt (Sprungtor) **taumelt die Kamera** in Objekt-Nähe; Nachtrag nach 6.63-Abnahme: auch ein Leerraum-Klick aus der auf-das-Tor-ausgerichteten Position (~50 m vor dem Tor) lässt das Taumeln wiederauftreten, insbesondere wenn das Ziel **hinter** dem Schiff liegt (Anflugwinkel ~180°). Ausgeschlossen (verifiziert): Kollision (`resolve_ship_collisions` überspringt Stargates explizit), Sprungtor-Jump-Controller (passiv, nur Statuszeile), Kamera-Glättung (reiner Lock — folgt jedwedem Bug-Pendel 1:1, erzeugt aber kein eigenes Taumeln). **Root-Cause (3 Punkte):** (1) **Vorhang-Oszillation:** Der Ansteuerungsvektor `dir` kippt in Objekt-Nähe mit Winkelrate ~ `|v_perp|`/Distanz immer schneller (flyby-artige Geometrie); der Autopilot pendelt den Bug hinter dem schnell schwenkenden Vektor her — die Chase-Cam folgt dem Pendel (bei großer Distanz / Leerraum-Ziel 50 km kippt `dir` kaum → kein Taumeln; deckt sich exakt mit dem User-Befund). (2) **Vollschub bis 500 m:** Der Autopilot gab 75 % Schub bis zur Ankunft, dann Umstellung auf die konstant verzögernde Physik-Bremse in Vollgeschwindigkeit (~187 m/s) — der harte Schub→Bremse-Übergang ist das Taumeln-Moment. (3) **Drehachsen-Degeneration bei Großwinkel:** Die Drehachse `forward × dir` entartet bei Winkel ~π; der bisherige Hilfsachsen-Zweig (Y/X je `forward.y < 0.9`) springt während der mitrotierenden Wende diskontinuierlich, das Feedforward sättigt auf ±1 → das Schiff stolpert bei der Wende; zusätzlich injizierte `approach_step` bug-unabhängig Schub in Zielrichtung (Chase-Cam-Verstärkung). **Fix (2 Dateien, server-only):** **(1) Nahzone-Winkelrate-Deckel (`net/approach.rs`):** NEU `APPROACH_ROT_FREEZE_DIST_M` = 1500 m (Balancing-Punkt: vor der Bremszone ~200 m bei Vollgeschwindigkeit, aber innerhalb der letzten Anflugsekunden) + NEU pure Funktion `approach_desired_rate(angle, accel, w_dir, dist)`: unterhalb der Nahzone ist die Ziel-Winkelrate gedeckelt auf `2·w_dir + 1°/s` (`w_dir = |v_perp|/Distanz`, `v_perp` = Geschwindigkeitsanteil senkrecht zu `dir`) — der Bug darf den kippenden Vektor nicht mehr überholen (Überholen ist die Pendel-Quelle); Stopp-Gesetz, Deadzone (0,02 rad) und 90°/s-Cap unverändert. **(2) Bremsprofil (`approach_thrust_scale`):** Schub rampet linear mit `Distanz/Bremsdistanz` statt Vollgas — `brake_dist = v²/(2·a_brake)` mit `a_brake = inertia_damping · max_speed / BRAKE_STOP_SECONDS` (dieselbe Formel wie der explizite Physik-Bremszustand; die Konstante wird aus `physics.rs` referenziert — **physics.rs unverändert**); v ≈ 0 ⇒ voller Schub (kein Bremsbedarf). **(3) Stabile Drehachse + Schub-Gating (`approach_rotation_axis`):** Bei degeneriertem Kreuz ODER Winkel > 150° (`APPROACH_STABLE_AXIS_ANGLE_DEG`) wird die Achse aus `dir` + fester Welt-Referenz abgeleitet (`dir × Y`; Fallback `dir × X` bei `|dir.y| > 0.99`) statt aus dem mitrotierenden Bug — da das Ziel ein Fixpunkt ist, bleibt `dir` (und die Achse) während der Wende konstant, das Vorzeichen wechselt nie pro Tick; NEU Schub-Gating `(1 − Winkel/π)` multiplikativ mit Bremsprofil × `APPROACH_THROTTLE_FRAC` (0.75 bleibt der Start-Schub, nicht der End-Schub) — das Schiff richtet sich erst aus und beschleunigt dann („align then throttle"). **Bewusst unverändert:** Ankunftsschwellen (500 m / 2500 m / 0,5 m/s / 5°), Rotationsrate 90°/s, Abbruch-Logik (manuelles Input / `Ctrl+Space` / Warp-Vorrang), Warp-Runtime, Wire/Telemetrie. **Tests (+4, 300/300/17):** NEU `nahzone_deckt_ziel_winkelrate`, `bremsprofil_rampet_schub_gegen_bremsdistanz`, `drehabse_stabil_bei_grosswender_wende`, `schub_gating_skaliert_mit_winkel` (alle in `net/mod.rs`, testen die pure Funktionen); der 180°-Zweig des bestehenden Schub-Tests erwartet jetzt das Gating (Schub < 1e-6 statt voller 0.75). **Gates:** `cargo fmt --all --check` ✓, `cargo check --workspace` ✓, `cargo clippy --workspace --all-targets` **0 Warnungen** ✓, `cargo test --workspace` **300/300/17** (Baseline 296 + 4 neu), `cargo build --workspace` + `scripts/check_gdextension.sh` ✓ (Debug-`.so` per `cargo clean -p ragespace_client` + Rebuild relinkt — 6.9e-Fallstrick bei server-only-Änderung, Nutzer-Regel 30.12), `godot --headless --path godot --quit-after 300` Exit 0, 0 `ERROR:` / 0 `SCRIPT ERROR:`.

**Offen (manuell):** Fenster-Lauf-Abnahme — (1) Doppelklick auf Sprungtor aus großer Distanz: Anflug läuft ruhig, kein Taumeln in den letzten ~2 s, sichtbar sanftes Bremsen vor dem Tor; (2) Asteroid/Wrack/Schiff: analog ruhig; (3) Leerraum-Klick von der auf-das-Tor-ausgerichteten Position (~180°-Wende): Drehung läuft stabil — kein Zurück-Kippen/Stolpern, Schub erst nach der Ausrichtung; (4) falls ein Rest-Flicker IM Tor-Mesh bleibt: melden → Near-Plane-Followup (Kamera-Near-Plane oder Ankunfts-Standoff an Objekt-Ausdehnung — bewusst erst nach User-Abnahme von 1–3).


## v0.1.6.63 — 30.12.2026 (Warp-Standoff-Fix: Timed-Warp endet am Standoff-Punkt `Ziel − Richtung × range_m` statt im Zielzentrum — 6.10-Befund „Schiff fliegt durch das Objekt"; server-only, Wire byte-identisch)

**Status: ✅ Abgeschlossen (Warp-Standoff-Fix; Wire byte-identisch, `PROTOCOL_ID` bleibt 9; alle Gates grün)** — User-Befund aus dem 6.10-Playtest: Bei jedem RMB-Menü-Warp (Timed-Modus) fliegt das Schiff **durch das Zielobjekt hindurch**, das Objekt verschwindet, der Warp endet und das Objekt taucht wieder auf. **Root-Cause (3 Punkte):** (1) `warp_runtime/mod.rs::start` plante den `WarpPlan` auf die **Zentrum-Distanz** — `range_m` wirkte nie auf die Flugbahn (Widerspruch zur `net/warp.rs`-Doku); (2) `tick.rs::tick_warping` berechnete die Sicht-Position als `Ziel − Richtung × rest_m` mit `rest_m → 0` ⇒ die sichtbare Bahn endete **im Zentrum** (Clipping); (3) der Warping→Dropout-Übergang sprang anschließend auf `ranged_dropout_position` (~100 km rückwärts). **Fix (4 Dateien, server-only):** **(1) `warp_runtime/mod.rs`:** `start` plant den Plan nur noch über die **Anflugstrecke** `approach_distance_m = (Ziel-Distanz − range_m).max(0.0)`; der MIN-Guard (`MIN_WARP_DISTANCE_M` = 150 km) gilt jetzt gegen die Anflugstrecke — Zentrum-Distanz > MIN aber Anflugstrecke < MIN (großes `range_m`) ⇒ `WarpRuntimeError::TargetTooClose` mit Anflugstrecke in der Meldung (Grenzwert: Anflugstrecke == MIN bleibt gültig — `WarpPlan::new` akzeptiert exakt MIN). **(2) `warp_runtime/tick.rs`:** `tick_warping` versetzt die Sicht-Position um `+ self.range_m` (`Ziel − Richtung × (rest_m + range_m)`) — bei `rest_m → 0` landet die Bahn exakt am Standoff-Punkt, der Dropout-Streu-Punkt (ab `range_m` + Streu-Kugel) schließt nahtlos an (kein Rückwärts-Sprung mehr); erster Warping-Tick = alte Startposition; `range_m = 0.0` = unverändertes Bestandsverhalten; `progress`/`remaining_m` messen die Restdistanz bis zum Standoff-Punkt (HUD-Distanz stimmt zur Sicht-Distanz). **(3) `net/warp.rs`:** `range_m`-Doku auf die neue Standoff-Semantik umgestellt („gilt für den GESAMTEN Flug"). **(4) `warp_runtime/cost.rs`:** `TargetTooClose`-Doku + Meldung präzisiert („Anflugstrecke …"). **Tests (+2, 296/296):** NEU `start_prueft_min_distanz_gegen_anflugstrecke` (Ablehnung + gemeldete Anflugstrecke + Grenzwert == MIN) und `warping_bahn_endet_am_standoff_nicht_im_zentrum` (erste Warping-Position = Startposition, letzte Warping-Position am Standoff ~`range_m` ± `exit_radius_m`). **Bewusst unverändert:** `warp_runtime/seed.rs` (SplitMix64/FNV-1a/`ranged_dropout_position`), Instant-Zweig, Energie-Abbuchung, Align-/Gate-Phasen, Dropout-Streuung, Client/GDScript; `PROTOCOL_ID` bleibt 9 (Prompt nannte versehentlich 8 — actual value seit 6.61). **Gates:** `cargo fmt --all --check` ✓, `cargo check --workspace` ✓, `cargo clippy --workspace --all-targets` ✓ (0 Warnungen), `cargo test --workspace` **296 passed / 0 failed über 17 Suiten** (Baseline 294 + 2 neue), `cargo build --workspace` + `scripts/check_gdextension.sh` Exit 0 (Debug-`.so` per `cargo clean -p ragespace_client` + Rebuild verlinkt — 6.9e/6.57-Fallstrick: bei nur-Server-Änderung relinkt cargo die Client-Library nicht), `godot --headless --path godot --quit-after 300` Exit 0, 0 `ERROR:` / 0 `SCRIPT ERROR:`. **Offen (manuell):** Fenster-Lauf — RMB-Warp endet sichtbar am Standoff-Punkt (`range_m` vor dem Ziel), kein Durchfliegen/Verstechen des Objekts, Warp-Ende ohne Rückwärts-Sprung.

## v0.1.6.62 — 30.12.2026 (Balance-Tweak: Anflug-Schub 50 % → 75 % — `APPROACH_THROTTLE_FRAC` 0.5 → 0.75; server-only, Wire byte-identisch)

**Status: ✅ Abgeschlossen (Balance-Tweak; Wire byte-identisch, `PROTOCOL_ID` bleibt 8)** — User-Wunsch aus dem 6.10-Playtest: **„wir machen 75 % Schub“** für den Anflug-Autopilot (v0.1.6.60). **Änderung (2 Dateien):** `net/approach.rs` — `APPROACH_THROTTLE_FRAC` 0.5 → 0.75 (WHY-Kommentar ergänzt: 75 % ist zugleich die Eve-Warp-Bereitschaftsschwelle, „aligned“ = 75 % Max-Speed in Zielrichtung — der Anflug überspielt damit direkt in den warp-einsteigenden Timed-Flow) + `approach_step`-Kommentar (Clamp-No-op-Grenze); `net/mod.rs` — Test `approach_step_schub_zeigt_zum_ziel_mit_50_prozent` → `..._mit_throttle_frac` zahlenneutral umbenannt (Die Assertion vergleicht weiter symbolisch gegen `APPROACH_THROTTLE_FRAC`, Werte-agnostisch). **Bewusst unverändert:** Ankunftsschwellen (500 m / 2,5 km / 0,5 m/s / 5°), Rotationsrate 90°/s, Abbruch-Logik, Warp-Runtime, Kontextmenü. **Gates:** `cargo fmt --all --check` ✓, `cargo test --workspace` **288/288/17** (Baseline exakt, Umbenennung zählt nicht als neuer Test), Headless 0 Errors.

## v0.1.6.61 — 30.12.2026 (SpaceAlign: Doppelklick in der 3D-Welt fliegt zum Ziel — Schiff/Asteroid/Wrack unter dem Cursor oder Leerraum-Punkt im Cursor-Strahl; NEU `TargetRef::Position([f64; 3])`, Wire-Bump `PROTOCOL_ID` 8→9)

**Status: ✅ Abgeschlossen (SpaceAlign; Wire-Bump `PROTOCOL_ID` 8→9; alle Gates grün)** — User-Nachklärung zum 6.10-Playtest: **EIN** Befehlskonzept im Weltraum UND im Panel — der Doppelklick in der 3D-Welt löst denselben serverautoritativen Anflug-Autopilot aus (v0.1.6.60; User: „NICHT SPRINGEN!"), nicht den Timed-Alignflug: Treffer auf ein **Schiff** → Anflug per Entity-ID (der Server kennt die aktuelle Position und folgt dem fliegenden Ziel); Treffer auf **Asteroid/Wrack** → Anflug auf die absolute Welt-Position (statische Objekte ohne Server-Physik); **Leerraum** → Anflug entlang des Cursor-Rays. Panel-Doppelklick (6.60) und Einzelklick-Ziel-Lock unverändert. **(1) Wire:** `space.rs` NEU `TargetRef::Position([f64; 3])` (f64-Meter — Zwei-Ebenen-Regel; ANGEHÄNGTE dritte Variante, Diskriminante 2); bincode 1.3 kodiert Fixed-Arrays **ohne** Längenpräfix ⇒ `AlignToCommand` mit Positions-Ziel = **33 Bytes** (Test `align_to_command_position_target_wire_format`: Index 12 bei `bytes[0..4]`, Diskriminante 2 bei `bytes[4..8]`, `approach`-Bool bei `bytes[32]`, Round-Trip bit-exakt); `PROTOCOL_ID` 8→9 inkl. Change-Detector-Assert. **(2) Server:** `net/warp.rs` NEU `validate_target_finite` — Signatur `Result<(), String>` (kleiner Err-Typ: `ServerMessage` ≥ 144 B löst Clippy `result_large_err` aus; kein `#[allow]` — 6.59-Präzedenz), Caller wrappen die Meldung via `warp_result_err`; `resolve_warp_aim` NEU Positions-Zweig (Exklusionsradius 0.0 wie Entity/Bookmark; nicht-finite → `None` als Defense-in-depth — die präzise Ablehnung kommt vorher aus `validate_target_finite`); `warp_runtime/seed.rs` NEU `target_seed`-Positions-Zweig (deterministischer Streu-Seed aus den Koordinaten); `net/approach.rs` finite-Check VOR dem Autopilot-Start (Wire-Validität vor Physik, Muster `handle_warp_to_position`), Schub bleibt symbolisch `APPROACH_THROTTLE_FRAC` (seit v0.1.6.62 = 0.75). **(3) Client:** `net.rs` `send_align_to_target` ist bereits generisch über `TargetRef` (unverändert); `godot_bridge.rs` NEU `align_to_position(x, y, z) -> bool` (`TargetRef::Position`, `approach: true`, zuverlässiger Channel; `false` = nicht verbunden/Encode-Fehler). **(4) GDScript:** `space_objects_controller.gd` — NEU `ALIGN_FAR_M := 50_000.0` (Leerraum-Anflug-Reichweite), Pick-Logik aus `_pick_target_at_cursor` nach `_pick_entity_at_cursor()` extrahiert (Dictionary `{kind, id, dist, position, ray_origin, ray_dir}`; leer = keine Verbindung/kein Treffer), NEU `_on_space_double_click()` (Schiff → `align_to_target(entity_id, true)`; Asteroid/Wrack → `align_to_position` auf Snapshot-`origin_m` + Visual-Position; Leerraum → `align_to_position` auf `origin_m` + `ray_dir · ALIGN_FAR_M`); `main.gd::_unhandled_input` — LMB-Zweig differenziert `button.double_click` (beide Pfade mit `_mouse_flight_active`-Guard; Einzelklick bleibt Ziel-Lock). **(5) Tests:** 288 → **294** (+6: 4 in `net/mod.rs` — Position-Ziel startet Autopilot, nicht-finite Position wird abgelehnt, `resolve_warp_aim`-Positions-Zweig, Finite-Check-Ablehnung; 1 Wire-Test in `messages.rs`; 1 Seed-Test `target_seed_position_ist_position_seed`); `net::tests` 29 → 33. **Gates:** `cargo fmt --all --check` ✓, `cargo check --workspace` ✓, `cargo clippy --workspace --all-targets` — **0 Warnungen** (die von `validate_target_finite` ausgelöste `result_large_err`-Warnung wurde über die `Result<(), String>`-Signatur behoben, nicht per `#[allow]`), `cargo test --workspace` — **294 passed / 0 failed über 17 Suiten**; `cargo build --workspace` + `scripts/check_gdextension.sh` Exit 0 (6.57-Fallstrick: `cargo clean -p ragespace_client` + Rebuild relinkte die Debug-`.so`); `godot --headless --path godot --quit-after 300` Exit 0, 0 `ERROR:` / 0 `SCRIPT ERROR:`. **Bewusst unverändert:** Panel-Doppelklick (6.60-Anflug), Einzelklick-Ziel-Lock, Kontextmenü-Warps (Timed), `WarpToCommand`/`WarpToPositionCommand`, Warp-Runtime, Lokales (keine neuen Texte).

**Offen (manuell):** Fenster-Lauf — Doppelklick auf Schiff/Asteroid/Wrack/Leerraum startet den sichtbaren Anflug (Rotation ≤ 90°/s + Schub, Ankunft ~500 m); Abbruch per manuellem Input oder `Ctrl+Space`; Einzelklick-Lock und Panel-Doppelklick unverändert.

## v0.1.6.60 — 30.12.2026 (Anflug-Autopilot: Doppelklick auf Übersichts-Zeile fliegt sichtbar zum Ziel statt Instant-Sprung — `approach: bool` an `AlignToCommand`, Wire-Bump `PROTOCOL_ID` 7→8)

**Status: ✅ Abgeschlossen (Anflug-Autopilot; Wire-Bump `PROTOCOL_ID` 7→8; alle Gates grün)** — User-Wunsch aus dem Playtest (Nachfolger des 6.59-Sofort-Sprungs): **„NICHT SPRINGEN!"** — ein Doppelklick auf eine Zeile im Übersichts-Panel soll das Schiff **sichtbar zum Ziel anfliegen** (ausrichten + 50 % Schub + Ankunft ~500 m) statt instant zu teleportieren; die Kontextmenü-Warps bleiben Timed. **(1) Wire:** `AlignToCommand` (Index 12) bekommt `approach: bool` als ANHÄNGEFELD nach `target` (bincode-Bool, 1 Byte ohne Längenpräfix — Entity-Ziel = 17 Bytes, `approach` bei `bytes[16]`; Varianten-Index bleibt 12); `PROTOCOL_ID` 7→8 inkl. Change-Detector-Assert. **(2) Server (NEU `net/approach.rs`, 271 Z. < 450-Limit, keine Test-Blöcke — Tests zentral in `net/mod.rs`):** server-autoritativer Anflug-Autopilot — synthetisiert pro Tick einen `FlightInput` und injiziert ihn VOR dem Physik-Schritt in `pending_flight_inputs` (Runner-Schritt 4a-beta), das Schiff fliegt mit der regulären 6-DOF-Physik (Trägheitsdämpfer, max. Geschwindigkeit, Kollisionen); **keine** 4-Phasen-State-Maschine, **kein** Energieverbrauch, **keine** Telemetrie (bewusste Unterscheidung zur Warp-Runtime). Registry `approaches: HashMap<u64, Approach>` (runner.rs). Ausrichten mit konstanter Rate ≤ 90°/s (`APPROACH_ROTATION_RATE_DEG_S`, Achsen-Winkel mit Deadzone `APPROACH_ANGLE_DEADZONE_RAD` 0,02 rad), Schub 50 % (`APPROACH_THROTTLE_FRAC = 0.5`) entlang des Ansteuerungsvektors (lokal transformiert). **Ankunft (`arrival_check(distance_m, rel_speed_mps, angle_rad)`):** (1) Distanz ≤ 500 m (`APPROACH_STOP_DISTANCE_M`), **ODER** (2) Distanz ≤ 2500 m (`APPROACH_FAR_ARRIVAL_DISTANCE_M`) UND Relativgeschwindigkeit ≤ 0,5 m/s (`APPROACH_ARRIVAL_REL_SPEED_MPS`) UND Bug-Winkel ≤ 5° (`APPROACH_ARRIVAL_ANGLE_DEG`) — WHY: Bedingung 1 liefert den sichtbaren Anflug-Radius, Bedingung 2 fängt „Schiff steht schon nahe am Ziel fast still" ab (damit der Autopilot nicht wieder wegbeschleunigt). **Abbruch (Kontrolle zurück an den Spieler):** manuelles `FlightInput` mit `thrust != 0` ODER `rotation != 0` (Null-Input = Schweben läuft weiter — Abbruch im Dispatch, derselbe Tick fliegt noch manuell), `CancelWarpCommand` (Ctrl+Space), Warp-/Align-Start (`handle_resolved_warp` — der Warp hat Vorrang), Zonen-Sprung/Sprungtor/Disconnect/Zerstörung. Anflug und Warp-Runtime sind **mutually exclusive**; endet der Anflug, wird der Registry-Eintrag entfernt und das Schiff bremst per Trägheitsdämpfer aus. **(3) Client:** `net.rs` `send_align_to_target(target, approach)` / `send_align_to_object(..., approach)`; `godot_bridge.rs` `align_to_target(entity_id: i64, approach: bool)` / `align_to_object(object_id: String, approach: bool)` reichen das Flag durch. **(4) GDScript:** `overview_panel.gd` NEU `_request_approach(row)` (~524; entity_id → `align_to_target(id, true)`, Kategorie „bookmark"/„obj:" → `align_to_object(name, true)`); `overview_row_list.gd`: Doppelklick → `_panel._request_approach(row)` (ersetzt den 6.59-`_request_warp(row, 0.0, true)`), Kontextmenü-Align-Einträge → explizites `false` (Timed-Align wie 6.8b), Kontextmenü-Warp-Einträge unverändert (Timed). **(5) Tests:** NEU Wire-Test `align_to_command_approach_flag_wire_format` (byte 16 = approach, false/true Round-Trip, 17 Bytes) + 7 Server-Tests (`arrival_check_pure_arrivalsbedingungen`, `approach_step_schub_zeigt_zum_ziel_mit_50_prozent`, `approach_command_startet_autopilot_ohne_warp_runtime`, `manuelles_flight_input_bricht_anflug_ab`, `cancel_warp_command_bricht_anflug_ab`, `warp_start_verwirft_laufenden_anflug`, `approach_step_ankunft_mendet_den_autopiloten`). **Gates:** `cargo fmt --all --check`, `cargo check --workspace`, `cargo clippy --workspace --all-targets` (0 Warnungen), `cargo test --workspace` — **288 passed / 0 failed über 17 Suiten** (Baseline 6.59 = 280, **+8**); `cargo build --workspace` + `scripts/check_gdextension.sh` Exit 0, „ERGEBNIS: GDExtension-Konfiguration ok." (Client-Debug-`.so` erzwungen neu verlinkt via `touch` + Rebuild — der Doctor vergleicht ALLE `crates/**/*.rs`+Manifeste gegen den `.so`-mtime, ein frische `fmt`/Server-Änderung sonst fälschlich „VERALTET"; Präzedenz v0.1.6.54/57); `godot --headless --path godot --quit-after 300` Exit 0, 0 `ERROR:` / 0 `SCRIPT ERROR:`. **Bewusst unverändert:** Warp-Runtime (`warp_runtime/`), Kontextmenü-Timed-Warps + -Aligns, `PROTOCOL_ID`-Change-Detector-Struktur, `warp_runtime/tick.rs`-Autopilot (6.8g); keine neuen Locale-Keys (kein neuer Text); glam-0.29-Konventionen (`.as_vec3()` statt `Vec3::from(DVec3)`, `forward.dot(dir).clamp(-1.0, 1.0).acos()` statt `.angle_to`); ein Commit.


## v0.1.6.59 — 30.12.2026 (Sofort-Sprung: Doppelklick auf Übersichts-Zeile teleportiert instant statt Timed-Alignflug — `instant: bool` an `WarpToCommand`/`WarpToPositionCommand`, Wire-Bump `PROTOCOL_ID` 6→7)

**Status: ✅ Abgeschlossen (Sofort-Sprung; Wire-Bump `PROTOCOL_ID` 6→7; alle Gates grün)** — Wunsch aus dem User-Playtest: Ein Doppelklick auf eine Zeile im Übersichts-Panel soll das Schiff **sofort an die Zielreichweite teleportieren** (Sofort-Sprung) statt den Timed-Alignflug (Ausrichten + Schub + Cruise) zu starten — der Timed-Warp bleibt das Kontextmenü-Verhalten. **(1) Wire:** Beide Commands bekommen `instant: bool` als ANHÄNGEFELD nach `range_m` (bincode-Bool, 1 Byte ohne Längenpräfix/Serde-Default — alle Konstruktionsstellen aktualisiert); `PROTOCOL_ID` 6→7 inkl. Change-Detector-Assert. **(2) Server (`net/warp.rs`):** `handle_warp_command`/`handle_warp_to_position` nehmen `instant` entgegen; Zweig `ctx.warp_mode == WarpMode::Instant || instant` — der Instant-Branch bucht **keine Energie** und erzeugt **keine Runtime**, verwirft aber einen alten laufenden Timed-Lauf aus `warp_runtimes` (der Tick darf die gesprungene Position sonst überschreiben); NEU `struct ResolvedWarpPlan { aim, seed, range_m, auto_warp, instant, label }` bündelt die Parameter für `handle_resolved_warp` (Clippy-Grenze `too_many_arguments` = 7, kein `#[allow]`); `dispatch.rs` reicht `instant` durch, `AlignToCommand` passt immer `false`. **(3) Client:** `net.rs` `send_warp_to_target(target, range_m, instant)` / `send_warp_to_position(position_m, range_m, instant)`; `godot_bridge.rs` `warp_to_target`/`warp_to_object`/`warp_to_position` mit `instant`-Parameter. **(4) GDScript:** `overview_panel.gd::_request_warp(row, range_m, instant: bool = false)` reicht das Flag an alle drei Bridge-Aufrufe weiter; `overview_row_list.gd`: Doppelklick → `_request_warp(row, 0.0, true)` (Sofort-Sprung an 0 m), Kontextmenü-Warp-Einträge → explizites `false` (Timed bleibt). **(5) Tests:** Wire-Tests aktualisiert (`WarpToCommand` Index-11-Test prüft `instant` an `len-1`; `WarpToPositionCommand` jetzt 37 Bytes mit `instant` bei `bytes[36..37]`, `false` Round-Trip); NEU `warp_instant_flag_im_timed_modus_springt_sofort` (Timed-Default; Instant-Sprung für beide Commands an `ranged_dropout_position`, keine Runtime, keine Abbuchung; `instant=false` startet weiterhin `Aligning`; Instant-Befehl verwirft laufenden Timed-Lauf); `tests/sector_aoi.rs`-Aufrufe angepasst. **Gates:** `cargo fmt --all --check`, `cargo check --workspace`, `cargo clippy --workspace --all-targets` (0 Warnungen), `cargo test --workspace` — **280 passed / 0 failed** (Baseline 279 + 1 neu); `cargo build --workspace` + `scripts/check_gdextension.sh` Exit 0 (Debug-`.so` per `cargo clean -p ragespace_client` + Rebuild relinkt — v0.1.6.57-Fallstrick: Server-Dateien neuer als die `.so` ⇒ Doctor meldet fälschlich VERALTET); `godot --headless --path godot --quit-after 300` Exit 0, 0 `ERROR:` / 0 `SCRIPT ERROR:`. **Bewusst unverändert:** `WarpMode::Timed` bleibt Default, Kontextmenü-Warps = Timed, keine neuen Locale-Keys, kein `.unwrap()`/`.expect()` im Produktionscode.


## v0.1.6.58 — 30.12.2026 (6.10-Spieltest-Fix — Doppelklick auf Übersichts-Zeile = Direktanflug: Platzhalter-Print durch `_request_warp(row, 0.0)` ersetzt; client-only, Wire byte-identisch)

**Status: ✅ Abgeschlossen (6.10-Spieltest-Fix — client-only, Wire byte-identisch, `PROTOCOL_ID` bleibt 6; alle Gates grün)** — Wunsch aus dem User-Playtest: Doppelklick auf einen Objekt-Eintrag im Übersichts-Panel soll das Schiff **ausrichten und Schub geben** — also Direktanflug zum Objekt. Der Doppelklick war ein bewusster Platzhalter (`overview_row_list.gd`: `print("... standard action to follow in a later prompt.")`). **Fix (1 Datei, netto +10 Z., 380 → 390 Z. < 400-Zeilen-Limit):** Im `MOUSE_BUTTON_LEFT`/`double_click`-Zweig von `_on_row_input` entfällt der Platzhalter-Print; die Zeile wird live nachgeschlagen (v0.1.6.10-Muster: explizites `var row: Dictionary = _model.row_by_id(row_id)` — altes Dictionary nicht im Handler binden; `_model` ist untyped, daher keine `:=`-Typinferenz). Leere Zeile = kein Ziel (No-op; Auswahl bleibt wie zuvor), sonst `_panel._request_warp(row, 0.0)` — **0 m = direkt am Ziel**, identische Semantik zum Kontextmenü-Eintrag `MENU_WARP_ZERO` (Kette seit v0.1.6.29: entity_id → `warp_to_target`, Kategorie "bookmark" → `warp_to_position`, "obj:" → `warp_to_object`, Erfolg → `warp_requested` → Warp-HUD "Warping to: <name>"). Der Server-Autopilot (seit v0.1.6.33, `warp_runtime/tick.rs`) übernimmt danach Ausrichten + Beschleunigen zum Ziel. **Auswahl bleibt erhalten:** `select_row` + `_refresh_selected` laufen vor dem Warp-Zweig unverändert (Highlight/Sichtbarkeit unangetastet). **Kein Doppel-Warp:** Godot meldet `double_click` nur beim 2. Klick des Paares (auch bei Dreifach-Klick-Folgen) — zusätzliche Sperre überflüssig (kommentiert). **Bewusst nicht angefasst:** `overview_panel.gd`/Bridge/Server (Kette existiert), RMB-Kontextmenü (Doppelklick ist zusätzliche Geste), `PROTOCOL_ID` bleibt 6, keine neuen Locale-Keys (kein neuer Text; Platzhalter-Print entfällt — gewollt). **Gates:** `cargo fmt --all --check`, `cargo check --workspace`, `cargo clippy --workspace --all-targets` (0 Warnungen), `cargo test --workspace` — **279 passed / 0 failed über 17 Suiten (exakter Baseline-Stand)**; `cargo build --workspace` + `scripts/check_gdextension.sh` exit 0; Headless `--quit-after 300` exit 0, 0 `ERROR:`-/`SCRIPT ERROR`-Zeilen; Selftests in getrennten Läufen (Gate-Protokoll v0.1.6.53; frischer Server pro Lauf via ServerLauncher): `RAGESPACE_OVERVIEW_SELFTEST=1` → `[OVERVIEW-SELFTEST] Fehler: 0` + `[OVERVIEW-CHROME-SELFTEST] Fehler: 0`, `RAGESPACE_RMB_SELFTEST=1` → `[RMB-SELFTEST] Fehler: 0`. **Offen (manuell):** Fenster-Lauf — Doppelklick auf Stations-/Tor-/Objekt-Zeile → Schiff richtet sich aus + Schub (Autopilot-Phasen im Warp-HUD sichtbar: Aligning/Accelerating …), HUD-Zeile "Warping to: <name>"; Abbruch wie bisher (Ctrl+Space oder neuer Warp-Wunsch).

## v0.1.6.57 — 30.12.2026 (Backlog net.rs-Zerlegung — `net.rs` (3158 Z.) 1:1 in das Submodul-Verzeichnis `net/` zerlegt: mod/runner/dispatch/sending/warp/hangar/stargate/snapshot; server-intern, Wire byte-identisch)

**Status: ✅ Abgeschlossen (net.rs-Zerlegung — reiner Code-Move ohne Verhaltenswechsel; server-intern, Wire byte-identisch, `PROTOCOL_ID` bleibt 6; alle Gates grün)** — Nach combat.rs (v0.1.6.54 Phase 3: 3114 Z. → `combat/`) wurde `crates/ragespace_server/src/net.rs` (3158 Z., größtes Modul des Servers) 1:1 in `crates/ragespace_server/src/net/` aufgeteilt (Muster analog `warp_runtime/` (`cb2316c`) + `combat/`): **`mod.rs`** (1303 Z. — davon nur 302 Z. Produktionscode: Modul-Doku mit Schnitt-Beschreibung, 7 `mod`-Deklarationen, `pub use runner::run` + Konstanten `TICK_HZ`/`TICK_DURATION`/`DEFAULT_BIND_ADDR`/`DEFAULT_MAX_CLIENTS`/`DEFAULT_SHIP_ID`, `StartWorldContent`, `ServerRunConfig`, `restore_player_account` — Reexporte/Konstanten halten ALLE `crate::net::…`-Pfade kompiliert OHNE Umstellung der Konsumenten (`admin.rs` `TICK_HZ`/`ServerRunConfig`, `main.rs` `run`/`ServerRunConfig` — wie combat-Reexports v0.1.6.54); der Rest ist der zentralisierte Test-Block), **`runner.rs`** (682 Z. — `run()` + Tick-Loop-Interne), **`dispatch.rs`** (498 Z. — `MessageContext`, `handle_client_messages`, `handle_raw_message`, `world_positions`), **`warp.rs`** (269 Z. — Warp-Handler-Kette: `handle_warp_command`/`handle_warp_to_position`/`handle_resolved_warp`/`resolve_warp_aim`/`warp_target_missing`/`warp_result_err`; die Warp-RUNTIME selbst liegt wie bisher in `warp_runtime/`), **`snapshot.rs`** (191 Z. — `step_all_ship_physics`, `broadcast_world_snapshot`), **`hangar.rs`** (190 Z. — `handle_hangar_transfer` + `item_unit_mass_kg`), **`sending.rs`** (106 Z. — `send_combat_result`/`send_warp_result`/`send_warp_telemetry`/`send_hangar_result` + `broadcast_admin_message`), **`stargate.rs`** (84 Z. — `STARGATE_DROPOUT_DISTANCE_M`, `stargate_dropout_seed`, `stargate_spawn_state`; keine Namens-Kollision mit `combat/stargate.rs` — anderes Modul, `pub(super)`-Grenzen) — gesamt 3323 Z. in 8 Dateien (+165 gegenüber 3158 durch Modul-Header, `mod`-Deklarationen und Doc-Kommentare); die Sichtbarkeit wurde innermodular auf `pub(super)` verkleinert. **Tests bewusst zentralisiert in `net/mod.rs`** (WHY-Kommentar vor Ort: Tests berühren mehrere Module zugleich — `combat/mod.rs`-Präzedenz); 21 `#[test]`-Funktionen — identisch in `net/mod.rs` und Backup (die „25“ des Prompts war eine Über-Zählung; nichts hinzugefügt, entfernt oder zusammengelegt). **450-Z.-Limit-Hinweis:** `runner.rs` (682 Z.) und `dispatch.rs` (498 Z.) überschreiten die 450-Z.-Regel, bleiben aber im ~700-Z.-Produktions-Budget des Prompts — `run()` ist monolithisch und ein Weiter-Zerschneiden würde den 1:1-Grundsatz verletzen; Follow-up-Kandidat für einen eigenen Prompt (hier bewusst nicht angefasst — kein Logik-Change ist in diesem 1:1-Task zulässig).

**1:1-Nachweis:** Backup vor Start `/tmp/net_v57_backup.rs`; normalisierter marker-basierter Block-Diff gegen das Backup (`pub(super) ` + Whitespace entfernt, Original-Import-Block und alter Test-Header explizit entfernt) → **Diff-Exit 0, 2984 = 2984 Zeilen**; Post-`cargo fmt`-Whitespace-gestrielter MD5-Vergleich: genau EIN 1-Byte-Unterschied (Byte 34209) = **rustfmt-Magic-Trailing-Comma** an der umgebrochenen `world_positions`-Signatur (Backup: einzeilig ohne Komma; nach fmt: Parameter zeilenumgebrochen mit Trailing-Komma) — semantisch identisch, `cargo fmt --all --check` grün. **Montage-Fehler gefunden & behoben:** 7 Modul-Head-Dateien fehlten Abschluss-Newlines → die erste Inhaltszeile klebte an der letzten Import-Zeile (`use …;/// doc…` — für `cargo check` unsichtbar, da ein Kommentar nach `;` valides Rust ist); per sed geteilt, `grep ";///"` → 0 Treffer in allen Modulen. **Gates:** `cargo fmt --all --check`, `cargo check --workspace`, `cargo clippy --workspace --all-targets` (0 Warnungen), `cargo test --workspace` — **279 passed / 0 failed über 17 Suiten (exakte Test-Baseline des Prompts)**; `cargo build --workspace` + `scripts/check_gdextension.sh` Exit 0 (die Debug-`.so` wurde per `cargo clean -p ragespace_client` + Rebuild verlinkt — 6.9e-Fallstrick: bei nur-Server-Änderung relinkt cargo die Client-Library nicht, Doctor meldet fälschlich VERALTET; Präzedenz v0.1.6.54); `godot --headless --path godot --quit-after 300` Exit 0, 0 `ERROR:` / 0 `SCRIPT ERROR:`. **Bewusst unverändert:** `warp_runtime/`, `start_world.rs`, `persistence.rs`, `admin.rs`, `grid_state.rs`, `warp_mode.rs`, `combat/`, Client-Crate/GDScript; `PROTOCOL_ID` bleibt 6; keine neuen `.unwrap()`/`.expect()`; ein Commit.

## v0.1.6.56 — 30.12.2026 (Roadmap 6.9e-Fix: HUD-Stacking — ZIELSENSOREN-Panel dynamisch unter dem System-Info-Panel gestapelt (info_panel_bottom_y() + 8 px) statt hartem offset_top; client-only, Wire byte-identisch)

**Status: ✅ Abgeschlossen (client-only; Roadmap 6.9e-Fix; `PROTOCOL_ID` bleibt 6 — Wire byte-identisch; alle Gates grün)** — Das 6.9e-System-Info-Panel (oben links, 24-px-Rand, v0.1.6.55) und das ZIELSENSOREN-Panel teilten sich denselben harten Anker (`offset_top = 24`) → Überlappung, sobald beide Panels sichtbar sind (6.9e hatte „ZIELSENSOREN-Panel unangetastet" vermerkt). **User-Option a:** System-Info bleibt oben verankert (24 px), ZIELSENSOREN stapelt sich dynamisch darunter. **(1) Stacking-Anker (`system_info_hud.gd`, 199 Z. < 200-Limit):** NEU Getter `info_panel_bottom_y()` als Single Source of Truth — Viewport-Unterseite der Info-Box (`_box.offset_bottom` = MARGIN_PX + 120 = 144 px; Fallback MARGIN_PX ohne `_box`); Header-Kommentar + zwei Ein-Zeiler + Farbtabelle umgebrochen (netto 0 Zeilen). **(2) Dynamisches Stacking (`cockpit_sensors.gd`, 158 Z.):** `build()` setzt nur noch `offset_left/right` (24/320 wie 6.12), dann NEU `_apply_stacking()`: Top = `info_panel_bottom_y() + STACK_GAP_PX (8)` ≈ **152 px**, Bottom = Top + `PANEL_HEIGHT_PX (244)` (Höhe unverändert zu 6.12: 268 − 24); `has_method("info_panel_bottom_y")`-Guard ⇒ ohne verdrahtete Referenz (altes `.so`) Fallback `PANEL_TOP_FALLBACK_PX (24)` = alter 6.9e-Anker. **(3) Verdrahtung (`cockpit_hud.gd` 431 Z. < 450, `main.gd` 1173 Z.):** NEU ungetypter Member `system_info_panel` in `cockpit_hud.gd`; `main.gd::_ready` setzt `cockpit_hud.system_info_panel = _system_info_hud` **vor** `$Hud.add_child(cockpit_hud)` (cockpit_hud `_ready` baut das Sensors-Panel, Referenz muss vorher existieren; Reihenfolge verifiziert ⇒ `_box` existiert, Sensors-Top ≈ 152 px). **Bewusst unverändert:** CanvasLayer 12, kein Re-Stack bei Trennung (toter Call entfernt), Info-Panel oben links 24 px. **Gates:** fmt/check/clippy (0 Warnungen)/test — **279 passed / 0 failed über 17 Suiten (Prompt-Baseline)**; build + `check_gdextension.sh` ok; Headless exit 0, 0 `ERROR:`/`SCRIPT ERROR:`, `[SYSINFO-SELFTEST] Fehler: 0`. **Offen (manuell):** Fenster-Lauf — Info oben 24 px, Sensors ~152 px, 8-px-Lücke, keine Überlappung (mit/ohne Ziel-Lock).

## v0.1.6.55 — 30.12.2026 (Roadmap 6.9e: System-Info-Panel — EVE-stil rahmenloses/transparents Info-Panel oben links: Katalog-Systemname, Security-Stufe + Klasse farbig, Zone, Sprungtor-Anzahl; Katalog-Feld `security_status` + drei Bridge-Getter; client-only, Wire byte-identisch)

**Status: ✅ Abgeschlossen (client-only + Katalog-Feld; Roadmap 6.9e; `PROTOCOL_ID` bleibt 6 — Wire byte-identisch; alle Gates grün)** — **(1) Katalog-Feld:** `StarSystemTemplate` bekommt `#[serde(default = "default_security_status")] pub security_status: f32` (Default 1.0 = High-Sec für alte/unbekannte Vorlagen — serde-Default-Muster wie `space_objects`, `templates.rs:38-43`); der Katalog ist server-lokal, das Feld bleibt auf dem Weg: KEIN Snapshot-/Wire-Change. RON-Werte (Balancing-Vorschlag, User kann ändern): `sol_alpha` 0.9 (High-Sec, Heimat), `tau_ceti` 0.4 (Low-Sec-Grenzzone), `sirius_prime` -0.1 (Null-Sec, Frontier); Katalog-Test pins die drei Werte, Test-Helfer `system()` erhält 1.0. **(2) Bridge:** drei `#[func]`-Getter in `godot_bridge.rs` (1394 → 1418 Z.) im `get_module_catalog`/OnceLock-Muster: `get_system_name(id)` (Katalog-Name, leer wenn unbekannt), `get_zone_name(id)` (sucht alle Systeme), `get_security_status(id)` (Rohwert ungerundet, Fallback 1.0). Kein Wire, kein Server-Pfad, keine Profil-Änderung. **(3) HUD (NEU `godot/scripts/system_info_hud.gd`, 199 Z. < 200-Limit):** Modul-Muster wie 6.9d (`.new()` → `add_child()` → `setup(main)`), baut sich per Code als Schwesterknoten des ZIELSENSOREN-Panels — CanvasLayer 12 (über Hud/Warp-Streaks, unter der Jump-Blende 100), VBoxContainer oben links mit 24-px-Rand (gleicher Anker wie das Sensors-Panel — Fenster-Lauf-Check!), rahmenlos/transparent (kein Stylebox-Rahmen), `MOUSE_FILTER_IGNORE`; Zeilen: Katalog-Name + Security-Stufe (`%.1f`, Security-Farbe), Klasse (High/Low/Null Sec via Locale, gleiche Farbe), Zonen-Name (verbirgt wenn leer), Sprungtor-Anzahl (1-s-Timer; `kind == "stargate"` + `system_id`-Filter über `get_space_objects()`; `has_method`-Guards wie `main_hud_controller`, altes `.so` = Panel aus). EVE-Sicherheitslogik als REINE Funktionen: `round_security` (0.0 → 0.0; 0 < x < 0.05 → 0.1; sonst kommerzielle Rundung — Godot `round()` rundet .5 von null weg), `security_class` (ROHWERT: High ≥ 0.45, Low > 0, Null ≤ 0), `security_color` (11-Stufen-Farbtabelle 1:1 aus dem Spec auf der GERUNDETEN Stufe); `-0.0`-Normalisierung für die Anzeige. Env-Selbsttest `RAGESPACE_SYSINFO_SELFTEST` (Muster 6.9d): 8 Checks, alle Spec-Cases inkl. Kaufmannsrundung 0.95 → 1.0 → #2C75E1. **(4) `main.gd`-Verdrahtung (1149 → 1170 Z.):** Preload-Const, Member `_system_info_hud`, `_ready`-Erzeugung (add_child VOR setup), Snapshot-Feed (`feed_snapshot` diffed system_id/zone_id), `_clear_ships`-Reset (Trennung). **(5) Locales:** 4 Keys in de/en (`hud.system_class_high/low/null`, `hud.system_gates`) nach `hud.system_current` — bewusst NICHT in `cockpit_locale_fallback.gd` (Präzedenz 6.9c/d: HUD-Keys liegen in keine Fallback-Datei). **Bewusst KEINE Änderungen:** 6.9d `system_name()`/`system.*`-Keys, Snapshot/Wire/Server-Logik, Sovereignty-/Fraktionszeile + Mond-/Körperzähler (out of scope), ZIELSENSOREN-Panel selbst. **Gates:** `cargo fmt --all --check` ✓, `cargo check --workspace` ✓, `cargo clippy --workspace --all-targets` **0 Warnungen**, `cargo test --workspace` **279 passed / 0 failed über 17 Suiten (exakte Baseline)**; `cargo build --workspace` + `check_gdextension.sh` → „ERGEBNIS: GDExtension-Konfiguration ok."; `godot --headless --path godot --quit-after 300` exit 0 mit **0 `ERROR:`/`SCRIPT ERROR:`** im Rohlog + `RAGESPACE_SYSINFO_SELFTEST=1` → „[SYSINFO-SELFTEST] Fehler: 0". **Offen (manuell, User):** Fenster-Lauf-Check (Transparenz/Position) — das Panel teilt den Top-Left-24-px-Anker mit dem ZIELSENSOREN-Panel; optische Überlappung/Layering im Fenster-Lauf verifizieren (Spec delegiert den Anker-Check bewusst dorthin, Präzedenz 6.9d).

## v0.1.6.54 — 30.12.2026 (Backlog-Cleanup nach 6.9 — Phase 1: Test-Harness-Fix, RMB- und OVERVIEW-Selbsttest im selben Prozess kombinierbar; Phase 3: combat.rs (3114 Z.) 1:1 in das Submodul-Verzeichnis `combat/` zerlegt; client-only bzw. server-intern, Wire byte-identisch)

**Status: ✅ Phase 1 abgeschlossen (Test-Harness-Fix; kein Feature-/Wire-/Szenen-Change, `PROTOCOL_ID` bleibt 6 — Wire byte-identisch; alle Gates grün)** — Der in v0.1.6.53 dokumentierte Vorbeat-Befund (`RAGESPACE_RMB_SELFTEST=1` + `RAGESPACE_OVERVIEW_SELFTEST=1` im SELBEN Prozess => die RMB-Zeilen-Wartung verhungert: „keine Zeilen nach 15000 ms", obwohl Live-Snapshots eintreffen) ist behoben — vorher auf HEAD reproduzierbar (Snapshots #30–#180+ live im Vorher-Log, 891 Pakete — lag also NICHT an der Verbindung), nach dem Fix 4/4 Verify-Läufe grün. **Ursache (drei Komponenten, per Code-Lesart + Vorher-Log bestätigt):** (1) Der Chrome-Selbsttest lässt Szenario 9 („Pin/✕ end-to-end") das Panel bewusst GESCHLOSSEN zurück; (2) `overview_panel.gd::_ready` führt nach dem Chrome-Selbsttest selbst `open_window()` + `close_window()` aus — ein Re-Open allein im Chrome-Selbsttest wäre somit wirkungslos; (3) `feed_snapshot()` hat ein Sichtbarkeits-Gate (`if not visible: return`) — geschlossenes Panel = keine Zeilen = der RMB-Zeilen-Wait verhungert. **Fix:** `overview_window_chrome_selftest.gd` (258 → 271 Z., unter dem 300-Z.-Limit): Nach Szenario 9 öffnet das Panel über denselben `_reopen()`-Pfad wie die Szenarien 2–4/8 wieder und setzt die Model-Zustände zurück (`menu_open=false`, Zeilen leer — analog `overview_model.gd::reset()`), damit der nächste Selbsttest in derselben Prozess-Session sauber startet. **Abweichung vom Prompt (2 statt 1 Datei, hier dokumentiert):** `overview_panel.gd` (531 → 540 Z.; bestehende Schuld > 450 — Split-Follow-up seit 6.6f dokumentiert) bekommt ein bedingtes Re-Open, wenn `RAGESPACE_RMB_SELFTEST` gesetzt ist — ohne diesen Zusatz-Edit würde das bestehende `close_window()` in `_ready` ein Re-Open im Chrome-Selbsttest sofort wieder zunichtemachen; das Einzel-Lauf-Verhalten bleibt unverändert. **Verify-Matrix (4/4):** RMB allein, OVERVIEW allein, BEIDE Flags als RMB+OVERVIEW und als OVERVIEW+RMB (je `--quit-after 300`, frischer Server pro Lauf) — jedes vorhandene Selbsttest-Label „Fehler: 0", 0 `SCRIPT ERROR`/`ERROR:` im Rohlog (6.9c-Lehre: Rohlog greppen, dem Zähler allein nicht trauen), keine verwaisten Serverprozesse. **Gate-Protokoll aktualisiert:** Der v0.1.6.53-Einzeiler („Selbsttests in **getrennten Läufen** (RMB allein; OVERVIEW+JUMP-SCREEN zusammen)") ist abgelöst — kombinierte Läufe sind wieder möglich und headless 4/4 verifiziert; Default bleibt der Einzel-Lauf pro Selbsttest, Kombis sind nun akzeptierte Alternative. **Gates:** Rust unverändert im Diff (4-Takt frisch nachverifiziert: fmt/check/clippy **0 Warnungen**, test **279/279** — 17 Suiten; Präzedenz v0.1.6.53), `cargo build --workspace` + `check_gdextension.sh` ok (ERGEBNIS: GDExtension-Konfiguration ok), `godot --headless --path godot --quit-after 300` exit 0 mit 0 `ERROR:`/`SCRIPT ERROR:`.

**Status: ✅ Phase 3 abgeschlossen (combat.rs-Zerlegung — reiner Code-Move ohne Verhaltenswechsel; server-intern, Wire byte-identisch, `PROTOCOL_ID` bleibt 6; alle Gates grün)** — `crates/ragespace_server/src/combat.rs` (3114 Z.) wurde 1:1 in das Submodul-Verzeichnis `crates/ragespace_server/src/combat/` aufgeteilt (Muster analog `warp_runtime/`): `mod.rs` (1674 Z. — davon nur ~362 Z. Produktionscode, der Rest `test_support`- + `tests`-Blöcke; Modul-Doc mit Schnitt-Beschreibung, `mod`-Deklarationen der 7 Submodule, Re-Exports `pub use errors::CombatError` + `pub use stargate::{resolve_stargate_target, stargate_target_position}` — die externen API-Pfade `CombatWorld`/`ZoneLocation`/`DEFAULT_*` bleiben unverändert in `mod.rs`), `state.rs` (343), `mining.rs` (268), `weapons.rs` (248), `snapshots.rs` (247), `stargate.rs` (241), `errors.rs` (212), `cloak.rs` (33) — gesamt 3266 Z. in 8 Dateien (+152 gegenüber 3114 durch Modul-Header, `mod`-Deklarationen und Doc-Kommentare); die Sichtbarkeit wurde innermodular auf `pub(super)` verkleinert (cloak: `GATE_CLOAK_MS`/`WEAPON_TIMER_MS`/`epoch_ms_now`/`cloak_remaining_ms_u32`; stargate: `find_space_object`; state: `spawn_wreck`). **1:1-Nachweis:** Block-Diff der verschobenen Funktions-/Konstanten-Blöcke gegen ein Backup der Originaldatei (unter Normalisierung von Leerzeilen, schließenden Klammern, `impl CombatWorld {`-Headern und Test-Block-Headern) — `cloak`/`errors`/`state`/`weapons`/`mining`/`snapshots` identisch; nur `stargate::find_space_object` weicht rein formatbedingt aus (4-zeilige generierte Fassung vs. 1-zeilig im Original — semantisch identisch, `cargo fmt --all --check` grün). **Gates:** `cargo fmt --all --check`, `cargo check --workspace`, `cargo clippy --workspace --all-targets` (0 Warnungen), `cargo test --workspace` — **279 passed / 0 failed über 17 Suiten (exakte Test-Baseline des Prompts)**; `cargo build --workspace` + `scripts/check_gdextension.sh` Exit 0 (die Debug-`.so` wurde per `cargo clean -p ragespace_client` erzwungen neu verlinkt: reiner Server-Change — die Client-Library bindet keinen Server-Code, die mtime-basierte Veraltungserkennung des Doctors hätte die neuen `combat/*.rs` sonst fälschlich als Indiz für eine veraltete `.so` gemeldet; Inhalt identisch) + `godot --headless --path godot --quit-after 300` mit 0 `ERROR:`/`SCRIPT ERROR:`. Kein Wire-/Profil-/`.tscn`-Change, keine `Cargo.toml`-Änderung.

## v0.1.6.53 — 30.12.2026 (Roadmap 6.9d: System-Wechsel-Feedback + Sprung-Sequenz — HUD-System-Zeile & „Systemwechsel"-Statuszeile aus Snapshot-`system_id`-Diff, 5-s-Schwarzblende-Platzhalter beim Sprungtor; client-only, Wire byte-identisch)

**Status: ✅ Abgeschlossen (client-only; Roadmap 6.9d; `PROTOCOL_ID` bleibt 6 — Wire byte-identisch; alle Gates grün)** — Der Sprungtor-Sprung (serverseitig seit 6.9a/b, Trigger seit 6.9c) bekommt jetzt Client-Feedback: das HUD nennt das aktuelle System und meldet Systemwechsel als Statuszeile, und der Sprung wird durch eine Schwarzblende-Platzhalter-Sequenz visuell überbrückt (User-Wunsch 30.12.) — Stand-in für die spätere Jump-Animation. **(1) HUD-System-Zeile & Systemwechsel-Statuszeile:** NEU `system_name(system_id)` in `main_hud_controller.gd` (313 Z.) — der Katalog trägt nur IDs (`assets_data/systems/*.ron`, keine Namen), also läuft der Anzeigename über den Locale-Key `system.<id>` (NEU `system.sol_alpha` „Sol", `system.tau_ceti` „Tau Ceti", `system.sirius_prime` „Sirius Prime" in de/en); `t()` gibt bei fehlendem Key den Key selbst zurück ⇒ Key-Echo-Erkennung fällt auf die rohe ID zurück (der Key wird nie als Name angezeigt). Statuszeilen-Priorität in `_update_hud` jetzt: Ablehnung (6.9c) > Systemwechsel (4-s-Fenster) > Proximitäts-Hinweis, danach die System-Zeile (`hud.system_current`, leer solange kein Snapshot da — Trennung: keine Zeile statt „System: "). `main.gd` (1084 → 1149 Z.): `_on_world_snapshot` diffed die `system_id` Vorher/Nachher (`_prev_system_id`-Spiegel) und setzt `hud.warp.system_change` mit 4-s-Fenster (exakt das `_warp_status`-Muster); WHY Skip bei `_prev_system_id == ""`: der erste (Connect-)Snapshot ist der Startzustand, kein Wechsel — sonst stünde beim Verbinden sofort „Systemwechsel: …" im HUD; `_clear_ships` (Trennung) setzt Spiegel + Statuszeile zurück (kein falscher Wechselschritt beim Wiederverbinden). **(2) Schwarzblende-Platzhalter (NEU `godot/scripts/jump_screen_controller.gd`, 196 Z.):** Vollbild-schwarzer `ColorRect` auf eigener CanvasLayer (`OVERLAY_LAYER = 100` — über Hud/Vignette/Warp-Streaks mit Layer 11), idempotent per Code gebaut (`_ensure_overlay`, `main.tscn` unangetastet), `MOUSE_FILTER_IGNORE` (die Blendung darf keine Klicks schlucken). Sequenz: Fade-in `FADE_MS = 600` → Halten bis `start + JUMP_SEQUENCE_TOTAL_MS (5000)` → Fade-out 600 — Gesamtlaufzeit 5,6 s (0,6 + 4,4 + 0,6; die Halte-Phase zieht die Fade-out-Zeit ab). **WHY Start bei Klick (nicht bei WarpResult):** der Server teleportiert bei `ActivateStargate` SOFORT (6.9a) — der Snapshot-Switch wäre vor dem Ergebnis-Eingang sichtbar, die Blendung muss also FRÜHER laufen als die Quittung; NEU `_on_jump_requested` in `main.gd` (das Panel-`jump_requested` geht nicht mehr direkt an `request_jump`): Doppel-Sprung-Schutz per `is_active()`, dann Sprunganfrage + `begin()`. Die Zeit-Semantik lebt in den State-Feldern (`_active`/`_start_ms`) als Autorität, `_process` ist die Zeitsicherheit, der Tween nur der Renderer (Handle-Disziplin: alten killen, bevor ein neuer startet) — so bleibt die Sequenz ohne laufenden Tween testbar und übersteht Tween-Kill/Pause. `abort()` endet hart (Server-Ablehnung bei konsumierter Quittung in `_on_warp_result`, Trennung in `_clear_ships`) — sonst bliebe der Screen bis zu 5,6 s dunkel, obwohl gar nicht gesprungen wurde. Verdrahtung im 6.8t/6.9c-Muster (`.new() → add_child() → setup(self)`, kein `class_name`). Env-Selbsttest `RAGESPACE_JUMPScreen_SELFTEST` (State-Felder als Autorität, Zeitsemantik ohne laufenden Tween: `begin()`-Zustand, `begin()`-No-op bei aktiv, `abort()`-Reset, `_process`-Ende nach Totalzeit, Haltephase). **(3) Overview-Filter nur testen + Locales:** der „nur Ziel-System"-Filter existiert seit 5.1 (`overview_model.gd`-Doku: „Objekte fremder Systeme werden übersprungen") — SPEC: „nur testen, nicht neu bauen": NEU Selftest-Probe füttert ZWEI Systeme (`gate_home` mit `system_id: "selftest"`, `gate_foreign` mit `"anders"`) → Fremd-Zeile gefiltert, Heim-Zeile vorhanden; `system_name`-Probe per `load()` (kein `preload` — die Test-Abhängigkeit soll keinen Parse-Zyklus riskieren) verifiziert „Sol" + Roher-ID-Fallback; Locale-Key-Vorhandensein um alle neuen Keys erweitert (de/en) + `cockpit_locale_fallback.gd` (`hud.warp.system_change`). **WHY-Befunde:** (a) `:=`-Parse-Fehler in `_on_warp_result`: `_stargate_jump_controller` ist ungetypt, die Methoden-Kette ist für den Compiler `Variant` — der inferierte Typ scheiterte; Fix explizite `: bool`-Annotation (Muster 6.8t/6.8s-Typannotationen, `main.gd:1110`). (b) **Vorbestehender** Selftest-Kombinations-Fehler (KEINE 6.9d-Regression — per Stash-A/B auf HEAD `1552093` 3/3 reproduziert): `RAGESPACE_RMB_SELFTEST=1` + `RAGESPACE_OVERVIEW_SELFTEST=1` imselben Lauf verhungern den RMB-Zeilen-Wait („keine Zeilen nach 15000 ms"), obwohl Live-Snapshots kommen; Verdächtiger: der Chrome-Selbsttest (Szenario 9 „✕ schließt") lässt das Panel geschlossen ohne Re-Open zurück ⇒ Gate-Protokoll: Selbsttests in **getrennten Läufen** (RMB allein; OVERVIEW+JUMP-SCREEN zusammen). Einzeilige Test-Hygiene-Fix-Empfehlung in `overview_window_chrome_selftest.gd` als Follow-up-Prompt (hier bewusst nicht angefasst — strikter Task-Scope). **Gates:** Rust unverändert (kein Crate-File im Diff — 4-Takt leerlaufend grün, Präzedenz v0.1.6.41/44; frisch nachverifiziert `cargo fmt --all --check` + `cargo check --workspace` = 0; Vorbeat: clippy 0 Warnungen, 279/279 Tests, Build + Doctor 0). Godot-Headless: RMB-Selbsttest allein **PASS** (`[RMB-SELFTEST] Fehler: 0`, 6.9c-Menü-Checks grün), OVERVIEW + JUMP-SCREEN-Selbsttests **alle `Fehler: 0`** (inkl. Chrome-Selbsttest), Plain-Lauf `--quit-after 300` → **0** `ERROR:`/`SCRIPT ERROR:` (`/tmp/rage_final_summary.txt`). **Offen (manuell):** Fenster-Lauf — Sichtabnahme der Schwarzblende-Sequenz (Fade bei Klick, harter Stopp bei Ablehnung, kein Doppel-Sprung).

## v0.1.6.52 — 30.12.2026 (Roadmap 6.9c: Sprungtor-Spiel-Trigger — RMB „Springen" in der Übersicht → `activate_stargate`, HUD-Proximitäts- & Ablehnungs-Statuszeilen; client-only, Wire byte-identisch)

**Status: ✅ Abgeschlossen (client-only; Roadmap 6.9c; `PROTOCOL_ID` bleibt 6 — Wire byte-identisch; alle Gates grün)** — Der Sprungtor-Sprung (serverseitig seit 6.9a/b vollständig) bekommt jetzt den Client-Trigger: Rechtsklick auf eine Stargate-Zeile im Übersichtspanel bietet unter dem 2,5-km-Jump-Gate „Springen" an, und das HUD zeigt Proximitäts-Hinweis sowie serverseitige Ablehnungen als Statuszeile. **(1) Kontextmenü-Trigger (`overview_row_list.gd`, 365 → 380 Z.):** NEU Konstante `MENU_JUMP := 103` + Signal `stargate_jump_requested(gate_id)`; der Menüeintrag (`overview.menu_jump`, ohne „bald"-Suffix — LIVE) erscheint nur bei `kind == "stargate"` und `dist_m <= DOCK_JUMP_GATE_M` (2,5 km); `_on_menu_action` dekodiert die Katalog-ID per `row_id.trim_prefix("obj:")` und emittiert. `overview_panel.gd` (522 → 531 Z.) forwardt als Signal `jump_requested`. **(2) Jump-Controller (NEU `godot/scripts/stargate_jump_controller.gd`, 161 Z.):** eigenes Modul wg. 450-Z.-Limit (Muster 6.8t: `.new() -> add_child() -> setup(main)`, kein `class_name`). `request_jump(gate_id)` ruft `network.activate_stargate` und markiert `_pending`; `handle_warp_result(success, message)` konsumiert das nächste `warp_result_received` WENN pending und klassifiziert Ablehnungen aus den Server-Display-Strings (`combat.rs`): `GateOutOfRange` — beide Distanzen per RegEx `(\d+) m > (\d+) m` parsen und lokalisiert mitechoen (`hud.warp.gate_out_of_range`); `WeaponTimerActive` — Restsekunden lokal gespiegelt aus `_main._last_fire_ticks_ms` + `WEAPON_TIMER_MS` (Runtime-Referenz auf main_hud_controller statt Preload — vermeidet den Preload-Zyklus; identische Näherung wie der 6.9b-Countdown, Autorität bleibt der Server); `GateTargetUnresolved` — nur Fehler-Log (Spec), die Server-Meldung bleibt in der generischen Zeile sichtbar; Rest (UnknownGate/GateNotInCurrentZone) — generische Zeile. `status_line()` mit 4-s-Fenster (Muster `_warp_status`), `reset()` bei Trennung. `main.gd` (1059 → 1084 Z.): Preload-Const/Member/_ready-Verdrahtung (nach dem Uebersichts-Panel, dessen Signal der Controller nutzt), Intercept in `_on_warp_result`, Reset im Trennungs-Pfad. **(3) HUD-Proximitäts- & Ablehnungs-Zeile (`main_hud_controller.gd`, 195 → 288 Z.):** NEU `GATE_GRID_RADIUS_M := 5000.0` (Sniff-Radius im Snapshot-Grid) + `GATE_JUMP_RANGE_M := 2500.0` (Spiegel des Server-Jump-Gates); `_stargate_proximity_text()` sucht das nächste Sprungtor im Grid und liefert `hud.gate_ready` bei `<= 2,5 km`, sonst `hud.gate_far` mit km-Text + `overview.range_2_5km`; Helper `_gate_km_text()`/`_to_f64_array()`. **Godot-4.8-API-Falle gefunden & behoben:** `PackedFloat64Array` hat KEIN `distance_to()` — der anfängliche Entwurf damit erzeugte einen Parse-Fehler, der main.gd komplett killte (906 Headless-Errors); ersetzt durch manuelle euklidische f64-Distanz (Muster `overview_model._distance_m`). **Priorität:** die Server-Ablehnungs-Zeile (`_stargate_jump_controller.status_line()`) verdrängt die Proximitäts-Hinweiszeile (explizite Fehler > allgemeine Tipps). **(4) Lokalisierung (Nutzer-Korrektur, Spec-treu):** `hud.gate_ready`/`hud.gate_far` NUR in `assets_data/locales/{de,en}.json` (de: „Sprungtor bereit — Springen über Übersicht (2,5 km)" / „Sprungtor in %s — nähere dich auf %s"; en analog) — sie rendern im selben `lines`-Block und die 6.9b-Präzedenz-Keys liegen ebenfalls nur in JSON; `hud.warp.gate_out_of_range`/`hud.warp.gate_weapon_timer` in JSON + `cockpit_locale_fallback.gd` (DE+EN — die `hud.warp.*`-Familie existiert dort bereits). **(5) Selbst-Tests erweitert:** `overview_model.gd`-Selbsttest: Stargate-Zeile (kind/Distanz/`obj:`-Präfix-row_id-Parsing); Locale-Key-Parität direkt gegen `LOCALES._tables` je Sprache geprüft (WHY: `t()` fällt pro Key auf DE zurück — EN-Parität könnte nicht durch `t()` laufen). NEU `_gate_jump_menu_assert()` in `overview_rmb_selftest.gd` (139 → 200 Z.): synthetische Stargate-Zeile (2000 m) → Menüeintrag ohne „bald"-Suffix, aktiv, `MENU_JUMP`-Id; Druck emittiert `stargate_jump_requested("selftest_gate_rmb")`; Negativtest: Stations-Zeile ohne „Springen". **Zweite 4.8-API-Falle IM TEST selbst gefunden & behoben:** `PopupMenu` hat kein `is_item_enabled()` — korrigiert auf `not is_item_disabled()` (der Script-Error hatte die restlichen Asserts still übersprungen; „Fehler: 0" wäre sonst grün durchgerutscht). **Gates:** `cargo fmt --all --check`/`check`/`clippy --all-targets` (0 Warnungen)/`test` — **279 passed / 0 failed** (keine Rust-Änderung — Leerlauf-Beweis); `cargo build --workspace` + `check_gdextension.sh` ok; Headless `--quit-after 300` → 0 `ERROR:`/`SCRIPT ERROR:`; `[OVERVIEW-SELFTEST] Fehler: 0`; `[RMB-SELFTEST]` **12/12 PASS** (7 Bestand + 5 neue 6.9c-Asserts), Fehler 0. **Hinweis Zeilenlimit:** `overview_panel.gd` (531) und `overview_model.gd` (565) lagen VOR diesem Task schon über dem 450-Z.-Limit (hier nur +9/+30) — eigener Refactoring-Prompt vorgemerkt (Präzedenz 6.8e-Hinweis). **Offen (manuell):** Fenster-Lauf — RMB auf Stargate-Zeile ≤ 2,5 km zeigt „Springen" und der Sprung funktioniert; HUD-Proximitätszeile; Ablehnungen (zu weit/Weapon-Timer) als Statuszeile.

## v0.1.6.51 — 30.12.2026 (Roadmap 6.9b: Sprungtor-Gate-Cloak — 60 s unsichtbar + unverwundbar — und Weapon-Timer — 60 s Sprungtor-Sperre nach eigenem PvP-Feuer; Wire-Bump `PROTOCOL_ID` 5→6)

**Status: ✅ Abgeschlossen (Roadmap 6.9b; `PROTOCOL_ID` 5 → 6; alle Gates grün)** — Ein Sprungtor-Sprung gewährt EVE-faithful **Gate-Cloak** (60 s absolute Invulnerability + Unsichtbarkeit), eigenes PvP-Feuer sperrt zudem das Sprungtor für **60 s** (Weapon-Timer) — Quellen: EVE-University „Timers" und „Stargates". **(1) Gate-Cloak (`crates/ragespace_server/src/combat.rs`):** NEU `GATE_CLOAK_MS = 60_000`; `Ship.cloak_until_ms: u64` (Epoch-ms, `0` = nie/abgelaufen); `is_cloaked(entity_id)` gilt als `epoch_ms_now() < cloak_until_ms`. `activate_stargate` setzt beim erfolgreichen Sprung `cloak_until_ms = jetzt + 60 s`. Cloak = **unsichtbar UND unverwundbar**: `fire_weapons` lehnt gecloakte Ziele mit `CombatError::Cloaked { entity_id }` ab (HP unangetastet); in `net.rs` werden gecloakte Schiffe **vor** `resolve_ship_collisions` übersprungen (kein Bump/Push-out, kein Kontaktschaden aus 6.8s — unsichtbare Schiffe dürfen nicht kollidieren). Der Cloak bricht **nur** bei eigenem Waffenfeuer ab (EVE „as long as you take no actions"; Bergbau bricht bewusst NICHT ab — 60 s sind kurz genug gegen Missbrauch). NEU `epoch_ms_now()` (`SystemTime`/`UNIX_EPOCH`, `map_or(0, …)` statt `expect`; eine degenerate Uhr vor 1970 liefert `0`, wodurch Cloak/Timer als abgelaufen gelten — Sicherheits-Seite: keine Invulnerability/Sperre durch kaputte Uhr). **(2) Weapon-Timer (`combat.rs`):** NEU `WEAPON_TIMER_MS = 60_000`; `Ship.last_aggression_ms: u64` (`0` = „nie gefeuert"-Sentinel, der die Sperre explizit überspringt — robust gegen degenerate Uhr und hält die bestehenden `activate_stargate`-Tests gültig). `fire_weapons` setzt bei Erfolg `last_aggression_ms = jetzt` und bricht den eigenen Cloak (`cloak_until_ms = 0`); das Ziel ist per Guard zwangsläufig ein ANDERES Schiff (PvP) — Bergbau/NPC-Treffer laufen nie durch `fire_weapons` und setzen KEINEN Timer (bewusst keine Anti-Funnel-Strafe). `activate_stargate` blockiert, solange `jetzt - last_aggression_ms < 60 s`, mit `CombatError::WeaponTimerActive`. **(3) Wire (`crates/ragespace_shared`):** `ShipSnapshot.cloak_remaining_ms: u32` (via `cloak_remaining_ms_u32` gesättigt bei `u32::MAX` — Sättigung statt Wraparound; nötig, damit auch FREMDSchiffe client-seitig versteckbar sind); `PROTOCOL_ID` 5 → 6 (`protocol.rs`), beide `ShipSnapshot`-Literale im Bincode-Roundtrip-Test nachgezogen. **(4) Client:** `godot_bridge.rs` reicht `cloak_remaining_ms` ins Entity-Dict durch; `ship.gd` versteckt die Schiffsdarstellung, solange `cloak_remaining_ms > 0`; `main.gd` verfolgt `_last_fire_ticks_ms` (bei erfolgreichem `fire_weapons` gesetzt, bei Disconnect zurückgesetzt); `main_hud_controller.gd` zeigt Cloak- und Weapon-Timer-Countdown-Zeilen (Konstante `WEAPON_TIMER_MS`); Locale-Keys `hud.cloak`/`hud.weapon_timer` in `assets_data/locales/de.json` und `en.json` (`%s`-Platzhalter, `locales.gd` formatiert via `text % args`). **(5) Tests (9 NEU, 0 failed):** `messages.rs` — Cloak-Roundtrip (0/Mittel/`u32::MAX`); `combat.rs` — `cloaked_ziel_verweigert_waffenbeschuss`, `is_cloaked_ist_die_grundlage_fuer_den_kollisionsskip`, `cloak_laesst_sich_ausheizen`, `eigenes_feuer_bricht_den_cloak_und_setzt_weapon_timer`, `snapshot_cloak_remaining_saturiert_bei_u32_max`, `weapon_timer_blockiert_sprungtor`, `weapon_timer_laesst_sich_ausheizen_und_sprung_gewaehrt_cloak`, `bergbau_setzt_keinen_weapon_timer`. **Bewusst NICHT übernommen:** EVE Session-Change-Timer (10 s Re-Jump-Sperre) — 60-s-Cloak + 12-km-Drop-out (6.9a) dämpfen Gate-Hopping bereits; Notiz für später. **Bewusste Eigenheit (EVE-Treue — KEIN Bug / Bewusstseins-Notiz):** Das EIGENE Schiff ist während des Cloaks unsichtbar (EVE „not appear visibly on grid"); die HUD-Countdown-Zeile `hud.cloak` ersetzt in dieser Zeit die visuelle Orientierung — beabsichtigte EVE-Treue, keine Fehlfunktion. **Gates:** `cargo fmt --all --check` leer; `cargo check`/`clippy --workspace --all-targets` **0 Warnungen**; `cargo test --workspace` alle grün (9 NEU); `cargo build --workspace` + `scripts/check_gdextension.sh` → „GDExtension-Konfiguration ok"; `godot --headless --path godot --quit-after 300` → **0 `ERROR:`/`SCRIPT ERROR:`** (dedizierter Server + Client, Log `/tmp/headless_69b.log`).

## v0.1.6.50 — 29.12.2026 (Roadmap 6.9a: Sprungtor-Ziel-Spawn mit EVE-Skalierung — deterministischer 12-km-Drop-out am Ziel-Tor + 2500-m-Jump-Proximity, server-only, Wire unverändert)

**Status: ✅ Abgeschlossen (server-only Feature + Kollisions-Korollar; Roadmap 6.9a; `PROTOCOL_ID` bleibt 5 — Wire byte-identisch; alle Gates grün)** — Ein Sprungtor-Sprung setzt die Physik nicht mehr auf den Zonen-Ursprung zurück, sondern spawnnt das Schiff deterministisch **exakt 12 000 m vor dem Ziel-Tor** (Zwilling des gesprungenen Tors) — EVE-Wert (EVE-University „Stargates": 12-km-Drop-out; WHY: Gate-Camp-Platz + Ladezeit + Sichtkontakt zum Zieltor). **(1) Ziel-Spawn (`server/src/net.rs`):** NEU `STARGATE_DROPOUT_DISTANCE_M = 12_000.0` (f64-Meter, Zwei-Ebenen-Regel); `stargate_dropout_seed(entity_id, gate_id, tick)` = FNV-1a-64 über `(entity_id, gate_id, tick / 60)` — der 2-Sekunden-Bucket (30 Hz) hält die Richtung pro Bucket stabil, variiert aber über Schiffe und Sprünge hinweg reproduzierbar (kein `rand`, keine Uhr-Zeit); `stargate_spawn_state(...)` spannt den Seed per SplitMix64 als gleichmäßig verteilte Richtung auf die volle Einheitskugel auf (z ~ U[-1,1], phi ~ U[0, 2π)), Position = Ziel-Tor-Position + Richtung × 12 km, die Schiffsnase (lokal `-Z`) zeigt direkt auf das Ziel-Tor, Geschwindigkeit/Winkelgeschwindigkeit null — reine Funktion von `(entity_id, gate_id, tick, target_gate_pos_m)`, reproduzierbar über Server/Client und Lade-Grenzen. Die `ActivateStargate`-Branch löst die Ziel-Tor-Position via `stargate_target_position` auf und überschreibt den Physik-Zustand mit `stargate_spawn_state` (die Warp-Runtime wird beim Systemwechsel weiterhin abgebrochen — 6.8b). NEU Rust-Tests decken die Kerneigenschaften ab: exakte Drop-out-Distanz `~12 km` (±1 m), das 2500-m-Proximity-Gate, Determinismus (derselbe Seed ⇒ dieselbe Richtung), Hin-und-zurück-Rundflug, Blickrichtung zum Zieltor. **(2) Jump-Proximity (`server/src/combat.rs`):** NEU `STARGATE_JUMP_PROXIMITY_M = 2_500.0` (f64, EVE-Jump-Proximity-Wert — darüber Annähern/Hand-Warp); `activate_stargate` verlangt, dass das Schiff höchstens 2500 m weit vom aktiven Tor steht, sonst `CombatError::GateOutOfRange`; das Ziel-Tupel muss im Katalog auflösen, sonst `GateTargetUnresolved` (komplette Ablehnung, kein halber Zonenwechsel). Der bestehende `CombatError::OutOfRange` bleibt f32 (Waffen-Reichweiten sind Sublight-Skala). **(3) Kollisions-Korollar (`shared/src/collision.rs`):** Sprungtore — wie schon Sterne — werden in `resolve_ship_collisions` jetzt übersprungen: ihr Standoff (Radius + 2,5 km = 2700 m bei `radius_m: 200`) ist größer als die 2500-m-Jump-Proximity, ein Push-out würde jedes Schiff zwangsläufig aus der Sprungreichweite drängen und Sprünge unmöglich machen. NEU Test `sprungtore_sind_keine_kollisions_hindernisse` (kein Push-out, kein Kontakt-Event bei 1000 m). **(4) Integrationstest (`server/tests/sector_aoi.rs`):** Der Hin-und-zurück-Rundflug-Test wurde an das neue Verhalten angepasst — vor jedem Sprung wird zum Tor heran-gewarpt (Instant, Landung < 2500 m, damit die Proximity-Prüfung besteht), Schritt 6 erwartet jetzt **exakt 12 000 m ± 1 m vor dem Ziel-Tor `GATE_BACK`** (statt der alten Ursprungs-Prüfung `position == [0;3]`), der Rück-Sprung legt A deterministisch 12 km vor `GATE_THERE` ab (neuer Schritt 8b) und sieht — anders als im Alt-Verhalten (Rückkehr an den Ursprung = co-loktiert mit B) — **nur sich selbst (count=1)**, weil B weit entfernt in einem anderen Grid liegt (AOI, `is_visible_to` ist grid-gebunden); die `system_id` ist wieder `sol_alpha` (Assert). NEU Schritt 9e testet die `GateOutOfRange`-Ablehnung („außer Reichweite"), wenn das Tor ~1,1e11 m entfernt liegt. **(5) Doku-only (`shared/src/messages.rs`, `shared/src/templates.rs`, `client/src/net.rs`, `client/src/godot_bridge.rs`):** Reine Kommentar-/Doku-Aktualisierungen, die die 2500-m-Proximity + den deterministischen 12-km-Drop-out beschreiben — keine Verhaltens-/Wire-Änderung; nebenbei der Autocorrect-Tippfehler „landslide" → „setzt" korrigiert (client `net.rs`, `templates.rs`). **Wire unverändert:** `PROTOCOL_ID` bleibt **5** (Change-Detector `assert_eq!(PROTOCOL_ID, 5)` grün), `WarpResult` byte-identisch. **Gates:** `cargo fmt --all --check`/`check`/`clippy --workspace --all-targets` (**0 Warnungen**)/`test --workspace` (alle Test-Binaries `ok … 0 failed`) → alle Exit-Codes 0; `cargo build --workspace` + `check_gdextension.sh` ok; `godot --headless --path godot --quit-after 300` → **0 `ERROR:`/`SCRIPT ERROR:`** (sauberer Start: godot-rust API v4.7.stable, Godot 4.8.stable, SpaceStructureRenderer-Selftest 4/4, Katalog ships=2 modules=3, example_mod geladen).

## v0.1.6.49 — 29.12.2026 (Roadmap 6.8t: main.gd-Refactoring — sechs Controller-Skripte als byte-identische Verbatim-Extrakte, 1432 → 1048 Zeilen)

**Status: ✅ Abgeschlossen (reines Code-Move-Refactoring — keine Feature-, Wire-, `.tscn`- oder Rust-Änderung, `PROTOCOL_ID` bleibt 5; alle Gates grün; Roadmap 6.8t)** — `godot/scenes/main.gd` wurde in sechs kohärente Controller aufgeteilt: `connect_controller.gd` + `ui_smoke_test.gd` (Phase 1, `fe33f8a`), `main_hud_controller.gd` (2a, `71202b1`), `flight_input_controller.gd` (2b, `ad486e2`, 170 Z.), `camera_orbit_controller.gd` (3a, `b36af95`, 111 Z.) und `space_objects_controller.gd` (3b, 262 Z. — Bergbau-Strahl, Ziel-Overlay, Klick-Targeting, `_ray_sphere`/`_hash01`/`_asteroid_*`/`_spawn_*`, Asteroiden-/Wrack-Sync). **Muster:** `preload`-Const (kein `class_name` — Regel), Member-`var`, `_ready`-Verdrahtung `.new() → add_child() → setup(self)` (Node zuerst in den SceneTree), Rückgriffe auf main.gd als `_main.`-Präfixe; alle Funktionskörper byte-identisch übernommen, `_process`-Reihenfolge unverändert, fünf Callsites umgelenkt. **3b-Spezifik:** 12 Funktionen (Zeilen 552–778) extrahiert; 21 `_main.`-Präfixe; explizite Typannotationen (`locked_id: int` ×2, `mouse_pos: Vector2`, `ray_origin`/`ray_dir: Vector3`) nötig, weil `_main.`-Ketten für den Compiler `Variant` sind; Lookbehind-Guard hält `_last_snapshot.get("asteroids", [])` als String-Literal intakt; deterministischer Hash-Fluss (Offsets 7/13/29 bzw. 3/11/29) unangetastet; `_find_entity_position`/`_lock_nearest_target`/`_nearest_target_id`/`_get_own_position` bleiben in main.gd (Cross-Referenzen). **Gates:** `cargo fmt --check`/`check`/`clippy` (0 Warnungen)/`test` (263 passed, 0 failed — der Ersterlauf panikte in `handshake_gegen_echtes_server_binary`, weil ein seit 16:23 laufender Alt-`ragespace_server` UDP-Port 5000 hielt; nach Kill des Altlast-Prozesses grün), Build + Doctor ok, Import ok, Headless `--quit-after 300` exit 0 mit 0 `ERROR:`/`SCRIPT ERROR:`, RMB-Selftest 7/7, OVERVIEW-Selftest Fehler 0, UI-Smoke exit 0.

## v0.1.6.48 — 29.12.2026 (Roadmap 6.8k: Skybox-Tiefe — Glow/Adjustment-Feinabstimmung, Sternfeld-Twinkle im bestehenden Material, HQ: 1-px-Sterngrößen + 3D-MSAA 4x — dome-frei)

**Status: ✅ Code-Fertig (Gates grün; Fenster-Lauf offen — Checkbox bleibt `[ ]`; Roadmap 6.8k)** — Fortsetzung des reverteten Skybox-Versuchs (v0.1.6.37: Umkehrkugel-Dome, Revert `2e65af9`), diesmal bewusst **ohne Dome und ohne zweite Panorama-Textur** (HQ-Addendum). **(A) `space_environment.gd` (91 → 126 Z.):** NEU benannte Konstanten mit WHY — `GLOW_HDR_THRESHOLD = 1.0` / `GLOW_HDR_SCALE = 0.1` (der 6.8j-Versuch hatte 0.85/0.3; ein Threshold unter dem Engine-Default 1.0 lässt auch glänzende Schiffsrumpf-Highlights aufleuchten — altes WHY aus dem Revert-Diff) + `ADJUSTMENT_SATURATION = 1.06` / `ADJUSTMENT_CONTRAST = 1.03` mit `adjustment_enabled = true` als Enabler (sonst No-op); `glow_intensity = 0.7` und `energy_multiplier = 0.85` unverändert (6.8h-Abnahme), kein `tonemap_mode`-Wechsel, kein neuer Knoten. **(B) `starfield.gd` (115 → 205 Z.) — Twinkle im bestehenden Material:** Inline-Shader (`Shader.new()` + Code-String, Muster `warp_fx.gd`, kein `load()` ⇒ kein Lade-Fehlerpfad): Vertex trägt die Phase pro Stern über MultiMesh-Custom-Data (`TIME * 2.2 + INSTANCE_CUSTOM.x * TAU`; deterministischer Sin-Hash der lokalen Position — statisch pro Stern, RGBA8-Quantisierung nur dort, nie auf dem Animationssignal), Fragment moduliert nur ALPHA stufenlos (`sin`, kein `floor`/`step`) mit harter Klemme `[0.55, 1.0]` (kein Stern verschwindet komplett); `render_mode unshaded, cull_disabled, blend_mix` = visuell deckungsgleich zum bisherigen deckenden Look; `TWINKLE_AMOUNT = 0.35` ⇒ Alpha ∈ [0.65, 1.0], einmalig beim Build eingespeist (kein Runtime-Setter). **HQ-1 (3D-MSAA):** `project.godot` NEU `[rendering]`-Abschnitt mit `anti_aliasing/quality/msaa_3d=2` — **Wert-Abweichung vom Addendum, belegt:** in diesem Godot-4.8-Build ist `msaa_3d` ein **Enum-Index** (Runtime-Property-Hint „Disabled (Fastest),2×,4×,8×" ⇒ 0/1/2/3), keine Stichprobenzahl — der Addendum-Wert 4 crashte mit „Index p_msaa = 4 is out of bounds (MSAA_MAX = 4)"; 4x ist hier Index **2** (per Runtime-Sonde verifiziert, Sonde danach gelöscht). WHY MSAA: subpixel Sterne (~9.9 m/px bei 1080p/75°-FOV, 7 km) + Dünngitter-Streaks; 4x Forward-MSAA ist auf dieser Szene (kein Deferred-/Post-Effekt-Stack) kostenlos. **HQ-2 (Sterngrößen):** `STAR_SIZE_MIN 4 → 10` / `STAR_SIZE_MAX 14 → 26` — min 10 m ⇒ ≥1 px selbst bei 7 km Schalenradius (~2.8 px bei 3 km); Mittelwert mitgezogen, damit das Feld nicht heller wirkt; `STAR_COUNT 1200` bleibt. **Bewusst unverändert (HQ-3-Nachweise):** Streak-Shader sampelt `SCREEN_TEXTURE` nativ (`filter_linear_mipmap`, keine Downsample-Ebene); `BG_SKY`-8K-Textur ohne Mip-/Komprimierungs-Zwischenschritt (Runtime-Load-Pfad 6.8h unangetastet); `follow_absolute_position`/Parallax-Lead (6.8l), `energy_multiplier`, `glow_intensity` unangetastet. **Godot-4.8-API-Gotcha (Runtime-Sonde):** MultiMesh kennt **kein** `custom_data_format`/`CUSTOM_DATA_FORMAT_*` — korrekt ist `use_custom_data = true` (**muss vor** `instance_count > 0` stehen, sonst Invalid-Assignment) + `set_instance_custom_data(i, Color(phase,0,0,0))`. **Gates:** Rust-4-Takt leerlaufend grün (keine Rust-Datei angefasst, Präzedenz v0.1.6.41/44); `godot --headless --path godot --quit-after 300` → 0 `ERROR:`/`SCRIPT ERROR:`/`WARNING` (`/tmp/headless_68k_v2.log`; sauberer Start + Shutdown „Beende Server"). **Look-Änderung (bewusst, im Fenster-Lauf zu bewerten):** Sterngrößen 10–26 m statt 4–14 m + 3D-MSAA 4x + Twinkle. **Offen (manuell):** Fenster-Lauf; Checkbox 6.8k bleibt `[ ]` bis dahin (HQ-Wirkung ist visuell).

## v0.1.6.47 — 29.12.2026 (Roadmap 6.8s: Server-Startwelt `Empty`, Schiff↔Objekt-Kollision mit Schaden, explizite Brake, zentriertes Warp-HUD mit Ziel-Zeile, Throttle-Reset)

**Status: ✅ Abgeschlossen (Fünf-Paket; Roadmap 6.8s)** — **(1) Server-Startwelt leer (`main.rs`):** Produktion startet mit `start_world: StartWorldContent::Empty` (kein Asteroiden-Feld mehr; Test-/Init-Stellen pinnen weiterhin `DefaultField`/`Landmarks`). **(2) Kollision mit Schaden (`collision.rs` NEU):** zustandslose `resolve_ship_collisions(&mut DVec3, &mut Vec3, &[SpaceObject]) -> Vec<CollisionEvent>` — Kugel-Kollision (Schiffsradius 12 m) gegen Himmelskörper mit Push-out + Tempo-Reduktion; Schaden ab `MIN_IMPACT_MPS = 10 m/s` mit `DAMAGE_PER_IMPACT_MPS = 2 HP/(m/s)` (linear zur Anpress-Geschwindigkeit); Server bindet ein über `combat.rs::apply_collision_damage` im Snapshot-Pfad (2 Tests: No-Ops + Zerstörung-spawnt-Wrack). **Sterne bewusst keine Hindernisse:** der `sol_alpha_star`-Exklusionsradius (~1,21e8 m) ist Warp-/Grid-Grenze, keine Oberfläche — WHY in `net.rs` (4b-ter) + Modul-Doku + Test `sterne_sind_keine_kollisions_hindernisse`. **(3) Explizite Brake (`physics.rs`):** `BRAKE_STOP_SECONDS = 2,5`; bei `thrust == 0` bremst das Schiff mit konstanter Dekleration (`inertia_damping × max_speed_m_s / BRAKE_STOP_SECONDS`; Fregatte: 85 m/s², Stopp aus 250 m/s in ~2,9 s) statt exponentiell gedämpft — 3 Tests (u. a. `wegfliegen_bremst_nicht_und_aendert_tempo_nicht`, `bremsen_stoppt_aus_hoechster_geschwindigkeit_in_kurzer_zeit`). **(4) Throttle-Reset (`main.gd`):** Root-Cause-Korrektur — `CONTROLS.get_axis_strength("joy_throttle")` wendet die Deadzone bereits an; der eigentliche Bug war das **Verharzen** von `_throttle` nach Tasten-Loslassen/Stick-Rücklauf in die Deadzone. Jetzt: ohne jede Schub-Eingabe (W/S los, Stick ruhend) => `_throttle = 0`, der Server-Bremse-Zustand greift; Ausnahme Mausrad-Modus (`wheel_controls_throttle`, Default aus — dort absolutes Setzen gewollt). **(5) Zentriertes Warp-HUD (`warp_hud.gd`):** Panel von Top-Center (`PANEL_TOP = 16`) auf Viewport-Mitte umgezogen, `PANEL_HEIGHT` 84 → 90 für die neue Ziel-Zeile; NEU `set_target(name)` + Zeile „Warp zu: <Name>“ (Locale-Schlüssel `hud.warp.target`, de + en); Ziel ist Teil der Anti-Flicker-Signatur (Redraw bei Zielwechsel ohne Telemetrie-Änderung); Zeilen-Slot fest reserviert (kein Layout-Sprung). `overview_panel.gd` sendet NEU `warp_requested(target_name)` aus allen drei Erfolgspfaden von `_request_warp` (Entität/Bookmark/Objekt), `main.gd` verdrahtet `_on_warp_requested` → `warp_hud.set_target()` und leert das Ziel beim Trennen; `warp_hud_selftest.gd` um Probe (6) erweitert (Ausgabeformat `[WARP-SELFTEST] Fehler: N` stabil, `PHASE_KEYS.size() == 5` unberührt, Locale-Vertrag für den neuen Schlüssel). **Doku-Sync:** `frigate_01.ron`-Kommentar zu `inertia_damping` (exponentielle Dämpfung → Bremszustand seit 6.8s), `templates.rs`-Feld-Doku + Physik-Modul-Doku (6.8s-Texte). **Bewusst unverändert:** Wire (`PROTOCOL_ID` bleibt 5), `controls_config.gd` (Bindings/Deadzone unverändert). **Gates:** `cargo fmt --all --check`/`check`/`clippy --all-targets` **0 Warnungen**; `cargo test --workspace` **alle Suiten grün** (shared 136, server 88+1, client 16+1, Integrationen 11 — inkl. der neuen Kollisions-/Brems-Tests); `cargo build --workspace` + `check_gdextension.sh` ok; `godot --headless --path godot --quit-after 300` → 0 `ERROR:`/`SCRIPT ERROR:` + `[WARP-SELFTEST] Fehler: 0` (`/tmp/rs_gates47_log.txt`). **Offen (manuell):** Fenster-Lauf mit **Neustart** (neues Server-Binary!) — Kollisionsschaden an Planeten/Mond, Brake-Stop nach Tasten-Loslassen, zentriertes Warp-HUD mit Ziel-Zeile, Throttle-Reset per Tasten/Joystick.

## v0.1.6.46 — 29.12.2026 (Roadmap 6.8r: Testobjekte Sonne/Station entfernt — maßstabsgetreue Himmelskörper + beobachter-relative Struktur-Platzierung)

**Status: ✅ Abgeschlossen (Feature auf Nutzerwunsch; Roadmap 6.8r)** — Nutzeranfrage: **„entferne die testobjekte für sonne und station, erstelle maßstabsgetreue objekte für Planeten und Monde“** + Screenshot-Frage nach Objekten, die beim Flug „immer auf der gleichen Position am Schiff bleiben“. Diagnose: der Stations-Platzhalter stand auf lokal (0,0,0) = Schiff-Spawnpunkt (6.1c-Anker „erste Station des Systems“, dokumentiertes Artefakt) und der 6.1b-Celestial-Renderer heftete alle Himmelskörper als gleich-große Sky-Proxye bei 4000 m an die Kamera (translations- und rotationsfest, Beobachter = Systemzentrum → `FALLBACK_DIRECTION`). **Umsetzung (Nutzer-Wahl: Option a — alles maßstabsgetreu):** `celestial_renderer.gd` neu geschrieben (285 Z.) — die Katalog-Körper (Sonne, Planeten, Monde) stehen jetzt **1:1 maßstabsgetreu** an ihrer wahren Position (`position_m_f64` − Beobachter, explizite f64-Subtraktion → f32) mit **wahrem Katalog-Radius**; der Beobachter ist die absolute Schiffsweltposition aus dem Snapshot-`origin_m` (6.8i Floating Origin), eingespeist per neuem `set_observer_position_f64()`; `update()` zieht pro Frame nach (echte Parallax beim Flug) + Eigenrotation; Sonne = HDR-emissive Scheibe + Korona, Planeten = Katalog-Farbe (shaded, Tag-/Schattenseite), Monde = Grau, Ringe bei `has_rings` erhalten; Kamera-Heftung, `set_camera`, `FALLBACK_DIRECTION` und die Winkel-Floors entfallen. `space_structure_renderer.gd`: Strukturen + Gürtel beobachter-relativ platziert (Anker nur noch als Gürtel-Skip-Regel), pro Frame nachgezogen — die Station steht an ihrer echten Position (~3 km vom Spawn) und zieht parallaxenrichtig vorbei. `main.gd`: `origin_m`-Speisung beider Renderer im Snapshot-Handler. `main.tscn`: Kamera-Fernebene 20 000 → 1e6 m (Härtung, s. unten). **Bewusst unverändert:** Rust/Wire (`PROTOCOL_ID` bleibt 5), `.ron`-Kataloge, Beleuchtung (DirectionalLight „Sun“ mit fester Richtung bleibt die Lichtquelle — Limitierung dokumentiert), Starfield. **Gates:** Godot-only — `godot --headless --path godot --quit-after 300` → 0 `ERROR:`/`SCRIPT ERROR:` (Selbst-Test 4/4 OK, Snapshot empfangen, Spawn ~3 km von der Station); Rust-4-Takt leerlaufend grün (keine Rust-Datei angefasst, Präzedenz v0.1.6.44). **Offen (manuell):** Fenster-Lauf — keine Objekte mehr kamera- oder schiffsfest verankert; Sonne/Planeten/Monde an echter Position und Größe (Sonne aus der Spawn-Nähe als kleine Scheibe ~0,2°), Stations-Platzhalter ~3 km vor dem Spawn. Checkbox 6.8r bleibt `[ ]` bis der Fenster-Lauf besteht (Präzedenz 6.8g/h/i/j/l/m/p/q).

**Härtung (Fenster-Test, gleicher Tag):** Zwei Folgeregelungen aus dem Fenster-Lauf: (1) Godots Light-Culler (`create_frustum_points`) wird bei far/near ≳1e8 numerisch singulär — bei far=5e11 (Verhältnis ~1e13) renderte die GESAMTE Szene nicht mehr (Nutzerreport „keine Objekte mehr sichtbar“; A/B im Fenster-Lauf: far=1e7 → ~54 Fehler/s, far=1e6 → 0). `main.tscn` bleibt daher bei far=1e6. (2) Die 1e10–1e11-m-Katalogdistanzen passen in kein sinnvolles far — `celestial_renderer.gd` komprimiert Körper jenseits `PROXY_SHELL_M` (300 km) auf die Schale: Richtung exakt (echte Parallax als Richtungsänderung), Winkelgröße exakt (Root-Scale = Radius × Schale/Distanz); innerhalb der Schale (Annäherung < 300 km) greift die wahre Position zurück. Die Radius-Skalierung sitzt jetzt auf dem Root-Knoten (Korona/Ringe in Root-Radius-Einheiten). Fenster-Verifikation: `--write-movie` (25 s) → 0 Culler-Fehler, Schiff/Station/Tradelane-Ring/Panorama/HUD sichtbar, Snapshots #1–#690; Headless-Gate erneut 0 Errors. Zwischenhärtung a6716dd (gleicher Tag): keine Himmelskörper ohne Snapshot-Beobachter — vorher stand die Sonne (Katalog-(0,0,0)) im Szenen-Ursprung = in der Kamera (weißer Schleier). **Abnahme: Nutzer „passt alles“ — Checkbox 6.8r auf `[x]`.**

## v0.1.6.45 — 29.12.2026 (Roadmap 6.8q: Vollschub-Rampe 0 → 250 m/s in 5 s — `max_thrust_n` 600 kN → 6 MN)

**Status: ✅ Abgeschlossen (Tuning; Roadmap 6.8q)** — Nutzerwunsch nach dem 6.8p-Fenster-Lauf: **„Dauer von 0 m/s – Vollschub soll 5 sec betragen“**. Bisherige Rampe: a = F/m = 600 kN / 120 t = 5 m/s² → **50 s** bis `max_speed_m_s` = 250 m/s. **Fix — reine Tuning-Änderung in `assets_data/ships/frigate_01.ron`:** `max_thrust_n` 600 000 → **6 000 000** (6 MN) → a = **50 m/s²**; da seit 6.8p unter Schub keine Lineardämpfung wirkt, gilt t = v/a = 250/50 = **exakt 5 s** vom Stillstand auf Tempo (ohne Schub bremst der Dämpfer unverändert ab, τ ≈ 1,2 s). Kein Code-/Wire-Change (`PROTOCOL_ID` bleibt 5); keine Tests pinnten den alten Schub-Wert (geprüft: `fitting.rs`/`templates.rs` prüfen nur Struktur/IDs) — die Physik-Test-Plausibilität in `drei_sekunden_vorwaertsschub_erreicht_die_soll_position` wurde nachgezogen (nach 3 s Volllast jetzt v ≈ 150 m/s statt 15 m/s, Strecke ≈ 225 m; `reference_3s_forward` rechnet mit den Template-Werten automatisch mit). Nebenbefund: 50 m/s² entspricht exakt dem Autopilot-Schub `ALIGN_THRUST_ACCEL_MPS2 = 50,0` aus 6.8g — manuelles Fliegen und Warp-Autopilot beschleunigen jetzt konsistent. **Gates:** `cargo fmt --check`/`clippy --all-targets` **0 Warnungen**; `cargo test --workspace` **247/247** (0 failed); `cargo build --workspace` + `check_gdextension.sh` ok; `godot --headless --path godot --quit-after 300` → 0 `ERROR:`/`SCRIPT ERROR:` (`/tmp/headless_68q.log`). **Offen (manuell):** Fenster-Lauf mit **Neustart** (neues Server-Binary **und** geänderte `.ron` — beide werden erst beim Serverstart gelesen) — W gedrückt: 250 m/s nach ~5 s statt ~50 s; loslassen: sanftes Abbremsen. Checkbox 6.8q bleibt `[ ]` bis der Fenster-Lauf besteht (Präzedenz 6.8g/h/i/j/l/m/p).

## v0.1.6.44 — 29.12.2026 (Roadmap 6.8o-Followup: Kamera-Lag bei Schub wieder abgeschaltet — Verfolgekamera reiner Lock)

**Status: ✅ Abgeschlossen (Anpassung auf Nutzerwunsch; Roadmap 6.8o-Followup)** — Im 6.8o-Fenster-Lauf bat der Nutzer: **„Kamera-Lag bei Schub wieder abschalten“**. **Revert (`main.gd`):** die in v0.1.6.42 (6.8o) eingebauten Konstanten `CAMERA_SPEED_LAG_S = 0,35` / `CAMERA_SPEED_LAG_MAX_M = 45,0` samt Doku-Block und der Lag-Block in `_update_chase_camera` (`lag_m` gegen den Flugvektor) wurden vollständig entfernt — an ihrer Stelle ein WHY-Kommentar (nicht backen: Motion-Cues kommen aus Landmarken/Starfield, 6.8m). Die Verfolgekamera ist damit wieder ein reiner Lock auf die Schiffshinterkante (exponentielle Glättung unverändert). **Bewusst unverändert:** alle übrigen 6.8o-Teile (Spawn ~3 km neben `sol_alpha_station`, `ShipPhysicsState.position` als f64), der 6.8p-Physik-Fix (Lineardämpfung nur ohne Schub — 250 m/s), Orbit-Kamera, Rust/Wire (`PROTOCOL_ID` bleibt 5). **Gates:** Godot-only — `godot --headless --path godot --quit-after 300` → 0 `ERROR:`/`SCRIPT ERROR:` (`/tmp/headless_68p2.log`); Rust-4-Takt leerlaufend grün (keine Rust-Datei angefasst, Präzedenz v0.1.6.41). **Offen (manuell):** Fenster-Lauf (reine GDScript-Änderung — Spielneustart genügt, Server-Binary unverändert zu 6.8p) — Kamera bei Schub wieder ohne Nachzug; Checkbox 6.8o-Followup bleibt `[ ]` bis der Fenster-Lauf besteht (Präzedenz 6.8g/h/i/j/l/m).

## v0.1.6.43 — 29.12.2026 (Roadmap 6.8p: Trägheitsdämpfer wirkt nur ohne Schub — max. Schub erreicht jetzt `max_speed_m_s`)

**Status: ✅ Abgeschlossen (Physik-Bugfix; Roadmap 6.8p)** — Nutzerreport beim 6.8o-Fenster-Lauf: „der max Schub mit W ist 6 m/s — dieser Wert soll dem Max-Wert des Schiffes entsprechen“. **Root-Cause:** `step_ship_physics` (Schritt 4, `physics.rs`) dämpfte die Lineargeschwindigkeit **kontinuierlich, auch unter Schub** (`v *= 1 − inertia_damping·dt`; Fregatte `frigate_01`: `mass_kg = 120 000`, `max_thrust_n = 600 000` → a = 5 m/s², `inertia_damping = 0,85`). Die resultierende Endgeschwindigkeit ist a/d ≈ **5,9 m/s** — exakt der beobachtete Wert; das strikte Limit `max_speed_m_s = 250 m/s` aus Schritt 5 (`clamp_length_max`) wurde deshalb **nie** erreicht. Die `.ron`-Doku von `inertia_damping` sagt selbst „0,85 = sanfte Dämpfung der Geschwindigkeit **ohne Schub**“ — der Code wich von der dokumentierten Asset-Semantik ab. **Fix:** In Schritt 4 wird die Lineargeschwindigkeit jetzt nur bei `thrust == Vec3::ZERO` gedämpft; `angular_velocity` bleibt **kontinuierlich** gedämpft (nach Input-Stopp muss die Rotation abbauen — der Trägheitsdämpfer bremst Drehen weiterhin). Ergebnis: mit W (Volllast) beschleunigt das Schiff mit 5 m/s² bis 250 m/s (≈ 50 s bis Limit; Cruise-Boost `speed_multiplier` wirkt unverändert darauf); ohne Schub bremst der Dämpfer weiterhin sanft ab (τ ≈ 1,2 s — Test `traegheitsdaempfer_bremst_ohne_schub_ab` deckt das ab). **Doku-Sync:** Modul-Doku Schritt 4 in `physics.rs` und das Feld-Doku von `templates.rs::inertia_damping` auf die neue Semantik nachgezogen. **Tests:** `reference_3s_forward` (unabhängige f64-Referenzintegration) rechnet jetzt ungedämpft — nach 3 s Volllast v = 15 m/s, Strecke ≈ 22,5 m; die Plausibilitäts-Assertions in `drei_sekunden_vorwaertsschub_erreicht_die_soll_position` entsprechend nachgezogen (v ≈ 15 m/s ± 0,5, Strecke < 30 m). Clamp-Test (`fast_test_ship` ohne Dämpfung), Dämpfungs-Test (ohne Schub) und Rotations-Test unverändert. **Gates:** `cargo fmt --check`/`clippy --all-targets` **0 Warnungen**; `cargo test --workspace` **247/247** (0 failed); `cargo build --workspace` + `check_gdextension.sh` ok; `godot --headless --path godot --quit-after 300` → 0 `ERROR:`/`SCRIPT ERROR:` (`/tmp/headless_68p.log`). **Bewusst unverändert:** keine `.ron`-Änderung (`inertia_damping = 0,85` bleibt — die Semantik war falsch implementiert, nicht falsch gewählt), Wire/Protokoll (`PROTOCOL_ID` bleibt 5), Client/GDScript (Throttle-Rampe W/S unangetastet), Camera-Lag-Konstanten aus 6.8o (das Cap 45 m wird jetzt erstmals erreichbar). **Offen (manuell):** Fenster-Lauf mit **Neustart** (neues Server-Binary!) — W gedrückt: Geschwindigkeit steigt deutlich über die bisherigen 6 m/s und läuft über ~50 s auf 250 m/s; loslassen: sanftes Abbremsen; 6.8o-Abnahme (Spawn neben Station, Kamera-Lag) bleibt mit diesem Lauf kombinierbar. Checkbox 6.8p bleibt `[ ]` bis der Fenster-Lauf besteht (Präzedenz 6.8g/h/i/j/l/m).

## v0.1.6.42 — 29.12.2026 (Roadmap 6.8o: Spawn-Versatz neben der Raumstation (`ShipPhysicsState.position` → f64) + Kamera-Lag bei Schub)

**Status: ✅ Abgeschlossen (Spawn-/Kamera-Inkrement; Roadmap 6.8o)** — Nutzerreport nach dem 6.8m/6.8n-Fenster-Lauf: „Distanzen aktualisieren, Schiff bleibt trotzdem fix im Zentrum“ + „es hat vor 6.8h noch geklappt“. Diagnose: seit 6.8i ist die Szene schiff-zentriert (Floating Origin — eigener Knoten fest auf `(0,0,0)`, Welt zieht um), die Verfolgekamera ist ein Lag-loser Lock; vor 6.8h lief die Szene in absoluten Weltkoordinaten (Kamera hing bei Schub hinterher). Zusätzlich blieb offen: das Schiff spawnnt bei `(0,0,0)` = exakt im Zentrum von `sol_alpha_star` → Overview „Stern 0 m“, `celestial_renderer` fällt in `FALLBACK_DIRECTION` (Sonne immer gleiche Screen-Richtung). Vom Nutzer gewählt: **„Spawn-Versatz nahe der Raumstation & Kamera-Lag bei Schub“** (Starfield-Streaming nicht gewählt; Optionswechsel „Stern-Position verschieben“/„Celestial-Beobachter“ entfallen — der Stern liegt schlicht nicht mehr am Beobachter). **(1) `ShipPhysicsState.position: Vec3 → DVec3` (f64, `physics.rs`):** Zwei-Ebenen-Regel (ROADMAP Z. 155: Welt-/Navigationskoordinaten in f64-Metern) — bei Anker-Distanzen ~3,3e10 m (Raumstation) quantisiert f32 mit ULP ≈ 2–4 km; die Tick-Verschiebung liegt aber bei ~0,1 m (6 m/s @ 60 Hz) → die Position würde komplett einfrieren. `step_ship_physics` akkumuliert jetzt `state.velocity.as_dvec3() * f64::from(dt)`; Velocity bleibt f32 (sublight ≤ 250 m/s, kein Präzisionsproblem). Konsumenten umgestellt: `net.rs` (`world_positions` → `HashMap<EntityId, DVec3>`, Snapshot-Encoder nutzt die f64-Komponenten direkt, Warp/AOI), `combat.rs` (Reichweiten-Checks), `grid_state.rs` (`resolve_grid` bekommt die Position direkt — kein `DVec3::from`-Roundtrip mehr), Test-Helper. **Wire unverändert:** `position_m_f64` war seit 6.8i schon f64 (`PROTOCOL_ID` bleibt 5) — aber das Server-Binary ist neu zu bauen/starten! **(2) Spawn neben der Station (`start_world.rs`, 147 → 243 Z.):** NEU [`start_world::START_SPAWN_OFFSET_M`] = 3 000 m und [`start_world::spawn_position_m(catalog)`] — ~3 km radial außerhalb des Zentrums der ersten Station mit echtem Anker-Grid **im Startsystem** (`catalog.systems.get(crate::combat::DEFAULT_SYSTEM_ID)`). WHY Startsystem statt Gesamt-Katalog: beim Testen entdeckte die „erste Station im Katalog“ (BTreeMap-Order) die Sirius-Station (~8,2e10 m) zieht — Schiff + Landmarken wären im falschen Anker-Grid gelandet (AOI-Test: 0/12 sichtbar); Fix in `spawn_position_m` UND in beiden Tests (`.get(DEFAULT_SYSTEM_ID)`). `net.rs`: der Join-Spawn (`StartWorldContent::Landmarks`) setzt `state.position = spawn_position_m(&catalog)` (Fallback: Nullort, wenn der Katalog keine Station hat); `combat.rs::with_start_landmarks` verankert die 12 Landmarken um denselben Anker (`anchor + position`) — die 800-m-/3-km-Schalen liegen damit innerhalb des 25-km-Stations-Grids → Station + Landmarken sind ab dem ersten Tick AOI-sichtbar. **(3) Kamera-Lag bei Schub (`main.gd::_update_chase_camera`):** NEU `CAMERA_SPEED_LAG_S = 0,35` und `CAMERA_SPEED_LAG_MAX_M = 45,0` — die Wunschposition wird gegen den Flugvektor gezogen: `lag = min(speed · 0,35, 45)` m, Wunschposition −`velocity.normalized() · lag`, dann der bestehende exponentielle Lerp/Slerp (Rate unverändert). Motion-Cue wie vor 6.8i (Kamera-Hinterherziehen), jetzt in der schiff-zentrierten Szene: bei 6 m/s ~2 m, bei vollem Schub (250 m/s) das Cap 45 m; Orbit-Kamera bleibt bewusst ein Lock (Zoom/Ring-Handling unverändert). **Tests (+1):** `start_world.rs` — `spawn_position_3km_vom_stationszentrum_und_weg_vom_stern` (exakt ±1 m von `START_SPAWN_OFFSET_M` vom Stations-Zentrum, >1e9 m vom Sonnen-Zentrum, alle 12 Landmarken innerhalb des 25-km-Stations-Grids); `combat.rs` — der AOI-Landmarken-Test beobachtet jetzt ab Start-Position (Stations-Grid) statt aus dem Nullort (DeepSpace). **Gates:** `cargo fmt --check`/`clippy --all-targets` **0 Warnungen** (zwei Fundstücke im Lauf: ungenutzter Import → vollqualifiziert; `useless_conversion` in einem Test); `cargo test`: server+shared **230/230** + client-lib **16/16** grün — `handshake_gegen_echtes_server_binary` aktuell environmental blockiert (laufende Spiel-Session hält UDP-Port 5000, „Address already in use“; Präzedenz 6.8m — bei freiem Port erneut laufen lassen); `cargo build --workspace` + `check_gdextension.sh` ok (Client-`.so` hängt nur an shared/client — beide aktueller als die Library; Doctor grünt nach Touch, weil das Skript stur alle `crates/**/*.rs` gegen die `.so`-mtime prüft); `godot --headless --path godot --quit-after 300` → 0 `ERROR:`/`SCRIPT ERROR:` (`/tmp/headless_68o.log`). **Bewusst unverändert:** Wire/Protokoll (`PROTOCOL_ID` 5), `.ron`-Kataloge (Station/Stern/Spawn-Config), `celestial_renderer.gd` (`FALLBACK_DIRECTION` bleibt für Katalog-Systemzentren globig gültig), Starfield-Streaming (Nutzer-Option a — auf später verschoben), Warp-Flow. **Offen (manuell):** Fenster-Lauf mit **Neustart** (neues Server-Binary!) — Spawn ~3 km neben `sol_alpha_station` (Station + 12 Landmarken sofort sichtbar statt „Stern 0 m“), Stern-Distanz startet bei ~3e10 m, Sonne ändert beim Fliegen ihre Screen-Richtung (echte Richtung statt Fallback), Kamera zieht bei Schub sichtbar hinterher; Checkbox 6.8o bleibt `[ ]` bis der Fenster-Lauf besteht (Präzedenz 6.8g/h/i/j/l/m). 6.8m/6.8n damit auf `[x]` (Nutzer-Bestätigung im Fenster-Lauf).

## v0.1.6.41 — 29.12.2026 (Roadmap 6.8n: Overview-Distanz-Freeze behoben — Distanz-Cache mit Zeitstempel pro Zeile statt globalem Gate; Regressionstest bidirektional verifiziert)

**Status: ✅ Abgeschlossen (Bugfix; Roadmap 6.8n)** — Nutzerreport beim 6.8m-Abnahme-Test: „Asteroiden kommen näher, bleiben aber im Overview auf der gleichen Distanz“ — die Szenen-Darstellung stimmt (die 12 Landmarken strömen bei Schub sichtbar vorbei), aber die Distanzspalte im Übersichtspanel friert auf die Werte des ersten Feeds ein. **Root-Cause** in `overview_model.gd::_make_row` — dem Anti-Flicker-Distanz-Gate aus v0.1.6.24 (Bugliste 4, „Distanz nur alle `DIST_REFRESH_MS` (500 ms) neu berechnen“) liegt ein einzelnes **globales** `_last_dist_ms` zugrunde, das aber in `_make_row` **pro Zeile** gesetzt wird: `feed()` baut jeden Snapshot alle Zeilen neu durch `_make_row`; nach Gate-Ablauf berechnet die **erste** Zeile der Iterationsreihenfolge (Schiffe → Asteroiden → Wracks → SpaceObjects → Bookmarks) neu und setzt `_last_dist_ms = now` — alle **Folgezeilen** desselben Feeds sehen dann `now − _last_dist_ms < 500 ms` und behalten ihren Alt-Cache-Eintrag. Netto: nach dem ersten Feed (in dem jede Zeile wegen `dist < 0` einmal ehrlich berechnet) wird pro Feed nur die erste Zeile aktualisiert — alle anderen Distanzen frieren ein. WHY bis 6.8m unbemerkt: die Startwelt war seit 6.6h leer und die einzigen Overview-Zeilen waren Katalog-Objekte (Stern/Planet/Monde im AU-Maßstab, >10 km → 5-km-Quantisierung) — deren Distanzen ändern sich beim nahen Flug praktisch nie; die 6.8m-Landmarken (800-m-/3-km-Schalen direkt ums Schiff) ändern ihre Distanzen jede Sekunde → der Freeze wurde sofort sichtbar. **Fix (`overview_model.gd`, 520 → 535 Z.):** `_dist_cache` speichert jetzt pro `row_id` ein Dictionary `{value, timestamp}`; das Gate prüft jede Zeile gegen ihren **eigenen** Zeitstempel (`now_ms − cached_ms >= DIST_REFRESH_MS`), die globale `_last_dist_ms` ist entfernt. Die übrigen Cache-Anfasser sind werttyp-agnostisch (`erase` in `remove_bookmark`, `clear` in `reset`, `erase("probe")` im Selbsttest) — keine weiteren Änderungen nötig; der Bestands-Probe-Test „Distanz-Gate: Cache unter 0,5 s“ (zweiter Aufruf derselben Zeile innerhalb 500 ms nutzt den Cache) läuft mit dem neuen Format unverändert. **Regressionstest** in `self_test()` (Env-Gate `RAGESPACE_OVERVIEW_SELFTEST`): zwei Zeilen (`gate:a` bei 1 km, `gate:b` bei 2 km) werden cache-echt erzeugt, nach `DIST_REFRESH_MS + 20 ms` (`OS.delay_msec`) beide neu erzeugt — `gate:b` mit geänderter Position (9 km); Erwartung: beide zeigen die frischen Werte (1000/9000 m). **Bidirektional verifiziert:** mit temporär zurückgebautem globalem Gate schlägt der Test fehl (`[OVERVIEW-SELFTEST] FEHLER: 6.8n: Folgezeile nach Gate-Ablauf frisch` — Fehler: 1, genau das gemeldete Symptom), mit dem Fix grün (Fehler: 0); der Rückbau wurde danach vollständig zurückgenommen. **Bewusst unverändert:** Quantisierungs-Stufen (50 m/5 km, v0.1.6.10), Re-Sort-Gate (`_sort_due`/`RESORT_INTERVAL_S` — folgt jetzt automatisch den frischen Werten), Rust/Wire (`PROTOCOL_ID` bleibt 5 — keine Server-Änderung, kein neuer Client-Build nötig), `overview_panel.gd`. **Gates:** `godot --headless --path godot --quit-after 300` → 0 `ERROR:`/`SCRIPT ERROR:`; mit `RAGESPACE_OVERVIEW_SELFTEST=1`: `[OVERVIEW-SELFTEST] Fehler: 0` + `[OVERVIEW-CHROME-SELFTEST] Fehler: 0`; Rust-4-Takt leerlaufend grün (keine Rust-Datei angefasst — fmt/clippy/test wie in v0.1.6.40). **Hinweis:** `overview_model.gd` liegt weiter über dem 450-Z.-Limit (bestehende Schuld — Modell + Selbsttest-Block in einer Datei; eigener Refactoring-Prompt nötig, Präzedenz 6.8b/6.8c). **Offen (manuell):** Fenster-Lauf (Spiel startet die GDScript-Änderung beim Neustart) — Overview-Distanzen aktualisieren beim Fliegen live (Raster 50 m), die Distanz-Sortierung folgt; 6.8m-Abnahme bleibt offen (Landmarken-Strömen + jetzt live Distanzen); Checkbox 6.8n bleibt `[ ]` bis der Fenster-Lauf besteht (Präzedenz 6.8g/h/i/j/l/m).

## v0.1.6.40 — 29.12.2026 (Roadmap 6.8m: Motion Cues über Startwelt-Landmarken — Produktion startet mit 12 Asteroiden in zwei Schalen um den Nullort)

**Status: ✅ Abgeschlossen (Welt-Inhalts-Inkrement; Roadmap 6.8m)** — Nutzerreport „das Schiff bewegt sich nicht mehr vor/zurück“ (bei Roadmap-Punkt 6.8h lief der Schub noch sichtbar): Diagnose ergab **keine Physik-Regression** — die 6.8j-Sonde (v0.1.6.38) hatte Server-Schub bereits bestätigt (vel bis −7,37 m/s, `origin_m` driftet) und seitdem wurden nur Client-Visual-Änderungen gemerged. Der eigentliche Befund: seit 6.8i ist die Szene schiff-zentriert (eigener Schiffsknoten fest auf (0,0,0), Kamera folgt), die Starfield-Schale klebt im selben Frame (6.8l-Parallax-Lead ist ein statischer `velocity·2s`-Offset, hart gecappt auf 600 m — bei konstanter Geschwindigkeit gibt es kein Strömen) und die Startwelt ist seit 6.6h leer → **kein einziger visueller Bezugspunkt beim Fliegen**. Vom Nutzer gewählte Lösung **Option C (Landmarken in der Startwelt)** — bewusst auf die „leere Startwelt“-Entscheidung von 6.6h aufgebend, diesmal aber als echter Motion-Cue und nicht als Platzhalter-Inhalt. **NEU Modul `crates/ragespace_server/src/start_world.rs` (147 Z.):** deterministische Landmarken-Positionen ohne RNG — zwei Kugelschalen à [`start_world::START_LANDMARK_SHELL_SIZE`] (6) Punkte in Gold-Winkel-Spiralen-Verteilung (`GOLDEN_ANGLE_RAD` = π·(3−√5) ≈ 2,39996 als Literal, weil `f32::sqrt` in `const`-Kontexten nicht aufrufbar ist — E0015 im ersten Entwurf): **nahe Schale** [`START_LANDMARK_NEAR_RADIUS_M`] = 800 m (bei Sublight-Tempi ~250 m/s in wenigen Sekunden vorbeigezogen — sofortiger Motion-Cue ab dem Start), **ferne Schale** [`START_LANDMARK_FAR_RADIUS_M`] = 3 km gegen-cadert (Phasen-Versatz um einen Gold-Winkel; langsame Parallaxe-Referenz über ~12–25 s). 3D-verteilt (y ≠ 0) — die alte 500-m-Ring-Platzhalterwelt lag ausschließlich in der XZ-Ebene. WHY die Radien-Begrenzung: der Nullort liegt in keinem Anker-Grid (nächster Anker ~11,9 Mrd. m entfernt, `grid_state`-Test) → Schiff und Landmarken fallen beim Start im **DeepSpace-Grid** zusammen und sind dort nur bis `DEEP_SPACE_GRID_RADIUS_M` (50 km) gegenseitig sichtbar — beide Schalen liegen weit darunter; größere Radien würden die Landmarken unsichtbar machen. **`combat.rs`:** NEU `CombatWorld::with_start_landmarks(catalog)` — spannt [`start_world::START_LANDMARK_COUNT`] (12) Asteroiden à `DEFAULT_ASTEROID_HP` (60, bergbar wie im Platzhalterfeld) in die Server-Startzone, IDs aufsteigend ab `SERVER_ENTITY_ID_BASE` + 1 (deterministisch, kollisionsfrei zu renet-Client-IDs). **`net.rs`:** NEU Enum `StartWorldContent` (`Empty` / `DefaultField` / `Landmarks`, `#[derive(Default)]` mit `Empty` als Default) ersetzt das Boolean `default_asteroid_field` (v0.1.6.24, User-Bugliste 6) in `ServerRunConfig` — die zwei Zustände „leer vs. Platzhalterfeld“ reichen nicht mehr, da die Produktion seit 6.8m nicht mehr leer startet; [`net::run`] matcht auf die drei `CombatWorld`-Konstruktoren. Die **13 Test-/Init-Stellen** (4 in `net.rs`, 9 Integrationstests) pinnen `StartWorldContent::DefaultField` — Bestandsverhalten unverändert. **`main.rs` (`load_config`):** Produktion setzt `StartWorldContent::Landmarks`. **Bewusst unverändert:** Wire/Protokoll (`PROTOCOL_ID` bleibt 5 — Landmarken reisen als bestehende `AsteroidSnapshot`-Einträge mit `position_m_f64` seit 6.8i), Client/GDScript (rendert Snapshot-Asteroiden bereits — Radius 4–11 m per Entity-Hash, Übersichtspanel/Brackets laufen über dieselben Zeilen), das 500-m-Platzhalterfeld (lebt als `DefaultField`-Variante weiter), Warp-Flow, Physik. **Tests (242 → 246, +4):** `start_world.rs` — `landmarken_sind_deterministisch_und_in_der_anzahl`, `landmarken_liegen_auf_ihrer_schale_und_sind_3d_verteilt` (Längen auf 800 m/3 km + y ≠ 0 in beiden Schalen), `landmarken_bleiben_im_deep_space_sichtbarkeitsradius`; `combat.rs` — `start_landmarken_feld_ist_deterministisch_und_aus_dem_nullort_sichtbar` (12 Asteroiden, volle HP, deterministisch, und `asteroid_snapshots_visible_to` aus dem Nullort mit DeepSpace-Grid liefert alle 12 — AOI-Kopplung abgesichert). **Gates:** `cargo fmt --all --check`/`check`/`clippy --workspace --all-targets` (**0 Warnungen**); `cargo test --workspace` **245/245 grün** + 1 übersprungen (`handshake_gegen_echtes_server_binary` — Port 5000 war von der laufenden Spiel-Session belegt, „Address already in use“; environmental, bei freiem Port erneut laufen lassen); `cargo build --workspace` + `check_gdextension.sh` ok (Client-Crate neu gebaut, damit die mtime-Prüfung grün bleibt); `godot --headless --quit-after 300` mit 0 `ERROR:`/`SCRIPT ERROR:`/`WARNING:`. **Hinweis Refactoring:** `combat.rs`/`net.rs`/`main.rs` liegen weiter über dem 450-Z.-Limit (bestehende Schuld) — die neue Logik sitzt bewusst im fokussierten Submodul `start_world.rs` (Projektregel: neue Features ab der Grenze in Submodule). **Offen (manuell):** Fenster-Lauf mit **Neustart** (das laufende Spiel nutzt noch das alte Server-Binary!) — beim Start 12 Asteroiden sichtbar (800-m-/3-km-Schalen, auch außerhalb der XZ-Ebene), bei Schub (W) strömen ihre relativierten Positionen sichtbar vorbei (der eigentliche Motion-Cue), Übersichtspanel zeigt sie als Zeilen mit Distanzen; Checkbox 6.8m bleibt `[ ]` bis der Fenster-Lauf besteht (Präzedenz 6.8g/h/i/j/l).

## v0.1.6.39 — 29.12.2026 (Roadmap 6.8l: Motion Cues — Starfield-Parallax-Lead (hart gecappt) & Warp-Screen-Streaks aus der Warp-Telemetrie)

**Status: ✅ Abgeschlossen (kosmetisches Inkrement; Roadmap 6.8l)** — Die schiff-zentrierte Szene soll *aussehen*, als bewegt sie sich. Zwei kopflose Teile, kein Wire-/Profil-Change (`PROTOCOL_ID` bleibt 5), keine Rust-Änderung. **(1) Starfield-Parallax-Lead (`starfield.gd`, 71 → 115 Z.):** NEU `follow_absolute_position(abs_pos_m, velocity)` — `main.gd` ruft sie pro Welt-Snapshot mit dem Floating-Origin (`origin_m`, 6.8i) und der eigenen Geschwindigkeit auf (Velocity-Pre-Pass seit 6.8j). Die Schale bleibt im schiff-zentrierten Frame am Szenen-Ursprung verankert; die absolute f64-Position wird nur gemerkt (`_last_abs_pos_m` + Diagnose-Getter `last_absolute_position()`) und bewusst NICHT auf den Knoten gerechnet — f32 würde Katalogdistanzen ~1e11 m in ~16-km-Schritte quantisieren (Zwei-Ebenen-Regel). Auf den Knoten geht nur der geschwindigkeitsgetriebene **Parallax-Lead** `velocity · PARALLAX_LEAD_S (2,0 s)`, hart gecappt auf `PARALLAX_LEAD_MAX_M = 600 m` — WHY Cap: der Timed-Warp ist superluminal (`v_max = 3 AU/s · AU_M ≈ 4,5e11 m/s`, `warp_runtime/cost.rs`), ein ungecappter Lead (~9e11 m) würde die Schale (3000–7000 m, Camera-far 20000 m) für die ganze Warpdauer aus dem Sichtkegel werfen; Subwarp (≤ 250 m/s → 500 m) bleibt unter dem Cap. Die Header-Doku „welt-statisch — die Schale folgt nicht der Kamera" ist durch die Motion-Cues-Doku ersetzt. **(2) Warp-Screen-Streaks (`warp_fx.gd`, 153 → 259 Z., inline — keine neue Datei):** eigener CanvasLayer (Layer 11, über der Vignette) mit Full-Rect-ColorRect + Inline-`canvas_item`-Shader (`hint_screen_texture, filter_linear_mipmap`): pro Winkelsegment (96 Segmente) ein gehashtes Tempo/Alpha, radiale Strichel, die von der Mitte nach außen fließen, freier Sichtkegel (innen), Screen-Rand-Blende, Einfärbung vom Screen-Inhalt dahinter. NEU public `streak_intensity` (0..1-Ziel); `_process` glättet exponentiell (τ = `STREAK_SMOOTH_S` = 0,15 s — die Telemetrie trifft nur ~5 Hz, sonsten sichtbare Alphasprünge); unter `STREAK_HIDE_BELOW` = 0,003 bleibt der Layer verborgen (kein Full-Screen-Draw im Idle); `stop_effect()` setzt Ziel + Geglättetes auf 0 und verbirgt den Layer. Bewusst KEINE 3D-Dome-/Kugel-Geometrie (der 6.8k-Dome-Versuch v0.1.6.37 wurde zurückgewiesen — Revert `2e65af9`). **`main.gd` (1646 → 1684 Z.):** NEU `WARP_STREAK_REF_MPS := 448793612100.0` (Referenz-Tempo = 3 AU/s des Default-WarpProfils in m/s); NEU `@onready var starfield = $Starfield` (ungetypt — `starfield.gd` hat keinen `class_name`, dynamische Methodenauflösung wie `server_launcher`); `_on_world_snapshot` ruft `follow_absolute_position(snapshot["origin_m"], own_velocity)` pro Snapshot auf; `_on_warp_telemetry` leitet die Intensität aus Phase + Tempo ab (`aligning` → 0; alle anderen aktiven Phasen → `clampf(speed_mps / WARP_STREAK_REF_MPS, 0, 1)` — die echte Server-Tempo-Kurve liefert den natürlichen Ramp-up (`accelerating`) und Abklang (`decelerating`); das globale `progress` ist als Rampe unbrauchbar, weil es über den ganzen Warp läuft; `idle`/`done` laufen über `stop_effect()` zurück auf 0); `_clear_ships()` setzt den Lead bei Disconnect auf `Vector3.ZERO` zurück. **GDShader-Fehler aufgefangen (Sonde):** GDShader verbietet `return` in `fragment()` — der erste Shader-Entwurf hatte einen Früh-Return; der Headless-Dummy-Renderer kompiliert Shader und meldete `SHADER ERROR: Using 'return' in the 'fragment' processor function is incorrect`. Fix: No-Return-Struktur (intensity 0 ⇒ alpha 0 ⇒ volltransparent; der Layer ist unterhalb der Schwelle ohnehin verborgen). **Verifikation (temporäre Headless-Sonde, danach entfernt):** Subwarp-Lead `(0,0,−500)` unverändert (250 m/s · 2,0 s), Warp-Lead `(0,0,−600)` hart gecappt (4,49e11 m/s), Idle `(0,0,0)`, f64-Position `[1,5e11, 2e10, 0]` gemerkt, Streak-Glättung 0,9987 nach 1 s bei Ziel 1 (τ = 0,15 s), `stop_effect` → 0/0/verborgen, Shader ohne Fehler kompiliert. **Unverändert:** `warp_hud.gd` (Telemetrie-Anzeige), Wire/Protocol, Rust-Crates, `main.tscn`, `space_environment.gd`. **Gates (alle grün):** `cargo fmt --all --check`/`check`/`clippy --workspace --all-targets` (0 Warnungen), `cargo test --workspace` **244/244**, `cargo build` + `check_gdextension.sh` ok, `godot --headless --quit-after 300` mit 0 `ERROR:`/`SCRIPT ERROR`. **Hinweis Refactoring:** `main.gd` (1684 Z.) liegt weiter über dem 450-Zeilen-Limit — eigener Refactoring-Prompt erforderlich (Präzedenz 6.8b/6.8c). **Offen (manuell):** Fenster-Lauf — Sternfeld führt beim Fliegen/Warp leicht in Flugrichtung (kein Rausschub, Cap hält), Warp-Streaks rampen mit dem Tempo ein/klingen ab und sind im Idle unsichtbar.

## v0.1.6.38 — 29.12.2026 (Roadmap 6.8j: Followed-Ship-Darstellung im schiff-zentrierten Frame — HUD/Log zeigen absolute f64-Position, `ship.gd`-Dead Reckoning frame-korrekt)

**Status: ✅ Abgeschlossen (Korrektur-Inkrement zu 6.8i; Roadmap 6.8j)** — Nutzerreport „landet immer im Zentrum, auch bei 100-km-Warp" + „fliegt nicht mehr vor": 6.8i relativiert den Snapshot gegen `origin_m` (eigenes Schiff) — korrekt für den Szenenraum, aber (1) die HUD-Zeile `hud.followed` las `followed_ship.global_position` = relative Position = für das eigene Schiff permanent `(0,0,0)` (Anzeige log, Warp selbst i.O.), (2) das `ship.gd`-Dead Reckoning rechnete `target_position + velocity·age` mit **Welt**-Geschwindigkeit auf das verankerte relative Ziel → der eigene Knoten zitterte cm-umher statt sauber verankert; Remote-Schiffe drifteten um die eigene Geschwindigkeit falsch (korrekt wäre die relative Geschwindigkeit). **`ship.gd` (167 → 192 Z.):** `set_target(entry, own_velocity = Vector3.ZERO, is_own = false)` — NEU Felder `_own_velocity`/`_is_own`; `_process`: eigenes Schiff **ohne** Dead-Reckoning-Drift (`drift_target = target_position` — das relative Ziel ist seit 6.8i fest am Szenen-Ursprung verankert; Welt-Drift liesse den Knoten um das verankerte Ziel zittern), Remote mit **relativer** Drift (`drift_target += (velocity − own_velocity)·age` — der Szenen-Frame wandert selbst mit dem eigenen Schiff mit); Glättungsraten + `MAX_DEAD_RECKONING_S` unverändert. **`main.gd` (1603 → 1646 Z.):** `_on_world_snapshot` extrahiert in einem Pre-Pass die eigene Welt-Geschwindigkeit und reicht `own_velocity` + `is_own` (`entity_id == own_entity_id`) an alle `set_target`-Aufrufe durch; NEU Helper `_absolute_position_f64(entity_id) -> PackedFloat64Array` (eigenes Schiff → `origin_m`; Remote → relative Eintrags-Position + `origin_m` elementweise addiert; fehlt `origin_m` → `(0,0,0)` = alter Bridge-Pfad; Rueckgabe als f64-Packed-Array, NICHT über Vector3 — f32 würde Katalogdistanzen ab ~1e8 m abschneiden, Zwei-Ebenen-Regel); `hud.followed`-Zeile + Snapshot-Logzeile formatieren jetzt mit den f64-Komponenten (Locale-Format `"hud.followed"` unverändert — `%.1f` auf f64). **Bewusst NICHT angetastet:** Rust/Wire (`PROTOCOL_ID` bleibt 5 — die Bridge trägt `origin_m` seit 6.8i bereits), Verfolgekamera, Warp-Flow, `overview_model`/`space_brackets` (rekonstruieren absolut bzw. Szenenraum bereits korrekt). **Verifikation:** temporäre env-gate Flug-Sonde (`RAGESPACE_FLIGHT_PROBE=1`, `Input.action_press("throttle_up")`, 3 s Schub, 0,5-s-Log): (a) eigener Knoten in ALLEN 7 Logs exakt `(0,0,0)` — kein Jitter; (b) absolute Position/`origin_m` drifteten beschleunigend −0,07 → −7,37 m; Snapshot-Logzeilen #30/#60/#90 → `(0,0,−0,5)`/`(0,0,−3,0)`/`(0,0,−7,4)` (absolut statt permanent 0). Probe-Patch danach zurückgenommen (keine `PROBE`-Reste, 1646 Z.). **Gates (alle grün):** `cargo fmt --all --check`/`check`/`clippy --all-targets` (0 Warnungen)/`test --workspace` **242/242**; `cargo build` + `check_gdextension.sh` ok; `godot --headless --quit-after 300` mit 0 `ERROR:`/`SCRIPT ERROR:`/`WARNING:`. **Offen (manuell):** Fenster-Lauf — HUD „Gefolgt @" zeigt absolute Koordinaten (driftet nach Flug/Warp, nicht mehr permanent `(0,0,0)`); eigenes Schiff ruhig verankert unter Schub (kein cm-Zittern); Checkbox 6.8j bleibt `[ ]` bis der Fenster-Lauf besteht (Präzedenz 6.8h/6.8i).

## v0.1.6.36 — 29.12.2026 (Roadmap 6.8i: f64-Snapshot-Positionen — Katalogdistanzen überleben den Wire; Bridge relativiert explizit auf Floating Origin)

**Status: ✅ Abgeschlossen (Wire- & Sichtbarkeits-Inkrement; Roadmap 6.8i)** — Schiffs-, Asteroiden- und Wrack-Positionen reisten bisher als f32-`Vec3` über den `WorldSnapshot`-Wire. Katalogdistanzen bis ~1,5e11 m (z. B. Sol → Tau Ceti) werden in f32 allerdings ab ~1e8 m quantisiert (ULP ≈ 16 km bei 1,5e11 m): Positionen sprangen auf ein ~16-km-Raster, und nach Warp-Ankunft lagen die Snapshot-Objekte weit außerhalb der szenezentrierten Genauigkeit (Sichtbarkeit/Brackets kritisch). **Wire (`messages.rs`):** `ShipSnapshot`/`AsteroidSnapshot`/`WreckSnapshot` tragen die Position jetzt als `position_m_f64: [f64; 3]` — absolute Weltkoordinaten in f64 Metern (Feld-Doku erklärt ULP-Problem und Zwei-Ebenen-Grenze); die Server-Physik bleibt f32 — die Verbreiterung passiert bewusst an der Wire-Grenze (`combat.rs`: alle fünf Baustellen — Schiff + Asteroiden/Wracks je Zonen- und Global-Variante — konvertieren per `f64::from`). **Protokoll (`protocol.rs`):** `PROTOCOL_ID` 4→5 (Modul-Doku + Change-Detector-Test aktualisiert; Anhängeregel eingehalten — kein bestehender Wire-Index angetastet, nur der Feldtyp verbreitert). **Bridge (`godot_bridge.rs`) — explizite Floating-Origin-Relativierung:** NEU `snapshot_origin_m(ships, client_id)` (Ursprung = absolute Welt-Position des eigenen Schiffs, `entity_id == client_id`; Client `-1` oder fehlendes eigenes Schiff → `[0.0; 3]` = exakt das Alt-Verhalten bis 6.8i, korrigiert sich im nächsten Snapshot) + `relative_position_m` (f64-Differenz, danach f32 — relative Beträge in Grid-/km-Skalen passen verlustfrei in f32, absolute Katalog-Koordinaten nicht); `snapshot_dictionary` erhält das 8. Argument `origin_client_id` (`#[allow(clippy::too_many_arguments)]` mit WHY-Kommentar, Muster `warp_runtime/mod.rs`), das Payload bekommt `origin_m` (PackedFloat64Array — f64-Genauigkeit, Schlüssel-Konvention wie `space_bridge`) und alle drei Listen tragen client-lokale `position` (Welt − `origin_m`). **GDScript-Konsumenten-Audit:** `cockpit_sensors.gd` berechnet nur Distanzen (Frame-invariant → unverändert); `ship.gd`/`main.gd` konsumieren die Bridge-`position` (jetzt korrekt relativ zum eigenen Schiff); `overview_panel._request_warp` benutzt `row.pos_f64` als ABSOLUTES Welt-Ziel für Bookmark-Warps (→ Zeilen müssen absolut bleiben); `space_brackets.gd` füttert `camera.unproject_position()` (→ schiffszentrierter Szenenraum in f32 nötig). **`overview_model.gd` (450 → 517 Z.):** `feed()` erkennt den relativen Wire per `snapshot.has("origin_m")`; NEU `_snapshot_position_f64` (relativ + `origin_m` → wieder absolut rekonstruiert) + `_add_f64`/`_subtract_f64` (GDScript-`float` == f64); `_own_position_f64` bevorzugt `origin_m` (Legacy-Fallback „eigene Position aus der Liste" bleibt für handgebaute Snapshots/alten Bridge-Pfad); NEU public `scene_position_f64(row)` (Zeilenposition − `_last_origin` → Szenenraum für die Brackets). **`overview_panel.gd` (507 → 510 Z.):** `get_bracket_targets()` liefert `scene_position_f64(row)` statt rohem `pos_f64` (die f64→f32-Umrechnung dort bleibt die explizite Floating-Origin-Transformation); der Warp-Pfad ist unangetastet. **Tests (239 → 242, +3):** NEU `snapshot_position_m_f64_roundtrip_ueber_katalog_distanz` (bincode-Roundtrip bit-exakt bei 1,5e11 m), `snapshot_origin_m_findet_eigene_position_oder_nullort` und `relative_position_m_relativiert_katalog_distanz_ohne_quantisierung` (1 234,5 m neben dem eigenen Schiff bei 1,5e11-m-Ursprung — exakt); bestehende Suiten konvertiert (`combat.rs`-Asteroiden-Ring-Test nutzt `position_m_f64[0]/[2]/[1]` + `f64::from(DEFAULT_ASTEROID_RADIUS_M)` mit Toleranz; `world_snapshot.rs`, `combat_and_destruction.rs`, `sector_aoi.rs`); Overview-Selftest-Fixture mit `origin_m: [0,0,0]` (hält die Distanz-Erwartungen unverändert) + 2 neue Probes (f64-Add/Sub-Roundtrip bei 1,5e11 m als Testspiegel zum Rust-Roundtrip; Legacy-Fallback ohne `origin_m`). **Gates (alle grün):** `cargo fmt --all --check`/`check`/`clippy --workspace --all-targets` (**0 Warnungen**)/`test --workspace` **242/242**; `cargo build --workspace` + `./scripts/check_gdextension.sh` ok; `godot --headless --quit-after 300` mit 0 `ERROR:`/`SCRIPT ERROR`; `RAGESPACE_OVERVIEW_SELFTEST=1` → `[OVERVIEW-SELFTEST] Fehler: 0` (+ Chrome-Selftest 0); `RAGESPACE_RMB_SELFTEST=1` → **7/7 PASS**. **Hinweis Refactoring:** `overview_model.gd` stand exakt am 450-Z.-Limit und wächst auf 517 Z., `overview_panel.gd` liegt bei 510 Z. — beide über dem Limit; eigener Refactoring-Prompt erforderlich (Präzedenz 6.8c/6.8e), hier bewusst nicht mitten im Feature refaktoriert. **Offen (manuell):** Fenster-Lauf — Schiffe/Asteroiden/Wracks nach Katalog-Warp sichtbar und bracket-bar.

## v0.1.6.35 — 29.12.2026 (Roadmap 6.8h: Skybox-Panorama & Warp-Kontrast — 8K-Equirectangular als BG_SKY-Hintergrund mit BG_COLOR-Fallback, Warp-Vignette 0.75 → 0.50)

**Status: ✅ Abgeschlossen (kosmetisches Inkrement; Roadmap 6.8h)** — Der server-authoritative Timed-Warp (6.8a-c) zieht jetzt gegen einen echten Sternenhimmel statt gegen eine flache Farbe. **Neues Asset:** `assets_data/environment/space_panorama.png` (8192×4096-Equirectangular-Weltraumpanorama, 11 MB) — liegt außerhalb von `res://` und wird wie die übrigen externen Assets geladen. **`space_environment.gd` (35 → 91 Z.):** Hintergrund von `BG_COLOR` auf `BG_SKY` — Kette `ProjectSettings.globalize_path("res://" + "../assets_data/environment/space_panorama.png")` → `FileAccess.file_exists` → `Image.load_from_file` → `ImageTexture.create_from_image` (etabliertes Muster aus `locales.gd`/`server_launcher.gd`; `ResourceLoader` kennt Pfade außerhalb von `res://` nicht — empirisch per Headless-Sonde verifiziert), dann `PanoramaSkyMaterial{panorama, energy_multiplier = 0.85}` → `Sky` → `env.background_mode = BG_SKY`. **API-Korrektur (Abweichung vom 6.8h-Prompt):** Der Prompt setzte die Dimmung über `energy` an — Godot 4.8 `PanoramaSkyMaterial` besitzt KEIN `energy`-Property (empirisch: SCRIPT ERROR "Invalid assignment of property"; Instanz-`get_property_list()` und das Godot-Klassendokument `doc/classes/PanoramaSkyMaterial.xml` bestätigen das reale Property `energy_multiplier`, Float, Default 1.0); die Dimmung läuft daher über `mat.energy_multiplier = 0.85` (Konstante `PANORAMA_ENERGY`, WHY-Kommentar im Skript), nicht über `Environment.background_energy_multiplier` (existiert, wäre aber ein Environment-weiter Regler — Material-Ebene ist die vorgesehene Stelle). **Fallback:** fehlt die Datei oder ist sie unlesbar, greift exakt der alte v0.1.6.34-Pfad (`BG_COLOR`, `Color(0.004, 0.005, 0.012)`) plus `push_warning("RageSpace: Panorama-Datei '%s' fehlt …")` (Konvention `locales.gd`) — empirisch verifiziert, indem die PNG temporär umbenannt wurde (Warning mit Stack-Spur bei `space_environment.gd:85`, 0 Errors), danach zurückgelegt. **Unverändert:** Ambient-Licht (0.32/0.38/0.52 @ 0.35), Glow 0.7, Tonemapping (Prompt 3.3); `starfield.gd` bleibt bewusst Parallax-Foreground (1200 welt-statische Würfel, Kugelschale 3000–7000 WE — das Panorama ist die ferne BG_SKY-Kulisse dahinter). **`warp_fx.gd` (149 → 153 Z.):** `VIGNETTE_OUTER`-Alpha 0.75 → 0.50 (`Color(0.00, 0.00, 0.02, 0.50)`), `VIGNETTE_INNER` unverändert — mit dem neuen Hintergrund war der bisher fast deckende Rand zu dominant; die Vignette rahmt jetzt nur noch, der Sternenhimmel bekommt Anteil am Warp ("Warp gegen Sternenhimmel erlebbar"). **Kein** `.tscn`-Edit (der `SpaceEnvironment`-Knoten in `main.tscn` trägt das Skript bereits), **keine** Rust-/Wire-Änderung (`PROTOCOL_ID` bleibt 4). **Gates (alle grün):** `cargo fmt --all --check`/`check`/`clippy --all-targets` (0 Warnungen)/`test --workspace` **239/239**; `cargo build` + `check_gdextension.sh` ok; `godot --headless --path godot --quit-after 300` mit 0 `ERROR:`/`SCRIPT ERROR` und ohne Fallback-Warning (Panorama lädt — BG_SKY-Pfad aktiv); `RAGESPACE_RMB_SELFTEST=1` **7/7 PASS** (`Fehler: 0`). **Offen (manuell):** Fenster-Lauf — Panorama als Warp-Hintergrund sichtbar, Vignette rahmt, Warp gegen Sternenhimmel erlebbar.

## v0.1.6.34 — 29.12.2026 (Roadmap 6.8g-Followup: Bugfix Autopilot-Deadlock — f32-Physik-Writeback verweigerte das exakte Gate-Tempo; Schub-Cap mit +1,0-m/s-Marge)

**Status: ✅ Abgeschlossen (Bugfix-Folge von 6.8g; Roadmap 6.8g abgenommen — Fenster-Test bestanden 29.12.2026)** — Der 6.8g-Autopilot blieb im Live-Betrieb dauerhaft in `Aligning` hängen. **Root Cause (empirisch via Tick-Replay der exakten 30-Hz-Logik bewiesen, KEINE Vermutung):** `net.rs` schreibt die Outcome-Velocity jeden Tick als f32 zurück in den Physik-Zustand (`as f32`-Cast, Zwei-Ebenen-Regel — korrekt und bewusst NICHT angetastet); der 6.8g-Schub cappte aber auf GENAU das Gate-Tempo (`align_speed_frac · max_subwarp_speed_mps` = 0,75 · 250 = 187,5 m/s). Durch Vektor-Akkumulation + f32-Rundung pendelt sich `|v|` bei generischen (nicht achsischen) Ansteuerungsvektoren bei ~187,49999 m/s ein — Tick-Replay: Richtung (1,1,0)/√2 → `187,4999972546895` (Deficit 2,7e-6), stabil ab Tick 112 über 3600 Ticks (`passed_at=None`); das harte `>=`-Gate in `is_aligned` schnappt nie zu → Phase `Aligning` für immer (Warp-HUD/FX liefen ewig). Nur perfekt achsige Ansteuerung trifft 187,5 f32-exakt (Tick 112 → `passed_at=113`) — daher waren die 6.8g-Tests grün. **Warum die Tests nicht schlugen:** der `TestShip`-Helper rechnete in reinem f64 OHNE f32-Round-Trip, wo `cur + (187.5 - cur) == 187.5` exakt ist. **Fix (`warp_runtime/tick.rs`, zwei-Teilig, beide Pflicht):** (1) NEU `ALIGN_GATE_MARGIN_MPS = 1.0` — der Schub cappt auf `(Gate-Tempo + Marge).min(max_subwarp_speed_mps)` (Bedingung `cur_speed < target_speed`); `is_aligned` BLEIBT streng bei `>= min_speed` — Gate-Semantik unverändert, kein Profil-/Wire-Change (`PROTOCOL_ID` bleibt 4); (2) `TestShip::apply` emuliert den net.rs-Writeback pro Tick explizit (Position/Velocity/Rotation f64→f32→f64 wie der `as f32`-Cast). **Rot-Grün-Beweis:** NEU `autopilot_gate_passyiert_mit_f32_physik_writeback` (Stillstand, Bug 180° weg vom Ziel, Ziel ~0,22 AU in Richtung (1,1,0)/√2 — bewusst nicht achsig): VOR dem Fix `FAILED` („Phase haengt in Aligning"), NACH dem Fix `ok` (Wechsel nach `Warping(Accelerating)` + `charge_gj` binnen 120 s); alle 4 bestehenden Autopilot-Tests bleiben grün (warp_runtime-Suite 27/27). **Gates (alle grün):** `cargo fmt --all --check`/`check`/`clippy --all-targets` (0 Warnungen), `cargo test --workspace` **239/239** (17 Suiten, 0 Failed), `cargo build --workspace` + `check_gdextension.sh` ok (Client-Crate erzwungen neu verlinkt: das Client-Crate hängt nur an `ragespace_shared`, nicht am Server-Crate — der Doctor findet server-only Changes sonst als „veraltet"), `godot --headless --quit-after 300` mit 0 `ERROR:`/`SCRIPT ERROR` (sauberer Server-Lifecycle), `RAGESPACE_RMB_SELFTEST=1` mit **7/7 PASS** (`Fehler: 0`, 0 `ERROR:`). **Manuell abgenommen (29.12.2026):** Fenster-Lauf aus 6.8g bestanden (ROADMAP-Bullets 6.8g + Followup auf `[x]`).

## v0.1.6.33 — 28.12.2026 (Roadmap 6.8g: Bugfix Warp blieb in `Aligning` hängen — serverseitiger Autopilot-Aligning in der Warp-Runtime)

**Status: ✅ Abgeschlossen (Bugfix-Inkrement; Roadmap 6.8g)** — Ein per Übersichtspanel-Menü ausgelöster Timed-Warp blieb für immer in der Runtime-Phase `Aligning` hängen. **Root Cause (`warp_runtime/tick.rs::tick_aligning`):** die Phase prüfte zwar die Hard-Start-Bedingung (Peilwinkel `< align_angle_deg` zur Zielpeilung UND Tempo `>= align_speed_frac · max_subwarp_speed_mps`), gab dem Schiff aber KEINE Steuerkommandos — es gab weder Rotations- noch Schubvektor. Ohne manuelles Fliegen drehte der Bug nie zum Ansteuerungsvektor, die Bedingung war unerreichbar → `Aligning` endlos; da `main.gd`/`warp_hud.gd` jede Phase außer `idle`/`done` als „FX aktiv" behandeln, liefen Warp-HUD und Warp-FX ewig. **Fix (`tick_aligning` neu geschrieben als deterministischer Server-Autopilot):** (1) **Konstante-Rate-Achse-Winkel-Rotation** der Bug-Achse Richtung `approach_dir` mit `ALIGN_ROTATION_RATE_DEG_S = 90.0 °/s` (bewusst Axis-Angle statt slerp — ein slerp mit festem Faktor gäbe eine ABKLINGende Rate und brauchte ~11 s); (2) **Schub entlang des Ansteuerungsvektors** (`ALIGN_THRUST_ACCEL_MPS2 = 50.0 m/s²`, auf das Gate-Tempo begrenzt, bremst ein schnelleres Schiff nicht); (3) **Gate-Check** gegen den Input-Zustand: bei Erfüllung wechselt `auto_warp=true` (Timed-Warp) nach `Warping(Accelerating)` und bucht `charge_gj` (Gate-Eintrittskosten); `auto_warp=false` (reines Align-Manöver, `AlignToCommand`) setzt `finished = true` und geht zurück nach `Idle` — net.rs sendet `Done` und verwirft die Runtime (HUD/FX aus). Der Autopilot manövriert nur bei `dt_s > 0` (der erste Tick nach `start`/`cancel` prüft/telemetriert nur). **`net.rs` (Tick-Schritt 4b-bis + Physik):** `WarpShipState` erhält das Feld `rotation: DQuat` (f64, Zwei-Ebenen-Regel); `forward` wird daraus abgeleitet (`rotation * NEG_Z`); die `outcome.rotation` wird pro Tick zurück in den Physik-Zustand geschrieben (f64→f32); `step_all_ship_physics` überspringt die freie Physik über `runtime_drives_flight` jetzt auch im `Aligning` (sonst kämpften Trägheitsdämpfer/Input gegen den Autopiloten). **Tests (`warp_runtime/tick.rs`):** NEU `TestShip`-Helper (bildet den net.rs-Tick-Loop nach: Zustand → `WarpShipState` → `tick` → Apply) + 4 deterministische Tests: `autopilot_rotiert_bug_zum_ziel_dann_gate_pass`, `align_manoevr_ohne_auto_warp_endet_mit_done`, `cancel_waehrend_aligning_setzt_idle`, `autopilot_schub_beschleunigt_entlang_ansteuerung`. **NICHT angetastet:** kein Wire-Change (`PROTOCOL_ID` bleibt 4), keine `.ron`-Profile, keine GDScript-Dateien. **Gates (alle grün):** `cargo fmt --all --check`/`check`/`clippy --workspace --all-targets` (0 Warnungen — inkl. `manual_assign_op`-Fix `new_velocity += approach * accel;`), `cargo test --workspace` alle grün, `cargo build` + `scripts/check_gdextension.sh` ok, `godot --headless --path godot --quit-after 300` mit 0 `ERROR:`/`SCRIPT ERROR`. **Manuell abgenommen (29.12.2026):** Fenster-Lauf bestanden — Warp aus dem Menü (Schiff dreht sich zum Ziel, HUD `Aligning`→`Accelerating`, Ankunft), Align-Manöver endet mit `ok`, `Ctrl+Space` bricht ab.

## v0.1.6.32 — 28.12.2026 (Roadmap 6.8f: Bugfix Linksklick-Kontextmenue-Items — _menu_row nicht bei popup_hide leeren; activate_item hides VOR id_pressed in Godot 4.8)

**Status: ✅ Abgeschlossen (Bugfix-Folge von 6.8f; Roadmap 6.8f)** — Im Uebersichtspanel oeffnete Rechtsklick auf eine Zeile das Kontextmenue korrekt (Warp/Align/Lock/Bookmark-Items sichtbar), doch ein Linksklick auf ein Menue-Item schloss das Menue zwar — ES GESCHAH ABER NICHTS; die Konsole meldete `RageSpace: Warp nicht moeglich (kein Ziel).` bzw. `Align nicht moeglich (kein Ziel).`, obwohl die Zeile klar warpfaehig war. **Root Cause (bestaetigt via Godot-4.8-Engine-Quellcode `scene/gui/popup_menu.cpp`, KEINE Vermutung):** `PopupMenu::activate_item()` macht bei Item-Auswahl zwei Dinge in fester Reihenfolge: erst `hide()` (feuert `popup_hide`), dann `emit_signal(id_pressed)`. Unser `_on_menu_popup_hide()` leerte dort `_menu_row = {}`, sodass der spaetere Aktions-Handler `_on_menu_action(id)` eine leere Zeile sah (`row_id = ""` → Else-Zweig → „kein Ziel"). Betroffen waren ALLE Menue-Aktionen (Warp, Align, Lock; Bookmark wurde nur via `is_empty`-Guard still uebersprungen); Rechtsklick wirkte nur deshalb „funktionierend", weil er das Menue allein ueber `_open_context_menu` setzt (`_menu_row = row`, Zeile 251). **Fix (`overview_row_list.gd`, 358 → 365 Z.):** In `_on_menu_popup_hide()` die Zeile `_menu_row = {}` ENTFERNT (WHY-Kommentar dokumentiert die Engine-Reihenfolge an der Stelle); `_model.set_menu_open(false)` BLEIBT (das Orbit-Gate-Safety-Net aus v0.1.6.31 laeuft weiterhin korrekt). Ein veralteter `_menu_row` ist harmlos: er wird bei jedem `_open_context_menu` neu gesetzt und `id_pressed` feuert nur bei offenem Menue — lesbar also nur, wenn das Menue via `_open_context_menu` offenbar ist. **NICHT angetastet:** `_on_menu_action` (der `is_empty`-Guard fuer Bookmark ist jetzt redundanter, aber harmloser), `sync_menu_open_flag()` (Safety-Net laeuft weiterhin korrekt ueber `set_menu_open(false)`), keine `.rs`-Dateien (reiner GDScript-Fix, keine Wire-/Protocol-Aenderung, `PROTOCOL_ID` bleibt 4). **Gates (alle gruen):** `cargo fmt --all --check`/`check`/`clippy --all-targets` (0 Warnungen) + `cargo test --workspace` **234/234**; `cargo build` + `check_gdextension.sh` ok; `godot --headless --quit-after 300` mit 0 `ERROR:`-/`SCRIPT ERROR:`-Zeilen; RMB-Selftest `RAGESPACE_RMB_SELFTEST=1` → `[RMB-SELFTEST] Fehler: 0` (**7/7 PASS**). **Offen (manuell — der eigentliche Bug):** Fenster-Lauf — Uebersichtspanel (O), Rechtsklick auf eine Zeile AUSSEHALB des 2,5-km-Grids (> 1 AU, damit Warp-Items erscheinen) → Linksklick auf „Warp to target (0)": die Konsole muss `RageSpace: Warp angefordert: object_id=...` (bzw. `entity_id=...`) zeigen, NIEMALS mehr „Warp nicht moeglich (kein Ziel)."; Dasselbstest fuer „Align" und „Lock target". Damit ist das manuelle Offens-Item „Warp aus dem Menue feuert" aus v0.1.6.31 erledigt (ROADMAP 6.8f nachgetragen).

## v0.1.6.31 — 28.12.2026 (Roadmap 6.8f: RMB-Kontextmenü-Fix — Popup im Szenenbaum + Orbit-Freigabe + permanenter Regression-Selftest)

**Status: ✅ Abgeschlossen (Bugfix-Folge von 6.8e; Roadmap 6.8f)** — Das Zeilen-Kontextmenü im Übersichtspanel war seit 6.6 **nie sichtbar**. **Root Cause (empirisch bewiesen via synthetischer RMB-Events per `Input.parse_input_event` im echten headless-Spiel-Loop):** `overview_row_list.gd::_ensure_popup` verband `_popup.about_to_hide` — ein Signal, das in **Godot 4.8 nicht existiert** (`has_signal("about_to_hide")=false`; verfügbar: `popup_hide`, `about_to_popup`, `id_pressed`). Der `SCRIPT ERROR` brach die Methode **vor** `add_child(_popup)` ab → das Popup hing nie im Szenenbaum (`ERROR: Parameter "data.tree" is null`) → `popup()` setzte zwar `visible=true`, es wurde aber nirgends gezeichnet. Da `about_to_hide` nie verbunden war, wurde `_model.menu_open` nie zurückgesetzt → das 6.8e-`ui_busy`-Gate (`main.gd::_update_orbit_state`) sperrte die Orbit-Kamera **dauerhaft** (Weltall-RKB tot). **Korrektur zur 6.8e-Diagnose:** Die dort verworfene „Popup-Öffnung war nicht kaputt“ war irrig — die Öffnung selbst scheiterte am fehlenden Signal. **Fix (`overview_row_list.gd` 330→358):** `add_child(_popup)` **vor** den Signal-Connects (Baum-Mitgliedschaft zuerst — das Popup zeichnet auch dann, wenn eine Verbindung fehlschlägt); `popup_hide` statt `about_to_hide` (Handler `_on_menu_popup_hide`); NEU Public `sync_menu_open_flag()` als Safety-Net (eine Source of Truth für `menu_open` via `is_inside_tree()`+`visible` — Achtung: `is_visible_in_tree()` existiert in 4.8 nicht). **`overview_panel.gd` (502→507):** `_refresh()` ruft nach `_row_list.refresh()` das Safety-Net auf (:345). **Permanenter Regression-Selftest (NEU `overview_rmb_selftest.gd`, 139 Z., `extends Node`, kein `class_name`):** Env-Gate `RAGESPACE_RMB_SELFTEST=1`; wartet auf Zeilen (15-s-Cap), injiziert synthetischen RMB-PRESS auf Zeilen-Mitte, 6 Asserts (Baum/sichtbar/`item_count>0`/`menu_open`/Reset nach `hide()`/`_overview_menu_open()==false`) → `[RMB-SELFTEST] Fehler: 0` (**7/7 PASS**, kein `SCRIPT ERROR`); Glue in `main.gd` nur 4 Zeilen (:354-360, Preload-Konstante :89). **Gates (alle grün):** Rust `fmt`/`check`/`clippy` (0 Warnungen)/`test` **234/234**/`build`; `check_gdextension.sh` ok; `godot --headless --quit-after 300` mit 0 `ERROR:`/`SCRIPT ERROR:`; Selftest-Lauf 7/7 PASS. **Hinweis Refactoring:** `main.gd` (1603) und `overview_panel.gd` (507) liegen über dem 450-Z.-Limit — eigener Refactoring-Prompt (Präzedenz 6.8c/6.8e). **Hinweis `.uid`:** Der neue Selftest hat noch keinen `.uid`-Sidecar (Headless generiert keine) — beim nächsten Öffnen im Editor entsteht er und gehört in den nächsten Commit. **Offen (manuell):** Fenster-Lauf — RKB auf Zeile > 1 AU öffnet das Menü sichtbar am Zeiger; Menü-Schluss (ESC/Klick weg) gibt die Orbit-Kamera frei; Warp aus dem Menü feuert.

## v0.1.6.30 — 28.12.2026 (Roadmap 6.8e: RMB-Kontextmenü-Bugfix — Orbit-Lock bei Zeiger über Panel/Kontextmenü)

**Status: ✅ Abgeschlossen (Bugfix-Inkrement; Roadmap 6.8e)** — Rechtsklick auf eine warp-fähige Zeile (> 1 AU) im Übersichtspanel schwang die Orbit-Kamera weg, statt das Zeilen-Kontextmenü zu öffnen. **Ursache (headless verifiziert):** `Input::_parse_input_event_impl` setzt den Aktions-Zustand (`orbit_camera`) **unabhängig** von der GUI-Acceptance — `Control::accept_event()` in `_on_row_input` wirkt nur auf das GUI-Flag, der Poll in `_update_orbit_state()` sah die RMB über dem Panel trotzdem und rief `_start_orbit()`. **Verworfen:** (a) Popup-Positionierung — `popup(Rect2(...))` konvertiert sauber nach `Rect2i` (Headless-Sonde: `visible=true pos=(50,60)`); (b) Sofort-Schließung — `PopupMenu` hat eine 400-ms-Schonfrist + Panel-Bereichs-Logik (`scene_gui_popup_menu.cpp:647-702`), ein simpler RMB-Klick schließt das Menü nicht. **Fix (`main.gd`):** `_update_orbit_state()` sperrt das Orbit, solange der Zeiger auf der Panel-Box liegt (`window_rect().has_point(get_viewport().get_mouse_position())` — gleiches Gate wie der Mausrad-Handler) **oder** das Zeilen-Kontextmenü offen ist (das Menü kann außerhalb der Panel-Box rendern); NEU Helper `_pointer_over_overview_panel()` + `_overview_menu_open()` (`main.gd` 1570→1592 Zeilen). **`overview_panel.gd` (495→502):** defensiver Accessor `is_context_menu_open()` reicht `_model.menu_open` durch (`overview_model.gd` steht bei 450-Zeilen-Cap — Accessor daher hier). **Gates (alle grün):** `cargo fmt --all --check`/`check`/`clippy --all-targets` (0 Warnungen), `cargo test --workspace` **234/234** inkl. `handshake_gegen_echtes_server_binary` (Voraussetzung: Port 5000 frei — aktive Spielsession zuvor geschlossen), `cargo build` + `check_gdextension.sh` ok, `godot --headless --quit-after 300` mit 0 `ERROR:`/`SCRIPT ERROR` (sauberer Server-Lifecycle, keine Waisen). **Hinweis Refactoring:** `main.gd` (1592) und `overview_panel.gd` (502) liegen über dem 450-Zeilen-Limit — eigener Refactoring-Prompt erforderlich (Präzedenz 6.8c). **Offen (manuell, Nutzer):** Fenster-Lauf — Menü öffnet am Zeiger ohne Kameraschwung; RMB-Orbit im 3D-Blick weiterhin; ESC/Klick außerhalb schließt; Warp löst aus dem Menü. ***Korrektur (v0.1.6.31):*** Die hier verworfene Popup-Öffnung war doch defekt — `_popup.about_to_hide` existiert in Godot 4.8 nicht, das Popup hing nie im Szenenbaum (Details: v0.1.6.31).

## v0.1.6.29 — 28.12.2026 (Roadmap 6.8d: Echte Arrival-Distanz `range_m` + Bookmark-Warp via `WarpToPositionCommand`)

**Status: ✅ Abgeschlossen (viertes 6.8-Inkrement — wählbare Warp-Reichweite + Bookmark-Warp end-to-end; Roadmap 6.8d damit komplett)** — Der server-authoritative Timed-Warp (6.8a-c) erhält eine vom Spieler gewählte Arrival-Distanz und Bookmark-Warps auf reine Welt-Positionen. **Wire (`protocol.rs`/`messages.rs`):** `PROTOCOL_ID` 3→4 (Change-Detector-Test aktualisiert); `WarpToCommand` (Index 11) erhält `range_m: f64`; NEU `ClientMessage::WarpToPositionCommand { position_m_f64: [f64; 3], range_m: f64 }` (Wire-Index 14, Anhängerecel) + Wire-Test. **Server-Runtime (`warp_runtime/`):** NEU reine Funktion `validate_warp_range` (endlich, `>= 0.0`, `<= MAX_WARP_RANGE_M = 1_000_000 m`) + `WarpRuntimeError::RangeTooLarge`; `ranged_dropout_position` streut in `[range_m, range_m·Streuung]` statt fest 2.500 m (`range_m = 0` = bisheriges Drop-out); `WarpRuntime::start` nimmt `range_m` + `seed` als Parameter (Caller leitet den Seed ab, damit auch Positions-Warps streuen). **Server-Wiring (`net.rs`):** `handle_warp_command` reicht `range_m` an Runtime + Instant-Pfad; NEU `WarpToPositionCommand`-Zweig (Ziel = gegebene Welt-Position, keine Ziel-Resolution, Exklusions-Radius 0.0); +3 Server-Tests (10-km-Streuung ≥ Range, Positions-Warp-Determinismus, Reichweiten-/Koordinaten-Ablehnung). **Client (`godot_bridge.rs`/`net.rs`/`lib.rs`):** NEU `#[func] warp_to_position(position: PackedFloat64Array, range_m)` (lehnt Länge ≠ 3 ab) + `send_warp_to_position` (ReliableOrdered); `warp_to_target`/`warp_to_object` erhalten `range_m`; `respond()`-Arm für `WarpToPositionCommand` (keine Direkt-Antwort) + Test. **GDScript (`overview_row_list.gd`/`overview_panel.gd`):** Warp-Menü-Einträge tragen die Reichweite via Id-Offset (`MENU_WARP_ZERO := 105` für 0 m, `MENU_WARP_BASE := 110` + `i` für `WARP_RANGES[i]` — Godot-Popup-IDs sind ein einzelnes int); `warpable` extendet auf Bookmark-Zeilen (`category == "bookmark"`); NEU `_request_warp(row, range_m)` dispatcht Entity → `warp_to_target`, Bookmark → `warp_to_position(row.pos_f64, …)`, `obj:` → `warp_to_object`. **Gates:** `cargo fmt/check/clippy` 0 Warnungen (zwei 6.8d-Lints behoben: `manual_range_contains` in `validate_warp_range`, `too_many_arguments` auf `WarpRuntime::start` via begründetem `#[allow]`); `cargo test` 223→234 (+11, alle grün); `cargo build` + `check_gdextension.sh` ok; Headless `godot --headless --quit-after 300` mit 0 `ERROR:`/`SCRIPT ERROR:` (`protocol_id=4` + `warp_mode=Timed` live bestätigt). **Hinweis:** `net.rs` (Server) und `warp_runtime/*` überschreiten das 450-Z.-Limit — Aufsplitten als eigener Refactoring-Prompt vorgemerkt (Kontinuität zu 6.8b). **Offen (manuell):** 10-km-Warp landet weiter vom Ziel als 0-km; Bookmark-RMB-Warp; Ctrl+Space bricht ab. **A2b (offen):** Exklusions-Radius für Entity-/Bookmark-Warps bleibt `0.0` (kein Sphere-Clamp der Streu-Kugel) — Design-Entscheidung für separaten Prompt.
## v0.1.6.28 — 28.12.2026 (Roadmap 6.8c: Client-FX & Menü-Warp — Timed-Warp im Godot-Client verdrahtet; `warp_fx.gd`/`warp_hud.gd` neu)

**Status: ✅ Abgeschlossen (drittes & letztes 6.8-Inkrement — Roadmap 6.8 damit komplett)** — Der server-authoritative Timed-Warp (6.8a Wire, 6.8b Server-Runtime) ist jetzt im Client verdrahtet: Bridge-Signale, Warp-FX, Warp-HUD + aktive Übersichts-Menü-Warp-Einträge. **Rust-Brücke (`godot_bridge.rs`, +161 Z.):** NEU Signal `warp_telemetry_received(phase, speed_mps, remaining_m, progress)` (~5-Hz-Telemetrie; Quittung/Fehler bleiben über das bestehende `warp_result_received`); NEU `#[func]` `warp_to_target`/`warp_to_object`/`align_to_target`/`align_to_object`/`cancel_warp` (Ziel-Resolution über `TargetRef`, zuverlässiger Channel); der Frame-Loop leert `recv_warp_telemetry()` + emittiert die Phase als stabiler Kleinbuchstaben-Name via NEU `warp_phase_name()` (alle 7 Wire-Phasen verlustfrei) — +1 Test pinnt die 7 Namen. **Client-Netz (`net.rs`, +67 Z.):** `send_warp_to_target`/`send_align_to_target`/`send_cancel_warp` (ReliableOrdered — zustandsbehaftet wie `send_warp_to_zone`) + `recv_warp_telemetry()` (symmetrisch zu `recv_warp_result`); `lib.rs`-`respond()`-Doku nachgezogen. **Warp-FX (`godot/scripts/warp_fx.gd`, neu, 149 Z.):** `extends Node` (kein `class_name`); FOV-Kick per Capture/Restore der Kamera-Basis-FOV → `WARP_FOV := 82.0` (der EINZIGE FOV-Schreibzugriff im Projekt — kein Konflikt mit chase/orbit), Speedlines (`GPUParticles3D`, Kugel-Emitter, `amount = 64 ≥ 1`, `emitting = false` Default), Warp-Glow (`OmniLight3D`), Tunnel-Vignette (radialer `GradientTexture2D` 256×256 in eigenem CanvasLayer); `start_effect()`/`stop_effect()` idempotent + headless-sicher; komplett code-seitig (kein .tscn-Edit, Muster `ship.gd::_build_engine_fx`). **Warp-HUD (`godot/scripts/warp_hud.gd`, neu, 160 Z.):** `extends Control`, Top-Center-Panel (380×84) mit Phasen-Name (5 aktive Phasen `aligning..dropout` → `hud.warp.phase_*`), Tempo + Restdistanz (über `format_utils` — keine zweite Formatierung) + Fortschritts-Balken; Anti-Flicker-Quantisierung (Tempo 50 m/s, Distanz 50 m < 10 km / 5 km darüber) + `queue_redraw`-Gate nur bei sichtbarer Änderung; `feed()` aus `warp_telemetry_received`; Panel bleibt bei `idle`/`done` geschlossen. **Selbst-Test (`warp_hud_selftest.gd`, neu, 77 Z.):** Env-Gate `RAGESPACE_WARP_SELFTEST`; prüft frische Instanz, Signatur-/Anti-Flicker-Stabilität, pure Quantisierungs-Funktionen (0/Stufen/monoton/negativ-sicher), Locale-Auflösung aller 5 Phasen + geschlossenes `idle`-Panel → `[WARP-SELFTEST] Fehler: 0`. **Verdrahtung (`main.gd`, +79 Z.):** Connects `warp_result_received`/`warp_telemetry_received` (Z. 293–294 — behebt den vorherigen `Invalid access`-Fehler, der von einer veralteten .so kam); `warp_fx`/`warp_hud`-Erzeugung mit `add_child` VOR `setup` (der Vignette-CanvasLayer hängt als eigenes Kind); `_on_warp_result` speist die 4-s-Statuszeile; Ctrl+Space per Polling (`is_action_just_pressed("cancel_warp") and Input.is_key_pressed(KEY_CTRL)` — Workaround für Godot-Akkord-Bug #63062); bei Trennung werden FX/HUD zurückgesetzt. **Übersicht (`overview_panel.gd` +66 Z., `overview_row_list.gd` +26 Z.):** Warp/Align jetzt LIVE (außerhalb des Grids, nur für warp-fähige Zeilen); `WARP_RANGES = [10/20/30/50/70/100 km]`, alle Reichweiten-Items teilen sich `MENU_WARP = 103` → `_request_warp` (`warp_to_target`/`warp_to_object`; die Range bleibt client-seitige Anzeige — das Wire trägt kein Range-Feld); Bookmarks (Entity-ID −1) bieten keinen Warp. **Action & Locales:** `controls_config.gd`-Action `cancel_warp` (Default Ctrl+Space); `hud.warp.phase_*` (5), `hud.warp.result_ok`/`result_rejected`, `controls.action.cancel_warp`, `overview.menu_warp_zero`/`menu_warp_range` in `de.json`/`en.json` (je +8 Z.) + `cockpit_locale_fallback.gd`-Fallbacks (+14 Z.). **Gates:** `cargo fmt/check/clippy` (0 Warnungen), `cargo test --workspace` **222 → 223 (+1** `warp_phase_name`**)** grün; Build + Doctor (`.so` aktuell, `gdext_rust_init` exportiert); Headless `[WARP-SELFTEST] Fehler: 0`, 0 `ERROR:`-/`SCRIPT ERROR:`-Zeilen; Regression `[OVERVIEW-SELFTEST]`/`[OVERVIEW-CHROME-SELFTEST]`/`[TACTICAL-SELFTEST]`/`[HUD-SELFTEST]` je `Fehler: 0` + UI-Smoke aktiv. **Hinweis (Limit):** `overview_panel.gd` wächst auf 487 Z. über das 450-Limit (Split bereits in 6.6f empfohlen) — eigener Refactoring-Prompt vorgemerkt; `main.gd` (1570 Z.) bleibt vorbestehend über Limit. **Offen (manuell):** Fenster-Lauf — Warp aus einer Übersichts-Zeile (0/10/…/100 km) mit FOV-Kick/Speedlines/Tunnel + HUD-Phasenanzeige; Ctrl+Space bricht ab; FOV kehrt nach dem Warp zur Basis zurück.

## v0.1.6.27 — 28.12.2026 (Roadmap 6.8b: Server-Warp-Runtime verdrahtet — Timed-Warp produktiv, `WarpMode::Timed` als Default)

**Status: ✅ Abgeschlossen (Inkrement 6.8b — Client-FX & Menü-Warp folgt mit 6.8c)** — Die 6.8a-Runtime ist zu einer server-authoritären 4-Phasen-Maschine ausgebaut und im Server-Tick verdrahtet. **Runtime (`warp_runtime.rs`, 267 → 907 Z., 7 → 15 Tests):** Ticking `None→Aligning→Accelerating→Cruising→Decelerating→Dropout` über `WarpPlan::sample`; deterministische 2.500-m-Streuung (`target_seed`/`dropout_position`, geklemmt außerhalb der Exklusions-Sphäre via `clamp_outside_exclusion` — Grid-Übergang 6.4a); Gate-Pass-Energie als `charge_gj`-Outcome (alles-oder-nichts, Entry-Kosten-Check gegen den Capacitor beim Start); Telemetrie-Snapshots (~5 Hz + bei Phasenwechsel); 8 neue Tests (u. a. voller Phasendurchlauf mit Ladung + Telemetrie, Streuungs-Determinismus, Exklusions-Respekt, 5-Hz-Gate, Ziel-Auflösung); `impl Default for WarpRuntime` (clippy `new_without_default`). **Tick-Loop (`net.rs`, Schritt 4b-bis):** Registry `warp_runtimes` (im Instant-Modus leer → No-op); Flug-Position/-Velocity werden pro Tick aus dem Plan auf die Physik überschrieben (f64→f32 explizit — Zwei-Ebenen-Regel); Gate-Pass bucht über `CombatWorld::spend_capacitor_gj` ab — scheitert die Buchung, Warp-Abbruch mit zuverlässiger `Idle`-Telemetrie; Abschluss sendet `Done` (zuverlässig) und verwirft die Runtime; Cleanup bei Disconnect und zerstörtem Schiff. **Commands:** der 6.8a-No-op-Stub wurde durch `handle_warp_command` ersetzt — Zielauflösung über `resolve_warp_aim` (Objekt ⇒ System aus `combat.ship_zone` + `space_objects`-Katalog, Entity ⇒ Physik-States), Timed-Start mit Busy-Check (`Warping`/`Dropout` blockieren), Entry-Kosten-Check und Entry-Bereinigung bei `Err` (keine Zombie-Runtimes); Instant-Sprung ohne Runtime/Energie an den Streu-Punkt (`AlignToCommand` im Instant-Modus abgelehnt); `CancelWarpCommand` idempotent; `WarpToZone`/`ActivateStargate` verwerfen eine laufende Runtime (Systemwechsel bricht den Warp ab). **Physik:** `step_all_ship_physics` erhält die Registry und überspringt Schiffe in `Warping`/`Dropout` (Runtime steuert den Flug, Input wird verworfen; `Aligning` fliegt frei weiter). **Default:** `WarpMode` `Instant`→`Timed` (`warp_mode.rs`; Env-Fallback `RAGESPACE_WARP_MODE` bleibt, der Resolve-Test pinnt jetzt `Timed`). **Tests:** 210 → 222 (+12: 8 Runtime-Tests + 4 neue Command-Tests via `WarpRig` — Timed-Start/Cancel, Align ohne Auto-Warp, Instant-Sprung zum Streu-Punkt, Ablehnung bei unbekanntem Ziel/Selbst-Ziel); Compiler-Fixes `tick as f64` (kein `From<u64> for f64`) und `target.clone()` vor `start()` (Ownership). **Gates:** `fmt`/`check`/`clippy` 0 Warnungen, alle Test-Suiten grün; Doctor ok (Client-Crate erzwungen neu verlinkt — `check_gdextension.sh` vergleicht mtimes, obwohl der Client das Server-Crate nicht linkt); Headless `--quit-after 300` mit 0 `ERROR:`-/`SCRIPT ERROR:`-Zeilen. **Hinweis:** `warp_runtime.rs` (617 Z. Produktionscode) und `net.rs` (1.876 Z.) überschreiten das 450-Z.-Limit — Aufsplitten beider Dateien als eigener Refactoring-Prompt vorgemerkt. **Test-Lücke (dokumentiert, nicht blockierend):** der Inline-Tick-Block 4b-bis selbst (Telemetrie-Versand + Capacitor-Buchung im Loop) ist nicht extrahiert und daher nicht unit-getestet — abgedeckt wird die Logik auf Runtime-Ebene (`WarpRuntime::tick`); Extraktion erst mit dem Refactoring-Prompt. **Offen (manuell):** Timed-Warp im Fenster-Lauf — HUD-Phasenanzeige folgt mit 6.8c (der Server sendet bereits `WarpTelemetry`).

## v0.1.6.26 — 28.12.2026 (Roadmap 6.8a: Warp-Protokoll & Runtime-Skeleton — Prompt 6.8, Inkrement 1/3)

**Status: ✅ Abgeschlossen (Inkrement 6.8a — Server-Runtime-Wiring folgt mit 6.8b, Client-FX mit 6.8c)** — Erste Etappe des Timed-Warp: Wire-Protokoll und deterministische Runtime-Basis, noch ohne Verhaltensänderung. **Protokoll (`protocol.rs`, `messages.rs`):** `PROTOCOL_ID` 2→3 (Change-Detector-Test aktualisiert); Anhängeregel strikt eingehalten — `ClientMessage::WarpToCommand { target: TargetRef }` (Index 11), `AlignToCommand` (12), `CancelWarpCommand` (13); `ServerMessage::WarpTelemetry` (Index 7) mit eigenem ehrlichem Wire-Enum `WarpTelemetryPhase { Idle, Aligning, Accelerating, Cruising, Decelerating, Dropout, Done }` (7 Zustände, verlustfreies `From<WarpPhase>`; `WarpPhase` selbst bleibt unverändert reine WarpPlan-Mathematik — keine Überladung, da der Client-HUD (6.8c) „Aligning" von „Accelerating" und „Idle" von „Done" unterscheiden muss). 4 neue Wire-Tests pinnen die Indizes; alle 15 bestehenden Wire-Tests behalten ihre Indizes. **Profil (`warp.rs`):** `WarpProfile` um `align_angle_deg` (Default 5.0), `align_speed_frac` (0.75) und `warp_entry_cost_gj` (10.0) erweitert — `#[serde(default)]` hält alle bestehenden `.ron`-Profile lauffähig; `WarpPlan::new` validiert die neuen Felder (finite, Bereich); Kostenregel dokumentiert: Check beim Befehl, Abbuchung beim Gate-Pass, kein Refund nach `Accelerating`. **Server (`warp_runtime.rs`, neu, 267 Z.):** deterministische Runtime-Basis ohne Ticking — `SplitMix64` (kein `rand`-Dependency), `fnv1a64` + `target_seed(TargetRef)` (stabil über Rust-Versionen, nicht `DefaultHasher`) für die späteren 2.500-m-Scatter-Kugeln, `WarpRuntimePhase` + verlustfreies `wire_phase()`, `check_entry_cost()` gegen `WarpProfile`; 7 Tests. **Verdrahtung:** `net.rs` erhält bewusst nur einen No-op-Stub-Arm (Position dokumentiert) — echte Behandlung der drei Commands folgt mit 6.8b; `client/lib.rs`-`respond()` liefert `None`. **Tests:** 197 → 210 (+13), alle grün; `cargo fmt/check/clippy` (0 Warnungen), `build` + Doctor, Headless (`protocol_id=3` live, 0 ERROR) — alle Gates grün. **Offen:** 6.8b (State-Machine-Ticking, Energie-Abbuchung, net.rs-Behandlung, ~5-Hz-Telemetrie, `WarpMode::Timed` als Produktions-Default, Grid-Übergang 6.4a) und 6.8c (Bridge-Signals, `warp_fx.gd`, `warp_hud.gd`, Overview-Menü-Warp, Ctrl+Space).

## v0.1.6.25 — 28.12.2026 (Roadmap 6.7: Tactical-Radar — Distanzringe, Zielvektoren & N-Toggle)

**Status: ✅ Abgeschlossen** — Das in 6.7 angekündigte Tactical-Radar ist umgesetzt. **T1 (`godot/scripts/tactical_overlay.gd`, neu, 206 Z.):** `Control` + `_draw` mit Full-Rect-Anker im `Hud`-CanvasLayer (`MOUSE_FILTER_IGNORE` — Targeting-Klicks gehen weiterhin an main.gd), Datenquelle `overview_panel.get_bracket_targets()` (dieselbe wie space_brackets, 6.6). Pro Ziel: (1) Distanzring — Radius über die pure Funktion `ring_radius_px()` = `20 + 60·ln(1+km)`, geklemmt auf [20, 180] px (logarithmisch, damit Nahbereiche nicht explodieren; geklemmt, damit ferne Ringe den Screen nicht zudecken); (2) Distanz-Label über `format_utils.format_distance` (6.6-Einheiten-Logik AU/km/m, keine zweite Formatierung); (3) gepunkteter Zielvektor vom Screen-Zentrum (Strich 10 / Lücke 8 px, Alpha ≤ 0,45 — die Welt bleibt lesbar). Ziele hinter der Kamera werden übersprungen (`is_position_behind`). Anti-Flicker: Distanz-Quantisierung in den 6.6-Stufen (50 m unter 10 km, 5 km darüber — wie `cockpit_sensors.gd`) + Redraw-Gate (Zielmenge/Auswahl/quantisierte Distanz ≥ 50 m/Screen-Position px-genau). Zielnamen bleiben bewusst weg (`get_bracket_targets()` führt keine). **Godot-4.8-Gotcha:** `draw_string()` ist `(font, pos, text, alignment, width, font_size, modulate)` — nicht die Godot-3-Reihenfolge (Color an 4. Stelle); der Parse-Fehler kostete einen Gate-Lauf. **T2 (`main.gd`, 1475 → 1493 Z.):** Preload-Const + Var; Erzeugung/Hängen **vor** `space_brackets` (Z-Order-Grant: Ringe liegen unter den Klammern), `setup(overview_panel, camera)`, `visible = true` (Default AN); Toggle-Polling in `_handle_gameplay_actions()` nach den Modal-Guards (`is_action_just_pressed("hud_tactical")`); `update()` in `_update_space_structures()` direkt nach `space_brackets.update()`. **T2.1 (`controls_config.gd`, netto 448 Z. — Limit):** Aktion `"hud_tactical"` direkt nach `"overview"` in der ACTIONS-Liste (L37), Default-Binding `[_key(KEY_N)]` (L257); die Godot-4.8-Cruise-Gotcha-Kommentare (4 → 2 Zeilen, Inhalt erhalten) komprimiert, damit die 2 neuen Zeilen ins 450-Limit passen; das Rebinding-Menü übernimmt die Aktion automatisch (ACTIONS-Loop). **T2.4 (Locales, de/en-Parität):** `controls.action.hud_tactical` (de „Tactical-Radar ein/aus" / en „Toggle tactical radar") in de.json/en.json (L96, nach `controls.action.overview` — die Gruppe folgt der ACTIONS-Reihenfolge, nicht dem Alphabet); `hud.tactical_range` („Reichweite"/„Range") in de.json/en.json (L42) + `cockpit_locale_fallback.gd` — das Overlay konsumiert für die Label `format_utils` direkt, der Key bleibt als Reserve bestehen (bewusste Entscheidung, nicht tot gezeichnet). **T2.5 (`godot/scripts/tactical_overlay_selftest.gd`, neu, 85 Z.):** 10 Checks — No-op ohne Verdrahtung, Stubb-Panel ohne Ziele, Setup-Vertrag (Panel+Kamera), **Startzustand-Vertrag `visible == true`** (T2.3/T2.5), `ring_radius_px()`-Klemmung/Monotonie/Logarithmus-Sicherheit (0/negativ/1e9) + strenger Anstieg 0..5 km; stabiles Tag `[TACTICAL-SELFTEST] Fehler: 0`. **Gates:** Rust unverändert (0-Diff `crates/`, `PROTOCOL_ID` bleibt 2); `cargo fmt/check/clippy/test/build` + Doctor grün; Headless-Normallauf 0 `ERROR:`-/`SCRIPT ERROR:`-Zeilen; alle vier Selbst-Tests (Tactical/Overview/HUD/Chrome) `Fehler: 0`. Die beiden neuen `.uid`-Dateien (`tactical_overlay.gd.uid`, `tactical_overlay_selftest.gd.uid`) wurden per `--import` erzeugt und sind mit einzubinden. **Offen (manuell):** Fenster-Lauf — N-Taste toggelt die Ringe an/aus (Default an), Ringe liegen unter den Brackets, Rebinding im Steuerungs-Menü sichtbar als „Tactical-Radar ein/aus"; der Toggle-Polling-Zweig liegt in main.gd und ist headless nicht nagelbar.

## v0.1.6.24 — 28.12.2026 (Roadmap 6.6h: User-Bugliste — Panel-Fixes + Default-Asteroidenfeld server-seitig abgeschaltet)

**Status: ✅ Abgeschlossen** — Sechs User-Meldungen zum Uebersichtspanel (u. a. die offenen Punkte aus v0.1.6.23: Rechts-Snap, 0,5-s-Distanz-Update, Platzhalter-Asteroiden; dazu Tabelle-Skalierung, Viewport-Clamp und Pin/✕). **T1 (`overview_row_list.gd`, 299 → 300 Z.):** Der Feedback-Loop ist nach der „besseren“ Variante des Prompts entfernt — `_relayout_columns()` setzt nicht mehr `row_panel.custom_minimum_size.x = size.x` (seit 6.6e; ersetzt durch Kommentar), die Zeile kann ihr Minimum nicht laenger selbst treiben und schmiegt sich frei an die gemessene Scrollbreite an; Spaltenbreiten folgen weiterhin `avail` (Obergrenze aus 6.6d/6.6e bleibt aktiv). **T2+T3 (`overview_window_chrome.gd`, 450 → 447 Z.):** Neues `_move_panel_box_clamped(target)` clamt Drag-Ziele gegen den Viewport (`clampf(..., 0.0, maxf(0.0, vp - panel))` — das `maxf` schuetzt Viewports kleiner als das Panel; das Fenster bleibt komplett sichtbar) plus Rechts-Snap: liegt die rechte Kante danach 0..`EDGE_SNAP_PX` (10 px) vom Rand entfernt, wird der Abstand exakt auf 10 px gesetzt (nicht buendig, nicht ueber). Der `_input()`-Drag-Pfad laeuft jetzt durch die Helper-Funktion; der Resize-Grip clampt Zielgroessen analog gegen die Viewport-Grenzen — ausgegliedert als pure Funktion `_clamp_resize_target(target, pos, vp)` (Floor auf ganze Pixel), damit der Selbst-Test sie viewport-unabhaengig pruefen kann. Kommentare komprimiert, damit die Datei unter dem 450-Limit bleibt (Prompt: „KEINE ZEILE MEHR HINZUFUEGEN ohne Kompromiss“). **T4 (`overview_model.gd`, 450 Z. — exakt am Limit):** Distanzwerte aktualisieren nur noch alle `DIST_REFRESH_MS := 500` ms — Variante A (Prompt-Empfehlung): `_dist_cache`/`_last_dist_ms`-Throttling in `_make_row()`, Cache bei Reset/Erase geleert; Selbst-Test-Sonde ergaenzt. **T5 (Chrome-Datei + Selbst-Test):** Pin/✕-Buttons tragen jetzt explizit `MOUSE_FILTER_STOP` (`_make_icon_button()`; Strip und Grip ebenso STOP, pin-aware `IGNORE`-Toggles unveraendert) — der Klick kann nicht mehr am Button vorbei (Prompt-Diagnose „vielleicht MOUSE_FILTER_IGNORE (das waere Bug)“ ist damit erledigt); die Signals waren schon verdrahtet (`pressed` → `_toggle_pin`/`_on_close_pressed`), die Positionierung schon in 6.23 gefixt. **T6 (Rust, `net.rs` + `main.rs`):** `ServerRunConfig.default_asteroid_field: bool` — der Produktions-Start faehrt jetzt `CombatWorld::new()` (leere Kampfschaden-Welt, die 6 Default-Platzhalter-Asteroiden #1000001–#1000006 sind weg); `with_default_asteroid_field()` bleibt fuer Tests (combat.rs unveraendert; die combat-Tests bleiben unveraendert wie vom Prompt gefordert), 13 Test-/Initialisierungs-Stellen pinnen `true`, `PROTOCOL_ID` bleibt 2. Die Guertel-Eintraege in der Uebersicht („Sol Alpha I — Asteroidenguertel 1“ etc.) sind Katalog-Zonenobjekte und bleiben unberuehrt. **Selbst-Test (`overview_window_chrome_selftest.gd`, 258 Z., 32 `_check`-Aufrufstellen):** Szenario 8 (Drag-Clamp + Rechts-Snap live durch den `_input()`-Pfad — Headless-Chirurgie: `_panel_w/_panel_h` temporär auf 40.0, da der 64×64-Headless-Viewport kleiner ist als das Panel; Resize-Clamp pure: 800×600 @ 100/50 ⇒ 700×550) und Szenario 9 (Pin/✕ end-to-end per `pressed.emit()`: Pin fixiert Strip+Grip auf IGNORE, zweiter Emit entfixiert + `_fixed_state` leer, ✕ ⇒ `visible == false`). **Gates:** `cargo fmt --all --check` / `cargo check --workspace` / `cargo clippy --workspace --all-targets` alle EXIT 0, 0 Warnungen; `cargo test --workspace` EXIT 0 — **197 passed / 0 failed**; `cargo build --workspace` EXIT 0 + Doctor `./scripts/check_gdextension.sh` EXIT 0 (nach `cargo clean -p ragespace_client` + Rebuild — der Doctor durchsucht die Quellen aller Crates nach Quelle-neuer-als-`.so`, auch wenn nur `ragespace_server` geaendert wurde). Headless `godot --headless --path godot --quit-after 300`: 0 `ERROR:`-/`SCRIPT ERROR:`-Zeilen; `RAGESPACE_OVERVIEW_SELFTEST=1`: `[OVERVIEW-SELFTEST] Fehler: 0` + `[OVERVIEW-CHROME-SELFTEST] Fehler: 0`. **Offen (manuell):** Fenster-Lauf — Tabelle skaliert bei 760×640 → 400×500 ohne Ueberlauf; Drag am rechten Rand rastet mit exakt 10 px Abstand ein; Distanz-Änderungen nur noch alle 0,5 s; Pin/✕ per Klick funktionierend; Server-Start → Uebersicht zeigt keine Asteroiden-Zeilen mehr (nur Zonen, Planeten, Monde, Stationen). **Godot-4.8-Gotcha:** `var x := …` auf konstant-arithmetischen Ausdruecken kann die Typinferenz lahmlegen (ProjektKomplettdurchlauf scheitert, Kaskade aus `Nonexistent function 'new'`) — explizite `: float`-Deklaration verwenden. **Hinweis:** `overview_model.gd` steht exakt auf dem 450-Limit (kein Puffer) — Split-Follow-up empfohlen (Praezedenz 6.6b/v0.1.6.11).

## v0.1.6.23 — 28.12.2026 (Roadmap 6.6: Übersichtspanel-Geometrie-Fix — Fenster 760×640, kein Überlauf)

**Status: ✅ Abgeschlossen** — User-Bugliste: „das fenster ist viel zu klein … stecknadel und X rechts … zeilen ragen ueber den Rahmen“. **T1 (`overview_window_chrome.gd`, 450 Z.):** `_apply_panel_box()` Floating-Zweig setzt `offset_right = offset_left + _panel_w` / `offset_bottom = offset_top + _panel_h` — die Floating-Offsets sind relativ zum TOP_LEFT-Anker; vorher stand dort die reine Breite, was bei `x != 0` (jede Platzierung beim Oeffnen) die Box-Rechtecke invertierte/verfaelschte — der Bug hinter „Fenster klein links, Pin/✕ rechts am Schirmrand“. **T2 (`overview_panel.gd`, 421 Z.):** Defaultgroesse 520×541 → **760×640**; Doppel-Titel entfernt (Titel lebt nur im 44-px-Band); Schnellaktions-Buttons `SIZE_EXPAND_FILL` + `custom_minimum_size = ZERO` + `clip_text` (Godot 4.8: ohne `clip_text` ist ein Button immer textbreit); Kopfzeilen-Buttons `clip_text`; `_on_row_list_columns_resized()` clamped `avail` gegen `_panel_box.size.x - 36` — die Kopfzeile liegt ausserhalb des Scrolls und lieferte ihren Min-Width aus der MESSUNG in den Content (Feedback-Loop: +4×Separation pro Layout-Pass ⇒ Runaway bis 828 px, Zeilen ragten rechts ueber den Rahmen). **Gates:** Headless-Probe (temporär, geloescht): `BOX (760×640)`, `CONTENT (760×640)`, `CONTENT-MIN 755 < 760`; `[OVERVIEW-SELFTEST] Fehler: 0`; Rust unveraendert (0-Diff `crates/`, `PROTOCOL_ID` bleibt 2). **Offen (manuell):** Fenster-Lauf — Tabelle skaliert mit der Fenstergroesse, Pin/✕ am Fensterrand; Rest der User-Bugliste (Rechts-Snap, 0.5-s-Distanz-Update, Platzhalter-Asteroiden) folgt in v0.1.6.24.

## v0.1.6.22 — 28.12.2026 (Roadmap 6.6g: Uebersichts-Rahmen — SVG verworfen, ZIELENSENSOREN-Look)

**Status: ✅ Abgeschlossen** — User-Wunsch: „verwerfe das ui svg und erstelle einen rahmen um das fenster wie oben links ZIELSENSOREN". **T1 (`overview_frame_builder.gd`, 101 → 70 Z.):** Der Rahmen trägt jetzt den Stil des HUD-Sensors-Panels — `CONTENT_FILL` = `#155382` @ 58 %, `BAND_FILL` = gleicher Ton @ 78 %, `EDGE` = `#29c5ff`, Rand 1 px (vorher 2 px `#276f9b`), Radius 4; die Eckwinkel-Akzente (`_build_corner_accents`/`_corner_bar` + Konstanten) sind entfernt. **T2 (`overview_panel.gd`, 450 → 407 Z.):** Der SVG-Asset-Pfad ist vollstaendig entfernt (`USE_FRAME_ASSET`/`FRAME_PATH`/`FRAME_REGION` + TextureRect/AtlasTexture-Zweig + push_warning-Diagnose); der Rahmen ist jetzt immer der Builder, die Titelzeile „Übersicht (O)" immer sichtbar (vorher nur Asset-Pfad), obere Content-Marge immer 52 (44-px-Band + 8), Chrome-Aufruf `build(..., 52, false)`. **T3 (Assets):** `godot/assets/ui/overview_frame.svg` + `.import` per `git rm` entfernt; das Duplikat `assets_data/ui/ui/ui.svg` bleibt ungetrackt (identischer Inhalt, Entscheidung offen). **Gates:** `[OVERVIEW-SELFTEST] Fehler: 0` + `[OVERVIEW-CHROME-SELFTEST] Fehler: 0`; normaler Headless-Lauf 0 `ERROR:`-/`SCRIPT ERROR:`-Zeilen; Rust unveraendert (0-Diff `crates/`, `PROTOCOL_ID` bleibt 2). **Offen (manuell):** Fenster-Lauf — Rahmen mit dunkelblauer Flaeche + 1-px-cyanem Rand, Titelzeile im Band, Pin/✕/Resize wie bisher.

## v0.1.6.21 — 28.12.2026 (Roadmap 6.6f: „Übersichts-Tooltips — gemeinsame StyleBox-Optik + Tasten-Hinweis“)

**Status: ✅ Abgeschlossen** — Styled Tooltips für die Schnellaktions-Buttons der Auswahl-Box im Übersichtsfenster (Nacharbeit zu 6.6, kein Rusteingriff). **T1 (`godot/scripts/tooltip_style.gd`, neu, 57 Z.):**gemeinsamer Tooltip-Helper (`extends RefCounted`, kein `class_name`, `preload`-Singleton) — Design-Konstanten `TOOLTIP_BG` `#1d2c3a`, `TOOLTIP_BORDER` `#8ce4ff`, `TOOLTIP_BORDER_W` 1, `TOOLTIP_RADIUS` 2, `TOOLTIP_MARGIN` 6, dazu `make_stylebox()` (frischer `StyleBoxFlat` pro Aufruf), `apply(target, font_size)` (Theme-Overrides `tooltip_panel` + `tooltip_label`) und `binding_hint(action)` (idempotentes `CONTROLS.ensure_loaded()`, erster Bindungs-Text aus `binding_texts()` als `" [T]"` — leerer String ohne Bindung, nie leere Klammern). **T2 (`overview_panel.gd`, 450 Z.):**Der Schnellaktions-Loop setzt `tooltip_text` = Aktions-Name (spiegelt den formatierten `button.text`, nicht den rohen Locale-Key) + Klammer nur bei „Ziel aufschalten“ (`menu_lock`, via `binding_hint("target_nearest")`), dazu `TOOLTIP_STYLE_SCRIPT.apply(button, tip_font)` mit live gelesener Schriftgröße (`get_theme_font_size("font_size")`, nie hartkodiert). **T3 (`overview_window_chrome_selftest.gd`, 228 Z.):**Szenario 7 mit 4 Checks — Helper-Konstanten == Design-Vertrag, `make_stylebox()` erfüllt ihn exakt (Fläche/Rand/1-px-Border/Ecken/Abstände), jeder Schnellaktions-Button trägt ein `tooltip_panel`-Override mit Fläche + Rand, `tooltip_label`-Override == aktuelle Panel-Schriftgröße; stabiles Tag `[OVERVIEW-CHROME-SELFTEST] Fehler: 0`. **Gates:**Rust unverändert (0-Diff `crates/`, `PROTOCOL_ID` bleibt 2); `[OVERVIEW-SELFTEST] Fehler: 0` + `[OVERVIEW-CHROME-SELFTEST] Fehler: 0`; normaler Headless-Lauf 0 `ERROR:`-/`SCRIPT ERROR:`-Zeilen; `const Color("#1d2c3a")` per Headless-Sonde verifiziert (Godot 4.8 parst die `#`-Form). **Offen (manuell):**Fenster-Lauf — Tooltips beim Hover mit dunkler Fläche + cyanem Feinrand; Schriftgröße folgt dem Panel-Theme. **Hinweis:** `overview_panel.gd` stand nach Clines Diff bei 454 Zeilen; der Assistent hat Kommentare komprimiert — die Datei steht jetzt exakt auf dem 450-Limit (kein Puffer), ein dedizierter Split-Follow-up (z. B. Auswahl-Box-/Schnellaktions-Bau in einen Helper) bleibt daher empfohlen (Präzedenz v0.1.6.11). v0.1.6.20 bleibt für den Tactical-Overlay-Prompt reserviert (s. v0.1.6.19).

## v0.1.6.19 — 28.12.2026 (Roadmap 6.6e-Fix: „Übersichts-Zeilen überstehen das Fenster — harte Breiten-Obergrenze + Clip + Rahmen-Diagnose“)

**Status: ✅ Abgeschlossen** — Manueller Sicht-Befund (Zeilen ragen über den rechten Fensterrand, SVG-Rahmen im Fensterlauf nicht sichtbar) nach 6.6c/6.6d. **T1 (`overview_row_list.gd`, 299 Z.):** `column_widths()` erhält eine harte Obergrenze — falls die Spaltensumme (möglichst durch `COL_DIST_MIN_W` 56 px bei sehr schmaler Breite) größer als `avail` ist, werden alle Spalten proportional skaliert (`k = avail/total`): Zeilen überstehen nie. **T2:** `_relayout_columns()` setzt zusätzlich `row_panel.custom_minimum_size.x = size.x` — ein veralteter Mindestwert aus der Zeilen-Erzeugung (vor dem ersten Layout) kann die Zeile nicht mehr überstehen lassen. **T3 (`overview_panel.gd`, 446 Z.):** `scroll.clip_contents = true` am Zeilen-ScrollContainer (Zeilen malen nie über den Rahmen) + `push_warning`-Diagnose im `_build_frame`-Fallback-Pfad (meldet fehlenden SVG-Import mit Hinweis `--import`). **Gates:** Rust unverändert (0-Diff `crates/`, `PROTOCOL_ID` bleibt 2); `[OVERVIEW-SELFTEST] Fehler: 0` + `[OVERVIEW-CHROME-SELFTEST] Fehler: 0`; normaler Headless-Lauf 0 `ERROR:`-/`SCRIPT ERROR:`-Zeilen; alle Zeilenzahlen < 450. **Offen (manuell):** Fenster-Lauf — Zeilen bündig im Rahmen bei 200/520/900 px; falls der SVG-Rahmen weiterhin unsichtbar bleibt: Output-Konsole nach dem `push_warning`-Hinweis prüfen und einmal `godot --headless --path godot --import` ausführen. Hinweis: v0.1.6.15 bewusst übersprungen; Tactical-Overlay-Prompt auf v0.1.6.20 umnummerieren.

## v0.1.6.18 — 28.12.2026 (Roadmap 6.7b: „Cockpit-HUD-Follow-up — Legacy-Ueberlagerung aus, Konsolen-Unterrand & Sensors-Init")

**Status: ✅ Abgeschlossen** — Manueller Sicht-Befund (altes Schild/Panzerung/Rumpf-Panel links + angeschnittene Konsolenunterkante) schliesst den 6.7b-Follow-up. **T1 (`main.tscn`):** `InfoLabel` + `StatusPanel` auf `visible = false` (nicht geloescht — `main.gd` haelt `@onready`-Refs darauf, Z. 148/151–156; die Werte traegt jetzt die Vektor-Konsole). **T2 (`cockpit_hud.gd`, 427 Z.):** `CONSOLE_BOTTOM_MARGIN_FRAC := 0.02` + `console_rect()` rechnet die Unterrand-Marge ein (Goldwert @1920×1080: y = 1080 − 21,6 − 132,775 ≈ **925,62**, vorher buendig 947,22). **T3 (`cockpit_sensors.gd`, 140 Z.):** `build()` endet mit `clear()` — Sensors-Panel startet im Leerzustand („Kein Ziel"), statt vor dem ersten `feed()` alle Detailzeilen sichtbar zu zeigen. **T4 (`cockpit_hud_selftest.gd`, 95 Z.):** Goldwert-Assertion auf die Unterrand-Marge umgestellt + neuer Check (6): Sensors-`none`-Label nach `build()` sichtbar → **16 Checks, `[HUD-SELFTEST] Fehler: 0`**. **Gates:** Rust unveraendert (0-Diff `crates/`, `PROTOCOL_ID` bleibt 2); Headless normal 0 `ERROR:`-/`SCRIPT ERROR:`-Zeilen; alle Zeilenzahlen < 450. **Offen (manuell):** Fenster-Lauf — Konsole nicht mehr angeschnitten, altes HUD weg, Sensors-Panel „Kein Ziel" oben links. Hinweis: v0.1.6.15 bewusst uebersprungen.

## v0.1.6.17 — 28.12.2026 (Roadmap 6.7c-Fix: „Status-Balken SHO/ARM/HUL dicht — passen in die SVG-Trapez-Region")

**Status: ✅ Abgeschlossen** — Manueller Sicht-Befund: die drei Zeilen SHO/ARM/HUL der Cockpit-Konsole überstanden die linke SVG-Trapez-Region (`REGION_LEFT`, Höhe 43 SVG-Einheiten ≈ 49 px bei 1920×1080) nach unten — HUL ragte über den Balken in die Slot-Zeile. Ursache: Zeilenmaß (Label-Font 12 → ~14 px Zeilenhöhe + Separation 3 + Balken-Minimumshöhe 10) ergab ~58 px für drei Zeilen. Fix in `godot/scripts/cockpit_hud.gd` (423 Zeilen): `_bar_column()` erhält `dense`-Flag — dichte Variante (Separation 1, Label-/Wert-Font-Basis 10, Balken-Minimum 20×8) für die 3-zeilige linke Spalte, rechte PWR/SYS-Spalte (2 Zeilen) unverändert. Zeilenmaß dicht ≈ 44 px < 49,2 px Regionshöhe @ 1920×1080; skaliert mit `s` wie alle HUD-Texte (Clamp ≥ 8 px). **Gates:** Rust unverändert (0-Diff `crates/`); Headless `RAGESPACE_HUD_SELFTEST=1` → `[HUD-SELFTEST] Fehler: 0`; normaler Headless-Lauf 0 `ERROR:`-/`SCRIPT ERROR:`-Zeilen. **Offen (manuell):** Sicht-Check im Fenster-Lauf (alle drei Zeilen vollständig im Trapez, resize-stabil). Hinweis: v0.1.6.15 wurde bewusst übersprungen (6.6c/6.6d liefen als v0.1.6.16).

## v0.1.6.16 — 28.12.2026 (Roadmap Prompt 6.6c/6.6d: „Übersichts-Fenster — SVG-Vektor-Rahmen, proportionale Spalten & Mausrad-Clamping")

**Status: ✅ Abgeschlossen** — Das Übersichtsfenster rendert jetzt auf dem SVG-Vektor-Rahmen statt dem prozeduralen StyleBoxFlat: `godot/assets/ui/overview_frame.svg` (aus `assets_data/ui/hud/ui.svg` verschoben, res://-Import — ein Headless-Editor-Lauf erzeugt `overview_frame.svg.import` + `.ctex`; ein reiner Spiel-Lauf importiert nicht), `USE_FRAME_ASSET := true` + `FRAME_PATH` in `overview_panel.gd`, AtlasTexture-Crop `FRAME_REGION` + `STRETCH_SCALE` (Aspect Box == Crop ⇒ kein Letterboxing). **Bugfix (Leak + Unsichtbarkeit):** Die TextureRect wurde nie geparentet — verwaist ⇒ Rahmen unsichtbar + „1 resources still in use"/DummyTexture-RID-Leak beim Beenden; jetzt `_panel_box.add_child(rect)` + `MOUSE_FILTER_IGNORE` + FULL_RECT-Preset (Builder-Muster: add_child vor Offsets). **Spalten (6.6d):** `overview_row_list.gd` auf proportionale Breiten umgestellt (`COL_GLYPH_FRAC` 0.06, `COL_DIST_FRAC` 0.19, `COL_TYPE_FRAC` 0.15, `COL_SPEED_FRAC` 0.13, `COL_DIST_MIN_W` 56, `COL_SEP` 4): `static column_widths(avail)` als Single Source of Truth (Name federt, Summe = avail − 4×COL_SEP), Signal `columns_resized(avail)` + `_relayout_columns()` auf `resized` teilt die Breite mit der Kopfzeile, Zeilenbau nutzt dieselbe Funktion (HBox-Separation). **Mausrad (6.6d):** Clamping in `main.gd` über `overview_panel.window_rect()` — Zeiger über dem Panel ⇒ Event bewusst nicht konsumiert (die ScrollContainer-Kette scrollt), sonst Zoom/Throttle; Parse-Fehler (`over_panel` Type-Inferenz bei ungetypter Panel-Referenz) durch explizites `var over_panel: bool` behoben. **Locale:** `hud.tactical_locked` (de „GESPERRT", en „LOCKED") in `de.json`/`en.json` + `cockpit_locale_fallback.gd`. **Selbst-Test:** Szenario 5 fährt eine synthetische zweite Chrome-Instanz (`CHROME.new()` + `build(..., false)`, unabhängig vom aktiven Asset-Pfad), `_buttons_inside_band(chrome)` parametrisiert; neues Szenario 6 prüft den Asset-Pfad (Strip = `TITLE_BAND_FRAC`×Höhe, Pin/Close im Band) mit sichtbarem `Hinweis` bei Überspringen; Godot-4.8-Gotchas dokumentiert: `get_theme_constant_override` existiert nicht (→ `get_theme_constant`), `:=` leitet bei Variant-Vergleichen keinen Typ ab, `build()` parentet Box/Content nicht (Orphans im Test selbst freeen). **Gates:** Rust `cargo fmt --all --check`/`check`/`clippy --workspace --all-targets`/`test` grün (0 Warnungen); `cargo build --workspace` + Doctor `check_gdextension.sh` OK; Headless (`godot --headless --path godot --quit-after 300`) normal + `RAGESPACE_OVERVIEW_SELFTEST=1` + `RAGESPACE_UI_SMOKE=1`: 0 `ERROR:`-/`SCRIPT ERROR:`-Zeilen, `[OVERVIEW-SELFTEST] Fehler: 0`, `[OVERVIEW-CHROME-SELFTEST] Fehler: 0` (Asset-Pfad aktiv, Szenario 6 gelaufen), UI-Smoke Schritt 1 ok, keine RID-/ObjectDB-Leaks. **Offen (Nacharbeit):** `tactical_overlay.gd` (6.7-Follow-up, Entfernungsringe/Vektoren) bleibt offen; manuelle Sicht-Checks (Rad über Panel vs. daneben, Tabelle bei 200 px, SVG-Schärfe) erfordern einen Fenster-Lauf.

## v0.1.6.13 — 27.12.2026 (Roadmap Prompt 6.13: „Cockpit-HUD — Vektor-Konsole, Sensors-Split & HUD-Selbst-Test")

**Status: ✅ Abgeschlossen (Nacharbeit zu 6.7)** — Das Cockpit-HUD rendert jetzt auf dem Vektor-Asset `godot/assets/ui/hud_console.svg` (aus `assets_data/ui/hud/hud.svg` verschoben, ViewBox 1040×116, `res://`-Import via `ResourceLoader`, `STRETCH_SCALE`) statt der PNG-Rastergrafik `ui2.png`: Die Konsole ist eine **pure Funktion** `console_rect(viewport)` (Breite = `CONSOLE_W_FRAC` 0,62 · Viewport-Breite, Höhe aus dem SVG-Aspekt 116/1040, horizontal zentriert am Viewport-Boden); `_relayout` (per `_root.resized`) transformiert die vermessenen SVG-Regionen 1:1 (Trapz-Sicherheitsrechtecke `REGION_LEFT` 260,28,130,43 / `REGION_RIGHT` 650,28,130,43 — die volle BBox liesse Text aus dem schrägen Rand laufen — plus `REGION_MAIN` 401,10,238,63 und die **6 Slot-Platten** `SLOT_RECTS` 148/273/398/523/648/773 × 83, je 119×27) mit Scale `s`; Schriftegrößen skalieren mit `s` (`_scaled_label`, Clamp ≥ 8 px), feste Wertespalten (`custom_minimum_size.x` = px × Faktor) gegen Jitter. **Palette exakt aus der SVG:** Füllung `#155382` @ 58 %, Akzente `#29c5ff`/`#8ce4ff`/`#9be8ff`, Text `#d8ecf8`, Warn `#ff9a3c`, Gut `#7ce87c`. **SHO/ARM/HUL** bekommen echte Snapshot-Werte + rohe %-Anzeige im Wertespalten-Label (`_apply_bar` setzt `"%d%%"`), Steps-Quantisierung und Hull-Pulse (< 25 %, Peak 1,3 HDR) bleiben; **PWR/SYS** sind Platzhalter „(demnächst)" über den *bestehenden* Key `overview.action_soon` (de/en-JSON + beide Fallback-Tabellen — **keine neuen Locale-Schlüssel**, Parität 234 = 234 verifiziert), Balken gedimmt/leer; der Rust-Nachtrag (Capacitor-Export über `godot_bridge.rs`) ist in ROADMAP 6.7 dokumentiert. **Dateilimit-Split (450 Zeilen):** `cockpit_sensors.gd` (137 Zeilen — Target-Sensors-Panel oben links, fixe 24/24→320/268 px, **skaliert nicht** mit der Konsole; `setup/build/refresh_static/feed/clear`, Distanz quantisiert 50 m/5 km in f64 nach der Zwei-Ebenen-Regel; Zugriff auf Palette/Helfer per ungetypter `_hud`-Referenz — kein Preload-Zirkel) und `cockpit_hud_selftest.gd` (89 Zeilen — Env-Gate `RAGESPACE_HUD_SELFTEST`, 15 Checks: Slot-/Regions-Konstanten = SVG-Messwerte im ViewBox, Geometrie-Goldwerte 1190,4/364,8 @ 1920×1080, Palette = SVG-Hex ± 1/255, SVG-Import-Textur 1040×116, Live-Layout nach 2 Frames ± 1 px; Ausgabe `[HUD-SELFTEST] Fehler: N`). `cockpit_hud.gd` 418 Zeilen. **Godot-4.8-Gotcha:** `:=` kann den Typ einer Helper-Rückgabe **nicht** ableiten, wenn der Empfänger eine ungetypte Member-Referenz ist (Variant) — Parse-Fehler in `cockpit_sensors.gd`/`cockpit_hud_selftest.gd` kippten das Preload-Kaskade bis `main.gd` („Failed to compile depended scripts", `new()` auf Nil); Fix: explizite Annotationen (`var label: Label = _hud._make_label(...)`, `var plate: Control = ...`). Gates: `cargo fmt --all --check`/`cargo check --workspace`/`cargo clippy --workspace --all-targets` EXIT 0, **0 Warnungen**; `cargo test --workspace` EXIT 0, **197 passed / 0 failed**; `cargo build --workspace` + Doctor `scripts/check_gdextension.sh` EXIT 0 (keine Rust-Änderung — Baseline-Re-Run). Headless-Läufe (`godot --headless --path godot --quit-after 300`, normal + `RAGESPACE_HUD_SELFTEST=1`, nach `godot --import` für den SVG-Import): EXIT 0, **0 `ERROR:`-/`SCRIPT ERROR:`-Zeilen**, `[HUD-SELFTEST] Fehler: 0`, Snapshot #30, Schiff `frigate_01` gespawnt. Hinweis: `main.gd` liegt bei 1 468 Zeilen über dem Limit — Refactoring separat einzuplanen (wie in v0.1.6.4 notiert).

## v0.1.6.12 — 27.12.2026 (Roadmap Prompt 6.7: „Cockpit-HUD & Tactical-Radar — Cockpit-Kern")

**Status: ✅ Abgeschlossen (Cockpit-Kern; Tactical-Radar-Nacharbeit explizit offen)** — Das zentrale Cockpit-HUD ist implementiert: Neu `godot/scripts/cockpit_hud.gd` (449 Zeilen, `CanvasLayer`, kein `class_name`) — Konsolen-Gerüst über `assets_data/ui/hud/ui2.png` (1344×756, außerhalb von `res://`: `FileAccess.file_exists` + `Image.load_from_file` + `ImageTexture.create_from_image`, Muster wie `overview_panel.gd`; `TextureRect` mit `STRETCH_KEEP_ASPECT_COVERED`, bottom-wide-Anker, Höhe aus dem Textur-Aspekt bei jedem Viewport-Resize) plus prozedurale `Control`-Panels (keine weiteren PNG-Layer): (1) **Fünf Zustands-Balken** (SHO/ARM/HUL links, PWR/SYS rechts) als `TextureProgressBar` im Steps-Look — Segment-Texturen per Code erzeugt (8-px-Zellen, 2-px-Durchlässige-Spalten, Cache je Schlüssel+Segmentzahl), Segmentzahl aus `max_*_hp` (50 HP/Segment, geclampt 4–12), Füllung live aus dem World-Snapshot, **Hull-Pulse unter 25 %** per `modulate`-Sinus (Peak 1,3 — HDR über der Glow-Schwelle 1,2 bei ACES; Pattern wie `procedural_structures.gd`, bewusst ohne `ShaderMaterial`). Da `ShipSnapshot` **keine** Capacitor-/Power-Felder trägt (verifiziert in `messages.rs`), spiegelt PWR den lokalen Throttle (Parameter von `main.gd`) und SYS die Cruise-Phase (`cruise_state/4`). (2) **Modul-Rack:** sechs Alignments-Platten 1:1 auf die per Alpha-Läufe gemessenen Konsolen-Slots (`SLOT_RECTS`, Zeilenband y 717–745) — Status-Text (`READY/ACTIVE/COOLDOWN`) folgt erst mit dem server-seitigen Fitting-Spiegel (die 19 `hud.*`-Schlüssel enthalten ihn nicht). (3) **Velocity-Zentrum** über der Konsole (`format_utils.gd`: m/s → km/s → AU/s) + Thrust-%/Statuszeile (`cruise_state` → `thrust_ready/spool/active/cooldown`). (4) **Target-Sensors-Panel** oben links (prozedural, `StyleBoxFlat`): Zielname (`ship_template_id`), Typ (aktuell nur `overview.type_ship`), Distanz in **f64** (`Vector3` aus dem Snapshot, Zwei-Ebenen-Regel) mit der 6.6-Quantisierung (50 m / 5 km) + Tempo, Ziel-Schild/-Hull-Balken; „Kein Ziel gesperrt" bei losem Lock. Verdrahtet in `godot/scenes/main.gd`: Preload-Konstante (~77), Instanziierung als `HudCanvas` unter `$Hud` (~298–300), `cockpit_hud.feed_snapshot(snapshot, own_entity_id, _throttle)` im Snapshot-Handler (~1183), `cockpit_hud.reset()` bei Trennung (~1254). **Locales:** 19 neue `hud.*`-Schlüssel (`hud.bar_*`×5, `hud.sensors_*`×5, `hud.speed_*`×3, `hud.thrust*`×5, `hud.velocity`) in `assets_data/locales/de.json` + `en.json` und spiegelgleich in neu `godot/scripts/cockpit_locale_fallback.gd` (Merge-Muster wie `overview_locale_fallback.gd`, Prompt 6.6); Parität über alle drei Quellen geprüft (alle 16 vom HUD genutzten Schlüssel vorhanden, Fallback-Werte = JSON-Werte). Neu `godot/scripts/format_utils.gd` (geteilte Distanz-/Tempo-Formate). **Godot-4.8-API-Gotcha (per `get_property_list()` verifiziert):** `TextureProgressBar` ist auf `Range` rebased — es gibt **kein** `show_percentage` und **kein** `texture_background` (→ `texture_under`); ein nicht existierendes PropertyWrite bricht `_bar_column` ab und lässt alle Follow-up-Läufe mit Dictionary-Zugriffs-Fehlern fluten. **Reparatur:** Der erste Entwurf war durch einen fehlgeschlagenen Edit korrupt (doppelte `tex_scale`-Deklaration, verlorene Rack-Size-Zeilen, verwaiste `if`-Zeile) — instandgesetzt und anschließend final verdrahtet (3-arg `feed_snapshot`). Gates: **kein Rusteingriff** (git-Diff ohne `.rs`-Änderungen, `PROTOCOL_ID` bleibt 2); `cargo fmt --all --check`/`cargo check --workspace`/`cargo clippy --workspace --all-targets` **0 Warnungen**, `cargo test --workspace` grün, `cargo build --workspace` + Doctor OK. Headless (`godot --headless --path godot --quit-after 300`): EXIT 0, **0 `ERROR:`-/`SCRIPT ERROR:`-Zeilen** — Server-Start, Verbindung (eigene `entity_id` gesetzt), Snapshot #30, sauberer Shutdown. **Offene Nacharbeit:** `godot/scripts/tactical_overlay.gd` (3D-Entfernungsringe/Zielvektoren, Spec unter 6.7) + Rack-Status-Text mit Server-Fitting-Spiegel. Hinweis: `main.gd` bleibt über dem 450-Zeilen-Limit — Refactoring separat einzuplanen (bestehender Vermerk).

## v0.1.6.11 — 27.12.2026 (Nacharbeit zu Roadmap Prompt 6.6: „Übersichts-Fenster — Default-Platzierung, Pin-Fix-State & Selbst-Test-Szenarien")

**Status: ✅ Abgeschlossen** — Rein-GDScript-Nacharbeit an der Übersichts-Fenster-Chrome (kein Rusteingriff, `PROTOCOL_ID` bleibt 2) in `godot/scripts/overview_window_chrome.gd` + `godot/scripts/overview_panel.gd`: (1) **Default-Platzierung beim Öffnen** — das Fenster öffnet nicht mehr zentriert: `apply_open_geometry()` (von `open_window()` aufgerufen) platziert es per Formel „rechter Rand 1 % der Viewport-Breite vom rechten Rand, Oberkante 10 % der Viewport-Höhe unter der Oberkante, Startgröße 500×541" — Anker TOP_LEFT + Offsets (Parent liegt auf (0,0), also Viewport-Px); bei 1920×1080: `x = 1920 − 500 − 19,2 ≈ 1400,8` (≈1401), `y = 108`. Manuelle Geometrie der letzten Öffnung (Drag/Resize) endet hier; sessionweit fixiert wird nur per Pin. (2) **Pin-Fix-State** — Pin hält die aktuelle Geometrie als Fix-State in Viewport-% fest (bei der Rückrechnung gerundet; die Größe tript exakt round) und stellt ihn beim Öffnen sowie bei Viewport-Resizes wieder her. Pin blockiert ab jetzt auch den Resize-Grip (`MOUSE_FILTER_IGNORE` + Guard in `_on_grip_input`; 6.10 ließ den Resize bewusst aktiv) und programmatische Größenänderungen bei Pin werden in den Fix-State zurückgeschrieben (`_sync_fixed_state_if_pinned` — Fix == Ist, z. B. nach `set_panel_size`-Clamp). Unpin löscht den Fix-State; die aktuelle Öffnung behält ihre Pixel-Geometrie (kein Sprung), ab der nächsten Öffnung gilt wieder die Default-Formel. (3) **Viewport-Resize** — neue `viewport_resized`-Verdrahtung: DEFAULT und PINNED (beide Viewport-%) wandern bei Resizes proportional mit; MANUAL (Drag/Resize in der aktuellen Öffnung) bleibt pixel-stabil; geschlossenes Panel tut nichts (die nächste Öffnung leitet frisch ab). (4) **Selbst-Test als Coroutine-Szenario** — `self_test()` wartet jetzt Frames (damit `global_position` nach dem Layout valide ist) und fährt 16 Checks: Goldwerte der Formel bei 1920×1080 (pur, Viewport-unabhängig), Live-Default-Platzierung (±2 px), Drag → zu → auf = Default, Drag+Resize+Pin → zu → auf = exakter Fix-State (Position ±2 px, Größe exakt), Grip + Leiste bei Pin gesperrt, Unpin → zu → auf = Default — mit Synthetic-Event-Helfern (`_simulate_drag`/`_simulate_grip` via `_input()` + `InputEventMouseButton`/`Motion`). Hinweis: Headless ignoriert `DisplayServer.window_set_size(1920, 1080)` (Viewport meldet 64×64); die Live-Checks laufen formelgesteuert am echten Viewport, die Goldwerte nailt der pure Funktions-Check ab. (5) Panel-Verdrahtung: `open_window()` ruft `apply_open_geometry()` vor `_feed_model()`/`_refresh()`; der `_ready`-Selftest-Block awaited die Chrome-Coroutine. Gates: `cargo fmt --all --check`/`cargo check --workspace`/`cargo clippy --workspace --all-targets` EXIT 0, **0 Warnungen**; `cargo test --workspace` EXIT 0, **197 passed / 0 failed**; `cargo build --workspace` EXIT 0; Doctor `./scripts/check_gdextension.sh` EXIT 0. Headless-Läufe (`godot --headless --path godot --quit-after 300`, normal + `RAGESPACE_OVERVIEW_SELFTEST=1`): EXIT 0, **0 `ERROR:`-/`SCRIPT ERROR:`-Zeilen**, `[OVERVIEW-SELFTEST] Fehler: 0` und `[OVERVIEW-CHROME-SELFTEST] Fehler: 0` (16 Checks). Hinweis: `overview_window_chrome.gd` liegt bei 538 Zeilen deutlich über dem 450-Zeilen-Limit (>500) — bewusst nicht mitten im Feature refaktoriert (.clinerules); eigener Refactoring-Prompt einzuplanen (Empfehlung: den Selbst-Test-Block, ~116 Zeilen, in ein Helper-Skript auslagern).

**Follow-up (Prompt 6.11, Nacharbeit: Datei-Split + prozeduraler Fenster-Rahmen):** Der oben notierte Limit-Verstoß ist erledigt. (1) **Chrome-Datei-Split** — der Selbst-Test-Block (~128 Zeilen) lebt jetzt in `godot/scripts/overview_window_chrome_selftest.gd` (178 Zeilen, `RefCounted`, `setup(chrome)` + `run()`-Coroutine, Ausgabeformat `[OVERVIEW-CHROME-SELFTEST] Fehler: N` byte-identisch); `overview_window_chrome.gd` 538→443 Zeilen, `overview_panel.gd` 434 Zeilen — alle unter dem 450-Zeilen-Limit (.clinerules); das Panel verdrahtet via preload → `new()` → `setup()` → `await run()`. (2) **Prozeduraler Fenster-Rahmen** — der PNG-Rahmen (`overview_frame.png`, STRETCH_SCALE) verzerrte beim Resize/Drag; Default ist jetzt der prozedurale StyleBoxFlat-Rahmen `godot/scripts/overview_frame_builder.gd` (101 Zeilen): Haupt-Panel `#0c1d2c` α0.92, festes **44-px**-Titelband `#122d42` α0.95 (skaliert NICHT mit der Panel-Höhe — der Verzerrungs-Bug entfällt damit), cyanfarbene Kanten `#276f9b` 2 px, vier Eckwinkel-L-Formen `#7fd4ff`, die per Anker-Presets dem Resize automatisch folgen; `USE_FRAME_ASSET := false` gate-t den Asset-Pfad (AtlasTexture-Zweig inkl. Insets 26/100/26/22 bleibt für den künftigen SVG-Nachfolger erhalten). (3) **Chrome-Anpassungen** — Prozedural-Pfad: Strip = festes 44-px-Band, Fallback-Buttons 📌/✕ 28×24 rechtsbuendig im Band (40 px Center-Abstand, 10 px Rechter-Polster, vertikal zentriert, schieben bei Resize mit), `content.margin_top` fix 52 (44 Band + 8 Puffer; nur der Asset-Pfad skaliert weiter mit 100). (4) **Selbst-Test + 5 Prozedural-Checks** (21 total): 44-px-Strip, Buttons im Band-Rechteck geclampt (700/Min/Max), `margin_top` fix unter `set_panel_size`. Gates: `cargo fmt --all --check`/`cargo check --workspace`/`cargo clippy --workspace --all-targets` **0 Warnungen**; `cargo test --workspace` alle grün; `cargo build --workspace` + Doctor OK; Headless-Läufe (`godot --headless --path godot --quit-after 300`, normal + `RAGESPACE_OVERVIEW_SELFTEST=1`): **0 `ERROR:`-/`SCRIPT ERROR:`-Zeilen**, `[OVERVIEW-SELFTEST] Fehler: 0` und `[OVERVIEW-CHROME-SELFTEST] Fehler: 0`. `.uid`-Dateien der beiden neuen Skripte via `--import` erzeugt (inkl. `overview_window_chrome.gd.uid`, das seit v0.1.6.10 fehlte).

## v0.1.6.10 — 27.12.2026 (Nacharbeit zu Roadmap Prompt 6.6: „Übersichts-Panel — UX-Nacharbeit: Fenster-Chrome, Spalten-Überstand, Listen-Flackern")

**Status: ✅ Abgeschlossen** — UX-/Performance-Nacharbeit am Übersichts-Panel, komplett in GDScript (kein Rusteingriff, `PROTOCOL_ID` bleibt 2): (1) Neu `godot/scripts/overview_window_chrome.gd` (~260 Zeilen) — Fenster-Chrome als FULL_RECT-/IGNORE-Kind der zentrierten `_panel_box`: **Drag-Leiste** über dem eingebrannten Titelbalken (volle Breite × ~100 px bei H=541, proportional zur Höhe, `MOUSE_FILTER_STOP`; Motion läuft node-level in `_input()`, damit die Geste auch beim Verlassen der Leiste continued; erster Drag switcht Anker CENTER→TOP_LEFT unter Erhalt des Global-Rects — kein Sprung), **Pin/Close-Overlay-Buttons** (transparent, `StyleBoxEmpty`-Overrides, `FOCUS_NONE`) proportional über den an `overview_frame.png` gemessenen Icon-Boxen (Pin ≈ Crop-Rect2(408,31,48,26), Close ≈ Rect2(502,33,20,22); Crop-Ursprung 392,75, Scale 500/561) — Pin schaltet Drag aus (Leiste → `MOUSE_FILTER_IGNORE`) + bernsteinfarbener Tint, Close → `close_window()`; **Resize-Grip** 16×16 unten-rechts (auch bei Pin aktiv), Clamp 400×360–900×800, nur Offsets/Anker ändern sich; `content.margin_top` skaliert mit der Höhe (Titelbalken wächst per STRETCH_SCALE mit). Fallback-Pfad (ohne Frame-Asset): Buttons zeigen eigene Glyphen 📌/✕. (2) `overview_panel.gd`: duplikater programmatischer „X"-Knopf gelöscht (Titelzeile nur noch Label), Chrome verdrahtet (`build(self, _panel_box, content, PANEL_W, PANEL_H, margin_top, asset_path)`); `PANEL_W/PANEL_H` sind nur noch Startgröße (live Größe + Clamp owns die Chrome); Selbst-Test um Chrome-Smoke (Min/Max-Clamp, Pin-Toggle, Floating-Anker) erweitert. (3) `overview_row_list.gd`: **feste Spaltenbreiten** (Glyph 20, Distanz 96, Typ 72, Tempo 56; nur Name expandiert) + `clip_text`/`SIZE_SHRINK_BEGIN` für alle Fixzellen => kein Überstehen mehr über den rechten Rahmen (56-px-Tempospalte clippt 5-stellige m/s — gewollt); **In-Place-Refresh**: `_row_nodes[row_id]` hält Label-Referenzen, `refresh()` aktualisiert nur Texte,ordnet per `move_child()` neu, gibt nur verschwundene Zeilen frei (kein Free/Rebuild pro 30-Hz-Snapshot mehr => kein Flackern); `_on_row_input` bindet row_id-String + Live-Nachschlag über `_model.row_by_id()`. (4) `overview_model.gd`: **Distanz-Quantisierung** (`QUANTUM_NEAR_M` 50 m unter 10 km, `QUANTUM_FAR_M` 5 km) in `_make_row` => formatierter Wert und Sortierordnung jittern nicht mehr pro Telemetrie-Tick; `RESORT_INTERVAL_S` 0.5→2.0 s; automatischer Re-Sort zusätzlich gated über `_sort_due()` (nur wenn sich die quantisierte Distanz geändert hat); ohne Re-Sort bleibt die vorherige Sichtreihenfolge erhalten (`_keep_order`, neue Zeilen ans Ende, Tie-Break row_id) — kein Zurückspringen in die Snapshot-Reihenfolge; neu `row_by_id()`; `self_test()` um Quantisierungs-Grenzen + Jitter-Stabilität erweitert. Hinweise: Die Frame-Art skaliert proportional (STRETCH_SCALE), die Overlay-Buttons bleiben bei jeder Größe aligned; die Kopfzeile bleibt auto-size. Gates: cargo fmt/check/clippy/test + build/doctor + Headless (normal + `RAGESPACE_OVERVIEW_SELFTEST=1`) — siehe Abschlussbericht.
## v0.1.6.9 — 27.12.2026 (Nacharbeit zu Roadmap Prompt 6.6: „Übersichts-Panel — Rendering im Spiel“)

**Status: ✅ Abgeschlossen** — Bugfix-Paket für das Übersichts-Panel (headless reproduziert), komplett in `godot/scripts/overview_panel.gd`: (1) **Layout** — `content` (MarginContainer mit Titelzeile/Filter-Tabs/Auswahl-Box/Kopfzeile/Zeilenliste) haengte per PRESET_FULL_RECT an die Fullscreen-Wurzel im `$Hud`-CanvasLayer statt an die zentrierte Rahmen-Box, wodurch alle Widgets viewport-weit oben-links layouteten und der zentrierte Rahmen leer blieb; neu: zentrierte `_panel_box` (Control, PRESET_CENTER + Offsets, Muster `fitting_window.gd:151-161`, `mouse_filter` IGNORE wie die Wurzel), `_frame_bg` und `content` haengen jetzt als FULL_RECT-Kinder DARINN. (2) **Asset-Load** — `ResourceLoader.exists()/load()` kennt Pfade außerhalb von `res://` nicht (`assets_data/` liegt outside `godot/`), es lief immer der prozedurale StyleBoxFlat-Fallback; neu: `ProjectSettings.globalize_path` + `FileAccess.file_exists` + `Image.load_from_file` (Godot 4.8: gibt das geladene `Image` zurueck, bei Fehler null/leer => `loaded != null`- und `is_empty`-Guard) + `ImageTexture.create_from_image` als Atlas-Quelle; der Fallback bleibt für fehlende/beschaedigte PNGs. (3) **FRAME_REGION/Geometrie** — die geschaetzte Region `Rect2(400,80,640,600)` wurde durch die gemessene Alpha-BBox von `overview_frame.png` (1344x756 RGBA) ersetzt: `Rect2(392,75,561,607)` (exakt zentriert, hochkant); `PANEL_H` 470→541 matcht das Crop-Aspekt (500×607/561), Stretch-Modus `STRETCH_SCALE` statt `KEEP_ASPECT_CENTERED` => kein Letterboxing, keine Verzerrung. Die Asset-Pfad-Insets wurden gegen den echten Chrome vermessen: Titelbalken („OVERVIEW" + `[📌] — ✕`) samt heller Band-Linie enden im Crop bei y≈186 (111 px unter Crop-Oberkante; Scale 541/607≈0,89 => ≈100 Screen-Px) — `margin_top` 48→100, damit Tabs/Auswahl den eingebrannten Titelbalken nicht ueberlagern; `margin_left/right` 26 und `margin_bottom` 22 bleiben (Seiten-Border ≈22 Screen-Px). (4) **Header-Kommentar** — „rechts angedockt" korrigiert zu „zentriert" (das Referenz-Asset ist zentriert); Pfad-Aufloesung im Kommentar neu beschrieben. (5) **Robustheits-Guard** — `_refresh()` kehrt frueh zurueck, falls `_row_list == null` (verhindert den `Nonexistent function 'refresh' in base 'Nil'`-Crash, falls `feed_snapshot`/`open_window` vor `_ready` laufen). Kein Rusteingriff (`PROTOCOL_ID` bleibt 2); ROADMAP unverändert (Nacharbeit zu 6.6). Gates: `cargo fmt --all --check`/`cargo check --workspace`/`cargo clippy --workspace --all-targets` EXIT 0, **0 Warnungen**; `cargo test --workspace` EXIT 0, **197 passed / 0 failed**; `cargo build --workspace` EXIT 0; Doctor `sh scripts/check_gdextension.sh` EXIT 0. Headless-Laeufe (`godot --headless --path godot --quit-after 300`, normal + `RAGESPACE_OVERVIEW_SELFTEST=1`): EXIT 0, **0 `ERROR:`-/`SCRIPT ERROR:`-Zeilen**, `[OVERVIEW-SELFTEST] Fehler: 0`. Hinweise: `overview_panel.gd` bei 404 Zeilen weiterhin unter dem 450-Zeilen-Limit; die visuelle Endpruefung (zentrierter Rahmen mit geladenem Asset, Content darin) erfolgt im Spiel via O-Taste.
## v0.1.6.8 — 27.12.2026 (Nacharbeit zu Roadmap Prompt 6.6: „O-Taste als rebinding-fähige Input-Aktion")

**Status: ✅ Abgeschlossen** — Bugfix: Die in Prompt 6.6 dokumentierte O-Taste Öffnete das Übersichts-Panel nicht — der `KEY_O`-Zweig in `main.gd` `_unhandled_input` war toter Code: Der `return` des ENTER/ESC-Zweigs (Z. 1035) wurde pauschal für JEDEN Key-Press ausgeführt und lag damit vor dem O-Check (Z. 1036–1045, nie erreichbar). Umstellung auf das etablierte Action-Polling-Muster statt Flick-Job: `overview` ist jetzt eine echte, im Steuerungs-Menü rebinding-fähige Input-Aktion — neu in der `ACTIONS`-Liste von `scripts/controls_config.gd` (nach `toggle_fitting`; Reihenfolge = Menü-Reihenfolge) mit Default `KEY_O` in `_default_bindings()`; bestehende `user://controls.cfg` bleiben rückwärtskompatibel (`load_config()` startet aus Defaults und überschreibt nur Aktions-Sektionen, die in der Datei vorhanden sind). Der Toggle hängt in `main.gd` `_handle_gameplay_actions()` direkt nach dem Fitting-Guard — aktiv nur, wenn weder Steuerungs-Menü noch Fitting-Fenster sichtbar sind; beim Öffnen `_set_mouse_flight(false)` (Muster wie der F1-Zweig), erneutes O schließt, ESC schließt weiterhin als letzter Rang (bestehender `KEY_ESCAPE`-Zweig unverändert). Der tote Raw-Key-Check-Zweig in `_unhandled_input` ist gelöscht. Label-Locales `controls.action.overview` in `assets_data/locales/{de,en}.json` ergänzt (das Menü speist sich aus `ACTIONS` + Locale; ohne Key hätte `locales.t()` den Roh-Schlüssel angezeigt). Kein Rusteingriff (`PROTOCOL_ID` bleibt 2); ROADMAP unverändert (6.6 ist abgehakt, das hier ist Nacharbeit). Gates: `cargo fmt --all --check`/`cargo check --workspace`/`cargo clippy --workspace --all-targets` EXIT 0, **0 Warnungen**; `cargo test --workspace` EXIT 0, **197 passed / 0 failed**; `cargo build --workspace` EXIT 0; Doctor `sh scripts/check_gdextension.sh` EXIT 0. Headless-Läufe (`godot --headless --path godot --quit-after 300`, normal + `RAGESPACE_OVERVIEW_SELFTEST=1`): EXIT 0, **0 `ERROR:`-/`SCRIPT ERROR:`-Zeilen**, `[OVERVIEW-SELFTEST] Fehler: 0`. Hinweise: Der Headless-Selbsttest ruft `open_window()` weiterhin direkt auf (keine Tasten-Simulation) — der O-Toggle-Pfad ist bewusst als Action-Polling verifiziert (InputMap-Aktion + Menü-Rebind laufen über das bestehende, probierte `controls_config`-Muster); `main.gd` bei 1 453 Zeilen über Limit — Refactoring separat einzuplanen, `controls_config.gd` bei 448/450 Zeilen knapp unter Limit.

## v0.1.6.7 — 27.12.2026 (Roadmap Prompt 6.6: „Übersichts-Panel — Filter-Tabs, Kontextmenü & Session-Bookmarks“)

**Status: ✅ Abgeschlossen** — Das non-modale Übersichtspanel (Taste `O`, ESC schließt als letzte Prioritätsstufe) ist implementiert: Neu `godot/scripts/overview_model.gd` (~381 Zeilen) baut die Zeilen aus dem `WorldSnapshot` (Schiffe/Asteroiden/Wracks) + `network.get_space_objects()` (eigenes Schiff und Fremd-Systeme ausgeschlossen; Positionen aus `position_m_f64`, Fallback `grid_center_m_f64`), exakte **f64**-Distanzberechnung mit fester Einheiten-Reihenfolge (`>= 0,1 AU` → AU, `>= 10 km` → km, sonst m — keine Schwellen-Lücken), 5 Filter-Tabs (Alle/Kampf/Bergbau/Navigation/Bookmarks), stabile Sortierung mit **Anti-Jitter** (Re-Sort erst `>= 0,5 s` nach dem letzten Feed und pausiert bei Maus-Hover/offenem Menü; erzwungen bei Filter/Sortierung/erstem Feed), Gates (`GRID_MENU_THRESHOLD_M` = 150 km, `DOCK_JUMP_GATE_M` = 2,5 km) und **Session-Bookmarks** (speicher-only, überleben `reset()`); `self_test()` deckt Zeilen, Randformatierungen, Filter, Sortierung, Gates und Bookmarks ab. Neu `godot/scripts/overview_panel.gd` (~370 Zeilen): Frame-first mit `../assets_data/ui/hud/overview_frame.png` (AtlasTexture-Crop, prozeduraler StyleBoxFlat-Fallback), Filter-Tabs (ButtonGroup), Quick-Aktion-Zeile (nur „Lock“ live), sortierbare Kopfzeile (▲/▼), Auswahl-Label, ScrollContainer; `setup(network)`, `feed_snapshot()` (füttert nur bei Sichtbarkeit), `open_window/close_window/reset`, `get_bracket_targets()` (f64→f32-Konversion für `unproject_position`) und `lock_target()` via `network.lock_target(entity_id)` (Server-Ack über den bestehenden `combat_result_received`-Pfad); Env-Hook `RAGESPACE_OVERVIEW_SELFTEST=1` fährt den Modell-Selbsttest + Öffnen/Schließen. Neu `godot/scripts/overview_row_list.gd` (~201 Zeilen, Aufteilung wie `fitting_window.gd` → `fitting_module_list.gd`): Zeilen (Glyph | Distanz | Name | Typ | Tempo), LMB = Auswahl, RMB = Lazy-PopupMenu mit Grid-abhängigen Einträgen (im Grid: Anfliegen + Orbit-/Haltepositionen; außer Grid: Warp-auf-0/Warp-Abstände + Ausrichten; Sprungtor ≤ 2,5 km: Springen; Station ≤ 2,5 km: Andocken) — nur Ziel-Lock (`MENU_LOCK`) und Bookmarks (`MENU_BM_ADD`/`MENU_BM_REMOVE`) sind live, alle weiteren Aktionen erscheinen disabled mit Suffix `(demnächst)` (Prompt-Vorgabe: nur Lock & Bookmarks funktional). Neu `godot/scripts/space_brackets.gd` (~95 Zeilen, `Control`): Screen-Space-Overlay der Panel-Ziele nach dem Muster von `aim_overlay.gd` — projiziert `overview_panel.get_bracket_targets()` per `Camera3D.unproject_position()` und zeichnet Eck-Klammern (vier Eckwinkel, feste Pixel-Größe) um jedes Ziel; Hover-Treffer per festem Pixel-Radius (keine perspektivische Stauchung) plus `set_bracket_hover()`-Meldung an das Panel (pausiert den Re-Sort, Anti-Jitter); Auswahl cyan, Hover gelb, sonst blau; Full-Rect-Anker + `MOUSE_FILTER_IGNORE` als Kind des Hud-CanvasLayers. Verdrahtung: `main.gd` preloaded beide Skripte und erzeugt die `OverviewPanel`- + `SpaceBrackets`-Nodes in `_ready()` unter `$Hud` (code-seitig erzeugt, nicht in `main.tscn`), schaltet das Panel per `O` (ESC zuletzt), füttert `feed_snapshot(snapshot, own_entity_id)` im Snapshot-Handler, `reset()` bei Schiff-Verlust und `space_brackets.update()` in `_process`. **Locales:** alle `overview.*`-Schlüssel als neue Keys in `assets_data/locales/de.json` + `en.json` (Ladepfad wie Prompt 5.6, Mod-Overlay-fähig, **nicht** `TranslationServer`); neu `godot/scripts/overview_locale_fallback.gd` (~140 Zeilen) mit built-in DE/EN-Fallback-Tabelle, die `locales.gd` nach den JSONs mergt (defekte/fehlende Basis-Keys ⇒ kein Schluessel-Display). Platzhalter-Syntax `%s`/`%d` via `LOCALES.t(key, [args])`. Bewusst **kein** `class_name` (headless-freundlich); Dateien < 450 Zeilen; Zwei-Ebenen-Regel dokumentiert (f64-Distanzen aus f64-Positionen, f32-Brackets mit expliziter Floating-Origin-Konversion an der `unproject_position`-Grenze). Hinweis: Die serverautoritativen Aktionen (Warp/Orbit/Jump/Dock) sind UI-seitig disabled und folgen mit 6.8 (Warp-Mechanik); der Selbsttest meldet `[OVERVIEW-SELFTEST] Fehler: 0`. Nacharbeit (Review-Fixes): `overview_panel.gd` setzt die MarginContainer-Insets jetzt über `add_theme_constant_override()` (Godot-4-Theme-Konstanten wie in `controls_menu.gd`; direkte `margin_*`-Properties existieren hier nicht — Asset-Pfad 26/48/26/22, Fallback 14/12/14/12); `overview_model.gd` merkt den Feed-Ursprung als `_last_origin` und materialisiert `add_bookmark()` / `remove_bookmark()` die Bookmarks-Zeile sofort (inkl. `_rebuild_visible(true)`), sodass der Bookmarks-Tab direkt nach dem RMB-Bookmark (ohne weiteren Snapshot) korrekt befüllt ist. Godot-Headless-Selbsttest grün (`SCRIPT ERROR` = 0, keine CanvasItem-RID/ObjectDB-Leck-Warnungen).

## v0.1.6.6 — 27.12.2026 (Roadmap Prompt 6.4a: „Objekt-abgeleitete Grids & distanzbasierte DeepSpace-AOI")

**Status: ✅ Abgeschlossen** — Die AOI-Basis des `WorldSnapshot`-Broadcasts ist jetzt objekt-abgeleitet: Neu `crates/ragespace_shared/src/grid.rs` (278 Zeilen, 8 Tests) mit `GridAssignment { grid_id, anchor_id }` und `resolve_grid(pos_m: DVec3, anchors: &[&SpaceObject], current_grid: Option<&str>)` — Kandidaten sind alle `grid_radius_m > 0`-Objekte des Systems (Sterne ausgeschlossen), Distanz zum `grid_center_m()`; **Hysterese**: Eintritt bei `d <= grid_radius_m`, Austritt erst bei `d > grid_radius_m + GRID_HYSTERESIS_M` (`2_500.0`) — kein Flapping bei Oszillation an der Grenzlinie; Determinismus: nächster Anker gewinnt, Gleichstand ID-lexikographisch; kein Kandidat ⇒ `DEEP_SPACE_GRID_ID = "deepspace"` (Sichtradius `DEEP_SPACE_GRID_RADIUS_M = 50_000`). Neu `crates/ragespace_server/src/grid_state.rs` (382 Zeilen, 5 Tests): `GridState` hält pro Client die Grid-Zuordnung (Anker-Cache je System über `system_anchors`), `update_tick(&ship_states, &combat, &catalog)` ordnet pro Tick jedes Schiff zu (f32-Physik → `f64` als dokumentierte Floating-Origin-Transformation, Zwei-Ebenen-Regel) und räumt getrennte Clients per Retention auf; `is_visible_to(viewer_grid, viewer_pos, other_grid, other_pos)` = gleiches Anker-Grid in beliebiger Distanz ODER beide DeepSpace innerhalb 50 km (Distanzprüfung vor Gleichheits-Check — sonst wären DeepSpace-Paare beliebig weit sichtbar); `resolve_spawn_grid` taggt Spawn-Objekte ohne Hysterese. `combat.rs`: `Asteroid`/`Wreck` tragen `grid_id` (Spawn-Zeitpunkt via `resolve_spawn_grid`), neu `asteroid_snapshots_visible_to`/`wreck_snapshots_visible_to` (System-Filter + `is_visible_to`, nach EntityId sortiert); die `*_in_zone`-Methoden bleiben als Test-Bausteine erhalten. **Wire-Änderung**: `ServerMessage::WorldSnapshot` erhält `grid_id: String` (Grid des Empfängers) ⇒ `PROTOCOL_ID` **1 → 2** inkl. Change-Detector-Test (`protocol.rs`). `net.rs`: `GridState`-Lifecycle im Server-Loop (pro Tick `update_tick` nach der Physik, `remove` bei Disconnect), `broadcast_world_snapshot` pro Empfänger grid-gefiltert (Schiffe: gleiches System — DeepSpace ist systemblind — plus `is_visible_to`; Asteroiden/Wracks: `*_visible_to`; `grid_id` + Grid im Debug-Log). Warp/Sprungtor bleiben bis 6.8 zone-basiert (Dual-Track); nach einem Warp leitet `update_tick` das Grid aus der neuen Position neu ab. Client: `godot_bridge.rs` reicht `grid_id` durch (Drain/Emit/`snapshot_dictionary`-Key), `main.gd` spiegelt `_current_grid_id` (1-Hz-Log, Reset in `_clear_ships`). `sector_aoi.rs`-Helper prüft die `grid_id`-Invariant (nicht leer) — die Szenarien bestehen unverändert, der Grid-Filter erhält die alte Sicht-Semantik. Gates: `cargo fmt --all --check` EXIT 0; `cargo check`/`clippy --workspace --all-targets` EXIT 0, **0 Warnungen**; `cargo test --workspace` EXIT 0, **197 passed / 0 failed** (Baseline 184 + 13 Grid-Tests); `cargo build --workspace` + Doctor EXIT 0; Headless (`--quit-after 300`) EXIT 0, **0 `ERROR:`/`SCRIPT ERROR:`**. Hinweis: `net.rs` (1 997), `combat.rs` (2 289), `godot_bridge.rs` (1 086) und `main.gd` (1 412) liegen über dem 450-Zeilen-Limit — Grid-Logik aus `combat`/`net` nach `grid_state` verlagern ist als eigener Refactoring-Prompt einzuplanen.

## v0.1.6.5 — 27.12.2026 (Roadmap Prompt 6.1c: „PBR-Platzhalter-Szenen & Gürtel-Rendering")

**Status: ✅ Abgeschlossen** — Die vier lokalen Struktur-Arten und die Asteroidengürtel sind jetzt im Weltraum sichtbar: Neu `godot/scripts/procedural_structures.gd` (340 Zeilen, `RefCounted`-Logik-Singleton mit `static var`/`static func` per `preload`, Muster wie `controls_config.gd`/`locales.gd`) mit Asset-Registry (`register_asset_override`/`clear_asset_override`, nicht-ladbare Pfade fallen mit `push_warning` auf den prozeduralen Builder zurück) und `build(kind) -> Node3D`. Die vier Platzhalter: **Station** (Zylinder-Rumpf, Torus-Docking-Ring, zwei Solarpaneele, Antennen-Mast, fünf pulsierende Nav-Lichter), **Stargate** (stehender Haupt-Ring, halbtransparente emittierende Energiescheibe, zwei Stütz-Pylonen + Basis-Platte, vier Nav-Lichter), **Tradelane-Ring** (Ring + Nabe + sechs Nav-Lichter; kein Katalog-Kind — wird vom Selbst-Test abgedeckt und ist künftiger Asset-Override-Anker) und **Boje** (Mast + Fuß + pulsierender Leuchtkopf). Materialien sind PBR-Platzhalter (Albedo/Metallic/Roughness, bewusst ohne Texturen); die Emissionsfarben sind **HDR** (Komponenten > 1, liegen über dem Glow-Threshold 1,2 bei ACES-Tonemapping) und atmen über die Metas `pulse_nodes`/`pulse_hz`/`pulse_base_energy` — der Renderer moduliert `emission_energy_multiplier = base · (0,6 + 0,4 · sin(2π·hz·t))` (Frequenzen 0,5/0,8/1,2/2,0 Hz je Art). Neu `godot/scripts/space_structure_renderer.gd` (334 Zeilen, `Node3D`, API spiegelt `celestial_renderer.gd`: `setup()`/`set_system_context()`/`update(delta)`, kein Godot-`_process`-Callback). **Anker-Mathematik** (gelockter Entwurf bis Prompt 6.4a): Anker = `position_m_f64` der ersten `station` des Systems; Subtraktion in **f64**, erst danach Konvertierung nach f32 (explizite Floating-Origin-Transformation; Godot-Nodes sind f32) — dokumentiertes Interims-Artefakt: die Heim-Station liegt damit lokal auf (0,0,0), interimdaer auf dem Schiff-Spawnpunkt. **Gürtel**: pro `asteroid_belt` eine `MultiMeshInstance3D` mit gemeinsamem Low-Poly-`SphereMesh` (radial_segments 7, rings 4); Instanz-Zahl aus `asteroid_count` geklemmt auf [12, 64] (Katalogwerte 18/28/22 liegen innerhalb), Streuung **id-gesetzt** (`RandomNumberGenerator`, Seed `absi(id.hash())` — deterministisch/reproduzierbar): Ringhalbmesser ±15 % um den Katalog-Radius, y-Jitter ±6 %, Asteroidengrößen 20–80 m. Skip-Regel: Gürtel deren Zentrum ≤ `LOCAL_STRUCTURE_RADIUS_M = 150 km` um den Anker liegt, werden übersprungen (Doppelung mit Zone-Asteroiden; auf `sol_alpha` ein No-op — nächster Gürtel ~36,5 Mio. m). Godot-4.8-Haertung beachtet: `MultiMeshInstance3D` hat **kein** `mesh`-Property (das Mesh gehört in die `MultiMesh`-Ressource, Material via `material_override`, analog `starfield.gd`); `add_child()` **vor** `global_position`. **Selbst-Test** (ROADMAP-Auto-Check Spawn-Stichprobe): `setup()` baut alle vier Arten (inkl. `tradelane_ring`), prüft Mesh-Kinder + Puls-Metas und gibt die Proben sofort wieder frei — Headless-Log: `Selbst-Test OK - 4/4 Arten gebaut`. Verdrahtung in `main.gd` (sechs Stellen): preload-Const ~69, var ~162, `_ready()` ~265–267 (Erzeugung + `add_child` + `setup(network, $SpaceEnvironment)`), `_process()` ~345, Snapshot-Handler ~1124–1125 (`set_system_context`), `_update_space_structures()` ~1163–1166. Bewusst **kein** `class_name` (Global-Class-Cache unverändert). Gates: `cargo fmt --all --check` EXIT 0 — **keine Rust-Änderungen** in diesem Prompt, `cargo check`/`clippy`/`test`/`build`/Doctor damit unverändert zur v0.1.6.4-Baseline (alle grün); `godot --headless --check-only --script` über alle drei Skripte: EXIT 0; Headless-Lauf (`--quit-after 300`): EXIT 0, **0 `ERROR:`-/`SCRIPT ERROR:`-Zeilen**, Selbst-Test 4/4, Verbindung in Versuch 1 (`frigate_01`), `Snapshot #30`, sauberer Server-Stop. Hinweis: `main.gd` liegt bei 1 393 Zeilen weiter über dem Limit — Refactoring separat einzuplanen (wie in v0.1.6.4 notiert).

## v0.1.6.4 — 26.12.2026 (Roadmap Prompt 6.1b: „Sky-projizierter Himmelskörper-Renderer & Starfield")

**Status: ✅ Abgeschlossen** — Der sky-projizierte Himmelskörper-Renderer ist implementiert: `godot/scripts/celestial_renderer.gd` (304 Zeilen) projiziert Katalog-`SpaceObject`s (Stern/Planeten/Monde) aus `assets_data/systems/*.ron` in den sichtbaren Himmel. Neue `celestial_renderer`-Node in `main.gd` verdrahtet (preload const ~65, var ~156, `setup()` + `set_camera()` in `_ready()` ~250-255, `update(delta)` in `_process()` ~332, System-Kontext aus Snapshot ~1106-1110, `_update_celestial_bodies()` ~1134-1142). Design: Proxies auf fester `SKY_PROXY_DISTANCE_M = 4000` vor der Kamera; Tangenten-Projektion `r = D·sin(θ)` mit `θ = atan2(R, max(d, R+1))`, gefloort pro Art (`MIN_ANGULAR_RAD_STAR = 1.8°`, `PLANET = 0.45°`, `MOON = 0.18°`), damit die scheinbare Winkelgröße monoton und NaN-frei ist. Beobachter = Systemzentrum `(0,0,0)` bis Prompt 6.4a einen echten Welt-Anker liefert. Renamed `_process` → öffentliche `update(delta)` (Node wird per `add_child()` gehängt und von `main.gd` getrieben). Konventionen aus `mining_beam.gd` + `ship.tscn` übernommen. Bewusst **kein** `class_name`. Asteroidengürtel/Stationen/Sprungtore intentional nicht gerendert (Prompt 6.1c). Godot-4.8-API verifiziert: `TorusMesh` hat **kein** `radial_segments` (das ist `SphereMesh`); korrigiert auf `ring_segments` + `rings`. Gates: alle grün (fmt/check/clippy 0 Warnungen/test 184 passed/build/doctor); Headless EXIT 0, **0 `ERROR:`/`SCRIPT ERROR`**. Hinweis: `main.gd` bei 1 368 Zeilen über Limit — Refactoring separat einzuplanen.

## v0.1.6.3 — 26.12.2026 (Roadmap Prompt 6.1a.2: „Nachbarsystem `sirius_prime.ron` & Client-Bridge")

**Status: ✅ Abgeschlossen** — Das zweite Nachbarsystem ist da: `assets_data/systems/sirius_prime.ron` trägt **8 Objekte** — 1 Stern (`sirius_prime_star`, `Surface`-Anker, `grid_radius_m: 0.0`, Corona 2 Mio. m), 2 Planeten (`sirius_prime_p1` bläulich ohne Ringe, ≈ 0,201 AU / `sirius_prime_p2` sandig mit Ringen, ≈ 0,551 AU; `Surface`-Anker mit Grid 30_000 + Margin 5_000), 2 Monde (`p1_m1` Umlauf ≈ 40,9 Mio. m, `p2_m1` ≈ 33,8 Mio. m; `Surface`-Anker), 1 Asteroidengürtel (`sirius_prime_belt`, 10 Asteroiden, Grid 25_000), 1 Hauptstation (`sirius_prime_station`, Grid 25_000, in Orbit um Planet II ≈ 13,4 Mio. m) und 1 Sprungtor (`sirius_prime_gate_sol_alpha`, Grid 5_000). Die Zone `sirius_prime_belt` (Asteroidengürtel, 10 Asteroiden) verankert das hiesige Sprungtor; dessen Zonen-Tor zeigt auf `sol_alpha`/`sol_alpha_belt`. **Re-Pointing:** `sol_alpha_gate_outer` zeigt jetzt statt auf `tau_ceti_gate_sol_alpha` auf `sirius_prime_gate_sol_alpha` — die Tor-Kette Sol Alpha <-> Sirius Prime ist damit bidirektional; `sol_alpha_gate_tau_ceti` <-> `tau_ceti_gate_sol_alpha` bleibt unverändert. Die Zonen-/Stargate-Blöcke von `sol_alpha.ron` bleiben gemäß Dual-Track-Regel unangetastet (Server-AOI/Grid läuft weiter über Zonen). Neu: `crates/ragespace_client/src/space_bridge.rs` — engineunabhängige Projektion (`BridgeValue`-Schema + `space_object_fields`, daran hängen die Unit-Tests, weil `VarDictionary`/`PackedArray` in godot-core 0.5.6 FFI-konstruiert und ohne laufende Engine nicht baubar sind) plus dünne FFI-Shell (`space_object_dictionary`, `space_objects_to_var_array`); 5 Unit-Tests nageln das Key-Schema fest (exakte Schlüsselmengen + Reihenfolge je Art, bit-identische f64-Triplets wie `1.5e11 + 12345.0`, `grid_center_m_f64 == grid_center_m()`, vollständige `kind_name`/`anchor_mode_name`-Abbildung). Neue `#[func]` `NetworkNode::get_space_objects() -> VarArray` in `godot_bridge.rs` (dünne Delegation, speist sich aus demselben `OnceLock`-Katalog-Cache wie `get_module_catalog`); Key-Schema: gemeinsam `id`/`name`/`system_id`/`kind`/`position_m` (Vector3)/`position_m_f64`/`radius_m`/`grid_radius_m`/`min_standoff_m`/`grid_center_m`/`grid_center_m_f64`/`anchor_mode`, art-spezifisch `corona_m` (Star), `atmosphere_m`/`color`/`has_rings` (Planet), `parent_id` (Moon), `asteroid_count`/`ore_focus` (Belt), `target_system_id`/`target_object_id` (Stargate); `offset_dir`/`margin_m` bewusst nicht gespiegelt (`grid_center_m_f64` kodiert Standoff + Margin bereits). Zähl-Tests aktualisiert: `templates.rs` (`system_count` 2 → 3; 21 → 29 sortierte `(system_id, id)`-Paare), `sol_alpha_space.rs` (21 → 29; die Tor-Loopschleife in Einzel-Assertions gesplittet: `gate_tau_ceti` → tau_ceti, `gate_outer` → sirius_prime), `admin_api.rs` (21 → 29 + ID-Liste + neue `gate_outer`-Assertion). Neu: Integrations-Testdatei `crates/ragespace_shared/tests/sirius_prime_space.rs` (5 Tests): Katalog-Ladung + `validate_space_objects` (29 Objekte, bidirektionale Tor-Kette), exakte Arten-Zählung (1, 2, 2, 1, 1, 1), AU-Band- und Mondorbit-Prüfung, paarweise Kollisionsfreiheit (alle 28 Paare), 5 `Surface`-Anker mit `grid_center_m() == min_standoff_m() + margin_m()`. Gates: `cargo fmt --all --check`, `cargo check --workspace`, `cargo clippy --workspace --all-targets` (0 Warnungen) und `cargo test --workspace` grün; `cargo build --workspace` + `./scripts/check_gdextension.sh` grün; `godot --headless --path godot --quit-after 300` ohne `ERROR:`/`SCRIPT ERROR`.

## v0.1.6.2 — 26.12.2026 (Roadmap Prompt 6.1a.1: „Vollständiges Sonnensystem `sol_alpha.ron`")

**Status: ✅ Abgeschlossen** — Die vier Platzhalter-`SpaceObject`s aus Prompt 6.0c.2 sind einem vollständigen, selbstkonsistenten Sonnensystem gewichen: `assets_data/systems/sol_alpha.ron` trägt jetzt **18 Objekte** — 1 Stern (`sol_alpha_star`, `Surface`-Anker, `grid_radius_m: 0.0`), 4 Planeten (`sol_alpha_p1`–`p4`, `Surface`-Anker mit Grid 30_000 + Margin 5_000), 7 Monde (`sol_alpha_p1_m1`, `p2_m1/m2`, `p3_m1/m2`, `p4_m1/m2`; `Surface`-Anker, Parent-Referenzen katalogweit validiert), 1 Hauptstation (`sol_alpha_station`, Grid 25_000), 3 Asteroidengürtel (`sol_alpha_belt_1/2/3` — Grids 25_000/50_000/25_000, der dichte Gürtel um Terra Nova erhält 50_000) und 2 Sprungtore (`sol_alpha_gate_tau_ceti` + neu `sol_alpha_gate_outer`, beide zeigen auf `tau_ceti_gate_sol_alpha`, bis `sirius_prime` in Prompt 6.1a.2 dazukommt). Die Umläufe liegen im komprimierten EVE-Maßstab: Planeten-Distanzen 0,080/0,218/0,549/1,097 AU (Band 0,05–1,2 AU) mit leichter 3D-Neigung in y, Mondorbits 20,7–54,1 Mio. m um den Parent. Der alte Objekt-Platzhalter `sol_alpha_belt` (Grid 25_000, 6 Asteroiden) ist durch die drei Gürtel ersetzt; der **Zonen**-Block (Startzone `sol_alpha_belt`, 6 Asteroiden) bleibt gemäß Dual-Track-Regel bis Prompt 6.4a unangetastet — die Server-AOI/das Grid laufen weiter über Zonen. Neu: Integrations-Testdatei `crates/ragespace_shared/tests/sol_alpha_space.rs` (erstes `tests/`-Verzeichnis von `ragespace_shared`, 5 Tests): Katalog-Ladung + `validate_space_objects` (21 Objekte katalogweit, `tau_ceti` unverändert bei 3, beide Tor-Ziele), exakte Arten-Zählung (1, 4, 7, 1, 3, 2), AU-Band- und Mondorbit-Prüfung, paarweise Kollisionsfreiheit gegen die summierte `min_standoff_m()` (alle 153 Paare frei; engstes Paar belt_1 ↔ p1 ≈ 10,05 Mm vs. gefordert ≈ 1,87 Mm) sowie 12 `Surface`-Anker, deren `grid_center_m()` exakt `min_standoff_m() + margin_m` entspricht. Zähl-Tests aktualisiert: `templates.rs` (7 → 21 sortierte `(system_id, id)`-Paare; Gürtel-Assertion → `sol_alpha_belt_1` mit 18 Asteroiden) und `admin_api.rs` (`GET /api/space` 7 → 21 IDs). `SERVER_VERSION` bleibt `v0.1.5.5` (Assertion in `admin_api.rs`). Gates: `cargo fmt --all --check` EXIT 0; `cargo check --workspace` + `cargo clippy --workspace --all-targets` EXIT 0, **0 Warnungen**; `cargo test --workspace` EXIT 0 — **174 bestanden / 0 failed** (Baseline 169 + 5 neue); `cargo build --workspace` + `./scripts/check_gdextension.sh` EXIT 0 (`libragespace_client.so` aktuell, exportiert `gdext_rust_init`); `godot --headless --path godot --quit-after 300` EXIT 0 — **0 `ERROR:` / 0 `SCRIPT ERROR`**.

## v0.1.6.1 — 26.12.2026 (Roadmap Prompt 6.0c.2: „Katalog-Umstellung & `validate_space`")

**Status: ✅ Abgeschlossen** — Die Stufe-6-Welt-Modell-Typen (`crates/ragespace_shared::space`) sind jetzt im Spieldaten-Katalog verankert: `StarSystemTemplate` trägt das neue Feld `space_objects: Vec<SpaceObject>` mit `#[serde(default)]` — RON-Dateien ohne das Feld (Bestand + alte Mods) parsen unverändert weiter (leere Liste). `GameCatalog::all_space_objects()` liefert alle Objekte deterministisch nach `(system_id, id)` sortiert; `GameCatalog::validate_space_objects()` ruft `space::validate_space` fail-fast auf und hängt an **beiden** Ladepfaden: `load_from_dir` (nach `validate_systems`) und `load_from_dir_with_mods` (nach dem Overlay-Mergen — Mods können damit keine defekten Objekte injizieren). Die Assets sind befüllt: `sol_alpha.ron` (4 Objekte: Stern mit `Surface`-Anker + `grid_radius_m: 0.0` — `Centered` würde Grid > Radius + 1000 verlangen —, Raumstation, Gürtel, Sprungtor) und `tau_ceti.ron` (3 Objekte: Stern, Gürtel, Sprungtor); die Sprungtor-Ziel-Tupel verweisen kreuzweise aufeinander und werden über den Gesamtkatalog geprüft. Positionen/Radien sind Platzhalter auf komprimierter Skala (volle Orbital-Elemente folgen in Prompt 6.1a.1), Grid-Radien folgen der Stufen-6-Leitlinie (Station 10_000, Gürtel 25_000, Sprungtor 5_000, Stern ohne Grid). Neue Admin-Route `GET /api/space` in `admin.rs` (statischer JSON-Dump von `all_space_objects()`). Tests: 4 neue Unit-Tests in `templates.rs` (`space_objects_feld_ist_ron_seit_default`, `space_objects_werden_aus_assets_data_geladen_und_validiert`, `load_from_dir_scheitert_fail_fast_bei_defekten_space_objekten`, `load_from_dir_with_mods_prueft_space_objects_aus_overlays`) + 1 Integrationstest `admin_api_space_liefert_katalog_space_objekte`. Gotcha: Fixarrays (`[f64; 3]`/`[f32; 3]`) sind in RON **Tupel** — runde Klammern `(x, y, z)`, keine eckigen (sonst `Expected opening `(`` beim Laden). Gates: `cargo fmt --all --check` EXIT 0; `cargo check` + `cargo clippy --workspace --all-targets` EXIT 0, **0 Warnungen**; `cargo test --workspace` EXIT 0, **169 passed / 0 failed** (Baseline 164 + 5 neue; u. a. `sector_aoi`/`cruise_uebersteht_warp` grün); `cargo build --workspace` EXIT 0; Doctor `./scripts/check_gdextension.sh` EXIT 0. Headless-Lauf (`godot --headless --path godot --quit-after 300`): EXIT 0, **0 `ERROR:`-/`SCRIPT ERROR:`-Zeilen**, Katalog lädt 2 Systeme/3 Zonen/2 Sprungtore, Verbindung + `Snapshot #30`. Hinweis: `templates.rs` liegt bei ~979 Zeilen Produktionscode (2 265 gesamt) über dem 500-Zeilen-Limit und wurde bewusst nicht umgebaut (separater Refactoring-Prompt einzuplanen); `admin.rs` bei ~1 000 Zeilen ebenfalls.

## v0.1.6.0 — 26.12.2026 (Roadmap Prompt 6.0c.1: „`WarpMode`-Konfiguration")

**Status: ✅ Abgeschlossen** — Stufe 6 trennt die *Frage*, wie Warps
abgewickelt werden, von der Mathematik: das neue Modul
`crates/ragespace_server/src/warp_mode.rs` (107 Zeilen) trägt `WarpMode
{ Instant, Timed }` — Default `Instant` ist das Bestandsverhalten (sofortiger
Positionswechsel), `Timed` reserviert die zeitbasierte EVE-Warp-Abwicklung
(Verdrahtung der `ragespace_shared::warp`-Mathematik aus Prompt 6.0b folgt
mit Prompt 6.8). Derive: `Debug`/`Clone`/`Copy`/`PartialEq`/`Eq`/`Default`/
`Serialize`/`Deserialize`; `FromStr` parst case-insensitiv (Trim +
Lowercase; `"instant"`/`"TIMED"`/`"Timed"` …) und nennt in der Fehlermeldung
beide gültigen Werte; die pure Funktion `resolve_warp_mode(Option<String>)`
bildet `None`/leer/Whitespace auf den Default ab (Muster wie
`pick_admin_addr`, bewusst ohne `set_var`, damit die Tests parallel-sicher
bleiben). Verdrahtung: neues Feld `ServerRunConfig::warp_mode` + Startup-Log
`warp_mode = ?cfg.warp_mode`; `main::load_config` liest die Env-Var
`RAGESPACE_WARP_MODE` und endet bei ungültigen Werten fail-fast mit Exit 1
(wie Katalog/DB/Bind-Adresse). Alle 12 Konstruktionsstellen erhalten das Feld
(1× `main.rs`, 3× `net.rs`-Tests, 7 Integrationstest-Dateien mit 8 Sites).
Neu: 4 Unit-Tests (`default_ist_instant`, `from_str_ist_case_insensitiv`,
`resolve_lehnt_ingueltige_werte_ab`,
`server_run_config_umgibt_warp_mode_aus_env` — prüft den Env-Override-Pfad
ohne `set_var`). Gates: `cargo fmt --all --check` EXIT 0 (nach `cargo fmt
--all` wegen fehlender EOF-Newline in `warp_mode.rs`); `cargo check` und
`cargo clippy --workspace --all-targets` EXIT 0, **0 Warnungen**; `cargo test
--workspace` EXIT 0, **164 passed / 0 failed** (Baseline 160 + 4 neue);
`cargo build --workspace` EXIT 0; Doctor `./scripts/check_gdextension.sh`
EXIT 0 — die Client-`.so` wurde per Touch+Rebuild aktualisiert, weil
Server-only-Änderungen die mtime-Heuristik des Doctors sonst fälschlich
meckern lässt (keine Inhaltsänderung an `ragespace_client`). Headless-Lauf
(`godot --headless --path godot --quit-after 300`): EXIT 0, **0
`ERROR:`-/`SCRIPT ERROR:`-Zeilen**, Server automatisch gestartet, Startlog
zeigt `warp_mode=Instant`, Verbindung erfolgreich (`frigate_01`), `Snapshot
#30, 1 Schiff(e)`. Hinweis: `net.rs` liegt bei 1 925 Zeilen deutlich über
dem 500-Zeilen-Limit und wurde bewusst nicht umgebaut (separater
Refactoring-Prompt einzuplanen).

## v0.1.5.9 — 26.12.2026 (Roadmap Prompt 6.0b: „EVE-Warp-Mathematik als reines Modul")

**Status: ✅ Abgeschlossen** — Phase A der Stufe 6 fährt fort mit dem neuen
Modul `ragespace_shared::warp`: deterministischer EVE-Warp-Solver in reinem
`f64`, ohne Server-/Katalog-/Godot-Kopplung (die Verdrahtung erfolgt erst in
Prompt 6.0c.2; Eigentumsregel: nur der Server berechnet `WarpPlan`).
Enthalten: die Konstanten `MAX_WARP_DROPOUT_MPS = 100,0`,
`DEFAULT_MIN_EXIT_RADIUS_M = 100,0` und `FULL_SPEED_FRACTION = 0,999`;
`WarpPhase` (Accelerating/Cruising/Decelerating/Done); `WarpProfile`
(`warp_speed_au_s`, `max_subwarp_speed_mps`, `min_exit_radius_m`);
`WarpSample` (`rest_m`, `v_mps`, `phase`); `WarpPlanError`
(`InvalidProfile`/`DistanceBelowMin`). `WarpPlan::new` validiert das Profil
(alle Felder finite und `> 0`) sowie `distance_m >= MIN_WARP_DISTANCE_M`,
leitet `v_max_mps = warp_speed_au_s·AU_M`, `k_accel_per_s =
warp_speed_au_s`, `k_decel_per_s = (warp_speed_au_s/3).min(2,0)`,
`v_dropout_mps = (max_subwarp_speed_mps·0,5).min(100)` und
`exit_radius_m` ab und entscheidet dann das Regime: ab
`d_full_m = d_accel_of_v(0,999·v_max) + v_full/k_decel` (Fregatte:
`≈ 8,905755279 AU`) gibt es eine `Cruising`-Phase; darunter löst eine
64-Schritt-Bisektion über das streng monotone
`f(v) = d_accel_of_v(v) + v/k_decel − distance_m` das Peak-Tempo
`v_peak_mps ∈ (v_dropout, v_full]`. `WarpPlan::sample(elapsed_s)` liefert
die Momentaufnahme je Phase (Accelerating: `v(t) = v_max·(1 − e^(−k_a·t))`,
`d_accel(t) = v_max·(t − (1 − e^(−k_a·t))/k_a)`; Cruising: konstant
`v_peak`; Decelerating: Invariante `v = k_decel·r` bis `exit_radius_m`,
danach `Done`); Kantendegradation für pathologisch langsame Profile
(Bisektion konvergiert gegen `v_dropout_mps`) ist im Modulkopf dokumentiert.
Selbst-abgeleitete Golden Values (unabhängige Sonnensonde, identische
Rechenfolge; Fregatte 3,0 AU/s, 250 m/s, 100 m): 150 km → `v_peak ≈
1,49999991644e5 m/s`, `total ≈ 7,313220443 s`; 1 AU → `v_peak ≈
1,4028782789e11 m/s`, `total ≈ 21,186732719 s`; 10 AU (Cruise) →
`d_cruise ≈ 1,63696680289e11 m`, `total ≈ 24,891356718 s`, Endtempo
100 m/s. Alle Typen über `lib.rs` re-exportiert (Doku-Eintrag +
`pub mod warp`). Gates: `cargo fmt --all --check` EXIT 0; `cargo clippy
--workspace --all-targets` EXIT 0, **0 Warnungen**; `cargo test --workspace`
EXIT 0, **160 passed / 0 failed** (Baseline 152 + **8 neue `warp`-Tests**:
Kurzstrecke ohne Cruise + Fixpunkt-Residuum, Langstrecke mit allen Phasen,
Phasendauer-Summe, Restdistanz-Monotonie bis `exit_radius_m`, Decel-
Invariante, Stetigkeit an den Phasengrenzen, Golden Values, Done nach Ende +
Minimum-Ablehnung). `cargo build --workspace` EXIT 0. Doctor
`./scripts/check_gdextension.sh`: ok (EXIT 0). Headless-Lauf
(`godot --headless --path godot --quit-after 300`): EXIT 0, **0
`ERROR:`-/`SCRIPT ERROR:`-Zeilen**, Server automatisch gestartet, Verbindung
erfolgreich (`frigate_01`), `Snapshot #30, 1 Schiff(e)`.

## v0.1.5.8 — 26.12.2026 (Roadmap Prompt 6.0a: „Welt-Modell-Typen, Grid-Anker & Validierung")

**Status: ✅ Abgeschlossen** — Phase A der Stufe 6 beginnt mit dem neuen Modul
`ragespace_shared::space`: reine Datenverträge und `f64`-Exklusionsgeometrie
in Metern, ohne jede Server-/Katalog-Kopplung (die Verdrahtung in den Katalog
erfolgt erst in Prompt 6.0c.2). Enthalten: die Einheiten-Konstanten
`AU_M = 149_597_870_700,0`, `DEFAULT_GRID_RADIUS_M = 25_000,0`,
`MIN_WARP_DISTANCE_M = 150_000,0` und `DEEP_SPACE_GRID_RADIUS_M = 50_000,0`
sowie `meters_to_au`/`au_to_meters` (nur UI-Anzeige); `TargetRef`
(Katalog-Objekt oder dynamische Entität, RON-Roundtrip);
`GridAnchorMode::Centered | Surface { offset_dir, margin_m }`; `SpaceObject`
mit `SpaceObjectKind` (Star/Planet/Moon/AsteroidBelt/Station/Stargate/Beacon),
`min_standoff_m()` (Stern + Korona + 10 km, Planet + Atmosphäre + 5 km,
sonst + 2,5 km), `grid_center_m()` (Centered = Position; Surface = normierte
Richtung × (Standoff + Margin), Nullvektor-Fallback Y) und
`default_grid_radius_for_kind`; `clamp_outside_exclusion` schiebt Punkte auf
den Exklusionsradius (Zentrum-Degradation `< 1e-9` → Push-out auf Y);
`validate_space` prüft fail-fast leere/doppelte `id`s, `radius_m > 0`
(finite), Stern ohne Grid, Centered-Grids außerhalb `radius_m + 1_000`,
Mond-Parent im selben System und das Stargate-Ziel-Tuple (Querverweise erst
nach vollständigem Slice). Alle Typen über `lib.rs` re-exportiert
(Doku-Eintrag + `pub mod space`). Gates: `cargo fmt --all --check` EXIT 0;
`cargo clippy --workspace --all-targets` EXIT 0, **0 Warnungen**;
`cargo test --workspace` EXIT 0, **152 passed / 0 failed** (Baseline 144 +
**8 neue `space`-Tests**: RON-Roundtrip, AU-Reziprok, Standoff pro Arte,
Grid-Zentrum Centered/Surface inkl. Schräg-/Nullvektor, Clamp-Richtungen +
Zentrum-Degradation, Validierungs-Fail-fast-Pfade). `cargo build --workspace`
EXIT 0. Doctor `./scripts/check_gdextension.sh`: ok (EXIT 0). Headless-Lauf
(`godot --headless --path godot --quit-after 300`): EXIT 0, **0
`ERROR:`-/`SCRIPT ERROR:`-Zeilen**, Server automatisch gestartet, Verbindung
in Versuch 1 (`frigate_01`), `Snapshot #30, 1 Schiff(e)`. Hinweis: Der
Headless-Lauf scheiterte zunächst an einem fehlenden `.godot`-Import-Cache
(Godot 4.8 lädt GDExtensions ohne vorherigen Import nicht zur Laufzeit →
5 Parse-/Klassen-Fehler in `main.gd`); behoben per dokumentiertem
`godot --headless --path godot --import` (`.gitignore`-Konvention; Import
selbst vollständig, Prozess endete mit SIGABRT beim Editor-Shutdown),
danach vollständig grün.

## v0.1.5.7 — 23.12.2026 (Hardening: GDExtension-Fehler-Sichtbarkeit, Partikel-Fix, Doctor-Skript, Release-Library)

**Status: ✅ Abgeschlossen** — Vier Härtungen nach dem stale-`.so`-Vorfall
(„verbunden, aber leer": HUD 0/0/0, kein Schiff): (1) `net.rs::pump_rx_queue`
verwirft nicht dekodierbare Nachrichten nicht mehr still (`Err(_) => continue`),
sondern zählt sie (`decode_errors`) und loggt rate-limited (max. 1× je 10 s,
`log::error!` über den stderr-Adapter) — eine veraltete Library gegen einen
neueren Server ist damit im Log sichtbar statt als leeres HUD; alle
`recv_*`-Zugriffe konsumieren diese eine Stelle. (2)
`target/release/libragespace_client.so` neu gebaut (war 21.12., ohne
`cruise_state`; jetzt mit Debug-Parität, `strings`-Marker verifiziert). (3)
Doctor-Skript `scripts/check_gdextension.sh` (Existenz + `gdext_rust_init`
+ Mtime-Veraltung gegen die Quellen; Exit 0 = ok, 1 = Problem) und neues
`README.md` mit Troubleshooting-Abschnitt angelegt. (4) `ship.gd::_apply_cruise_fx`:
`particles.amount` auf `maxi(1, …)` geklemmt — Phase 0 (strength 0) setzte
sonst `amount = 0` und Godot meldete pro Triebwerk „Amount of particles
cannot be smaller than 1." Gates: `cargo fmt --all --check` EXIT 0;
`cargo clippy --workspace --all-targets` EXIT 0, **0 Warnungen**;
`cargo test --workspace` EXIT 0, **144 passed / 0 failed**. Headless-Lauf
(`godot --headless --quit-after 300`): EXIT 0, Schiff gespawnt
(`frigate_01`), `Snapshot #30, 1 Schiff(e)`, **0 `ERROR:`-Zeilen** (zuvor
2× Particle-Fehler), 0 Decode-Fehler, Server automatisch gestartet + sauber
beendet. Doctor: vor dem Rebuild `VERALTET` (Exit 1), danach `ok` (Exit 0).

## v0.1.5.6 — 23.12.2026 (Roadmap Prompt 5.7: „Cruise Engine")

**Status: ✅ Abgeschlossen** — Die serverautoritative Cruise-Engine ist
implementiert: `Shift+W` halten lädt sie auf (`CRUISE_CHARGE_DELAY_S = 1,5 s`),
danach überschreibt `CRUISE_SPEED_MULTIPLIER = 1,5` das Schub-Limit, bis die
Taste losgelassen wird (`CRUISE_DISCHARGE_DELAY_S = 2,0 s` bis `Off`). Solange
Cruise lädt oder aktiv ist, sperren Waffen und Bergbau durch
(`CombatError::CruiseActive`); die Phase läuft dem Client als `cruise_state`
(0–3) im WorldSnapshot zurück und treibt HUD-Zeile + Heck-Engine-FX an. Mit
`WarpToZone` kombinierbar — Cruise übersteht Warp/Stargate-Nutzung (Test
`cruise_uebersteht_warp_und_stargate`). Gates: `cargo test --workspace`
EXIT 0, **144 passed / 0 failed** (v0.1.5.5-Baseline 132 + **12 neue
Cruise-Tests**: 6 `physics` + 1 `messages` in `ragespace_shared`, 3 `combat` +
1 `net` in `ragespace_server`, 1 in `ragespace_client`); `cargo clippy
--workspace --all-targets` **0 Warnungen** (EXIT 0); `cargo fmt --all --check`
EXIT 0. Headless-Lauf (`godot --headless --quit-after 300`): EXIT 0, **0
`SCRIPT ERROR`-/`ERROR:`-Zeilen**, Server startet automatisch, Verbindung in
Versuch 1 (`frigate_01`). `godot --headless --check-only --script` über die
vier geänderten Skripte (`main.gd`, `controls_menu.gd`, `controls_config.gd`,
`ship.gd`): Exit-Code 0. JSON-Parität DE/EN: **161 = 161** (jq, keine
Differenz). Serialisierungs-Sonde: Default `Shift+W` ⇒ `"k:87+shift"`,
Round-trip und Alt-Format `"k:87"` (ohne Modifier) korrekt.

### Was in diesem Schritt umgesetzt wurde

- **Gemeinsame Physik (`ragespace_shared::physics`):** `CruisePhase`
  (Off/Charging/Active/Discharging inkl. `as_u8`/`phase`), `CruiseController`
  (`request(active)`, `update(dt)`, `speed_multiplier()`, `reset()`) und die
  Konstanten 1,5 s / 2,0 s / ×1,5; `step_ship_physics` nimmt den
  Limit-Multiplikator entgegen und hält das erhöhte Speed-Limit strikt ein.
- **Wire-Protokoll (`messages.rs`):** `ClientMessage::ToggleCruise { active }`
  (Varianten-Index 10, Wire-Format-Test) + `ShipSnapshot.cruise_state: u8`
  (Phasen-Umbruch verlustfrei getestet).
- **Server (`combat.rs`, `net.rs`):** `CombatWorld.cruise` pro Schiff;
  `fire_weapons`/`start_mining` schlagen mit `CombatError::CruiseActive` fehl
  (symmetrische Sperre); `ToggleCruise` speist die Zustandsmaschine; der
  Boost-Multiplikator fließt in den Physik-Schritt und als `cruise_state` in
  den Snapshot zurück.
- **Client (`godot_bridge.rs`, `net.rs`, `lib.rs`):**
  `network.toggle_cruise(active) -> bool` (gesendet nur bei bestehender
  Verbindung) und `cruise_state` pro Schiff im Snapshot-Dictionary.
- **Godot-Steuerung (`controls_config.gd`):** neue Aktion `cruise` mit Default
  `Shift+W`; `_key(keycode, shift)` erzeugt Akkord-Events; **Modifier-
  Persistenz** (`"k:87+shift"`, Alt-Format `"k:87"` bleibt lesbar) in
  `_serialize_events`/`_event_from_token`; Anzeige „Shift+W" über den
  vorhandenen Schlüssel `controls.key.shift`. `controls_menu.gd`: Modifier-
  Tasten allein werden beim Rebind-Capture ignoriert — Akkorde sind damit
  rebindbar.
- **Eingabe-Verdrahtung (`main.gd`):** `_sync_cruise_input()` spiegelt pro
  Frame den Haltezustand (`is_action_pressed("cruise")` →
  `toggle_cruise(true/false)`) — bewusst vor den Modal-Guards und als
  Zustands-Spiegelung statt Flanken-Event (korrigiert sich selbst, kein
  hängendes Cruise); Reset in `_clear_ships()`.
- **HUD (`main.gd`):** neue Phase-Zeile `_cruise_status_text()` aus
  `_own_hp.cruise_state` („Cruise-Engine: lädt auf / aktiv (Tempo ×1,5) /
  lädt ab / aus", „—" ohne eigenen Eintrag).
- **Engine-FX (`ship.gd`):** code-seitig erzeuge `GPUParticles3D` +
  `OmniLight3D` pro Heck-Triebwerk (kein `.tscn`-Edit); die Phase aus
  `set_target` skaliert Emitter/Partikelanzahl und Lichtenergie
  (0 / 0,25 / 0,5 / 1,0 je Phase).
- **Locales (DE+EN):** 7 neue Schlüssel (`hud.cruise*` ×6,
  `controls.action.cruise`), `hud.keys_actions` um „Shift+W Cruise" erweitert,
  `hud.title` auf v0.1.5.6; Parität 161 = 161.

### Design-Entscheidungen & Findings

- **Gemessen (Godot 4.8):** schlichte Aktionen werden von einer gehaltenen
  Modifier-Taste **nicht** unterdrückt — W bleibt bei Shift+W gesetzt,
  `throttle_up` (W) feuert also parallel. Gewählt: Hold-Shift-Semantik (Cruise
  ist die Halte-Aktion, Schub rampet weiter) statt Konfliktvermeidung durch
  eine andere Default-Taste; die Server-Sperre (Feuer/Bergbau) gilt
  unabhängig davon.
- **Zustands-Spiegelung statt Edge-Events:** `is_action_just_pressed/
  released` könnte bei modalen Fenstern (Pause/Overlay) verlorener gehen —
  `is_action_pressed` spiegelt den aktuellen Zustand, die Synchronisation
  korrigiert sich selbst.
- **Persistenz vor Erweiterbarkeit:** Modifier-Suffix nur `+shift` (der einzige
  von der Roadmap geforderte Modifier); das Alt-Format bleibt lesbar,
  bestehende `user://controls.cfg` funktionieren unverändert weiter.
- **FX code-seitig statt in `ship.tscn`:** hält die Platzhalter-Szene stabil
  und vermeidet Re-Import-Probleme im Headless-Test. Empirisch:
  `CPUParticles3D.process_material` wirft in diesem Godot-Build einen
  `SCRIPT ERROR` — die FX nutzen daher `GPUParticles3D` (Sonde: EXIT 0).

### Bewusste Limits / Offene Punkte

- **Rebind-Capture ignoriert Modifier allein:** „Shift" als Einzel-Bindung ist
  nicht mehr setzbar (Akkord-Rebinds funktionieren dafür: Shift halten, dann
  die Ziel-Taste drücken). Bewusste Kosten-Nutzen-Entscheidung.
- **Cruise-FX ist Platzhalter-Qualität** (Partikel + Glühen, keine
  Mesh-Animation) — konsistent mit der restlichen Platzhalter-Schiffsoptik.
- **Headless-Smoke-Verbindung:** unverändert zu v0.1.5.5 (Retry-Warnungen
  „unschädlich"); der native `handshake_binary`-Test bleibt die Autorität.

## v0.1.5.5 — 22.12.2026 (Roadmap Prompt 5.6: „Lokalisierung DE/EN")

**Status: ✅ Abgeschlossen** — Alle Client-UI-Texte (HUD, Fitting-Fenster,
Steuerungs-Menü) und das Admin-Web-Dashboard stammen jetzt aus
gemeinschaftlichen Lokalisierungstabellen `assets_data/locales/de.json` +
`en.json` (flache JSON-Objekte `"schlüssel": "Text"`, namespaced
`hud.*` / `fitting.*` / `controls.*` / `admin.*`, je **154 Schlüssel**,
1:1-Parität). Geladen werden dieselben Dateien auf beiden Seiten: Rust
über `ragespace_shared::locales` (`LocaleCatalog`, ausgeliefert via
`GET /api/locales/{lang}` auf `:8080`), Godot über `scripts/locales.gd`
(Direktlesen — bewusst **kein** `TranslationServer`, kein CSV). Gates:
`cargo test --workspace` EXIT 0, **132 passed / 0 failed** (v0.5.4-Baseline
125 + **7 neue `locales`-Tests**, `ragespace_shared` 73 → 80); `cargo clippy
--workspace --all-targets` **0 Warnungen** (EXIT 0, alle drei Crates frisch
geprüft); `cargo fmt --all --check` EXIT 0. Beide Sprachen laden headless
ohne `SCRIPT ERROR`.

### Was in diesem Schritt umgesetzt wurde

- **Gemeinsame Locale-Tabellen** `assets_data/locales/{de,en}.json` — flache
  Objekte mit den Namespaces `hud.*`, `fitting.*`, `controls.*`, `admin.*`.
  Beide Sprachen sind Pflicht (Fail-fast beim Start).
- **Rust-Katalog `ragespace_shared::locales`:** `LocaleCatalog` lädt Basis +
  Mod-Overlays (`mods/<mod_id>/locales/<lang>.json`) nach identischen Regeln
  wie `GameCatalog` (nur `enabled`-Mods, Sortierung `(load_order, id)`,
  letzter gewinnt pro Schlüssel), validiert fehlende/defekte Dateien sofort
  (`LocaleError`) und liefert pro Schlüssel Fallback auf
  `DEFAULT_LANGUAGE = "de"` (`get` / `effective_table`).
- **Admin-Endpunkt `GET /api/locales/{lang}`:** liefert die effektive Tabelle
  (Basis + Overlay) als JSON; unbekannte Sprache → `404`.
- **Server-Verdrahtung:** neues Feld `ServerRunConfig.locales:
  Arc<LocaleCatalog>` (unveränderlicher Eigenbesitz wie `catalog`), geladen
  in `main.rs`, durchgereicht an `admin::spawn`. Reines Additivum — kein
  Handshake-/Wire-Protokoll-Change. Die bestehenden Server-Integrationstests
  (+ `admin_api`) wurden für das neue Feld adaptiert (Setups ergänzt).
- **Godot-Loader `scripts/locales.gd`:** Logik-Singleton (`static var` /
  `static func`, per `preload`, kein Autoload / `class_name`, headless-sicher)
  nach dem Muster von `controls_config.gd`. API: `t(key, args)`,
  `set_language(lang)`, `has_language()`, `languages()`, `ensure_loaded(mods)`.
  Liest dieselben JSON-Dateien, wendet Mod-Overlays (Manifeste via Bridge
  `network.get_loaded_mods()`) mit serveridentischen Merge-Regeln an.
  **Bewusste Client-Deviation:** fehlende/defekte Dateien lösen nur
  `push_warning` aus (kein Crash) — „ein kosmetischer Text darf das Spiel
  nicht zum Absturz bringen".
- **HUD (`main.gd`):** alle sichtbaren Texte über `LOCALES.t(...)`;
  `print()`-/`push_warning`-Diagnostik bleibt bewusst Deutsch
  (Entwickler-Konsole).
- **Fitting-Fenster (`fitting_window.gd`, `fitting_slot.gd`):**
  Beschriftungen/Tooltips über Locale-Keys. Die Modul-Liste
  (`fitting_module_list.gd`) zeigt bewusst **Katalog-Daten** (Name/Slot-Typ/
  Modul-Art) statt UI-Chrome — deshalb keine Locale-Keys (nur ein
  erklärender Kommentar ergänzt).
- **Steuerungs-Menü (`controls_menu.gd`):** alle Labels via
  `LOCALES.t("controls.*")`; neuer `OptionButton` „Sprache" (DE/EN), live +
  persistiert in `user://controls.cfg`.
- **`controls_config.gd`:** `DEFAULT_LANGUAGE := "de"`; `reset_to_defaults()`
  sichert die Sprach-Option vor dem Reset und stellt sie wieder her —
  „Standard (Freelancer)" setzt nur Bindings/übrige Optionen zurück, nicht
  die UI-Sprache.
- **Admin-Dashboard (`admin.rs`, `DASHBOARD_HTML`):** DE/EN-`<select>` oben
  (`#langbar`), Auswahl persistiert in `localStorage` (`ragespace_lang`),
  Texte werden per `GET /api/locales/{lang}` geladen; Fallback auf die
  Browser-Sprache, dann Deutsch.
- **Beispiel-Mod** `mods/example_mod/locales/{de,en}.json` demonstriert das
  Overlay-Verfahren (eigene Schlüssel pro Sprache).

### Tests

- `cargo test --workspace`: **132 passed / 0 failed**, EXIT 0. Die 7 neuen
  `locales`-Unit-Tests (`ragespace_shared`) decken ab: Basis lädt DE + EN,
  Per-Key-Fallback auf Deutsch, defekter JSON-String → Fehler sofort,
  Validierung verlangt Fallback-Sprache + Schlüssel, fehlender `mods/`-Ordner
  ist kein Fehler, Mod-Overlay liefert den Beispielschlüssel.
- `admin_api.rs`: `GET /api/locales/{lang}` — `200` mit Mod-Overlay-Wert,
  `404` für unbekannte Sprache.
- JSON-Parität DE/EN: **154 = 154** (jq + python3 + grep, identische
  Schlüsselmenge, keine `ONLY_DE`-/`ONLY_EN`-Differenz).
- Headless-Lauf (DE + EN): **0 `SCRIPT ERROR`-/`ERROR:`-Zeilen**, beide
  Sprachen laden; `godot --headless --check-only` über die geänderten
  Skripte: Exit-Code 0.
- `cargo clippy --workspace --all-targets`: **0 Warnungen**, EXIT 0 (alle drei
  Workspace-Crates frisch geprüft). `cargo fmt --all --check`: EXIT 0.

### Design-Entscheidungen & Findings

- **Gemeinsame JSON-Tabellen statt `TranslationServer`/CSV:** dieselben
  Dateien speisen Server (Rust) und Client (Godot), damit beide Seiten
  identische Texte sehen und Mod-Overlays zentral (wie beim Datenkatalog)
  folgen.
- **Server-Meldungen/-Logs bleiben Deutsch:** das Wire-Protokoll trägt keine
  Lokalisierungscodes; nur Client-UI und Dashboard sind lokalisiert.
- **Formatierung:** die neuen Locale-Codezeilen (insb. `admin.rs`) wurden mit
  `cargo fmt --all` geeint (Import-Reihenfolge + Zeilenumbruch); `--check`
  ist EXIT 0.

### Bewusste Limits / Offene Punkte

- **Headless-Smoke-Verbindung:** Der UI-Smoke-Test (`main.gd`) bricht in
  diesem Lauf-Modus bei Schritt 1 ab (`FEHLER: kein Schiff im Snapshot.`),
  weil der Client seine 15 Retry-Versuche erschöpft, bevor der Handshake in
  diesem Headless-Kontext zum Abschluss kommt. **Keine Lokalisierungs-
  Regression:** der native `handshake_binary`-Test (echter Server-Binary auf
  `:5000`, 60-Hz-`update()`-Takt wie die Bridge) **besteht** — der Handshake
  funktioniert auf Rust-Ebene. Die Störung ist ein vorbestehendes
  Godot-Bridge-/Headless-Timing-Verhalten (siehe v0.5.4 „Bewusste Limits": die
  Retry-Warnungen sind „unschädlich", `main.gd` wurde bewusst nicht umgebaut).
  Smoke-Schritte 2+ werden in diesem Modus nicht ausgeführt.
- **`TEMPORAER`-Marker in `godot_bridge.rs`:** bereits in **v0.3.1** aufgelöst
  (`StderrLogAdapter` fest integriert, Marker entfernt — siehe dortigen
  Eintrag); im aktuellen Code existiert kein `TEMPORAER`-Marker mehr. Die
  v0.3.0a-Notiz („Offene Punkte") ist damit historisch.

## v0.5.4 — 22.12.2026 (Roadmap Prompt 5.5: „Mouse-&-Orbit-Steuerung")

**Status: ✅ Abgeschlossen** — Alle sechs Godot-Steuerungs-Skripte bestehen
`godot --headless --check-only` (Exit-Code 0, kein Parse-Fehler): `main.gd`,
`controls_menu.gd`, `controls_config.gd`, `aim_overlay.gd`, `mining_beam.gd`,
`ship.gd`. Der headless-Lauf (`godot --headless --quit-after 300`) endet mit
**Exit-Code 0**: der Server startet automatisch, der Client verbindet sich in
**Versuch 1** (`frigate_01`), das Herunterfahren ist sauber (`ServerLauncher:
Beende Server`), **0 `ERROR:`-/`SCRIPT ERROR`-Zeilen**, keine Orphans.
`cargo test --workspace`: EXIT 0, **125 passed, 0 failed** (Testzahl
unverändert zu v0.5.3 — Prompt 5.5 ist rein clientseitig in GDScript).
`cargo clippy --workspace --all-targets`: **0 Warnungen** (EXIT 0).
`SERVER_VERSION` → `v0.5.4`.

### Was in diesem Schritt umgesetzt wurde

- **Freelancer-Steuerung (`main.gd`):** Umschaltbarer Maus-Flug (Twin-Stick,
  Leertaste) — die Maus steuert das Schiff direkt (Cursor wird captured);
  zusätzlich Twin-Stick-Joystick mit konfigurierbarer Deadzone. Die
  Tastatursteuerung bleibt vollständig als Alternative bestehen (W/S Schub,
  A/D Seite, R/F hoch/runter, Q/E Roll, Pfeile Nick/Gier, X Engine-Kill).
- **Maus-Orbit-Kamera:** Rechtsklick-Drag orbitet um das eigene Schiff
  (`orbit_camera`-Aktion), Mausrad = Zoom (`ORBIT_MIN_DIST`..`ORBIT_MAX_DIST`);
  optionales `wheel_controls_throttle`. Ohne Orbit läuft die bisherige
  Verfolgungskamera weiter (`_update_chase_camera`).
- **Maus-Zielerfassung:** Linksklick raycastet in die 3D-Szene und sperrt das
  getroffene Schiff / den Asteroiden per `lock_target`
  (`_pick_target_at_cursor`); die Tastatur-Locks (`T`/`Y`) bleiben bestehen.
- **Ziel-Overlay (`aim_overlay.gd`):** Fadenkreuz-Reticle, Flugrichtungs-Vektor
  und Ziel-Backen, gezeichnet als `Control` über der 3D-Szene.
  `mouse_filter = MOUSE_FILTER_IGNORE`, damit Targeting-Klicks nicht
  abgeschirmt werden.
- **Bergbau-Feedback (`mining_beam.gd`):** pulsierender Zylinder zwischen
  eigenem Schiff und dem abgebauten Asteroiden — sichtbar nur, wenn Bergbau
  aktiv, Ziel ein Asteroid und eine gültige Position vorliegt (sonst
  `update_beam(…, false)` → unsichtbar). Rein kosmetisch; die Autorität liegt
  beim Server (`start_mining`/`stop_mining`).
- **Asteroiden-/Wrack-Visuals:** `_spawn_asteroid`/`_spawn_wreck` und
  `_sync_asteroids` rendern die Objekte aus dem World-Snapshot; `_clear_ships`
  entfernt sie beim Reset vollständig.
- **Steuerungs-Konfiguration (`controls_config.gd`):** reiner Logik-Singleton
  über `static var`/`static func`, per `preload` geladen (**kein** Autoload —
  keine `project.godot`-Änderung, headless-sicher). Verwaltet InputMap-Belegung,
  Persistenz nach `user://controls.cfg`, analoge Achsen mit Deadzone und
  globale Optionen (Maus-Empfindlichkeit, Y-Inversion, …) sowie die
  Freelancer-Defaults.
- **Steuerungs-Menü (`controls_menu.gd`):** modales `Control` zum Anzeigen und
  Neubelegen der Tasten (`open_controls_menu`).

### Tests

- `godot --headless --check-only --script res://…` (je Skript): **Exit-Code 0**,
  kein Parse-Fehler — `main.gd`, `controls_menu.gd`, `controls_config.gd`,
  `aim_overlay.gd`, `mining_beam.gd`, `ship.gd`.
- `godot --headless --quit-after 300`: **Exit-Code 0**, Verbindung in Versuch 1,
  sauberer Server-Start/-Stopp, **0** `ERROR:`-/`SCRIPT ERROR`-/
  `is_inside_tree`-Zeilen.
- `cargo test --workspace`: **125 passed / 0 failed**, EXIT 0 (keine neuen
  Rust-Tests in diesem Schritt — Testzahl wie v0.5.3).
- `cargo clippy --workspace --all-targets`: **0 Warnungen**, EXIT 0.
- `crates/ragespace_server/tests/admin_api.rs`: `SERVER_VERSION`-Assert auf
  `v0.5.4` gehoben (bestätigt den Bump im Health-Endpunkt).

### Design-Entscheidungen & Findings

- **`add_child` vor `global_position` (Godot 4.8):** Der `global_position`-Setter
  eines `Node3D` schreibt den globalen Transform nur, wenn der Knoten bereits
  im Szenenbaum ist (`is_inside_tree()`). In `_spawn_asteroid`/`_spawn_wreck`
  wurde `global_position` gesetzt, **bevor** `add_child()` erfolgte — Godot
  meldete 6× `Condition "!is_inside_tree()" is true. Returning: Transform3D()`
  (entspricht der Server-Anzahl `asteroids=6`) und die Knoten standen auf
  Identität (falsche Position). Behoben durch Umstellen: `add_child(mi)` zuerst,
  danach `global_position = pos` (`scale`/`rotation` sind lokal und dürfen
  vorher). Danach 0 Fehler im Headless-Lauf.
- **`controls_config.gd` als `preload`-Singleton statt Autoload:** vermeidet
  eine `project.godot`-Änderung (headless-sicher) und teilt den Zustand zwischen
  `main.gd` und `controls_menu.gd`.
- **Overlay mit `mouse_filter = IGNORE`:** das Ziel-Overlay verschluckt keine
  Maus-Events, damit der Raycast-Targeting-Klick zu `main.gd` durchreicht.
- **Keine Wire-Protokoll-Änderung:** die Steuerung ist rein clientseitig; der
  Server bleibt Autorität (`lock_target`/`fire_weapons`/`start_mining`),
  `PROTOCOL_ID` bleibt unverändert.

## v0.5.3 — 22.12.2026 (Roadmap Prompt 5.4: „Modding-Unterstützung & Overlay-System")

**Status: ✅ Abgeschlossen** — `cargo test --workspace`: EXIT 0, **125 passed,
0 failed** (client lib 6, `handshake_binary` 1, server lib 34, server bin 1,
`admin_api` 1, `combat_and_destruction` 2, `fitting_authority` 2, `ping_pong` 1,
`sector_aoi` 1, `world_persistence` 2, `world_snapshot` 1, shared 73).
`cargo clippy --workspace --all-targets`: **0 Warnungen** (EXIT 0). Delta zu
v0.5.2 (120 Tests): **+5**, alle in `ragespace_shared/templates.rs` (68 → 73).
Der Godot-UI-Smoke-Test (headless, `RAGESPACE_UI_SMOKE=1`) läuft vollständig
durch: Server loggt `Mod geladen id=example_mod …`, der Katalog meldet
`ships=2 modules=3`, der Client-Handshake-Check loggt
`Mod 'example_mod' v0.1.0 (Beispiel-Mod, Ladereihenfolge 10) — aktiv`,
`[UI-SMOKE] heavy_plasma_01 (Beispiel-Mod) im Fitting-Katalog: true`,
`FittingResult ok=true`, `CombatResult ok=true`, `[UI-SMOKE] Abgeschlossen` —
Exit-Code 0, kein `SCRIPT ERROR`; `godot --check-only`: Exit-Code 0.

### Was in diesem Schritt umgesetzt wurde

- **Mod-Manifest (`ModManifest`):** `mods/<mod_id>/mod.ron` mit `id`, `name`,
  `version`, `author` sowie optional `load_order` (Default `0`) und `enabled`
  (Default `true`); Parsing über `from_ron_str`/`load_from_file`, Prüfung über
  `validate` — defekte oder widersprüchliche Manifeste scheitern fail-fast.
- **Katalog-Overlay (`GameCatalog::load_from_dir_with_mods`):** Nach
  `assets_data/` wird jeder Unterordner von `mods/` in deterministischer
  Reihenfolge nach `(load_order, id)` geladen; `ships/`, `modules/`,
  `systems/` und ein optionales `economy.ron` werden als Overlay über den
  Basiskatalog gelegt (gleiche ID → Überschreiben, neue ID → Erweitern). Die
  Querverweise (System ↔ Zone ↔ Sprungtor) werden nach dem Overlay erneut
  validiert.
  `enabled: false` registriert das Mod nur zur Anzeige (Inhalt wird nicht
  angewendet); `loaded_mods` ist sortiert und enthält Deaktivierte. Ein
  fehlendes `mods/` oder fehlende Unterordner sind **kein** Fehler — der
  Basiskatalog bleibt unverändert (Plug-and-play).
- **Server:** `resolve_mods_dir()` (`./mods` relativ zum Arbeitsverzeichnis,
  Fallback auf den Workspace-Root über `CARGO_MANIFEST_DIR`) und
  `load_from_dir_with_mods` beim Start; ein Fehler beendet das Binary sauber
  mit Exit 1 (fail-fast wie beim Basiskatalog). Jedes Manifest wird einzeln
  geloggt (`Mod geladen id=… name=… version=… author=… load_order=…
  enabled=…`).
- **Admin-API & Dashboard:** Neuer Endpunkt `GET /api/mods` (Liste aller beim
  Start geladenen Mods inkl. deaktivierter); die Dashboard-Seite bekommt eine
  „Mods"-Tabelle, die `refreshMods()` in jedem Aktualisierungszyklus mitfüllt.
  `SERVER_VERSION` → `v0.5.3`.
- **Godot-Bridge:** `get_loaded_mods()` stellt die Mod-Liste als `VarArray`
  aus Dictionaries (`id`, `name`, `version`, `author`, `load_order`,
  `enabled`) für GDScript bereit; `module_catalog()` lädt jetzt ebenfalls
  `mods/` — Client und Server lesen dieselbe Quelle.
- **Godot-Integration (`main.gd`):** `_load_mod_packs()` mountet beim Start
  `.pck`-Pakete (Kandidaten: `.pck`-Dateien direkt in `mods/` und eine Ebene
  tiefer `mods/<mod_id>/*.pck`; alphabetisch sortiert = deterministisch;
  `embed_pck=false`), Fehler sind nicht fatal (`push_warning`).
  `_log_loaded_mods()` loggt die aktiven Mods nach dem Verbinden
  (Client-seitiger Handshake-Check gegen `GET /api/mods`).
- **Beispiel-Mod (`mods/example_mod/`):** `mod.ron` (id `example_mod`,
  „Beispiel-Mod", v0.1.0, Autor „RageSpace Team", `load_order` 10),
  `modules/heavy_plasma_01.ron` (High-Slot-Waffe: 45 Schaden statt 25 bei
  `laser_01`, 2500 m Reichweite statt 3000 m, 4800 kg Masse, 6.0 MW / 1.2 TF /
  3.5 GJ — als Balance-Beispiel) und `ships/heavy_interceptor_01.ron`
  (leichter Späher mit neuer ID: 60 t, 320 m/s, Slots 2/1/2, bewusst ohne
  Frachtraum). Alle Dateien sind auf Deutsch kommentiert.
- **`.gitignore`:** `/mods/**/*.pck` — Mod-Quellen (`.ron`) werden versioniert,
  kompilierte Asset-Pakete nicht.
- **Formatierung:** `cargo fmt --all` über das gesamte Repo; der Großteil des
  Diff ist Whitespace-Reflow, die funktionalen Änderungen sind die oben
  aufgeführten.

### Tests

- `cargo test --workspace`: **125 passed / 0 failed**, EXIT 0. Fünf neue
  Shared-Unit-Tests: `mod_manifest_parst_mit_defaults_und_validiert`,
  `example_mod_wird_aus_repo_mods_ordner_geladen` (automatische Erkennung des
  Beispiel-Mods aus dem Repo-`mods/`), `defekte_mod_ron_liefert_fail_fast`,
  `mods_overlayt_katalog_nach_ladereihenfolge` (Overlay-Reihenfolge nach
  `(load_order, id)`, gleiche ID überschreibt) und
  `ohne_mods_ordner_bleibt_der_basis_katalog_unaenderlich`.
- `crates/ragespace_server/tests/admin_api.rs` erweitert: `GET /api/mods`
  liefert `example_mod` mit allen Manifest-Feldern; `SERVER_VERSION` ist
  `v0.5.3`.
- `cargo clippy --workspace --all-targets`: **0 Warnungen** (EXIT 0).
- Godot-UI-Smoke-Test (headless): Server → Mod-Laden → Handshake →
  Fitting-Fenster (Mod-Modul sichtbar und zuweisbar) → Ziel-Lock + Feuer →
  `[UI-SMOKE] Abgeschlossen`, Exit-Code 0, kein `SCRIPT ERROR`;
  `godot --check-only` Exit-Code 0.
- Manuelle Kontrolle: Server starten, dann `curl -s 127.0.0.1:8080/api/mods`
  listet `example_mod`; das Dashboard (`http://127.0.0.1:8080/`) zeigt die
  „Mods"-Tabelle.

### Design-Entscheidungen

- **Keine Wire-Protokoll-Änderung:** Mods werden von Server und
  Client-Bridge aus demselben `mods/`-Verzeichnis in deterministischer
  `(load_order, id)`-Reihenfolge gelesen, dadurch bleiben die Kataloge ohne
  `PROTOCOL_ID`-Bump synchron. Die Überlieferung der aktiven Mod-Liste per
  Handshake/`ServerInfo` ist als Folgeschritt dokumentiert (erfordert einen
  Protokoll-Bump) — der Client-Bridge erledigt den Check vorerst lokal.
- **„Letzter gewinnt" per `(load_order, id)`-Sortierung:** deterministisch und
  unabhängig von der Dateisystem-Reihenfolge; ein höheres `load_order`
  überschreibt.
- **Fail-fast bei Datenfehlern:** defektes `mod.ron`, ungültiges Manifest oder
  kaputte Overlay-Dateien (inkl. `economy.ron`) verhindern den Serverstart —
  konsistent zur Behandlung der Basis-Vorlagen; stilles Fehlverhalten wird
  vermieden.
- **`.pck`-Pakete sind in Godot optional und nicht fatal:** Das Mounten von
  Assets erweitert das Spiel nur (`push_warning` bei Fehlschlag); die
  Autorität für Spielinformationen bleibt der Rust-Katalog (fail-fast).
  Dokumentierte Limitierung: Per `preload` gebundene Ressourcen (z. B.
  `SHIP_SCENE`) werden **nicht** durch Packs ersetzt — Mod-Scenes müssen zur
  Laufzeit über Pfade geladen werden.
- **Godot-4.8-API:** `ProjectSettings.load_resource_pack()` gibt ein `bool`
  zurück (kein `Error`-Enum) — der initiale Vergleich mit `OK` verursachte
  einen Parse-Fehler; behoben mit `if not …` und per `--check-only`
  verifiziert (Exit-Code 0).

## v0.5.2 — 22.12.2026 (Roadmap Prompt 5.3: „Admin-Web-Dashboard & Live-Administration")

**Status: ✅ Abgeschlossen** — `cargo test --workspace`: EXIT 0, **120 passed,
0 failed** (client lib 6, `handshake_binary` 1, server lib 34, server bin 1,
`admin_api` 1, `combat_and_destruction` 2, `fitting_authority` 2, `ping_pong` 1,
`sector_aoi` 1, `world_persistence` 2, `world_snapshot` 1, shared 68).
`cargo clippy --workspace --all-targets`: **0 Warnungen** (EXIT 0). Die
Ökonomie-Konfiguration kommt jetzt aus `assets_data/economy.ron`
(`EconomyConfig`: Broker-Gebühr, Umsatzsteuer, Startguthaben) und wird bei
jedem Öffnen/Wechsel validiert; sell-Orders werden **netto** nach Gebühr und
Steuer gutgeschrieben. Hangar-Transfers sind an Stations-Zonen gebunden und
prüfen die Frachtkapazität des Schiffs. Die Admin-API erhält Live-Endpunkte
(Spielerliste, Kick, Broadcast, Sektoren, Ökonomie GET/PUT, Hangar), und
`GET /` liefert ein HTML-Dashboard. Delta zu v0.5.1 (107) = +13: server lib
+5 (Ökonomie-Validierung, netto-Sell-Order, Hangar-Inventar, 2 Hangar-Transfer-
Tests), shared +8 (Ökonomie-Config, Stations-Zone, Hangar-Transfer- &
Broadcast-Wire-Format, optionale Frachtkapazität).

### Was in diesem Schritt umgesetzt wurde

- **Ökonomie-Konfiguration (`templates.rs` + `assets_data/economy.ron`):**
  `EconomyConfig { broker_fee_percent, sales_tax_percent, starting_credits }`
  mit `validate` (Gebühren in `0.0..=100.0`, Startguthaben `≥ 0`),
  `new_default()` (0 % / 0 % / 1 000 — neutraler Fallback) und RON-Parsing.
  `Store::open_with_economy` / `set_economy` validieren erneut
  (`StoreError::InvalidEconomy`); `ensure_player` bucht das konfigurierte
  Startguthaben; `execute_sell_order` liefert das `OrderExecution`-Ergebnis
  mit Aufschlüsselung (`gross`, `broker_fee`, `sales_tax`, `credits`,
  `new_balance`) — Gebühr und Steuer werden auf ganze Credits gerundet
  (.5 von null weg), die Steuer auf den Netto-Betrag nach Gebührenabzug.
- **Hangar & Stations-Zonen:** neuer Zonen-Typ `Station` (Katalog:
  `sol_alpha_station`), Schiffsvorlagen erhalten ein optionales
  Frachtkapazitäts-Feld (Fregatte: 5 000 kg). Neue SQLite-Tabelle
  `hangar_inventory` (eindeutig pro Spieler + Station + Item), API:
  `adjust_hangar_inventory` (Unterlauf wird ruhig abgelehnt, ein
  Vollabzug löscht die Zeile), `hangar_inventory` (nach Item-ID sortiert)
  und `all_hangar_inventory` (nach Spieler, Station, Item sortiert).
  Wire: `HangarTransfer` (Index 9) + `HangarResult` (Index 5).
- **Hangar-Transfers (`net.rs`):** `HandleHangarTransfer` funktioniert nur
  in Stations-Zonen (beide Richtungen); beim Buchen vom Hangar in das
  Schiff wird die Gesamtmasse der Ware gegen die Frachtkapazität des
  Schiffs geprüft — Überladung wird **vor** der Buchung abgelehnt (kein
  Teil-Zustand); die Rückgabe in den Hangar hat keine Kapazitätsprüfung
  (DB-Bestand ist unbegrenzt).
- **Admin-API (`admin.rs`):** sechs neue Endpunkte: `GET /api/players`
  (Live-Client-Liste), `POST /api/players/{client_id}/kick`,
  `POST /api/broadcast`, `GET /api/sectors` (Katalog: Systeme, Zonen,
  Sprungtore), `GET`/`PUT /api/world/economy` und `GET /api/world/hangar`.
  Kick und Broadcast werden über den `AdminCommand`-Kanal in den Tick-Loop
  eingereiht (der HTTP-Thread darf den renet-Server nicht selbst anfassen);
  geschlossener Kanal → `503`. `GET /` serviert ein eingebettetes
  HTML-Dashboard.
- **Tests:** server lib +5, `admin_api.rs` und `world_persistence.rs`
  erweitert (keine neuen Dateien); der `world_persistence`-Store läuft jetzt
  mit den Werten aus `assets_data/economy.ron` (1,5 % / 2,0 % / 10 000).

### Tests

- **Rust (`cargo test --workspace`):** 120 passed / 0 failed, EXIT 0. Neue
  Server-Unit-Tests (5): Ökonomie-Validierung beim Öffnen und Wechseln
  (ungültig → `InvalidEconomy` auf `open_with_economy` und `set_economy`;
  gültige Werte gibt `economy()` zurück und gelten für `ensure_player`;
  neutraler Default = `new_default()`/`STARTING_CREDITS`), netto-Sell-Order
  bei 1,5 % / 2,0 % (400 brutto → Gebühr 6, Steuer 8, Credits 386; 1,5 → 2
  rundet .5 von null weg; neutrale Ökonomie: brutto == Credits),
  Hangar-Inventar (Eindeutigkeit pro Spieler/Station/Item, ruhige Ablehnung
  von Unterlauf und negativen Beträgen, deterministische Sortierung,
  `all_hangar_inventory`-Reihenfolge) sowie zwei Hangar-Transfer-Tests
  (Nicht-Station-Zone lehnt beide Richtungen ab, Persistenz bleibt
  unberührt; Station: Menge ≤ 0 abgelehnt, 2×50 Erze = exakt 5 000 kg
  passt, +1 Einheit Überladung abgelehnt ohne Teil-Buchung, Rückgabe in den
  Hangar ohne Kapazitätsprüfung).
- **`admin_api.rs` erweitert:** Spielerliste (200, leer), Sektor-Liste
  (sol_alpha mit Gürtel + Raumstation + Sprungtor), Kick/Broadcast (200 +
  `kick_queued`/`broadcast_queued`), Ökonomie GET (Default-Werte) + PUT
  (200 mit Echo, danach im Store wirksam; 400 mit `error`-Feld, Store
  unverändert), Hangar (200, leer) und Dashboard (`GET /` → 200 +
  `RageSpace Admin`-Marker).
- **`world_persistence.rs` angepasst:** Store läuft über
  `open_with_economy` mit 1,5 % / 2,0 % / 10 000; die Sell-Ausführung
  prüft jetzt die Netto-Buchung (brutto 100, Gebühr 2, Steuer 2, Credits
  96, `new_balance = Startguthaben + 96`).
- **Clippy (`cargo clippy --workspace --all-targets`):** 0 Warnungen
  (EXIT 0).
- **Godot:** in diesem Schritt keine Skript-Änderungen — Ökonomie- und
  Hangar-Logik ist rein serverseitig; das Dashboard läuft im Browser.

### Design-Entscheidungen

- **Validierung an beiden Eingängen:** die Ökonomie-Konfiguration wird beim
  Öffnen des Stores und bei jedem Laufzeit-Wechsel validiert — eine
  ungültige Konfiguration kann weder den Server starten noch in den Markt
  gelangen.
- **Deterministische Rundung:** Gebühr und Steuer werden auf ganze Credits
  gerundet (.5 von null weg), die Steuer auf den Netto-Betrag nach
  Gebührenabzug — gleiche Basis für alle Verkäufer, keine Floating-Point-
  Crumbs im Wallet.
- **Kapazitätsprüfung vor der Buchung:** der Transfer vom Hangar in das
  Schiff wird nur gebucht, wenn die Gesamtmasse in die Frachtkapazität
  passt — Überladung lässt beide Bestände unverändert. Das Feld ist in der
  Schiffsvorlage optional (wärtskompatibel zu alten Vorlagen).
- **Zwei Transaktionen ohne Rollback (bewusst offene Punkte):** Fracht-Abzug
  und Hangar-Buchung laufen in getrennten SQLite-Transaktionen; ein Crash
  dazwischen könnte theoretisch Ware verlieren. Für v0.5.x akzeptiert
  (Einzelserver, keine parallelen Transfers pro Konto); eine vereinheitlichte
  Transaktion würde die Frachtkapazitätsprüfung in die DB-Ebene ziehen müssen.
- **Laufzeit-Ökonomie-Wechsel ist nicht persistent (bewusst offener Punkt):**
  `PUT /api/world/economy` ändert nur den laufenden Store — Quelle der
  Wahrheit bleibt `assets_data/economy.ron`, ein Neustart stellt die
  Datei-Werte wieder her.
- **Kick/Broadcast über Kanal:** der HTTP-Thread reiht nur Kommandos ein
  (`AdminCommand`); nur der Tick-Loop fasst den renet-Server an — kein
  Cross-Thread-Zustand, geschlossener Kanal (Shutdown) → sauberes `503`.

## v0.5.1 — 22.12.2026 (Roadmap Prompt 5.2: „Dynamisches Markt-System & SQLite")

**Status: ✅ Abgeschlossen** — `cargo test --workspace`: EXIT 0, **107 passed,
0 failed** (client lib 6, `handshake_binary` 1, server lib 29, server bin 1,
`admin_api` 1, `combat_and_destruction` 2, `fitting_authority` 2, `ping_pong` 1,
`sector_aoi` 1, `world_persistence` 2, `world_snapshot` 1, shared 60).
`cargo clippy --workspace --all-targets`: **0 Warnungen** (EXIT 0). Neues
Modul `persistence` mit SQLite-Store (`rusqlite`, Feature `bundled`):
Spielerkonten (Credits-Wallet, Inventar, letztes gültiges Fitting) und
Markt-Orders liegen transaktional in `ragespace_world.db`; der geteilte
`Arc<Store>` fließt über `ServerRunConfig` in den Tick-Loop (Konto-Anlage +
Fitting-Wiederherstellung beim Connect, Fitting-Persistenz bei gültigem
`UpdateFitting`) und in die Admin-API (neue Welt-Endpunkte `/api/world/*`).
Delta zu v0.5.0 (99) = +8: server lib +6 (Persistenz-Unit-Tests),
`world_persistence` +2 (neue Datei). Die alten Integrationstests erhalten
eine frische `:memory:`-Welt-DB und bestehen unverändert.

### Was in diesem Schritt umgesetzt wurde

- **Neues `src/persistence.rs` (~800 Zeilen inkl. 6 Unit-Tests):** `Store`
  kapselt **eine** SQLite-Verbindung hinter einer `Mutex<Connection>`
  (geteilt als `SharedStore = Arc<Store>`), öffnet mit `PRAGMA
  journal_mode=WAL` und migriert das Schema bei jedem Öffnen idempotent
  (`CREATE TABLE IF NOT EXISTS`): `players(player_id, credits,
  inventory_json, fitting_json)` und `orders(order_id AUTOINCREMENT, side,
  owner_id, item_id, system_id, price_per_unit, quantity, created_at)` +
  Index `idx_orders_item(item_id, system_id)`. Fitting und Inventar liegen
  als JSON (Inventar deterministisch nach Item-ID sortiert, BTreeMap).
  API: `ensure_player` (idempotent, `STARTING_CREDITS = 1000`), `player`,
  `all_players`, `set_fitting`, `adjust_credits`/`adjust_inventory`
  (transaktional; negativer Saldo/Bestand wird ruhig abgelehnt — alter
  Stand zurückgegeben), `create_order` (validiert Seite/Preis/Menge →
  `StoreError::InvalidOrder`), `orders_for` (sell aufsteigend / buy
  absteigend nach Preis, dann Order-ID), `all_orders` und
  `execute_sell_order` — der Markt-Kern: Inventar-Abzug, Order-Löschung und
  Gutschrift laufen atomar in **einer** Transaktion; ruhige Ablehnung
  (`Ok(None)`) bei unbekannter Order, buy-Seite, fremdem Ausführer oder
  unzureichendem Inventar (kein Teil-Verkauf). `StoreError` (Sql /
  InvalidOrder / FittingDecode / Io) mit manuellem `Display` (die Crate
  nutzt kein `thiserror`).
- **Tick-Loop (`net.rs`):** `ServerRunConfig` erhält das Feld
  `world_store: SharedStore`. Beim `ClientConnected` legt die neue
  `restore_player_account()` das Konto idempotent an und stellt das letzte
  gültige Fitting wieder her — rückvalidiert gegen den Katalog (Effective-
  Masse + `CombatWorld`); Persistenz-Fehler oder ein ungültiges gespeichertes
  Fitting sind nicht fatal (nur `warn!`, das Startschiff bleibt aktiv).
  Jedes gültige `UpdateFitting` wird vor der Übernahme auf dem Konto
  gespeichert (`set_fitting`; ein DB-Fehler ist nicht fatal — das Fitting
  gilt ab sofort trotzdem). Der Unit-Test-Harness (`WarpRig`) bekommt eine
  frische `:memory:`-DB + `ensure_player(7)`.
- **Server-Binary (`main.rs`):** `load_config` öffnet die Welt-DB
  (`DEFAULT_WORLD_DB_FILE = "ragespace_world.db"`, relativ zum CWD) und
  fail-fastet bei Fehlern mit Exit 1 (gleiches Muster wie Bind-Adresse und
  Katalog); der Store geht in die Config und wird geloggt.
- **Admin-API (`admin.rs`):** `AdminContext` erhält das Feld `world_store`
  (`spawn()`-Signatur erweitert); vier neue Endpunkte: `GET
  /api/world/players`, `GET /api/world/orders`, `POST /api/world/orders`
  (JSON-Body) und `POST /api/world/orders/{order_id}/execute` (JSON-Body
  `{"player_id":…}`). Fehler-Mapping: `InvalidOrder` → `400`, nicht
  ausführbare Order → `409`, interne Fehler → `500`. Die Routen-Tabelle im
  Modul-Doc ist entsprechend erweitert.
- **Abhängigkeit (`Cargo.toml`):** `rusqlite = "0.44"` mit Feature
  `bundled` (kompiliert SQLite in die Binaries — keine systemweite
  Library nötig).
- **Tests:** neu `tests/world_persistence.rs` (2 Tests, s. unten); die sechs
  bestehenden Integrationstests erhalten eine frische `:memory:`-Welt-DB
  (parallel-test-sicher, keine DB-Dateien im Repo).

### Tests

- **Rust (`cargo test --workspace`):** 107 passed / 0 failed, EXIT 0.
  Neue Persistenz-Unit-Tests (6): idempotentes `ensure_player` +
  Startguthaben, transaktionale Robustheit von Credits/Inventar (Ablehnung
  negativer Bestände), Fitting-JSON-Roundtrip, Order-Einlegen/Lesen +
  Validierung (Seite/Preis/Menge), atomarer `execute_sell_order`
  (Gutschrift, Inventar-Abzug, Order-Löschung, Eigentümer-Prüfung, kein
  Teil-Verkauf, buy-Seite nicht ausführbar), SQL-Fehler für unbekannte
  Spieler.
- **Neue Integrationstests `tests/world_persistence.rs` (2 Tests):**
  (1) `udp_flow_legt_konto_an_und_persistiert_fitting` — echtes UDP:
  Connect → das Konto taucht im geteilten Store mit `STARTING_CREDITS` auf;
  gültiges `UpdateFitting` (3× `laser_01`) → `FittingResult ok=true` und
  das Fitting liegt als JSON im Store (Roundtrip über `Store::player`).
  (2) `admin_welt_endpunkte_verwalten_konten_und_markt_orders` — Admin-HTTP
  über Roh-TCP/HTTP/1.1 (Muster wie `admin_api.rs`): Spielerliste (200;
  Guthaben + Inventar), Order-Anlage (200) + ungültige Seite (400),
  Orders-Liste, Execute als Eigentümer (200: `credits=100`,
  `new_balance=STARTING_CREDITS+100`, Inventar 100→90), doppelter Vollzug
  → 409, Order-Liste wieder leer.
- **Clippy (`cargo clippy --workspace --all-targets`):** 0 Warnungen
  (EXIT 0).
- **Godot:** in diesem Schritt keine Skript-Änderungen — die Persistenz ist
  rein serverseitig.

### Design-Entscheidungen

- **Account-Schlüssel = netcode-Client-ID (v0.5.1):** Konten existieren pro
  Server-Instanz und Client-ID — kein Login, keine Cross-Server-Identität.
  Die Client-ID wird aktuell aus der aktuellen Zeit abgeleitet (ms), ein
  Reconnect erhält also eine neue ID; ein späteres Auth-/Session-System
  ersetzt den Schlüssel ohne Schema-Änderung. Die Integrationstests
  prüfen die Persistenz deshalb über den geteilten `Arc<Store>`-Handle
  (den der Test-Thread direkt liest), nicht über einen Reconnect.
- **Fitting-Wiederherstellung wird rückvalidiert:** das gespeicherte Fitting
  wird nur aktiv, wenn `validate_fitting` gegen den aktuellen Katalog
  besteht — ein Katalog-Wechsel kann keinen ungültigen Zustand auf das
  Konto schmuggeln; das Startschiff bleibt als Fallback aktiv.
- **Persistenz-Fehler sind nicht fatal:** ein DB-Fehler beim Connect/Fitting
  wird nur geloggt (`warn!`/`error!`) — der Game-Loop läuft weiter (gleiche
  Robustheits-Philosophie wie der belegte Admin-Port). Nur eine überhaupt
  nicht öffnbare DB beendet das Binary fail-fast mit Exit 1.
- **Markt-Kern transaktional:** `execute_sell_order` bündelt Inventar-Abzug,
  Order-Löschung und Gutschrift in eine SQLite-Transaktion — keine
  Teil-Verkäufe, keine Credits ohne Inventar. buy-Orders können angelegt und
  gelistet werden; das eigentliche Matching mit Gegenpartei kommt mit der
  v0.6-Ökonomie (Credit-Quellen/Senken, Stationsmärkte).
- **`:memory:` in Tests:** alle Unit- und Integrationstests nutzen eine
  frische In-Memory-DB — parallel-test-sicher und ohne DB-Dateien im Repo.

### Bewusste Limits / Offene Punkte

- Kein Order-Matching mit Gegenpartei: sell-Orders sind (vom Eigentümer)
  ausführbar, buy-Orders werden nur gespeichert/gelistet — das
  Buy/Sell-Matching folgt mit der v0.6-Ökonomie.
- Kein Inventar-Einsammeln aus Wracks bisher (Wrack-Beute bleibt Modul-IDs
  als Platzhalter, s. v0.4.1); `adjust_inventory` ist die API dafür.
- Keine Credit-Quellen/Senken (Bergbau-/Missions-Belohnungen) — das
  Startguthaben ist fix (`STARTING_CREDITS = 1000`).
- Der Welt-DB-Pfad ist fest (`ragespace_world.db` relativ zum CWD); ein
  `--world-db`-CLI-Flag folgt bei Bedarf. Die DB-Laufzeit-Artefakte
  (`ragespace_world.db`, `*.db-wal`, `*.db-shm`) stehen in der
  `.gitignore`.
- Die Welt-Endpunkte haben keine Auth (wie die bestehende Admin-API —
  per Default auf 127.0.0.1 gebunden).

### Nächster Schritt

- Roadmap Prompt 5.3 (`v0.5.2`): Admin-Web-Dashboard & Live-Administration
  — Live-Steuerungs-Endpunkte (`GET /api/players`, `GET /api/sectors`,
  `POST /api/players/{id}/kick`, `POST /api/broadcast`) und eine
  eingebettete Web-Oberfläche (`GET /` auf `127.0.0.1:8080`).

## v0.5.0 — 22.12.2026 (Roadmap Prompt 5.1: „Sektoren & Area of Interest")

**Status: ✅ Abgeschlossen** — `cargo test --workspace`: EXIT 0, **99 passed,
0 failed** (client lib 6, `handshake_binary` 1, server lib 23, server bin 1,
`admin_api` 1, `combat_and_destruction` 2, `fitting_authority` 2, `ping_pong` 1,
`sector_aoi` 1, `world_snapshot` 1, shared 60). `cargo clippy --workspace
--all-targets`: **0 Warnungen** (EXIT 0). Der neue Multi-Client-Integrationstest
`sector_aoi.rs` beweist den zonen-gefilterten Broadcast end-to-end über echtes
UDP: Zwei Clients starten gemeinsam in `sol_alpha_belt` und sehen sich, Client
A springt per Sprungtor nach `tau_ceti_belt` — danach sieht A nur noch A, B nur
noch B — und springt zurück; drei Ablehnungs-Pfade (unbekannte Zone, Zone in
einem anderen System, Sprungtor außerhalb der aktuellen Zone) werden mit
`WarpResult ok=false` + Fehlermeldung geprüft. Delta zu v0.4.2 (84) = +15:
server lib +8 (Zonen-/Sprungtor-Unit-Tests), shared +6 (System-Vorlagen +
Wire-Indizes), `sector_aoi` +1 (neue Datei). Die alten Tests
(`world_snapshot`, `combat_and_destruction`) bestehen unverändert mit dem
zonen-gefilterten Snapshot.

### Was in diesem Schritt umgesetzt wurde

- **Sternsystem-/Zonen-/Sprungtor-Katalog (`templates.rs`, neu
  `assets_data/systems/`):** Die Roadmap-Sektion „Sektoren" wird als **Zonen**
  (AOI-Einheiten) innerhalb von Sternsystemen implementiert. Neu:
  `ZoneKind { AsteroidBelt { asteroid_count }, OpenSpace }`,
  `ZoneTemplate { id, name, system_id, kind }` (Zonen tragen keine
  Koordinaten — alle Entities einer Zone leben lokal um deren Ursprung),
  `StargateTemplate { id, name, zone_id, target_system_id, target_zone_id }`
  (in v0.5.0 reine Katalog-Entität ohne Welt-Position) und
  `StarSystemTemplate { id, name, zones, stargates }` (BTreeMap =
  deterministische Iteration). Neue RON-Dateien `sol_alpha.ron` (Zone
  `sol_alpha_belt`, 6 Asteroiden, Tor → `tau_ceti_belt`) und `tau_ceti.ron`
  (Zone `tau_ceti_belt`, 8 Asteroiden, Tor → `sol_alpha_belt`).
  `GameCatalog` lädt `systems/*.ron` (Lookups `system()`/`zone()`/
  `stargate()`, `system_count()`) und `validate_systems` prüft die
  Querverweise fail-fast: Zonen-/Tor-IDs katalogweit eindeutig,
  Heimat-System der Zone korrekt, Tor-Zone sowie Ziel-System/-Zone
  existieren.
- **Wire-Messages (`messages.rs`):** `ClientMessage::WarpToZone { zone_id }`
  (Varianten-Index 7), `ClientMessage::ActivateStargate { gate_id }`
  (Index 8) und `ServerMessage::WarpResult { ok, error: Option<String> }`
  (Index 4) — gleiches Muster wie `CombatResult`; `WorldSnapshot` trägt
  jetzt `system_id`/`zone_id` als Zonen-Kontext. Wire-Format-Tests pinnen
  die Indizes (7/8/4) + Roundtrips fest.
- **Server-Welt (`combat.rs`):** `ZoneLocation { system_id, zone_id }` pro
  Schiff (Start: `sol_alpha`/`sol_alpha_belt`, im Katalog aufgelöst via
  `DEFAULT_SYSTEM_ID`/`DEFAULT_ZONE_ID`); der `WorldSnapshot` wird pro
  Empfänger-Zone gebaut — der Broadcast ist zonen-gefiltert (das ist die
  AOI). `warp_to_zone()` validiert Zone + gleiches System (Systemwechsel
  nur per Sprungtor), hebt Kampfaufträge (Lock/Bergbau) auf und setzt die
  Physik auf den Zonen-Ursprung zurück; `activate_stargate()` verlangt
  zusätzlich, dass das Tor in der aktuellen Zone des Senders liegt. Wracks
  erben die Zone ihres Asteroiden. `ship_zone()` liefert die Zone eines
  Schiffs (Filter-Grundlage).
- **Server-Netz (`net.rs`, `main.rs`):** `ServerRunConfig` trägt den
  `GameCatalog`; `run()` prüft Startsystem/-zone fail-fast vor dem Bind
  (`std::io::Error::other`). Die `WarpToZone`-/`ActivateStargate`-Zweige
  antworten auf dem zuverlässigen Channel mit `WarpResult`; der
  Snapshot-Broadcast filtert pro Client-Zone. Die Server-Binary lädt den
  Katalog aus `assets_data/` und loggt Systeme/Zonen/Sprungtore beim Start
  (Aggregat + Detailzeilen, deterministische BTreeMap-Reihenfolge).
- **Client (`net.rs`, `godot_bridge.rs`, `lib.rs`):**
  `send_warp_to_zone()` / `send_activate_stargate()` (beide
  `DefaultChannel::ReliableOrdered`) und `recv_warp_result()` (pumpt die
  Rx-Queue wie `recv_combat_result`); neues Godot-Signal
  `warp_result_received(success, message)`, neue `#[func]`s
  `warp_to_zone(zone_id) -> bool` / `activate_stargate(gate_id) -> bool`
  (`false` wenn nicht verbunden/Encode-Fehler); das
  `world_snapshot_received`-Payload trägt jetzt `system_id`/`zone_id`
  (Snapshot-Tuple auf System/Zone/Schiffe/Asteroiden/Wracks erweitert).
  `respond()` in `lib.rs` kennt die beiden neuen Befehle mit `None`
  (strikt serverautoritär, asynchrone Antwort).
- **Tests:** neu `tests/sector_aoi.rs` (Multi-Client, s. Status); 8 neue
  Server-Unit-Tests (Startzone taggt Schiffe + Startfeld, Warp-
  Validierung, Sprungtor Hin-und-Zurück, zonen-gefilterte Snapshots,
  Wrack-Zonen-Erbschaft, Katalog-Auflösung Startzone/Tor, beide
  Netz-Zweige inkl. Physik-Nullung); 6 neue shared-Unit-Tests
  (System-Vorlagen-Parse, `validate_systems` Querverweis-Fehler, Laden
  aus `assets_data/`, Wire-Indizes 7/8/4 + Roundtrips).

### Tests

- **Rust (`cargo test --workspace`):** 99 passed / 0 failed, EXIT 0;
  `sector_aoi` läuft in 0.47 s durch (Server 30 Hz, echtes UDP,
  ephemere Ports — parallell-test-safe).
- **Clippy (`cargo clippy --workspace --all-targets`):** 0 Warnungen
  (zwei `io_other_error`-Hinweise in `net.rs` wurden mit
  `std::io::Error::other(...)` behoben).
- **Godot:** in diesem Schritt keine Skript-Änderungen — die Brücke
  exponiert die Warp-API, der UI-Trigger folgt als Follow-up (s. Limits).

### Design-Entscheidungen

- **Zone = AOI-Einheit ohne Koordinaten:** Alle Entities einer Zone leben
  um ihren lokalen Ursprung (0, 0, 0); ein Warp setzt die Physik auf
  null zurück. Das hält die Positions-Semantik über Systemwechsel
  hinweg stabil und macht den Broadcast-Filter trivial
  (Gruppierung nach `zone_id`, keine Distanzberechnung).
- **Systemwechsel nur per Sprungtor:** Ein nacktes `WarpToZone` in eine
  Zone eines anderen Systems wird mit deutscher Fehlermeldung
  abgelehnt („Systemwechsel nur per Sprungtor") — das Sprungtor ist der
  einzige Pfad mit Ziel-Referenz im Katalog.
- **Server-Autorität:** Jede Validierung (Zone existiert, gleiches
  System, Tor in aktueller Zone) läuft serverseitig; Ablehnungen tragen
  eine menschenlesbare Fehlermeldung im `WarpResult` (gleiches Muster
  wie Fitting/Kampf). Der Client kann nie einen ungültigen Zustand
  erzwingen.
- **Sprungtor ohne Welt-Position (v0.5.0):** Das Tor ist eine reine
  Katalog-Entität; die Aktivierung erfolgt per ID. Die visuelle 3D-
  Platzierung folgt mit dem Sektor-Rendering.

### Bewusste Limits / Offene Punkte

- v1 spawnnt das Asteroidenfeld nur in die Startzone
  (`with_default_asteroid_field`); die Per-Zonen-Generierung nach
  `ZoneKind` (inkl. `asteroid_count` pro Zone im Katalog) folgt als
  Follow-up.
- Kein Godot-UI-Trigger für Warp/Sprungtor bisher (nur Rust-API:
  `warp_to_zone`/`activate_stargate` + `warp_result_received`-Signal);
  keine 3D-Darstellung von Sprungtoren, keine System-/Zonen-Anzeige im
  HUD.
- Keine Warp-Kosten/Cooldowns (sofortiger Sprung; z. B. Capacitor-Kosten
  würden gut zum Ökonomie-Teil von Prompt 5.2 passen).
- `ZoneKind::OpenSpace` existiert im Katalog, hat aber noch keinen
  Verbraucher (leere Zone = keine statischen Welt-Objekte).

### Nächster Schritt

- Roadmap Prompt 5.2 (`v0.5.1`): Dynamisches Markt-System & SQLite —
  Buy-/Sell-Orders auf Raumstationen (EVE-Style) sowie Spieler-
  Inventare, Kontostände und Markt-Daten persistent speichern
  (`rusqlite`).

## v0.4.2 — 22.12.2026 (Roadmap Prompt 4.3: „Godot HUD & Fitting-Fenster")

**Status: ✅ Abgeschlossen** — `cargo test --workspace`: EXIT 0, **84 passed,
0 failed** (client lib 6, `handshake_binary` 1, server lib 15, server bin 1,
`admin_api` 1, `combat_and_destruction` 2, `fitting_authority` 2,
`ping_pong` 1, `world_snapshot` 1, shared 54). Dieser Schritt ist Godot-
rein: das Rust-Gate wurde unveraendert nachgefahren (die zwei neuen Client-
Lib-Tests stammen aus dem frueheren Teil-Schritt desselben Prompts:
`build_fitting`-Mapping-Helfer). Zwei Godot-Headless-Laeufe **bestanden**:
(1) Normal-Lauf — Server-Autostart, Verbindung im 1. Versuch, Schiff-Spawn
(`frigate_01`), Snapshot-Fluss, keine Skript-Fehler, `EXIT=0`;
(2) `RAGESPACE_UI_SMOKE=1` — die UI-Smoke-Kette weist `laser_01` +
`mining_laser_01` zu, der Server akzeptiert das Fitting
(`FittingResult ok=true`), Ziel-Lock (`entity_id=1000001`), Feuerbefehl
(`CombatResult ok=true` + die erwartete `ok=false`-Ablehnung „Waffen
treffen nur Schiffe…"), das Spiel beendet sich selbst (`SMOKE_EXIT=0`),
der Server wird sauber heruntergefahren. `godot --headless --import`:
keine Parse-Fehler mehr nach Behebung der dort gefundenen zwei
Typ-Inferenz-Fehler (`var ok := ungetypter_call()` → expliziter Typ).

### Was in diesem Schritt umgesetzt wurde

- **Godot-Brücke (`godot_bridge.rs`, +329 Zeilen; im frueheren Teil-Schritt
  desselben Prompts fertiggestellt, hier nachverifiziert):** neue `#[func]`s
  `lock_target`, `fire_weapons`, `start_mining`, `stop_mining` (je `bool` =
  „in Queue gelegt"), `send_fitting(high, mid, low: PackedStringArray) ->
  bool` (`""` = Slot bleibt frei; ueber den `build_fitting`-Helfer, zwei
  neue Unit-Tests), `get_locked_target() -> i64` (`-1` = keines),
  `get_module_catalog() -> VarArray`, `get_ship_slot_counts(template_id) ->
  VarDictionary`; neue Signale `fitting_result_received(ok, message)` und
  `combat_result_received(ok, message)` (werden wie Snapshots aus der
  Client-Rx-Queue gepumpt); das `world_snapshot_received`-Payload spiegelt
  jetzt `locked_target` und traegt pro Schiff die HP-Kaskade
  (`shield_hp/max_shield_hp`, `armor_hp/max_armor_hp`,
  `hull_hp/max_hull_hp`) plus `asteroids`/`wrecks`.
- **`godot/scripts/fitting_module_list.gd` (neu):** `ItemList` als
  Drag-Quelle — `add_module_entry(entry)` legt das Katalog-Dict als Item-
  Metadaten ab; Doppelklick/Enter emittiert `module_activated(entry)`
  (zuweisbarer Pfad ohne Maus); `_get_drag_data()` liefert das Katalog-Dict
  (`null` auf leerem Flaeche) mit einem Namens-Label als Drag-Preview.
- **`godot/scripts/fitting_slot.gd` (neu):** `Button` als Drop-Ziel —
  `category` ("high"/"mid"/"low") + `slot_index`, `entry = {}` = frei;
  `_can_drop_data()` akzeptiert nur Katalog-Dicts, deren `slot_type` zur
  Slot-Kategorie passt; Signale `slot_dropped` / `slot_cleared`;
  Rechtsklick auf einen belegten Slot raeumt ihn (kein separater Loeschen-
  Button noetig).
- **`godot/scripts/fitting_window.gd` (neu):** das komplette Fitting-
  Fenster, im Code gebaut (`_build_ui()`): dunkler backdrop + zentriertes
  840×560-Panel, Modul-Katalog links (`FittingModuleList`), scrollbare
  Slot-Reihen rechts (`_rebuild_slots()` aus `get_ship_slot_counts()`),
  Live-Summen (Modulzahl, Powergrid, CPU, Masse — nur Anzeige) + Status-
  Label, Buttons Reset/Apply/Close. Oeffentliche API: `setup(network)`,
  `open_window(template_id)`, `close_window()`, `assign_module_by_id(id)`,
  `apply_fitting()`, `show_fitting_result(success, message)`. `Apply`
  baut drei `PackedStringArrays` und ruft `send_fitting`; das Ergebnis
  kommt asynchron per `fitting_result_received`-Signal. By design
  zustandslos (der Server ist die Autoritaet).

- **`godot/scenes/main.tscn`:** neues `Hud/StatusPanel` (VBoxContainer) mit
  `ShieldLabel/ShieldBar/ArmorLabel/ArmorBar/HullLabel/HullBar`
  (`ProgressBar`, `max_value=1.0`, `show_percentage=false`); neues
  `Hud/FittingWindow` (Vollflaichen-Control, `mouse_filter=0`, anfaenglich
  `visible=false`, Skript `fitting_window.gd`); InfoLabel verbreitert
  (240→330) mit v0.4.2-Text; `load_steps` 6→7.
- **`godot/scenes/main.gd` (≈600 Zeilen):** Steuerung erweitert — `T`
  sperrt das naechste Ziel (Schiff oder Asteroid aus dem letzten Snapshot),
  `Y` wechselt zum naechsten *anderen* Ziel, `G` feuert eine Salve, `B`
  toggelt Bergbau (Asteroid-Lock noetig; Stop idempotent), `N` toggelt das
  Fitting-Fenster, `ESC` schliesst es, `ENTER` toggelt die Verbindung (im
  Fenster: zu). `_update_hud()` ergänzt die Ziel-Lock-Zeile (mit Distanz)
  und eine 4-Sekunden-Kampf-Statuszeile; `_update_status_bars()` bildet die
  HP-Kaskade des gefolgten Schiffs auf die drei Balken ab. Die beiden
  Ergebnis-Signale laufen ueber `_on_fitting_result` / `_on_combat_result`
  (Konsole + Status-Label; bei Kampf-Fehler wird das lokale Bergbau-Flag
  konservativ geloescht — `CombatResult` traegt keinen Befehlstyp). Solange
  das Fitting-Fenster offen ist, wird kein Flug-Input gesendet. Neuer
  Opt-in-Smoke-Test (`RAGESPACE_UI_SMOKE=1`): die Kette Fitting → Kampf →
  Abschluss beendet das Spiel selbst per `get_tree().quit()` (die Timer-
  Kette haengt damit nicht an `--quit-after`; Headless-Framerate ist von
  der Echtzeit entkoppelt).

### Tests

- **Rust (`cargo test --workspace`, nachgefahren unveraendert):** 84
  passed / 0 failed; Delta zu v0.4.1 (82) = die zwei neuen `build_fitting`-
  Unit-Tests der Client-Lib (leere Listen → leeres Fitting; Modul-IDs →
  Slot-Zuordnung, `""` → `None`).
- **Godot-Headless-Smoke (`RAGESPACE_UI_SMOKE=1`, `--quit-after 20000`):**
  `laser_01 zugewiesen=true, mining_laser_01 zugewiesen=true` →
  `FittingResult ok=true ()` → `Ziel-Lock angefordert: entity_id=1000001`
  → `CombatResult ok=true ()` → `CombatResult ok=false (Waffen treffen nur
  Schiffe — Asteroiden werden mit StartMining abgebaut)` (das gesperrte
  Ziel war ein Asteroid — der erwartete Ablehnungs-Pfad beweist den
  Fehler-Zweig) → `[UI-SMOKE] Abgeschlossen`, `SMOKE_EXIT=0`, keine
  `SCRIPT ERROR`-/`ERROR:`-Zeilen im Log.
- **Normaler Headless-Lauf (`--quit-after 300`):** Verbindung im 1.
  Versuch, `frigate_01` gespawnt, `Snapshot #30`, `NORMAL_EXIT=0`, keine
  Skript-Fehler.
- **Import:** `godot --headless --import` erzeugt fuer alle Skripte
  `.uid`-Dateien (Godot-4.8-Verhalten; die sieben neuen `.uid`-Dateien sind
  untracked — bewusst so belassen, nicht in der `.gitignore`). Die dabei
  gefundenen zwei Parse-Fehler (`Cannot infer the type of "ok_laser"`)
  wurden durch explizite `bool`-Typen behoben.

### Design-Entscheidungen

- **Das Fitting-Fenster ist zustandslos:** der Snapshot spiegelt das
  serverseitige Fitting nicht; das Fenster startet immer aus den Slot-
  Anzahlen des Schiffs + leerem Fitting, und der Server validiert bei
  `Apply` strikt (wie in v0.4.0). Abgelehnte Fittings lassen den
  Serverzustand unveraendert — das Fenster zeigt den Fehler ueber
  `show_fitting_result` und behaelt den lokalen Entwurf bei.
- **Drag-and-drop = Godot nativ** (`_get_drag_data`/`_can_drop_data`/
  `_drop_data`) plus Doppelklick/Enter als pfad ohne Maus — Letzterer
  macht die Zuordnung ausserdem headless testbar.
- **Summen nur zur Anzeige:** Powergrid-/CPU-/Massen-Ueberlast wird
  angezeigt, aber nicht lokal blockiert — die Validierung passiert
  ausschliesslich serverseitig (eine Quelle der Wahrheit, keine
  duplizierten Regeln im Client).
- **Alle Skripte ohne `class_name`** (Repo-Konvention seit v0.3.x →
  Headless-Laeufe ohne rebuild des globalen Klassen-Caches).

### Bewusste Limits / Offene Punkte

- Asteroiden/Wracks werden in Godot noch nicht 3D-gerendert (der Snapshot
  traegt beide; das HUD zeigt nur Ziel-Lock + Anzahlen) — visueller
  Follow-up.
- Keine visuellen Treffer-Tracer (Hitscan; in v0.4.1 bereits notiert).
- `CombatResult` traegt keinen Befehlstyp → der Client kann nicht exakt
  unterscheiden, welcher Befehl fehlschlug (Bergbau-Flag wird konservativ
  geloescht).
- Das aktuelle Fitting wird nicht server→client gespiegelt (nach einem
  Reconnect zeigt das Fenster ein leeres Fitting bis zum naechsten Apply).
- Kein Modul-Quantitaets-/Inventar-Konzept (Katalog = alle Module,
  unbegrenzt verfuegbar; Inventar folgt mit Prompt 5.2).

### Nächster Schritt

- Roadmap Prompt 5.1 (`v0.5.0`): Sektoren & Area of Interest (AOI) —
  Server-Welt in Sektoren aufteilen (AOI-Filterung) und Sprungtore
  implementieren.

## v0.4.1 — 22.12.2026 (Roadmap Prompt 4.2: „Waffen, Mining & Schaden")

**Status: ✅ Abgeschlossen** — `cargo test --workspace`: EXIT 0, **82 passed,
0 failed** (client lib 4, `handshake_binary` 1, server lib 15, server bin 1,
`admin_api` 1, `combat_and_destruction` 2, `fitting_authority` 2, `ping_pong` 1,
`world_snapshot` 1, shared 54). Der neue End-to-End-Integrationstest
`combat_and_destruction.rs` prüft den kompletten serverautoritativen Weg
`LockTarget` / `FireWeapons` / `StartMining` / `StopMining` → `CombatResult`
über echtes UDP, inklusive HP-Kaskade, Zerstörung und Bergbau: Schiff A
zerstört Schiff B → Wrack spawnt mit Modul-Beute — für beide Clients
sichtbar. `cargo build` / `cargo test` / `cargo clippy
--workspace --all-targets` laufen **warnungsfrei** (EXIT 0). `cargo fmt --all`
wurde bewusst **nicht** angewendet (gleiche Begründung wie v0.4.0 — das Repo
wurde nie durchgerustfmt).

### Was in diesem Schritt umgesetzt wurde

- **Neues `combat`-Modul in `ragespace_shared`:** `ShipCombatState
  { shield_hp, armor_hp, hull_hp }` mit `from_template` (Vorlagen-Maxima =
  volle HP) und `is_destroyed` (Rumpf ≤ 0); `apply_damage(state, amount) ->
  DamageOutcome` — die einzige Damage-Autorität: feste Kaskade **Schild →
  Panzerung → Rumpf**, Überkill „rieselt" durch alle drei Schichten, aber
  keine Schicht wird negativ (Clamping auf ≥ 0); `amount <= 0` (inkl. `NaN`)
  ist ein No-op (Schutz gegen manipulierte Client-Werte). Rein und
  deterministisch — gleiches Muster wie `physics`/`fitting`.
- **Vorlagen (`templates.rs`):** `ShipTemplate` erhält die Pflichtfelder
  `max_shield_hp`, `max_armor_hp`, `max_hull_hp` (Fail-fast beim Laden);
  `ModuleTemplate` erhält `module_kind` (`Weapon` / `Mining` / `Utility`;
  RON-Default `Utility` = Rückwärtskompatibilität), `damage`, `range_m`,
  `capacitor_cost_gj` sowie die Helfer `is_weapon()` / `is_mining()`.
- **Wire-Protokoll (`messages.rs`):** `ClientMessage::LockTarget { target }`
  als Varianten-Index 3 angehängt, `FireWeapons` (4), `StartMining` (5),
  `StopMining` (6); `ServerMessage::CombatResult { ok, error }` als Index 3.
  `WorldSnapshot` behält seinen Varianten-Index 1, die Payload trägt jetzt
  `ships` (je mit HP-Kaskade), `asteroids` und `wrecks`
  (`AsteroidSnapshot`, `WreckSnapshot { entity_id, position, contents }` —
  alle Listen nach `EntityId` sortiert). **`PROTOCOL_ID` bleibt 1** —
  Begründung: alle Änderungen sind append-only an den Enums (bestehende
  Indizes 0–2 unverändert); die `WorldSnapshot`-Payload-Erweiterung ist eine
  Strukturerweiterung, und Client wie Server werden im Monorepo gemeinsam
  gebaut (keine alten externeren Binaries); der Handshake selbst ist
  unverändert. Der Protokoll-Test bleibt der Change-Detector.
- **Server — neues `src/combat.rs` (~1400 Zeilen inkl. 11 Unit-Tests):
  serverautoritative `CombatWorld`** mit Kampfstand pro Schiff (HP-Kaskade,
  Ziel-Lock, Bergbau-Flag, Fitting, Capacitor), deterministischem Start-
  Asteroidenfeld (6 Asteroiden im Ring à 500 m Radius, 60 HP) und
  Wracks/Loot-Containern (server-generierte IDs aufsteigend ab
  `SERVER_ENTITY_ID_BASE`). `fire_weapons` mit dokumentierter Prüfreihen-
  folge: Schiff → Lock → Ziel-Kategorie (Waffen treffen nur Schiffe, sonst
  `TargetNotShip`) → montierte Waffen (`NoWeapons`) → Reichweite (nur
  Module mit `distance <= range_m` feuern, sonst `OutOfRange`) → Capacitor
  (einmalige Abbuchung pro Aktivierung, sonst `CapacitorEmpty`); der
  GesamtSchaden geht durch `apply_damage`. Rumpf ≤ 0: das Schiff verschwindet,
  ein Wrack spawnt an der Zerstörungsposition mit den IDs aller montierten
  Module als Beute. `tick` übernimmt Capacitor-Aufladung (1 GJ/s),
  Bergbau-Schaden (Summe der `damage`-Werte der Mining-Module pro Sekunde)
  und Asteroiden-Erschöpfung (→ `"ore"`-Container, automatischer Bergbau-
  Stopp). `StopMining` ist idempotent.
- **Server — `net.rs`-Wiring:** neue `CombatWorld` in der Run-Schleife; die
  vier neuen Client-Messages werden über **ReliableOrdered** abgearbeitet
  (zustandsbehaftete Befehle antworten mit `CombatResult`, gleiches Muster
  wie `UpdateFitting`); `broadcast_world_snapshot` codiert Asteroiden/
  Wracks/HP-Kaskade einmal pro Tick (30 Hz, Unreliable); zerstörte Schiffe
  werden über `take_destroyed_ships` aus Physik-/Vorlagen-Zustand entfernt;
  `ensure_ship` registriert jeden connectenden Clients mit vollen HP aus
  `initial_ship` (idempotent). Dazu zieht `glam` aus den
  Dev-Dependencies in die reguläre Abhängigkeit (`Cargo.toml`) — Vec3 für
  Asteroiden-/Wrack-Positionen wird jetzt im Main-Code gebraucht, nicht
  mehr nur in Tests.
- **Client:** `respond()` liefert für die vier Kampfbefehle weiterhin `None`
  (strikt serverautoritär, per neuem Unit-Test abgesichert); neu
  `NetClient::send_lock_target`, `send_fire_weapons`, `send_start_mining`,
  `send_stop_mining` (alle ReliableOrdered) und `recv_combat_result`
  (symmetrisch zu `recv_fitting_result`). Die Godot-Brücke exponiert
  `lock_target(target)`, `fire_weapons()`, `start_mining()`, `stop_mining()`
  (je `bool` = „in Queue gelegt"; Ergebnisse kommen asynchron per
  `CombatResult`).
- **Assets:** `frigate_01.ron` erhält die drei neuen HP-Felder (400/600/800);
  `laser_01.ron` wird `module_kind: Weapon` (25 Schaden, 3 000 m, 1 GJ pro
  Aktivierung); neu `mining_laser_01.ron` (Mid, `Mining`, 10 Schaden/s,
  1 500 m, 0,5 GJ, 1 500 kg, 1,5 MW, 0,3 TF).

### Tests

- **`ragespace_shared` (54 total, zuvor 42):** `combat`-Modul-Tests
  (Kaskade, Überkill-Rieseln, No-op, `from_template`, exakt genug Schaden
  zerstört genau dann), Wire-Format-Tests (`LockTarget` Index 3,
  `CombatResult` Index 3, Bergbau-Varianten 4–6, `AsteroidSnapshot`/
  `WreckSnapshot`-Roundtrip, erweitertes `WorldSnapshot` Index 1) und RON-
  Parsing der neuen Vorlagen-Felder (`module_kind`-Default, damage/range).
- **Server-Unit-Tests (`src/combat.rs`, 11):** Schadens-Kaskade, Lock-
  Validierung (Existenz, Selbst-Lock), Zerstörung feuert genau einmal mit
  Wrack + Modul-Beute, Bergbau inkl. Erz-Container, Capacitor-Aufladung,
  `StopMining`-Idempotenz, Fehlerpfade (`NoLock`, `UnknownTarget`,
  `TargetNotShip`, `OutOfRange`, `CapacitorEmpty`), deterministisches
  Asteroidenfeld, sortierte Snapshots mit HP-Kaskade.
- **Neuer Integrationstest `tests/combat_and_destruction.rs` (2 Tests, echtes
  UDP, ephemerer Port, synthetische 10/10/10-HP-Vorlage „Kobold"):**
  (1) `zerstoerungskette_ueber_den_wire` — Ablehnung von `NoLock` /
  `UnknownTarget` / `SelfLock` mit lesbaren Meldungen, Salve 1 (25 Schaden →
  Schild 0 / Panzerung 0 / Rumpf 5.0) und Salve 2 (Zerstörung): Schiff
  verschwindet für beide Clients aus dem Snapshot, Wrack am Null-Origin mit
  `laser_01` als Beute; (2) `bergbau_laser_baut_asteroiden_ab_und_stoppt_sauber`
  — Asteroiden-Lock, `TargetNotShip`-Ablehnung für Waffen, sichtbarer
  HP-Verfall durch Bergbau (≤ 50 von 60 nach ~1 s), idempotentes `StopMining`
  (2× `ok: true`), stabile HP über zwei aufeinanderfolgende Snapshots.
- **Angepasst:** `world_snapshot.rs` destrukturiert das erweiterte
  `WorldSnapshot` mit `..` (kein Verhaltenswechsel); der Client-Lib-Test
  `kampfbefehle_liefern_keine_direkte_antwort` prüft, dass Kampfbefehle keine
  direkte Antwort erzeugen.

### Design-Entscheidungen

- **Synthetische Test-HP (10/10/10) statt Fregatten-Werten (400/600/800):**
  Salven mit 25 Schaden bräuchten Dutzende Hits gegen 1800 HP — bei 1 GJ pro
  Salve und 1 GJ/s Nachladen ~3 s Echtzeit pro Salve, also Minuten Testlauf.
  Die Fregatten-Werte werden per Unit-Test abgedeckt; hier zählt
  der Wire-Pfad. Gleiches Muster wie die synthetische `powergrid_eng`-
  Vorlage in `fitting_authority.rs`.
- **Waffen treffen nur Schiffe, Bergbau-Laser nur Asteroiden** — die
  Ziel-Kategorie-Prüfung passiert bei `fire_weapons`/`start_mining` (nicht
  beim Lock): der Lock selbst ist kategorieunabhängig, daher kann derselbe
  Lock für beides genutzt werden (Zielwechsel ohne Re-Lock).
- **Wrack-Beute = IDs der montierten Module** (Platzhalter bis Prompt 5.2
  Inventar/Einsammeln); erschöpfte Asteroiden droppen `"ore"`.
- **Keine Projektil-Laufzeit:** Treffer sind sofort (Hitscan); visuelle
  Tracer können mit Prompt 4.3 nachziehen, ohne das Protokoll zu ändern.

### Bewusste Limits / Offene Punkte

- Kein Treffer-Zufall, keine Widerstände oder Schadenstypen — die Kaskade ist
  deterministisch und reproduzierbar.
- Kein Feuerkreis-Limit für Waffen außer dem Capacitor (kein Cooldown/
  Group-Fire); Bergbau läuft kontinuierlich, solange das Flag gesetzt ist.
- Asteroiden erschöpfen permanent (kein Respawn); Wrack-Einsammeln/Inventar
  folgt mit Prompt 5.2.
- Die Godot-Brücke hat noch kein `CombatResult`-Signal — die HP-/Lock-HUD-
  Anzeige folgt mit Prompt 4.3 (v0.4.2).

### Nächster Schritt

- Roadmap Prompt 4.3 (`v0.4.2`): Godot HUD & Fitting-Fenster — Ziel-
  Erfassungs-Anzeige, Schild-/Energie-Anzeige und Drag-and-drop Fitting-
  Menü.

## v0.4.0 — 22.12.2026 (Roadmap Prompt 4.1: „Fitting-Logik")

**Status: ✅ Abgeschlossen** — `cargo test --workspace`: EXIT 0, **56 passed,
0 failed** (client lib 3, `handshake_binary` 1, server lib 4, server bin 1,
`admin_api` 1, `fitting_authority` 2, `ping_pong` 1, `world_snapshot` 1,
shared 42). Der neue End-to-End-Integrationstest `fitting_authority.rs`
prüft den kompletten Wire-Weg `UpdateFitting` → `FittingResult` über echtes
UDP. `cargo build`/`cargo test`/`cargo clippy --workspace --all-targets`
laufen **warnungsfrei** (EXIT 0; die sechs vorbestehenden Clippy-Warnungen
aus v0.2.x sind als Begleit-Fix beseitigt — siehe unten). `cargo fmt --all`
wurde bewusst **nicht** angewendet: das Repo wurde nie durchgerustfmt
(rustfmt war bis heute nicht im Toolchain installiert und wurde erst für
den Closeout nachinstalliert) — ein kompletter Fmt-Lauf würde ~14 Dateien
jenseits des Prompt-Umfangs umstrukturieren; der Code folgt dem etablierten
manuellen Stil.

### Was in diesem Schritt umgesetzt wurde

- **Neues `fitting`-Modul in `ragespace_shared`:**
  - `ShipFitting { high, mid, low: Vec<Option<String>> }` (`Default`,
    `PartialEq`) — Fitting-Zustand pro Slot-Kategorie; `None` = Slot frei.
  - `FittingError` (6 Varianten: `UnknownModule`, `SlotOutOfBounds`,
    `InvalidSlotType`, `InsufficientPowerGrid`, `InsufficientCpu`,
    `InsufficientCapacitor`) mit menschenlesbarem deutschem `Display`
    (z. B. „Unbekanntes Modul 'X' in High-Slot #0 — nicht im Katalog
    gefunden"); das Wire-Format trägt die Meldung bewusst nur als `String`.
  - `EffectiveShipStats` (12 Felder: `ship_id`, `mass_kg`, je Ressource
    used/max für Powergrid/CPU/Capacitor, Slot-Belegung pro Kategorie +
    `total_modules`).
  - `validate_fitting(template, fitting, catalog) -> Result<EffectiveShipStats,
    FittingError>` — reine, deterministische Funktion: strukturelle Prüfung
    pro Kategorie in fester Reihenfolge **High, Mid, Low** (Listenlänge →
    unbekannte ID → Slot-Typ), danach Ressourcen-Limits in fester Reihenfolge
    **Powergrid, CPU, Capacitor** (exakte Übereinstimmung gilt als passt).
    `mass_kg` = Leermasse + Summe der Modulmassen (fehlende `mass_kg` in der
    RON zählt als 0 kg — rückwärtskompatibel). Ein leeres Fitting ist gültig.
- **Wire-Protokoll (`messages.rs`):** `ClientMessage::UpdateFitting { fitting }`
  als Varianten-Index 2 angehängt, `ServerMessage::FittingResult { ok, error:
  Option<String>, stats: Option<EffectiveShipStats> }` ebenfalls als Index 2.
  **`PROTOCOL_ID` bleibt 1** — es wurden ausschließlich Varianten angehängt,
  die bestehenden Indizes sind unverändert → bincode-kompatibel zu v0.3.x.
- **Server (`net.rs`, `main.rs`):** `ServerRunConfig` erhält das Feld
  `catalog: GameCatalog` (in `load_config` geklont); pro Client ein
  `ship_templates: HashMap<u64, ShipTemplate>` (Kopie von `initial_ship` bei
  Connect eingesetzt, bei Disconnect entfernt). Der `UpdateFitting`-Zweig
  ruft `validate_fitting(base_ship, &fitting, catalog)` auf: bei Erfolg wird
  die `mass_kg` des client-eigenen Templates auf `stats.mass_kg` gesetzt —
  die **Effective-Masse wirkt ab dem nächsten Physik-Tick**; bei Misserfolg
  bleibt das letzte gültige Fitting aktiv. Die Antwort geht immer über den
  **ReliableOrdered**-Channel (Fitting-Änderungen sind zustandsbehaftet und
  dürfen nicht verloren gehen — anders als `FlightInput` auf Unreliable).
  Das Modul-Logging in `main.rs` nennt jetzt auch `mass_kg`
  (`tracing::Value` hat keine `f32`-Implementierung → `f64::from`).
- **Client (`lib.rs`, `net.rs`):** `respond()` liefert für `UpdateFitting`
  `None` (strikt serverautoritär, asynchrone Antwort); neu
  `NetClient::send_update_fitting(&ShipFitting)` (ReliableOrdered) und
  `recv_fitting_result()` (symmetrisch zu `recv_world_snapshot`: holt den
  ersten `FittingResult` aus der internen `rx_queue`, fremde Nachrichten
  bleiben liegen).
- **Assets:** `laser_01.ron` erhält `mass_kg: 2500.0` (3× Laser = 127 500 kg
  Effective-Masse auf der `frigate_01`; a = F/m: 5,00 → 4,71 m/s² bei
  600 kN Schub).

### Tests

- **`ragespace_shared` (42 gesamt, zuvor 23):** Tests für das `fitting`-Modul
  (gültiges Fitting mit exakten Stats, alle Fehlervarianten samt `Display`-
  Texten, Prüfreihenfolge, leeres Fitting) plus Wire-Roundtrip-Tests für
  `UpdateFitting`/`FittingResult` in `messages`/`codec`.
- **Server-Unit-Test:** `effektive_masse_verraechert_die_beschleunigung` —
  Basis- vs. +3×2500 kg über 90 Ticks: das schwere Schiff fliegt messbar
  kürzer.
- **Neuer Integrationstest `tests/fitting_authority.rs` (2 Tests, echtes
  UDP, ephemerer Port):** (1) 3× `laser_01` angenommen mit exakten Stats
  (127 500 kg, 6/20 MW, 1,5/5 TF, 3/40 GJ), unbekannte Modul-ID abgelehnt
  (Meldung nennt die ID), leeres Fitting stellt die Leermasse 120 000 kg
  wieder her; (2) Powergrid-Überlast (synthetisches 3-MW-Template gegen
  6 MW Laser) wird serverseitig abgelehnt.
- **Angepasst:** `ping_pong`, `world_snapshot` und `admin_api` erhalten das
  neue `catalog`-Feld (echter `assets_data`-Katalog, CWD-unabhängig über
  `CARGO_MANIFEST_DIR`).

### Design-Entscheidungen

- Das Fitting wird gegen die **Basis**-Schiffsvorlage (`cfg.initial_ship`,
  unveränderlich) validiert: die Effective-Masse wird nie „promotet" —
  jede Fitting-Änderung rechnet immer neu aus Leermasse + aktueller Modulliste.
- **Abgelehnte Fittings lassen den bisherigen Zustand unverändert** (kein
  teilweises Anwenden).
- Die Godot-Brücke exponiert weiterhin nur `connected`/`disconnected`/
  `world_snapshot_received` — ein `FittingResult`-Signal und das Fitting-UI
  folgen mit **Prompt 4.3 (v0.4.2)**.

### Bewusste Limits / Offene Punkte

- Kein Capacitor-Verbrauch im Kampf: der Capacitor wird beim Fitting nur als
  Budget geprüft (Aktivierungs-Logik folgt mit den Waffen in Prompt 4.2).
- `FittingResult` trägt bei jeder Antwort komplette Stats mit (kein Diff) —
  für die Fitting-Frequenz ausreichend.
- Keine Modul-Aktivierungszustände (nur montiert/frei).

### Begleit-Änderungen (Repo-Polish im selben Zug)

- **Sechs vorbestehende Clippy-Warnungen beseitigt** (alle aus v0.2.x, keine
  aus Prompt 4.1): `doc_lazy_continuation` in `ragespace_shared/src/lib.rs`
  (Trennerzeile `//` → `//!`, damit die Schlussnotiz ein eigener Absatz
  bleibt) und `ragespace_server/src/net.rs` (Einzug der `4b./4c.`-Zeilen
  als Kontinuation von Listeneintrag 4), sowie `new_without_default` in
  `physics.rs` (`impl Default for ShipPhysicsState`, delegiert an `new()`).
  Rein kosmetisch bzw. additive API — keine Verhaltensänderung.

### Nächster Schritt

- Roadmap Prompt 4.2 (`v0.4.1`): Waffen, Mining & Schaden — Zielerfassung
  (`LockTarget`), Laser/Projektile, Schild-/Panzerungs-/Struktur-Schaden und
  Zerstörung inkl. Loot-Container-Spawn.

## v0.3.2 — 22.12.2026 (Roadmap Schritt 3.3: „3D-Visualisierung & Interpolation")

**Status: ✅ Abgeschlossen** — `cargo build --workspace`: EXIT 0. `cargo test --workspace`: EXIT 0, **33 passed, 0 failed** (client lib 2, `handshake_binary` 1, server lib 3, server bin 1, `admin_api` 1, `ping_pong` 1, `world_snapshot` 1, shared 23). Zwei Headless-Smoke-Tests (Godot ↔ auto-gestarteter Dedikations-Server): **bestanden** — Handshake im 1. Verbindungsversuch, Schiff-Spawn, temporaerer Auto-Flug (3 s Vollschub) fuhr das Schiff von `(0,0,0)` auf `(0,0,-17.1)`; nach Entfernung des Auto-Flugs: Schiff steht stationary, in beiden Laeufen `GODOT_EXIT=0`, keine Waisen-Prozesse, keine Skript-Fehler.

### Was in diesem Schritt umgesetzt wurde

- **`godot/scenes/ship.tscn` (neu)** — Platzhalter-Schiff als Box-Komposit: Root `Node3D` + `scripts/ship.gd`; Kinder Hull/Nose/Wing/Cockpit/EngineLeft/EngineRight (5 `BoxMesh`-Subressourcen) und 3 `StandardMaterial3D` (metallischer Rumpf `metallic=0.7`, emittierendes blaues Cockpit, emittierende orange Antriebs-Gloehe).
- **`godot/scripts/ship.gd` (neu)** — weiche Darstellung des Server-Zustands zwischen den 30-Hz-Snapshots:
  - `set_target(entry)` übernimmt den Snapshot-Zustand (Position/Rotation/Velocity/`template_id`) und setzt das Dead-Reckoning-Alter zurueck.
  - **Dead Reckoning:** zwischen zwei Snapshots wird blind mit der gemeldeten Geschwindigkeit weitergerechnet, begrenzt auf `MAX_DEAD_RECKONING_S = 0.25` (kein Driften bei Pakverlust).
  - **Frame-ratenunabhaengige exponentielle Glaettung** (`w = 1 - exp(-rate·delta)`): Positionsrate 12/s, Rotation per **Slerp** mit 14/s.
  - `snap_to_target()` fuer den Spawn: kein Hineingleitern vom Ursprung.
- **`godot/scripts/starfield.gd` (neu)** — deterministischer Sternenhimmel: 1200 unshaded weisse Wuerfel (Kantenlaenge 4–14 m), gleichmaessig auf einer Kugelschale (Radius 3000–7000 m, Archimedes-Verteilung), fester Seed `20261222`; welt-statisch → echtes Parallax-/Rotationsgefuehl beim Fliegen. Mesh + Material werden im Code erzeugt (`MultiMesh.TRANSFORM_3D`, Material via `material_override`).
- **`godot/scripts/space_environment.gd` (neu)** — `Environment` im Code: fast schwarzer Hintergrund (`BG_COLOR`), dunkelblaues Ambient-Licht (`AMBIENT_SOURCE_COLOR`, Energie 0.35) als Fuelllicht, dezentes **Glow** (Intensitaet 0.7), damit Antriebs-/Cockpit-Emissionen weich aufleuchten.
- **`godot/scenes/main.tscn` (ausgebaut):** neue Kinder `SpaceEnvironment`, `Starfield`, `Sun` (`DirectionalLight3D`, Energie 1.3, Schatten an), `Camera` (`Camera3D`, far=20000, `current`), `Ships` (Container), `Hud`/`InfoLabel` (`Label` mit `LabelSettings`: Groesse 15, Outline 3).
- **`godot/scenes/main.gd` (ausgebaut):**
  - **Spawn/Despawn:** pro `entity_id` aus `world_snapshot_received` wird `ship.tscn` instanziiert (mit Spawn-Log); nicht mehr im Snapshot enthaltene Schiffe werden entfernt; `_clear_ships()` beim Abbruch.
  - **Eigenes Schiff:** `own_entity_id = network.get_client_id()` (renet-Client-ID == serverseitige `entity_id`); die Kamera folgt dem eigenen Schiff, sonst dem ersten im Snapshot.
  - **Verfolgekamera:** Versatz `(0, 3.5, 12)` im Schiffsraum (hinter/ueber dem Bug), mit der Schiffsausrichtung ausgerichtet (rollt bei 6-DOF-Manoevern mit); exponentielle Glaettung 6/s (Position) und 5/s (Rotation), frame-ratenunabhaengig.
  - **6-DOF-Tasten-Input → Server:** pro Frame `send_flight_input(thrust, rotation)`. Der Server fhrt einen Last-Value-Wins-Slot pro Client und wendet ihn genau einmal pro Tick an → Frame-Weise-Senden ist korrekt und deckt Tastentaps zwischen zwei Ticks lueckenlos ab.
  - **HUD:** Verbindungsstatus + eigene `entity_id`, Schiffsanzahl, gefolgtes Schiff (Vorlage, Tempo, Position) und Tastenuebersicht; Snapshot-Log von 30 Hz auf 1 Hz gedrosselt.
- **ASCII-Normalisierung:** `starfield.gd`/`space_environment.gd` sind wieder pure ASCII (enthielten zuvor ein CJK-Token und Tippfehler); Scan ueber alle `.gd`/`.tscn`-Dateien: **clean**. Alle Skripte bewusst **ohne `class_name`** (Global-Class-Cache bleibt unveraendert → Headless-Laeufe ohne Re-Import, wie in v0.3.1).

### Steuerung — Erster Probeflug

| Taste | Aktion | Input |
| --- | --- | --- |
| W / S | Schub vorwaerts/rueckwaerts | `thrust.z` −1/+1 |
| A / D | Seitenschub backbord/steuerbord | `thrust.x` −1/+1 |
| R / F | Auf-/Abwaerts | `thrust.y` +1/−1 |
| ↑ / ↓ | Nick (Nase hoch/runter) | `rotation.x` +1/−1 |
| ← / → | Gier (Nase backbord/steuerbord) | `rotation.y` +1/−1 |
| Q / E | Roll backbord/steuerbord | `rotation.z` +1/−1 |
| ENTER | Verbindung toggeln | — |

**Test-Anleitung:** `cargo build -p ragespace_server` (Server-Binary muss in `target/debug/` liegen) → Projekt `godot/` in Godot 4.8 oeffnen → **F5**. Der Client startet den Server automatisch (`ServerLauncher`), verbindet sich und spawnnt die `frigate_01`-Platzhalter-Fregatte; HUD zeigt Verbindung, `entity_id`, Tempo und Position. Headless-Variante: `godot --headless --path godot` (**ohne `--fixed-fps`**, gem. Befund aus v0.3.1); Beenden via `--quit-after N` oder Fenster-Schluss — `_exit_tree()` trennt die Verbindung und beendet den Server sauber.

### Verifikation (Headless-Smoke-Tests, 22.12.2026)

- **Lauf 1 (mit temporaerem Auto-Flug):** `godot --headless --path godot --quit-after 2400`. Log-Reihenfolge: `ServerLauncher: Server gestartet (PID …)` → Server-Logs (`Spieldaten-Katalog geladen`, `RageSpace-Server lauscht auf UDP bind=127.0.0.1:5000 tick_hz=30`) → `Verbindungsversuch 1/15` → `Client verbunden client_id=… ship=frigate_01` → `RageSpace: Schiff entity_id=… (frigate_01) gespawnt.` → `RageSpace: verbunden mit dem Server (eigene entity_id=…).` → Snapshot-Logs `#30 @ (0.0, 0.0, -1.6)` → `#60 @ -5.5` → `#90 @ -10.5` → `#120 @ -14.3` → `#150 @ -16.0` → `#180 @ -16.6` → `#240 @ -17.1` → `#480 @ (0.0, 0.0, -17.1)` (Ruhe) → `ServerLauncher: Beende Server (PID …)` → `GODOT_EXIT=0`; `pgrep -x ragespace_serve` → Exit-Code 1 (**keine Waisen**). Die 3-s-Vollschub-Kurve passt zur serverseitigen Physik (Spitzentempo ≈ 5 m/s am Schub-Ende, danach ≈ 6,6 m Coasting durch Traegheitsdaempfung).
- **Lauf 2 (nach Entfernen des Auto-Flugs):** `--quit-after 900`: Schiff-Spawn, alle Snapshots stationary bei `(0.0, 0.0, 0.0)` (kein Input), sauberer Shutdown, `GODOT_EXIT=0`, keine Waisen, **null** Skript-/Parse-Fehler.
- **Suite:** `cargo build --workspace` EXIT 0 (`.so` neuer als `godot_bridge.rs`, enthaelt `get_client_id`); `cargo test --workspace` EXIT 0, 33 passed / 0 failed.

### Godot-4.8-API-Befunde (per Probe-Skripte verifiziert, danach entfernt)

- `Environment`: Hintergrund via `BG_COLOR` (nicht das aelter dokumentierte `BG_MODE_COLOR`), Ambient via `AMBIENT_SOURCE_COLOR` + `AMBIENT_LIGHT_COLOR`/`AMBIENT_LIGHT_ENERGY`.
- `Node3D` hat kein `global_rotation_quaternion` — Lesen via `global_basis.get_rotation_quaternion()`, Setzen via `Transform3D(Basis(quat), origin)`.
- `MultiMeshInstance3D` hat kein `mesh`-Property — das Mesh gehoert in die `MultiMesh`-Ressource, das Material via `material_override`.
- `Label` hat kein `outline_size` — `LabelSettings`-Subressource verwenden.

### Bewusste Limits / Offene Punkte

- Platzhalter-Schiff ist ein Box-Komposit (kein echtes Modell/keine Animationen); die Glaettung ist exponentiell zum neuesten Snapshot + Dead Reckoning (kein Interpolations-Puffer zwischen den letzten zwei Snapshots — bei 30 Hz auf Loopback mit ≈ 33 ms Abstand ausreichend).
- Keine clientseitige Prediction: Input wird forwardgeleitet, das visuelle Feedback kommt per Snapshot (RTT ≈ 20 ms auf Loopback kaum spuerbar).
- Sternfeld statisch (keine Nebel/Skybox); Kamera-Far-Plane 20000 m.
- HUD ist ein reines `Label`; das echte HUD/Fitting-UI folgt mit Prompt 4.3 (v0.4.2).

### Nächster Schritt

- Roadmap Prompt 4.1 (`v0.4.0`): Fitting-Logik — High/Mid/Low-Slots, Energiehaushalt (Capacitor) und CPU/Powergrid-Limits mit strikter serverseitiger Validierung.

## v0.3.1 — 22.12.2026 (Roadmap Schritt 3.2: „Auto-Start für lokalen Server")

**Status: ✅ Abgeschlossen** — `cargo check --workspace --all-targets`: EXIT 0,
0 Errors, 0 Warnings. `cargo test --workspace`: EXIT 0, **33 passed,
0 failed** (client lib 2, `handshake_binary` 1, server lib 3 — inkl. des
neuen `belegter_admin_port_ist_nicht_fatal`, server bin 1 — inkl.
`admin_addr_prioritaet_cli_umgibt_env_und_default`, `admin_api` 1,
`ping_pong` 1, `world_snapshot` 1, shared 23). Runtime-Smoke-Test
(Godot headless ↔ automatisch gestarteter Dedikations-Server):
**bestanden** — Handshake im 1. Verbindungsversuch, 488 durchlaufende
30-Hz-World-Snapshots, sauberer Server-Cleanup, keine Waisen-Prozesse.

### Was in diesem Schritt umgesetzt wurde

- **`godot/scripts/server_launcher.gd` (neu)** — startet und beendet das
  kompilierte Server-Binary zusammen mit dem Godot-Client:
  - `start_server()` (idempotent): loest den Binary-Pfad ueber
    `ProjectSettings.globalize_path("res://../target/...")` auf
    (Kandidaten in Prioritaet: `debug` zuerst, `release` als Fallback;
    unter Windows mit `.exe`-Suffix) und startet ihn via
    `OS.create_process(path, [], open_console=false)`. Der Server erbt
    Godots Ausgabe — seine Logs erscheinen in derselben Konsole.
  - `stop_server()` (idempotent): `OS.kill(pid)`; aufgerufen aus
    `_notification(NOTIFICATION_WM_CLOSE_REQUEST)` und `_exit_tree()`.
  - `_process_alive(pid)`: unter Linux `DirAccess.open("/proc/<pid>")`
    (statisch); **nicht** `OS.is_process_running`, das auf Unix nach
    Ende eines Kindprozesses eine Engine-Fehlermeldung erzeugt statt
    `false` zu liefern.
  - Bewusst **kein `class_name`**: vermeidet Aktualisierungen des
    Global-Class-Caches, damit Headless-Laeufe ohne vorgaengigen
    Re-Import funktionieren.
  - Dokumentierte Cleanup-Grenze: ein **externes SIGKILL** auf Godot
    (z. B. `timeout` im Test) laesst keinen Shutdown-Hook laufen; der
    Server ueberlebt dann als Waise und haelt Port 5000 belegt (Abhilfe:
    `pkill -x ragespace_serve`).
- **`godot/scenes/main.gd` + `main.tscn`:** neuer `ServerLauncher`-
  Kindknoten; `_ready()` startet den Server, bevor die Verbindungs-
  Retry-Logik laeuft (erster Versuch nach 0,25 s — Bootzeit des eben
  gestarteten Servers —, danach 1-s-Intervall, max. 15 Versuche).
  `_exit_tree()` trennt zuerst die Netzwerkverbindung und beendet dann
  den Server (laeuft auch bei headless `--quit-after`, wo kein
  `WM_CLOSE_REQUEST` feuern kann).
- **Server-Robustheit (Admin-Port):** Die Bind-Adresse ist
  konfigurierbar ueber `--admin-addr <ADDR>` / Env `RAGESPACE_ADMIN_ADDR`
  / Default `127.0.0.1:8080` (Prioritaet CLI > Env > Default,
  unit-getestet via `pick_admin_addr`). Ein **belegter** Admin-Port ist
  nicht mehr fatal: der Server loggt eine Warnung und laeuft ohne
  Admin-Backend weiter (Test `belegter_admin_port_ist_nicht_fatal`).
  Hintergrund: auf der Entwicklungsmaschine belegt ein externer Dienst
  TCP 8080 (Befund ab v0.1.4) — ein auto-gestarteter Server darf daran
  nicht scheitern.
- **`StderrLogAdapter` fest integriert:** Die zwei `TEMPORAER`-Marker in
  `godot_bridge.rs` sind entschieden — der Adapter (leitet `log`-
  Aufzeichnungen ab Trace-Level an stderr) bleibt dauerhaft in `init()`
  installiert. **Korrektur der Begründung:** Entgegen der ursprünglichen
  Annahme lieferte renet/renet_netcode/renetcode unter Godot **keine
  einzigen** `log`-Meldungen (Kontrolle: eine eigene `TRACE`-Zeile des
  Adapters war in der Godot-Konsole sichtbar; `RUST_LOG=debug` blieb
  fuer renet wirkungslos). Vermutlich loggen sie ueber `tracing` statt
  `log`. Der Adapter bleibt als guenstige Diagnose-Safety-Net bestehen;
  sein Doc-Kommentar ist entsprechend berichtigt.

### Verifikation (Headless-Smoke-Test, 22.12.2026)

- **Kommando:** `godot --headless --path godot --quit-after 2400`
  — **ohne `--fixed-fps`** (siehe Befund unten).
- **Ablauf (EXIT 0):** `ServerLauncher: Server gestartet (PID …)` →
  Server-Logs (`Spieldaten-Katalog geladen`, `Admin-Web-Backend lauscht
  auf HTTP addr=127.0.0.1:8080`, `RageSpace-Server lauscht auf UDP
  bind=127.0.0.1:5000`) → `Verbindungsversuch 1/15` → Server:
  `Client verbunden client_id=… ship=frigate_01` → Client:
  `RageSpace: verbunden mit dem Server.` → **488** `Snapshot mit
  1 Schiff(en)`-Zeilen (≈ 16 s × 30 Hz) → `ServerLauncher: Beende
  Server (PID …)` → `pgrep -x ragespace_serve` findet keinen uebrigen
  Prozess (Exit-Code 1).
- **Suite:** `cargo test --workspace` → 33 passed, 0 failed;
  `cargo check --workspace --all-targets` warnungsfrei.

### Befund: `--fixed-fps` macht den Headless-Loop zum Busy-Loop

Unter `--fixed-fps 60` taktet Godot headless **ohne Echtzeit-Pacing**:
gemessen wurden 900 Frames in **219 ms** Wanduhrzeit (≈ 4100 fps). Da
seit v0.3.0a `NetworkNode::process()` mit Wanduhr-Delta arbeitet,
laufen Godots Interne Zeit (`SceneTreeTimer`, damit das Retry-Fenster
von `main.gd`) und die echte Zeit auseinander: das 15-Versuche-Fenster
(15 s interne Zeit) kollabiert in wenige Hundert Millisekunden — der
Server (Boot ≈ 0,3 s warm / ≈ 3 s kalt) ist in **echter** Zeit nicht
mehr erreichbar. Symptom: 15/15 Versuche fehlen, 0 Snapshots. **Ohne
`--fixed-fps`** taktet der Headless-Loop in Echtzeit (≈ 140 fps); dann
gelingt der Handshake im 1. Versuch. Der „Erfolg" unter `--fixed-fps`
in v0.3.0a war damit Zufall: renets eigener (echtzeitgetriebener)
Retry ueberlebte das kollabierte Retry-Fenster von `main.gd`, weil der
Lauf in echter Zeit lang genug lief. **Merkregel: Headless-Smoke-Tests
immer ohne `--fixed-fps` fahren.**

### Bewusste Limits / Offene Punkte

- Kein Server-Monitoring: Stirbt der Server waehrend des Laufs, merkt
  der Client das nur per `disconnected`-Signal (kein Neustart-Loop).
- Verwaiste Server nach externem SIGKILL werden nicht automatisch
  aufgeraeumt (Doku in `server_launcher.gd`); ein serverseitiger
  Parent-Prozess-Monitor waere die robuste Loesung.
- Die Retry-Timings in `main.gd` bleiben `SceneTreeTimer`-basiert
  (Interne Zeit). Eine Echtzeit-Variante haette Busy-Loops robuster
  gemacht, ist fuer den Echtzeit-Betrieb (Spielfenster und korrekte
  Headless-Tests) aber nicht noetig.

### Nächster Schritt

- Roadmap Prompt 3.3 (`v0.3.2`): 3D-Visualisierung & Interpolation —
  Sternenhimmel, Kamera, Platzhalter-Raumschiff und weiche
  Interpolation zwischen den 30-Hz-Ticks.

## v0.3.0a — 21.12.2026 (Patch: „Handshake unabhängig von der Framerate" — `NetworkNode::process` nutzt Wall-Clock-Delta)

**Status: ✅ Abgeschlossen** — `cargo build --workspace`: EXIT 0, 0 Errors,
0 Warnings. `cargo test --workspace --no-fail-fast`: EXIT 0, **33 passed,
0 failed** (inkl. des Integrationstests `handshake_gegen_echtes_server_binary`
gegen das echte Server-Binary → „Client verbunden"). Runtime-Smoke-Test
(`godot --headless --fixed-fps 60` gegen den Dedikations-Server): **bestanden**
(Handshake erfolgreich, durchlaufende 30-Hz-World-Snapshots; siehe unten).
`target/debug/libragespace_client.so` (cdylib) neu gebaut.

### Symptom

Der Godot-Client (`NetworkNode`) baute den renet-/renetcode-UDP-Handshake zum
Dedikations-Server (`127.0.0.1:5000`) **nicht zuverlässig** auf. Unter
`godot --headless --fixed-fps 60` (Busy-Loop, kein echtes Frame-Pacing) ließ
`main.gd` nach 15 Verbindungsversuchen `WARNING: Verbindung nach 15 Versuchen
fehlgeschlagen.` laufen — der Handshake kam nicht zustande.

### Ursache

`INode::process(delta)` gab Godots Frame-`delta` direkt an `NetClient::update()`
(Typ `Duration`) weiter. renet/renetcode zählen das übergebene `delta` in ihre
**interne Zeit** hoch (bereits in v0.1.2 unter „Pacing" dokumentiert). Taktet
der Frame-Loop nicht in Echtzeit (Headless-Busy-Loop, `--fixed-fps`,
Fast-Forward), ließ Godots `delta` renets interne Zeit **deutlich schneller
laufen als die Echtzeit**: renets Timeout- und Retry-Logik (Handshake-
Challenge/Response sowie `ConnectionRequest`-Wiederholungen) griff
**vorzeitig** zusammen, bevor die nötigen echten Round-Trips zum Server
abgeschlossen werden konnten.

### Fix

`godot_bridge.rs::process()` ignoriert Godots `delta` (der Parameter ist
bewusst als `_delta` geführt) und speist `NetClient::update()` stattdessen mit
der **tatsächlich vergangenen Wanduhr-Zeit**:

- `let now = Instant::now();`
- `let real_delta = now.duration_since(self.last_update);`
- `self.last_update = now;`
- dann `client.update(real_delta)` statt `client.update(delta)`.

Dafür gibt es das neue Feld `last_update: Instant`, das in `init()` gesetzt und
in `connect_to_server()` auf `Instant::now()` zurückgesetzt wird (der erste
`update` nach dem Connect sieht so ein kleines Delta). Damit zählt renets
interne Zeit wieder **echt** — der Handshake ist unabhängig vom Godot-Frametempo.

### Verifikation (Framerate-Unabhängigkeit empirisch belegt)

- **Lauf:** `godot --headless --fixed-fps 60` (Busy-Loop) gegen den
  Dedikations-Server.
- **Ergebnis:** `main.gd`'s 15-Versuche-Zähler meldet zwar noch
  `WARNING: Verbindung nach 15 Versuchen fehlgeschlagen.`, **danach** aber
  `RageSpace: verbunden mit dem Server.` und durchlaufende World-Snapshots
  (30 Hz). Der 15-Versuche-Code in `main.gd` ist damit **kosmetisch, nicht
  funktional**: renets eigener Handshake-Retry — jetzt echtzeitgetrieben —
  vollendet den Handshake, auch wenn `main.gd` schon aufgegeben hat.
- **Suite:** `cargo test --workspace --no-fail-fast` → **33 passed, 0 failed**
  (client lib 2, `handshake_binary` 1, server lib 3, server bin 1, admin_api 1,
  ping_pong 1, world_snapshot 1, shared 23). Build und Tests **warnungsfrei**;
  die `.so` wurde neu gebaut (mtime 23:40:27 → 23:54:01).

### Begleit-Änderungen (Repo-Polish im selben Zug)

- `crates/ragespace_client/tests/handshake_binary.rs`: veralteter Kommentar
  `pkill -x ragespace_server` durch den korrekten `pkill -x ragespace_serve`
  ersetzt — inkl. Hinweis, dass Linux `comm` auf 15 Zeichen begrenzt, daher
  `pkill`/`pgrep -x ragespace_server` **nie** matcht (ursprüngliche Ursache
  eines `Address already in use (os error 98)` auf :5000 durch eine verwaiste
  Server-Prozess).
- `godot/scripts/server_launcher.gd`: Cleanup-Grenze dokumentiert —
  `stop_server()` läuft nur bei normalem Beenden (Fenster schließen /
  `_exit_tree`); ein **externes SIGKILL** (z. B. `timeout godot …` in
  Headless-Tests) lässt keinen Shutdown-Hook laufen, der Server überlebt als
  Waise und hält Port 5000 belegt (Abhilfe: `pkill -x ragespace_serve`).
- `crates/ragespace_client/src/godot_bridge.rs`: zwei echte Umlaute in
  Kommentaren auf die Datei-Konvention (ASCII `ue/ae/oe`) normalisiert.

### Bewusste Limits / Offene Punkte

- `godot/scenes/main.gd` wurde **nicht** angefasst: Sein 15-Versuche-Retry
  (`CONNECT_MAX_ATTEMPTS = 15`) ist nachweislich unschädlich (kosmetische
  Warnung vor erfolgreichem Handshake). Ein Umbau auf eine Echtzeit-Zeitbasis
  wäre möglich, aber nicht nötig.
- `godot_bridge.rs` enthält weiter zwei `TEMPORAER`-Marker (`StderrLogAdapter`
  + sein `install_log_subscriber()`-Aufruf in `init`): bewusst drin, damit
  renet-/renetcode-Logs unter Godot sichtbar bleiben (renet meldet über die
  `log`-Facade; ohne Subscriber verpuffen diese Meldungen). **Vor dem nächsten
  Commit neu entscheiden:** entfernen oder fest integrieren.
- Verwaiste Server nach externem SIGKILL werden nicht automatisch aufgeräumt
  (siehe `server_launcher.gd`-Doku); ein serverseitiger Parent-Prozess-Monitor
  wäre die robuste Lösung (außerhalb des Client-Scopes).
- `v0.3.1` bleibt weiterhin für Roadmap-Schritt 3.2 (Server-Auto-Start)
  reserviert — dieser Patch ändert daran nichts.

### Nächster Schritt

- Roadmap Prompt 3.2 (`v0.3.1`): Auto-Start des lokalen Server-Binaries via
  `OS.create_process` (wie in v0.3.0 angekündigt); dabei auch die Entscheidung
  über die zwei `TEMPORAER`-Log-Adapter-Marker fallen.

## v0.3.0 — 21.12.2026 (Roadmap Schritt 3.1: „Godot GDExtension & NetworkNode")

**Status: ✅ Abgeschlossen** — `cargo check --workspace`: EXIT 0, 0 Errors,
0 Warnings. `cargo test --workspace`: EXIT 0, **30 passed, 0 failed**.
`target/debug/libragespace_client.so` (cdylib) gebaut. Runtime-Smoke-Test
(Godot-Client ↔ Dedikations-Server, End-to-End): **bestanden** (siehe unten).

### Was in diesem Schritt umgesetzt wurde

- **GDExtension-Brücke** — neues Modul `godot_bridge.rs` in `ragespace_client`
  (Dependency `godot = "0.5"` [gdext 0.5.6], Feature `api-4-7`):
  - `RageSpaceExtension` + `#[gdextension]` → Init-Symbol
    `gdext_rust_init` (gdext-0.5-Default, wenn kein `entry_symbol` gesetzt
    ist). **Falle:** Die `.gdextension` muss denselben Namen unter
    `entry_symbol` tragen — passt Godot nicht daran, laedt es die `.so`
    zwar, findet den Einstiegspunkt aber nicht (`NetworkNode` bleibt
    unregistriert; Symptom in GDScript: `Could not find type
    "NetworkNode"`).
  - **Godot-Klasse `NetworkNode`** (Basis: `Node`) kapselt einen lazy
    initialisierten `NetClient` (Server-Autorität unverändert: die Node leitet
    nur Input weiter und gibt Snapshots zurück, sie berechnet keine Spiellogik):
  - **Signale:**
    - `connected()` / `disconnected()` — genau einmal pro Transition
      (Zustandsverfolgung über `was_connected`),
    - `world_snapshot_received(snapshot: Dictionary)` — untypisierter
      `VarDictionary`/`VarArray`-Payload (keine Custom-Type-Registrierung in
      GDScript nötig).
  - **Methoden (`#[func]`):**
    - `connect_to_server()` — nicht-blockierender UDP-Verbindungsaufbau nach
      `127.0.0.1:5000` (Konstante `SERVER_ADDR`),
    - `disconnect_from_server()` — sauberer Disconnect + Freigabe des Clients,
    - `send_flight_input(thrust: Vector3, rotation: Vector3)` — glam↔Godot 1:1
      (`FlightInput`, unzuverlässiger Channel),
    - `is_server_connected() -> bool`.
  - **Frame-Loop:** `INode::init` + `INode::process(delta: f64)` treiben
    `NetClient::update(Duration)` und leeren pro Frame
    `recv_world_snapshot()`/`recv_messages()`; Konvertierung über
    `snapshot_dictionary(&[ShipSnapshot]) -> VarDictionary` mit
    `{ship_count, ships[{entity_id, ship_template_id, position, rotation,
    velocity}]}`. Transportfehler verwerfen den Client (Zustands-Reset für
    manuellen Reconnect).
  - **gdext-0.5-Befund (ByRef-Pass):** `Dictionary`/`VarArray` implementieren
    `ToGodot<Pass = ByRef>` → `AsArg<T>` nur via `&T`. Alle Sammel-Operationen
    (Signal-`emit`, `Array::push`, `Dictionary::set`) müssen per Referenz
    übergeben werden (sonst Compiler-Fehler E0271). `INode` ist nicht im
    `godot::prelude::*` (expliziter Import nötig).
- **Client-Crate** (`crates/ragespace_client`): Version 0.3.0,
  `crate-type = ["cdylib", "rlib"]` (cdylib = die von Godot geladene Library;
  rlib hält das Crate mit `cargo test --workspace` testbar); `lib.rs`
  re-exportiert `godot_bridge::NetworkNode`.
- **Godot-Testprojekt** (`godot/` im Workspace-Root, kein Workspace-Mitglied):
  - `project.godot` — Config 4.8, Haupt-Szene `res://scenes/main.tscn`.
  - `ragespace.gdextension` — `entry_symbol = "gdext_rust_init"`,
    `compatibility_minimum = "4.2"`; Library-Pfade zeigen direkt auf
    `res://../target/{debug,release}` (linux/windows/macos, x86_64/arm64) —
    der Godot-Editor lädt den Cargo-Build ohne Kopierschritt.
  - `scenes/main.tscn` — `Node3D` „Main" mit `NetworkNode`-Kind „Network".
  - `scenes/main.gd` — Smoke-Test: verbindet alle drei Signale, ENTER toggelt
    die Verbindung zu `127.0.0.1:5000`, gibt Schiffanzahl + Position des
    ersten Schiffs aus dem Snapshot-Dictionary aus.
- **`.gitignore` (neu im Workspace-Root):** schließt `/target/`
  (Rust-Build-Artefakte) und `godot/.godot/` (Godot-Import-Cache) aus.

### Tests

- `cargo check --workspace`: EXIT 0, 0 Errors, 0 Warnings.
- `cargo test --workspace`: EXIT 0, 30 passed, 0 failed (client 2,
  server lib 2, admin_api 1, ping_pong 1, world_snapshot 1, shared 23).
- Build-Check: `libragespace_client.so` im `target/debug/` verifiziert.

### Runtime-Smoke-Test (durchgeführt, 21.12.2026)

**Erster Start zwingend:** In `godot/` einmal `godot --headless --import`
ausführen. Godot erzeugt dabei `.godot/` (u. a. `extension_list.cfg` →
`res://ragespace.gdextension`); **ohne diesen Import-Cache wird die
`.gdextension` beim Start nicht geladen** — still, ohne Fehlermeldung
(Symptom in GDScript: `Could not find type "NetworkNode"`). Hinweis: Der
Import-Lauf endet mit SIGABRT in `loading_editor_layout`; der Cache wird
dennoch vollständig geschrieben (harmlos, betrifft nur Editor-Layout).

**Durchführung (headless):** Server + Godot-Client in isolierter
Network-Namespace (`unshare -Urn`), weil auf der Maschine ein externer
Dienst TCP `8080` (Admin-Port) auf `0.0.0.0` besetzt — derselbe Befund
bereits in v0.1.4 dokumentiert. `main.gd` fuehrte dafuer einen
temporaeren Auto-Connect-Patch (nach dem Lauf wieder entfernt; im Editor
genuegt ENTER).

**Ergebnis — End-to-End bestaetigt:**

- Server-Log: `RageSpace-Server lauscht auf UDP bind=127.0.0.1:5000
  protocol_id=1 tick_hz=30 max_clients=64`, `Admin-Web-Backend lauscht
  auf HTTP addr=127.0.0.1:8080`, `Client verbunden client_id=1797883223325
  ship=frigate_01`.
- Godot-Log (4.8 headless, `--quit-after 300`): `Initialize godot-rust
  (API v4.7.stable.official, runtime v4.8.stable.arch_linux, safeguards
  strict)`, `connect_to_server() -> true`, `verbunden mit dem Server.`,
  60+ `Snapshot mit 1 Schiff(en)`-Zeilen (30 Hz).
- **Closed-Loop:** Das temporaer gesendete `send_flight_input` (Schub +Z)
  veränderte die Simulation serverseitig: Der Snapshot wanderte von
  `@ (0.0, 0.0, 0.0)` ueber `(0.0, 0.0, 0.1)`/`(0.0, 0.0, 0.2)` zu
  `(0.0, 0.0, 0.3)`. Der Weg GDScript → GDExtension → UDP →
  Server-Physik → Snapshot → GDScript funktioniert vollstaendig.
  Die kleine Gesamtverschiebung (≈ 0,3 m) ist **kein Bug**, sondern folgt
  dem v0.2.1-Design: Der Server verbraucht jedes `FlightInput` genau
  einmal pro Tick — der 2-Hz-Test-Timer beschleunigt daher nur ~1/30 s je
  0,5 s (kontinuierliche Volllast ergaebe ≈ −3,8 m/1,5 s, wie im
  `world_snapshot`-Integrationstest). Kein einziger `send_flight_input()`-
  Aufruf gab `false` zurueck.
- Kosmetische Kleinigkeit: Der erste Snapshot-Print erscheint im Log
  _vor_ dem `connected()`-Print (Signal-Reihenfolge im ersten Frame);
  keine Funktionsauswirkung.
- Die `res://../target/...`-Library-Pfade der `.gdextension` loesen zur
  Laufzeit korrekt auf (verifiziert) — kein Kopierschritt noetig.

Manuelle Variante (mit Display): `cargo build -p ragespace_client` →
Projekt in Godot 4.8 öffnen → F5 → `cargo run -p ragespace_server` in
zweitem Terminal → ENTER im Spielfenster.

### Bewusste Limits (Scope von v0.3.0)

- Server-Adresse fest auf `127.0.0.1:5000` (noch keine Export-Konfiguration);
  Auto-Start des Server-Binaries folgt mit Schritt 3.2 (v0.3.1)
- Kein Auto-Reconnect: Transportfehler verwerfen den Client; Reconnect
  manuell via `connect_to_server()`
- Keine Interpolation/Visualisierung — Snapshots sind rohe Dictionary-Daten
  (3D-Szene + weiche Interpolation folgen mit Schritt 3.3, v0.3.2)

### Nächster Schritt

- Roadmap Prompt 3.2 (`v0.3.1`): Auto-Start für lokalen Server — Godot-Skript
  startet die kompilierte `ragespace_server` via `OS.create_process` im
  Hintergrund und schließt sie beim Beenden sauber.

## v0.2.2 — 21.12.2026 (Roadmap Schritt 2.3: „World-Snapshot & Delta-Sync")

**Status: ✅ Abgeschlossen** — `cargo check --workspace --all-targets`: EXIT 0,
0 Errors, 0 Warnings. `cargo test --workspace`: EXIT 0, **30 passed, 0 failed**.

### Was in diesem Schritt umgesetzt wurde

- **Wire-Protokoll** (`messages.rs`):
  - `EntityId = u64` — stabile Identität pro Entity in der Welt (aktuell
    = renet-Client-ID; 1 Client = 1 Schiff).
  - `ShipSnapshot { entity_id, ship_template_id: String, position: Vec3,
    rotation: Quat, velocity: Vec3 }` (`Debug, Clone, PartialEq, Serialize,
    Deserialize`; Welt-Koordinaten gemäß `physics`-Doku).
  - `ServerMessage::WorldSnapshot { ships: Vec<ShipSnapshot> }` als
    Varianten-Index 1 angehängt (`Pong` bleibt Index 0 → wire-kompatibel zu
    v0.2.1); `Eq` von `ServerMessage` entfernt (glam-Gleitkomma-Felder sind
    nur `PartialEq`). Die Liste ist deterministisch nach `EntityId` sortiert.
- **Server** (`net.rs`): neuer Tick-Schritt **4c** — `broadcast_world_snapshot`
  codiert den Welt-Zustand jeden Tick (30 Hz) genau einmal und sendet ihn an
  alle verbundenen Clients (`DefaultChannel::Unreliable`; ein verlorenes
  Snapshot wird vom nächsten überholt). Leere Welt → kein Broadcast. `tick`
  dient nur dem Logging und fließt nicht ins Wire-Format.
- **Client** (`net.rs`): interne `rx_queue: VecDeque<ServerMessage>`, damit
  `recv_pong` fremde Pakete (Snapshots) nicht mehr verwirft; neu
  `send_flight_input(thrust, rotation)` (unzuverlässiger Channel),
  `recv_messages()` (leert die Queue komplett) und `recv_world_snapshot()`
  (holt das erste Snapshot). Neue Dependency `glam = "0.29"`; Server bekam
  `glam` als Dev-Dependency für den Integrationstest.
- **Re-Exports** (`shared/lib.rs`): `EntityId`, `ShipSnapshot`.

### Tests

- 2 neue Wire-Tests in `ragespace_shared::messages` (Bincode-Roundtrip mit
  zwei Schiffen + exaktes Byte-Layout: u32-Index 1, u64-Listenlänge,
  u64-EntityId).
- **Neuer Integrationstest** `tests/world_snapshot.rs` (zwei Clients): A
  fliegt ~1,5 s Volllast Richtung `-Z`, B bleibt untouched. Assertionen:
  beide Schiffe im Snapshot, Liste nach `EntityId` sortiert, Vorlage
  `frigate_01` (`DEFAULT_SHIP_ID`), `A.position.z < -0.5` (physikalisch
  erwartet ≈ −3,8 m nach 1,5 s bei 5 m/s² und Dämpfung 0,85),
  `B.position == Vec3::ZERO`, auch B erhält Broadcasts; sauberer Abbau über
  Shutdown-Flag + Thread-Join.
- `cargo test --workspace`: 30 passed, 0 failed (client 2, server lib 2,
  admin_api 1, ping_pong 1, world_snapshot 1, shared 23).

### Nächster Schritt

- Roadmap Prompt 3.1 (`v0.3.0`): GDExtension-Setup — Godot bindet den
  `NetClient`, ein `NetworkNode` nimmt Inputs an und gibt
  World-Snapshots an GDScript weiter.

## v0.2.1 — 21.12.2026 (Roadmap Schritt 2.2: „6-DOF Flugphysik & Trägheitsdämpfer")

**Status: ✅ Abgeschlossen** — `cargo check --workspace --all-targets`: EXIT 0,
0 Errors, 0 Warnings. `cargo test --workspace`: EXIT 0, **26 passed, 0 failed**.

### Was in diesem Schritt umgesetzt wurde

- **Neues `physics`-Modul in `ragespace_shared`** (Dependency
  `glam = "0.29"` mit `serde`-Feature):
  - `ShipPhysicsState`: Position, Geschwindigkeit, Rotation (`Quat`) und
    Winkelgeschwindigkeit — alles `glam`-Typen (`Vec3`/`Quat`).
  - `FlightInput { thrust: Vec3, rotation: Vec3 }`: Steuer-Input pro Client
    (lokaler Schiffsraum); wird in `step_ship_physics` beikomponentenweise
    auf `[-1, 1]` geklemmt (eine einzige Wahrheit für Server und Tests).
  - `step_ship_physics(state, template, input, dt)`: deterministische
    6-DOF-Simulation auf Basis der `ShipTemplate`-Stammwerte
    (semi-implizite Euler-Integration): Input-Clamp → Winkelbeschleunigung
    + Dämpfung → Quaternion-Integration (`Quat::from_scaled_axis`,
    normalisiert) → Schub in Weltrichtung drehen (`a = F/mass_kg`) →
    **kontinuierliche** Trägheitsdämpfung (`v *= 1 - inertia_damping·dt`;
    Endgeschwindigkeit ≈ a/Dämpfung ≈ 5,88 m/s bei Volllast der Fregatte) →
    Geschwindigkeitslimit (`clamp_length_max`) → Positions-Integration.
  - **Koordinatensystem-Regeln** (rechtshändig, wie Godot/Glam): `-Z` =
    vorwärts (Bug), `+X` = Steuerbord, `+Y` = oben; Rotations-Input
    `x` = Pitch, `y` = Yaw, `z` = Roll (Right-Hand-Regel um die lokalen
    Achsen — positives Gier dreht die Bugspitze nach Backbord/-X).
- **Wire-Protokoll** (`messages.rs`): `ClientMessage::FlightInput { thrust,
  rotation }` als Varianten-Index 1 angehängt (`Ping` bleibt Index 0 →
  wire-kompatibel zu v0.1.x); `Eq` von `ClientMessage` entfernt (`Vec3` ist
  nur `PartialEq`). Wire-Format: u32-LE-Index + 2×(3× f32-LE) = 28 Bytes,
  durch Roundtrip- + Exakt-Byte-Test abgedeckt.
- **Server** (`net.rs`): `ServerRunConfig.initial_ship: ShipTemplate` +
  `DEFAULT_SHIP_ID = "frigate_01"`; pro verbundenem Client
  (`HashMap<u64, …>`, Schlüssel: renet-Client-ID) Physik-Zustand + neuester
  `FlightInput` (bei `ClientConnected` im Ruhezustand einsetzen, bei
  `ClientDisconnected` entfernen, pro Tick genau einmal verbraucht);
  neuer Tick-Schritt **4b** treibt alle Schiffe mit `dt = TICK_DURATION`
  (1/30 s). `main.rs` wählt das Startschiff aus dem `GameCatalog`
  (Fail-fast mit Exit 1, falls die Vorlage fehlt).
- **Client** (`lib.rs`): `respond()` liefert jetzt `Option<ServerMessage>` —
  `FlightInput` erzeugt keine direkte Antwort (Server-Autorität; das
  sichtbare Feedback folgt mit dem World-Snapshot in Schritt 2.3).

### Tests

- 5 neue Physik-Unit-Tests in `ragespace_shared::physics` (`dt = 1/30`,
  echte `frigate_01.ron` über `CARGO_MANIFEST_DIR`): 3-s-Volllast-Vorwärts
  gegen unabhängige f64-Referenzintegration (Toleranz 1e-3 m, Querachsen
  exakt 0), Geschwindigkeitslimit nie überschritten (20 s Fregatte +
  synthetisches Template mit Limit 10 m/s, das exakt auf dem Limit reitet),
  monotoner Dämpfungs-Zerfall (von 10 m/s auf < 0,1 m/s in 10 s),
  Input-Clamping `(50, -50, 7) ≡ (1, -1, 1)`, Yaw-Integration +
  Abklingen nach Input-Loslassen.
- 2 neue Wire-Tests für `FlightInput` (bincode-Roundtrip + exaktes
  Byte-Layout); die Server-Integrationstests (`ping_pong`, `admin_api`)
  und die `net.rs`-Unit-Tests wurden für `initial_ship` erweitert.
- `cargo test --workspace`: 26 passed, 0 failed (client 2, server lib 2,
  admin_api 1, ping_pong 1, shared 21).

### Nächster Schritt

- Roadmap Prompt 2.3 (`v0.2.2`): World-Snapshot & Delta-Sync — der Server
  sendet jeden Tick die Liste aller sichtbaren Schiffe (`EntityId`,
  Position, Rotation, Velocity) an alle verbundenen Clients.

## v0.2.0 — 21.12.2026 (Roadmap Schritt 2.1: „RON-Konfigurationssystem")

**Status: ✅ Abgeschlossen** — `cargo check --workspace --all-targets`: EXIT 0,
0 Errors, 0 Warnings. `cargo test --workspace`: EXIT 0, **19 passed, 0 failed**.

### Was in diesem Schritt umgesetzt wurde

- **`templates`-Modul in `ragespace_shared` neu aufgebaut** (Dependency
  `ron = "0.8"`, gelockt 0.8.1):
  - `SlotType` (`High`/`Mid`/`Low`) und `ShipSlots { high, mid, low }` (`u8`).
  - `ShipTemplate` (11 Felder): `id`, `name`, `mass_kg`, `max_thrust_n`,
    `angular_accel_rad_s2`, `max_speed_m_s`, `inertia_damping`,
    `powergrid_mw`, `cpu_tf`, `capacitor_gj`, `slots`.
  - `ModuleTemplate` (6 Felder): `id`, `name`, `slot_type`,
    `powergrid_usage_mw`, `cpu_usage_tf`, `capacitor_cost_gj`.
  - Lader als Methoden: `ShipTemplate::from_ron_str`/`load_from_file`, analog
    `ModuleTemplate`; Fehler typesicher über `TemplateError` (`Io`/`Ron`,
    kein Panic).
  - **Neu: `GameCatalog`** — verwaltet Schiffe und Module nach `id`
    (`BTreeMap`, deterministisch); `GameCatalog::load_from_dir(dir)` liest
    `<dir>/ships/*.ron` + `<dir>/modules/*.ron` (alphabetisch, Fail-fast).
- **Assets** (Workspace-Root):
  - `assets_data/ships/frigate_01.ron` überarbeitet: „Light Frigate Mk I" —
    120 000 kg, 600 000 N Schub (→ 5 m/s²), 1,5 rad/s², 250 m/s
    Trägheitsdämpfer-Limit, Dämpfung 0,85, 20 MW, 5 TF, 40 GJ,
    Slots 3 High / 2 Mid / 4 Low.
  - `assets_data/modules/laser_01.ron` **neu**: „Pulse Laser I" — High-Slot,
    2 MW, 0,5 TF, 1 GJ pro Aktivierung (konsistent zur Fregatte).
- **Server-Start** (`ragespace_server/src/main.rs`): lädt den kompletten
  `GameCatalog` vor dem Serverstart (Fail-fast, Exit 1), loggt
  `Spieldaten-Katalog geladen ships=… modules=…` plus je Vorlage.
  Pfad-Fallback `resolve_assets_dir()`: erst `./assets_data` (CWD), dann
  `CARGO_MANIFEST_DIR/../../assets_data` — das Binary findet die Daten
  jetzt aus beliebiger Arbeitsrichtung.

### Tests

- 6 neue Unit-Tests in `ragespace_shared::templates` (RON-String-Parser für
  Schiff + Modul, Laden/Validierung der echten `frigate_01.ron` und
  `laser_01.ron`, `GameCatalog`-Lookup, Fehlerfälle ohne Panic);
  Asset-Pfade über `env!("CARGO_MANIFEST_DIR")` → CWD-unabhängig.
- `cargo test --workspace`: 19 passed, 0 failed (client 1, server lib 2,
  admin_api 1, ping_pong 1, shared 14).

### Nächster Schritt

- Roadmap Prompt 2.2 (`v0.2.1`): 6-DOF-Flugphysik mit `glam` und
  `ClientMessage::FlightInput`.

## v0.1.4 — 21.12.2026 (Roadmap Schritt 1.4: „Admin-Web-Backend & Telemetrie“)

**Status: ✅ Abgeschlossen** — Workspace kompiliert fehlerfrei
(`cargo check --workspace --all-targets`: EXIT 0, 0 Errors, 0 Warnings) und
alle Tests bestehen (`cargo test --workspace`: EXIT 0, 13 passed, 0 failed).

### Was in diesem Schritt umgesetzt wurde

- **Neues Modul `admin.rs`** in `ragespace_server` — asynchrone JSON-Verwaltungs-API:
  - **Eigener OS-Thread** (`admin-http`) mit eigener Current-Thread-Tokio-Runtime
    (`Builder::new_current_thread().enable_all().build()`); der deterministische
    30-Hz-Game-Loop im Haupt-Thread wird nie blockiert.
  - **Entkoppelung über `Arc<RwLock<AdminState>>`** (wie in der Roadmap gefordert):
    `AdminState` trägt `version`, `started_at`, `total_ticks`, `tick_hz`,
    `actual_tick_hz`, `connected_clients`. Der Tick-Loop schreibt pro Tick unter
    Write-Lock (nur wenige Feld-Zuweisungen; Poisoning wird bewusst entsorgt),
    die HTTP-Handler lesen unter Read-Lock.
  - **Endpunkte:** `GET /api/health` (`{"status","version","uptime_secs"}`),
    `GET /api/stats` (`{"tick_hz","actual_tick_hz","total_ticks","connected_clients"}`),
    `POST /api/control/shutdown` (setzt das gemeinsame `Arc<AtomicBool>`-Flag,
    das der Tick-Loop am nächsten Tick-Header auswertet; ohne konfiguriertes
    Flag: `503` + `{"status":"no_shutdown_flag"}`).
  - **`spawn()`** bindet den TCP-Listener synchron (Bind-Fehler propagieren als
    `Err` in den Aufrufer) und meldet die tatsächlich gebundene Adresse bei
    Port `0` deterministisch über einen Kanal. **`AdminHandle::shutdown()`**
    löst Graceful-Shutdown (`oneshot` → `with_graceful_shutdown`) und joined
    den Thread; auf Fehlerpfaden signalisiert `Drop` mindestens.
  - Konstanten: `SERVER_VERSION = "v0.1.4"`, `DEFAULT_ADMIN_BIND_ADDR = "127.0.0.1:8080"`.
- **`net.rs`:** `ServerRunConfig` erhält `admin_bind_addr` und
  `bound_admin_addr_tx` (beide `Option`; `None` = kein Webserver — bestehende
  Tests laufen unverändert). Telemetrie pro Tick: gemessene Ist-Tickrate als
  EMA (α = 0,2) über die Tick-Intervalle, `connected_clients` aus
  `server.clients_id().len()`. Nach Loop-Ende (max_ticks/Shutdown-Flag) wird
  der Admin-Server sauber heruntergefahren und der Thread gejoint.
- **`main.rs`:** Das Binary besitzt jetzt das gemeinsame Shutdown-Flag und
  bindet den Admin-Server auf `127.0.0.1:8080` (`DEFAULT_ADMIN_BIND_ADDR`).
- **Integrationstest `tests/admin_api.rs`** (Ende-zu-Ende, bewusst ohne
  HTTP-Client-Crate via Roh-TCP/HTTP/1.1): Server-Loop mit UDP- und
  Admin-Bind auf Port `0` → `GET /api/health` (200, `status`/`version`/
  `uptime_secs`) → `GET /api/stats` (Pollen bis `total_ticks > 0` und
  `actual_tick_hz > 0`; `tick_hz = 30`, `connected_clients = 0`) →
  `POST /api/control/shutdown` (200 + `{"status":"shutting_down"}`, Flag
  gesetzt, Server-Thread endet fehlerfrei).
- **Abhängigkeiten** (`Cargo.toml`): `axum = "0.8"`, `tokio` (Features `rt`,
  `rt-multi-thread`, `net`, `sync`, `macros`, `time`), `serde_json`,
  `serde` (Feature `derive`).

### Testergebnis (`cargo test --workspace`, EXIT=0)

```
test result: ok. 1 passed; 0 failed; 0 ignored   (ragespace_client, lib)
test result: ok. 2 passed; 0 failed; 0 ignored   (ragespace_server, lib)
test result: ok. 0 passed; 0 failed; 0 ignored   (ragespace_server, bin)
test result: ok. 1 passed; 0 failed; 0 ignored   (tests/admin_api: admin_api_health_stats_und_shutdown)
test result: ok. 1 passed; 0 failed; 0 ignored   (tests/ping_pong: udp_handshake_ping_pong_mit_rtt)
test result: ok. 8 passed; 0 failed; 0 ignored   (ragespace_shared, lib)
Doc-tests:      0 passed; 0 failed (client, server, shared)
Gesamt:        13 passed; 0 failed; 0 ignored; 0 measured
```

### Smoke-Run (Binary, isoliertes Netns)

Auf der Entwicklungsmaschine belegt ein externer Dienst `0.0.0.0:8080`
(kein RageSpace-Prozess). Der Smoke-Run daher in einem isolierten
Network-Namespace (`unshare -rn`):

```
INFO ragespace_server::admin: Admin-Web-Backend lauscht auf HTTP addr=127.0.0.1:8080
INFO ragespace_server::net:   RageSpace-Server lauscht auf UDP bind=127.0.0.1:5000 protocol_id=1 tick_hz=30 max_clients=64
INFO ragespace_server::net:   max_ticks erreicht – fahre sauber herunter ticks=3
EXIT=0
```

3 Ticks in ≈ 67 ms (→ 30 Hz bestätigt); Admin-Backend startet und fährt mit
dem Server sauber herunter (kein hängender Thread).

### Verzeichnisstruktur (Änderungen an v0.1.3)

```
crates/ragespace_server/
├── Cargo.toml           # + axum, tokio, serde_json, serde (derive)
├── src/
│   ├── lib.rs           # + pub mod admin
│   ├── main.rs          # + Shutdown-Flag & Admin-Bind-Adresse (127.0.0.1:8080)
│   ├── net.rs           # ServerRunConfig: + admin_bind_addr, bound_admin_addr_tx;
│   │                    #   Telemetrie pro Tick, sauberer Admin-Shutdown
│   └── admin.rs         # NEU: AdminState/Context, spawn, AdminHandle, 3 Endpunkte
└── tests/
    ├── admin_api.rs     # NEU: Health/Stats/Shutdown Ende-zu-Ende (Roh-HTTP/1.1)
    └── ping_pong.rs     # ServerRunConfig: + zwei neue Felder (None)
```

### Bewusste Limits (Scope von v0.1.4)

- **Keine Authentifizierung** der Admin-API — Bind ist fest auf `127.0.0.1`
  (lokale Entwicklung); Auth/Token folgen erst mit einem späteren
  „echten“ Remote-Server-Szenario
- **Fail-fast bei Port-Konflikt:** Ist TCP `8080` belegt, startet der Server
  nicht (`Err` + Exit 1) statt still ohne Admin-Backend weiterzulaufen
- `actual_tick_hz` ist EMA-geglättet (α = 0,2) und bleibt bis zum ersten
  Messzeitpunkt (ab Tick 2) `0.0`
- Kein Frontend/Dashboard — reine JSON-API (curl/CLI oder künftige UI)

### Nächster Schritt

**Prompt 2.1 (v0.2.0)** — RON-Konfigurationssystem: `ShipTemplate`/
`ModuleTemplate` in `ragespace_shared`, Beispieldatei
`assets_data/ships/frigate_01.ron` beim Serverstart laden + RON-Parser-Unit-Test.
Stufe 1 ist damit vollständig abgeschlossen (1.1–1.4).

## v0.1.3 — 21.12.2026 (Patch: „Syntaxfehler-Verdacht `net.rs`“ — Verifikation, ohne Code-Änderung)

**Status: ✅ Abgeschlossen** — Workspace kompiliert nach erzwungenem
Voll-Rebuild fehlerfrei (`cargo check --workspace --all-targets`: EXIT 0,
0 Errors, 0 Warnings) und alle Tests bestehen
(`cargo test --workspace`: EXIT 0, 12 passed, 0 failed).

### Symptom & Befund

- Gemeldet wurde `this file contains an unclosed delimiter` in
  `crates/ragespace_client/src/net.rs` (Zeile 47, Spalte 16).
- **Befund:** Die Datei auf dem Datenträger (158 Zeilen) ist syntaktisch
  vollständig — `struct NetClient` (Zeilen 48–51) und `impl NetClient`
  (Zeilen 53–158, alle Methoden `connect`/`update`/`is_connected`/
  `client_id`/`rtt`/`send_ping`/`recv_pong`/`disconnect`) sind sauber
  geschlossen. Es existiert kein offener Block, der geschlossen werden
  musste.
- Die Fehlermeldung stammt aus dem **veralteten rust-analyzer-Flycheck-Cache**
  (`target/flycheck0/stdout`, Eintrag mit `"build-finished": success=false`)
  eines zuvor gebrochenen Zwischenzustands. Nach vollständiger Neucompilierung
  (erzwungen per `find crates -name "*.rs" -exec touch {} +`) tritt der
  Fehler nicht mehr auf.
- **Editor-Hinweis:** Sollte die Meldung in VS Code sichtbar bleiben, ist der
  Datei-Puffer veraltet → „Revert File“, Fenster-Reload oder
  `rust-analyzer: Restart server`.

### Verifikation (erzwungener Voll-Neubuild, kein Cache-Fund)

```
cargo check --workspace --all-targets   → EXIT 0
  Checking ragespace_shared / ragespace_server / ragespace_client
  Finished `dev` profile — 0 Errors, 0 Warnings

cargo test --workspace                  → EXIT 0
  ragespace_client (lib)          1 passed
  ragespace_server (lib)          2 passed
  ragespace_server (bin)          0 passed
  tests/ping_pong (Integration)   1 passed   (udp_handshake_ping_pong_mit_rtt)
  ragespace_shared (lib)          8 passed
  Doc-tests (3 Crate)             0 passed
  Gesamt:                        12 passed; 0 failed; 0 ignored
```

### Änderungen an v0.1.2

- **Keine Funktions-/API-Änderungen.** v0.1.3 ist eine reine
  Verifikations-Release: Bestätigung, dass der in v0.1.2 abgeschlossene
  Client-Stack (`NetClient`, Integrationstest) auf dem Datenträger
  konsistent und fehlerfrei ist.

### Nächster Schritt

Wie in der Roadmap definiert: **Prompt 2.1 (v0.2.0)** — RON-Konfigurationssystem
(`ShipTemplate`/`ModuleTemplate` in `ragespace_shared`,
`assets_data/ships/frigate_01.ron`, Parser-Unit-Test). Stufe 1 ist
vollständig abgeschlossen (1.1–1.3 + dieser Patch).

## v0.1.2 — 21.12.2026 (Roadmap Schritt 1.3: „Automatisierter Integrationstest: NetClient & Ping/Pong“)

**Status: ✅ Abgeschlossen** — Workspace kompiliert fehlerfrei
(`cargo check --workspace --all-targets`: 0 Errors, 0 Warnings) und alle
Tests bestehen (`cargo test --workspace`: 12 passed, 0 failed). Der echte
UDP-Roundtrip wurde end-to-end mit RTT-Messung bestätigt
(≈ 20,5 ms auf Loopback, identischer Ping-Zeitstempel im Pong).

### Was in diesem Schritt umgesetzt wurde

- **`NetClient` in `ragespace_client`** (neues Modul `src/net.rs`) —
  nicht-blockierender UDP-Client via `renet` + `renet_netcode` (gleicher
  Stack wie der Server): ephemärer Port (`127.0.0.1:0`),
  `ClientAuthentication::Unsecure` mit gemeinsamer `PROTOCOL_ID`,
  `client_id` aus Epoch-Millisekunden. API: `connect`, `update(delta)`
  (Reihenfolge wie im offiziellen renet-2.0-Beispiel: `client.update` →
  `transport.update` → `send_packets`), `is_connected`, `client_id`, `rtt`,
  `send_ping(timestamp)` (`ReliableOrdered`), `recv_pong`, `disconnect`.
  Keine eigenen Threads/Timer — alles Timing kommt aus dem `delta` des
  Aufrufers (Godot-Frame-Loop folgt in Schritt 3.1).
- **Server als Lib-Target** (neues `src/lib.rs`): `pub mod net` stellt den
  Tick-Loop für Integrationstests bereit; `main.rs` bleibt schlanke
  CLI-/Logging-Schale um `net::run`.
- **`ServerRunConfig` erweitert**: `shutdown_flag: Option<Arc<AtomicBool>>`
  (sauberes Loop-Ende am Tick-Anfang) und
  `bound_addr_tx: Option<mpsc::Sender<SocketAddr>>` (meldet den tatsächlich
  gebundenen Port — nötig bei Port `0`); Derives von `Debug, Clone` auf
  `Debug` reduziert (`mpsc::Sender` ist nicht `Clone`; kein Aufrufer klont).
- **Integrationstest `tests/ping_pong.rs`** (Ende-zu-Ende): Server-Thread
  auf Port `0` → Adresse via Kanal (3-s-Timeout) → `NetClient::connect` →
  Netcode-Handshake abwarten (3 s) → `Ping{timestamp}` → `Pong` mit
  identischem Zeitstempel innerhalb 3 s → RTT-Ausgabe → sauberer Abbau
  (Client-Disconnect + Shutdown-Flag + Thread-Join mit Fehlerprüfung).
- **Wichtiger Befund (Pacing):** renet/Netcode zählen die übergebenen
  `delta`s in ihre interne Zeit hoch. Eine Busy-Spin-Schleife ohne Schlaf
  lässt interne Zeit schneller laufen als reale →
  `ConnectionRequestTimedOut`, obwohl der Server (echter 30-Hz-Tick)
  live ist. Fix: echter `thread::sleep(delta)` pro Iteration; in
  `net.rs` dokumentiert (im Godot-Frame-Loop natürlich erfüllt).

### Testergebnis (`cargo test --workspace`, EXIT=0)

```
test result: ok. 8 passed; 0 failed; 0 ignored   (ragespace_shared, lib)
test result: ok. 1 passed; 0 failed; 0 ignored   (ragespace_client, lib)
test result: ok. 2 passed; 0 failed; 0 ignored   (ragespace_server, lib)
test result: ok. 1 passed; 0 failed; 0 ignored   (ragespace_server, tests/ping_pong)
Doc-tests:      0 passed; 0 failed (client, server, shared)
Gesamt:        12 passed; 0 failed; 0 ignored; 0 measured
```

RTT-Ausgabe (`--nocapture`):

```
Ping-Pong OK: RTT 20.522 ms (renet-interne Schätzung: 10.000 ms, Server 127.0.0.1:39636)
```

### Smoke-Run (Binary-Verhalten unverändert)

`cargo run -p ragespace_server -- --max-ticks 3`: Startup-Log
`RageSpace-Server lauscht auf UDP bind=127.0.0.1:5000 protocol_id=1
tick_hz=30 max_clients=64`, sauberer Shutdown `max_ticks erreicht`,
Exit-Code 0.

### Verzeichnisstruktur (Änderungen an v0.1.1)

```
crates/
├── ragespace_client/
│   ├── Cargo.toml           # + renet, renet_netcode
│   └── src/
│       ├── lib.rs           # + pub mod net, Re-Export NetClient
│       └── net.rs           # NEU: NetClient (connect/update/ping/pong/rtt/disconnect)
└── ragespace_server/
    ├── Cargo.toml           # + [dev-dependencies] ragespace_client (kein Zyklus)
    ├── src/
    │   ├── lib.rs           # NEU: pub mod net (Lib-Target für Tests)
    │   ├── main.rs          # nutzt ragespace_server::net statt `mod net`
    │   └── net.rs           # ServerRunConfig: + shutdown_flag, bound_addr_tx
    └── tests/
        └── ping_pong.rs     # NEU: Handshake + Ping/Pong + RTT (Ende-zu-Ende)
```

### Bewusste Limits (Scope von v0.1.2)

- Weiterhin `ServerAuthentication::Unsecure` — keine Verschlüsselung/
  ConnectToken (bewusst nicht Teil von Schritt 1.3)
- `NetClient` hat keinen Auto-Reconnect; `update` liefert bei Trennung
  `Err` — der Aufrufer entscheidet (Reconnect-Logik kommt mit Godot in 3.1)
- RTT auf Loopback mit 30-Hz-Server-Tick gemessen (≈ 20 ms); keine
  WAN-/Paketverlust-Simulation
- Keine State-Sync/Spawn-Systeme (Stufe 2)

### Nächster Schritt

**Prompt 2.1 (v0.2.0)** — RON-Konfigurationssystem: `ShipTemplate`/
`ModuleTemplate` in `ragespace_shared`, Beispieldatei
`assets_data/ships/frigate_01.ron` beim Serverstart laden + RON-Parser-Unit-Test.

## v0.1.1 — 21.12.2026 (Roadmap Schritt 1.2: „UDP-Server & 30-Hz-Tick-Loop")

**Status: ✅ Abgeschlossen** — Workspace kompiliert fehlerfrei
(`cargo check --workspace`: 0 Errors, 0 Warnings) und alle Tests bestehen
(`cargo test --workspace`: 11 passed, 0 failed).

### Was in diesem Schritt umgesetzt wurde

- **UDP-Server auf `127.0.0.1:5000`** in `ragespace_server` via `renet` +
  `renet_netcode` (Netcode-Protokoll): nicht-blockierender `UdpSocket`,
  `NetcodeServerTransport`, `ServerAuthentication::Unsecure` (lokale
  Entwicklung; verschlüsselte ConnectToken-Verbindung folgt mit dem echten
  Client in Schritt 1.3+)
- **Deterministischer 30-Hz-Tick-Loop** (`TICK_DURATION` = 33.333.333 ns als
  `const` via `Duration::from_nanos`, da `from_secs_f64` keine `const fn` ist):
  pro Tick `server.update` → `transport.update` → Events → Nachrichten →
  `send_packets` → drift-freier Schlaf bis zur `Instant`-Deadline
  (keine 100-%-CPU-Last; Resynchronisierung bei Verzug)
- **Verbindungs-Events** (`ClientConnected`/`ClientDisconnected`) werden sauber
  per `tracing` geloggt
- **Ping/Pong über den Socket:** `ClientMessage::Ping` wird via
  `ragespace_shared::codec` decodiert und im selben Tick mit
  `ServerMessage::Pong` auf dem Channel `ReliableOrdered` beantwortet
  (garantierte Zustellung als Grundlage für die RTT-Messung in Schritt 1.3)
- **`PROTOCOL_ID: u64 = 1`** als neues Modul `ragespace_shared::protocol`
  (Re-Export in `lib.rs`) — gemeinsame Handshake-ID für Server und künftigen
  Client, samt Change-Detector-Test
- **CLI & Logging:** `--max-ticks <N>` (Vorrang) bzw. Env-Var
  `RAGESPACE_MAX_TICKS` für sauberes automatisches Beenden;
  `tracing-subscriber` mit Level per `RUST_LOG` (Default: `info`)
- **Tests:** Server-Init + 3 Ticks auf Port `0` ohne Panic, Fehlerpfad bei
  bereits belegtem Port (liefert `Err` statt Panik), `PROTOCOL_ID`-Change-Detector

### Smoke-Run (echter Socket-Bind)

`RAGESPACE_MAX_TICKS=90 cargo run -p ragespace_server`:
Startup-Log `RageSpace-Server lauscht auf UDP bind=127.0.0.1:5000
protocol_id=1 tick_hz=30 max_clients=64`, 90 Ticks in ≈ 2,97 s
(→ 30 Hz bestätigt), sauberer Shutdown `max_ticks erreicht`, Exit-Code 0.

### Verwendete Abhängigkeiten (neu, Stand Cargo.lock)

| Crate                | Version (Lock) | Zweck                                                |
|----------------------|----------------|------------------------------------------------------|
| `renet`              | 2.0.1          | Verbindungs-/Nachrichtenverwaltung (Server, Channels, Events) |
| `renet_netcode`      | 2.0.1          | UDP-Transport via Netcode-Protokoll (nutzt `renetcode` 2.0.0) |
| `tracing`            | 0.1.45         | Strukturiertes Logging (Facade)                      |
| `tracing-subscriber` | 0.3.24         | Log-Formatter + `env-filter` (`RUST_LOG`)            |

Hinweis: renet 2.0.x ist ein kompletter Rewrite ggü. 0.0.x — Pakete sind
rohe `renet::Bytes` (keine `Encode`/`Decode`-Traits), unsere
`codec::encode/decode` aus `ragespace_shared` lassen sich direkt verwenden.

### Testergebnis (`cargo test --workspace`, EXIT=0)

```
test result: ok. 8 passed; 0 failed; 0 ignored   (ragespace_shared, lib)
test result: ok. 1 passed; 0 failed; 0 ignored   (ragespace_client, lib)
test result: ok. 2 passed; 0 failed; 0 ignored   (ragespace_server, bin)
Doc-tests:      0 passed; 0 failed (client, shared)
Gesamt:        11 passed; 0 failed; 0 ignored; 0 measured
```

### Verzeichnisstruktur (Änderungen an v0.1.1)

```
crates/
├── ragespace_shared/src/
│   ├── lib.rs               # + `pub mod protocol;` + Re-Export `PROTOCOL_ID`
│   └── protocol.rs          # NEU: PROTOCOL_ID = 1 + Change-Detector-Test
└── ragespace_server/
    ├── Cargo.toml           # + renet, renet_netcode, tracing, tracing-subscriber
    └── src/
        ├── main.rs          # tracing-Init, CLI (--max-ticks / RAGESPACE_MAX_TICKS)
        └── net.rs           # NEU: ServerRunConfig, run()-Tick-Loop, Ping→Pong, 2 Tests
```

### Bewusste Limits (Scope von v0.1.1)

- Bind-Adresse fest auf `127.0.0.1:5000` (noch nicht per CLI/Env konfigurierbar)
- `ServerAuthentication::Unsecure` — keine Verschlüsselung/ConnectToken (ab 1.3)
- Noch kein echter Client — Ping/Pong ist socket-seitig bereit, end-to-end
  erst ab Schritt 1.3 prüfbar
- Keine State-Sync/Spawn-Systeme (Schritte 1.3+ bzw. 2.x)

### Nächster Schritt

**Prompt 1.3 (v0.1.2)** — Echte Client-Verbindung: `ragespace_client` verbindet
sich via `renet` (gleiche `PROTOCOL_ID`), messbarer Ping/Pong-Roundtrip (RTT).

## v0.1.0 — 21.12.2026 (Roadmap Schritt 1.1: „Setup & Prototyp")

**Status: ✅ Abgeschlossen** — Workspace kompiliert fehlerfrei
(`cargo check --workspace`: 0 Errors, 0 Warnings) und alle Tests bestehen
(`cargo test --workspace`: 8 passed, 0 failed).

### Was in diesem Schritt umgesetzt wurde

- **Cargo-Workspace** mit drei Crates unter `crates/` (`resolver = "2"`, Edition 2021):
  - `ragespace_shared` — gemeinsame, serialisierbare Netzwerk-Typen (Wire-Protokoll)
  - `ragespace_server` — Dedikations-Server-Gerüst (headless; echtes Networking erst in 1.2)
  - `ragespace_client` — Client-Bibliothek-Gerüst (Godot-GDExtension/`gdext` erst in 3.1)
- **Netzwerk-Nachrichten** (binärcodiert via `bincode` über `serde`):
  - `ClientMessage::Ping { timestamp: u64 }` — Sendezeitpunkt in ms seit UNIX-Epoche
  - `ServerMessage::Pong { timestamp: u64 }` — echo't den Zeitstempel unverändert zurück
    (Grundlage für die RTT-Messung in Schritt 1.3)
- **Codec-Modul** `ragespace_shared::codec` mit zentralen `encode()`/`decode()`-Helfern,
  damit Server und Client dasselbe Wire-Format verwenden
- **Unit-Tests:** Bincode-Roundtrips, Wire-Format-Festlegung
  (u32-LE-Varianten-Index + u64-LE-Payload), Fehlerpfad bei ungültigem
  Varianten-Index, Ping→Pong-Logik im Client-Gerüst
- **Rust-Toolchain** user-lokal via rustup installiert (Profil `minimal`, kein sudo nötig)

### Verwendete Abhängigkeiten

| Crate               | Version (Lock) | Zweck                                              |
|---------------------|----------------|----------------------------------------------------|
| `serde`             | 1.0.230        | Serialisierungs-Framework (Feature `derive`)       |
| `bincode`           | 1.3.3 (gepinnt)| Binäres Wire-Format; 2.x hat die API gebrochen     |
| `ragespace_shared`  | 0.1.0 (path)   | Von `ragespace_server` und `ragespace_client` geteilt |

### Toolchain

- rustc/cargo: **1.100.1** (`stable-x86_64-unknown-linux-gnu`, rustup, Profil `minimal`)

### Verzeichnisstruktur

```
RageSpaceGD/
├── Cargo.toml                        # Workspace (resolver = "2")
├── VERSION.md
└── crates/
    ├── ragespace_shared/
    │   ├── Cargo.toml                # serde 1, bincode 1.3
    │   └── src/
    │       ├── lib.rs                # Re-exports: ClientMessage, ServerMessage, encode, decode
    │       ├── messages.rs           # Ping/Pong-Enums + Wire-Format-Tests
    │       └── codec.rs              # encode()/decode() + Codec-Tests
    ├── ragespace_server/
    │   ├── Cargo.toml                # path-Dependency auf ragespace_shared
    │   └── src/main.rs               # Gerüst: Ping -> Pong Durchlauf (kein IO/Netzwerk)
    └── ragespace_client/
        ├── Cargo.toml                # path-Dependency auf ragespace_shared
        └── src/lib.rs                # Re-exports + respond()-Helper + Test
```

### Testergebnis (`cargo test --workspace`, EXIT=0)

```
test result: ok. 7 passed; 0 failed; 0 ignored   (ragespace_shared, lib)
test result: ok. 1 passed; 0 failed; 0 ignored   (ragespace_client, lib)
test result: ok. 0 passed; 0 failed; 0 ignored   (ragespace_server, bin)
Gesamt: 8 passed; 0 failed; 0 ignored; 0 measured
```

### Bewusste Limits (Scope von v0.1.0)

- Kein echtes Networking (UDP/`renet` auf `127.0.0.1:5000`, 30-Hz-Tick) → **Schritt 1.2 (v0.1.1)**
- Keine Godot-Anbindung (`gdext`, `NetworkNode`) → **Schritt 3.1 (v0.3.0)**
- Kein Git-Repo / keine `.gitignore` (sinnvoll bei der nächsten Repo-Initialisierung)
- PostgreSQL/OAuth2/Gateway-Themen bewusst nicht enthalten (Zielarchitektur
  späterer Stufen, siehe `Planung_Serveraufbau.md`)

### Nächster Schritt

**Prompt 1.2 (v0.1.1)** — 30-Hz-Tick-Loop: UDP-Socket via `renet` auf
`127.0.0.1:5000`, Server verschickt `ServerMessage`, erste Client-Verbindung.
