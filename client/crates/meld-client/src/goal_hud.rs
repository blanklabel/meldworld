//! P1-3: the two things a new player could not read off the dive screen — what to do
//! next, and whether the party is getting any stronger.
//!
//! [`goal_line`] picks the one sentence at the top; the strip at the bottom left carries
//! each hero's level and the experience toward the next one.

use super::*;

use meld_client::net::{HeroLine, HuntLine};
use meld_proto::realtime::world::FloorGoal;

/// How long a "+12 XP" stays up after a hero earns it.
const GAIN_SECS: f64 = 6.0;

/// Clear of the notice line, which owns the top left and can run to the middle.
const GOAL_TOP: f32 = 44.0;

/// Room under the map for the line that names the floor.
const FLOOR_LINE: f32 = 34.0;
/// As wide as the widest floor map.
const FLOOR_GOAL_WIDTH: f32 = 350.0;

const XP_FILL: Color = Color::srgb(0.45, 0.68, 1.0);
// Dark, so an empty bar reads as empty: a faint white one blends up to a full grey bar.
const XP_TRACK: Color = Color::srgba(0.0, 0.0, 0.0, 0.65);
const XP_DOWN: Color = Color::srgba(1.0, 1.0, 1.0, 0.35);

#[derive(Component)]
pub(crate) struct GoalLineRoot;

#[derive(Component)]
pub(crate) struct PartyStripRoot;

/// What the goal line is chosen from.
pub(crate) struct GoalFacts<'a> {
    pub heroes: &'a [HeroLine],
    /// Waking Salts the party is carrying.
    pub salts: i32,
    /// This dive's loot.
    pub found: &'a [GearLine],
    /// The Vault, for what is already worn from it.
    pub vault: &'a [GearLine],
    pub hunts: &'a [HuntLine],
    pub distance: i64,
    /// The party carries the Explorer's map, so it may be told how far out it is.
    pub has_map: bool,
    pub in_dungeon: bool,
}

/// "Floor 3", or "Floor 3, level 1 of 3" on a floor of several levels (DG-35). `place`
/// is the server's `(number, level, levels)`; a number of 0 was not sent, so the grid
/// index stands in.
pub(crate) fn floor_label(floor: u32, (number, level, levels): (u32, u32, u32)) -> String {
    let number = if number > 0 { number } else { floor + 1 };
    if levels > 1 {
        format!("Floor {number}, level {level} of {levels}")
    } else {
        format!("Floor {number}")
    }
}

/// A delve floor's goals, one a line. Its clock is told apart ([`GoalClock`]).
pub(crate) fn floor_goal_lines(g: &FloorGoal) -> Vec<String> {
    if g.shop {
        return vec!["Rest and trade at the inn".to_string()];
    }
    let mut lines = Vec::new();
    match g.boss_beaten {
        Some(false) if g.chase.is_some() => lines.push("Catch the rabbit".to_string()),
        Some(false) => lines.push("Beat the boss".to_string()),
        Some(true) => lines.push("Boss beaten".to_string()),
        None => {}
    }
    if let Some(level) = g.reach_level {
        if g.short.is_empty() {
            lines.push(format!("Level {level} reached"));
        } else {
            let short: Vec<String> = g.short.iter().map(|(n, by)| format!("{n} -{by}")).collect();
            lines.push(format!("Get a hero to level {level} ({})", short.join(", ")));
        }
    }
    match g.elites_left {
        Some(0) => lines.push("Elites beaten".to_string()),
        Some(n) => {
            lines.push(format!("Hunt the elites ({n} left)"));
            lines.extend(g.elite_way.as_ref().map(|way| format!("Nearest: {way}")));
        }
        None => {}
    }
    match (g.survive_ms, g.time_limit_ms) {
        (Some(_), _) if g.way_on_open => lines.push("Held".to_string()),
        (Some(_), _) => lines.push("Hold out".to_string()),
        (None, Some(_)) => lines.push("Reach the way on".to_string()),
        (None, None) => {}
    }
    match (g.way_on_open, g.level < g.levels) {
        (true, true) => lines.push(format!("The way on is open, on level {}", g.levels)),
        (true, false) => lines.push("The way on is open".to_string()),
        (false, true) => lines.push(format!("The way on is on level {}", g.levels)),
        (false, false) => {}
    }
    lines
}

