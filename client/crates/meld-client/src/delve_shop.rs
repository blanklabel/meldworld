//! DG-33: a delve shop's counter. The vendor on a shop floor rents an inn (DG-36) and sells
//! the Apothecary's goods for the chits the party carries this dive, dearer the deeper the
//! shop stands. [E] at the vendor opens it; a number key or a tap picks one up, Enter or the
//! button buys it; walking away or Esc closes it.

use super::*;

use bevy::ui::Pressed;
use crate::city::{CounterCloseButton, CounterCommitButton, CounterPick, CounterRow, CounterRowButton, CounterView};
use meld_proto::realtime::run::{ShopStock, INN_REST};

/// Who stands at the inn, and whose face is on its counter.
pub(crate) const KEEPER: &str = "npc_innkeeper";

#[derive(Component)]
pub(crate) struct DelveShopRoot;

const ROW_KEYS: [KeyCode; 9] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
    KeyCode::Digit7,
    KeyCode::Digit8,
    KeyCode::Digit9,
];

pub(crate) fn delve_counter(stock: &ShopStock) -> CounterView {
    CounterView {
        title: "The Inn".into(),
        keeper: KEEPER,
        purse: Some(stock.chits),
        rows: stock
            .rows
            .iter()
            .enumerate()
            .map(|(i, r)| {
                if let Some(g) = r.gear.as_deref() {
                    return for_sale(i, g, r.price, stock.chits, stock.rows[..i].iter().all(|r| r.gear.is_none()));
                }
                let about = match meld_proto::consumables::consumable(&r.item_kind) {
                    Some(c) => c.description.to_string(),
                    None if r.item_kind == INN_REST => "Every hero back to full, the fallen raised.".into(),
                    None => String::new(),
                };
                let row = CounterRow::new((i + 1).to_string(), crate::icons::display_name(&r.item_kind))
                    .tile()
                    .item(r.item_kind.clone())
                    .cursor(i == 0)
                    .saying(vec![about])
                    .priced(r.price, 1)
                    .committed_by(if r.item_kind == INN_REST { "Rest" } else { "Buy" });
                within_reach(row, r.price, stock.chits)
            })
            .collect(),
        ..default()
    }
}

fn within_reach(row: CounterRow, price: i64, chits: i64) -> CounterRow {
    if price > chits { row.dim(format!("{} chits short", price - chits)) } else { row }
}

/// A piece of gear on the shelf (DG-109).
fn for_sale(i: usize, g: &meld_proto::common::LootGear, price: i64, chits: i64, first: bool) -> CounterRow {
    let piece = meld_client::net::loot_line(g);
    let (name, picture) = crate::icons::piece(&piece, None);
    let stat = match g.slot.as_str() {
        "main_hand" => "attack",
        "accessory" => "speed",
        _ => "defense",
    };
    let mut lines = vec![format!("+{} {stat}", crate::overlays::gear_slot_stat(&piece))];
    lines.extend(g.affixes.iter().map(|a| a.describe()));
    lines.push(format!("For the {}.", crate::class_display(&g.class_key)));
    let row = CounterRow::new((i + 1).to_string(), name)
        .tile()
        .item(picture)
        .under(first.then(|| ("Gear".to_string(), None)))
        .saying(lines)
        .priced(price, 1)
        .committed_by("Buy");
    within_reach(row, price, chits)
}

fn buy(net: &NetRes, stock: &ShopStock, i: usize) {
    let Some(row) = stock.rows.get(i) else { return };
    net.0.send(ClientCmd::Shop {
        entity_id: stock.entity_id.clone(),
        item_kind: Some(row.item_kind.clone()),
        quantity: 1,
    });
}

/// `MELD_SHOP` in a delve: ask the vendor in reach once, so a capture lands on the counter.
pub(crate) fn open_for_capture(
    net: NonSend<NetRes>,
    world: Res<Overworld>,
    session: Res<Session>,
    mut asked: Local<bool>,
) {
    if *asked || !shop_preview_flag() {
        return;
    }
    if let Some(crate::overworld::Interact::Shop { entity_id }) = crate::overworld::interact_target(&world, &session) {
        net.0.send(ClientCmd::Shop { entity_id, item_kind: None, quantity: 1 });
        *asked = true;
    }
}

