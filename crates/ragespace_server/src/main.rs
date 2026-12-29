//! # ragespace_server
//
//! Dedizierter RageSpace-Server: headless, reines Rust-Binary ohne Godot.
//
//! v0.1.1: Lauscht via `renet`/`renet_netcode` (Netcode-Protokoll,
//! `PROTOCOL_ID` aus `ragespace_shared`) auf UDP `127.0.0.1:5000`,
//! treibt einen deterministischen 30-Hz-Tick-Loop und beantwortet jedes
//! `ClientMessage::Ping` sofort mit `ServerMessage::Pong`.
//
//! v0.1.2 (Schritt 1.3): Der Server-Loop liegt im Lib-Target
//! (`ragespace_server::net::run`) und wird von hier nur noch mit CLI/Logging
//! versorgt; Integrationstests (`tests/ping_pong.rs`) starten ihn direkt.
//
//! v0.1.4: Das Binary startet zusätzlich den Admin-Web-Server (axum) auf
//! `127.0.0.1:8080` und besitzt das gemeinsame Shutdown-Flag, damit
//! `POST /api/control/shutdown` den Server sauber beenden kann.
//
//! v0.2.0 (Schritt 2.1): Lädt beim Start den kompletten `GameCatalog`
//! (Schiffs- und Modulvorlagen) aus `assets_data/` (RON-Konfigurations-
//! system, siehe `ragespace_shared::templates`) – mit Pfad-Fallback über
//! `CARGO_MANIFEST_DIR`, falls das Binary nicht aus dem Workspace-Root
//! gestartet wird – und loggt Anzahl und Details aller Templates.
//!
//! v0.2.1 (Schritt 2.2): Das Binary setzt das Startschiff (`frigate_01`,
//! ID-Konstante [`ragespace_server::net::DEFAULT_SHIP_ID`]) als
//! `initial_ship` in die Server-Konfiguration; fehlt die Vorlage im
//! Katalog, endet der Start sauber mit Exit 1.
//
//! v0.3.1 (Prompt 3.2): Die Admin-Bind-Adresse ist konfigurierbar
//! (CLI/Env/Default, siehe `pick_admin_addr`); ein fehlgeschlagener
//! Admin-Bind ist nicht mehr fatal (siehe [`crate::net::run`]).
//!
//! v0.4.0 (Prompt 4.1): Der `GameCatalog` geht zusätzlich geklont in die
//! `ServerRunConfig` über (`catalog`) — der Server validiert
//! `ClientMessage::UpdateFitting` strikt gegen Schiffsvorlage und
//! Modul-Katalog; das Modul-Logging nennt jetzt auch die Masse.
//!
//! v0.4.1 (Prompt 4.2): Der Server betreibt die serverautoritative
//! `CombatWorld` (Schaden-Kaskade Schild -> Panzerung -> Rumpf,
//! Zerstörung + Wracks, Bergbau-Laser gegen Asteroiden); die neuen
//! Client-Nachrichten `LockTarget` / `FireWeapons` / `StartMining` /
//! `StopMining` beantwortet er mit `ServerMessage::CombatResult`. Das
//! Vorlagen-Logging nennt zusätzlich die drei HP-Schichten pro Schiff
//! sowie Kategorie/Schaden/Reichweite pro Modul.
//!
//! v0.5.1 (Prompt 5.2): Das Binary öffnet die Welt-DB
//! (`ragespace_world.db`, siehe [`ragespace_server::persistence::Store`])
//! und gibt sie als geteilten Store in die Server-Konfiguration über —
//! Spielerkonten (Credits/Inventar/letztes gültiges Fitting) und
//! Markt-Orders überleben Server-Neustarts; ein Start mit nicht
//! öffnbarer DB endet sauber mit Exit 1 (Fail-fast wie bei Bind-Adresse
//! und Katalog).
//
//! v0.5.2 (Prompt 5.3): Die Ökonomie-Konfiguration aus
//! `assets_data/economy.ron` (Broker-Gebühr, Umsatzsteuer,
//! Startguthaben) wird über [`Store::open_with_economy`] in die Welt-DB
//! gegeben und beim Start geloggt; ungültige Werte enden fail-fast mit
//! Exit 1. Zur Laufzeit lässt sie sich per `PUT /api/world/economy`
//! der Admin-API ändern (nicht persistent — Quelle der Wahrheit bleibt
//! die RON-Datei).
//!
//! v0.5.3 (Prompt 5.4): Das Binary lädt Mods automatisch aus dem
//! `mods/`-Verzeichnis (gleiche Pfad-Auflösung wie `assets_data/`,
//! siehe [`resolve_mods_dir`]): aktivierte Mods werden von
//! [`GameCatalog::load_from_dir_with_mods`] als Overlay auf den
//! Basiskatalog angewendet und einzeln geloggt. Ein fehlendes `mods/`
//! ist kein Fehler — das Basisspiel läuft "Plug-and-play" ohne Mods.
//
//! v0.1.5.5 (Prompt 5.6): Lokalisierungstabellen (DE/EN-Basis +
//! Mod-Overlays) werden wie der Spielkatalog fail-fast geladen
//! ([`LocaleCatalog::load_from_dir_with_mods`]) und in die
//! `ServerRunConfig` übergeben — der Admin-Endpunkt
//! `GET /api/locales/{lang}` liefert sie als JSON aus.
//!
//! v0.1.6.0 (Prompt 6.0c.1): Der Warp-Modus kommt aus der Env-Var
//! `RAGESPACE_WARP_MODE` (Default `Timed` = 4-Phasen-Warp-Sequenz seit
//! v0.1.6.27; `Instant` = Sofort-Sprung; ungültige Werte enden fail-fast
//! mit Exit 1, siehe `load_config`).
//
//! ## CLI
//
//! - `--max-ticks <N>`: beendet sich nach `N` Ticks sauber (alternativ
//!   via Env-Var `RAGESPACE_MAX_TICKS`) – für automatisierte Tests/CI.
//! - `--admin-addr <ADDR>`: Admin-Bind-Adresse (Vorrang vor Env-Var
//!   `RAGESPACE_ADMIN_ADDR`, Default `127.0.0.1:8080`) – Prompt 3.2.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use tracing::{error, info};

