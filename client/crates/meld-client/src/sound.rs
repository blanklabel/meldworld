//! What makes a sound, and which one (`docs/proposals/sound.md`).
//!
//! Two sources, and nothing else asks: [`heard`] reads every server message once, on its way
//! into the game, and the watchers below read state the client keeps for itself (the cursor,
//! the menus, the walk, the clock). A blow, a condition and a drop are turned into cues through
//! the registries they come from, never through a list of abilities, so a new ability sounds
//! right the day it is written.

use bevy::picking::hover::Hovered;
use bevy::ui::Pressed;
use bevy::ui_widgets::Button;
use meld_client::net::{HitEffect, ServerMsg};
use meld_proto::enums::DamageType;
use meld_proto::statuses::{self, Family};

use crate::overlays::Rarity;
use crate::sfx::{Cue, Sfx};
use crate::*;

/// A blow taking this share of a body's health is felt as well as heard.
const HEAVY: f32 = 1.0 / 3.0;
/// How loud a drip of Regen is beside a heal somebody spent a turn on. It comes every two seconds.
const DRIP: f32 = 0.5;
/// The share at which a health ring starts to boil, and a heart is heard.
const LOW: f32 = 1.0 / 3.0;
const STRIDE: f32 = 2.1;
/// The victory theme (`music.rs`) has its first bar to itself, then what the fight paid is heard;
/// anything else the win brought waits one more.
const FIRST_BAR: f32 = 1.75;
const JINGLE: f64 = 3.5;

pub(crate) fn hit_cue(ty: DamageType) -> Cue {
    match ty {
        DamageType::Blunt | DamageType::None => Cue::HitBlunt,
        DamageType::Slash => Cue::HitSlash,
        DamageType::Pierce => Cue::HitPierce,
        DamageType::Water => Cue::HitWater,
        DamageType::Ice => Cue::HitIce,
        DamageType::Fire | DamageType::Infernal => Cue::HitFire,
        DamageType::Lightning => Cue::HitLightning,
        DamageType::Wind => Cue::HitWind,
        DamageType::Earth => Cue::HitEarth,
        DamageType::Poison => Cue::HitPoison,
        DamageType::Celestial => Cue::HitHoly,
        DamageType::Shadow => Cue::HitDark,
        DamageType::Mind | DamageType::Ethereal => Cue::HitMind,
    }
}

pub(crate) fn ail_cue(family: Family) -> Cue {
    match family {
        Family::Venom => Cue::AilVenom,
        Family::Bindings => Cue::AilBind,
        Family::Senses => Cue::AilSenses,
        Family::Mind | Family::All => Cue::AilMind,
    }
}

pub(crate) fn loot_cue(rarity: Rarity) -> Cue {
    match rarity {
        Rarity::Common => Cue::LootCommon,
        Rarity::Rare => Cue::LootRare,
        Rarity::Epic => Cue::LootEpic,
        Rarity::Legendary => Cue::LootLegendary,
    }
}

pub(crate) fn step_cue(biome: &str) -> Cue {
    match biome {
        "forest" | "field" | "amber_wood" | "hearth_plains" => Cue::StepGrass,
        "desert" | "ashfall" => Cue::StepSand,
        "tundra" => Cue::StepSnow,
        "mire" => Cue::StepMud,
        "seized_engine" => Cue::StepMetal,
        _ => Cue::StepStone,
    }
}

/// One word the engine wrote on a body. `friendly`: put there by that body's own side.
fn word_cue(word: &str, friendly: bool) -> Option<Cue> {
    let name = word.split(':').next().unwrap_or(word);
    if let Some(family) = statuses::family_of(name) {
        return Some(ail_cue(family));
    }
    Some(match name {
        "dodge" => Cue::Miss,
        statuses::BLOCKED => Cue::PlateHit,
        "surge" => Cue::Surge,
        "counter" => Cue::Counter,
        "recoil" => Cue::Knock,
        "staggered" => Cue::Stagger,
        "cured" => Cue::Cure,
        "barrier" => Cue::Barrier,
        "combo" => Cue::BigCall,
        // Told by the fight ending, by the revive beside it, by every single attack.
        "fled" | "revived" | "adrenaline" => return None,
        "steadied" => Cue::Boon,
        statuses::FADING => Cue::Stagger,
        statuses::SAVED => Cue::Raised,
        _ if friendly => Cue::Boon,
        _ => Cue::AilBind,
    })
}

/// What [`heard`] has to remember between messages to tell news from a restatement.
#[derive(Resource, Default)]
pub(crate) struct Ears {
    /// Nobody is choosing orders, so nobody needs calling to.
    auto: bool,
    floor: Option<(u32, (u32, u32, u32))>,
    way_on: Option<(u32, u32, bool)>,
    /// Chits in the Vault, and what is worn out of it.
    purse: Option<i64>,
    worn: Option<Vec<(String, usize)>>,
    /// A delve vendor's counter, and the chits last seen on it.
    counter: Option<(String, i64)>,
    lobby: usize,
    /// Heroes already called for on this full gauge. A refused order hands the turn back, which
    /// is the same turn and not a new one.
    called: Vec<String>,
    /// When the last victory began, so what it paid for waits its turn.
    won_at: Option<f64>,
}

impl Ears {
    fn wear(&mut self, gear: &[GearLine], sfx: &mut Sfx) {
        let mut worn: Vec<(String, usize)> =
            gear.iter().filter_map(|g| Some((g.gear_id.clone(), g.equipped_hero_slot?))).collect();
        worn.sort();
        if self.worn.as_ref().is_some_and(|old| worn.iter().any(|w| !old.contains(w))) {
            sfx.play(Cue::Equip);
        }
        self.worn = Some(worn);
    }

