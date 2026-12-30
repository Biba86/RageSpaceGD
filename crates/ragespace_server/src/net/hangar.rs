//! Hangar-Transfer-Buchung: `item_unit_mass_kg` (Platzhalter-
//! Masse-Tabelle) und `handle_hangar_transfer` (serverautoritärer
//! Item-Transfer zwischen Laderaum und Stations-Hangar).
//!
//! Rein mechanisch ausgegliedert aus `net.rs` (Prompt v0.1.6.57 —
//! Muster analog `combat/`): kein Verhaltenswechsel, 1:1.

use tracing::{debug, error};

use ragespace_shared::{ServerMessage, ZoneKind};

use super::dispatch::MessageContext;
/// v0.5.2 (Prompt 5.3): Masse pro Einheit eines Cargo-Items (kg) für
/// die Frachtraum-Prüfung bei Hangar-Transfers.
//
/// Bewusst kleine Platzhalter-Tabelle, bis ein Item-Katalog mit Massen
/// existiert (Prompt 5.4): unbekannte Item-IDs zählen 0 kg — der
/// Transfer bleibt dann rein mengenbasiert möglich (kein
/// Frachtraum-Verbrauch), statt ihn hart abzulehnen.
fn item_unit_mass_kg(item_id: &str) -> f32 {
    match item_id {
        "ore" => 50.0,
        _ => 0.0,
    }
}

