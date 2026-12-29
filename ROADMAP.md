# RageSpace – Autonome KI-Entwicklungs-Roadmap

**Architektur:** Client-Server (Rust Dedicated Server auf `127.0.0.1:5000` + eingebettetes Admin-Web-Backend auf `127.0.0.1:8080` + Godot 4 GDExtension)

**Versionsschema (Pre-Alpha):** Ab Prompt 5.6 gilt ein vierstelliges Pre-Alpha-Schema — Stufe 5 = `v0.1.5.x`, Stufe 6 = `v0.1.6.x`. Die historischen Einträge bis `v0.5.4` behalten ihre bisherigen Nummern.

---

## Der 4-Takt-Autonomie-Loop (Pflicht für jeden Entwicklungsschritt)

1. **Code schreiben:** Die KI erstellt oder erweitert die Rust-/Godot-Dateien.
2. **Selbst prüfen & debuggen:** Die KI führt selbstständig `cargo check` und `cargo test` aus und behebt alle Fehler in einer Schleife, bis alles fehlerfrei durchläuft.
3. **Historie aktualisieren:** Die KI dokumentiert das bestandene Ergebnis in der Datei `VERSION.md` im Hauptverzeichnis.
4. **Abschlussbericht senden:** Die KI meldet sich erst nach erfolgreichem Test mit den geänderten Dateien und der exakten Terminal-Ausgabe.

---

## Stufe 1: Fundament, Netzwerk-Herzschlag & Admin-Backend (Ohne Godot)
*Ziel: Ein echter Dedicated Server läuft lokal auf `127.0.0.1`, kommuniziert über UDP mit einem Test-Client und bietet eine HTTP-Admin-Schnittstelle.*

- [x] **Prompt 1.1: Cargo Workspace & Shared Types (`v0.1.0`)**
  - **Aufgabe:** Ordnerstruktur anlegen (`ragespace_shared`, `ragespace_server`, `ragespace_client`). Erste serialisierbare Netzwerk-Nachrichten (`ClientMessage::Ping`, `ServerMessage::Pong`) mit `serde` und `bincode` in `shared` definieren.
  - **Auto-Check & Debug:** KI führt `cargo check --workspace` aus und debuggt Compiler-Fehler/Warnungen bis `0 errors`.
  - **Historie & Report:** Initiale `VERSION.md` (`v0.1.0`) anlegen und Statusbericht ausgeben.

- [x] **Prompt 1.2: Der Server-Tick-Loop (`v0.1.1`)**
  - **Aufgabe:** Präzise 30-Hz-Schleife in `ragespace_server` bauen, die `delta_time` misst und `renet` (UDP) auf `127.0.0.1:5000` öffnet.
  - **Auto-Check & Debug:** KI kompiliert den Server, prüft die Tick-Stabilität im Testlauf und behebt eventuelle Fehler.
  - **Historie & Report:** `VERSION.md` (`v0.1.1`) um Port, Tickrate und `renet`-Kanäle ergänzen + Report senden.

- [x] **Prompt 1.3: Automatisierter Integrationstest (`v0.1.2`)**
  - **Aufgabe:** Rust-Integrationstest schreiben, der den Server hochfährt, einen Dummy-Client auf `127.0.0.1:5000` verbindet, ein `Ping` sendet und den Empfang von `Pong` prüft.
  - **Auto-Check & Debug:** KI führt `cargo test --workspace` aus und debuggt Timing- oder Paket-Fehler selbstständig, bis der Test grün ist.
  - **Historie & Report:** `VERSION.md` (`v0.1.2`) aktualisieren + Test-Output senden.

- [x] **Patch 1.3a: Build-Cache- & Workspace-Verifikation (`v0.1.3`)**
  - **Aufgabe:** Vollständige Rebuild- und Test-Verifikation aller 12 Workspace-Tests inkl. `ping_pong`-Integrationstest.
  - **Historie & Report:** `VERSION.md` (`v0.1.3`) dokumentiert.

- [x] **Prompt 1.4: Admin-Web-Backend & Telemetrie (`v0.1.4`)**
  - **Aufgabe:** Leichtgewichtiges HTTP/REST-Backend mit `axum` und `tokio` auf `127.0.0.1:8080` in `ragespace_server` einbetten (entkoppelt vom 30-Hz-Game-Loop über `Arc<RwLock<AdminState>>`). Erste Endpunkte bereitstellen: `GET /api/health` (Version, Uptime), `GET /api/stats` (aktuelle Tickrate, Gesamtticks, verbundene Clients) und `POST /api/control/shutdown` (sauberes Herunterfahren des Servers).
  - **Auto-Check & Debug:** KI schreibt einen HTTP-Integrationstest (`tests/admin_api.rs`) für Health, Stats und Shutdown, ohne die 30-Hz-Loop-Stabilität zu beeinträchtigen, und debuggt bis `cargo test` grün ist.
  - **Historie & Report:** `VERSION.md` (`v0.1.4`) um Admin-Port (`8080`) und API-Endpunkte ergänzen + Report senden.

---

## Stufe 2: Flugphysik & Daten-Architektur (Pure Rust)
*Ziel: Schiffe existieren als Daten im Server, lassen sich steuern und bewegen sich physikalisch korrekt im 3D-Raum.*

- [x] **Prompt 2.1: RON-Konfigurationssystem (`v0.2.0`)**
  - **Aufgabe:** `ShipTemplate` und `ModuleTemplate` in `ragespace_shared` definieren (Masse, Trägheit, Max-Schub, Slots). Beispieldatei `assets_data/ships/frigate_01.ron` beim Serverstart laden.
  - **Auto-Check & Debug:** KI schreibt einen Unit-Test für den RON-Parser und korrigiert Syntax-/Pfadfehler, bis `cargo test` besteht.
  - **Historie & Report:** `VERSION.md` (`v0.2.0`) um Asset-Pfade und Template-Structs ergänzen + Report senden.

- [x] **Prompt 2.2: 6-DOF Flugphysik & Trägheitsdämpfer (`v0.2.1`)**
  - **Aufgabe:** Bewegungs-Simulation mit `glam` (`Vec3`, `Quat`) umsetzen. `ClientMessage::FlightInput { thrust: Vec3, rotation: Vec3 }` inkl. Geschwindigkeitslimit und Trägheitsdämpfung verarbeiten.
  - **Auto-Check & Debug:** KI schreibt einen Physik-Unit-Test (3 Sekunden Beschleunigung -> Soll-Position prüfen) und kalibriert/debuggt, bis der Test exakt passt.
  - **Historie & Report:** `VERSION.md` (`v0.2.1`) um Koordinatensystem-Regeln und `FlightInput` ergänzen + Report senden.

- [x] **Prompt 2.3: World-Snapshot & Delta-Sync (`v0.2.2`)**
  - **Aufgabe:** Der Server sendet jeden Tick eine Liste aller sichtbaren Schiffe (`EntityId`, `Position`, `Rotation`, `Velocity`) an alle verbundenen Clients.
  - **Auto-Check & Debug:** KI erweitert den Dummy-Client-Test (Schub senden -> veränderte Koordinaten empfangen) und debuggt bis `cargo test` grün ist.
  - **Historie & Report:** `VERSION.md` (`v0.2.2`) um `WorldSnapshot` und `EntityId` ergänzen + Report senden.

---

## Stufe 3: Die Godot-Brücke (Erste Grafik)
*Ziel: Godot startet den lokalen Server im Hintergrund und zeigt dein Schiff als 3D-Modell an.*

- [x] **Prompt 3.1: GDExtension Setup (`v0.3.0`)**
  - **Aufgabe:** `godot` (`gdext`) in `ragespace_client` einbinden. Einen `NetworkNode` für Godot erstellen, der sich mit `127.0.0.1:5000` verbindet, Inputs annimmt und Server-Snapshots an GDScript weitergibt.
  - **Auto-Check & Debug:** KI baut die Library (`cargo build -p ragespace_client`), prüft die `.gdextension`-Konfiguration und behebt Linker-/Binding-Fehler.
  - **Historie & Report:** `VERSION.md` (`v0.3.0`) um `NetworkNode`-API und Signale ergänzen + Report senden.

- [x] **Prompt 3.2: Auto-Start für lokalen Server (`v0.3.1`)**
  - **Aufgabe:** Start-Skript in Godot schreiben, das beim Klick auf „Spielen“ die kompilierte `ragespace_server` (Linux-Binary / `.exe`) unsichtbar im Hintergrund startet (`OS.create_process`) und beim Beenden sauber schließt.
  - **Auto-Check & Debug:** KI prüft Pfade und Prozess-Handling-Logik und dokumentiert die Start-Anweisung.
  - **Historie & Report:** `VERSION.md` (`v0.3.1`) aktualisieren + Report senden.

- [x] **Prompt 3.3: 3D-Visualisierung & Interpolation (`v0.3.2`)**
  - **Aufgabe:** Einfache Godot-Szene (Sternenhimmel, Kamera, Platzhalter-Raumschiff) mit weicher Interpolation zwischen den 30-Hz-Server-Ticks erstellen.
  - **Auto-Check & Debug:** KI prüft alle GDScript-Syntaxen und Szenen-Referenzen auf Fehlerfreiheit.
  - **Historie & Report:** `VERSION.md` (`v0.3.2`) aktualisieren + Test-Anleitung für den ersten Probeflug ausgeben.

---

## Stufe 4: Kampf, Fitting & Inventar (Der Gameplay-Loop)
*Ziel: Du kannst dein Schiff ausrüsten, Asteroiden abbauen oder Drohnen abschießen.*

- [x] **Prompt 4.1: Fitting-Logik (`v0.4.0`)**
  - **Aufgabe:** Schiff im Server um High/Mid/Low-Slots, Energiehaushalt (Capacitor) und CPU/Powergrid-Limits erweitern. Validierung erfolgt strikt auf dem Server.
  - **Auto-Check & Debug:** KI schreibt Unit-Tests für gültige und überladene Fittings und debuggt bis alle Tests bestehen.
  - **Historie & Report:** `VERSION.md` (`v0.4.0`) aktualisieren + Report senden.