/// The one thing worth doing next. The first that applies wins.
pub(crate) fn goal_line(f: &GoalFacts) -> Option<String> {
    if f.salts > 0 {
        if let Some(h) = f.heroes.iter().find(|h| h.hp <= 0) {
            return Some(format!("Get {} back up with a Waking Salt", h.name));
        }
    }
    if let Some((item, hero)) = unworn_upgrade(f.heroes, f.found, f.vault) {
        return Some(format!("Equip {item} on {hero}"));
    }
    if let Some(line) = hunt_goal(f.hunts) {
        return Some(line);
    }
    // A dungeon's depth is not the road's, so there is nothing to push toward in one.
    if f.in_dungeon {
        return None;
    }
    // The number is the map's to give: without one the party is meant to be guessing.
    Some(if f.has_map {
        let next = (f.distance.max(0) / 100 + 1) * 100;
        format!("Push to {next} m for stronger foes and richer loot")
    } else {
        "Push farther out for stronger foes and richer loot".to_string()
    })
}

pub(crate) const SALVE: &str = "bloom_salve";

/// The slot of the most hurt hero who is standing and has a Bloom Salve in reach: the party
/// bag, or their own pouch.
pub(crate) fn who_drinks(heroes: &[HeroLine], bag: &RunBackpack) -> Option<usize> {
    let share = |h: &HeroLine| h.hp as f32 / h.max_hp.max(1) as f32;
    let reaches = |slot: usize| {
        bag.count(SALVE) > 0 || bag.pouch(slot).iter().any(|(kind, qty)| kind == SALVE && *qty > 0)
    };
    heroes
        .iter()
        .enumerate()
        .filter(|(i, h)| h.hp > 0 && h.hp < h.max_hp && reaches(*i))
        .min_by(|(_, a), (_, b)| share(a).total_cmp(&share(b)))
        .map(|(i, _)| i)
}

/// Every Bloom Salve the party carries, wherever it is.
pub(crate) fn salves_held(bag: &RunBackpack) -> i32 {
    let pouched = bag.pouches.iter().flatten().filter(|(kind, _)| kind == SALVE).map(|(_, qty)| *qty);
    bag.count(SALVE) + pouched.sum::<i32>()
}

#[derive(Component)]
pub(crate) struct SalveRoot;
#[derive(Component)]
pub(crate) struct SalveBtn;

/// `[H]`, or a tap on its chip beside the party: the most hurt hero drinks a Bloom Salve. The
/// chip is only up while there is somebody to heal and something to heal them with.
#[allow(clippy::too_many_arguments)]
pub(crate) fn drink_a_salve(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    net: NonSend<NetRes>,
    roster: Res<PartyRoster>,
    bag: Res<RunBackpack>,
    overlay: Res<Overlay>,
    dungeon: Res<crate::world_render::DungeonSceneRes>,
    mut coach: ResMut<crate::delve_coach::DelveCoach>,
    tapped: Query<(), (With<SalveBtn>, Added<bevy::ui::Pressed>)>,
    chips: Query<Entity, With<SalveRoot>>,
    mut shown: Local<Option<String>>,
) {
    let who = who_drinks(&roster.heroes, &bag).filter(|_| overlay.kind.is_none());
    if let Some(slot) = who.filter(|_| keys.just_pressed(KeyCode::KeyH) || !tapped.is_empty()) {
        net.0.send(ClientCmd::UseItem { item_kind: SALVE.into(), hero_slot: slot as i32 });
        // Asking is enough: whatever the server makes of it, nobody is kept standing here.
        if dungeon.told_to_drink {
            coach.learn(crate::delve_coach::Lesson::Heal);
        }
    }
    let says = who.map(|slot| format!("[H] Heal {} ({} left)", roster.heroes[slot].name, salves_held(&bag)));
    if *shown == says && chips.is_empty() == says.is_none() {
        return;
    }
    for e in &chips {
        commands.entity(e).despawn();
    }
    shown.clone_from(&says);
    let Some(says) = says else { return };
    commands
        .spawn((
            SalveRoot,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(crate::chat::BESIDE_THE_BUTTON),
                bottom: Val::Px(14.0),
                ..default()
            },
        ))
        .with_children(|root| {
            root.spawn((Button, SalveBtn, glass::chip(false))).with_children(|b| {
                b.spawn(glass::text(says, 15.0, glass::TEXT));
            });
        });
}

/// The found piece that would help most, and who it would help.
pub(crate) fn unworn_upgrade(
    heroes: &[HeroLine],
    found: &[GearLine],
    vault: &[GearLine],
) -> Option<(String, String)> {
    let mut best: Option<(i32, &GearLine, &HeroLine)> = None;
    for g in found.iter().filter(|g| g.equipped_hero_slot.is_none()) {
        for (slot, h) in heroes.iter().enumerate() {
            if gear_block_reason(g, Some(&h.class_key)).is_some() {
                continue;
            }
            let gain = match gear_delta(g, slot, Some(&h.class_key), vault, found) {
                Some(GearDelta::Free) => gear_slot_stat(g),
                Some(GearDelta::Change(n)) => n,
                None => continue,
            };
            if gain > 0 && best.is_none_or(|(b, _, _)| gain > b) {
                best = Some((gain, g, h));
            }
        }
    }
    best.map(|(_, g, h)| (g.name.clone(), h.name.clone()))
}