    fn after_the_jingle(&self, now: f64) -> f32 {
        self.won_at.map_or(0.0, |at| (at + JINGLE - now).clamp(0.0, JINGLE)) as f32
    }
}

/// Every message passes here once, before the game takes it in, so `battle` still holds each
/// body as it was.
pub(crate) fn heard(msg: &ServerMsg, battle: &BattleData, craft: &CraftData, now: f64, beat: f32, ears: &mut Ears, sfx: &mut Sfx) {
    match msg {
        ServerMsg::BattleStarted { spectating: false, opening, .. } => {
            ears.called.clear();
            sfx.play(match opening.as_str() {
                "ambush" => Cue::Ambush,
                "surprise" => Cue::Surprise,
                _ => Cue::FightStart,
            });
        }
        ServerMsg::TurnReady { combatant_id } if !ears.auto && battle.your_ids.contains(combatant_id) => {
            if !ears.called.contains(combatant_id) {
                ears.called.push(combatant_id.clone());
                sfx.play(Cue::TurnReady);
            }
        }
        ServerMsg::Gauge { updates } if !ears.called.is_empty() => {
            ears.called.retain(|id| updates.iter().all(|(who, gauge, ..)| who != id || *gauge > 0.99));
        }
        ServerMsg::Telegraph { .. } => sfx.play(Cue::WindUp),
        ServerMsg::Reinforcements { .. } => sfx.play(Cue::Notice),
        ServerMsg::CombatantsJoined { combatants } if combatants.iter().any(|c| c.is_player) => sfx.play(Cue::Joined),
        ServerMsg::ActionResolved { actor, action, damage_type, effects, .. } => {
            let second = effects.iter().position(|e| e.status.as_deref() == Some(statuses::OTHER_HAND));
            let (first, second) = effects.split_at(second.unwrap_or(effects.len()));
            let stopped = |e: &HitEffect| e.status.as_deref() == Some(statuses::BLOCKED);
            let blow = |e: &&HitEffect| e.kind.eq_ignore_ascii_case("damage") || stopped(e);
            let now: Vec<HitEffect> = first.iter().chain(second.iter().skip(1).filter(|e| !blow(e))).cloned().collect();
            resolved(battle, actor, action, *damage_type, &now, sfx);
            if second.iter().any(stopped) {
                sfx.play_in(Cue::PlateHit, beat);
            }
            let mut landed = second.iter().filter(blow).filter(|e| e.amount.unwrap_or(0) > 0).peekable();
            if landed.peek().is_some() {
                sfx.play_in(hit_cue(damage_type.unwrap_or(DamageType::None)), beat);
                if landed.any(|e| e.crit) {
                    sfx.play_in(Cue::Crit, beat);
                }
            }
        }
        ServerMsg::RoomPulse { room, effects, .. } => {
            resolved(battle, "", "", meld_proto::rooms::room(room).map(|r| r.element), effects, sfx)
        }
        ServerMsg::BattleEnded { outcome, chits, gear_drops, .. } => match outcome.as_str() {
            "victory" => {
                ears.won_at = Some(now);
                pay(gear_drops.iter().map(|(n, _)| n.as_str()), *chits, FIRST_BAR, sfx);
            }
            "fled" => sfx.play(Cue::Fled),
            _ => sfx.play(Cue::Defeat),
        },
        ServerMsg::ChestOpened { chits, gear, .. } => {
            sfx.play(Cue::ChestOpen);
            pay(gear.iter().map(|(n, _)| n.as_str()), *chits, 0.55, sfx);
        }
        ServerMsg::LootPickedUp { .. } => sfx.play(Cue::Pickup),
        ServerMsg::Harvested { .. } => sfx.play(Cue::Gather),
        ServerMsg::RunEnded { result, .. } => {
            (ears.floor, ears.way_on, ears.purse, ears.counter) = (None, None, None, None);
            match result.as_str() {
                "extracted" => sfx.play(Cue::Home),
                "ending" => {}
                "died" | "defeat" | "last_stand" => sfx.play(Cue::Defeat),
                _ => {}
            }
        }
        ServerMsg::DungeonScene { active, floor, place, .. } => {
            let here = active.then_some((*floor, *place));
            if here.is_some() && here != ears.floor {
                sfx.play(Cue::Stairs);
            }
            ears.floor = here;
        }
        ServerMsg::FloorGoal(g) => {
            let was = ears.way_on.replace((g.floor, g.level, g.way_on_open));
            if g.way_on_open && was == Some((g.floor, g.level, false)) {
                sfx.play_in(Cue::FloorClear, ears.after_the_jingle(now));
            }
        }
        ServerMsg::HuntProgress { complete: true, .. } => {
            sfx.play_in(Cue::LootRare, ears.after_the_jingle(now));
        }
        ServerMsg::DelveShop(s) => {
            let was = ears.counter.replace((s.entity_id.clone(), s.chits));
            match was.filter(|(id, _)| *id == s.entity_id).map(|(_, chits)| s.chits.cmp(&chits)) {
                Some(std::cmp::Ordering::Less) => sfx.play(Cue::Buy),
                Some(std::cmp::Ordering::Greater) => sfx.play(Cue::Coins),
                _ => {}
            }
        }
        ServerMsg::InventoryData { chits, gear, .. } => {
            match ears.purse.replace(*chits) {
                Some(was) if *chits < was => sfx.play(Cue::Buy),
                Some(was) if *chits > was => sfx.play(Cue::Coins),
                _ => {}
            }
            ears.wear(gear, sfx);
        }
        ServerMsg::CraftResult { text } => {
            let alchemy = craft.recipes.get(craft.cursor).is_some_and(|r| r.skill == "alchemy");
            sfx.play(workshop_cue(text, alchemy));
        }
        ServerMsg::Dressed { text } => sfx.play(workshop_cue(text, false)),
        ServerMsg::SmithResult { ok, .. } => sfx.play(if *ok { Cue::Boon } else { Cue::UiRefuse }),
        ServerMsg::LobbyState { members, .. } => {
            if ears.lobby > 0 && members.len() > ears.lobby {
                sfx.play(Cue::Joined);
            }
            ears.lobby = members.len();
        }
        ServerMsg::LobbyInvited(_) => sfx.play(Cue::Joined),
        ServerMsg::LobbyClosed { .. } => ears.lobby = 0,
        ServerMsg::Error { .. } | ServerMsg::VaultNotice { .. } => sfx.play(Cue::UiRefuse),
        _ => {}
    }
}

