//! The first delve's coaching: what each thing down there is and how to use it, said the
//! first time it is met, and the question asked at its stairs down.
//!
//! Only for an account that has not finished the first delve
//! (`meld_proto::delves::first_delve_done`), which the server sends nowhere else. A lesson
//! is said once per account: an action until it is done, a warning until it has been up long
//! enough to read. The stairs are asked about in every delve (`world.stair_ask`).

use bevy::ui::Pressed;

use super::*;

use crate::goal_hud::{salves_held, who_drinks};
use crate::overlays::{insurance_color, insurance_of};
use crate::tutorial::COACHING_Z;
use meld_client::net::HeroLine;
use meld_proto::enums::Insurance;
use meld_proto::realtime::world::{FloorGoal, StairAsk};

/// Under the goal line, which stands at `goal_hud::GOAL_TOP`.
const CAPTION_TOP: f32 = 88.0;
/// How near a thing must be for its lesson, in tiles. A creature's comes from farther off:
/// it is the one that moves.
const NEAR: f32 = 6.0;
const NEAR_CREATURE: f32 = 9.0;
/// How long a warning, which nothing the player does can finish, stays up.
const READ_SECS: f32 = 12.0;
/// How far a player walks before they have plainly found the keys.
const WALKED: f32 = 5.0;
/// A hero under this share of their health is told how to mend it.
pub(crate) const HURT: f32 = 0.6;

/// In the order they are said when several apply: what can kill the party first.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Lesson {
    Heal,
    /// Somebody is fighting the floor's elite alone.
    Help,
    Wound,
    Boss,
    Creature,
    Room,
    Trap,
    Equip,
    Chest,
    Gather,
    /// The floor with an innkeeper, and what is sold there.
    Inn,
    Exit,
    /// The three kinds of gear, and when each is lost.
    Gear,
    /// The clerk at that inn who puts things away and fetches them.
    Vault,
    Stair,
    Goal,
    /// The goal that asks for a level, which wants a way to go about it as well.
    GoalLevel,
    Walk,
    /// The explainer over the first fight, and the cards after the first trip home, the
    /// first defeat and the last stand. Never captions, so `Sight` never offers them.
    Fight,
    Homecoming,
    Defeat,
    LastStand,
    /// Said in a fight, which stops for it (`guide`). Never a caption either.
    Jaws,
    Plates,
    Eye,
    Swell,
    Ambush,
    Surprise,
    Surrounded,
    /// The boss nobody beats.
    Unbeatable,
    /// A hit the creature resists.
    Resisted,
    /// The whole party went down and Tansy stood it up.
    Rescued,
}

impl Lesson {
    const ALL: [Lesson; 32] = [
        Lesson::Heal,
        Lesson::Help,
        Lesson::Wound,
        Lesson::Boss,
        Lesson::Creature,
        Lesson::Room,
        Lesson::Trap,
        Lesson::Equip,
        Lesson::Chest,
        Lesson::Gather,
        Lesson::Inn,
        Lesson::Exit,
        Lesson::Gear,
        Lesson::Vault,
        Lesson::Stair,
        Lesson::Goal,
        Lesson::GoalLevel,
        Lesson::Walk,
        Lesson::Fight,
        Lesson::Homecoming,
        Lesson::Defeat,
        Lesson::LastStand,
        Lesson::Jaws,
        Lesson::Plates,
        Lesson::Eye,
        Lesson::Swell,
        Lesson::Ambush,
        Lesson::Surprise,
        Lesson::Surrounded,
        Lesson::Unbeatable,
        Lesson::Resisted,
        Lesson::Rescued,
    ];

    /// Its name on the account (`onboarding::LESSONS`).
    fn key(self) -> &'static str {
        match self {
            Lesson::Heal => "heal",
            Lesson::Help => "help",
            Lesson::Wound => "wound",
            Lesson::Boss => "boss",
            Lesson::Creature => "creature",
            Lesson::Room => "room",
            Lesson::Trap => "trap",
            Lesson::Equip => "equip",
            Lesson::Chest => "chest",
            Lesson::Gather => "gather",
            Lesson::Inn => "inn",
            Lesson::Exit => "exit",
            Lesson::Gear => "gear",
            Lesson::Vault => "vault",
            Lesson::Stair => "stair",
            Lesson::Goal => "goal",
            Lesson::GoalLevel => "goal_level",
            Lesson::Walk => "walk",
            Lesson::Fight => "fight",
            Lesson::Homecoming => "homecoming",
            Lesson::Defeat => "defeat",
            Lesson::LastStand => "last_stand",
            Lesson::Jaws => "jaws",
            Lesson::Plates => "plates",
            Lesson::Eye => "eye",
            Lesson::Swell => "swell",
            Lesson::Ambush => "ambush",
            Lesson::Surprise => "surprise",
            Lesson::Surrounded => "surrounded",
            Lesson::Unbeatable => "unbeatable",
            Lesson::Resisted => "resisted",
            Lesson::Rescued => "rescued",
        }
    }

    /// Learned by reading it rather than by doing it.
    fn read_only(self) -> bool {
        matches!(
            self,
            Lesson::Help
                | Lesson::Wound
                | Lesson::Boss
                | Lesson::Creature
                | Lesson::Room
                | Lesson::Trap
                | Lesson::Inn
                | Lesson::Exit
                | Lesson::Gear
                | Lesson::Vault
                | Lesson::Stair
                | Lesson::Goal
                | Lesson::GoalLevel
        )
    }

    fn read_secs(self) -> f32 {
        if self == Lesson::Gear { 2.0 * READ_SECS } else { READ_SECS }
    }
}

/// Each kind of gear by the chest it comes in, and when it is lost.
const GEAR_KINDS: [(&str, Insurance, &str, &str); 3] = [
    ("chest_normal", Insurance::Standard, "Normal", "Lost if the party falls while a hero wears it."),
    ("chest_blue", Insurance::Insured, "Blue", "Once it's home, falling never takes it. It wears down each time its wearer falls, and the Forge can mend it."),
    ("chest_red", Insurance::Ephemeral, "Red", "The strongest, but only for this trip. It burns up when you go home, or when its wearer falls. Wear it now!"),
];