use ragespace_server::admin::DEFAULT_ADMIN_BIND_ADDR;
use ragespace_server::net::{
    run, ServerRunConfig, StartWorldContent, DEFAULT_BIND_ADDR, DEFAULT_MAX_CLIENTS,
    DEFAULT_SHIP_ID,
};
use ragespace_server::persistence::{Store, DEFAULT_WORLD_DB_FILE};
use ragespace_server::warp_mode::resolve_warp_mode;
use ragespace_shared::locales::LocaleCatalog;
use ragespace_shared::templates::GameCatalog;

fn main() {
    // Strukturiertes Konsolen-Logging; Level per RUST_LOG (Default: info).
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    // v0.2.0: Statische Spieldaten (Schiffe + Module) vor dem Serverstart
    // laden; fehlende/defekte Dateien beenden das Binary sauber (Exit 1).
    // v0.2.1: Der Katalog wird zusätzlich für die Startschiff-Auswahl
    // gebraucht, daher wird er hier schon gebaut.
    let assets_dir = resolve_assets_dir();
    // v0.5.3 (Prompt 5.4): Mods aus mods/ als Overlay auf den
    // Basiskatalog anwenden (fehlendes mods/ = Basiskatalog unverändert).
    let mods_dir = resolve_mods_dir();
    let catalog = match GameCatalog::load_from_dir_with_mods(&assets_dir, &mods_dir) {
        Ok(catalog) => catalog,
        Err(err) => {
            error!(
                "Spieldaten-Katalog '{}' (inkl. Mods '{}) konnte nicht geladen werden: {err}",
                assets_dir.display(),
                mods_dir.display()
            );
            std::process::exit(1);
        }
    };
    info!(
        dir = %assets_dir.display(),
        ships = catalog.ship_count(),
        modules = catalog.module_count(),
        "Spieldaten-Katalog geladen"
    );
    // v0.5.3 (Prompt 5.4): Geladene Mods einzeln loggen (deterministisch:
    // loaded_mods ist nach (load_order, id) sortiert; Deaktivierte werden
    // mitgeloggt, aber nicht angewendet).
    for manifest in &catalog.loaded_mods {
        info!(
            id = %manifest.id,
            name = %manifest.name,
            version = %manifest.version,
            author = %manifest.author,
            load_order = manifest.load_order,
            enabled = manifest.enabled,
            "Mod geladen"
        );
    }
    for (id, ship) in &catalog.ships {
        info!(
            id = %id,
            name = %ship.name,
            mass_kg = ship.mass_kg,
            max_thrust_n = ship.max_thrust_n,
            // v0.4.1 (Prompt 4.2): Die drei HP-Schichten der
            // Schadens-Kaskade (Schild -> Panzerung -> Rumpf).
            max_shield_hp = ship.max_shield_hp,
            max_armor_hp = ship.max_armor_hp,
            max_hull_hp = ship.max_hull_hp,
            "Schiffsvorlage geladen"
        );
    }
    for (id, module) in &catalog.modules {
        info!(
            id = %id,
            name = %module.name,
            slot_type = ?module.slot_type,
            // v0.4.0 (Prompt 4.1): Masse fließt in die Effective-Masse
            // des Schiffes (Leermasse + Modulmassen). `f64::from`, weil
            // `tracing::Value` nicht für `f32` implementiert ist.
            mass_kg = f64::from(module.mass_kg),
            // v0.4.1 (Prompt 4.2): Funktionale Kategorie + Kampfwerte
            // (Waffe: Schaden pro Schuss; Bergbau-Laser: TP pro Sekunde).
            module_kind = ?module.module_kind,
            damage = f64::from(module.damage),
            range_m = f64::from(module.range_m),
            "Modulvorlage geladen"
        );
    }
    // v0.5.0 (Prompt 5.1): Sternsysteme, Zonen und Sprungtore aus
    // `assets_data/systems/*.ron` — Aggregat im Katalog-Log, danach
    // eine Detailzeile pro System/Zone/Tor (deterministisch, da
    // `systems`/`zones`/`stargates` BTreeMap sind).
    let zone_count: usize = catalog.systems.values().map(|s| s.zones.len()).sum();
    let stargate_count: usize = catalog.systems.values().map(|s| s.stargates.len()).sum();
    info!(
        systems = catalog.system_count(),
        zones = zone_count,
        stargates = stargate_count,
        "Spieldaten-Katalog geladen (Sternsysteme)"
    );
    for (id, system) in &catalog.systems {
        info!(
            id = %id,
            name = %system.name,
            zones = system.zones.len(),
            stargates = system.stargates.len(),
            "Sternsystem geladen"
        );
        for zone in system.zones.values() {
            info!(
                system_id = %id,
                zone_id = %zone.id,
                name = %zone.name,
                kind = ?zone.kind,
                "Zone geladen"
            );
        }
        for gate in system.stargates.values() {
            info!(
                system_id = %id,
                gate_id = %gate.id,
                name = %gate.name,
                zone_id = %gate.zone_id,
                target_system_id = %gate.target_system_id,
                target_zone_id = %gate.target_zone_id,
                "Sprungtor geladen"
            );
        }
    }

    // v0.1.5.5 (Prompt 5.6): Lokalisierungstabellen (DE/EN + Mod-
    // Overlays) laden — gleiche Regeln wie der Spielkatalog
    // (`(load_order, id)`, per-Key-Fallback auf Deutsch). Fehlende oder
    // defekte Dateien beenden das Binary sauber (Exit 1, Fail-fast wie
    // bei Katalog/DB); ein fehlendes `mods/` ist kein Fehler.
    let locales = match LocaleCatalog::load_from_dir_with_mods(&assets_dir, &mods_dir) {
        Ok(locales) => Arc::new(locales),
        Err(err) => {
            error!(
                "Lokalisierungstabellen '{}' (inkl. Mods '{}) konnten nicht geladen werden: {err}",
                assets_dir.display(),
                mods_dir.display()
            );
            std::process::exit(1);
        }
    };
    info!(
        dir = %assets_dir.display(),
        de_keys = locales.key_count("de"),
        en_keys = locales.key_count("en"),
        "Lokalisierungstabellen geladen"
    );

    // v0.2.1: Laufzeit-Konfiguration erst nach dem Katalog bauen — sie
    // enthält das Startschiff (fehlende Vorlage => sauberes Exit 1).
    let cfg = match load_config(&catalog, Arc::clone(&locales)) {
        Ok(cfg) => cfg,
        Err(err) => {
            error!("{err}");
            std::process::exit(1);
        }
    };

    if let Err(err) = run(cfg) {
        error!(%err, "Server wurde mit Fehler beendet");
        std::process::exit(1);
    }
}

