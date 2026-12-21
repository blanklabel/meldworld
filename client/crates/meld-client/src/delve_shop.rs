//! DG-33: a delve shop's counter. The vendor on a shop floor rents an inn (DG-36) and sells
//! the Apothecary's goods for the chits the party carries this dive, dearer the deeper the
//! shop stands. [E] at the vendor opens it; a number key or a tap buys one; walking away or
//! Esc closes it.

use super::*;

use bevy::ui::Pressed;
use meld_proto::realtime::run::{ShopRow, ShopStock, INN_REST};

#[derive(Component)]
pub(crate) struct DelveShopRoot;

/// Buy one of the row at this index.
#[derive(Component, Clone, Copy)]
pub(crate) struct DelveShopBuy(pub usize);

#[derive(Component, Clone, Copy)]
pub(crate) struct DelveShopLeave;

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

/// What a row says: the item's name and its price, and why it is dim when it is.
pub(crate) fn row_label(i: usize, row: &ShopRow, chits: i64) -> (String, bool) {
    let name = crate::icons::display_name(&row.item_kind);
    let short = if row.price > chits { "  (short)" } else { "" };
    (format!("[{}]  {name}  {} chits{short}", i + 1, row.price), row.price <= chits)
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
    taps: Query<(Option<&DelveShopBuy>, Option<&DelveShopLeave>), Added<Pressed>>,
) {
    let Some(stock) = dungeon.shop.clone() else { return };
    let in_reach = match (world.entities.get(&session.player_id), world.entities.get(&stock.entity_id)) {
        (Some(me), Some(v)) => ((v.x - me.x).powi(2) + (v.y - me.y).powi(2)).sqrt() <= 4.0,
        _ => false,
    };
    if !in_reach || !dungeon.active || keys.just_pressed(KeyCode::Escape) {
        dungeon.shop = None;
        return;
    }
    for (i, k) in ROW_KEYS.iter().enumerate() {
        if keys.just_pressed(*k) {
            buy(&net, &stock, i);
        }
    }
    for (row, leave) in &taps {
        if let Some(DelveShopBuy(i)) = row {
            buy(&net, &stock, *i);
        }
        if leave.is_some() {
            dungeon.shop = None;
        }
    }
}

/// Draw the counter while it is open, as nav | rows | what each thing does.
pub(crate) fn render_delve_shop(
    mut commands: Commands,
    dungeon: Res<world_render::DungeonSceneRes>,
    wa: Option<Res<WorldAssets>>,
    existing: Query<Entity, With<DelveShopRoot>>,
    mut shown: Local<Option<u64>>,
) {
    let key = dungeon.shop.as_ref().map(|s| {
        glass::redraw_key(&(
            &s.entity_id,
            s.chits,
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
    commands
        .spawn((
            DelveShopRoot,
            GlobalZIndex(60),
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(250.0),
                left: Val::Px(0.0),
                width: Val::Vw(100.0),
                ..default()
            },
        ))
        .with_children(|scrim| {
            scrim.spawn(glass::columns()).with_children(|cols| {
                cols.spawn(glass::column(glass::COL_NAV)).with_children(|nav| {
                    nav.spawn(glass::text("Shop".to_string(), 19.0, glass::TITLE));
                    nav.spawn(glass::text("A safe floor: rest at the inn, resupply".to_string(), 12.0, glass::DIM));
                    nav.spawn(glass::divider());
                    nav.spawn(glass::text(format!("{} chits carried", stock.chits), 15.0, glass::TEXT));
                    nav.spawn(glass::text("Lost if the party dies".to_string(), 12.0, glass::DIM));
                    nav.spawn(glass::divider());
                    nav.spawn((Button, DelveShopLeave, glass::row_chip(false))).with_children(|b| {
                        b.spawn(glass::text("Leave  [Esc]".to_string(), 15.0, glass::TEXT));
                    });
                });
                cols.spawn(glass::column(glass::COL_MAIN)).with_children(|main| {
                    for (i, row) in stock.rows.iter().enumerate() {
                        let (label, can) = row_label(i, row, stock.chits);
                        main.spawn((Button, DelveShopBuy(i), glass::row_chip(false))).with_children(|b| {
                            crate::icons::spawn_icon(b, wa.as_deref(), &row.item_kind, 22.0);
                            b.spawn(glass::text(label, 16.0, if can { glass::TEXT } else { glass::DIM }));
                        });
                    }
                    main.spawn(glass::text(
                        "Dearer than town, and dearer again the deeper the shop".to_string(),
                        13.0,
                        glass::DIM,
                    ));
                });
                cols.spawn(glass::column(glass::COL_DETAIL)).with_children(|detail| {
                    for row in &stock.rows {
                        let about = match meld_proto::consumables::consumable(&row.item_kind) {
                            Some(c) => c.description,
                            None if row.item_kind == "town_portal" => "Opens the way home.",
                            None if row.item_kind == INN_REST => "Every hero back to full, the fallen raised.",
                            None => continue,
                        };
                        detail.spawn(glass::text(crate::icons::display_name(&row.item_kind), 14.0, glass::TITLE));
                        detail.spawn(glass::text(about.to_string(), 12.0, glass::DIM));
                    }
                });
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_names_the_item_and_says_when_it_is_out_of_reach() {
        let row = ShopRow { item_kind: "bloom_salve".into(), price: 31 };
        let (label, can) = row_label(0, &row, 30);
        assert!(label.starts_with("[1]") && label.contains("31 chits") && label.contains("(short)"));
        assert!(!can);
        let (label, can) = row_label(2, &row, 31);
        assert!(label.starts_with("[3]") && !label.contains("short") && can);
        assert!(!label.contains("bloom_salve"), "the name, not the key: {label}");
        let portal = ShopRow { item_kind: "town_portal".into(), price: 105 };
        assert!(row_label(4, &portal, 0).0.contains("Town Portal"));
        let inn = ShopRow { item_kind: INN_REST.into(), price: 300 };
        assert!(row_label(0, &inn, 300).0.starts_with("[1]  Rest at the inn  300 chits"));
    }
}
