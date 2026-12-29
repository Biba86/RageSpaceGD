//! # ragespace_server
//!
//! Bibliothek-Anteil des dedizierten RageSpace-Servers.
//!
//! v0.1.2: Das Netzwerk-Modul [`net`] steht als Lib-Target bereit, damit der
//! Server-Loop in Integrationstests (z. B. `tests/ping_pong.rs`) eingebettet
//! und programmatisch mit `shutdown_flag`/`bound_addr_tx` gesteuert werden kann.
//! Das Binary (`src/main.rs`) bleibt schlanke CLI-/Logging-Schale um [`net::run`].
//!
//! v0.1.4: Das Admin-Modul [`admin`] ergänzt den asynchronen axum-Web-Server
//! (Telemetrie über `/api/health` und `/api/stats` plus Shutdown-Steuerung
//! über `/api/control/shutdown`); [`net::run`] startet ihn optional als
//! Hintergrund-Thread mit eigener Tokio-Runtime.
//!
//! v0.4.1 (Prompt 4.2): Das Modul [`combat`] enthält die serverautoritative
//! [`combat::CombatWorld`] — Schadens-Kaskade (Schild -> Panzerung -> Rumpf
//! via [`apply_damage`](ragespace_shared::apply_damage)), Asteroiden-Startfeld,
//! Bergbau pro Tick und Wrack-/Loot-Container-Spawn bei Zerstörung.
//!
//! v0.5.1 (Prompt 5.2): Das Modul [`persistence`] enthält den SQLite-Store
//! der Server-Welt ([`persistence::Store`]) — Spielerkonten (Credits,
//! Inventar, letztes gültiges Fitting) und Markt-Orders, alle
//! Schreibvorgänge transaktional; [`net::ServerRunConfig::world_store`]
//! teilt ihn mit dem Tick-Loop und den Admin-Handlern.
//!
//! v0.5.2 (Prompt 5.3): Der Store trägt die Ökonomie-Konfiguration
//! ([`persistence::Store::open_with_economy`] mit `EconomyConfig` aus
//! `assets_data/economy.ron`: Broker-Gebühr, Umsatzsteuer,
//! Startguthaben; Laufzeit-Änderung per `set_economy`), [`net`] bucht
//! stationsgebundene Hangar-Transfers mit Frachtraum-Prüfung
//! (`ClientMessage::HangarTransfer` -> `ServerMessage::HangarResult`)
//! und [`admin`] bedient die Live-Administration (`GET /`-Dashboard,
//! `GET /api/players`, `POST /api/players/{id}/kick`, `GET /api/sectors`,
//! `POST /api/broadcast`, `GET/PUT /api/world/economy`,
//! `GET /api/world/hangar`).
//!
//! v0.1.6.0 (Prompt 6.0c.1): Das Modul [`warp_mode`] trägt die
//! Server-Konfiguration [`warp_mode::WarpMode`] (Default `Timed` seit
//! v0.1.6.27, Env-Override `RAGESPACE_WARP_MODE`).
//! v0.1.6.27 (Prompt 6.8b): [`warp_runtime`] ist vollständig verdrahtet
//! — 4-Phasen-State-Maschine, Energie-Abbuchung und ~5-Hz-Telemetrie
//! laufen in [`net`]; die EVE-Warp-Mathematik stammt aus
//! `ragespace_shared::warp` (`WarpPlan`).
//!
//! v0.1.6.6 (Prompt 6.4a): Das Modul [`grid_state`] trägt die
//! objekt-abgeleitete Grid-Zuordnung zur Laufzeit
//! ([`grid_state::GridState`]) — Anker aus dem Spieldaten-Katalog
//! (`SpaceObject` mit `grid_radius_m > 0`), Hysterese über das
//! Vor-Tick-Grid und DeepSpace-Fallback; es ist die AOI-Basis des
//! grid-gefilterten `WorldSnapshot`-Broadcasts in [`net`].
//!
//! v0.1.6.26 (Prompt 6.8): Das Modul [`warp_runtime`] trägt die
//! server-authoritative Warp-Runtime (4-Phasen-Warp: Align -> Warp ->
//! Dropout, deterministischer Streu-Punkt, Telemetrie-Snapshots).
//! v0.1.6.27 (Prompt 6.8b) verdrahtet sie in [`net`]: Registry pro
//! Client, Flug-Ueberschreibung im Tick-Loop, Energie-Abbuchung über
//! die Kampf-Schaden-Welt und ~5-Hz-Telemetrie-Broadcast.
//!
//! v0.1.6.40 (Roadmap 6.8m): Das Modul [`start_world`] trägt die
//! deterministischen Landmarken-Positionen (zwei Schalen um den
//! Nullort) für Motion Cues im schiff-zentrierten Frame — gespawnnt
//! von [`combat::CombatWorld::with_start_landmarks`], ausgewählt über
//! [`net::ServerRunConfig::start_world`].

pub mod admin;
pub mod combat;
pub mod grid_state;
pub mod net;
pub mod persistence;
pub mod start_world;
pub mod warp_mode;
pub mod warp_runtime;
