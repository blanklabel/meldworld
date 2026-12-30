//! The counters on a delve's shop floors (DG-33, DG-142).

use super::*;

use bevy::ui::Pressed;
use crate::city::{CounterCloseButton, CounterCommitButton, CounterPick, CounterRow, CounterRowButton, CounterView};
use crate::icons::Art;
use crate::sfx::Cue;
use meld_proto::keepers::Keeper;
use meld_proto::realtime::run::{ShopRow, ShopStock};

pub(crate) fn face(keeper: Keeper) -> &'static str {
    match keeper {
        Keeper::Innkeeper => "npc_innkeeper",
        Keeper::Apothecary => "npc_apothecary_keeper",
        Keeper::Shopkeeper => "npc_quartermaster",
        Keeper::Smith => "npc_master_smith",
        Keeper::Bounties => "npc_bounty_clerk",
        Keeper::Trader => "npc_beggar",
    }
}

fn greeting(keeper: Keeper) -> &'static str {
    match keeper {
        Keeper::Innkeeper => "A bed is for whoever is still standing. The fallen cost extra.",
        Keeper::Apothecary => "Everything here is safe to drink. Mostly.",
        Keeper::Shopkeeper => "Picked up a floor or two above. It was only lying there. I'll look at what you found, too.",
        Keeper::Smith => "Hand it over. It'll hold for this dive.",
        Keeper::Bounties => "One at a time. I pay when it's done, on your way down.",
        Keeper::Trader => "An eye off an elite, and you may put your hand in. The Meld gives what it gives.",
    }
}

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

const PULLED: &str = "pulled:";
const SPIN_SECS: f32 = 1.0;
/// What goes by while the Meld makes up its mind.
const REEL: [&str; 11] =
    ["sword", "head", "bow", "legs", "accessory", "hammer", "robe", "shield", "globe", "chest", "dagger"];

/// The wait between a pull at the red trader's and what came out of it (DG-146).
#[derive(Resource, Default)]
pub(crate) struct Spin {
    counter: Option<String>,
    known: std::collections::HashSet<String>,
    /// What the last pull brought out.
    last: std::collections::HashSet<String>,
    secs: Option<f32>,
}

impl Spin {
    /// Which picture is up. They go by slower and slower.
    fn face(&self) -> Option<usize> {
        let t = (self.secs? / SPIN_SECS).clamp(0.0, 1.0);
        Some((t.powf(0.5) * 2.0 * REEL.len() as f32) as usize)
    }

    /// Take in what is on the counter. True when a pull has just been made at it.
    fn look(&mut self, stock: &ShopStock) -> bool {
        let out = stock.rows.iter().filter(|r| r.item_kind.starts_with(PULLED)).map(|r| r.item_kind.clone());
        let new: std::collections::HashSet<_> = out.filter(|k| !self.known.contains(k)).collect();
        if self.counter.as_ref() != Some(&stock.entity_id) {
            *self = Spin { counter: Some(stock.entity_id.clone()), known: new, ..default() };
            return false;
        }
        if new.is_empty() {
            return false;
        }
        self.known.extend(new.iter().cloned());
        (self.last, self.secs) = (new, Some(0.0));
        true
    }

    /// The best of the last pull, once it has stopped turning.
    fn prize<'a>(&self, stock: &'a ShopStock) -> Option<&'a meld_proto::common::LootGear> {
        const BEST_LAST: [&str; 4] = ["common", "rare", "epic", "legendary"];
        let came = stock.rows.iter().filter(|r| self.secs.is_none() && self.last.contains(&r.item_kind));
        came.filter_map(|r| r.gear.as_deref()).max_by_key(|g| BEST_LAST.iter().position(|b| *b == g.rarity))
    }
}

/// A pull that has been made shows what came out of it, on the button that makes the next.
fn pulled_from(mut row: CounterRow, stock: &ShopStock, spin: &Spin) -> CounterRow {
    if let Some(face) = spin.face() {
        row.sub = "The Meld turns...".into();
        row.art = Some(Art::Item(REEL[face % REEL.len()].into()));
    } else if let Some(g) = spin.prize(stock) {
        let piece = piece_on_the_shelf(String::new(), g);
        (row.sub, row.art, row.describe) = (piece.name, piece.art, piece.describe);
        row.verb = "Pull again".into();
    }
    row
}