/// The accepted hunt closest to done, or else one waiting to be claimed.
fn hunt_goal(hunts: &[HuntLine]) -> Option<String> {
    let taken = || hunts.iter().filter(|h| h.accepted && !h.claimed);
    let share = |h: &HuntLine| h.progress as f32 / h.target.max(1) as f32;
    if let Some(h) = taken()
        .filter(|h| !h.claimable)
        .max_by(|a, b| share(a).total_cmp(&share(b)))
    {
        return Some(format!("Hunt: {}, {} of {}", h.name, h.progress, h.target));
    }
    taken()
        .find(|h| h.claimable)
        .map(|h| format!("Hunt done: claim {} at the Bounty Board", h.name))
}

/// What the next level teaches this class, if it teaches anything.
pub(crate) fn next_lesson(class_key: &str, level: i32) -> Option<&'static str> {
    meld_proto::skills::skills_for_class(class_key)
        .into_iter()
        .find(|s| s.unlock == level + 1)
        .map(|s| s.name)
}

/// The line under a hero's experience bar.
pub(crate) fn level_progress_line(h: &HeroLine) -> String {
    let left = (h.xp_to_next - h.xp).max(0);
    let next = h.level + 1;
    match next_lesson(&h.class_key, h.level) {
        Some(lesson) => format!("{left} XP to Lv {next}  \u{b7}  teaches {lesson}"),
        None => format!("{left} XP to Lv {next}"),
    }
}