fn pay<'a>(gear: impl Iterator<Item = &'a str>, chits: i64, after: f32, sfx: &mut Sfx) {
    match gear.map(Rarity::of).max() {
        Some(best) => sfx.play_in(loot_cue(best), after),
        None if chits > 0 => sfx.play_in(Cue::Coins, after),
        None => {}
    }
}

/// The workshop answers in words (`net::craft_reply_text` and its neighbours): what it did
/// comes first, and anything else is a refusal in the server's own.
fn workshop_cue(text: &str, alchemy: bool) -> Cue {
    match text.split([' ', ':']).next() {
        Some("made") if alchemy => Cue::Brew,
        Some("made" | "forged" | "rerolled" | "repaired") => Cue::Anvil,
        Some("equipped") => Cue::Equip,
        _ => Cue::UiRefuse,
    }
}

/// One action, seen from every side: what it was, what it was made of, how hard it landed and
/// what it left behind.
fn resolved(battle: &BattleData, actor: &str, action: &str, ty: Option<DamageType>, effects: &[HitEffect], sfx: &mut Sfx) {
    let body = |id: &str| battle.combatants.iter().find(|c| c.id == id);
    let side = |id: &str| body(id).map(|c| c.is_player);
    let is = |e: &HitEffect, kind: &str| e.kind.eq_ignore_ascii_case(kind);
    let (mut hurt, mut cared, mut crit, mut weak, mut shrugged) = (false, false, false, false, false);
    let mut share = 0.0f32;
    for e in effects {
        let amount = e.amount.unwrap_or(0);
        if is(e, "damage") {
            crit |= e.crit && amount > 0;
            match e.modifier.as_deref() {
                Some("weak") => weak = true,
                Some("resist" | "immune" | "absorb") => shrugged = true,
                _ => {}
            }
            if amount > 0 {
                hurt = true;
                let Some(c) = body(&e.target) else { continue };
                let max = c.max_hp.max(1) as f32;
                share = share.max(amount as f32 / max);
                let mark = max * LOW;
                if battle.your_ids.contains(&e.target) && c.hp as f32 > mark && e.hp_after > 0 && e.hp_after as f32 <= mark {
                    sfx.play_in(Cue::LowHealth, 0.35);
                }
            }
        } else if is(e, "heal") {
            cared |= amount > 0;
        } else if is(e, "ko") {
            sfx.play(if side(&e.target) == Some(true) { Cue::HeroDown } else { Cue::FoeDown });
        } else if is(e, "revive") {
            sfx.play(Cue::Raised);
        } else if is(e, "status_applied") {
            if e.status.as_deref() == Some(statuses::FADING) && battle.your_ids.contains(&e.target) {
                sfx.play(Cue::LowHealth);
            } else if let Some(cue) = e.status.as_deref().and_then(|w| word_cue(w, side(&e.target) == side(actor))) {
                sfx.play(cue);
            }
        }
    }
    let ours = battle.last_skill.get(actor).filter(|_| action == "skill" && battle.your_ids.iter().any(|i| i == actor));
    if let Some(key) = ours {
        if meld_proto::skills::is_once_per_battle(key) {
            sfx.play(Cue::BigCall);
        } else if key.starts_with("cast:") || key.starts_with("reinforce:") {
            sfx.play(Cue::Focus);
        }
    }
    // Regen and a fade running out both arrive as a spent turn of whoever they happened to.
    let drip = action == "defend" && cared && !hurt;
    match action {
        "defend" if drip || effects.iter().any(|e| is(e, "ko")) => {}
        "defend" => sfx.play(Cue::Guard),
        "item" if hurt => sfx.play(Cue::Throw),
        "item" => sfx.play(Cue::Drink),
        _ => {}
    }
    if hurt {
        // A scratch is half as loud as a blow worth a third of a life.
        sfx.play_at(hit_cue(ty.unwrap_or(DamageType::None)), 0.5 + 0.5 * (share / HEAVY).min(1.0));
        if share >= HEAVY {
            sfx.play(Cue::HitHeavy);
        }
        if crit {
            sfx.play(Cue::Crit);
        }
    } else if cared {
        sfx.play_at(Cue::Heal, if drip { DRIP } else { 1.0 });
    }
    if weak {
        sfx.play(Cue::Weak);
    } else if shrugged {
        sfx.play(Cue::Resist);
    }
}

