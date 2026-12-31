//! Account-permanent unlocks: party slots and classes a player EARNS
//! (roadmap `CL-1`, [`docs/proposals/progression-and-unlocks.md`]).
//!
//! A new account starts with **one party slot and the Explorer**. Everything else
//! is earned by playing, and once earned is never lost — a bad dive can't cost you
//! a class.
//!
//! This module is the single source of truth both sides read: the server decides
//! what a milestone grants, the client greys the rows it doesn't own yet and names
//! the trigger. Keeping the trigger text *here* rather than in the client is what
//! stops the UI promising a condition the server doesn't actually check.
//!
//! Triggers are deliberately things a player was going to do anyway, so an unlock
//! reads as recognition rather than a chore.
//!
//! The party slots are one ladder (DG-107): one hero at level 10, 20 and 30 opens the second,
//! third and fourth. A bar never asks for several heroes at a level to open a slot: encounter
//! XP is one pool split among whoever stands, so that would cost N times the fights.

use serde::{Deserialize, Serialize};

use crate::enums::CharacterClass;

/// What an unlock gives you.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind", content = "value")]
pub enum UnlockKind {
    /// The Nth party slot becomes usable (slot 1 needs no unlock).
    PartySlot(i32),
    /// A class becomes selectable in the party builder.
    Class(CharacterClass),
    /// A TITLE — an account-permanent mark of how something was done, granting no power.
    /// The first thing here is the Pacifist, and the distinction matters: a title is the
    /// game noticing a way of playing rather than paying you to play that way.
    Title,
    /// A way for the player's own interface to look (`crate::styles`). No power either.
    Style,
    /// Something that keeps the player's lead hero company. No power either.
    Companion,
    /// A delve opens in town.
    Delve,
    /// The Nth of [`crate::delve_conditions`] may be turned on.
    DelveCondition(u8),
}

/// The condition that grants an unlock. Evaluated server-side against a
/// [`Milestone`] the game loop reports; nothing here is client-checkable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trigger {
    /// Owned from the first login.
    Start,
    /// `heroes` heroes are **simultaneously** at `level` or above during a dive.
    /// Simultaneous rather than ever-reached, so the bar is a party achievement —
    /// and one that gets easier as gear improves, which is the intended pull
    /// toward the loot chase.
    HeroesAtLevel { heroes: i32, level: i32 },
    /// A champion is felled: an elite, a Gatekeeper, or a dungeon's boss.
    EliteFelled,
    /// The party survives an undead rite (an undead boss and its minions), or beats an
    /// undead boss in a dungeon.
    SurvivedUndeadRite,
    /// A full party wipe with at least `heroes` heroes in the party. The
    /// consolation prize for the worst night.
    PartyWipe { heroes: i32 },
    /// The first delve's last fight begins, the one nobody can win.
    LastStand,
    /// Any of what gear is made from is harvested, or a piece is forged. A dungeon has the first
    /// and nobody has to walk home for it. The Foundry notices people who do the work.
    OreHarvested,
    /// A new deepest tile at `distance` or beyond, reached with **no fight taken at all**
    /// this run.
    ///
    /// Walking past everything is not an exploit to close — a player outruns every chaser
    /// (`chase_speed` 4.2 against 6.0) and fights are opt-in, so slipping deep untouched is
    /// a real skill with a real cost: you arrive at your hub's base level with nothing
    /// learned and nothing looted. This notices it. A FLED fight still counts as a fight
    /// taken, so the Pacifist is people who were never seen, not people who ran.
    PacifistDepth { distance: i32 },
    /// A resource node is worked dry. The Open Flower notices people who tend.
    NodeExhausted,
    /// A boss is beaten on a delve floor built as `look` (`crate::looks`).
    BossBeatenIn { look: &'static str },
    /// A delve floor built as `look` is beaten: its goal met and its way on taken. For the
    /// looks no boss lives in.
    FloorBeatenIn { look: &'static str },
    /// `boss` (`crate::bosses`) is beaten in a delve. To ask whether an account ever did it,
    /// ask whether it owns the unlock.
    BossBeaten { boss: &'static str },
    /// The deep delve's tenth floor is beaten with exactly this many of
    /// [`crate::delve_conditions`] on.
    DelveBeaten { conditions: u8 },
}

/// One earnable thing.
#[derive(Debug, Clone, Copy)]
pub struct UnlockDef {
    /// Stable key; what persists and what rides the wire.
    pub key: &'static str,
    pub name: &'static str,
    pub kind: UnlockKind,
    pub trigger: Trigger,
    /// Shown on the locked row in the party builder: how to earn it.
    pub trigger_text: &'static str,
    /// The line under the banner when it lands: what it means for you.
    pub banner: &'static str,
    /// Another unlock that must already be owned. A class you can't field is not
    /// a reward, so every class past the first waits on the slot that seats it.
    pub requires: Option<&'static str>,
}

/// The slime that went home, and then came with you (DG-87).
pub const COMPANION_SLIMELING: &str = "companion_slimeling";

/// The Underfold is open to this account.
pub const DELVE_UNDERFOLD: &str = "delve_underfold";

/// Somebody who walks up and joins the dive in which a party slot opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Joiner {
    /// The slot's unlock key.
    pub slot: &'static str,
    pub class: CharacterClass,
    pub says: &'static str,
}

/// One line here is all it takes for another slot to bring somebody.
pub const JOINERS: &[Joiner] = &[
    Joiner {
        slot: "party_slot_2",
        class: CharacterClass::Hunter,
        says: "I heard fighting. Room for one more?",
    },
    Joiner {
        slot: "party_slot_3",
        class: CharacterClass::Shifter,
        says: "You walk loud. Better if I go with you.",
    },
    Joiner {
        slot: "party_slot_4",
        class: CharacterClass::Resonant,
        says: "Somebody alive! You're hurt. Let me come along.",
    },
];

/// Who comes when `slot` opens for `party`: that slot's own, or whichever of the others the party
/// is still without.
pub fn who_joins(slot: &str, party: &[CharacterClass]) -> Option<&'static Joiner> {
    let own = JOINERS.iter().find(|j| j.slot == slot)?;
    Some(who_comes(own.class, party))
}

/// A `first` for `party`, or whichever of [`JOINERS`] it is still without.
pub fn who_comes(first: CharacterClass, party: &[CharacterClass]) -> &'static Joiner {
    let missing = |j: &&Joiner| !party.contains(&j.class);
    let own = JOINERS.iter().find(|j| j.class == first);
    // The healer first: it is the one a party without it feels.
    own.filter(missing).or_else(|| JOINERS.iter().rev().find(missing)).or(own).unwrap_or(&JOINERS[0])
}

