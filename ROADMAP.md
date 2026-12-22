# RageSpace – Autonome KI-Entwicklungs-Roadmap

**Architektur:** Client-Server (Rust Dedicated Server auf `127.0.0.1:5000` + eingebettetes Admin-Web-Backend auf `127.0.0.1:8080` + Godot 4 GDExtension)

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

- [ ] **Prompt 5.5: Mouse-&-Orbit-Steuerung (`v0.5.4`)**
  - **Aufgabe:** Godot-Steuerung um eine Maus-Orbit-Kamera um das eigene Schiff (Rechtsklick-Drag = Orbit, Mausrad = Zoom) sowie Maus-Zielerfassung (Linksklick auf ein Schiff/einen Asteroiden im 3D-View = `lock_target`) erweitern; die Tastatur-Locks (`T`/`Y`) bleiben als Alternative bestehen.
  - **Auto-Check & Debug:** KI prüft alle GDScript-Skripte headless auf Fehler (`godot --headless --quit-after 300` ohne `SCRIPT ERROR`) und fährt `cargo test --workspace` unverändert nach, bis beides grün ist.
  - **Historie & Report:** `VERSION.md` (`v0.5.4`) aktualisieren + Report senden.

- [ ] **Prompt 5.6: Lokalisierung (DE/EN) (`v0.5.5`)**
  - **Aufgabe:** Alle Godot-UI-Texte in Lokalisierungstabellen (`assets_data/locales/de.csv` + `en.csv`, geladen über den `TranslationServer`) auslagern und im Hauptmenü eine Sprachumschaltung anbieten; HUD-, Fitting- und Status-Texte laufen ausschließlich über Übersetzungsschlüssel. Server-Fehlermeldungen bleiben vorerst Deutsch (bewusstes Limit: das Wire-Protokoll trägt keine Lokalisierungscodes).
  - **Auto-Check & Debug:** KI testet headless, dass beide Sprachen ohne `SCRIPT ERROR` laden und die Umschaltung alle sichtbaren Texte aktualisiert; `cargo test --workspace` bleibt grün.
  - **Historie & Report:** `VERSION.md` (`v0.5.5`) aktualisieren + Report senden.


---

## Standard-Abschlussblock (an jeden Prompt für die KI anhängen)

```markdown
- **Auto-Check & Debug:** Die KI führt `cargo check --workspace`, `cargo clippy --workspace --all-targets` und `cargo test --workspace` selbstständig aus und debuggt in einer Schleife, bis 0 Fehler gemeldet werden und alle Tests grün sind.
- **Historie & Report:** Die KI aktualisiert `VERSION.md` im Hauptverzeichnis um den neuen Versionseintrag und sendet zum Abschluss einen Bericht mit den geänderten Dateien und der exakten Terminal-Ausgabe.
```