/// A hero's progress toward the next level, with what was just earned picked out.
pub(crate) fn xp_bar(p: &mut ChildSpawnerCommands, h: &HeroLine, gained: i64) {
    let need = h.xp_to_next.max(1) as f32;
    let have = (h.xp as f32 / need).clamp(0.0, 1.0);
    let fresh = (gained as f32 / need).clamp(0.0, have);
    let old_color = if h.hp <= 0 { XP_DOWN } else { XP_FILL };
    p.spawn((
        Node {
            width: Val::Percent(100.0),
            height: Val::Px(5.0),
            border_radius: BorderRadius::all(Val::Px(3.0)),
            overflow: Overflow::clip(),
            flex_shrink: 0.0,
            ..default()
        },
        BackgroundColor(XP_TRACK),
    ))
    .with_children(|bar| {
        for (frac, color) in [(have - fresh, old_color), (fresh, glass::GOOD)] {
            bar.spawn((
                Node {
                    width: Val::Percent(frac * 100.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
                BackgroundColor(color),
            ));
        }
    });
}

fn hp_bar(p: &mut ChildSpawnerCommands, h: &HeroLine) {
    let left = (h.hp as f32 / h.max_hp.max(1) as f32).clamp(0.0, 1.0);
    let color = match left {
        l if l > 0.6 => glass::GOOD,
        l if l > 0.3 => glass::WARN,
        _ => Color::srgb(0.95, 0.36, 0.32),
    };
    p.spawn(Node {
        flex_direction: FlexDirection::Row,
        align_items: AlignItems::Center,
        column_gap: Val::Px(8.0),
        ..default()
    })
    .with_children(|row| {
        row.spawn((
            Node {
                flex_grow: 1.0,
                height: Val::Px(8.0),
                border_radius: BorderRadius::all(Val::Px(4.0)),
                overflow: Overflow::clip(),
                ..default()
            },
            BackgroundColor(XP_TRACK),
        ))
        .with_children(|bar| {
            bar.spawn((
                Node { width: Val::Percent(left * 100.0), height: Val::Percent(100.0), ..default() },
                BackgroundColor(color),
            ));
        });
        row.spawn(glass::text(format!("{}/{}", h.hp.max(0), h.max_hp), 13.0, color));
    });
}

/// What a hero just earned, while it is still news.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Gain {
    pub xp: i64,
    pub levelled: bool,
    pub until: f64,
}

/// What each hero stood at when last looked, so a change can be called out. Looked at on
/// the dive screen only, so what a fight paid shows on the walk out of it.
#[derive(Resource, Default)]
pub(crate) struct XpGains {
    seen: Vec<(String, i32, i64)>,
    live: Vec<Option<Gain>>,
}

impl XpGains {
    pub(crate) fn watch(&mut self, heroes: &[HeroLine], now: f64) {
        self.live.resize(heroes.len(), None);
        for (slot, h) in heroes.iter().enumerate() {
            let gain = match self.seen.get(slot) {
                Some((name, level, xp)) if *name == h.name => {
                    if h.level > *level {
                        Some((0, true))
                    } else if h.level == *level && h.xp > *xp {
                        Some((h.xp - xp, false))
                    } else {
                        None
                    }
                }
                _ => None,
            };
            if let Some((xp, levelled)) = gain {
                self.live[slot] = Some(Gain { xp, levelled, until: now + GAIN_SECS });
            }
        }
        self.seen = heroes.iter().map(|h| (h.name.clone(), h.level, h.xp)).collect();
        for g in &mut self.live {
            if g.is_some_and(|g| g.until <= now) {
                *g = None;
            }
        }
    }

    pub(crate) fn of(&self, slot: usize) -> Option<Gain> {
        self.live.get(slot).copied().flatten()
    }
}

pub(crate) fn render_goal_line(
    mut commands: Commands,
    roster: Res<PartyRoster>,
    backpack: Res<RunBackpack>,
    found: Res<RunGearData>,
    inv: Res<InventoryData>,
    hunts: Res<HuntBoardData>,
    stats: Res<RunStats>,
    perks: Res<PerksRes>,
    dungeon: Res<world_render::DungeonSceneRes>,
    overlay: Res<Overlay>,
    tutorial_run: Res<TutorialRun>,
    existing: Query<Entity, With<GoalLineRoot>>,
    mut shown: Local<String>,
) {
    let floor_goal = dungeon.active && dungeon.goal.is_some();
    // A guided dive has its own steps to say, and an open menu has the player's attention.
    let line = (!floor_goal && !tutorial_run.guided && overlay.kind.is_none() && !roster.heroes.is_empty())
        .then(|| {
            let carried: i32 = backpack.count("waking_salt")
                + backpack
                    .pouches
                    .iter()
                    .flatten()
                    .filter(|(kind, _)| kind == "waking_salt")
                    .map(|(_, qty)| *qty)
                    .sum::<i32>();
            goal_line(&GoalFacts {
                heroes: &roster.heroes,
                salts: carried,
                found: &found.gear,
                vault: &inv.gear,
                hunts: &hunts.hunts,
                distance: stats.distance,
                has_map: perks.0.explorer_map > 0,
                in_dungeon: dungeon.active,
            })
        })
        .flatten();
    let Some(line) = line else {
        for e in &existing {
            commands.entity(e).despawn();
        }
        shown.clear();
        return;
    };
    if *shown == line && !existing.is_empty() {
        return;
    }
    for e in &existing {
        commands.entity(e).despawn();
    }
    shown.clone_from(&line);
    commands
        .spawn((
            GoalLineRoot,
            GlobalZIndex(-1),
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(GOAL_TOP),
                left: Val::Px(0.0),
                right: Val::Px(0.0),
                justify_content: JustifyContent::Center,
                ..default()
            },
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(10.0),
                    max_width: Val::Percent(60.0),
                    padding: UiRect::axes(Val::Px(14.0), Val::Px(6.0)),
                    border_radius: BorderRadius::all(Val::Px(8.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    ..default()
                },
                BackgroundColor(glass::GLASS_THIN),
                BorderColor::all(glass::EDGE_SOFT),
            ))
            .with_children(|pill| {
                pill.spawn(glass::text("Next", 14.0, glass::TITLE));
                pill.spawn(glass::text(line, 17.0, glass::TEXT));
            });
        });
}

#[derive(Component)]
pub(crate) struct FloorGoalRoot;

/// The floor's clock, run on from the last the server said of it.
#[derive(Resource, Default)]
pub(crate) struct GoalClock {
    said: Option<FloorGoal>,
    at: f64,
}

impl GoalClock {
    pub(crate) fn left_ms(&self, now: f64) -> Option<u64> {
        let left = self.said.as_ref().filter(|g| !(g.survive_ms.is_some() && g.way_on_open))?.remaining_ms?;
        Some(left.saturating_sub(((now - self.at).max(0.0) * 1000.0) as u64))
    }

    /// What it reads, and whether it is close to running out on a party.
    pub(crate) fn reads(&self, now: f64) -> Option<(String, bool)> {
        let secs = self.left_ms(now)?.div_ceil(1000);
        let falling = self.said.as_ref().and_then(|g| g.falling_ms).is_some_and(|f| secs * 1000 <= f);
        Some((format!("{}:{:02}", secs / 60, secs % 60), falling))
    }
}

pub(crate) fn wind_goal_clock(
    time: Res<Time>,
    dungeon: Res<world_render::DungeonSceneRes>,
    mut clock: ResMut<GoalClock>,
) {
    let goal = dungeon.goal.as_ref().filter(|_| dungeon.active);
    if clock.said.as_ref() != goal {
        *clock = GoalClock { said: goal.cloned(), at: time.elapsed_secs_f64() };
    }
}

