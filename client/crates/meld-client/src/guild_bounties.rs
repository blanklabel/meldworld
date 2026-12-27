//! The Charterhouse's bounties (SOC-9): what the guild pays its members to bring.

use bevy::prelude::*;
use bevy::ui_widgets::Button;

use meld_client::glass;
use meld_client::net::GuildHeld;
use meld_proto::guilds::{Bounty, Deal, Rank, Right, BOUNTY_MOST, BOUNTY_PAY_MOST};
use meld_proto::materials::{MaterialClass, MATERIALS};

use crate::counter_panel::heading;
use crate::guild_house::{fact, grow, now, Press};
use crate::icons::{display_name, spawn_icon};
use crate::world_render::WorldAssets;
use crate::InventoryData;

const TILE: f32 = 104.0;

#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum Key {
    Pick(String),
    /// Start writing a new one, or stop.
    New,
    Kind(&'static str),
    Count(i32),
    Pay(i64),
    Post,
    Bring,
    End,
}

#[derive(Default)]
pub(crate) struct Board {
    /// The id of the bounty in hand.
    picked: Option<String>,
    writing: Option<Draft>,
    count: i32,
}

struct Draft {
    kind: Option<&'static str>,
    amount: i32,
    pay: i64,
    /// Sent to the server, which has not answered yet.
    sent: bool,
}

fn step(from: i64, by: i64, most: i64) -> i64 {
    let from = if from == 1 && by > 1 { 0 } else { from };
    from.saturating_add(by).min(most).max(1)
}

fn have(inv: &InventoryData, kind: &str) -> i32 {
    inv.materials.iter().find(|(k, _)| k == kind).map_or(0, |(_, n)| *n)
}

/// Those that have not run out. The server gives their chits back when next asked.
pub(crate) fn standing(all: &[Bounty], now: i64) -> impl Iterator<Item = &Bounty> {
    all.iter().filter(move |b| b.ends_at > now)
}

impl Draft {
    /// Why it cannot be posted yet.
    fn lacks(&self, held: Option<&GuildHeld>) -> Option<String> {
        let Some(held) = held else { return Some("Opening the storeroom...".into()) };
        let cost = self.cost();
        if self.sent {
            Some("Posting it...".into())
        } else if self.kind.is_none() {
            Some("Pick what the guild wants.".into())
        } else if cost > held.chits {
            Some(format!("The guild has {} chits in storage.", held.chits))
        } else {
            held.left.filter(|l| cost > l.chits).map(|l| format!("Your rank can use {} more chits today.", l.chits))
        }
    }

    fn cost(&self) -> i64 {
        i64::from(self.amount) * self.pay
    }
}

impl Board {
    fn in_hand<'a>(&self, all: &'a [Bounty]) -> Option<&'a Bounty> {
        standing(all, now()).find(|b| self.picked.as_ref() == Some(&b.id))
    }

    /// The server has answered what was sent. One it would not post is kept as it was written.
    pub(crate) fn answered(&mut self, done: bool) {
        if done {
            self.writing.take_if(|d| d.sent);
        } else if let Some(d) = &mut self.writing {
            d.sent = false;
        }
    }

    /// Do what was pressed; what comes back is for the server.
    pub(crate) fn press(&mut self, key: Key, all: &[Bounty], held: Option<&GuildHeld>, inv: &InventoryData) -> Option<Deal> {
        let most = self.in_hand(all).map_or(0, |b| b.wanted().min(have(inv, &b.kind)));
        match key {
            Key::Pick(id) => {
                let same = self.picked.as_ref() == Some(&id);
                *self = Board { picked: (!same).then_some(id), ..default() };
                self.count = self.in_hand(all).map_or(1, |b| b.wanted().min(have(inv, &b.kind)).max(1));
            }
            Key::New => {
                let writing = self.writing.is_none().then_some(Draft { kind: None, amount: 20, pay: 5, sent: false });
                *self = Board { writing, ..default() };
            }
            Key::Kind(k) => {
                if let Some(d) = &mut self.writing {
                    d.kind = Some(k);
                }
            }
            Key::Count(by) => match &mut self.writing {
                Some(d) => d.amount = step(d.amount.into(), by.into(), BOUNTY_MOST.into()) as i32,
                None => self.count = step(self.count.into(), by.into(), most.into()) as i32,
            },
            Key::Pay(by) => {
                if let Some(d) = &mut self.writing {
                    d.pay = step(d.pay, by, BOUNTY_PAY_MOST);
                }
            }
            Key::Post => {
                let d = self.writing.as_mut().filter(|d| d.lacks(held).is_none())?;
                d.sent = true;
                return Some(Deal::Post { kind: d.kind?.into(), amount: d.amount, pay: d.pay });
            }
            Key::Bring => {
                let id = self.in_hand(all)?.id.clone();
                let amount = self.count.min(most);
                return (amount > 0).then(|| {
                    self.count = 1;
                    Deal::Bring { id, amount }
                });
            }
            Key::End => return Some(Deal::End { id: self.picked.take()? }),
        }
        None
    }
}

