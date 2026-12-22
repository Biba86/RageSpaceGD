//! SQLite-Persistenz (v0.5.1, Prompt 5.2): Spielerkonten und Markt.
//!
//! Dedizierte Server-Welt in einer transaktionalen Datenbank:
//!
//! * **Spielerkonten** (`players`): Credits-Wallet, Inventar (Menge je
//!   Item-ID) und das letzte gültige Fitting (Modul-IDs je Slot, als
//!   JSON-Text);
//! * **Markt-Orders** (`orders`): sell-/buy-Orders mit Preis je Item und
//!   System (Gegenstand der v0.6-Ökonomie — das Matching kommt später,
//!   gespeichert wird jetzt schon).
//!
//! Alle Schreibvorgänge laufen in SQL-Transaktionen; [`Store`] ist nicht
//! klonbar (eine SQLite-Verbindung pro Instanz) und wird per
//! [`Arc`](std::sync::Arc) mit dem Tick-Loop geteilt.
//!
//! **Konten-Modell (v0.5.1):** Accounts existieren **pro Server-Instanz
//! und Client-ID** — die Client-ID aus dem netcode-Handshake
//! ([`crate::net`]) ist der vorläufige Account-Schlüssel. Kein Login,
//! keine Passwörter, keine Cross-Server-Identität. Ein späteres
//! Auth-/Session-System ersetzt die Client-ID dann als Schlüssel, ohne
//! das Schema zu ändern.
//!
//! v0.5.2 (Prompt 5.3): Der Store führt zusätzlich (a) die Ökonomie-
//! Konfiguration [`EconomyConfig`] (Broker-Gebühr/Umsatzsteuer fließen
//! in [`Store::execute_sell_order`], das Startguthaben in
//! [`Store::ensure_player`]; Quelle der Wahrheit ist
//! `assets_data/economy.ron`) und (b) die Tabelle `hangar_inventory`
//! (stationsgebundenes Hangar-Inventar pro Spieler/Station/Item) für die
//! Raumstationen.

use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;
use std::sync::{Arc, Mutex, RwLock};

use rusqlite::{params, Connection, OptionalExtension};

use ragespace_shared::{EconomyConfig, ShipFitting};

/// Default-Dateiname der Welt-Datenbank (relativ zum CWD); von
/// `crate::net` über `ServerRunConfig` gesetzt.
pub const DEFAULT_WORLD_DB_FILE: &str = "ragespace_world.db";

/// Startguthaben jedes neuen Spielerkontos in der **neutralen Default-
/// Ökonomie**. v0.5.2 (Prompt 5.3): abgeleitet von
/// [`EconomyConfig::new_default`] statt hartcodiert; der produktive
/// Server öffnet den Store mit der Ökonomie aus
/// `assets_data/economy.ron` ([`Store::open_with_economy`]), danach
/// bestimmt `economy.starting_credits` das Startguthaben.
pub const STARTING_CREDITS: i64 = EconomyConfig::new_default().starting_credits;

/// Fehler der Persistenz-Schicht.
///
/// Bewusst manuelles `Display`/`Error` wie [`CombatError`](crate::combat::CombatError)
/// — die Crate nutzt kein `thiserror`.
#[derive(Debug)]
pub enum StoreError {
    /// SQLite-/Transaktionsfehler (Verbindungsabbruch, Constraint-
    /// Verletzung, IO-Fehler der DB-Datei, ...).
    Sql(rusqlite::Error),
    /// Ungültige Order-Eingabe (Seite/Preis/Menge).
    InvalidOrder(String),
    /// Ungültige Ökonomie-Konfiguration (v0.5.2, Prompt 5.3): Gebühren
    /// außerhalb 0..=100 oder negatives Startguthaben.
    InvalidEconomy(String),
    /// Ein gültiges Fitting ließ sich nicht aus der DB dekodieren
    /// (manuell beschädigte Zeile; sollte dank serverseitiger
    /// Validierung nie passieren).
    FittingDecode(serde_json::Error),
    /// Datei-System-Fehler (Anlegen des DB-Verzeichnisses).
    Io(std::io::Error),
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Sql(err) => write!(f, "SQLite-Fehler: {err}"),
            Self::InvalidOrder(msg) => write!(f, "Ungültige Order: {msg}"),
            Self::InvalidEconomy(msg) => {
                write!(f, "Ungültige Ökonomie-Konfiguration: {msg}")
            }
            Self::FittingDecode(err) => write!(f, "Fitting nicht dekodierbar: {err}"),
            Self::Io(err) => write!(f, "IO-Fehler: {err}"),
        }
    }
}

impl std::error::Error for StoreError {}

impl From<rusqlite::Error> for StoreError {
    fn from(err: rusqlite::Error) -> Self {
        Self::Sql(err)
    }
}

impl From<serde_json::Error> for StoreError {
    fn from(err: serde_json::Error) -> Self {
        Self::FittingDecode(err)
    }
}

impl From<std::io::Error> for StoreError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

/// Ergebnis einer [`Store::execute_sell_order`]-Transaktion.
//
/// v0.5.2 (Prompt 5.3): Die Gutschrift (`credits`) ist der **Netto**-
/// Betrag nach Broker-Gebühr und Umsatzsteuer; die Zwischenwerte sind
/// additiv ergänzt, damit Client und Admin-Dashboard die Aufschlüsselung
/// sehen können.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
pub struct OrderExecution {
    /// Preis der Order (pro Einheit, wie eingetragen).
    pub price_per_unit: i64,
    /// Brutto-Umsatz (`Menge * Preis`) vor Gebühren.
    pub gross: i64,
    /// Broker-Gebühr: `round(gross * broker_fee_percent / 100)`
    /// (kaufmännisch gerundet, v0.5.2).
    pub broker_fee: i64,
    /// Umsatzsteuer: `round((gross - broker_fee) * sales_tax_percent /
    /// 100)` (kaufmännisch gerundet, v0.5.2).
    pub sales_tax: i64,
    /// Gutgeschriebene Credits (**Netto**: `gross - broker_fee -
    /// sales_tax`, defensive Clamp auf >= 0).
    pub credits: i64,
    /// Neuer Kontostand des Ausführers nach der Transaktion.
    pub new_balance: i64,
}