impl UnlockDef {
    /// Nothing may show it to an account that does not own it: its row would give the hidden
    /// boss away.
    pub fn is_secret(&self) -> bool {
        self.trigger == Trigger::BossBeaten { boss: crate::bosses::HIDDEN }
    }

    /// The headline of its card (DG-128). `name` still says plainly what it is, for a list of
    /// what is left to earn.
    pub fn headline(&self) -> &'static str {
        match self.kind {
            UnlockKind::PartySlot(2) => "It's dangerous to go it alone",
            UnlockKind::PartySlot(3) => "Three's company, too",
            UnlockKind::PartySlot(4) => "Now it's a party",
            _ => self.name,
        }
    }
}

/// Every unlock in the game, in the order a player is expected to earn them.
pub const UNLOCKS: &[UnlockDef] = &[
    UnlockDef {
        key: "class_explorer",
        name: "Explorer",
        kind: UnlockKind::Class(CharacterClass::Explorer),
        trigger: Trigger::Start,
        trigger_text: "Yours from the first run.",
        banner: "The mapping order takes anyone, because nobody gets through the Meld alone. \
                 An Explorer sets the pace instead of the damage: its opener MARKS a creature \
                 so every ally hits it harder, and its later calls plate the party, make it \
                 hard to hit, and hurry everyone's turn along.",
        requires: None,
    },
    UnlockDef {
        key: "party_slot_2",
        name: "Second party slot",
        kind: UnlockKind::PartySlot(2),
        trigger: Trigger::HeroesAtLevel { heroes: 1, level: 10 },
        trigger_text: "Bring any hero to level 10.",
        banner: "You have carried enough alone. There is room beside you now.",
        requires: None,
    },
    UnlockDef {
        key: "title_pacifist",
        name: "Pacifist",
        kind: UnlockKind::Title,
        trigger: Trigger::PacifistDepth { distance: 500 },
        trigger_text: "Reach 500 units deep without taking a single fight.",
        banner: "You went out that far and nothing ever knew you were there.",
        requires: None,
    },
    UnlockDef {
        key: "title_termina",
        name: "The Last Passenger",
        kind: UnlockKind::Title,
        trigger: Trigger::BossBeaten { boss: "termina" },
        trigger_text: "Beat Termina, under the Underfold.",
        banner: "The line ended, and you were still standing on it.",
        requires: None,
    },
    UnlockDef {
        key: "title_nestiph",
        name: "Broodbreaker",
        kind: UnlockKind::Title,
        trigger: Trigger::BossBeaten { boss: "nestiph" },
        trigger_text: "Beat Nestiph, under the Underfold.",
        banner: "Nothing she planted will ever open.",
        requires: None,
    },
    UnlockDef {
        key: "title_slake",
        name: "The Uneaten",
        kind: UnlockKind::Title,
        trigger: Trigger::BossBeaten { boss: "slake" },
        trigger_text: "Beat Slake, under the Underfold.",
        banner: "You sat at his table and got up again.",
        requires: None,
    },
    UnlockDef {
        key: "title_ometus",
        name: "The Hour After",
        kind: UnlockKind::Title,
        trigger: Trigger::BossBeaten { boss: "ometus" },
        trigger_text: "Beat Ometus, at the bottom of everything.",
        banner: "Time moved again, because you made it.",
        requires: None,
    },
    UnlockDef {
        key: "title_allfather",
        name: "Followed One Home",
        kind: UnlockKind::Title,
        trigger: Trigger::BossBeaten { boss: crate::bosses::HIDDEN },
        trigger_text: "Follow one home.",
        banner: "Every slime there ever was went home to him in the end, and told him what \
                 hurt it. You are what hurt it. He is a puddle now, and the puddle is \
                 already going off in every direction, to see what else there is.",
        requires: None,
    },
    UnlockDef {
        key: COMPANION_SLIMELING,
        name: "The One That Stayed",
        kind: UnlockKind::Companion,
        trigger: Trigger::BossBeaten { boss: crate::bosses::HIDDEN },
        trigger_text: "Follow one home.",
        banner: "The little gold one looked at the way it came, and then at you. It has \
                 nobody left to tell things to. It has decided that you will do.",
        requires: None,
    },
    UnlockDef {
        key: "class_hunter",
        name: "Hunter",
        kind: UnlockKind::Class(CharacterClass::Hunter),
        trigger: Trigger::BossBeaten { boss: "briarlord" },
        trigger_text: "Beat the Briarlord, on the Sunken Garden's second floor.",
        banner: "The Den heard what you did to the Briarlord. A Hunter \
                 fights on ADRENALINE: every basic attack banks it and every skill spends it, \
                 so the longer a fight runs the harder you hit. Its intel also names what you \
                 are walking into before you commit to it.",
        requires: None,
    },
    UnlockDef {
        key: "class_resonant",
        name: "Resonant",
        kind: UnlockKind::Class(CharacterClass::Resonant),
        // The wipe IS the lesson, so it pays out on the first one — which for a new
        // account is a solo death. Gating this behind the second slot would push the
        // healer past the exact fight that explains why you want a healer.
        trigger: Trigger::PartyWipe { heroes: 1 },
        trigger_text: "Lose a run to a wipe. You'll learn what you were missing.",
        banner: "That fight wanted a healer. A Resonant keeps a party standing: it heals an \
                 ally from its own HP, grants Regen so wounds keep closing, and Wards \
                 damage before it lands. Wounds carry between fights — this is how you stop \
                 starting the next one already hurt.",
        requires: None,
    },
    UnlockDef {
        key: "party_slot_3",
        name: "Third party slot",
        kind: UnlockKind::PartySlot(3),
        trigger: Trigger::HeroesAtLevel { heroes: 1, level: 20 },
        trigger_text: "Bring any hero to level 20.",
        banner: "There is room for a third beside you.",
        requires: Some("party_slot_2"),
    },
    UnlockDef {
        key: "class_shifter",
        name: "Shifter",
        kind: UnlockKind::Class(CharacterClass::Shifter),
        trigger: Trigger::HeroesAtLevel { heroes: 1, level: 20 },
        trigger_text: "Bring any hero to level 20. One comes to find you.",
        banner: "Fast and fragile, and the only class that dodges by default. A Shifter robs \
                 creatures in the middle of a fight, and sees the traps you would have \
                 walked into.",
        requires: Some("party_slot_3"),
    },
    UnlockDef {
        key: DELVE_UNDERFOLD,
        name: "The Underfold",
        kind: UnlockKind::Delve,
        trigger: Trigger::LastStand,
        trigger_text: "Reach the last stand, at the bottom of the Sunken Garden.",
        banner: "You stood where nobody wins. The Underfold is open: ten floors, deeper and \
                 harder.",
        requires: None,
    },
    UnlockDef {
        key: "class_phoenix_guard",
        name: "Phoenix Guard",
        kind: UnlockKind::Class(CharacterClass::PhoenixGuard),
        trigger: Trigger::SurvivedUndeadRite,
        trigger_text: "Survive an undead rite, or beat a risen boss in a dungeon.",
        banner: "The Order walks out of fires nothing else survives, and one of them saw you \
                 do it. A Phoenix Guard is the wall: the most HP and armour in the game, it \
                 soaks what was aimed at everyone else and burns undead ordinary steel barely \
                 scratches.",
        requires: Some("party_slot_3"),
    },
    UnlockDef {
        key: "party_slot_4",
        name: "Fourth party slot",
        kind: UnlockKind::PartySlot(4),
        trigger: Trigger::HeroesAtLevel { heroes: 1, level: 30 },
        trigger_text: "Bring any hero to level 30.",
        banner: "There is room for three beside you now: a full party.",
        requires: Some("party_slot_3"),
    },
    UnlockDef {
        key: "class_smithwright",
        name: "Smithwright",
        kind: UnlockKind::Class(CharacterClass::Smithwright),
        trigger: Trigger::OreHarvested,
        trigger_text: "Harvest any ore, or the bark that stands in for it.",
        banner: "You got your hands dirty. The Foundry only ever recruits people who have. A \
                 Smithwright fights with the trade's own tools — a hammer that staggers, a \
                 bulwark planted in front of the line — and raises the field forge, so the \
                 party stops walking home to mend.",
        requires: Some("party_slot_3"),
    },
    UnlockDef {
        key: "class_keeper",
        name: "Keeper",
        kind: UnlockKind::Class(CharacterClass::Keeper),
        trigger: Trigger::NodeExhausted,
        trigger_text: "Take everything one resource node has.",
        banner: "You took the whole vein and left nothing rotting. The Open Flower has been \
                 waiting for someone patient. A Keeper mends between fights instead of \
                 during them, and its still turns a patch of ground into somewhere the party \
                 can actually rest.",
        requires: Some("party_slot_3"),
    },
    UnlockDef {
        key: "class_rift_knight",
        name: "Rift Knight",
        kind: UnlockKind::Class(CharacterClass::RiftKnight),
        // `EliteFelled` was raised at the battle-end site and consumed by NOTHING — a
        // fully-wired milestone with no unlock behind it. The Wall Defense Force recruits
        // people who have personally put down something that was going to reach the gate,
        // so this is the trigger it was waiting for.
        trigger: Trigger::EliteFelled,
        trigger_text: "Fell a champion: an Elite in the wild, or a dungeon's boss.",
        banner: "You closed a breach. The Wall Defense Force does not care where it \
                 happened. A Rift Drop-Trooper does not walk to the fight: it tears a hole \
                 in the world, steps out of reach entirely, and comes down on whatever it \
                 picked with everything it never spent getting there.",
        requires: Some("party_slot_3"),
    },
    UnlockDef {
        key: "class_iron_hull",
        name: "Iron Hull Monk",
        kind: UnlockKind::Class(CharacterClass::IronHull),
        // The deepest bar in the game, and the right one: the order's whole doctrine is
        // ENDURANCE — equilibrium held over time — so it recruits from people who kept a
        // full party standing far enough out to prove it. Layered like the other
        // `HeroesAtLevel` rows, so one milestone can satisfy this and the slot bars at once.
        trigger: Trigger::HeroesAtLevel { heroes: 4, level: 20 },
        trigger_text: "Have four heroes at level 20 at the same time, on the same dive.",
        banner: "Four of you, still standing, that far out. The Order of the Iron Hull has \
                 one measure and you met it. Their art is not force but EQUILIBRIUM — take \
                 the blow's momentum, root to the deck, and give it back — and the bell \
                 they strike is heard by everything in front of you at once.",
        requires: Some("party_slot_4"),
    },
    UnlockDef {
        key: "class_psyker",
        name: "Psyker",
        kind: UnlockKind::Class(CharacterClass::Psyker),
        trigger: Trigger::PartyWipe { heroes: 3 },
        trigger_text: "Lose a full party of three or more. Someone will explain why.",
        banner: "Nothing you swung mattered. The Psyker does not swing — it seats \
                 Manifestations that fire on their own every turn: armour-ignoring damage, \
                 Metal plates for the party, and a drag on the enemy's ATB gauge.",
        requires: Some("party_slot_4"),
    },
    UnlockDef {
        key: "style_drowned_temple",
        name: "Drowned Temple look",
        kind: UnlockKind::Style,
        trigger: Trigger::BossBeatenIn { look: "drowned_temple" },
        trigger_text: "Beat a boss on a Drowned Temple floor.",
        banner: "Wet stone and green bronze for your menus and your battle rings, and colors \
                 for your heroes. Put them on under Look in the menu.",
        requires: None,
    },
    UnlockDef {
        key: "style_overgrown_ruin",
        name: "Overgrown Ruin look",
        kind: UnlockKind::Style,
        trigger: Trigger::BossBeatenIn { look: "overgrown_ruin" },
        trigger_text: "Beat a boss on an Overgrown Ruin floor.",
        banner: "Mossy stone and ivy for your menus and your battle rings, and colors for your \
                 heroes. Put them on under Look in the menu.",
        requires: None,
    },
    UnlockDef {
        key: "style_buried_tomb",
        name: "Buried Tomb look",
        kind: UnlockKind::Style,
        trigger: Trigger::FloorBeatenIn { look: "buried_tomb" },
        trigger_text: "Beat a Buried Tomb floor and take the way on.",
        banner: "Carved sandstone and gold for your menus and your battle rings, and colors for \
                 your heroes. Put them on under Look in the menu.",
        requires: None,
    },
    UnlockDef {
        key: "style_ice_cave",
        name: "Ice Cave look",
        kind: UnlockKind::Style,
        trigger: Trigger::FloorBeatenIn { look: "ice_cave" },
        trigger_text: "Beat an Ice Cave floor and take the way on.",
        banner: "Clear ice and hoarfrost for your menus and your battle rings, and colors for \
                 your heroes. Put them on under Look in the menu.",
        requires: None,
    },
    UnlockDef {
        key: "style_lava_cave",
        name: "Lava Cave look",
        kind: UnlockKind::Style,
        trigger: Trigger::BossBeatenIn { look: "lava_cave" },
        trigger_text: "Beat a boss on a Lava Cave floor.",
        banner: "Black crust and live embers for your menus and your battle rings, and colors \
                 for your heroes. Put them on under Look in the menu.",
        requires: None,
    },
    UnlockDef {
        key: "style_swamp",
        name: "Sunken Mire look",
        kind: UnlockKind::Style,
        trigger: Trigger::BossBeatenIn { look: "swamp" },
        trigger_text: "Beat a boss on a Sunken Mire floor.",
        banner: "Peat, rope and glowing toadstools for your menus and your battle rings, and \
                 colors for your heroes. Put them on under Look in the menu.",
        requires: None,
    },
    UnlockDef {
        key: "style_hollow_tree",
        name: "Hollow Tree look",
        kind: UnlockKind::Style,
        trigger: Trigger::BossBeatenIn { look: "hollow_tree" },
        trigger_text: "Beat a boss on a Hollow Tree floor.",
        banner: "Old bark and warm amber for your menus and your battle rings, and colors for \
                 your heroes. Put them on under Look in the menu.",
        requires: None,
    },
    UnlockDef {
        key: "style_bone_hive",
        name: "Bone Hive look",
        kind: UnlockKind::Style,
        trigger: Trigger::BossBeatenIn { look: "bone_hive" },
        trigger_text: "Beat a boss on a Bone Hive floor.",
        banner: "Purple comb, bone and honey for your menus and your battle rings, and colors \
                 for your heroes. Put them on under Look in the menu.",
        requires: None,
    },
    UnlockDef {
        key: "style_panopticon",
        name: "Panopticon look",
        kind: UnlockKind::Style,
        trigger: Trigger::BossBeatenIn { look: "panopticon" },
        trigger_text: "Beat a boss on a Panopticon floor.",
        banner: "Pale stone and eyes of gold for your menus and your battle rings, and colors \
                 for your heroes. Put them on under Look in the menu.",
        requires: None,
    },
    UnlockDef {
        key: "style_machine_works",
        name: "Machine Works look",
        kind: UnlockKind::Style,
        trigger: Trigger::FloorBeatenIn { look: "machine_works" },
        trigger_text: "Beat a Machine Works floor and take the way on.",
        banner: "Riveted iron and lamplight for your menus and your battle rings, and colors \
                 for your heroes. Put them on under Look in the menu.",
        requires: None,
    },
    UnlockDef {
        key: "style_velvet_hall",
        name: "Velvet Hall look",
        kind: UnlockKind::Style,
        trigger: Trigger::FloorBeatenIn { look: "velvet_hall" },
        trigger_text: "Beat a Velvet Hall floor and take the way on.",
        banner: "Velvet, lace and pearls for your menus and your battle rings, and colors for \
                 your heroes. Put them on under Look in the menu.",
        requires: None,
    },
    UnlockDef {
        key: "style_termina",
        name: "Termina look",
        kind: UnlockKind::Style,
        trigger: Trigger::BossBeaten { boss: "termina" },
        trigger_text: "Beat Termina, under the Underfold.",
        banner: "Night rails, brass and a lit signal for your menus and your battle rings, and \
                 colors for your heroes. Put them on under Look in the menu.",
        requires: None,
    },
    UnlockDef {
        key: "style_nestiph",
        name: "Nestiph look",
        kind: UnlockKind::Style,
        trigger: Trigger::BossBeaten { boss: "nestiph" },
        trigger_text: "Beat Nestiph, under the Underfold.",
        banner: "Pale stone and everything that grows on it for your menus and your battle \
                 rings, and colors for your heroes. Put them on under Look in the menu.",
        requires: None,
    },
    UnlockDef {
        key: "style_slake",
        name: "Slake look",
        kind: UnlockKind::Style,
        trigger: Trigger::BossBeaten { boss: "slake" },
        trigger_text: "Beat Slake, under the Underfold.",
        banner: "Gold, wine and a figured cloth for your menus and your battle rings, and \
                 colors for your heroes. Put them on under Look in the menu.",
        requires: None,
    },
    UnlockDef {
        key: "style_ometus",
        name: "Ometus look",
        kind: UnlockKind::Style,
        trigger: Trigger::BossBeaten { boss: "ometus" },
        trigger_text: "Beat Ometus, at the bottom of everything.",
        banner: "Bone, chain and broken rings for your menus and your battle rings, and colors \
                 for your heroes. Put them on under Look in the menu.",
        requires: None,
    },
    UnlockDef {
        key: "style_allfather",
        name: "All-Father look",
        kind: UnlockKind::Style,
        trigger: Trigger::BossBeaten { boss: "allfather" },
        trigger_text: "Follow the one that will not fight you.",
        banner: "The whole heap of him, for your menus and your battle rings, and colors for \
                 your heroes. Put them on under Look in the menu.",
        requires: None,
    },
    UnlockDef {
        key: "condition_journey",
        name: "Hero's Journey",
        kind: UnlockKind::DelveCondition(1),
        trigger: Trigger::DelveBeaten { conditions: 0 },
        trigger_text: "Beat floor 10 of The Underfold.",
        banner: "The Underfold has a harder way down now. Choose it at the mouth: set out with one hero, and find the others below.",
        requires: None,
    },
    UnlockDef {
        key: "condition_carry",
        name: "Only What You Can Carry",
        kind: UnlockKind::DelveCondition(2),
        trigger: Trigger::DelveBeaten { conditions: 1 },
        trigger_text: "Beat floor 10 with Hero's Journey on.",
        banner: "One more to stack on The Underfold: no party bag. Your heroes carry what they can and the rest stays behind.",
        requires: Some("condition_journey"),
    },
    UnlockDef {
        key: "condition_not_naive",
        name: "Monsters Aren't Naive",
        kind: UnlockKind::DelveCondition(3),
        trigger: Trigger::DelveBeaten { conditions: 2 },
        trigger_text: "Beat floor 10 with Only What You Can Carry on.",
        banner: "One more to stack on The Underfold: its creatures know everything they will ever know from the first floor on.",
        requires: Some("condition_carry"),
    },
    UnlockDef {
        key: "condition_only_reds",
        name: "Only Reds",
        kind: UnlockKind::DelveCondition(4),
        trigger: Trigger::DelveBeaten { conditions: 3 },
        trigger_text: "Beat floor 10 with Monsters Aren't Naive on.",
        banner: "The last to stack on The Underfold: every piece that drops is red, more of them drop, and none of it comes home.",
        requires: Some("condition_not_naive"),
    },
];

