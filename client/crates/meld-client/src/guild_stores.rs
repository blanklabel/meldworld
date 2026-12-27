//! The Charterhouse's storage (SOC-2): what the guild owns together, and who moved what.

use bevy::prelude::*;
use bevy::ui_widgets::Button;

use meld_client::glass;
use meld_client::net::{GearLine, GuildHeld};
use meld_proto::guilds::{Entry, Goods, Move, Rank, Right, Way, LEDGER_PAGE};

use crate::counter_panel::heading;
use crate::guild_house::{fact, grow, Press};
use crate::icons::{display_name, piece, spawn_icon};
use crate::world_render::WorldAssets;
use crate::InventoryData;

const TILE: f32 = 104.0;

/// Something on a shelf, by whichever name finds it again after the shelves are read afresh.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum What {
    Chits,
    Item(String),
    Gear(String),
}

#[derive(Default)]
pub(crate) struct Shelves {
    pub(crate) held: Option<GuildHeld>,
    /// Which shelf it is on, by the way it would go: `Put` is the player's own.
    pub(crate) picked: Option<(Way, What)>,
    pub(crate) count: i64,
    /// Nothing older is left in the ledger.
    pub(crate) whole: bool,
}

impl Shelves {
    /// More of the ledger. A page asked for twice comes twice.
    pub(crate) fn older(&mut self, lines: Vec<Entry>) {
        self.whole = lines.len() < LEDGER_PAGE;
        if let Some(held) = &mut self.held {
            for e in lines {
                if held.log.iter().all(|had| had.id != e.id) {
                    held.log.push(e);
                }
            }
        }
    }

    pub(crate) fn pick(&mut self, way: Way, what: What) {
        let same = self.picked == Some((way, what.clone()));
        self.count = if what == What::Chits { 100 } else { 1 };
        self.picked = (!same).then_some((way, what));
    }

    /// How many of the picked thing there are where it lies.
    fn there(&self, inv: &InventoryData) -> i64 {
        let (Some((way, what)), Some(held)) = (&self.picked, &self.held) else { return 0 };
        let (chits, items, gear) = match way {
            Way::Put => (inv.chits, &inv.materials, &inv.gear),
            Way::Take => (held.chits, &held.items, &held.gear),
        };
        match what {
            What::Chits => chits,
            What::Item(k) => items.iter().find(|(kind, _)| kind == k).map_or(0, |(_, n)| i64::from(*n)),
            What::Gear(id) => i64::from(gear.iter().any(|g| g.gear_id == *id)),
        }
    }

    /// The most that can go at once: what is there, and for taking what is left of the day.
    pub(crate) fn most(&self, inv: &InventoryData) -> i64 {
        let there = self.there(inv);
        let left = self.held.as_ref().and_then(|h| h.left);
        match (&self.picked, left) {
            (Some((Way::Take, What::Chits)), Some(l)) => there.min(l.chits),
            (Some((Way::Take, _)), Some(l)) => there.min(l.items),
            _ => there,
        }
    }

    pub(crate) fn step(&mut self, by: i64, inv: &InventoryData) {
        let from = if self.count == 1 && by > 1 { 0 } else { self.count };
        self.count = from.saturating_add(by).min(self.most(inv)).max(1);
    }

    /// What pressing the button sends.
    pub(crate) fn order(&self, inv: &InventoryData) -> Option<Move> {
        let (way, what) = self.picked.clone()?;
        let amount = self.count.min(self.most(inv));
        if amount < 1 {
            return None;
        }
        let goods = match what {
            What::Chits => Goods::Chits { amount },
            What::Item(kind) => Goods::Item { kind, amount: i32::try_from(amount).ok()? },
            What::Gear(id) => Goods::Gear { id },
        };
        Some(Move { way, goods })
    }
}

/// A piece somebody could give: nobody wears it, and it was not handed out to begin with.
/// The server holds the same rule (`meld_db::guild_stores::kept`).
fn can_give(g: &GearLine) -> bool {
    g.equipped_hero_slot.is_none() && g.insurance != "ephemeral" && !(g.tier == 0 && g.class_key.is_empty())
}