#[derive(Resource, Default)]
pub(crate) struct DelveCoach {
    learned: HashSet<Lesson>,
    /// Learned here and not yet told to the server.
    unsaved: Vec<Lesson>,
    showing: Option<Lesson>,
    shown_for: f32,
    walked: f32,
    was_at: Option<Vec2>,
    /// The fight under way is the one being explained.
    explaining: bool,
    /// What the account owned when this run began to be taught; `None` when it is not.
    owned_before: Option<Vec<String>>,
    /// What is being said now.
    line: Option<String>,
    /// Salves the party held when last looked, to see one drunk.
    salves: i32,
}

impl DelveCoach {
    pub(crate) fn learn(&mut self, lesson: Lesson) {
        if self.learned.insert(lesson) {
            self.unsaved.push(lesson);
        }
    }

    pub(crate) fn knows(&self, lesson: Lesson) -> bool {
        self.learned.contains(&lesson)
    }

    /// Taught on this run, and so to the end of it: meeting the last boss finishes the garden, which
    /// is what `coaching` goes by.
    pub(crate) fn sees_it_through(&self) -> bool {
        self.owned_before.is_some()
    }

    /// Starting from what the account has already learned.
    pub(crate) fn recalling(keys: &[String]) -> Self {
        let learned = Lesson::ALL.into_iter().filter(|l| keys.iter().any(|k| k == l.key())).collect();
        Self { learned, ..default() }
    }

    /// Knowing nothing, for the garden played again.
    pub(crate) fn afresh() -> Self {
        Self::default()
    }

    /// Everything has been said to this account before.
    pub(crate) fn past_teaching() -> Self {
        Self { learned: Lesson::ALL.into_iter().collect(), ..default() }
    }

    /// Whether the card that is up can be put away. A salve has to be drunk.
    fn can_close(&self) -> bool {
        self.line.is_some() && self.showing.is_some_and(|l| l != Lesson::Heal)
    }

    fn close(&mut self) {
        if let Some(l) = self.showing.filter(|_| self.can_close()) {
            self.learn(l);
        }
    }

    /// The lesson to show now, `dt` seconds after the last look.
    fn next(&mut self, sight: &Sight, dt: f32) -> Option<Lesson> {
        if let Some(l) = self.showing.filter(|l| l.read_only() && sight.applies(*l)) {
            self.shown_for += dt;
            if self.shown_for >= l.read_secs() {
                self.learn(l);
            }
        }
        let next = Lesson::ALL.into_iter().find(|l| !self.learned.contains(l) && sight.applies(*l));
        if next != self.showing {
            self.showing = next;
            self.shown_for = 0.0;
        }
        next
    }
}

/// What the party can see and what state it is in, as far as a lesson cares.
#[derive(Default)]
pub(crate) struct Sight {
    /// A hero worth healing, when there is a salve in the bag to heal them with.
    hurt: Option<String>,
    /// A found piece better than what is worn, and who it is for.
    upgrade: Option<(String, String)>,
    creature: bool,
    boss: bool,
    /// The boss whose wound only another hero can close.
    wasting: bool,
    /// There is a place in the party that somebody down here will take.
    room_for_more: bool,
    help: bool,
    chest: bool,
    node: bool,
    /// The rigged room (`meld_proto::rooms`) whose ground is close.
    room: Option<&'static meld_proto::rooms::RoomDef>,
    trap: bool,
    stair: bool,
    inn: bool,
    exit: bool,
    /// A blue or a red piece has been found.
    special_gear: bool,
    /// What the floor still wants before its way on opens.
    goal: Option<FloorGoal>,
}

impl Sight {
    fn applies(&self, lesson: Lesson) -> bool {
        match lesson {
            Lesson::Heal => self.hurt.is_some(),
            Lesson::Help => self.help,
            Lesson::Wound => self.boss && self.wasting,
            Lesson::Boss => self.boss,
            Lesson::Creature => self.creature,
            Lesson::Room => self.room.is_some(),
            Lesson::Trap => self.trap,
            Lesson::Equip => self.upgrade.is_some(),
            Lesson::Chest => self.chest,
            Lesson::Gather => self.node,
            Lesson::Inn => self.inn,
            Lesson::Exit => self.exit || self.inn,
            Lesson::Gear => self.special_gear || self.inn,
            Lesson::Vault => self.inn,
            Lesson::Stair => self.stair,
            Lesson::Goal => self.goal.is_some(),
            Lesson::GoalLevel => self.goal.as_ref().is_some_and(|g| g.reach_level.is_some()),
            Lesson::Walk => true,
            Lesson::Fight | Lesson::Homecoming | Lesson::Defeat | Lesson::LastStand => false,
            Lesson::Jaws | Lesson::Plates | Lesson::Eye | Lesson::Swell => false,
            Lesson::Ambush | Lesson::Surprise | Lesson::Surrounded | Lesson::Unbeatable | Lesson::Resisted => false,
            Lesson::Rescued => false,
        }
    }