- [x] **Prompt 4.2: Waffen, Mining & Schaden (`v0.4.1`)**
  - **Aufgabe:** Zielerfassung (`LockTarget`), Laser/Projektile, Schild-/Panzerungs-/Struktur-Schaden und Zerstörung (inkl. Loot-Container-Spawn) implementieren.
  - **Auto-Check & Debug:** KI simuliert ein Gefecht im Unit-Test (Schiff A zerstört Schiff B -> Wrack spawnt) und debuggt bis `cargo test` grün ist.
  - **Historie & Report:** `VERSION.md` (`v0.4.1`) aktualisieren + Report senden.

- [x] **Prompt 4.3: Godot HUD & Fitting-Fenster (`v0.4.2`)**
  - **Aufgabe:** UI in Godot für Zielerfassung, Schild/Energie-Anzeige und das Drag-and-Drop Fitting-Menü bauen.
  - **Auto-Check & Debug:** KI baut Client & Server neu und prüft alle UI-Skripte auf Fehler.
  - **Historie & Report:** `VERSION.md` (`v0.4.2`) aktualisieren + Report senden.

---

## Stufe 5: Sektoren, Ökonomie, Persistenz & Admin-Dashboard
*Ziel: Mehrere Sonnensysteme, ein dynamischer Marktplatz, Speichern des Spielstands und volle Web-Administration.*

- [x] **Prompt 5.1: Sektoren & Area of Interest (`v0.5.0`)**
  - **Aufgabe:** Server-Welt in Sektoren (`SectorId`) aufteilen (AOI-Filterung) und Sprungtore (`JumpGate`) implementieren.
  - **Auto-Check & Debug:** KI schreibt einen Multi-Client-Test (Sektorwechsel über Sprungtor) und debuggt bis `cargo test` grün ist.
  - **Historie & Report:** `VERSION.md` (`v0.5.0`) aktualisieren + Report senden.

- [x] **Prompt 5.2: Dynamisches Markt-System & SQLite (`v0.5.1`)**
  - **Aufgabe:** Buy-/Sell-Orders auf Raumstationen (EVE-Style) implementieren und Spieler-Inventare, Kontostände und Markt-Daten in SQLite (`rusqlite`) speichern.
  - **Auto-Check & Debug:** KI schreibt einen Datenbank-Handelstest (Spieler A verkauft an Spieler B -> DB-Check) und debuggt bis `cargo test` grün ist.
  - **Historie & Report:** `VERSION.md` (`v0.5.1`) aktualisieren + Report senden.

- [x] **Prompt 5.3: Admin-Web-Dashboard & Live-Administration (`v0.5.2`)**
  - **Aufgabe:** Admin-Backend um Live-Steuerungs-Endpunkte (`GET /api/players`, `GET /api/sectors`, `POST /api/players/{id}/kick`, `POST /api/broadcast`) und eine eingebettete Web-Oberfläche (`GET /` auf `127.0.0.1:8080`) für Server-Monitoring, Spieler-Verwaltung und Markt-Einsicht erweitern.
  - **Auto-Check & Debug:** KI testet die Admin-Endpunkte (inkl. Spieler-Kick und Broadcast) automatisiert und debuggt bis `cargo test` grün ist.
  - **Historie & Report:** `VERSION.md` (`v0.5.2`) aktualisieren + Report senden.
  
- [x] **Prompt 5.4: Modding-Unterstützung & Overlay-System (`v0.5.3`)**
  - **Ziel:** Plug-and-Play-Modding für Daten (`.ron`) und 3D-Assets (`.pck`) ohne Überschreiben des Basisspiels.
  - **Umsetzung:**
  - `GameCatalog` lädt nach `assets_data/` automatisch alle Unterordner aus `mods/<mod_id>/` (inkl. `mod.ron`-Manifest mit Name, Version und Ladereihenfolge; gleiche IDs überschreiben Basiswerte, neue IDs erweitern den Katalog).
  - Godot lädt beim Start automatisch `.pck`-Pakete aus `mods/` über `ProjectSettings.load_resource_pack(...)` nach, sodass Modder eigene 3D-Schiffsmodelle (`.glb`), Shader und Icons einbinden können.
  - Admin-API (`:8080`) und Handshake-Check zeigen aktive Mods an, damit Client und Server auf gemoddeten Servern synchron laufen.
  - **Auto-Check:** Ein Beispiel-Mod unter `mods/example_mod/` fügt ein neues Schiff/Modul hinzu, das automatisch im Server-Katalog und im Godot-Fitting-Fenster erscheint.
  - **Historie & Report:** `VERSION.md` (`v0.5.3`) aktualisiert + Report senden.

- [x] **Prompt 5.5: Mouse-&-Orbit-Steuerung (`v0.5.4`)**
  - **Aufgabe:** Godot-Steuerung um eine Maus-Orbit-Kamera um das eigene Schiff (Rechtsklick-Drag = Orbit, Mausrad = Zoom) sowie Maus-Zielerfassung (Linksklick auf ein Schiff/einen Asteroiden im 3D-View = `lock_target`) erweitern; die Tastatur-Locks (`T`/`Y`) bleiben als Alternative bestehen.
  - **Auto-Check & Debug:** KI prüft alle GDScript-Skripte headless auf Fehler (`godot --headless --quit-after 300` ohne `SCRIPT ERROR`) und fährt `cargo test --workspace` unverändert nach, bis beides grün ist.
  - **Historie & Report:** `VERSION.md` (`v0.5.4`) aktualisieren + Report senden.

- [x] **Prompt 5.6: Lokalisierung DE/EN (`v0.1.5.5`)**
  - **Aufgabe:** Alle Client-UI-Texte (HUD, Fitting-Fenster, Steuerungs-Menü) **und** das Admin-Web-Dashboard in Lokalisierungstabellen auslagern: `assets_data/locales/de.json` + `en.json` (flache JSON-Objekte, namespaced `hud.*`/`fitting.*`/`controls.*`/`admin.*`), geladen über `ragespace_shared::locales` (JSON, **nicht** CSV/`TranslationServer`) und per `GET /api/locales/{lang}` auf `:8080` ausgeliefert. Mods können über `mods/<mod_id>/locales/<lang>.json` eigene Schlüssel overlayn (Merge-Regeln wie der Daten-Katalog: `(load_order, id)`, letzter gewinnt; pro Key Fallback auf Deutsch). Sprachumschaltung: OptionButton „Sprache“ im Steuerungs-Menü (Client, live + persistiert in `user://controls.cfg`) und DE/EN-Toggle oben rechts im Dashboard (`localStorage`). Server-Meldungen/-Logs bleiben bewusst Deutsch (das Wire-Protokoll trägt keine Lokalisierungscodes).
  - **Auto-Check & Debug:** KI testet headless, dass beide Sprachen ohne `SCRIPT ERROR` laden und die Umschaltung alle sichtbaren Texte aktualisiert; `cargo test --workspace` bleibt grün (inkl. `GET /api/locales/{lang}`: 200 mit Mod-Overlay-Wert, 404 für unbekannte Sprache).
  - **Historie & Report:** `VERSION.md` (`v0.1.5.5`) aktualisieren + Report senden.

- [x] **Prompt 5.7: Cruise Engine (`v0.1.5.6`)**
  - **Aufgabe:** Neue Antriebsstufe „Cruise“ (Taste `Shift+W`): Gedrückthalten lädt die Cruise Engine auf (Ladeverzögerung); danach wird die maximale Schubgeschwindigkeit um einen Boost-Faktor überschrieben. Solange Cruise aktiv ist, sind Waffen und Bergbau gesperrt (serverautoritativ); das Heck zeigt Engine-FX (Partikel/Glühen) in Cruise-Stärke. Mit `WarpToZone` kombinierbar (Sprungtor-Nutzung auch im Cruise-Boost möglich).
  - **Auto-Check & Debug:** KI schreibt Unit-Tests für Lade-/Entlade-Verzögerung und Boost-Faktor (serverautoritative Physik in `ragespace_shared`) und prüft die HUD-/FX-Anzeige headless ohne `SCRIPT ERROR`.
  - **Historie & Report:** `VERSION.md` (`v0.1.5.6`) aktualisieren + Report senden.


---

## Stufe 6: EVE-Online-Sonnensystem, Overview, HUD, Warp & Sprungportale (`v0.1.5.8` – `v0.1.6.14`)

### Verbindliche Architektur- & Design-Leitlinien (Stufe 6)
- **Zwei-Ebenen-Koordinatensystem:** Navigation, Himmelskörper, Bookmarks und `WarpPlan` strikt in `f64` Metern (`AU_M = 149_597_870_700.0`); Grid-Simulation, `ShipSnapshot` und Godot-Szenen strikt in `f32` (Floating Origin). Nie mischen. **Präzisierung (v0.1.6.36/6.8i):** Die Wire-Grenze ist die einzige erlaubte Mischstelle — der Snapshot-Wire trägt Objekt-Positionen als `position_m_f64: [f64; 3]` (absolute f64-Meter; f32 quantisiert ab ~1e8 m, ULP ≈ 16 km bei 1,5e11 m); die Bridge relativiert explizit gegen den eigenen Ursprung (`origin_m`, PackedFloat64Array) und sendet f32-relativ. Godot-Szenen/Brackets bleiben f32 (Szenenraum via `scene_position_f64()`), Übersichts-Zeilen rekonstruieren absolut f64 (Bookmark-Warp-Ziele).
- **Einheiten-Konvention:** Im Code und in `.ron`-Dateien ausschließlich Meter (`*_m`), Geschwindigkeiten in `*_mps` und Raten mit explizitem `*_per_s`-Suffix. AU wird nur in der UI-Anzeige umgerechnet.
- **Exakte EVE-Warp-Mathematik & Plan-Eigentum:**
  - Abgeleitete Raten in `[1/s]`: `k_accel_per_s = warp_speed_au_s` (`[1/s]`), `k_decel_per_s = (warp_speed_au_s / 3.0).min(2.0)` (`[1/s]`), `v_max_mps = warp_speed_au_s * AU_M`.
  - Austritt & Terminierung: `MAX_WARP_DROPOUT_MPS = 100.0`, `v_dropout_mps = (max_subwarp_speed_mps * 0.5).min(MAX_WARP_DROPOUT_MPS)`, `exit_radius_m = (v_dropout_mps / k_decel_per_s).max(min_exit_radius_m)`.
  - Beschleunigung: `v(t) = v_max_mps * (1 - exp(-k_a * t))`, Strecke `d_accel(t) = v_max_mps * (t - (1 - exp(-k_a * t)) / k_a)`.
  - Abbremsung (Invariante `v(r) = k_decel_per_s * r`): `r(t_d) = (v_peak_mps / k_d) * exp(-k_d * t_d)` bis `r <= exit_radius_m`.
  - Regime-Entscheidung: Für `distance_m >= d_full` (`v_full_mps = 0.999 * v_max_mps`) gilt `Cruising` + `Decelerating`; für `distance_m < d_full` (Kurzstrecke `< 3 AU`) löst eine monotone 64-Schritt-Bisektion über `v_peak_mps ∈ (v_dropout_mps, v_full_mps]` die Gleichung `d_accel(v_peak) + v_peak / k_d == distance_m` (`t_cruise_s = 0.0`).
  - **Eigentum:** Nur der Server berechnet `WarpPlan` und sendet `ServerMessage::WarpState`; der Client interpoliert nur HUD/Visuals.