pub(crate) fn delve_counter(stock: &ShopStock, spin: &Spin) -> CounterView {
    let keeper = Keeper::from_wire(&stock.keeper).unwrap_or(Keeper::Innkeeper);
    let mut says = vec![greeting(keeper).to_string()];
    if keeper == Keeper::Trader {
        says.push(format!("You carry {}.", eyes(stock.trophies)));
        if stock.luck > 0 && spin.secs.is_none() {
            says.push(format!("It owes you. Epics and better are {}% likelier.", stock.luck));
        }
    }
    let mut rows: Vec<CounterRow> = stock.rows.iter().enumerate().map(|(i, r)| counter_row(i, r, stock)).collect();
    if let Some(i) = stock.rows.iter().position(sells) {
        rows[i].section = Some(("What you found".into(), None));
        if i > 0 {
            rows[0].section = Some(("For sale".into(), None));
        }
    }
    for (row, r) in rows.iter_mut().zip(&stock.rows).filter(|(_, r)| r.item_kind.starts_with("pull_") || r.item_kind == "pull") {
        if (r.count > 1) == (spin.last.len() > 1) {
            *row = pulled_from(std::mem::take(row), stock, spin);
        }
        row.count = if r.count > 1 { r.count } else { 0 };
    }
    let turning = |r: &ShopRow| spin.secs.is_some() && spin.last.contains(&r.item_kind);
    let mut shown = stock.rows.iter().map(|r| !turning(r));
    rows.retain(|_| shown.next().unwrap_or(true));
    if let Some(row) = rows.iter_mut().find(|r| r.thing.as_ref().is_some_and(|t| t.starts_with(PULLED))) {
        row.section = Some(("Out of the Meld".into(), None));
    }
    let nothing = if rows.is_empty() { "There is nothing left to have here." } else { "Pick something." };
    CounterView {
        title: keeper.title().into(),
        keeper: face(keeper),
        purse: (keeper != Keeper::Trader).then_some(stock.chits),
        rows,
        detail: vec![nothing.into()],
        says,
        ..default()
    }
}

/// The counter as it is drawn, with how many of each thing on it they already carry.
fn counter_with(stock: &ShopStock, spin: &Spin, bag: &RunBackpack) -> CounterView {
    let mut v = delve_counter(stock, spin);
    if stock.keeper == Keeper::Apothecary.wire() {
        for row in &mut v.rows {
            let n = row.thing.as_deref().map_or(0, |kind| carried(bag, kind));
            *row = std::mem::take(row).having(n);
        }
    }
    v
}

/// In the bag and in every hero's pouch.
fn carried(bag: &RunBackpack, kind: &str) -> i32 {
    bag.items.iter().chain(bag.pouches.iter().flatten()).filter(|(k, _)| k == kind).map(|(_, n)| n).sum()
}

/// Whether the player is the one selling.
fn sells(r: &ShopRow) -> bool {
    r.item_kind.starts_with("sell:")
}

fn eyes(n: i32) -> String {
    if n == 1 { "1 eye".into() } else { format!("{n} eyes") }
}