/// What a member is told when these were not there before.
pub(crate) fn news(was: &[Bounty], is: &[Bounty]) -> Vec<String> {
    is.iter()
        .filter(|b| !was.iter().any(|w| w.id == b.id))
        .map(|b| format!("{} wants {} {} for the guild, {} chits each. Bring them to The Charterhouse.", b.by, b.amount, display_name(&b.kind), b.pay))
        .collect()
}

fn left(ms: i64) -> String {
    let mins = ms.max(0) / 60_000;
    match (mins / 60, mins / 1440) {
        (0, _) => format!("{} min left", mins.max(1)),
        (h, 0) => format!("{h} h left"),
        (_, d) => format!("{d} d left"),
    }
}

pub(crate) fn board(main: &mut ChildSpawnerCommands, b: &Board, all: &[Bounty], rank: Rank, inv: &InventoryData, wa: Option<&WorldAssets>) {
    if let Some(d) = &b.writing {
        return wants(main, d, wa);
    }
    heading(main, "The guild pays for", None, None);
    let now = now();
    if standing(all, now).next().is_none() {
        let word = if rank.may(Right::Post) { "Nothing just now. Post what your guild needs." } else { "Nothing just now. Officers post what the guild needs." };
        main.spawn(glass::text(word, 14.0, glass::DIM));
    }
    for o in standing(all, now) {
        let on = b.picked.as_ref() == Some(&o.id);
        main.spawn((Button, Press::Bounty(Key::Pick(o.id.clone())), glass::row_chip(on))).with_children(|r| {
            spawn_icon(r, wa, &o.kind, 32.0);
            r.spawn(glass::text(display_name(&o.kind), 18.0, if on { glass::TITLE } else { glass::TEXT }));
            r.spawn(glass::text(format!("{} of {}", o.brought, o.amount), 14.0, glass::DIM));
            let mine = have(inv, &o.kind);
            if mine > 0 {
                r.spawn(glass::text(format!("you have {mine}"), 14.0, glass::GOOD));
            }
            grow(r);
            r.spawn(glass::text(left(o.ends_at - now), 14.0, glass::DIM));
            spawn_icon(r, wa, "chits", 22.0);
            r.spawn(glass::text(format!("{} each", o.pay), 14.0, glass::TITLE));
        });
    }
    if rank.may(Right::Post) {
        main.spawn((Button, Press::Bounty(Key::New), glass::row_chip(false))).with_child(glass::text("Post a bounty", 18.0, glass::TEXT));
    }
}

fn wants(main: &mut ChildSpawnerCommands, d: &Draft, wa: Option<&WorldAssets>) {
    for (class, name) in [
        (MaterialClass::Ore, "Ore"),
        (MaterialClass::Reagent, "Herbs and reagents"),
        (MaterialClass::Wood, "Wood"),
        (MaterialClass::Stone, "Stone"),
        (MaterialClass::Refined, "Refined"),
        (MaterialClass::Trophy, "From creatures"),
    ] {
        heading(main, name, None, None);
        main.spawn(Node { flex_wrap: FlexWrap::Wrap, column_gap: Val::Px(6.0), row_gap: Val::Px(6.0), flex_shrink: 0.0, ..default() }).with_children(|line| {
            for m in MATERIALS.iter().filter(|m| m.class == class) {
                line.spawn((Button, Press::Bounty(Key::Kind(m.key)), glass::tile(d.kind == Some(m.key), TILE))).with_children(|t| {
                    spawn_icon(t, wa, m.key, 48.0);
                    t.spawn((glass::text(display_name(m.key), 14.0, glass::TEXT), TextLayout::justify(Justify::Center)));
                });
            }
        });
    }
}