/// Löst das Assets-Verzeichnis auf (Schritt 2.1).
//
/// Reihenfolge:
/// 1. `./assets_data` relativ zum Arbeitsverzeichnis (`cargo run -p
///    ragespace_server` setzt den Workspace-Root als CWD).
/// 2. Fallback über `CARGO_MANIFEST_DIR` (`crates/ragespace_server` →
///    Workspace-Root), damit das Binary auch bei direktem Aufruf aus einem
///    beliebigen Arbeitsverzeichnis die Daten findet.
fn resolve_assets_dir() -> PathBuf {
    let from_cwd = Path::new("assets_data");
    if from_cwd.is_dir() {
        return from_cwd.to_path_buf();
    }
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets_data")
}

/// Löst das Mods-Verzeichnis auf (v0.5.3, Prompt 5.4).
//
/// Gleiche Reihenfolge wie [`resolve_assets_dir`]: `./mods` relativ zum
/// Arbeitsverzeichnis, sonst Fallback über `CARGO_MANIFEST_DIR`
/// (Workspace-Root). Ein fehlendes Verzeichnis ist **kein** Fehler —
/// [`GameCatalog::load_from_dir_with_mods`] behandelt es wie "keine
/// Mods" (Plug-and-play); beide Server und Client-Brücke laden so
/// immer dasselbe Repo-`mods/`.
fn resolve_mods_dir() -> PathBuf {
    let from_cwd = Path::new("mods");
    if from_cwd.is_dir() {
        return from_cwd.to_path_buf();
    }
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../mods")
}