/// Keys and taps for the open counter, and closing it once the vendor is out of reach.
pub(crate) fn delve_shop_input(
    keys: Res<ButtonInput<KeyCode>>,
    net: NonSend<NetRes>,
    world: Res<Overworld>,
    session: Res<Session>,
    mut dungeon: ResMut<world_render::DungeonSceneRes>,
    mut pick: ResMut<CounterPick>,
    overlay: Res<crate::Overlay>,
    taps: Query<
        (Option<&CounterRowButton>, Has<CounterCommitButton>, Has<CounterCloseButton>),
        Added<Pressed>,
    >,
    rows: Query<(&CounterRowButton, &UiGlobalTransform)>,
) {
    let Some(stock) = dungeon.shop.clone() else { return };
    let in_reach = match (world.entities.get(&session.player_id), world.entities.get(&stock.entity_id)) {
        (Some(me), Some(v)) => ((v.x - me.x).powi(2) + (v.y - me.y).powi(2)).sqrt() <= 4.0,
        _ => false,
    };
    // The party menu covers the counter and takes the same keys.
    if !in_reach || !dungeon.active || overlay.kind.is_some() || keys.just_pressed(KeyCode::Escape) {
        dungeon.shop = None;
        pick.clear();
        return;
    }
    for (i, k) in ROW_KEYS.iter().enumerate() {
        if keys.just_pressed(*k) {
            pick.pick(i);
        }
    }
    if let Some(by) = crate::city::arrow(&keys) {
        let at: Vec<(usize, Vec2)> = rows.iter().map(|(b, t)| (b.0, t.translation)).collect();
        let from = pick.row.unwrap_or(0);
        pick.pick(crate::city::step_row(&at, from, by));
    }
    let mut spend = keys.just_pressed(KeyCode::Enter);
    for (row, commit, leave) in &taps {
        if let Some(CounterRowButton(i)) = row {
            pick.pick(*i);
        }
        spend |= commit;
        if leave {
            dungeon.shop = None;
            pick.clear();
            return;
        }
    }
    if spend {
        buy(&net, &stock, pick.row.unwrap_or(0));
    }
}

pub(crate) fn render_delve_shop(
    mut commands: Commands,
    dungeon: Res<world_render::DungeonSceneRes>,
    pick: Res<CounterPick>,
    wa: Option<Res<WorldAssets>>,
    existing: Query<Entity, With<DelveShopRoot>>,
    mut shown: Local<Option<u64>>,
) {
    let key = dungeon.shop.as_ref().map(|s| {
        glass::redraw_key(&(
            &s.entity_id,
            s.chits,
            pick.row,
            s.rows.iter().map(|r| (&r.item_kind, r.price)).collect::<Vec<_>>(),
        ))
    });
    if *shown == key && (key.is_none() || !existing.is_empty()) {
        return;
    }
    *shown = key;
    for e in &existing {
        commands.entity(e).despawn();
    }
    let Some(stock) = &dungeon.shop else { return };
    commands.spawn((DelveShopRoot, GlobalZIndex(60), crate::counter_panel::stage())).with_children(|stage| {
        crate::counter_panel::draw(stage, &delve_counter(stock), &pick, default(), wa.as_deref());
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use meld_proto::realtime::run::ShopRow;

    #[test]
    fn a_row_names_the_item_and_says_when_it_is_out_of_reach() {
        let row = |kind: &str, price| ShopRow { item_kind: kind.into(), price, gear: None };
        let stock = ShopStock {
            chits: 30,
            rows: vec![row("bloom_salve", 31), row("waking_salt", 30), row(INN_REST, 300)],
            entity_id: String::new(),
        };
        let v = delve_counter(&stock);
        assert!(!v.rows[0].enabled && v.rows[0].blocked.contains("1 chits short"));
        assert!(v.rows[1].enabled && v.rows[1].name == "Waking Salt" && v.rows[1].unit_price == 30);
        assert_eq!((v.rows[2].name.as_str(), v.rows[2].verb.as_str()), ("Rest at the inn", "Rest"));
        assert!(v.rows.iter().all(|r| !r.describe[0].is_empty()), "a thing that does not say what it does");
    }

    #[test]
    fn gear_on_the_shelf_says_what_it_gives_and_who_can_wear_it() {
        let g: meld_proto::common::LootGear = serde_json::from_value(serde_json::json!({
            "gear_id": "g", "name": "Rare Ashfall Bow", "rarity": "rare", "slot": "main_hand",
            "class_key": "hunter", "insurance": "red", "tier": 2, "atk_bonus": 9,
            "base_max_durability": 50, "max_durability": 50, "family": "bow",
        }))
        .expect("a piece");
        let stock = ShopStock {
            chits: 400,
            rows: vec![
                ShopRow { item_kind: INN_REST.into(), price: 300, gear: None },
                ShopRow { item_kind: "gear:0".into(), price: 600, gear: Some(Box::new(g.clone())) },
                ShopRow { item_kind: "gear:1".into(), price: 400, gear: Some(Box::new(g)) },
            ],
            entity_id: String::new(),
        };
        let v = delve_counter(&stock);
        let words = v.rows[1].describe.join(" ");
        assert!(words.contains("+9 attack") && words.contains("Hunter"), "{words}");
        assert!(!v.rows[1].enabled && v.rows[2].enabled);
        assert!(v.rows[1].section.is_some() && v.rows[2].section.is_none(), "one heading for all of it");
    }
}