    fn say(&self, lesson: Lesson) -> String {
        match lesson {
            Lesson::Walk => "Walk with W A S D or the arrow keys. The dark is ground nobody has \
                             seen yet: explore it. Press [C] at any time for your menu."
                .into(),
            Lesson::Creature => "A creature. It chases you once it sees you, and touching it \
                                 starts the fight. Come at its back to surprise it, and you \
                                 strike first. Let it reach yours and you are ambushed: it does."
                .into(),
            Lesson::Chest => "A chest. Stand next to it and press [E] to open it.".into(),
            Lesson::Gather => "Something to gather. Stand next to it, press [E], then keep still \
                               until it is done: walking stops it. Materials are for crafting in \
                               town."
                .into(),
            Lesson::Room => {
                let (name, warning) = self.room.map(|r| (r.name, r.warning)).unwrap_or_default();
                format!(
                    "The marked ground ahead is a trapped room: {name}. {warning} That only happens \
                     in a fight on that ground, so lead creatures off it first: they follow you."
                )
            }
            Lesson::Trap => "A trap. Walk around it. With a Shifter in your party you can stand \
                             next to it and press [E] to disarm it. It mostly works, but a slip sets it off."
                .into(),
            Lesson::Equip => {
                let (item, hero) = self.upgrade.clone().unwrap_or_default();
                format!(
                    "{item} is better than what {hero} has on. Press [C], choose Party, then \
                     {hero}'s Equipment, and put it on. Gear is what keeps you alive deeper down."
                )
            }
            Lesson::Heal => {
                let who = self.hurt.clone().unwrap_or_default();
                format!(
                    "Stop a moment. {who} is badly hurt, and wounds don't close on their own. Press [H] \
                     to drink a Bloom Salve, and then we'll go on. In a fight, choose Item."
                )
            }
            Lesson::Boss => "A boss. Going near it starts the fight, so heal first. When it \
                             prepares a big move, answer the mark on the floor. You can't stop it, but it hits softer."
                .into(),
            Lesson::Help => "Look, somebody is fighting that one all alone, and they're losing! \
                             Go and help them: walk into the creature and you're in the fight."
                .into(),
            Lesson::Wound if self.room_for_more => "This boss's bite keeps bleeding until ANOTHER hero \
                              heals it. It's too much for you as you are, but there's no other way \
                              down. Go in and hold on. I'll find somebody to help you!"
                .into(),
            Lesson::Wound => "This boss's bite keeps bleeding until ANOTHER hero heals it. Keep \
                              somebody who can mend on their feet."
                .into(),
            Lesson::Inn => "An inn! Nothing fights in here, so catch your breath. Stand next to the \
                            innkeeper, or anybody else here, and press [E]. For the chits you found down here you can rest, raise the \
                            fallen, buy potions and gear, or take a bounty on the next floor."
                .into(),
            Lesson::Exit => "There's a way home here. Look for them at inns; in the garden this is the only one. Step onto it to \
                             leave with everything you carry, or go on down for more. In the other \
                             delves, think hard: fall further down, and you lose what the run found."
                .into(),
            Lesson::Gear => "Gear comes in three kinds, and the color of a chest tells you which is inside. \
                             Whatever the kind, what you find in a delve is lost if the party falls before \
                             you get it home."
                .into(),
            Lesson::Vault => "See the Vault Clerk? What you put in their care is safe at home, however the trip \
                              ends. They fetch things you stored, too: down here, that's the only way to \
                              wear them. Both cost chits, and more for things worth more. They won't take red gear."
                .into(),
            Lesson::Stair => "The stairs down. Each floor is harder than the last, so step on \
                              only when you are healed: there is no way back up. You will be asked first."
                .into(),
            Lesson::Goal => format!(
                "Most floors have a goal, and the way on stays shut until it is met. {} You'll find \
                 it under the map, top right, with what is left to do.",
                self.goal.as_ref().map(what_it_wants).unwrap_or_default()
            ),
            Lesson::GoalLevel => {
                let level = self.goal.as_ref().and_then(|g| g.reach_level).unwrap_or_default();
                format!(
                    "This floor's goal is a level: its way on opens once ONE of your heroes is level \
                     {level}. Fighting is how you get there. Beaten creatures come back after a while, \
                     but they pay less each time, so look for new ones first."
                )
            }
            Lesson::Fight | Lesson::Homecoming | Lesson::Defeat | Lesson::LastStand => String::new(),
            Lesson::Jaws | Lesson::Plates | Lesson::Eye | Lesson::Swell => String::new(),
            Lesson::Ambush | Lesson::Surprise | Lesson::Surrounded | Lesson::Unbeatable | Lesson::Resisted => String::new(),
            Lesson::Rescued => String::new(),
        }
    }
}

/// What a floor's goal asks for, in a sentence.
fn what_it_wants(g: &FloorGoal) -> String {
    match g {
        FloorGoal { chase: Some(_), .. } => "Here it is a rabbit: run it down.".into(),
        FloorGoal { boss_beaten: Some(false), .. } => "Here it is a boss: find it and beat it.".into(),
        FloorGoal { reach_level: Some(level), .. } => format!("Here it is a level: get one hero to level {level}."),
        FloorGoal { elites_left: Some(_), .. } => "Here it is the elites: hunt down the big ones in bright colors.".into(),
        FloorGoal { survive_ms: Some(_), .. } => "Here it is to stay alive until the clock runs out.".into(),
        _ => String::new(),
    }
}

/// Whether this account is being taught: down a delve, and the first one not yet finished.
pub(crate) fn coaching(dungeon: &world_render::DungeonSceneRes, unlocks: &UnlocksRes) -> bool {
    dungeon.active
        && dungeon.delve
        && unlocks.loaded
        && new_to_it(unlocks)
        && someone_to_teach()
}

/// The garden is new to this account, or being played as if it were.
fn new_to_it(unlocks: &UnlocksRes) -> bool {
    unlocks.replaying.is_some() || !meld_proto::delves::first_delve_done(&unlocks.owned)
}

/// An unattended run has nobody to read a lesson or answer a question.
pub(crate) fn someone_to_teach() -> bool {
    !crate::flags::autoplay_flag() || crate::flags::coach_flag()
}

fn hurt_hero(heroes: &[HeroLine]) -> Option<&HeroLine> {
    heroes
        .iter()
        .filter(|h| h.hp > 0 && (h.hp as f32) < h.max_hp as f32 * HURT)
        .min_by(|a, b| (a.hp as f32 / a.max_hp as f32).total_cmp(&(b.hp as f32 / b.max_hp as f32)))
}

fn look_around(world: &Overworld, me: &OwEntity, sight: &mut Sight) {
    sight.help = world.entities.contains_key(crate::overworld::BRAWLER);
    for (id, e) in &world.entities {
        let far = Vec2::new(e.x - me.x, e.y - me.y).length();
        let near = far <= NEAR;
        match e.kind {
            EntityKind::Monster if far <= NEAR_CREATURE => {
                if e.boss.is_some() {
                    sight.boss = true;
                } else {
                    sight.creature = true;
                }
            }
            EntityKind::Chest if near && !e.opened => sight.chest = true,
            EntityKind::Resource if near => sight.node = true,
            EntityKind::Rigged if far <= e.radius + 1.0 => {
                sight.room = e.name.as_deref().and_then(meld_proto::rooms::room);
            }
            EntityKind::Trap if near => sight.trap = true,
            EntityKind::Stair if near => sight.stair = true,
            EntityKind::Portal if near && crate::overworld::is_walked_out_of(id) => sight.exit = true,
            _ => {}
        }
    }
}

#[derive(Component)]
pub(crate) struct CoachRoot;

#[derive(Component)]
pub(crate) struct GotItBtn;