/// `boss`, if beating it earns anything.
pub fn boss_waited_on(boss: &str) -> Option<&'static str> {
    UNLOCKS.iter().find_map(|u| match u.trigger {
        Trigger::BossBeaten { boss: b } if b == boss => Some(b),
        _ => None,
    })
}

pub fn unlock(key: &str) -> Option<&'static UnlockDef> {
    UNLOCKS.iter().find(|u| u.key == key)
}

/// What a brand-new account owns: one slot, one class.
pub fn starting_unlocks() -> Vec<&'static str> {
    UNLOCKS
        .iter()
        .filter(|u| u.trigger == Trigger::Start)
        .map(|u| u.key)
        .collect()
}

/// How many party slots a set of owned unlocks is worth. Always at least 1 — slot
/// 1 needs no unlock, so a player with nothing still has a party.
pub fn party_slots(owned: &[String]) -> i32 {
    UNLOCKS
        .iter()
        .filter(|u| owned.iter().any(|o| o == u.key))
        .filter_map(|u| match u.kind {
            UnlockKind::PartySlot(n) => Some(n),
            _ => None,
        })
        .max()
        .unwrap_or(1)
        .max(1)
}

/// Which classes a set of owned unlocks can field. Always includes the Explorer:
/// an account with no unlocks at all still has to be able to build a party.
pub fn owned_classes(owned: &[String]) -> Vec<CharacterClass> {
    let mut out = vec![CharacterClass::Explorer];
    for u in UNLOCKS {
        if let UnlockKind::Class(c) = u.kind {
            if c != CharacterClass::Explorer && owned.iter().any(|o| o == u.key) {
                out.push(c);
            }
        }
    }
    out
}

