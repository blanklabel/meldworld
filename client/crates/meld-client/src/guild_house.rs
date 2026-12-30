//! The Charterhouse (SOC-2): every guild there is, and your own.

use std::collections::HashSet;

use bevy::input::keyboard::{Key, KeyboardFocusLost, KeyboardInput};
use bevy::input::InputSystems;
use bevy::prelude::*;
use bevy::ui::Pressed;
use bevy::ui_widgets::Button;

use meld_client::glass;
use meld_client::net::{GuildEvent, Place};
use meld_proto::flags::{Flag, Part};
use meld_proto::guilds::{
    is_valid_name, is_valid_tag, tidy_name, Act, Growth, Joining, Listing, Rank, Registry, Right, Way, LEDGER_PAGE, MOTTO_MAX, NAME_MAX, TAG_MAX,
};
use meld_proto::limits::USERNAME_MAX;
use meld_proto::realtime::guild::{Member, Pending, View};

use crate::counter_panel::{heading, plaque, stage};
use crate::guild_bounties::{self, Board};
use crate::guild_flags::flag;
use crate::guild_stores::{self, Shelves, What};
use crate::icons::{spawn_icon, Art};
use crate::world_render::WorldAssets;
use crate::{CityRoot, CityUi, InventoryData, NetRes, Session};