/// Baut die Laufzeit-Konfiguration aus CLI-Args, Env-Var und GameCatalog
/// zusammen.
//
/// Die UDP-Bind-Adresse ist seit v0.1.1 fest auf `127.0.0.1:5000` gesetzt;
/// konfigurierbar sind `max_ticks` und (v0.3.1) die Admin-Bind-Adresse
/// (CLI > Env > Default, siehe `pick_admin_addr`).
/// v0.2.1: Das Startschiff (`DEFAULT_SHIP_ID`) wird aus dem Katalog
/// ausgewählt und als `initial_ship` mitgegeben.
/// v0.4.0: Der Katalog wird zusätzlich geklont in die Config übergeben
/// (serverautoritative Fitting-Validierung, siehe `crate::net::run`).
/// v0.5.1 (Prompt 5.2): Die Welt-DB (`DEFAULT_WORLD_DB_FILE`) wird hier
/// geöffnet/migriert und als `world_store` mitgegeben.
/// v0.5.2 (Prompt 5.3): Der Store erhält die Ökonomie-Konfiguration aus
/// dem Katalog (`catalog.economy`, geladen aus `assets_data/economy.ron`)
/// — `Store::open_with_economy` validiert sie fail-fast.
/// v0.1.5.5 (Prompt 5.6): Die Lokalisierungstabellen gehen als `locales`
/// (`Arc`, unveränderlich) in die Config über — Admin-Endpunkt
/// `GET /api/locales/{lang}`.
/// v0.1.6.0 (Prompt 6.0c.1): Der Warp-Modus kommt aus der Env-Var
/// `RAGESPACE_WARP_MODE` (siehe `resolve_warp_mode`; ungültige Werte
/// enden fail-fast mit Exit 1).
fn load_config(
    catalog: &GameCatalog,
    locales: Arc<LocaleCatalog>,
) -> Result<ServerRunConfig, String> {
    let bind_addr = DEFAULT_BIND_ADDR
        .parse()
        .map_err(|err| format!("Ungültige Bind-Adresse '{DEFAULT_BIND_ADDR}': {err}"))?;
    // v0.3.1: Admin-Adresse aus CLI/Env/Default auflösen (siehe
    // `pick_admin_addr`); ein ungültiger String beendet den Start mit
    // Exit 1 (Fail-fast wie bisher).
    let admin_bind_addr_str = parse_admin_addr()?;
    let admin_bind_addr = admin_bind_addr_str
        .parse()
        .map_err(|err| format!("Ungültige Admin-Bind-Adresse '{admin_bind_addr_str}': {err}"))?;
    // v0.1.4: Das Binary besitzt das Shutdown-Flag; der Admin-Endpunkt
    // `POST /api/control/shutdown` setzt es, damit der Tick-Loop sauber endet.
    let shutdown_flag = Arc::new(AtomicBool::new(false));
    // v0.5.1 (Prompt 5.2): Welt-DB (Spielerkonten + Markt-Orders) öffnen
    // und idempotent migrieren — Fail-fast wie bei Bind-Adresse und
    // Katalog: eine nicht öffnbare DB beendet den Start mit Exit 1.
    // v0.5.2 (Prompt 5.3): Der Store erhält die Ökonomie-Konfiguration
    // aus dem Katalog (`assets_data/economy.ron`); ungültige Werte
    // (`StoreError::InvalidEconomy`) beenden den Start ebenfalls mit
    // Exit 1 (fail-fast wie der Katalog-Ladepfad).
    let world_store = Arc::new(
        Store::open_with_economy(DEFAULT_WORLD_DB_FILE, catalog.economy)
            .map_err(|err| format!("Welt-DB '{DEFAULT_WORLD_DB_FILE}' nicht öffnbar: {err}"))?,
    );
    info!(
        file = DEFAULT_WORLD_DB_FILE,
        "Welt-DB geöffnet (Spielerkonten + Markt-Orders)"
    );
    let economy = world_store.economy();
    info!(
        broker_fee_percent = economy.broker_fee_percent,
        sales_tax_percent = economy.sales_tax_percent,
        starting_credits = economy.starting_credits,
        "Ökonomie-Konfiguration aktiv (assets_data/economy.ron)"
    );
    // v0.1.6.0 (Prompt 6.0c.1): Warp-Modus aus Env-Var
    // `RAGESPACE_WARP_MODE` (nicht gesetzt/leer = Default `Timed` seit
    // v0.1.6.27); ungültige Werte beenden den Start fail-fast mit Exit 1
    // (wie bei Katalog, DB und Bind-Adresse).
    let warp_mode = resolve_warp_mode(std::env::var("RAGESPACE_WARP_MODE").ok())?;
    Ok(ServerRunConfig {
        bind_addr,
        max_clients: DEFAULT_MAX_CLIENTS,
        max_ticks: parse_max_ticks()?,
        shutdown_flag: Some(Arc::clone(&shutdown_flag)),
        bound_addr_tx: None,
        // Produktion: fixes Admin-Port; die gebundene Adresse muss nicht
        // gemeldet werden (der Admin-Server loggt sie selbst).
        admin_bind_addr: Some(admin_bind_addr),
        bound_admin_addr_tx: None,
        // v0.2.1: Startschiff für jede neue Client-Verbindung; fehlt die
        // Vorlage im Katalog, verweigert der Server den Start (Fail-fast).
        initial_ship: catalog.ship(DEFAULT_SHIP_ID).cloned().ok_or_else(|| {
            format!(
                "Startschiff '{DEFAULT_SHIP_ID}' fehlt im GameCatalog \
                     (assets_data/ships/{DEFAULT_SHIP_ID}.ron)"
            )
        })?,
        // v0.4.0 (Prompt 4.1): Modul-Katalog für die serverautoritative
        // Fitting-Validierung (`validate_fitting`) — geklont, damit `run`
        // unabhängig vom Katalog in `main` lebt.
        catalog: catalog.clone(),
        // v0.1.5.5 (Prompt 5.6): Lokalisierungstabellen (DE/EN + Mod-
        // Overlays) für den Admin-Endpunkt `GET /api/locales/{lang}`;
        // unveränderlicher Eigenbesitz, geteilt mit dem Admin-Kontext.
        locales,
        // v0.5.1 (Prompt 5.2): Geteilter SQLite-Store der Server-Welt
        // (Spielerkonten + Markt-Orders), geteilt mit Tick-Loop und
        // Admin-Handlern.
        world_store,
        // v0.1.6.0 (Prompt 6.0c.1): Warp-Modus (Env
        // `RAGESPACE_WARP_MODE`, Default `Timed` = 4-Phasen-Warp-Sequenz
        // seit v0.1.6.27).
        warp_mode,
        // v0.1.6.24 (User-Bugliste 6): Produktion startete OHNE das
        // Default-Asteroidenfeld (leere Kampfschaden-Welt). v0.1.6.40
        // (Roadmap 6.8m): Produktion startete mit den Motion-Cue-
        // Landmarken; v0.1.6.47 (Roadmap 6.8s): Produktion startet
        // wieder `Empty` — die Stationswelt (Strukturen-Renderer,
        // Andock-Navi) trägt die visuellen Bezugspunkte beim Fliegen,
        // der Spawn bleibt am Stations-Anker verankert (siehe
        // `crate::net` Connect-Handler). Die Integrationstests pinnen
        // `StartWorldContent::DefaultField` (Bestandsverhalten).
        start_world: StartWorldContent::Empty,
    })
}