/// How far down the dive screen the floor's goal stands: under the map in the corner, or in
/// its place for a party with none.
pub(crate) fn floor_goal_top(perks: &PerksRes, dungeon: &world_render::DungeonSceneRes) -> f32 {
    if perks.0.explorer_map > 0 {
        14.0 + crate::floor_map::panel_height(dungeon.width, dungeon.height) + FLOOR_LINE
    } else {
        14.0
    }
}

pub(crate) const CLOCK_LATE: Color = Color::srgb(1.0, 0.32, 0.22);

/// The delve floor's goal, beside the thing it came down as (`goal_entrance`), once that has
/// got there.
#[allow(clippy::too_many_arguments)]
pub(crate) fn render_floor_goal(
    mut commands: Commands,
    perks: Res<PerksRes>,
    dungeon: Res<world_render::DungeonSceneRes>,
    overlay: Res<Overlay>,
    time: Res<Time>,
    clock: Res<GoalClock>,
    entrance: Res<crate::goal_entrance::Entrance>,
    session: Res<Session>,
    existing: Query<Entity, With<FloorGoalRoot>>,
    mut shown: Local<(f32, f32, Vec<String>, Option<(String, bool)>, u8)>,
) {
    let has_map = perks.0.explorer_map > 0;
    let goal = dungeon.goal.as_ref().filter(|_| dungeon.active && dungeon.shop.is_none() && overlay.kind.is_none() && entrance.landed());
    let mut lines = goal.map(floor_goal_lines).unwrap_or_default();
    // With a map the line under it already names the floor.
    if let Some(g) = goal.filter(|g| !has_map && !g.shop && !lines.is_empty()) {
        lines.insert(0, if dungeon.look == meld_proto::delves::BESIDE.key { dungeon.floor_name() } else { floor_label(g.floor, (g.number, g.level, g.levels)) });
    }
    let beside = entrance.kind.map_or(0.0, crate::goal_entrance::slot);
    let reads = goal.and_then(|_| clock.reads(time.elapsed_secs_f64()));
    let want = (floor_goal_top(&perks, &dungeon), beside, lines, reads, session.conditions_on);
    if *shown == want && existing.is_empty() == want.2.is_empty() {
        return;
    }
    for e in &existing {
        commands.entity(e).despawn();
    }
    *shown = want;
    let (top, beside, lines, reads, conditions) = &*shown;
    if lines.is_empty() {
        return;
    }
    commands
        .spawn((
            FloorGoalRoot,
            GlobalZIndex(-1),
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(*top),
                right: Val::Px(14.0),
                max_width: Val::Px(FLOOR_GOAL_WIDTH),
                min_height: Val::Px(beside + 12.0),
                justify_content: JustifyContent::Center,
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(3.0),
                padding: UiRect { right: Val::Px(12.0 + beside), ..UiRect::axes(Val::Px(12.0), Val::Px(8.0)) },
                border_radius: BorderRadius::all(Val::Px(8.0)),
                border: UiRect::all(Val::Px(1.0)),
                ..default()
            },
            BackgroundColor(glass::GLASS),
            BorderColor::all(glass::EDGE_SOFT),
        ))
        .with_children(|panel| {
            panel.spawn(glass::text("Goal", 14.0, glass::TITLE));
            if let Some((left, late)) = reads {
                panel.spawn(glass::text(left.clone(), 34.0, if *late { CLOCK_LATE } else { glass::TEXT }));
            }
            for line in lines {
                // Held to a width of its own: a box that only has a widest it may be is
                // measured as if the line never wrapped, and comes out a line short.
                let room = Node { max_width: Val::Px(FLOOR_GOAL_WIDTH - 26.0 - beside), ..default() };
                panel.spawn((glass::text(line.clone(), 16.0, glass::TEXT), room));
            }
            if *conditions > 0 {
                panel.spawn(Node { column_gap: Val::Px(6.0), ..default() }).with_children(|r| crate::conditions::pictures(r, *conditions, 24.0));
            }
        });
}

