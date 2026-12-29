//! `DG-139`: a piece of gear nobody wants any more, sold to the Broker or broken down at the
//! Forge. Worn and broken pieces fetch less; what they are made of is as good as ever.

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use meld_balance::Balance;
use meld_db::GearRow;
use meld_proto::http::{GearParts, GearView};
use meld_proto::materials::{materials_of_class, MaterialClass};
use uuid::Uuid;

use crate::{authenticate, gear_view, skill_level, ApiReject, ApiState};

fn worth(b: &Balance, g: &GearRow) -> Option<f64> {
    if meld_proto::equipment::is_starting_kit(&g.name, &g.class_key, g.tier) {
        return None;
    }
    let stats = g.atk_bonus + g.def_bonus + g.spd_bonus;
    Some(b.gear_sale.worth(stats, meld_proto::affixes::from_json(&g.affixes).len()))
}

fn price(b: &Balance, g: &GearRow, mercantile_level: i32) -> i64 {
    let left = f64::from(g.max_durability) / f64::from(g.base_max_durability.max(1));
    worth(b, g).map_or(0, |w| b.gear_sale.price(w, left, &b.material, mercantile_level))
}

/// The best refined stock the piece holds enough of, and never more of it than the piece is worth.
fn parts(b: &Balance, g: &GearRow) -> Option<GearParts> {
    let worth = worth(b, g)?;
    let count = |tier: i32| (worth / b.material.sale_price(tier, MaterialClass::Refined.wire(), 1) as f64) as i32;
    let refined = materials_of_class(MaterialClass::Refined);
    let best = |least: i32| refined.iter().filter(|m| count(m.tier) >= least).max_by_key(|m| m.tier);
    let m = best(2).or_else(|| best(1))?;
    Some(GearParts { item_kind: m.key.to_string(), quantity: count(m.tier).min(b.gear_sale.parts_max) })
}

pub(crate) fn quoted(st: &ApiState, g: GearRow, mercantile_level: i32) -> GearView {
    let (sale_chits, parts) = (price(&st.balance, &g, mercantile_level), parts(&st.balance, &g));
    GearView { sale_chits, parts, ..gear_view(st, g) }
}

async fn unworn(st: &ApiState, player_id: Uuid, gear_id: &str) -> Result<GearRow, ApiReject> {
    let missing = || ApiReject::new(StatusCode::NOT_FOUND, "not_found", "Gear not owned by caller.");
    let gid = Uuid::parse_str(gear_id).map_err(|_| missing())?;
    let row = st.db.get_gear_by_id(player_id, gid).await.map_err(ApiReject::internal)?.ok_or_else(missing)?;
    if row.equipped_hero_slot.is_some() {
        return Err(conflict("Somebody is wearing that. Take it off first."));
    }
    Ok(row)
}

fn conflict(why: &str) -> ApiReject {
    ApiReject::new(StatusCode::CONFLICT, "conflict", why)
}

const CHANGED: &str = "That piece has changed since. Look at it again.";