/// Liest das Tick-Limit: CLI-Flag `--max-ticks <N>` hat Vorrang, sonst
/// Env-Var `RAGESPACE_MAX_TICKS`. `None` = unbegrenzt laufen.
fn parse_max_ticks() -> Result<Option<u64>, String> {
    let mut args = std::env::args().skip(1);
    let mut from_cli: Option<String> = None;
    while let Some(arg) = args.next() {
        if arg == "--max-ticks" {
            from_cli = Some(
                args.next()
                    .ok_or_else(|| "--max-ticks erwartet einen numerischen Wert".to_string())?,
            );
        }
    }

    let raw = from_cli.or_else(|| std::env::var("RAGESPACE_MAX_TICKS").ok());
    match raw {
        None => Ok(None),
        Some(value) => value
            .parse::<u64>()
            .map(Some)
            .map_err(|_| format!("Ungültige Tick-Anzahl '{value}': muss positive Ganzzahl sein")),
    }
}

/// Liest die Admin-Bind-Adresse aus den CLI-Args (`--admin-addr <ADDR>`)
/// und der Env-Var `RAGESPACE_ADMIN_ADDR`; die Priorität
/// (CLI > Env > Default) entscheidet `pick_admin_addr`.
fn parse_admin_addr() -> Result<String, String> {
    let mut args = std::env::args().skip(1);
    let mut from_cli: Option<String> = None;
    while let Some(arg) = args.next() {
        if arg == "--admin-addr" {
            from_cli = Some(args.next().ok_or_else(|| {
                "--admin-addr erwartet einen Wert im Format host:port".to_string()
            })?);
        }
    }
    let from_env = std::env::var("RAGESPACE_ADMIN_ADDR").ok();
    Ok(pick_admin_addr(from_cli, from_env))
}