fn counter_row(i: usize, r: &ShopRow, stock: &ShopStock) -> CounterRow {
    let key = (i + 1).to_string();
    let whose = Some(r.whose.as_str()).filter(|w| !w.is_empty());
    let row = match r.gear.as_deref() {
        Some(g) if whose.is_some() => {
            let (name, picture) = crate::icons::piece(&meld_client::net::loot_line(g), whose);
            CounterRow::new(key, name).item(picture).saying(vec![r.about.clone()])
        }
        Some(g) => piece_on_the_shelf(key, g),
        None if r.name.is_empty() => {
            let about = meld_proto::consumables::consumable(&r.item_kind).map_or(r.about.clone(), |c| c.description.to_string());
            let row = CounterRow::new(key, crate::icons::display_name(&r.item_kind));
            row.item(r.item_kind.clone()).saying(vec![about])
        }
        None => {
            let art = whose.map_or(r.icon.as_str(), |class| crate::icons::held_kind(&r.icon, class));
            CounterRow::new(key, r.name.clone()).item(art).saying(vec![r.about.clone()])
        }
    };
    let row = row.worn_by(whose);
    let mut row = row.tile().cursor(i == 0).priced(r.price, 1).committed_by(if r.verb.is_empty() { "Buy" } else { &r.verb });
    if r.pays > 0 {
        row = row.tagged(format!("pays {}", r.pays));
    }
    if let Some(g) = r.gear.as_deref().filter(|_| r.item_kind.starts_with(PULLED)) {
        row.ink = Some(crate::overlays::rarity_color(&row.name));
        row.sub = std::mem::replace(&mut row.name, crate::overworld::class_display(&g.class_key));
        row.tag = row.sub.split(' ').next().unwrap_or_default().to_string();
    }
    row.count = r.count;
    row.thing = Some(r.item_kind.clone());
    if r.trophies > 0 {
        row = row.tagged(eyes(r.trophies));
        row.needs = vec![("elite_eye".into(), stock.trophies, r.trophies)];
    }
    let short = (r.trophies - stock.trophies).max(0);
    if !r.blocked.is_empty() {
        row.dim(r.blocked.clone())
    } else if short > 0 {
        row.dim(format!("{} short", eyes(short)))
    } else if r.price > stock.chits {
        row.dim(format!("{} chits short", r.price - stock.chits))
    } else {
        row
    }
}

/// A piece of gear on the shelf (DG-109).
fn piece_on_the_shelf(key: String, g: &meld_proto::common::LootGear) -> CounterRow {
    let piece = meld_client::net::loot_line(g);
    let (name, picture) = crate::icons::piece(&piece, None);
    let mut lines = crate::gear_card::in_words(&piece);
    lines.push(format!("{}.", crate::gear_card::for_whom(&g.class_key)));
    CounterRow::new(key, name).item(picture).saying(lines)
}

