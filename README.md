# RageSpace

Client-Server-Weltraumspiel: Rust-Dedicated-Server (`127.0.0.1:5000` + eingebettetes Admin-Backend auf `:8080`) und Godot-4-Client als GDExtension. Planung und Meilensteine: [ROADMAP.md](ROADMAP.md), Versionshistorie: [VERSION.md](VERSION.md).

## Bauen

```sh
cargo build --workspace            # Debug: Server + GDExtension-Library
cargo build --release --workspace  # Release (optional)
```

Die Godot-Library wird **direkt aus `target/`** geladen: [godot/ragespace.gdextension](godot/ragespace.gdextension) verweist auf `../target/debug/libragespace_client.so` — es wird keine Kopie unterhalten. Vor dem Client-Start sollten die Librarys aktuell sein:

```sh
sh scripts/check_gdextension.sh    # Doctor: veraltet/defekt? (Exit 0 = ok)
```

## Starten

- **Editor:** Godot 4 (≥ 4.2), Projekt `godot/` laden und starten. Der `ServerLauncher` startet automatisch `target/debug/ragespace_server` (Fallback: `target/release/`).
- **Headless-Test:** `godot --headless --path godot --quit-after 300` — erwartet: Verbindung + `Schiff entity_id=… (frigate_01) gespawnt.` + `Snapshot #30, 1 Schiff(e)`, keine `ERROR:`-Zeilen.

## Gates vor jedem Abschluss (4-Takt-Loop, siehe ROADMAP.md)

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets   # 0 Warnungen
cargo test --workspace                   # Unit- + Integrationstests
```

## Troubleshooting

### „Verbunden, aber leer": HUD `Schiffe: 0 | Asteroiden: 0 | Wracks: 0`, kein Schiff gespawnt

**Bekannter Fehlermodus — veraltete GDExtension-Library.** Der Server serialisiert `ShipSnapshot` u. a. mit `cruise_state`; eine ältere `libragespace_client.so` (z. B. aus einem Build vor dem Cruise-Update) kann `WorldSnapshot` nicht dekodieren. Decode-Fehler werden seit v0.1.5.7 rate-limited geloggt (`[ERROR ragespace_client::net] Nachricht konnte nicht dekodiert werden …`); vorher gingen sie still verloren. Ping/Pong funktionieren weiterhin — daher der irreführende „verbunden"-Eindruck.

**Prüfen und beheben:**

```sh
sh scripts/check_gdextension.sh   # meldet veraltete/defekte Librarys
cargo build --workspace           # Server + Library neu bauen
```

Merksatz: Nach jedem `git pull`/Rebase mit Änderungen an `crates/` **neu bauen**, bevor Godot startet. Dasselbe gilt für die Server-Binary (`target/debug/ragespace_server`) — Server und Client müssen zum selben Quellstand gebaut sein.