/// The unlock that grants a class, if the class is earnable.
pub fn unlock_for_class(class: CharacterClass) -> Option<&'static UnlockDef> {
    UNLOCKS.iter().find(|u| u.kind == UnlockKind::Class(class))
}

/// The wire view of an unlock, for the banner and the locked party-builder row.
/// The display name of the unlock `def` has to be held FIRST, if it has one.
pub fn requires_name(def: &UnlockDef) -> Option<&'static str> {
    def.requires.and_then(unlock).map(|u| u.name)
}

/// The WHOLE condition, as one sentence for a locked row: what to go and do, plus the
/// seat that has to exist before doing it counts.
///
/// [`granted_by`] refuses an unlock whose prerequisite is not owned, and the row used to
/// show `trigger_text` alone. So the Keeper advertised "Work a resource node dry" to a
/// player who could not hold a third hero yet: they did it, repeatedly, and nothing
/// happened, with nothing anywhere naming what was actually missing. Both halves travel
/// together now, from the registry both sides read.
pub fn how_to_earn(def: &UnlockDef, owned: &[String]) -> String {
    match requires_name(def) {
        Some(req) if !owned.iter().any(|o| Some(o.as_str()) == def.requires) => {
            format!("{} (first: {req})", def.trigger_text)
        }
        _ => def.trigger_text.to_string(),
    }
}