fn buy(net: &NetRes, stock: &ShopStock, i: usize) {
    let Some(row) = stock.rows.get(i).filter(|r| r.blocked.is_empty()) else { return };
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
    if let Some(crate::overworld::Interact::Shop { entity_id, .. }) = crate::overworld::interact_target(&world, &session) {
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
    (time, mut spin, mut sfx): (Res<Time>, ResMut<Spin>, ResMut<crate::sfx::Sfx>),
) {
    let Some(stock) = dungeon.shop.clone().filter(|_| !dungeon.asleep) else { return };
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
    if dungeon.is_changed() && spin.bypass_change_detection().look(&stock) {
        spin.set_changed();
    }
    if let Some(secs) = spin.secs {
        let was = spin.face();
        spin.secs = Some(secs + time.delta_secs()).filter(|t| *t < SPIN_SECS && !spend);
        spend = false;
        if let Some(best) = spin.prize(&stock) {
            sfx.play(match best.rarity.as_str() {
                "legendary" => Cue::LevelUp,
                "epic" => Cue::ChestOpen,
                _ => Cue::Equip,
            });
        } else if spin.face() != was {
            sfx.play(Cue::UiMove);
        }
    }
    let view = delve_counter(&stock, &spin);
    let mut at = pick.clone();
    at.follow(&view);
    if let Some(i) = crate::counter_panel::focus(&view, &at).filter(|_| spend) {
        at.pick(i);
        at.follow(&view);
        buy(&net, &stock, i);
    }
    if *pick != at {
        *pick = at;
    }
}

pub(crate) fn render_delve_shop(
    mut commands: Commands,
    dungeon: Res<world_render::DungeonSceneRes>,
    (pick, spin, bag): (Res<CounterPick>, Res<Spin>, Res<RunBackpack>),
    wa: Option<Res<WorldAssets>>,
    existing: Query<Entity, With<DelveShopRoot>>,
    mut shown: Local<Option<u64>>,
) {
    let key = dungeon.shop.as_ref().map(|s| {
        glass::redraw_key(&(
            &s.entity_id,
            (s.chits, s.trophies),
            (pick.row, pick.emptied(), spin.face()),
            s.rows.iter().map(|r| (&r.item_kind, r.price, &r.blocked, r.pays, carried(&bag, &r.item_kind))).collect::<Vec<_>>(),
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
        crate::counter_panel::draw(stage, &counter_with(stock, &spin, &bag), &pick, default(), wa.as_deref());
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use meld_proto::realtime::run::INN_REST;

    fn stock(keeper: Keeper, chits: i64, trophies: i32, rows: Vec<ShopRow>) -> ShopStock {
        ShopStock { keeper: keeper.wire().into(), chits, trophies, rows, ..Default::default() }
    }

    fn row(kind: &str, price: i64) -> ShopRow {
        ShopRow { item_kind: kind.into(), price, ..Default::default() }
    }

    #[test]
    fn a_row_names_the_item_and_says_when_it_is_out_of_reach() {
        let rest = ShopRow { verb: "Rest".into(), about: "A bed.".into(), ..row(INN_REST, 300) };
        let v = delve_counter(&stock(Keeper::Apothecary, 30, 0, vec![row("bloom_salve", 31), row("waking_salt", 30), rest]), &Spin::default());
        assert!(!v.rows[0].enabled && v.rows[0].blocked.contains("1 chits short"));
        assert!(v.rows[1].enabled && v.rows[1].name == "Waking Salt" && v.rows[1].unit_price == 30);
        assert_eq!((v.rows[2].name.as_str(), v.rows[2].verb.as_str()), ("Rest at the inn", "Rest"));
        assert!(v.rows.iter().all(|r| !r.describe[0].is_empty()), "a thing that does not say what it does");
    }

    #[test]
    fn what_cannot_be_had_says_why_in_the_servers_words() {
        let sharp = ShopRow { name: "Sharpen for Ada".into(), blocked: "As sharp as it gets here.".into(), ..row("edge:0", 5) };
        let v = delve_counter(&stock(Keeper::Smith, 900, 0, vec![sharp]), &Spin::default());
        assert!(!v.rows[0].enabled && v.rows[0].blocked == "As sharp as it gets here.");
    }

    #[test]
    fn the_red_trader_counts_trophies_and_hides_the_purse() {
        let g: meld_proto::common::LootGear = serde_json::from_value(serde_json::json!({
            "gear_id": "g", "name": "Rare Ashfall Bow", "rarity": "rare", "slot": "main_hand",
            "class_key": "hunter", "insurance": "red", "tier": 2, "atk_bonus": 9,
            "base_max_durability": 50, "max_durability": 50, "family": "bow",
        }))
        .expect("a piece");
        let red = |n| ShopRow { trophies: n, gear: Some(Box::new(g.clone())), ..row("gear:0", 0) };
        let v = delve_counter(&stock(Keeper::Trader, 1_000_000, 2, vec![red(2), red(3)]), &Spin::default());
        assert_eq!(v.purse, None);
        assert!(v.rows[0].enabled && !v.rows[1].enabled);
        assert_eq!(v.rows[1].blocked, "1 eye short");
        assert!(v.says.iter().any(|l| l == "You carry 2 eyes."));
        let words = v.rows[0].describe.join(" ");
        assert!(words.contains("Attack +9") && words.contains("For a Hunter"), "{words}");
    }

    #[test]
    fn what_the_player_found_is_kept_apart_from_the_shelf() {
        let sell = |k: &str, n| ShopRow { name: k.into(), icon: k.into(), verb: "Sell".into(), pays: 30, count: n, ..row(&format!("sell:{k}"), 0) };
        let v = delve_counter(&stock(Keeper::Shopkeeper, 0, 0, vec![row("bloom_salve", 31), sell("bloom_herb", 6), sell("bog_myrrh", 1)]), &Spin::default());
        let heads: Vec<_> = v.rows.iter().map(|r| r.section.as_ref().map(|s| s.0.as_str())).collect();
        assert_eq!(heads, [Some("For sale"), Some("What you found"), None]);
        assert!(v.rows[1].enabled && v.rows[1].count == 6 && v.rows[1].tag == "pays 30");
        assert!(!v.rows[0].enabled, "selling needs no chits, buying does");
    }

    #[test]
    fn an_eye_is_named_after_whose_it_was() {
        assert_eq!(crate::icons::display_name("eye_of_thornback_boar"), "Eye of the Thornback Boar");
    }

    #[test]
    fn a_pull_turns_for_a_while_and_then_shows_the_best_of_what_came_out() {
        let piece = |id: &str, rarity: &str| {
            let g = serde_json::json!({
                "gear_id": id, "name": format!("{rarity} Bow"), "rarity": rarity, "slot": "main_hand",
                "class_key": "hunter", "insurance": "red", "tier": 2, "atk_bonus": 9,
                "base_max_durability": 50, "max_durability": 50, "family": "bow",
            });
            ShopRow { gear: Some(Box::new(serde_json::from_value(g).expect("a piece"))), ..row(&format!("pulled:{id}"), 0) }
        };
        let pull = || ShopRow { name: "Pull".into(), icon: "red_draw".into(), verb: "Pull".into(), trophies: 1, count: 2, ..row("pull", 0) };
        let mut spin = Spin::default();
        let before = stock(Keeper::Trader, 0, 9, vec![pull(), piece("old", "rare")]);
        assert!(!spin.look(&before), "what was already out does not turn again");
        assert_eq!(delve_counter(&before, &spin).rows.len(), 2);

        let after = stock(Keeper::Trader, 0, 7, vec![pull(), piece("b", "epic"), piece("a", "rare"), piece("old", "rare")]);
        assert!(spin.look(&after) && !spin.look(&after));
        let v = delve_counter(&after, &spin);
        assert_eq!(v.rows.len(), 2, "nothing is given away while it turns");
        assert_ne!(v.rows[0].art, Some(Art::Item("red_draw".into())));

        spin.secs = None;
        let v = delve_counter(&after, &spin);
        assert_eq!((v.rows.len(), v.rows[0].verb.as_str(), v.rows[0].sub.as_str()), (4, "Pull again", "epic Bow"));
        assert!(v.rows[0].enabled && v.rows[0].name == "Pull");
        assert_eq!((v.rows[1].name.as_str(), v.rows[1].tag.as_str(), v.rows[1].sub.as_str()), ("Hunter", "epic", "epic Bow"));
        assert_eq!(v.rows[1].section.as_ref().map(|s| s.0.as_str()), Some("Out of the Meld"));
    }

    #[test]
    fn the_smith_shows_each_piece_and_whose_it_is() {
        let g = serde_json::json!({
            "gear_id": "g", "name": "Novice Blade", "rarity": "", "slot": "main_hand", "class_key": "",
            "insurance": "insured", "tier": 0, "atk_bonus": 1, "base_max_durability": 40, "max_durability": 20,
        });
        let mend = ShopRow {
            name: "Mend Novice Blade".into(),
            whose: "resonant".into(),
            gear: Some(Box::new(serde_json::from_value(g).expect("a piece"))),
            ..row("mend:g", 9)
        };
        let edge = ShopRow { name: "Sharpen for Ada".into(), icon: "main_hand".into(), whose: "psyker".into(), ..row("edge:1", 9) };
        let v = delve_counter(&stock(Keeper::Smith, 900, 0, vec![mend, edge]), &Spin::default());
        assert_eq!((v.rows[0].name.as_str(), &v.rows[0].art), ("Novice Staff", &Some(Art::Item("staff".into()))));
        assert_eq!((v.rows[1].art.clone(), v.rows[1].whose.as_deref()), (Some(Art::Item("globe".into())), Some("psyker")));
    }

    #[test]
    fn what_is_carried_is_said_wherever_it_is_carried() {
        let bag = RunBackpack { items: vec![("bloom_salve".into(), 2)], pouches: vec![vec![("bloom_salve".into(), 1)], vec![]], ..default() };
        let sold = stock(Keeper::Apothecary, 90, 0, vec![row("bloom_salve", 5), row("elixir", 5)]);
        let v = counter_with(&sold, &Spin::default(), &bag);
        assert_eq!([v.rows[0].sub.as_str(), v.rows[1].sub.as_str()], ["You have 3", "You have none"]);
    }

    #[test]
    fn everybody_has_a_face_of_their_own() {
        let faces: std::collections::HashSet<_> = Keeper::ALL.into_iter().map(face).collect();
        assert_eq!(faces.len(), Keeper::ALL.len());
    }
}