fn steps<const N: usize>(hand: &mut ChildSpawnerCommands, keys: [(String, Key); N]) {
    hand.spawn(Node { align_items: AlignItems::Center, column_gap: Val::Px(6.0), flex_shrink: 0.0, ..default() }).with_children(|r| {
        for (word, key) in keys {
            r.spawn((Button, Press::Bounty(key), glass::chip_sized(false, Val::Px(0.0)))).with_child(glass::text(word, 14.0, glass::TEXT));
        }
    });
}

fn thing(hand: &mut ChildSpawnerCommands, kind: &str, wa: Option<&WorldAssets>) {
    hand.spawn(Node { align_items: AlignItems::Center, column_gap: Val::Px(10.0), flex_shrink: 0.0, ..default() }).with_children(|r| {
        spawn_icon(r, wa, kind, 48.0);
        r.spawn(glass::text(display_name(kind), 20.0, glass::TITLE));
    });
}

fn commit(hand: &mut ChildSpawnerCommands, word: String, key: Key, why_not: Option<String>) {
    let ink = if why_not.is_none() { glass::TITLE } else { glass::DIM };
    hand.spawn((Button, Press::Bounty(key), glass::row_chip(why_not.is_none()))).with_child(glass::text(word, 18.0, ink));
    if let Some(why) = why_not {
        hand.spawn(glass::text(why, 14.0, glass::DIM));
    }
}

pub(crate) fn in_hand(
    hand: &mut ChildSpawnerCommands,
    b: &Board,
    all: &[Bounty],
    rank: Rank,
    held: Option<&GuildHeld>,
    inv: &InventoryData,
    wa: Option<&WorldAssets>,
) {
    if let Some(d) = &b.writing {
        match d.kind {
            Some(k) => thing(hand, k, wa),
            None => drop(hand.spawn(glass::text("A new bounty", 20.0, glass::TITLE))),
        }
        fact(hand, "How many", &d.amount.to_string());
        steps(hand, [-10, -1, 1, 10, 100].map(|n| (format!("{n:+}"), Key::Count(n))));
        fact(hand, "Chits for each", &d.pay.to_string());
        steps(hand, [-10, -1, 1, 10, 100].map(|n| (format!("{n:+}"), Key::Pay(n))));
        hand.spawn(glass::text("The chits are set aside from storage now. What nobody earns comes back.", 14.0, glass::DIM));
        grow(hand);
        hand.spawn((Button, Press::Bounty(Key::New), glass::row_chip(false))).with_child(glass::text("Never mind", 14.0, glass::TEXT));
        commit(hand, format!("Post it for {} chits", d.cost()), Key::Post, d.lacks(held));
        return;
    }
    let Some(o) = b.in_hand(all) else {
        hand.spawn(glass::text("Bring what the guild wants and it pays you there and then. It goes into the guild's storage.", 14.0, glass::DIM));
        return;
    };
    thing(hand, &o.kind, wa);
    fact(hand, "Wanted", &format!("{} more", o.wanted()));
    fact(hand, "Pays", &format!("{} chits each", o.pay));
    fact(hand, "Posted by", &o.by);
    let mine = have(inv, &o.kind);
    fact(hand, "You have", &mine.to_string());
    grow(hand);
    if rank.may(Right::Post) {
        hand.spawn((Button, Press::Bounty(Key::End), glass::chip(false)))
            .with_child(glass::text(format!("End it, {} chits go back", i64::from(o.wanted()) * o.pay), 14.0, glass::TEXT));
    }
    let most = o.wanted().min(mine);
    if most == 0 {
        return commit(hand, "Bring some".into(), Key::Bring, Some("You have none in your Vault.".into()));
    }
    let count = b.count.min(most);
    let mut keys = [-10, -1, 1, 10].map(|n| (format!("{n:+}"), Key::Count(n))).to_vec();
    keys.push(("All".into(), Key::Count(most)));
    if let Ok(keys) = <[_; 5]>::try_from(keys) {
        steps(hand, keys);
    }
    commit(hand, format!("Bring {count} for {} chits", i64::from(count) * o.pay), Key::Bring, None);
}