/// `POST /v1/vault/gear/:gear_id/sell`: the piece out, chits in, Mercantile XP earned.
pub(crate) async fn sell(
    State(st): State<ApiState>,
    headers: HeaderMap,
    Path(gear_id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiReject> {
    let player_id = authenticate(&st, &headers)?;
    let row = unworn(&st, player_id, &gear_id).await?;
    let chits = price(&st.balance, &row, skill_level(&st, player_id, "mercantile").await?);
    let xp = if chits > 0 { st.balance.meld.mercantile_xp_per_sale } else { 0 };
    if !st.db.part_with_gear(player_id, &row, chits, None, ("mercantile", xp)).await.map_err(ApiReject::internal)? {
        return Err(conflict(CHANGED));
    }
    Ok(Json(serde_json::json!({ "sold": row.name, "gear_id": gear_id, "earned_chits": chits })))
}

/// `POST /v1/vault/gear/:gear_id/break-down`: the piece out, refined stock in, Forging XP earned.
pub(crate) async fn break_down(
    State(st): State<ApiState>,
    headers: HeaderMap,
    Path(gear_id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiReject> {
    let player_id = authenticate(&st, &headers)?;
    let row = unworn(&st, player_id, &gear_id).await?;
    let Some(p) = parts(&st.balance, &row) else {
        return Err(conflict("There is nothing in that worth keeping."));
    };
    let skill = ("forging", st.balance.gear_sale.parts_forging_xp);
    let made = Some((p.item_kind.as_str(), p.quantity));
    if !st.db.part_with_gear(player_id, &row, 0, made, skill).await.map_err(ApiReject::internal)? {
        return Err(conflict(CHANGED));
    }
    Ok(Json(serde_json::json!({ "broke_down": row.name, "gear_id": gear_id, "parts": p })))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(d: &meld_world::GearDrop, left: i32) -> GearRow {
        let g = crate::crafted_row(d);
        GearRow {
            gear_id: g.gear_id,
            name: g.name,
            slot: g.slot,
            class_key: g.class_key,
            insurance: "blue".into(),
            tier: g.tier,
            atk_bonus: g.atk_bonus,
            def_bonus: g.def_bonus,
            spd_bonus: g.spd_bonus,
            base_max_durability: g.base_max_durability,
            max_durability: g.base_max_durability * left / 100,
            equipped_hero_slot: None,
            damage_modifiers: g.damage_modifiers,
            family: g.family,
            armor_weight: g.armor_weight,
            affixes: g.affixes,
            unique_key: g.unique_key,
            set_key: g.set_key,
        }
    }

    fn found(b: &Balance, tier: i32, rarity: &'static str) -> meld_world::GearDrop {
        meld_world::rolled_gear(b, tier, rarity, 0.0, "main_hand", "explorer", "forest", 7)
    }

    #[test]
    fn a_broken_piece_sells_for_less_and_breaks_down_into_just_as_much() {
        let b = Balance::load_default().unwrap();
        for tier in [0, 3, 12, 32] {
            for rarity in ["common", "rare", "epic", "legendary"] {
                let d = found(&b, tier, rarity);
                let [whole, worn, broken] = [100, 50, 0].map(|left| row(&d, left));
                let [w, m, z] = [&whole, &worn, &broken].map(|g| price(&b, g, 1));
                assert!(w > m && m > z && z > 0, "tier {tier} {rarity}: {w} {m} {z}");
                let p = parts(&b, &whole).unwrap_or_else(|| panic!("tier {tier} {rarity} leaves nothing"));
                assert_eq!(Some(&p), parts(&b, &broken).as_ref());
                println!("tier {tier:2} {rarity:9} {w:4}c, half worn {m:4}c, broken {z:4}c, {} {}", p.quantity, p.item_kind);
            }
        }
    }

    #[test]
    fn better_pieces_fetch_more() {
        let b = Balance::load_default().unwrap();
        let fetch = |tier, rarity| price(&b, &row(&found(&b, tier, rarity), 100), 1);
        assert!(fetch(0, "common") < fetch(0, "rare") && fetch(0, "rare") < fetch(12, "rare"));
        assert!(fetch(12, "rare") < fetch(12, "legendary"));
    }

    #[test]
    fn nobody_gets_rich_buying_a_piece_to_sell_or_strip() {
        let b = Balance::load_default().unwrap();
        for slot in meld_proto::equipment::SLOT_CATEGORIES {
            let Some(cost) = b.requisition.price(slot) else { continue };
            let g = row(&meld_world::shop_gear(&b, slot, "explorer"), 100);
            assert!(price(&b, &g, 100) * 2 < cost, "{slot} sells for {} of {cost}", price(&b, &g, 100));
            let p = parts(&b, &g).unwrap();
            let tier = meld_proto::materials::material(&p.item_kind).unwrap().tier;
            assert!(i64::from(p.quantity) * b.material.sale_price(tier, "refined", 100) * 2 < cost, "{slot}: {p:?}");
        }
    }

    #[test]
    fn stripping_a_piece_never_gives_back_what_forging_it_took() {
        let b = Balance::load_default().unwrap();
        assert!(b.gear_sale.parts_max < b.forge.gear_material_cost);
    }

    #[test]
    fn the_starting_kit_is_worth_nothing() {
        let b = Balance::load_default().unwrap();
        let mut g = row(&meld_world::shop_gear(&b, "main_hand", "explorer"), 100);
        assert!(price(&b, &g, 1) > 0);
        (g.name, g.class_key) = ("Novice Blade".into(), String::new());
        assert_eq!((price(&b, &g, 100), parts(&b, &g)), (0, None));
    }
}