const KEEPER: &str = "npc_soldier_captain";

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub(crate) enum Page {
    #[default]
    Mine,
    Stores,
    Bounties,
    Ledger,
    Guilds,
    Found,
    Flag,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Field {
    Name,
    Tag,
    Invite,
    Motto,
}

#[derive(Resource, Default)]
pub(crate) struct GuildHouse {
    pub(crate) mine: Option<View>,
    asks: Vec<Pending>,
    registry: Option<Registry>,
    page: Page,
    /// A guild's id or a player's name, whichever the page lists.
    picked: Option<String>,
    field: Option<Field>,
    name: String,
    tag: String,
    invite: String,
    motto: String,
    /// What was pressed once and wants pressing again, being hard to take back.
    sure: Option<Act>,
    said: String,
    open: bool,
    edition: u64,
    /// Keys that went into the house and have not come up yet, which the town must not hear.
    down: HashSet<KeyCode>,
    /// The server has said once where this player stands, so what it says next is news.
    heard: bool,
    stores: Shelves,
    board: Board,
    /// The flag being made, on its page.
    sewn: Option<Flag>,
}

impl GuildHouse {
    /// Whether what is being typed could hold the key that opens the chat.
    pub(crate) fn is_writing(&self) -> bool {
        self.open && self.field == Some(Field::Motto)
    }

    #[cfg(test)]
    pub(crate) fn writing_a_motto() -> Self {
        GuildHouse { open: true, field: Some(Field::Motto), ..default() }
    }

    fn page(&self) -> Page {
        match (self.page, &self.mine) {
            (Page::Mine | Page::Stores | Page::Bounties | Page::Ledger | Page::Flag, None) => Page::Guilds,
            (Page::Found, Some(_)) => Page::Mine,
            (p, _) => p,
        }
    }

    fn turn(&mut self, page: Page) {
        self.page = page;
        self.picked = None;
        self.sure = None;
        self.sewn = None;
        self.board = Board::default();
        self.said.clear();
        self.field = (page == Page::Found).then_some(Field::Name);
        self.edition += 1;
    }

    fn typed(&self, f: Field) -> &str {
        match f {
            Field::Name => &self.name,
            Field::Tag => &self.tag,
            Field::Invite => &self.invite,
            Field::Motto => &self.motto,
        }
    }

    fn write(&mut self, f: Field, typed: &str) {
        let (into, most) = match f {
            Field::Name => (&mut self.name, NAME_MAX),
            Field::Tag => (&mut self.tag, TAG_MAX),
            Field::Invite => (&mut self.invite, USERNAME_MAX),
            Field::Motto => (&mut self.motto, MOTTO_MAX),
        };
        for c in typed.chars().filter(|c| !c.is_control()) {
            let fits = match f {
                Field::Name => c.is_ascii_alphanumeric() || c == ' ',
                Field::Tag => c.is_ascii_alphanumeric(),
                Field::Invite => c != ' ',
                Field::Motto => true,
            };
            if fits && into.chars().count() < most {
                into.push(if f == Field::Tag { c.to_ascii_uppercase() } else { c });
            }
        }
    }

    fn rub_out(&mut self) {
        match self.field {
            Some(Field::Name) => drop(self.name.pop()),
            Some(Field::Tag) => drop(self.tag.pop()),
            Some(Field::Invite) => drop(self.invite.pop()),
            Some(Field::Motto) => drop(self.motto.pop()),
            None => {}
        }
    }

    /// What [Tab] goes to next.
    fn next_field(&self) -> Option<Field> {
        match self.field? {
            Field::Name => Some(Field::Tag),
            Field::Tag => Some(Field::Name),
            f => Some(f),
        }
    }

    /// Why a guild cannot be started yet.
    fn lacks(&self, chits: i64) -> Option<String> {
        let cost = self.registry.as_ref().map_or(0, |r| r.founding_cost);
        if !is_valid_name(&tidy_name(&self.name)) {
            return Some("A name is 3 to 24 letters and numbers.".into());
        }
        if !is_valid_tag(&self.tag) {
            return Some("A tag is 2 to 5 letters and numbers.".into());
        }
        (chits < cost).then(|| format!("It costs {cost} chits. You have {chits}."))
    }
}

/// What can be done about a guild by somebody who is not in one.
fn ways_in(g: &Listing, asks: &[Pending], full: bool) -> Vec<(&'static str, Act)> {
    match asks.iter().find(|a| a.id == g.id) {
        Some(a) if a.invited_by.is_some() => vec![("Join", Act::Join), ("Say no", Act::Leave)],
        Some(_) => vec![("Stop asking", Act::Leave)],
        None if full => Vec::new(),
        None => match g.joining {
            Joining::Open => vec![("Join", Act::Join)],
            Joining::Ask => vec![("Ask to join", Act::Join)],
            Joining::Closed => Vec::new(),
        },
    }
}

/// What `mine` may do about a member. The server holds the same rule (`Guild::act`).
fn over(mine: Rank, them: &Member) -> Vec<(String, Act)> {
    let username = them.username.clone();
    let mut out = Vec::new();
    if mine.may(Right::Manage) && them.rank > mine {
        for (up, word) in [(true, "Promote"), (false, "Demote")] {
            if let Some(rank) = them.rank.next(up).filter(|r| *r > mine) {
                out.push((format!("{word} to {}", rank.title()), Act::SetRank { username: username.clone(), rank }));
            }
        }
        if mine.may(Right::Own) {
            out.push(("Make leader".into(), Act::HandOver { username: username.clone() }));
        }
        out.push(("Put out".into(), Act::Remove { username }));
    }
    out
}

/// Whether an act is asked about before it is done. `mine` is the guild it is about, if you are
/// in it.
fn wants_care(act: &Act, mine: Option<&View>) -> bool {
    match act {
        Act::Leave => mine.is_some(),
        Act::Remove { username } => mine.is_some_and(|g| g.members.iter().any(|m| m.username == *username)),
        Act::Disband | Act::HandOver { .. } => true,
        _ => false,
    }
}

#[derive(Component, Clone)]
pub(crate) enum Press {
    Page(Page),
    Pick(String),
    Write(Field),
    Do(String, Act),
    Invite,
    Motto,
    Found,
    Lift(Way, What),
    Bounty(guild_bounties::Key),
    Count(i64),
    Move,
    Older,
    Sew(Flag),
    Fly,
    Close,
}

#[derive(Component)]
pub(crate) struct HouseRoot(u64);

#[derive(Component)]
struct HouseList;

#[derive(Component)]
struct Typing(Field);

fn hear(net: NonSend<NetRes>, city: Res<CityUi>, mut house: ResMut<GuildHouse>, mut inv: ResMut<InventoryData>, mut chat: ResMut<crate::chat::Chat>, time: Res<Time>) {
    while let Some(ev) = net.0.try_guild() {
        house.edition += 1;
        match ev {
            GuildEvent::Standing(s) => {
                for a in s.asks.iter().filter(|a| !house.asks.contains(a)) {
                    if let Some(by) = &a.invited_by {
                        let word = format!("{by} invites you to join {}. Answer at The Charterhouse.", a.name);
                        chat.note(word, time.elapsed_secs_f64());
                    }
                }
                let unheard_of = |a: &Pending| house.registry.as_ref().is_some_and(|r| r.guilds.iter().all(|g| g.id != a.id));
                if city.guild_open && s.asks.iter().any(unheard_of) {
                    net.0.fetch_guilds();
                }
                if let (Some(was), Some(g), true) = (&house.mine, &s.guild, house.stores.held.is_some()) {
                    if was.id == g.id && (was.rank, was.growth.level) != (g.rank, g.growth.level) {
                        net.0.fetch_guild_stores(&g.id, None);
                    }
                }
                let joined = s.guild.is_some() && house.mine.is_none();
                let left = s.guild.is_none() && house.mine.is_some();
                if let (true, Some(g)) = (joined && house.heard, &s.guild) {
                    chat.note(format!("You are in {} now. /o talks to your guild.", g.name), time.elapsed_secs_f64());
                } else if left {
                    chat.note("You are not in a guild any more.", time.elapsed_secs_f64());
                }
                if let (Some(was), Some(g)) = (&house.mine, &s.guild) {
                    if was.id == g.id && g.growth.level > was.growth.level {
                        let Growth { level, max_members, places, .. } = g.growth;
                        let word = format!("{} is level {level} now! Room for {max_members} members and {places} things in storage.", g.name);
                        chat.note(word, time.elapsed_secs_f64());
                    }
                }
                if let Some(g) = &s.guild {
                    let same = house.mine.as_ref().filter(|was| was.id == g.id);
                    if let (Some(was), true) = (same, house.heard) {
                        for word in guild_bounties::news(&was.bounties, &g.bounties) {
                            chat.note(word, time.elapsed_secs_f64());
                        }
                    } else if !g.bounties.is_empty() {
                        chat.note("Your guild has bounties up. See them at The Charterhouse.", time.elapsed_secs_f64());
                    }
                }
                house.heard = true;
                chat.guilded = s.guild.is_some();
                house.mine = s.guild;
                house.asks = s.asks;
                if joined || left {
                    house.stores = Shelves::default();
                    house.turn(Page::Mine);
                    if city.guild_open {
                        net.0.fetch_guilds();
                        inv.loaded = false;
                        net.0.fetch_inventory();
                    }
                }
            }
            GuildEvent::Registry(r) => house.registry = Some(r),
            GuildEvent::Refused(why) => {
                house.board.answered(false);
                house.said = why;
            }
            GuildEvent::Stores(held) => {
                house.stores.whole = held.log.len() < LEDGER_PAGE;
                house.stores.held = Some(held);
            }
            GuildEvent::Older(lines) => house.stores.older(lines),
            GuildEvent::Moved => {
                house.board.answered(true);
                net.0.fetch_inventory();
            }
        }
    }
}

fn open_and_shut(city: Res<CityUi>, net: NonSend<NetRes>, mut house: ResMut<GuildHouse>) {
    if city.guild_open == house.open {
        return;
    }
    house.open = city.guild_open;
    if house.open {
        net.0.fetch_guilds();
        house.turn(Page::Mine);
    }
    house.field = house.field.filter(|_| city.guild_open);
}

fn press(house: &mut GuildHouse, city: &mut CityUi, net: &NetRes, inv: &InventoryData, what: Press) {
    house.edition += 1;
    let was_sure = house.sure.take();
    let mine = house.mine.as_ref().map(|g| g.id.clone());
    match what {
        Press::Page(p) => {
            house.turn(p);
            if let (Page::Stores | Page::Bounties | Page::Ledger, Some(id)) = (p, mine) {
                net.0.fetch_guild_stores(&id, None);
            }
        }
        Press::Lift(way, what) => {
            house.said.clear();
            house.stores.pick(way, what);
        }
        Press::Bounty(key) => {
            house.said.clear();
            let GuildHouse { board, mine: guild, stores, .. } = house;
            let up = guild.as_ref().map_or(&[][..], |g| &g.bounties);
            let deal = board.press(key, up, stores.held.as_ref(), inv);
            if let (Some(id), Some(deal)) = (mine, deal) {
                net.0.deal_with_guild(id, deal);
            }
        }
        Press::Count(by) => house.stores.step(by, inv),
        Press::Move => {
            if let (Some(id), Some(order)) = (mine, house.stores.order(inv)) {
                house.said.clear();
                house.stores.picked = None;
                net.0.move_guild_goods(id, order);
            }
        }
        Press::Sew(flag) => {
            house.said.clear();
            house.sewn = Some(flag);
        }
        Press::Fly => {
            if let (Some(id), Some(flag)) = (mine, house.sewn) {
                house.turn(Page::Mine);
                net.0.act_on_guild(id, Act::Flag { flag });
            }
        }
        Press::Older => {
            let last = house.stores.held.as_ref().and_then(|h| h.log.last()).map(|e| e.id.clone());
            if let (Some(id), Some(last)) = (mine, last) {
                net.0.fetch_guild_stores(&id, Some(last));
            }
        }
        Press::Pick(who) => {
            house.picked = (house.picked.as_ref() != Some(&who)).then_some(who);
            house.field = None;
            house.said.clear();
        }
        Press::Write(f) => {
            if f == Field::Motto && house.field != Some(f) {
                house.motto = house.mine.as_ref().map(|g| g.motto.clone()).unwrap_or_default();
            }
            house.field = Some(f);
        }
        Press::Do(guild, act) => {
            let about = house.mine.as_ref().filter(|g| g.id == guild);
            if wants_care(&act, about) && was_sure.as_ref() != Some(&act) {
                house.sure = Some(act);
                return;
            }
            if matches!(act, Act::Remove { .. } | Act::Admit { .. }) {
                house.picked = None;
            }
            house.said.clear();
            net.0.act_on_guild(guild, act);
        }
        Press::Invite => {
            let username = std::mem::take(&mut house.invite);
            if let (Some(id), false) = (mine, username.is_empty()) {
                house.said.clear();
                net.0.act_on_guild(id, Act::Invite { username });
            }
        }
        Press::Motto => {
            house.field = None;
            if let Some(id) = mine {
                net.0.act_on_guild(id, Act::Motto { text: std::mem::take(&mut house.motto) });
            }
        }
        Press::Found => {
            if house.lacks(inv.chits).is_none() {
                house.said.clear();
                net.0.found_guild(tidy_name(&house.name), house.tag.clone());
            }
        }
        Press::Close => city.close_counters(),
    }
}

fn click(
    pressed: Query<&Press, Added<Pressed>>,
    net: NonSend<NetRes>,
    inv: Res<InventoryData>,
    mut house: ResMut<GuildHouse>,
    mut city: ResMut<CityUi>,
) {
    for what in &pressed {
        press(&mut house, &mut city, &net, &inv, what.clone());
    }
}

/// While the house is open the keyboard is its own, so no letter of a guild's name walks the
/// town or starts a dive.
#[allow(clippy::too_many_arguments)]
fn take_the_keyboard(
    mut pressed: MessageReader<KeyboardInput>,
    mut unfocused: MessageReader<KeyboardFocusLost>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    chat: Res<crate::chat::Chat>,
    net: NonSend<NetRes>,
    inv: Res<InventoryData>,
    mut house: ResMut<GuildHouse>,
    mut city: ResMut<CityUi>,
) {
    if chat.is_open() {
        pressed.clear();
        return;
    }
    if unfocused.read().next().is_some() && !house.down.is_empty() {
        house.down.clear();
    }
    let was_open = city.guild_open;
    for ev in pressed.read() {
        if !ev.state.is_pressed() {
            if house.down.contains(&ev.key_code) {
                house.down.remove(&ev.key_code);
            }
            continue;
        }
        if !city.guild_open {
            continue;
        }
        house.down.insert(ev.key_code);
        let writing = house.field;
        match (&ev.logical_key, writing) {
            (Key::Escape, Some(f)) if f != Field::Name && f != Field::Tag => {
                house.field = None;
                house.edition += 1;
            }
            (Key::Escape, _) => city.close_counters(),
            (Key::Enter, Some(Field::Name)) => {
                house.field = Some(Field::Tag);
                house.edition += 1;
            }
            (Key::Enter, Some(f)) => {
                let what = match f {
                    Field::Invite => Press::Invite,
                    Field::Motto => Press::Motto,
                    Field::Name | Field::Tag => Press::Found,
                };
                press(&mut house, &mut city, &net, &inv, what);
            }
            (Key::Tab, Some(_)) => {
                house.field = house.next_field();
                house.edition += 1;
            }
            (Key::Backspace, Some(_)) => house.rub_out(),
            (Key::Space, Some(f)) => house.write(f, " "),
            (Key::Character(c), Some(f)) => house.write(f, c),
            (Key::Character(c), None) if c.eq_ignore_ascii_case("e") && !ev.repeat => city.close_counters(),
            _ => {}
        }
    }
    if city.guild_open || was_open {
        keys.reset_all();
    } else {
        for k in &house.down {
            keys.reset(*k);
        }
    }
}

fn draw(
    mut commands: Commands,
    house: Res<GuildHouse>,
    city: Res<CityUi>,
    inv: Res<InventoryData>,
    session: Res<Session>,
    wa: Option<Res<WorldAssets>>,
    root: Query<Entity, With<CityRoot>>,
    drawn: Query<(Entity, &HouseRoot)>,
    list: Query<&ScrollPosition, With<HouseList>>,
    mut was_on: Local<Option<Page>>,
) {
    let open = city.guild_open && !session.entered;
    let gear: Vec<_> = inv.gear.iter().map(|g| (&g.gear_id, g.equipped_hero_slot)).collect();
    let key = glass::redraw_key(&(house.edition, inv.chits, &inv.materials, gear, inv.loaded, wa.is_some(), house.lacks(inv.chits)));
    match drawn.single() {
        Ok((_, was)) if open && was.0 == key => return,
        Err(_) if !open => return,
        _ => {}
    }
    for (e, _) in &drawn {
        commands.entity(e).despawn();
    }
    let page = house.page();
    let scrolled = if *was_on == Some(page) { list.iter().next().cloned().unwrap_or_default() } else { default() };
    *was_on = open.then_some(page);
    let (true, Ok(root)) = (open, root.single()) else { return };
    let wa = wa.as_deref();
    commands.entity(root).with_children(|p| {
        p.spawn((HouseRoot(key), stage())).with_children(|stage| {
            stage.spawn(glass::columns_fixed(Val::Vh(76.0))).with_children(|window| {
                plaque(window, "The Charterhouse");
                window.spawn(glass::column(glass::COL_NAV)).with_children(|side| door(side, &house, page, &inv, wa));
                window.spawn((glass::column(glass::COL_MAIN), HouseList, scrolled)).with_children(|main| {
                    match (page, &house.mine) {
                        (Page::Mine, Some(g)) => roll(main, g, &house, &session.username),
                        (Page::Stores, _) => guild_stores::shelves(main, &house.stores, &inv, wa),
                        (Page::Bounties, Some(g)) => guild_bounties::board(main, &house.board, &g.bounties, g.rank, &inv, wa),
                        (Page::Ledger, _) => guild_stores::ledger(main, &house.stores, now()),
                        (Page::Flag, Some(g)) => loom(main, house.sewn.unwrap_or(g.flag)),
                        (Page::Found, _) => charter(main, &house),
                        _ => registry(main, &house),
                    }
                });
                window.spawn(glass::column(glass::COL_DETAIL)).with_children(|hand| {
                    match (page, &house.mine) {
                        (Page::Mine, Some(g)) => affairs(hand, g, &house, &session.username),
                        (Page::Stores, Some(g)) => guild_stores::in_hand(hand, &house.stores, g.rank, &inv, wa),
                        (Page::Bounties, Some(g)) => {
                            guild_bounties::in_hand(hand, &house.board, &g.bounties, g.rank, house.stores.held.as_ref(), &inv, wa)
                        }
                        (Page::Ledger, _) => guild_stores::rules(hand),
                        (Page::Flag, Some(g)) => hung(hand, g, house.sewn),
                        (Page::Found, _) => terms(hand, &house, inv.chits),
                        _ => one_guild(hand, &house),
                    }
                    if !house.said.is_empty() {
                        hand.spawn(glass::text(house.said.clone(), 14.0, glass::WARN));
                    }
                });
            });
        });
    });
}

pub(crate) fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

fn door(side: &mut ChildSpawnerCommands, house: &GuildHouse, page: Page, inv: &InventoryData, wa: Option<&WorldAssets>) {
    let centre = || Node { width: Val::Percent(100.0), justify_content: JustifyContent::Center, flex_shrink: 0.0, ..default() };
    side.spawn(Node { margin: UiRect::top(Val::Px(18.0)), ..centre() }).with_children(|p| {
        p.spawn(glass::niche(136.0, false)).with_children(|n| Art::Npc(KEEPER).draw(n, wa, 120.0));
    });
    side.spawn(centre()).with_children(|p| {
        p.spawn(glass::tag()).with_children(|t| {
            spawn_icon(t, wa, "chits", 24.0);
            t.spawn(glass::text(if inv.loaded { inv.chits.to_string() } else { "...".into() }, 18.0, glass::INK));
        });
    });
    let pages: &[(Page, &str)] = match house.mine {
        Some(_) => &[(Page::Mine, "My guild"), (Page::Stores, "Storage"), (Page::Bounties, "Bounties"), (Page::Ledger, "Ledger"), (Page::Guilds, "All guilds")],
        None => &[(Page::Guilds, "All guilds"), (Page::Found, "Start one")],
    };
    for (to, name) in pages {
        let on = page == *to;
        side.spawn((Button, Press::Page(*to), glass::row_chip(on))).with_children(|b| {
            b.spawn(glass::text(*name, 18.0, if on { glass::TITLE } else { glass::TEXT }));
            let up = house.mine.as_ref().filter(|_| *to == Page::Bounties).map_or(0, |g| guild_bounties::standing(&g.bounties, now()).count());
            if up > 0 {
                grow(b);
                b.spawn(glass::text(up.to_string(), 14.0, glass::GOOD));
            }
        });
    }
    side.spawn(Node { flex_grow: 1.0, ..default() });
    side.spawn((Button, Press::Close, glass::row_chip(false))).with_children(|b| {
        b.spawn(glass::text("Leave", 18.0, glass::TEXT));
        b.spawn(glass::text("Esc", 14.0, glass::DIM));
    });
}

pub(crate) fn grow(r: &mut ChildSpawnerCommands) {
    r.spawn(Node { flex_grow: 1.0, ..default() });
}

fn registry(main: &mut ChildSpawnerCommands, house: &GuildHouse) {
    let Some(reg) = &house.registry else {
        main.spawn(glass::text("Fetching the register...", 18.0, glass::DIM));
        return;
    };
    let asked = |id: &str| house.asks.iter().find(|a| a.id == id);
    let mut rows: Vec<&Listing> = reg.guilds.iter().collect();
    rows.sort_by_key(|g| asked(&g.id).map_or(2, |a| usize::from(a.invited_by.is_none())));
    if rows.is_empty() {
        main.spawn(glass::text("There are no guilds yet. Yours could be the first.", 18.0, glass::DIM));
    }
    for g in rows {
        let on = house.picked.as_ref() == Some(&g.id);
        main.spawn((Button, Press::Pick(g.id.clone()), glass::row_chip(on))).with_children(|r| {
            r.spawn(flag(g.flag, 1.0));
            r.spawn(glass::tag()).with_child(glass::text(g.tag.clone(), 14.0, glass::INK));
            r.spawn(glass::text(g.name.clone(), 18.0, if on { glass::TITLE } else { glass::TEXT }));
            grow(r);
            match asked(&g.id) {
                Some(a) if a.invited_by.is_some() => drop(r.spawn(glass::text("invites you", 14.0, glass::GOOD))),
                Some(_) => drop(r.spawn(glass::text("you asked", 14.0, glass::DIM))),
                None => {}
            }
            r.spawn(glass::text(format!("level {}", g.level), 14.0, glass::TITLE));
            spawn_icon(r, None, "ui_party", 22.0);
            r.spawn(glass::text(format!("{}/{}", g.members, g.max_members), 14.0, glass::DIM));
        });
    }
}

fn one_guild(hand: &mut ChildSpawnerCommands, house: &GuildHouse) {
    let Some(reg) = &house.registry else { return };
    let Some(g) = house.picked.as_ref().and_then(|id| reg.guilds.iter().find(|g| g.id == *id)) else {
        let word = if house.mine.is_some() { "Pick a guild to read about it." } else { "Pick a guild to join it, or start your own." };
        hand.spawn(glass::text(word, 14.0, glass::DIM));
        return;
    };
    title(hand, &g.name, &g.tag, g.flag);
    motto(hand, &g.motto);
    fact(hand, "Leader", &g.leader);
    fact(hand, "Level", &g.level.to_string());
    fact(hand, "Members", &format!("{} of {}", g.members, g.max_members));
    fact(hand, "Joining", g.joining.words());
    grow(hand);
    if house.mine.is_some() {
        return;
    }
    let full = g.members >= g.max_members;
    let ways = ways_in(g, &house.asks, full);
    if ways.is_empty() {
        let why = if full { "This guild is full." } else { "Only people it invites can join." };
        hand.spawn(glass::text(why, 14.0, glass::DIM));
    }
    for (i, (word, act)) in ways.into_iter().enumerate() {
        hand.spawn((Button, Press::Do(g.id.clone(), act), glass::row_chip(i == 0)))
            .with_child(glass::text(word, 18.0, glass::TITLE));
    }
}

fn charter(main: &mut ChildSpawnerCommands, house: &GuildHouse) {
    main.spawn(glass::text("Start a guild", 20.0, glass::TITLE));
    for (f, name, hint) in [(Field::Name, "Name", "for example The Lantern Company"), (Field::Tag, "Tag", "for example LAMP")] {
        main.spawn(glass::text(name, 18.0, glass::TEXT));
        field(main, house, f, hint);
    }
    main.spawn(glass::text("The tag stands beside your name when you talk.", 14.0, glass::DIM));
    main.spawn(glass::text("[Tab] other box    [Enter] go on    [Esc] leave", 14.0, glass::DIM));
}

fn terms(hand: &mut ChildSpawnerCommands, house: &GuildHouse, chits: i64) {
    let Some(reg) = &house.registry else { return };
    hand.spawn(glass::paper(Val::Percent(100.0))).with_children(|p| {
        p.spawn(glass::text("You will lead it, and choose how people join.", 14.0, glass::INK));
        p.spawn(glass::text(format!("It holds {} people at first, and more as it grows.", reg.max_members), 14.0, glass::INK));
    });
    grow(hand);
    let lacks = house.lacks(chits);
    let ink = if lacks.is_none() { glass::TITLE } else { glass::DIM };
    hand.spawn((Button, Press::Found, glass::row_chip(lacks.is_none()))).with_children(|b| {
        b.spawn(glass::text("Start it", 18.0, ink));
        grow(b);
        spawn_icon(b, None, "chits", 22.0);
        b.spawn(glass::text(reg.founding_cost.to_string(), 18.0, ink));
    });
    if let Some(why) = lacks {
        hand.spawn(glass::text(why, 14.0, glass::DIM));
    }
}

fn roll(main: &mut ChildSpawnerCommands, g: &View, house: &GuildHouse, me: &str) {
    let (asked, invited): (Vec<_>, Vec<_>) = g.asks.iter().partition(|a| a.invited_by.is_none());
    if !asked.is_empty() {
        heading(main, "Asking to join", None, None);
        for a in asked {
            main.spawn(glass::row_chip(false)).with_children(|r| {
                r.spawn(glass::text(a.username.clone(), 18.0, glass::TEXT));
                grow(r);
                if g.rank.may(Right::Admit) {
                    let username = a.username.clone();
                    for (word, act) in [("Let in", Act::Admit { username: username.clone() }), ("Say no", Act::Remove { username })] {
                        small(r, &g.id, word, act);
                    }
                }
            });
        }
    }
    let online = g.members.iter().filter(|m| m.place != Place::Offline).count();
    heading(main, &format!("Members, {} of {}, {online} online", g.members.len(), g.growth.max_members), None, None);
    let mut members: Vec<&Member> = g.members.iter().collect();
    members.sort_by_key(|m| (m.place == Place::Offline, m.rank));
    for m in members {
        let on = house.picked.as_ref() == Some(&m.username);
        main.spawn((Button, Press::Pick(m.username.clone()), glass::row_chip(on))).with_children(|r| {
            spawn_icon(r, None, if m.rank == Rank::Leader { "ui_crown" } else { "ui_party" }, 26.0);
            let ink = match m.place {
                Place::Offline => glass::DIM,
                _ if m.username == me => glass::TITLE,
                _ => glass::TEXT,
            };
            r.spawn(glass::text(m.username.clone(), 18.0, ink));
            r.spawn(glass::text(m.rank.title(), 14.0, glass::DIM));
            grow(r);
            if m.renown > 0 {
                r.spawn(glass::text(format!("{} renown", m.renown), 14.0, glass::TITLE));
            }
            let (word, ink) = match m.place {
                Place::Offline => ("offline", glass::DIM),
                Place::Run => ("on a run", glass::TEXT),
                Place::Town => ("in town", glass::GOOD),
            };
            r.spawn(glass::text(word, 14.0, ink));
        });
    }
    if !invited.is_empty() {
        heading(main, "Invited", None, None);
        for a in invited {
            main.spawn(glass::row_chip(false)).with_children(|r| {
                r.spawn(glass::text(a.username.clone(), 18.0, glass::DIM));
                grow(r);
                if g.rank.may(Right::Manage) {
                    small(r, &g.id, "Take back", Act::Remove { username: a.username.clone() });
                }
            });
        }
    }
}

fn affairs(hand: &mut ChildSpawnerCommands, g: &View, house: &GuildHouse, me: &str) {
    if let Some(m) = house.picked.as_ref().and_then(|w| g.members.iter().find(|m| m.username == *w && m.username != me)) {
        hand.spawn(glass::text(m.username.clone(), 20.0, glass::TITLE));
        fact(hand, "Rank", m.rank.title());
        fact(hand, "Renown earned here", &m.renown.to_string());
        grow(hand);
        for (word, act) in over(g.rank, m) {
            weighty(hand, house, &g.id, &word, act);
        }
        return;
    }
    title(hand, &g.name, &g.tag, g.flag);
    standing(hand, &g.growth);
    if g.rank.may(Right::Flag) {
        hand.spawn((Button, Press::Page(Page::Flag), glass::row_chip(false))).with_child(glass::text("Change the flag", 14.0, glass::TEXT));
    }
    if house.field == Some(Field::Motto) {
        field(hand, house, Field::Motto, "");
        hand.spawn(glass::text("[Enter] keep it    [Esc] never mind", 14.0, glass::DIM));
    } else {
        motto(hand, &g.motto);
        if g.rank.may(Right::Motto) {
            let word = if g.motto.is_empty() { "Write a motto" } else { "Change the motto" };
            hand.spawn((Button, Press::Write(Field::Motto), glass::row_chip(false))).with_child(glass::text(word, 14.0, glass::TEXT));
        }
    }
    if g.rank.may(Right::Own) {
        hand.spawn(glass::text("How people join", 14.0, glass::DIM));
        for how in Joining::ALL {
            let on = g.joining == how;
            hand.spawn((Button, Press::Do(g.id.clone(), Act::Joining { how }), glass::row_chip(on)))
                .with_child(glass::text(how.words(), 14.0, if on { glass::TITLE } else { glass::TEXT }));
        }
    } else {
        fact(hand, "Joining", g.joining.words());
    }
    if g.rank.may(Right::Invite) {
        field(hand, house, Field::Invite, "invite a player");
        if house.field == Some(Field::Invite) {
            hand.spawn((Button, Press::Invite, glass::row_chip(true))).with_child(glass::text("Invite", 14.0, glass::TITLE));
        }
    }
    grow(hand);
    if g.rank != Rank::Leader {
        weighty(hand, house, &g.id, "Leave the guild", Act::Leave);
    } else {
        weighty(hand, house, &g.id, "End the guild", Act::Disband);
    }
}

fn standing(hand: &mut ChildSpawnerCommands, g: &Growth) {
    let (share, count) = match g.needs {
        Some(needs) => (g.renown as f32 / needs.max(1) as f32, format!("{} of {needs} renown", g.renown)),
        None => (1.0, "as high as it goes".into()),
    };
    fact(hand, &format!("Level {}", g.level), &count);
    hand.spawn((
        Node { width: Val::Percent(100.0), height: Val::Px(12.0), padding: UiRect::all(Val::Px(2.0)), flex_shrink: 0.0, ..default() },
        BackgroundColor(glass::GLASS_DEEP),
    ))
    .with_child((Node { width: Val::Percent(share.min(1.0) * 100.0), height: Val::Percent(100.0), ..default() }, BackgroundColor(glass::TITLE)));
    hand.spawn(glass::text("Beat floors and bosses and get home to earn it.", 14.0, glass::DIM));
}

/// Every choice there is, each shown as the whole flag it would make.
fn loom(main: &mut ChildSpawnerCommands, now: Flag) {
    for part in Part::ALL {
        heading(main, &format!("{}: {}", part.title(), part.choices()[now.part(part)]), None, None);
        main.spawn(Node { flex_wrap: FlexWrap::Wrap, column_gap: Val::Px(4.0), row_gap: Val::Px(4.0), flex_shrink: 0.0, ..default() })
            .with_children(|line| {
                for i in 0..part.choices().len() {
                    let made = now.with(part, i);
                    line.spawn((Button, Press::Sew(made), glass::tile(i == now.part(part), 52.0))).with_child(flag(made, 2.0));
                }
            });
    }
}

fn hung(hand: &mut ChildSpawnerCommands, g: &View, sewn: Option<Flag>) {
    let now = sewn.unwrap_or(g.flag);
    let centre = Node { width: Val::Percent(100.0), justify_content: JustifyContent::Center, flex_shrink: 0.0, ..default() };
    hand.spawn(centre).with_child(flag(now, 8.0));
    hand.spawn(glass::text("It flies over your members on a run, and beside what they say.", 14.0, glass::DIM));
    grow(hand);
    let any = Flag::of(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()));
    hand.spawn((Button, Press::Sew(any), glass::row_chip(false))).with_child(glass::text("Surprise me", 14.0, glass::TEXT));
    hand.spawn((Button, Press::Page(Page::Mine), glass::row_chip(false))).with_child(glass::text("Keep the old one", 14.0, glass::TEXT));
    let new = now != g.flag;
    hand.spawn((Button, Press::Fly, glass::row_chip(new)))
        .with_child(glass::text("Fly this flag", 18.0, if new { glass::TITLE } else { glass::DIM }));
}