#[cfg(test)]
mod tests {
    use super::*;
    use meld_proto::guilds::Share;

    fn bounty(id: &str, brought: i32) -> Bounty {
        Bounty { id: id.into(), by: "anna".into(), kind: "bloom_herb".into(), amount: 30, brought, pay: 4, ends_at: i64::MAX }
    }

    fn with(n: i32) -> InventoryData {
        InventoryData { materials: vec![("bloom_herb".into(), n)], ..default() }
    }

    #[test]
    fn it_offers_all_you_can_bring_and_never_more() {
        let (all, inv) = ([bounty("a", 18)], with(50));
        let mut b = Board::default();
        assert_eq!(b.press(Key::Pick("a".into()), &all, None, &inv), None);
        assert_eq!(b.count, 12, "what is still wanted");
        b.press(Key::Count(10), &all, None, &inv);
        assert_eq!(b.press(Key::Bring, &all, None, &inv), Some(Deal::Bring { id: "a".into(), amount: 12 }));
        assert_eq!(b.press(Key::Bring, &all, None, &with(0)), None);

        let mut b = Board::default();
        b.press(Key::Pick("a".into()), &all, None, &with(3));
        assert_eq!(b.count, 3, "what you have");
    }

    #[test]
    fn a_bounty_is_posted_only_with_the_chits_for_it() {
        let held = |chits, left| GuildHeld { chits, left, ..default() };
        let inv = with(0);
        let mut b = Board::default();
        b.press(Key::New, &[], None, &inv);
        let rich = held(1000, None);
        assert_eq!(b.press(Key::Post, &[], Some(&rich), &inv), None, "nothing is picked");
        b.press(Key::Kind("bloom_herb"), &[], None, &inv);
        for poor in [held(99, None), held(1000, Some(Share { chits: 99, items: 0 }))] {
            assert_eq!(b.press(Key::Post, &[], Some(&poor), &inv), None);
            assert!(b.writing.is_some(), "what was written is kept");
        }
        let sent = b.press(Key::Post, &[], Some(&rich), &inv);
        assert_eq!(sent, Some(Deal::Post { kind: "bloom_herb".into(), amount: 20, pay: 5 }));
        assert_eq!(b.press(Key::Post, &[], Some(&rich), &inv), None, "it would go up twice");
        b.answered(false);
        b.answered(true);
        assert!(b.writing.is_some(), "a refused one is lost");
        assert_eq!(b.press(Key::Post, &[], Some(&rich), &inv), sent);
        b.answered(true);
        assert!(b.writing.is_none());
    }

    #[test]
    fn only_a_new_bounty_is_news() {
        let (old, new) = (bounty("a", 0), bounty("b", 0));
        let said = news(std::slice::from_ref(&old), &[bounty("a", 9), new]);
        assert_eq!(said.len(), 1);
        assert!(said[0].starts_with("anna wants 30 Bloom Herb"), "{}", said[0]);
        assert!(news(&[old], &[]).is_empty());
    }

    #[test]
    fn every_material_can_be_asked_for() {
        let shown = [
            MaterialClass::Ore,
            MaterialClass::Reagent,
            MaterialClass::Wood,
            MaterialClass::Stone,
            MaterialClass::Refined,
            MaterialClass::Trophy,
        ];
        for m in MATERIALS {
            assert!(shown.contains(&m.class), "{} is on no shelf", m.key);
        }
    }

    #[test]
    fn it_says_how_long_is_left() {
        let min = 60_000;
        assert_eq!([0, 5 * min, 130 * min, 3000 * min].map(left), ["1 min left", "5 min left", "2 h left", "2 d left"]);
    }
}