pub(crate) fn render_party_strip(
    mut commands: Commands,
    roster: Res<PartyRoster>,
    overlay: Res<Overlay>,
    time: Res<Time>,
    mut gains: ResMut<XpGains>,
    existing: Query<Entity, With<PartyStripRoot>>,
    mut shown: Local<String>,
) {
    gains.watch(&roster.heroes, time.elapsed_secs_f64());
    if overlay.kind.is_some() || roster.heroes.is_empty() {
        for e in &existing {
            commands.entity(e).despawn();
        }
        shown.clear();
        return;
    }
    let key: String = roster
        .heroes
        .iter()
        .enumerate()
        .map(|(i, h)| {
            format!(
                "{}|{}|{}|{}|{}/{}|{:?}|{:?};",
                h.name,
                h.level,
                h.xp,
                h.xp_to_next,
                h.hp,
                h.max_hp,
                h.afflictions,
                gains.of(i).map(|g| (g.xp, g.levelled))
            )
        })
        .collect();
    if *shown == key && !existing.is_empty() {
        return;
    }
    for e in &existing {
        commands.entity(e).despawn();
    }
    *shown = key;
    commands
        .spawn((
            PartyStripRoot,
            GlobalZIndex(-1),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(14.0),
                bottom: Val::Px(14.0),
                width: Val::Px(250.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(7.0),
                padding: UiRect::all(Val::Px(10.0)),
                border_radius: BorderRadius::all(Val::Px(8.0)),
                border: UiRect::all(Val::Px(1.0)),
                ..default()
            },
            BackgroundColor(glass::GLASS_THIN),
            BorderColor::all(glass::EDGE_SOFT),
        ))
        .with_children(|strip| {
            for (i, h) in roster.heroes.iter().enumerate() {
                let down = h.hp <= 0;
                let gain = gains.of(i);
                strip
                    .spawn(Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(2.0),
                        ..default()
                    })
                    .with_children(|hero| {
                        hero.spawn(Node {
                            flex_direction: FlexDirection::Row,
                            justify_content: JustifyContent::SpaceBetween,
                            column_gap: Val::Px(8.0),
                            ..default()
                        })
                        .with_children(|row| {
                            let name = if down {
                                format!("{} (down)", h.name)
                            } else {
                                h.name.clone()
                            };
                            let color = if down { glass::WARN } else { glass::TEXT };
                            row.spawn(glass::text(name, 15.0, color));
                            row.spawn(Node {
                                flex_direction: FlexDirection::Row,
                                column_gap: Val::Px(8.0),
                                ..default()
                            })
                            .with_children(|right| {
                                if let Some(g) = gain {
                                    let news = if g.levelled {
                                        "Level up!".to_string()
                                    } else {
                                        format!("+{} XP", g.xp)
                                    };
                                    right.spawn(glass::text(news, 15.0, glass::GOOD));
                                }
                                right.spawn(glass::text(format!("Lv {}", h.level), 15.0, color));
                            });
                        });
                        hp_bar(hero, h);
                        let ails = crate::battle::status_effects(&h.afflictions);
                        if !down && !h.afflictions.is_empty() {
                            hero.spawn(Node {
                                flex_direction: FlexDirection::Row,
                                align_items: AlignItems::Center,
                                column_gap: Val::Px(6.0),
                                ..default()
                            })
                            .with_children(|row| {
                                for (kind, _) in &ails {
                                    row.spawn(crate::icons::badge(kind, crate::icons::BADGE));
                                }
                                row.spawn(glass::text(h.condition_label(), 13.0, glass::WARN));
                            });
                        }
                        xp_bar(hero, h, gain.map_or(0, |g| g.xp));
                    });
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hero(name: &str, class_key: &str, level: i32, xp: i64, hp: i32) -> HeroLine {
        HeroLine {
            name: name.into(),
            class_key: class_key.into(),
            level,
            str_: 0,
            mnd: 0,
            dex: 0,
            wll: 0,
            max_hp: 40,
            hp,
            xp,
            xp_to_next: 80,
            back_row: false,
            afflictions: Vec::new(),
        }
    }

    #[test]
    fn the_worst_hurt_standing_hero_who_can_reach_a_salve_drinks_it() {
        let party =
            [hero("A", "explorer", 1, 0, 30), hero("B", "hunter", 1, 0, 10), hero("C", "hunter", 1, 0, 0)];
        let mut bag = RunBackpack::default();
        assert_eq!(who_drinks(&party, &bag), None, "nothing to drink");
        bag.pouches = vec![vec![(SALVE.into(), 2)], vec![], vec![]];
        assert_eq!(who_drinks(&party, &bag), Some(0), "B cannot reach into another pouch");
        bag.items = vec![(SALVE.into(), 1)];
        assert_eq!(who_drinks(&party, &bag), Some(1), "C is down, not hurt");
        assert_eq!(salves_held(&bag), 3);
        assert_eq!(who_drinks(&[hero("A", "explorer", 1, 0, 40)], &bag), None, "nobody is hurt");
    }

    fn charm(id: &str, spd: i32, worn: Option<usize>) -> GearLine {
        GearLine {
            gear_id: id.into(),
            name: id.into(),
            slot: "accessory".into(),
            class_key: String::new(),
            insurance: "standard".into(),
            family: String::new(),
            armor_weight: String::new(),
            tier: 1,
            equipped_hero_slot: worn,
            max_durability: 20,
            base_max_durability: 20,
            atk_bonus: 0,
            def_bonus: 0,
            spd_bonus: spd,
            affixes: Vec::new(),
            unique_key: String::new(),
            set_key: String::new(),
            reroll_cost: 0,
            ..Default::default()
        }
    }

    fn hunt(name: &str, progress: i32, accepted: bool, claimable: bool) -> HuntLine {
        HuntLine {
            name: name.into(),
            progress,
            target: 5,
            accepted,
            claimable,
            ..default()
        }
    }

    fn facts<'a>(heroes: &'a [HeroLine]) -> GoalFacts<'a> {
        GoalFacts {
            heroes,
            salts: 0,
            found: &[],
            vault: &[],
            hunts: &[],
            distance: 140,
            has_map: true,
            in_dungeon: false,
        }
    }

    #[test]
    fn how_far_out_is_only_said_to_a_party_with_a_map() {
        let party = [hero("Mara", "hunter", 3, 0, 40)];
        assert_eq!(
            goal_line(&facts(&party)).unwrap(),
            "Push to 200 m for stronger foes and richer loot"
        );
        let blind = GoalFacts { has_map: false, ..facts(&party) };
        assert_eq!(
            goal_line(&blind).unwrap(),
            "Push farther out for stronger foes and richer loot"
        );
        let inside = GoalFacts { in_dungeon: true, ..facts(&party) };
        assert_eq!(goal_line(&inside), None);
    }

    #[test]
    fn a_fallen_hero_comes_first_only_with_a_salt_to_spend() {
        let party = [hero("Mara", "hunter", 3, 0, 40), hero("Corin", "hunter", 2, 0, 0)];
        assert!(goal_line(&facts(&party)).unwrap().starts_with("Push"));
        let salted = GoalFacts { salts: 1, ..facts(&party) };
        assert_eq!(goal_line(&salted).unwrap(), "Get Corin back up with a Waking Salt");
    }

    #[test]
    fn a_found_piece_is_asked_for_only_when_it_would_help() {
        let party = [hero("Mara", "hunter", 3, 0, 40)];
        let worn = [charm("band", 3, Some(0)), charm("ring", 3, Some(0))];
        let weaker = [charm("twist", 2, None)];
        let f = GoalFacts { vault: &worn, found: &weaker, ..facts(&party) };
        assert!(goal_line(&f).unwrap().starts_with("Push"));
        let better = [charm("loop", 5, None)];
        let f = GoalFacts { vault: &worn, found: &better, ..facts(&party) };
        assert_eq!(goal_line(&f).unwrap(), "Equip loop on Mara");
    }

    #[test]
    fn the_hunt_closest_to_done_is_the_one_named() {
        let party = [hero("Mara", "hunter", 3, 0, 40)];
        let board = [
            hunt("Boar Cull", 2, true, false),
            hunt("Wolf Cull", 4, true, false),
            hunt("Not Mine", 5, false, false),
        ];
        let f = GoalFacts { hunts: &board, ..facts(&party) };
        assert_eq!(goal_line(&f).unwrap(), "Hunt: Wolf Cull, 4 of 5");
        let done = [hunt("Boar Cull", 5, true, true)];
        let f = GoalFacts { hunts: &done, ..facts(&party) };
        assert_eq!(goal_line(&f).unwrap(), "Hunt done: claim Boar Cull at the Bounty Board");
    }

    #[test]
    fn the_party_card_shows_health_and_what_has_hold_of_a_hero() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.init_resource::<Overlay>();
        app.init_resource::<XpGains>();
        let mut mara = hero("Mara", "hunter", 3, 0, 31);
        app.insert_resource(PartyRoster { heroes: vec![mara.clone()], ..default() });
        app.add_systems(Update, render_party_strip);
        let words = |app: &mut App| {
            app.update();
            let mut q = app.world_mut().query::<&Text>();
            q.iter(app.world()).map(|t| t.0.clone()).collect::<Vec<_>>()
        };
        let fine = words(&mut app);
        assert!(fine.contains(&"31/40".to_string()) && !fine.contains(&"Poison".to_string()), "{fine:?}");
        mara.hp = 12;
        mara.afflictions = vec!["poison".into()];
        app.world_mut().resource_mut::<PartyRoster>().heroes = vec![mara];
        let hurt = words(&mut app);
        assert!(hurt.contains(&"12/40".to_string()) && hurt.contains(&"Poison".to_string()), "{hurt:?}");
    }

    #[test]
    fn earned_experience_is_called_out_then_goes_quiet() {
        let mut gains = XpGains::default();
        gains.watch(&[hero("Mara", "hunter", 3, 10, 40)], 0.0);
        assert_eq!(gains.of(0), None, "the first look has nothing to compare");
        gains.watch(&[hero("Mara", "hunter", 3, 22, 40)], 1.0);
        assert_eq!(gains.of(0).map(|g| (g.xp, g.levelled)), Some((12, false)));
        gains.watch(&[hero("Mara", "hunter", 3, 22, 40)], 1.0 + GAIN_SECS);
        assert_eq!(gains.of(0), None);
        gains.watch(&[hero("Mara", "hunter", 4, 2, 40)], 20.0);
        assert_eq!(gains.of(0).map(|g| g.levelled), Some(true));
        // A new dive starts everyone over, which is not news.
        gains.watch(&[hero("Mara", "hunter", 1, 0, 40)], 30.0);
        assert_eq!(gains.of(0), None);
    }

    #[test]
    fn the_progress_line_names_what_the_next_level_teaches() {
        let class = "hunter";
        let kit = meld_proto::skills::skills_for_class(class);
        let learned = kit.iter().find(|s| s.unlock > 1).expect("the Hunter learns something");
        let h = hero("Mara", class, learned.unlock - 1, 56, 40);
        assert_eq!(
            level_progress_line(&h),
            format!("24 XP to Lv {}  \u{b7}  teaches {}", learned.unlock, next_lesson(class, h.level).unwrap())
        );
    }

    #[test]
    fn a_floor_goal_names_every_goal_and_counts_down() {
        let g = FloorGoal {
            floor: 3,
            boss_beaten: Some(false),
            reach_level: Some(30),
            short: vec![("Ada".to_string(), 2)],
            survive_ms: None,
            time_limit_ms: Some(240_000),
            remaining_ms: Some(61_500),
            way_on_open: false,
            ..Default::default()
        };
        assert_eq!(
            floor_goal_lines(&g),
            ["Beat the boss", "Get a hero to level 30 (Ada -2)", "Reach the way on"]
        );
        let clock = GoalClock { said: Some(FloorGoal { falling_ms: Some(30_000), ..g.clone() }), at: 10.0 };
        assert_eq!(clock.reads(11.5), Some(("1:00".to_string(), false)));
        assert_eq!(clock.reads(45.0), Some(("0:27".to_string(), true)));
        assert_eq!(clock.reads(900.0), Some(("0:00".to_string(), true)));
        let hold = FloorGoal {
            floor: 2,
            survive_ms: Some(450_000),
            remaining_ms: Some(91_000),
            ..Default::default()
        };
        assert_eq!(floor_goal_lines(&hold), ["Hold out"]);
        let held = FloorGoal { way_on_open: true, remaining_ms: Some(0), ..hold };
        assert_eq!(floor_goal_lines(&held), ["Held", "The way on is open"]);
        assert_eq!(GoalClock { said: Some(held), at: 0.0 }.reads(1.0), None, "a floor that was held has no clock");
        let hunt = FloorGoal { floor: 1, elites_left: Some(2), elite_way: Some("north-east".into()), ..Default::default() };
        assert_eq!(floor_goal_lines(&hunt), ["Hunt the elites (2 left)", "Nearest: north-east"]);
        let hunted = FloorGoal { elites_left: Some(0), elite_way: None, way_on_open: true, ..hunt };
        assert_eq!(floor_goal_lines(&hunted), ["Elites beaten", "The way on is open"]);
        let shop = FloorGoal { floor: 4, shop: true, way_on_open: true, ..Default::default() };
        assert_eq!(floor_goal_lines(&shop)[0], "Rest and trade at the inn");
        assert!(floor_goal_lines(&Default::default()).is_empty(), "a floor with no goal says nothing");
    }

    /// DG-35: a floor of several levels is one floor number, its level beside it, and
    /// the line says where its way on is.
    #[test]
    fn a_floor_of_several_levels_names_the_level_and_where_the_way_on_is() {
        let g = FloorGoal {
            floor: 4,
            number: 3,
            level: 1,
            levels: 3,
            time_limit_ms: Some(300_000),
            remaining_ms: Some(133_000),
            ..Default::default()
        };
        assert_eq!(floor_goal_lines(&g), ["Reach the way on", "The way on is on level 3"]);
        let raced = FloorGoal { way_on_open: true, ..g.clone() };
        assert_eq!(floor_goal_lines(&raced), ["Reach the way on", "The way on is open, on level 3"]);
        let last = FloorGoal { floor: 6, level: 3, way_on_open: true, ..g.clone() };
        assert_eq!(floor_goal_lines(&last), ["Reach the way on", "The way on is open"]);
        assert_eq!(floor_label(4, (3, 0, 0)), "Floor 3");
        assert_eq!(floor_label(4, (0, 0, 0)), "Floor 5", "an older server sends no number");
    }
}