fn shelf() -> Node {
    Node { flex_wrap: FlexWrap::Wrap, column_gap: Val::Px(6.0), row_gap: Val::Px(6.0), flex_shrink: 0.0, ..default() }
}

pub(crate) fn shelves(main: &mut ChildSpawnerCommands, s: &Shelves, inv: &InventoryData, wa: Option<&WorldAssets>) {
    let Some(held) = &s.held else {
        main.spawn(glass::text("Opening the storeroom...", 18.0, glass::DIM));
        return;
    };
    heading(main, &format!("In storage: {} of {} places used", held.items.len() + held.gear.len(), held.places), None, None);
    if held.chits == 0 && held.items.is_empty() && held.gear.is_empty() {
        main.spawn(glass::text("Nothing yet. Pick something of yours to put in.", 14.0, glass::DIM));
    } else {
        side(main, s, Way::Take, held.chits, &held.items, held.gear.iter().collect(), wa);
    }
    heading(main, "You have", None, None);
    let spare: Vec<&GearLine> = inv.gear.iter().filter(|g| can_give(g)).collect();
    if inv.chits == 0 && inv.materials.is_empty() && spare.is_empty() {
        main.spawn(glass::text("You have nothing to spare.", 14.0, glass::DIM));
    } else {
        side(main, s, Way::Put, inv.chits, &inv.materials, spare, wa);
    }
}

fn side(
    main: &mut ChildSpawnerCommands,
    s: &Shelves,
    way: Way,
    chits: i64,
    items: &[(String, i32)],
    gear: Vec<&GearLine>,
    wa: Option<&WorldAssets>,
) {
    main.spawn(shelf()).with_children(|line| {
        let mut tile = |what: What, kind: &str, name: String, under: String| {
            let on = s.picked == Some((way, what.clone()));
            line.spawn((Button, Press::Lift(way, what), glass::tile(on, TILE))).with_children(|b| {
                spawn_icon(b, wa, kind, 48.0);
                b.spawn((glass::text(name, 14.0, glass::TEXT), TextLayout::justify(Justify::Center)));
                b.spawn(glass::text(under, 14.0, glass::TITLE));
            });
        };
        if chits > 0 {
            tile(What::Chits, "chits", "Chits".into(), chits.to_string());
        }
        for (kind, n) in items {
            tile(What::Item(kind.clone()), kind, display_name(kind), format!("x{n}"));
        }
        for g in gear {
            let (name, kind) = piece(g, None);
            tile(What::Gear(g.gear_id.clone()), &kind, name, format!("tier {}", g.tier));
        }
    });
}

pub(crate) fn rules(hand: &mut ChildSpawnerCommands) {
    hand.spawn(glass::text("Everybody in the guild can read this, and nobody can change it.", 14.0, glass::DIM));
}