/// The class keys an account can actually field, given what it `owned`.
///
/// ONE answer, so a surface that stocks, lists or prices per class cannot disagree with the
/// party builder about which classes exist for this player. The starting class is implicit
/// (`starting_unlocks`), so a brand-new account is never handed an empty set — an empty set
/// is indistinguishable from a bug at every call site that would consume it.
pub fn classes_owned(owned: &[String]) -> Vec<&'static str> {
    let mut v: Vec<&'static str> = UNLOCKS
        .iter()
        .filter(|d| owned.iter().any(|o| o == d.key))
        .filter_map(|d| match d.kind {
            UnlockKind::Class(c) => Some(crate::equipment::class_key(c)),
            _ => None,
        })
        .collect();
    for k in starting_unlocks() {
        if let Some(UnlockKind::Class(c)) =
            UNLOCKS.iter().find(|d| d.key == k).map(|d| d.kind)
        {
            let key = crate::equipment::class_key(c);
            if !v.contains(&key) {
                v.push(key);
            }
        }
    }
    v.sort_unstable();
    v.dedup();
    v
}

pub fn view(def: &UnlockDef, owned: &[String]) -> crate::realtime::run::UnlockView {
    let (kind, class_key, slot) = match def.kind {
        UnlockKind::PartySlot(n) => ("party_slot", None, Some(n)),
        UnlockKind::Class(c) => (
            "class",
            Some(crate::equipment::class_key(c).to_string()),
            None,
        ),
        // A title grants no power, so it names no class and opens no slot — the party
        // builder ignores it and only the banner has anything to say.
        UnlockKind::Title => ("title", None, None),
        UnlockKind::Style => ("style", None, None),
        UnlockKind::Companion => ("companion", None, None),
        UnlockKind::Delve => ("delve", None, None),
        UnlockKind::DelveCondition(_) => ("condition", None, None),
    };
    crate::realtime::run::UnlockView {
        key: def.key.to_string(),
        name: def.name.to_string(),
        kind: kind.to_string(),
        class_key,
        slot,
        trigger_text: def.trigger_text.to_string(),
        banner: def.banner.to_string(),
        requires_name: requires_name(def).map(str::to_string),
        requires_met: def.requires.is_none_or(|r| owned.iter().any(|o| o == r)),
    }
}