/// v0.5.2 (Prompt 5.3): Bucht einen Hangar-Transfer zwischen dem
/// Laderaum des Schiffes (`players.inventory`) und dem Hangar der
/// Raumstation (`hangar_inventory`) — serverautoritär.
//
/// Prüfreihenfolge (jede Ablehnung liefert `HangarResult { ok: false }`
/// und verändert **keine** Persistenz):
//
/// 1. Menge > 0.
/// 2. Das Schiff muss in einer Zone sein, die im Katalog als
///    [`ZoneKind::Station`] (andockbar) geführt wird.
/// 3. Quellen-Bestand: reicht die Quelle nicht aus, wird abgelehnt.
/// 4. Frachtraum (nur `to_hangar == false`, Hangar -> Laderaum): die
///    Masse des gesamten Laderaums (bestehender Bestand + neu zu
///    buchende Menge, je [`item_unit_mass_kg`]) darf die Kapazität der
///    effektiven Schiffsvorlage ([`ShipTemplate::cargo_capacity_kg`])
///    nicht überschreiten.
///
/// Hinweis (bewusste LIMITIERUNG v0.5.2): Die zwei Buchungen laufen in
/// zwei getrennten Transaktionen — scheitert die Ziel-Buchung an einem
/// SQL-Fehler, ist die Quellen-Buchung nicht automatisch rückgängig
/// (Extremfall; die Item-Katalog-Integration in Prompt 5.4 kann eine
/// gemeinsame Transaktion einführen).
pub(super) fn handle_hangar_transfer(
    ctx: &MessageContext<'_>,
    client_id: u64,
    item_id: &str,
    quantity: i64,
    to_hangar: bool,
) -> ServerMessage {
    let deny = |message: String| ServerMessage::HangarResult {
        ok: false,
        error: Some(message),
    };

    // (1) Menge.
    if quantity <= 0 {
        return deny("Menge muss größer als 0 sein".to_string());
    }

    // (2) Zone des Schiffes + Stations-Pflicht (andockbar).
    let zone = match ctx.combat.ship_zone(client_id) {
        Some(zone) => zone.clone(),
        None => {
            return deny(
                "Kein Schiff in einer Zone — Hangar-Transfers nur andockbar möglich".to_string(),
            );
        }
    };
    let Some(zone_template) = ctx.catalog.zone(&zone.zone_id) else {
        return deny(format!("Zone '{}' ist nicht im Katalog", zone.zone_id));
    };
    if zone_template.kind != ZoneKind::Station {
        return deny(format!(
            "Zone '{}' ist keine Raumstation — Hangar-Transfers nur andockbar möglich",
            zone.zone_id
        ));
    }

    let player_id = client_id as i64;
    let station_zone_id = zone.zone_id.clone();

    // (3) Quellen-Bestand: Laderaum (zu Hangar) bzw. Hangar (in den
    // Laderaum).
    let source_before = if to_hangar {
        match ctx.world_store.player(player_id) {
            Ok(record) => record
                .inventory
                .iter()
                .find(|item| item.item_id == item_id)
                .map_or(0, |item| item.quantity),
            Err(err) => {
                error!(client_id, %err, "Spielerkonto für Hangar-Transfer nicht lesbar");
                return deny("Interner Persistenzfehler beim Lesen des Laderaums".to_string());
            }
        }
    } else {
        match ctx
            .world_store
            .hangar_inventory(player_id, &station_zone_id)
        {
            Ok(items) => items
                .iter()
                .find(|item| item.item_id == item_id)
                .map_or(0, |item| item.quantity),
            Err(err) => {
                error!(client_id, %err, "Hangar-Bestand nicht lesbar");
                return deny("Interner Persistenzfehler beim Lesen des Hangars".to_string());
            }
        }
    };
    if source_before < quantity {
        return deny(format!(
            "Zu wenig '{item_id}' an der Quelle (Bestand: {source_before})"
        ));
    }

    // (4) Frachtraum-Prüfung nur beim Transfer IN den Laderaum.
    if !to_hangar {
        let capacity = ctx
            .ship_templates
            .get(&client_id)
            .map_or(ctx.base_ship.cargo_capacity_kg, |template| {
                template.cargo_capacity_kg
            });
        let cargo_mass: f32 = match ctx.world_store.player(player_id) {
            Ok(record) => record
                .inventory
                .iter()
                .map(|item| item.quantity as f32 * item_unit_mass_kg(&item.item_id))
                .sum(),
            Err(err) => {
                error!(client_id, %err, "Laderaum-Bestand für Frachtraum-Prüfung nicht lesbar");
                return deny("Interner Persistenzfehler beim Lesen des Laderaums".to_string());
            }
        };
        let incoming_mass = quantity as f32 * item_unit_mass_kg(item_id);
        if cargo_mass + incoming_mass > capacity {
            return deny(format!(
                "Frachtraum-Überlast: {cargo_mass:.1} kg belegt + {incoming_mass:.1} kg neu \
                 > Kapazität {capacity:.1} kg"
            ));
        }
    }

    // Buchungen: Quelle minus, Ziel plus (die Quellen-Buchung kann
    // nach der Bestandsprüfung nicht scheitern).
    let source_after = if to_hangar {
        ctx.world_store
            .adjust_inventory(player_id, item_id, -quantity)
    } else {
        ctx.world_store
            .adjust_hangar_inventory(player_id, &station_zone_id, item_id, -quantity)
    };
    let source_after = match source_after {
        Ok(value) => value,
        Err(err) => {
            error!(client_id, %err, "Hangar-Transfer: Quellen-Buchung fehlgeschlagen");
            return deny("Interner Persistenzfehler bei der Quellen-Buchung".to_string());
        }
    };
    let target_after = if to_hangar {
        ctx.world_store
            .adjust_hangar_inventory(player_id, &station_zone_id, item_id, quantity)
    } else {
        ctx.world_store
            .adjust_inventory(player_id, item_id, quantity)
    };
    let target_after = match target_after {
        Ok(value) => value,
        Err(err) => {
            error!(client_id, %err, "Hangar-Transfer: Ziel-Buchung fehlgeschlagen");
            return deny("Interner Persistenzfehler bei der Ziel-Buchung".to_string());
        }
    };

    debug!(
        client_id,
        item_id, quantity, to_hangar, source_after, target_after, "Hangar-Transfer abgeschlossen"
    );
    ServerMessage::HangarResult {
        ok: true,
        error: None,
    }
}