pub(crate) fn in_hand(hand: &mut ChildSpawnerCommands, s: &Shelves, rank: Rank, inv: &InventoryData, wa: Option<&WorldAssets>) {
    let Some(held) = &s.held else { return };
    let Some((way, what)) = &s.picked else {
        hand.spawn(glass::text("Pick something to move it.", 14.0, glass::DIM));
        match held.left {
            _ if !rank.may(Right::Take) => {
                hand.spawn(glass::text("A recruit can put things in, and not take them out.", 14.0, glass::DIM));
            }
            Some(left) => {
                hand.spawn(glass::text("You can still take today", 14.0, glass::DIM));
                fact(hand, "Chits", &left.chits.to_string());
                fact(hand, "Things", &left.items.to_string());
            }
            None => {}
        }
        return;
    };
    let gear = if *way == Way::Put { &inv.gear } else { &held.gear };
    let there = s.there(inv);
    let (name, kind) = match what {
        What::Chits => ("Chits".to_string(), "chits".to_string()),
        What::Item(k) => (display_name(k), k.clone()),
        What::Gear(id) => gear.iter().find(|g| g.gear_id == *id).map(|g| piece(g, None)).unwrap_or_default(),
    };
    if there == 0 {
        return;
    }
    hand.spawn(Node { align_items: AlignItems::Center, column_gap: Val::Px(10.0), flex_shrink: 0.0, ..default() }).with_children(|r| {
        spawn_icon(r, wa, &kind, 48.0);
        r.spawn(glass::text(name, 20.0, glass::TITLE));
    });
    if let What::Gear(id) = what {
        if let Some(g) = gear.iter().find(|g| g.gear_id == *id) {
            about(hand, g);
        }
    } else {
        fact(hand, if *way == Way::Put { "You have" } else { "In storage" }, &there.to_string());
    }
    grow(hand);
    let most = s.most(inv);
    let why = match way {
        Way::Take if !rank.may(Right::Take) => Some("Your rank can't take things out."),
        Way::Take if most == 0 => Some("You have taken your share for today."),
        _ => None,
    };
    let count = s.count.min(most);
    if why.is_none() && !matches!(what, What::Gear(_)) {
        let big = if *what == What::Chits { 100 } else { 10 };
        hand.spawn(Node { align_items: AlignItems::Center, column_gap: Val::Px(6.0), flex_shrink: 0.0, ..default() }).with_children(|r| {
            let mut key = |word: String, by: i64| {
                r.spawn((Button, Press::Count(by), glass::chip_sized(false, Val::Px(0.0)))).with_child(glass::text(word, 14.0, glass::TEXT));
            };
            key(format!("-{big}"), -big);
            key("-1".into(), -1);
            key("+1".into(), 1);
            key(format!("+{big}"), big);
            key("All".into(), most);
        });
    }
    let word = match (way, what) {
        (Way::Put, What::Gear(_)) => "Put in".to_string(),
        (Way::Take, What::Gear(_)) => "Take out".to_string(),
        (Way::Put, _) => format!("Put in {count}"),
        (Way::Take, _) => format!("Take out {count}"),
    };
    let ink = if why.is_none() { glass::TITLE } else { glass::DIM };
    hand.spawn((Button, Press::Move, glass::row_chip(why.is_none())))
        .with_child(glass::text(if why.is_none() { word } else { "Take out".into() }, 18.0, ink));
    if let Some(why) = why {
        hand.spawn(glass::text(why, 14.0, glass::DIM));
    }
}

fn about(hand: &mut ChildSpawnerCommands, g: &GearLine) {
    fact(hand, "Tier", &g.tier.to_string());
    if !g.class_key.is_empty() {
        fact(hand, "For", &display_name(&g.class_key));
    }
    for (what, n) in [("Attack", g.atk_bonus), ("Defence", g.def_bonus), ("Speed", g.spd_bonus)] {
        if n != 0 {
            fact(hand, what, &format!("{n:+}"));
        }
    }
    fact(hand, "Durability", &format!("{} of {}", g.max_durability, g.base_max_durability));
    for a in &g.affixes {
        hand.spawn(glass::text(a.describe(), 14.0, glass::GOOD));
    }
}

/// How long ago, in the one unit that says it.
fn ago(ms: i64) -> String {
    let mins = ms.max(0) / 60_000;
    match (mins, mins / 60, mins / 1440) {
        (0, ..) => "just now".into(),
        (m, 0, _) => format!("{m} min ago"),
        (_, h, 0) => format!("{h} h ago"),
        (_, _, d) => format!("{d} d ago"),
    }
}

fn did(e: &Entry) -> String {
    if let Some(paid) = e.bounty {
        return match (e.way, e.kind.as_str()) {
            (Way::Take, _) => format!("set aside {} chits for a bounty", e.amount),
            (Way::Put, "chits") => format!("got {} chits back from a bounty", e.amount),
            (Way::Put, kind) => format!("brought {} {} for {paid} chits", e.amount, display_name(kind)),
        };
    }
    let word = if e.way == Way::Put { "put in" } else { "took" };
    match (&e.name, e.kind.as_str()) {
        (Some(name), _) => format!("{word} {name}"),
        (None, "chits") => format!("{word} {} chits", e.amount),
        (None, kind) => format!("{word} {} {}", e.amount, display_name(kind)),
    }
}