/// Ein Datensatz der Markt-Order-Tabelle.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct OrderRecord {
    /// Auto-Increment-Primärschlüssel (Order-Nummer).
    pub order_id: i64,
    /// `"sell"` oder `"buy"` (von [`Store::create_order`] validiert).
    pub side: String,
    /// Account des Order-Erstellers (v0.5.1: netcode-Client-ID).
    pub owner_id: i64,
    /// Item-ID (z. B. `"ore"`, `"laser_01"`).
    pub item_id: String,
    /// System-ID des Marktplatzes (z. B. `"sol_alpha"`).
    pub system_id: String,
    /// Preis pro Einheit in Credits.
    pub price_per_unit: i64,
    /// Order-Menge (> 0).
    pub quantity: i64,
}

/// Ein Inventar-Eintrag: Item-ID + Menge.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct InventoryItem {
    /// Item-ID (z. B. `"ore"`).
    pub item_id: String,
    /// Bestand auf dem Konto (> 0; Einträge mit 0 werden entfernt).
    pub quantity: i64,
}

/// Ein Eintrag des stationsgebundenen Hangar-Inventars (v0.5.2,
/// Prompt 5.3): Menge eines Items im Hangar einer bestimmten
/// Raumstation-Zone eines Spielers.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct HangarRecord {
    /// Account-Schlüssel (netcode-Client-ID).
    pub player_id: i64,
    /// Zonen-ID der Raumstation (z. B. `"sol_alpha_station"`).
    pub station_zone_id: String,
    /// Item-ID (z. B. `"ore"`).
    pub item_id: String,
    /// Bestand im Hangar (> 0; Einträge mit 0 werden entfernt).
    pub quantity: i64,
}

/// Ein Spielerkonto (Wallet + Inventar + letztes gültiges Fitting).
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct PlayerRecord {
    /// Account-Schlüssel (v0.5.1: die netcode-Client-ID).
    pub player_id: i64,
    /// Credits-Wallet (>= 0).
    pub credits: i64,
    /// Inventar, deterministisch sortiert nach Item-ID.
    pub inventory: Vec<InventoryItem>,
    /// Letztes gültiges Fitting des Spielers (vom Server nach einem
    /// erfolgreichen `UpdateFitting` gespeichert; `None` = nie).
    pub fitting: Option<ShipFitting>,
}
/// SQLite-Store der Server-Welt (Spielerkonten + Markt-Orders).
///
/// Eine Instanz hält **eine** SQLite-Verbindung, gekapselt in einer
/// `Mutex` (damit sie über [`Arc`] mit dem Tick-Loop geteilt werden
/// kann). Alle Operationen laufen transaktional; die DB-Datei wird beim
/// Öffnen mit `PRAGMA journal_mode=WAL` konfiguriert (parallele
/// Lesezugriffe, kurze Schreib-Locks).
pub struct Store {
    conn: Mutex<Connection>,
    /// Ökonomie-Konfiguration (v0.5.2, Prompt 5.3): Broker-Gebühr und
    /// Umsatzsteuer für [`Store::execute_sell_order`], Startguthaben für
    /// [`Store::ensure_player`]. Separates `RwLock` (nicht in der DB
    /// persistiert — Quelle der Wahrheit ist `assets_data/economy.ron`;
    /// [`Store::set_economy`] erlaubt temporäre Admin-Änderungen).
    economy: RwLock<EconomyConfig>,
}

/// Die SQLite-Verbindung ist nicht `Debug`-fähig; bewusst nur die
/// Struktur anzeigen (keine Interna, s. Doc-Kommentar am Struct).
impl std::fmt::Debug for Store {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Store").finish_non_exhaustive()
    }
}

impl Store {
    /// Öffnet (oder legt an) die Welt-DB unter `path` und migriert das
    /// Schema idempotent.
    ///
    /// `:memory:` (Tests) oder ein Dateipfad sind möglich; das
    /// Verzeichnis des Pfads wird bei Bedarf angelegt.
    /// v0.5.2 (Prompt 5.3): Die Ökonomie-Konfiguration ist neutral
    /// ([`EconomyConfig::default`] — 0 % Gebühren, [`STARTING_CREDITS`]
    /// Startguthaben); der produktive Server nutzt
    /// [`Store::open_with_economy`].
    pub fn open(path: impl AsRef<Path>) -> Result<Self, StoreError> {
        Self::open_with_economy(path, EconomyConfig::default())
    }

    /// Wie [`Store::open`], aber mit expliziter Ökonomie-Konfiguration
    /// (v0.5.2, Prompt 5.3). Ungültige Werte (Gebühren außerhalb
    /// 0.0..=100.0, negatives Startguthaben) werden abgelehnt
    /// ([`StoreError::InvalidEconomy`]) — Fail-fast wie beim Katalog-Laden.
    pub fn open_with_economy(
        path: impl AsRef<Path>,
        economy: EconomyConfig,
    ) -> Result<Self, StoreError> {
        economy
            .validate()
            .map_err(|err| StoreError::InvalidEconomy(err.to_string()))?;
        let path = path.as_ref();
        if path != std::path::Path::new(":memory:") {
            if let Some(parent) = path.parent() {
                if !parent.as_os_str().is_empty() {
                    std::fs::create_dir_all(parent)?;
                }
            }
        }
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        let store = Self {
            conn: Mutex::new(conn),
            economy: RwLock::new(economy),
        };
        store.migrate()?;
        Ok(store)
    }

    /// Aktuelle Ökonomie-Konfiguration (Kopie; v0.5.2, Prompt 5.3).
    pub fn economy(&self) -> EconomyConfig {
        *self.economy.read().expect("Economy-RwLock nie vergiftet")
    }

    /// Ersetzt die Ökonomie-Konfiguration zur Laufzeit (Admin-API,
    /// v0.5.2, Prompt 5.3). Validiert denselben Wertebereich wie beim
    /// Laden; ungültige Werte werden abgelehnt
    /// ([`StoreError::InvalidEconomy`]). Die Änderung ist **nicht
    /// persistent** (übersteht keinen Server-Neustart — Quelle der
    /// Wahrheit bleibt `assets_data/economy.ron`).
    pub fn set_economy(&self, economy: EconomyConfig) -> Result<(), StoreError> {
        economy
            .validate()
            .map_err(|err| StoreError::InvalidEconomy(err.to_string()))?;
        *self.economy.write().expect("Economy-RwLock nie vergiftet") = economy;
        Ok(())
    }