/// The pointer. A panel rebuilt under a still cursor hovers its new buttons again, so only a
/// cursor that has moved is heard arriving.
pub(crate) fn hear_buttons(
    mut sfx: ResMut<Sfx>,
    time: Res<Time>,
    windows: Query<&Window>,
    hovered: Query<&Hovered, (Changed<Hovered>, With<Button>)>,
    pressed: Query<(), (Added<Pressed>, With<Button>)>,
    mut cursor: Local<(Option<Vec2>, f32)>,
) {
    let at = windows.iter().next().and_then(|w| w.cursor_position());
    if at != cursor.0 {
        *cursor = (at, time.elapsed_secs());
    }
    if !pressed.is_empty() {
        sfx.play(Cue::UiPress);
    } else if time.elapsed_secs() - cursor.1 < 0.1 && hovered.iter().any(|h| h.get()) {
        sfx.play(Cue::UiMove);
    }
}

/// The keyboard's half of the same: a cursor that moved, a page or a slider that changed.
#[allow(clippy::too_many_arguments)]
pub(crate) fn hear_menus(
    mut sfx: ResMut<Sfx>,
    state: Res<State<Screen>>,
    overlay: Res<Overlay>,
    city: Res<CityUi>,
    dungeon: Res<world_render::DungeonSceneRes>,
    main: Res<menu::MainMenu>,
    orders: Res<BattleMenu>,
    volumes: Res<volume::Volumes>,
    craft: Res<CraftData>,
    hunts: Res<HuntBoardData>,
    mut was: Local<Option<Panels>>,
) {
    let now = Panels {
        open: overlay.kind.is_some() || city.any_counter_open() || city.party_open || dungeon.shop.is_some(),
        cursor: [main.cursor, craft.cursor, hunts.cursor],
        page: (main.section, main.pane),
        order: orders.cursor,
        orders: orders.level as u8,
        volumes: *volumes,
        battle: *state.get() == Screen::Battle,
    };
    if let Some(was) = was.replace(now) {
        if let Some(cue) = now.since(&was) {
            sfx.play(cue);
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Panels {
    open: bool,
    cursor: [usize; 3],
    page: (Option<menu::MenuSection>, Option<menu::MenuPane>),
    order: usize,
    orders: u8,
    volumes: volume::Volumes,
    battle: bool,
}

impl Panels {
    fn since(&self, was: &Panels) -> Option<Cue> {
        if self.battle != was.battle {
            None
        } else if self.open != was.open {
            Some(if self.open { Cue::UiOpen } else { Cue::UiClose })
        } else if self.volumes != was.volumes || (self.open && self.page != was.page) || self.orders != was.orders {
            Some(Cue::UiPress)
        } else if (self.open && self.cursor != was.cursor) || (self.battle && self.order != was.order) {
            Some(Cue::UiMove)
        } else {
            None
        }
    }
}

/// The heat bar: the hammer rings on the yellow and is dead off it.
pub(crate) fn hear_the_anvil(
    mut sfx: ResMut<Sfx>,
    time: Res<Time>,
    heat: Res<overworld::HeatUi>,
    mut was: Local<i32>,
) {
    if heat.struck > *was {
        let at = heat.marker(time.elapsed_secs_f64());
        let on = heat.bands.get(*was as usize).is_some_and(|(lo, hi)| (*lo..=*hi).contains(&at));
        sfx.play(if on { Cue::Anvil } else { Cue::AnvilMiss });
    }
    if *was != heat.struck {
        *was = heat.struck;
    }
}

/// Cards that announce something are heard when they are drawn, not when the news arrives: a
/// level is won inside a fight and shown after its tally.
pub(crate) fn hear_cards(
    mut sfx: ResMut<Sfx>,
    levels: Res<LevelUpQueue>,
    unlocks: Res<UnlocksRes>,
    auto: Res<AutoBattle>,
    mut ears: ResMut<Ears>,
    mut was: Local<(Option<String>, Option<String>)>,
) {
    if ears.auto != auto.on {
        ears.auto = auto.on;
    }
    let level = levels.current.as_ref().map(|h| format!("{} {}", h.name, levels.pending.len()));
    if level != was.0 {
        if level.is_some() {
            sfx.play(Cue::LevelUp);
        }
        was.0 = level;
    }
    let unlock = unlocks.current.as_ref().map(|u| u.key.clone());
    if unlock != was.1 {
        if unlock.is_some() {
            sfx.play(Cue::Unlock);
        }
        was.1 = unlock;
    }
}

pub(crate) fn hear_steps(
    mut sfx: ResMut<Sfx>,
    state: Res<State<Screen>>,
    session: Res<Session>,
    dungeon: Res<world_render::DungeonSceneRes>,
    stats: Res<RunStats>,
    town: Query<&Transform, With<CityPlayer>>,
    out: Query<(&WorldEntity, &Transform)>,
    mut walk: Local<(Option<Vec2>, f32)>,
) {
    let (at, ground) = match state.get() {
        Screen::City => (town.iter().next(), Cue::StepStone),
        Screen::Overworld => (
            out.iter().find(|(e, _)| e.0 == session.player_id).map(|(_, t)| t),
            step_cue(if dungeon.active { &dungeon.theme } else { &stats.biome }),
        ),
        _ => (None, Cue::StepStone),
    };
    let at = at.map(|t| t.translation.xz());
    let gone = match (at, walk.0) {
        (Some(a), Some(b)) => a.distance(b),
        _ => 0.0,
    };
    walk.0 = at;
    // Stairs and rescues move a body without its feet.
    walk.1 = if gone > 2.0 { 0.0 } else { walk.1 + gone };
    if walk.1 >= STRIDE {
        walk.1 = 0.0;
        sfx.play(ground);
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Prowl {
    at: Vec2,
    since: f32,
    /// Until when it counts as already having seen you.
    onto_you: f32,
}

/// Faster than a pack wanders (1.2) and slower than it chases (3.2).
const PROWL: f32 = 2.2;

impl Prowl {
    fn look(&mut self, at: Vec2, me: Vec2, now: f32) -> bool {
        let secs = now - self.since;
        if secs < 0.3 {
            return false;
        }
        let went = at - self.at;
        let chasing = went.length() / secs > PROWL && went.normalize_or_zero().dot((me - at).normalize_or_zero()) > 0.6;
        let fresh = chasing && now > self.onto_you;
        if chasing {
            self.onto_you = now + 4.0;
        }
        (self.at, self.since) = (at, now);
        fresh
    }
}

/// A delve floor, off the snapshot that draws it: doors that were there and are not, traps
/// made safe, packs that have seen you, and the party hurt with nobody fighting it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn hear_the_floor(
    mut sfx: ResMut<Sfx>,
    state: Res<State<Screen>>,
    time: Res<Time>,
    world: Res<Overworld>,
    session: Res<Session>,
    dungeon: Res<world_render::DungeonSceneRes>,
    roster: Res<PartyRoster>,
    mut was: Local<Floor>,
) {
    let now = time.elapsed_secs();
    let place = (dungeon.active && *state.get() == Screen::Overworld).then_some((dungeon.floor, dungeon.place));
    if place != was.place {
        *was = Floor { place, since: now, health: was.health, ..default() };
    }
    let health: i32 = roster.heroes.iter().map(|h| h.hp.max(0)).sum();
    let pool: i32 = roster.heroes.iter().map(|h| h.max_hp.max(1)).sum();
    let before = std::mem::replace(&mut was.health, health);
    let settled = now - was.since > 1.0;
    let mut sprung = false;
    if place.is_some() && settled && before > 0 {
        if health < before {
            sprung = true;
            sfx.play(Cue::Trap);
        } else if (health - before) * 10 > pool {
            sfx.play(Cue::Heal);
        }
    }
    if place.is_none() || world.seq == was.seq {
        return;
    }
    was.seq = world.seq;
    let Some(me) = world.entities.get(&session.player_id).map(|e| Vec2::new(e.x, e.y)) else { return };
    let mut shut = HashMap::new();
    for (id, e) in &world.entities {
        let at = Vec2::new(e.x, e.y);
        if id.starts_with("ddoor-") || id.starts_with("dtrap-") {
            shut.insert(id.clone(), at);
        } else if id.starts_with("dspawn-") {
            let prowl = was.packs.entry(id.clone()).or_insert(Prowl { at, since: now, onto_you: 0.0 });
            if prowl.look(at, me, now) {
                sfx.play(Cue::Notice);
            }
        }
    }
    for (id, at) in &was.shut {
        if shut.contains_key(id) {
            continue;
        }
        if id.starts_with("ddoor-") {
            sfx.play(Cue::DoorOpen);
        } else if !sprung && at.distance(me) < 2.5 {
            sfx.play(Cue::Disarm);
        }
    }
    was.shut = shut;
}

#[derive(Default)]
pub(crate) struct Floor {
    place: Option<(u32, (u32, u32, u32))>,
    since: f32,
    seq: u64,
    health: i32,
    /// Shut doors and live traps, by where they stand.
    shut: HashMap<String, Vec2>,
    packs: HashMap<String, Prowl>,
}

/// Whether an escape floor's clock tolls as it passes from `before` seconds to `left`: when its
/// floor starts to shake and every fifteen seconds of that, every three once it falls, and
/// every other second of the last ten.
fn tolls(before: u64, left: u64, shaking: u64, falling: u64) -> bool {
    let every = |n: u64| left.is_multiple_of(n);
    left < before
        && left > 0
        && left <= shaking
        && (before > shaking
            || before > falling && left <= falling
            || if left <= 10 { every(2) } else if left <= falling { every(3) } else { every(15) })
}

/// Only a floor to get OFF. A floor held against its waves runs its clock down as good news.
pub(crate) fn hear_the_clock(
    mut sfx: ResMut<Sfx>,
    time: Res<Time>,
    state: Res<State<Screen>>,
    dungeon: Res<world_render::DungeonSceneRes>,
    clock: Res<goal_hud::GoalClock>,
    unrest: Res<floor_fall::Unrest>,
    mut was: Local<Option<u64>>,
    mut quiet: Local<f32>,
) {
    let parts = dungeon.goal.as_ref().filter(|_| dungeon.active).and_then(|g| g.shaking_ms.zip(g.falling_ms));
    let left = clock.left_ms(time.elapsed_secs_f64()).map(|ms| ms.div_ceil(1000));
    let (Some((shaking, falling)), Some(left), Screen::Overworld | Screen::Battle) = (parts, left, state.get()) else {
        *was = None;
        return;
    };
    let before = was.replace(left).unwrap_or(left);
    if tolls(before, left, shaking / 1000, falling / 1000) {
        sfx.play(Cue::ClockToll);
    } else if left < before && (1..=10).contains(&left) {
        sfx.play(Cue::ClockLow);
    }
    if unrest.shake > 0.0 {
        *quiet -= time.delta_secs();
        if *quiet <= 0.0 {
            *quiet = 7.0 - 2.0 * unrest.shake - 2.0 * unrest.fall;
            sfx.play_at(Cue::Rumble, 0.35 + 0.25 * unrest.shake + 0.4 * unrest.fall);
        }
    } else {
        *quiet = 0.0;
    }
}

pub(crate) struct SoundPlugin;

impl Plugin for SoundPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Sfx>()
            .init_resource::<Ears>()
            .insert_resource(volume::Volumes::remembered())
            .add_systems(Startup, sfx::load_sfx)
            .add_systems(Update, volume::sound_click)
            .add_systems(
                PostUpdate,
                (
                    (hear_buttons, hear_menus, hear_the_anvil, hear_cards, hear_steps, hear_the_floor, hear_the_clock),
                    sfx::play_sfx,
                    (sfx::follow_volumes, music::follow_volumes, music::fade_out, volume::remember),
                )
                    .chain(),
            )
            .add_systems(OnExit(Screen::Battle), sfx::stop_sfx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAMAGE: [DamageType; 16] = [
        DamageType::Blunt,
        DamageType::Slash,
        DamageType::Pierce,
        DamageType::Water,
        DamageType::Ice,
        DamageType::Fire,
        DamageType::Lightning,
        DamageType::Wind,
        DamageType::Earth,
        DamageType::Poison,
        DamageType::Infernal,
        DamageType::Celestial,
        DamageType::Shadow,
        DamageType::Mind,
        DamageType::Ethereal,
        DamageType::None,
    ];

    fn body(id: &str, hp: i32, hero: bool) -> CombatantView {
        CombatantView {
            id: id.into(),
            name: id.into(),
            hp,
            max_hp: 100,
            gauge: 0.0,
            is_player: hero,
            player_id: None,
            level: 1,
            statuses: Vec::new(),
        }
    }

    fn fight() -> BattleData {
        BattleData {
            your_ids: vec!["h1".into(), "h2".into()],
            combatants: vec![body("h1", 60, true), body("h2", 100, true), body("m1", 100, false), body("m2", 100, false)],
            ..default()
        }
    }

    fn effect(target: &str, kind: &str, amount: i32, hp_after: i32) -> HitEffect {
        HitEffect {
            target: target.into(),
            kind: kind.into(),
            amount: Some(amount),
            hp_after,
            crit: false,
            modifier: None,
            status: None,
        }
    }

    fn word(target: &str, status: &str) -> HitEffect {
        HitEffect { status: Some(status.into()), amount: None, ..effect(target, "status_applied", 0, 100) }
    }

    fn act(battle: &BattleData, actor: &str, action: &str, ty: Option<DamageType>, effects: Vec<HitEffect>) -> Sfx {
        let msg = ServerMsg::ActionResolved { actor: actor.into(), action: action.into(), callout: None, damage_type: ty, ability: None, effects };
        let mut sfx = Sfx::default();
        heard(&msg, battle, &CraftData::default(), 0.0, 0.2, &mut Ears::default(), &mut sfx);
        sfx
    }

    #[test]
    fn a_blow_sounds_like_what_it_is_made_of() {
        let b = fight();
        for ty in DAMAGE {
            let sfx = act(&b, "h1", "attack", Some(ty), vec![effect("m1", "damage", 5, 95)]);
            assert_eq!(sfx.asked(), [hit_cue(ty)], "{ty:?}");
        }
        for (a, b) in [(DamageType::Fire, DamageType::Ice), (DamageType::Slash, DamageType::Blunt), (DamageType::Celestial, DamageType::Shadow)] {
            assert_ne!(hit_cue(a), hit_cue(b));
        }
    }

    #[test]
    fn every_condition_in_the_registry_has_a_cue_and_a_boon_never_sounds_like_an_affliction() {
        let ails: Vec<Cue> = statuses::AFFLICTIONS.iter().map(|a| word_cue(a, false).expect("silent affliction")).collect();
        for (name, cue) in statuses::AFFLICTIONS.iter().zip(&ails) {
            assert_eq!(*cue, ail_cue(statuses::family_of(name).expect("a family")), "{name}");
        }
        for boon in statuses::BOONS {
            let cue = word_cue(boon, true).expect("silent boon");
            assert!(!ails.contains(&cue), "{boon} sounds like an affliction");
        }
        for word in [statuses::FADING, statuses::SAVED] {
            assert!(word_cue(word, false).is_some_and(|cue| !ails.contains(&cue)), "{word}");
        }
    }

    #[test]
    fn a_fade_warns_for_your_own_and_ends_in_a_fall_not_a_guard() {
        let b = fight();
        let mut starts = effect("h1", "status_applied", 0, 30);
        starts.status = Some(statuses::FADING.into());
        assert_eq!(act(&b, "m1", "attack", None, vec![starts]).asked(), [Cue::LowHealth]);
        assert_eq!(act(&b, "m1", "defend", None, vec![effect("m1", "ko", 0, 0)]).asked(), [Cue::FoeDown]);
    }

    #[test]
    fn a_rarer_drop_is_its_own_cue_and_the_best_of_a_haul_speaks() {
        let cues = [Rarity::Common, Rarity::Rare, Rarity::Epic, Rarity::Legendary].map(loot_cue);
        for (i, c) in cues.iter().enumerate() {
            assert!(!cues[..i].contains(c), "{c:?} announces two rarities");
        }
        let mut sfx = Sfx::default();
        pay(["Worn Cap", "Epic Frost Blade", "Rare Boots"].into_iter(), 40, 0.5, &mut sfx);
        assert_eq!(sfx.later(), [Cue::LootEpic]);
        let mut sfx = Sfx::default();
        pay(std::iter::empty(), 40, 0.5, &mut sfx);
        assert_eq!(sfx.later(), [Cue::Coins]);
    }

    #[test]
    fn weight_a_critical_and_a_weakness_are_laid_over_the_blow() {
        let b = fight();
        let mut big = effect("m1", "damage", 40, 60);
        (big.crit, big.modifier) = (true, Some("weak".into()));
        let sfx = act(&b, "h1", "skill", Some(DamageType::Fire), vec![big, effect("m2", "damage", 5, 95)]);
        assert_eq!(sfx.asked(), [Cue::HitFire, Cue::HitHeavy, Cue::Crit, Cue::Weak]);

        let mut shrug = effect("m1", "damage", 0, 100);
        shrug.modifier = Some("immune".into());
        assert_eq!(act(&b, "h1", "attack", Some(DamageType::Ice), vec![shrug]).asked(), [Cue::Resist], "nothing landed");
        assert_eq!(act(&b, "m1", "attack", None, vec![word("h1", "dodge")]).asked(), [Cue::Miss]);
    }

    #[test]
    fn a_second_blade_is_heard_after_the_first() {
        let b = fight();
        let mut crit = effect("m1", "damage", 9, 80);
        crit.crit = true;
        let two = vec![effect("m1", "damage", 9, 89), word("m1", statuses::OTHER_HAND), crit];
        let sfx = act(&b, "h1", "attack", Some(DamageType::Slash), two);
        assert_eq!(sfx.asked(), [hit_cue(DamageType::Slash)]);
        assert_eq!(sfx.later(), [hit_cue(DamageType::Slash), Cue::Crit]);
        let stone = vec![word("m1", statuses::BLOCKED), word("m1", statuses::OTHER_HAND), word("m1", statuses::BLOCKED)];
        let sfx = act(&b, "h1", "attack", Some(DamageType::Slash), stone);
        assert_eq!((sfx.asked(), sfx.later()), (&[Cue::PlateHit][..], vec![Cue::PlateHit]));
    }

    #[test]
    fn care_guarding_and_the_bag_do_not_sound_like_blows() {
        let b = fight();
        assert_eq!(act(&b, "h1", "skill", None, vec![effect("h2", "heal", 20, 100)]).asked(), [Cue::Heal]);
        assert_eq!(act(&b, "h1", "defend", None, vec![]).asked(), [Cue::Guard]);
        assert_eq!(act(&b, "h1", "defend", None, vec![effect("h1", "heal", 2, 80)]).asked(), [Cue::Heal], "a drip of Regen");
        assert_eq!(act(&b, "h1", "item", None, vec![effect("h1", "heal", 20, 80)]).asked(), [Cue::Drink, Cue::Heal]);
        let bomb = act(&b, "h1", "item", Some(DamageType::Fire), vec![effect("m1", "damage", 9, 91)]);
        assert_eq!(bomb.asked(), [Cue::Throw, Cue::HitFire]);
        assert_eq!(act(&b, "h1", "skill", None, vec![word("h2", "cured:2")]).asked(), [Cue::Cure]);
        assert_eq!(act(&b, "h1", "skill", None, vec![word("h2", "tempered")]).asked(), [Cue::Boon], "an unlisted boon");
        assert_eq!(act(&b, "h1", "skill", None, vec![word("m1", "rooted")]).asked(), [Cue::AilBind], "an unlisted curse");
    }

    #[test]
    fn a_heros_fall_a_creatures_and_a_thin_life_are_told_apart() {
        let b = fight();
        assert!(act(&b, "m1", "attack", None, vec![effect("h1", "ko", 0, 0)]).asked().contains(&Cue::HeroDown));
        assert!(act(&b, "h1", "attack", None, vec![effect("m1", "ko", 0, 0)]).asked().contains(&Cue::FoeDown));
        let low = |hp: i32| act(&b, "m1", "attack", None, vec![effect("h1", "damage", 60 - hp, hp)]).later();
        assert_eq!(low(30), [Cue::LowHealth]);
        assert!(low(50).is_empty() && low(0).is_empty(), "a heartbeat for the healthy or the fallen");
        let mut thin = fight();
        thin.combatants[0].hp = 30;
        let again = act(&thin, "m1", "attack", None, vec![effect("h1", "damage", 5, 25)]);
        assert!(again.later().is_empty(), "it beat again without a new wound crossing the line");
    }

    #[test]
    fn a_once_a_fight_call_has_a_voice_whoever_owns_it() {
        let mut b = fight();
        let calls: Vec<&str> =
            meld_proto::skills::SKILLS.iter().map(|s| s.key).filter(|k| meld_proto::skills::is_once_per_battle(k)).collect();
        assert!(!calls.is_empty());
        for key in calls {
            b.last_skill.insert("h1".into(), key.into());
            assert!(act(&b, "h1", "skill", None, vec![]).asked().contains(&Cue::BigCall), "{key}");
            assert!(!act(&b, "h1", "attack", None, vec![]).asked().contains(&Cue::BigCall), "a plain swing after {key}");
        }
        b.last_skill.insert("h1".into(), "cast:gravity_well".into());
        assert_eq!(act(&b, "h1", "skill", None, vec![]).asked(), [Cue::Focus]);
    }

    fn tell(ears: &mut Ears, now: f64, msg: ServerMsg) -> Sfx {
        let mut sfx = Sfx::default();
        heard(&msg, &fight(), &CraftData::default(), now, 0.2, ears, &mut sfx);
        sfx
    }

    #[test]
    fn your_turn_calls_only_someone_who_is_choosing() {
        let ready = |id: &str| ServerMsg::TurnReady { combatant_id: id.into() };
        let mut ears = Ears::default();
        assert_eq!(tell(&mut ears, 0.0, ready("h1")).asked(), [Cue::TurnReady]);
        assert!(tell(&mut ears, 0.0, ready("h1")).asked().is_empty(), "a refused order handed the same turn back");
        let gauge = |g: f64| ServerMsg::Gauge { updates: vec![("h1".into(), g, 60, vec![])] };
        tell(&mut ears, 0.0, gauge(1.0));
        assert!(tell(&mut ears, 0.0, ready("h1")).asked().is_empty());
        tell(&mut ears, 0.0, gauge(0.1));
        assert_eq!(tell(&mut ears, 0.0, ready("h1")).asked(), [Cue::TurnReady], "the next turn");
        tell(&mut ears, 0.0, gauge(0.1));
        assert!(tell(&mut ears, 0.0, ready("ally")).asked().is_empty(), "somebody else's hero");
        ears.auto = true;
        assert!(tell(&mut ears, 0.0, ready("h1")).asked().is_empty(), "auto-battle is choosing");
    }

    #[test]
    fn the_way_on_opens_once_and_waits_for_the_victory_that_opened_it() {
        let goal = |floor: u32, open: bool| {
            ServerMsg::FloorGoal(serde_json::from_value(serde_json::json!({ "floor": floor, "way_on_open": open })).unwrap())
        };
        let mut ears = Ears::default();
        assert!(tell(&mut ears, 0.0, goal(0, false)).later().is_empty());
        assert_eq!(tell(&mut ears, 1.0, goal(0, true)).later(), [Cue::FloorClear]);
        assert!(tell(&mut ears, 2.0, goal(0, true)).later().is_empty(), "restated");
        assert!(tell(&mut ears, 3.0, goal(1, true)).later().is_empty(), "a floor with no goal is not cleared by arriving");
        ears.won_at = Some(10.0);
        assert!((ears.after_the_jingle(10.5) - 3.0).abs() < 1e-3);
        assert_eq!(ears.after_the_jingle(30.0), 0.0);
    }

    #[test]
    fn money_moving_is_heard_and_looking_at_it_is_not() {
        let purse = |chits: i64| ServerMsg::InventoryData { chits, materials: vec![], gear: vec![], pending: vec![] };
        let mut ears = Ears::default();
        assert!(tell(&mut ears, 0.0, purse(100)).asked().is_empty());
        assert!(tell(&mut ears, 0.0, purse(100)).asked().is_empty());
        assert_eq!(tell(&mut ears, 0.0, purse(60)).asked(), [Cue::Buy]);
        assert_eq!(tell(&mut ears, 0.0, purse(90)).asked(), [Cue::Coins]);
    }

    /// The words are `net.rs`'s own, so read them from where they are written.
    #[test]
    fn the_workshop_answers_with_its_tools_and_refuses_with_a_knock() {
        let line = |v| meld_client::net::repair_line(&v);
        assert_eq!(workshop_cue(&line(serde_json::json!({ "restored": 4 })), false), Cue::Anvil);
        assert_eq!(workshop_cue(&line(serde_json::json!({ "error": { "message": "Not enough chits." } })), false), Cue::UiRefuse);
        assert_eq!(workshop_cue(&meld_client::net::reroll_line(&serde_json::json!({})), false), Cue::Anvil);
        assert_eq!(workshop_cue("made 2x Bloom Salve", true), Cue::Brew);
        assert_eq!(workshop_cue("made 1x Iron Bar", false), Cue::Anvil);
        let net = include_str!("net.rs");
        for said in ["\"made {qty}x", "\"forged {name}", "\"equipped {}"] {
            assert!(net.contains(said), "net.rs no longer says {said}");
        }
    }

    #[test]
    fn a_floors_clock_tolls_as_it_shakes_and_does_not_stop_as_it_falls() {
        let said: Vec<u64> = (0..200).rev().filter(|s| tolls(s + 1, *s, 90, 30)).collect();
        assert_eq!(said, [90, 75, 60, 45, 30, 27, 24, 21, 18, 15, 12, 10, 8, 6, 4, 2]);
        assert!(tolls(95, 88, 90, 30) && tolls(31, 29, 90, 30), "a slow frame does not swallow the news");
        assert!(!tolls(5, 5, 90, 30));
    }

    #[test]
    fn a_pack_is_heard_turning_on_you_and_not_wandering_or_leaving() {
        let me = Vec2::new(10.0, 0.0);
        let walk = |speed: f32| {
            let mut p = Prowl { at: Vec2::ZERO, since: 0.0, onto_you: 0.0 };
            (1..=20).filter(|i| { let t = *i as f32 * 0.1; p.look(Vec2::new(speed * t, 0.0), me, t) }).count()
        };
        assert_eq!(walk(3.2), 1, "a chase is announced once");
        assert_eq!(walk(1.2), 0, "a wander is not a chase");
        assert_eq!(walk(-3.2), 0, "nor is going home");
    }

    #[test]
    fn a_menu_is_heard_opening_moving_and_closing_once_each() {
        let shut = Panels { open: false, cursor: [0; 3], page: (None, None), order: 0, orders: 0, volumes: default(), battle: false };
        let open = Panels { open: true, ..shut };
        assert_eq!(open.since(&shut), Some(Cue::UiOpen));
        assert_eq!(shut.since(&open), Some(Cue::UiClose));
        assert_eq!(open.since(&open), None);
        assert_eq!(Panels { cursor: [1, 0, 0], ..open }.since(&open), Some(Cue::UiMove));
        assert_eq!(Panels { page: (Some(menu::MenuSection::Sound), None), cursor: [1, 0, 0], ..open }.since(&open), Some(Cue::UiPress));
        assert_eq!(Panels { battle: true, ..shut }.since(&open), None, "a fight taking the screen is not a menu closing");
    }

    #[test]
    fn each_kind_of_ground_has_its_own_step() {
        let steps = ["forest", "desert", "tundra", "mire", "seized_engine", "seraphic_oubliette"].map(step_cue);
        for (i, s) in steps.iter().enumerate() {
            assert!(!steps[..i].contains(s), "{s:?} is two kinds of ground");
        }
    }
}