pub(crate) fn ledger(main: &mut ChildSpawnerCommands, s: &Shelves, now: i64) {
    let Some(held) = &s.held else {
        main.spawn(glass::text("Opening the ledger...", 18.0, glass::DIM));
        return;
    };
    heading(main, "Who moved what", None, None);
    if held.log.is_empty() {
        main.spawn(glass::text("Nothing has been moved yet.", 14.0, glass::DIM));
    }
    for e in &held.log {
        main.spawn(glass::slim_row(false)).with_children(|r| {
            r.spawn(glass::text(e.who.clone(), 14.0, glass::TITLE));
            r.spawn(glass::text(did(e), 14.0, if e.way == Way::Put { glass::GOOD } else { glass::TEXT }));
            grow(r);
            r.spawn(glass::text(ago(now - e.at), 14.0, glass::DIM));
        });
    }
    if !s.whole && !held.log.is_empty() {
        main.spawn((Button, Press::Older, glass::row_chip(false))).with_child(glass::text("Show older", 14.0, glass::TEXT));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use meld_proto::guilds::Share;

    fn shelves(left: Option<Share>) -> (Shelves, InventoryData) {
        let held = GuildHeld { chits: 500, items: vec![("wood".into(), 30)], places: 9, left, ..default() };
        let inv = InventoryData { chits: 70, materials: vec![("ash".into(), 3)], ..default() };
        (Shelves { held: Some(held), ..default() }, inv)
    }

    #[test]
    fn a_count_never_passes_what_is_there_or_what_is_left_of_the_day() {
        let (mut s, inv) = shelves(Some(Share { chits: 40, items: 12 }));
        s.pick(Way::Take, What::Item("wood".into()));
        s.step(10, &inv);
        assert_eq!(s.count, 10);
        s.step(10, &inv);
        assert_eq!(s.count, 12);
        s.step(-100, &inv);
        assert_eq!(s.count, 1);
        s.pick(Way::Take, What::Chits);
        assert_eq!(s.order(&inv).unwrap().goods, Goods::Chits { amount: 40 });
        s.pick(Way::Put, What::Chits);
        assert_eq!(s.order(&inv).unwrap(), Move { way: Way::Put, goods: Goods::Chits { amount: 70 } });
        s.pick(Way::Put, What::Item("ash".into()));
        s.step(i64::MAX, &inv);
        assert_eq!(s.count, 3);
    }

    #[test]
    fn a_page_of_the_ledger_asked_for_twice_is_there_once() {
        let line = |id: &str| Entry {
            id: id.into(),
            who: "anna".into(),
            way: Way::Put,
            kind: "chits".into(),
            name: None,
            amount: 5,
            chits_after: 0,
            at: 0,
            bounty: None,
        };
        let (mut s, _) = shelves(None);
        for _ in 0..2 {
            s.older(vec![line("b"), line("a")]);
        }
        assert_eq!(s.held.unwrap().log.len(), 2);
    }

    #[test]
    fn nothing_is_sent_for_what_is_gone_or_spent() {
        let (mut s, inv) = shelves(Some(Share::default()));
        assert!(s.order(&inv).is_none());
        s.pick(Way::Take, What::Item("wood".into()));
        assert!(s.order(&inv).is_none(), "nothing is left of today");
        s.pick(Way::Put, What::Gear("gone".into()));
        assert!(s.order(&inv).is_none());
        s.pick(Way::Put, What::Gear("gone".into()));
        assert!(s.picked.is_none(), "a second press puts it back");
    }

    #[test]
    fn a_line_says_how_long_ago() {
        let min = 60_000;
        assert_eq!([0, 5 * min, 130 * min, 3000 * min].map(ago), ["just now", "5 min ago", "2 h ago", "2 d ago"]);
    }
}