fn title(hand: &mut ChildSpawnerCommands, name: &str, tag: &str, flies: Flag) {
    hand.spawn(Node { align_items: AlignItems::Center, column_gap: Val::Px(10.0), flex_wrap: FlexWrap::Wrap, flex_shrink: 0.0, ..default() }).with_children(|r| {
        r.spawn(flag(flies, 3.0));
        r.spawn(glass::tag()).with_child(glass::text(tag, 18.0, glass::INK));
        r.spawn(glass::text(name, 20.0, glass::TITLE));
    });
}

fn motto(hand: &mut ChildSpawnerCommands, words: &str) {
    if !words.is_empty() {
        hand.spawn(glass::paper(Val::Percent(100.0))).with_child(glass::text(words, 14.0, glass::INK));
    }
}

pub(crate) fn fact(hand: &mut ChildSpawnerCommands, what: &str, is: &str) {
    hand.spawn(Node { width: Val::Percent(100.0), flex_shrink: 0.0, ..default() }).with_children(|r| {
        r.spawn(glass::text(what, 14.0, glass::DIM));
        grow(r);
        r.spawn(glass::text(is, 14.0, glass::TEXT));
    });
}

fn small(r: &mut ChildSpawnerCommands, guild: &str, word: &str, act: Act) {
    r.spawn((Button, Press::Do(guild.to_string(), act), glass::chip_sized(false, Val::Px(0.0))))
        .with_child(glass::text(word, 14.0, glass::TEXT));
}