    /// Idempotente Migration (bei jedem Öffnen): Tabellen + Indizes.
    fn migrate(&self) -> Result<(), StoreError> {
        let conn = self.conn.lock().expect("Store-Mutex nie vergiftet");
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS players (
                 player_id      INTEGER PRIMARY KEY,
                 credits        INTEGER NOT NULL DEFAULT 0,
                 inventory_json TEXT NOT NULL DEFAULT '[]',
                 fitting_json   TEXT
             );
             CREATE TABLE IF NOT EXISTS orders (
                 order_id       INTEGER PRIMARY KEY AUTOINCREMENT,
                 side           TEXT NOT NULL,
                 owner_id       INTEGER NOT NULL,
                 item_id        TEXT NOT NULL,
                 system_id      TEXT NOT NULL,
                 price_per_unit INTEGER NOT NULL,
                 quantity       INTEGER NOT NULL,
                 created_at     INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_orders_item
                 ON orders(item_id, system_id);
             CREATE TABLE IF NOT EXISTS hangar_inventory (
                 player_id       INTEGER NOT NULL,
                 station_zone_id TEXT NOT NULL,
                 item_id         TEXT NOT NULL,
                 quantity        INTEGER NOT NULL,
                 PRIMARY KEY (player_id, station_zone_id, item_id)
             );",
        )?;
        Ok(())
    }

    // ============================ Spieler ============================

    /// Legt das Konto eines Spielers an, falls es noch nicht existiert
    /// (idempotent; wird beim Client-Connect aufgerufen). Bestands-
    /// konten bleiben unverändert (Credits/Inventar/Fitting gehen nicht
    /// verloren, ein zweiter Connect überschreibt nichts).
    pub fn ensure_player(&self, player_id: i64) -> Result<PlayerRecord, StoreError> {
        // v0.5.2 (Prompt 5.3): Startguthaben aus der Ökonomie-
        // Konfiguration (nicht mehr hartkodiert); die neutrale Default-
        // Ökonomie trägt `STARTING_CREDITS`.
        let starting_credits = self.economy().starting_credits;
        {
            let conn = self.conn.lock().expect("Store-Mutex nie vergiftet");
            conn.execute(
                "INSERT OR IGNORE INTO players (player_id, credits) VALUES (?1, ?2)",
                params![player_id, starting_credits],
            )?;
        }
        self.player(player_id)
    }