- **Grid-Anker-Modus, Radien & DeepSpace-AOI:**
  - `Star` ist kein Warp-Anker (`grid_radius_m = 0.0`).
  - `GridAnchorMode::Centered` (`grid_radius_m > radius_m + 1_000.0`): `Stargate` `5_000.0 m`, `Station` `10_000.0 m` (Hauptstation `25_000.0 m`), `Beacon` `20_000.0 m`, `AsteroidBelt` `25_000.0 m` (dicht `50_000.0 m`).
  - `GridAnchorMode::Surface` (`grid_radius_m` darf `< radius_m` sein): `Planet` & `Moon` erhalten beide `Surface`-Anker (`grid_radius_m = 30_000.0 m` außerhalb `min_standoff_m`).
  - `DeepSpace` ist kein Katalog-Objekt, sondern serverseitiger Fallback (`DEEP_SPACE_GRID_RADIUS_M = 50_000.0 m` < `MIN_WARP_DISTANCE_M = 150_000.0 m`). AOI im DeepSpace bleibt distanzbasiert (`50_000.0 m`).
- **Winkelskala & Spielbare Körper-Radien:** Planeten `≤ 5_000_000.0 m`, Monde `≤ 800_000.0 m`, Sonne `120_000_000.0 m`; komprimierte Orbit-Distanzen (`0,05 – 1,2 AU`) + `min_angular_rad` Floor (`0.0045 rad` Planeten, `0.012 rad` Sonne) im Sky-Renderer.
- **Godot-4.8-Regeln & Prompt-Größenlimit:** Kein `class_name`; `add_child()` vor `global_position`; `GPUParticles3D.amount >= 1`; ACES + `glow_hdr_threshold > 1.2`. Pro Prompt max. 1 Crate primär, ≤ ~350 neue Zeilen, ≤ 8 Tests, ≤ 3 `.gd`.
- **4-Takt-Abschluss pro Prompt:** `cargo fmt/check/clippy/test` + `./scripts/check_gdextension.sh` + `godot --headless --path godot --quit-after 300` + Update von `VERSION.md` & `ROADMAP.md`.

### Phase A: Fundament, Katalog, Renderer & Grid-Partition (`v0.1.5.8` – `v0.1.6.6`)

- [x] **Prompt 6.0a: Welt-Modell-Typen, Grid-Anker & Validierung (`v0.1.5.8`)**
  - **Ziel:** Reine Datenverträge und `f64`-Exklusionsgeometrie in `ragespace_shared::space` ohne Server-Änderung (`AU_M`, `DEFAULT_GRID_RADIUS_M = 25_000.0`, `MIN_WARP_DISTANCE_M = 150_000.0`, `DEEP_SPACE_GRID_RADIUS_M = 50_000.0`, `TargetRef`, `GridAnchorMode::Centered | Surface`, `SpaceObject`, `min_standoff_m`, `grid_center_m`, `clamp_outside_exclusion`, `validate_space`).
  - **Auto-Check:** ~8 Unit-Tests; alle 144+ Workspace-Tests unverändert grün; 4-Takt-Abschluss.

- [x] **Prompt 6.0b: EVE-Warp-Mathematik als reines Modul (`v0.1.5.9`)**
  - **Ziel:** Deterministischer EVE-Warp-Solver in `ragespace_shared::warp` (`WarpProfile`, `WarpPlan::new` mit `DistanceBelowMin`-Prüfung und 1D-`v_peak_mps`-Solver für Kurzstrecken `< 3 AU`, `WarpPlan::sample(elapsed_s) -> WarpSample`, Decel-Invariante `v = k_decel_per_s * r` bis `exit_radius_m`).
  - **Auto-Check:** 8 Unit-Tests inkl. selbst-abgeleiteter Golden Values, Stetigkeit & Decel-Invariante; 4-Takt-Abschluss.

- [x] **Prompt 6.0c.1: `WarpMode`-Konfiguration (`v0.1.6.0`)**
  - **Ziel:** `WarpMode { Instant, Timed }` (Default `Instant`) in `ServerRunConfig` + Env `RAGESPACE_WARP_MODE`.
  - **Auto-Check:** Config- & Env-Tests; alle bestehenden Tests grün; 4-Takt-Abschluss.

- [x] **Prompt 6.0c.2: Katalog-Umstellung & `validate_space` (`v0.1.6.1`)**
  - **Ziel:** `sol_alpha.ron` und `tau_ceti.ron` um `SpaceObject`-Liste erweitern, `validate_space` in `GameCatalog::load` verdrahten, `GET /api/space` bereitstellen.
  - **Auto-Check:** Katalog- & Validierungs-Tests, `sector_aoi`/`cruise_uebersteht_warp` grün; 4-Takt-Abschluss.

- [x] **Prompt 6.1a.1: Vollständiges Sonnensystem `sol_alpha.ron` (`v0.1.6.2`)**
  - **Ziel:** `sol_alpha.ron` mit Sonne, 4 Planeten (`Surface`-Anker), 7 Monden (`Surface`-Anker), 3 Gürteln und 2 Toren im komprimierten EVE-Maßstab (`0,05–1,2 AU`) befüllen.
  - **Auto-Check:** Katalog-Validierung & Positionstests; 4-Takt-Abschluss.

- [x] **Prompt 6.1a.2: Nachbarsystem `sirius_prime.ron` & Client-Bridge (`v0.1.6.3`)**
  - **Ziel:** `sirius_prime.ron` anlegen und `network.get_space_objects() -> VarArray` in `ragespace_client` bereitstellen.
  - **Auto-Check:** Bridge-Test, `cargo build -p ragespace_client`, `./scripts/check_gdextension.sh`, Headless; 4-Takt-Abschluss.

- [x] **Prompt 6.1b: Sky-projizierter Himmelskörper-Renderer & Starfield (`v0.1.6.4`)**
  - **Ziel:** `celestial_renderer.gd` (Tangenten-Projektion `R_render = D_render * R / sqrt(d^2 - R^2)` + `min_angular_rad` Floor), `starfield.gd` (sky-projiziert) und `space_environment.gd` (ACES + HDR-Glow + `PCFSoft`).
  - **Auto-Check:** Headless (`0 ERROR:` / `0 SCRIPT ERROR`), Winkelgrößen-Monotonie; 4-Takt-Abschluss.

- [x] **Prompt 6.1c: PBR-Platzhalter-Szenen & Gürtel-Rendering (`v0.1.6.5`)**
  - **Ziel:** 4 austauschbare PBR-Platzhalter (`station`, `stargate`, `tradelane_ring`, `beacon`) und `MultiMeshInstance3D`-Gürtel an `SpaceObject.position_m` koppeln.
  - **Auto-Check:** Headless (`0 ERROR:`), Spawn-Stichprobe; 4-Takt-Abschluss.

- [x] **Prompt 6.4a: Objekt-abgeleitete Grids & distanzbasierte DeepSpace-AOI (`v0.1.6.6`)**
  - **Ziel:** `grid_id` aus Nähe zu `SpaceObject`-Ankern (mit Hysterese) ableiten und distanzbasierte AOI (`50 km` im DeepSpace) aktivieren.
  - **Detail-Spezifikation — Grid-Ableitung (`crates/ragespace_shared/src/grid.rs`, neu, < 450 Zeilen, rein `f64`):**
    - `resolve_grid(pos_m: DVec3, anchors: &[&SpaceObject], current_grid: Option<&str>) -> GridAssignment { grid_id, anchor_id }` — Kandidaten: alle `SpaceObject`s des Systems mit `grid_radius_m > 0` (Sterne ausgeschlossen), Distanz zu `grid_center_m()`.
    - **Hysterese:** Eintritt in ein Grid bei `d <= grid_radius_m`; Austritt erst bei `d > grid_radius_m + GRID_HYSTERESIS_M` (`GRID_HYSTERESIS_M: f64 = 2_500.0`, fixe Konstante) — kein Flapping bei Oszillation an der Grid-Grenze.
    - Determinismus: nächster Anker gewinnt, bei Gleichstand ID-lexikographisch. Kein Kandidat ⇒ DeepSpace (`DEEP_SPACE_GRID_ID = "deepspace"`).
  - **Detail-Spezifikation — Server-Runtime (`crates/ragespace_server/src/grid_state.rs`, neu, < 450 Zeilen):**
    - Pro Tick Grid-Zuordnung je Schiff in `net.rs` aktualisieren; Positionsübergabe f32-Physik -> `f64` als explizite, dokumentierte Floating-Origin-Transformation (Zwei-Ebenen-Regel).
    - Asteroiden & Wracks erhalten beim Spawn ihre `grid_id` (nächster Anker an der Spawn-Position, ohne Hysterese).
    - **Snapshot-Filter umstellen:** Sichtbarkeit = gleiches `grid_id` ODER (beide DeepSpace UND Distanz `<= DEEP_SPACE_GRID_RADIUS_M` = 50 km); Zuschauer-Grid = Grid des Empfängers.
    - `WorldSnapshot` erhält Feld `grid_id: String` (Grid des Empfängers) ⇒ **Wire-Format-Änderung: `PROTOCOL_ID`-Bump `1` -> `2`** inkl. Anpassung des Change-Detector-Tests.
    - `warp_to_zone`/`activate_stargate` bleiben bis 6.8 zone-basiert (Dual-Track-Auflösung wie in `sol_alpha.ron` dokumentiert); nach explizitem Warp wird das Grid aus der neuen Position neu abgeleitet. Die Grid-Übergangsanbindung für Timed-Warp liefert 6.8 auf Basis dieser Auflösung.
  - **Detail-Spezifikation — Client-Bridge (`crates/ragespace_client`, `godot/scenes/main.gd`):**
    - `grid_id` aus dem Snapshot-Dictionary durchreichen (analog `system_id`/`zone_id`) und im Client halten (Debug-Output/State), ohne UI-Änderung.
  - **Auto-Check:** AOI-Filter- & Hysterese-Tests (kein Flapping: Oszillation an der Grenzlinie hält das Grid), Grid-Zuordnungs-Tests (Eintritt/Austritt/DeepSpace/Tie-Break), `sector_aoi.rs` auf den Grid-Filter adaptieren, `PROTOCOL_ID`-Test auf `2`; alle Workspace-Tests grün; 4-Takt-Abschluss.