fn weighty(hand: &mut ChildSpawnerCommands, house: &GuildHouse, guild: &str, word: &str, act: Act) {
    let sure = house.sure.as_ref() == Some(&act);
    let word = if sure { format!("{word}? Press again") } else { word.to_string() };
    let what = Press::Do(guild.to_string(), act.clone());
    let ink = if sure { glass::WARN } else { glass::TEXT };
    let mut b = if wants_care(&act, house.mine.as_ref()) {
        hand.spawn((Button, what, glass::chip_warn(sure)))
    } else {
        hand.spawn((Button, what, glass::chip(false)))
    };
    b.with_child(glass::text(word, 14.0, ink));
}

fn field(p: &mut ChildSpawnerCommands, house: &GuildHouse, f: Field, hint: &str) {
    let on = house.field == Some(f);
    p.spawn((
        crate::phone_keys::TypingBox,
        Press::Write(f),
        Node {
            width: Val::Percent(100.0),
            min_height: Val::Px(40.0),
            align_items: AlignItems::Center,
            padding: UiRect::axes(Val::Px(12.0), Val::Px(8.0)),
            flex_shrink: 0.0,
            ..default()
        },
        if on { glass::Skin::SlotOn } else { glass::Skin::Slot }.node(),
    ))
    .with_children(|b| {
        let typed = house.typed(f);
        if on || !typed.is_empty() {
            b.spawn((Typing(f), glass::text(typed, 18.0, glass::TITLE)));
        } else {
            b.spawn(glass::text(hint, 18.0, glass::DIM));
        }
    });
}