/// A thing that just happened in a dive, which an unlock might be waiting on.
/// The game loop reports these; [`granted_by`] turns one into unlocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Milestone {
    /// The most heroes simultaneously at-or-above a level. Carries the level and
    /// the count so one milestone can satisfy every `HeroesAtLevel` bar at once.
    HeroesReached { heroes: i32, level: i32 },
    EliteFelled,
    SurvivedUndeadRite,
    PartyWiped { heroes: i32 },
    LastStand,
    GearForged,
    OreHarvested,
    NodeExhausted,
    BossBeatenIn { look: &'static str },
    FloorBeatenIn { look: &'static str },
    BossBeaten { boss: &'static str },
    DelveBeaten { conditions: u8 },
    /// A new deepest tile, and how many fights the run had taken by then. Both travel
    /// together so the Pacifist can be judged on the spot — asking "was it untouched?"
    /// later would need a history the run does not keep.
    ReachedUntouched { distance: i32, fights: i32 },
}

/// Which unlocks a milestone grants, given what's already owned. Returns only
/// *new* unlocks whose prerequisite is met — so a class whose seat doesn't exist
/// yet stays locked, and re-reporting a milestone grants nothing twice. A slot and the class
/// that waits on it can both come of one milestone.
pub fn granted_by(milestone: Milestone, owned: &[String]) -> Vec<&'static UnlockDef> {
    let mut new: Vec<&'static UnlockDef> = Vec::new();
    for u in UNLOCKS {
        let has = |k: &str| owned.iter().any(|o| o == k) || new.iter().any(|n| n.key == k);
        let open_already = u.kind == UnlockKind::Delve && crate::delves::first_delve_done(owned);
        if !has(u.key) && !open_already && u.requires.is_none_or(has) && earns(u.trigger, milestone) {
            new.push(u);
        }
    }
    new
}

fn earns(trigger: Trigger, milestone: Milestone) -> bool {
    match (trigger, milestone) {
        (
            Trigger::HeroesAtLevel { heroes, level },
            Milestone::HeroesReached { heroes: got, level: at },
        ) => got >= heroes && at >= level,
        (Trigger::EliteFelled, Milestone::EliteFelled) => true,
        (Trigger::SurvivedUndeadRite, Milestone::SurvivedUndeadRite) => true,
        (Trigger::PartyWipe { heroes }, Milestone::PartyWiped { heroes: got }) => got >= heroes,
        (Trigger::LastStand, Milestone::LastStand) => true,
        (Trigger::OreHarvested, Milestone::OreHarvested | Milestone::GearForged) => true,
        (Trigger::NodeExhausted, Milestone::NodeExhausted) => true,
        (Trigger::BossBeatenIn { look }, Milestone::BossBeatenIn { look: at }) => look == at,
        (Trigger::FloorBeatenIn { look }, Milestone::FloorBeatenIn { look: at }) => look == at,
        (Trigger::BossBeaten { boss }, Milestone::BossBeaten { boss: at }) => boss == at,
        (Trigger::DelveBeaten { conditions }, Milestone::DelveBeaten { conditions: with }) => conditions == with,
        (Trigger::PacifistDepth { distance }, Milestone::ReachedUntouched { distance: got, fights }) => {
            fights == 0 && got >= distance
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_hero_at_ten_twenty_and_thirty_opens_the_three_slots() {
        let slot = |n| UNLOCKS.iter().find(|u| u.kind == UnlockKind::PartySlot(n)).unwrap().trigger;
        for (n, level) in [(2, 10), (3, 20), (4, 30)] {
            assert_eq!(slot(n), Trigger::HeroesAtLevel { heroes: 1, level }, "slot {n}");
        }
    }

    #[test]
    fn every_slot_brings_somebody_the_party_does_not_have() {
        let slots: Vec<&str> = UNLOCKS.iter().filter(|u| matches!(u.kind, UnlockKind::PartySlot(_))).map(|u| u.key).collect();
        assert_eq!(JOINERS.iter().map(|j| j.slot).collect::<Vec<_>>(), slots, "in the order they open");
        for j in JOINERS {
            assert!(unlock_for_class(j.class).is_some());
            assert!(j.says.len() <= 48, "one short line: {:?}", j.says);
        }
        use CharacterClass::{Explorer, Hunter, Resonant, Shifter};
        let who = |slot, party: &[CharacterClass]| who_joins(slot, party).map(|j| j.class);
        assert_eq!(who("party_slot_2", &[Explorer]), Some(Hunter));
        assert_eq!(who("party_slot_2", &[Hunter]), Some(Resonant), "never a second one while others are missing");
        assert_eq!(who("party_slot_4", &[Explorer, Resonant, Hunter]), Some(Shifter));
        assert_eq!(who("party_slot_4", &[Resonant, Hunter, Shifter]), Some(Resonant), "somebody comes whatever they have");
        assert_eq!(who("class_hunter", &[Explorer]), None);
    }

    #[test]
    fn each_party_slot_has_a_headline_of_its_own() {
        let slots: Vec<&UnlockDef> = UNLOCKS.iter().filter(|u| matches!(u.kind, UnlockKind::PartySlot(_))).collect();
        assert_eq!(slots.len(), 3);
        assert!(slots.iter().all(|u| u.headline() != u.name));
        assert_eq!(unlock("class_hunter").unwrap().headline(), "Hunter");
    }

    /// The Pacifist is people who were never SEEN, not people who ran. A fled fight was
    /// still a fight taken, and `fights` is incremented when a battle is assembled rather
    /// than when it is won, so fleeing cannot launder a run into a quiet one.
    #[test]
    fn the_pacifist_is_earned_by_never_fighting_at_all() {
        let untouched = |d, f| {
            granted_by(Milestone::ReachedUntouched { distance: d, fights: f }, &[])
                .iter()
                .any(|u| u.key == "title_pacifist")
        };
        assert!(untouched(500, 0), "500 deep with no fights earned nothing");
        assert!(untouched(3250, 0), "deeper still counts");
        assert!(!untouched(500, 1), "one fight is not pacifism");
        assert!(!untouched(499, 0), "granted short of the bar");
        // And it is a TITLE: no slot, no class, no power.
        let def = UNLOCKS.iter().find(|u| u.key == "title_pacifist").unwrap();
        assert!(matches!(def.kind, UnlockKind::Title));
        let v = view(def, &[]);
        assert_eq!(v.kind, "title");
        assert!(v.class_key.is_none() && v.slot.is_none());
    }

    /// Anything that wants to hang on one of them asks this way.
    #[test]
    fn each_major_boss_leaves_a_title_and_a_look_of_its_own() {
        let left = |boss: &'static str| granted_by(Milestone::BossBeaten { boss }, &[]).iter().map(|u| u.key).collect::<Vec<_>>();
        for boss in crate::bosses::MAJOR {
            assert_eq!(left(boss), vec![format!("title_{boss}"), format!("style_{boss}")]);
        }
        assert_eq!(left(crate::bosses::HIDDEN), vec!["title_allfather", COMPANION_SLIMELING, "style_allfather"]);
        assert!(granted_by(Milestone::BossBeaten { boss: "ironmaw" }, &[]).is_empty());
    }

    #[test]
    fn whatever_the_hidden_boss_leaves_is_a_secret_and_nothing_else_is() {
        let left = granted_by(Milestone::BossBeaten { boss: crate::bosses::HIDDEN }, &[]);
        assert!(left.iter().any(|u| u.key == COMPANION_SLIMELING && u.kind == UnlockKind::Companion));
        for u in UNLOCKS {
            assert_eq!(u.is_secret(), left.iter().any(|l| l.key == u.key), "{}", u.key);
        }
    }

    /// A locked row has to name EVERY condition, not just the fun one. The Keeper and the
    /// Smithwright both sit behind `party_slot_3`, and `granted_by` silently refuses them
    /// until it is held — so a player who worked a node dry (the Keeper's stated trigger)
    /// got nothing and had no way to find out why.
    #[test]
    fn a_locked_unlock_names_the_prerequisite_it_is_waiting_on() {
        for def in UNLOCKS {
            let Some(req) = def.requires else { continue };
            let req_name = requires_name(def)
                .unwrap_or_else(|| panic!("{}'s prerequisite {req} is not in the registry", def.key));
            // Nothing held: the sentence must carry both halves.
            let cold = how_to_earn(def, &[]);
            assert!(
                cold.contains(def.trigger_text),
                "{}: {cold:?} dropped what to go and do",
                def.key
            );
            assert!(
                cold.contains(req_name),
                "{}: {cold:?} never names the {req_name} it is really waiting on",
                def.key
            );
            // Prerequisite held: it is the only condition left, so saying it again is noise.
            let warm = how_to_earn(def, &[req.to_string()]);
            assert_eq!(
                warm, def.trigger_text,
                "{}: a met prerequisite should stop being mentioned",
                def.key
            );
        }
    }

    /// The two profession classes are the reason this exists — hold them by name, since a
    /// registry-wide rule passes trivially if nothing in it has a prerequisite.
    #[test]
    fn the_profession_classes_say_they_need_the_third_seat() {
        for key in ["class_keeper", "class_smithwright"] {
            let def = unlock(key).unwrap();
            let line = how_to_earn(def, &[]);
            assert!(
                line.contains("Third party slot"),
                "{key} advertises {line:?} with no mention of the seat it needs"
            );
        }
    }

    #[test]
    fn harvesting_ore_once_earns_the_smithwright_and_emptying_a_node_the_keeper() {
        let owned = ["party_slot_3".to_string()];
        let from = |m| keys(granted_by(m, &owned));
        assert_eq!(from(Milestone::OreHarvested), ["class_smithwright"]);
        assert_eq!(from(Milestone::GearForged), ["class_smithwright"]);
        assert_eq!(from(Milestone::NodeExhausted), ["class_keeper"]);
    }

    fn keys(v: Vec<&'static UnlockDef>) -> Vec<&'static str> {
        v.into_iter().map(|u| u.key).collect()
    }

    #[test]
    fn a_fresh_account_has_one_slot_and_one_class() {
        let owned: Vec<String> = starting_unlocks().iter().map(|s| s.to_string()).collect();
        assert_eq!(owned, vec!["class_explorer"]);
        assert_eq!(party_slots(&owned), 1);
        assert_eq!(owned_classes(&owned), vec![CharacterClass::Explorer]);
        // Even a corrupt/empty unlock set must leave a playable account.
        assert_eq!(party_slots(&[]), 1);
        assert_eq!(owned_classes(&[]), vec![CharacterClass::Explorer]);
    }

    #[test]
    fn every_unlock_is_reachable_and_says_how() {
        let mut seen = std::collections::HashSet::new();
        for u in UNLOCKS {
            assert!(seen.insert(u.key), "duplicate unlock {}", u.key);
            assert!(!u.trigger_text.is_empty() && !u.banner.is_empty(), "{}", u.key);
            assert_eq!(unlock(u.key).map(|d| d.key), Some(u.key));
            // A prerequisite must be a real unlock, and must come EARLIER in the
            // list — a cycle or a forward reference is a permanently locked class.
            if let Some(req) = u.requires {
                let ri = UNLOCKS.iter().position(|o| o.key == req);
                let ui = UNLOCKS.iter().position(|o| o.key == u.key);
                assert!(ri.is_some(), "{} requires unknown {}", u.key, req);
                assert!(ri < ui, "{} requires {} which comes later", u.key, req);
            }
        }
        // Four slots, ten classes, and the Explorer is the only free one.
        let slots: Vec<i32> = UNLOCKS
            .iter()
            .filter_map(|u| match u.kind {
                UnlockKind::PartySlot(n) => Some(n),
                _ => None,
            })
            .collect();
        assert_eq!(slots, vec![2, 3, 4], "slot 1 needs no unlock");
        assert_eq!(
            UNLOCKS.iter().filter(|u| matches!(u.kind, UnlockKind::Class(_))).count(),
            10
        );
    }

    #[test]
    fn a_look_is_earned_where_it_is_found() {
        for u in UNLOCKS {
            if let Trigger::BossBeatenIn { look } | Trigger::FloorBeatenIn { look } = u.trigger {
                let place = crate::looks::look(look).expect("a real look");
                assert!(u.trigger_text.contains(place.name), "{} does not say where", u.key);
            }
        }
        let beat = |look| keys(granted_by(Milestone::BossBeatenIn { look }, &[]));
        assert_eq!(beat("drowned_temple"), vec!["style_drowned_temple"]);
        assert!(beat("ice_cave").is_empty(), "no boss lives there");
        let past = |look| keys(granted_by(Milestone::FloorBeatenIn { look }, &[]));
        assert_eq!(past("ice_cave"), vec!["style_ice_cave"]);
        assert!(past("drowned_temple").is_empty(), "its boss has to fall");
    }

    #[test]
    fn a_class_waits_for_a_seat_to_sit_in() {
        let owned = vec!["class_explorer".to_string(), "party_slot_2".to_string()];
        assert!(keys(granted_by(Milestone::EliteFelled, &owned)).is_empty());
        let owned = [owned, vec!["party_slot_3".to_string()]].concat();
        assert_eq!(keys(granted_by(Milestone::EliteFelled, &owned)), vec!["class_rift_knight"]);
    }

    #[test]
    fn the_briarlord_gives_the_hunter_to_a_lone_hero() {
        let owned = vec!["class_explorer".to_string()];
        let beat = Milestone::BossBeaten { boss: "briarlord" };
        assert_eq!(keys(granted_by(beat, &owned)), vec!["class_hunter"]);
        assert!(granted_by(beat, &[owned, vec!["class_hunter".to_string()]].concat()).is_empty());
    }

    #[test]
    fn the_first_wipe_hands_over_the_healer_even_solo() {
        // The Resonant is the ONE class with no seat requirement, because the fight
        // that teaches you why you want a healer is the one a lone hero loses — and
        // that happens long before the second slot opens at level 10.
        let owned = vec!["class_explorer".to_string()];
        assert_eq!(
            keys(granted_by(Milestone::PartyWiped { heroes: 1 }, &owned)),
            vec!["class_resonant"]
        );
        // Once earned it is never re-granted, so a second bad night is quiet.
        let owned = vec!["class_explorer".to_string(), "class_resonant".to_string()];
        assert!(keys(granted_by(Milestone::PartyWiped { heroes: 1 }, &owned)).is_empty());
    }

    #[test]
    fn a_level_milestone_grants_only_the_bars_it_clears() {
        let mut owned = vec!["class_explorer".to_string()];
        // One hero at 9 clears nothing; at 10 it opens the second slot.
        assert!(keys(granted_by(Milestone::HeroesReached { heroes: 1, level: 9 }, &owned)).is_empty());
        assert_eq!(
            keys(granted_by(Milestone::HeroesReached { heroes: 1, level: 10 }, &owned)),
            vec!["party_slot_2"]
        );
        owned.push("party_slot_2".to_string());

        assert!(keys(granted_by(Milestone::HeroesReached { heroes: 1, level: 19 }, &owned)).is_empty());
        assert_eq!(
            keys(granted_by(Milestone::HeroesReached { heroes: 1, level: 20 }, &owned)),
            vec!["party_slot_3", "class_shifter"],
            "the slot and who fills it, in one go"
        );
        owned.extend(["party_slot_3".to_string(), "class_shifter".to_string()]);
        assert!(keys(granted_by(Milestone::HeroesReached { heroes: 3, level: 29 }, &owned)).is_empty());
        assert_eq!(keys(granted_by(Milestone::HeroesReached { heroes: 1, level: 30 }, &owned)), vec!["party_slot_4"]);

        // Re-reporting a cleared bar grants nothing: unlocks are permanent, not
        // repeatable.
        owned.push("party_slot_4".to_string());
        assert!(keys(granted_by(Milestone::HeroesReached { heroes: 3, level: 99 }, &owned)).is_empty());
    }

    #[test]
    fn the_last_stand_opens_the_underfold_and_gives_no_slot() {
        for had in [&["class_explorer"][..], &["party_slot_2"], &["party_slot_2", "party_slot_3", "party_slot_4"]] {
            let mut owned: Vec<String> = had.iter().map(|k| k.to_string()).collect();
            assert_eq!(keys(granted_by(Milestone::LastStand, &owned)), vec![DELVE_UNDERFOLD], "{had:?}");
            owned.push(DELVE_UNDERFOLD.to_string());
            assert!(granted_by(Milestone::LastStand, &owned).is_empty(), "{had:?}: twice");
        }
        assert!(granted_by(Milestone::LastStand, &[crate::delves::OPEN_BEFORE.to_string()]).is_empty(), "open to them already");
    }

    #[test]
    fn an_account_with_everything_is_given_nothing() {
        let all: Vec<String> = UNLOCKS.iter().map(|u| u.key.to_string()).collect();
        for m in [
            Milestone::HeroesReached { heroes: 4, level: 99 },
            Milestone::LastStand,
            Milestone::BossBeaten { boss: "briarlord" },
            Milestone::PartyWiped { heroes: 4 },
        ] {
            assert!(granted_by(m, &all).is_empty(), "{m:?}");
        }
    }

    #[test]
    fn the_hard_earned_classes_need_their_own_night() {
        let owned = vec![
            "class_explorer".to_string(),
            "party_slot_2".to_string(),
            "party_slot_3".to_string(),
        ];
        assert_eq!(
            keys(granted_by(Milestone::SurvivedUndeadRite, &owned)),
            vec!["class_phoenix_guard"]
        );
        // The Psyker needs the fourth slot AND a three-hero wipe — a solo death buys
        // the healer, not the mind. `class_resonant` is pre-owned here so the wipes
        // below isolate the Psyker's own bar.
        let owned = [owned, vec!["class_resonant".to_string()]].concat();
        assert!(keys(granted_by(Milestone::PartyWiped { heroes: 3 }, &owned)).is_empty());
        let owned = [owned, vec!["party_slot_4".to_string()]].concat();
        assert!(keys(granted_by(Milestone::PartyWiped { heroes: 2 }, &owned)).is_empty());
        assert_eq!(keys(granted_by(Milestone::PartyWiped { heroes: 3 }, &owned)), vec!["class_psyker"]);
    }

    #[test]
    fn owning_everything_fields_everything() {
        let all: Vec<String> = UNLOCKS.iter().map(|u| u.key.to_string()).collect();
        assert_eq!(party_slots(&all), 4);
        let classes = owned_classes(&all);
        assert_eq!(classes.len(), 10, "{classes:?}");
        for c in [
            CharacterClass::Explorer,
            CharacterClass::Hunter,
            CharacterClass::Resonant,
            CharacterClass::Shifter,
            CharacterClass::PhoenixGuard,
            CharacterClass::Psyker,
            CharacterClass::Smithwright,
            CharacterClass::Keeper,
            CharacterClass::IronHull,
            CharacterClass::RiftKnight,
        ] {
            assert!(classes.contains(&c), "{c:?} not fieldable with everything owned");
            assert!(unlock_for_class(c).is_some(), "{c:?} has no unlock");
        }
        // A class nobody can earn yet has no unlock row, rather than an empty one.
        assert!(unlock_for_class(CharacterClass::Bard).is_none());
    }

    /// **A SHOP THAT STOCKS PER CLASS AND THE PARTY BUILDER MUST AGREE WHICH CLASSES
    /// EXIST.** `classes_owned` is the one answer, so the Requisition cannot offer a shelf
    /// for something you cannot field, and cannot leave one out for something you can.
    #[test]
    fn the_classes_an_account_owns_include_the_one_it_started_with() {
        // A brand-new account owns nothing it has earned and must still have a class: an
        // empty set is indistinguishable from a bug at every call site that consumes it.
        let fresh = classes_owned(&[]);
        assert!(!fresh.is_empty(), "a new account fields no class at all");
        // …and an earned class joins it rather than replacing it.
        let owned: Vec<String> = vec!["class_hunter".into()];
        let after = classes_owned(&owned);
        for k in &fresh {
            assert!(after.contains(k), "earning a class dropped the starting one");
        }
        assert!(after.len() > fresh.len(), "earning a class added nothing");
        // Every key it returns is a real class key, or a shop stocks a shelf for nobody.
        for k in after {
            assert!(
                crate::equipment::class_from_key(k).is_some(),
                "{k} is not a class the equipment rules know"
            );
        }
    }

}