/// v0.3.1: Priorität für die Admin-Bind-Adresse — CLI `--admin-addr` >
/// Env `RAGESPACE_ADMIN_ADDR` > Default `DEFAULT_ADMIN_BIND_ADDR`.
/// Bewusst als reine Funktion (ohne Prozess-Globals) gebaut, damit die
/// Rangfolge unit-getestet werden kann.
fn pick_admin_addr(cli: Option<String>, env: Option<String>) -> String {
    cli.or(env)
        .unwrap_or_else(|| DEFAULT_ADMIN_BIND_ADDR.to_string())
}

#[cfg(test)]
mod tests {
    use super::{pick_admin_addr, DEFAULT_ADMIN_BIND_ADDR};

    #[test]
    fn admin_addr_prioritaet_cli_umgibt_env_und_default() {
        // CLI hat Vorrang vor Env und Default.
        assert_eq!(
            pick_admin_addr(Some("127.0.0.1:9090".into()), Some("127.0.0.1:8081".into())),
            "127.0.0.1:9090"
        );
        // Env hat Vorrang vor dem Default.
        assert_eq!(
            pick_admin_addr(None, Some("127.0.0.1:8081".into())),
            "127.0.0.1:8081"
        );
        // Ohne CLI und Env greift der Default.
        assert_eq!(pick_admin_addr(None, None), DEFAULT_ADMIN_BIND_ADDR);
    }
}