### Phase B: Gameplay-Systeme & Abnahme (`v0.1.6.7` – `v0.1.6.14`)
> **⚠️ Hinweis zur Informationslage & Ausarbeitung:** **Prompt 6.4a ist abgeschlossen** — die zuvor gesammelte Informationslage (bestehende UI-Nodes, Netzwerk-Payloads, Ship-Snapshots und Grid-Übergänge aus Phase A) steht für die Umsetzung bereit. Für **6.6**, **6.7** und **6.8** liegt die ausgearbeitete Detail-Spezifikation bereits vor (siehe Unterpunkte); **6.9** und **6.10** werden vor ihrer Umsetzung präzise in Einzelschritte und Akzeptanzkriterien aufgeschlüsselt.

- [x] **6.6 Overview** *(Grobziel: `TargetRef`-Umstellung, Spalten, Filter-Tabs, Rechtsklick-Kontextmenü & Session-Bookmarks — umgesetzt in v0.1.6.7; nur Ziel-Lock & Session-Bookmarks live, weitere Aktionen disabled mit `(demnächst)`)*
  - **Detail-Spezifikation — Daten-Zusammenführung (`godot/scripts/overview_model.gd`, < 450 Zeilen):**
    - Kombiniert systemweite `SpaceObject`s (`network.get_space_objects()` gefiltert auf aktives `system_id`) und lokale Grid-Entitäten aus dem Server-Snapshot.
    - Exakte `f64`-Distanzberechnung (`my_world_pos_f64` vs. Ziel) mit dynamischer Einheitenformatierung in **fester Auswertungsreihenfolge** (erst `AU`, dann `km`, dann `m` — keine Schwellen-Lücken): `>= 0,1 AU` -> `AU`, `>= 10.000 m` -> `km`, darunter -> `m`.
    - Anti-Jitter-Sortierung: Telemetrie-Werte (`Distanz`, `Geschwindigkeit`) laufen mit `5–10 Hz`, Zeilen-Neusortierung nur alle `0,5–1,0 s` und pausiert bei Maus-Hover oder offenem Kontextmenü.
  - **Detail-Spezifikation — Filter-Tabs & Spalten:**
    - 4 Preset-Tabs: `Alle / All`, `Kampf / Combat`, `Mining`, `Navigation / Warp`.
    - Sortierbare Spalten: `Icon / Bracket-Symbol`, `Distanz` (Standard: aufsteigend), `Name`, `Typ`, `Geschwindigkeit (m/s)`.
  - **Detail-Spezifikation — Interaktion, Selected-Item-Box & Rechtsklick-Kontextmenü (`godot/scripts/overview_panel.gd`, < 450 Zeilen):**
    - **Selected-Item-Box** direkt über dem Overview mit aktivem Ziel-Namen, Distanz und Schnell-Buttons (`Align`, `Warp / Approach`, `Orbit`, `Keep at Range`, `Lock`, `Jump`).
    - **Linksklick:** Zielauswahl + Highlight des 3D-Raum-Brackets; **Doppelklick:** Standard-Aktion (`Approach` im Grid `< 150 km`, sonst `Warp to 0 km`).
    - **Rechtsklick-Kontextmenü:**
      - Im Grid (`< 150 km`): `Annähern (Approach)`, `Umkreisen (Orbit: 500 m, 1 km, 2,5 km, 5 km, 10 km, 20 km)`, `Auf Abstand halten (Keep at Range: 1 km, 2,5 km, 5 km, 10 km, 20 km)`, `Ziel aufschalten (Lock Target)`, bei `Stargate` (`<= 2.500 m`) `Springen (Jump)`, bei `Station` (`<= 2.500 m`) `Andocken (Dock)`.
      - Außerhalb des Grids (`>= 150 km`): `Warp auf 0 km`, `Warp auf Abstand (10 / 20 / 30 / 50 / 70 / 100 km)`, `Ausrichten auf (Align To)`.
    - Die Distanz-Gates (`<= 2.500 m` für `Jump`/`Dock`) sind reine Client-UI-Vorbedingungen; die serverautoritative Prüfung (z. B. `warp_to_zone`) bleibt unverändert maßgeblich.
  - **Detail-Spezifikation — 3D-Raum-Brackets (`godot/scripts/space_brackets.gd`, < 450 Zeilen) & DE/EN-Locales (`assets_data/locales/`):**
    - Bidirektionale 3D->2D-Projektion (`camera.unproject_position`) für gefilterte Overview-Ziele inkl. Auswahl-Highlight und Klick-Selektion im 3D-Viewport; vollständige `OVERVIEW_*`-Übersetzungen in Deutsch (`de`) und Englisch (`en`) als neue Schlüssel in den bestehenden Lokalisierungstabellen `assets_data/locales/de.json` + `en.json` (Ladepfad wie Prompt 5.6 über `ragespace_shared::locales`, **nicht** `TranslationServer`, Mod-Overlay-fähig).
  - [x] **6.6a UX-Nacharbeit (v0.1.6.10):** bewegliches Fenster (Drag-Leiste über dem eingebrannten Titelbalken; erster Drag switcht Anker CENTER→TOP_LEFT, ohne Sprung), funktionierende Pin/Close-Overlay-Buttons über den eingebrannten Icons (Boxen an `overview_frame.png` gemessen; Pin deaktiviert Drag + Tint), Resize-Grip unten-rechts (Clamp 400×360–900×800, Frame-Art skaliert proportional mit), feste Zeilen-Spalten + `clip_text` (kein Überstehen mehr über den rechten Rahmen), In-Place-Zeilen-Refresh + Distanz-Quantisierung + 2-s-Re-Sort-Intervall (kein Flackern/Jitter mehr). Neu `godot/scripts/overview_window_chrome.gd`.
  - [x] **6.6b Fenster-Geometrie-Nacharbeit (v0.1.6.11):** Default-Platzierung beim Öffnen (rechter Rand 1 % vom Viewport-Rand, Oberkante 10 % unter der Oberkante, Startgröße 500×541 — manuelle Geometrie der letzten Öffnung endet hier), Pin als sessionweiter Fix-State in Viewport-% (beim Öffnen und bei Viewport-Resizes exakt wiederhergestellt; Pin sperrt jetzt auch den Resize-Grip; Unpin gibt die freie Default-Platzierung wieder frei), Viewport-Resize folgt Formel bzw. Fix-State proportional (manuelle Drag/Resize-Geometrie bleibt pixel-stabil in der aktuellen Öffnung), Chrome-Selbsttest als Coroutine-Szenario erweitert (Goldwerte + Live-Platzierung + Drag/Pin/Unpin-Zyklus, 16 Checks).
    - **Follow-up (Datei-Split + prozeduraler Rahmen, v0.1.6.11):** Selbst-Test-Block in `godot/scripts/overview_window_chrome_selftest.gd` ausgelagert (`overview_window_chrome.gd` 538→443 Zeilen, alle Übersicht-Dateien < 450); PNG-Fenster-Rahmen (STRETCH_SCALE-Verzerrung beim Resize/Drag) durch prozeduralen StyleBoxFlat-Rahmen ersetzt — neu `godot/scripts/overview_frame_builder.gd` (festes 44-px-Titelband, cyanfarbene Kanten `#276f9b`, Eckwinkel-Akzente `#7fd4ff`; Gate `USE_FRAME_ASSET := false` in `overview_panel.gd`, Asset-Zweig bleibt für den SVG-Nachfolger); Chrome-Anpassung (Buttons 📌/✕ 28×24 rechts im Band, `margin_top` fix 52) + Selbst-Test um 5 Prozedural-Checks erweitert (21 total, Ausgabeformat stabil).
  - [x] **6.6c Overview-Fenster-Rahmen auf `ui.svg` (v0.1.6.16):** Den prozeduralen StyleBoxFlat-Rahmen (`overview_frame_builder.gd`) durch das SVG-Asset ersetzen — **umgesetzt:** SVG nach `godot/assets/ui/overview_frame.svg` verschoben (res://-Import; ein Headless-Editor-Lauf erzeugt `.import` + `.ctex` — ein reiner Spiel-Lauf importiert nicht), Gate `USE_FRAME_ASSET := true` + `FRAME_PATH` in `overview_panel.gd`, AtlasTexture-Crop `FRAME_REGION` + `STRETCH_SCALE`. **Bugfix:** Die TextureRect wurde nie geparentet (verwaist ⇒ Rahmen unsichtbar + RID-/Textur-Leak beim Beenden) — jetzt `_panel_box.add_child(rect)` + `MOUSE_FILTER_IGNORE` + FULL_RECT-Preset (Builder-Muster: add_child vor Offsets). Chrome-Selbsttest: Szenario 5 fährt eine synthetische zweite Instanz (`CHROME.new()` + `build(..., false)`, unabhängig vom Asset-Pfad), neues Szenario 6 prüft den Asset-Pfad (Strip = `TITLE_BAND_FRAC`×Höhe, Pin/Close im Band) mit sichtbarem Hinweis bei Überspringen; Godot-4.8-Gotcha: `get_theme_constant_override` existiert nicht (→ `get_theme_constant`). Headless-Gates grün (0 ERROR, keine Leaks).
  - [x] **6.6d Spalten-, Scroll- & Mausrad-Nacharbeit (v0.1.6.16):** Proportionale Spaltenbreiten in `overview_row_list.gd` statt fixer px (`COL_GLYPH_FRAC` 0.06 / `COL_DIST_FRAC` 0.19 / `COL_TYPE_FRAC` 0.15 / `COL_SPEED_FRAC` 0.13, `COL_DIST_MIN_W` 56 px, `COL_SEP` 4 px): `static column_widths(avail)` als Single Source of Truth (Name federt, Summe = avail − 4×COL_SEP), Signal `columns_resized(avail)` + `_relayout_columns()` auf `resized` teilt die Breite mit der Kopfzeile, Zeilenbau nutzt dieselbe Funktion (HBox-Separation). Mausrad-Clamping in `main.gd` über `overview_panel.window_rect()`: Zeiger über dem Panel ⇒ Event bewusst nicht konsumiert (die ScrollContainer-Kette scrollt), sonst Zoom/Throttle. Locale-Key `hud.tactical_locked` (de „GESPERRT" / en „LOCKED" + `cockpit_locale_fallback.gd`). Selbst-Test + Headless-Gates grün.
  - [x] **6.6e Zeilen-Überstand-Fix + Rahmen-Diagnose (v0.1.6.19):** Manueller Befund nach 6.6c/6.6d: Zeilen überstanden den rechten Fensterrand, SVG-Rahmen im Fensterlauf nicht sichtbar. `column_widths()` erhält harte Obergrenze (bei Überlauf proportional skalieren, `k = avail/total` — die Spaltensumme kann `avail` nie überschreiten, auch nicht bei `COL_DIST_MIN_W`-Klemmung auf schmaler Breite); `_relayout_columns()` setzt `row_panel.custom_minimum_size.x = size.x` (veraltete Erzeugungs-Minima können nicht mehr überstehen); `scroll.clip_contents = true`; `push_warning`-Diagnose im `_build_frame`-Fallback (fehlender SVG-Import ⇒ Hinweis `--import`). Gates grün (beide Overview-Selftests 0, Headless 0 ERROR, Rust 0-Diff). Offen (manuell): Rahmen-Sichtbarkeit im Fensterlauf — falls weiterhin unsichtbar, Output nach dem Warning prüfen.
  - [x] **6.6f Tooltip-Nacharbeit (v0.1.6.21):** Styled Tooltips für die Schnellaktions-Buttons der Auswahl-Box — neuer gemeinsamer Helper `godot/scripts/tooltip_style.gd` (57 Zeilen: `StyleBoxFlat`-Fläche `#1d2c3a`, 1-px-Rand `#8ce4ff`, Ecken 2, Abstände 6; `make_stylebox()`/`apply(target, font_size)`/`binding_hint(action)` mit idempotem `CONTROLS.ensure_loaded()`), verdrahtet in `overview_panel.gd` (`tooltip_text` = Aktions-Name, „ [T]“ nur bei „Ziel aufschalten“ via echter `target_nearest`-Bindung — nie leere Klammern; Schriftgröße live via `get_theme_font_size("font_size")`). Chrome-Selbsttest-Szenario 7: Helper-Konstanten, StyleBox-Vertrag, `tooltip_panel`-Override je Button, `tooltip_label` == Panel-Schriftgröße (beide Overview-Selftests Fehler: 0, Headless 0 ERROR, Rust 0-Diff). **Offen:** `overview_panel.gd` steht nach Kommentar-Kompression (Assistent) exakt auf dem 450-Limit (kein Puffer) — Split-Follow-up empfohlen (Präzedenz 6.6b/v0.1.6.11).
  - [x] **6.6g Rahmen-Nacharbeit (v0.1.6.22):** SVG-Rahmen verworfen; der Uebersichts-Rahmen traegt jetzt den ZIELENSENSOREN-Look (Flaeche `#155382` @ 58 %, 1-px-Rand `#29c5ff`, Radius 4, Eckwinkel entfernt) — `overview_frame_builder.gd` 101 → 70 Z., `overview_panel.gd` 450 → 407 Z. (SVG-Zweig + Diagnose raus, Titelzeile immer sichtbar, Marge 52 fix); `overview_frame.svg` + `.import` per git rm geloescht. Selftests 0 Fehler, Headless 0 ERROR, Rust 0-Diff.
  - [x] **6.6h User-Bugliste-Panel-Fixes (v0.1.6.24):** Sechs User-Meldungen zum Uebersichtspanel — (1) Tabelle skaliert frei mit der Fensterbreite (`overview_row_list.gd`: Feedback-Loop `row_panel.custom_minimum_size.x = size.x` entfernt). (2)+(3) Fenster bleibt im Viewport und rastet am rechten Rand ein (`overview_window_chrome.gd`: `_move_panel_box_clamped()` clamt Drag-Ziele gegen den Viewport; `EDGE_SNAP_PX := 10.0` Snap bei Rechts-Abstand 0..10 px; pure Helper `_clamp_resize_target()` clampt Resize-Ziele auf die Viewport-Grenzen, Floor auf ganze Pixel). (4) Distanzwerte aktualisieren nur alle 0,5 s (`overview_model.gd`: `DIST_REFRESH_MS := 500` + `_dist_cache`/`_last_dist_ms`-Throttling in `_make_row()`, Variante A). (5) Pin/✕ end-to-end (`overview_window_chrome.gd`: `_make_icon_button()` mit explizitem `MOUSE_FILTER_STOP`, Strip/Grip ebenso; Chrome-Selbsttest-Szenario 9: Pin fixiert/entfixiert + ✕ schliesst per `pressed.emit()`, Szenario 8: Drag-Clamp/Snap live + Resize-Clamp pure). (6) Server startet ohne Default-Asteroidenfeld (Rust: `ServerRunConfig.default_asteroid_field` — Produktion `false` ⇒ `CombatWorld::new()`, 13 Test-/Init-Stellen pinnen `true`; `combat.rs` unveraendert). Gates: Rust 0 Warnungen, beide Overview-Selftests `Fehler: 0`, Headless 0 ERROR, Doctor OK. **Offen (manuell):** Fenster-Lauf (Rechts-Snap, 0,5-s-Refresh, keine Asteroiden-Zeilen).
- [x] **6.7 Cockpit-HUD & Tactical-Radar** *(Grobziel: 3D-Tactical-Entfernungsringe/Vektoren + zentrales EVE-Schiff-HUD für Schild/Armor/Hull, Capacitor & Modul-Rack — Detail-Spezifikation liegt vor (siehe Unterpunkte))*
  - [x] **Cockpit-Kern umgesetzt (v0.1.6.12):** `godot/scripts/cockpit_hud.gd` (449 Zeilen, `CanvasLayer`) — Konsolen-Gerüst über `ui2.png` (keep-aspect-covered, resize-aware), 5 Steps-Look-Zustandsbalken (SHO/ARM/HUL links, PWR/SYS rechts; Segmentzahl aus `max_*_hp`, Hull-Pulse < 25 % via `modulate`-Sinus), 6 Modul-Rack-Alignments-Platten auf gemessenen `SLOT_RECTS`, Velocity-/Thrust-Zentrum (`cruise_state`-Mapping), Target-Sensors-Panel (f64-Distanz mit 6.6-Quantisierung); verdrahtet in `main.gd` (`HudCanvas`, `feed_snapshot(snapshot, own_entity_id, throttle)`, `reset()`); 19 neue `hud.*`-Locales (de/en-JSON + `cockpit_locale_fallback.gd`), `format_utils.gd`. Godot-4.8-Gotcha: `TextureProgressBar` ohne `show_percentage`/`texture_background` (→ `texture_under`). **Offen (Nacharbeit):** `tactical_overlay.gd` (Entfernungsringe/Vektoren) + Rack-Status-Text mit Server-Fitting-Spiegel.
  - [x] **Vektor-Konsole-Nacharbeit (v0.1.6.13):** HUD rendert auf `godot/assets/ui/hud_console.svg` (ViewBox 1040×116, `res://`-Import via `ResourceLoader`, STRETCH_SCALE) statt `ui2.png` — `console_rect()` als pure Funktion (62 % Viewport-Breite, Höhe aus dem SVG-Aspekt, unten zentriert), `_relayout` transformiert Trapz-Regionen (Sicherheitsrechtecke 260,28/650,28,130,43 + Hauptpanel 401,10,238,63) und die 6 Slot-Platten (148..773 × 83, 119×27) 1:1 mit Scale `s`; Schrifte skalieren mit `s` (Clamp ≥ 8 px) + Anti-Jitter-Mindestbreite. Palette = SVG-Hex (`#29c5ff`/`#8ce4ff`/`#9be8ff`/`#155382`@58 %, Text `#d8ecf8`, Warn `#ff9a3c`, Gut `#7ce87c`). SHO/ARM/HUL mit echten Werten + %-Anzeige; PWR/SYS Platzhalter „(demnächst)" via bestehendem Key `overview.action_soon` (keine neuen Locales). Dateilimit-Split: `godot/scripts/cockpit_sensors.gd` (Sensors-Panel, fixe px, f64-Quantisierung 50 m/5 km, ungetypter `_hud`-Referenz statt Preload-Zirkel) + `godot/scripts/cockpit_hud_selftest.gd` (Env `RAGESPACE_HUD_SELFTEST`, 15 Checks: SVG-Messwerte, Goldwerte 1190,4/364,8 @ 1920×1080, Palette, Import 1040×116, Live-Layout; `[HUD-SELFTEST] Fehler: 0`). Gotcha: `:=` leitet bei ungetypten Member-Referenzen (Variant) keinen Typ ab — explizite `Label`/`Control`-Annotationen nötig. Offen bleibt wie oben: `tactical_overlay.gd` + Rack-Status-Text mit Server-Fitting-Spiegel.
  - **Entscheidung PWR/SYS-Zeile (27.12., im Rahmen v0.1.6.13): Variante A — reiner Platzhalter „(demnächst)".** Die Godot-Bridge exportiert den Schiffs-Capacitor nicht pro Schiff (`crates/ragespace_client/src/godot_bridge.rs` verwirft `FittingResult.stats`; vorhanden sind nur `fitting.rs` `capacitor_used_gj`/`max_gj` intern), daher wären Live-Werte (PWR = Throttle, SYS = `cruise_state`-Ableitung) erfunden. Konsistent mit der 6.6-Konvention (UI vollständig, No-op mit `(demnächst)`). **Rust-Nachtrag (später, eigener Prompt): Capacitor-Export über `godot_bridge.rs` (Felder `capacitor_used_gj`/`capacitor_max_gj` im Ship-Snapshot; `PROTOCOL_ID`-Bump nur falls Payload sich ändert), danach PWR/SYS auf Live-Werte umstellen.** SHO/ARM/HUL links bekommen in v0.1.6.13 echte Werte + %-Anzeige (vorhandene Snapshot-Felder `shield_hp`/`armor`/`hull`).
  - [x] **Status-Balken-Layout-Fix (v0.1.6.17, 6.7c):** SHO/ARM/HUL passen vollständig in die linke SVG-Trapez-Region — `_bar_column()` mit `dense`-Flag (Separation 1, Font-Basis 10, Balken-Min 20×8) für die 3-zeilige linke Spalte; rechte Spalte unverändert. Manueller Sicht-Befund war die Ursache (HUL überstand die Region).
  - [x] **6.7b HUD-Follow-up (v0.1.6.18):** Legacy-`StatusPanel`/`InfoLabel` ausgeblendet (`visible = false` in `main.tscn`, `main.gd` unangetastet — `@onready`-Refs bleiben intakt); Konsolen-Unterrand-Marge `CONSOLE_BOTTOM_MARGIN_FRAC := 0.02` in `console_rect()` (y ≈ 925,6 @1920×1080, vorher bündig); Sensors-Panel startet im Leerzustand (`build()` endet mit `clear()`); Selbst-Test auf 16 Checks erweitert (Marge-Goldwert + Sensors-Sichtbarkeit). Kein Rusteingriff.
  - [x] **Tactical-Radar umgesetzt (v0.1.6.25):** `godot/scripts/tactical_overlay.gd` (206 Z.) — Distanzringe + gepunktete Zielvektoren + Distanz-Labels (`format_utils`) für die Bracket-Ziele des Übersichtspanels; Ring-Radius logarithmisch geklemmt (pure Funktion `ring_radius_px()`, [20, 180] px), Anti-Flicker-Quantisierung (50 m/5 km) + Redraw-Gate; in `main.gd` **vor** `space_brackets` eingehängt (Ringe unter den Klammern), Default AN, Toggle per Aktion `hud_tactical` (Taste **N**, rebindingfähig als „Tactical-Radar ein/aus" im Steuerungs-Menü; `controls_config.gd` netto 448 Z. über Kommentar-Kompression). Locales: `controls.action.hud_tactical` + `hud.tactical_range` (de/en-JSON + `cockpit_locale_fallback.gd`, Parität). Selbst-Test `[TACTICAL-SELFTEST] Fehler: 0` (10 Checks inkl. Startzustand-Vertrag). Godot-4.8-Gotcha: `draw_string()` = `(font, pos, text, alignment, width, font_size, modulate)`. **Offen (manuell):** N-Toggle + Rebinding im Fenster-Lauf.
  - **📌 HUD-Assets (Eingang 27.12.): `assets_data/ui/hud/ui.png` + `ui2.png`** (1344×756, RGBA, ~94 % transparent, Inhalt nur unteres Drittel y 640–745 / x 301–1048: Konsole mit 6 Modul-Slots + zentralem Panel, bewusst ohne Füllstände/Text). **Basis-Variante: `ui2.png`** (Cyan-Akzente deckungsgleich mit der Referenz); `ui.png` bleibt als dunkle Variante archiviert. Hinweis: ComfyUI-Bucket 1344×756 statt 1920×1080 — beim Rendern auf Viewport-Skalierung setzen (`stretch_mode`), nicht hart hochskalieren.
  - **Detail-Spezifikation — Cockpit-HUD-Gerüst (`godot/scripts/cockpit_hud.gd`, neu, < 450 Zeilen, `CanvasLayer`):**
    - **Node-Baum:** `HudCanvas (CanvasLayer)` → `ConsoleBg (TextureRect, ui2.png, stretch_mode = 2 (keep aspect covered), anchors bottom-wide)`; darüber prozedurale `Control`-Panels (NinePatch aus Godot-Primitiven oder `StyleBoxFlat` mit abgeschrägten Ecken via `SegmentedRectangle`/`Polygon2D`), **keine** weiteren PNG-Layer.
    - **Farbwerte (aus `ui2.png` extrahiert, als `const`-Theme-Palette):** Panel-Füllung `#00305F` @ ~35 % Deckkraft; Akzent-Lines `#18A8D8`/`#18C0E8`; Sekundär-Glow `#0078A8`; Text Basis `#D8ECF8`, Warn `#FF9A3C`, Gut `#7CE87C`.
    - **Zustands-Balken:** `TextureProgressBar` im Steps-Modus (SHO/ARM/HUL links unter der Konsole, PWR/SYS rechts), Segment-Anzahl pro Typ aus `ShipTemplate`/`ShipSnapshot` (`max_shield_hp` etc.), Füllung live aus dem Snapshot, Pulse bei `hull_hp < 25 %` über `ShaderMaterial` (`sin(Time)` auf Emission, HDR > 1,2 bei ACES — Pattern wie `procedural_structures.gd`).
    - **Modul-Rack:** 6 Slots werden **1:1 auf die Konsolen-Slots des PNG gelegt** (Positionen aus x 301–1048 / y 640–745 abgeleitet, Konstanten im Skript); Slot-Inhalt = Name/Kürzel + Status (`READY`/`ACTIVE`/`COOLDOWN`) aus dem Fitting-State, Icons optional prozedural (`Polygon2D`-Silhouetten) bis Asset-Nachlieferung.
    - **Velocity-Zentrum:** `VELOCITY`-Wert (`m/s`, Einheitenformatierung wie 6.6: `m/s`/`km/s`/`AU/s`) + `THRUST`-%/Statuszeile (`AFTERBURNER READY` analog Cruise-Phase aus `ShipSnapshot.cruise_state`) über der Konsole.
    - **Targeted-Sensors-Panel (oben links, prozedural):** Zielname, Distanz (`f64`-Berechnung wie 6.6), Schild-/Struktur-Balken des Ziels aus dem Snapshot; Theme/Schrift: schmale Technologieschrift (z. B. Rajdhani, OFL) mit `OutlineColor`.
    - **Locales:** alle Texte als `HUD_*`-Schlüssel in `assets_data/locales/de.json` + `en.json` (Ladepfad wie 5.6/6.6, Mod-Overlay-fähig).
  - **Detail-Spezifikation — Tactical-Radar/Entfernungsringe (`godot/scripts/tactical_overlay.gd`, neu, < 450 Zeilen):**
    - 3D-Entfernungsringe + Zielvektoren (wie 6.6-Brackets, aber ringbasiert) für aktive Locks/Overview-Ziele; `unproject_position`-Projektion, DE/EN via `HUD_*`-Locales.
- [x] **6.8 Warp-Mechanik** *(Grobziel: Server-Timed-Warp mit Align-Vorbedingung, `PROTOCOL_ID`-Bump, Drop-out/Surface-Bounce, Warp-Tunnel-Visuals & Bookmark-Warp — Detail-Spezifikation liegt vor; Umsetzung freigeschaltet)*
  - **Schnitt in drei Inkrementen (festgelegt 28.12., Entscheidung Nutzer — kleine Reviews, rollbacksicher, jedes Inkrement einzeln abnahmefaehig):**
    - [x] **6.8a Wire & Skeleton (`v0.1.6.26`):** `PROTOCOL_ID` 2→3 + Change-Detector; `messages.rs` Anhaengereg (Client 11/12/13 `WarpToCommand`/`AlignToCommand`/`CancelWarpCommand`, Server `WarpTelemetry` Index 7 mit eigenem ehrlichem `WarpTelemetryPhase`-Wire-Enum — kein verlustbehaftetes `WarpPhase`-Mapping); `WarpProfile`-Felder `align_angle_deg`/`align_speed_frac`/`warp_entry_cost_gj` (Serde-Defaults 5.0/0.75/10.0) + Validierung; NEU `server/warp_runtime.rs`-Skeleton (SplitMix64, FNV-1a-Seed, Kostenregel-Check) + Tests; `net.rs` nur No-op-Stub-Arm. Kostenregel: Check beim Befehl, Abbuchung beim Gate-Pass, kein Refund nach Accelerating.
    - [x] **6.8b Server-Runtime (`v0.1.6.27`):** State-Machine-Ticking ueber `WarpPlan::sample` (None→Aligning→Accelerating→Cruising→Decelerating→Dropout) MIT Tick-Tests; Energie-Abbuchung; Exklusions-Clamp + 2.500-m-Scatter-Verdrahtung; `net.rs`-Behandlung der drei Commands + ~5-Hz-Telemetrie; `WarpMode::Timed` wird Produktions-Default (Instant per Env, bestehende Tests pinnen Instant); Grid-Uebergang 6.4a. **Umsetzung:** Runtime-Vollausbau in `warp_runtime.rs` (267→907 Z., 7→15 Tests — 4-Phasen-Ticking, Gate-Pass-Energie als `charge_gj`-Outcome, 2.500-m-Streuung via `clamp_outside_exclusion` = Grid-Uebergang 6.4a, ~5-Hz-Telemetrie-Gate); `net.rs`: Registry `warp_runtimes` + Tick-Schritt 4b-bis (Flug-Position/-Velocity-UEberschreibung aus dem Plan, Abbuchung via `spend_capacitor_gj` beim Gate-Pass mit reliablem `Idle`-Abbruch, `Done`-Endtelemetrie + Verwerfen, Cleanup bei Disconnect/zerstoerem Schiff), `handle_warp_command` + `resolve_warp_aim` ersetzen den No-op-Stub (Busy-Check, Entry-Bereinigung bei `Err`), `CancelWarpCommand` idempotent, `WarpToZone`/`ActivateStargate` verwerfen laufende Warps, `step_all_ship_physics` ueberspringt `Warping`/`Dropout`; Default `Instant`→`Timed` (`warp_mode.rs`, Env-Fallback bleibt); Tests 210→222. **Hinweis:** `warp_runtime.rs` (617 Z. Produktionscode) und `net.rs` (1.876 Z.) ueberschreiten das 450-Z.-Limit — Aufsplitten beider Dateien als eigener Refactoring-Prompt vorgemerkt.
    - [x] **6.8c Client-FX & Menu-Warp (`v0.1.6.28`):** Bridge-Signals (`warp_to_target`/`align_to`/`cancel_warp`/`warp_telemetry_received`); NEU `warp_fx.gd` (FOV 65→82, Speedlines, Tunnel-Overlay) + `warp_hud.gd` (Phase/Speed/Restdistanz, `WARP_*`-Locales); Uebersichts-Menue-Warp-Eintraege aktivieren (0/10/20/30/50/70/100 km); Action `cancel_warp` (Ctrl+Space); Roadmap 6.8 erst hier abhaken. **Umsetzung:** `godot_bridge.rs` (+161 Z.): Signal `warp_telemetry_received` + 5 `#[func]` (`warp_to_target`/`warp_to_object`/`align_to_target`/`align_to_object`/`cancel_warp`) + `warp_phase_name()`-Helper (+1 Test, 222→223); `net.rs` (+67 Z.): `send_warp_to_target`/`send_align_to_target`/`send_cancel_warp` + `recv_warp_telemetry()`; NEU `warp_fx.gd` (149 Z.: FOV-Kick auf 82° mit Capture/Restore, Speedlines `GPUParticles3D`, Tunnel-Vignette, Glow — idempotent/headless-sicher) + `warp_hud.gd` (160 Z.: Phase/Tempo/Distanz/Fortschritt, Anti-Flicker-Quantisierung, `feed()`) + `warp_hud_selftest.gd` (77 Z., `[WARP-SELFTEST] Fehler: 0`); `main.gd`: Signal-Connects (behebt `main.gd:294 Invalid access` bei veralteter .so), FX/HUD-Setup, Ctrl+Space-Polling (Akkord-Bug-Workaround), 4-s-Statuszeile; Übersichts-Warp-Einträge live (`WARP_RANGES` 10–100 km, `MENU_WARP`); Action `cancel_warp` (Ctrl+Space) + `hud.warp.*`-Locales (de/en). **Hinweis:** `overview_panel.gd` 487 Z. > 450-Limit — Split-Follow-up wie in 6.6f vorgemerkt.
    - [x] **6.8d Echte Arrival-Distanz & Bookmark-Warp (`v0.1.6.29`):** `PROTOCOL_ID` 3→4; `WarpToCommand` erhält `range_m`, NEU `WarpToPositionCommand` (Wire-Index 14) für reine Welt-Positionen (Bookmark-Warp); `validate_warp_range` (0…1 000 000 m) + `RangeTooLarge`; `ranged_dropout_position` streut in `[range_m, range_m·Streuung]` (0 = altes Drop-out-Verhalten); `WarpRuntime::start` mit `range_m`+`seed`-Param; `net.rs`: Instant- + Timed-Pfad mit `range_m`, NEU Positions-Zweig; Client-Brücke `warp_to_position`/`send_warp_to_position` + `range_m` an `warp_to_target`/`warp_to_object`; GDScript-Menü trägt Reichweite via Id-Offset (`MENU_WARP_ZERO`/`MENU_WARP_BASE+i`), Bookmark-Zeilen warpen via `warp_to_position`. Tests 223→234 (+11). **Hinweis:** `net.rs`/`warp_runtime/*` > 450 Z. — Refactor-Prompt vorgemerkt. **Offen:** A2b Exklusions-Radius (0.0) für Entity-/Bookmark-Warps; manuelle Sicht-Abnahme.
    - [x] **6.8e RMB-Kontextmenü-Bugfix (`v0.1.6.30`):** Rechtsklick auf eine warp-fähige Zeile (> 1 AU) im Übersichtspanel löste die Orbit-Kamera aus statt das Kontextmenü zu öffnen — Ursache: der Input-Singleton setzt den Aktions-Zustand **unabhängig** von der GUI-Acceptance (`Control::accept_event` wirkt nur auf das GUI-Flag; `Input::_parse_input_event_impl`), der Orbit-Poll in `_update_orbit_state()` sah die RMB einer Zeile trotzdem und `_start_orbit()` schwang die Kamera weg. **Fix:** `main.gd` — `_update_orbit_state()` sperrt das Orbit, solange der Zeiger auf der Panel-Box liegt (gleiches Gate wie der Mausrad-Handler: `window_rect().has_point`) oder das Zeilen-Kontextmenü offen ist; NEU Helper `_pointer_over_overview_panel()`/`_overview_menu_open()`. `overview_panel.gd` — defensiver Accessor `is_context_menu_open()` (reicht `_model.menu_open` durch). **Verworfen (headless verifiziert):** die Popup-Öffnung selbst war nicht kaputt — `popup(Rect2(...))` konvertiert sauber nach `Rect2i` (Headless-Sonde: `visible=true pos=(50,60)`), und `PopupMenu` hat eine 400-ms-Schonfrist + Panel-Bereichs-Logik (`scene_gui_popup_menu.cpp:647-702`), ein simpler RMB-Klick schließt das Menü nicht. **Offen (manuell):** Fenster-Lauf — Menü öffnet am Zeiger ohne Kameraschwung; Orbit im 3D-Blick weiterhin per RMB; ESC/Klick außerhalb schließt. **Korrektur (`v0.1.6.31`):** Die hier verworfene Popup-Öffnung war doch defekt — `_popup.about_to_hide` existiert in Godot 4.8 nicht, das Popup hing nie im Szenenbaum (Details: 6.8f).
    - [x] **6.8f RMB-Kontextmenü-Fix — Ursache behoben (`v0.1.6.31`):** Das Zeilen-Kontextmenü war seit 6.6 nie sichtbar: `_ensure_popup` verband `about_to_hide`, ein Signal, das in Godot 4.8 **nicht existiert** (PopupMenu bietet `popup_hide`/`about_to_popup`/`id_pressed`); der Script-Error brach die Methode vor `add_child(_popup)` ab → Popup nie im Szenenbaum, `menu_open` nie zurückgesetzt → das 6.8e-`ui_busy`-Gate sperrte die Orbit-Kamera dauerhaft. **Fix:** `add_child` vor Connects, `popup_hide`, Safety-Net `sync_menu_open_flag()` im 0,5-s-Refresh (`overview_panel.gd:345`); permanenter Regression-Selftest `overview_rmb_selftest.gd` (Env `RAGESPACE_RMB_SELFTEST=1`, synthetischer RMB via `Input.parse_input_event`, **7/7 PASS**, `Fehler: 0`). **Offen (manuell):** Fenster-Lauf — Menü sichtbar am Zeiger; Orbit nach Menü-Schluss wieder bedienbar. **Erledigt (v0.1.6.32):** „Warp aus dem Menü“ feuert — Linksklick auf Kontextmenü-Items (Warp/Align/Lock/Bookmark) war tot, weil `_on_menu_popup_hide()` `_menu_row = {}` setzte, **bevor** `id_pressed` feuert (Godot 4.8 `PopupMenu::activate_item()` ruft `hide()` vor `emit id_pressed`); die Zeile ist entfernt.
    - [x] **6.8g Autopilot-Aligning — Timed-Warp & Align-Manöver enden nicht mehr endlos in `Aligning` (`v0.1.6.33`):** Ein per Menü ausgelöster Timed-Warp blieb für immer in der Runtime-Phase `Aligning` hängen: `tick_aligning` prüfte zwar die Hard-Start-Bedingung (Peilwinkel `< align_angle_deg` & Tempo `>= align_speed_frac · max_subwarp_speed_mps`), trieb die Ausrichtung aber nicht an — ohne manuelles Fliegen drehte der Bug nie zum Ziel → `Aligning` unendlich (und `main.gd`/`warp_hud.gd` treat jede Phase außer `idle`/`done` als FX-aktiv → HUD/FX liefen ewig). **Fix (`warp_runtime/tick.rs`):** `tick_aligning` neu geschrieben als deterministischer **Server-Autopilot** — (1) **konstante Rate** (Axis-Angle, `ALIGN_ROTATION_RATE_DEG_S = 90.0 °/s`) Drehung der Bug-Achse zum Ansteuerungsvektor (bewusst kein slerp — gäbe abklingende Rate), (2) **Schub** entlang des Ansteuerungsvektors (`ALIGN_THRUST_ACCEL_MPS2 = 50.0 m/s²`, auf Gate-Tempo begrenzt), (3) **Gate-Check**: bei Erfüllung → `auto_warp` wechselt nach `Warping(Accelerating)` + bucht `charge_gj`; `AlignToCommand` (`auto_warp=false`) endet mit `finished=true` → `Idle` (kein Hängen mehr). **`net.rs`:** `WarpShipState` erhält `rotation` (f64), `forward` wird daraus abgeleitet, `outcome.rotation` pro Tick zurück in den Physik-Zustand geschrieben (f64→f32), `runtime_drives_flight` überspringt die freie Physik jetzt auch im `Aligning`. **Tests:** NEU `TestShip`-Helper + 4 deterministische Tests (Autopilot-Rotation→Gate-Pass, Align-Manöver endet mit `Done`, Cancel→`Idle`, Schub aus dem Stillstand). `PROTOCOL_ID` bleibt 4 (kein Wire-Change). **Manuell abgenommen (29.12.2026):** Fenster-Lauf bestanden — Warp aus dem Menü (Schiff dreht sich zum Ziel, HUD `Aligning`→`Accelerating`, Ankunft), Align-Manöver endet mit `ok`, `Ctrl+Space` bricht ab.
    - [x] **6.8g-Followup Autopilot-Deadlock unter f32-Physik-Writeback (`v0.1.6.34`):** Live blieb der 6.8g-Autopilot in `Aligning` hängen: `net.rs` schreibt die Outcome-Velocity jeden Tick als f32 zurück in den Physik-Zustand (Zwei-Ebenen-Regel — korrekt, unverändert); der Schub cappte aber auf GENAU das Gate-Tempo (`align_speed_frac · max_subwarp_speed_mps` = 0,75 · 250 = 187,5 m/s) — durch Vektor-Akkumulation + f32-Rundung pendelt sich `|v|` bei generischen (nicht achsischen) Ansteuerungsvektoren bei ~187,49999 m/s ein (Tick-Replay der exakten 30-Hz-Logik: (1,1,0)/√2 → 187,4999972546895, Deficit 2,7e-6, stabil über 3600 Ticks) und das harte `>=`-Gate in `is_aligned` schnappt nie zu. Die 6.8g-Tests blieben grün, weil `TestShip` in reinem f64 ohne f32-Round-Trip rechnete (da ist `cur + (187.5 - cur) == 187.5` exakt). **Fix (`warp_runtime/tick.rs`, zwei-Teilig):** (1) NEU `ALIGN_GATE_MARGIN_MPS = 1.0 m/s` — Schub cappt auf `(Gate-Tempo + Marge).min(max_subwarp_speed_mps)`, Bedingung `cur_speed < target_speed`; `is_aligned` BLEIBT streng bei `>= min_speed` (Gate-Semantik unverändert); (2) `TestShip::apply` emuliert den net.rs-f32-Writeback pro Tick explizit (Position/Velocity/Rotation f64→f32→f64); NEU Regressionstest `autopilot_gate_passyiert_mit_f32_physik_writeback` (Stillstand, Bug 180° weg vom Ziel, Ziel ~0,22 AU in Richtung (1,1,0)/√2) — rot→grün bewiesen (vor Fix: `FAILED`, Phase `Aligning`; nach Fix: `Warping(Accelerating)` + `charge_gj` binnen 120 s). `net.rs` unverändert, kein Profil-/Wire-Change — `PROTOCOL_ID` bleibt 4. Fenster-Lauf bestanden (29.12.2026) — abgenommen.
    - [ ] **6.8h Skybox-Panorama & Warp-Kontrast (`v0.1.6.35`):** Der Timed-Warp zieht jetzt gegen echten Sternenhimmel: NEU `assets_data/environment/space_panorama.png` (8192×4096 Equirectangular) als `BG_SKY`-Hintergrund in `space_environment.gd` (35→91 Z.; Load `globalize_path` → `file_exists` → `Image.load_from_file` → `ImageTexture.create_from_image` — `locales.gd`/`server_launcher.gd`-Muster, `ResourceLoader` kennt Pfade außerhalb von `res://` nicht), `PanoramaSkyMaterial{panorama, energy_multiplier = 0.85}` → `Sky` → `BG_SKY`; **API-Korrektur:** das Prompt-`energy` existiert in Godot 4.8 auf PanoramaSkyMaterial nicht (empirisch via PropertyList + Klassendokumentation) — Dimmung läuft über `energy_multiplier` (WHY-Kommentar im Skript). Fehlende Datei → exakt alter `BG_COLOR`-Fallback + `push_warning` (empirisch per PNG-Umbenennung verifiziert). Ambient/Glow/Tonemapping unverändert; `starfield.gd` bleibt Parallax-Foreground. **`warp_fx.gd`:** `VIGNETTE_OUTER`-Alpha 0.75 → 0.50 — Vignette rahmt nur noch, Sternenhimmel bekommt Anteil am Warp. Kein .tscn-/Rust-/Wire-Change (`PROTOCOL_ID` bleibt 4). **Gates:** 239/239 Tests, 0 Clippy-Warnungen, Headless 0 Errors (Panorama lädt), RMB-Selftest 7/7, Fallback-Test ok. **Offen (manuell):** Fenster-Lauf — Panorama als Warp-Hintergrund sichtbar, Vignette rahmt.
    - [ ] **6.8i f64-Snapshot-Positionen & Floating-Origin-Bridge (`v0.1.6.36`):** Snapshot-Positionen (Schiffe/Asteroiden/Wracks) reisten als f32-`Vec3` über den Wire — Katalogdistanzen bis ~1,5e11 m werden in f32 ab ~1e8 m quantisiert (ULP ≈ 16 km; Positionen versprangen) und lagen nach Warp-Ankunft außerhalb der Szenen-Präzision. **Wire (`messages.rs`):** `position: Vec3` → `position_m_f64: [f64; 3]` (absolute Weltkoordinaten) in `ShipSnapshot`/`AsteroidSnapshot`/`WreckSnapshot`; Server-Physik bleibt f32 — Verbreiterung an der Wire-Grenze (`combat.rs`, fünf Baustellen via `f64::from`). **`PROTOCOL_ID` 4→5** (Change-Detector aktualisiert). **Bridge (`godot_bridge.rs`):** explizite Floating-Origin-Relativierung — NEU `snapshot_origin_m` (eigenes Schiff = `entity_id == client_id`; Fallback `[0; 3]` = Alt-Verhalten) + `relative_position_m` (f64-Differenz → f32); Payload erhält `origin_m` (PackedFloat64Array), alle drei Listen tragen client-lokale `position`. **GDScript:** `overview_model.gd` rekonstruiert absolute `pos_f64` (relativ + `origin_m` — Bookmark-Warp-Ziele bleiben absolut; `_own_position_f64` bevorzugt `origin_m`, Legacy-Fallback erhalten; NEU `_snapshot_position_f64`/`_add_f64`/`_subtract_f64` + public `scene_position_f64(row)`); `overview_panel.gd` liefert Brackets Szenenraum via `scene_position_f64()` (`unproject_position` verlangt f32); `cockpit_sensors.gd` (nur Distanzen) und `ship.gd`/`main.gd` (bereits bridge-relativ) unverändert. **Tests (239→242, +3):** `snapshot_position_m_f64_roundtrip_ueber_katalog_distanz` (bit-exakt bei 1,5e11 m), `snapshot_origin_m_findet_eigene_position_oder_nullort`, `relative_position_m_relativiert_katalog_distanz_ohne_quantisierung`; Overview-Selftest-Fixture mit `origin_m` + 2 neue Probes (f64-Roundtrip, Legacy-Fallback). **Gates:** 242/242 Tests, 0 Clippy-Warnungen, Headless 0 Errors, OVERVIEW-SELFTEST 0 Fehler, RMB-SELFTEST 7/7. **Hinweis:** `overview_model.gd` (450→517 Z.) und `overview_panel.gd` (510 Z.) > 450-Limit — Refactor-Prompt vorgemerkt. **Checkbox bleibt `[ ]` bis Fenster-Lauf bestanden (Präzedenz 6.8h/6.8g — Abnahme durch Nutzer):** Fenster-Lauf — Objekte nach Katalog-Warp sichtbar und bracket-bar.
  - **Detail-Spezifikation — 4-Phasen-Warp & Einstiegsregeln:**
    - `Aligning` (harte Startbedingungen: Winkel `< 5°` zur Zielpeilung & Geschwindigkeit `>= 75 % max_speed_mps`; abbrechbar per `Ctrl+Space` / Stopp-Button; eigenständiges `Align To`-Manöver ohne Warp-Auslösung) -> `Accelerating` -> `Cruising` (in `AU/s`) -> `Decelerating` (`v(r) = k_d * r` bis `<= 100 m/s`) & `Drop-out`.
    - Align-Schwellen (`align_angle_deg = 5.0`, `align_speed_frac = 0.75`) als Profil-Werte in `.ron`/`WarpProfile` ablegen (Einheiten-Konvention), nicht hartkodieren.
    - Minimum-Warp-Distanz `150 km`, Exklusions-Schutz über `Surface`-Anker (`min_standoff_m + margin_m`), Ziel-Abstand (`0 / 10 / 20 / 30 / 50 / 70 / 100 km`) + deterministische **`2.500 m`-Scatter-Kugel** am Zielpunkt, Capacitor-Kostenprüfung beim Eintritt.
  - **Detail-Spezifikation — Shared-Protokoll & Server-Warp-Runtime (`crates/ragespace_shared`, `crates/ragespace_server/src/warp_runtime.rs`, < 450 Zeilen):**
    - Erweiterung des Protokolls um `WarpToCommand`, `AlignToCommand`, `CancelWarpCommand` sowie `WarpTelemetry` (`phase`, `speed_mps`, `remaining_m`, `progress`) + `PROTOCOL_ID`-Bump (`2` -> `3`, da 6.4a bereits auf `2` gebumpt hat; inkl. Anpassung des Change-Detector-Tests in `protocol.rs`).
    - Server-State-Machine nutzt `ragespace_shared::warp::WarpPlan` (`f64`-Meter), schaltet `WarpMode::Timed` als Standard scharf (mit `WarpMode::Instant` per Env-Var `RAGESPACE_WARP_MODE` als Legacy-Fallback; bestehende Instant-Warp-Tests explizit auf `Instant` pinnen) und verbindet Start-/Ziel-Grid-Übergang aus `6.4a`.
  - **Detail-Spezifikation — Client-Bridge, Warp-FX & Warp-HUD (`godot/scripts/warp_fx.gd`, `godot/scripts/warp_hud.gd`, je < 450 Zeilen):**
    - Exponiert `WarpTelemetry` an GDScript; `warp_fx.gd` steuert dynamischen Kamera-FOV-Kick (`65° -> 82°`), Speedlines (`GPUParticles3D`, `amount >= 1`) und Warp-Tunnel-Overlay; `warp_hud.gd` zeigt Warp-Phase, Geschwindigkeit (`AU/s` / `km/s` / `m/s`) und Restdistanz mit DE/EN-Locales (`WARP_*` in `assets_data/locales/`).
- [ ] **6.9 Sprungportal-Mechanik** *(Grobziel: Stargate-Sprung zwischen Sonnensystemen, Ziel-Spawn mit Scatter & Gate-Cloak sowie Client-Systemwechsel — Spezifikation wird vor Umsetzung ausgearbeitet)*
- [ ] **6.10 Großer finaler Test und Anpassungen** *(Grobziel: End-to-End-Parcours über alle Stufe-6-Mechaniken, EVE-Maßstab-Balancing, Performance-/Draw-Call-Check & `0 ERROR:`-Abnahme — Spezifikation wird nach 6.9 nachgereicht)*

---

## Stufe 7: Stationen, 3D-Fitting & Markt (`v0.1.7.0`+)
> **⚠️ Hinweis zur Informationslage & Ausarbeitung:** Detail-Spezifikation, Datenmodelle und Prompt-Schnitt werden nach Abschluss von **6.10** auf Basis der fertigen Stufe-6-Architektur nachgereicht.

- [ ] **7.0 Stationen** *(Grobziel: `Dock` / `Undock`, Stations-Hangar-Szene, Undock-Unverwundbarkeit, stabile `character_id` & persistente DB-Bookmarks)*
- [ ] **7.1 3D-Fitting- & Markt-UI** *(Grobziel: Interaktive 3D-Schiffsvorschau mit High-/Mid-/Low-Slots, Live-Statistik-Berechnung & regionales Stations-Markt-Orderbuch)*
- [ ] **7.2 Volles EVE-Trägheits- & Orbit-Modell (`tau = I * M * 10^-6`)** *(Grobziel: Exponentielles Vektor-Steering, Nose-to-Velocity-Driften, Propulsion-Modifikatoren & aktiver `Orbit`-Autopilot)*