/// Written in place, so a keystroke does not draw the whole house again.
fn draw_typed(house: Res<GuildHouse>, time: Res<Time>, mut typed: Query<(&Typing, &mut Text)>) {
    for (f, mut t) in &mut typed {
        let caret = glass::caret(time.elapsed_secs(), house.field == Some(f.0));
        t.set_if_neq(Text(format!("{}{caret}", house.typed(f.0))));
    }
}

pub(crate) fn plugin(app: &mut App) {
    use crate::Screen;
    app.init_resource::<GuildHouse>()
        .add_systems(
            PreUpdate,
            take_the_keyboard.after(InputSystems).after(crate::chat::take_the_keyboard).run_if(in_state(Screen::City)),
        )
        .add_systems(Update, hear)
        .add_systems(Update, (open_and_shut, click, draw, draw_typed).chain().after(hear).run_if(in_state(Screen::City)))
        .add_systems(OnEnter(Screen::Join), |mut house: ResMut<GuildHouse>| *house = GuildHouse::default());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn member(username: &str, rank: Rank) -> Member {
        Member { username: username.into(), rank, renown: 0, place: Place::Town }
    }

    #[test]
    fn a_rank_is_offered_only_what_it_may_do() {
        let words = |mine, them| over(mine, &member("bert", them)).into_iter().map(|(w, _)| w).collect::<Vec<_>>();
        assert_eq!(words(Rank::Leader, Rank::Member), ["Promote to Officer", "Demote to Recruit", "Make leader", "Put out"]);
        assert_eq!(words(Rank::Officer, Rank::Member), ["Demote to Recruit", "Put out"]);
        assert_eq!(words(Rank::Officer, Rank::Recruit), ["Promote to Member", "Put out"]);
        for (mine, them) in [(Rank::Officer, Rank::Officer), (Rank::Member, Rank::Recruit), (Rank::Leader, Rank::Leader)] {
            assert!(words(mine, them).is_empty(), "{mine:?} over {them:?}");
        }
    }

    #[test]
    fn how_somebody_gets_in() {
        let g = |joining| Listing {
            id: "g".into(),
            name: "Ash".into(),
            tag: "ASH".into(),
            flag: Flag::of(1),
            motto: String::new(),
            joining,
            members: 1,
            max_members: 9,
            level: 1,
            leader: "anna".into(),
        };
        let ask = |by: Option<&str>| vec![Pending { id: "g".into(), name: "Ash".into(), tag: "ASH".into(), invited_by: by.map(Into::into) }];
        let words = |l: &Listing, asks: &[Pending], full| ways_in(l, asks, full).into_iter().map(|(w, _)| w).collect::<Vec<_>>();
        assert_eq!(words(&g(Joining::Open), &[], false), ["Join"]);
        assert_eq!(words(&g(Joining::Ask), &[], false), ["Ask to join"]);
        assert!(words(&g(Joining::Closed), &[], false).is_empty());
        assert!(words(&g(Joining::Open), &[], true).is_empty());
        assert_eq!(words(&g(Joining::Closed), &ask(Some("anna")), false), ["Join", "Say no"]);
        assert_eq!(words(&g(Joining::Ask), &ask(None), false), ["Stop asking"]);
    }

    #[test]
    fn a_name_is_typed_within_its_rules() {
        let mut h = GuildHouse::default();
        h.write(Field::Name, "The Lantern Co! and a great many more words");
        assert!(h.name.len() <= NAME_MAX && !h.name.contains('!'));
        h.write(Field::Tag, "la mp!ers");
        assert_eq!(h.tag, "LAMPE");
        h.registry = Some(Registry { guilds: Vec::new(), founding_cost: 5, max_members: 9 });
        assert_eq!(h.lacks(10), None);
        assert!(h.lacks(1).is_some_and(|w| w.contains("costs 5")));
        h.tag = "L".into();
        assert!(h.lacks(10).is_some_and(|w| w.contains("tag")));
    }

    #[test]
    fn only_what_is_hard_to_take_back_is_asked_about() {
        let g = View {
            id: "g".into(),
            name: "Ash".into(),
            tag: "ASH".into(),
            flag: Flag::of(1),
            motto: String::new(),
            joining: Joining::Ask,
            growth: Growth { level: 1, renown: 0, needs: None, max_members: 9, places: 9 },
            rank: Rank::Leader,
            members: vec![member("bert", Rank::Member)],
            asks: Vec::new(),
            bounties: Vec::new(),
        };
        let out = |who: &str| Act::Remove { username: who.into() };
        assert!([Act::Leave, Act::Disband, out("bert")].iter().all(|a| wants_care(a, Some(&g))));
        assert!(!wants_care(&out("somebody who asked"), Some(&g)));
        assert!(!wants_care(&Act::Leave, None) && !wants_care(&Act::Join, None));
    }
}
