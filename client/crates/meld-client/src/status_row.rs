//! The row of condition icons each fighter wears. One lands, one goes, and the rest slide up.

use std::collections::HashMap;

use bevy::prelude::*;

use crate::battle::{status_effects, BattleActor, BADGES_UP, STATUS_BADGE};
use crate::feel::BattleFeel;
use crate::stature::Reach;
use crate::{hd2d, BattleData, StatusIconLayer};
use meld_client::net::CombatantView;

const GAP: f32 = 3.0;

/// How many conditions a body draws before the row is cut short.
///
/// A cap rather than no cap because the row is centred on the sprite and grows in BOTH
/// directions: past this it is wider than the creature it belongs to and starts overlapping
/// its neighbours in a five-body pack, which is the point at which showing everything stops
/// telling you anything. The order `status_effects` returns is debuffs first, so what
/// survives the cut is what is being done TO the body.
const MOST: usize = 5;

/// A frame longer than this still moves the row only this far.
const LONGEST_FRAME: f32 = 0.05;

fn width(n: usize) -> f32 {
    let n = n.max(1) as f32;
    n * STATUS_BADGE + (n - 1.0) * GAP
}

/// The middle of icon `i` of `n`, from the middle of the row.
fn slot(i: usize, n: usize) -> f32 {
    (i as f32 + 0.5) * STATUS_BADGE + i as f32 * GAP - width(n) * 0.5
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Spot {
    Above,
    /// Left of the head, clear of the line a boss is speaking.
    Aside,
    /// Left of the body, where the turn bar or its own height leaves no room above.
    Beside,
}

/// What is left of a jump: it is added to where a thing belongs and runs down to nothing.
fn settle(slip: Vec2, pace: f32, dt: f32) -> Vec2 {
    let left = slip * (-pace * dt).exp();
    if left.length_squared() < 0.04 { Vec2::ZERO } else { left }
}

struct Icon {
    kind: &'static str,
    slot: f32,
    slip: f32,
    /// Its size when it last started to land or to go, and how far through that it is.
    from: f32,
    t: f32,
    going: bool,
}

impl Icon {
    fn landing(kind: &'static str, slot: f32) -> Self {
        Self { kind, slot, slip: 0.0, from: 0.0, t: 0.0, going: false }
    }

    fn turn(&mut self, going: bool) {
        if self.going != going {
            self.from = self.size();
            self.t = 0.0;
            self.going = going;
        }
    }

    fn size(&self) -> f32 {
        if self.going {
            return self.from * (1.0 - self.t * self.t);
        }
        let back = self.t - 1.0;
        let eased = 1.0 + 2.7 * back * back * back + 1.7 * back * back;
        self.from + (1.0 - self.from) * eased
    }
}

struct Row {
    spot: Spot,
    count: usize,
    /// The middle of the row on the screen, once it has stopped moving.
    home: Vec2,
    slip: Vec2,
    icons: Vec<Icon>,
}

impl Row {
    /// `place` is where the middle of a row of that many icons goes, from this frame's camera.
    fn step(&mut self, dt: f32, spot: Spot, wants: &[&'static str], place: impl Fn(Spot, usize) -> Option<Vec2>, feel: &BattleFeel) {
        // An emptied row keeps its place while the last icons go.
        let count = if wants.is_empty() { self.count } else { wants.len() };
        if let Some(home) = place(spot, count) {
            if (spot, count) != (self.spot, self.count) {
                self.slip += place(self.spot, self.count).unwrap_or(self.home) - home;
                (self.spot, self.count) = (spot, count);
            }
            self.home = home;
        }
        for icon in &mut self.icons {
            icon.turn(!wants.contains(&icon.kind));
        }
        for (i, kind) in wants.iter().enumerate() {
            let at = slot(i, count);
            match self.icons.iter_mut().find(|k| k.kind == *kind) {
                Some(icon) => {
                    icon.slip += icon.slot - at;
                    icon.slot = at;
                }
                None => self.icons.push(Icon::landing(kind, at)),
            }
        }
        self.slip = settle(self.slip, feel.badge_glide, dt);
        for icon in &mut self.icons {
            let ttl = if icon.going { feel.badge_out_ttl } else { feel.badge_in_ttl };
            icon.t = (icon.t + dt / ttl).min(1.0);
            icon.slip = settle(Vec2::X * icon.slip, feel.badge_glide, dt).x;
        }
        self.icons.retain(|k| !(k.going && k.t >= 1.0));
    }

    /// The middle of each icon on the screen, and its size.
    fn drawn(&self) -> impl Iterator<Item = (&'static str, Vec2, f32)> + '_ {
        self.icons.iter().map(|k| (k.kind, self.home + self.slip + Vec2::X * (k.slot + k.slip), k.size()))
    }
}

#[derive(Resource, Default)]
pub(crate) struct StatusRows(HashMap<String, Row>);

impl StatusRows {
    /// Whose icon is at `at`, which it is, and the middle of it.
    fn under(&self, at: Vec2) -> Option<(&str, &'static str, Vec2)> {
        let near = Vec2::splat(STATUS_BADGE * 0.5 + GAP * 0.5);
        self.0.iter().find_map(|(id, row)| {
            let on = |(kind, mid, _): (&'static str, Vec2, f32)| {
                let d = (at - mid).abs();
                (d.x <= near.x && d.y <= near.y).then_some((id.as_str(), kind, mid))
            };
            row.drawn().find_map(on)
        })
    }

    /// Where `id`'s icons come to rest, for whatever has to keep off them.
    pub(crate) fn rect(&self, id: &str) -> Option<Rect> {
        let row = self.0.get(id).filter(|r| r.icons.iter().any(|k| !k.going))?;
        Some(Rect::from_center_size(row.home, Vec2::new(width(row.count), STATUS_BADGE + 6.0)))
    }
}

/// `top` is the top edge a row over the head would have, and `bar` the bottom of the turn bar.
/// A row the bar moved goes back only once there is `slack` to spare, since the bar grows and
/// shrinks a rail as fighters speed up.
fn choose(was: Option<Spot>, tall: bool, aside: bool, top: f32, bar: f32, slack: f32) -> Spot {
    let roof = if was == Some(Spot::Beside) { bar + slack } else { bar };
    match () {
        _ if tall || top < roof => Spot::Beside,
        _ if aside => Spot::Aside,
        _ => Spot::Above,
    }
}

/// How far a row's top edge is under the point it is placed from.
fn top_of(spot: Spot) -> f32 {
    match spot {
        Spot::Above => -(STATUS_BADGE + 6.0),
        Spot::Aside => 0.0,
        Spot::Beside => -STATUS_BADGE * 0.5,
    }
}

/// How far left of that point its middle is.
fn left_of(spot: Spot, n: usize) -> f32 {
    match spot {
        Spot::Above => 0.0,
        Spot::Aside => width(n) * 0.5 + STATUS_BADGE,
        Spot::Beside => width(n) * 0.5 + SHOULDER_GAP,
    }
}

const SHOULDER: (f32, f32) = (1.1, 1.2);

/// From the feet of somebody too tall for icons overhead to where its row is placed from.
pub(crate) fn shoulder(c: &CombatantView, cam: &GlobalTransform) -> Vec3 {
    let (out, up) = if crate::allfather::is_him(c) { crate::allfather::SHOULDER } else { SHOULDER };
    cam.left() * out + Vec3::Y * up
}

/// How far left of that place the row's right edge is.
pub(crate) const SHOULDER_GAP: f32 = STATUS_BADGE * 1.4;

pub(crate) fn move_status_rows(
    battle: Res<BattleData>,
    time: Res<Time>,
    feel: Res<BattleFeel>,
    cam_q: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    actors: Query<(&BattleActor, &GlobalTransform, Option<&Reach>)>,
    words: Res<crate::boss_words::BossWords>,
    mut rows: ResMut<StatusRows>,
) {
    let dt = time.delta_secs().min(LONGEST_FRAME);
    let bar = crate::turn_order::bar_bottom(&battle);
    let speaking = words.speaking();
    let cam = cam_q.iter().next();
    for c in battle.combatants.iter().filter(|c| c.hp > 0) {
        let wants: Vec<&'static str> = status_effects(&c.statuses).into_iter().take(MOST).map(|(kind, _)| kind).collect();
        let was = rows.0.get(&c.id).map(|r| r.spot);
        if wants.is_empty() && was.is_none() {
            continue;
        }
        let body = actors.iter().find(|(a, ..)| a.id == c.id);
        let tall = body.and_then(|(_, _, reach)| reach).is_some_and(|r| r.0 > BADGES_UP);
        let place = |spot: Spot, n: usize| {
            let (_, gt, _) = body?;
            let (cam, cam_tf) = cam?;
            let from = match spot {
                Spot::Above => Vec3::Y * BADGES_UP,
                Spot::Aside => Vec3::Y * hd2d::sprite_head_y(hd2d::SPRITE_QUAD_HEIGHT * hd2d::HERO_SPRITE_SCALE),
                Spot::Beside if tall => shoulder(c, cam_tf),
                Spot::Beside => Vec3::Y * SHOULDER.1,
            };
            let at = cam.world_to_viewport(cam_tf, gt.translation() + from).ok()?;
            Some(at + Vec2::new(-left_of(spot, n), top_of(spot) + STATUS_BADGE * 0.5))
        };
        // A boss's line is drawn at the height the icons ride, so a hero wears them beside the head.
        let aside = speaking && body.is_some_and(|(a, ..)| !a.class.is_empty());
        let over = if aside { Spot::Aside } else { Spot::Above };
        let top = place(over, wants.len()).map(|at| at.y - STATUS_BADGE * 0.5);
        let spot = match top {
            Some(top) => choose(was, tall, aside, top, bar, feel.badge_slack),
            None => was.unwrap_or(over),
        };
        if was.is_none() {
            let Some(home) = place(spot, wants.len()) else { continue };
            let row = Row { spot, count: wants.len(), home, slip: Vec2::ZERO, icons: Vec::new() };
            rows.0.insert(c.id.clone(), row);
        }
        if let Some(row) = rows.0.get_mut(&c.id) {
            row.step(dt, spot, &wants, place, &feel);
        }
    }
    // The dead, and whoever has left, let go of theirs where they last were.
    let up = |id: &str| battle.combatants.iter().any(|c| c.id == id && c.hp > 0);
    for (_, row) in rows.0.iter_mut().filter(|(id, _)| !up(id)) {
        row.step(dt, row.spot, &[], |_, _| None, &feel);
    }
    rows.0.retain(|_, row| !row.icons.is_empty());
}

/// One icon on the screen.
#[derive(Component)]
pub(crate) struct Badge {
    who: String,
    kind: &'static str,
}

pub(crate) fn draw_status_rows(
    mut commands: Commands,
    rows: Res<StatusRows>,
    layer: Query<Entity, With<StatusIconLayer>>,
    mut badges: Query<(Entity, &Badge, &mut Node, &mut UiTransform, &mut ImageNode)>,
) {
    let Some(layer) = layer.iter().next() else {
        commands.spawn((
            StatusIconLayer,
            Pickable::IGNORE,
            Node { width: Val::Percent(100.0), height: Val::Percent(100.0), position_type: PositionType::Absolute, ..default() },
        ));
        return;
    };
    let mut wanted: HashMap<(&str, &'static str), (Vec2, f32)> = HashMap::new();
    for (id, row) in &rows.0 {
        wanted.extend(row.drawn().map(|(kind, at, size)| ((id.as_str(), kind), (at - Vec2::splat(STATUS_BADGE * 0.5), size))));
    }
    for (e, badge, mut node, mut tf, mut image) in &mut badges {
        let Some((at, size)) = wanted.remove(&(badge.who.as_str(), badge.kind)) else {
            commands.entity(e).despawn();
            continue;
        };
        if node.left != Val::Px(at.x) || node.top != Val::Px(at.y) {
            (node.left, node.top) = (Val::Px(at.x), Val::Px(at.y));
        }
        if tf.scale != Vec2::splat(size) {
            tf.scale = Vec2::splat(size);
            image.color = Color::WHITE.with_alpha(size.clamp(0.0, 1.0));
        }
    }
    for ((who, kind), (at, size)) in wanted {
        let badge = commands.spawn((crate::icons::badge(kind, STATUS_BADGE), Badge { who: who.to_string(), kind }, Pickable::IGNORE, ChildOf(layer))).id();
        commands.entity(badge).insert((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(at.x),
                top: Val::Px(at.y),
                width: Val::Px(STATUS_BADGE),
                height: Val::Px(STATUS_BADGE),
                ..default()
            },
            UiTransform::from_scale(Vec2::splat(size)),
        ));
    }
}

/// What a condition does to whoever wears it.
fn does(kind: &str, statuses: &[String]) -> String {
    let num = |token: &str| statuses.iter().find_map(|s| s.strip_prefix(token)?.parse::<i32>().ok()).unwrap_or(0);
    let out_of = |token: &str| {
        let pair = statuses.iter().find_map(|s| s.strip_prefix(token)?.split_once(':'));
        pair.unwrap_or(("0", "?"))
    };
    use meld_proto::statuses as st;
    let words = match kind {
        "ail_hunted" => "The whole pack goes for this hero. Guard, or thin the pack out.",
        "ail_again" => "Struck with its last turn. A second blow running will be paid back.",
        "ail_late" => "A slow blow is on its way. Guard before it lands.",
        "ail_undoes" => "The first time it is badly hurt, it goes back to full health.",
        "ail_foreseen" => "Has seen what you do most. That does less to it.",
        "ail_lit" => "The Signalman strikes this hero next. Guard.",
        "ail_heat" => {
            let (now, at) = out_of(st::HEAT_TOKEN);
            return format!("Skills heat it up: {now} of {at}. When it is full it bursts over everyone.");
        }
        "ail_wound_up" => "A Winder got away to her, so her Cogwright has more health.",
        "ail_spored" => "Full of spores. Loses its turns until somebody strikes it.",
        "ail_in_bloom" => "Something that got up on her floor still stands, so her pods grow back faster.",
        "ail_held" => "A Chair has hold of this hero and squeezes every turn. Guard to get free.",
        "ail_plate" => {
            let (now, of) = out_of(st::PLATE_TOKEN);
            return format!("Struck by {now} of {of}. One blow from each hero and he heals you all. A second from anyone spills it.");
        }
        "ail_served" => "Has struck the Waiter. A second blow spills his plate.",
        "ail_courses" => {
            let (now, of) = out_of(st::COURSES_TOKEN);
            return format!("Has eaten {now} of {of} courses. Each one heals it and makes its blow worse.");
        }
        "ail_greedy" => "You took too much from his table, so he heals more.",
        "ail_open" => "Stands helpless, and every blow on it lands far harder.",
        "ail_blazed" => "Takes more damage from everyone.",
        "ail_no_cover" => "Enemies on more than one side. The back row takes blows in full, and those behind hit harder.",
        "ail_distracted" => "Misses more often, and the party can get away.",
        "ail_haste" => "Its turns come faster.",
        "ail_braced" => "Guarding. Its next turn comes sooner.",
        "ail_steadied" => "Shrugged off a blow it resists. Its turns come faster for a moment.",
        "ail_slowed" => "Its turns come slower.",
        "ail_paralyzed" => "Loses its turns until it shakes this off.",
        "ail_frenzied" => "Attacks by itself, without orders, until it is healed.",
        "ail_confused" => "May hit the wrong one. A blow brings it round.",
        "ail_dread" => "Too frightened to attack. A blow brings it round.",
        "ail_blinded" => "Misses more often.",
        "ail_wasting" => "Loses a lot of health every turn, until another hero heals it.",
        "ail_poison" | "ail_burn" => "Loses health every turn, until it is cured.",
        "ail_barrier" => return format!("Stops the next {} blows whole. Mind and ghostly attacks go through.", num("barrier:")),
        "ail_regen" => return format!("Heals {} health every few seconds. Fades.", num("regen:")),
        "ail_evasion" => return format!("{}% more likely to dodge. Fades every turn.", num("evasion:")),
        _ => "",
    };
    words.to_string()
}

const SIGN_WIDTH: f32 = 250.0;

#[derive(Component)]
pub(crate) struct BadgeSign;

/// Point at an icon to read it. The icons take no presses of their own, so a body behind one
/// can still be aimed at, and what is under the pointer is worked out from where they are drawn.
pub(crate) fn read_a_badge(
    mut commands: Commands,
    battle: Res<BattleData>,
    rows: Res<StatusRows>,
    windows: Query<&Window>,
    signs: Query<Entity, With<BadgeSign>>,
    mut shown: Local<Option<u64>>,
) {
    let window = windows.iter().next();
    let under = window.and_then(|w| {
        let at = w.cursor_position()?;
        let (id, kind, spot) = rows.under(at)?;
        let c = battle.combatants.iter().find(|c| c.id == id)?;
        let name = status_effects(&c.statuses).into_iter().find(|(k, _)| *k == kind)?.1;
        Some((id.to_string(), name, does(kind, &c.statuses), spot, w.width()))
    });
    let key = under.as_ref().map(|(id, name, words, ..)| crate::glass::redraw_key(&(id, name, words)));
    if *shown == key && key.is_some() == !signs.is_empty() {
        return;
    }
    *shown = key;
    for e in &signs {
        commands.entity(e).despawn();
    }
    let Some((_, name, words, spot, wide)) = under else { return };
    put_up_a_sign(&mut commands, BadgeSign, Vec2::new(spot.x, spot.y + STATUS_BADGE), wide, name, words);
}

/// A card of words under `at`, in a window `wide` across.
pub(crate) fn put_up_a_sign(commands: &mut Commands, mark: impl Bundle, at: Vec2, wide: f32, name: &str, words: String) {
    commands
        .spawn((
            mark,
            Pickable::IGNORE,
            GlobalZIndex(80),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px((at.x - SIGN_WIDTH * 0.5).clamp(8.0, (wide - SIGN_WIDTH - 8.0).max(8.0))),
                top: Val::Px(at.y),
                width: Val::Px(SIGN_WIDTH),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(12.0)),
                row_gap: Val::Px(3.0),
                ..default()
            },
            crate::glass::Skin::Sign.node(),
        ))
        .with_children(|t| {
            t.spawn((crate::glass::text(name, 18.0, crate::glass::TITLE), Pickable::IGNORE));
            t.spawn((crate::glass::text(words, 14.0, crate::glass::TEXT), Pickable::IGNORE));
        });
}

pub(crate) fn forget_status_rows(mut rows: ResMut<StatusRows>) {
    rows.0.clear();
}

/// `MELD_AILS=1` with `MELD_BATTLE`: conditions come and go on both sides, and a creature
/// speeds up and slows down, which adds a rail to the turn bar and takes it away.
/// `MELD_AILS=still` leaves the mockup's own conditions alone.
pub(crate) fn mock_ails(time: Res<Time>, mut battle: ResMut<BattleData>, mut beat: Local<u32>) {
    if !crate::flags::battle_mockup_flag() || std::env::var("MELD_AILS").map_or(true, |v| v == "still") {
        return;
    }
    let now = (time.elapsed_secs() / 1.5) as u32;
    if now == *beat {
        return;
    }
    *beat = now;
    let on = |c: &mut meld_client::net::CombatantView, status: &str, yes: bool| {
        c.statuses.retain(|s| s != status);
        if yes {
            c.statuses.push(status.to_string());
        }
    };
    for c in &mut battle.combatants {
        match c.id.as_str() {
            "grendel" | "h2" => {
                on(c, "marked", now % 2 == 1);
                on(c, "poison", !now.is_multiple_of(3));
                on(c, "burn", now % 4 < 2);
            }
            "h4" => on(c, "braced", now % 4 < 2),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    fn place(spot: Spot, n: usize) -> Option<Vec2> {
        let from = if spot == Spot::Beside { Vec2::new(300.0, 260.0) } else { Vec2::new(300.0, 200.0) };
        Some(from + Vec2::new(-left_of(spot, n), top_of(spot) + STATUS_BADGE * 0.5))
    }

    fn row(wants: &[&'static str]) -> Row {
        let n = wants.len();
        let mut r = Row { spot: Spot::Above, count: n, home: place(Spot::Above, n).unwrap(), slip: Vec2::ZERO, icons: vec![] };
        for _ in 0..120 {
            r.step(DT, Spot::Above, wants, place, &BattleFeel::default());
        }
        r
    }

    fn at(r: &Row, kind: &str) -> Vec2 {
        r.drawn().find(|d| d.0 == kind).unwrap_or_else(|| panic!("no {kind}")).1
    }

    fn sizes(r: &mut Row, wants: &[&'static str], kind: &str) -> Vec<f32> {
        let mut seen = Vec::new();
        for _ in 0..60 {
            r.step(DT, r.spot, wants, place, &BattleFeel::default());
            match r.drawn().find(|d| d.0 == kind) {
                Some(d) => seen.push(d.2),
                None => break,
            }
        }
        seen
    }

    #[test]
    fn every_icon_says_what_it_does() {
        let all = [
            "web", "marked", "distracted", "hasted", "poison", "wasting", "burn", "barrier:5", "regen:3", "evasion:20",
            "row:back", "surrounded", "braced", "steadied", "lit", "heat:1:3", "wound_up", "spored", "in_bloom",
            "again", "late:3/12", "undoes", "foreseen", "held", "plate:1:4", "served", "courses:2:3", "greedy",
            "hunted", "trial_lies_open",
            "paralyzed", "frenzied", "confused", "dread", "blinded",
        ]
        .map(str::to_string);
        let source = include_str!("battle.rs");
        let body = source.split("fn status_effects").nth(1).unwrap().split("\n}\n").next().unwrap();
        let shown = status_effects(&all);
        assert_eq!(shown.len(), body.matches("v.push(").count(), "one of them is missing from this test");
        for (kind, name) in shown {
            assert!(does(kind, &all).len() > 15, "{name} says nothing");
        }
        assert!(does("ail_barrier", &all).contains(" 5 ") && does("ail_courses", &all).contains("2 of 3"));
    }

    #[test]
    fn the_icon_under_the_pointer_is_the_one_read() {
        let mut rows = StatusRows::default();
        rows.0.insert("a".into(), row(&["ail_poison", "ail_burn"]));
        let burn = at(&rows.0["a"], "ail_burn");
        assert_eq!(rows.under(burn).map(|u| (u.0, u.1)), Some(("a", "ail_burn")));
        assert!(rows.under(burn + Vec2::Y * STATUS_BADGE * 2.0).is_none());
    }

    #[test]
    fn a_new_condition_grows_in_past_its_size_and_settles() {
        let mut r = row(&["ail_poison"]);
        let seen = sizes(&mut r, &["ail_poison", "ail_burn"], "ail_burn");
        assert!(seen[0] < 0.5, "it popped straight in at {}", seen[0]);
        assert!(seen.iter().any(|s| *s > 1.04), "no overshoot");
        assert!((seen.last().unwrap() - 1.0).abs() < 1e-3);
    }

    #[test]
    fn an_ended_condition_shrinks_away_and_is_gone() {
        let mut r = row(&["ail_poison", "ail_burn"]);
        let seen = sizes(&mut r, &["ail_poison"], "ail_burn");
        assert!((5..60).contains(&seen.len()), "gone after {} frames", seen.len());
        assert!(seen[0] > 0.9 && seen.windows(2).all(|w| w[1] <= w[0]), "{seen:?}");
        assert_eq!(r.icons.len(), 1);
    }

    #[test]
    fn one_that_comes_back_while_going_carries_on_from_its_size() {
        let mut r = row(&["ail_poison", "ail_burn"]);
        let feel = BattleFeel::default();
        for _ in 0..6 {
            r.step(DT, Spot::Above, &["ail_poison"], place, &feel);
        }
        let shrunk = r.icons[1].size();
        r.icons[1].turn(false);
        assert!((r.icons[1].size() - shrunk).abs() < 1e-4);
    }

    #[test]
    fn nothing_that_stays_jumps_when_the_row_changes() {
        let feel = BattleFeel::default();
        let kinds = ["ail_blazed", "ail_poison", "ail_burn"];
        let turns: [(Spot, &[&'static str]); 5] = [
            (Spot::Above, &kinds[1..]),
            (Spot::Beside, &kinds[1..]),
            (Spot::Beside, &kinds),
            (Spot::Aside, &kinds[1..2]),
            (Spot::Above, &kinds),
        ];
        let mut r = row(&kinds);
        for (spot, wants) in turns {
            let mut before = at(&r, "ail_poison");
            let start = before;
            for _ in 0..60 {
                r.step(DT, spot, wants, place, &feel);
                let now = at(&r, "ail_poison");
                assert!(now.distance(before) < start.distance(place(spot, wants.len()).unwrap()).max(60.0) * 0.35, "{before} to {now}");
                before = now;
            }
            let i = wants.iter().position(|k| *k == "ail_poison").unwrap();
            let home = place(spot, wants.len()).unwrap() + Vec2::X * slot(i, wants.len());
            assert!(before.distance(home) < 0.5, "came to rest at {before}, not {home}");
        }
    }

    #[test]
    fn a_row_keeps_up_with_the_camera_exactly() {
        let mut r = row(&["ail_poison"]);
        r.step(DT, Spot::Beside, &["ail_poison"], place, &BattleFeel::default());
        let (slip, was) = (r.slip, r.home);
        let moved = |spot: Spot, n: usize| place(spot, n).map(|p| p + Vec2::new(90.0, -40.0));
        r.step(0.0, Spot::Beside, &["ail_poison"], moved, &BattleFeel::default());
        assert_eq!(r.slip, slip);
        assert_eq!(r.home, was + Vec2::new(90.0, -40.0));
    }

    #[test]
    fn a_rail_coming_and_going_on_the_turn_bar_moves_a_row_once() {
        let fighter = |statuses: &[&str]| meld_client::net::CombatantView {
            id: "m".into(),
            name: "Boar".into(),
            hp: 1,
            max_hp: 1,
            gauge: 0.0,
            is_player: false,
            player_id: None,
            level: 1,
            statuses: statuses.iter().map(|s| s.to_string()).collect(),
        };
        let bar = |statuses: &[&str]| crate::turn_order::bar_bottom(&BattleData { combatants: vec![fighter(statuses)], ..default() });
        let (low, high) = (bar(&["braced"]), bar(&[]));
        assert!(low > high, "guarding adds no rail");
        let slack = BattleFeel::default().badge_slack;
        for top in (high as i32..low as i32).map(|y| y as f32) {
            let mut spot = choose(None, false, false, top, low, slack);
            assert_eq!(spot, Spot::Beside);
            for bar in [high, low, high] {
                spot = choose(Some(spot), false, false, top, bar, slack);
                assert_eq!(spot, Spot::Beside, "flipped at {top}");
            }
        }
        assert_eq!(choose(Some(Spot::Beside), false, false, low + slack + 1.0, low, slack), Spot::Above);
    }

    fn app(rows: StatusRows) -> App {
        let mut app = App::new();
        app.insert_resource(rows).add_systems(Update, draw_status_rows);
        app.update();
        app.update();
        app
    }

    fn badges(app: &mut App) -> Vec<Entity> {
        let mut found: Vec<Entity> = app.world_mut().query_filtered::<Entity, With<Badge>>().iter(app.world()).collect();
        found.sort();
        found
    }

    #[test]
    fn an_icon_stays_the_same_one_while_others_come_and_go() {
        let mut app = app(StatusRows([("m".to_string(), row(&["ail_poison"]))].into()));
        let first = badges(&mut app);
        assert_eq!(first.len(), 1);
        let step = |app: &mut App, wants: &[&'static str]| {
            let mut rows = app.world_mut().resource_mut::<StatusRows>();
            rows.0.get_mut("m").unwrap().step(DT, Spot::Above, wants, place, &BattleFeel::default());
            app.update();
        };
        step(&mut app, &["ail_blazed", "ail_poison"]);
        let both = badges(&mut app);
        assert!(both.len() == 2 && both.contains(&first[0]));
        for _ in 0..60 {
            step(&mut app, &["ail_poison"]);
        }
        assert_eq!(badges(&mut app), first);
    }

    #[test]
    fn a_body_that_falls_or_leaves_takes_its_icons_with_it() {
        let mut app = app(StatusRows([("m".to_string(), row(&["ail_poison"])), ("gone".to_string(), row(&["ail_burn"]))].into()));
        assert_eq!(badges(&mut app).len(), 2);
        let dead = meld_client::net::CombatantView {
            id: "m".into(),
            name: "Boar".into(),
            hp: 0,
            max_hp: 1,
            gauge: 0.0,
            is_player: false,
            player_id: None,
            level: 1,
            statuses: vec!["poison".into()],
        };
        app.insert_resource(BattleData { combatants: vec![dead], ..default() })
            .init_resource::<Time>()
            .init_resource::<BattleFeel>()
            .init_resource::<crate::boss_words::BossWords>()
            .add_systems(Update, move_status_rows.before(draw_status_rows));
        for _ in 0..60 {
            app.world_mut().resource_mut::<Time>().advance_by(std::time::Duration::from_secs_f32(DT));
            app.update();
        }
        assert!(badges(&mut app).is_empty() && app.world().resource::<StatusRows>().0.is_empty());
    }

    #[test]
    fn the_end_of_the_fight_forgets_every_row() {
        let mut app = app(StatusRows([("m".to_string(), row(&["ail_poison"]))].into()));
        app.add_systems(Update, forget_status_rows.before(draw_status_rows));
        app.update();
        assert!(badges(&mut app).is_empty());
    }
}
