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

pub mod admin;
pub mod combat;
pub mod net;
pub mod persistence;