    /// Liest ein Spielerkonto.
    ///
    /// # Errors
    /// [`StoreError::Sql`] bei DB-Fehlern oder unbekannten Spielern
    /// (`QueryReturnedNoRows`); [`StoreError::FittingDecode`] bei einer
    /// unlesbaren `fitting_json`-Zeile.
    pub fn player(&self, player_id: i64) -> Result<PlayerRecord, StoreError> {
        let conn = self.conn.lock().expect("Store-Mutex nie vergiftet");
        let row = conn
            .query_row(
                "SELECT player_id, credits, inventory_json, fitting_json
                 FROM players WHERE player_id = ?1",
                params![player_id],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, i64>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, Option<String>>(3)?,
                    ))
                },
            )
            .optional()?;
        let Some((player_id, credits, inventory_json, fitting_json)) = row else {
            return Err(StoreError::Sql(rusqlite::Error::QueryReturnedNoRows));
        };
        Ok(PlayerRecord {
            player_id,
            credits,
            inventory: decode_inventory(&inventory_json)?,
            fitting: match fitting_json {
                Some(text) => Some(serde_json::from_str::<ShipFitting>(&text)?),
                None => None,
            },
        })
    }
    /// Addiert (positiv) oder subtrahiert (negativ) Credits des Kontos.
    ///
    /// Ein negativer Saldo wird in derselben Transaktion abgelehnt
    /// (Rückgabe des **alten** Stands, kein Fehler): Der Markt verweigert
    /// Käufe ohne Deckung. Unbekannte Spieler liefern
    /// [`StoreError::Sql`].
    pub fn adjust_credits(&self, player_id: i64, delta: i64) -> Result<i64, StoreError> {
        let mut conn = self.conn.lock().expect("Store-Mutex nie vergiftet");
        let tx = conn.transaction()?;
        let current: i64 = tx.query_row(
            "SELECT credits FROM players WHERE player_id = ?1",
            params![player_id],
            |row| row.get(0),
        )?;
        let updated = current + delta;
        if updated < 0 {
            // Kein Commit -> Transaktion rolled back, Kontostand bleibt.
            return Ok(current);
        }
        tx.execute(
            "UPDATE players SET credits = ?2 WHERE player_id = ?1",
            params![player_id, updated],
        )?;
        tx.commit()?;
        Ok(updated)
    }

    /// Addiert (oder subtrahiert, `delta < 0`) Inventar-Einheiten eines
    /// Items. Negative Bestände werden in derselben Transaktion
    /// abgelehnt (Rückgabe des **alten** Bestands, kein Fehler);
    /// Einträge mit Menge 0 werden entfernt. Unbekannte Spieler liefern
    /// [`StoreError::Sql`].
    pub fn adjust_inventory(
        &self,
        player_id: i64,
        item_id: &str,
        delta: i64,
    ) -> Result<i64, StoreError> {
        let mut conn = self.conn.lock().expect("Store-Mutex nie vergiftet");
        let tx = conn.transaction()?;
        let inventory_json: String = tx.query_row(
            "SELECT inventory_json FROM players WHERE player_id = ?1",
            params![player_id],
            |row| row.get(0),
        )?;
        let mut inventory = decode_inventory(&inventory_json)?;
        let current = inventory
            .iter()
            .find(|item| item.item_id == item_id)
            .map_or(0, |item| item.quantity);
        let updated = current + delta;
        if updated < 0 {
            return Ok(current);
        }
        match inventory.iter_mut().find(|item| item.item_id == item_id) {
            Some(slot) => slot.quantity = updated,
            None if updated > 0 => {
                inventory.push(InventoryItem {
                    item_id: item_id.to_string(),
                    quantity: updated,
                });
                // Deterministische Sortierung (Item-ID) halten.
                inventory.sort_by(|a, b| a.item_id.cmp(&b.item_id));
            }
            _ => {}
        }
        inventory.retain(|item| item.quantity > 0);
        tx.execute(
            "UPDATE players SET inventory_json = ?2 WHERE player_id = ?1",
            params![player_id, encode_inventory(&inventory)],
        )?;
        tx.commit()?;
        Ok(updated)
    }

    // ========================= Hangar (Stationen) =========================

    /// Addiert (oder subtrahiert, `delta < 0`) Einheiten eines Items im
    /// Hangar einer Raumstation-Zone (v0.5.2, Prompt 5.3).
    //
    /// Negative Bestände werden ruhig abgelehnt (Rückgabe des **alten**
    /// Bestands, kein Fehler — wie [`Store::adjust_inventory`]); Einträge
    /// mit Menge 0 werden entfernt. Der Eintrag ist pro
    /// `(player_id, station_zone_id, item_id)` eindeutig — dieselbe
    /// Item-ID an zwei Stationen ist zwei unabhängige Bestände.
    ///
    /// Hinweis: Es wird keine Spieler-Existenz geprüft (der Aufrufer —
    /// der net-Handler — garantiert sie, sobald ein Schiff existiert);
    /// unbekannte Spieler liefern einfach einen leeren Hangar.
    pub fn adjust_hangar_inventory(
        &self,
        player_id: i64,
        station_zone_id: &str,
        item_id: &str,
        delta: i64,
    ) -> Result<i64, StoreError> {
        let mut conn = self.conn.lock().expect("Store-Mutex nie vergiftet");
        let tx = conn.transaction()?;
        let current: i64 = tx
            .query_row(
                "SELECT quantity FROM hangar_inventory
                 WHERE player_id = ?1 AND station_zone_id = ?2 AND item_id = ?3",
                params![player_id, station_zone_id, item_id],
                |row| row.get(0),
            )
            .optional()?
            .unwrap_or(0);
        let updated = current + delta;
        if updated < 0 {
            // Kein Commit -> Transaktion rolled back, Bestand bleibt.
            return Ok(current);
        }
        if updated == 0 {
            tx.execute(
                "DELETE FROM hangar_inventory
                 WHERE player_id = ?1 AND station_zone_id = ?2 AND item_id = ?3",
                params![player_id, station_zone_id, item_id],
            )?;
        } else {
            tx.execute(
                "INSERT OR REPLACE INTO hangar_inventory
                     (player_id, station_zone_id, item_id, quantity)
                 VALUES (?1, ?2, ?3, ?4)",
                params![player_id, station_zone_id, item_id, updated],
            )?;
        }
        tx.commit()?;
        Ok(updated)
    }

    /// Bestandsliste eines Hangars (eine Raumstation-Zone),
    /// deterministisch nach Item-ID sortiert (v0.5.2, Prompt 5.3).
    pub fn hangar_inventory(
        &self,
        player_id: i64,
        station_zone_id: &str,
    ) -> Result<Vec<InventoryItem>, StoreError> {
        let conn = self.conn.lock().expect("Store-Mutex nie vergiftet");
        let mut stmt = conn.prepare(
            "SELECT item_id, quantity FROM hangar_inventory
             WHERE player_id = ?1 AND station_zone_id = ?2
             ORDER BY item_id ASC",
        )?;
        let rows = stmt.query_map(params![player_id, station_zone_id], |row| {
            Ok(InventoryItem {
                item_id: row.get(0)?,
                quantity: row.get(1)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    /// Alle Hangar-Einträge aller Spieler/Stationen (Admin-/Debug-
    /// Zwecke; deterministisch nach Spieler, Station, Item — v0.5.2).
    pub fn all_hangar_inventory(&self) -> Result<Vec<HangarRecord>, StoreError> {
        let conn = self.conn.lock().expect("Store-Mutex nie vergiftet");
        let mut stmt = conn.prepare(
            "SELECT player_id, station_zone_id, item_id, quantity
             FROM hangar_inventory
             ORDER BY player_id ASC, station_zone_id ASC, item_id ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(HangarRecord {
                player_id: row.get(0)?,
                station_zone_id: row.get(1)?,
                item_id: row.get(2)?,
                quantity: row.get(3)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    /// Speichert das letzte gültige Fitting eines Spielers (als JSON).
    ///
    /// # Errors
    /// [`StoreError::Sql`] bei DB-Fehlern oder unbekannten Spielern.
    pub fn set_fitting(&self, player_id: i64, fitting: &ShipFitting) -> Result<(), StoreError> {
        let conn = self.conn.lock().expect("Store-Mutex nie vergiftet");
        let changed = conn.execute(
            "UPDATE players SET fitting_json = ?2 WHERE player_id = ?1",
            params![player_id, serde_json::to_string(fitting)?],
        )?;
        if changed == 0 {
            return Err(StoreError::Sql(rusqlite::Error::QueryReturnedNoRows));
        }
        Ok(())
    }

    /// Liste aller Konten (Admin-/Debug-Zwecke; aufsteigend nach ID).
    pub fn all_players(&self) -> Result<Vec<PlayerRecord>, StoreError> {
        let conn = self.conn.lock().expect("Store-Mutex nie vergiftet");
        let mut stmt = conn.prepare(
            "SELECT player_id, credits, inventory_json, fitting_json
             FROM players ORDER BY player_id ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Option<String>>(3)?,
            ))
        })?;
        let mut players = Vec::new();
        for record in rows {
            let (player_id, credits, inventory_json, fitting_json) = record?;
            players.push(PlayerRecord {
                player_id,
                credits,
                inventory: decode_inventory(&inventory_json)?,
                fitting: match fitting_json {
                    Some(text) => Some(serde_json::from_str::<ShipFitting>(&text)?),
                    None => None,
                },
            });
        }
        Ok(players)
    }

    // ============================= Markt =============================

    /// Trägt eine Markt-Order ein.
    ///
    /// `side` muss `"sell"` oder `"buy"` sein; `price_per_unit >= 0`
    /// und `quantity > 0` werden erzwungen (sonst
    /// [`StoreError::InvalidOrder`]).
    pub fn create_order(
        &self,
        side: &str,
        owner_id: i64,
        item_id: &str,
        system_id: &str,
        price_per_unit: i64,
        quantity: i64,
    ) -> Result<OrderRecord, StoreError> {
        if side != "sell" && side != "buy" {
            return Err(StoreError::InvalidOrder(format!(
                "ungültige Seite \"{side}\" (erwartet \"sell\" oder \"buy\")"
            )));
        }
        if price_per_unit < 0 {
            return Err(StoreError::InvalidOrder(format!(
                "Preis muss >= 0 sein, bekam {price_per_unit}"
            )));
        }
        if quantity <= 0 {
            return Err(StoreError::InvalidOrder(format!(
                "Menge muss > 0 sein, bekam {quantity}"
            )));
        }
        let conn = self.conn.lock().expect("Store-Mutex nie vergiftet");
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        conn.execute(
            "INSERT INTO orders
                 (side, owner_id, item_id, system_id, price_per_unit, quantity, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                side,
                owner_id,
                item_id,
                system_id,
                price_per_unit,
                quantity,
                now
            ],
        )?;
        let order_id = conn.last_insert_rowid();
        Ok(OrderRecord {
            order_id,
            side: side.to_string(),
            owner_id,
            item_id: item_id.to_string(),
            system_id: system_id.to_string(),
            price_per_unit,
            quantity,
        })
    }

    /// Offene Orders eines Items in einem System — sell aufsteigend nach
    /// Preis, buy absteigend nach Preis (beste Preise zuerst), innerhalb
    /// einer Seite aufsteigend nach Order-ID (deterministisch).
    pub fn orders_for(
        &self,
        item_id: &str,
        system_id: &str,
    ) -> Result<Vec<OrderRecord>, StoreError> {
        let conn = self.conn.lock().expect("Store-Mutex nie vergiftet");
        let mut stmt = conn.prepare(
            "SELECT order_id, side, owner_id, item_id, system_id, price_per_unit, quantity
             FROM orders
             WHERE item_id = ?1 AND system_id = ?2
             ORDER BY
                 CASE WHEN side = 'sell' THEN 0 ELSE 1 END ASC,
                 CASE WHEN side = 'sell' THEN price_per_unit END ASC,
                 CASE WHEN side = 'buy' THEN price_per_unit END DESC,
                 order_id ASC",
        )?;
        let rows = stmt.query_map(params![item_id, system_id], order_row)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    /// Alle offenen Orders (Admin-/Debug-Zwecke; aufsteigend nach
    /// Order-ID).
    pub fn all_orders(&self) -> Result<Vec<OrderRecord>, StoreError> {
        let conn = self.conn.lock().expect("Store-Mutex nie vergiftet");
        let mut stmt = conn.prepare(
            "SELECT order_id, side, owner_id, item_id, system_id, price_per_unit, quantity
             FROM orders ORDER BY order_id ASC",
        )?;
        let rows = stmt.query_map([], order_row)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }
    /// Führt eine sell-Order aus (vollautomatischer Markt-Kern, v0.5.1):
    /// Der **Eigentümer** der Order (`owner_id == player_id`) verkauft
    /// `quantity` Einheiten eines Items zu `price_per_unit` Credits —
    /// Inventar-Abzug, Order-Löschung und Gutschrift laufen in **einer**
    /// Transaktion (keine Teil-Verkäufe, keine Credits ohne Inventar).
    ///
    /// Ruhige Ablehnung als `Ok(None)` (kein Fehler): Order unbekannt,
    /// Seite ist `buy`, Ausführer nicht der Eigentümer, Spieler unbekannt
    /// oder Inventar unzureichend.
    ///
    /// v0.5.2 (Prompt 5.3): Die Gutschrift ist der **Netto**-Betrag nach
    /// Broker-Gebühr und Umsatzsteuer aus der Ökonomie-Konfiguration
    /// ([`Store::economy`]); die Aufschlüsselung (Brutto/Gebühr/Steuer)
    /// steht im [`OrderExecution`]-Ergebnis.
    pub fn execute_sell_order(
        &self,
        order_id: i64,
        player_id: i64,
    ) -> Result<Option<OrderExecution>, StoreError> {
        let mut conn = self.conn.lock().expect("Store-Mutex nie vergiftet");
        let tx = conn.transaction()?;
        // Order laden (im Transaktions-Scope: Concurrent-Matches können
        // den gelesenen Stand nicht mehr ändern).
        let order = tx
            .query_row(
                "SELECT side, owner_id, item_id, price_per_unit, quantity
                 FROM orders WHERE order_id = ?1",
                params![order_id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, i64>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, i64>(3)?,
                        row.get::<_, i64>(4)?,
                    ))
                },
            )
            .optional()?;
        let Some((side, owner_id, item_id, price, quantity)) = order else {
            return Ok(None); // Unbekannte Order.
        };
        if side != "sell" || owner_id != player_id {
            return Ok(None); // buy-Order oder fremder Ausführer.
        }
        // Inventar prüfen + abbauen (atomar in derselben Transaktion).
        let inventory_json: String = tx
            .query_row(
                "SELECT inventory_json FROM players WHERE player_id = ?1",
                params![player_id],
                |row| row.get(0),
            )
            .optional()?
            .unwrap_or_else(|| "[]".to_string());
        let mut inventory = decode_inventory(&inventory_json)?;
        let Some(slot) = inventory.iter_mut().find(|item| item.item_id == item_id) else {
            return Ok(None); // Kein Inventar dieses Items.
        };
        if slot.quantity < quantity {
            return Ok(None); // Zu wenig Bestand — kein Teil-Verkauf.
        }
        slot.quantity -= quantity;
        inventory.retain(|item| item.quantity > 0);
        tx.execute(
            "UPDATE players SET inventory_json = ?2 WHERE player_id = ?1",
            params![player_id, encode_inventory(&inventory)],
        )?;
        // Order restlos erfüllt: entfernen.
        tx.execute("DELETE FROM orders WHERE order_id = ?1", params![order_id])?;
        // Gutschrift + neuer Stand.
        // v0.5.2 (Prompt 5.3): Netto nach Broker-Gebühr und
        // Umsatzsteuer aus der Ökonomie-Konfiguration:
        //   Brutto       = price * quantity
        //   Broker-Gebühr = round(Brutto * broker_fee_percent / 100)
        //   Umsatzsteuer  = round((Brutto - Gebühr) * sales_tax_percent / 100)
        //   Credits      = Brutto - Gebühr - Steuer (defensive Clamp >= 0)
        let economy = self.economy();
        let gross = price * quantity;
        let broker_fee = ((gross as f64) * economy.broker_fee_percent / 100.0).round() as i64;
        let taxable = gross - broker_fee;
        let sales_tax = ((taxable as f64) * economy.sales_tax_percent / 100.0).round() as i64;
        let credits = (gross - broker_fee - sales_tax).max(0);
        tx.execute(
            "UPDATE players SET credits = credits + ?2 WHERE player_id = ?1",
            params![player_id, credits],
        )?;
        let new_balance: i64 = tx.query_row(
            "SELECT credits FROM players WHERE player_id = ?1",
            params![player_id],
            |row| row.get(0),
        )?;
        tx.commit()?;
        Ok(Some(OrderExecution {
            price_per_unit: price,
            gross,
            broker_fee,
            sales_tax,
            credits,
            new_balance,
        }))
    }
}

// =========================== Zeilen-Helfer ===========================

/// Mappt eine `orders`-Zeile (7 Spalten in SELECT-Reihenfolge) auf
/// [`OrderRecord`].
fn order_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<OrderRecord> {
    Ok(OrderRecord {
        order_id: row.get(0)?,
        side: row.get(1)?,
        owner_id: row.get(2)?,
        item_id: row.get(3)?,
        system_id: row.get(4)?,
        price_per_unit: row.get(5)?,
        quantity: row.get(6)?,
    })
}

/// Codiert das Inventar deterministisch als JSON (BTreeMap: Item-ID →
/// Menge, aufsteigend sortiert).
fn encode_inventory(inventory: &[InventoryItem]) -> String {
    let mut map = BTreeMap::new();
    for item in inventory {
        map.insert(item.item_id.clone(), item.quantity);
    }
    // BTreeMap<String, i64> ist immer serialisierbar; der Fallback ist
    // reine Defensiv-Programmierung.
    serde_json::to_string(&map).unwrap_or_else(|_| "{}".to_string())
}

/// Decodiert [`encode_inventory`]; ein unlesbares JSON wird als leeres
/// Inventar gewertet (manuell beschädigte DB-Zeile — der Server fährt
/// robust weiter statt zu sterben).
fn decode_inventory(json: &str) -> Result<Vec<InventoryItem>, StoreError> {
    let map: BTreeMap<String, i64> = serde_json::from_str(json).unwrap_or_default();
    Ok(map
        .into_iter()
        .map(|(item_id, quantity)| InventoryItem { item_id, quantity })
        .collect())
}

/// Geteilter Store für [`crate::net`] und die Integrationstests:
/// [`Arc<Store>`] (die interne `Mutex<Connection>` macht den Store
/// thread-sicher teilbar).
pub type SharedStore = Arc<Store>;
#[cfg(test)]
mod tests {
    use super::*;

    fn test_store() -> Store {
        Store::open(":memory:").expect("In-Memory-DB muss öffnen")
    }

    fn sample_fitting() -> ShipFitting {
        ShipFitting {
            high: vec![Some("laser_01".to_string()), None],
            mid: vec![Some("shield_ext_01".to_string())],
            low: vec![],
        }
    }

    #[test]
    fn ensure_player_legt_konto_mit_startguthaben_an_und_ist_idempotent() {
        let store = test_store();
        let first = store.ensure_player(7).expect("ensure_player");
        assert_eq!(first.player_id, 7);
        assert_eq!(first.credits, STARTING_CREDITS);
        assert!(first.inventory.is_empty());
        assert_eq!(first.fitting, None);

        // Zweiter Aufruf: Guthaben bleibt, kein Duplikat-Fehler.
        store.adjust_credits(7, 500).expect("adjust");
        let second = store.ensure_player(7).expect("ensure_player 2");
        assert_eq!(second.credits, STARTING_CREDITS + 500);
        assert_eq!(store.all_players().expect("all").len(), 1);
    }

    #[test]
    fn adjust_credits_und_inventory_sind_transaktional_robust() {
        let store = test_store();
        store.ensure_player(1).expect("ensure");

        // Credits: zu, dann ab — negatives Guthaben wird abgelehnt
        // (alter Stand zurückgegeben).
        assert_eq!(store.adjust_credits(1, 250).expect("add"), 1250);
        assert_eq!(store.adjust_credits(1, -1500).expect("sub"), 1250);
        assert_eq!(store.adjust_credits(1, 100).expect("add2"), 1350);

        // Inventar: hinzufügen, verringern, Unterlauf ablehnen.
        assert_eq!(store.adjust_inventory(1, "ore", 10).expect("inv+"), 10);
        assert_eq!(store.adjust_inventory(1, "ore", -4).expect("inv-"), 6);
        assert_eq!(store.adjust_inventory(1, "ore", -100).expect("inv--"), 6);
        let player = store.player(1).expect("player");
        assert_eq!(player.inventory.len(), 1);
        assert_eq!(player.inventory[0].item_id, "ore");
        assert_eq!(player.inventory[0].quantity, 6);
        // Delta 0 auf nicht vorhandenem Item legt keinen Eintrag an.
        assert_eq!(store.adjust_inventory(1, "nobody", 0).expect("inv0"), 0);
        assert_eq!(store.player(1).expect("player2").inventory.len(), 1);
    }

    #[test]
    fn fitting_ist_roundtrip_ueber_json() {
        let store = test_store();
        store.ensure_player(2).expect("ensure");
        let fitting = sample_fitting();
        store.set_fitting(2, &fitting).expect("set_fitting");
        let player = store.player(2).expect("player");
        assert_eq!(player.fitting, Some(fitting));
    }
    #[test]
    fn orders_werden_eingelegt_und_gelesen() {
        let store = test_store();
        store
            .create_order("sell", 5, "ore", "sol_alpha", 10, 100)
            .expect("create sell");
        store
            .create_order("buy", 6, "ore", "sol_alpha", 12, 50)
            .expect("create buy");

        let orders = store.orders_for("ore", "sol_alpha").expect("orders");
        assert_eq!(orders.len(), 2);
        assert_eq!(orders[0].side, "sell");
        assert_eq!(orders[0].owner_id, 5);
        assert_eq!(orders[1].side, "buy");

        // Andere Items/Systeme: leer.
        assert!(store
            .orders_for("laser_01", "sol_alpha")
            .expect("leer")
            .is_empty());
        assert!(store
            .orders_for("ore", "tau_ceti")
            .expect("leer2")
            .is_empty());

        // Ungültige Eingaben werden abgelehnt.
        assert!(matches!(
            store.create_order("hold", 5, "ore", "sol_alpha", 1, 1),
            Err(StoreError::InvalidOrder(_))
        ));
        assert!(matches!(
            store.create_order("sell", 5, "ore", "sol_alpha", -1, 1),
            Err(StoreError::InvalidOrder(_))
        ));
        assert!(matches!(
            store.create_order("sell", 5, "ore", "sol_alpha", 1, 0),
            Err(StoreError::InvalidOrder(_))
        ));
    }

    #[test]
    fn execute_sell_order_verbucht_inventar_und_credits_atomar() {
        let store = test_store();
        store.ensure_player(3).expect("ensure");
        store.ensure_player(4).expect("ensure4");
        store.adjust_inventory(3, "ore", 100).expect("inv");
        let order = store
            .create_order("sell", 3, "ore", "sol_alpha", 10, 40)
            .expect("create");

        let execution = store
            .execute_sell_order(order.order_id, 3)
            .expect("execute")
            .expect("Execution");
        assert_eq!(execution.price_per_unit, 10);
        assert_eq!(execution.credits, 400);
        assert_eq!(execution.new_balance, STARTING_CREDITS + 400);

        let player = store.player(3).expect("player");
        assert_eq!(player.credits, STARTING_CREDITS + 400);
        assert_eq!(player.inventory[0].quantity, 60);
        // Order ist weg (vollständig erfüllt).
        assert!(store.all_orders().expect("all orders").is_empty());

        // Erneuter Verkauf derselben Order: None (Order existiert nicht).
        assert!(store
            .execute_sell_order(order.order_id, 3)
            .expect("exec2")
            .is_none());

        // Fremder Ausführer: None (Eigentümerschaft-Prüfung).
        let order2 = store
            .create_order("sell", 3, "ore", "sol_alpha", 10, 5)
            .expect("create2");
        assert!(store
            .execute_sell_order(order2.order_id, 4)
            .expect("exec fremd")
            .is_none());
        // Eigentümer führt: Erfolg.
        assert!(store
            .execute_sell_order(order2.order_id, 3)
            .expect("exec3")
            .is_some());
        assert_eq!(store.player(3).expect("player3").inventory[0].quantity, 55);

        // Zu wenig Inventar: ruhiges None, kein Teil-Verkauf.
        let order3 = store
            .create_order("sell", 3, "ore", "sol_alpha", 10, 1_000)
            .expect("create3");
        assert!(store
            .execute_sell_order(order3.order_id, 3)
            .expect("exec4")
            .is_none());
        assert_eq!(store.player(3).expect("player4").inventory[0].quantity, 55);

        // buy-Orders werden nicht über execute_sell_order ausgeführt.
        let buy = store
            .create_order("buy", 4, "ore", "sol_alpha", 10, 5)
            .expect("create buy");
        assert!(store
            .execute_sell_order(buy.order_id, 4)
            .expect("exec5")
            .is_none());
    }

    #[test]
    fn unbekannte_spieler_liefern_einen_sql_fehler() {
        let store = test_store();
        assert!(matches!(
            store.player(99),
            Err(StoreError::Sql(rusqlite::Error::QueryReturnedNoRows))
        ));
        assert!(store.adjust_credits(99, 10).is_err());
        assert!(store.adjust_inventory(99, "ore", 10).is_err());
        assert!(store.set_fitting(99, &sample_fitting()).is_err());
        // Unbekannte Order in execute_sell_order: ruhiges None.
        assert!(store
            .execute_sell_order(1234, 99)
            .expect("exec unbekannt")
            .is_none());
    }

    /// v0.5.2 (Prompt 5.3): Store mit expliziter Ökonomie-Konfiguration
    /// (parallel zu [`test_store`] — deren neutrale Default-Ökonomie
    /// bleibt für die Bestands-Tests maßgeblich).
    fn test_store_with_economy(economy: EconomyConfig) -> Store {
        Store::open_with_economy(":memory:", economy).expect("In-Memory-DB muss öffnen")
    }

    /// v0.5.2 (Prompt 5.3): Ökonomie-Werte wie `assets_data/economy.ron`
    /// (1,5 % Broker-Gebühr, 2,0 % Umsatzsteuer, 10 000 Startguthaben).
    fn economy_ron_werte() -> EconomyConfig {
        EconomyConfig {
            broker_fee_percent: 1.5,
            sales_tax_percent: 2.0,
            starting_credits: 10_000,
        }
    }

    /// v0.5.2 (Prompt 5.3): Die Ökonomie-Konfiguration wird beim Öffnen
    /// (`open_with_economy`) und beim Laufzeit-Wechsel (`set_economy`,
    /// Admin-API) mit demselben Wertebereich validiert; ungültige Werte
    /// lassen die aktuelle Konfiguration unverändert.
    #[test]
    fn oekonomie_wird_beim_oeffnen_und_wechseln_validiert() {
        // Ungültige Konfiguration: open_with_economy lehnt fail-fast ab.
        for invalid in [
            EconomyConfig {
                broker_fee_percent: 100.5,
                ..EconomyConfig::default()
            },
            EconomyConfig {
                broker_fee_percent: -1.0,
                ..EconomyConfig::default()
            },
            EconomyConfig {
                sales_tax_percent: 101.0,
                ..EconomyConfig::default()
            },
            EconomyConfig {
                starting_credits: -5,
                ..EconomyConfig::default()
            },
            EconomyConfig {
                broker_fee_percent: f64::NAN,
                ..EconomyConfig::default()
            },
        ] {
            assert!(matches!(
                Store::open_with_economy(":memory:", invalid),
                Err(StoreError::InvalidEconomy(_))
            ));
        }

        // Gültige Konfiguration: economy() liefert sie zurück und
        // bestimmt das Startguthaben neuer Konten.
        let store = test_store_with_economy(economy_ron_werte());
        assert_eq!(store.economy(), economy_ron_werte());
        assert_eq!(store.ensure_player(1).expect("ensure").credits, 10_000);

        // set_economy: gültiger Wechsel wirkt sofort ...
        let neu = EconomyConfig {
            broker_fee_percent: 10.0,
            ..EconomyConfig::default()
        };
        store.set_economy(neu).expect("set_economy");
        assert_eq!(store.economy(), neu);
        // ... ungültige Werte werden abgelehnt (InvalidEconomy) und
        // lassen die aktuelle Konfiguration unverändert.
        assert!(matches!(
            store.set_economy(EconomyConfig {
                sales_tax_percent: 150.0,
                ..EconomyConfig::default()
            }),
            Err(StoreError::InvalidEconomy(_))
        ));
        assert_eq!(store.economy(), neu);

        // Neutraler Default (Store::open): 0 % Gebühren, STARTING_CREDITS.
        let neutral = test_store();
        assert_eq!(neutral.economy(), EconomyConfig::new_default());
        assert_eq!(
            STARTING_CREDITS,
            EconomyConfig::new_default().starting_credits
        );
        assert_eq!(
            neutral.ensure_player(2).expect("ensure2").credits,
            STARTING_CREDITS
        );
    }

    /// v0.5.2 (Prompt 5.3): Die Gutschrift einer sell-Order ist der
    /// **Netto**-Betrag nach Broker-Gebühr und Umsatzsteuer aus der
    /// Ökonomie-Konfiguration ([`Store::economy`]); die Aufschlüsselung
    /// steht im [`OrderExecution`]-Ergebnis.
    #[test]
    fn execute_sell_order_verbucht_netto_nach_gebuehr_und_steuer() {
        let store = test_store_with_economy(economy_ron_werte());
        store.ensure_player(3).expect("ensure");
        store.adjust_inventory(3, "ore", 1_000).expect("inv");

        // 40 × 10 = 400 brutto:
        //   Gebühr = round(400 × 1,5 / 100) = 6
        //   Steuer = round((400 − 6) × 2,0 / 100) = round(7,88) = 8
        //   Credits = 400 − 6 − 8 = 386
        let order = store
            .create_order("sell", 3, "ore", "sol_alpha", 10, 40)
            .expect("create");
        let execution = store
            .execute_sell_order(order.order_id, 3)
            .expect("exec")
            .expect("Execution");
        assert_eq!(execution.gross, 400);
        assert_eq!(execution.broker_fee, 6);
        assert_eq!(execution.sales_tax, 8);
        assert_eq!(execution.credits, 386);
        assert_eq!(execution.new_balance, 10_000 + 386);

        // Runden zur nächsten ganzzahligen Größe (.5 removes away from
        // zero): 100 brutto × 1,5 % = 1,5 → 2; Steuer auf 98 = 1,96 → 2.
        let order2 = store
            .create_order("sell", 3, "ore", "sol_alpha", 10, 10)
            .expect("create2");
        let execution2 = store
            .execute_sell_order(order2.order_id, 3)
            .expect("exec2")
            .expect("Execution2");
        assert_eq!(execution2.gross, 100);
        assert_eq!(execution2.broker_fee, 2);
        assert_eq!(execution2.sales_tax, 2);
        assert_eq!(execution2.credits, 96);
        assert_eq!(execution2.new_balance, 10_000 + 386 + 96);

        // Neutrale Ökonomie (0 % / 0 %): brutto == credits.
        let neutral = test_store();
        neutral.ensure_player(4).expect("ensure4");
        neutral.adjust_inventory(4, "ore", 10).expect("inv4");
        let order3 = neutral
            .create_order("sell", 4, "ore", "sol_alpha", 7, 5)
            .expect("create3");
        let execution3 = neutral
            .execute_sell_order(order3.order_id, 4)
            .expect("exec3")
            .expect("Execution3");
        assert_eq!(execution3.gross, 35);
        assert_eq!(execution3.broker_fee, 0);
        assert_eq!(execution3.sales_tax, 0);
        assert_eq!(execution3.credits, 35);
        assert_eq!(execution3.new_balance, STARTING_CREDITS + 35);
    }

    /// v0.5.2 (Prompt 5.3): Hangar-Inventar ist pro
    /// `(player_id, station_zone_id, item_id)` eindeutig: Unterlauf und
    /// negative Beträge werden ruhig abgelehnt, ein Vollabzug (Menge 0)
    /// löscht die Zeile, Reads sind deterministisch sortiert.
    #[test]
    fn hangar_inventar_ist_pro_spieler_und_station_eindeutig_und_sortiert() {
        let store = test_store();
        store.ensure_player(1).expect("ensure1");
        store.ensure_player(2).expect("ensure2");

        // Hinzufügen + Verringern (Rückgabe des neuen Bestands).
        assert_eq!(
            store
                .adjust_hangar_inventory(1, "sol_alpha_station", "ore", 200)
                .expect("hinzu"),
            200
        );
        assert_eq!(
            store
                .adjust_hangar_inventory(1, "sol_alpha_station", "ore", -50)
                .expect("weg"),
            150
        );

        // Unterlauf und negatives Delta auf ein unbekanntes Item: ruhige
        // Ablehnung (alter Stand zurück), kein Fehler, keine Zeile.
        assert_eq!(
            store
                .adjust_hangar_inventory(1, "sol_alpha_station", "ore", -1_000)
                .expect("unterlauf"),
            150
        );
        assert_eq!(
            store
                .adjust_hangar_inventory(1, "sol_alpha_station", "nobody", -5)
                .expect("negativ"),
            0
        );
        let items = store
            .hangar_inventory(1, "sol_alpha_station")
            .expect("liste");
        assert_eq!(
            items.len(),
            1,
            "abgelehntes Delta darf keinen Eintrag anlegen"
        );
        assert_eq!(items[0].item_id, "ore");
        assert_eq!(items[0].quantity, 150);

        // Stations-Isolation: dieselbe Item-ID an zwei Stationen ist zwei
        // unabhängige Bestände; ein Vollabzug an Station A berührt B nicht.
        assert_eq!(
            store
                .adjust_hangar_inventory(1, "alpha_station", "laser_01", 10)
                .expect("l1"),
            10
        );
        assert_eq!(
            store
                .adjust_hangar_inventory(1, "beta_station", "laser_01", 5)
                .expect("l2"),
            5
        );
        assert_eq!(
            store
                .adjust_hangar_inventory(1, "alpha_station", "laser_01", -10)
                .expect("l3"),
            0
        );
        let andere_station = store.hangar_inventory(1, "beta_station").expect("l4");
        assert_eq!(andere_station.len(), 1);
        assert_eq!(andere_station[0].quantity, 5);

        // Spieler-Isolation: Konto 2 startet mit leerem Hangar.
        assert!(store
            .hangar_inventory(2, "alpha_station")
            .expect("leer")
            .is_empty());

        // hangar_inventory ist nach Item-ID sortiert.
        store
            .adjust_hangar_inventory(1, "alpha_station", "zeta", 3)
            .expect("z");
        store
            .adjust_hangar_inventory(1, "alpha_station", "alpha", 7)
            .expect("a");
        let sortiert = store.hangar_inventory(1, "alpha_station").expect("sort");
        assert_eq!(
            sortiert
                .iter()
                .map(|item| item.item_id.as_str())
                .collect::<Vec<_>>(),
            vec!["alpha", "zeta"]
        );

        // all_hangar_inventory: deterministisch nach Spieler, Station, Item.
        store
            .adjust_hangar_inventory(2, "beta_station", "zeta", 1)
            .expect("z2");
        store
            .adjust_hangar_inventory(1, "beta_station", "mid", 2)
            .expect("m");
        let records = store.all_hangar_inventory().expect("all");
        let schluessel: Vec<(i64, &str, &str)> = records
            .iter()
            .map(|record| {
                (
                    record.player_id,
                    record.station_zone_id.as_str(),
                    record.item_id.as_str(),
                )
            })
            .collect();
        assert_eq!(
            schluessel,
            vec![
                (1, "alpha_station", "alpha"),
                (1, "alpha_station", "zeta"),
                (1, "beta_station", "laser_01"),
                (1, "beta_station", "mid"),
                (1, "sol_alpha_station", "ore"),
                (2, "beta_station", "zeta"),
            ]
        );
    }
}