/// Tansy's card goes when the player says so, unless something with the keys is over it.
pub(crate) fn close_the_lesson(
    keys: Res<ButtonInput<KeyCode>>,
    pressed: Query<(), (With<GotItBtn>, Added<Pressed>)>,
    overlay: Res<Overlay>,
    dungeon: Res<world_render::DungeonSceneRes>,
    mut coach: ResMut<DelveCoach>,
) {
    let free = overlay.kind.is_none() && dungeon.shop.is_none();
    if coach.can_close() && (!pressed.is_empty() || free && keys.just_pressed(KeyCode::Enter)) {
        coach.close();
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn coach_the_delve(
    time: Res<Time>,
    world: Res<Overworld>,
    session: Res<Session>,
    mut dungeon: ResMut<world_render::DungeonSceneRes>,
    unlocks: Res<UnlocksRes>,
    tutorial: Res<Tutorial>,
    roster: Res<PartyRoster>,
    backpack: Res<RunBackpack>,
    found: Res<RunGearData>,
    vault: Res<InventoryData>,
    report: Res<LootReport>,
    levelup: Res<LevelUpQueue>,
    joining: Res<crate::joining::Joining>,
    mut coach: ResMut<DelveCoach>,
) {
    let me = world.entities.get(&session.player_id);
    // Each of these has the player's attention, and most stand where a lesson would.
    let quiet = tutorial.show_run_popup
        || dungeon.stair_ask.is_some()
        || joining.0.is_some()
        || crate::battle::results_showing(&report, &levelup);
    let taught = coaching(&dungeon, &unlocks);
    if taught && coach.owned_before.is_none() {
        coach.owned_before = Some(unlocks.owned.clone());
    }
    let lesson = me.filter(|_| taught && !quiet).and_then(|me| {
        let at = Vec2::new(me.x, me.y);
        // A stair or a fight moves the party too: only a step counts as walking.
        coach.walked += coach.was_at.map_or(0.0, |was| was.distance(at)).min(1.0);
        coach.was_at = Some(at);
        if coach.walked >= WALKED {
            coach.learn(Lesson::Walk);
        }
        let salves = salves_held(&backpack);
        if salves < coach.salves {
            coach.learn(Lesson::Heal);
        }
        coach.salves = salves;
        if found.gear.iter().any(|g| g.equipped_hero_slot.is_some()) {
            coach.learn(Lesson::Equip);
        }
        let goal = dungeon.goal.as_ref();
        let mut sight = Sight {
            hurt: hurt_hero(&roster.heroes)
                .filter(|_| who_drinks(&roster.heroes, &backpack).is_some())
                .map(|h| h.name.clone()),
            upgrade: crate::goal_hud::unworn_upgrade(&roster.heroes, &found.gear, &vault.gear),
            wasting: dungeon.floor + 1 == meld_proto::delves::FIRST_WASTING_FLOOR,
            room_for_more: if unlocks.replaying.is_some() { roster.heroes.len() < 4 } else { unlocks.party_slots < 4 },
            goal: goal.filter(|g| !g.way_on_open).cloned(),
            inn: goal.is_some_and(|g| g.shop),
            special_gear: found.gear.iter().any(|g| insurance_of(&g.insurance) != Insurance::Standard),
            ..default()
        };
        if let Some(shop) = &dungeon.shop {
            let clerk = shop.keeper == meld_proto::keepers::Keeper::Vault.wire();
            coach.learn(if clerk { Lesson::Vault } else { Lesson::Inn });
        }
        look_around(&world, me, &mut sight);
        // A run starts on a way out: how to walk comes before how to leave.
        sight.exit &= coach.learned.contains(&Lesson::Walk);
        coach.next(&sight, time.delta_secs()).map(|l| (l, sight.say(l)))
    });
    let drink = lesson.as_ref().is_some_and(|(l, _)| *l == Lesson::Heal) && !crate::flags::autoplay_flag();
    if dungeon.told_to_drink != drink {
        dungeon.told_to_drink = drink;
    }
    let line = lesson.map(|(_, line)| line);
    if coach.line != line {
        coach.line = line;
    }
}

/// The lesson of the moment, under the goal line.
pub(crate) fn say_the_lesson(
    mut commands: Commands,
    coach: Res<DelveCoach>,
    wa: Option<Res<world_render::WorldAssets>>,
    root_q: Query<Entity, With<CoachRoot>>,
    mut shown: Local<Option<String>>,
) {
    let line = coach.line.clone();
    if *shown == line && root_q.is_empty() == line.is_none() {
        return;
    }
    for e in &root_q {
        commands.entity(e).despawn();
    }
    shown.clone_from(&line);
    let Some(line) = line else { return };
    commands
        .spawn((
            CoachRoot,
            GlobalZIndex(COACHING_Z),
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(CAPTION_TOP),
                left: Val::Px(0.0),
                right: Val::Px(0.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
        ))
        .with_children(|root| {
            root.spawn(glass::panel_capped(Val::Percent(70.0), Val::Px(540.0))).with_children(|p| {
                crate::guide::speak(p, wa.as_deref(), line, 16.0);
                if coach.showing == Some(Lesson::Gear) {
                    gear_kinds(p, wa.as_deref());
                }
                if coach.can_close() {
                    p.spawn(Node { justify_content: JustifyContent::FlexEnd, ..default() }).with_children(|row| {
                        let says = glass::text("Got it [Enter]", 14.0, glass::TITLE);
                        row.spawn((Button, GotItBtn, glass::chip(true))).with_child(says);
                    });
                }
            });
        });
}

fn gear_kinds(p: &mut ChildSpawnerCommands, wa: Option<&world_render::WorldAssets>) {
    for (chest, kind, name, fate) in GEAR_KINDS {
        p.spawn(Node { column_gap: Val::Px(12.0), align_items: AlignItems::Center, ..default() }).with_children(|row| {
            crate::icons::spawn_icon(row, wa, chest, 48.0);
            row.spawn(Node { flex_direction: FlexDirection::Column, flex_basis: Val::Px(0.0), flex_grow: 1.0, ..default() })
                .with_children(|words| {
                    let color = if kind == Insurance::Standard { glass::TITLE } else { insurance_color(kind) };
                    words.spawn(glass::text(name, 16.0, color));
                    words.spawn(glass::text(fate, 15.0, glass::TEXT));
                });
        });
    }
}

/// The first fight of a coached delve plays the battle explainer.
pub(crate) fn explain_the_first_fight(
    dungeon: Res<world_render::DungeonSceneRes>,
    unlocks: Res<UnlocksRes>,
    mut coach: ResMut<DelveCoach>,
    mut tutorial_run: ResMut<TutorialRun>,
) {
    if coaching(&dungeon, &unlocks) && !coach.learned.contains(&Lesson::Fight) {
        coach.explaining = true;
        coach.learn(Lesson::Creature);
        tutorial_run.battle_intro = Some(BattleIntroStep::TurnBar);
    }
}

/// The first fight waits while its explainer is read: nine cards are a long time to be hit
/// for. Nobody reads an unattended run's, which would never go on.
pub(crate) fn hold_the_fight_while_reading(
    net: NonSend<NetRes>,
    tutorial: Res<Tutorial>,
    mut tutorial_run: ResMut<TutorialRun>,
    battle: Res<BattleData>,
    dungeon: Res<world_render::DungeonSceneRes>,
    screen: Res<State<Screen>>,
    mut held: Local<Option<Screen>>,
) {
    let briefed = tutorial.show_run_popup && matches!(screen.get(), Screen::Overworld | Screen::Battle);
    let fighting = *screen.get() == Screen::Battle;
    let stopped = tutorial_run.battle_intro.is_some_and(|s| s.can_be_shown(&battle)) || tutorial_run.lesson.stop.is_some();
    let told = dungeon.told_to_drink && *screen.get() == Screen::Overworld;
    let reading = (briefed || stopped || told) && !crate::flags::autoplay_flag();
    // The server stops no fight that somebody else is in.
    let alone = battle.combatants.iter().filter(|c| c.is_player).all(|c| battle.your_ids.contains(&c.id));
    let waits = reading && fighting && alone;
    if tutorial_run.lesson.held != waits {
        tutorial_run.lesson.held = waits;
    }
    // Said again when a fight opens over the briefing: a step had already ended the first.
    let now = reading.then(|| screen.get().clone());
    if now != *held {
        *held = now;
        net.0.send(ClientCmd::HoldFight { hold: reading });
    }
}

/// A fight that ends under the explainer takes it down: left set, it would swallow the next
/// fight's orders.
pub(crate) fn put_the_explainer_away(
    mut coach: ResMut<DelveCoach>,
    mut tutorial_run: ResMut<TutorialRun>,
) {
    tutorial_run.battle_intro = None;
    if std::mem::take(&mut coach.explaining) {
        coach.learn(Lesson::Fight);
    }
}

/// Keep what was just learned on the account, so a restart does not teach it again.
pub(crate) fn save_the_lessons(net: NonSend<NetRes>, mut coach: ResMut<DelveCoach>) {
    if coach.unsaved.is_empty() {
        return;
    }
    for lesson in std::mem::take(&mut coach.unsaved) {
        net.0.send(ClientCmd::LessonLearned { lesson: lesson.key() });
    }
}

// ---------------------------------------------------------------- the way back --

/// Where the run summary leaves room for [`what_next_card`].
#[derive(Component)]
pub(crate) struct WhatNextSlot;

fn lesson_of(outcome: &str) -> Option<Lesson> {
    match outcome {
        "extracted" => Some(Lesson::Homecoming),
        "last_stand" => Some(Lesson::LastStand),
        "defeat" | "died" => Some(Lesson::Defeat),
        _ => None,
    }
}

/// The town's number key for `label`.
fn town_key(label: &str) -> usize {
    crate::city::CITY_DISTRICTS.iter().position(|d| d.label == label).map_or(0, |i| i + 1)
}

fn slot_level(slot: &str) -> Option<i32> {
    match meld_proto::unlocks::unlock(slot)?.trigger {
        meld_proto::unlocks::Trigger::HeroesAtLevel { level, .. } => Some(level),
        _ => None,
    }
}

/// What the run left the account with, then what to do about it.
fn what_next(lesson: Lesson, before: &[String], unlocks: &UnlocksRes, party: usize, gear: usize) -> (Vec<String>, Vec<String>) {
    use meld_proto::unlocks::{unlock, UnlockKind};
    let home = lesson != Lesson::Defeat;
    let owned = &unlocks.owned;
    let is_class = |k: &&String| unlock(k).is_some_and(|u| matches!(u.kind, UnlockKind::Class(_)));
    let mut earned: Vec<String> = owned
        .iter()
        .filter(|k| !before.contains(k))
        .filter_map(|k| unlock(k))
        .map(|u| match u.kind {
            UnlockKind::Class(_) => format!("A new hero: the {}.", u.name),
            _ => format!("{}.", u.name),
        })
        .collect();
    if home {
        earned.push("Everything you carried is in your storage chest.".into());
    } else if earned.is_empty() {
        earned.push("What this run found is lost. What you have unlocked is always yours.".into());
    }

    let mut next = Vec::new();
    let heroes = owned.iter().filter(is_class).count();
    let yard = town_key("The Drill Yard");
    if unlocks.party_slots > 1 && party >= unlocks.party_slots as usize {
        next.push(format!("Go to the Drill Yard [{yard}] to choose who comes with you."));
    } else if unlocks.party_slots > 1 && heroes > 1 {
        next.push(format!("Go to the Drill Yard [{yard}] and add another hero to your party."));
    } else if unlocks.party_slots > 1 {
        next.push("You have room for a second hero. Beat the Briarlord on floor 2 to earn the Hunter.".into());
    } else {
        next.push(format!(
            "You're not the only one down there. Get to floor {} and you'll meet the first of them.",
            meld_proto::delves::FIRST_WASTING_FLOOR
        ));
    }
    match unlocks.party_slots {
        n @ 2..=3 if !meld_proto::delves::first_delve_done(owned) => {
            let more = if n == 2 { "two more heroes" } else { "one more hero" };
            next.push(format!("You have room for {more}, and you'll meet them in the garden."));
        }
        2 => next.extend(slot_level("party_slot_3").map(|l| format!("At level {l} somebody will come and join you: a third hero."))),
        3 => next.extend(slot_level("party_slot_4").map(|l| format!("At level {l} somebody will come and join you: a fourth hero."))),
        _ => {}
    }
    if home && gear > 0 {
        next.push("Press [G] in town and put on the best of what you found.".into());
    }
    if meld_proto::delves::first_delve_done(owned) {
        next.push(format!("The Underfold [{}] is open to you now: ten floors, and harder.", town_key("The Underfold")));
    } else {
        next.push(format!(
            "Go back down the Sunken Garden [{}]. Every run starts at level 1, with fresh Bloom Salves.",
            town_key("The Sunken Garden")
        ));
        if unlocks.party_slots > 1 {
            next.push(format!(
                "Reach the last stand on floor {} to open the Underfold.",
                meld_proto::delves::LAST_STAND_FLOOR
            ));
        }
    }
    (earned, next)
}

/// What Tansy says of the fight nobody wins, and of what any other fall costs.
const I_PULLED_YOU_OUT: &str = "Don't feel bad: nobody beats that one. This time I pulled you out of there, safe, with \
                                everything you were carrying. Normally there's nobody to do that. Fall anywhere else \
                                and all you found on the way down is gone: supplies, chits and gear, even what you had \
                                put on. The gear you brought from town comes back with you, but it takes a beating, and \
                                the Forge has to mend it. So when you find a way home, think hard about taking it.";

/// After the first trip home and the first defeat, the run summary says what they earned.
/// Redrawn when an unlock lands: the server settles those after the run has ended.
pub(crate) fn what_next_card(
    mut commands: Commands,
    end: Res<EndInfo>,
    unlocks: Res<UnlocksRes>,
    session: Res<Session>,
    coach: Res<DelveCoach>,
    wa: Option<Res<world_render::WorldAssets>>,
    slot_q: Query<(Entity, Has<Children>), With<WhatNextSlot>>,
    mut shown: Local<Vec<String>>,
) {
    let Ok((slot, drawn)) = slot_q.single() else { return };
    let Some(lesson) = lesson_of(&end.outcome).filter(|l| !coach.learned.contains(l)) else { return };
    let Some(before) = coach.owned_before.as_ref() else { return };
    // The banner stands where this does, and says its own piece first.
    if unlocks.current.is_some() || !unlocks.pending.is_empty() {
        commands.entity(slot).despawn_related::<Children>();
        return;
    }
    let (earned, next) = what_next(lesson, before, &unlocks, session.party.len(), end.gear);
    let all: Vec<String> = earned.iter().chain(&next).cloned().collect();
    if drawn && *shown == all {
        return;
    }
    *shown = all;
    commands.entity(slot).despawn_related::<Children>().with_children(|slot| {
        slot.spawn(Node {
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(8.0),
            width: Val::Px(560.0),
            max_width: Val::Vw(90.0),
            ..default()
        })
        .with_children(|p| {
            if lesson == Lesson::LastStand {
                crate::guide::speak(p, wa.as_deref(), I_PULLED_YOU_OUT, 15.0);
            }
            for (title, lines) in [("What you earned", earned), ("What to do next", next)] {
                p.spawn(glass::text(title, 18.0, glass::TITLE));
                for line in lines {
                    p.spawn(glass::text(line, 15.0, glass::TEXT));
                }
            }
        });
    });
}

/// A party that falls with the question up is no longer on that stair: left set, it would hold
/// the next run still at its start.
pub(crate) fn forget_the_stair(mut dungeon: ResMut<world_render::DungeonSceneRes>) {
    dungeon.stair_ask = None;
    dungeon.told_to_drink = false;
}

/// Leaving the summary is having read it.
pub(crate) fn put_the_summary_away(end: Res<EndInfo>, mut coach: ResMut<DelveCoach>) {
    if coach.owned_before.take().is_some() {
        if let Some(lesson) = lesson_of(&end.outcome) {
            coach.learn(lesson);
        }
    }
}

// ---------------------------------------------------------------- the stairs --

#[derive(Component)]
pub(crate) struct StairAskRoot;
#[derive(Component)]
pub(crate) struct StairGoBtn;
#[derive(Component)]
pub(crate) struct StairStayBtn;

/// What the card says under its question.
fn stair_lines(ask: &StairAsk, heroes: &[HeroLine], salves: i32, opens_the_deep: bool) -> Vec<String> {
    if ask.home {
        return vec![
            "This ends the run. What you found comes home with you, except red gear, which burns.".into(),
            "Next time you start again from the first floor.".into(),
        ];
    }
    if ask.last_stand {
        let mut lines = vec![
            "Nobody has ever beaten what waits there, and there is no way back up.".into(),
            "You will fall. Everything you carry goes home with you.".into(),
        ];
        if opens_the_deep {
            lines.push("Standing there opens The Underfold to you.".into());
        }
        return lines;
    }
    let (low, high) = ask.levels;
    let mut lines = vec![format!("Monsters there are level {low} to {high}.")];
    if ask.boss {
        lines.push("A boss holds it.".into());
    }
    if let Some(best) = heroes.iter().map(|h| h.level).max() {
        lines.push(if (best as u32) < low {
            format!("Your best hero is only level {best}. Fight more up here first.")
        } else {
            format!("Your best hero is level {best}.")
        });
    }
    if let Some(h) = hurt_hero(heroes) {
        let how = if salves > 0 { "Press [H] to heal" } else { "Heal" };
        lines.push(format!("{} has {} of {} health left. {how} before you go.", h.name, h.hp, h.max_hp));
    }
    lines.push(match salves {
        0 => "You have no Bloom Salves left.".into(),
        1 => "You have 1 Bloom Salve left.".into(),
        n => format!("You have {n} Bloom Salves left."),
    });
    lines.push("There is no way back up.".into());
    if ask.last_way_home {
        lines.push("The way home is on this floor. There isn't another one further down.".into());
    }
    lines
}

/// The question at a stair down. The party stands still while it is up
/// (`overworld::gather_steer`), and a fight that finds it there comes first.
#[allow(clippy::too_many_arguments)]
pub(crate) fn stair_ask_card(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    net: NonSend<NetRes>,
    roster: Res<PartyRoster>,
    backpack: Res<RunBackpack>,
    unlocks: Res<UnlocksRes>,
    mut dungeon: ResMut<world_render::DungeonSceneRes>,
    go_q: Query<(), (With<StairGoBtn>, Added<Pressed>)>,
    stay_q: Query<(), (With<StairStayBtn>, Added<Pressed>)>,
    root_q: Query<Entity, With<StairAskRoot>>,
    mut shown: Local<Vec<String>>,
) {
    let go = keys.just_pressed(KeyCode::Enter) || !go_q.is_empty();
    let stay = keys.just_pressed(KeyCode::Escape) || !stay_q.is_empty();
    if dungeon.stair_ask.is_some() && !root_q.is_empty() && (go || stay) {
        if go && !stay {
            net.0.send(ClientCmd::TakeStair);
        }
        dungeon.stair_ask = None;
    }
    let Some(ask) = dungeon.stair_ask.as_ref() else {
        for e in &root_q {
            commands.entity(e).despawn();
        }
        return;
    };
    let lines = stair_lines(ask, &roster.heroes, salves_held(&backpack), !meld_proto::delves::first_delve_done(&unlocks.owned));
    if !root_q.is_empty() && *shown == lines {
        return;
    }
    for e in &root_q {
        commands.entity(e).despawn();
    }
    shown.clone_from(&lines);
    let (title, stay, go) = if ask.home {
        ("Go home to the city?".to_string(), "Stay [Esc]", "Go home [Enter]")
    } else {
        (format!("Go down to floor {}?", ask.number), "Not yet [Esc]", "Go down [Enter]")
    };
    commands
        .spawn((StairAskRoot, GlobalZIndex(1000), glass::scrim()))
        .with_children(|root| {
            root.spawn(glass::panel_capped(Val::Percent(90.0), Val::Px(460.0)))
                .with_children(|p| {
                    p.spawn(glass::text(title, 22.0, glass::TITLE));
                    p.spawn(glass::divider());
                    for line in lines {
                        p.spawn(glass::text(line, 15.0, glass::TEXT));
                    }
                    p.spawn(Node {
                        justify_content: JustifyContent::FlexEnd,
                        column_gap: Val::Px(12.0),
                        margin: UiRect::top(Val::Px(8.0)),
                        ..default()
                    })
                    .with_children(|row| {
                        row.spawn((Button, StairStayBtn, glass::chip(false))).with_children(|b| {
                            b.spawn(glass::text(stay, 15.0, glass::TEXT));
                        });
                        row.spawn((Button, StairGoBtn, glass::chip(true))).with_children(|b| {
                            b.spawn(glass::text(go, 15.0, glass::TITLE));
                        });
                    });
                });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hero(level: i32, hp: i32) -> HeroLine {
        HeroLine {
            name: "Ada".into(),
            class_key: "explorer".into(),
            level,
            str_: 1,
            mnd: 1,
            dex: 1,
            wll: 1,
            max_hp: 100,
            hp,
            xp: 0,
            xp_to_next: 10,
            back_row: false,
            afflictions: Vec::new(),
        }
    }

    #[test]
    fn what_can_kill_you_is_said_before_what_can_wait() {
        let mut coach = DelveCoach::default();
        let sight = Sight { chest: true, creature: true, ..default() };
        assert_eq!(coach.next(&sight, 0.1), Some(Lesson::Creature));
        coach.learn(Lesson::Creature);
        assert_eq!(coach.next(&sight, 0.1), Some(Lesson::Chest));
        coach.learn(Lesson::Chest);
        assert_eq!(coach.next(&sight, 0.1), Some(Lesson::Walk));
    }

    #[test]
    fn a_warning_goes_once_read_and_an_action_waits_to_be_done() {
        let mut coach = DelveCoach::default();
        coach.learn(Lesson::Walk);
        let trap = Sight { trap: true, ..default() };
        assert_eq!(coach.next(&trap, 0.1), Some(Lesson::Trap));
        assert_eq!(coach.next(&trap, READ_SECS), None);
        let chest = Sight { chest: true, ..default() };
        assert_eq!(coach.next(&chest, 0.1), Some(Lesson::Chest));
        assert_eq!(coach.next(&chest, READ_SECS * 10.0), Some(Lesson::Chest));
        assert_eq!(coach.next(&Sight::default(), 0.1), None, "nothing in sight, nothing to say");
        assert_eq!(coach.next(&chest, 0.1), Some(Lesson::Chest), "and it was never learned");
    }

    #[test]
    fn the_orders_are_explained_only_while_their_wheel_is_up() {
        let mut battle = BattleData::default();
        assert!(BattleIntroStep::TurnBar.can_be_shown(&battle) && BattleIntroStep::Rings.can_be_shown(&battle));
        assert!(!BattleIntroStep::Attack.can_be_shown(&battle), "nobody is being asked for an order");
        battle.active = Some("h1".into());
        assert!(BattleIntroStep::Attack.can_be_shown(&battle));
    }

    #[test]
    fn the_inn_is_explained_and_then_the_way_home_from_it() {
        let mut coach = DelveCoach::recalling(&["walk".into()]);
        let inn = Sight { inn: true, ..default() };
        assert_eq!(coach.next(&inn, 0.1), Some(Lesson::Inn));
        assert!(inn.say(Lesson::Inn).contains("innkeeper"));
        assert_eq!(coach.next(&inn, READ_SECS), Some(Lesson::Exit), "wherever on the floor the party stands");
        assert!(inn.say(Lesson::Exit).contains("the only one"));
        assert_eq!(coach.next(&inn, READ_SECS), Some(Lesson::Gear), "whatever has been found so far");
        assert_eq!(coach.next(&inn, READ_SECS), Some(Lesson::Gear), "it is the longest to read");
        assert_eq!(coach.next(&inn, READ_SECS), Some(Lesson::Vault), "somewhere to put it");
        assert!(inn.say(Lesson::Vault).contains("Vault Clerk"));
        assert_eq!(coach.next(&inn, READ_SECS), None);
    }

    #[test]
    fn every_card_can_be_put_away_but_the_one_that_wants_a_salve_drunk() {
        for lesson in Lesson::ALL {
            let mut coach = DelveCoach { showing: Some(lesson), line: Some("...".into()), ..default() };
            coach.close();
            assert_eq!(coach.knows(lesson), lesson != Lesson::Heal, "{lesson:?}");
        }
        let mut unsaid = DelveCoach { showing: Some(Lesson::Chest), ..default() };
        unsaid.close();
        assert!(!unsaid.knows(Lesson::Chest), "one nobody can see is not read");
    }

    #[test]
    fn the_first_blue_or_red_piece_has_the_kinds_explained() {
        let mut coach = DelveCoach::recalling(&["walk".into()]);
        assert_eq!(coach.next(&Sight { special_gear: true, ..default() }, 0.1), Some(Lesson::Gear));
        for (chest, kind, ..) in GEAR_KINDS {
            assert!(include_str!("../assets/ui/items.txt").lines().any(|k| k == chest), "{chest}");
            assert_eq!(chest.trim_start_matches("chest_"), ["normal", "blue", "", "red"][kind.chest_tier() as usize]);
        }
    }

    #[test]
    fn a_floors_goal_is_explained_by_what_it_asks_for() {
        let shut = |g: FloorGoal| Sight { goal: Some(g), ..default() };
        let boss = shut(FloorGoal { boss_beaten: Some(false), ..default() });
        let level = shut(FloorGoal { reach_level: Some(10), ..default() });
        for (sight, says) in [
            (&boss, "a boss"),
            (&level, "level 10"),
            (&shut(FloorGoal { elites_left: Some(3), ..default() }), "the elites"),
            (&shut(FloorGoal { survive_ms: Some(1), ..default() }), "stay alive"),
        ] {
            assert!(sight.applies(Lesson::Goal) && sight.say(Lesson::Goal).contains(says), "{says}");
        }
        let mut coach = DelveCoach::recalling(&["walk".into()]);
        assert_eq!(coach.next(&boss, 0.1), Some(Lesson::Goal));
        coach.learn(Lesson::Goal);
        assert_eq!(coach.next(&boss, 0.1), None);
        assert_eq!(coach.next(&level, 0.1), Some(Lesson::GoalLevel), "how to go about it is its own lesson");
        assert!(level.say(Lesson::GoalLevel).contains("level 10"));
        assert_eq!(coach.next(&Sight::default(), 0.1), None, "a floor with nothing to do says nothing");
    }

    #[test]
    fn every_lesson_is_one_the_account_can_keep() {
        let keys: Vec<&str> = Lesson::ALL.iter().map(|l| l.key()).collect();
        assert_eq!(keys, meld_proto::realtime::onboarding::LESSONS);
    }

    #[test]
    fn a_lesson_the_account_knows_is_not_said_again_nor_saved_again() {
        let mut coach = DelveCoach::recalling(&["chest".into(), "walk".into(), "no_such".into()]);
        let chest = Sight { chest: true, ..default() };
        assert_eq!(coach.next(&chest, 0.1), None);
        coach.learn(Lesson::Chest);
        assert!(coach.unsaved.is_empty());
        coach.learn(Lesson::Trap);
        coach.learn(Lesson::Trap);
        assert_eq!(coach.unsaved, vec![Lesson::Trap]);
    }

    #[test]
    fn the_way_back_says_what_was_earned_and_only_what_can_be_done() {
        let own = |keys: &[&str]| UnlocksRes {
            loaded: true,
            owned: keys.iter().map(|k| k.to_string()).collect(),
            party_slots: 1 + keys.contains(&"party_slot_2") as i32,
            ..default()
        };
        let before = vec!["class_explorer".to_string()];
        let say = |lesson, unlocks: &UnlocksRes, gear| {
            let (earned, next) = what_next(lesson, &before, unlocks, 1, gear);
            (earned.join(" "), next.join(" "))
        };

        let (earned, next) = say(Lesson::Defeat, &own(&["class_explorer"]), 0);
        assert!(earned.contains("lost") && next.contains("floor 3") && next.contains("Sunken Garden [9]"));
        let (earned, next) = say(Lesson::Defeat, &own(&["class_explorer", "class_resonant"]), 0);
        assert!(earned.contains("the Resonant") && !next.contains("Drill Yard"), "no room for it: {next}");
        let (_, next) = say(Lesson::Homecoming, &own(&["class_explorer", "class_hunter"]), 2);
        assert!(next.contains("Sunken Garden [9]"), "the garden is not finished: {next}");
        let some = own(&["class_explorer", "class_hunter", "party_slot_2"]);
        let (earned, next) = say(Lesson::Homecoming, &some, 2);
        assert!(earned.contains("the Hunter") && earned.contains("Second party slot"), "{earned}");
        assert!(next.contains("Sunken Garden [9]") && next.contains("last stand on floor 6") && next.contains("two more heroes"), "{next}");
        let done = own(&["class_explorer", "class_hunter", "class_resonant", "party_slot_2", "delve_underfold"]);
        let (earned, next) = say(Lesson::LastStand, &done, 2);
        assert!(earned.contains("the Resonant") && earned.contains("storage chest"), "{earned}");
        assert!(next.contains("add another hero") && next.contains("[G]") && next.contains("Underfold [8]"), "{next}");
        let (_, next) = what_next(Lesson::LastStand, &before, &done, 2, 0);
        assert!(!next.concat().contains("another hero"), "there is no room for one: {next:?}");
    }

    #[test]
    fn only_an_account_still_on_the_first_delve_is_coached() {
        let delve = world_render::DungeonSceneRes { active: true, delve: true, ..default() };
        let mut unlocks = UnlocksRes { loaded: true, owned: vec!["class_explorer".into()], ..default() };
        assert!(coaching(&delve, &unlocks));
        assert!(!coaching(&world_render::DungeonSceneRes::default(), &unlocks), "not in town");
        unlocks.owned.extend(["party_slot_2", "party_slot_3", "party_slot_4"].map(String::from));
        assert!(coaching(&delve, &unlocks), "a party of four has still to meet the last boss");
        unlocks.owned.extend(meld_proto::delves::FIRST_DELVE_EARNS.iter().map(|k| k.to_string()));
        assert!(!coaching(&delve, &unlocks));
        assert!(!coaching(&delve, &UnlocksRes::default()), "not before the server has answered");
        let taught = DelveCoach { owned_before: Some(Vec::new()), ..default() };
        assert!(taught.sees_it_through() && !DelveCoach::default().sees_it_through());
    }

    #[test]
    fn the_stair_says_what_is_down_there_and_what_shape_the_party_is_in() {
        let home = StairAsk { home: true, ..default() };
        assert!(stair_lines(&home, &[hero(3, 10)], 0, true)[0].starts_with("This ends the run"));
        let last = StairAsk { number: 6, levels: (30, 30), boss: true, last_stand: true, ..default() };
        let said = stair_lines(&last, &[hero(20, 100)], 1, true).join(" ");
        assert!(said.contains("Nobody has ever beaten") && said.contains("goes home with you"), "{said}");
        assert!(said.contains("Underfold"), "{said}");
        assert!(!stair_lines(&last, &[hero(20, 100)], 1, false).join(" ").contains("Underfold"), "already open");
        let ask = StairAsk { number: 2, levels: (2, 5), boss: true, ..default() };
        let said = stair_lines(&ask, &[hero(1, 30)], 1, true).join(" ");
        for want in ["level 2 to 5", "A boss", "only level 1", "30 of 100", "1 Bloom Salve left"] {
            assert!(said.contains(want), "{want}: {said}");
        }
        assert!(!said.contains("way home"), "{said}");
        let leaving_the_inn = StairAsk { last_way_home: true, ..ask.clone() };
        assert!(stair_lines(&leaving_the_inn, &[hero(4, 100)], 1, true).join(" ").contains("There isn't another one"));
        let ready = stair_lines(&ask, &[hero(4, 100)], 3, true).join(" ");
        assert!(!ready.contains("only") && !ready.contains("Heal"), "{ready}");
    }
}
