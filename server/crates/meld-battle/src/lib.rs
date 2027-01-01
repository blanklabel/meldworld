//! Server-authoritative ATB engine (CANON.md §B, docs/behaviors/combat-atb.md).
//!
//! One [`Battle`] is a pure state machine: [`Battle::tick`] advances gauges on
//! the 100 ms cadence and resolves monster/timeout actions; [`Battle::submit`]
//! resolves a player action. Both return engine [`Event`]s that `meld-server`
//! maps onto `battle.*` wire messages. No wall-clock, no RNG globals, no I/O —
//! so it is fully deterministic and unit-testable (BUILD-PLAN M2.3/M2.4).

use std::collections::{HashMap, HashSet};

use meld_balance::Balance;
use meld_proto::abilities::{
    AbilityEffectKind, AbilityTarget, Condition, MonsterAbility, ScalingBase, StealTargetKind,
};
use meld_proto::common::Combatant as WireCombatant;
use meld_proto::enums::{
    BattleActionKind, BattleOutcome, CombatantKind, DamageType, EffectKind, EncounterClass,
    ModifierFlag, PackRole, TargetProfile,
};
use meld_proto::statuses::{BLOCKED, COURSES_TOKEN, FADING, GREEDY, HEAT_TOKEN, HELD, LAMP, LIT, OTHER_HAND, PLATE_TOKEN, SERVED, WOUND_UP};
use meld_proto::Id;

mod again;
mod burial;
mod congregation;
mod magnet;
#[cfg(test)]
mod magnet_tests;
mod mire;
#[cfg(test)]
mod mire_tests;
#[cfg(test)]
mod congregation_tests;
#[cfg(test)]
mod burial_tests;
mod fade;
mod guardian;
pub mod growth;
pub mod kindled;
pub mod multiply;
mod forms;
mod room;
mod sorrow;
mod storm;
mod kept;
mod scrap;
mod choir;
mod cinders;
mod parts;
mod sprouts;
mod hours;
#[cfg(test)]
mod hours_tests;
mod table;
#[cfg(test)]
mod sprouts_tests;
#[cfg(test)]
mod table_tests;
#[cfg(test)]
mod parts_tests;
mod worm;
mod gloam;
#[cfg(test)]
mod gloam_tests;
#[cfg(test)]
mod scrap_tests;
#[cfg(test)]
mod choir_tests;
#[cfg(test)]
mod cinders_tests;
#[cfg(test)]
mod worm_tests;
mod tells;
mod stages;
#[cfg(test)]
mod stages_tests;
#[cfg(test)]
mod sorrow_tests;
mod trial;
#[cfg(test)]
mod windup_tests;

use tells::Windup;

pub use again::{Habits, Late};
use fade::Fade;

/// One active Psyker Manifestation occupying a Focus slot. `stacks` (1–2) is the
/// reinforcement level; each of the Psyker's turns the Focus fires `stacks` strong.
/// `target_id` is the enemy an offensive Manifestation is aimed at (chosen when it is
/// cast/reinforced); `None`, or a target that has died, falls back to the first living
/// enemy at tick time (and the fallback is written back so it sticks).
#[derive(Debug, Clone, PartialEq)]
pub struct Focus {
    pub kind: String,
    pub stacks: u8,
    pub target_id: Option<Id>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Learns {
    pub mult: f64,
    pub was: Option<(DamageType, f64)>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gathers {
    /// Of its own turns, between one gathering up and the next.
    pub every: u32,
    /// The share of its HP each gets back up with.
    pub at: f64,
    pub wait: u32,
    /// The Winder's (DG-95): any machine on its side, and it runs once none is left standing.
    pub machines: bool,
}

/// Shares of the lit hero's max HP (DG-95).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Signals {
    pub hit: f64,
    pub guarded: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Boils {
    pub heat: u32,
    pub skills_per_hero: f64,
    pub burst: f64,
    pub kin: f64,
}

/// The Waiter's plate (DG-97). Shares are of each hero's max HP.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Waits {
    /// Of his own turns, before he throws it over himself.
    pub patience: u32,
    pub heal: f64,
    pub spill: f64,
    pub waited: u32,
    /// Who has struck him, a bit for each fighter.
    pub struck: u64,
}

/// The Chair's (DG-97).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Holds {
    pub squeeze: f64,
    /// Of its turns the held hero has to be found in a guard.
    pub guards: u32,
    pub who: Option<usize>,
    pub stood: u32,
}

/// The Guest's dinner (DG-97).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dines {
    pub courses: u32,
    pub heals: f64,
    /// Of each hero's max HP, for every course eaten.
    pub hit: f64,
    pub leaves_at: f64,
    pub eaten: u32,
}

/// A combatant inside a battle. `atk`/`def`/`max_hp` are already world-scaled
/// (stat_mult applied at spawn — no mid-fight rescale, combat-atb.md invariant 4).
#[derive(Debug, Clone)]
pub struct Fighter {
    pub combatant_id: Id,
    pub kind: CombatantKind,
    pub player_id: Option<Id>,
    pub monster_kind: Option<String>,
    /// Which GROUP this combatant belongs to — enemies of the same type and their minions.
    /// A PACK is how the encounter got assembled (what `group_around` pulled in) and is
    /// only provenance; the group is the addressable unit: what a group-target ability
    /// hits. Derived at battle assembly rather than carried through
    /// the world, because a group is a property of the ENCOUNTER — the same creature is in
    /// a different group depending on who it ended up standing with. `None` for heroes.
    pub group_id: Option<u32>,
    /// Which pack this creature came in with (DG-57): 0 opened the fight, 1 is the next to
    /// pile in. Each stands on a side of its own.
    pub front: u8,
    /// This combatant's weapon takes a whole RANK of one group in a blow (a whip and its
    /// kin). Deliberately not paired with reach: a lash is long, not airborne, so sweeping a
    /// back rank runs into that rank's own protection.
    pub sweeps: bool,
    /// Its blows land as two halves, one from each hand (DG-133).
    pub twin: bool,
    /// This combatant's weapon reaches past a front rank (bow, sling, thrown spear), so its
    /// physical blows land on a back rank at full force. The MARTIAL answer to a rear: until
    /// now the rank was a caster's problem and a swordsman's wall.
    pub reach: bool,
    /// Its back row has no cover (DG-62): see `Battle::look_round`.
    pub surrounded: bool,
    /// A pack that gangs up has marked this one.
    pub hunted: bool,
    pub level: i32,
    pub hp: i32,
    pub max_hp: i32,
    pub atk: i32,
    /// Attack before any fight-long buff, snapshot at battle start. A Tempering Blow is a
    /// share of THIS, and it refreshes rather than adds — a buff computed off the current
    /// value and added would compound geometrically, so ten Anvil Chorus casts would be
    /// 3.1x the party's attack for the price of ten turns.
    pub base_atk: i32,
    /// How many stacks of each lasting effect the fighter is holding. Every one of
    /// them used to accumulate without limit, and Regen never decayed at all — so a
    /// healer spending turns on it bought permanent, unbounded party sustain. One
    /// rule now covers all four: a grant is refused past `max_effect_stacks`, and a
    /// stack count resets when its effect has drained away.
    pub regen_stacks: u8,
    /// Turns taken since the last plate went up or fell off.
    pub plate_turns: u8,
    pub evasion_stacks: u8,
    pub atk_stacks: u8,
    pub def: i32,
    pub speed_stat: i32,
    /// The four attributes (Str/Mnd/Dex/Wll). Populated for player heroes from the
    /// class × level growth curve (see `meld-run`); zero for monsters. Derived
    /// stats (`atk`/`max_hp`/`speed_stat`/`spell_power`/`dodge`) already fold these
    /// in — the raw values are carried only to surface them to the client.
    pub str_: i32,
    pub mnd: i32,
    pub dex: i32,
    pub wll: i32,
    /// Mnd-derived power for manifestations/spells (Psyker Foci deal
    /// `spell_power × mult`, not `atk × mult`). Defaults to `atk`.
    pub spell_power: i32,
    /// Dex-derived chance (0.0–1.0) to completely avoid an incoming *physical*
    /// attack (Attack / Power Strike / creature attacks). Psychic manifestations
    /// are unavoidable. Zero unless Dex is above the dodge floor.
    pub dodge: f64,
    /// AD-1 "of the Pyre" (Phoenix Guard only): extra multiplier ON TOP of the order's
    /// standing bonus against the risen. On the ATTACKER, because it is the wearer's own
    /// zeal rather than a property of what it is hitting.
    pub undead_bane: f64,
    /// Set when a gauge knock lands on a creature that has a signature to answer with, and
    /// consumed on its next turn to force that signature instead of a rolled action.
    ///
    /// This is the REBUKE: denying a boss its turn works, and the boss comes back angry. It
    /// is not a reaction — this engine deliberately has none (the Psyker doc's Dampen/Static/
    /// Vent are left unbuilt rather than reinvented as something wearing the name) — it is a
    /// flag read when the creature takes its OWN turn, which is a thing the engine already
    /// does. So gauge denial stops being free: you buy a turn and pay for it with the worst
    /// attack in the boss's book.
    pub rebuke_pending: bool,
    /// STAGGERED: knocked down and not yet back up. Set by a gauge knock, cleared the moment
    /// this fighter next acts.
    ///
    /// The vulnerable window, and the reward for spending a turn on denial — a staggered
    /// fighter takes `staggered_damage_mult` more from everything. Without it a knock buys
    /// only tempo, which is thin for an ability that could have been damage.
    pub staggered: bool,
    /// The health shares under which a creature is Injured and then in Extremis (DG-37), set
    /// by the battle for every creature; a hero has none.
    pub condition_at: Option<(f64, f64)>,
    /// How many more of its own turns this fighter must take before its gauge can be knocked
    /// again. Set when a knock lands, decremented each time it acts.
    ///
    /// It comes up as the fighter DOES — the guard has to survive the recovery turn, or the
    /// party simply re-knocks the instant it stands and every single boss turn becomes a
    /// rebuke. Counted in TURNS rather than ticks because creature `speed_stat` is a fixed
    /// 40-125 while a hero's climbs with Dex: a timer can lapse before a slow creature's
    /// gauge has refilled, and then the lock resumes. Counted in turns, "it always gets
    /// turns" is unconditional.
    pub gauge_guard_turns: u8,
    /// How many of its own turns this fighter's gauge still drags for, from a Snare.
    ///
    /// A turn count rather than a `timed_status` deadline for the reason `gauge_guard_turns`
    /// above is one: creature `speed_stat` is a fixed 40-125 while a hero's climbs with Dex,
    /// so the same tick deadline is several turns for one fighter and half a turn for
    /// another, and "slowed for five turns" is the only phrasing that means one thing to the
    /// player reading it.
    pub snared_turns: u8,
    /// The tick this fighter stops being held at the START of the turn track.
    ///
    /// A recoil that bottoms the gauge out has nothing left to take, so the overflow is paid
    /// in TIME: the gauge does not move at all until this lapses, which costs exactly the
    /// charge it would have made. It cannot chain into the unbounded lock `flinch_guard_until`
    /// exists to prevent, because a second recoil finds an empty gauge and takes nothing.
    pub stagger_hold_until: u64,
    pub gauge: f64,
    pub statuses: Vec<String>,
    /// Content key of the fighter's class (`explorer`/`psyker`/`resonant`/…), surfaced
    /// to the client so it shows the right per-hero command menu. Empty for monsters.
    pub class_key: String,
    /// Barrier (temp HP): absorbs damage before HP, and decays each of this
    /// fighter's turns. Granted by wards (Psyker Kinetic Aegis, Resonant Ward).
    pub barrier: i32,
    /// Regen: HP restored every `[battle] regen_every_ms`, whoever's turn it is (Resonant
    /// innate, or granted by Regen Boon).
    pub regen: i32,
    /// Regen this fighter was born with. [`Self::regen`] fades down to it and no further.
    pub innate_regen: i32,
    /// The tick [`Self::regen`] next sheds on; 0 when there is nothing to shed.
    regen_fades_at: u64,
    /// A Mending Draught still working: the HP left in it, and the drips it has left to come in.
    mending: (i32, i32),
    /// Evasion: a temporary dodge bonus added to `dodge` against physical attacks,
    /// decaying a fixed amount at the start of each of this fighter's turns. Granted
    /// by the Shifter's Flicker blink.
    pub evasion: f64,
    /// Abilities this fighter has already spent its ONE per-battle use of (`Now`).
    /// Per-fighter rather than per-party: two Globemasters get one call each.
    pub once_spent: Vec<String>,
    /// Adrenaline: the Hunter's resource. Basic attacks bank it (up to `adrenaline_max`)
    /// and skills spend it. Zero/`adrenaline_max == 0` for every non-Hunter.
    pub adrenaline: i32,
    pub adrenaline_max: i32,
    /// Battle faction — `"player"` for heroes, else the creature's faction. Drives
    /// AI targeting: a fighter attacks the nearest fighter hostile to its faction
    /// (see `meld_proto::factions::battle_hostile`).
    pub faction: String,
    /// Whether this (creature) fighter flees a losing battle.
    pub flees: bool,
    /// PG-2 palette band (0-3) for a named boss, from the level it is met at: the
    /// same boss further out is the same boss in a worse mood. Rides the wire as a
    /// `boss_band:<n>` status token (the additive convention) so the client can tint
    /// it without a proto change.
    pub boss_band: u8,
    /// CR-6 pack role. A leader is shielded by its living minions and lends them
    /// its presence; killing it routs them. `None` for anything not in a pack.
    pub pack_role: PackRole,
    /// This creature's STANDING in the encounter — elite, gatekeeper, or the rank and
    /// file. Distinct from [`Battle::encounter_class`], which classes the whole fight and
    /// so cannot say WHICH creature is the champion; and distinct from `pack_role`, which
    /// reads the other half of the same spawn field (a leader has no standing, an elite
    /// has no pack). Rides the wire as `enc:<class>`.
    pub encounter_class: EncounterClass,
    /// The tick this fighter comes back out of the interstitial void, or 0 (the Rift
    /// Knight's Dimensional Dive / Phase Delay).
    ///
    /// PHASING IS NOT DEATH AND NOT FLEEING, and it must not be modelled as either. Flee
    /// clears `alive`, which would make a diving hero count toward a party wipe and end the
    /// fight; the flag is separate so the knight is still a live combatant that simply
    /// cannot be reached. Enforced in `choose_target` — server-side, like the blindness
    /// cull, because the client is not the thing deciding who a creature swings at.
    pub phased_until: u64,
    /// Whether it is phased now, for the wire.
    phased: bool,
    /// Player gone: stays in on the timeout, but nothing may be asked of it.
    pub away: bool,
    /// `CR-11`: this leader has already CALLED, so it cannot call again.
    ///
    /// Once a fight, and it costs the leader its whole turn — a reinforcement that were
    /// free would just be the pack's HP written twice. The engine cannot see the overworld,
    /// so all it does is spend the turn and raise [`Event::Howled`]; who actually answers
    /// is the server's business, the same division `Event::Stolen` already uses.
    pub called: bool,
    /// Back-row formation: takes reduced damage and is targeted less often (see
    /// `Battle::apply_damage` / `resolve_monster_turn`). Set for caster heroes in
    /// `meld-run`; false for front-row heroes and creatures.
    pub back_row: bool,
    /// Max simultaneous Foci (0 = not a Psyker; Psykers channel instead of the
    /// normal attack/skill kit — see [`Battle::resolve_psyker`]).
    pub focus_max: usize,
    /// Casts this Psyker may make WITHOUT spending the turn. Mind's Eye seeds the pool at
    /// battle start (the doc's "activate up to two Manifestations without expending your
    /// Action" at initiative); Dual Manifestation tops it back up each Psyker turn. Both
    /// are the same primitive — a cast that does not cost the turn — so there is one
    /// counter to reason about rather than two overlapping rules.
    pub free_casts: u32,
    /// Active Manifestations occupying Focus slots (Psyker only).
    pub foci: Vec<Focus>,
    /// True while a `defend` stance is active (until this fighter next acts).
    pub defending: bool,
    /// How long this fighter cannot be FLINCHED again (a tick deadline). A flinch is small
    /// and frequent, so without its own guard four heroes branded into one creature's
    /// weakness would chain-flinch it out of the fight — the unbounded gauge lock this
    /// engine has already been bitten by once, reached from the other direction.
    pub flinch_guard_until: u64,
    /// Consecutive damaging resolutions by this fighter that found a weakness or landed a
    /// crit. At `surge_streak` it blazes ahead and this resets.
    pub streak: u32,
    /// **JUST BLAZED AHEAD**, until it spends the turn it earned. It rides the wire so the
    /// turn-order bar can move this fighter onto its FAST rail — the same shape as `braced`,
    /// and for the same reason: a surge is over the instant it lands, so a client left to
    /// infer it from a gauge jump would be guessing at something the server already knows.
    pub surged: bool,
    /// A guard that still has its answer in hand: armed by defending, spent by the first
    /// blow it counters. ONE per guard, so a counter cannot scale with how many things are
    /// hitting you.
    pub counter_ready: bool,
    /// **BRACED**: this fighter guarded, so its gauge fills at `defend_haste_mult` until its
    /// own next turn. The same window `defending` covers and deliberately a separate flag:
    /// `defending` is cleared the moment the fighter SWINGS (eleven call sites do it), and
    /// the tempo half must outlive that — it is bought by the turn you spent, not by the
    /// stance you are still holding. Cleared in `reset_gauge`, which is the one place every
    /// turn this engine resolves passes through.
    pub braced: bool,
    /// The (level-unfiltered) monster ability pool — content from
    /// `meld_world::abilities`. Empty for players and unknown creature kinds
    /// (they fight with basic attacks only).
    ///
    /// **Authored content, never rewritten per encounter.** A raid tier biases how this pool
    /// is ROLLED (see `raid_parties`) rather than editing it, because the weights in here are
    /// read for a second purpose — `signature_ability` picks the rarest one as the rebuke — so
    /// a scaled-in-place weight silently changes which ability is "rare".
    pub abilities: Vec<MonsterAbility>,
    /// How many PARTIES this creature is sized for (`meld_proto::warbands`); 1 for everything
    /// ordinary, and the only input the raid bias takes.
    ///
    /// A raid boss's HP rides this count and its ATTACK deliberately does not — a swing lands
    /// on ONE hero, so scaling it would delete whoever arrives before the merge fills. That
    /// argument is about single targets, and followed through it is the argument FOR biasing
    /// the WIDE half: **a single-target blow is divided by the crowd in front of it and an
    /// all-enemy one is divided by nothing.** So without this a raid boss got *easier* per
    /// hero the more help you brought — at sixteen heroes a single-target filler is a
    /// sixteenth of the pressure it is at four, while a Cinder Wave is unchanged.
    ///
    /// It buys CADENCE, never magnitude: party-wide rows are rolled oftener and come back
    /// sooner, and every number a hero takes is the one an ordinary gatekeeper deals. Nothing
    /// here can turn a hit into a one-shot, which is exactly why it is safe where scaling
    /// attack is not.
    pub raid_parties: u8,
    /// Cannot be killed or fled: a fight meant to be lost (`ObjectKind::Boss::unbeatable`).
    pub unbeatable: bool,
    /// Which of the 10 named bosses (FS-4) this fighter is, if any — empty for
    /// players and plain creatures. Rides the wire as a `boss:<key>` status
    /// (see `build_wire_statuses`) so the client can render the actual boss
    /// sprite/animation instead of the generic creature billboard.
    pub boss_kind: String,
    /// The body on the map this creature is; empty for anything else.
    pub seen_as: String,
    /// Elemental profile: `DamageType → multiplier` (spec §1). `>1` weak,
    /// `<1` resist, `0` immune, `<0` absorb; missing types default to 1.0.
    /// Monsters get theirs from content; heroes aggregate theirs from gear.
    /// Elemental/psychic resistance — `def`'s counterpart, grown from Mnd. Subtracted from
    /// non-physical ABILITY damage the way `def` is subtracted from a physical blow.
    ///
    /// Before this existed, non-physical ability damage was reduced by nothing at all: `def`
    /// is only ever consulted for a basic attack, so a boss that fights with spells and
    /// breath ignored every point of armour a party had earned.
    pub ward: i32,
    /// "of the Furnace": how much MORE this fighter's damage of a type is worth. The
    /// offensive twin of `damage_modifiers`, which is what a target does about it.
    pub element_power: HashMap<DamageType, f64>,
    pub damage_modifiers: HashMap<DamageType, f64>,
    pub hurt_by: Option<DamageType>,
    /// The Learner's (DG-89): what it takes from the kind that hurt it last, and what it took
    /// from that kind before it learned.
    pub learns: Option<Learns>,
    /// The Shepherd's (DG-89): it puts its fallen little ones back on their feet.
    pub gathers: Option<Gathers>,
    /// The Echo's (DG-100): a share of max HP to a hero whose second blow running lands on it.
    pub repays: Option<f64>,
    /// Whose shape it has taken: a hero's class.
    pub wears: String,
    /// The Late One's: its blows land some time after it swings.
    pub late: Option<Late>,
    /// The Undone's: the first time it is under this share of its HP, it goes back to how it began.
    pub undoes: Option<f64>,
    pub signals: Option<Signals>,
    pub boils: Option<Boils>,
    pub regrows: Option<growth::Regrows>,
    pub sows: Option<growth::Sows>,
    pub splits: Option<multiply::Splits>,
    pub buds: Option<multiply::Buds>,
    hatches: Option<growth::Hatches>,
    brood_of: Option<usize>,
    /// The Taken's: its wind-up leaves spores in whoever it lands on.
    pub spreads: bool,
    /// Turns it has yet to lose to spores.
    spored: u32,
    pub waits: Option<Waits>,
    /// What an elite's type does in the fight.
    pub kindled: Option<kindled::Kindled>,
    pub holds: Option<Holds>,
    pub dines: Option<Dines>,
    /// A rabbit's (DG-200): under this share of its HP it leaves, and nothing kills it first.
    pub bolts_at: Option<f64>,
    /// The [`DamageType`] this fighter's basic attack carries. Creature kinds
    /// and hero classes each have a typed basic swing; defaults untyped.
    pub basic_attack_type: DamageType,
    /// How this creature picks who to hit (CR-9). Set at assembly from the creature's
    /// kind, its encounter class and its level; heroes keep the default and never use it.
    pub target_profile: TargetProfile,
    /// The shape it has piled itself into, for one that can (`forms`).
    pub form: Option<meld_proto::abilities::Form>,
    /// Floor on how far a gauge SLOW may drag this fighter's fill rate (0 = no floor).
    /// A set piece is not a big creature: unclamped, one Gravity Vortex plus an Anchor left
    /// each end-fight boss acting 0.3 times in a whole fight, so the encounter's entire
    /// danger never happened.
    pub slow_floor: f64,
    /// Per-ability (pool index) tick at which it may be used again.
    ability_ready_at: HashMap<usize, u64>,
    /// How often it has wound each one up.
    wound_up: HashMap<usize, u32>,
    /// An in-flight telegraphed ability: (pool index, executes_at tick). While
    /// set the monster is channeling — its gauge is frozen and it takes no
    /// other turns until the cast lands.
    channel: Option<Windup>,
    /// Held back near its turn already since it last acted.
    cut_off: bool,
    /// Timed statuses (`(name, expires_at_tick)`) applied by monster abilities.
    /// `poison`/`burn` tick damage at the victim's turn start; anything else
    /// slows the victim's ATB fill while active.
    timed_statuses: Vec<(String, u64)>,
    /// True once the gauge is full and we are waiting on this player's input.
    awaiting: bool,
    /// Engine tick at which the turn became ready (for the 15 s timeout).
    ready_tick: u64,
    alive: bool,
    fade: Option<Fade>,
    /// No blow takes a boss below this before its last stage.
    holds_at: i32,
    /// How many times this fighter has been put DOWN in this battle. It is counted
    /// where death actually happens — [`Battle::fall`] —
    /// rather than inferred at battle end from `hp == 0`, because the gear tax
    /// (GR-2, CANON D6) is charged per FALL: end-state cannot tell a hero who was
    /// revived and killed again from one who fell once, nor a hero who fell in an
    /// earlier fight and is still down from one who fell in this one. A successful
    /// FLEE also clears `alive` without anybody dying, which is the other thing an
    /// end-state read gets wrong.
    falls: u32,
    /// Points of HP this fighter has actually LOST in this battle, accumulated at the
    /// one damage point.
    ///
    /// ⚠️ **FLAWLESS IS "TOOK NO DAMAGE", AND AN END-STATE READ CANNOT SEE THAT.** The
    /// bonus (`xp_bonus_flawless`, "not a single point of party HP lost") was decided by
    /// comparing the party's HP at the bell against its HP at the end — a NET figure, so
    /// every point healed back hid a point taken. A potion, a mender's row, a Regen boon
    /// or the Resonant's innate `mender_regen` all made a fight that drew blood pay out
    /// as untouched. Counted here, healing cannot erase it.
    ///
    /// Barrier absorption deliberately does NOT count: it is temp HP, no point of HP is
    /// lost, and a party that soaked a blow on a shield did keep the promise the bonus
    /// names. This is the same lesson as `falls` directly above — count it where it
    /// happens, never infer it from where the fight stopped.
    damage_taken: i32,
    /// For lines that say it. Never on the wire.
    spoken_name: String,
    /// Cached `build_wire_statuses()` output + a signature of the fields it reads,
    /// so the periodic gauge_update (every 100 ms) reuses the list and rebuilds it
    /// only when a status actually changes — instead of reallocating ~10 strings
    /// per fighter per tick. Refreshed at the end of [`Battle::tick`].
    statuses_cache: Vec<String>,
    statuses_sig: u64,
    statuses_cached: bool,
}

impl Fighter {
    /// The name to SAY about this fighter. A hero carries its own on `statuses` as
    /// `name:<name>` (heroes are named per account); anything else falls back to its class
    /// or combatant id, so a shout is never blank.
    pub fn display_name(&self) -> String {
        if !self.spoken_name.is_empty() {
            return self.spoken_name.clone();
        }
        self.statuses
            .iter()
            .find_map(|s| s.strip_prefix("name:"))
            .map(|s| s.to_string())
            .unwrap_or_else(|| {
                if self.class_key.is_empty() {
                    self.combatant_id.clone()
                } else {
                    self.class_key.clone()
                }
            })
    }

    /// Build a fresh fighter (gauge 0, alive iff `hp > 0`). Stats are already
    /// world-scaled by the caller (no mid-fight rescale).
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        combatant_id: Id,
        kind: CombatantKind,
        player_id: Option<Id>,
        monster_kind: Option<String>,
        level: i32,
        hp: i32,
        atk: i32,
        def: i32,
        speed_stat: i32,
    ) -> Self {
        Fighter {
            combatant_id,
            kind,
            player_id,
            monster_kind,
            level,
            hp,
            max_hp: hp,
            atk,
            base_atk: atk,
            regen_stacks: 0,
            plate_turns: 0,
            evasion_stacks: 0,
            atk_stacks: 0,
            def,
            speed_stat,
            str_: 0,
            mnd: 0,
            dex: 0,
            wll: 0,
            spell_power: atk,
            dodge: 0.0,
            undead_bane: 0.0,
            staggered: false,
            condition_at: None,
            gauge_guard_turns: 0,
            snared_turns: 0,
            stagger_hold_until: 0,
            rebuke_pending: false,
            gauge: 0.0,
            statuses: Vec::new(),
            class_key: String::new(),
            barrier: 0,
            regen: 0,
            innate_regen: 0,
            regen_fades_at: 0,
            mending: (0, 0),
            evasion: 0.0,
            adrenaline: 0,
            adrenaline_max: 0,
            once_spent: Vec::new(),
            faction: if kind == CombatantKind::Player {
                meld_proto::factions::PLAYER.to_string()
            } else {
                String::new()
            },
            flees: false,
            boss_band: 0,
            pack_role: PackRole::None,
            encounter_class: EncounterClass::Standard,
            phased_until: 0,
            phased: false,
            away: false,
            called: false,
            group_id: None,
            front: 0,
            reach: false,
            sweeps: false,
            twin: false,
            surrounded: false,
            hunted: false,
            back_row: false,
            focus_max: 0,
            free_casts: 0,
            foci: Vec::new(),
            defending: false,
            flinch_guard_until: 0,
            streak: 0,
            surged: false,
            counter_ready: false,
            braced: false,
            abilities: Vec::new(),
            raid_parties: 1,
            unbeatable: false,
            boss_kind: String::new(),
            seen_as: String::new(),
            ward: 0,
            element_power: HashMap::new(),
            damage_modifiers: HashMap::new(),
            hurt_by: None,
            learns: None,
            gathers: None,
            repays: None,
            wears: String::new(),
            late: None,
            undoes: None,
            signals: None,
            boils: None,
            regrows: None,
            splits: None,
            buds: None,
            sows: None,
            hatches: None,
            brood_of: None,
            spreads: false,
            spored: 0,
            waits: None,
            kindled: None,
            holds: None,
            dines: None,
            bolts_at: None,
            basic_attack_type: DamageType::None,
            target_profile: TargetProfile::Weakest,
            form: None,
            slow_floor: 0.0,
            ability_ready_at: HashMap::new(),
            wound_up: HashMap::new(),
            channel: None,
            cut_off: false,
            timed_statuses: Vec::new(),
            awaiting: false,
            ready_tick: 0,
            alive: hp > 0,
            fade: None,
            holds_at: 0,
            falls: 0,
            damage_taken: 0,
            spoken_name: String::new(),
            statuses_cache: Vec::new(),
            statuses_sig: 0,
            statuses_cached: false,
        }
    }

    /// Wire status list — the channel the client reads per-combatant extras from:
    /// `class:<key>` (drives the per-hero command menu), `faction:<f>` (creature
    /// side), `boss:<key>` (FS-4 named-boss sprite/animation), `barrier:<n>`,
    /// `regen:<n>`, and (Psyker) `focus_slots:<n>` + `focus:<kind>:<stacks>` per
    /// Manifestation.
    /// How hurt this creature is, read off its own health (DG-37).
    pub fn condition(&self) -> Option<Condition> {
        let (injured, extremis) = self.condition_at?;
        if !self.alive || self.max_hp <= 0 {
            return None;
        }
        if self.fade.is_some() {
            return Some(Condition::Extremis);
        }
        let share = self.hp as f64 / self.max_hp as f64;
        if share <= extremis {
            Some(Condition::Extremis)
        } else if share <= injured {
            Some(Condition::Injured)
        } else {
            None
        }
    }

    fn build_wire_statuses(&self) -> Vec<String> {
        let mut v = Vec::new();
        if let Some((ms, below)) = self.fading() {
            v.push(format!("{FADING}:{ms}:{below}"));
        }
        if !self.class_key.is_empty() {
            v.push(format!("class:{}", self.class_key));
        }
        if !self.boss_kind.is_empty() {
            v.push(format!("boss:{}", self.boss_kind));
        }
        if self.unbeatable {
            v.push(meld_proto::statuses::UNBEATABLE.to_string());
        }
        if let Some((ty, _)) = self.learns.and_then(|l| l.was) {
            v.push(format!("{}{}", meld_proto::statuses::LEARNED_TOKEN, ty.to_wire()));
        }
        if !self.wears.is_empty() {
            v.push(format!("{}{}", meld_proto::statuses::WEARS_TOKEN, self.wears));
        }
        if !self.seen_as.is_empty() {
            v.push(format!("{}{}", meld_proto::statuses::SEEN_TOKEN, self.seen_as));
        }
        if self.kind != CombatantKind::Player && !self.faction.is_empty() {
            v.push(format!("faction:{}", self.faction));
        }
        // A pack's leader carries 1.7x HP and its minions 0.45x (`[encounters]`), so two
        // members of the SAME species can sit 3.8x apart. The role has driven combat
        // (pack rout) since packs landed but never reached the client, so they drew at
        // identical size and the spread read as a bug rather than "one big spider with
        // four little ones".
        match self.pack_role {
            PackRole::Leader => v.push("pack:leader".to_string()),
            PackRole::Minion => v.push("pack:minion".to_string()),
            PackRole::None => {}
        }
        // ⚠️ STANDING NEVER REACHED A FIGHT. `Battle::encounter_class` classes the whole
        // encounter, so nothing on the wire said WHICH creature was the champion — the
        // client could tell a pack leader from its runts and a named boss from wildlife,
        // and had no way at all to know it was looking at an elite. Anything that wants to
        // treat a champion differently in battle (its own light, for one) needs this.
        match self.encounter_class {
            EncounterClass::Elite => v.push("enc:elite".to_string()),
            EncounterClass::Gatekeeper => v.push("enc:gatekeeper".to_string()),
            EncounterClass::Standard => {}
        }
        if self.barrier > 0 {
            v.push(format!("barrier:{}", self.barrier));
        }
        let drip = self.regen + self.mending_drip();
        if drip > 0 {
            v.push(format!("regen:{drip}"));
        }
        if self.evasion > 0.0 {
            // Surfaced as a whole-percent dodge bonus for the client's status line.
            v.push(format!("evasion:{}", (self.evasion * 100.0).round() as i32));
        }
        if self.atk_stacks > 0 {
            v.push("tempered".to_string());
        }
        if self.adrenaline_max > 0 {
            v.push(format!("adrenaline:{}", self.adrenaline));
            v.push(format!("adrenaline_max:{}", self.adrenaline_max));
        }
        if self.back_row {
            v.push("row:back".to_string());
        }
        if self.braced {
            v.push(BRACED_STATUS.to_string());
        }
        // DOWN MEANS OPEN, and the screen has to say so: a staggered fighter takes
        // `staggered_damage_mult` more from everything, which was a rule the player could
        // only infer from damage numbers.
        if self.staggered {
            v.push("staggered".to_string());
        }
        if self.channel.is_some_and(|w| w.met) {
            v.push(meld_proto::abilities::TELL_MET_TOKEN.to_string());
        }
        if self.phased {
            v.push(meld_proto::statuses::PHASED.to_string());
        }
        if let Some(f) = self.form {
            v.push(format!("{}{}", meld_proto::abilities::FORM_TOKEN, f.token()));
        }
        if let Some(w) = self.channel {
            v.push(format!("{WINDING_STATUS}:{}", w.broken_pct()));
            v.extend(w.told().map(|t| t.token()));
            v.extend(w.grows.map(|g| g.token()));
        }
        if self.cut_off {
            v.push(CUT_OFF_STATUS.to_string());
        }
        if let Some(c) = self.condition() {
            v.push(c.token().to_string());
        }
        // A Snare drags the gauge for a counted number of turns rather than to a deadline, so
        // it cannot ride out on `timed_statuses` with the rest of the slows. It still has to
        // SAY so: the snail and the blue-sage tint are how a player tells a dragging gauge
        // from a naturally slow one, and both are keyed off this token.
        if self.snared_turns > 0 {
            v.push(SNARE_STATUS.to_string());
        }
        // How close this fighter is to blazing ahead. A streak the player cannot watch fill
        // is a streak they never learn exists, which is the whole reason the pack's
        // gang-up mark is shouted.
        if self.streak > 0 {
            v.push(format!("streak:{}", self.streak));
        }
        if self.surged {
            v.push("surged".to_string());
        }
        if let Some(g) = self.group_id {
            v.push(format!("group:{g}"));
        }
        if self.front > 0 {
            v.push(format!("front:{}", self.front));
        }
        if self.hunted {
            v.push(meld_proto::statuses::HUNTED.to_string());
        }
        if self.surrounded {
            v.push(meld_proto::statuses::SURROUNDED.to_string());
        }
        if self.reach {
            v.push("reach".to_string());
        }
        if self.sweeps {
            v.push("sweep".to_string());
        }
        // Once-per-battle abilities that are already gone. Without this the row stays
        // enabled and the only feedback is a refusal — the same "the rule exists but the
        // screen never says so" shape as a status nothing draws.
        for k in &self.once_spent {
            v.push(format!("spent:{k}"));
        }
        if self.boss_band > 0 {
            v.push(format!("boss_band:{}", self.boss_band));
        }
        if self.focus_max > 0 {
            v.push(format!("focus_slots:{}", self.focus_max));
            for f in &self.foci {
                v.push(format!("focus:{}:{}", f.kind, f.stacks));
            }
        }
        // Attributes for the hero inspect (only heroes carry them; monsters keep 0).
        if self.str_ != 0 || self.mnd != 0 || self.dex != 0 || self.wll != 0 {
            v.push(format!("str:{}", self.str_));
            v.push(format!("mnd:{}", self.mnd));
            v.push(format!("dex:{}", self.dex));
            v.push(format!("wll:{}", self.wll));
        }
        // Active timed statuses from monster abilities (poison/web/chill/…).
        for (name, _) in &self.timed_statuses {
            v.push(name.clone());
        }
        v.extend(self.statuses.iter().cloned());
        v
    }

    /// What their Mending Draught gives at the next drip.
    fn mending_drip(&self) -> i32 {
        let (hp, drips) = self.mending;
        if drips > 0 { (hp + drips - 1) / drips } else { 0 }
    }

    /// Cheap, allocation-free signature of the fields `build_wire_statuses` reads
    /// that can change mid-battle (class/faction/attributes are fixed after setup,
    /// so they need not be hashed).
    fn statuses_signature(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.barrier.hash(&mut h);
        (self.regen + self.mending_drip()).hash(&mut h);
        self.atk_stacks.hash(&mut h);
        ((self.evasion * 100.0).round() as i64).hash(&mut h);
        self.adrenaline.hash(&mut h);
        self.braced.hash(&mut h);
        self.staggered.hash(&mut h);
        self.phased.hash(&mut h);
        self.channel.map(|w| (w.told().map(|t| t.token()), w.met)).hash(&mut h);
        self.cut_off.hash(&mut h);
        self.surrounded.hash(&mut h);
        self.hunted.hash(&mut h);
        self.condition().hash(&mut h);
        self.fading().hash(&mut h);
        self.snared_turns.hash(&mut h);
        self.streak.hash(&mut h);
        self.surged.hash(&mut h);
        self.once_spent.hash(&mut h);
        self.focus_max.hash(&mut h);
        for f in &self.foci {
            f.kind.hash(&mut h);
            f.stacks.hash(&mut h);
        }
        for (name, until) in &self.timed_statuses {
            name.hash(&mut h);
            until.hash(&mut h);
        }
        self.statuses.hash(&mut h);
        h.finish()
    }

    /// Rebuild the wire-status cache only when a relevant field changed since the
    /// last refresh. Called each tick; the common case is a no-op signature check.
    fn refresh_wire_statuses(&mut self) {
        let sig = self.statuses_signature();
        if !self.statuses_cached || sig != self.statuses_sig {
            self.statuses_cache = self.build_wire_statuses();
            self.statuses_sig = sig;
            self.statuses_cached = true;
        }
    }

    /// The HP the screen is told. A creature that left has none: it is no longer there.
    fn hp_shown(&self) -> i32 {
        if self.alive || self.kind == CombatantKind::Player {
            self.hp
        } else {
            self.hp.min(0)
        }
    }

    fn to_wire(&self) -> WireCombatant {
        WireCombatant {
            combatant_id: self.combatant_id.clone(),
            kind: self.kind,
            player_id: self.player_id.clone(),
            monster_kind: self.monster_kind.clone(),
            level: self.level,
            hp: self.hp_shown(),
            max_hp: self.max_hp,
            gauge: self.gauge,
            statuses: self.build_wire_statuses(),
        }
    }
}

/// Whether a timed ability status is a damage-over-time (poison/burn) rather
/// than an ATB-slowing bind (web/chill/bind).
fn is_dot_status(name: &str) -> bool {
    meld_proto::statuses::WEARS_DOWN.contains(&name)
}

/// Which timed statuses actually SLOW the gauge. Named explicitly, because the gauge used
/// to slow on "any timed status that is not a DoT" — so every new token became a secret
/// slow, and the Explorer's own `marked`/`distracted` silently throttled whatever carried
/// them. A status list is a thing to add to on purpose, not to fall into.
fn is_slowing_status(name: &str) -> bool {
    matches!(name, "web" | "chill" | "bind" | VORTEX_STATUS | GRAVITY_STATUS | ANCHOR_STATUS)
}

/// Gravity Well's second aspect: what is being crushed is also dragged. An ordinary slow.
pub const GRAVITY_STATUS: &str = "gravity";

/// Its third: what is already slowed is PINNED. A deeper multiplier than any other slow —
/// still a rate and never a cap, for the same reason the Vortex is not one: a creature's
/// `speed_stat` never scales, so anything that stops the gauge advancing stops the
/// creature acting for the rest of the fight.
pub const ANCHOR_STATUS: &str = "anchored";

/// Dominate Mind's Blackout: sensory input suppressed, so the target's own blows go wide.
///
/// It first read as "it cannot dodge", which was **dead code**: `Fighter::dodge` is only
/// ever assigned in `party_fighters` (heroes), and no creature ability grants Evasion, so a
/// creature's dodge is always 0 and taking it away took nothing. Accuracy in this engine
/// lives on the DEFENDER (`roll_dodge` reads the ATTACKER's `distracted`), so "it cannot
/// see" has to land the same way a dazzle does.
pub const BLIND_STATUS: &str = "blinded";

/// Gravity Vortex's mark. It SLOWS the gauge's fill rate rather than capping the gauge,
/// and the difference is the whole ability: creature `speed_stat` is a fixed constant
/// (40–125) that never scales, while a hero's climbs with Dex, so by level 255 a Psyker
/// takes several turns per creature turn. A cap at half would therefore mean the creature
/// is knocked back below the line every time it approaches it — it would never act again,
/// which is a soft-lock rather than a capstone. A rate multiplier cannot do that: the
/// creature always advances, just at half pace.
pub const VORTEX_STATUS: &str = "vortex";

/// The lasting effects that STACK, and therefore answer to `max_effect_stacks`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stack {
    Regen,
    Evasion,
    Atk,
}

/// The timed status a hastened fighter carries: its gauge fills faster while it holds.
pub const HASTE_STATUS: &str = "hasted";

/// What a fighter that GUARDED carries until its own next turn: its gauge fills at
/// `[battle] defend_haste_mult`.
///
/// It rides the wire so the party HUD and the turn-order bar can say so — a mechanic the
/// screen never mentions is a mechanic nobody presses, which is the exact reason Defend
/// needed something to buy in the first place.
pub const BRACED_STATUS: &str = "braced";

/// **RECOIL** — this fighter was knocked backwards down the turn order by a critical hit.
/// Cosmetic and brief: the gauge loss already happened, and this is what tells the client to
/// draw the blow that caused it.
pub const RECOIL_STATUS: &str = "recoil";

/// **PINNED** — a blow found what this fighter is weak to and its gauge is frozen while this
/// holds. Unlike a recoil it takes nothing away; it stops progress rather than undoing it,
/// which is why the client draws it as something holding the body still rather than as a hit.
pub const PINNED_STATUS: &str = "pinned";

/// `winding:<pct>`: a wind-up in the air, and how much of it is broken. Gone the tick it lands
/// or is stopped.
pub const WINDING_STATUS: &str = "winding";
/// Effect status: this blow stopped a wind-up.
pub const INTERRUPTED_STATUS: &str = "interrupted";
/// Already held back near its turn, so it cannot be again until it acts.
pub const CUT_OFF_STATUS: &str = "cut_off";

/// **STEADIED** — a blow found what this fighter resists, and its gauge fills faster for a
/// moment. The other half of [`PINNED_STATUS`], for either side.
pub const STEADIED_STATUS: &str = "steadied";

/// **SNARED** — this fighter's gauge fills slowly for a counted number of its OWN turns.
///
/// It is the one slow in the engine that is not a `timed_status`, because it is the one
/// measured in turns; see `Fighter::snared_turns` for why that distinction is load-bearing.
/// `is_slowing_status` deliberately does NOT list it — that function answers for timed
/// statuses, and a token that never appears in `timed_statuses` would be dead weight there.
pub const SNARE_STATUS: &str = "snared";

/// A fighter that has just had its gauge knocked down cannot have it knocked down again
/// while this holds.
///
/// Gauge denial was implemented by hand at **fourteen** call sites and composed into an
/// unbounded lock: measured, a party's Ransack (116 casts) and Holy Censure (34) held a
/// 66,792 HP gatekeeper at 29% gauge for **464 hero-turns** — it never acted once, took the
/// party to zero damage, and turned a boss into a safe, endless grind. The repo already knew
/// the shape: `hallowed_ground` is gated once-a-fight with the comment that a deep Phoenix
/// Guard casting it on repeat "means nothing on the other side ever acts again". Against ONE
/// enemy, Censure is that ability four rungs earlier and unrestricted.
///
/// A BOON rather than an affliction, so it EXPIRES — a permanent guard is simply the same
/// bug pointed the other way, and `statuses` treats an unknown condition as a boon for
/// exactly this reason.
pub const GAUGE_GUARD_STATUS: &str = "gauge_guard";

/// What a hero swings with when its WEAPON does not say.
///
/// A class does not have a damage type — its weapon does
/// (`ItemFamily::damage_type`), because that is the only way `ArmorWeight` becomes a
/// loadout decision rather than a table: plate turns an edge and fears a hammer, so the
/// sling is the answer to plate and the bow to mail. A class-level type made every Hunter
/// arrow cut like a sword and the two ranged families mechanically identical.
///
/// This is the fallback for a hand that has no physical answer of its own — a caster's
/// focus, a shield, or nothing at all — and it is BLUNT rather than `None` on purpose.
/// `DamageType::None` bypasses the modifier map entirely (every resistance and immunity
/// ignored) and now the rank trade too, so it is not a neutral default, it is true damage.
/// Three classes silently dealt it for a whole release. There is no path to it for a hero
/// any more: unarmed, you hit them with what you have.
pub const UNARMED_ATTACK_TYPE: DamageType = DamageType::Blunt;

/// Prepend `pre` effects to a resolution so start-of-turn upkeep (Regen/Barrier)
/// is reported before the action's own effects.
fn prepend_effects(res: &mut Resolution, pre: Vec<ResolvedEffect>) {
    if pre.is_empty() {
        return;
    }
    let mut merged = pre;
    merged.extend(std::mem::take(&mut res.effects));
    res.effects = merged;
}

/// The level at which a Manifestation becomes castable (content; structural). A
/// Psyker unlocks more manifestations as it levels.
pub fn manifest_unlock_level(kind: &str) -> Option<i32> {
    // ASK THE REGISTRY. This was a hand-kept list of eleven keys — in the very function
    // whose test is named "gated by the registry not by a hand-kept list" — so a new
    // manifestation was castable only once someone remembered to add it here, and until
    // then it sat in the menu costing a turn and doing nothing.
    meld_proto::skills::skill(kind)
        .filter(|d| d.class == "psyker")
        .map(|d| d.unlock)
}

/// **HOW A FIGHT OPENS.** Everyone used to start at gauge 0, which made the order of the
/// first round a pure function of `speed_stat` — the same encounter opened the same way
/// every single time, and "who goes first" was not a thing that happened, it was a thing
/// that was computed.
///
/// The three arms are one mechanism at three settings, which is why they are an enum and
/// not two booleans: a fight has exactly one opening, and `Surprise | Ambush` is not a
/// state that can exist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Opening {
    /// Everybody rolls (see [`Battle::roll_initiative`]). The default, and what a fight
    /// you walked into looks like.
    #[default]
    Rolled,
    /// The PARTY chose the moment — a creature a Psyker had pinned. Every hero opens on a
    /// full gauge and therefore the first move, which is the whole reason to spend a pin.
    Surprise,
    /// The CREATURES chose it: something hunted you down and reached you. The mirror of a
    /// surprise, and the reason an aggressive creature's aggro radius is worth shrinking.
    Ambush,
}

impl Opening {
    /// The word that rides `battle.started`. A mechanic the player is never told about
    /// does not exist to them, and an ambush is the one opening that costs them a round.
    pub fn wire(self) -> &'static str {
        match self {
            Opening::Rolled => "rolled",
            Opening::Surprise => "surprise",
            Opening::Ambush => "ambush",
        }
    }
}

/// One resolved effect on a target (maps to `battle.action_resolved.effects[]`).
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedEffect {
    pub target_id: Id,
    pub kind: EffectKind,
    pub amount: Option<i32>,
    pub status: Option<String>,
    pub hp_after: i32,
    /// How the target's `damage_modifiers` bent a typed damage effect
    /// (weak/resist/immune/absorb/normal); `None` for untyped effects.
    pub modifier_flag: Option<ModifierFlag>,
}

/// The outcome of resolving a single action (maps to `battle.action_resolved`).
#[derive(Debug, Clone, PartialEq)]
pub struct Resolution {
    pub action_id: Option<Id>,
    pub actor_id: Id,
    pub action: BattleActionKind,
    pub auto: bool,
    pub flee_success: Option<bool>,
    /// Shout text for an *instant* monster ability (telegraphed ones already
    /// shouted via [`Event::TelegraphStarted`]). `None` for plain actions.
    pub callout_text: Option<String>,
    /// **What this action was made of**, for the client's battle VFX: the type of the
    /// last blow it landed. `None` for an action that dealt no damage at all (a heal, a
    /// Defend, a spent turn) — those are told apart by their effects.
    ///
    /// Stamped centrally by [`Battle::stamped`] off the one place typed damage is
    /// applied, rather than threaded through twelve resolvers. A resolver that lands a
    /// new kind of blow therefore gets its VFX the day it is written, which is the same
    /// argument as the audience funnel: a property every path already passes through
    /// should be read there, not re-declared at each exit.
    ///
    /// ⚠️ It is the LAST blow, not a set. Every ability in this game is one element, and
    /// the client wants one effect to play; a mixed-element ability would need this to
    /// become a list before it could be drawn honestly.
    pub damage_type: Option<DamageType>,
    /// The ability this was, by its key: a hero's in the registry, or a creature's own. For a
    /// Psyker, only the turn it is cast.
    pub ability: Option<String>,
    pub effects: Vec<ResolvedEffect>,
}

/// Engine events emitted by `tick`/`submit`, in resolution order.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// A player combatant's gauge filled; their action window opens.
    TurnReady { combatant_id: Id },
    /// A monster shouted a telegraphed ability and entered channeling; the
    /// cast lands at `executes_at_tick` (maps to `battle.telegraph_started`).
    TelegraphStarted {
        combatant_id: Id,
        callout_text: String,
        executes_at_tick: u64,
        target_id: Option<Id>,
    },
    /// A monster's `steal` effect connected with a player hero — the server
    /// deducts the stolen goods from that player's run (the engine itself
    /// never touches run inventory).
    Stolen {
        victim_player_id: Id,
        kind: StealTargetKind,
    },
    /// A Shifter's `steal`/`mug` connected — the MIRROR of `Stolen`. The engine has
    /// no idea what a creature is carrying or where a run's backpack lives, so it
    /// reports the theft and the server decides what came off the body.
    Pilfered {
        thief_player_id: Id,
        /// The creature robbed, so the server can size the haul off its tier.
        victim_combatant_id: Id,
    },
    /// `CR-11` — a pack LEADER called for the rest of its pack, and the server has to
    /// decide who is close enough to answer.
    ///
    /// The engine has no idea what is standing in the overworld, exactly as it has no idea
    /// what a creature is carrying (`Stolen`) — so it spends the turn, says so, and reports
    /// the fact. Whoever answers arrives through [`Battle::join`], the same door a raid
    /// merge comes through.
    Howled {
        /// The leader that called, so the server can find its pack and its position.
        combatant_id: Id,
    },
    /// An action resolved (player, monster AI, or auto-defend).
    Resolved(Resolution),
    /// The room struck everyone (DG-55). `room` is a key of `meld_proto::rooms`.
    RoomPulse { room: &'static str, effects: Vec<ResolvedEffect>, next_ms: u32 },
    /// The battle reached a terminal state (spike: single party vs enemies).
    Ended { outcome: BattleOutcome },
}

/// Why a `submit` was rejected (server maps to a `session.error` code).
#[derive(Debug, Clone, PartialEq)]
pub enum Reject {
    NotFound,
    DuplicateAction,
    InvalidState(&'static str),
    ValidationError(&'static str),
}

pub struct Battle {
    /// The damage type of the last blow landed, for the client's battle VFX. Written by
    /// [`Battle::apply_typed_damage`] and the basic-attack path — the two places a blow's
    /// element is actually decided — and TAKEN by [`Battle::stamped`] as each resolution
    /// leaves, so it never leaks into the next one.
    ///
    /// Purely presentational: nothing in the engine reads it, and it is deliberately not
    /// on `Fighter`, because it is a property of an ACTION rather than of a combatant.
    last_damage_type: Option<DamageType>,
    /// Wind-ups stopped by the resolution in hand.
    stopped: Vec<usize>,
    /// Whose plate the blow being struck has already met.
    plates_hit: Vec<usize>,
    /// Heroes whose own plate stopped the blow being resolved.
    warded: Vec<usize>,
    /// Events a resolver raised that are not the resolution itself — a Shifter's
    /// theft, say, which only the server can settle. `submit` drains this, so a
    /// resolver deep in the call tree can report a fact without threading a return
    /// value through every signature between here and there.
    pending_events: Vec<Event>,
    winder_got_away: bool,
    cogwright_mult: f64,
    pods_mult: f64,
    spores_turns: u32,
    spores_wake: f64,
    grown: Vec<WireCombatant>,
    sown: u32,
    multiplied: Vec<(Id, Vec<WireCombatant>)>,
    /// Times what Slake heals from being struck too often.
    feast_mult: f64,
    pub battle_id: Id,
    pub encounter_class: EncounterClass,
    fighters: Vec<Fighter>,
    trial: Option<Box<trial::TrialState>>,
    again: again::Again,
    room: Option<room::Room>,
    tick_count: u64,
    ended: bool,
    // Tunables snapshot (structural formulas in code; coefficients from balance).
    gauge_divisor: f64,
    timeout_ticks: u64,
    defend_reduction: f64,
    back_row_damage_mult: f64,
    back_row_attack_mult: f64,
    thrown_atk_mult: f64,
    sweep_share: f64,
    gang_switch_chance: f64,
    /// `CR-11`: a pack leader under this share of its max HP calls for the rest of its pack.
    pack_call_hp_fraction: f64,
    // The Order of the Iron Hull (`resolve_iron_hull`).
    iron_hull_oar_mult: f64,
    iron_hull_sea_legs_evasion: f64,
    iron_hull_swell_mult: f64,
    iron_hull_swell_drain: f64,
    iron_hull_rooting_plates: i32,
    iron_hull_shock_mult: f64,
    iron_hull_resonance_plates: i32,
    iron_hull_wake_mult: f64,
    iron_hull_wake_drain: f64,
    iron_hull_toll_mult: f64,
    iron_hull_toll_plates: i32,
    // The Wall Defense Force's Rift Drop-Trooper (`resolve_rift_knight`).
    rift_knight_blink_mult: f64,
    rift_knight_recall_atk_fraction: f64,
    rift_knight_dive_mult: f64,
    rift_knight_dive_untargetable_ticks: u64,
    rift_knight_payload_mult: f64,
    rift_knight_breach_mult: f64,
    rift_knight_breach_splash_mult: f64,
    rift_knight_gate_plates: i32,
    rift_knight_cataclysm_mult: f64,
    rift_knight_cataclysm_drain: f64,
    /// The mark a ganging pack is converging on (CR-9). Shared across the whole side, so
    /// "gang up" means the pack commits together rather than each creature deciding alone.
    gang_target: Option<Id>,
    /// AD-2: how long a combo primer stays live on a target.
    combo_window_ticks: u64,
    pack_aura_atk_mult: f64,
    pack_guard_per_minion: f64,
    pack_guard_cap: f64,
    pack_rout_atk_mult: f64,
    pack_rout_flees: bool,
    consumable_barrier: i32,
    mending_share: f64,
    mending_drips: i32,
    consumable_evasion_pct: i32,
    consumable_adrenaline: i32,
    consumable_potency_per_step: f64,
    revive_hp_fraction: f64,
    /// The skill currently resolving, if any — set for the length of one player
    /// skill so `apply_damage` can prime a combo or cash one in without every
    /// skill arm having to know combos exist.
    active_skill: Option<String>,
    /// The combo a Shifter's first blade set off, which its second shares.
    other_hand_combo: Option<(usize, f64)>,
    /// Which fighter is acting right now (set alongside `active_skill`). `roll_dodge` reads
    /// it to find out whether the attacker is distracted.
    active_actor: Option<usize>,
    back_row_target_weight: f64,
    skill_power_mult: f64,
    skill_heal_fraction: f64,
    item_heal_fraction: f64,
    crit_chance_base: f64,
    crit_chance_per_dex: f64,
    crit_chance_cap: f64,
    crit_mult: f64,
    psyker_gravity_tick_mult: f64,
    psyker_spike_tick_mult: f64,
    psyker_aegis_plates: i32,
    psyker_anchor_gauge_drain: f64,
    plate_lasts_turns: u8,
    regen_decay_fraction: f64,
    max_effect_stacks: u8,
    psyker_vortex_tick_mult: f64,
    psyker_anchor_slow_mult: f64,
    psyker_aspect_ticks: u64,
    psyker_shield_plates: i32,
    psyker_accel_gauge: f64,
    psyker_blackout_ticks: u64,
    psyker_blackout_miss: f64,
    psyker_dual_manifest_at: i32,
    psyker_expansion_at: i32,
    psyker_expansion_per_level: i32,
    psyker_expansion_cap: i32,
    psyker_expansion_mult: f64,
    psyker_vortex_ticks: u64,
    resonant_second_life_revive_fraction: f64,
    keeper_terras_gift_revive_fraction: f64,
    resonant_second_life_heal_fraction: f64,
    resonant_second_life_self_cost: f64,
    resonant_transfuse_heal_fraction: f64,
    resonant_transfuse_cost_fraction: f64,
    resonant_boon_regen_fraction: f64,
    resonant_boon_self_cost: f64,
    resonant_ward_self_cost: f64,
    resonant_ward_plates: i32,
    shifter_backstab_mult: f64,
    shifter_backstab_pierce: f64,
    shifter_flicker_evasion: f64,
    shifter_flicker_decay: f64,
    shifter_ransack_mult: f64,
    shifter_ransack_drain: f64,
    shifter_assassinate_mult: f64,
    shifter_assassinate_pierce: f64,
    shifter_larceny_mult: f64,
    shifter_larceny_drain: f64,
    // Note: the Adrenaline *cap* rides on each Hunter `Fighter.adrenaline_max`
    // (set from balance in meld-run); the engine only needs the per-attack gain.
    hunter_adrenaline_per_attack: i32,
    hunter_power_strike_cost: i32,
    hunter_second_wind_cost: i32,
    hunter_snare_cost: i32,
    explorer_snare_mult: f64,
    explorer_snare_drain: f64,
    explorer_snare_turns: u8,
    hunter_frenzy_cost: i32,
    explorer_frenzy_mult: f64,
    hunter_iron_lung_heal_fraction: f64,
    hunter_iron_lung_regen_fraction: f64,
    hunter_apex_mult: f64,
    phoenix_guard_swell_mult: f64,
    phoenix_guard_swell_drain: f64,
    gauge_guard_turns: u8,
    staggered_damage_mult: f64,
    behind_damage_mult: f64,
    condition_at: (f64, f64),
    phoenix_guard_root_plates: i32,
    phoenix_guard_shock_mult: f64,
    phoenix_guard_toll_mult: f64,
    phoenix_guard_undead_mult: f64,
    phoenix_guard_vigil_plates: i32,
    phoenix_guard_eradication_mult: f64,
    phoenix_guard_eradication_missing_bonus: f64,
    phoenix_guard_hallowed_mult: f64,
    phoenix_guard_ascendant_mult: f64,
    phoenix_guard_ascendant_plates: i32,
    explorer_trailblaze_mult: f64,
    explorer_mark_damage_mult: f64,
    explorer_mark_ticks: u64,
    explorer_field_dressing_fraction: f64,
    explorer_read_ground_mult: f64,
    explorer_read_ground_drain: f64,
    explorer_misdirection_miss: f64,
    explorer_misdirection_flee_bonus: f64,
    explorer_misdirection_ticks: u64,
    guardian: Option<guardian::Guardian>,
    /// See `Battle::crowd_at_most`.
    crowd: Option<usize>,
    unbeatable_patience_ms: u64,
    unbeatable_doubles_ms: u64,
    explorer_stable_ground_plates: i32,
    explorer_safe_passage_evasion: f64,
    explorer_haste_mult: f64,
    explorer_haste_ticks: u64,
    /// Gauge fill-rate multiplier while BRACED (see [`BRACED_STATUS`]).
    defend_haste_mult: f64,
    form_tune: meld_balance::Forms,
    forms_worn: Vec<meld_proto::abilities::Form>,
    recoil_gauge_loss: f64,
    cut_off_from: f64,
    cut_off_gauge_loss: f64,
    windup_ticks_min: u64,
    windups: meld_balance::Windups,
    /// The wind-up landing in the resolution in hand.
    landing: Option<Windup>,
    /// Whose, since a wind-up lands with nobody acting.
    landing_by: Option<usize>,
    /// Who the order in hand was aimed at.
    aimed_at: Vec<Id>,
    recoil_ticks: u64,
    pinned_ticks_min: u64,
    pinned_ticks_max: u64,
    pinned_hp_fraction_full: f64,
    resist_haste_mult: f64,
    resist_haste_ticks: u64,
    flinch_guard_ticks: u64,
    stagger_turn_fraction: f64,
    surge_streak: u32,
    surge_haste_mult: f64,
    tick_ms: f64,
    fade_ms_max: f64,
    fade_ms_min: f64,
    fade_overkill_full: f64,
    regen_every: u64,
    regen_fades_every: u64,
    fade_gauge_mult: f64,
    counter_chance_base: f64,
    counter_chance_per_wll: f64,
    counter_chance_cap: f64,
    counter_damage_mult: f64,
    explorer_world_entire_mark_ticks: u64,
    explorer_world_entire_haste_ticks: u64,
    /// The two profession classes' kits (MS-1). Held whole rather than flattened field
    /// by field: they arrived together and read better as the two blocks they are.
    smith: meld_balance::Smithwright,
    keeper: meld_balance::Keeper,
    resonant_deep: ResonantDeep,
    shifter_steal_drain: f64,
    shifter_mug_mult: f64,
    shifter_mug_drain: f64,
    hunter_crushing_blow_mult: f64,
    pin_the_prey_mult: f64,
    pin_the_prey_drain: f64,
    psyker_wave_tick_mult: f64,
    psyker_thermal_tick_mult: f64,
    psyker_dissolution_tick_mult: f64,
    psyker_dissolution_armour_shred: i32,
    psyker_phase_evasion: f64,
    psyker_collapse_tick_mult: f64,
    status_slow_mult: f64,
    poison_dot_fraction: f64,
    burn_dot_fraction: f64,
    wasting_dot_fraction: f64,
    basic_attack_weight: i32,
    /// FS-4 raid bias, applied to a party-wide ability's roll weight and cooldown per party
    /// past the first. See `Fighter::raid_parties`.
    raid_wide_weight_per_party: f64,
    raid_wide_cooldown_per_party: f64,
    min_damage: i32,
    initiative_max: f64,
    initiative_advantage_rolls: u32,
    opening_spread: f64,
    open_grace_ticks: u64,
    paralysis_break_base: f64,
    paralysis_break_per_wll: f64,
    paralysis_break_cap: f64,
    damage_floor_fraction: f64,
    creature_flee_hp_fraction: f64,
    flee_base: f64,
    flee_penalty_per_tier: f64,
    flee_floor: f64,
    /// Action ids already resolved (dedup / idempotency). A set so the check is
    /// O(1) rather than an O(n) scan that grows over a long battle's lifetime.
    seen_actions: HashSet<Id>,
    /// Tiny deterministic LCG for flee rolls (no global RNG — determinism).
    rng: u64,
}


/// The Resonant's deep kit as a table: heal fraction, Regen, Barrier fraction, what
/// it costs the caster, and whether it lands on one ally or all of them. Seven
/// abilities that are all the same shape want one resolver, not seven arms.
#[derive(Debug, Clone, Copy)]
struct AllyBoon {
    /// Fraction of the target's max HP healed.
    heal: f64,
    /// Regen granted, as a fraction of the RECIPIENT's max HP per turn.
    regen: f64,
    /// Fraction of the target's max HP granted as Barrier.
    barrier: i32,
    /// Fraction of the healing paid out of the caster's own HP.
    self_cost: f64,
    /// Whether it lands on the whole party.
    party: bool,
    /// Fraction of max HP a FALLEN ally is raised at, or 0.0 for a row that cannot raise.
    /// A revive at a reachable rung matters: before this the only one in the game was the
    /// Resonant's level-255 capstone, so a party that lost a hero at level 20 had nothing but
    /// a rare Soul Urn drop.
    revive: f64,
    /// The affliction family this row also lifts, if any. Afflictions no longer expire, so
    /// each mender row answers ONE kind of condition — Sanctuary calms a mind, it does not
    /// draw venom.
    cure: Option<meld_proto::statuses::Family>,
}

/// Every deep Resonant ability, keyed by its registry key.
#[derive(Debug, Clone, Copy)]
struct ResonantDeep {
    mend_all: AllyBoon,
    sanctuary: AllyBoon,
    revitalize: AllyBoon,
    lifewell: AllyBoon,
    bloodbond: AllyBoon,
    martyr: AllyBoon,
    bloom: AllyBoon,
}

impl ResonantDeep {
    fn from(b: &meld_balance::Battle) -> Self {
        Self {
            mend_all: AllyBoon {
                heal: b.resonant_mend_all_fraction,
                regen: 0.0,
                barrier: 0,
                self_cost: b.resonant_mend_all_self_cost,
                revive: 0.0,
                cure: None,
                party: true,
            },
            sanctuary: AllyBoon {
                heal: 0.0,
                regen: b.resonant_sanctuary_regen_fraction,
                barrier: 0,
                self_cost: 0.0,
                revive: 0.0,
                cure: Some(meld_proto::statuses::Family::Mind),
                party: true,
            },
            revitalize: AllyBoon {
                heal: b.resonant_revitalize_fraction,
                regen: 0.0,
                barrier: 0,
                self_cost: b.resonant_revitalize_self_cost,
                revive: b.resonant_revitalize_revive_fraction,
                cure: None,
                party: false,
            },
            lifewell: AllyBoon {
                heal: b.resonant_lifewell_fraction,
                regen: b.resonant_lifewell_regen_fraction,
                barrier: 0,
                self_cost: b.resonant_lifewell_self_cost,
                revive: 0.0,
                cure: None,
                party: true,
            },
            bloodbond: AllyBoon {
                heal: b.resonant_bloodbond_fraction,
                regen: b.resonant_bloodbond_regen_fraction,
                barrier: b.resonant_bloodbond_plates,
                self_cost: b.resonant_bloodbond_self_cost,
                revive: 0.0,
                cure: None,
                party: false,
            },
            martyr: AllyBoon {
                heal: b.resonant_martyr_fraction,
                regen: 0.0,
                barrier: 0,
                self_cost: b.resonant_martyr_self_cost,
                revive: 0.0,
                cure: None,
                party: true,
            },
            bloom: AllyBoon {
                heal: b.resonant_bloom_fraction,
                regen: 0.0,
                barrier: b.resonant_bloom_plates,
                self_cost: b.resonant_bloom_self_cost,
                revive: 0.0,
                cure: None,
                party: true,
            },
        }
    }

    /// Every deep-kit key, for the dispatch check.
    fn names() -> [&'static str; 8] {
        [
            "second_life",
            "mend_all",
            "sanctuary",
            "revitalize",
            "lifewell",
            "bloodbond",
            "martyr",
            "eternal_bloom",
        ]
    }

    fn get(&self, skill: &str) -> Option<AllyBoon> {
        Some(match skill {
            "mend_all" => self.mend_all,
            "sanctuary" => self.sanctuary,
            "revitalize" => self.revitalize,
            "lifewell" => self.lifewell,
            "bloodbond" => self.bloodbond,
            "martyr" => self.martyr,
            "eternal_bloom" => self.bloom,
            _ => return None,
        })
    }
}

impl Battle {
    /// Build a battle from ally + enemy fighters. `seed` drives flee rolls.
    pub fn new(
        battle_id: Id,
        encounter_class: EncounterClass,
        allies: Vec<Fighter>,
        enemies: Vec<Fighter>,
        balance: &Balance,
        seed: u64,
    ) -> Self {
        let tick_ms = balance.battle.tick_ms.max(1);
        let mut fighters = allies;
        fighters.extend(enemies);
        for f in &mut fighters {
            f.alive = f.hp > 0;
            if f.abilities.iter().any(|a| a.form.is_some()) {
                f.form = Some(meld_proto::abilities::Form::Heap);
            }
            if f.kind != CombatantKind::Player {
                f.condition_at =
                    Some((balance.battle.injured_hp_fraction, balance.battle.extremis_hp_fraction));
            }
            f.base_atk = f.atk;
            // Heroes' basic attacks are typed by class (unless the builder
            // already set one); monsters get theirs from creature content.
            if f.kind == CombatantKind::Player && f.basic_attack_type == DamageType::None {
                f.basic_attack_type = UNARMED_ATTACK_TYPE;
            }
        }
        let mut battle = Battle {
            last_damage_type: None,
            stopped: Vec::new(),
            plates_hit: Vec::new(),
            warded: Vec::new(),
            battle_id,
            encounter_class,
            pending_events: Vec::new(),
            winder_got_away: false,
            cogwright_mult: 1.0,
            pods_mult: 1.0,
            spores_turns: balance.cradle.spores_turns,
            spores_wake: balance.cradle.spores_wake,
            grown: Vec::new(),
            sown: 0,
            multiplied: Vec::new(),
            feast_mult: 1.0,
            fighters,
            trial: None,
            again: again::Again::default(),
            room: None,
            tick_count: 0,
            ended: false,
            gauge_divisor: balance.battle.gauge_fill_divisor,
            timeout_ticks: (balance.battle.turn_timeout_ms / tick_ms).max(1),
            defend_reduction: balance.battle.defend_damage_reduction,
            back_row_damage_mult: balance.battle.back_row_damage_mult,
            back_row_attack_mult: balance.battle.back_row_attack_mult,
            thrown_atk_mult: balance.consumable.thrown_atk_mult,
            sweep_share: balance.battle.sweep_share,
            gang_switch_chance: balance.ai.gang_switch_chance,
            pack_call_hp_fraction: balance.encounters.pack_call_hp_fraction,
            iron_hull_oar_mult: balance.battle.iron_hull_oar_mult,
            iron_hull_sea_legs_evasion: balance.battle.iron_hull_sea_legs_evasion,
            iron_hull_swell_mult: balance.battle.iron_hull_swell_mult,
            iron_hull_swell_drain: balance.battle.iron_hull_swell_drain,
            iron_hull_rooting_plates: balance.battle.iron_hull_rooting_plates,
            iron_hull_shock_mult: balance.battle.iron_hull_shock_mult,
            iron_hull_resonance_plates: balance
                .battle
                .iron_hull_resonance_plates,
            iron_hull_wake_mult: balance.battle.iron_hull_wake_mult,
            iron_hull_wake_drain: balance.battle.iron_hull_wake_drain,
            iron_hull_toll_mult: balance.battle.iron_hull_toll_mult,
            iron_hull_toll_plates: balance.battle.iron_hull_toll_plates,
            rift_knight_blink_mult: balance.battle.rift_knight_blink_mult,
            rift_knight_recall_atk_fraction: balance.battle.rift_knight_recall_atk_fraction,
            rift_knight_dive_mult: balance.battle.rift_knight_dive_mult,
            rift_knight_dive_untargetable_ticks: balance
                .battle
                .rift_knight_dive_untargetable_ticks,
            rift_knight_payload_mult: balance.battle.rift_knight_payload_mult,
            rift_knight_breach_mult: balance.battle.rift_knight_breach_mult,
            rift_knight_breach_splash_mult: balance.battle.rift_knight_breach_splash_mult,
            rift_knight_gate_plates: balance.battle.rift_knight_gate_plates,
            rift_knight_cataclysm_mult: balance.battle.rift_knight_cataclysm_mult,
            rift_knight_cataclysm_drain: balance.battle.rift_knight_cataclysm_drain,
            gang_target: None,
            combo_window_ticks: balance.adventure.combo_window_ticks,
            pack_aura_atk_mult: balance.encounters.pack_aura_atk_mult,
            pack_guard_per_minion: balance.encounters.pack_guard_per_minion,
            pack_guard_cap: balance.encounters.pack_guard_cap,
            pack_rout_atk_mult: balance.encounters.pack_rout_atk_mult,
            pack_rout_flees: balance.encounters.pack_rout_flees,
            consumable_barrier: balance.consumable.barrier_plates,
            mending_share: balance.consumable.mending_share,
            mending_drips: (balance.consumable.mending_ms / balance.battle.regen_every_ms.max(1)).max(1) as i32,
            consumable_evasion_pct: balance.consumable.evasion_pct,
            consumable_adrenaline: balance.consumable.adrenaline_amount,
            consumable_potency_per_step: balance.consumable.potency_per_step,
            revive_hp_fraction: balance.consumable.revive_hp_fraction,
            active_skill: None,
            other_hand_combo: None,
            active_actor: None,
            back_row_target_weight: balance.battle.back_row_target_weight,
            skill_power_mult: balance.battle.skill_power_mult,
            skill_heal_fraction: balance.battle.skill_heal_fraction,
            item_heal_fraction: balance.battle.item_heal_fraction,
            crit_chance_base: balance.battle.crit_chance_base,
            crit_chance_per_dex: balance.battle.crit_chance_per_dex,
            crit_chance_cap: balance.battle.crit_chance_cap,
            crit_mult: balance.battle.crit_mult,
            psyker_gravity_tick_mult: balance.battle.psyker_gravity_tick_mult,
            psyker_spike_tick_mult: balance.battle.psyker_spike_tick_mult,
            psyker_aegis_plates: balance.battle.psyker_aegis_plates,
            psyker_anchor_gauge_drain: balance.battle.psyker_anchor_gauge_drain,
            plate_lasts_turns: balance.battle.plate_lasts_turns,
            regen_decay_fraction: balance.battle.regen_decay_fraction,
            max_effect_stacks: balance.battle.max_effect_stacks,
            psyker_vortex_tick_mult: balance.battle.psyker_vortex_tick_mult,
            psyker_anchor_slow_mult: balance.battle.psyker_anchor_slow_mult,
            psyker_aspect_ticks: balance.battle.psyker_aspect_ticks,
            psyker_shield_plates: balance.battle.psyker_shield_plates,
            psyker_accel_gauge: balance.battle.psyker_accel_gauge,
            psyker_blackout_ticks: balance.battle.psyker_blackout_ticks,
            psyker_blackout_miss: balance.battle.psyker_blackout_miss,
            psyker_dual_manifest_at: balance.battle.psyker_dual_manifest_at,
            psyker_expansion_at: balance.battle.psyker_expansion_at,
            psyker_expansion_per_level: balance.battle.psyker_expansion_per_level,
            psyker_expansion_cap: balance.battle.psyker_expansion_cap,
            psyker_expansion_mult: balance.battle.psyker_expansion_mult,
            psyker_vortex_ticks: balance.battle.psyker_vortex_ticks,
            resonant_second_life_revive_fraction: balance
                .battle
                .resonant_second_life_revive_fraction,
            keeper_terras_gift_revive_fraction: balance
                .battle
                .keeper_terras_gift_revive_fraction,
            resonant_second_life_heal_fraction: balance.battle.resonant_second_life_heal_fraction,
            resonant_second_life_self_cost: balance.battle.resonant_second_life_self_cost,
            resonant_transfuse_heal_fraction: balance.battle.resonant_transfuse_heal_fraction,
            resonant_transfuse_cost_fraction: balance.battle.resonant_transfuse_cost_fraction,
            resonant_boon_regen_fraction: balance.battle.resonant_boon_regen_fraction,
            resonant_boon_self_cost: balance.battle.resonant_boon_self_cost,
            resonant_ward_self_cost: balance.battle.resonant_ward_self_cost,
            resonant_ward_plates: balance.battle.resonant_ward_plates,
            shifter_backstab_mult: balance.battle.shifter_backstab_mult,
            shifter_backstab_pierce: balance.battle.shifter_backstab_pierce,
            shifter_flicker_evasion: balance.battle.shifter_flicker_evasion,
            shifter_flicker_decay: balance.battle.shifter_flicker_decay,
            shifter_ransack_mult: balance.battle.shifter_ransack_mult,
            shifter_ransack_drain: balance.battle.shifter_ransack_drain,
            shifter_assassinate_mult: balance.battle.shifter_assassinate_mult,
            shifter_assassinate_pierce: balance.battle.shifter_assassinate_pierce,
            shifter_larceny_mult: balance.battle.shifter_larceny_mult,
            shifter_larceny_drain: balance.battle.shifter_larceny_drain,
            hunter_adrenaline_per_attack: balance.battle.hunter_adrenaline_per_attack,
            hunter_power_strike_cost: balance.battle.hunter_power_strike_cost,
            hunter_second_wind_cost: balance.battle.hunter_second_wind_cost,
            hunter_snare_cost: balance.battle.hunter_snare_cost,
            explorer_snare_mult: balance.battle.explorer_snare_mult,
            explorer_snare_drain: balance.battle.explorer_snare_drain,
            explorer_snare_turns: balance.battle.explorer_snare_turns,
            hunter_frenzy_cost: balance.battle.hunter_frenzy_cost,
            explorer_frenzy_mult: balance.battle.explorer_frenzy_mult,
            hunter_iron_lung_heal_fraction: balance.battle.hunter_iron_lung_heal_fraction,
            hunter_iron_lung_regen_fraction: balance.battle.hunter_iron_lung_regen_fraction,
            hunter_apex_mult: balance.battle.hunter_apex_mult,
            phoenix_guard_swell_mult: balance.battle.phoenix_guard_swell_mult,
            phoenix_guard_swell_drain: balance.battle.phoenix_guard_swell_drain,
            phoenix_guard_root_plates: balance.battle.phoenix_guard_root_plates,
            phoenix_guard_shock_mult: balance.battle.phoenix_guard_shock_mult,
            phoenix_guard_toll_mult: balance.battle.phoenix_guard_toll_mult,
            phoenix_guard_undead_mult: balance.battle.phoenix_guard_undead_mult,
            gauge_guard_turns: balance.battle.gauge_guard_turns,
            staggered_damage_mult: balance.battle.staggered_damage_mult,
            behind_damage_mult: balance.battle.behind_damage_mult,
            condition_at: (balance.battle.injured_hp_fraction, balance.battle.extremis_hp_fraction),
            phoenix_guard_vigil_plates: balance
                .battle
                .phoenix_guard_vigil_plates,
            phoenix_guard_eradication_mult: balance.battle.phoenix_guard_eradication_mult,
            phoenix_guard_eradication_missing_bonus: balance
                .battle
                .phoenix_guard_eradication_missing_bonus,
            phoenix_guard_hallowed_mult: balance.battle.phoenix_guard_hallowed_mult,
            phoenix_guard_ascendant_mult: balance.battle.phoenix_guard_ascendant_mult,
            phoenix_guard_ascendant_plates: balance
                .battle
                .phoenix_guard_ascendant_plates,
            smith: balance.smithwright.clone(),
            keeper: balance.keeper.clone(),
            explorer_trailblaze_mult: balance.battle.explorer_trailblaze_mult,
            explorer_mark_damage_mult: balance.battle.explorer_mark_damage_mult,
            explorer_mark_ticks: balance.battle.explorer_mark_ticks,
            explorer_field_dressing_fraction: balance.battle.explorer_field_dressing_fraction,
            explorer_read_ground_mult: balance.battle.explorer_read_ground_mult,
            explorer_read_ground_drain: balance.battle.explorer_read_ground_drain,
            explorer_misdirection_miss: balance.battle.explorer_misdirection_miss,
            explorer_misdirection_flee_bonus: balance.battle.explorer_misdirection_flee_bonus,
            explorer_misdirection_ticks: balance.battle.explorer_misdirection_ticks,
            guardian: None,
            crowd: None,
            unbeatable_patience_ms: balance.battle.unbeatable_patience_ms,
            unbeatable_doubles_ms: balance.battle.unbeatable_doubles_ms,
            explorer_stable_ground_plates: balance.battle.explorer_stable_ground_plates,
            explorer_safe_passage_evasion: balance.battle.explorer_safe_passage_evasion,
            explorer_haste_mult: balance.battle.explorer_haste_mult,
            explorer_haste_ticks: balance.battle.explorer_haste_ticks,
            defend_haste_mult: balance.battle.defend_haste_mult,
            form_tune: balance.forms.clone(),
            forms_worn: Vec::new(),
            recoil_gauge_loss: balance.battle.recoil_gauge_loss,
            cut_off_from: balance.battle.cut_off_from,
            cut_off_gauge_loss: balance.battle.cut_off_gauge_loss,
            windup_ticks_min: balance.battle.windup_ticks_min,
            windups: balance.windups.clone(),
            landing: None,
            landing_by: None,
            aimed_at: Vec::new(),
            recoil_ticks: balance.battle.recoil_ticks,
            pinned_ticks_min: balance.battle.pinned_ticks_min,
            pinned_ticks_max: balance.battle.pinned_ticks_max,
            pinned_hp_fraction_full: balance.battle.pinned_hp_fraction_full,
            resist_haste_mult: balance.battle.resist_haste_mult,
            resist_haste_ticks: balance.battle.resist_haste_ticks,
            flinch_guard_ticks: balance.battle.flinch_guard_ticks,
            stagger_turn_fraction: balance.battle.stagger_turn_fraction,
            surge_streak: balance.battle.surge_streak,
            surge_haste_mult: balance.battle.surge_haste_mult,
            tick_ms: tick_ms as f64,
            fade_ms_max: balance.battle.fade_ms_max,
            fade_ms_min: balance.battle.fade_ms_min,
            fade_overkill_full: balance.battle.fade_overkill_full,
            regen_every: (balance.battle.regen_every_ms / tick_ms).max(1),
            regen_fades_every: (balance.battle.regen_fades_every_ms / tick_ms).max(1),
            fade_gauge_mult: balance.battle.fade_gauge_mult,
            counter_chance_base: balance.battle.counter_chance_base,
            counter_chance_per_wll: balance.battle.counter_chance_per_wll,
            counter_chance_cap: balance.battle.counter_chance_cap,
            counter_damage_mult: balance.battle.counter_damage_mult,
            explorer_world_entire_mark_ticks: balance.battle.explorer_world_entire_mark_ticks,
            explorer_world_entire_haste_ticks: balance.battle.explorer_world_entire_haste_ticks,
            resonant_deep: ResonantDeep::from(&balance.battle),
            shifter_steal_drain: balance.battle.shifter_steal_drain,
            shifter_mug_mult: balance.battle.shifter_mug_mult,
            shifter_mug_drain: balance.battle.shifter_mug_drain,
            hunter_crushing_blow_mult: balance.battle.hunter_crushing_blow_mult,
            pin_the_prey_mult: balance.battle.pin_the_prey_mult,
            pin_the_prey_drain: balance.battle.pin_the_prey_drain,
            psyker_wave_tick_mult: balance.battle.psyker_wave_tick_mult,
            psyker_thermal_tick_mult: balance.battle.psyker_thermal_tick_mult,
            psyker_dissolution_tick_mult: balance.battle.psyker_dissolution_tick_mult,
            psyker_dissolution_armour_shred: balance.battle.psyker_dissolution_armour_shred,
            psyker_phase_evasion: balance.battle.psyker_phase_evasion,
            psyker_collapse_tick_mult: balance.battle.psyker_collapse_tick_mult,
            status_slow_mult: balance.battle.status_slow_mult,
            poison_dot_fraction: balance.battle.poison_dot_fraction,
            burn_dot_fraction: balance.battle.burn_dot_fraction,
            wasting_dot_fraction: balance.battle.wasting_dot_fraction,
            basic_attack_weight: balance.battle.basic_attack_weight,
            raid_wide_weight_per_party: balance.encounters.raid_wide_weight_per_party,
            raid_wide_cooldown_per_party: balance.encounters.raid_wide_cooldown_per_party,
            min_damage: balance.combat_math.min_damage,
            initiative_max: balance.battle.initiative_max,
            initiative_advantage_rolls: balance.battle.initiative_advantage_rolls,
            opening_spread: balance.battle.opening_spread,
            // In TICKS, because the engine has no clock — it is handed its own tick and
            // must stay a pure state machine (no `Instant::now`, ever).
            open_grace_ticks: balance
                .battle
                .open_grace_ms
                .div_ceil(balance.battle.tick_ms.max(1)),
            paralysis_break_base: balance.affliction.paralysis_break_base,
            paralysis_break_per_wll: balance.affliction.paralysis_break_per_wll,
            paralysis_break_cap: balance.affliction.paralysis_break_cap,
            damage_floor_fraction: balance.combat_math.damage_floor_fraction,
            creature_flee_hp_fraction: balance.ai.flee_hp_fraction,
            flee_base: balance.battle.flee_base,
            flee_penalty_per_tier: balance.battle.flee_penalty_per_tier,
            flee_floor: balance.battle.flee_floor,
            seen_actions: HashSet::new(),
            rng: seed | 1,
        };
        battle.look_round();
        battle.wear_heroes();
        battle.show_again();
        battle
    }

    pub fn is_over(&self) -> bool {
        self.ended
    }

    /// Merge a joining party's fighters into the battle at gauge 0 (raid merge;
    /// enemy stats never rescale — combat-atb.md). Returns their wire views.
    pub fn join(&mut self, mut new: Vec<Fighter>) -> Vec<WireCombatant> {
        let hunted = self.fighters.iter().any(|f| f.alive && f.target_profile == TargetProfile::Role);
        for f in &mut new {
            if hunted && f.target_profile == TargetProfile::Role {
                f.target_profile = TargetProfile::Weakest;
            }
            f.gauge = 0.0;
            f.awaiting = false;
            f.alive = f.hp > 0;
            if f.kind != CombatantKind::Player {
                f.condition_at = Some(self.condition_at);
            }
            if f.kind == CombatantKind::Player && f.basic_attack_type == DamageType::None {
                f.basic_attack_type = UNARMED_ATTACK_TYPE;
            }
        }
        let views = new.iter().map(Fighter::to_wire).collect();
        self.fighters.extend(new);
        self.look_round();
        views
    }

    pub fn name_hero(&mut self, combatant_id: &str, name: &str) {
        if let Some(i) = self.idx(combatant_id) {
            self.fighters[i].spoken_name = name.to_string();
        }
    }

    pub fn set_away(&mut self, combatant_id: &str) {
        if let Some(i) = self.idx(combatant_id) {
            self.fighters[i].away = true;
        }
    }

    /// Full, i.e. added to current HP too.
    pub fn grow(&mut self, combatant_id: &str, hp: i32) -> Option<WireCombatant> {
        let i = self.idx(combatant_id).filter(|i| self.fighters[*i].alive && hp > 0)?;
        let f = &mut self.fighters[i];
        f.max_hp += hp;
        if f.fade.is_none() {
            f.hp += hp;
        }
        Some(f.to_wire())
    }

    /// The first group id no fighter in this battle is using (`CR-11`).
    ///
    /// A reinforcement wave is grouped after everything already on the field, so a
    /// latecomer cannot silently land in the group of a creature already in the fight —
    /// group ids drive group-target abilities, and two knots sharing one id would make an
    /// ability hit bodies the player never saw it aimed at.
    pub fn next_group_id(&self) -> u32 {
        self.fighters
            .iter()
            .filter_map(|f| f.group_id)
            .max()
            .map(|g| g + 1)
            .unwrap_or(0)
    }

    /// Number of distinct player combatants currently in the battle.
    pub fn player_count(&self) -> usize {
        self.fighters
            .iter()
            .filter(|f| f.kind == CombatantKind::Player)
            .count()
    }

    pub fn tick_count(&self) -> u64 {
        self.tick_count
    }

    /// Snapshot of all fighters as wire combatants (for `battle.started`).
    pub fn wire_combatants(&self) -> (Vec<WireCombatant>, Vec<WireCombatant>) {
        let allies = self
            .fighters
            .iter()
            .filter(|f| f.kind == CombatantKind::Player)
            .map(Fighter::to_wire)
            .collect();
        let enemies = self
            .fighters
            .iter()
            .filter(|f| f.kind != CombatantKind::Player)
            .map(Fighter::to_wire)
            .collect();
        (allies, enemies)
    }

    /// Per-combatant gauge/HP state (for `battle.gauge_update`), owned. Kept for
    /// tests / non-hot callers; the server's per-tick path uses [`Self::gauge_views`].
    pub fn gauge_state(&self) -> Vec<(Id, f64, i32, Vec<String>)> {
        self.fighters
            .iter()
            .map(|f| (f.combatant_id.clone(), f.gauge, f.hp_shown(), f.build_wire_statuses()))
            .collect()
    }

    /// Borrowed per-combatant gauge view for the periodic `battle.gauge_update`.
    /// Reuses each fighter's cached wire-status list (refreshed at the end of
    /// [`Self::tick`]), so the server serializes the update without allocating the
    /// status strings every tick. Read after a `tick`, whose refresh keeps the
    /// cache current.
    pub fn gauge_views(&self) -> impl Iterator<Item = (&str, f64, i32, &[String])> {
        self.fighters.iter().map(|f| {
            // Full means an order will be taken. A hero can fill up before that: in the opening
            // beat of a surprise, or on the tick a streak hands them a turn.
            let early = f.kind == CombatantKind::Player && !f.awaiting;
            (
                f.combatant_id.as_str(),
                if early { f.gauge.min(0.999) } else { f.gauge },
                f.hp_shown(),
                f.statuses_cache.as_slice(),
            )
        })
    }

    /// What each boss still standing does with every kind of damage, as a blow landing now would
    /// find it: its own profile, what it has learned or lost, its shape and its stage.
    pub fn boss_profiles(&self) -> impl Iterator<Item = (&str, Vec<(DamageType, f64)>)> {
        self.fighters.iter().enumerate().filter(|(_, f)| f.alive && !f.boss_kind.is_empty()).map(|(i, f)| {
            let takes = DamageType::all().iter().map(|ty| (*ty, self.modifier_for(i, *ty).0)).collect();
            (f.combatant_id.as_str(), takes)
        })
    }

    /// Current HP of a combatant by id (for carrying wounds across a run's
    /// encounters — persistent HP lives on the server between battles).
    /// Which AFFLICTIONS a combatant is still carrying when the fight ends.
    ///
    /// Afflictions no longer expire, so a poison survives the encounter that inflicted it —
    /// and the run is what has to remember, because a `Fighter` is rebuilt every battle. This
    /// is the read half of that; `Battle::afflict` is the write half.
    pub fn combatant_afflictions(&self, combatant_id: &str) -> Vec<String> {
        let Some(i) = self.idx(combatant_id) else {
            return Vec::new();
        };
        self.fighters[i]
            .timed_statuses
            .iter()
            .filter(|(n, _)| meld_proto::statuses::is_affliction(n))
            .map(|(n, _)| n.clone())
            .collect()
    }

    /// The listed fighters fall where they stand, with nothing landing on them: a delve
    /// floor's clock ran out under them (DG-13). Each one still standing counts a fall, so
    /// the durability tax is charged by the battle's own end like any other.
    pub fn fell_where_they_stand(&mut self, combatant_ids: &[String]) {
        for i in 0..self.fighters.len() {
            if combatant_ids.contains(&self.fighters[i].combatant_id) {
                self.fighters[i].barrier = 0;
                self.fall(i);
            }
        }
    }

    /// Put an affliction back on a fighter at battle start — what the run remembered.
    /// No expiry: it holds until cured, exactly as it did in the fight that inflicted it.
    pub fn afflict(&mut self, combatant_id: &str, name: &str) {
        if let Some(i) = self.idx(combatant_id) {
            if !self.fighters[i].timed_statuses.iter().any(|(n, _)| n == name) {
                self.fighters[i].timed_statuses.push((name.to_string(), u64::MAX));
            }
        }
    }

    /// What last hurt a creature that is still standing and still hurt: the first of them.
    pub fn got_away_hurt(&self) -> Option<DamageType> {
        self.fighters.iter().filter(|f| f.kind != CombatantKind::Player && f.hp > 0 && f.hp < f.max_hp).find_map(|f| f.hurt_by)
    }

    /// A combatant's `(hp, max_hp)`. Both halves, because the only meaningful thing to
    /// carry out of a battle is the FRACTION: an enemy's pool was scaled to the party
    /// facing it (`encounter_party_scale`), so its raw remaining HP means nothing outside
    /// the fight it was built for.
    pub fn combatant_health(&self, combatant_id: &str) -> Option<(i32, i32)> {
        self.fighters
            .iter()
            .find(|f| f.combatant_id == combatant_id)
            .map(|f| (f.hp, f.splits.map_or(f.max_hp, |s| s.whole)))
    }

    /// How many times a combatant FELL in this battle — what the durability tax is
    /// charged on (GR-2). Per fall, not per corpse: a hero raised by Revitalize and
    /// killed again pays twice, and a hero who was already down when the fight began
    /// pays nothing for staying down.
    pub fn combatant_falls(&self, combatant_id: &str) -> u32 {
        self.fighters
            .iter()
            .find(|f| f.combatant_id == combatant_id)
            .map_or(0, |f| f.falls)
    }

    /// Points of HP a combatant actually LOST in this battle — what FLAWLESS asks about.
    /// Zero for a fighter that was never hurt, and healing cannot walk it back. See
    /// [`Fighter::damage_taken`] for why the end state cannot answer this.
    pub fn combatant_damage_taken(&self, combatant_id: &str) -> i32 {
        self.fighters
            .iter()
            .find(|f| f.combatant_id == combatant_id)
            .map_or(0, |f| f.damage_taken)
    }

    pub fn combatant_hp(&self, combatant_id: &str) -> Option<i32> {
        self.fighters
            .iter()
            .find(|f| f.combatant_id == combatant_id)
            .map(|f| f.hp)
    }

    pub fn creatures_standing(&self) -> usize {
        self.fighters.iter().filter(|f| f.alive && f.kind != CombatantKind::Player).count()
    }

    pub fn living_player_ids(&self) -> Vec<Id> {
        self.fighters
            .iter()
            .filter(|f| f.alive && f.kind == CombatantKind::Player)
            .filter_map(|f| f.player_id.clone())
            .collect()
    }

    fn idx(&self, combatant_id: &str) -> Option<usize> {
        self.fighters
            .iter()
            .position(|f| f.combatant_id == combatant_id)
    }

    fn any_enemy_alive(&self) -> bool {
        self.fighters
            .iter()
            .any(|f| f.alive && f.kind != CombatantKind::Player)
    }

    fn any_player_alive(&self) -> bool {
        self.fighters
            .iter()
            .any(|f| f.alive && f.kind == CombatantKind::Player)
    }

    /// Advance the battle one 100 ms tick. Fills gauges, fires monster turns and
    /// 15 s auto-defends, and reports the terminal outcome once reached.
    pub fn tick(&mut self) -> Vec<Event> {
        let mut events = Vec::new();
        if self.ended {
            return events;
        }
        // A side can be emptied from outside a turn (`fell_where_they_stand`).
        if !self.any_player_alive() {
            self.check_terminal(&mut events);
            return events;
        }
        self.tick_count += 1;
        self.look_round();

        // **THE BEAT AFTER THE BELL.** Nothing acts and no gauge moves for
        // `[battle] open_grace_ms` — the moment in which the arena appears, the initiative
        // lands, and the player reads what is standing in front of them.
        //
        // Reported from play: "creatures now attack you as soon as a fight starts". The
        // roll made it sharper rather than causing it — an AMBUSH opens on a full gauge and
        // acted on tick 1, before the battle screen had finished arriving.
        //
        // ⚠️ It holds BOTH SIDES, so the order the roll decided survives it exactly. A grace
        // that paused only the creatures would hand the party the first move for free and
        // make an ambush unlosable — the opening would stop meaning anything.
        //
        // ⚠️ And it returns BEFORE `tick_count` is used for anything else, so a telegraph's
        // `executes_at_tick` and every `timed_status` deadline are unaffected: the fight's
        // clock simply starts two seconds later, rather than running while nobody may act.
        if self.tick_count <= self.open_grace_ticks {
            // ⚠️ **THE CACHE HAS TO BE RIGHT EVEN WHILE NOTHING MOVES.** The server
            // broadcasts a `gauge_update` every tick whether or not this returned any
            // events, and that message serializes `gauge_views` — which reads
            // `statuses_cache`. Unrefreshed, the cache is the EMPTY vector it was born
            // with, and an empty status list is not "no news" on the far side: the client
            // assigns it wholesale, so every combatant loses its class, its row, its
            // barrier and its pack role for the whole of the opening beat. Heroes fall back
            // to the default sprite and the arena opens as a line of Explorers.
            self.refresh_all_wire_statuses();
            return events;
        }

        // Lapsed tells go FIRST, before anything reads one. A status that outlives its own
        // effect is worse than no status at all — see `expire_statuses`.
        for i in 0..self.fighters.len() {
            self.expire_statuses(i);
        }

        for i in 0..self.fighters.len() {
            if self.ended {
                return events;
            }
            if let Some(res) = self.fade_tick(i) {
                events.push(Event::Resolved(res));
                self.check_terminal(&mut events);
            }
        }

        for i in 0..self.fighters.len() {
            self.mend_again(i);
            if let Some(res) = self.regen_tick(i) {
                events.push(Event::Resolved(res));
            }
        }

        self.grow_back(&mut events);
        self.multiply(&mut events);

        if let Some(pulse) = self.room_pulse() {
            events.push(pulse);
            self.check_terminal(&mut events);
            if self.ended {
                return events;
            }
        }

        // 1. Fill gauges for living fighters not already awaiting input.
        // A channeling monster's gauge is frozen (the cast IS its turn), and a
        // slowing status (web/chill/bind/…) halves the fill rate.
        let n = self.fighters.len();
        let slow_mult = self.status_slow_mult;
        let anchor_mult = self.psyker_anchor_slow_mult;
        let haste_mult = self.explorer_haste_mult;
        let brace_mult = self.defend_haste_mult;
        let snare_mult = self.status_slow_mult;
        let surge_mult = self.surge_haste_mult;
        let steady_mult = self.resist_haste_mult;
        let fade_mult = self.fade_gauge_mult;
        let form_tune = self.form_tune.clone();
        let now = self.tick_count;
        let cracked = self.trial_cracked();
        let drag: Vec<f64> = (0..n).map(|i| self.plates_drag(i)).collect();
        let boss_tempo = self.boss_tempo();
        let under_slow = self.under_slow();
        for i in 0..n {
            let f = &mut self.fighters[i];
            if !f.alive || f.awaiting || f.gauge >= 1.0 || f.channel.is_some() || cracked == Some(i) {
                continue;
            }
            // HELD STILL by a blow that found its weakness: the gauge does not move at all
            // while this lasts. It is a full stop rather than a slow because that is what the
            // effect IS — and it is safe to be one only because `flinch_guard_ticks` is wider
            // than `pinned_ticks`, so a pinned fighter is guaranteed windows in which it
            // charges normally and can never be frozen out of the fight.
            if f.timed_statuses.iter().any(|(n, until)| *until > now && n == PINNED_STATUS) {
                continue;
            }
            // HELD AT THE START OF THE TRACK by a recoil that bottomed the gauge out. The
            // overflow a knock could not take is paid in time instead, so this costs exactly
            // the charge that was left to make — and because the gauge is already empty, a
            // further recoil takes nothing and cannot extend it.
            if f.stagger_hold_until > now {
                continue;
            }
            let pinned = f
                .timed_statuses
                .iter()
                .any(|(name, until)| *until > now && name == ANCHOR_STATUS);
            let slowed = f
                .timed_statuses
                .iter()
                .any(|(name, until)| *until > now && is_slowing_status(name));
            let hastened = f
                .timed_statuses
                .iter()
                .any(|(name, until)| *until > now && name == HASTE_STATUS);
            let steadied = f
                .timed_statuses
                .iter()
                .any(|(name, until)| *until > now && name == STEADIED_STATUS);
            // A bind and a haste can both be on: they multiply, so hastening someone out
            // of a web is worth doing rather than being cancelled by it.
            // The STRONGEST slow wins rather than stacking — two multipliers on one gauge
            // is how a rate becomes a cap by accident.
            let slowed_to = if pinned {
                anchor_mult
            } else if slowed {
                slow_mult
            } else {
                1.0
            };
            // A set piece resists being controlled out of the fight entirely.
            let slowed_to = slowed_to.max(f.slow_floor);
            // A GUARD BUYS TEMPO. Braced multiplies alongside a haste rather than replacing
            // it — the same way a bind and a haste multiply — because the two are bought
            // separately (one with this fighter's own turn, one with somebody's capstone) and
            // a player who paid for both should get both. Still a RATE, so it can no more
            // lock a gauge than a slow can.
            // A SNARE drags alongside the rest rather than joining the strongest-slow
            // contest above: that contest picks between two blanket rate multipliers, while
            // this one is bought with a hero's turn and a cost in Adrenaline. Being webbed
            // AND snared should be worse than either, the same way a bind and a haste
            // multiply instead of cancelling.
            let snared = if f.snared_turns > 0 { snare_mult } else { 1.0 };
            // A CATCH-UP SPRINT. The reward for five good blows is a rate, not a gauge grant:
            // the striker visibly runs down its own lane and arrives first, where a grant
            // would teleport its icon to the GO end and read as the bar having broken.
            let rate_mult = slowed_to
                * under_slow
                * boss_tempo.filter(|(b, _)| *b == i).map_or(1.0, |(_, quicker)| quicker)
                * snared
                * if f.surged { surge_mult } else { 1.0 }
                * if hastened { haste_mult } else { 1.0 }
                * if steadied { steady_mult } else { 1.0 }
                * if f.braced { brace_mult } else { 1.0 }
                * if f.fade.is_some() { fade_mult } else { 1.0 }
                * f.form.map_or(1.0, |f| forms::speed(&form_tune, f));
            f.gauge =
                (f.gauge + f.speed_stat as f64 * rate_mult * drag[i] / self.gauge_divisor).min(1.0);
        }

        self.turn_wind_ups(&mut events);
        self.land_late(&mut events);

        // 1b. Land any channeled casts that are due (independent of gauge).
        for i in 0..n {
            if self.ended {
                break;
            }
            let due = match self.fighters[i].channel {
                Some(w) if self.fighters[i].alive => self.tick_count >= w.lands_at,
                _ => false,
            };
            if due {
                let Some(w) = self.fighters[i].channel.take() else { continue };
                let upkeep = self.start_of_turn(i);
                if self.fighters[i].alive {
                    let mut res = match self.fighters[i].signals {
                        Some(lamp) => self.signal_strike(i, w.aim, lamp),
                        None => self.land_wind_up(i, w, &mut events),
                    };
                    self.spread_spores(i, w.aim, &mut res);
                    prepend_effects(&mut res, upkeep);
                    events.push(Event::Resolved(self.stamped(res)));
                } else if !upkeep.is_empty() {
                    // The channeler died to its own DoT at cast time — report
                    // the upkeep as an auto action so the client sees the KO.
                    events.push(Event::Resolved(self.upkeep_only(i, upkeep)));
                }
                self.check_terminal(&mut events);
            }
        }

        // 2. Resolve full gauges. Monsters act immediately; players get a window.
        for i in 0..n {
            if self.ended {
                break;
            }
            let (alive, full, awaiting, is_player) = {
                let f = &self.fighters[i];
                (
                    f.alive,
                    f.gauge >= 1.0,
                    f.awaiting,
                    f.kind == CombatantKind::Player,
                )
            };
            if !alive || !full {
                continue;
            }
            // PARALYSED: the gauge fills and the turn is spent standing there. Handled before
            // the turn is offered rather than by refusing the action, because being asked to
            // choose and then told no is worse than not being asked.
            if self.has(i, "paralyzed") {
                // A slim hope, on WILL — the attribute that already answers "how much of you
                // is yours". Rolled at the top of the held turn, so breaking it costs the turn
                // you broke it on rather than handing back a free action.
                let odds = (self.paralysis_break_base
                    + self.paralysis_break_per_wll * self.fighters[i].wll as f64)
                    .min(self.paralysis_break_cap);
                if self.next_rand_unit() < odds {
                    let broke = self.shake_off(i, &["paralyzed"]);
                    let mut res = self.skipped_turn(i, "broke_free");
                    res.effects.extend(broke);
                    self.fighters[i].awaiting = false;
                    events.push(Event::Resolved(self.stamped(res)));
                    self.check_terminal(&mut events);
                    continue;
                }
                let upkeep = self.start_of_turn(i);
                if !self.fighters[i].alive {
                    events.push(Event::Resolved(self.upkeep_only(i, upkeep)));
                    self.check_terminal(&mut events);
                    continue;
                }
                let mut res = self.skipped_turn(i, "paralyzed");
                prepend_effects(&mut res, upkeep);
                self.fighters[i].awaiting = false;
                self.reset_gauge(i);
                events.push(Event::Resolved(self.stamped(res)));
                self.check_terminal(&mut events);
                continue;
            }
            if self.fighters[i].past_striking() {
                if self.fighters[i].channel.is_none() {
                    self.fading_turn(i, &mut events);
                    self.check_terminal(&mut events);
                }
                continue;
            }
            // FRENZIED: control is taken away. It swings on its own, harder and wilder — the
            // player is not offered the choice, which IS the condition.
            if self.has(i, "frenzied") {
                let upkeep = self.start_of_turn(i);
                if !self.fighters[i].alive {
                    events.push(Event::Resolved(self.upkeep_only(i, upkeep)));
                    self.check_terminal(&mut events);
                    continue;
                }
                let foe = self.choose_target(i).0;
                let mut res = match foe {
                    Some(t) => {
                        let tid = self.fighters[t].combatant_id.clone();
                        self.resolve_attack(i, &tid, None)
                            .unwrap_or_else(|_| self.skipped_turn(i, "frenzied"))
                    }
                    None => self.skipped_turn(i, "frenzied"),
                };
                prepend_effects(&mut res, upkeep);
                self.fighters[i].awaiting = false;
                self.trial_note_turn(i, None, &mut res);
                events.push(Event::Resolved(self.stamped(res)));
                self.check_terminal(&mut events);
                continue;
            }
            if self.trial_taken(i) {
                self.sings_along(i);
                let upkeep = self.start_of_turn(i);
                if !self.fighters[i].alive {
                    events.push(Event::Resolved(self.upkeep_only(i, upkeep)));
                    self.check_terminal(&mut events);
                    continue;
                }
                let mut res = match self.trial_turned(i) {
                    Some(res) => res,
                    None => self.skipped_turn(i, "taken"),
                };
                prepend_effects(&mut res, upkeep);
                self.fighters[i].awaiting = false;
                events.push(Event::Resolved(self.stamped(res)));
                self.check_terminal(&mut events);
                continue;
            }
            if self.sways(i) {
                let upkeep = self.start_of_turn(i);
                let mut res = if self.fighters[i].alive { self.sway(i) } else { self.upkeep_only(i, Vec::new()) };
                prepend_effects(&mut res, upkeep);
                self.fighters[i].awaiting = false;
                events.push(Event::Resolved(self.stamped(res)));
                self.check_terminal(&mut events);
                continue;
            }
            if is_player {
                if !awaiting {
                    self.fighters[i].awaiting = true;
                    self.fighters[i].ready_tick = self.tick_count;
                    events.push(Event::TurnReady {
                        combatant_id: self.fighters[i].combatant_id.clone(),
                    });
                } else if self.tick_count.saturating_sub(self.fighters[i].ready_tick)
                    >= self.timeout_ticks
                {
                    // 15 s elapsed with no action. A Psyker keeps channeling (its
                    // Foci tick, no new op); everyone else auto-defends.
                    let upkeep = self.start_of_turn(i);
                    if !self.fighters[i].alive {
                        // The DoT upkeep killed them before the auto action.
                        events.push(Event::Resolved(self.upkeep_only(i, upkeep)));
                        self.check_terminal(&mut events);
                        continue;
                    }
                    let mut res = if self.fighters[i].focus_max > 0 {
                        // Auto-channel keeps each Focus firing at its own stored target.
                        self.resolve_psyker(i, None, None, None, true)
                    } else {
                        self.resolve_defend(i, None, true)
                    };
                    prepend_effects(&mut res, upkeep);
                    self.trial_note_turn(i, None, &mut res);
                    events.push(Event::Resolved(self.stamped(res)));
                    self.check_terminal(&mut events);
                }
            } else {
                // A channeling monster holds its cast; 1b lands it when due.
                if self.fighters[i].channel.is_some() {
                    continue;
                }
                // Monster AI (spec §2): upkeep, then filter the ability pool
                // and roll a weighted choice (or start a telegraphed channel).
                let upkeep = self.start_of_turn(i);
                if !self.fighters[i].alive {
                    // Died to its own DoT at turn start.
                    if !upkeep.is_empty() {
                        events.push(Event::Resolved(self.upkeep_only(i, upkeep)));
                    }
                    self.check_terminal(&mut events);
                    continue;
                }
                // `roll_dodge` reads the ATTACKER's `distracted`/`blinded` off
                // `active_actor`, and this was only ever set in `submit` — i.e. for a
                // PLAYER's action. So a creature's own swing never carried its state, and
                // the Explorer's Misdirection had never once made a creature miss. Its test
                // set `active_actor` by hand and asserted the arithmetic, so it passed while
                // the ability did nothing in a real fight.
                self.active_actor = Some(i);
                let taken = self.take_monster_turn(i, &mut events);
                self.active_actor = None;
                if let Some(mut res) = taken {
                    prepend_effects(&mut res, upkeep);
                    events.push(Event::Resolved(self.stamped(res)));
                }
                // A CREATURE'S turn can report something only the server can settle too —
                // `CR-11`'s call is the first one that does. `submit` drained this and
                // `tick` did not, so anything a creature pushed here was silently dropped;
                // the hazard predates the call (a monster-side `Stolen` would have gone the
                // same way) and it is drained on both paths now.
                events.extend(std::mem::take(&mut self.pending_events));
                self.check_terminal(&mut events);
            }
        }
        events.extend(std::mem::take(&mut self.pending_events));
        self.settle_trial(&mut events);
        self.show_trial();
        self.show_again();
        self.refresh_all_wire_statuses();
        events
    }

    /// Bring every fighter's cached wire-status list up to date, so this tick's
    /// `gauge_update` can serialize from it without rebuilding (see [`Self::gauge_views`]).
    ///
    /// The per-fighter signature check makes this a no-op unless something it reads
    /// actually moved, which is why it is safe to call on every path out of `tick` —
    /// including the opening grace, where nothing moves and the cache would otherwise
    /// still be the empty vector every `Fighter` is born with.
    fn refresh_all_wire_statuses(&mut self) {
        self.show_machines();
        let tick = self.tick_count;
        for f in &mut self.fighters {
            f.phased = f.phased_until > tick;
            f.refresh_wire_statuses();
        }
    }

    /// Resolve a player-submitted action. Returns the events or a rejection.
    pub fn submit(
        &mut self,
        actor_combatant_id: &str,
        action_id: Id,
        action: BattleActionKind,
        target_ids: Option<Vec<Id>>,
        skill_kind: Option<String>,
        item_id: Option<Id>,
    ) -> Result<Vec<Event>, Reject> {
        if self.ended {
            return Err(Reject::InvalidState("Battle has ended."));
        }
        let i = self.idx(actor_combatant_id).ok_or(Reject::NotFound)?;
        if self.fighters[i].kind != CombatantKind::Player || !self.fighters[i].alive {
            return Err(Reject::NotFound);
        }
        if self.seen_actions.contains(&action_id) {
            return Err(Reject::DuplicateAction);
        }
        // DREAD: you cannot bring yourself to go at the thing that frightened you — but you
        // are not removed from the fight. Defend, drink, mend yourself or an ally, even swing
        // at one: all still yours. Only what is aimed at an ENEMY is refused.
        let dreads = self.has(i, "dread");
        if dreads && self.goes_at_an_enemy(action, skill_kind.as_deref(), target_ids.as_deref()) {
            return Err(Reject::InvalidState("Too afraid to face it."));
        }
        // CONFUSED: the order you gave is not the order that happens. BOTH halves are rolled
        // — what you do and who you do it to — because a confusion that only mis-aims is a
        // targeting penalty, not a confusion. Applied here, at the one gate every player
        // action passes, so it covers skills and items and not just a swing.
        //
        // The player still gets to CHOOSE; the condition is that the choice does not hold.
        let scrambled = self.has(i, "confused");
        let (action, skill_kind, target_ids) = if scrambled {
            match self.scramble(i, action, skill_kind) {
                (a, k, t) if dreads && self.goes_at_an_enemy(a, k.as_deref(), t.as_deref()) => {
                    (BattleActionKind::Defend, None, None)
                }
                order => order,
            }
        } else {
            (action, skill_kind, target_ids)
        };
        if !self.fighters[i].awaiting || self.fighters[i].gauge < 1.0 {
            return Err(Reject::InvalidState("Actor gauge is not full."));
        }
        if action == BattleActionKind::Flee && self.encounter_class == EncounterClass::Gatekeeper {
            return Err(Reject::InvalidState(
                "There is no escape from this one!",
            ));
        }
        // EVERY refusal we can see coming happens HERE, before a single field moves — see
        // [`Self::precheck`] for what a refusal past this point used to cost the player.
        // A CONFUSED hero is exempt: it did not choose this action, and the scramble
        // deliberately falls back to a defend rather than an error (below).
        if !scrambled {
            self.precheck(
                i,
                action,
                skill_kind.as_deref(),
                item_id.as_deref(),
                target_ids.as_ref().and_then(|t| t.first()).map(|s| s.as_str()),
            )?;
        }
        self.seen_actions.insert(action_id.clone());
        self.aimed_at = target_ids.clone().unwrap_or_default();

        let mut events = Vec::new();
        // Start-of-turn upkeep (DoT tick, Regen heal, Barrier decay) fires
        // before the action — and can kill the actor outright (poison).
        let upkeep = self.start_of_turn(i);
        if !self.fighters[i].alive {
            events.push(Event::Resolved(self.upkeep_only(i, upkeep)));
            self.check_terminal(&mut events);
            return Ok(events);
        }
        // A Psyker channels: every turn its active Foci fire, then it casts/
        // reinforces/revokes one (encoded in skill_kind). Flee still works normally.
        let target = target_ids.as_ref().and_then(|t| t.first()).map(|s| s.as_str());
        let is_psyker = self.fighters[i].focus_max > 0;
        // AD-2: tell `apply_damage` which ability is landing, so combo primers and
        // payoffs resolve in one place instead of in every skill arm.
        self.active_skill = match action {
            BattleActionKind::Skill => skill_kind.clone(),
            _ => None,
        };
        self.active_actor = Some(i);
        let order = trial::Order {
            action,
            skill: skill_kind.as_deref(),
            item: item_id.as_deref(),
            target,
        };
        self.aims_at(target);
        let wakes = self.trial_wakes(i, &order).filter(|_| !scrambled);
        if wakes.is_some() {
            self.active_skill = None;
        }
        let shakes = self.spores_wake(i, &order).filter(|_| !scrambled);
        if shakes.is_some() {
            self.active_skill = None;
        }
        let mut res = if let Some(friend) = wakes.or(shakes) {
            let mut res = if is_psyker {
                self.resolve_psyker(i, None, None, Some(action_id), false)
            } else {
                self.fighters[i].defending = false;
                self.reset_gauge(i);
                let banked = self.gain_adrenaline(i);
                self.resolution(i, BattleActionKind::Attack, Some(action_id), banked)
            };
            res.effects.extend(if wakes.is_some() { self.trial_wake(friend) } else { self.strike_awake(friend) });
            self.last_damage_type = Some(self.fighters[i].basic_attack_type);
            res
        } else if is_psyker && action == BattleActionKind::Item {
            let held = self.tick_foci(i);
            let mut res = self.resolve_item(i, item_id.as_deref(), target, Some(action_id));
            prepend_effects(&mut res, held);
            res
        } else if is_psyker && action != BattleActionKind::Flee {
            let res = self.resolve_psyker(i, skill_kind.as_deref(), target, Some(action_id), false);
            if action == BattleActionKind::Defend {
                self.fighters[i].defending = true;
                self.fighters[i].braced = true;
            }
            res
        } else {
            match action {
                BattleActionKind::Attack => match target {
                    Some(t) => match self.resolve_attack(i, t, Some(action_id.clone())) {
                        Ok(r) => r,
                        Err(_) if scrambled => self.resolve_defend(i, Some(action_id), true),
                        Err(e) => return Err(e),
                    },
                    None if scrambled => self.resolve_defend(i, Some(action_id), true),
                    None => return Err(Reject::ValidationError("attack requires target_ids")),
                },
                BattleActionKind::Defend => self.resolve_defend(i, Some(action_id), false),
                BattleActionKind::Flee => self.resolve_flee(i, Some(action_id)),
                BattleActionKind::Skill => {
                    match self.resolve_skill(
                        i,
                        target,
                        skill_kind.as_deref(),
                        Some(action_id.clone()),
                    ) {
                        Ok(r) => r,
                        // A CONFUSED hero did not choose this. Refusing it would hand the
                        // player an error about an Adrenaline cost for a skill they never
                        // pressed, leave the turn unspent, and re-roll on the next attempt —
                        // so the flail becomes a swing that lands nowhere instead.
                        Err(_) if scrambled => self.resolve_defend(i, Some(action_id), true),
                        Err(e) => return Err(e),
                    }
                }
                // Inventory-backed: the game loop checks the run backpack before this
                // and spends one after (see `game.rs`'s Item handling).
                BattleActionKind::Item => {
                    self.resolve_item(i, item_id.as_deref(), target, Some(action_id))
                }
            }
        };
        self.active_skill = None;
        self.active_actor = None;
        self.aims_at(None);
        // Prepend the upkeep effects so the client sees Regen/Barrier before the action.
        prepend_effects(&mut res, upkeep);
        self.trial_note_turn(i, (!scrambled).then_some(order), &mut res);
        let fled = res.flee_success == Some(true);
        let skilled = action == BattleActionKind::Skill && res.action != BattleActionKind::Defend;
        let mut blows = self.struck_by(i, &res);
        // What a held Focus goes on doing is not another blow.
        if self.fighters[i].class_key == "psyker" {
            blows.retain(|t| self.aimed_at.contains(&self.fighters[*t].combatant_id) || self.fighters[*t].waits.is_none_or(|w| w.struck & (1 << i) == 0));
        }
        events.push(Event::Resolved(self.stamped(res)));
        // A resolver may have reported something only the server can settle (a
        // Shifter picking a pocket); hand it up alongside the resolution.
        events.extend(std::mem::take(&mut self.pending_events));
        if fled {
            self.ended = true;
            events.push(Event::Ended {
                outcome: BattleOutcome::Fled,
            });
        } else {
            if skilled {
                self.heat_boilers(&mut events);
            } else {
                self.cool_boilers();
            }
            self.aimed_at.clear();
            self.wait_on(i, &blows, &mut events);
            self.check_terminal(&mut events);
            self.settle_trial(&mut events);
            self.show_trial();
            self.show_again();
        }
        self.show_machines();
        self.refresh_all_wire_statuses();
        Ok(events)
    }

    // --- resolution helpers -------------------------------------------------

    /// Damage after defense and an optional defend stance. Structural formula;
    /// coefficients (`min_damage`, `defend_reduction`) are tunables.
    /// Damage after armour. Armour subtracts, but it can never absorb the whole
    /// blow: a hit always lands for at least `damage_floor_fraction` of the
    /// attacker's scaled attack. Defence grows about +1 per hero level while creature
    /// attack grows only with distance, so without that floor a levelled hero simply
    /// stops taking damage and the game never gets harder than its tutorial.
    /// How much its OWN rank weakens a fighter's physical blow.
    ///
    /// The back row's trade: stand back, take half, deal half. But a REACHING weapon loses
    /// nothing by standing back — that is what "ranged" means, and an archer who gave up
    /// half its damage for standing where archers stand would be a class with no reason to
    /// use its own weapon. So reach cancels the rank in BOTH directions: the target's rank
    /// does not protect them from it (`softened_by_rank`), and the shooter's own rank does
    /// not weaken it.
    ///
    /// One function for both call sites — `phys_atk` and the basic-attack path — because
    /// two copies of a rule is how this codebase has produced a wall that stopped creatures
    /// and not players, and a bow that reached in one crate and not the other.
    fn rank_attack_mult(&self, actor_i: usize, physical: bool) -> f64 {
        let f = &self.fighters[actor_i];
        if !physical || !f.back_row || f.reach {
            return 1.0;
        }
        self.back_row_attack_mult
    }

    /// The physical attack `actor_i` actually swings with, at `mult` of its own `atk`.
    ///
    /// **The back row's trade lives here.** Standing back halves what physical blows do to
    /// you (`apply_damage_reaching`) and halves what your own physical blows do in return.
    /// Without the second half the optimal formation was the whole party in the back rank
    /// for a flat 2x effective HP, and `handle_set_formation` has no rule against it —
    /// the trade IS the rule. A caster gives up nothing standing back because its damage
    /// is not physical, which is exactly why the back row is a caster's home.
    ///
    /// Every physical attack goes through here rather than reading `.atk` at the call
    /// site, because a call site that reads it directly is a swing nobody charged for.
    fn phys_atk(&self, actor_i: usize, mult: f64) -> i32 {
        let atk = self.fighters[actor_i].atk as f64;
        let row = self.rank_attack_mult(actor_i, true);
        (atk * mult * row).round() as i32
    }

    fn damage(&self, atk: i32, def: i32, target_defending: bool) -> i32 {
        let floor = (atk as f64) * self.damage_floor_fraction;
        let mut raw = ((atk - def) as f64).max(floor);
        if target_defending {
            raw *= 1.0 - self.defend_reduction;
        }
        (raw.round() as i32).max(self.min_damage)
    }

    /// Roll a critical hit for the attacker. Crit chance scales with the attacker's
    /// Dex (the Shifter's precision theme lands more), capped so it's never certain.
    /// Deterministic off the battle RNG, like [`Self::roll_dodge`].
    fn roll_crit(&mut self, actor_i: usize, target_i: usize) -> bool {
        let dex = self.fighters[actor_i].dex.max(0) as f64;
        let chance = (self.crit_chance_base + self.crit_chance_per_dex * dex)
            .min(self.crit_chance_cap)
            + self.eye_opens(target_i);
        chance > 0.0 && self.next_rand_unit() < chance
    }

    /// A blow of `whole`, as each hand lands it.
    fn hands(&self, actor_i: usize, whole: i32) -> Vec<i32> {
        if !self.fighters[actor_i].twin {
            return vec![whole];
        }
        let second = whole / 2;
        vec![whole - second, second.max(self.min_damage)]
    }

    fn other_hand(&mut self, target_i: usize) -> ResolvedEffect {
        self.plates_hit.clear();
        self.mark(target_i, OTHER_HAND)
    }

    /// A Shifter's blades on everyone in `targets`: all of them with one, then with the other.
    fn blades(&mut self, actor_i: usize, targets: &[usize], mult: f64, pierce: f64) -> Vec<ResolvedEffect> {
        let atk = self.phys_atk(actor_i, mult);
        let blows: Vec<(usize, Vec<i32>)> = targets
            .iter()
            .map(|&t| {
                let def = (self.fighters[t].def as f64 * (1.0 - pierce)).round() as i32;
                (t, self.hands(actor_i, self.damage(atk, def, self.fighters[t].defending)))
            })
            .collect();
        let mut effects = Vec::new();
        for hand in 0..blows.first().map_or(0, |(_, b)| b.len()) {
            let first = blows.iter().find(|(t, _)| self.fighters[*t].alive).map(|(t, _)| *t);
            let Some(first) = first else { break };
            if hand > 0 {
                effects.push(self.other_hand(first));
            }
            for (t, b) in &blows {
                if !self.fighters[*t].alive {
                    continue;
                }
                match self.roll_dodge(*t) {
                    Some(dodge) => effects.extend(dodge),
                    None => effects.extend(self.apply_damage(*t, b[hand])),
                }
            }
        }
        self.other_hand_combo = None;
        effects
    }

    fn resolve_attack(
        &mut self,
        actor_i: usize,
        target_id: &str,
        action_id: Option<Id>,
    ) -> Result<Resolution, Reject> {
        let target_i = match self.idx(target_id) {
            Some(t) if self.fighters[t].alive => t,
            // The target died between submit and resolve.
            _ => self.first_foe().ok_or(Reject::NotFound)?,
        };
        let attack_type = self.fighters[actor_i].basic_attack_type;
        // The back rank's trade, and this path can be exact about it: only a PHYSICAL
        // swing is weakened by standing back, so a hero whose weapon carries an elemental
        // `brand` (AD-3) keeps its full damage from the back row — which is a real reason
        // to want one. A RANGED weapon keeps its full damage there too, which is a better
        // one: see `rank_attack_mult`.
        let row = self.rank_attack_mult(actor_i, attack_type.is_physical());
        // CR-6: a minion fights above its weight while its leader lives, and below it
        // once the pack has routed.
        let atk = ((self.fighters[actor_i].atk as f64)
            * self.pack_attack_mult(actor_i)
            * row
            // A BRANDED weapon carries an element, so element power pays on a basic attack
            // too — otherwise "of the Furnace" would be a caster-only line.
            * self.element_amp(actor_i, attack_type))
            .round()
            .max(1.0) as i32;
        let def = self.fighters[target_i].def;
        let defending = self.fighters[target_i].defending;
        let whole = self.damage(atk, def, defending);
        let mut effects = Vec::new();
        for (hand, base) in self.hands(actor_i, whole).into_iter().enumerate() {
            if hand > 0 {
                if !self.fighters[target_i].alive {
                    break;
                }
                effects.push(self.other_hand(target_i));
            }
            if let Some(dodge) = self.roll_dodge(target_i) {
                effects.extend(dodge);
                continue;
            }
            // A crit multiplies the blow and tags the Damage effect so the client
            // pops "CRIT!".
            let crit = self.roll_crit(actor_i, target_i);
            let dmg = if crit { (base as f64 * self.crit_mult).round() as i32 } else { base };
            // Basic attacks are typed (class weapon flavour), so a monster's
            // elemental profile bends them — weak/resist/immune/absorb.
            let mut fx = self.apply_typed_damage(target_i, dmg, attack_type);
            if crit {
                if let Some(e) = fx.iter_mut().find(|e| matches!(e.kind, EffectKind::Damage)) {
                    e.status = Some("crit".to_string());
                }
            }
            effects.extend(fx);
        }
        // SWEEP: a lash takes the rest of the target's RANK, in the target's own GROUP.
        // One rank of one group — the intersection of the two structures an encounter
        // already has, rather than a third one beside them. The primary target is resolved
        // above like any other blow (it dodges, it crits); the rest of the rank takes a
        // reduced share and no crit, because a sweep is a wide blow rather than several
        // good ones.
        if self.fighters[actor_i].sweeps {
            let (group, rank) =
                (self.fighters[target_i].group_id, self.fighters[target_i].back_row);
            let rest: Vec<usize> = (0..self.fighters.len())
                .filter(|&i| {
                    i != target_i
                        && self.fighters[i].alive
                        && self.fighters[i].kind != CombatantKind::Player
                        && self.fighters[i].group_id == group
                        && self.fighters[i].back_row == rank
                })
                .collect();
            let share = ((atk as f64) * self.sweep_share).round().max(1.0) as i32;
            for t in rest {
                let d = self.damage(share, self.fighters[t].def, self.fighters[t].defending);
                effects.extend(self.apply_typed_damage(t, d, attack_type));
            }
        }
        // The Hunter banks Adrenaline on every basic attack (see `gain_adrenaline`).
        effects.extend(self.gain_adrenaline(actor_i));
        self.fighters[actor_i].defending = false;
        self.reset_gauge(actor_i);
        Ok(Resolution { ability: None, damage_type: None, callout_text: None,
            action_id,
            actor_id: self.fighters[actor_i].combatant_id.clone(),
            action: BattleActionKind::Attack,
            auto: false,
            flee_success: None,
            effects,
        })
    }

    /// Bank `hunter_adrenaline_per_attack` Adrenaline on a Hunter's basic attack,
    /// clamped to `adrenaline_max`. A no-op (empty effects) for every other class
    /// (`adrenaline_max == 0`). Reported as a StatusApplied so the client can react.
    fn gain_adrenaline(&mut self, actor_i: usize) -> Vec<ResolvedEffect> {
        let f = &mut self.fighters[actor_i];
        if f.adrenaline_max <= 0 {
            return Vec::new();
        }
        let before = f.adrenaline;
        f.adrenaline = (f.adrenaline + self.hunter_adrenaline_per_attack).min(f.adrenaline_max);
        if f.adrenaline == before {
            return Vec::new(); // already capped
        }
        vec![ResolvedEffect { modifier_flag: None,
            target_id: f.combatant_id.clone(),
            kind: EffectKind::StatusApplied,
            amount: Some(f.adrenaline),
            status: Some("adrenaline".to_string()),
            hp_after: f.hp,
        }]
    }

    /// The Adrenaline a Hunter row costs, or `None` if `skill` is not one of its rows.
    /// ONE table, read by both the resolver and [`Self::precheck`] — a second copy is a
    /// precheck that passes an action the resolver then refuses, which is the turn-eating
    /// case this whole path exists to prevent. Mirrors
    /// `meld_run::ability_effects::adrenaline_cost`, which is what the client greys rows
    /// against, and an upgrade costs what the row it replaced cost: the Hunter's rows get
    /// better, its Adrenaline economy does not change.
    fn hunter_skill_cost(&self, skill: &str) -> Option<i32> {
        Some(match skill {
            "power_strike" | "crushing_blow" => self.hunter_power_strike_cost,
            "second_wind" | "iron_lung" => self.hunter_second_wind_cost,
            "snare" | "pin_the_prey" => self.hunter_snare_cost,
            "frenzy" | "apex_predator" => self.hunter_frenzy_cost,
            _ => return None,
        })
    }

    /// Everything a submitted action can be refused for that is knowable WITHOUT touching
    /// a single field — run before `submit` mutates anything.
    ///
    /// ⚠️ **A REFUSAL USED TO COST THE PLAYER A TURN AND A POISON TICK.** `submit` recorded
    /// the `action_id` as seen and ran `start_of_turn` (the DoT tick, the Regen heal, the
    /// Barrier decay) and only *then* resolved — so a rejected action ticked the venom,
    /// decayed the Barrier and threw those events away with the `return Err`, leaving the
    /// client's HP and Barrier wrong; burned the `action_id`, so the same order re-sent came
    /// back `DuplicateAction`; and left the hero `awaiting` with a full gauge, which the
    /// client had already dropped from its `ready` set — so the hero could not be commanded
    /// again until the 15 s auto-defend spent its turn for it. Pressing Second Wind one
    /// Adrenaline short read, correctly, as the ability locking the hero out of the fight.
    ///
    /// The per-resolver checks stay exactly where they are and stay authoritative; this pass
    /// only guarantees the refusals a PLAYER actually hits are free. Anything here must be
    /// side-effect-free (`&self`) and must agree with the resolver, or it is worse than
    /// nothing — hence [`Self::hunter_skill_cost`] being one table.
    fn precheck(
        &self,
        i: usize,
        action: BattleActionKind,
        skill_kind: Option<&str>,
        item: Option<&str>,
        target: Option<&str>,
    ) -> Result<(), Reject> {
        if self.trial_taken(i) && action != BattleActionKind::Flee {
            return Err(Reject::InvalidState("Lost in the song."));
        }
        if self.fighters[i].spored > 0 && self.others_can_answer(i) && action != BattleActionKind::Flee {
            return Err(Reject::InvalidState("Full of spores."));
        }
        if action == BattleActionKind::Attack && target.is_none() {
            return Err(Reject::ValidationError("attack requires target_ids"));
        }
        if action == BattleActionKind::Item {
            return self.item_refused(i, item);
        }
        if action != BattleActionKind::Skill {
            return Ok(());
        }
        // A Psyker's `skill_kind` is an OP (`cast:<kind>`), not an ability key, and it is
        // resolved by its own path — the checks below would read the whole op as a key.
        if self.fighters[i].focus_max > 0 {
            return Ok(());
        }
        let Some(key) = skill_kind else {
            return Ok(());
        };
        if !self.owns_skill(i, key) {
            return Err(Reject::ValidationError("not this hero's skill"));
        }
        if !meld_proto::skills::is_unlocked(key, self.fighters[i].level) {
            return Err(Reject::ValidationError("skill not unlocked at this level"));
        }
        if meld_proto::skills::is_once_per_battle(key)
            && self.fighters[i].once_spent.iter().any(|s| s == key)
        {
            return Err(Reject::ValidationError("already used this battle"));
        }
        if meld_proto::skills::skill_owner(key) == Some("hunter") {
            match self.hunter_skill_cost(key) {
                None => return Err(Reject::ValidationError("unknown hunter skill")),
                Some(cost) if self.fighters[i].adrenaline < cost => {
                    return Err(Reject::ValidationError("not enough adrenaline"))
                }
                Some(_) => {}
            }
        }
        Ok(())
    }

    fn item_refused(&self, i: usize, item: Option<&str>) -> Result<(), Reject> {
        let Some(def) = item.and_then(meld_proto::consumables::consumable) else {
            return Ok(());
        };
        let holder = meld_proto::equipment::class_from_key(&self.fighters[i].class_key);
        if def.only_class.is_some_and(|only| holder != Some(only)) {
            return Err(Reject::ValidationError("this hero cannot use that"));
        }
        if def.effect == meld_proto::consumables::ConsumableEffect::Revive && self.fallen_hero(None).is_none() {
            return Err(Reject::InvalidState("Nobody has fallen."));
        }
        Ok(())
    }

    /// The fallen hero `target_id` names, or else the first one down.
    fn fallen_hero(&self, target_id: Option<&str>) -> Option<usize> {
        let down = |t: &usize| !self.fighters[*t].alive && self.fighters[*t].kind == CombatantKind::Player;
        target_id.and_then(|t| self.idx(t)).filter(down).or_else(|| (0..self.fighters.len()).find(down))
    }

    /// A key the registry does not know is not refused here: it falls through to "unknown
    /// skill" in the resolver, which says more.
    fn owns_skill(&self, i: usize, key: &str) -> bool {
        meld_proto::skills::skill_owner(key).is_none_or(|owner| owner == self.fighters[i].class_key)
    }

    /// Is this combatant sitting on a full gauge waiting to be told what to do? The one
    /// question the game loop has to ask after refusing an action, so it can hand the turn
    /// back (`battle.turn_ready`) instead of leaving the hero uncommandable.
    pub fn awaiting_turn(&self, combatant_id: &str) -> bool {
        self.idx(combatant_id)
            .map(|i| {
                let f = &self.fighters[i];
                f.alive && f.awaiting && f.gauge >= 1.0
            })
            .unwrap_or(false)
    }

    /// Resolve a Explorer Adrenaline spender. EVERY Explorer skill spends banked
    /// Adrenaline and is rejected unless the cost is met (the client also greys
    /// unaffordable rows). `second_wind` is a self-heal; `power_strike`/`snare`/
    /// `frenzy` strike an enemy (Snare also drains the target's ATB gauge).
    fn resolve_hunter(
        &mut self,
        actor_i: usize,
        skill: &str,
        target_id: Option<&str>,
        action_id: Option<Id>,
    ) -> Result<Resolution, Reject> {
        let Some(cost) = self.hunter_skill_cost(skill) else {
            return Err(Reject::ValidationError("unknown hunter skill"));
        };
        if self.fighters[actor_i].adrenaline < cost {
            return Err(Reject::ValidationError("not enough adrenaline"));
        }
        // Second Wind → Iron Lung are self-heals — no target, spend and mend. Iron Lung
        // heals harder and leaves Regen behind, which is the whole upgrade: the Hunter
        // stops needing to spend a second turn on itself.
        if matches!(skill, "second_wind" | "iron_lung") {
            self.fighters[actor_i].adrenaline -= cost;
            let lung = skill == "iron_lung";
            let fraction =
                if lung { self.hunter_iron_lung_heal_fraction } else { self.skill_heal_fraction };
            let raw = ((self.fighters[actor_i].max_hp as f64) * fraction).round() as i32;
            let mut effects = self.apply_heal(actor_i, raw);
            if lung {
                let fx = self.grant_regen(actor_i, self.hunter_iron_lung_regen_fraction);
                effects.extend(fx);
            }
            self.fighters[actor_i].defending = false;
            self.reset_gauge(actor_i);
            return Ok(self.resolution(actor_i, BattleActionKind::Skill, action_id, effects));
        }
        // Apex Predator is Frenzy turned on the whole pack — the one Hunter row that
        // does not pick a target, so it resolves before the single-target path below.
        if matches!(skill, "apex_predator" | "pin_the_prey") {
            self.fighters[actor_i].adrenaline -= cost;
            let pin = skill == "pin_the_prey";
            let (mult, drain) = if pin {
                (self.pin_the_prey_mult, self.pin_the_prey_drain)
            } else {
                (self.hunter_apex_mult, 0.0)
            };
            let enemies: Vec<usize> = self
                .fighters
                .iter()
                .enumerate()
                .filter(|(_, f)| f.alive && f.kind != CombatantKind::Player)
                .map(|(i, _)| i)
                .collect();
            let mut effects = Vec::new();
            for t in enemies {
                let scaled = self.phys_atk(actor_i, mult);
                let dmg = self.damage(scaled, self.fighters[t].def, self.fighters[t].defending);
                effects.extend(self.apply_damage(t, dmg));
                if drain > 0.0 && self.fighters[t].alive {
                    self.deny_gauge(t, Some(drain));
                    effects.push(self.apply_snare(t));
                }
            }
            self.fighters[actor_i].defending = false;
            self.reset_gauge(actor_i);
            return Ok(self.resolution(actor_i, BattleActionKind::Skill, action_id, effects));
        }
        // Enemy strikes. Power Strike reuses the generic heavy-hit multiplier.
        let (mult, drain) = match skill {
            "power_strike" => (self.skill_power_mult, 0.0),
            "crushing_blow" => (self.hunter_crushing_blow_mult, 0.0),
            "snare" => (self.explorer_snare_mult, self.explorer_snare_drain),
            "frenzy" => (self.explorer_frenzy_mult, 0.0),
            _ => unreachable!("cost match already rejected other skills"),
        };
        let target = target_id.ok_or(Reject::ValidationError("skill requires a target"))?;
        let target_i = match self.idx(target) {
            Some(t) if self.fighters[t].alive => t,
            _ => self.first_foe().ok_or(Reject::NotFound)?,
        };
        // Spend the banked Adrenaline (reflected in wire statuses on the next snapshot).
        self.fighters[actor_i].adrenaline -= cost;
        let scaled_atk = self.phys_atk(actor_i, mult);
        let def = self.fighters[target_i].def;
        let defending = self.fighters[target_i].defending;
        let mut effects = match self.roll_dodge(target_i) {
            Some(dodge) => dodge,
            None => self.apply_damage(target_i, self.damage(scaled_atk, def, defending)),
        };
        if drain > 0.0 && self.fighters[target_i].alive {
            self.deny_gauge(target_i, Some(drain));
            effects.push(self.apply_snare(target_i));
        }
        self.fighters[actor_i].defending = false;
        self.reset_gauge(actor_i);
        Ok(self.resolution(actor_i, BattleActionKind::Skill, action_id, effects))
    }


    /// Resolve an Explorer ability. The order maps and anchors rather than kills, so
    /// its kit keeps the party *moving* (gauge) and *standing* (Barrier/Regen) — a
    /// different axis from the Hunter's burst and the Resonant's healing.
    ///
    /// - `trailblaze`      — Walker (L1): a plain strike, no resource to spend.
    /// - `field_dressing`  — Traveler (L2): a modest heal for an ally, or yourself.
    /// - `misdirection`    — Scout: damage, an ATB-gauge steal, and DISTRACTS the creature:
    ///   it swings wide at whoever it attacks, and the party can leave more easily.
    /// - `stable_ground`   — Pioneer: Barrier for the whole party. Deliberately NOT an
    ///   Anchor: an Anchor is the setting's load-bearing artifact, takes three orders to
    ///   make, and only an Explorer of Serin may set one (docs/lore/factions.md).
    /// - `safe_passage`    — Discoverer (L13): Regen for the whole party.
    /// - `a_world_known`   — Globemaster (L17): fill every living ally's gauge.
    fn resolve_explorer_kit(
        &mut self,
        actor_i: usize,
        skill: &str,
        target_id: Option<&str>,
        action_id: Option<Id>,
    ) -> Result<Resolution, Reject> {
        let living_allies = |b: &Self| -> Vec<usize> {
            b.fighters
                .iter()
                .enumerate()
                .filter(|(_, f)| f.alive && f.kind == CombatantKind::Player)
                .map(|(i, _)| i)
                .collect()
        };
        let mut effects = Vec::new();
        match skill {
            "field_dressing" => {
                // Aim at the chosen ally, else the most wounded — the classic default.
                let t = self
                    .ally_target(target_id)
                    .unwrap_or_else(|| self.most_wounded_ally(actor_i));
                let raw = ((self.fighters[t].max_hp as f64)
                    * self.explorer_field_dressing_fraction)
                    .round() as i32;
                effects.extend(self.apply_heal(t, raw));
            }
            "stable_ground" => {
                for a in living_allies(self) {
                    effects.extend(self.grant_barrier(a, self.explorer_stable_ground_plates));
                }
            }
            "safe_passage" => {
                // The Guides get people THROUGH the Meld untouched; they do not patch them
                // up on the far side. So this is party-wide Evasion, not Regen — it shares
                // the Shifter's Flicker pool, so it decays per turn the same way and adds
                // to each hero's own Dex dodge.
                for a in living_allies(self) {
                    let fx = self.grant_evasion(a, self.explorer_safe_passage_evasion);
                    effects.extend(fx);
                }
            }
            "a_world_known" => {
                // A real HASTE: for its window every ally's gauge fills faster. This used
                // to be a flat one-off gauge nudge, which is the same shape as `Now` and
                // made two rungs of the ladder read as one idea told twice.
                let ticks = self.explorer_haste_ticks;
                for a in living_allies(self) {
                    let fx = self.apply_timed(a, HASTE_STATUS, ticks);
                    effects.push(fx);
                }
            }
            "the_world_entire" => {
                // Both halves of the class's tempo ladder in one turn: every enemy blazed
                // (so the party's damage is up against ALL of them, not one) and every
                // ally hastened. Marking through `apply_timed` is what makes it stack
                // with a plain Trailblaze by extending rather than doubling.
                let ticks = self.explorer_world_entire_mark_ticks;
                let enemies: Vec<usize> = self
                    .fighters
                    .iter()
                    .enumerate()
                    .filter(|(_, f)| f.alive && f.kind != CombatantKind::Player)
                    .map(|(i, _)| i)
                    .collect();
                for t in enemies {
                    let fx = self.apply_timed(t, Self::MARK_STATUS, ticks);
                    effects.push(fx);
                }
                let haste = self.explorer_world_entire_haste_ticks;
                for a in living_allies(self) {
                    let fx = self.apply_timed(a, HASTE_STATUS, haste);
                    effects.push(fx);
                }
            }
            "now" => {
                // The Globemaster's one call per fight: not faster — NOW. Every living ally
                // acts immediately. Once per battle, which is what keeps it a decision
                // about a single moment instead of a rotation.
                for a in living_allies(self) {
                    if a == actor_i {
                        continue; // the caster's own gauge resets below, as always
                    }
                    self.fighters[a].gauge = 1.0;
                    effects.push(ResolvedEffect {
                        modifier_flag: None,
                        target_id: self.fighters[a].combatant_id.clone(),
                        kind: EffectKind::StatusApplied,
                        amount: None,
                        status: Some("now".to_string()),
                        hp_after: self.fighters[a].hp,
                    });
                }
            }
            "trailblaze" | "misdirection" => {
                let (mult, drain) = if skill == "misdirection" {
                    (self.explorer_read_ground_mult, self.explorer_read_ground_drain)
                } else {
                    (self.explorer_trailblaze_mult, 0.0)
                };
                let target = target_id.ok_or(Reject::ValidationError("skill requires a target"))?;
                let target_i = match self.idx(target) {
                    Some(t) if self.fighters[t].alive => t,
                    _ => self.first_foe().ok_or(Reject::NotFound)?,
                };
                let scaled_atk = self.phys_atk(actor_i, mult);
                let def = self.fighters[target_i].def;
                let defending = self.fighters[target_i].defending;
                effects = match self.roll_dodge(target_i) {
                    Some(dodge) => dodge,
                    None => self.apply_damage(target_i, self.damage(scaled_atk, def, defending)),
                };
                // Trailblaze blazes what it hits: the order's opener buys the PARTY a
                // window, which is the whole reason to press it over a basic Attack.
                if skill == "trailblaze" && self.fighters[target_i].alive {
                    let fx = self.apply_mark(target_i);
                    effects.push(fx);
                }
                // Misdirection distracts it: it swings wide at whoever it attacks, and a party it
                // has lost track of finds it easier to walk away (see `flee_chance`).
                if skill == "misdirection" && self.fighters[target_i].alive {
                    let ticks = self.explorer_misdirection_ticks;
                    let fx = self.apply_timed(target_i, Self::DISTRACT_STATUS, ticks);
                    effects.push(fx);
                }
                if drain > 0.0 && self.fighters[target_i].alive {
                    self.deny_gauge(target_i, Some(drain));
                    effects.push(ResolvedEffect {
                        modifier_flag: None,
                        target_id: self.fighters[target_i].combatant_id.clone(),
                        kind: EffectKind::StatusApplied,
                        amount: None,
                        status: Some("slowed".to_string()),
                        hp_after: self.fighters[target_i].hp,
                    });
                }
            }
            _ => return Err(Reject::ValidationError("unknown explorer skill")),
        }
        self.fighters[actor_i].defending = false;
        self.reset_gauge(actor_i);
        Ok(self.resolution(actor_i, BattleActionKind::Skill, action_id, effects))
    }

    /// The Foundry Smithwright's kit (MS-1). A working smith on the line: heavy staggering
    /// blows, shielding for the party, and one buff that makes somebody ELSE hit harder.
    /// Nothing here costs a resource — the class pays in tempo, since its own turn is
    /// slow and it spends turns propping others up.
    fn resolve_smithwright(
        &mut self,
        actor_i: usize,
        skill: &str,
        target_id: Option<&str>,
        action_id: Option<Id>,
    ) -> Result<Resolution, Reject> {
        let living_allies = |b: &Self| -> Vec<usize> {
            b.fighters
                .iter()
                .enumerate()
                .filter(|(_, f)| f.alive && f.kind == CombatantKind::Player)
                .map(|(i, _)| i)
                .collect()
        };
        let mut effects = Vec::new();
        match skill {
            "quench" => {
                effects.extend(self.grant_barrier(actor_i, self.smith.quench_plates));
            }
            "bulwark" => {
                for a in living_allies(self) {
                    effects.extend(self.grant_barrier(a, self.smith.bulwark_plates));
                }
            }
            "tempering_blow" => {
                // The work, not the foe: an ally's attack for the rest of the fight.
                let t = self
                    .ally_target(target_id)
                    .unwrap_or_else(|| self.most_wounded_ally(actor_i));
                let fx = self.grant_atk(t, self.smith.temper_atk_fraction);
                effects.extend(fx);
            }
            "one_true_forge" => {
                for a in living_allies(self) {
                    let heal = ((self.fighters[a].max_hp as f64)
                        * self.smith.forge_heal_fraction)
                        .round() as i32;
                    effects.extend(self.apply_heal(a, heal));
                    effects.extend(self.grant_barrier(a, self.smith.forge_plates));
                }
            }
            "anvil_chorus" | "great_work" => {
                // The Foundry's capstones both work on the party's own numbers rather
                // than on the enemy. The attack bonus is permanent for the fight, like
                // Tempering Blow's, which is what makes either worth a turn early.
                let great = skill == "great_work";
                let share =
                    if great { self.smith.great_work_atk_fraction } else { self.smith.chorus_atk_fraction };
                for a in living_allies(self) {
                    if great {
                        let heal = ((self.fighters[a].max_hp as f64)
                            * self.smith.great_work_heal_fraction)
                            .round() as i32;
                        effects.extend(self.apply_heal(a, heal));
                        effects.extend(self.grant_barrier(a, self.smith.great_work_plates));
                    }
                    let fx = self.grant_atk(a, share);
                    effects.extend(fx);
                }
            }
            "slag_spray" => {
                // Molten waste: armour is no help, so this ignores def entirely.
                let atk = self.fighters[actor_i].atk;
                let enemies: Vec<usize> = self
                    .fighters
                    .iter()
                    .enumerate()
                    .filter(|(_, f)| f.alive && f.kind != CombatantKind::Player)
                    .map(|(i, _)| i)
                    .collect();
                for t in enemies {
                    let dmg = (atk as f64 * self.smith.slag_mult).round().max(1.0) as i32;
                    effects.extend(self.apply_damage(t, dmg));
                }
            }
            "hammer_fall" => {
                let target = target_id.ok_or(Reject::ValidationError("skill requires a target"))?;
                let target_i = match self.idx(target) {
                    Some(t) if self.fighters[t].alive => t,
                    _ => self.first_foe().ok_or(Reject::NotFound)?,
                };
                let scaled =
                    (self.fighters[actor_i].atk as f64 * self.smith.hammer_mult).round() as i32;
                let def = self.fighters[target_i].def;
                let defending = self.fighters[target_i].defending;
                effects = match self.roll_dodge(target_i) {
                    Some(dodge) => dodge,
                    None => self.apply_damage(target_i, self.damage(scaled, def, defending)),
                };
                // Dropped iron staggers: the blow costs the target part of its turn.
                if self.fighters[target_i].alive {
                    self.deny_gauge(target_i, Some(self.smith.hammer_gauge_drain));
                    effects.push(ResolvedEffect {
                        modifier_flag: None,
                        target_id: self.fighters[target_i].combatant_id.clone(),
                        kind: EffectKind::StatusApplied,
                        amount: None,
                        status: Some("staggered".to_string()),
                        hp_after: self.fighters[target_i].hp,
                    });
                }
            }
            _ => return Err(Reject::ValidationError("unknown smithwright skill")),
        }
        self.fighters[actor_i].defending = false;
        self.reset_gauge(actor_i);
        Ok(self.resolution(actor_i, BattleActionKind::Skill, action_id, effects))
    }

    /// The Open Flower Keeper's kit (MS-1). A mender: two of these do damage at all, and
    /// both of those buy time rather than kills. Everything else keeps the party upright.
    fn resolve_keeper(
        &mut self,
        actor_i: usize,
        skill: &str,
        target_id: Option<&str>,
        action_id: Option<Id>,
    ) -> Result<Resolution, Reject> {
        let living_allies = |b: &Self| -> Vec<usize> {
            b.fighters
                .iter()
                .enumerate()
                .filter(|(_, f)| f.alive && f.kind == CombatantKind::Player)
                .map(|(i, _)| i)
                .collect()
        };
        let mut effects = Vec::new();
        match skill {
            "poultice" => {
                let t = self
                    .ally_target(target_id)
                    .unwrap_or_else(|| self.most_wounded_ally(actor_i));
                let heal = self.scaled_to(t, self.keeper.poultice_heal_fraction);
                effects.extend(self.apply_heal(t, heal));
                let fx = self.grant_regen(t, self.keeper.poultice_regen_fraction);
                effects.extend(fx);
                // A poultice DRAWS THE POISON OUT — and afflictions no longer wear off, so
                // the earliest mender row in the game has to be able to lift one or a party
                // that catches something at level 5 simply carries it.
                let cured = self.cure(t, meld_proto::statuses::Family::Venom);
                effects.extend(cured);
            }
            "bloomfield" => {
                for a in living_allies(self) {
                    let fx = self.grant_regen(a, self.keeper.bloomfield_regen_fraction);
                    effects.extend(fx);
                }
            }
            "vital_draught" => {
                let t = self
                    .ally_target(target_id)
                    .unwrap_or_else(|| self.most_wounded_ally(actor_i));
                effects.extend(self.grant_barrier(t, self.keeper.draught_plates));
                let fx = self.grant_regen(t, self.keeper.draught_regen_fraction);
                effects.extend(fx);
            }
            "terras_gift" => {
                // The Open Flower's idea is growth and REBIRTH, so its rung-50 party row is
                // where the order's revive lives — reachable, unlike a level-255 capstone.
                let fallen: Vec<usize> = self
                    .fighters
                    .iter()
                    .enumerate()
                    .filter(|(_, f)| f.kind == CombatantKind::Player && !f.alive)
                    .map(|(i, _)| i)
                    .collect();
                for a in fallen {
                    let frac = self.keeper_terras_gift_revive_fraction;
                    let fx = self.raise_fallen(a, frac);
                    effects.extend(fx);
                }
                for a in living_allies(self) {
                    let heal = self.scaled_to(a, self.keeper.gift_heal_fraction);
                    effects.extend(self.apply_heal(a, heal));
                    effects.extend(self.grant_barrier(a, self.keeper.gift_plates));
                    if a != actor_i {
                        self.fighters[a].gauge =
                            (self.fighters[a].gauge + self.keeper.gift_gauge).min(1.0);
                    }
                }
            }
            "world_tree" => {
                for a in living_allies(self) {
                    let heal = self.scaled_to(a, self.keeper.world_tree_heal_fraction);
                    effects.extend(self.apply_heal(a, heal));
                    effects.extend(self.grant_barrier(a, self.keeper.world_tree_plates));
                    let fx = self.grant_regen(a, self.keeper.world_tree_regen_fraction);
                    effects.extend(fx);
                }
            }
            "thorn_grove" => {
                // The order's ONLY all-enemy answer, and it is priced as control: the
                // drain is the point, the damage is what comes with it. Rides Mnd like
                // the rest of the kit — the staff is a pestle, not a sword.
                let power = self.fighters[actor_i].spell_power.max(1);
                let enemies: Vec<usize> = self
                    .fighters
                    .iter()
                    .enumerate()
                    .filter(|(_, f)| f.alive && f.kind != CombatantKind::Player)
                    .map(|(i, _)| i)
                    .collect();
                for t in enemies {
                    let scaled = (power as f64 * self.keeper.thorn_grove_mult).round() as i32;
                    // MIND, like the Psyker's Foci, because the comment above is the design:
                    // it rides Mnd and the staff is a pestle. Routed physically it answered
                    // `def` instead of `ward` and — once creatures had ranks — was halved
                    // against an enemy back rank, which is the one thing a caster is
                    // supposed to be immune to.
                    effects.extend(self.apply_ability_damage(
                        t,
                        scaled.max(self.min_damage),
                        DamageType::Mind,
                    ));
                    if self.fighters[t].alive {
                        self.deny_gauge(t, Some(self.keeper.thorn_grove_gauge_drain));
                        effects.push(ResolvedEffect {
                            modifier_flag: None,
                            target_id: self.fighters[t].combatant_id.clone(),
                            kind: EffectKind::StatusApplied,
                            amount: None,
                            status: Some("slowed".to_string()),
                            hp_after: self.fighters[t].hp,
                        });
                    }
                }
            }
            "thornlash" | "root_snare" => {
                let (mult, drain) = if skill == "root_snare" {
                    (self.keeper.root_snare_mult, self.keeper.root_snare_gauge_drain)
                } else {
                    (self.keeper.thornlash_mult, self.keeper.thornlash_gauge_drain)
                };
                let target = target_id.ok_or(Reject::ValidationError("skill requires a target"))?;
                let target_i = match self.idx(target) {
                    Some(t) if self.fighters[t].alive => t,
                    _ => self.first_foe().ok_or(Reject::NotFound)?,
                };
                // A Keeper's damage rides Mnd, like every other kit that is really
                // medicine: the staff is a pestle, not a sword.
                let power = self.fighters[actor_i].spell_power.max(1);
                let scaled = (power as f64 * mult).round() as i32;
                effects = match self.roll_dodge(target_i) {
                    Some(dodge) => dodge,
                    None => self.apply_ability_damage(
                        target_i,
                        scaled.max(self.min_damage),
                        DamageType::Mind,
                    ),
                };
                if drain > 0.0 && self.fighters[target_i].alive {
                    self.deny_gauge(target_i, Some(drain));
                    effects.push(ResolvedEffect {
                        modifier_flag: None,
                        target_id: self.fighters[target_i].combatant_id.clone(),
                        kind: EffectKind::StatusApplied,
                        amount: None,
                        status: Some("rooted".to_string()),
                        hp_after: self.fighters[target_i].hp,
                    });
                }
            }
            _ => return Err(Reject::ValidationError("unknown keeper skill")),
        }
        self.fighters[actor_i].defending = false;
        self.reset_gauge(actor_i);
        Ok(self.resolution(actor_i, BattleActionKind::Skill, action_id, effects))
    }

    /// **The Order of the Iron Hull** — the monk order whose art is the Doctrine of
    /// Equilibrium: every action demands a counter-balance, so every row here answers a
    /// blow's momentum rather than simply out-hitting it.
    ///
    /// It is deliberately NOT a second Phoenix Guard. The Guard stands still and absorbs;
    /// this order rides, roots and returns — which is why every damage multiplier here sits
    /// *below* the Guard's equivalent and is paid back in tempo (a stagger, a drain, a
    /// Barrier). An order that also won the damage comparison would leave the Guard with no
    /// reason to exist.
    ///
    /// ⚠️ The acoustic half (`resonant_wake`, `toll_of_the_deep`) lands as **Ethereal**, not
    /// as a physical type. That is the class's whole structural trade: a melee order with no
    /// armour, which in exchange owns the only sound-shaped damage in the game and therefore
    /// the only martial answer to a back rank that is not a bow. It is NOT
    /// `DamageType::None` — that bypasses the modifier map entirely and is TRUE damage,
    /// which three classes dealt by accident for a whole release.
    fn resolve_iron_hull(
        &mut self,
        actor_i: usize,
        skill: &str,
        target_id: Option<&str>,
        action_id: Option<Id>,
    ) -> Result<Resolution, Reject> {
        // Sea-Legs — ride the swell. Self-cast, no target.
        if skill == "sea_legs" {
            let effects = self.grant_evasion(actor_i, self.iron_hull_sea_legs_evasion);
            self.fighters[actor_i].defending = false;
            self.reset_gauge(actor_i);
            return Ok(self.resolution(actor_i, BattleActionKind::Skill, action_id, effects));
        }
        // Structural Rooting — root to the deck and take the world's momentum through your
        // bones. Root over reach: the Barrier is above the Guard's self-cast because this
        // order is giving up its mobility for it.
        if skill == "structural_rooting" {
            let effects = self.grant_barrier(actor_i, self.iron_hull_rooting_plates);
            self.fighters[actor_i].defending = false;
            self.reset_gauge(actor_i);
            return Ok(self.resolution(actor_i, BattleActionKind::Skill, action_id, effects));
        }
        // Hull Resonance — the encoded hum through the ship's skeleton, and the whole party
        // braces to it. A FRACTION of each ally's own max HP, like every party-wide grant:
        // a flat number is a third of a hero at level 1 and a rounding error at 100.
        if skill == "hull_resonance" {
            let allies = self.living_allies();
            let mut effects = Vec::new();
            for a in allies {
                effects.extend(self.grant_barrier(a, self.iron_hull_resonance_plates));
            }
            self.fighters[actor_i].defending = false;
            self.reset_gauge(actor_i);
            return Ok(self.resolution(actor_i, BattleActionKind::Skill, action_id, effects));
        }
        // THE ACOUSTIC HALF. The Resonant Wake deters, the bell ends things — both reach
        // every enemy as Ethereal, so a back rank is no protection from either.
        if matches!(skill, "resonant_wake" | "toll_of_the_deep") {
            let toll = skill == "toll_of_the_deep";
            let mult = if toll { self.iron_hull_toll_mult } else { self.iron_hull_wake_mult };
            let atk = self.fighters[actor_i].atk;
            let raw = ((atk as f64) * mult).round() as i32;
            let mut effects = Vec::new();
            for t in self.living_enemies() {
                effects.extend(self.apply_ability_damage(t, raw, DamageType::Ethereal));
                // The Wake DRAGS on what it deafens; the bell is damage and the party's
                // brace, so it does not also deny — a capstone that did everything would
                // make the rest of the ladder decoration.
                if !toll && self.fighters[t].alive && self.deny_gauge(t, Some(self.iron_hull_wake_drain))
                {
                    effects.push(ResolvedEffect {
                        modifier_flag: None,
                        target_id: self.fighters[t].combatant_id.clone(),
                        kind: EffectKind::StatusApplied,
                        amount: None,
                        status: Some("slowed".to_string()),
                        hp_after: self.fighters[t].hp,
                    });
                }
            }
            if toll {
                for a in self.living_allies() {
                    effects.extend(self.grant_barrier(a, self.iron_hull_toll_plates));
                }
            }
            self.fighters[actor_i].defending = false;
            self.reset_gauge(actor_i);
            return Ok(self.resolution(actor_i, BattleActionKind::Skill, action_id, effects));
        }
        // Single-target blunt work: Oar-Fighter, Swell-Step (damage + the tempo taken with
        // it) and Kinetic Shock (heavy, and it takes the turn outright).
        let (mult, drain) = match skill {
            "swell_step" => (self.iron_hull_swell_mult, Some(self.iron_hull_swell_drain)),
            "kinetic_shock" => (self.iron_hull_shock_mult, Some(0.0)),
            _ => (self.iron_hull_oar_mult, None),
        };
        let target = target_id.ok_or(Reject::ValidationError("skill requires a target"))?;
        let target_i = match self.idx(target) {
            Some(t) if self.fighters[t].alive => t,
            _ => self.first_foe().ok_or(Reject::NotFound)?,
        };
        let scaled_atk = self.phys_atk(actor_i, mult);
        let def = self.fighters[target_i].def;
        let defending = self.fighters[target_i].defending;
        let mut effects = match self.roll_dodge(target_i) {
            Some(dodge) => dodge,
            None => self.apply_damage(target_i, self.damage(scaled_atk, def, defending)),
        };
        if let Some(amount) = drain {
            if self.fighters[target_i].alive {
                // Kinetic Shock takes the turn OUTRIGHT (`None`); Swell-Step takes a share.
                let knocked = if amount <= 0.0 {
                    self.deny_gauge(target_i, None)
                } else {
                    self.deny_gauge(target_i, Some(amount))
                };
                if knocked {
                    effects.push(ResolvedEffect {
                        modifier_flag: None,
                        target_id: self.fighters[target_i].combatant_id.clone(),
                        kind: EffectKind::StatusApplied,
                        amount: None,
                        status: Some("slowed".to_string()),
                        hp_after: self.fighters[target_i].hp,
                    });
                }
            }
        }
        self.fighters[actor_i].defending = false;
        self.reset_gauge(actor_i);
        Ok(self.resolution(actor_i, BattleActionKind::Skill, action_id, effects))
    }

    /// **The Wall Defense Force's Rift Drop-Trooper** — a dragoon whose leap is a teleport.
    ///
    /// THE CLASS IS ONE TRADE, AND EVERY ROW PAYS IT: the numbers here are the highest
    /// single-target values in the game, and they are affordable because a Dive takes the
    /// knight OUT of the fight for a window. It cannot be hit and it cannot act, so its
    /// damage-per-turn is nothing like its damage-per-blow, and the party spends that window
    /// fighting one hero short. Tune `rift_knight_dive_untargetable_ticks` before touching a
    /// multiplier — the window is the honest dial, because lengthening it buys survival and
    /// costs tempo at the same time.
    ///
    /// The lore's Force damage is **Ethereal** here, not `DamageType::None`: a rift blow
    /// should be hard to armour against, not immune to every resistance in the game.
    fn resolve_rift_knight(
        &mut self,
        actor_i: usize,
        skill: &str,
        target_id: Option<&str>,
        action_id: Option<Id>,
    ) -> Result<Resolution, Reject> {
        // Recall Blade — the bonded lance snaps back already set for the swing.
        if skill == "recall_blade" {
            let effects = self.grant_atk(actor_i, self.rift_knight_recall_atk_fraction);
            self.fighters[actor_i].defending = false;
            self.reset_gauge(actor_i);
            return Ok(self.resolution(actor_i, BattleActionKind::Skill, action_id, effects));
        }
        // Blast-Gate Lockout — the perimeter's inertial dampening, over the whole party.
        if skill == "blast_gate" {
            let allies = self.living_allies();
            let mut effects = Vec::new();
            for a in allies {
                effects.extend(self.grant_barrier(a, self.rift_knight_gate_plates));
            }
            self.fighters[actor_i].defending = false;
            self.reset_gauge(actor_i);
            return Ok(self.resolution(actor_i, BattleActionKind::Skill, action_id, effects));
        }
        // Phase Delay — stay in the void and pick the moment. The pure defensive call: no
        // damage at all, but nothing can reach you and you come back ready to act.
        //
        // ONCE a fight, and that gate is what keeps it from being degenerate: untargetable
        // plus a full gauge, on repeat, is a hero that takes every turn and never takes a
        // hit. (`is_once_per_battle`, spent centrally in `resolve_skill`.)
        if skill == "phase_delay" {
            self.fighters[actor_i].phased_until =
                self.tick_count + self.rift_knight_dive_untargetable_ticks;
            self.fighters[actor_i].defending = false;
            // Deliberately NOT `reset_gauge`: coming back ready is the whole ability.
            self.fighters[actor_i].gauge = 1.0;
            let effects = vec![ResolvedEffect {
                modifier_flag: None,
                target_id: self.fighters[actor_i].combatant_id.clone(),
                kind: EffectKind::StatusApplied,
                amount: None,
                status: Some(meld_proto::statuses::PHASED.to_string()),
                hp_after: self.fighters[actor_i].hp,
            }];
            return Ok(self.resolution(actor_i, BattleActionKind::Skill, action_id, effects));
        }
        // Grand Cataclysm — widen the tear into an implosion. Every enemy pulled in, and
        // every one of them off its footing.
        if skill == "grand_cataclysm" {
            let atk = self.fighters[actor_i].atk;
            let raw = ((atk as f64) * self.rift_knight_cataclysm_mult).round() as i32;
            let mut effects = Vec::new();
            for t in self.living_enemies() {
                effects.extend(self.apply_ability_damage(t, raw, DamageType::Ethereal));
                if self.fighters[t].alive
                    && self.deny_gauge(t, Some(self.rift_knight_cataclysm_drain))
                {
                    effects.push(ResolvedEffect {
                        modifier_flag: None,
                        target_id: self.fighters[t].combatant_id.clone(),
                        kind: EffectKind::StatusApplied,
                        amount: None,
                        status: Some("slowed".to_string()),
                        hp_after: self.fighters[t].hp,
                    });
                }
            }
            self.fighters[actor_i].defending = false;
            self.reset_gauge(actor_i);
            return Ok(self.resolution(actor_i, BattleActionKind::Skill, action_id, effects));
        }
        // The single-target ladder: Blink Lance, its Kinetic Payload upgrade, the Dive, and
        // the Dive's Breach Point upgrade.
        let (mult, dives, splash) = match skill {
            "kinetic_payload" => (self.rift_knight_payload_mult, false, None),
            "dimensional_dive" => (self.rift_knight_dive_mult, true, None),
            "breach_point" => (
                self.rift_knight_breach_mult,
                true,
                Some(self.rift_knight_breach_splash_mult),
            ),
            _ => (self.rift_knight_blink_mult, false, None),
        };
        let target = target_id.ok_or(Reject::ValidationError("skill requires a target"))?;
        let target_i = match self.idx(target) {
            Some(t) if self.fighters[t].alive => t,
            _ => self.first_foe().ok_or(Reject::NotFound)?,
        };
        // ETHEREAL, and therefore reaching: the knight arrives BEHIND the line rather than
        // striking across it, so the target's rank is no protection. That is what this order
        // has instead of a bow, and it is why `Spear` not reaching costs it nothing.
        let atk = self.fighters[actor_i].atk;
        let raw = ((atk as f64) * mult).round() as i32;
        let busy = self.fighters[target_i].channel.is_some();
        let stab = if busy { (f64::from(raw) * self.behind_damage_mult).round() as i32 } else { raw };
        let mut effects = self.apply_ability_damage(target_i, stab, DamageType::Ethereal);
        if busy && effects.iter().any(|e| e.amount.is_some_and(|n| n > 0)) {
            effects.push(ResolvedEffect {
                modifier_flag: None,
                target_id: self.fighters[target_i].combatant_id.clone(),
                kind: EffectKind::StatusApplied,
                amount: None,
                status: Some(meld_proto::statuses::FROM_BEHIND.to_string()),
                hp_after: self.fighters[target_i].hp,
            });
        }
        // Breach Point lands on a fault: the ground goes out from under everything else too.
        if let Some(share) = splash {
            let carried = ((raw as f64) * share).round() as i32;
            for t in self.living_enemies() {
                if t != target_i {
                    effects.extend(self.apply_ability_damage(t, carried, DamageType::Ethereal));
                }
            }
        }
        // …and the knight is GONE until it lands. The cost half of every Dive: unreachable,
        // and unable to act, for the same window.
        if dives {
            self.fighters[actor_i].phased_until =
                self.tick_count + self.rift_knight_dive_untargetable_ticks;
            effects.push(ResolvedEffect {
                modifier_flag: None,
                target_id: self.fighters[actor_i].combatant_id.clone(),
                kind: EffectKind::StatusApplied,
                amount: None,
                status: Some(meld_proto::statuses::PHASED.to_string()),
                hp_after: self.fighters[actor_i].hp,
            });
        }
        self.fighters[actor_i].defending = false;
        self.reset_gauge(actor_i);
        Ok(self.resolution(actor_i, BattleActionKind::Skill, action_id, effects))
    }

    /// Resolve a Phoenix Guard skill:
    ///
    /// - `rite_of_rest`   — self-cast: grant Barrier = `max_hp * root_plates`.
    /// - `silvered_strike` — a heavy blow that also drains the target's ATB gauge.
    /// - `holy_censure`   — a heavier blow that fully resets the target's gauge.
    /// - `purging_light`  — hits EVERY living enemy.
    /// - `unbroken_vigil` — Barrier for the whole party.
    /// - `eradication`    — an execute: the more hurt the foe, the harder it lands.
    fn resolve_phoenix_guard(
        &mut self,
        actor_i: usize,
        skill: &str,
        target_id: Option<&str>,
        action_id: Option<Id>,
    ) -> Result<Resolution, Reject> {
        // Rite of Rest is a self-cast stance — no target needed.
        if skill == "rite_of_rest" {
            let effects = self.grant_barrier(actor_i, self.phoenix_guard_root_plates);
            self.fighters[actor_i].defending = false;
            self.reset_gauge(actor_i);
            return Ok(self.resolution(actor_i, BattleActionKind::Skill, action_id, effects));
        }
        // Unbroken Vigil (Redeemer, L13) — Barrier for the WHOLE party. "No one is
        // left behind to be turned."
        if skill == "unbroken_vigil" {
            let allies: Vec<usize> = self
                .fighters
                .iter()
                .enumerate()
                .filter(|(_, f)| f.alive && f.kind == CombatantKind::Player)
                .map(|(i, _)| i)
                .collect();
            let mut effects = Vec::new();
            for a in allies {
                effects.extend(self.grant_barrier(a, self.phoenix_guard_vigil_plates));
            }
            self.fighters[actor_i].defending = false;
            self.reset_gauge(actor_i);
            return Ok(self.resolution(actor_i, BattleActionKind::Skill, action_id, effects));
        }
        // Purging Light (Luminary, L9) — light on every living enemy at once.
        if skill == "purging_light" {
            let atk = self.fighters[actor_i].atk;
            let enemies: Vec<usize> = self
                .fighters
                .iter()
                .enumerate()
                .filter(|(_, f)| f.alive && f.kind != CombatantKind::Player)
                .map(|(i, _)| i)
                .collect();
            let mut effects = Vec::new();
            for t in enemies {
                let scaled = (atk as f64 * self.phoenix_guard_toll_mult).round() as i32;
                let scaled = (scaled as f64 * self.undead_bonus(actor_i, t)).round() as i32;
                let dmg = self.damage(scaled, self.fighters[t].def, self.fighters[t].defending);
                effects.extend(self.apply_damage(t, dmg));
            }
            self.fighters[actor_i].defending = false;
            self.reset_gauge(actor_i);
            return Ok(self.resolution(actor_i, BattleActionKind::Skill, action_id, effects));
        }
        // Hallowed Ground (49) and Phoenix Ascendant (100) both cover the field, so they
        // resolve here rather than down the single-target path. Hallowed Ground buys the
        // party a whole round — every enemy's gauge back to zero at once — while
        // Ascendant is the damage capstone and shields the line out of the same fire.
        if matches!(skill, "hallowed_ground" | "phoenix_ascendant") {
            let ascendant = skill == "phoenix_ascendant";
            let mult = if ascendant {
                self.phoenix_guard_ascendant_mult
            } else {
                self.phoenix_guard_hallowed_mult
            };
            let atk = self.fighters[actor_i].atk;
            let enemies: Vec<usize> = self
                .fighters
                .iter()
                .enumerate()
                .filter(|(_, f)| f.alive && f.kind != CombatantKind::Player)
                .map(|(i, _)| i)
                .collect();
            let mut effects = Vec::new();
            for t in enemies {
                let scaled = (atk as f64 * mult * self.undead_bonus(actor_i, t)).round() as i32;
                let dmg = self.damage(scaled, self.fighters[t].def, self.fighters[t].defending);
                effects.extend(self.apply_damage(t, dmg));
                if !ascendant && self.fighters[t].alive {
                    self.deny_gauge(t, None);
                    effects.push(ResolvedEffect {
                        modifier_flag: None,
                        target_id: self.fighters[t].combatant_id.clone(),
                        kind: EffectKind::StatusApplied,
                        amount: None,
                        status: Some("staggered".to_string()),
                        hp_after: self.fighters[t].hp,
                    });
                }
            }
            if ascendant {
                let allies: Vec<usize> = self
                    .fighters
                    .iter()
                    .enumerate()
                    .filter(|(_, f)| f.alive && f.kind == CombatantKind::Player)
                    .map(|(i, _)| i)
                    .collect();
                for a in allies {
                    effects.extend(self.grant_barrier(a, self.phoenix_guard_ascendant_plates));
                }
            }
            self.fighters[actor_i].defending = false;
            self.reset_gauge(actor_i);
            return Ok(self.resolution(actor_i, BattleActionKind::Skill, action_id, effects));
        }
        let target = target_id.ok_or(Reject::ValidationError("skill requires a target"))?;
        let target_i = match self.idx(target) {
            Some(t) if self.fighters[t].alive => t,
            _ => self.first_foe().ok_or(Reject::NotFound)?,
        };
        // Single-target: Silvered Strike (drain), Holy Censure (full stagger), and
        // Eradication (an execute — the more hurt the foe, the harder it lands).
        let mult = match skill {
            "holy_censure" => self.phoenix_guard_shock_mult,
            "eradication" => {
                let f = &self.fighters[target_i];
                let missing = if f.max_hp > 0 {
                    1.0 - (f.hp as f64 / f.max_hp as f64)
                } else {
                    0.0
                };
                self.phoenix_guard_eradication_mult
                    + self.phoenix_guard_eradication_missing_bonus * missing.clamp(0.0, 1.0)
            }
            _ => self.phoenix_guard_swell_mult,
        };
        // The order's whole purpose: silvered and holy tools bite far deeper into
        // the risen than into anything else alive.
        let mult = mult * self.undead_bonus(actor_i, target_i);
        let scaled_atk = self.phys_atk(actor_i, mult);
        let def = self.fighters[target_i].def;
        let defending = self.fighters[target_i].defending;
        let mut effects = match self.roll_dodge(target_i) {
            Some(dodge) => dodge,
            None => self.apply_damage(target_i, self.damage(scaled_atk, def, defending)),
        };
        // A surviving target is staggered: Holy Censure zeroes its gauge outright,
        // a Silvered Strike knocks a fixed amount off.
        if self.fighters[target_i].alive {
            if skill == "holy_censure" {
                self.deny_gauge(target_i, None);
            } else {
                self.deny_gauge(target_i, Some(self.phoenix_guard_swell_drain));
            }
            effects.push(ResolvedEffect { modifier_flag: None,
                target_id: self.fighters[target_i].combatant_id.clone(),
                kind: EffectKind::StatusApplied,
                amount: None,
                status: Some("slowed".to_string()),
                hp_after: self.fighters[target_i].hp,
            });
        }
        self.fighters[actor_i].defending = false;
        self.reset_gauge(actor_i);
        Ok(self.resolution(actor_i, BattleActionKind::Skill, action_id, effects))
    }

    /// Class skills (slice content). The Explorer's `power_strike`/`second_wind`/
    /// `snare`/`frenzy` all spend banked Adrenaline (see [`Battle::resolve_hunter`]);
    /// the Phoenix Guard, Shifter, and Resonant arms handle their own kits. An unknown
    /// skill is rejected. (The Psyker does not use this path — it channels Foci via
    /// [`Battle::resolve_psyker`].)
    fn resolve_skill(
        &mut self,
        actor_i: usize,
        target_id: Option<&str>,
        skill_kind: Option<&str>,
        action_id: Option<Id>,
    ) -> Result<Resolution, Reject> {
        let mut out = self.resolve_skill_inner(actor_i, target_id, skill_kind, action_id);
        // SPEND the once-a-fight call here, centrally, and only if it actually resolved.
        // Each arm used to push its own key, which is a list a new once-per-battle
        // ability falls off — and the failure is that the ability is simply infinite.
        if let Ok(res) = &mut out {
            if let Some(k) = skill_kind {
                res.ability = Some(k.to_string());
                if meld_proto::skills::is_once_per_battle(k)
                    && !self.fighters[actor_i].once_spent.iter().any(|s| s == k)
                {
                    self.fighters[actor_i].once_spent.push(k.to_string());
                }
            }
        }
        out
    }

    fn resolve_skill_inner(
        &mut self,
        actor_i: usize,
        target_id: Option<&str>,
        skill_kind: Option<&str>,
        action_id: Option<Id>,
    ) -> Result<Resolution, Reject> {
        // A skill the hero hasn't leveled into yet is rejected server-side (the
        // client also greys it out; this is the authoritative backstop).
        if let Some(k) = skill_kind {
            if !self.owns_skill(actor_i, k) {
                return Err(Reject::ValidationError("not this hero's skill"));
            }
            if !meld_proto::skills::is_unlocked(k, self.fighters[actor_i].level) {
                return Err(Reject::ValidationError("skill not unlocked at this level"));
            }
            // Once-per-battle abilities are refused on the second ask, server-side. The
            // client greys the row too, but a rejection here is what makes it true.
            if meld_proto::skills::is_once_per_battle(k)
                && self.fighters[actor_i].once_spent.iter().any(|s| s == k)
            {
                return Err(Reject::ValidationError("already used this battle"));
            }
        }
        // Route to the owning class's resolver by ASKING THE REGISTRY who owns the
        // ability, rather than by six hand-written lists of keys. A list is a list a new
        // ability gets left off, and the failure here is silent: the key falls past every
        // arm and comes back "unknown or unsupported skill", so the row is in the menu,
        // costs a turn to press, and does nothing. The Shifter and the Psyker are absent
        // on purpose — the Shifter's arms are below, and a Psyker never reaches here.
        match skill_kind.and_then(meld_proto::skills::skill_owner) {
            // Hunter first regardless: every one of its skills spends banked Adrenaline,
            // so the affordability check has to run before anything else resolves.
            Some("hunter") => {
                return self.resolve_hunter(actor_i, skill_kind.unwrap(), target_id, action_id)
            }
            Some("explorer") => {
                return self.resolve_explorer_kit(actor_i, skill_kind.unwrap(), target_id, action_id)
            }
            Some("phoenix_guard") => {
                return self.resolve_phoenix_guard(
                    actor_i,
                    skill_kind.unwrap(),
                    target_id,
                    action_id,
                )
            }
            Some("smithwright") => {
                return self.resolve_smithwright(actor_i, skill_kind.unwrap(), target_id, action_id)
            }
            Some("keeper") => {
                return self.resolve_keeper(actor_i, skill_kind.unwrap(), target_id, action_id)
            }
            Some("iron_hull") => {
                return self.resolve_iron_hull(actor_i, skill_kind.unwrap(), target_id, action_id)
            }
            Some("rift_knight") => {
                return self.resolve_rift_knight(actor_i, skill_kind.unwrap(), target_id, action_id)
            }
            _ => {}
        }
        // Resonant healer skills. Aim at the chosen living ally if the player picked
        // one, else auto-target the most-wounded living ally (the classic default).
        if matches!(skill_kind, Some("transfuse") | Some("regen_boon") | Some("ward"))
            || skill_kind.is_some_and(|k| ResonantDeep::names().contains(&k))
        {
            let raises = self.resonant_deep.get(skill_kind.unwrap()).is_some_and(|b| b.revive > 0.0 && !b.party);
            let target_i = self
                .ally_target(target_id)
                .or_else(|| raises.then(|| self.fallen_hero(target_id)).flatten())
                .unwrap_or_else(|| self.most_wounded_ally(actor_i));
            let effects = self.resolve_resonant(actor_i, skill_kind.unwrap(), target_i);
            self.fighters[actor_i].defending = false;
            self.reset_gauge(actor_i);
            return Ok(self.resolution(actor_i, BattleActionKind::Skill, action_id, effects));
        }
        // Shifter Steal → Mug. Steal takes the foe's tempo (its ATB gauge); Mug is
        // the same theft with a hit on the way past. The upgrade shares the arm, so
        // the two can never drift apart.
        if matches!(skill_kind, Some("steal") | Some("mug") | Some("grand_larceny")) {
            // Grand Larceny is a Mug worked on the WHOLE room, once a fight — so it picks
            // its own targets and every one of them is robbed, not just hit.
            let room = skill_kind == Some("grand_larceny");
            let (mult, drain) = match skill_kind {
                Some("mug") => (self.shifter_mug_mult, self.shifter_mug_drain),
                Some("grand_larceny") => (self.shifter_larceny_mult, self.shifter_larceny_drain),
                _ => (0.0, self.shifter_steal_drain),
            };
            let targets: Vec<usize> = if room {
                self.fighters
                    .iter()
                    .enumerate()
                    .filter(|(_, f)| f.alive && f.kind != CombatantKind::Player)
                    .map(|(i, _)| i)
                    .collect()
            } else {
                let target_i = match target_id.and_then(|t| self.idx(t)) {
                    Some(t) if self.fighters[t].alive => t,
                    _ => self.first_foe().ok_or(Reject::NotFound)?,
                };
                vec![target_i]
            };
            let mut effects = if mult > 0.0 { self.blades(actor_i, &targets, mult, 0.0) } else { Vec::new() };
            for target_i in targets {
                if self.fighters[target_i].alive {
                    self.deny_gauge(target_i, Some(drain));
                    effects.push(ResolvedEffect {
                        modifier_flag: None,
                        target_id: self.fighters[target_i].combatant_id.clone(),
                        kind: EffectKind::StatusApplied,
                        amount: None,
                        status: Some("slowed".to_string()),
                        hp_after: self.fighters[target_i].hp,
                    });
                }
                // Report the theft: the run's backpack is the server's business. A hero
                // with no player behind it (a headless test fighter) steals nothing.
                if let Some(thief) = self.fighters[actor_i].player_id.clone() {
                    let victim = self.fighters[target_i].combatant_id.clone();
                    self.pending_events.push(Event::Pilfered {
                        thief_player_id: thief,
                        victim_combatant_id: victim,
                    });
                }
            }
            self.fighters[actor_i].defending = false;
            self.reset_gauge(actor_i);
            return Ok(self.resolution(actor_i, BattleActionKind::Skill, action_id, effects));
        }
        // Shifter (rogue) Flicker: a self-cast reality-blink granting Evasion (a
        // temporary dodge bonus that decays each of the Shifter's turns).
        if skill_kind == Some("flicker") {
            let effects = self.grant_evasion(actor_i, self.shifter_flicker_evasion);
            self.fighters[actor_i].defending = false;
            self.reset_gauge(actor_i);
            return Ok(self.resolution(actor_i, BattleActionKind::Skill, action_id, effects));
        }
        // Shifter enemy strikes: Backstab (heavy, pierces most armour) and Ransack
        // (modest hit that also drains the target's ATB gauge — grab-and-run tempo).
        // Backstab → Assassinate and Ransack → Grand Larceny share their base's arm, so
        // an upgrade can never drift from the row it replaced. Grand Larceny is the one
        // that changes SHAPE: the same theft, worked on every enemy at once.
        if matches!(
            skill_kind,
            Some("backstab") | Some("ransack") | Some("assassinate")
        ) {
            let target_i = match target_id.and_then(|t| self.idx(t)) {
                Some(t) if self.fighters[t].alive => t,
                _ => self.first_foe().ok_or(Reject::NotFound)?,
            };
            let (mult, pierce, drain) = match skill_kind {
                Some("backstab") => (self.shifter_backstab_mult, self.shifter_backstab_pierce, 0.0),
                Some("assassinate") => {
                    (self.shifter_assassinate_mult, self.shifter_assassinate_pierce, 0.0)
                }
                _ => (self.shifter_ransack_mult, 0.0, self.shifter_ransack_drain),
            };
            let mut effects = self.blades(actor_i, &[target_i], mult, pierce);
            if drain > 0.0 && self.fighters[target_i].alive {
                self.deny_gauge(target_i, Some(drain));
                effects.push(self.mark(target_i, "slowed"));
            }
            self.fighters[actor_i].defending = false;
            self.reset_gauge(actor_i);
            return Ok(self.resolution(actor_i, BattleActionKind::Skill, action_id, effects));
        }
        // Every class skill is handled by an arm above; anything else is unknown.
        Err(Reject::ValidationError("unknown or unsupported skill"))
    }

    /// Every Focus held fires once.
    fn tick_foci(&mut self, actor_i: usize) -> Vec<ResolvedEffect> {
        let mut effects = Vec::new();
        // Each offensive Focus fires at its own stored target (retargeting on death).
        let active: Vec<(String, u8, Option<Id>)> = self.fighters[actor_i]
            .foci
            .iter()
            .map(|f| (f.kind.clone(), f.stacks, f.target_id.clone()))
            .collect();
        for (kind, stacks, target_id) in &active {
            // A Focus tick IS that ability landing, so Gravity Well can prime its
            // combo on the turns it fires, not only on the turn it was cast.
            let outer = self.active_skill.take();
            self.active_skill = Some(kind.clone());
            effects.extend(self.tick_manifest(actor_i, kind, *stacks, target_id.as_deref()));
            self.active_skill = outer;
            if !self.any_enemy_alive() {
                break;
            }
        }
        effects
    }

    /// Resolve a Psyker's turn. First every active Focus fires (offense manifestations
    /// crush the enemy ignoring armour, wards heal the Psyker, control drains the
    /// enemy's ATB gauge); then the chosen op — encoded in `skill_kind` — runs:
    ///
    /// - `cast:<kind>`      occupy a free slot with a new Manifestation (fires at once)
    /// - `reinforce:<kind>` stack an active Manifestation (max 2), firing the added stack
    /// - `revoke:<kind>`    end a Manifestation, freeing its slot
    /// - `hold` / absent    just let the Foci tick
    fn resolve_psyker(
        &mut self,
        actor_i: usize,
        op: Option<&str>,
        target: Option<&str>,
        action_id: Option<Id>,
        auto: bool,
    ) -> Resolution {
        let mut effects = self.tick_foci(actor_i);

        // Offensive Manifestations remember the enemy the
        // player aimed them at; casting/reinforcing the same kind on a new enemy just
        // redirects it (see [`Focus::target_id`]).
        let op = op.unwrap_or("hold");
        let mut cast_landed = false;
        let mut parts = op.splitn(2, ':');
        let verb = parts.next().unwrap_or("hold");
        let arg = parts.next().unwrap_or("");
        let aim = target.map(str::to_string);
        match verb {
            "cast" => {
                let level = self.fighters[actor_i].level;
                let unlocked = manifest_unlock_level(arg).is_some_and(|lv| level >= lv);
                let slot_free = self.fighters[actor_i].foci.len() < self.fighters[actor_i].focus_max;
                let already = self.fighters[actor_i].foci.iter().any(|f| f.kind == arg);
                // An ASPECT only lands on what its parent is already holding, and it lands
                // on the SAME target — Gravity drags the thing Pressure is crushing, not a
                // second creature across the arena. Asking for the parent's target rather
                // than trusting the aim is what stops the chain being three unrelated Foci.
                let def = meld_proto::skills::skill(arg);
                let parent = def.and_then(|d| d.requires);
                // An aspect must have its parent held — and inherits the parent's TARGET
                // only when it lands on the same side. Gravity drags the thing Pressure is
                // crushing; Acceleration hurries an ALLY while its parent grinds an enemy,
                // so it keeps its own aim. Inheriting blindly would have aimed the
                // Psyker's haste at the creature it was slowing.
                let parent_target = match parent {
                    Some(pk) => {
                        let held = self.fighters[actor_i].foci.iter().find(|f| f.kind == pk);
                        match (held, def.map(|d| d.target)) {
                            (None, _) => None,
                            (Some(_), Some(meld_proto::skills::Target::Enemy)) => {
                                held.map(|f| f.target_id.clone())
                            }
                            (Some(_), _) => Some(aim.clone()),
                        }
                    }
                    None => Some(aim.clone()),
                };
                if let (true, true, false, Some(tgt)) = (unlocked, slot_free, already, parent_target) {
                    self.fighters[actor_i].foci.push(Focus {
                        kind: arg.to_string(),
                        stacks: 1,
                        target_id: tgt.clone(),
                    });
                    effects.extend(self.tick_manifest(actor_i, arg, 1, tgt.as_deref())); // fires immediately
                    cast_landed = true;
                }
            }
            "reinforce" => {
                let mut bumped = false;
                if let Some(f) = self.fighters[actor_i].foci.iter_mut().find(|f| f.kind == arg) {
                    if aim.is_some() {
                        f.target_id = aim.clone(); // redirect to the freshly-aimed enemy
                    }
                    if f.stacks < 2 {
                        f.stacks += 1;
                        bumped = true;
                    }
                }
                if bumped {
                    effects.extend(self.tick_manifest(actor_i, arg, 1, aim.as_deref())); // the added stack fires
                }
            }
            "revoke" => {
                self.fighters[actor_i].foci.retain(|f| f.kind != arg);
                self.drop_orphaned_aspects(actor_i);
            }
            _ => {} // hold
        }

        self.fighters[actor_i].defending = false;
        // Dual Manifestation: past its level every Psyker turn refunds one cast, so the
        // pool Mind's Eye seeded at the top of the fight never runs dry. Topped up BEFORE
        // the spend below, so the turn that earns it can use it.
        if verb == "cast" && self.fighters[actor_i].level >= self.psyker_dual_manifest_at {
            self.fighters[actor_i].free_casts = self.fighters[actor_i].free_casts.max(1);
        }
        // A free cast does not cost the turn: the gauge is left full, so the Psyker acts
        // again immediately. This is Mind's Eye and Dual Manifestation both — one counter,
        // because two rules that each mean "this cast was free" would be two rules to keep
        // in step. Only a cast that LANDED may spend one (`cast_landed`), or a refused
        // aspect would quietly burn the opening it was meant to buy.
        let free = verb == "cast" && cast_landed && self.fighters[actor_i].free_casts > 0;
        if free {
            self.fighters[actor_i].free_casts -= 1;
            self.fighters[actor_i].ready_tick = self.tick_count;
        } else {
            self.reset_gauge(actor_i);
        }
        Resolution { ability: cast_landed.then(|| arg.to_string()), damage_type: None, callout_text: None,
            action_id,
            actor_id: self.fighters[actor_i].combatant_id.clone(),
            action: BattleActionKind::Skill,
            auto,
            flee_success: None,
            effects,
        }
    }

    /// Open the fight with every living HERO's gauge full — the party walked into a
    /// creature a Psyker had pinned, so it picked the moment and moves first. Only the
    /// player side is filled: a surprise that also readied the creature would be no
    /// surprise at all.
    /// **TEST ONLY: stand at the far side of the opening beat.**
    ///
    /// `[battle] open_grace_ms` means `tick()` does nothing for the first two seconds of a
    /// fight, which is right for a player and wrong for a unit test that wants to assert
    /// what one tick does. Seven tests were written before the beat existed and counted
    /// ticks from zero; this is how they say "the fight has started" without each of them
    /// re-deriving the tick maths.
    ///
    /// Deliberately NOT public: a driver that wants to skip the opening is a driver
    /// measuring a fight the player never has.
    #[cfg(test)]
    fn skip_opening(&mut self) {
        self.tick_count = self.open_grace_ticks;
    }

    /// Set every gauge for the way this fight opened.
    ///
    /// ⚠️ **NOTHING HERE ARMS THE GAUGE-KNOCK REBUKE.** `staggered` and the
    /// `gauge_guard_turns` countdown are armed by a gauge being TAKEN, and a fight's
    /// opening is a gauge being GIVEN — so an ambushed party is not owed a rebuke and an
    /// ambushing creature has not been interrupted. That distinction is the reason a
    /// naturally-empty gauge never arms any of it, and the opening is the same case.
    pub fn open(&mut self, opening: Opening) {
        match opening {
            Opening::Rolled => self.roll_initiative(),
            // A side that chose the moment opens on a full gauge; the other side opens on
            // nothing, which is what makes the first round one-sided rather than merely
            // favourable. No roll at all — an ambush that could be out-rolled is not one.
            Opening::Surprise => self.hand_the_opening(CombatantKind::Player),
            Opening::Ambush => self.hand_the_opening(CombatantKind::Monster),
        }
    }

    /// One side acts first, the other from a standing start — **and each side still rolls
    /// within itself.**
    ///
    /// ⚠️ It used to set every favoured fighter to exactly 1.0 and every other fighter to
    /// exactly 0.0, which is where *"it appears everyone starts at the same point"* came
    /// from: a surprise or an ambush is most of the fights a player actually walks into
    /// (`approach_of` answers one or the other whenever somebody is hit from behind), so in
    /// practice four heroes opened stacked on one instant. The turn-order bar draws that as
    /// a single icon with three hidden underneath it.
    ///
    /// The favoured side rolls in the TOP `opening_spread` of the gauge and the other in
    /// the BOTTOM, so who moves first is untouched — every favoured fighter still outruns
    /// every other one by construction, which is what a sided opening MEANS and what
    /// `a_sided_opening_is_still_one_sided` holds — while the order within a side becomes a
    /// thing that happened. The best roll on the favoured side still lands on a full gauge,
    /// so a surprise still hands you the round.
    fn hand_the_opening(&mut self, first: CombatantKind) {
        let spread = self.opening_spread.clamp(0.0, 0.49);
        // Rolled, then RANKED within each side and spaced evenly from that side's anchor.
        // Ranking rather than using the roll directly is what keeps the promise the two
        // sided openings make: the best roll on the favoured side lands on exactly 1.0, so
        // a surprise still hands you a turn RIGHT NOW rather than one a few ticks from now
        // — which for a lone hero is the whole reward for having spent a pin to get it.
        let alive: Vec<usize> =
            (0..self.fighters.len()).filter(|&i| self.fighters[i].alive).collect();
        let mut rolled: Vec<(usize, f64)> =
            alive.into_iter().map(|i| (i, self.best_roll(i))).collect();
        // Best roll first, so index 0 of a side is the one that moves first.
        rolled.sort_by(|a, b| b.1.total_cmp(&a.1));
        for side in [true, false] {
            let ids: Vec<usize> = rolled
                .iter()
                .filter(|(i, _)| (self.fighters[*i].kind == first) == side)
                .map(|(i, _)| *i)
                .collect();
            let step = if ids.len() > 1 { spread / (ids.len() - 1) as f64 } else { 0.0 };
            for (rank, i) in ids.into_iter().enumerate() {
                let back = step * rank as f64;
                self.fighters[i].gauge = if side { 1.0 - back } else { spread - back };
            }
        }
    }

    /// One fighter's initiative roll in `0..=1`, kept-best for innate dodge.
    ///
    /// The ONE place the advantage rule lives, so the two openings that roll cannot
    /// disagree about who is quick — `hand_the_opening` was written without it and a
    /// Shifter's edge silently stopped existing in exactly the fights it is best in.
    fn best_roll(&mut self, i: usize) -> f64 {
        let n = if self.fighters[i].dodge > 0.0 {
            self.initiative_advantage_rolls.max(1)
        } else {
            1
        };
        let mut best = 0.0f64;
        for _ in 0..n {
            best = best.max(self.next_rand_unit());
        }
        best
    }

    /// **EVERYBODY ROLLS AT THE BELL.**
    ///
    /// A roll seeds the gauge rather than ordering a queue, because this is an ATB: the
    /// gauge IS the turn order, so a head start is the only thing "went first" can mean.
    /// Capped at `initiative_max` well under a full gauge — a roll decides the order of
    /// the opening and must never hand out a free turn, which is what an ambush is for.
    ///
    /// **ADVANTAGE goes to innate dodge**, kept-best over `initiative_advantage_rolls`.
    /// That is one rule instead of a list of class keys: the Shifter and the Iron Hull are
    /// the classes whose base Dex clears `dodge_dex_floor`, a hero wearing the Shifter's
    /// `runner_dodge` affix earns it too, and a dodge class added later gets it for free
    /// rather than being left off the list — the mistake this repo has made with a list of
    /// ability keys twice and a list of classes three times. If you are quick enough to
    /// dodge a blow you are quick enough to see it coming.
    ///
    /// ⚠️ Dex is deliberately NOT a bonus on top. Dex already buys `speed_stat`, so a
    /// quick hero reaches its turn sooner from the same roll — adding a Dex term here
    /// would charge the same stat twice and make the roll decorative.
    pub fn roll_initiative(&mut self) {
        let cap = self.initiative_max.clamp(0.0, 1.0);
        for i in 0..self.fighters.len() {
            if !self.fighters[i].alive {
                continue;
            }
            let roll = self.best_roll(i);
            self.fighters[i].gauge = roll * cap;
        }
    }

    /// Drop any aspect whose parent Focus is gone. Let go of Pressure and the Gravity
    /// dragging on it has nothing to hold — otherwise revoking the base of a chain would
    /// leave its aspects running free, which is a slow nothing is paying a slot for.
    /// Loops because a chain is three deep: dropping Gravity must also drop Anchor.
    fn drop_orphaned_aspects(&mut self, actor_i: usize) {
        loop {
            let held: Vec<String> =
                self.fighters[actor_i].foci.iter().map(|f| f.kind.clone()).collect();
            let before = held.len();
            self.fighters[actor_i].foci.retain(|f| {
                match meld_proto::skills::skill(&f.kind).and_then(|d| d.requires) {
                    Some(parent) => held.iter().any(|k| k == parent),
                    None => true,
                }
            });
            if self.fighters[actor_i].foci.len() == before {
                return;
            }
        }
    }

    /// Apply one tick of a Manifestation at `stacks` strength, aimed at `target_id`
    /// (the enemy the offensive Foci hit; ignored by the self-warding Kinetic Aegis).
    fn tick_manifest(
        &mut self,
        psyker_i: usize,
        kind: &str,
        stacks: u8,
        target_id: Option<&str>,
    ) -> Vec<ResolvedEffect> {
        match kind {
            "gravity_well" => {
                self.tick_offense(psyker_i, kind, self.psyker_gravity_tick_mult, stacks, target_id)
            }
            // Shield widens the ward: the Aegis covers the whole party rather than only
            // its caster. The Psyker's own share still comes from the parent Focus.
            "shield" => {
                // This Psyker's OWN party. Filtering on `kind == Player` reached every
                // joined ally in a co-op battle too, and a bonus that crosses to another
                // player's heroes is a property the game reserves to set bonuses.
                let owner = self.fighters[psyker_i].player_id.clone();
                let allies: Vec<usize> = self
                    .fighters
                    .iter()
                    .enumerate()
                    .filter(|(_, f)| {
                        f.alive && f.kind == CombatantKind::Player && f.player_id == owner
                    })
                    .map(|(i, _)| i)
                    .collect();
                let barest = allies.into_iter().min_by_key(|&a| (self.fighters[a].barrier, self.fighters[a].hp));
                barest.map_or_else(Vec::new, |a| self.grant_barrier(a, self.psyker_shield_plates))
            }
            // Acceleration runs time FAST for an ally — the mirror of the drain its parent
            // puts on an enemy, and the only Focus in the kit that helps someone.
            "acceleration" => {
                let Some(t) = self.focus_ally_target(psyker_i, target_id) else {
                    return Vec::new();
                };
                let fill = self.psyker_accel_gauge * stacks as f64;
                self.fighters[t].gauge = (self.fighters[t].gauge + fill).min(1.0);
                vec![ResolvedEffect {
                    modifier_flag: None,
                    target_id: self.fighters[t].combatant_id.clone(),
                    kind: EffectKind::StatusApplied,
                    amount: None,
                    status: Some("hasted".to_string()),
                    hp_after: self.fighters[t].hp,
                }]
            }
            // Brittle strips what the corrosion has eaten through: every resistance the
            // target had is gone for good, so the whole party's damage types land in full.
            // Permanent, like its parent's armour shred — the corrosion does not grow back.
            "brittle" => {
                let Some(t) = self.focus_enemy_target(psyker_i, kind, target_id) else {
                    return Vec::new();
                };
                // ONE resistance per tick — the doc's scope ("one damage type"), not the
                // whole profile. Stripping every resistance in a single cast deleted
                // elemental matchups as a consideration for the rest of the fight; taking
                // the strongest one each turn keeps it a sustained commitment instead.
                let worst = self.fighters[t]
                    .damage_modifiers
                    .iter()
                    .filter(|(_, &m)| m < 1.0)
                    .min_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
                    .map(|(ty, _)| *ty);
                let Some(ty) = worst else { return Vec::new() };
                self.fighters[t].damage_modifiers.remove(&ty);
                vec![ResolvedEffect {
                    modifier_flag: None,
                    target_id: self.fighters[t].combatant_id.clone(),
                    kind: EffectKind::StatusApplied,
                    amount: None,
                    status: Some("brittle".to_string()),
                    hp_after: self.fighters[t].hp,
                }]
            }
            // Blackout cuts the senses: it cannot dodge at all while this is held.
            "blackout" => {
                let Some(t) = self.focus_enemy_target(psyker_i, kind, target_id) else {
                    return Vec::new();
                };
                vec![self.apply_timed(t, BLIND_STATUS, self.psyker_blackout_ticks)]
            }
            // The aspects re-apply their mark every Psyker turn, so the hold lasts exactly
            // as long as the Focus is held and lapses on its own once it is let go.
            // Freeze is Gravity's twin on a burning target: an ordinary slow, deepening to
            // a pin on anything already slowed.
            "gravity" | "anchor" | "freeze" => {
                let Some(t) = self.focus_enemy_target(psyker_i, kind, target_id) else {
                    return Vec::new();
                };
                let already_slowed = self.fighters[t]
                    .timed_statuses
                    .iter()
                    .any(|(n, until)| *until > self.tick_count && is_slowing_status(n));
                let status = match kind {
                    "anchor" => ANCHOR_STATUS,
                    // Freeze pins what was already crawling, and merely slows what was not.
                    "freeze" if already_slowed => ANCHOR_STATUS,
                    _ => GRAVITY_STATUS,
                };
                vec![self.apply_timed(t, status, self.psyker_aspect_ticks)]
            }
            "mind_spike" => {
                self.tick_offense(psyker_i, kind, self.psyker_spike_tick_mult, stacks, target_id)
            }
            "kinetic_aegis" => {
                let short = self.psyker_aegis_plates * stacks as i32 - self.fighters[psyker_i].barrier;
                self.grant_barrier(psyker_i, short.min(1))
            }
            // Dominate Mind is Temporal Anchor's senior: it does not slow the foe's
            // gauge, it takes the turn outright — and then `GAUGE_GUARD_STATUS` holds it off
            // until the window lapses. It used to land EVERY turn it was held, which is the
            // unbounded lock the guard exists to end; Event Horizon, its own senior, slows
            // the RATE for exactly that reason.
            "temporal_anchor" => self.tick_control(psyker_i, kind, stacks, target_id),
            "dominate_mind" => {
                // The ZERO first, then the shared control tick. Both go through
                // `deny_gauge` now, and `tick_control`'s drain would otherwise raise the
                // guard and make this ability bounce off its own plumbing — the taking of
                // the turn is what Dominate Mind IS, so it is the one that must land.
                let taken = self
                    .focus_enemy_target(psyker_i, kind, target_id)
                    .map(|t| (t, self.deny_gauge(t, None)));
                let mut effects = self.tick_control(psyker_i, kind, stacks, target_id);
                if let Some((t, _landed)) = taken {
                    effects.push(ResolvedEffect {
                        modifier_flag: None,
                        target_id: self.fighters[t].combatant_id.clone(),
                        kind: EffectKind::StatusApplied,
                        amount: None,
                        status: Some("dominated".to_string()),
                        hp_after: self.fighters[t].hp,
                    });
                }
                effects
            }
            // Thermal Flux is FIRE-typed, so a creature's elemental profile decides
            // how much it hurts — unlike the mind-typed Foci.
            "thermal_flux" => {
                let Some(t) = self.focus_enemy_target(psyker_i, kind, target_id) else {
                    return Vec::new();
                };
                let power = self.fighters[psyker_i].spell_power as f64;
                let dmg = (power * self.psyker_thermal_tick_mult * stacks as f64).round() as i32;
                self.apply_ability_damage(t, dmg.max(self.min_damage), DamageType::Fire)
            }
            // Matter Dissolution corrodes: damage, and the target's armour is worn
            // down permanently for as long as the Focus is held. Armour scales with
            // distance now, so this is a real contribution to the party's damage and
            // not just the Psyker's own.
            "matter_dissolution" => {
                let mut effects =
                    self.tick_offense(psyker_i, kind, self.psyker_dissolution_tick_mult, stacks, target_id);
                if let Some(t) = self.focus_enemy_target(psyker_i, kind, target_id) {
                    let shred = self.psyker_dissolution_armour_shred * stacks as i32;
                    self.fighters[t].def = (self.fighters[t].def - shred).max(0);
                    effects.push(ResolvedEffect {
                        modifier_flag: None,
                        target_id: self.fighters[t].combatant_id.clone(),
                        kind: EffectKind::StatusApplied,
                        amount: Some(self.fighters[t].def),
                        status: Some("corroded".to_string()),
                        hp_after: self.fighters[t].hp,
                    });
                }
                effects
            }
            // Phase Shift holds the Psyker slightly out of true: Evasion that tops up
            // every turn the Focus is held, instead of decaying away like Flicker's.
            "phase_shift" => {
                self.grant_evasion(psyker_i, self.psyker_phase_evasion * stacks as f64)
            }
            // The two area Manifestations: Kinetic Wave grinds the line, and Reality
            // Collapse does it harder and ignores armour entirely.
            // The Psyker's capstone: the whole line acts at half speed for as long as it
            // is held, re-applied every Psyker turn so it never lapses while the Focus is up.
            "gravity_vortex" => {
                let power = self.fighters[psyker_i].spell_power as f64;
                let dmg = (power * self.psyker_vortex_tick_mult * stacks as f64).round() as i32;
                let enemies: Vec<usize> = self
                    .fighters
                    .iter()
                    .enumerate()
                    .filter(|(_, f)| f.alive && f.kind != CombatantKind::Player)
                    .map(|(i, _)| i)
                    .collect();
                let mut effects = Vec::new();
                for t in enemies {
                    effects.extend(
                        self.apply_ability_damage(t, dmg.max(self.min_damage), DamageType::Mind),
                    );
                    if self.fighters[t].alive {
                        let fx = self.apply_timed(t, VORTEX_STATUS, self.psyker_vortex_ticks);
                        effects.push(fx);
                    }
                }
                effects
            }
            "kinetic_wave" | "reality_collapse" => {
                let mult = if kind == "reality_collapse" {
                    self.psyker_collapse_tick_mult
                } else {
                    self.psyker_wave_tick_mult
                };
                let power = self.fighters[psyker_i].spell_power as f64;
                let dmg = (power * mult * stacks as f64).round() as i32;
                let enemies: Vec<usize> = self
                    .fighters
                    .iter()
                    .enumerate()
                    .filter(|(_, f)| f.alive && f.kind != CombatantKind::Player)
                    .map(|(i, _)| i)
                    .collect();
                let mut effects = Vec::new();
                for t in enemies {
                    effects.extend(
                        self.apply_ability_damage(t, dmg.max(self.min_damage), DamageType::Mind),
                    );
                }
                effects
            }
            _ => Vec::new(),
        }
    }

    /// The enemy index an offensive Focus hits this tick: its stored target if that
    /// enemy is alive, else the first living enemy — written back onto the Focus so the
    /// aim sticks after a retarget. `None` when no enemy is alive.
    /// The ALLY a supportive Focus is aimed at — the aim it was cast with if that hero is
    /// still standing, else the most wounded living one, so a Focus never quietly does
    /// nothing because its target fell.
    fn focus_ally_target(&self, psyker_i: usize, target_id: Option<&str>) -> Option<usize> {
        if let Some(id) = target_id {
            if let Some(i) = self.idx(id) {
                if self.fighters[i].alive && self.fighters[i].kind == CombatantKind::Player {
                    return Some(i);
                }
            }
        }
        self.fighters
            .iter()
            .enumerate()
            .filter(|(i, f)| {
                *i != psyker_i && f.alive && f.kind == CombatantKind::Player
            })
            .min_by_key(|(_, f)| (f.fade.is_none(), f.hp))
            .map(|(i, _)| i)
    }

    fn focus_enemy_target(
        &mut self,
        psyker_i: usize,
        kind: &str,
        target_id: Option<&str>,
    ) -> Option<usize> {
        let aimed = target_id.and_then(|id| self.idx(id)).filter(|&t| {
            self.fighters[t].alive && self.fighters[t].kind != CombatantKind::Player
        });
        if let Some(t) = aimed {
            return Some(t);
        }
        let fallback = self.first_foe()?;
        let new_id = self.fighters[fallback].combatant_id.clone();
        if let Some(f) = self.fighters[psyker_i].foci.iter_mut().find(|f| f.kind == kind) {
            f.target_id = Some(new_id);
        }
        Some(fallback)
    }

    /// Grant `amount` Barrier (temp HP) to a fighter, reported as a status effect.
    /// Apply one [`AllyBoon`]: heal, Regen and Barrier to one ally or the whole
    /// party, with the caster paying a fraction of the healing out of its own HP.
    /// The Resonant never drops itself below 1 — it mends, it does not martyr itself
    /// literally.
    fn apply_ally_boon(
        &mut self,
        caster_i: usize,
        target_i: usize,
        boon: AllyBoon,
    ) -> Vec<ResolvedEffect> {
        let targets: Vec<usize> = if boon.party {
            self.fighters
                .iter()
                .enumerate()
                // A party row that can RAISE has to reach the fallen; every other one skips
                // them, because healing a corpse does nothing.
                .filter(|(_, f)| {
                    f.kind == CombatantKind::Player && (f.alive || boon.revive > 0.0)
                })
                .map(|(i, _)| i)
                .collect()
        } else {
            vec![target_i]
        };
        let mut effects = Vec::new();
        let mut healed_total = 0i32;
        for t in targets {
            if boon.heal > 0.0 {
                let raw = ((self.fighters[t].max_hp as f64) * boon.heal).round() as i32;
                healed_total += raw;
                effects.extend(self.apply_heal(t, raw));
            }
            if boon.regen > 0.0 {
                let fx = self.grant_regen(t, boon.regen);
                effects.extend(fx);
            }
            // A fallen ally is RAISED rather than healed — healing a corpse does nothing, so
            // without this a revive row would silently do nothing on the one target it is for.
            if boon.revive > 0.0 && !self.fighters[t].alive {
                let fx = self.raise_fallen(t, boon.revive);
                effects.extend(fx);
            }
            if let Some(family) = boon.cure {
                let cured = self.cure(t, family);
                effects.extend(cured);
            }
            if boon.barrier > 0 {
                effects.extend(self.grant_barrier(t, boon.barrier));
            }
        }
        let cost = ((healed_total as f64) * boon.self_cost).round() as i32;
        if cost > 0 {
            let (paid, after) = self.fighters[caster_i].pay(cost);
            effects.push(ResolvedEffect {
                modifier_flag: None,
                target_id: self.fighters[caster_i].combatant_id.clone(),
                kind: EffectKind::Damage,
                amount: Some(paid),
                status: Some("transfuse".to_string()),
                hp_after: after,
            });
        }
        effects
    }

    /// The Phoenix Guard's standing bonus against the risen. Reads the target's
    /// battle faction, which a boss now carries in its own right
    /// (`meld_world::abilities::boss_faction`) rather than inheriting from whatever
    /// creature it was promoted from — so "undead" here means undead.
    ///
    /// Takes the ATTACKER too, because AD-1's "of the Pyre" deepens the bonus and that is
    /// the wearer's own zeal — a property of who is swinging, not of what is being hit.
    fn undead_bonus(&self, actor_i: usize, target_i: usize) -> f64 {
        if self.fighters[target_i].faction == meld_proto::factions::UNDEAD {
            self.phoenix_guard_undead_mult + self.fighters[actor_i].undead_bane
        } else {
            1.0
        }
    }

    /// An absolute grant from a FRACTION of the recipient's OWN max HP.
    ///
    /// Every heal, Barrier and Regen in the game is authored as a fraction for one reason:
    /// a hero runs 40 max HP at level 1 and ~535 at 100, so a flat grant is a third of a
    /// hero early and a rounding error late. Floored at 1 so a small fraction on a small
    /// hero still does something.
    fn scaled_to(&self, i: usize, fraction: f64) -> i32 {
        ((self.fighters[i].max_hp as f64) * fraction).round().max(1.0) as i32
    }

    /// Grant Regen — HP back every `[battle] regen_every_ms` — as a fraction of
    /// their max HP. Stored absolute, so the wire token `regen:<n>` is unchanged.
    fn grant_regen(&mut self, i: usize, fraction: f64) -> Vec<ResolvedEffect> {
        if !self.take_stack(i, Stack::Regen) {
            return Vec::new();
        }
        let amount = self.scaled_to(i, fraction);
        self.fighters[i].regen += amount;
        let regen = self.fighters[i].regen;
        vec![ResolvedEffect {
            modifier_flag: None,
            target_id: self.fighters[i].combatant_id.clone(),
            kind: EffectKind::StatusApplied,
            amount: Some(regen),
            status: Some("regen".to_string()),
            hp_after: self.fighters[i].hp,
        }]
    }

    /// A Mending Draught: a set share of their max HP, spread evenly over its drips. Regen
    /// fades in whole points, so a small hero would get half the share a big one does.
    fn grant_mending(&mut self, i: usize, share: f64) -> Vec<ResolvedEffect> {
        if !self.take_stack(i, Stack::Regen) {
            return Vec::new();
        }
        self.fighters[i].mending = (self.fighters[i].mending.0 + self.scaled_to(i, share), self.mending_drips);
        let drip = self.fighters[i].regen + self.fighters[i].mending_drip();
        self.status_effect(i, "regen", drip)
    }

    /// Whether `i` may take another stack of a lasting effect, and book it if so.
    /// Every stacking effect answers to the same ceiling, so "how many of these can I
    /// hold" is one number a player learns once rather than four they discover.
    fn take_stack(&mut self, i: usize, which: Stack) -> bool {
        let cap = self.max_effect_stacks;
        let held = match which {
            Stack::Regen => &mut self.fighters[i].regen_stacks,
            Stack::Evasion => &mut self.fighters[i].evasion_stacks,
            Stack::Atk => &mut self.fighters[i].atk_stacks,
        };
        if *held >= cap {
            return false;
        }
        *held += 1;
        true
    }

    /// Grant Evasion (a temporary dodge bonus) under the stack ceiling.
    /// Every living hero in the fight, joined allies included.
    ///
    /// Both of these were open-coded at a dozen call sites with the same three-line filter,
    /// which is the shape a rule drifts in: `gauge_update_msgs` re-deriving the party filter
    /// inline is exactly how a watcher stopped receiving the one message that moves.
    fn living_allies(&self) -> Vec<usize> {
        self.fighters
            .iter()
            .enumerate()
            .filter(|(_, f)| f.alive && f.kind == CombatantKind::Player)
            .map(|(i, _)| i)
            .collect()
    }

    /// Every living enemy in the fight.
    fn living_enemies(&self) -> Vec<usize> {
        self.fighters
            .iter()
            .enumerate()
            .filter(|(_, f)| f.alive && f.kind != CombatantKind::Player)
            .map(|(i, _)| i)
            .collect()
    }

    /// Who a blow falls on when its own target is gone.
    fn first_foe(&self) -> Option<usize> {
        let foes = self.living_enemies();
        foes.iter().copied().find(|&i| self.fighters[i].fade.is_none()).or(foes.first().copied())
    }

    fn grant_evasion(&mut self, i: usize, amount: f64) -> Vec<ResolvedEffect> {
        if amount <= 0.0 || !self.take_stack(i, Stack::Evasion) {
            return Vec::new();
        }
        self.fighters[i].evasion = (self.fighters[i].evasion + amount).min(0.95);
        let pct = (self.fighters[i].evasion * 100.0).round() as i32;
        vec![ResolvedEffect {
            modifier_flag: None,
            target_id: self.fighters[i].combatant_id.clone(),
            kind: EffectKind::StatusApplied,
            amount: Some(pct),
            status: Some("evasion".to_string()),
            hp_after: self.fighters[i].hp,
        }]
    }

    /// Raise `i`'s attack for the rest of the fight by a share of its OWN base — under
    /// the same ceiling, so five Tempering Blows is the most anyone can carry.
    fn grant_atk(&mut self, i: usize, fraction: f64) -> Vec<ResolvedEffect> {
        if !self.take_stack(i, Stack::Atk) {
            return Vec::new();
        }
        let bonus = ((self.fighters[i].base_atk as f64) * fraction).round().max(1.0) as i32;
        self.fighters[i].atk += bonus;
        let atk = self.fighters[i].atk;
        vec![ResolvedEffect {
            modifier_flag: None,
            target_id: self.fighters[i].combatant_id.clone(),
            kind: EffectKind::StatusApplied,
            amount: Some(atk),
            status: Some("tempered".to_string()),
            hp_after: self.fighters[i].hp,
        }]
    }

    /// Metal plates (DG-172): each stops one whole blow and breaks.
    fn grant_barrier(&mut self, i: usize, amount: i32) -> Vec<ResolvedEffect> {
        let f = &mut self.fighters[i];
        let amount = amount.min(i32::from(self.max_effect_stacks) - f.barrier);
        if amount <= 0 {
            return Vec::new();
        }
        if f.barrier == 0 {
            f.plate_turns = 0;
        }
        f.barrier += amount;
        vec![ResolvedEffect { modifier_flag: None,
            target_id: self.fighters[i].combatant_id.clone(),
            kind: EffectKind::StatusApplied,
            amount: Some(amount),
            status: Some("barrier".to_string()),
            hp_after: self.fighters[i].hp,
        }]
    }

    /// Index of a player-chosen ally target, if `target_id` names a **living player
    /// ally** — the guard that keeps aimed heals/items from ever healing an enemy (or
    /// a corpse). `None` means "no valid manual pick", so callers fall back to their
    /// default (most-wounded ally for heals, the actor for items).
    fn ally_target(&self, target_id: Option<&str>) -> Option<usize> {
        let id = target_id?;
        self.idx(id)
            .filter(|&t| self.fighters[t].alive && self.fighters[t].kind == CombatantKind::Player)
    }

    /// Index of the most-wounded living ally (lowest HP fraction), falling back to
    /// the caster if no other ally is hurt. Used to auto-target Resonant skills.
    fn most_wounded_ally(&self, caster_i: usize) -> usize {
        self.fighters
            .iter()
            .enumerate()
            .filter(|(_, f)| f.alive && f.kind == CombatantKind::Player)
            .min_by(|(_, a), (_, b)| {
                let fa = a.hp as f64 / a.max_hp.max(1) as f64;
                let fb = b.hp as f64 / b.max_hp.max(1) as f64;
                a.fade.is_none().cmp(&b.fade.is_none()).then(fa.total_cmp(&fb))
            })
            .map(|(i, _)| i)
            .unwrap_or(caster_i)
    }

    /// Resonant healer skills, applied to `target_i` (a resolved living ally — either
    /// the player's pick or the most-wounded default; see [`Battle::resolve_skill`]):
    /// - `transfuse`  — heal the ally, paying part of the heal from the Resonant's HP.
    /// - `regen_boon` — grant the ally the Regen status.
    /// - `ward`       — grant the ally Barrier.
    fn resolve_resonant(&mut self, caster_i: usize, skill: &str, target_i: usize) -> Vec<ResolvedEffect> {
        // The deep kit (L16+) is seven abilities of one shape — heal, Regen, Barrier,
        // paid in the caster's own HP, on one ally or all of them — so it resolves
        // from the table rather than seven near-identical arms.
        if let Some(boon) = self.resonant_deep.get(skill) {
            return self.apply_ally_boon(caster_i, target_i, boon);
        }
        match skill {
            // The order's whole reason to exist: a hero who has FALLEN stands back up.
            // Nothing else in the game raises the dead mid-fight, which is why it is one
            // call a battle and why it costs the caster most of what it has.
            "second_life" => {
                let allies: Vec<usize> = self
                    .fighters
                    .iter()
                    .enumerate()
                    .filter(|(_, f)| f.kind == CombatantKind::Player)
                    .map(|(i, _)| i)
                    .collect();
                let mut effects = Vec::new();
                for a in allies {
                    if a == caster_i {
                        continue;
                    }
                    if self.fighters[a].alive {
                        let heal = self.scaled_to(a, self.resonant_second_life_heal_fraction);
                        effects.extend(self.apply_heal(a, heal));
                    } else {
                        let frac = self.resonant_second_life_revive_fraction;
                        let fx = self.raise_fallen(a, frac);
                        effects.extend(fx);
                    }
                }
                let cost = self.scaled_to(caster_i, self.resonant_second_life_self_cost);
                let (paid, after) = self.fighters[caster_i].pay(cost);
                effects.push(ResolvedEffect {
                    modifier_flag: None,
                    target_id: self.fighters[caster_i].combatant_id.clone(),
                    kind: EffectKind::Damage,
                    amount: Some(paid),
                    status: Some("transfuse".to_string()),
                    hp_after: after,
                });
                effects
            }
            "transfuse" => {
                let heal = ((self.fighters[caster_i].max_hp as f64)
                    * self.resonant_transfuse_heal_fraction)
                    .round() as i32;
                let cost = ((heal as f64) * self.resonant_transfuse_cost_fraction).round() as i32;
                let mut effects = self.apply_heal(target_i, heal);
                // The Resonant pays its own HP (never below 1 — it doesn't suicide).
                let (paid, after) = self.fighters[caster_i].pay(cost);
                effects.push(ResolvedEffect { modifier_flag: None,
                    target_id: self.fighters[caster_i].combatant_id.clone(),
                    kind: EffectKind::Damage,
                    amount: Some(paid),
                    status: Some("transfuse".to_string()),
                    hp_after: after,
                });
                effects
            }
            "regen_boon" => {
                let fx = self.grant_regen(target_i, self.resonant_boon_regen_fraction);
                self.paid_for(caster_i, self.resonant_boon_self_cost, fx)
            }
            _ => {
                // ward
                let fx = self.grant_barrier(target_i, self.resonant_ward_plates);
                self.paid_for(caster_i, self.resonant_ward_self_cost, fx)
            }
        }
    }

    /// `given`, and `share` of the giver's own max HP for it. Nothing, for a gift nobody could take.
    fn paid_for(&mut self, caster_i: usize, share: f64, mut given: Vec<ResolvedEffect>) -> Vec<ResolvedEffect> {
        if given.is_empty() {
            return given;
        }
        let cost = self.scaled_to(caster_i, share);
        let (paid, after) = self.fighters[caster_i].pay(cost);
        given.push(ResolvedEffect {
            modifier_flag: None,
            target_id: self.fighters[caster_i].combatant_id.clone(),
            kind: EffectKind::Damage,
            amount: Some(paid),
            status: Some("transfuse".to_string()),
            hp_after: after,
        });
        given
    }

    /// Drop this fighter's lapsed timed statuses.
    ///
    /// ⚠️ **A TELL THAT OUTLIVES ITS EFFECT IS A LIE, and this used to run only as a fighter
    /// took its own turn.** Every timed status therefore kept riding the wire from the tick it
    /// lapsed until that fighter next acted — for a slow creature, several seconds. The gauge
    /// had long since resumed filling while the bar still drew the little wall holding it, so
    /// the one mechanic whose whole job is to be READ said the opposite of what the engine
    /// was doing. It is swept for everybody every tick now, which is what makes `pinned`,
    /// `hasted`, `marked` and every future timed tell mean "right now".
    ///
    /// An AFFLICTION is exempt because it does not wear off at all: it holds until something
    /// cures it, so a poisoned party spends a turn on the cure instead of waiting out a timer.
    fn expire_statuses(&mut self, i: usize) {
        let now = self.tick_count;
        self.fighters[i]
            .timed_statuses
            .retain(|(n, until)| *until > now || meld_proto::statuses::is_affliction(n));
    }

    /// Start-of-turn upkeep for a fighter: apply Regen (heal) then decay Barrier.
    /// Returned effects are prepended to the turn's resolution.
    fn start_of_turn(&mut self, i: usize) -> Vec<ResolvedEffect> {
        let mut effects = Vec::new();
        // Timed ability statuses: expire the stale, then tick the DoTs
        // (poison/burn burn a max-HP fraction each of the victim's turns,
        // typed — so an immunity/absorption profile applies to the DoT too).
        //
        // The sweep also runs every tick for everybody (see `expire_statuses`); it is kept
        // here because a turn can arrive from a landing CHANNEL as well as from the gauge,
        // and this is the one point both paths pass through before any effect is rolled.
        self.expire_statuses(i);
        let dots: Vec<String> = self.fighters[i]
            .timed_statuses
            .iter()
            .filter(|(n, _)| is_dot_status(n))
            .map(|(n, _)| n.clone())
            .collect();
        for name in dots {
            if !self.fighters[i].alive {
                break;
            }
            let (frac, ty) = match name.as_str() {
                "burn" => (self.burn_dot_fraction, DamageType::Fire),
                "wasting" => (self.wasting_dot_fraction, DamageType::Shadow),
                _ => (self.poison_dot_fraction, DamageType::Poison),
            };
            let raw = ((self.fighters[i].max_hp as f64) * frac).round() as i32;
            if raw > 0 {
                let mut fx = self.apply_typed_damage(i, raw, ty);
                for e in &mut fx {
                    if matches!(e.kind, EffectKind::Damage) && e.status.is_none() {
                        e.status = Some(name.clone());
                    }
                }
                effects.extend(fx);
            }
        }
        if self.fighters[i].barrier > 0 {
            let f = &mut self.fighters[i];
            f.plate_turns += 1;
            if f.plate_turns >= self.plate_lasts_turns {
                f.plate_turns = 0;
                f.barrier -= 1;
            }
        }
        // Evasion (Shifter Flicker) fades a fixed amount each of the holder's turns.
        if self.fighters[i].evasion > 0.0 {
            self.fighters[i].evasion =
                (self.fighters[i].evasion - self.shifter_flicker_decay).max(0.0);
            if self.fighters[i].evasion <= 0.0 {
                self.fighters[i].evasion_stacks = 0;
            }
        }
        effects
    }

    /// Offensive Manifestation tick: `spell_power * mult * stacks` psychic damage
    /// to the Focus's aimed enemy, **ignoring defence** (def treated as 0). Scales
    /// with the Psyker's Mnd (which feeds `spell_power`), not its physical atk.
    fn tick_offense(
        &mut self,
        psyker_i: usize,
        kind: &str,
        mult: f64,
        stacks: u8,
        target_id: Option<&str>,
    ) -> Vec<ResolvedEffect> {
        let Some(t) = self.focus_enemy_target(psyker_i, kind, target_id) else {
            return Vec::new();
        };
        let power = self.fighters[psyker_i].spell_power;
        let dmg = ((power as f64) * mult * stacks as f64).round() as i32;
        // Manifestations are psychic — MIND-typed, so elemental profiles apply.
        let mut effects = self.apply_ability_damage(t, dmg.max(self.min_damage), DamageType::Mind);
        // Expansion (the doc's passive on Gravity Well, generalised): the Focus also
        // reaches other living enemies, for a share of the tick. A controller should widen
        // with level — the alternative, hitting the one target harder, is the one thing
        // this class is not for.
        let extra = self.expansion_reach(psyker_i);
        if extra > 0 {
            let spill = (dmg as f64 * self.psyker_expansion_mult).round() as i32;
            let others: Vec<usize> = self
                .fighters
                .iter()
                .enumerate()
                .filter(|(i, f)| {
                    *i != t && f.alive && f.kind == CombatantKind::Monster && f.hp > 0
                })
                .map(|(i, _)| i)
                .take(extra)
                .collect();
            for o in others {
                effects.extend(self.apply_ability_damage(o, spill.max(self.min_damage), DamageType::Mind));
            }
        }
        effects
    }

    /// How many enemies BEYOND its own target an offensive Focus reaches, from the
    /// Psyker's level. Zero until Expansion unlocks, so an early Psyker still picks one
    /// creature and grinds it.
    fn expansion_reach(&self, psyker_i: usize) -> usize {
        let level = self.fighters[psyker_i].level;
        if self.psyker_expansion_at <= 0 || level < self.psyker_expansion_at {
            return 0;
        }
        let step = self.psyker_expansion_per_level.max(1);
        let grown = 1 + (level - self.psyker_expansion_at) / step;
        grown.clamp(1, self.psyker_expansion_cap.max(1)) as usize
    }

    /// Control Manifestation tick: drain the aimed enemy's ATB gauge, delaying its turns.
    fn tick_control(
        &mut self,
        psyker_i: usize,
        kind: &str,
        stacks: u8,
        target_id: Option<&str>,
    ) -> Vec<ResolvedEffect> {
        let Some(t) = self.focus_enemy_target(psyker_i, kind, target_id) else {
            return Vec::new();
        };
        let drain = self.psyker_anchor_gauge_drain * stacks as f64;
        self.deny_gauge(t, Some(drain));
        vec![ResolvedEffect { modifier_flag: None,
            target_id: self.fighters[t].combatant_id.clone(),
            kind: EffectKind::StatusApplied,
            amount: None,
            status: Some("slowed".to_string()),
            hp_after: self.fighters[t].hp,
        }]
    }

    /// Items (slice content). `elixir` fully heals; `salve` (and the default) heals
    /// `item_heal_fraction` of max HP. Applied to the chosen living ally if the player
    /// picked one, else the actor (the classic self-use default).
    fn resolve_item(
        &mut self,
        actor_i: usize,
        item_id: Option<&str>,
        target_id: Option<&str>,
        action_id: Option<Id>,
    ) -> Resolution {
        use meld_proto::consumables::{self as con, ConsumableEffect as E};
        // A revive is the one item that AIMS AT THE DEAD: every other targeting
        // helper skips them, so resolve it before the usual ally pick.
        let reviving = con::consumable(item_id.unwrap_or(""))
            .map(|c| c.effect == E::Revive)
            .unwrap_or(false);
        let target_i = if reviving {
            match self.fallen_hero(target_id) {
                Some(i) => i,
                None => {
                    self.reset_gauge(actor_i);
                    return self.resolution(actor_i, BattleActionKind::Item, action_id, Vec::new());
                }
            }
        } else {
            self.ally_target(target_id).unwrap_or(actor_i)
        };
        let max_hp = self.fighters[target_i].max_hp;
        // GR-4: a potion does what its registry entry says. An unknown item id keeps
        // the old fraction-heal behaviour, so an older client cannot be stranded.
        let def = con::consumable(item_id.unwrap_or("bloom_salve"));
        let effect = def.map(|c| c.effect).unwrap_or(E::Heal);
        // MS-1: the trophy line is the same effects at a bigger dose. `potency` is
        // how many steps up its own ladder a potion sits; step 0 is the standard
        // dose, so every potion that predates the ladder is untouched.
        let dose = self
            .consumable_potency_per_step
            .powi(def.map(|c| c.potency).unwrap_or(0).max(0));
        if let Some(only) = def.and_then(|c| c.only_class) {
            let holder = meld_proto::equipment::class_from_key(&self.fighters[actor_i].class_key);
            if holder != Some(only) {
                self.reset_gauge(actor_i);
                return self.resolution(actor_i, BattleActionKind::Item, action_id, Vec::new());
            }
        }
        let effects = match effect {
            // THROWN at the whole encounter. A share of the thrower's own attack, landed on
            // every living enemy — the all-enemy tier, priced by the COUNT in the pouch
            // rather than by the number per target.
            E::ThrownAll => {
                let ty = def
                    .and_then(|c| c.damage_type)
                    .unwrap_or(crate::UNARMED_ATTACK_TYPE);
                let raw = (((self.fighters[actor_i].atk as f64) * self.thrown_atk_mult * dose)
                    .round() as i32)
                    .max(self.min_damage);
                let enemies: Vec<usize> = self
                    .fighters
                    .iter()
                    .enumerate()
                    .filter(|(_, f)| f.alive && f.kind != CombatantKind::Player)
                    .map(|(i, _)| i)
                    .collect();
                let mut out = Vec::new();
                for t in enemies {
                    out.extend(self.apply_ability_damage(t, raw, ty));
                }
                out
            }
            E::Revive => {
                let fraction = (self.revive_hp_fraction * dose).min(1.0);
                self.raise_fallen(target_i, fraction)
            }
            // The XP a mote carries is banked by the run, not the battle: the engine
            // has no notion of persistent progression.
            E::Experience => self.status_effect(target_i, "insight", 1),
            E::FullHeal => self.apply_heal(target_i, max_hp),
            E::Heal => {
                let raw = ((max_hp as f64) * self.item_heal_fraction * dose).round() as i32;
                self.apply_heal(target_i, raw)
            }
            E::Barrier => {
                let amount = ((self.consumable_barrier as f64) * dose).round().max(1.0) as i32;
                self.grant_barrier(target_i, amount)
            }
            E::Cleanse => self.cure(target_i, meld_proto::statuses::Family::Mind),
            E::Panacea => self.cure(target_i, meld_proto::statuses::Family::All),
            E::Regen => {
                self.grant_mending(target_i, (self.mending_share * dose).min(1.0))
            }
            E::Evasion => {
                let pct = ((self.consumable_evasion_pct as f64) * dose).round() as i32;
                self.grant_evasion(target_i, pct as f64 / 100.0)
            }
            E::Adrenaline => {
                // Inert on a class with no Adrenaline to bank, exactly like the
                // matching keyword affix — the bottle is not wasted, it just does
                // nothing, and the client greys it for non-Explorers.
                let max = self.fighters[target_i].adrenaline_max;
                let banked = ((self.consumable_adrenaline as f64) * dose).round() as i32;
                let amount = banked.min(max);
                self.fighters[target_i].adrenaline =
                    (self.fighters[target_i].adrenaline + amount).min(max);
                self.status_effect(target_i, "adrenaline", amount)
            }
        };
        // The action still belongs to the actor (its gauge/stance reset), even when
        // the heal lands on an ally.
        self.fighters[actor_i].defending = false;
        self.reset_gauge(actor_i);
        self.resolution(actor_i, BattleActionKind::Item, action_id, effects)
    }

    /// One `StatusApplied` effect, for a potion that grants a state rather than HP.
    fn status_effect(&self, i: usize, status: &str, amount: i32) -> Vec<ResolvedEffect> {
        vec![ResolvedEffect {
            modifier_flag: None,
            target_id: self.fighters[i].combatant_id.clone(),
            kind: EffectKind::StatusApplied,
            amount: Some(amount),
            status: Some(status.to_string()),
            hp_after: self.fighters[i].hp,
        }]
    }

    /// Heal the actor by `raw` (min 1), capped at max HP; report the actual gain. It saves
    /// someone fading.
    fn apply_heal(&mut self, actor_i: usize, raw: i32) -> Vec<ResolvedEffect> {
        if let Some(drunk) = self.the_seed_drinks(actor_i, raw) {
            return drunk;
        }
        // CARE TAKES THE WHEEL BACK: a frenzy ends when someone tends to you — so a mender
        // answers a berserk ally rather than the party racing to out-damage them. The Regen
        // drip does not (`Battle::mend`), or a party holding Regen is simply immune to it.
        let mut out = self.mend(actor_i, raw);
        out.extend(self.mends_down_the_chain(actor_i, raw));
        let calmed = self.shake_off(actor_i, meld_proto::statuses::CLEARED_BY_HEALING);
        out.extend(calmed);
        // The same side, because an absorbed hit heals too, and its "healer" is the enemy.
        if self.active_actor.is_some_and(|healer| {
            healer != actor_i && self.fighters[healer].kind == self.fighters[actor_i].kind
        }) {
            out.extend(self.shake_off(actor_i, meld_proto::statuses::CLEARED_BY_ANOTHERS_HEALING));
        }
        out
    }

    /// Assemble a non-flee, non-auto player [`Resolution`].
    fn resolution(
        &self,
        actor_i: usize,
        action: BattleActionKind,
        action_id: Option<Id>,
        effects: Vec<ResolvedEffect>,
    ) -> Resolution {
        Resolution { ability: None, damage_type: None, callout_text: None,
            action_id,
            actor_id: self.fighters[actor_i].combatant_id.clone(),
            action,
            auto: false,
            flee_success: None,
            effects,
        }
    }

    fn resolve_defend(&mut self, actor_i: usize, action_id: Option<Id>, auto: bool) -> Resolution {
        self.fighters[actor_i].defending = true;
        self.reset_gauge(actor_i);
        // AFTER `reset_gauge`, which is what ENDS a brace — setting it before would have this
        // turn's guard cleared by the very call that spends the turn it was bought with.
        self.fighters[actor_i].braced = true;
        self.fighters[actor_i].counter_ready = true;
        Resolution { ability: None, damage_type: None, callout_text: None,
            action_id,
            actor_id: self.fighters[actor_i].combatant_id.clone(),
            action: BattleActionKind::Defend,
            auto,
            flee_success: None,
            effects: Vec::new(),
        }
    }

    fn resolve_flee(&mut self, actor_i: usize, action_id: Option<Id>) -> Resolution {
        // combat-atb.md flee formula. Spike: single Center-Hub-Forest party, so
        // the encounter-above-party tier gap is 0; the full multi-tier gap lands
        // with deeper encounters.
        let tier_gap = 0;
        // A distracted creature has lost the thread, so this is when a party gets out. The
        // Explorer's Distract is the order's answer to "we should not be in this fight".
        let distracted_foe = self
            .fighters
            .iter()
            .enumerate()
            .any(|(i, f)| f.alive && f.kind != CombatantKind::Player && self.is_distracted(i));
        let bonus = if distracted_foe { self.explorer_misdirection_flee_bonus } else { 0.0 };
        let held = self.fighters.iter().any(|f| f.alive && f.unbeatable);
        let chance = if held { 0.0 } else { (self.flee_chance(tier_gap) + bonus).min(1.0) };
        let roll = self.next_rand_unit();
        let success = roll < chance;
        self.fighters[actor_i].defending = false;
        self.reset_gauge(actor_i);
        if success {
            for f in &mut self.fighters {
                if f.kind == CombatantKind::Player {
                    f.alive = false; // leaves the battle
                    f.fade = None;
                }
            }
        }
        Resolution { ability: None, damage_type: None, callout_text: None,
            action_id,
            actor_id: self.fighters[actor_i].combatant_id.clone(),
            action: BattleActionKind::Flee,
            auto: false,
            flee_success: Some(success),
            effects: Vec::new(),
        }
    }

    /// A creature's turn. It targets the first living fighter *hostile to its
    /// faction* — a player, or a rival-faction creature — so a mixed-faction
    /// encounter has creatures fighting each other as well as the party. A
    /// `flees` creature bolts (leaves the battle) once its HP is low.
    /// `CR-11`: would this creature spend its turn CALLING for the rest of its pack?
    ///
    /// Only a leader, only once, and only when it is actually losing — which is either of
    /// two readings of "losing", because a pack fight has two shapes. A party that focuses
    /// the leader drops its HP; a party that clears the littles first leaves it alone. Both
    /// are the moment a beast shouts for help, and covering only one of them would make the
    /// call invisible against whichever line the player happened to take.
    ///
    /// Deliberately NOT an authored ability. An ordinary pack leader has no kit at all
    /// (`signature_ability` returns `None` for it), and adding one would drag every leader
    /// into the boss ability machinery — where an ability's `weight` is also read as its
    /// RARITY, so a new low-weight row would silently become the CN-7 rebuke of every boss
    /// that got it.
    fn wants_to_call(&self, i: usize) -> bool {
        let f = &self.fighters[i];
        if f.pack_role != PackRole::Leader || f.called || !f.alive || f.max_hp <= 0 {
            return false;
        }
        let hurt = (f.hp as f64) < (f.max_hp as f64) * self.pack_call_hp_fraction;
        let faction = &f.faction;
        let alone = !self
            .fighters
            .iter()
            .any(|m| m.alive && m.pack_role == PackRole::Minion && &m.faction == faction);
        hurt || alone
    }

    fn resolve_monster_turn(&mut self, actor_i: usize) -> Option<Resolution> {
        if let Some(gone) = self.had_enough(actor_i) {
            return Some(gone);
        }
        // Skittish creatures flee a losing battle instead of attacking.
        if self.fighters[actor_i].flees && self.fighters[actor_i].fade.is_none() && !self.fights_in_stages(actor_i) {
            let f = &self.fighters[actor_i];
            let low = (f.hp as f64) < (f.max_hp as f64) * self.creature_flee_hp_fraction;
            if low && f.max_hp > 0 {
                return Some(self.bolt(actor_i));
            }
        }

        if let Some(up) = self.gather_up(actor_i) {
            return Some(up);
        }
        // CR-11: A PACK LEADER IN TROUBLE CALLS THE REST OF ITS PACK.
        //
        // The overworld reaches much further than `[ai] group_radius`, which is the whole
        // point of the mechanic: a pack that lost members to drift, to a turf war, or to
        // the party's opening turns can still get them back — and the party learns that
        // cutting the littles down first has a cost as well as a benefit. It is priced by
        // the one thing a creature has to spend: the CALL IS ITS TURN. Once a fight, and
        // only when it is genuinely losing, so it reads as a beast in trouble rather than
        // as a second health bar.
        if self.wants_to_call(actor_i) {
            self.fighters[actor_i].called = true;
            self.reset_gauge(actor_i);
            let id = self.fighters[actor_i].combatant_id.clone();
            // Reported, not resolved: the engine has no overworld. Whoever is close
            // enough arrives through `join`, the raid-merge door.
            self.pending_events.push(Event::Howled { combatant_id: id.clone() });
            return Some(Resolution { ability: None, damage_type: None,
                // Shouted for the same reason a gang-up mark is: creatures appearing
                // mid-fight with no explanation reads as the game cheating.
                callout_text: Some("A CALL GOES UP FOR THE PACK!".to_string()),
                action_id: None,
                actor_id: id.clone(),
                action: BattleActionKind::Skill,
                auto: true,
                flee_success: None,
                effects: vec![ResolvedEffect {
                    modifier_flag: None,
                    target_id: id,
                    kind: EffectKind::StatusApplied,
                    amount: None,
                    status: Some("calling".to_string()),
                    hp_after: self.fighters[actor_i].hp,
                }],
            });
        }

        // Attack the *weakest* living fighter hostile to this creature's faction —
        // a player, or a rival-faction creature. Going for the lowest HP means a
        // wounded rival draws a creature away from the party, so a mixed-faction
        // encounter naturally has creatures turning on each other.
        // CR-9: who this creature goes for is its own profile's business, and a ganging
        // pack says out loud when it picks or moves its mark.
        let (target, shout) = self.choose_target(actor_i);
        let target_i = target?;
        let atk = self.fighters[actor_i].atk;
        let def = self.fighters[target_i].def;
        let defending = self.fighters[target_i].defending || self.covered_by_the_chain(target_i);
        let basic_type = self.fighters[actor_i].basic_attack_type;
        let effects = match self.roll_dodge(target_i) {
            Some(dodge) => dodge,
            None => {
                let raw = self.damage(atk, def, defending);
                self.apply_typed_damage(target_i, raw, basic_type)
            }
        };
        self.reset_gauge(actor_i);
        Some(Resolution { ability: None, damage_type: None,
            // A pack converging on your healer with no explanation reads as the game
            // cheating, so the mark is shouted on the turn it is set or moved — the same
            // bubble a telegraphed ability uses.
            callout_text: shout,
            action_id: None,
            actor_id: self.fighters[actor_i].combatant_id.clone(),
            action: BattleActionKind::Attack,
            auto: false,
            flee_success: None,
            effects,
        })
    }

    /// One monster turn under the ability AI (spec §2): flee check first, then
    /// filter the pool (level gate, cooldown, HP threshold), mix in the basic
    /// attack, and roll a weighted choice. A telegraphed pick starts a channel
    /// (emitting [`Event::TelegraphStarted`]) and returns `None` — the cast
    /// lands via `tick` step 1b at `executes_at`.
    /// The creature's REBUKE: the **rarest** thing in its book — its lowest-weight ability it
    /// has the level for.
    ///
    /// Rarest rather than biggest, and that is the whole design: "an attack it would not
    /// normally do" IS the low-weight entry, and picking by weight means the variety comes
    /// out of the kits that are already authored rather than out of a new field on all 52 of
    /// them. A boss whose scarcest entry is a self-heal comes back up and MENDS; one whose
    /// scarcest is a telegraphed ruin comes back swinging. Both are announced — a telegraph
    /// shouts, and an instant ability has its own callout — so the rebuke is always legible.
    ///
    /// `None` for a creature with no authored kit, which is what keeps this to things that
    /// have something to answer WITH, without anything having to declare itself a boss.
    /// Extra parties past the first this fighter is sized for — 0 for everything ordinary.
    fn raid_extra(&self, i: usize) -> f64 {
        f64::from(self.fighters[i].raid_parties.saturating_sub(1))
    }

    /// How much likelier a PARTY-WIDE ability is to be rolled for this fighter (1.0 = not).
    ///
    /// The bias lives here rather than in the pool on purpose: the authored weights are also
    /// read as *rarity* by `signature_ability`, so scaling them in place would quietly make a
    /// raid boss's rebuke its small single-target poke where the ordinary version of the same
    /// boss answers with its apocalypse — a raid tier weakening the fight it is meant to
    /// escalate. Measured, that hit five of the ten authored bosses.
    fn wide_weight_mult(&self, i: usize) -> f64 {
        1.0 + self.raid_wide_weight_per_party.max(0.0) * self.raid_extra(i)
    }

    /// How much sooner a party-wide ability comes back for this fighter (1.0 = not).
    fn wide_cooldown_div(&self, i: usize) -> f64 {
        1.0 + self.raid_wide_cooldown_per_party.max(0.0) * self.raid_extra(i)
    }

    /// The rebuke's pick: the RAREST thing in this creature's book, by its **authored**
    /// weight. Deliberately not the biased weight — a raid tier changes how often you see an
    /// ability, never what counts as its signature.
    fn signature_ability(&self, i: usize) -> Option<usize> {
        let level = self.fighters[i].level;
        self.fighters[i]
            .abilities
            .iter()
            .enumerate()
            .filter(|(_, a)| a.min_level <= level && self.in_form(i, a))
            .min_by_key(|(_, a)| a.weight)
            .map(|(idx, _)| idx)
    }

    /// A boss answers with the wind-up it has used least. Knocked back every round, one that always
    /// answered with its rarest asked the same thing of a party all fight.
    pub(crate) fn rebuke(&self, i: usize) -> Option<usize> {
        let f = &self.fighters[i];
        let rarest = self.signature_ability(i);
        if f.boss_kind.is_empty() || meld_proto::bosses::fights_as_he_always_did(&f.boss_kind) {
            return rarest;
        }
        let condition = f.condition();
        let open = f.abilities.iter().enumerate().filter(|(idx, a)| {
            a.telegraph_ticks > 0
                && a.min_level <= f.level
                && a.when.is_none_or(|w| condition >= Some(w))
                && self.in_form(i, a)
                && !self.trial_bars(i, *idx)
        });
        let least = open.min_by_key(|(idx, a)| (f.wound_up.get(idx).copied().unwrap_or(0), a.weight));
        least.map(|(idx, _)| idx).or(rarest)
    }

    fn take_monster_turn(&mut self, actor_i: usize, events: &mut Vec<Event>) -> Option<Resolution> {
        let now = self.tick_count;
        if let Some(late) = self.fighters[actor_i].late {
            return self.swing_late(actor_i, late);
        }
        self.trial_grip(actor_i, events);
        // Before the rebuke, or a party knocking its gauge every round is never asked anything.
        if let Ok(turn) = self.begin_trial(actor_i, events) {
            return turn;
        }
        self.call_another(actor_i);
        self.picks_one_up(actor_i);
        self.grows_hotter(actor_i);
        self.bolts_another_on(actor_i);
        self.a_grub_hatches(actor_i);
        self.is_waited_on(actor_i, events);
        if self.trial_only_strikes(actor_i) {
            return self.resolve_monster_turn(actor_i);
        }
        if self.fighters[actor_i].signals.is_some() {
            if self.light_lamp(actor_i, events) {
                return None;
            }
            return self.resolve_monster_turn(actor_i);
        }
        if self.fighters[actor_i].gathers.is_some_and(|g| g.machines) {
            return self.wind_turn(actor_i);
        }
        if let Some(sown) = self.sow(actor_i) {
            return Some(sown);
        }
        if self.bud(actor_i, events) {
            return None;
        }
        if let Some(w) = self.fighters[actor_i].waits {
            return self.waiter_turn(actor_i, w);
        }
        if let Some(h) = self.fighters[actor_i].holds {
            return Some(self.chair_turn(actor_i, h));
        }
        if let Some(d) = self.fighters[actor_i].dines {
            return Some(self.guest_turn(actor_i, d));
        }
        // THE REBUKE. Its turn was taken, so this one is its signature — not a rolled action,
        // and not gated on the cooldown: the cooldown is what paces a boss's own rhythm, and
        // this is the fight answering an interruption. Consumed whether or not it fires, so a
        // single knock buys a single rebuke.
        if self.fighters[actor_i].rebuke_pending {
            let idx = self.rebuke(actor_i);
            if !idx.is_some_and(|idx| self.trial_bars(actor_i, idx)) {
                self.fighters[actor_i].rebuke_pending = false;
                if let Some(idx) = idx {
                    return self.begin_ability(actor_i, idx, events);
                }
            }
        }
        let (condition, level, has_pool) = {
            let f = &self.fighters[actor_i];
            (f.condition(), f.level, !f.abilities.is_empty())
        };
        if !has_pool {
            // No authored pool (unknown kind): the classic basic-attack turn.
            return self.resolve_monster_turn(actor_i);
        }
        let eligible: Vec<(usize, i64)> = self.fighters[actor_i]
            .abilities
            .iter()
            .enumerate()
            .filter(|(idx, a)| {
                a.min_level <= level
                    && self.in_form(actor_i, a)
                    && self.fighters[actor_i]
                        .ability_ready_at
                        .get(idx)
                        .copied()
                        .unwrap_or(0)
                        <= now
                    && a.when.is_none_or(|w| condition >= Some(w))
                    && !self.trial_bars(actor_i, *idx)
            })
            .map(|(idx, a)| {
                let w = f64::from(a.weight.max(1));
                let w = if a.reaches_the_whole_party() {
                    w * self.wide_weight_mult(actor_i)
                } else {
                    w
                };
                (idx, (w.round() as i64).max(1))
            })
            .collect();
        let total: i64 =
            eligible.iter().map(|(_, w)| w).sum::<i64>() + self.basic_attack_weight.max(1) as i64;
        let mut roll = (self.next_rand_unit() * total as f64) as i64;
        for (idx, w) in eligible {
            if roll < w {
                return self.begin_ability(actor_i, idx, events);
            }
            roll -= w;
        }
        if self.underground(actor_i) {
            self.reset_gauge(actor_i);
            return None;
        }
        // The remaining weight band is the basic attack (also the flee check).
        let blow = self.resolve_monster_turn(actor_i);
        self.the_piston_follows(actor_i);
        blow
    }

    /// Commit to ability `idx`: cooldown starts now; a telegraphed ability
    /// enters channeling (shout now, land later), an instant one resolves here.
    fn begin_ability(
        &mut self,
        actor_i: usize,
        idx: usize,
        events: &mut Vec<Event>,
    ) -> Option<Resolution> {
        let (cooldown, telegraph, wide) = {
            let a = &self.fighters[actor_i].abilities[idx];
            (a.cooldown_ticks, a.telegraph_ticks, a.reaches_the_whole_party())
        };
        // A raid boss's wide rows come back sooner. Floored at the TELEGRAPH, never below: a
        // shout has to still mean something, and an ability ready again before the last cast
        // has landed would announce itself into a fight that never sees it arrive.
        let cooldown = if wide {
            ((f64::from(cooldown) / self.wide_cooldown_div(actor_i)).round() as i32)
                .max(telegraph.max(1))
        } else {
            cooldown
        };
        self.fighters[actor_i]
            .ability_ready_at
            .insert(idx, self.tick_count + cooldown.max(0) as u64);
        if telegraph > 0 && !self.out_of_patience(actor_i) {
            self.reset_gauge(actor_i);
            self.start_wind_up(actor_i, idx);
            events.extend(self.wind_up_of(actor_i));
            None
        } else {
            Some(self.resolve_ability(actor_i, idx, None, events))
        }
    }

    /// Whether a blow landing on `tick` would find this fighter.
    fn there_at(&self, i: usize, tick: u64) -> bool {
        let f = &self.fighters[i];
        f.alive && !f.away && f.phased_until <= tick && !self.enfolded(i)
    }

    fn wind_up_of(&self, i: usize) -> Option<Event> {
        let f = &self.fighters[i];
        let w = f.channel.filter(|_| f.alive)?;
        Some(Event::TelegraphStarted {
            combatant_id: f.combatant_id.clone(),
            callout_text: if w.grows.is_some() { String::new() } else { f.abilities[w.ability].callout_text.clone() },
            executes_at_tick: w.lands_at,
            target_id: w.aim.map(|t| self.fighters[t].combatant_id.clone()),
        })
    }

    /// Every blow in the air, for a player who was not there when it began.
    pub fn wind_ups(&self) -> Vec<Event> {
        (0..self.fighters.len()).filter_map(|i| self.wind_up_of(i)).collect()
    }

    /// A blow whose target will not be there goes to somebody else, and says so while that one
    /// can still answer it.
    fn turn_wind_ups(&mut self, events: &mut Vec<Event>) {
        for i in 0..self.fighters.len() {
            let Some(w) = self.fighters[i].channel.filter(|_| self.fighters[i].alive) else { continue };
            if w.aim.is_none_or(|t| self.there_at(t, w.lands_at)) {
                continue;
            }
            if self.fighters[i].signals.is_some() {
                self.fighters[i].channel = None;
                if !self.aim_lamp(i, events) {
                    self.show_machines();
                }
                continue;
            }
            let next = self.pick_weakest_hostile(i).filter(|&t| self.there_at(t, w.lands_at));
            if next.is_none() {
                continue;
            }
            self.fighters[i].channel = Some(Windup { aim: next, ..w });
            events.extend(self.wind_up_of(i));
        }
    }

    /// Resolve every effect of ability `idx` in order (spec §2 math). Reported
    /// as an auto `Skill` action; the callout rides along only for *instant*
    /// abilities (a channeled one already shouted via `telegraph_started`).
    fn resolve_ability(
        &mut self,
        actor_i: usize,
        idx: usize,
        aim: Option<usize>,
        events: &mut Vec<Event>,
    ) -> Resolution {
        let aim = aim.filter(|t| self.there_at(*t, self.tick_count));
        let ability = self.fighters[actor_i].abilities[idx].clone();
        // Not whose turn it is: a wind-up lands on nobody's.
        self.casts(self.trial.as_ref().is_some_and(|t| t.boss == actor_i));
        let mut effects = Vec::new();
        let mut let_through = Vec::new();
        for eff in &ability.effects {
            let targets = match (eff.target, aim) {
                (AbilityTarget::SingleEnemy, Some(t)) => vec![t],
                _ => self.ability_targets(actor_i, eff.target),
            };
            match eff.effect_kind {
                AbilityEffectKind::Damage => {
                    let raw = self.scaled_amount(actor_i, eff.scaling_base, eff.coefficient);
                    let ty = eff.damage_type.unwrap_or(DamageType::None);
                    for t in targets {
                        let_through.push(self.answered_share(t));
                        let raw = self.what_lands(raw, t);
                        if self.fighters[t].alive {
                            effects.extend(self.apply_ability_damage(t, raw, ty));
                        }
                    }
                }
                AbilityEffectKind::Heal => {
                    let raw = self.scaled_amount(actor_i, eff.scaling_base, eff.coefficient);
                    let raw = self.trial_tires(actor_i, raw);
                    let raw = (f64::from(raw) * self.share_of_all(actor_i, &let_through)).round() as i32;
                    for t in targets {
                        if self.fighters[t].alive {
                            effects.extend(self.apply_heal(t, raw));
                        }
                    }
                }
                AbilityEffectKind::AtbManipulation => {
                    // `coefficient` is the gauge fraction added (+) or drained (−).
                    let delta = eff.coefficient.unwrap_or(0.0);
                    for t in targets {
                        if !self.fighters[t].alive || self.warded.contains(&t) {
                            continue;
                        }
                        let own = t == actor_i || !self.hostile_to(actor_i, t);
                        let share = if own { self.share_of_all(actor_i, &let_through) } else { self.answered_share(t) };
                        let delta = delta * share;
                        if delta == 0.0 {
                            continue;
                        }
                        let f = &mut self.fighters[t];
                        f.gauge = (f.gauge + delta).clamp(0.0, 1.0);
                        // Left waiting on a part-full gauge it could neither act nor fill it.
                        f.awaiting &= f.gauge >= 1.0;
                        effects.push(ResolvedEffect {
                            target_id: f.combatant_id.clone(),
                            kind: EffectKind::StatusApplied,
                            amount: None,
                            status: Some(
                                if delta >= 0.0 { "hastened" } else { "slowed" }.to_string(),
                            ),
                            hp_after: f.hp,
                            modifier_flag: None,
                        });
                    }
                }
                AbilityEffectKind::Status => {
                    let name = eff.status_name.clone().unwrap_or_default();
                    let dur = eff.duration_ticks.unwrap_or(0).max(0) as u64;
                    if name.is_empty() || dur == 0 || (name == "dread" && self.trial_wants_strikes()) {
                        continue;
                    }
                    let until = self.tick_count + dur;
                    for t in targets {
                        if !self.fighters[t].alive || self.warded.contains(&t) || !self.takes_hold(t) {
                            continue;
                        }
                        let f = &mut self.fighters[t];
                        // Re-application refreshes the timer (no stacking).
                        if let Some(s) =
                            f.timed_statuses.iter_mut().find(|(n, _)| *n == name)
                        {
                            s.1 = s.1.max(until);
                        } else {
                            f.timed_statuses.push((name.clone(), until));
                        }
                        effects.push(ResolvedEffect {
                            target_id: f.combatant_id.clone(),
                            kind: EffectKind::StatusApplied,
                            amount: None,
                            status: Some(name.clone()),
                            hp_after: f.hp,
                            modifier_flag: None,
                        });
                    }
                }
                AbilityEffectKind::Steal => {
                    let Some(kind) = eff.steal_target_kind else {
                        continue;
                    };
                    for t in targets {
                        if !self.fighters[t].alive || self.warded.contains(&t) || !self.takes_hold(t) {
                            continue;
                        }
                        // Only players carry stealable goods; the server applies
                        // the actual deduction from the victim's run.
                        if let Some(pid) = self.fighters[t].player_id.clone() {
                            events.push(Event::Stolen {
                                victim_player_id: pid,
                                kind,
                            });
                            let label = match kind {
                                StealTargetKind::Chits => "stolen:chits",
                                StealTargetKind::Consumable => "stolen:consumable",
                                StealTargetKind::Material => "stolen:material",
                            };
                            effects.push(ResolvedEffect {
                                target_id: self.fighters[t].combatant_id.clone(),
                                kind: EffectKind::StatusApplied,
                                amount: None,
                                status: Some(label.to_string()),
                                hp_after: self.fighters[t].hp,
                                modifier_flag: None,
                            });
                        }
                    }
                }
            }
        }
        self.casts(false);
        self.reset_gauge(actor_i);
        Resolution { ability: Some(ability.ability_kind.clone()), damage_type: None,
            action_id: None,
            actor_id: self.fighters[actor_i].combatant_id.clone(),
            action: BattleActionKind::Skill,
            auto: true,
            flee_success: None,
            callout_text: if ability.telegraph_ticks == 0 {
                Some(ability.callout_text.clone())
            } else {
                None
            },
            effects,
        }
    }

    /// How much of a wind-up was let through, over everybody it struck.
    fn share_of_all(&self, caster: usize, struck: &[f64]) -> f64 {
        match struck.len() {
            0 => self.answered_share(caster),
            n => struck.iter().sum::<f64>() / n as f64,
        }
    }

    /// Targets for one ability effect. Enemy selection reuses the weakest-
    /// hostile heuristic (with back-row protection) of the basic AI.
    fn ability_targets(&mut self, actor_i: usize, target: AbilityTarget) -> Vec<usize> {
        let actor_faction = self.fighters[actor_i].faction.clone();
        // LIKE DOES NOT FIGHT LIKE (CR-13): the species travels with the faction, because
        // a creature's faction is handed down by whatever pack promoted it.
        let actor_kind = self.fighters[actor_i].monster_kind.clone();
        let actor_id = self.fighters[actor_i].combatant_id.clone();
        match target {
            AbilityTarget::SelfCast => vec![actor_i],
            AbilityTarget::SingleEnemy => self
                .pick_weakest_hostile(actor_i)
                .map(|t| vec![t])
                .unwrap_or_default(),
            AbilityTarget::AllEnemies => self
                .fighters
                .iter()
                .enumerate()
                .filter(|(i, f)| {
                    f.alive
                        && f.phased_until <= self.tick_count
                        && !self.enfolded(*i)
                        && f.combatant_id != actor_id
                        && meld_proto::factions::battle_at_odds(
                        &actor_faction,
                        actor_kind.as_deref().unwrap_or_default(),
                        &f.faction,
                        f.monster_kind.as_deref().unwrap_or_default(),
                    )
                })
                .map(|(i, _)| i)
                .collect(),
            // The caster's own side (its monster group / allies), self included.
            AbilityTarget::MonsterGroup | AbilityTarget::AllAllies => self
                .fighters
                .iter()
                .enumerate()
                .filter(|(_, f)| f.alive && f.faction == actor_faction)
                .map(|(i, _)| i)
                .collect(),
        }
    }

    /// The weakest living hostile, honouring back-row protection — the same
    /// heuristic (and RNG discipline) as the basic monster attack.
    /// Who `actor_i` attacks, honouring its [`TargetProfile`] (CR-9).
    ///
    /// This is the ONE place a creature picks a target. It used to be two near-identical
    /// copies — one inline in `resolve_monster_turn`, one here for abilities — which meant
    /// a creature could hunt the back rank with its basic attack and go for the weakest
    /// with its ability.
    ///
    /// Returns the chosen index and, when a gang-up mark is newly set or moved, the line to
    /// shout about it: a pack converging on your healer with no explanation reads as the
    /// game cheating.
    fn choose_target(&mut self, actor_i: usize) -> (Option<usize>, Option<String>) {
        let actor_faction = self.fighters[actor_i].faction.clone();
        // LIKE DOES NOT FIGHT LIKE (CR-13): the species travels with the faction, because
        // a creature's faction is handed down by whatever pack promoted it.
        let actor_kind = self.fighters[actor_i].monster_kind.clone();
        let actor_id = self.fighters[actor_i].combatant_id.clone();
        let hostile: Vec<usize> = self
            .fighters
            .iter()
            .enumerate()
            .filter(|(_, f)| {
                f.alive
                    && f.combatant_id != actor_id
                    && meld_proto::factions::battle_at_odds(
                        &actor_faction,
                        actor_kind.as_deref().unwrap_or_default(),
                        &f.faction,
                        f.monster_kind.as_deref().unwrap_or_default(),
                    )
            })
            .map(|(i, _)| i)
            .collect();
        if hostile.is_empty() {
            return (None, None);
        }
        // A RIFT KNIGHT MID-DIVE IS NOT THERE. It is still alive and still in the fight —
        // phasing is deliberately not modelled as fleeing, which clears `alive` and would
        // count the knight toward a party wipe — so the reach is taken away here instead,
        // in the one place a creature picks.
        //
        // …and it FALLS BACK if that empties the list. A party of four Rift Knights can all
        // be gone at once, and a creature with nobody to swing at is the same unbounded
        // soft-lock a gauge cap causes: nothing acts, forever. Being unreachable is worth a
        // turn, never the fight.
        let tick = self.tick_count;
        let reachable: Vec<usize> =
            hostile.iter().copied().filter(|&i| self.fighters[i].phased_until <= tick && !self.enfolded(i)).collect();
        let hostile = if reachable.is_empty() { hostile } else { reachable };
        let standing: Vec<usize> =
            hostile.iter().copied().filter(|&i| self.fighters[i].fade.is_none()).collect();
        let hostile = if standing.is_empty() { hostile } else { standing };
        match self.fighters[actor_i].target_profile {
            TargetProfile::Weakest => (Some(self.weakest_with_cover(&hostile)), None),
            // No pattern: unpredictable rather than stupid. Still respects the rank, so a
            // front line is worth holding even against a mindless thing.
            TargetProfile::Random => {
                // ⚠️ **THIS SAID "still respects the rank" AND DID NOT.** It was a flat pick
                // over every hostile, so the one profile that should make a front line feel
                // worth holding was the one that walked straight past it — and a back-row
                // caster was exactly as likely to be swung at as the shield in front of it.
                // Reported from play as the back line drawing as much fire as the front.
                //
                // `covered` applies the same `back_row_target_weight` roll
                // `weakest_with_cover` already uses, so both profiles read the rank the same
                // way and there is ONE definition of what standing behind someone buys.
                let pick = (self.next_rand_unit() * hostile.len() as f64) as usize;
                let picked = hostile[pick.min(hostile.len() - 1)];
                (Some(self.covered(&hostile, picked)), None)
            }
            // Hunts the back rank ON PURPOSE — the counter to hiding every caster behind a
            // wall. Falls back to the weakest when there is no back rank to hunt.
            TargetProfile::Backline => {
                let back = hostile
                    .iter()
                    .copied()
                    .filter(|&i| self.fighters[i].back_row)
                    .min_by_key(|&i| self.fighters[i].hp);
                (Some(back.unwrap_or_else(|| self.weakest_with_cover(&hostile))), None)
            }
            TargetProfile::Role => (Some(self.by_role(&hostile)), None),
            TargetProfile::GangUp if !self.hunts_as_a_pack() => (Some(self.by_role(&hostile)), None),
            TargetProfile::GangUp => {
                let live = self
                    .gang_target
                    .as_ref()
                    .and_then(|id| self.idx(id))
                    .filter(|&i| self.fighters[i].alive && hostile.contains(&i));
                // Re-pick when the mark is gone, or occasionally on purpose so a pack can
                // switch to a better target mid-fight instead of committing until it dies.
                let switch = live.is_none() || self.next_rand_unit() < self.gang_switch_chance;
                if !switch {
                    return (live, None);
                }
                let pick = self.by_role(&hostile);
                let moved = live != Some(pick);
                self.gang_target = Some(self.fighters[pick].combatant_id.clone());
                let shout = moved.then(|| {
                    let who = self.fighters[pick].display_name();
                    if live.is_some() {
                        format!("The pack turns on {who}!")
                    } else {
                        format!("The pack marks {who}!")
                    }
                });
                (Some(pick), shout)
            }
        }
    }

    /// The weakest hostile, with the back rank's cover applied — the original rule.
    fn weakest_with_cover(&mut self, hostile: &[usize]) -> usize {
        let weakest = *hostile.iter().min_by_key(|&&i| self.fighters[i].hp).expect("non-empty");
        self.covered(hostile, weakest)
    }

    /// **WHAT STANDING BEHIND SOMEONE BUYS, IN ONE PLACE.** Given the target a profile
    /// WANTED, hand back the one it actually swings at: a front-rank body intercepts a blow
    /// aimed past it with probability `1 - back_row_target_weight`, and only if there is
    /// somebody up there to do the intercepting.
    ///
    /// Every profile that picks a single body goes through here, so "the back row is harder
    /// to reach" is one rule rather than one per profile — which is how `Random` came to
    /// ignore the rank entirely while its own comment claimed it did not. A profile that
    /// deliberately reaches PAST the line (`Backline`) must not call this, and does not.
    fn covered(&mut self, hostile: &[usize], wanted: usize) -> usize {
        if !self.fighters[wanted].back_row || self.fighters[wanted].surrounded {
            return wanted;
        }
        let front = hostile
            .iter()
            .copied()
            .filter(|&i| !self.fighters[i].back_row)
            .min_by_key(|&i| self.fighters[i].hp);
        match front {
            Some(f) if self.next_rand_unit() >= self.back_row_target_weight => f,
            _ => wanted,
        }
    }

    /// The hostile whose ROLE matters most: the healer that undoes your work, then the
    /// casters that control the fight, then whoever is closest to falling. This is what
    /// makes a smart creature frightening — it is not doing more damage, it is spending it
    /// where the party can least afford it.
    fn by_role(&mut self, hostile: &[usize]) -> usize {
        let rank = |k: &str| match k {
            "resonant" | "keeper" => 0,
            "psyker" => 1,
            "smithwright" | "explorer" => 2,
            _ => 3,
        };
        *hostile
            .iter()
            .min_by_key(|&&i| {
                let f = &self.fighters[i];
                (rank(&f.class_key), f.hp)
            })
            .expect("non-empty")
    }

    /// A creature's single-enemy ABILITY aims the same way its basic attack does — one
    /// creature, one idea about who matters. These were two separate rules, so an ambusher
    /// hunted the back rank with its claws and the weakest hero with its breath.
    fn pick_weakest_hostile(&mut self, actor_i: usize) -> Option<usize> {
        self.choose_target(actor_i).0
    }

    /// `stats[scaling_base] × coefficient`, rounded — the spec's base formula.
    fn scaled_amount(
        &self,
        actor_i: usize,
        base: Option<ScalingBase>,
        coefficient: Option<f64>,
    ) -> i32 {
        let f = &self.fighters[actor_i];
        let stat = match base {
            Some(ScalingBase::Attack) => f.atk as f64,
            Some(ScalingBase::Magic) => f.spell_power as f64,
            Some(ScalingBase::Level) => f.level as f64,
            Some(ScalingBase::MaxHp) => f.max_hp as f64,
            None => f.atk as f64,
        };
        (stat * coefficient.unwrap_or(1.0)).round() as i32
    }

    /// A pure-upkeep resolution (DoT killed the actor before it could act).
    /// Hand a finished resolution the element of the blow it landed, and clear the slate
    /// for the next one. `take` rather than a read: a Defend following a fireball must not
    /// inherit the fire.
    fn stamped(&mut self, mut res: Resolution) -> Resolution {
        res.damage_type = self.last_damage_type.take();
        self.answer_the_blow(&mut res);
        self.answer_kindled(&mut res);
        self.dry_the_rain(&res);
        res.effects.extend(self.undo_all());
        self.plates_hit.clear();
        self.warded.clear();
        for t in std::mem::take(&mut self.stopped) {
            let stopped = self.mark(t, INTERRUPTED_STATUS);
            res.effects.push(stopped);
        }
        res
    }

    /// **WHAT A GOOD BLOW SETS OFF**: the flinch, the catch-up streak, and a braced
    /// fighter's counter.
    ///
    /// All three read the finished resolution rather than hooking the damage path, and they
    /// live HERE because `stamped` is the one funnel every resolution passes through on its
    /// way out — the same reason the damage-type stamp is taken here. A weak hit is
    /// `ModifierFlag::Weak` on a Damage effect and a crit is its `crit` status, so both are
    /// already on the record by the time anything is emitted, and an ability written
    /// tomorrow gets all three the day it lands instead of the day somebody remembers to
    /// call something.
    ///
    /// ⚠️ **A DoT tick deliberately does not come through here.** Upkeep builds its own
    /// resolution (`upkeep_only`), so poison cannot flinch, cannot build a streak and cannot
    /// be countered — a condition ticking is not somebody landing a good hit.
    ///
    /// ⚠️ **The effects are read from a SNAPSHOT taken at entry.** A counter appends Damage
    /// effects to this same resolution, and re-reading them would let a counter flinch, feed
    /// a streak, or be countered back — which for two braced fighters is an infinite volley.
    fn answer_the_blow(&mut self, res: &mut Resolution) {
        let Some(actor_i) = self.idx(&res.actor_id) else { return };
        // What each blow WAS, per body: a crit knocks its target back and a weakness holds it
        // still, and the two are different effects rather than one "flinch" with two causes.
        let landed: Vec<(usize, bool, Option<ModifierFlag>, i32)> = res
            .effects
            .iter()
            .filter(|e| matches!(e.kind, EffectKind::Damage) && e.amount.unwrap_or(0) > 0)
            .filter_map(|e| {
                let t = self.idx(&e.target_id).filter(|t| *t != actor_i)?;
                let crit = e.status.as_deref() == Some("crit");
                Some((t, crit, e.modifier_flag, e.amount.unwrap_or(0)))
            })
            .collect();
        if landed.is_empty() {
            // A turn that dealt no damage neither builds a streak nor breaks one: a healer
            // spending its turn mending should not cost it the run-up it had going.
            return;
        }
        // 1. RECOIL and PIN. A crit takes ground; a weakness freezes it. A blow that is both
        // RECOILS — losing ground is the worse of the two, and stacking them would let one
        // hit spend the whole guard window twice.
        // One that finds what its target RESISTS steadies it instead. A window rather than a
        // grant, so four heroes on one hide extend it and never hand over a turn.
        let mut strained: Vec<usize> = Vec::new();
        for (t, crit, flag, dmg) in landed.iter().copied() {
            if strained.contains(&t) {
                continue;
            }
            if self.fighters[t].channel.is_some() {
                strained.push(t);
                let crit = landed.iter().any(|l| l.0 == t && l.1);
                self.strain(actor_i, t, crit);
                continue;
            }
            let cut = self.cut_off(actor_i, t);
            if !cut.is_empty() {
                res.effects.extend(cut);
                continue;
            }
            let fx = if crit {
                self.recoil(t)
            } else if flag == Some(ModifierFlag::Weak) {
                // How long it seizes up is the weight of what hit it, so the same weakness
                // struck for a graze and for the biggest blow of the fight do not read alike.
                self.pin(t, dmg)
            } else if flag == Some(ModifierFlag::Resist) && self.fighters[t].alive {
                vec![self.apply_timed(t, STEADIED_STATUS, self.resist_haste_ticks)]
            } else {
                Vec::new()
            };
            res.effects.extend(fx);
        }
        // 2. THE CATCH-UP. One blow, however many bodies it found — five weaknesses in one
        // sweep is one good blow, so the streak is five consecutive TURNS.
        let good_blow = landed.iter().any(|(_, crit, flag, _)| *crit || *flag == Some(ModifierFlag::Weak));
        if good_blow {
            self.fighters[actor_i].streak += 1;
            if self.fighters[actor_i].streak >= self.surge_streak {
                let fx = self.surge(actor_i);
                res.effects.extend(fx);
            }
        } else {
            self.fighters[actor_i].streak = 0;
        }
        // 3. THE COUNTER. A braced fighter answers the first blow that lands on it.
        for (t, _, _, _) in landed {
            let fx = self.counter(t, actor_i);
            res.effects.extend(fx);
        }
    }

    /// **RECOIL** — a critical hit knocks its target BACKWARDS down the turn order, and if
    /// that pushes it all the way to the start of the track it is left STAGGERED.
    ///
    /// ⚠️ **NOTHING HERE ARMS THE GAUGE-KNOCK REBUKE, and that is why this is its own path
    /// rather than a small `deny_gauge`.** A knock is a turn TAKEN by an ability that spent
    /// its own turn doing it, so it earns the guard countdown and a boss's rarest-ability
    /// answer. A recoil is the consequence of a blow landing well — it happens several times
    /// a round, and a rebuke on each would make a boss's SCARCEST ability its most common
    /// one, the exact failure the raid tier's note warns about since `weight` is read as
    /// rarity.
    ///
    /// ⚠️ **A turn that has already arrived cannot be knocked away.** At a full gauge the
    /// fighter owns its turn — a hero is already `awaiting` and its menu is on screen — so
    /// taking ground there would CANCEL a turn rather than delay one. Cancelling is what a
    /// gauge knock is, and it is priced like one.
    fn recoil(&mut self, target_i: usize) -> Vec<ResolvedEffect> {
        if !self.can_be_jostled(target_i) {
            return Vec::new();
        }
        let before = self.fighters[target_i].gauge;
        let after = (before - self.recoil_gauge_loss).max(0.0);
        if (before - after).abs() < f64::EPSILON {
            // Nothing was taken from an empty gauge, so nothing is guarded — the same rule
            // `deny_gauge` keeps, for the same reason: a bounce must not buy an immunity.
            return Vec::new();
        }
        self.fighters[target_i].gauge = after;
        self.fighters[target_i].flinch_guard_until = self.tick_count + self.flinch_guard_ticks;
        let until = self.tick_count + self.recoil_ticks;
        self.fighters[target_i]
            .timed_statuses
            .retain(|(n, _)| n != RECOIL_STATUS);
        self.fighters[target_i]
            .timed_statuses
            .push((RECOIL_STATUS.to_string(), until));
        let mut fx = vec![self.mark(target_i, RECOIL_STATUS)];
        // **PUSHED ALL THE WAY BACK IS A STAGGER.** Reaching the start of the track is the
        // one outcome a run of recoils can reach that is worth more than the ground it took,
        // and it lands on the flag the engine already has: a staggered fighter takes
        // `staggered_damage_mult` more from everything until it acts. Nothing new to reason
        // about, and "down means open" applies however the target got there.
        if after <= f64::EPSILON && !self.fighters[target_i].staggered {
            self.fighters[target_i].staggered = true;
            // …and the ground the knock could not take is charged in TIME. The gauge is held
            // at zero for as long as this fighter would have needed to charge from empty, so
            // reaching the start of the track costs a WHOLE TURN rather than the sliver of
            // gauge that happened to be left. Its icon sits parked at the left of the bar for
            // the whole of it, which is the only reading of "staggered" a player can act on.
            self.fighters[target_i].stagger_hold_until =
                self.tick_count + self.charge_ticks(target_i, self.stagger_turn_fraction);
            fx.push(self.mark(target_i, "staggered"));
        }
        fx
    }

    /// Stop a wind-up dead. It arms the same guard a knock does, so the next one it starts
    /// gets through, and no rebuke: losing the blow is the price, and it was paid.
    fn interrupt(&mut self, t: usize) -> bool {
        let guard = self.gauge_guard_turns;
        let f = &mut self.fighters[t];
        if !f.alive || f.channel.is_none() || f.gauge_guard_turns > 0 {
            return false;
        }
        f.channel = None;
        f.gauge = 0.0;
        f.staggered = true;
        f.gauge_guard_turns = guard;
        if !f.statuses.iter().any(|s| s == GAUGE_GUARD_STATUS) {
            f.statuses.push(GAUGE_GUARD_STATUS.to_string());
        }
        self.stopped.push(t);
        true
    }

    /// A hero's blow on a creature about to act sends it back down the track. Once a turn,
    /// which is what keeps four heroes from holding one creature there for good. Never a boss: any
    /// party would then do better swinging than answering what the boss asks of it.
    fn cut_off(&mut self, by: usize, t: usize) -> Vec<ResolvedEffect> {
        let theirs = self.fighters[t].kind != CombatantKind::Player && self.fighters[t].boss_kind.is_empty();
        if self.fighters[by].kind != CombatantKind::Player || !theirs {
            return Vec::new();
        }
        let f = &mut self.fighters[t];
        if !f.alive || f.cut_off || f.gauge < self.cut_off_from || f.gauge >= 1.0 {
            return Vec::new();
        }
        f.cut_off = true;
        f.gauge -= self.cut_off_gauge_loss;
        f.flinch_guard_until = self.tick_count + self.flinch_guard_ticks;
        let until = self.tick_count + self.recoil_ticks;
        f.timed_statuses.retain(|(n, _)| n != RECOIL_STATUS);
        f.timed_statuses.push((RECOIL_STATUS.to_string(), until));
        vec![self.mark(t, CUT_OFF_STATUS), self.mark(t, RECOIL_STATUS)]
    }

    /// How many ticks this fighter needs to fill `share` of its gauge from empty, at its own
    /// unmodified rate. One turn's worth of time, expressed as time.
    ///
    /// ⚠️ It reads the BASE rate deliberately — a fighter that is slowed while held would
    /// otherwise be held proportionally longer, so a slow would silently multiply a stagger.
    fn charge_ticks(&self, i: usize, share: f64) -> u64 {
        let speed = (self.fighters[i].speed_stat as f64).max(1.0);
        let quicker = self.boss_tempo().filter(|(b, _)| *b == i).map_or(1.0, |(_, q)| q);
        ((self.gauge_divisor / (speed * quicker)) * share).ceil().max(1.0) as u64
    }

    /// **PINNED** — a blow that found what this fighter is weak to freezes its gauge.
    ///
    /// It takes NOTHING away: the ground already made is kept, and only progress stops. That
    /// is the honest reading of hitting something where it is soft — it seizes up — and it
    /// is what makes the two effects tell apart on the bar at a glance, one knocked back and
    /// one held in place.
    fn pin(&mut self, target_i: usize, damage: i32) -> Vec<ResolvedEffect> {
        if !self.can_be_jostled(target_i) {
            return Vec::new();
        }
        self.fighters[target_i].flinch_guard_until = self.tick_count + self.flinch_guard_ticks;
        let until = self.tick_count + self.pin_ticks_for(target_i, damage);
        self.fighters[target_i]
            .timed_statuses
            .retain(|(n, _)| n != PINNED_STATUS);
        self.fighters[target_i]
            .timed_statuses
            .push((PINNED_STATUS.to_string(), until));
        vec![self.mark(target_i, PINNED_STATUS)]
    }

    /// How long a pinning blow holds its target: interpolated from `pinned_ticks_min` to
    /// `pinned_ticks_max` across the share of that target's OWN max HP the blow took.
    ///
    /// A share rather than a raw number, for the reason every magnitude that lands on a
    /// fighter here is one — the same 40 damage is most of a level-1 hero and a rounding
    /// error on a gatekeeper, and the hold has to read as the blow's weight to the thing
    /// that took it.
    ///
    /// ⚠️ The result is clamped to `pinned_ticks_max`, which is what keeps it under
    /// `flinch_guard_ticks`; the guard staying wider than the hold is what guarantees a
    /// pinned fighter windows in which it charges normally.
    fn pin_ticks_for(&self, target_i: usize, damage: i32) -> u64 {
        let max_hp = self.fighters[target_i].max_hp.max(1) as f64;
        let full = self.pinned_hp_fraction_full.max(f64::EPSILON);
        let share = ((damage.max(0) as f64 / max_hp) / full).clamp(0.0, 1.0);
        let min = self.pinned_ticks_min;
        let max = self.pinned_ticks_max.max(min);
        min + ((max - min) as f64 * share).round() as u64
    }

    /// Whether a recoil or a pin may land on this fighter at all: it is alive, its turn has
    /// not already arrived, and it is not still inside the guard window from the last one.
    ///
    /// ⚠️ **ONE GUARD COVERS BOTH,** and that is what stops them chaining. Gauge denial in
    /// this engine composed into a 464-hero-turn lock once; these are small and frequent,
    /// which is the same bug reached from the other direction — four heroes branded into one
    /// creature's weakness would otherwise hold it still for the whole fight.
    fn can_be_jostled(&self, target_i: usize) -> bool {
        self.fighters[target_i].alive
            && self.fighters[target_i].gauge < 1.0
            && self.tick_count >= self.fighters[target_i].flinch_guard_until
    }

    /// Drag this fighter's gauge for `explorer_snare_turns` of its OWN turns.
    ///
    /// The gauge steal a Snare lands with is a nudge; THIS is what the row buys. It refreshes
    /// rather than adding, so two Snares on one creature is a longer drag and never a deeper
    /// one — the same "the strongest slow wins rather than stacking" rule the fill loop keeps,
    /// because a rate that compounds is how a slow becomes a lock by accident.
    fn apply_snare(&mut self, target_i: usize) -> ResolvedEffect {
        let turns = self.explorer_snare_turns;
        self.fighters[target_i].snared_turns = self.fighters[target_i].snared_turns.max(turns);
        self.mark(target_i, SNARE_STATUS)
    }

    /// A bare status effect on a fighter, for the client to draw.
    fn mark(&self, target_i: usize, status: &str) -> ResolvedEffect {
        ResolvedEffect {
            modifier_flag: None,
            target_id: self.fighters[target_i].combatant_id.clone(),
            kind: EffectKind::StatusApplied,
            amount: None,
            status: Some(status.to_string()),
            hp_after: self.fighters[target_i].hp,
        }
    }

    /// **THE CATCH-UP.** `surge_streak` good blows in a row and this fighter blazes ahead.
    ///
    /// A gauge GIVEN, so — like a fight's opening — it arms nothing: there is no rebuke for
    /// being handed tempo, and the fighter is not staggered by its own good fortune.
    fn surge(&mut self, i: usize) -> Vec<ResolvedEffect> {
        self.fighters[i].streak = 0;
        self.fighters[i].surged = true;
        vec![ResolvedEffect {
            modifier_flag: None,
            target_id: self.fighters[i].combatant_id.clone(),
            kind: EffectKind::StatusApplied,
            amount: None,
            status: Some("surge".to_string()),
            hp_after: self.fighters[i].hp,
        }]
    }

    /// Whether these two are on opposite sides of THIS fight — a hero and a creature, or two
    /// creatures whose factions are at war. Asked through `meld_proto::factions` like every
    /// other side check, rather than "one is a Player and one is not": a mixed encounter has
    /// creatures fighting each other, and a counter has to answer whoever actually hit you.
    fn hostile_to(&self, a: usize, b: usize) -> bool {
        let (fa, fb) = (&self.fighters[a], &self.fighters[b]);
        if (fa.kind == CombatantKind::Player) != (fb.kind == CombatantKind::Player) {
            return true;
        }
        meld_proto::factions::battle_at_odds(
            &fa.faction,
            fa.monster_kind.as_deref().unwrap_or_default(),
            &fb.faction,
            fb.monster_kind.as_deref().unwrap_or_default(),
        )
    }

    /// **A GUARD ANSWERS.** A braced fighter struck by `attacker_i` may hit back for free.
    ///
    /// It rides **Wll**, against the obvious reading of Dex, and the reason is who actually
    /// presses Defend: the Phoenix Guard carries the most Wll in the game and no dodge at
    /// all, while the Shifter — all Dex — never guards, because its whole answer to a blow
    /// is not being there. A Dex riposte would therefore hand the best counters to the class
    /// that never earns them. It is also the mirror of Mnd buying `ward` as well as spell
    /// power: Dex already buys speed, dodge, crit and the initiative advantage, and Wll
    /// bought HP and armour and nothing you could DO.
    ///
    /// ONE per guard (`counter_ready`), so a turn spent guarding returns at most one blow
    /// and a counter cannot scale with the size of the pack hitting you — the same argument
    /// that keeps all-enemy damage off weapons and on limited throwables.
    ///
    /// It deliberately does not crit, does not build a streak and cannot itself be
    /// countered: a counter is a snap answer, and every one of those would be a second
    /// reaction hanging off a reaction.
    fn counter(&mut self, defender_i: usize, attacker_i: usize) -> Vec<ResolvedEffect> {
        if !self.fighters[defender_i].counter_ready
            || !self.fighters[defender_i].alive
            || !self.fighters[attacker_i].alive
            || !self.hostile_to(defender_i, attacker_i)
        {
            return Vec::new();
        }
        let wll = self.fighters[defender_i].wll.max(0) as f64;
        let chance = (self.counter_chance_base + self.counter_chance_per_wll * wll)
            .min(self.counter_chance_cap);
        if self.next_rand_unit() >= chance {
            return Vec::new();
        }
        self.fighters[defender_i].counter_ready = false;
        let ty = self.fighters[defender_i].basic_attack_type;
        let atk = ((self.fighters[defender_i].atk as f64)
            * self.counter_damage_mult
            * self.rank_attack_mult(defender_i, ty.is_physical()))
        .round()
        .max(1.0) as i32;
        let dmg = self.damage(atk, self.fighters[attacker_i].def, false);
        let mut fx = vec![ResolvedEffect {
            modifier_flag: None,
            target_id: self.fighters[defender_i].combatant_id.clone(),
            kind: EffectKind::StatusApplied,
            amount: None,
            status: Some("counter".to_string()),
            hp_after: self.fighters[defender_i].hp,
        }];
        fx.extend(self.apply_typed_damage(attacker_i, dmg, ty));
        fx
    }

    /// ⚠️ **`&mut self` BECAUSE IT CONSUMES THE ELEMENT TOO.** A burn or poison tick runs
    /// inside `start_of_turn` and goes through `apply_typed_damage` like everything else,
    /// so it SETS `last_damage_type` — and upkeep rides its own resolution. Left
    /// unconsumed here, that Fire would be taken by the next thing `stamped` saw, and a
    /// hero's sword swing after a burn tick would be reported to the client as fire.
    ///
    /// Consuming it is also the right *look*: a poison tick drawing a small poison puff
    /// over the victim is exactly the feedback a condition ticking should give.
    fn upkeep_only(&mut self, actor_i: usize, effects: Vec<ResolvedEffect>) -> Resolution {
        Resolution { ability: None, damage_type: self.last_damage_type.take(),
            action_id: None,
            actor_id: self.fighters[actor_i].combatant_id.clone(),
            action: BattleActionKind::Defend,
            auto: true,
            flee_success: None,
            callout_text: None,
            effects,
        }
    }

    /// Roll the target's Dex-derived dodge against a *physical* attack. On a
    /// dodge returns the whiff effect (0 HP change, `dodge` status) so the caller
    /// deals no damage; otherwise `None`. The RNG only advances when the target
    /// actually has dodge, so combatants with no Dex bonus don't perturb the
    /// deterministic stream (existing tests/replays are unaffected).
    fn roll_dodge(&mut self, target_i: usize) -> Option<Vec<ResolvedEffect>> {
        // Innate Dex dodge plus any temporary Evasion (Shifter Flicker, Explorer Safe
        // Passage), capped just shy of certain so an attack can always in principle land.
        // A DISTRACTED attacker (Explorer Misdirection) adds its miss chance on top: the dodge is
        // where "the thing swinging at you has lost the thread" has to land, since accuracy
        // in this engine lives on the defender.
        let distracted = self
            .active_actor
            .is_some_and(|a| self.has_timed_status(a, Self::DISTRACT_STATUS));
        let extra = if distracted { self.explorer_misdirection_miss } else { 0.0 };
        // Blackout (Dominate Mind): a BLINDED attacker swings wide, on top of any dazzle.
        // Same side of the equation as `distracted`, because that is where this engine keeps
        // accuracy — a creature has no dodge of its own to take away.
        let blinded = self
            .active_actor
            .is_some_and(|a| self.has_timed_status(a, BLIND_STATUS));
        let extra = extra + if blinded { self.psyker_blackout_miss } else { 0.0 };
        let chance =
            (self.fighters[target_i].dodge + self.fighters[target_i].evasion + extra).min(0.95);
        if chance > 0.0 && self.next_rand_unit() < chance {
            let t = &self.fighters[target_i];
            Some(vec![ResolvedEffect { modifier_flag: None,
                target_id: t.combatant_id.clone(),
                kind: EffectKind::StatusApplied,
                amount: None,
                status: Some("dodge".to_string()),
                hp_after: t.hp,
            }])
        } else {
            None
        }
    }

    /// The target's modifier for a damage type, plus its wire flag.
    /// `DamageType::None` is pure damage: multiplier 1.0, no flag.
    fn modifier_for(&self, target_i: usize, ty: DamageType) -> (f64, Option<ModifierFlag>) {
        if ty == DamageType::None {
            return (1.0, None);
        }
        let m = self.fighters[target_i]
            .damage_modifiers
            .get(&ty)
            .copied()
            .unwrap_or(1.0)
            * self.form_modifier(target_i, ty)
            * self.stage_modifier(target_i, ty);
        let flag = if m > 1.0 {
            ModifierFlag::Weak
        } else if m < 0.0 {
            ModifierFlag::Absorb
        } else if m == 0.0 {
            ModifierFlag::Immune
        } else if m < 1.0 {
            ModifierFlag::Resist
        } else {
            ModifierFlag::Normal
        };
        (m, Some(flag))
    }

    /// Typed damage (spec §2): `Final = Floor(raw × target_modifier)`.
    /// Immunity lands a 0; absorption heals `|Final|` instead; everything else
    /// flows through [`Self::apply_damage`] (barrier, back-row, KO) with the
    /// modifier flag stamped on the Damage effect.
    /// A turn spent doing nothing, reported so the client can say WHY rather than showing a
    /// hero that silently did not act.
    fn skipped_turn(&mut self, i: usize, why: &str) -> Resolution {
        let effect = ResolvedEffect {
            modifier_flag: None,
            target_id: self.fighters[i].combatant_id.clone(),
            kind: EffectKind::StatusApplied,
            amount: None,
            status: Some(why.to_string()),
            hp_after: self.fighters[i].hp,
        };
        self.fighters[i].defending = false;
        self.reset_gauge(i);
        Resolution { ability: None, damage_type: None,
            action_id: None,
            actor_id: self.fighters[i].combatant_id.clone(),
            action: BattleActionKind::Defend,
            auto: true,
            flee_success: None,
            callout_text: None,
            effects: vec![effect],
        }
    }

    fn goes_at_an_enemy(&self, action: BattleActionKind, skill: Option<&str>, targets: Option<&[String]>) -> bool {
        use meld_proto::skills::{target_of, Target};
        match action {
            // A swing at a fallen ally moves to an enemy, so only a standing one counts.
            BattleActionKind::Attack => !targets
                .and_then(|t| self.idx(t.first()?))
                .is_some_and(|t| self.fighters[t].kind == CombatantKind::Player && self.fighters[t].alive),
            BattleActionKind::Skill => skill.is_none_or(|k| {
                matches!(target_of(k.rsplit(':').next().unwrap_or(k)), Target::Enemy | Target::AllEnemies)
            }),
            _ => false,
        }
    }

    /// Replace a confused fighter's order with a random one: a random action from what it can
    /// actually do, at a random living combatant — friend or foe, itself included.
    ///
    /// Deliberately does NOT roll `Item`: a confusion that drank your last Panacea would spend
    /// a resource the player cannot get back, which is a different and much crueller mechanic
    /// than swinging at the wrong person.
    fn scramble(
        &mut self,
        i: usize,
        action: BattleActionKind,
        skill_kind: Option<String>,
    ) -> (BattleActionKind, Option<String>, Option<Vec<Id>>) {
        let level = self.fighters[i].level;
        let class = self.fighters[i].class_key.clone();
        let kit: Vec<String> = meld_proto::skills::skills_for_class_at(&class, level)
            .into_iter()
            .map(|s| s.key.to_string())
            .collect();
        // Attack, Defend, and every row the hero owns — one flat pool, so a caster is as
        // likely to flail as to miscast.
        let choices = 2 + kit.len();
        let pick = ((self.next_rand_unit() * choices as f64) as usize).min(choices - 1);
        let (act, skill) = match pick {
            0 => (BattleActionKind::Attack, None),
            1 => (BattleActionKind::Defend, None),
            n => {
                let key = kit[n - 2].clone();
                // A Psyker's rows are OPS, not ability keys — a bare key falls through to
                // `hold`, which would make confusion a free pass for the class.
                let key = if class == "psyker" { format!("cast:{key}") } else { key };
                (BattleActionKind::Skill, Some(key))
            }
        };
        let living: Vec<Id> = self
            .fighters
            .iter()
            .filter(|f| f.alive)
            .map(|f| f.combatant_id.clone())
            .collect();
        let target = (!living.is_empty()).then(|| {
            let t = ((self.next_rand_unit() * living.len() as f64) as usize)
                .min(living.len() - 1);
            vec![living[t].clone()]
        });
        let _ = (action, skill_kind);
        (act, skill, target)
    }

    /// Whether a fighter is carrying `name`.
    fn has(&self, i: usize, name: &str) -> bool {
        self.fighters[i].timed_statuses.iter().any(|(n, _)| n == name)
    }

    /// KNOCK A FIGHTER'S GAUGE DOWN — the one place that happens.
    ///
    /// `amount` of `None` zeroes it outright; `Some(d)` subtracts that much. Returns whether
    /// the knock LANDED, so the caller can report a bounce instead of silently doing nothing.
    ///
    /// It is one function because denial was fourteen hand-written subtractions across every
    /// resolver, and nothing checked what happened when they were chained. Measured: 150
    /// gauge attacks over 464 hero-turns held a gatekeeper at 29% and it never acted — the
    /// party took ZERO damage from a boss with 66,792 HP. That is the same unbounded lock
    /// `hallowed_ground` is gated once-a-fight to prevent, reached with two repeatable rows
    /// instead of one capstone.
    ///
    /// So a knock still WORKS — taking a boss's turn is the play these abilities are for —
    /// but it leaves a `GAUGE_GUARD_STATUS` behind, and a guarded fighter cannot be knocked
    /// again until it lapses. One landing, then a window where the fight answers back.
    fn deny_gauge(&mut self, target_i: usize, amount: Option<f64>) -> bool {
        self.trial_note_knock(target_i);
        if self.fighters[target_i].gauge_guard_turns > 0 {
            return false;
        }
        if self.fighters[target_i].channel.is_some() {
            if self.fighters[target_i].signals.is_some() {
                return self.delay_lamp(target_i, amount.unwrap_or(1.0));
            }
            return self.interrupt(target_i);
        }
        let before = self.fighters[target_i].gauge;
        self.fighters[target_i].gauge = match amount {
            None => 0.0,
            Some(d) => (before - d).max(0.0),
        };
        // Nothing was actually taken, so nothing is guarded: a drain on an empty gauge must
        // not buy the target a free immunity window.
        if (before - self.fighters[target_i].gauge).abs() < f64::EPSILON {
            return false;
        }
        self.fighters[target_i].staggered = true;
        self.fighters[target_i].gauge_guard_turns = self.gauge_guard_turns;
        // Arm the REBUKE — but only on something that HAS a signature to answer with. The
        // rule is universal and the effect only exists where a telegraph does, so ordinary
        // fauna is unchanged and no creature needs a flag saying "I am a boss".
        if self.signature_ability(target_i).is_some() {
            self.fighters[target_i].rebuke_pending = true;
        }
        // Say so on the wire, or a player whose drain bounced sees an ability do nothing:
        // a token nothing renders is a token that does not exist to the player.
        if !self.fighters[target_i].statuses.iter().any(|s| s == GAUGE_GUARD_STATUS) {
            self.fighters[target_i].statuses.push(GAUGE_GUARD_STATUS.to_string());
        }
        true
    }

    /// Knock conditions off a fighter, reporting one effect each. The shared tail of "a blow
    /// brings you round" and "care takes the wheel back".
    fn shake_off(&mut self, i: usize, which: &[&str]) -> Vec<ResolvedEffect> {
        let lifted: Vec<String> = self.fighters[i]
            .timed_statuses
            .iter()
            .filter(|(n, _)| which.contains(&n.as_str()))
            .map(|(n, _)| n.clone())
            .collect();
        if lifted.is_empty() {
            return Vec::new();
        }
        self.fighters[i].timed_statuses.retain(|(n, _)| !which.contains(&n.as_str()));
        lifted
            .into_iter()
            .map(|n| ResolvedEffect {
                modifier_flag: None,
                target_id: self.fighters[i].combatant_id.clone(),
                kind: EffectKind::StatusApplied,
                amount: None,
                status: Some(format!("cured:{n}")),
                hp_after: self.fighters[i].hp,
            })
            .collect()
    }

    /// Bring a FALLEN fighter back, standing at `fraction` of its max HP.
    ///
    /// Extracted from `second_life` so a revive is one behaviour rather than one per ability:
    /// the gauge is reset (you come back at the back of the queue, not with a free turn) and
    /// the effect is tagged `revived` so the client can say so.
    fn raise_fallen(&mut self, i: usize, fraction: f64) -> Vec<ResolvedEffect> {
        if self.fighters[i].alive {
            return Vec::new();
        }
        let hp = self.scaled_to(i, fraction).max(1);
        self.fighters[i].hp = hp;
        self.fighters[i].alive = true;
        self.fighters[i].gauge = 0.0;
        vec![ResolvedEffect {
            modifier_flag: None,
            target_id: self.fighters[i].combatant_id.clone(),
            kind: EffectKind::Heal,
            amount: Some(hp),
            status: Some("revived".to_string()),
            hp_after: hp,
        }]
    }

    /// Lift the afflictions of ONE family, reporting an effect per condition removed.
    ///
    /// This is the other half of afflictions not expiring: without a cure they would simply be
    /// permanent, which is punishment rather than decision. It is deliberately per-FAMILY —
    /// a poultice draws venom out and has nothing to say about being blinded, and one cheap
    /// bottle that answered everything would make every affliction a non-event. Only
    /// `Family::All` (a Panacea) lifts the lot, and it is priced like it. Boons are never
    /// touched: a cure that stripped your own Barrier would be a trap.
    fn cure(
        &mut self,
        target_i: usize,
        family: meld_proto::statuses::Family,
    ) -> Vec<ResolvedEffect> {
        use meld_proto::statuses::cures;
        let lifted: Vec<String> = self.fighters[target_i]
            .timed_statuses
            .iter()
            .filter(|(n, _)| cures(family, n))
            .map(|(n, _)| n.clone())
            .collect();
        self.fighters[target_i].timed_statuses.retain(|(n, _)| !cures(family, n));
        // Nothing else to unwind: a slow's RATE is computed from these tokens each tick
        // (`status_slow_mult`), so dropping the token is the cure. `slow_floor` is left alone
        // — it is a set piece's protection against being controlled out of the fight, not a
        // condition anybody would want lifted.
        lifted
            .into_iter()
            .map(|n| ResolvedEffect {
                target_id: self.fighters[target_i].combatant_id.clone(),
                kind: EffectKind::StatusApplied,
                amount: None,
                status: Some(format!("cured:{n}")),
                hp_after: self.fighters[target_i].hp,
                modifier_flag: None,
            })
            .collect()
    }

    /// How much more this fighter's damage of `ty` is worth — "of the Furnace" (AD-1
    /// `element_power`), the offensive twin of the target's `damage_modifiers`.
    ///
    /// `brand` decides what your attacks ARE and this decides what that is worth, so the two
    /// together are a build: brand your weapon to ice and stack ice power to answer a boss
    /// that shrugs off fire. `1.0` when the fighter has none, so it is always safe to apply.
    fn element_amp(&self, actor_i: usize, ty: DamageType) -> f64 {
        if ty == DamageType::None {
            return 1.0;
        }
        self.fighters[actor_i].element_power.get(&ty).copied().unwrap_or(1.0)
    }

    /// Mitigate ABILITY damage, then land it.
    ///
    /// **`def` answers a blade; `ward` answers a spell.** One place decides which, because
    /// the alternative was what shipped: six ability call sites passing raw damage straight
    /// past every defensive stat in the game, so armour was decoration against anything that
    /// did not throw a basic attack.
    ///
    /// A basic attack does NOT come through here — it subtracts `def` itself, along with the
    /// defend reduction and its crit, and calls [`Self::apply_typed_damage`] directly. And a
    /// DoT does not either: burn and poison are a fraction of the victim's OWN max HP, so
    /// they are already scaled to the target and subtracting armour twice would make them
    /// vanish on anyone wearing any.
    fn apply_ability_damage(
        &mut self,
        target_i: usize,
        raw: i32,
        ty: DamageType,
    ) -> Vec<ResolvedEffect> {
        // The ATTACKER's element power lands before the target's armour does — a bigger
        // fire is still a fire, and then the target answers it. `active_actor` is the acting
        // fighter for both a player submit and a creature turn.
        let raw = match self.active_actor {
            Some(a) => ((raw as f64) * self.element_amp(a, ty)).round() as i32,
            None => raw,
        };
        // True damage answers to nothing, which is the whole point of it.
        let mitigated = if ty == DamageType::None {
            raw
        } else {
            let shield = if ty.is_physical() {
                self.fighters[target_i].def
            } else {
                self.fighters[target_i].ward
            };
            let floor = (raw as f64) * self.damage_floor_fraction;
            let past = ((raw - shield) as f64).max(floor);
            let guard = if self.fighters[target_i].defending || self.covered_by_the_chain(target_i) { 1.0 - self.defend_reduction } else { 1.0 };
            ((past * guard).round() as i32).max(self.min_damage)
        };
        // **A SPELL CAN CRIT.** Crits used to exist only inside `resolve_attack`, so the
        // entire ability half of the game — every hero skill, every creature ability, every
        // Focus — could not land one. That made the crit stat worth nothing to a caster and
        // meant the turn-order recoil a crit now causes was a martial-only mechanic.
        //
        // Rolled HERE because this is the one funnel every ability's damage passes through,
        // so an ability written tomorrow can crit the day it is written. Per TARGET rather
        // than per cast, which falls out of that: an all-enemy blow crits on some bodies and
        // not others, exactly as several separate blows would.
        //
        // ⚠️ A DoT deliberately cannot crit: burn and poison are a fraction of the victim's
        // OWN max HP and never come through here.
        let crit = self.active_actor.is_some_and(|a| self.roll_crit(a, target_i));
        let dealt = if crit {
            ((mitigated as f64) * self.crit_mult).round() as i32
        } else {
            mitigated
        };
        let mut fx = self.apply_typed_damage(target_i, dealt, ty);
        if crit {
            if let Some(e) = fx.iter_mut().find(|e| matches!(e.kind, EffectKind::Damage)) {
                e.status = Some("crit".to_string());
            }
        }
        fx
    }

    fn apply_typed_damage(
        &mut self,
        target_i: usize,
        raw: i32,
        ty: DamageType,
    ) -> Vec<ResolvedEffect> {
        // What the client will DRAW. Recorded here rather than at each ability, because
        // this is the one point every typed blow passes through — the same reason the
        // blaze bonus and the stagger multiplier live in `apply_damage_reaching`. An
        // immune hit still records its type: "your fire did nothing" is a fire effect
        // and a fizzle, which is more legible than no effect at all.
        self.last_damage_type = Some(ty);
        if let Some(taken) = self.plate_takes(target_i) {
            return taken;
        }
        let (mult, flag) = self.modifier_for(target_i, ty);
        match flag {
            Some(ModifierFlag::Immune) => vec![ResolvedEffect {
                target_id: self.fighters[target_i].combatant_id.clone(),
                kind: EffectKind::Damage,
                amount: Some(0),
                status: None,
                hp_after: self.fighters[target_i].hp,
                modifier_flag: flag,
            }],
            Some(ModifierFlag::Absorb) => {
                let healed = ((raw as f64) * mult).floor().abs() as i32;
                let mut fx = self.apply_heal(target_i, healed.max(1));
                for e in &mut fx {
                    e.modifier_flag = flag;
                }
                fx
            }
            _ => {
                let dmg = (((raw as f64) * mult).floor() as i32).max(self.min_damage);
                let mut fx = self.apply_damage_reaching(target_i, dmg, ty.is_physical());
                if self.fighters[target_i].barrier > 0 && self.active_actor.is_some_and(|by| by != target_i) {
                    fx.push(self.mark(target_i, meld_proto::statuses::THROUGH));
                }
                self.hurt(target_i, ty);
                for e in &mut fx {
                    if matches!(e.kind, EffectKind::Damage) {
                        e.modifier_flag = flag;
                    }
                }
                fx
            }
        }
    }

    fn hurt(&mut self, i: usize, ty: DamageType) {
        if ty == DamageType::None {
            return;
        }
        let f = &mut self.fighters[i];
        f.hurt_by = Some(ty);
        let Some(l) = f.learns.as_mut().filter(|l| l.was.is_none_or(|(known, _)| known != ty)) else { return };
        if let Some((known, before)) = l.was {
            f.damage_modifiers.insert(known, before);
        }
        let before = f.damage_modifiers.get(&ty).copied().unwrap_or(1.0);
        l.was = Some((ty, before));
        f.damage_modifiers.insert(ty, before.min(l.mult));
    }

    fn gather_up(&mut self, i: usize) -> Option<Resolution> {
        let mut g = self.fighters[i].gathers.filter(|_| self.fighters[i].fade.is_none())?;
        if g.wait > 0 {
            g.wait -= 1;
            self.fighters[i].gathers = Some(g);
            return None;
        }
        let of = &self.fighters[i];
        let down: Vec<usize> = (0..self.fighters.len())
            .filter(|&k| {
                let f = &self.fighters[k];
                let theirs = g.machines || f.pack_role == PackRole::Minion;
                k != i && f.kind == of.kind && theirs && f.faction == of.faction && !f.alive && f.hp <= 0
            })
            .collect();
        if down.is_empty() {
            return None;
        }
        g.wait = g.every;
        self.fighters[i].gathers = Some(g);
        self.reset_gauge(i);
        Some(Resolution {
            ability: None,
            damage_type: None,
            callout_text: Some(if g.machines { "*click click click*" } else { "UP, LITTLE ONES!" }.to_string()),
            action_id: None,
            actor_id: self.fighters[i].combatant_id.clone(),
            action: BattleActionKind::Skill,
            auto: true,
            flee_success: None,
            effects: down
                .into_iter()
                .flat_map(|k| {
                    if let Some(b) = self.fighters[k].boils.as_mut() {
                        b.heat = 0;
                    }
                    self.raise_fallen(k, g.at)
                })
                .collect(),
        })
    }

    /// Leaves the field, as a skittish creature does.
    fn bolt(&mut self, i: usize) -> Resolution {
        self.fighters[i].alive = false;
        self.reset_gauge(i);
        Resolution {
            ability: None,
            damage_type: None,
            callout_text: None,
            action_id: None,
            actor_id: self.fighters[i].combatant_id.clone(),
            action: BattleActionKind::Flee,
            auto: true,
            flee_success: Some(true),
            effects: vec![ResolvedEffect { status: Some("fled".to_string()), ..self.mark(i, "fled") }],
        }
    }

    /// Never attacks: it runs when it is the last, and otherwise winds up what is down.
    fn wind_turn(&mut self, i: usize) -> Option<Resolution> {
        let side = &self.fighters[i].faction;
        let alone = !self.fighters.iter().enumerate().any(|(k, f)| {
            k != i && f.alive && f.kind == CombatantKind::Monster && &f.faction == side && !f.gathers.is_some_and(|g| g.machines)
        });
        if alone && self.fighters[i].fade.is_none() {
            self.winder_got_away = true;
            return Some(self.bolt(i));
        }
        let up = self.gather_up(i);
        if up.is_none() {
            self.reset_gauge(i);
        }
        up
    }

    /// Whether a Winder has run from this fight (DG-95).
    pub fn winder_got_away(&self) -> bool {
        self.winder_got_away
    }

    /// Termina's Cogwright climbs out of this fight with `mult` times the HP.
    pub fn wind_tighter(&mut self, mult: f64) {
        self.cogwright_mult = mult;
        for f in self.fighters.iter_mut().filter(|f| f.boss_kind == "termina") {
            if !f.statuses.iter().any(|s| s == WOUND_UP) {
                f.statuses.push(WOUND_UP.to_string());
            }
        }
    }

    /// Who the lamp may fall on for a blow landing on `lands_at`: an unlit hero first.
    fn lamp_picks(&mut self, lands_at: u64) -> Option<usize> {
        let able: Vec<usize> = (0..self.fighters.len())
            .filter(|&k| {
                let f = &self.fighters[k];
                f.kind == CombatantKind::Player && f.fade.is_none() && self.there_at(k, lands_at)
            })
            .collect();
        let dark: Vec<usize> =
            able.iter().copied().filter(|&k| !self.fighters.iter().any(|f| f.alive && f.signals.is_some() && f.channel.is_some_and(|w| w.aim == Some(k)))).collect();
        let from = if dark.is_empty() { able } else { dark };
        if from.is_empty() {
            return None;
        }
        let n = (self.next_rand_unit() * from.len() as f64) as usize;
        Some(from[n.min(from.len() - 1)])
    }

    /// Lights a hero, to strike one of the Signalman's own turns from now.
    fn light_lamp(&mut self, i: usize, events: &mut Vec<Event>) -> bool {
        let lit = self.aim_lamp(i, events);
        if lit {
            self.reset_gauge(i);
        }
        lit
    }

    fn aim_lamp(&mut self, i: usize, events: &mut Vec<Event>) -> bool {
        if self.fighters[i].abilities.is_empty() {
            return false;
        }
        let lands_at = self.tick_count + self.charge_ticks(i, 1.0).max(self.windup_ticks_min);
        let Some(aim) = self.lamp_picks(lands_at) else { return false };
        self.fighters[i].channel = Some(Windup::lamp(self.tick_count, lands_at, aim));
        events.extend(self.wind_up_of(i));
        self.show_machines();
        true
    }

    fn delay_lamp(&mut self, i: usize, share: f64) -> bool {
        let later = self.charge_ticks(i, share);
        let guard = self.gauge_guard_turns;
        let f = &mut self.fighters[i];
        let Some(w) = f.channel.as_mut() else { return false };
        w.lands_at += later;
        f.gauge_guard_turns = guard;
        if !f.statuses.iter().any(|s| s == GAUGE_GUARD_STATUS) {
            f.statuses.push(GAUGE_GUARD_STATUS.to_string());
        }
        let told = self.wind_up_of(i);
        self.pending_events.extend(told);
        true
    }

    fn signal_strike(&mut self, i: usize, aim: Option<usize>, lamp: Signals) -> Resolution {
        let mut effects = Vec::new();
        if let Some(t) = aim.filter(|&t| self.there_at(t, self.tick_count)) {
            let guarded = self.fighters[t].defending || self.fighters[t].braced;
            let share = if guarded { lamp.guarded } else { lamp.hit };
            if share > 0.0 {
                effects.extend(self.trial_hit(t, share));
            }
            if guarded {
                effects.push(self.mark(t, "guarded"));
                if self.fighters[i].gauge_guard_turns == 0 {
                    let guard = self.gauge_guard_turns;
                    let f = &mut self.fighters[i];
                    f.gauge = 0.0;
                    f.staggered = true;
                    f.gauge_guard_turns = guard;
                    f.statuses.push(GAUGE_GUARD_STATUS.to_string());
                    effects.push(self.mark(i, "staggered"));
                }
            }
        }
        self.show_machines();
        let hurt = effects.iter().any(|e| e.kind == EffectKind::Damage);
        Resolution {
            ability: None,
            damage_type: hurt.then_some(DamageType::Lightning),
            callout_text: None,
            action_id: None,
            actor_id: self.fighters[i].combatant_id.clone(),
            action: BattleActionKind::Skill,
            auto: true,
            flee_success: None,
            effects,
        }
    }

    /// How many skills a Boiler in this fight takes to burst.
    fn boils_at(&self, per_hero: f64) -> u32 {
        let heroes = self.fighters.iter().filter(|f| f.kind == CombatantKind::Player).count();
        ((per_hero * heroes as f64).ceil() as u32).max(2)
    }

    /// Any hero's turn without a skill lets one off the boil a little.
    fn cool_boilers(&mut self) {
        for b in self.fighters.iter_mut().filter(|f| f.alive).filter_map(|f| f.boils.as_mut()) {
            b.heat = b.heat.saturating_sub(1);
        }
        self.show_machines();
    }

    fn heat_boilers(&mut self, events: &mut Vec<Event>) {
        for i in 0..self.fighters.len() {
            if !self.fighters[i].alive || self.fighters[i].fade.is_some() || !self.any_player_alive() {
                continue;
            }
            let Some(mut b) = self.fighters[i].boils else { continue };
            b.heat += 1;
            self.fighters[i].boils = Some(b);
            if b.heat >= self.boils_at(b.skills_per_hero) {
                let res = self.burst(i, b);
                events.push(Event::Resolved(self.stamped(res)));
            }
        }
        if !self.any_player_alive() && !self.ended {
            self.lose(events);
        }
    }

    fn burst(&mut self, i: usize, b: Boils) -> Resolution {
        let side = self.fighters[i].faction.clone();
        let mut effects = Vec::new();
        for k in 0..self.fighters.len() {
            let f = &self.fighters[k];
            if k == i || !f.alive || f.away || f.phased_until > self.tick_count {
                continue;
            }
            let share = match f.kind {
                CombatantKind::Player if f.defending || f.braced => b.burst * 0.5,
                CombatantKind::Player => b.burst,
                _ if f.faction == side => b.kin,
                _ => continue,
            };
            effects.extend(self.trial_hit(k, share));
        }
        self.fighters[i].unbeatable = false;
        effects.extend(self.fall(i));
        Resolution {
            ability: None,
            damage_type: Some(DamageType::Fire),
            callout_text: Some("BOOM!".to_string()),
            action_id: None,
            actor_id: self.fighters[i].combatant_id.clone(),
            action: BattleActionKind::Skill,
            auto: true,
            flee_success: None,
            effects,
        }
    }

    /// Slake heals `mult` times as much from being struck too often (DG-97).
    pub fn lay_it_on(&mut self, mult: f64) {
        self.feast_mult = mult;
        for f in self.fighters.iter_mut().filter(|f| f.boss_kind == "slake") {
            if !f.statuses.iter().any(|s| s == GREEDY) {
                f.statuses.push(GREEDY.to_string());
            }
        }
        self.had_some_already();
    }

    fn a_turn_of(&self, i: usize, callout: Option<&str>, ty: Option<DamageType>, effects: Vec<ResolvedEffect>) -> Resolution {
        let hurt = effects.iter().any(|e| e.kind == EffectKind::Damage);
        Resolution {
            ability: None,
            damage_type: ty.filter(|_| hurt),
            callout_text: callout.map(str::to_string),
            action_id: None,
            actor_id: self.fighters[i].combatant_id.clone(),
            action: BattleActionKind::Skill,
            auto: true,
            flee_success: None,
            effects,
        }
    }

    /// `share` of every hero's HP, and half of it from one standing in a guard.
    fn over_everyone(&mut self, share: f64) -> Vec<ResolvedEffect> {
        let here: Vec<usize> = (0..self.fighters.len()).filter(|&k| self.fighters[k].kind == CombatantKind::Player && self.there_at(k, self.tick_count)).collect();
        here.into_iter()
            .flat_map(|k| {
                let guarded = self.fighters[k].defending || self.fighters[k].braced;
                self.trial_hit(k, if guarded { share * 0.5 } else { share })
            })
            .collect()
    }

    /// The creatures hero `i` hurt with `res`.
    fn struck_by(&self, i: usize, res: &Resolution) -> Vec<usize> {
        let mut out: Vec<usize> = Vec::new();
        for e in res.effects.iter().filter(|e| e.kind == EffectKind::Damage && e.amount.is_some_and(|n| n != 0)) {
            let of = self.idx(&e.target_id).filter(|&t| t != i && self.fighters[t].kind == CombatantKind::Monster && !out.contains(&t));
            out.extend(of);
        }
        out
    }

    /// What a hero's blows do to a waiter's plate and a guest's appetite.
    fn wait_on(&mut self, hero: usize, blows: &[usize], events: &mut Vec<Event>) {
        for &t in blows {
            if let Some(res) = self.had_enough(t) {
                events.push(Event::Resolved(self.stamped(res)));
                continue;
            }
            let f = &self.fighters[t];
            if !f.alive || f.fade.is_some() || !self.any_player_alive() {
                continue;
            }
            let res = if let Some(mut w) = f.waits {
                if w.struck & (1 << hero) != 0 {
                    self.spill(t, w)
                } else {
                    w.struck |= 1 << hero;
                    self.fighters[t].waits = Some(w);
                    if self.able().iter().any(|k| w.struck & (1 << k) == 0) {
                        continue;
                    }
                    self.set_down(t, w)
                }
            } else if f.dines.is_some_and(|d| f64::from(f.hp) < d.leaves_at * f64::from(f.max_hp)) {
                self.bolt(t)
            } else {
                continue;
            };
            events.push(Event::Resolved(self.stamped(res)));
        }
        if !self.any_player_alive() && !self.ended {
            self.lose(events);
        }
    }

    /// What bolts, once it is hurt enough to.
    fn had_enough(&mut self, i: usize) -> Option<Resolution> {
        let f = &mut self.fighters[i];
        let at = f.bolts_at.filter(|_| f.alive)?;
        if f.fade.is_none() && f64::from(f.hp) >= at * f64::from(f.max_hp) {
            return None;
        }
        f.fade = None;
        f.hp = f.hp.max(1);
        Some(self.bolt(i))
    }

    /// He sets the plate down, everybody eats, and he is done.
    fn set_down(&mut self, i: usize, w: Waits) -> Resolution {
        let mut effects = Vec::new();
        for k in (0..self.fighters.len()).filter(|&k| self.fighters[k].kind == CombatantKind::Player).collect::<Vec<_>>() {
            if self.there_at(k, self.tick_count) {
                let raw = self.scaled_to(k, w.heal);
                effects.extend(self.apply_heal(k, raw));
            }
        }
        let mut res = self.bolt(i);
        effects.append(&mut res.effects);
        Resolution { effects, callout_text: Some("Enjoy.".to_string()), ..res }
    }

    fn spill(&mut self, i: usize, w: Waits) -> Resolution {
        self.fighters[i].waits = Some(Waits { waited: 0, struck: 0, ..w });
        let effects = self.over_everyone(w.spill);
        self.a_turn_of(i, Some("CRASH!"), Some(DamageType::Fire), effects)
    }

    /// He only waits, and not for ever.
    fn waiter_turn(&mut self, i: usize, mut w: Waits) -> Option<Resolution> {
        self.reset_gauge(i);
        w.waited += 1;
        if w.waited >= w.patience {
            return Some(self.spill(i, w));
        }
        self.fighters[i].waits = Some(w);
        None
    }

    fn chair_turn(&mut self, i: usize, mut h: Holds) -> Resolution {
        self.reset_gauge(i);
        let held = h.who.filter(|&t| self.there_at(t, self.tick_count) && self.fighters[t].fade.is_none());
        let Some(t) = held else {
            let able = self.able();
            let free: Vec<usize> = able.iter().copied().filter(|&k| !self.fighters.iter().any(|f| f.alive && f.holds.is_some_and(|o| o.who == Some(k)))).collect();
            let from = if free.is_empty() { able } else { free };
            let n = (self.next_rand_unit() * from.len() as f64) as usize;
            let who = from.get(n.min(from.len().saturating_sub(1))).copied();
            self.fighters[i].holds = Some(Holds { who, stood: 0, ..h });
            let effects = who.map(|t| self.mark(t, HELD)).into_iter().collect();
            self.show_machines();
            return self.a_turn_of(i, Some("Do sit."), None, effects);
        };
        if self.fighters[t].defending || self.fighters[t].braced {
            h.stood += 1;
            let mut effects = vec![self.mark(t, "guarded")];
            if h.stood >= h.guards {
                h.who = None;
                if self.fighters[i].gauge_guard_turns == 0 {
                    let guard = self.gauge_guard_turns;
                    let f = &mut self.fighters[i];
                    f.staggered = true;
                    f.gauge_guard_turns = guard;
                    f.statuses.push(GAUGE_GUARD_STATUS.to_string());
                    effects.push(self.mark(i, "staggered"));
                }
            }
            self.fighters[i].holds = Some(h);
            self.show_machines();
            return self.a_turn_of(i, None, None, effects);
        }
        self.fighters[i].holds = Some(Holds { stood: 0, ..h });
        let effects = self.trial_hit(t, h.squeeze);
        self.a_turn_of(i, None, Some(DamageType::Blunt), effects)
    }

    fn guest_turn(&mut self, i: usize, d: Dines) -> Resolution {
        self.reset_gauge(i);
        if d.eaten < d.courses {
            self.fighters[i].dines = Some(Dines { eaten: d.eaten + 1, ..d });
            let raw = self.scaled_to(i, d.heals);
            let effects = self.mend(i, raw);
            return self.a_turn_of(i, Some("*chomp*"), None, effects);
        }
        self.fighters[i].dines = Some(Dines { eaten: 0, ..d });
        let effects = self.over_everyone(d.hit * f64::from(d.eaten));
        self.a_turn_of(i, Some("MORE!"), Some(DamageType::Blunt), effects)
    }

    /// Puts what is on offer, and who has had some, on the wire.
    fn show_banquet(&mut self) {
        let all = &self.fighters;
        if !all.iter().any(|f| f.waits.is_some() || f.holds.is_some() || f.dines.is_some()) {
            return;
        }
        let able = self.able();
        let all = &self.fighters;
        let served = all.iter().filter(|f| f.alive).filter_map(|f| f.waits).fold(0u64, |n, w| n | w.struck);
        let held: Vec<usize> = all.iter().filter(|f| f.alive).filter_map(|f| f.holds.and_then(|h| h.who)).collect();
        for (i, f) in self.fighters.iter_mut().enumerate() {
            let mut want: Vec<String> = Vec::new();
            if f.alive {
                want.extend((f.kind == CombatantKind::Player && served & (1 << i) != 0).then(|| SERVED.to_string()));
                want.extend(held.contains(&i).then(|| HELD.to_string()));
                want.extend(f.waits.map(|w| {
                    let had = able.iter().filter(|&k| w.struck & (1 << k) != 0).count();
                    format!("{PLATE_TOKEN}{had}:{}", able.len())
                }));
                want.extend(f.dines.map(|d| format!("{COURSES_TOKEN}{}:{}", d.eaten, d.courses)));
            }
            let ours = |s: &str| s == SERVED || s == HELD || s.starts_with(PLATE_TOKEN) || s.starts_with(COURSES_TOKEN);
            let now: Vec<&String> = f.statuses.iter().filter(|s| ours(s)).collect();
            if now != want.iter().collect::<Vec<_>>() {
                f.statuses.retain(|s| !ours(s));
                f.statuses.extend(want);
            }
        }
    }

    /// Puts what the floor's machines are doing on the wire.
    fn show_machines(&mut self) {
        self.show_banquet();
        let lit: Vec<usize> = self
            .fighters
            .iter()
            .filter(|f| f.alive && f.signals.is_some())
            .filter_map(|f| f.channel.and_then(|w| w.aim))
            .collect();
        for i in 0..self.fighters.len() {
            let at = self.fighters[i].boils.map(|b| (b.heat, self.boils_at(b.skills_per_hero)));
            let f = &mut self.fighters[i];
            let on = f.alive && lit.contains(&i);
            if on != f.statuses.iter().any(|s| s == LIT) {
                f.statuses.retain(|s| s != LIT);
                if on {
                    f.statuses.push(LIT.to_string());
                }
            }
            if f.signals.is_some() && !f.statuses.iter().any(|s| s == LAMP) {
                f.statuses.push(LAMP.to_string());
            }
            if let Some((now, at)) = at {
                let token = format!("{HEAT_TOKEN}{now}:{at}");
                if !f.statuses.contains(&token) {
                    f.statuses.retain(|s| !s.starts_with(HEAT_TOKEN));
                    f.statuses.push(token);
                }
            }
        }
    }

    /// Physical damage — the default path. A blow with no declared type is a weapon
    /// blow, so it answers to the back row like every other one.
    fn apply_damage(&mut self, target_i: usize, dmg: i32) -> Vec<ResolvedEffect> {
        // …and it DRAWS as the weapon it was. This path skips `apply_typed_damage`, so
        // without this the client is told nothing and eleven abilities land with no
        // effect at all. The actor's own basic type is the honest answer: a blow that
        // declares nothing is the swing that hero already makes.
        self.last_damage_type = self
            .active_actor
            .map(|a| self.fighters[a].basic_attack_type)
            .filter(|ty| *ty != DamageType::None)
            .or(Some(UNARMED_ATTACK_TYPE));
        self.apply_damage_reaching(target_i, dmg, true)
    }

    /// Does the target's RANK soften this blow? The single reach rule.
    ///
    /// A back rank is protected from a physical blow — and from nothing else. A spell, an
    /// elemental brand or a psychic Focus already reached it at full force, which is why
    /// the back rank is a caster's problem to solve and a swordsman's wall. A side that is
    /// surrounded has no behind left, so its back row has no protection at all.
    fn softened_by_rank(&self, target_i: usize, physical: bool) -> bool {
        let t = &self.fighters[target_i];
        if !(physical && t.back_row && !t.surrounded) {
            return false;
        }
        // …unless whoever is swinging can reach past the front line. A bow, a sling or a
        // thrown spear goes over the front rank and lands on the rear at full force — the
        // martial answer to a formation, where before it there was only a spell.
        !self.active_actor.is_some_and(|a| self.fighters[a].reach)
    }

    /// Whether two of them are left to share a mark. One alone has no pack to call.
    fn hunts_as_a_pack(&self) -> bool {
        self.fighters.iter().filter(|f| f.alive && f.target_profile == TargetProfile::GangUp).count() > 1
    }

    /// Who is caught between enemies (DG-62): heroes when two packs that came in separately
    /// both still stand, creatures when two parties do. It ends when one side of them is clear.
    fn look_round(&mut self) {
        let (heroes, creatures): (Vec<&Fighter>, Vec<&Fighter>) =
            self.fighters.iter().filter(|f| f.alive).partition(|f| f.kind == CombatantKind::Player);
        let heroes_caught = creatures.iter().any(|f| f.front != creatures[0].front);
        let creatures_caught = heroes.iter().any(|f| f.player_id != heroes[0].player_id);
        for f in &mut self.fighters {
            f.surrounded = if f.kind == CombatantKind::Player { heroes_caught } else { creatures_caught };
        }
        if !self.hunts_as_a_pack() {
            self.gang_target = None;
        }
        for f in &mut self.fighters {
            f.hunted = f.alive && self.gang_target.as_ref() == Some(&f.combatant_id);
        }
    }

    /// The party faces the earliest pack still standing, so any other pack is at its back.
    fn struck_from_behind(&self, target_i: usize) -> bool {
        let t = &self.fighters[target_i];
        let Some(by) = self.active_actor.map(|a| &self.fighters[a]) else { return false };
        let foe = |f: &&Fighter| f.alive && f.kind != CombatantKind::Player;
        t.kind == CombatantKind::Player
            && by.kind != CombatantKind::Player
            && self.fighters.iter().filter(foe).any(|f| f.front < by.front)
    }

    /// `physical` decides whether the target's RANK protects it. A spell, a Focus or an
    /// elemental breath reaches the back rank at full force; only a physical blow has to
    /// cross the front line to land.
    fn apply_damage_reaching(
        &mut self,
        target_i: usize,
        dmg: i32,
        physical: bool,
    ) -> Vec<ResolvedEffect> {
        if let Some(taken) = self.plate_takes(target_i) {
            return taken;
        }
        // AD-2 combos: the skill resolving right now may be cashing in a primer
        // another hero left on this target, and may leave one of its own.
        let (dmg, combo_hit) = self.resolve_combo(target_i, dmg);
        // A blazed target takes more from everyone, so the bonus lives here — the one
        // point every hit passes through — rather than in each ability that could benefit.
        let dmg = if self.is_marked(target_i) {
            ((dmg as f64) * self.explorer_mark_damage_mult).round() as i32
        } else {
            dmg
        };
        // A STAGGERED fighter is wide open. This is what a gauge knock BUYS beyond the tempo
        // — it lives here, the one point every hit passes through, rather than in each
        // ability that might benefit, exactly as the blaze bonus above does.
        let dmg = if self.fighters[target_i].staggered {
            ((dmg as f64) * self.staggered_damage_mult).round() as i32
        } else {
            dmg
        };
        let dmg = if self.struck_from_behind(target_i) {
            ((dmg as f64) * self.behind_damage_mult).round() as i32
        } else {
            dmg
        };
        // CR-6: a pack leader's living minions soak part of every blow aimed at it.
        let guard = self.pack_guard_fraction(target_i);
        let dmg = if guard > 0.0 {
            ((dmg as f64) * (1.0 - guard)).round() as i32
        } else {
            dmg
        };
        let last_stand = self.last_stand_mult(target_i);
        let dmg = if last_stand > 1.0 { ((dmg as f64) * last_stand).round() as i32 } else { dmg };
        let trial = self.trial_damage_mult(target_i);
        let dmg = if trial != 1.0 { ((dmg as f64) * trial).round() as i32 } else { dmg };
        // A BLOW BRINGS YOU ROUND. Being struck knocks dread and confusion out of whoever
        // takes it — theirs or yours — which gives a party with no mender an answer that is
        // not a bottle, and makes hitting a terrified creature a way to wake it up too.
        let woken = if physical {
            self.shake_off(target_i, meld_proto::statuses::CLEARED_BY_A_HIT)
        } else {
            Vec::new()
        };
        // Back-row formation softens an incoming PHYSICAL blow (before Barrier/HP).
        // It used to soften everything, which made the back row a free 2x effective HP
        // for the whole party — nothing reached past it and nothing was given up for it.
        //
        // THE ONE PLACE reach is resolved. Rank, damage type and being surrounded all decide it
        // together, and every hit in the game passes through here — a second copy of this
        // rule at some other call site is the exact drift that has bitten this repo twice.
        let dmg = if self.softened_by_rank(target_i, physical) {
            (dmg as f64 * self.back_row_damage_mult).round() as i32
        } else {
            dmg
        };
        let t = &mut self.fighters[target_i];
        let hp_loss = dmg.max(0);
        // The points the FLAWLESS bonus asks about, counted where they are lost — see
        // `Fighter::damage_taken`. Every hit in the game passes through here, so this is
        // the only place that has to count.
        t.damage_taken += hp_loss;
        let wakes = t.kind != CombatantKind::Player && hp_loss > 0;
        let overkill = hp_loss - t.hp;
        let held = t.holds_at > 0;
        let begins = t.alive && t.fade.is_none() && overkill >= 0 && !held;
        if t.alive && !begins {
            t.spend(hp_loss);
        }
        let mut effects = vec![ResolvedEffect { modifier_flag: None,
            target_id: t.combatant_id.clone(),
            kind: EffectKind::Damage,
            amount: Some(hp_loss),
            status: None,
            hp_after: t.hp,
        }];
        effects.extend(woken);
        self.trial_note_hurt(target_i, hp_loss);
        if wakes {
            self.woken(target_i);
        }
        if begins {
            effects.extend(self.start_fading(target_i, overkill));
        } else if self.fighters[target_i].spent() {
            effects.extend(self.fall(target_i));
        }
        effects.extend(self.down_the_chain(target_i, hp_loss));
        // A cashed-in combo is announced so the client can call it out; a player who
        // cannot see the sequence land will never learn to build for it.
        if let Some(key) = combo_hit {
            effects.insert(
                0,
                ResolvedEffect {
                    modifier_flag: None,
                    target_id: self.fighters[target_i].combatant_id.clone(),
                    kind: EffectKind::StatusApplied,
                    amount: None,
                    status: Some(format!("combo:{key}")),
                    hp_after: self.fighters[target_i].hp,
                },
            );
        }
        effects
    }

    /// A boss nobody can beat would otherwise wind up its shell for as long as the last hero knocks it.
    fn out_of_patience(&self, i: usize) -> bool {
        self.fighters[i].unbeatable && self.tick_count as f64 * self.tick_ms > self.unbeatable_patience_ms as f64
    }

    /// How much harder a hero is hit the longer they stand against a boss nobody can beat.
    fn last_stand_mult(&self, target_i: usize) -> f64 {
        if self.fighters[target_i].kind != CombatantKind::Player || !self.fighters.iter().any(|f| f.unbeatable) {
            return 1.0;
        }
        let over = (self.tick_count() as f64 * self.tick_ms - self.unbeatable_patience_ms as f64).max(0.0);
        (over / self.unbeatable_doubles_ms.max(1) as f64).min(16.0).exp2()
    }

    /// The one way anybody dies.
    fn fall(&mut self, i: usize) -> Vec<ResolvedEffect> {
        let f = &mut self.fighters[i];
        if !f.alive {
            return Vec::new();
        }
        if f.unbeatable || f.bolts_at.is_some() {
            f.hp = 1;
            f.fade = None;
            return Vec::new();
        }
        if f.undoes.is_some() {
            f.hp = 1;
            return self.undo(i);
        }
        f.alive = false;
        f.hp = 0;
        f.fade = None;
        f.channel = None;
        f.spored = 0;
        // Or a hero raised later never charges again.
        f.awaiting = false;
        // What the gear tax is charged on (GR-2).
        f.falls += 1;
        let mut effects = self.trial_boss_fell(i);
        effects.push(ResolvedEffect { modifier_flag: None,
            target_id: self.fighters[i].combatant_id.clone(),
            kind: EffectKind::Ko,
            amount: None,
            status: None,
            hp_after: 0,
        });
        // CR-6: killing the big one BREAKS the pack — the littles hit softer (via
        // `pack_attack_mult`) and, if the rules say so, bolt when they drop low.
        // Announced per minion so the client can show the moment the fight turns.
        if self.fighters[i].pack_role == PackRole::Leader {
            let faction = self.fighters[i].faction.clone();
            let routed: Vec<usize> = self
                .fighters
                .iter()
                .enumerate()
                .filter(|(_, f)| f.alive && f.pack_role == PackRole::Minion && f.faction == faction)
                .map(|(m, _)| m)
                .collect();
            for m in routed {
                if self.pack_rout_flees {
                    self.fighters[m].flees = true;
                }
                effects.push(self.mark(m, "routed"));
            }
        }
        effects
    }

    /// CR-6 pack AI: how a pack's state bends one blow.
    ///
    /// - A **minion** hits harder while its leader lives (`pack_aura_atk_mult`) and
    ///   softer once it has routed (`pack_rout_atk_mult`) — so breaking the big one
    ///   is felt immediately.
    /// - A **leader** takes less damage for every living minion
    ///   (`pack_guard_per_minion`, capped) — so clearing the littles first is the
    ///   other valid line. Which order is better depends on the pack, which is the
    ///   whole point of a pack fight.
    fn pack_attack_mult(&self, actor_i: usize) -> f64 {
        match self.fighters[actor_i].pack_role {
            PackRole::Minion => {
                if self.pack_leader_alive(&self.fighters[actor_i].faction) {
                    self.pack_aura_atk_mult
                } else {
                    self.pack_rout_atk_mult
                }
            }
            _ => 1.0,
        }
    }

    /// The fraction of a leader's incoming damage its living minions soak.
    fn pack_guard_fraction(&self, target_i: usize) -> f64 {
        if self.fighters[target_i].pack_role != PackRole::Leader {
            return 0.0;
        }
        let faction = &self.fighters[target_i].faction;
        let minions = self
            .fighters
            .iter()
            .filter(|f| {
                f.alive && f.pack_role == PackRole::Minion && &f.faction == faction
            })
            .count();
        (self.pack_guard_per_minion * minions as f64).min(self.pack_guard_cap)
    }

    fn pack_leader_alive(&self, faction: &str) -> bool {
        self.fighters
            .iter()
            .any(|f| f.alive && f.pack_role == PackRole::Leader && f.faction == faction)
    }

    /// The wire/status token a blazed target carries.
    pub const MARK_STATUS: &'static str = "marked";

    /// The wire/status token a distracted creature carries.
    pub const DISTRACT_STATUS: &'static str = "distracted";

    /// Does this fighter carry `name` right now?
    fn has_timed_status(&self, i: usize, name: &str) -> bool {
        self.fighters[i]
            .timed_statuses
            .iter()
            .any(|(n, until)| n == name && *until > self.tick_count)
    }

    /// Is this fighter currently blazed? Read on every incoming hit.
    fn is_marked(&self, i: usize) -> bool {
        self.has_timed_status(i, Self::MARK_STATUS)
    }

    /// Is this fighter distracted? Read when it swings, and when the party tries to leave.
    fn is_distracted(&self, i: usize) -> bool {
        self.has_timed_status(i, Self::DISTRACT_STATUS)
    }

    /// Put a timed token on a fighter, extending rather than stacking.
    fn apply_timed(&mut self, target_i: usize, name: &str, ticks: u64) -> ResolvedEffect {
        let until = self.tick_count + ticks;
        match self.fighters[target_i].timed_statuses.iter_mut().find(|(n, _)| n == name) {
            Some(s) => s.1 = s.1.max(until),
            None => self.fighters[target_i].timed_statuses.push((name.to_string(), until)),
        }
        ResolvedEffect {
            modifier_flag: None,
            target_id: self.fighters[target_i].combatant_id.clone(),
            kind: EffectKind::StatusApplied,
            amount: None,
            status: Some(name.to_string()),
            hp_after: self.fighters[target_i].hp,
        }
    }

    /// Blaze a target: for `explorer_mark_ticks`, everything the party lands on it hits
    /// harder. Re-blazing extends the window rather than stacking the multiplier, so two
    /// Explorers are worth more uptime and not double damage.
    fn apply_mark(&mut self, target_i: usize) -> ResolvedEffect {
        let ticks = self.explorer_mark_ticks;
        self.apply_timed(target_i, Self::MARK_STATUS, ticks)
    }

    /// AD-2: apply the combo layer to one incoming hit.
    ///
    /// Returns the (possibly amplified) damage and the combo key that fired. The
    /// payoff is checked BEFORE priming so an ability that is both a setup and a
    /// payoff can never prime itself into its own bonus.
    fn resolve_combo(&mut self, target_i: usize, dmg: i32) -> (i32, Option<&'static str>) {
        use meld_proto::synergies as syn;
        let Some(skill) = self.active_skill.clone() else {
            return (dmg, None);
        };
        let mut out = dmg;
        let mut fired = None;
        if let Some(c) = syn::combo_for_payoff(&skill) {
            let token = syn::primer_status(c.key);
            let primed = self.fighters[target_i]
                .timed_statuses
                .iter()
                .any(|(n, until)| *n == token && *until > self.tick_count);
            if primed {
                out = (dmg as f64 * c.damage_mult).round() as i32;
                // Consumed: a primer pays once, or a party could bank one and cash
                // it repeatedly off a single setup turn.
                self.fighters[target_i].timed_statuses.retain(|(n, _)| *n != token);
                fired = Some(c.key);
                let twin = self.active_actor.is_some_and(|a| self.fighters[a].twin);
                self.other_hand_combo = twin.then_some((target_i, c.damage_mult));
            } else if let Some((_, mult)) = self.other_hand_combo.filter(|(t, _)| *t == target_i) {
                out = (dmg as f64 * mult).round() as i32;
            }
        }
        if let Some(c) = syn::combo_for_setup(&skill) {
            let token = syn::primer_status(c.key);
            let until = self.tick_count + self.combo_window_ticks;
            match self.fighters[target_i]
                .timed_statuses
                .iter_mut()
                .find(|(n, _)| *n == token)
            {
                Some(s) => s.1 = s.1.max(until),
                None => self.fighters[target_i].timed_statuses.push((token, until)),
            }
        }
        (out, fired)
    }

    fn reset_gauge(&mut self, i: usize) {
        // Acting is what brings you back UP: the stagger ends here, and one of the guard's
        // turns is spent. The guard deliberately outlives this turn — if it lapsed the moment
        // the fighter recovered, the party would re-knock instantly and every boss turn in
        // the fight would be a rebuke.
        self.fighters[i].staggered = false;
        self.fighters[i].gauge_guard_turns = self.fighters[i].gauge_guard_turns.saturating_sub(1);
        if self.fighters[i].gauge_guard_turns == 0 {
            self.fighters[i].statuses.retain(|s| s != GAUGE_GUARD_STATUS);
        }
        // A brace lasts until you come round again, and this is where you come round. It is
        // cleared for EVERY turn rather than only for a swing (which is what `defending`
        // does) — including a second Defend, which then re-arms it below.
        self.fighters[i].braced = false;
        self.fighters[i].counter_ready = false;
        // The catch-up is spent by the turn it bought, exactly like the brace above it.
        self.fighters[i].surged = false;
        // A Snare is counted in the target's OWN turns, so this is where one is spent — the
        // same point `gauge_guard_turns` above is decremented, and for the same reason.
        self.fighters[i].snared_turns = self.fighters[i].snared_turns.saturating_sub(1);
        // Acting is proof the hold lapsed, so nothing can be carried into the next charge.
        self.fighters[i].stagger_hold_until = 0;
        self.fighters[i].cut_off = false;
        self.fighters[i].gauge = 0.0;
        self.fighters[i].awaiting = false;
    }

    fn check_terminal(&mut self, events: &mut Vec<Event>) {
        if self.ended {
            return;
        }
        if !self.any_enemy_alive() {
            self.ended = true;
            events.push(Event::Ended {
                outcome: BattleOutcome::Victory,
            });
        } else if !self.any_player_alive() {
            self.lose(events);
        } else if self.wholly_paralysed() {
            // EVERY hero held still is a death, not a stalemate. Paralysis skips the turn, so
            // a party where nobody can act would otherwise stand there while the creatures
            // worked through them — an unbounded soft-lock of exactly the kind a gauge CAP
            // used to cause. Ending it is what keeps the condition bounded.
            self.lose(events);
        }
    }

    /// Whether every hero still standing is paralysed — nobody left who can act.
    fn wholly_paralysed(&self) -> bool {
        let mut any = false;
        for (i, f) in self.fighters.iter().enumerate() {
            if f.kind != CombatantKind::Player || !f.alive {
                continue;
            }
            any = true;
            if !self.has(i, "paralyzed") {
                return false;
            }
        }
        any
    }

    /// Flee chance (combat-atb.md): `base − penalty·max(0, tier_gap)`, floored.
    /// Structure in code; coefficients from balance.
    fn flee_chance(&self, tier_gap: i32) -> f64 {
        let raw = self.flee_base - self.flee_penalty_per_tier * tier_gap.max(0) as f64;
        raw.max(self.flee_floor)
    }

    fn next_rand_unit(&mut self) -> f64 {
        // Numerical Recipes LCG — deterministic per seed.
        self.rng = self
            .rng
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.rng >> 11) as f64) / ((1u64 << 53) as f64)
    }
}

#[cfg(test)]
mod tests {
    /// **A FIGHT NO LONGER OPENS THE SAME WAY TWICE.** Every gauge used to start at 0, so
    /// the first round was a pure function of `speed_stat` — the same encounter, the same
    /// opening, forever. A roll makes it a thing that happened.
    #[test]
    fn everybody_rolls_at_the_bell_and_two_fights_differ() {
        let b = Balance::load_default().unwrap();
        let gauges = |seed: u64| {
            let mut battle = Battle::new(
                "b".into(),
                EncounterClass::Standard,
                vec![player("h1", 60), player("h2", 60)],
                vec![monster("m1", 900, 1), monster("m2", 900, 1)],
                &b,
                seed,
            );
            battle.open(Opening::Rolled);
            let (mine, foes) = battle.wire_combatants();
            mine.iter().chain(foes.iter()).map(|c| c.gauge).collect::<Vec<f64>>()
        };
        let a = gauges(1);
        let c = gauges(999);
        assert_ne!(a, c, "two seeds opened the same fight identically");
        // Nobody is handed a free turn: a roll decides the ORDER, and an ambush is what
        // "you act first" is for.
        for g in a.iter().chain(c.iter()) {
            assert!(
                (0.0..=b.battle.initiative_max + 1e-9).contains(g),
                "an initiative roll granted {g} of a gauge, past the {} cap",
                b.battle.initiative_max
            );
        }
        // And it is DETERMINISTIC — the engine is a seeded state machine.
        assert_eq!(gauges(1), a, "the same seed opened the fight differently");
    }

    /// **ADVANTAGE GOES TO INNATE DODGE**, kept-best over `initiative_advantage_rolls`.
    /// One rule instead of a list of class keys, so a dodge class added later gets it
    /// rather than being forgotten — asserted as a DISTRIBUTION, because a single roll
    /// says nothing about advantage and the values are `[TUNABLE]`.
    #[test]
    fn a_dodger_sees_it_coming_first() {
        let b = Balance::load_default().unwrap();
        let mean = |dodge: f64| {
            let mut total = 0.0;
            for seed in 1..200u64 {
                let mut mine = vec![player("h1", 60)];
                mine[0].dodge = dodge;
                let mut battle = Battle::new(
                    "b".into(),
                    EncounterClass::Standard,
                    mine,
                    vec![monster("m1", 900, 1)],
                    &b,
                    seed,
                );
                battle.open(Opening::Rolled);
                total += battle.wire_combatants().0[0].gauge;
            }
            total / 199.0
        };
        let plain = mean(0.0);
        let quick = mean(12.0);
        assert!(
            quick > plain * 1.15,
            "a dodge class opened no quicker than a plodder: {quick:.3} vs {plain:.3}"
        );
    }

    /// **A FIGHT DOES NOT START SWINGING.** Nothing acts and no gauge moves for
    /// `[battle] open_grace_ms` — reported from play as "creatures now attack you as soon
    /// as a fight starts". Initiative sharpened it rather than causing it: an AMBUSH opens
    /// on a full gauge and used to resolve on tick 1, before the battle screen had
    /// finished arriving.
    ///
    /// It holds BOTH sides, so the order the roll decided survives untouched — a grace
    /// that paused only the creatures would hand the party the first move for free and
    /// make an ambush unlosable.
    #[test]
    fn nothing_swings_in_the_first_beat_of_a_fight() {
        let b = Balance::load_default().unwrap();
        let grace = b.battle.open_grace_ms;
        assert!(grace >= 1000, "a grace of {grace}ms is not a beat anybody can read");
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("h1", 60)],
            vec![monster("m1", 900, 1)],
            &b,
            7,
        );
        // The worst case: the creatures chose the moment and open on a FULL gauge.
        battle.open(Opening::Ambush);
        let ticks = grace / b.battle.tick_ms.max(1);
        for n in 0..ticks {
            assert!(
                battle.tick().is_empty(),
                "something resolved {n} ticks in, inside the {grace}ms opening beat"
            );
        }
        // …and the instant it lapses, the side that won the opening acts.
        let mut acted = false;
        for _ in 0..20 {
            if !battle.tick().is_empty() {
                acted = true;
                break;
            }
        }
        assert!(acted, "the grace never lapsed — the fight is frozen, not paced");
    }

    /// **AN AMBUSH AND A SURPRISE ARE MIRRORS, AND NEITHER IS A ROLL.** A side that chose
    /// the moment opens on a full gauge and the other on nothing — an opening that could
    /// be out-rolled is not an ambush.
    #[test]
    fn an_ambush_is_the_mirror_of_a_surprise() {
        let b = Balance::load_default().unwrap();
        let open = |o: Opening| {
            let mut battle = Battle::new(
                "b".into(),
                EncounterClass::Standard,
                vec![player("h1", 60), player("h2", 60)],
                vec![monster("m1", 900, 1), monster("m2", 900, 1)],
                &b,
                7,
            );
            battle.open(o);
            let (m, f) = battle.wire_combatants();
            (
                m.iter().map(|c| c.gauge).collect::<Vec<_>>(),
                f.iter().map(|c| c.gauge).collect::<Vec<_>>(),
            )
        };
        // The side that chose the moment acts first, WHOLE side before whole side — and its
        // best roll lands on exactly a full gauge, so a surprise still hands you a turn now.
        let sided = |won: &[f64], lost: &[f64]| {
            let slowest_winner = won.iter().copied().fold(f64::MAX, f64::min);
            let quickest_loser = lost.iter().copied().fold(0.0, f64::max);
            assert!(
                slowest_winner > quickest_loser,
                "the opening stopped being one-sided: {won:?} vs {lost:?}"
            );
            assert!(
                won.iter().copied().fold(0.0, f64::max) >= 1.0,
                "nobody on the favoured side actually got a turn: {won:?}"
            );
        };
        let (heroes, foes) = open(Opening::Surprise);
        sided(&heroes, &foes);
        let (heroes, foes) = open(Opening::Ambush);
        sided(&foes, &heroes);
    }

    #[test]
    fn resisting_a_blow_speeds_you_up_for_a_moment_whichever_side_you_are_on() {
        let b = Balance::load_default().unwrap();
        let fight = |m_resists: f64, h_resists: f64| {
            let mut m = monster("m1", 5_000, 1);
            m.damage_modifiers.insert(DamageType::Slash, m_resists);
            m.basic_attack_type = DamageType::Slash;
            let mut h = player("h1", 60);
            h.basic_attack_type = DamageType::Slash;
            h.damage_modifiers.insert(DamageType::Slash, h_resists);
            h.max_hp = 5_000;
            h.hp = 5_000;
            let mut bt = Battle::new("b".into(), EncounterClass::Standard, vec![h], vec![m], &b, 7);
            bt.skip_opening();
            bt.crit_chance_cap = 0.0;
            bt
        };
        let blow = |bt: &mut Battle, from: &str, to: &str| {
            let a = bt.idx(from).unwrap();
            let mut res = bt.resolve_attack(a, to, None).expect("the blow lands");
            bt.answer_the_blow(&mut res);
        };
        let gain = |bt: &mut Battle, who: &str| {
            let i = bt.idx(who).unwrap();
            bt.fighters[i].gauge = 0.0;
            bt.tick();
            bt.fighters[bt.idx(who).unwrap()].gauge
        };
        for (from, to) in [("h1", "m1"), ("m1", "h1")] {
            let mut plain = fight(1.0, 1.0);
            let mut tough = fight(0.5, 0.5);
            blow(&mut plain, from, to);
            for _ in 0..4 {
                blow(&mut tough, from, to);
            }
            let (slow, fast) = (gain(&mut plain, to), gain(&mut tough, to));
            assert!((fast / slow - b.battle.resist_haste_mult).abs() < 1e-6, "{to}: {fast} vs {slow}");
            assert_eq!(gain(&mut tough, from), gain(&mut plain, from), "the one who swung gains nothing");
            for _ in 0..b.battle.resist_haste_ticks {
                tough.tick_count += 1;
            }
            assert_eq!(gain(&mut tough, to), gain(&mut plain, to), "{to} never slowed down again");
        }
    }

    /// **A WEAKNESS HOLDS YOU STILL; IT DOES NOT TAKE GROUND.** Hitting a creature's element
    /// used to be worth a damage multiplier and nothing else, so "what is it made of" was an
    /// arithmetic question. It seizes the thing up now — and it keeps the ground it already
    /// made, which is what tells it apart on the bar from a crit's knock backwards.
    #[test]
    fn a_weak_hit_pins_the_gauge_without_taking_it() {
        let b = Balance::load_default().unwrap();
        let mut m = monster("m1", 5_000, 1);
        m.damage_modifiers.insert(DamageType::Slash, 2.0);
        let mut bt = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("h1", 60)],
            vec![m],
            &b,
            7,
        );
        bt.skip_opening();
        let (h, mi) = (bt.idx("h1").unwrap(), bt.idx("m1").unwrap());
        bt.fighters[h].basic_attack_type = DamageType::Slash;
        bt.fighters[mi].gauge = 0.6;
        bt.fighters[h].gauge = 1.0;
        bt.fighters[h].awaiting = true;
        bt.submit(
            "h1",
            "00000000-0000-7000-8000-000000000001".to_string(),
            BattleActionKind::Attack,
            Some(vec!["m1".to_string()]),
            None,
            None,
        )
        .expect("the swing lands");
        let mi = bt.idx("m1").unwrap();
        assert!(
            bt.fighters[mi].gauge >= 0.6 - 1e-9,
            "a weakness took ground instead of freezing it: {}",
            bt.fighters[mi].gauge
        );
        assert!(
            bt.fighters[mi].timed_statuses.iter().any(|(n, _)| n == PINNED_STATUS),
            "a weak hit did not pin its target"
        );
        // …and while it holds, the gauge really does not move.
        let held = bt.fighters[mi].gauge;
        bt.tick();
        assert_eq!(
            bt.fighters[bt.idx("m1").unwrap()].gauge,
            held,
            "a pinned fighter kept charging"
        );
    }

    /// **THE OPENING BEAT MUST NOT ARRIVE AS A LINE OF STRANGERS.** The server broadcasts a
    /// `gauge_update` every tick whether or not the engine returned any events, and that
    /// message serializes `gauge_views`, which reads `statuses_cache`. The refresh that
    /// fills that cache sat at the END of `tick`, past the grace's early return — so for the
    /// whole opening beat it stayed the empty vector every `Fighter` is born with.
    ///
    /// An empty status list is not "no news" on the far side: the client assigns it
    /// wholesale, so every combatant lost its `class:`, its `row:back`, its barrier and its
    /// pack role at once, and heroes fell back to the default sprite. Reported from play as
    /// the first couple of seconds of a fight showing nothing but Explorers — and "a couple
    /// of seconds" is `open_grace_ms` exactly.
    #[test]
    fn the_opening_grace_still_says_who_everybody_is() {
        let b = Balance::load_default().unwrap();
        let mut hero = player("h1", 60);
        hero.class_key = "phoenix_guard".to_string();
        hero.back_row = true;
        let mut bt = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![hero],
            vec![monster("m1", 500, 1)],
            &b,
            7,
        );
        // Deliberately NOT `skip_opening`: the grace is the window under test.
        assert!(b.battle.open_grace_ms > 0, "there is no grace to test");
        bt.tick();
        let (_, _, _, statuses) = bt
            .gauge_views()
            .find(|(id, _, _, _)| *id == "h1")
            .map(|(a, b, c, d)| (a, b, c, d.to_vec()))
            .expect("the hero is in the gauge feed");
        assert!(
            statuses.iter().any(|s| s == "class:phoenix_guard"),
            "the opening beat forgot the hero's class: {statuses:?}"
        );
        // …and it is every status, not just the one the sprite reads.
        assert!(
            statuses.iter().any(|s| s == "row:back"),
            "the opening beat forgot the formation: {statuses:?}"
        );
    }

    /// **BEING PUSHED PAST THE START OF THE TRACK COSTS A WHOLE TURN.** A recoil that bottoms
    /// the gauge out has nothing left to take, so the overflow is paid in time: the fighter
    /// is held at zero for as long as it would have needed to charge from empty, and its
    /// icon sits parked at the left of the bar for the whole of it. Without the hold, a
    /// staggered fighter starts charging again on the very next tick and "staggered" is a
    /// damage multiplier the player can only infer from numbers.
    #[test]
    fn a_stagger_holds_the_gauge_at_the_start_for_a_whole_turn() {
        let b = Balance::load_default().unwrap();
        let mut bt = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("h1", 60)],
            vec![monster("m1", 5_000, 1)],
            &b,
            7,
        );
        bt.skip_opening();
        let mi = bt.idx("m1").unwrap();
        // Just short of the knock, so it bottoms out rather than merely losing ground.
        bt.fighters[mi].gauge = b.battle.recoil_gauge_loss * 0.5;
        bt.recoil(mi);
        assert!(bt.fighters[mi].staggered, "bottoming out did not stagger");
        let hold = bt.fighters[mi].stagger_hold_until;
        assert!(hold > bt.tick_count, "a stagger did not hold the gauge at all");
        // It is a WHOLE turn: the hold is what that fighter's own charge from empty costs.
        let expected = bt.charge_ticks(mi, b.battle.stagger_turn_fraction);
        assert_eq!(hold - bt.tick_count, expected, "a stagger cost the wrong amount of time");
        // …and for every tick of it the icon does not move off the start of the track. The
        // deadline is exclusive, the same convention every other timed status here keeps.
        while bt.tick_count + 1 < hold {
            bt.tick();
            let mi = bt.idx("m1").unwrap();
            assert_eq!(bt.fighters[mi].gauge, 0.0, "a staggered fighter charged while held");
        }
        bt.tick();
        assert!(
            bt.fighters[bt.idx("m1").unwrap()].gauge > 0.0,
            "a staggered fighter never started charging again"
        );
    }

    /// **A TELL THAT OUTLIVES ITS EFFECT IS A LIE.** Lapsed timed statuses are swept every
    /// tick for everybody, not as each fighter takes its own turn — swept on the turn, a
    /// `pinned` tell rides from the tick it lapses until that creature next acts, which for
    /// a slow creature is seconds of the bar drawing a wall holding a gauge that is already
    /// charging again.
    #[test]
    fn a_lapsed_tell_stops_riding_the_wire_before_its_owner_acts() {
        let b = Balance::load_default().unwrap();
        let mut bt = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("h1", 60)],
            vec![monster("m1", 5_000, 1)],
            &b,
            7,
        );
        bt.skip_opening();
        let mi = bt.idx("m1").unwrap();
        // A creature slow enough that its next turn is a long way off — the case where a
        // sweep-on-your-own-turn leaves the tell up longest.
        bt.fighters[mi].speed_stat = 1;
        bt.fighters[mi].gauge = 0.0;
        bt.pin(mi, 1);
        assert!(
            bt.fighters[mi].build_wire_statuses().iter().any(|s| s == PINNED_STATUS),
            "the pin never reached the wire"
        );
        for _ in 0..=b.battle.pinned_ticks_max {
            bt.tick();
        }
        let mi = bt.idx("m1").unwrap();
        assert!(
            !bt.fighters[mi].build_wire_statuses().iter().any(|s| s == PINNED_STATUS),
            "a lapsed pin was still telling the player its target was held"
        );
        // …and the gauge the tell claimed was frozen really is moving again.
        assert!(bt.fighters[mi].gauge > 0.0, "the hold outlived its own deadline");
    }

    /// **A HOLD IS AS LONG AS THE BLOW WAS HEAVY.** A flat pin makes a graze and the biggest
    /// hit of the fight hold a creature for exactly as long, which is the same "a rule you
    /// can only infer" failure the stagger tell above fixes. It is a share of the target's
    /// OWN max HP for the reason every magnitude landing on a fighter here is one: the same
    /// 40 damage is most of a level-1 hero and a rounding error on a gatekeeper.
    #[test]
    fn a_heavier_pinning_blow_holds_its_target_for_longer() {
        let b = Balance::load_default().unwrap();
        let bt = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("h1", 60)],
            vec![monster("m1", 1_000, 1)],
            &b,
            7,
        );
        let mi = bt.idx("m1").unwrap();
        let max_hp = bt.fighters[mi].max_hp;
        let graze = bt.pin_ticks_for(mi, 1);
        let solid = bt.pin_ticks_for(mi, (max_hp as f64 * b.battle.pinned_hp_fraction_full * 0.5) as i32);
        let heavy = bt.pin_ticks_for(mi, max_hp);
        assert!(graze < solid && solid < heavy, "the hold did not track the blow: {graze}/{solid}/{heavy}");
        assert_eq!(graze, b.battle.pinned_ticks_min, "the lightest blow did not hold for the minimum");
        assert_eq!(heavy, b.battle.pinned_ticks_max, "a blow past the ceiling held for longer than the max");
        // ⚠️ THE GUARD HAS TO STAY WIDER THAN THE HOLD, or a pinned fighter can be re-pinned
        // before it has charged at all and is frozen out of the fight — the unbounded lock
        // `flinch_guard_ticks` exists to prevent, reached from the other direction.
        assert!(
            b.battle.pinned_ticks_max < b.battle.flinch_guard_ticks,
            "the flinch guard is no longer wider than the longest hold"
        );
    }

    /// **A SNARE DRAGS FOR A COUNTED NUMBER OF THE TARGET'S OWN TURNS.** Counted in turns
    /// rather than ticks because creature `speed_stat` is a fixed 40-125 while a hero's climbs
    /// with Dex — the same tick deadline is several turns for one fighter and half a turn for
    /// another, and "slowed for five turns" is the only phrasing that means one thing.
    #[test]
    fn a_snare_drags_for_a_counted_number_of_the_targets_own_turns() {
        let b = Balance::load_default().unwrap();
        let mut bt = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("h1", 60)],
            vec![monster("m1", 5_000, 1)],
            &b,
            7,
        );
        bt.skip_opening();
        let mi = bt.idx("m1").unwrap();
        bt.apply_snare(mi);
        assert_eq!(bt.fighters[mi].snared_turns, b.battle.explorer_snare_turns);
        // It SAYS so on the wire, or a dragging gauge is indistinguishable from a slow one.
        assert!(
            bt.fighters[mi].build_wire_statuses().iter().any(|s| s == SNARE_STATUS),
            "a snared fighter did not say so"
        );
        // Re-snaring refreshes rather than deepening: a rate that compounds is how a slow
        // becomes a lock by accident.
        bt.apply_snare(mi);
        assert_eq!(bt.fighters[mi].snared_turns, b.battle.explorer_snare_turns);
        // …and a turn of it is spent by the target ACTING, not by the clock running.
        let before = bt.fighters[mi].snared_turns;
        for _ in 0..50 {
            bt.tick();
        }
        assert_eq!(
            bt.fighters[bt.idx("m1").unwrap()].snared_turns, before,
            "a snare was spent by the clock rather than by the target taking its turn"
        );
        let mi = bt.idx("m1").unwrap();
        bt.reset_gauge(mi);
        assert_eq!(bt.fighters[mi].snared_turns, before - 1, "acting did not spend a snare turn");
    }

    /// **A CRIT KNOCKS YOU BACKWARDS**, and being pushed all the way to the start of the
    /// track leaves you STAGGERED — the flag the engine already had, so "down means open"
    /// applies however the target got there.
    #[test]
    fn a_crit_knocks_the_gauge_back_and_bottoming_out_staggers() {
        let b = Balance::load_default().unwrap();
        let mut bt = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("h1", 60)],
            vec![monster("m1", 500_000, 1)],
            &b,
            7,
        );
        bt.skip_opening();
        let mi = bt.idx("m1").unwrap();
        bt.fighters[mi].gauge = 0.05;
        // Force the crit rather than fishing for one: the rule under test is what a crit
        // DOES, not how often it happens.
        let before = bt.fighters[mi].gauge;
        let fx = bt.recoil(mi);
        let after = bt.fighters[bt.idx("m1").unwrap()].gauge;
        assert!(after < before, "a recoil took no ground: {before} -> {after}");
        assert_eq!(after, 0.0, "this one should have bottomed out");
        assert!(
            bt.fighters[bt.idx("m1").unwrap()].staggered,
            "pushed all the way back and not staggered"
        );
        assert!(
            fx.iter().any(|e| e.status.as_deref() == Some("staggered")),
            "the stagger was never reported, so nothing can draw it"
        );
    }

    /// ⚠️ **NEITHER CAN BE CHAINED TO HOLD A CREATURE DOWN.** Gauge denial in this engine has
    /// already composed into a 464-hero-turn lock once. These are small and frequent, which
    /// is that bug from the other direction — one guard covers both, so a party branded into
    /// one creature's weakness is bounded to one effect per window and the creature is
    /// guaranteed gaps in which it charges normally.
    #[test]
    fn a_pinned_creature_still_gets_to_charge() {
        let b = Balance::load_default().unwrap();
        let mut m = monster("m1", 500_000, 1);
        m.damage_modifiers.insert(DamageType::Slash, 2.0);
        let mut bt = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("h1", 60), player("h2", 60), player("h3", 60), player("h4", 60)],
            vec![m],
            &b,
            7,
        );
        bt.skip_opening();
        for h in ["h1", "h2", "h3", "h4"] {
            let i = bt.idx(h).unwrap();
            bt.fighters[i].basic_attack_type = DamageType::Slash;
        }
        let mi = bt.idx("m1").unwrap();
        bt.fighters[mi].gauge = 0.0;
        // Four heroes hammering its weakness, over a span several guard windows long.
        for round in 0..4 {
            for (n, h) in ["h1", "h2", "h3", "h4"].iter().enumerate() {
                let i = bt.idx(h).unwrap();
                bt.fighters[i].gauge = 1.0;
                bt.fighters[i].awaiting = true;
                bt.submit(
                    h,
                    format!("00000000-0000-7000-8000-{:012}", round * 4 + n + 1),
                    BattleActionKind::Attack,
                    Some(vec!["m1".to_string()]),
                    None,
                    None,
                )
                .expect("the swing lands");
            }
            for _ in 0..10 {
                bt.tick();
            }
        }
        assert!(
            bt.fighters[bt.idx("m1").unwrap()].gauge > 0.0,
            "a party branded into one weakness froze a creature out of the fight entirely"
        );
    }

    /// **A SPELL CAN CRIT.** Crits lived only inside `resolve_attack`, so the whole ability
    /// half of the game could not land one — which made the crit stat worth nothing to a
    /// caster and the turn-order recoil a martial-only mechanic.
    #[test]
    fn an_ability_can_crit_not_just_a_weapon() {
        let b = Balance::load_default().unwrap();
        let mut saw_crit = false;
        for seed in 0..60u64 {
            let mut bt = Battle::new(
                "b".into(),
                EncounterClass::Standard,
                vec![player("h1", 60)],
                vec![monster("m1", 5_000_000, 1)],
                &b,
                seed,
            );
            bt.skip_opening();
            let (h, mi) = (bt.idx("h1").unwrap(), bt.idx("m1").unwrap());
            // A generous Dex, so the roll is about whether the PATH can crit at all rather
            // than about the rate.
            bt.fighters[h].dex = 500;
            bt.active_actor = Some(h);
            let fx = bt.apply_ability_damage(mi, 100, DamageType::Fire);
            if fx.iter().any(|e| e.status.as_deref() == Some("crit")) {
                saw_crit = true;
                break;
            }
        }
        assert!(saw_crit, "no ability crit in sixty rolls at a capped crit chance");
    }

    /// **A TURN THAT HAS ALREADY ARRIVED CANNOT BE FLINCHED AWAY.** At a full gauge the
    /// fighter owns its turn — a hero is `awaiting` and its menu is already on screen — so a
    /// flinch there would CANCEL a turn rather than delay one, which is what a gauge knock is
    /// for and what a knock is priced like.
    #[test]
    fn nothing_jostles_a_turn_that_has_already_come_up() {
        let b = Balance::load_default().unwrap();
        let mut m = monster("m1", 5_000, 1);
        m.damage_modifiers.insert(DamageType::Slash, 2.0);
        let mut bt = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("h1", 60)],
            vec![m],
            &b,
            7,
        );
        bt.skip_opening();
        let (h, mi) = (bt.idx("h1").unwrap(), bt.idx("m1").unwrap());
        bt.fighters[h].basic_attack_type = DamageType::Slash;
        bt.fighters[mi].gauge = 1.0;
        bt.fighters[h].gauge = 1.0;
        bt.fighters[h].awaiting = true;
        bt.submit(
            "h1",
            "00000000-0000-7000-8000-000000000001".to_string(),
            BattleActionKind::Attack,
            Some(vec!["m1".to_string()]),
            None,
            None,
        )
        .expect("the swing lands");
        assert_eq!(
            bt.fighters[bt.idx("m1").unwrap()].gauge,
            1.0,
            "a flinch cancelled a turn that had already arrived"
        );
    }

    /// **FIVE GOOD BLOWS IN A ROW AND YOU BLAZE AHEAD**, and a blow that finds nothing
    /// breaks the run — otherwise the catch-up is just a slow metronome rather than a reward
    /// for having worked out what the thing in front of you is made of.
    #[test]
    fn five_good_blows_in_a_row_blaze_ahead_and_a_plain_one_resets() {
        let b = Balance::load_default().unwrap();
        let run = |weak: bool| {
            let mut m = monster("m1", 5_000_000, 1);
            m.damage_modifiers
                .insert(DamageType::Slash, if weak { 2.0 } else { 1.0 });
            let mut bt = Battle::new(
                "b".into(),
                EncounterClass::Standard,
                vec![player("h1", 60)],
                vec![m],
                &b,
                7,
            );
            bt.skip_opening();
            let h = bt.idx("h1").unwrap();
            bt.fighters[h].basic_attack_type = DamageType::Slash;
            let mut surges = 0;
            for n in 0..b.battle.surge_streak {
                let i = bt.idx("h1").unwrap();
                bt.fighters[i].gauge = 1.0;
                bt.fighters[i].awaiting = true;
                let res = bt
                    .submit(
                        "h1",
                        format!("00000000-0000-7000-8000-{:012}", n + 1),
                        BattleActionKind::Attack,
                        Some(vec!["m1".to_string()]),
                        None,
                        None,
                    )
                    .expect("the swing lands");
                let surged = res.iter().any(|ev| match ev {
                    Event::Resolved(r) => {
                        r.effects.iter().any(|e| e.status.as_deref() == Some("surge"))
                    }
                    _ => false,
                });
                if surged {
                    surges += 1;
                    // The catch-up is a RATE, so what it leaves behind is a flag and a spent
                    // turn — not a full gauge. Asserting `gauge == 1.0` here would be
                    // asserting the teleport this reward deliberately is not; that the
                    // sprint actually arrives sooner is
                    // `a_catch_up_sprints_to_its_next_turn_rather_than_teleporting_to_it`.
                    assert!(
                        bt.fighters[bt.idx("h1").unwrap()].surged,
                        "a catch-up must leave the striker sprinting"
                    );
                }
            }
            surges
        };
        assert_eq!(run(true), 1, "five weak hits in a row did not earn a catch-up");
        assert_eq!(run(false), 0, "an ordinary run of blows earned a catch-up");
    }

    /// **THE CATCH-UP SPRINTS; IT DOES NOT TELEPORT.** Handing the striker a full gauge moves
    /// its icon from wherever it stands to the GO end inside one frame, which reads as the
    /// turn bar having broken rather than as a reward — reported from play as characters
    /// getting stuck at the end of the track. It has to arrive SOONER than it otherwise
    /// would and it has to be watchable, so this asserts both halves: the sprint wins the
    /// race, and it still takes real ticks to run.
    #[test]
    fn a_catch_up_sprints_to_its_next_turn_rather_than_teleporting_to_it() {
        let b = Balance::load_default().unwrap();
        let ticks_to_turn = |surged: bool| -> u64 {
            let mut bt = Battle::new(
                "b".into(),
                EncounterClass::Standard,
                vec![player("h1", 60)],
                vec![monster("m1", 5_000_000, 1)],
                &b,
                7,
            );
            bt.skip_opening();
            let h = bt.idx("h1").unwrap();
            bt.fighters[h].gauge = 0.0;
            bt.fighters[h].surged = surged;
            for n in 1..=10_000u64 {
                bt.tick();
                if bt.fighters[bt.idx("h1").unwrap()].gauge >= 1.0 {
                    return n;
                }
            }
            panic!("the fighter never reached its turn");
        };
        let plain = ticks_to_turn(false);
        let sprint = ticks_to_turn(true);
        assert!(
            sprint < plain,
            "a catch-up has to arrive sooner than an ordinary charge: {sprint} vs {plain}"
        );
        // …and it is still a run rather than a jump. A single tick would be the teleport
        // wearing a rate's clothes, and there would be nothing on the bar to watch.
        assert!(
            sprint > 1,
            "a catch-up arrived in one tick, which is the teleport it is meant to replace"
        );
    }

    /// **A GUARD CAN ANSWER, AND ONLY ONCE.** A turn spent defending returns at most one
    /// blow, so a counter cannot scale with how many things are hitting you — the same
    /// argument that keeps all-enemy damage off weapons.
    #[test]
    fn a_braced_fighter_answers_one_blow_and_no_more() {
        let b = Balance::load_default().unwrap();
        let mut bt = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("h1", 60)],
            vec![monster("m1", 5_000, 1), monster("m2", 5_000, 1), monster("m3", 5_000, 1)],
            &b,
            7,
        );
        bt.skip_opening();
        let h = bt.idx("h1").unwrap();
        // A wall of Wll, so the roll is at its cap and the test is about the CAP not the dice.
        bt.fighters[h].wll = 10_000;
        bt.fighters[h].gauge = 1.0;
        bt.fighters[h].awaiting = true;
        bt.submit(
            "h1",
            "00000000-0000-7000-8000-000000000001".to_string(),
            BattleActionKind::Defend,
            None,
            None,
            None,
        )
        .expect("the guard goes up");
        assert!(bt.fighters[bt.idx("h1").unwrap()].counter_ready, "a guard is armed");
        let mut counters = 0;
        for m in ["m1", "m2", "m3"] {
            let mi = bt.idx(m).unwrap();
            bt.fighters[mi].gauge = 1.0;
            for ev in bt.tick() {
                if let Event::Resolved(r) = ev {
                    counters += r
                        .effects
                        .iter()
                        .filter(|e| e.status.as_deref() == Some("counter"))
                        .count();
                }
            }
        }
        assert!(counters <= 1, "a single guard answered {counters} blows");
        assert!(
            !bt.fighters[bt.idx("h1").unwrap()].counter_ready || counters == 0,
            "the answer was spent but the guard is still armed"
        );
    }

    /// A counter is bought with Wll, not Dex — the classes that actually press Defend are
    /// the dense ones, and the Shifter (all Dex, no Wll) never guards at all.
    #[test]
    fn the_wall_counters_more_often_than_the_runner() {
        let b = Balance::load_default().unwrap();
        let rate = |wll: i32| {
            let mut hits = 0;
            for seed in 0..200u64 {
                let mut bt = Battle::new(
                    "b".into(),
                    EncounterClass::Standard,
                    vec![player("h1", 60)],
                    vec![monster("m1", 5_000, 1)],
                    &b,
                    seed,
                );
                bt.skip_opening();
                let h = bt.idx("h1").unwrap();
                bt.fighters[h].wll = wll;
                bt.fighters[h].gauge = 1.0;
                bt.fighters[h].awaiting = true;
                bt.submit(
                    "h1",
                    "00000000-0000-7000-8000-000000000001".to_string(),
                    BattleActionKind::Defend,
                    None,
                    None,
                    None,
                )
                .expect("the guard goes up");
                let mi = bt.idx("m1").unwrap();
                bt.fighters[mi].gauge = 1.0;
                for ev in bt.tick() {
                    if let Event::Resolved(r) = ev {
                        if r.effects.iter().any(|e| e.status.as_deref() == Some("counter")) {
                            hits += 1;
                        }
                    }
                }
            }
            hits
        };
        let wall = rate(200);
        let runner = rate(4);
        assert!(
            wall > runner,
            "Wll bought nothing: a wall countered {wall} times to a runner's {runner}"
        );
    }

    /// ⚠️ **AND A DoT TICK IS NOT A GOOD HIT.** Upkeep builds its own resolution, so poison
    /// cannot flinch, cannot feed a streak and cannot be countered — a condition ticking is
    /// not somebody landing a blow, and letting it count would make a burn the cheapest
    /// tempo weapon in the game.
    #[test]
    fn a_poison_tick_neither_flinches_nor_builds_a_streak() {
        let b = Balance::load_default().unwrap();
        let mut bt = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("h1", 60)],
            vec![monster("m1", 5_000, 1)],
            &b,
            7,
        );
        bt.skip_opening();
        let h = bt.idx("h1").unwrap();
        bt.fighters[h].timed_statuses.push(("poison".to_string(), 10_000));
        bt.fighters[h].gauge = 0.5;
        let before = bt.fighters[h].gauge;
        for _ in 0..40 {
            bt.tick();
        }
        let i = bt.idx("h1").unwrap();
        assert_eq!(bt.fighters[i].streak, 0, "a DoT tick fed a catch-up streak");
        assert!(
            bt.fighters[i].gauge >= before,
            "a DoT tick flinched its own victim"
        );
    }

    /// ⚠️ **AND A SIDE IS NOT FLAT.** Reported from play as *"it appears everyone starts at
    /// the same point"* — and it was literally true for the two openings that pick a side:
    /// every favoured fighter opened on exactly 1.0 and every other on exactly 0.0, so four
    /// heroes shared one instant and the turn-order bar drew them stacked on one pixel.
    #[test]
    fn a_sided_opening_still_rolls_within_the_side() {
        let b = Balance::load_default().unwrap();
        for op in [Opening::Surprise, Opening::Ambush] {
            let mut battle = Battle::new(
                "b".into(),
                EncounterClass::Standard,
                vec![player("h1", 60), player("h2", 60), player("h3", 60), player("h4", 60)],
                vec![monster("m1", 900, 1), monster("m2", 900, 1), monster("m3", 900, 1)],
                &b,
                7,
            );
            battle.open(op);
            for side in [CombatantKind::Player, CombatantKind::Monster] {
                let g: Vec<f64> = battle
                    .fighters
                    .iter()
                    .filter(|f| f.kind == side)
                    .map(|f| f.gauge)
                    .collect();
                let lo = g.iter().copied().fold(f64::MAX, f64::min);
                let hi = g.iter().copied().fold(0.0, f64::max);
                assert!(
                    hi - lo > 0.0,
                    "{op:?}: every fighter on one side opened on the same instant: {g:?}"
                );
            }
        }
    }


    /// Dodging is the SHIFTER's identity, so the Shifter's own blink has to stay the better
    /// evasion — the Explorer's party-wide Safe Passage covers more people for less each.
    /// Both draw on the same pool, so without this the two classes could silently swap
    /// places on a balance pass and the Shifter would lose the thing it is for.
    #[test]
    fn flicker_stays_the_better_evasion_than_safe_passage() {
        let b = Balance::load_default().unwrap();
        let flicker = b.battle.shifter_flicker_evasion;
        let passage = b.battle.explorer_safe_passage_evasion;
        assert!(
            flicker > passage,
            "Flicker ({flicker}) must beat Safe Passage ({passage}) per hero - dodging is the \
             Shifter's whole identity"
        );
        assert!(passage > 0.0, "Safe Passage still has to be worth a turn");
    }

    /// A World Known is a real haste: the gauge fills FASTER while it holds, rather than
    /// jumping once. And the slow list is explicit now, so a status like `marked` must not
    /// throttle whatever carries it — the gauge used to slow on any non-DoT token.
    #[test]
    fn haste_speeds_the_gauge_and_a_mark_does_not_slow_it() {
        let b = Balance::load_default().unwrap();
        let mk = |tokens: &[&str]| {
            let mut bt = Battle::new(
                "b".into(),
                EncounterClass::Standard,
                vec![player("h1", 60)],
                vec![monster("m1", 9_999, 1)],
                &b,
                7,
            );
            bt.skip_opening();
            let i = bt.idx("h1").unwrap();
            for t in tokens {
                bt.fighters[i].timed_statuses.push(((*t).to_string(), 10_000));
            }
            bt.fighters[i].gauge = 0.0;
            bt.tick();
            bt.fighters[bt.idx("h1").unwrap()].gauge
        };
        let plain = mk(&[]);
        let hasted = mk(&[HASTE_STATUS]);
        let marked = mk(&["marked"]);
        let webbed = mk(&["web"]);
        assert!(hasted > plain, "haste must fill faster: {plain} -> {hasted}");
        assert!(webbed < plain, "a web must still slow: {plain} -> {webbed}");
        assert_eq!(
            marked, plain,
            "a mark is not a slow - the gauge used to throttle on ANY non-DoT status"
        );
    }

    /// **A GUARD BUYS TEMPO.** Defend used to be the row nobody pressed: it spent a turn and
    /// halved one blow, which is a trade you make only when the alternative is dying. While
    /// BRACED the gauge fills faster, so guarding is also how you come back round sooner —
    /// and it is a RATE like every other gauge modifier here, so it can never lock anything.
    #[test]
    fn defending_fills_the_gauge_faster_until_your_next_turn() {
        let b = Balance::load_default().unwrap();
        let mk = |defend: bool| {
            let mut bt = Battle::new(
                "b".into(),
                EncounterClass::Standard,
                vec![player("h1", 60)],
                vec![monster("m1", 9_999, 1)],
                &b,
                7,
            );
            bt.skip_opening();
            let i = bt.idx("h1").unwrap();
            if defend {
                bt.fighters[i].gauge = 1.0;
                bt.fighters[i].awaiting = true;
                bt.submit(
                    "h1",
                    "00000000-0000-7000-8000-000000000001".to_string(),
                    BattleActionKind::Defend,
                    None,
                    None,
                    None,
                )
                .expect("defend lands");
            } else {
                bt.fighters[i].gauge = 0.0;
            }
            bt.tick();
            let i = bt.idx("h1").unwrap();
            (bt.fighters[i].gauge, bt.fighters[i].braced)
        };
        let (plain, plain_braced) = mk(false);
        let (guarded, guarded_braced) = mk(true);
        assert!(!plain_braced, "a hero that did not guard is not braced");
        assert!(guarded_braced, "a hero that guarded is braced");
        assert!(
            guarded > plain,
            "a braced gauge must fill faster: {plain} -> {guarded}"
        );
    }

    /// The brace lasts until this fighter's OWN next turn and no longer — otherwise one
    /// Defend early in a fight would hasten a hero for the rest of it. `reset_gauge` is the
    /// one place every resolved turn passes through, which is why it is cleared there rather
    /// than by each resolver remembering to.
    #[test]
    fn a_brace_ends_at_your_next_turn() {
        let b = Balance::load_default().unwrap();
        let mut bt = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("h1", 60)],
            vec![monster("m1", 9_999, 1)],
            &b,
            7,
        );
        bt.skip_opening();
        let act = |bt: &mut Battle, n: u32, kind: BattleActionKind, target: Option<Vec<Id>>| {
            let i = bt.idx("h1").unwrap();
            bt.fighters[i].gauge = 1.0;
            bt.fighters[i].awaiting = true;
            bt.submit(
                "h1",
                format!("00000000-0000-7000-8000-{n:012}"),
                kind,
                target,
                None,
                None,
            )
            .expect("the action lands");
        };
        act(&mut bt, 1, BattleActionKind::Defend, None);
        assert!(bt.fighters[bt.idx("h1").unwrap()].braced, "the guard armed it");
        act(&mut bt, 2, BattleActionKind::Attack, Some(vec!["m1".to_string()]));
        assert!(
            !bt.fighters[bt.idx("h1").unwrap()].braced,
            "the brace is spent by the turn it bought"
        );
    }

    /// **GETTING TO GO MUST NOT STOP ANYBODY ELSE GOING.** A hero awaiting input stops
    /// filling its OWN gauge (its turn is already here) and everything else on the field —
    /// its party, and the creatures — keeps charging and keeps acting. This is what the
    /// turn-order bar draws, and it is the property that makes a 15-second decision window
    /// a cost rather than a pause button.
    #[test]
    fn one_hero_thinking_does_not_stop_the_fight() {
        let b = Balance::load_default().unwrap();
        let mut bt = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("slow", 1), player("quick", 90)],
            vec![monster("m1", 9_999, 90)],
            &b,
            7,
        );
        bt.skip_opening();
        // `slow` owns its turn and is not spending it.
        let i = bt.idx("slow").unwrap();
        bt.fighters[i].gauge = 1.0;
        bt.fighters[i].awaiting = true;
        let quick_before = bt.fighters[bt.idx("quick").unwrap()].gauge;
        let foe_before = bt.fighters[bt.idx("m1").unwrap()].gauge;
        for _ in 0..5 {
            bt.tick();
        }
        let quick_after = bt.fighters[bt.idx("quick").unwrap()].gauge;
        let foe_after = bt.fighters[bt.idx("m1").unwrap()].gauge;
        assert!(
            quick_after > quick_before,
            "an ally kept charging while a teammate deliberated: {quick_before} -> {quick_after}"
        );
        assert!(
            foe_after > foe_before,
            "the creature kept charging too: {foe_before} -> {foe_after}"
        );
        assert!(
            bt.fighters[bt.idx("slow").unwrap()].awaiting,
            "the deliberating hero still owns its turn"
        );
    }

    /// `Now` is once per fight, refused on the second ask by the server rather than only
    /// greyed out by the client.
    #[test]
    fn a_resolution_names_the_ability_only_when_one_landed() {
        let b = balance();
        let named = |battle: &mut Battle, who: &str, n: u32, kind: BattleActionKind, skill: Option<&str>| {
            let i = battle.idx(who).unwrap();
            (battle.fighters[i].gauge, battle.fighters[i].awaiting) = (1.0, true);
            let events = battle
                .submit(who, format!("op{n}"), kind, Some(vec!["m1".into()]), skill.map(str::to_string), None)
                .expect("it resolves");
            events.into_iter().find_map(|e| match e {
                Event::Resolved(r) if r.actor_id == who => Some(r.ability),
                _ => None,
            })
        };
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![classed(player("scout", 10), "explorer"), psyker("p", 400, 50, 5)],
            vec![monster("m1", 100_000, 1)],
            &b,
            7,
        );
        battle.skip_opening();
        let skill = BattleActionKind::Skill;
        assert_eq!(named(&mut battle, "scout", 1, BattleActionKind::Attack, None), Some(None));
        assert_eq!(named(&mut battle, "scout", 2, skill, Some("trailblaze")), Some(Some("trailblaze".into())));
        assert_eq!(named(&mut battle, "p", 3, skill, Some("cast:gravity_well")), Some(Some("gravity_well".into())));
        assert_eq!(named(&mut battle, "p", 4, skill, Some("hold")), Some(None), "a held Focus is not cast again");
    }

    #[test]
    fn now_can_be_called_once_a_battle_and_then_refused() {
        let b = Balance::load_default().unwrap();
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![classed(player("scout", 10), "explorer"), player("mate", 1)],
            vec![monster("m1", 9_999, 1)],
            &b,
            7,
        );
        let i = battle.idx("scout").unwrap();
        battle.fighters[i].level = meld_proto::skills::unlock_level("now");
        let mate = battle.idx("mate").unwrap();
        battle.fighters[mate].gauge = 0.0;

        let call = |bt: &mut Battle, n: u32| {
            let i = bt.idx("scout").unwrap();
            bt.fighters[i].gauge = 1.0;
            bt.fighters[i].awaiting = true;
            bt.submit(
                "scout",
                format!("00000000-0000-7000-8000-{n:012}"),
                BattleActionKind::Skill,
                None,
                Some("now".into()),
                None,
            )
        };
        call(&mut battle, 1).expect("the first call lands");
        let mate = battle.idx("mate").unwrap();
        assert_eq!(battle.fighters[mate].gauge, 1.0, "every ally should act immediately");
        let again = call(&mut battle, 2);
        assert!(again.is_err(), "the second call in one battle must be refused");
    }


    /// Safe Passage is the Guides' promise — the party gets through untouched — so it makes
    /// everyone hard to HIT rather than slowly healed. It was party Regen at +6, double the
    /// band of the two classes whose entire identity is regen (Resonant, Keeper).
    #[test]
    fn safe_passage_makes_the_whole_party_hard_to_hit() {
        let b = Balance::load_default().unwrap();
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![classed(player("scout", 10), "explorer"), player("mate", 10)],
            vec![monster("m1", 5_000, 1)],
            &b,
            7,
        );
        for f in &battle.fighters {
            if f.kind == CombatantKind::Player {
                assert_eq!(f.evasion, 0.0, "nobody is evasive to start with");
            }
        }
        let i = battle.idx("scout").unwrap();
        // Safe Passage is a Discoverer's tool, so the caster has to have earned it.
        battle.fighters[i].level = meld_proto::skills::unlock_level("safe_passage");
        battle.fighters[i].gauge = 1.0;
        battle.fighters[i].awaiting = true;
        battle
            .submit(
                "scout",
                "00000000-0000-7000-8000-000000000001".into(),
                BattleActionKind::Skill,
                None,
                Some("safe_passage".into()),
                None,
            )
            .expect("Safe Passage is a self-cast party buff and needs no target");
        for f in &battle.fighters {
            if f.kind == CombatantKind::Player {
                assert!(f.evasion > 0.0, "every ally should be harder to hit, not just the caster");
            }
            if f.kind != CombatantKind::Player {
                assert_eq!(f.evasion, 0.0, "the creature does not benefit");
            }
        }
    }

    /// Distract dazzles: the creature swings wide at whoever it attacks, and the party can
    /// get out. Both halves are asserted, because a blind that only reads on the sheet is
    /// the same class of bug as a status the client never draws.
    #[test]
    fn a_distracted_creature_swings_wide_and_lets_the_party_leave() {
        let b = Balance::load_default().unwrap();
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("scout", 10)],
            vec![monster("m1", 5_000, 1)],
            &b,
            7,
        );
        let foe = battle.idx("m1").unwrap();
        let hero = battle.idx("scout").unwrap();

        // Undistracted, the creature's swing is judged against the hero's own dodge only.
        battle.active_actor = Some(foe);
        let plain = battle.fighters[hero].dodge + battle.fighters[hero].evasion;

        battle.apply_timed(foe, Battle::DISTRACT_STATUS, 60);
        assert!(battle.is_distracted(foe));

        // The dazzle adds to the defender's chance, which is where accuracy lives here.
        let distracted_chance = plain + b.battle.explorer_misdirection_miss;
        assert!(
            distracted_chance > plain,
            "a distracted attacker must be easier to avoid: {plain} -> {distracted_chance}"
        );

        // And leaving is easier while it is dazzled than while it is not.
        let with = battle.flee_chance(0) + b.battle.explorer_misdirection_flee_bonus;
        assert!(with > battle.flee_chance(0), "a distracted foe should let the party go");
    }


    /// Trailblaze's whole point is that it helps the PARTY, not that it hits hard: the
    /// Explorer's L1 was a ~5% damage nudge over a basic Attack (and worse than one past
    /// level 20, since Attack can crit and skills cannot), so there was no reason to press
    /// it. A blazed target takes more from everyone for a window.
    #[test]
    fn trailblaze_blazes_its_target_so_the_whole_party_hits_harder() {
        let b = Balance::load_default().unwrap();
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![classed(player("scout", 10), "explorer"), player("mate", 10)],
            vec![monster("m1", 100_000, 1)],
            &b,
            7,
        );
        let foe = battle.idx("m1").unwrap();
        let act = |n: u32| format!("00000000-0000-7000-8000-{n:012}");
        let ready = |bt: &mut Battle, who: &str| {
            let i = bt.idx(who).unwrap();
            bt.fighters[i].gauge = 1.0;
            bt.fighters[i].awaiting = true;
        };

        // An ally's plain attack on an UNBLAZED target, for the baseline.
        ready(&mut battle, "mate");
        let before = battle.fighters[foe].hp;
        battle
            .submit("mate", act(1), BattleActionKind::Attack, Some(vec!["m1".into()]), None, None)
            .unwrap();
        let plain = before - battle.fighters[foe].hp;

        // Blaze it.
        assert!(!battle.is_marked(foe), "nothing is blazed to start with");
        ready(&mut battle, "scout");
        let fx = battle
            .submit(
                "scout",
                act(2),
                BattleActionKind::Skill,
                Some(vec!["m1".into()]),
                Some("trailblaze".into()),
                None,
            )
            .unwrap();
        assert!(battle.is_marked(foe), "Trailblaze must blaze what it hits");
        assert!(
            format!("{fx:?}").contains(Battle::MARK_STATUS),
            "the mark has to reach the client, or it does not exist to the player"
        );

        // The SAME ally's SAME attack now lands harder, though nothing about it changed.
        ready(&mut battle, "mate");
        let before = battle.fighters[foe].hp;
        battle
            .submit("mate", act(3), BattleActionKind::Attack, Some(vec!["m1".into()]), None, None)
            .unwrap();
        let blazed = before - battle.fighters[foe].hp;
        assert!(
            blazed > plain,
            "a blazed target should take more from an ALLY: {plain} -> {blazed}"
        );
    }

    /// Re-blazing extends the window instead of stacking the multiplier, so a second
    /// Explorer buys uptime rather than doubling the party's damage.
    #[test]
    fn blazing_twice_extends_the_window_and_does_not_stack() {
        let b = Balance::load_default().unwrap();
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("scout", 10)],
            vec![monster("m1", 100_000, 1)],
            &b,
            7,
        );
        let foe = battle.idx("m1").unwrap();
        battle.apply_mark(foe);
        let first = battle.fighters[foe].timed_statuses.clone();
        battle.tick_count += 10;
        battle.apply_mark(foe);
        let second = battle.fighters[foe].timed_statuses.clone();
        assert_eq!(second.len(), 1, "one mark, not two: {second:?}");
        assert!(second[0].1 > first[0].1, "the second blaze should push the window out");
    }


    /// End to end through the engine, because what was broken was the PAIRING of a
    /// resource to a kit and each half looked fine alone: bank Adrenaline with basic
    /// attacks the way a Hunter does, then spend it on the ability it is for. With the cap
    /// at 0 (as shipped) no attack banks anything and Power Strike is refused "not enough
    /// adrenaline" forever — every Hunter skill, for the life of the class.
    #[test]
    fn a_hunter_banks_adrenaline_by_attacking_and_then_spends_it() {
        let b = Balance::load_default().unwrap();
        let mut hero = classed(player("h1", 10), "hunter");
        // What `party_fighters` grants a Hunter.
        hero.adrenaline_max = b.battle.hunter_adrenaline_max;
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![hero],
            vec![monster("m1", 4000, 1)],
            &b,
            7,
        );
        assert!(battle.fighters[0].adrenaline_max > 0, "a Hunter needs a pool to bank into");

        let act = |n: u32| format!("00000000-0000-7000-8000-{n:012}");
        let ready = |bt: &mut Battle| {
            bt.fighters[0].gauge = 1.0;
            bt.fighters[0].awaiting = true;
        };

        // Refused while the pool is short of the cost.
        ready(&mut battle);
        assert!(
            battle
                .submit(
                    "h1",
                    act(1),
                    BattleActionKind::Skill,
                    Some(vec!["m1".into()]),
                    Some("power_strike".into()),
                    None,
                )
                .is_err(),
            "an unaffordable skill is refused, not quietly free"
        );

        // Basic attacks bank it; then the same skill lands and draws the pool down.
        let cost = b.battle.hunter_power_strike_cost;
        let mut n = 10;
        while battle.fighters[0].adrenaline < cost {
            ready(&mut battle);
            battle
                .submit("h1", act(n), BattleActionKind::Attack, Some(vec!["m1".into()]), None, None)
                .expect("a basic attack always works");
            n += 1;
        }
        let banked = battle.fighters[0].adrenaline;
        ready(&mut battle);
        battle
            .submit(
                "h1",
                act(n),
                BattleActionKind::Skill,
                Some(vec!["m1".into()]),
                Some("power_strike".into()),
                None,
            )
            .expect("Power Strike must land once its Adrenaline is banked");
        assert!(battle.fighters[0].adrenaline < banked, "the skill should spend the pool");
    }

    use super::*;

    pub(crate) fn balance() -> Balance {
        Balance::load_default().unwrap()
    }

    pub(crate) fn player(id: &str, speed: i32) -> Fighter {
        Fighter::new(
            id.to_string(),
            CombatantKind::Player,
            Some(format!("p-{id}")),
            None,
            1,
            40,
            12,
            3,
            speed,
        )
    }

    pub(crate) fn monster(id: &str, hp: i32, speed: i32) -> Fighter {
        let mut f = Fighter::new(
            id.to_string(),
            CombatantKind::Monster,
            None,
            Some("forest_bloom_stalker".into()),
            1,
            hp,
            14,
            4,
            speed,
        );
        f.faction = "beast".to_string();
        // Every creature the world builds carries a typed basic attack
        // (`creature_basic_attack_type`, which falls back to Pierce), and the type is what
        // decides whether the back rank protects its target. An untyped test monster dealt
        // `DamageType::None`, which reaches past the row — so the fixture disagreed with
        // every creature in the game.
        f.basic_attack_type = DamageType::Pierce;
        f
    }

    /// A creature of a specific faction.
    /// A creature of a named FACTION — and therefore of its own species.
    ///
    /// `monster` stamps every fixture with the same `forest_bloom_stalker`, so before
    /// `CR-13` a "beast" and a "fiend" built here were two of the same animal wearing
    /// different faction labels. That was invisible while hostility was decided by faction
    /// alone, and it is exactly the confusion the rule exists to end: like does not fight
    /// like, whatever a pack relabelled it. A rival has to be a different creature.
    fn creature(id: &str, hp: i32, speed: i32, faction: &str) -> Fighter {
        let mut m = monster(id, hp, speed);
        m.faction = faction.to_string();
        m.monster_kind = Some(format!("{faction}_fixture"));
        m
    }

    #[test]
    fn creatures_turn_on_a_wounded_rival() {
        let b = balance();
        // A fast fiend, a near-dead beast (rival faction), and a healthy idle
        // player. The fiend goes for the weakest hostile — the beast — not the
        // player, so the two creatures brawl.
        let mut beast = creature("beast", 5, 1, "beast");
        beast.max_hp = 60;
        let mut battle = Battle::new(
            "b1".into(),
            EncounterClass::Standard,
            vec![player("p", 1)], // idle player
            vec![beast, creature("fiend", 1000, 400, "fiend")],
            &b,
            7,
        );
            battle.skip_opening();
        // Let the fiend take a turn.
        let beast = battle.idx("beast").unwrap();
        for _ in 0..20 {
            battle.tick();
            if battle.fighters[beast].fade.is_some() {
                break;
            }
        }
        assert!(battle.fighters[beast].fade.is_some(), "the fiend struck the wounded beast");
        assert_eq!(player_hp(&battle, "p"), 40, "the player was left alone");
    }

    #[test]
    fn a_skittish_creature_flees_when_low() {
        let b = balance();
        // A lone `flees` creature at low HP bolts on its turn → victory (no enemy
        // left) without the player lifting a finger.
        let mut sh = creature("shade", 60, 400, "shade");
        sh.hp = 5; // below flee_hp_fraction * 60
        sh.flees = true;
        let mut battle = Battle::new(
            "b1".into(),
            EncounterClass::Standard,
            vec![player("p", 1)],
            vec![sh],
            &b,
            7,
        );
            battle.skip_opening();
        let mut fled = false;
        let mut outcome = None;
        for _ in 0..20 {
            for ev in battle.tick() {
                match ev {
                    Event::Resolved(r) if r.action == BattleActionKind::Flee && r.actor_id == "shade" => {
                        fled = true;
                    }
                    Event::Ended { outcome: o } => outcome = Some(o),
                    _ => {}
                }
            }
        }
        assert!(fled, "the skittish creature should flee");
        assert_eq!(outcome, Some(BattleOutcome::Victory));
    }

    #[test]
    fn a_fall_is_counted_every_time_a_hero_goes_down_not_once_per_corpse() {
        let b = balance();
        let mut battle = Battle::new(
            "b1".into(),
            EncounterClass::Standard,
            vec![player("a", 1)],
            vec![monster("m", 1000, 1)],
            &b,
            7,
        );
        assert_eq!(battle.combatant_falls("a"), 0, "nobody has fallen yet");
        let _ = battle.apply_damage(0, battle.fighters[0].hp);
        assert_eq!(battle.combatant_falls("a"), 0, "fading is not falling");
        let _ = battle.apply_damage(0, 9999);
        assert_eq!(battle.combatant_falls("a"), 1);
        // A revive stands them back up; the fall already happened and the gear
        // already paid for it.
        let _ = battle.raise_fallen(0, 0.5);
        assert_eq!(battle.combatant_falls("a"), 1, "standing back up does not un-fall");
        let _ = battle.apply_damage(0, 9999);
        let _ = battle.apply_damage(0, 9999);
        assert_eq!(
            battle.combatant_falls("a"),
            2,
            "a hero raised and killed again fell TWICE — which an end-of-fight `hp == 0` \
             read cannot see, and which is exactly what the durability tax charges for"
        );
    }

    /// DG-13: a floor clock running out puts the party down mid-fight. Each hero standing
    /// counts one fall, a hero already down counts none, and a lone party loses the fight.
    #[test]
    fn falling_where_you_stand_counts_once_and_ends_a_lone_partys_fight() {
        let b = balance();
        let mut battle = Battle::new(
            "b1".into(),
            EncounterClass::Standard,
            vec![player("a", 1), player("b", 1)],
            vec![monster("m", 1000, 1)],
            &b,
            7,
        );
        let _ = battle.apply_damage(1, 9999);
        battle.fell_where_they_stand(&["a".to_string(), "b".to_string()]);
        battle.fell_where_they_stand(&["a".to_string(), "b".to_string()]);
        assert_eq!((battle.combatant_falls("a"), battle.combatant_falls("b")), (1, 1));
        assert_eq!(battle.combatant_hp("a"), Some(0));
        let ended = battle.tick().into_iter().any(|e| {
            matches!(e, Event::Ended { outcome: BattleOutcome::Defeat })
        });
        assert!(ended, "nobody is left standing, so the fight is lost");
    }

    /// FLAWLESS is "not a single point of party HP lost", and the END STATE cannot answer
    /// that question — which is the bug this counter exists to close. A party that was hurt
    /// and healed back to the number it walked in on collected the bonus, so a potion, a
    /// mender's row, a Regen boon or the Resonant's innate `mender_regen` all quietly paid
    /// for the damage they undid. Same lesson as `falls` directly above: count it where it
    /// happens, never infer it from where the fight stopped.
    #[test]
    fn healing_back_up_does_not_un_take_a_hit() {
        let b = balance();
        let mut battle = Battle::new(
            "b1".into(),
            EncounterClass::Standard,
            vec![player("a", 1)],
            vec![monster("m", 1000, 1)],
            &b,
            7,
        );
        let opened_hp = battle.combatant_hp("a").expect("the hero is in this fight");
        assert_eq!(battle.combatant_damage_taken("a"), 0, "nobody has been hurt yet");
        let _ = battle.apply_damage(0, 5);
        assert_eq!(battle.combatant_damage_taken("a"), 5, "five points came off");
        // Mended all the way back to the HP it started the fight on. The opening/closing
        // comparison now reads IDENTICAL numbers and calls the fight untouched.
        let _ = battle.apply_heal(0, 5);
        assert_eq!(
            battle.combatant_hp("a"),
            Some(opened_hp),
            "the end state is back where it began, which is the reading that was wrong"
        );
        assert_eq!(
            battle.combatant_damage_taken("a"),
            5,
            "healing cannot un-take a hit — a party that bled and was mended is NOT \
             flawless, and comparing opening HP against closing HP could not tell the two \
             apart"
        );
    }

    #[test]
    fn a_corpse_taking_splash_does_not_fall_again() {
        let b = balance();
        let mut battle = Battle::new(
            "b1".into(),
            EncounterClass::Standard,
            vec![player("a", 1)],
            vec![monster("m", 1000, 1)],
            &b,
            7,
        );
        let _ = battle.apply_damage(0, 9999);
        for _ in 0..5 {
            let _ = battle.apply_damage(0, 9999);
        }
        assert_eq!(
            battle.combatant_falls("a"),
            1,
            "an all-enemy ability sweeping a party with a body already on the floor \
             must not bill that hero's gear once per blow"
        );
    }

    #[test]
    fn fleeing_is_not_dying() {
        let b = balance();
        // The skittish creature above leaves the field with `alive` cleared and its HP
        // intact — the case that makes an end-state read wrong in the other direction.
        let mut sh = creature("shade", 60, 400, "shade");
        sh.hp = 5;
        sh.flees = true;
        let mut battle = Battle::new(
            "b1".into(),
            EncounterClass::Standard,
            vec![player("p", 1)],
            vec![sh],
            &b,
            7,
        );
        for _ in 0..20 {
            let _ = battle.tick();
        }
        assert_eq!(
            battle.combatant_falls("shade"),
            0,
            "it ran away; nothing put it down"
        );
    }

    #[test]
    fn player_gauge_fills_and_turn_becomes_ready() {
        let b = balance();
        let mut battle = Battle::new(
            "b1".into(),
            EncounterClass::Standard,
            vec![player("a", 110)],
            vec![monster("m", 1000, 1)], // slow monster so it doesn't act
            &b,
            7,
        );
            battle.skip_opening();
        // speed 110 / 5200 ≈ 0.0212 per tick → full at tick 48 (~4.7s FF5 cadence).
        let mut ready_tick = None;
        for t in 1..=60 {
            for ev in battle.tick() {
                if let Event::TurnReady { combatant_id } = ev {
                    assert_eq!(combatant_id, "a");
                    ready_tick.get_or_insert(t);
                }
            }
        }
        assert_eq!(ready_tick, Some(48), "speed-110 turn should ready at tick 48");
    }

    #[test]
    fn attack_damages_and_kills_monster() {
        let b = balance();
        let mut battle = Battle::new(
            "b1".into(),
            EncounterClass::Standard,
            vec![player("a", 400)], // fills in one tick
            vec![monster("m", 10, 1)],
            &b,
            7,
        );
        // Drive: tick to ready, then attack until dead.
        let mut outcome = None;
        for _ in 0..200 {
            let mut events = battle.tick();
            let ready = events.iter().any(|e| matches!(e, Event::TurnReady { .. }));
            if ready {
                let act = format!("act-{}", battle.tick_count());
                let target = Some(vec!["m".into()]);
                let attack = BattleActionKind::Attack;
                events.extend(battle.submit("a", act, attack, target, None, None).unwrap());
            }
            for e in events {
                if let Event::Ended { outcome: o } = e {
                    outcome = Some(o);
                }
            }
            if battle.is_over() {
                break;
            }
        }
        assert_eq!(outcome, Some(BattleOutcome::Victory));
    }

    /// Ticks until the given player combatant's turn is ready (cap guards runaway).
    fn tick_to_ready(battle: &mut Battle, cid: &str) {
        for _ in 0..500 {
            let ready = battle
                .tick()
                .into_iter()
                .any(|e| matches!(e, Event::TurnReady { combatant_id } if combatant_id == cid));
            if ready {
                return;
            }
        }
        panic!("turn never became ready for {cid}");
    }

    fn monster_def(id: &str, hp: i32, speed: i32, def: i32) -> Fighter {
        let mut m = monster(id, hp, speed);
        m.def = def;
        m
    }

    #[test]
    fn back_row_halves_incoming_damage() {
        let b = balance();
        // Run a lone hero (speed 1 → never acts) against a monster and report the
        // first hit it takes, front-row vs back-row.
        let first_hit = |back: bool| -> i32 {
            let mut hero = player("h", 1);
            hero.back_row = back;
            let mut battle = Battle::new(
                "b1".into(),
                EncounterClass::Standard,
                vec![hero],
                vec![monster("m", 1000, 200)],
                &b,
                7,
            );
            for _ in 0..200 {
                battle.tick();
                let hp = player_hp(&battle, "h");
                if hp < 40 {
                    return 40 - hp;
                }
            }
            panic!("monster never landed a hit");
        };
        let front = first_hit(false); // 14 atk − 3 def = 11
        let back = first_hit(true);
        assert_eq!(front, 11, "front-row hero takes the full 11");
        assert_eq!(back, 6, "back-row hero takes half (round(5.5) = 6)");
    }

    /// No hero can swing untyped. `DamageType::None` bypasses the modifier map entirely —
    /// every resistance and immunity ignored — and now the rank trade too, so an untyped
    /// swing is TRUE damage rather than a neutral default. Three classes dealt it for a
    /// whole release because the type came from a hand-written table of classes.
    ///
    /// It cannot happen now: the weapon decides, and a hand with no answer of its own falls
    /// to `UNARMED_ATTACK_TYPE`. This holds the two halves — the default is real, and every
    /// weapon family that IS a weapon names a type.
    #[test]
    fn nothing_a_hero_holds_swings_untyped() {
        assert_ne!(UNARMED_ATTACK_TYPE, DamageType::None, "the unarmed default is true damage");
        for f in [
            meld_proto::equipment::ItemFamily::Sword,
            meld_proto::equipment::ItemFamily::Dagger,
            meld_proto::equipment::ItemFamily::Spear,
            meld_proto::equipment::ItemFamily::Staff,
            meld_proto::equipment::ItemFamily::Gauntlet,
            meld_proto::equipment::ItemFamily::ParryBlade,
            meld_proto::equipment::ItemFamily::Bow,
            meld_proto::equipment::ItemFamily::Sling,
            meld_proto::equipment::ItemFamily::ThrownSpear,
        ] {
            let dt = f.damage_type();
            assert!(dt.is_some(), "{f:?} is a weapon with no damage type");
            assert_ne!(dt, Some(DamageType::None), "{f:?} swings untyped");
        }
    }

    /// The point of typing weapons rather than classes: armour weight becomes a loadout
    /// decision. Plate turns an edge and fears a hammer, so the two ranged families must
    /// not be the same blow with different art.
    #[test]
    fn the_bow_and_the_sling_answer_different_armour() {
        assert_eq!(meld_proto::equipment::ItemFamily::Bow.damage_type(), Some(DamageType::Pierce));
        assert_eq!(meld_proto::equipment::ItemFamily::Sling.damage_type(), Some(DamageType::Blunt));
        assert_ne!(
            meld_proto::equipment::ItemFamily::Bow.damage_type(),
            meld_proto::equipment::ItemFamily::Sling.damage_type(),
            "a bow and a sling are the same blow, so choosing between them is decoration"
        );
    }

    /// CR-9: a creature fights to its own profile, and the profiles are actually
    /// different from each other. One rule for every creature made every fight read the
    /// same — the pack always went for the lowest HP, hub to deep.
    #[test]
    fn a_creature_hits_who_its_profile_says() {
        let b = balance();
        // A wounded tank up front, a healthy healer in the back. Every profile has a
        // different opinion about which one matters.
        let build = |profile: TargetProfile| {
            let mut tank = player("tank", 1);
            tank.class_key = "phoenix_guard".into();
            tank.hp = 5;
            let mut healer = player("healer", 1);
            healer.class_key = "resonant".into();
            healer.back_row = true;
            let mut m = monster("m", 1000, 200);
            m.target_profile = profile;
            Battle::new(
                "b".into(),
                EncounterClass::Standard,
                vec![tank, healer],
                vec![m],
                &b,
                7,
            )
        };
        let struck = |profile: TargetProfile| -> String {
            let mut battle = build(profile);
            for _ in 0..400 {
                battle.tick();
                for f in &battle.fighters {
                    if f.kind == CombatantKind::Player && f.hp < f.max_hp.min(if f.combatant_id == "tank" { 5 } else { f.max_hp }) {
                        return f.combatant_id.clone();
                    }
                }
            }
            panic!("nobody was hit");
        };
        // Weakest finishes the wounded tank; Backline and Role both go past it for the
        // healer standing behind — for different reasons, which is the point.
        assert_eq!(struck(TargetProfile::Weakest), "tank", "Weakest ignored the wounded hero");
        assert_eq!(struck(TargetProfile::Backline), "healer", "Backline did not hunt the rank");
        assert_eq!(struck(TargetProfile::Role), "healer", "Role did not go for the healer");
    }

    /// A pack converging on your healer with no explanation reads as the game cheating, so
    /// the mark is SHOUTED when it is set — and the pack shares one mark rather than each
    /// creature deciding alone.
    #[test]
    fn a_ganging_pack_announces_its_mark_and_shares_it() {
        let b = balance();
        let mut healer = player("healer", 1);
        healer.class_key = "resonant".into();
        let mut tank = player("tank", 1);
        tank.class_key = "phoenix_guard".into();
        let mut a = monster("m1", 1000, 200);
        a.target_profile = TargetProfile::GangUp;
        let mut c = monster("m2", 1000, 200);
        c.target_profile = TargetProfile::GangUp;
        let mut battle =
            Battle::new("b".into(), EncounterClass::Standard, vec![healer, tank], vec![a, c], &b, 7);

        let mut shouts = Vec::new();
        for _ in 0..200 {
            for ev in battle.tick() {
                if let Event::Resolved(r) = ev {
                    if let Some(t) = r.callout_text.clone() {
                        shouts.push(t);
                    }
                }
            }
            if !shouts.is_empty() {
                break;
            }
        }
        assert!(!shouts.is_empty(), "the pack marked someone in silence");
        assert!(
            shouts[0].contains("marks") || shouts[0].contains("turns on"),
            "the shout does not say what happened: {:?}",
            shouts[0]
        );
        // Both creatures converge on the same mark — that is what "gang up" means.
        assert!(battle.gang_target.is_some(), "no shared mark was set");

        let wearing = |b: &Battle| -> Vec<String> {
            let marked = |c: &&WireCombatant| c.statuses.iter().any(|s| s == meld_proto::statuses::HUNTED);
            b.wire_combatants().0.iter().filter(marked).map(|c| c.combatant_id.clone()).collect()
        };
        battle.tick();
        assert_eq!(wearing(&battle), [battle.gang_target.clone().unwrap()], "the one it is on wears it");
        let i = battle.idx("m1").unwrap();
        battle.fighters[i].alive = false;
        battle.look_round();
        assert!(wearing(&battle).is_empty(), "one alone is no pack");
    }

    #[test]
    fn one_alone_marks_nobody_for_a_pack_it_has_not_got() {
        let mut healer = player("healer", 1);
        healer.class_key = "resonant".into();
        let mut boar = monster("m1", 1000, 200);
        boar.target_profile = TargetProfile::GangUp;
        let foes = vec![boar, monster("m2", 1000, 200)];
        let mut battle = Battle::new("b".into(), EncounterClass::Standard, vec![player("tank", 1), healer], foes, &balance(), 7);
        let i = battle.idx("m1").unwrap();
        for _ in 0..20 {
            let (pick, shout) = battle.choose_target(i);
            assert_eq!((battle.fighters[pick.unwrap()].combatant_id.as_str(), shout), ("healer", None));
        }
        battle.look_round();
        assert!(battle.fighters.iter().all(|f| !f.hunted));
    }

    /// The back rank stops a BLOW, not a spell. A creature whose basic attack is elemental
    /// reaches the back row at full force — which is what stops the formation being a flat
    /// 2x effective HP and makes a creature's damage type a reason to re-form.
    #[test]
    fn a_spell_reaches_the_back_row_at_full_force() {
        let b = balance();
        let first_hit = |ty: DamageType| -> i32 {
            let mut hero = player("h", 1);
            hero.back_row = true;
            let mut m = monster("m", 1000, 200);
            m.basic_attack_type = ty;
            let mut battle =
                Battle::new("b1".into(), EncounterClass::Standard, vec![hero], vec![m], &b, 7);
            for _ in 0..200 {
                battle.tick();
                let hp = player_hp(&battle, "h");
                if hp < 40 {
                    return 40 - hp;
                }
            }
            panic!("monster never landed a hit");
        };
        assert_eq!(first_hit(DamageType::Pierce), 6, "a physical blow is softened by the rank");
        assert_eq!(first_hit(DamageType::Fire), 11, "fire was stopped by standing further back");
    }

    /// The other half of the trade: standing back halves your own PHYSICAL output, so the
    /// whole party in the back rank is a real cost rather than free mitigation. A caster
    /// gives up nothing, because its damage is not physical.
    #[test]
    fn the_back_row_gives_up_half_its_own_physical_damage() {
        let b = balance();
        let hit = |back: bool| -> i32 {
            let mut hero = player("h", 200);
            // A real class, so the hero swings a real (physical) weapon type — an empty
            // `class_key` falls to `DamageType::None`, which no fielded hero ever has.
            hero.class_key = "hunter".to_string();
            hero.back_row = back;
            let mut battle = Battle::new(
                "b1".into(),
                EncounterClass::Standard,
                vec![hero],
                vec![monster("m", 100000, 1)],
                &b,
                7,
            );
            tick_to_ready(&mut battle, "h");
            let before = battle.fighters.iter().find(|f| f.combatant_id == "m").unwrap().hp;
            battle
                .submit("h", "a1".into(), BattleActionKind::Attack, Some(vec!["m".into()]), None, None)
                .expect("attack rejected");
            let after = battle.fighters.iter().find(|f| f.combatant_id == "m").unwrap().hp;
            before - after
        };
        let front = hit(false);
        let back = hit(true);
        assert!(front > 0 && back > 0);
        assert!(
            back < front,
            "a back-row hero swung for {back}, the same as the front row's {front} — the \
             formation is free mitigation again"
        );
    }

    /// A Psyker fighter: focus_max slots, given level, no innate attack use.
    fn psyker(id: &str, speed: i32, level: i32, focus_max: usize) -> Fighter {
        let mut f = player(id, speed);
        f.level = level;
        f.focus_max = focus_max;
        f
    }

    fn foci_of(battle: &Battle, cid: &str) -> Vec<String> {
        battle
            .gauge_state()
            .into_iter()
            .find(|(id, _, _, _)| id == cid)
            .map(|(_, _, _, st)| st)
            .unwrap_or_default()
    }

    #[test]
    fn psyker_casts_and_reinforces_a_focus_that_ignores_defence() {
        let b = balance();
        // Psyker atk 12. Gravity Well tick = round(12 * 0.55 * stacks), def ignored.
        // Against a def-20 wall a plain hit floors to min_damage; the Focus lands full.
        let mut battle = Battle::new(
            "b1".into(),
            EncounterClass::Standard,
            vec![psyker("p", 110, 1, 2)],
            vec![monster_def("m", 1000, 1, 20)],
            &b,
            7,
        );
        // Cast Gravity Well — fires immediately for round(12*0.55*1)=7.
        tick_to_ready(&mut battle, "p");
        let evs = battle
            .submit(
                "p",
                "c1".into(),
                BattleActionKind::Skill,
                None,
                Some("cast:gravity_well".into()),
                None,
            )
            .expect("cast resolves");
        let dmg: i32 = evs
            .iter()
            .filter_map(|e| match e {
                Event::Resolved(r) => Some(r.effects.iter().filter_map(|x| x.amount).sum::<i32>()),
                _ => None,
            })
            .sum();
        assert_eq!(dmg, 7, "gravity well fires on cast, ignoring def");
        assert!(foci_of(&battle, "p").iter().any(|s| s == "focus:gravity_well:1"));

        // Next turn: the Focus ticks again (7) AND we reinforce (adds a stack that
        // also fires for 7) → 14 this turn, and the slot now reads stacks 2.
        tick_to_ready(&mut battle, "p");
        let evs = battle
            .submit(
                "p",
                "r1".into(),
                BattleActionKind::Skill,
                None,
                Some("reinforce:gravity_well".into()),
                None,
            )
            .expect("reinforce resolves");
        let dmg: i32 = evs
            .iter()
            .filter_map(|e| match e {
                Event::Resolved(r) => Some(r.effects.iter().filter_map(|x| x.amount).sum::<i32>()),
                _ => None,
            })
            .sum();
        assert_eq!(dmg, 14, "existing tick (7) + reinforced stack tick (7)");
        assert!(foci_of(&battle, "p").iter().any(|s| s == "focus:gravity_well:2"));
    }


    /// A SINGLE ENEMY CANNOT BE DENIED EVERY TURN OF A LONG FIGHT.
    ///
    /// This is the bug the guard exists for, measured in a played run: a party's Ransack (116
    /// casts) and Holy Censure (34) held a 66,792 HP gatekeeper at 29% gauge for 464
    /// hero-turns. It never acted once — a boss fight that cost the party zero HP and ran
    /// forever. `hallowed_ground` was already gated once-a-fight with exactly that reasoning;
    /// nothing gated the repeatable rows that reach the same place.
    ///
    /// Asserted as "the gauge gets through" rather than on a tick count: the guard duration
    /// is `[TUNABLE]` and what must hold is that chaining cannot stop a creature acting.
    #[test]
    fn a_lone_enemy_cannot_be_gauge_locked_out_of_the_fight() {
        let b = Balance::load_default().unwrap();
        let mut bt = Battle::new(
            "b".into(),
            EncounterClass::Gatekeeper,
            vec![player("h", 40)],
            vec![monster("m", 100_000, 40)],
            &b,
            7,
        );
        let m = bt.idx("m").unwrap();

        // The first knock LANDS — denying a turn is the play these abilities are for.
        bt.fighters[m].gauge = 0.9;
        assert!(bt.deny_gauge(m, None), "the first knock must work");
        assert_eq!(bt.fighters[m].gauge, 0.0);

        // Chaining does not. However many times it is tried, while the guard holds.
        bt.fighters[m].gauge = 0.9;
        for attempt in 0..20 {
            assert!(!bt.deny_gauge(m, None), "knock {attempt} got through the guard");
        }
        assert_eq!(bt.fighters[m].gauge, 0.9, "a guarded gauge was still being taken");

        // And TAKING A TURN lifts it, so a later knock is a real play again rather than a
        // one-per-fight call — a permanent guard is the same bug pointed the other way.
        // Cleared by acting rather than by a clock, because a timed guard can lapse before a
        // slow creature's gauge has refilled, and then the lock simply resumes.
        // It takes `gauge_guard_turns` of its OWN turns to clear — the guard outliving the
        // recovery turn is the point, or every boss turn would be a rebuke.
        bt.reset_gauge(m);
        bt.fighters[m].gauge = 0.9;
        assert!(!bt.deny_gauge(m, None), "the guard lapsed on the recovery turn itself");
        for _ in 0..b.battle.gauge_guard_turns {
            bt.reset_gauge(m);
        }
        bt.fighters[m].gauge = 0.9;
        assert!(bt.deny_gauge(m, None), "the guard never cleared");
    }

    /// THE INVARIANT, stated as the thing that was broken: however hard a party leans on
    /// gauge denial, a creature keeps getting turns. Measured before the guard: 150 knocks
    /// over 464 hero-turns and a boss that never acted once.
    #[test]
    fn a_creature_keeps_getting_turns_however_hard_the_party_denies_it() {
        let b = Balance::load_default().unwrap();
        let mut bt = Battle::new(
            "b".into(),
            EncounterClass::Gatekeeper,
            vec![player("h", 40)],
            vec![monster("m", 100_000, 40)],
            &b,
            7,
        );
        let m = bt.idx("m").unwrap();
        // Knock it down at every opportunity, exactly as the measured party did, and count
        // the creature's own ACTIONS out of the tick's events — `tick` resolves a monster's
        // turn itself, so watching the gauge would miss the very thing being counted.
        let mut acted = 0;
        for _ in 0..4000 {
            bt.deny_gauge(m, None);
            for e in bt.tick() {
                if let Event::Resolved(r) = e {
                    if r.actor_id == "m" {
                        acted += 1;
                    }
                }
            }
        }
        assert!(
            acted > 0,
            "a creature under constant denial never acted once - the lock is back"
        );
    }

    /// A KNOCKED-DOWN FIGHTER IS WIDE OPEN — the reward for spending a turn on denial.
    /// Without it a knock buys only tempo, which is thin for an ability that could have been
    /// damage; with it, staggering something is a setup the whole party cashes in.
    #[test]
    fn a_staggered_fighter_takes_more_from_everything() {
        let b = Balance::load_default().unwrap();
        let mult = b.battle.staggered_damage_mult;
        assert!(mult > 1.0, "a stagger that grants no opening is not a reward");
        let hit = |staggered: bool| -> i32 {
            let mut bt = Battle::new(
                "b".into(),
                EncounterClass::Standard,
                vec![player("h", 40)],
                vec![monster("m", 100_000, 40)],
                &b,
                7,
            );
            let m = bt.idx("m").unwrap();
            if staggered {
                bt.fighters[m].gauge = 0.9;
                assert!(bt.deny_gauge(m, None));
            }
            let before = bt.fighters[m].hp;
            bt.apply_damage(m, 100);
            before - bt.fighters[m].hp
        };
        let (open, guarded) = (hit(true), hit(false));
        assert!(
            open > guarded,
            "a staggered fighter took no more than a standing one: {open} vs {guarded}"
        );
        // And it is the tunable doing it, not something incidental.
        assert_eq!(open, ((guarded as f64) * mult).round() as i32);
    }

    /// THE REBUKE: take a boss's turn and its NEXT turn is its signature.
    ///
    /// This is what makes gauge denial a decision rather than a free tactic — you buy a turn
    /// and pay for it with the worst attack in the boss's book. Not a reaction (this engine
    /// has none, deliberately): a flag consumed when the creature takes its own turn.
    #[test]
    fn a_boss_whose_turn_was_taken_answers_with_its_signature() {
        use meld_proto::abilities::MonsterAbility;
        let b = Balance::load_default().unwrap();
        let signature = MonsterAbility {
            form: None,
            tell: None,
            ability_kind: "ruinous_blow".into(),
            callout_text: "IT RAISES ITS ARMS".into(),
            // Deliberately the LEAST likely thing to be rolled, and on cooldown, so the only
            // way it can fire is the rebuke forcing it.
            weight: 1,
            cooldown_ticks: 10_000,
            telegraph_ticks: 5,
            when: None,
            min_level: 1,
            effects: Vec::new(),
        };
        let mut m = monster("m", 100_000, 40);
        m.abilities = vec![signature];
        m.ability_ready_at.insert(0, u64::MAX);
        let mut bt = Battle::new(
            "b".into(),
            EncounterClass::Gatekeeper,
            vec![player("h", 40)],
            vec![m],
            &b,
            7,
        );
        let mi = bt.idx("m").unwrap();

        // Its turn is taken.
        bt.fighters[mi].gauge = 0.9;
        assert!(bt.deny_gauge(mi, None), "the knock did not land");
        assert!(bt.fighters[mi].rebuke_pending, "a boss took the knock and shrugged");

        // Its next turn is the signature, cooldown notwithstanding — the cooldown paces a
        // boss's own rhythm; this is the fight answering an interruption.
        let mut events = Vec::new();
        bt.take_monster_turn(mi, &mut events);
        assert!(
            events.iter().any(|e| matches!(e, Event::TelegraphStarted { callout_text, .. }
                if callout_text == "IT RAISES ITS ARMS")),
            "the rebuke did not shout its signature: {events:?}"
        );
        // Consumed, so ONE knock buys ONE rebuke rather than arming it forever.
        assert!(!bt.fighters[mi].rebuke_pending, "the rebuke re-arms itself for free");
    }

    /// Ordinary fauna has no signature, so nothing is armed and nothing changes — the rule is
    /// universal but the effect only exists where a telegraph does, which is what keeps this a
    /// boss mechanic without anything having to declare itself a boss.
    #[test]
    fn a_creature_with_no_signature_is_not_rebuked() {
        let b = Balance::load_default().unwrap();
        let mut bt = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("h", 40)],
            vec![monster("m", 500, 40)],
            &b,
            7,
        );
        let mi = bt.idx("m").unwrap();
        bt.fighters[mi].gauge = 0.9;
        assert!(bt.deny_gauge(mi, None), "the knock did not land");
        assert!(
            !bt.fighters[mi].rebuke_pending,
            "a creature with no telegraph armed a rebuke it cannot deliver"
        );
    }

    /// A gauge reaching zero the NORMAL way — spending a turn, or a fight starting — is not
    /// a knock and must not raise the guard. Otherwise the opening exchange of every fight
    /// would hand out immunity for free, and the first knock of a fight would bounce.
    #[test]
    fn a_gauge_emptied_naturally_never_raises_the_guard() {
        let b = Balance::load_default().unwrap();
        let mut bt = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("h", 40)],
            vec![monster("m", 500, 40)],
            &b,
            7,
        );
        let m = bt.idx("m").unwrap();
        // A fight STARTS with gauges at zero. Nobody is guarded, so the opening knock lands.
        assert_eq!(bt.fighters[m].gauge_guard_turns, 0, "a fight began with someone guarded");
        assert!(!bt.fighters[m].staggered, "a fight began with someone already staggered");
        bt.fighters[m].gauge = 0.9;
        assert!(bt.deny_gauge(m, None), "the first knock of the fight bounced");

        // And SPENDING a turn clears rather than sets it: acting is what lifts the guard.
        bt.reset_gauge(m);
        assert!(!bt.fighters[m].staggered, "spending a turn left it staggered");
        // The guard is still up though — it outlives the recovery turn on purpose. So the
        // knock that follows bounces, and only a knock after the guard's turns are spent
        // lands. (The stagger and the guard are two windows, and this is the difference.)
        assert!(!bt.deny_gauge(m, None), "the guard lapsed the moment it stood up");
        for _ in 0..b.battle.gauge_guard_turns {
            bt.reset_gauge(m);
        }
        assert!(
            !bt.fighters[m].statuses.iter().any(|s| s == GAUGE_GUARD_STATUS),
            "the guard token outlived the turns that cleared it"
        );
        bt.fighters[m].gauge = 0.9;
        assert!(bt.deny_gauge(m, None), "a knock after the guard cleared bounced");
    }

    /// A drain that takes nothing must not buy a free immunity window — otherwise touching an
    /// empty gauge is the cheapest way to protect the thing you are fighting.
    #[test]
    fn denying_an_empty_gauge_guards_nothing() {
        let b = Balance::load_default().unwrap();
        let mut bt = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("h", 10)],
            vec![monster("m", 500, 10)],
            &b,
            7,
        );
        let m = bt.idx("m").unwrap();
        bt.fighters[m].gauge = 0.0;
        assert!(!bt.deny_gauge(m, None), "zeroing an empty gauge reported a landing");
        assert_eq!(bt.fighters[m].gauge_guard_turns, 0, "an empty gauge bought a guard");
        // So a real knock a moment later still works.
        bt.fighters[m].gauge = 0.8;
        assert!(bt.deny_gauge(m, Some(0.3)));
    }

    #[test]
    fn the_deep_manifestations_each_do_their_own_thing() {
        let b = balance();
        // A Director-rank Psyker with slots to spare.
        let mk = || {
            Battle::new(
                "b".into(),
                EncounterClass::Standard,
                vec![psyker("p", 400, 255, 5)],
                vec![monster("m1", 100000, 1), monster("m2", 100000, 1)],
                &b,
                7,
            )
        };
        let cast = |battle: &mut Battle, kind: &str| {
            tick_to_ready(battle, "p");
            battle
                .submit(
                    "p",
                    format!("op:{kind}"),
                    BattleActionKind::Skill,
                    Some(vec!["m1".into()]),
                    Some(format!("cast:{kind}")),
                    None,
                )
                .unwrap_or_else(|e| panic!("{kind} rejected: {e:?}"));
        };

        // Kinetic Wave grinds the WHOLE line, not one target.
        let mut wave = mk();
        cast(&mut wave, "kinetic_wave");
        for id in ["m1", "m2"] {
            assert!(player_hp(&wave, id) < 100000, "kinetic_wave missed {id}");
        }

        // Matter Dissolution corrodes: damage AND the target's armour worn down.
        let mut diss = mk();
        let armour_before = {
            let i = diss.fighters.iter().position(|f| f.combatant_id == "m1").unwrap();
            diss.fighters[i].def = 40;
            40
        };
        cast(&mut diss, "matter_dissolution");
        let i = diss.fighters.iter().position(|f| f.combatant_id == "m1").unwrap();
        assert!(diss.fighters[i].def < armour_before, "armour was not corroded");
        assert!(player_hp(&diss, "m1") < 100000, "matter_dissolution dealt no damage");

        // Dominate Mind takes the turn outright, rather than merely slowing it — and then
        // the GUARD comes up, so the second cast bounces. It used to take the turn EVERY
        // turn it was held, which is the unbounded lock `gauge_guard` exists to end: a
        // creature that never acts makes a boss fight free and endless, and the rule the
        // repo already wrote for `hallowed_ground` and Event Horizon applies to the Psyker's
        // capstone too. Still the strongest control in the game, now with a window in it.
        let mut dom = mk();
        let i = dom.fighters.iter().position(|f| f.combatant_id == "m1").unwrap();
        dom.fighters[i].gauge = 0.95;
        cast(&mut dom, "dominate_mind");
        assert_eq!(gauge_of(&dom, "m1"), 0.0, "dominate_mind left it a turn");
        dom.fighters[i].gauge = 0.95;
        // A distinct action id: the helper derives one from the skill name, and the engine
        // refuses a repeat. This is the SECOND cast of the same ability, which is the whole
        // point of the assertion.
        tick_to_ready(&mut dom, "p");
        dom.submit(
            "p",
            "op:dominate_mind:again".into(),
            BattleActionKind::Skill,
            Some(vec!["m1".into()]),
            Some("cast:dominate_mind".into()),
            None,
        )
        .expect("the second cast resolves");
        // Still where it was (drifting UP as it fills, not knocked down): the knock bounced.
        assert!(
            gauge_of(&dom, "m1") >= 0.95,
            "a guarded target had its gauge taken again - the lock is back: {}",
            gauge_of(&dom, "m1")
        );

        // Phase Shift is the Psyker's own defence: Evasion it keeps topping up.
        let mut phase = mk();
        cast(&mut phase, "phase_shift");
        let pi = phase.fighters.iter().position(|f| f.combatant_id == "p").unwrap();
        assert!(phase.fighters[pi].evasion > 0.0, "phase_shift granted no Evasion");

        // Reality Collapse is the capstone: the whole line, harder than the Wave.
        let mut collapse = mk();
        cast(&mut collapse, "reality_collapse");
        let collapse_dmg = 100000 - player_hp(&collapse, "m1");
        let wave_dmg = 100000 - player_hp(&wave, "m1");
        assert!(
            collapse_dmg > wave_dmg,
            "the level-100 capstone ({collapse_dmg}) hits softer than the L25 Wave ({wave_dmg})"
        );
    }

    /// The doc's controller chain: Pressure crushes, Gravity drags what is crushed, Anchor
    /// pins what is dragged. An aspect is refused unless its parent is already held, which
    /// is what makes the Psyker spend slots to escalate rather than press three buttons.
    #[test]
    fn an_aspect_needs_its_parent_and_falls_with_it() {
        let b = balance();
        let mk = || {
            Battle::new(
                "b".into(),
                EncounterClass::Standard,
                vec![psyker("p", 400, 255, 5)],
                vec![monster("m1", 100000, 1), monster("m2", 100000, 1)],
                &b,
                7,
            )
        };
        // The action id must differ per submit or the engine dedupes it as a replay — a
        // refused cast and its retry are two different presses.
        let mut nth = 0;
        let mut op = |battle: &mut Battle, kind: &str, verb: &str| {
            nth += 1;
            tick_to_ready(battle, "p");
            let _ = battle.submit(
                "p",
                format!("op{nth}:{verb}:{kind}"),
                BattleActionKind::Skill,
                Some(vec!["m1".into()]),
                Some(format!("{verb}:{kind}")),
                None,
            );
        };
        let held = |battle: &Battle| -> Vec<String> {
            let i = battle.fighters.iter().position(|f| f.combatant_id == "p").unwrap();
            battle.fighters[i].foci.iter().map(|f| f.kind.clone()).collect()
        };

        // Gravity alone is refused — there is nothing being crushed for it to drag.
        let mut orphan = mk();
        op(&mut orphan, "gravity", "cast");
        assert!(held(&orphan).is_empty(), "Gravity landed with no Gravity Well under it");

        // With the parent held it lands, and Anchor then needs Gravity in turn.
        let mut chain = mk();
        op(&mut chain, "gravity_well", "cast");
        op(&mut chain, "anchor", "cast");
        assert!(!held(&chain).contains(&"anchor".to_string()), "Anchor skipped Gravity");
        op(&mut chain, "gravity", "cast");
        op(&mut chain, "anchor", "cast");
        assert_eq!(held(&chain), vec!["gravity_well", "gravity", "anchor"], "the chain");

        // Letting the base go drops the whole chain: an aspect with no parent is a slow
        // nothing is paying a Focus slot for.
        op(&mut chain, "gravity_well", "revoke");
        assert!(held(&chain).is_empty(), "revoking the base left its aspects running");
    }

    /// Every aspect the doc gave a manifestation, on the manifestation it belongs to —
    /// and each one doing something the others do not. An aspect that duplicated its
    /// neighbour would be a Focus slot nobody has a reason to spend.
    #[test]
    fn each_aspect_does_its_own_thing() {
        let b = balance();
        let mk = || {
            let caster = psyker("p", 400, 255, 5);
            let mut ally = player("ally", 1);
            ally.class_key = "explorer".into();
            // ONE party: the `player()` helper hands every fighter its own `player_id`,
            // which models four separate players rather than one player's four heroes.
            // Shield reaches its caster's own party, so the fixture has to be a party.
            ally.player_id = caster.player_id.clone();
            Battle::new(
                "b".into(),
                EncounterClass::Standard,
                vec![caster, ally],
                vec![monster("m1", 100000, 1)],
                &b,
                7,
            )
        };
        let mut nth = 0;
        let mut cast = |battle: &mut Battle, kind: &str, aim: &str| {
            nth += 1;
            tick_to_ready(battle, "p");
            let _ = battle.submit(
                "p",
                format!("op{nth}:{kind}"),
                BattleActionKind::Skill,
                Some(vec![aim.to_string()]),
                Some(format!("cast:{kind}")),
                None,
            );
        };
        let idx = |bt: &Battle, id: &str| bt.fighters.iter().position(|f| f.combatant_id == id).unwrap();

        // Shield widens the ward from the caster to the whole party.
        let mut sh = mk();
        cast(&mut sh, "kinetic_aegis", "p");
        let ally_before = sh.fighters[idx(&sh, "ally")].barrier;
        cast(&mut sh, "shield", "p");
        assert!(
            sh.fighters[idx(&sh, "ally")].barrier > ally_before,
            "Shield left the rest of the party unwarded"
        );

        // Acceleration keeps its OWN aim: its parent grinds an enemy, it hurries an ally.
        let mut ac = mk();
        cast(&mut ac, "temporal_anchor", "m1");
        let ai = idx(&ac, "ally");
        ac.fighters[ai].gauge = 0.0;
        cast(&mut ac, "acceleration", "ally");
        assert!(
            ac.fighters[idx(&ac, "ally")].gauge > 0.0,
            "Acceleration was aimed at its parent's enemy instead of the ally"
        );

        // Brittle strips resistances for good.
        let mut br = mk();
        let mi = idx(&br, "m1");
        br.fighters[mi].damage_modifiers.insert(DamageType::Fire, 0.5);
        cast(&mut br, "matter_dissolution", "m1");
        cast(&mut br, "brittle", "m1");
        let mi = idx(&br, "m1");
        assert!(
            br.fighters[mi].damage_modifiers.get(&DamageType::Fire).is_none_or(|m| *m >= 1.0),
            "Brittle left a resistance standing"
        );

        // Blackout marks the target blinded, so its own blows go wide. That the miss
        // actually happens is `a_blinded_creature_swings_wide`'s job — here we only check
        // the aspect lands its mark on the creature its parent is holding.
        let mut bl = mk();
        cast(&mut bl, "dominate_mind", "m1");
        cast(&mut bl, "blackout", "m1");
        let mi = idx(&bl, "m1");
        assert!(
            bl.fighters[mi].timed_statuses.iter().any(|(n, _)| n == BLIND_STATUS),
            "Blackout left the target seeing"
        );
    }

    /// Misdirection's dazzle, driven through REAL turns rather than asserted as arithmetic.
    ///
    /// Its existing test set `active_actor` by hand and then checked that
    /// `dodge + misdirection_miss > dodge` — which is true of any positive number and says
    /// nothing about the game. The engine only ever set `active_actor` for a player's
    /// action, so a distracted creature swung with full accuracy for as long as the ability
    /// has existed. A test that fakes the state it is meant to be verifying cannot fail.
    #[test]
    fn a_distracted_creature_actually_misses() {
        let b = balance();
        let landed = |dazzle: bool| -> i32 {
            let mut hero = player("h", 1);
            hero.class_key = "hunter".into();
            hero.hp = 100_000;
            hero.max_hp = 100_000;
            let mut battle = Battle::new(
                "b".into(),
                EncounterClass::Standard,
                vec![hero],
                vec![monster("m", 100_000, 200)],
                &b,
                7,
            );
            if dazzle {
                let mi = battle.fighters.iter().position(|f| f.combatant_id == "m").unwrap();
                battle.apply_timed(mi, Battle::DISTRACT_STATUS, 100_000);
            }
            for _ in 0..2000 {
                battle.tick();
            }
            let h = battle.fighters.iter().find(|f| f.combatant_id == "h").unwrap();
            h.max_hp - h.hp
        };
        let plain = landed(false);
        let dazzled = landed(true);
        assert!(plain > 0, "the control creature never landed a blow");
        assert!(
            dazzled < plain,
            "a distracted creature dealt {dazzled} against an undistracted one's {plain} — \
             Misdirection is not making anything miss"
        );
    }

    /// Blackout first read as "the target cannot dodge", which was **dead code**: creature
    /// dodge is only ever set for heroes and no creature ability grants Evasion, so it took
    /// away something no creature had. A blinded creature's own blows go wide instead —
    /// which is a thing this engine can actually express.
    #[test]
    fn a_blinded_creature_swings_wide() {
        let b = balance();
        let landed = |blind: bool| -> i32 {
            let mut hero = player("h", 1);
            hero.class_key = "hunter".into();
            hero.hp = 100_000;
            hero.max_hp = 100_000;
            let mut battle = Battle::new(
                "b".into(),
                EncounterClass::Standard,
                vec![hero],
                vec![monster("m", 100_000, 200)],
                &b,
                7,
            );
            if blind {
                let mi = battle.fighters.iter().position(|f| f.combatant_id == "m").unwrap();
                battle.apply_timed(mi, BLIND_STATUS, 100_000);
            }
            for _ in 0..2000 {
                battle.tick();
            }
            let h = battle.fighters.iter().find(|f| f.combatant_id == "h").unwrap();
            h.max_hp - h.hp
        };
        let seeing = landed(false);
        let blinded = landed(true);
        assert!(seeing > 0, "the control creature never landed a blow");
        assert!(
            blinded < seeing,
            "a blinded creature dealt {blinded} against a seeing one's {seeing} — Blackout \
             is doing nothing again"
        );
    }

    /// **Measured, not assumed.** Two changes landed together — the back rank stopped
    /// softening non-physical damage, and creatures started hunting roles — and both point
    /// at the same hero. This drives a real four-hero party through real turns and reports
    /// what share of the incoming damage the healer actually eats.
    ///
    /// The bound is what matters: a Role-hunting, non-physical creature is *supposed* to be
    /// frightening (that is the counter to parking a healer behind a wall), but if it takes
    /// most of the party's total damage then the back row has stopped meaning anything and
    /// the encounter is a healer-deletion puzzle rather than a fight.
    #[test]
    fn a_role_hunter_pressures_the_healer_without_erasing_it() {
        let b = balance();
        let share = |foes: &[(TargetProfile, DamageType)]| -> f64 {
            let mut party = Vec::new();
            for (id, class, back) in [
                ("front1", "hunter", false),
                ("front2", "phoenix_guard", false),
                ("healer", "resonant", true),
                ("caster", "psyker", true),
            ] {
                let mut h = player(id, 1); // speed 1: heroes never act, so only the creature does
                h.class_key = class.into();
                h.back_row = back;
                h.hp = 100_000;
                h.max_hp = 100_000;
                party.push(h);
            }
            let foes: Vec<Fighter> = foes
                .iter()
                .enumerate()
                .map(|(i, (profile, ty))| {
                    let mut m = monster(&format!("m{i}"), 100_000, 200);
                    m.target_profile = *profile;
                    m.basic_attack_type = *ty;
                    m
                })
                .collect();
            let mut battle =
                Battle::new("b".into(), EncounterClass::Standard, party, foes, &b, 7);
            for _ in 0..4000 {
                battle.tick();
            }
            let lost = |id: &str| {
                let f = battle.fighters.iter().find(|f| f.combatant_id == id).unwrap();
                (f.max_hp - f.hp) as f64
            };
            let total: f64 = ["front1", "front2", "healer", "caster"].iter().map(|i| lost(i)).sum();
            assert!(total > 0.0, "the creature never landed anything");
            lost("healer") / total
        };

        // The baseline the game shipped for a long time: a physical creature going for
        // whoever is weakest. The healer is behind a wall and takes none of it.
        let baseline = share(&[(TargetProfile::Weakest, DamageType::Pierce)]);
        // One role-hunter, and it is a real creature: the Choirmother is innately Role AND
        // Mind-typed, so it seeks the healer and the rank does not soften the blow. Every
        // point it deals lands on the healer — which is the profile working as designed.
        let hunted = share(&[(TargetProfile::Role, DamageType::Mind)]);
        assert!(
            hunted > baseline,
            "a role-hunter put no more pressure on the healer than a wandering blow \
             ({hunted:.2} vs {baseline:.2}) — the profile is not doing anything"
        );

        // THE INVARIANT. A pack, post-`cap_role_hunters`: one hunter, the rest on the
        // weakest. Before the cap all five rolled independently and could all pick the
        // healer, which is not five decisions — it is one decision applied five times, and
        // nothing the party can answer. With the cap the damage spreads.
        let pack = share(&[
            (TargetProfile::Role, DamageType::Mind),
            (TargetProfile::Weakest, DamageType::Pierce),
            (TargetProfile::Weakest, DamageType::Pierce),
            (TargetProfile::Weakest, DamageType::Pierce),
            (TargetProfile::Weakest, DamageType::Pierce),
        ]);
        let all_hunting = share(&[(TargetProfile::Role, DamageType::Mind); 5]);
        eprintln!(
            "healer share — lone wanderer {baseline:.2} · lone hunter {hunted:.2} · \
             capped pack {pack:.2} · uncapped pack {all_hunting:.2}"
        );
        assert!(
            pack < 0.6,
            "even with the cap a pack still puts {pack:.0}% of its damage on the healer"
        );
        assert!(
            all_hunting > pack,
            "the cap changed nothing ({all_hunting:.2} vs {pack:.2})"
        );
    }

    /// Freeze is Gravity's twin on a burning target: an ordinary slow, deepening to a PIN
    /// on anything already crawling. The escalation is the reason to hold both.
    #[test]
    fn freeze_pins_what_was_already_slowed() {
        let b = balance();
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![psyker("p", 400, 255, 5)],
            vec![monster("m1", 100000, 1)],
            &b,
            7,
        );
        let mut nth = 0;
        let mut cast = |battle: &mut Battle, kind: &str| {
            nth += 1;
            tick_to_ready(battle, "p");
            let _ = battle.submit(
                "p",
                format!("op{nth}:{kind}"),
                BattleActionKind::Skill,
                Some(vec!["m1".into()]),
                Some(format!("cast:{kind}")),
                None,
            );
        };
        cast(&mut battle, "thermal_flux");
        cast(&mut battle, "freeze");
        let mi = battle.fighters.iter().position(|f| f.combatant_id == "m1").unwrap();
        let has = |bt: &Battle, i: usize, n: &str| {
            bt.fighters[i].timed_statuses.iter().any(|(s, _)| s == n)
        };
        assert!(has(&battle, mi, GRAVITY_STATUS), "Freeze did not slow an unslowed target");
        assert!(!has(&battle, mi, ANCHOR_STATUS), "Freeze pinned something that was not slowed");

        // Now with the target already crawling, the same aspect pins it.
        let _ = battle.apply_timed(mi, "chill", 200);
        cast(&mut battle, "revoke:freeze");
        cast(&mut battle, "freeze");
        let mi = battle.fighters.iter().position(|f| f.combatant_id == "m1").unwrap();
        assert!(has(&battle, mi, ANCHOR_STATUS), "Freeze did not pin an already-slowed target");
    }

    /// Anchor is the deepest slow in the game and is still a RATE. A creature's
    /// `speed_stat` never scales with distance, so a gauge that stops advancing is a
    /// creature that never acts again — a soft-lock, not a capstone.
    #[test]
    fn anchor_pins_the_gauge_without_ever_locking_it() {
        let b = balance();
        assert!(
            b.battle.psyker_anchor_slow_mult > 0.0,
            "a zero anchor multiplier is a gauge that never advances"
        );
        assert!(
            b.battle.psyker_anchor_slow_mult < b.battle.status_slow_mult,
            "Anchor should bite harder than an ordinary web/chill"
        );
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![psyker("p", 400, 255, 5)],
            vec![monster("m1", 100000, 1)],
            &b,
            7,
        );
        for (kind, verb) in [("gravity_well", "cast"), ("gravity", "cast"), ("anchor", "cast")] {
            tick_to_ready(&mut battle, "p");
            let _ = battle.submit(
                "p",
                format!("op:{verb}:{kind}"),
                BattleActionKind::Skill,
                Some(vec!["m1".into()]),
                Some(format!("{verb}:{kind}")),
                None,
            );
        }
        let mi = battle.fighters.iter().position(|f| f.combatant_id == "m1").unwrap();
        assert!(
            battle.fighters[mi]
                .timed_statuses
                .iter()
                .any(|(n, _)| n == ANCHOR_STATUS),
            "the pinned creature wears no anchor"
        );
        // It still advances — pinned, not stopped.
        battle.fighters[mi].gauge = 0.0;
        let before = battle.fighters[mi].gauge;
        for _ in 0..60 {
            battle.tick();
        }
        let mi = battle.fighters.iter().position(|f| f.combatant_id == "m1").unwrap();
        assert!(
            battle.fighters[mi].gauge > before || battle.fighters[mi].gauge >= 1.0,
            "an anchored creature's gauge never moved — that is a lock"
        );
    }

    /// Mind's Eye: the opening Foci are free, so a controller does not spend the first
    /// three turns of every fight doing nothing but setting up. A free cast leaves the
    /// gauge full — the Psyker acts again immediately — and the pool is finite.
    #[test]
    fn minds_eye_opens_the_fight_without_spending_it() {
        let b = balance();
        let mut f = psyker("p", 400, 50, 5);
        // The level -> count curve is `meld-run`'s (the engine never sees a level curve);
        // what is pinned HERE is what the engine does with the pool it is handed.
        f.free_casts = 2;
        let budget = f.free_casts;
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![f],
            vec![monster("m1", 100000, 1)],
            &b,
            7,
        );
        tick_to_ready(&mut battle, "p");
        let pi = battle.fighters.iter().position(|x| x.combatant_id == "p").unwrap();
        let _ = battle.submit(
            "p",
            "op1".into(),
            BattleActionKind::Skill,
            Some(vec!["m1".into()]),
            Some("cast:gravity_well".into()),
            None,
        );
        let pi2 = battle.fighters.iter().position(|x| x.combatant_id == "p").unwrap();
        assert_eq!(pi, pi2);
        assert!(
            battle.fighters[pi].gauge >= 1.0,
            "a free cast spent the turn — the whole point is that it does not"
        );
        assert_eq!(battle.fighters[pi].free_casts, budget - 1, "the pool did not decrement");
    }

    /// A refused cast must not burn the opening it was meant to buy — the aspect chain
    /// makes "rejected" an ordinary outcome, not an edge case.
    #[test]
    fn a_refused_cast_costs_no_free_cast() {
        let b = balance();
        let mut f = psyker("p", 400, 50, 5);
        f.free_casts = 2;
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![f],
            vec![monster("m1", 100000, 1)],
            &b,
            7,
        );
        tick_to_ready(&mut battle, "p");
        // Gravity with no Gravity Well under it: refused.
        let _ = battle.submit(
            "p",
            "op1".into(),
            BattleActionKind::Skill,
            Some(vec!["m1".into()]),
            Some("cast:gravity".into()),
            None,
        );
        let pi = battle.fighters.iter().position(|x| x.combatant_id == "p").unwrap();
        assert_eq!(battle.fighters[pi].free_casts, 2, "a refusal spent a free cast");
    }

    /// Expansion: an offensive Focus reaches other living enemies too. A controller widens
    /// with level; hitting one target harder is the one thing this class is not for.
    #[test]
    fn expansion_spreads_a_focus_across_the_line() {
        let b = balance();
        let mk = |level: i32| {
            Battle::new(
                "b".into(),
                EncounterClass::Standard,
                vec![psyker("p", 400, level, 5)],
                vec![monster("m1", 100000, 1), monster("m2", 100000, 1)],
                &b,
                7,
            )
        };
        let cast = |battle: &mut Battle| {
            tick_to_ready(battle, "p");
            let _ = battle.submit(
                "p",
                "op1".into(),
                BattleActionKind::Skill,
                Some(vec!["m1".into()]),
                Some("cast:gravity_well".into()),
                None,
            );
        };
        let hp = |battle: &Battle, id: &str| {
            battle.fighters.iter().find(|f| f.combatant_id == id).unwrap().hp
        };

        // Below the unlock the second creature is untouched.
        let mut early = mk(1);
        cast(&mut early);
        assert_eq!(hp(&early, "m2"), 100000, "an early Psyker splashed the line");

        // Past it, the same single-target Focus grinds the neighbour too — for less.
        let mut wide = mk(b.battle.psyker_expansion_at);
        cast(&mut wide);
        let primary = 100000 - hp(&wide, "m1");
        let spill = 100000 - hp(&wide, "m2");
        assert!(spill > 0, "Expansion reached nobody");
        assert!(spill < primary, "the spill ({spill}) is not softer than the primary ({primary})");
    }

    /// The reward for spending a pin: the party walked into a creature it had held, so it
    /// picked the moment and moves first. Only the PLAYER side is readied — a surprise
    /// that also filled the creature's gauge would be no surprise at all.
    #[test]
    fn a_surprise_opens_with_the_party_ready_and_the_creature_not() {
        let b = balance();
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![psyker("p", 40, 10, 3)],
            vec![monster("m1", 100, 1)],
            &b,
            7,
        );
        let gauge = |bt: &Battle, id: &str| {
            bt.fighters.iter().find(|f| f.combatant_id == id).unwrap().gauge
        };
        assert!(gauge(&battle, "p") < 1.0, "a normal fight does not open ready");
        battle.open(Opening::Surprise);
        assert!(gauge(&battle, "p") >= 1.0, "the party did not get the first move");
        assert!(gauge(&battle, "m1") < 1.0, "the surprise also readied the creature");
    }

    #[test]
    fn a_manifestation_is_gated_by_the_registry_not_by_a_hand_kept_list() {
        // The client used to carry its own four-entry copy of this list. Anything the
        // registry knows and the engine can resolve must be castable at its level.
        for def in meld_proto::skills::skills_for_class("psyker") {
            assert!(
                manifest_unlock_level(def.key).is_some(),
                "{} is a registered manifestation the engine will not accept",
                def.key
            );
            assert_eq!(manifest_unlock_level(def.key), Some(def.unlock));
        }
        assert!(manifest_unlock_level("not_a_manifestation").is_none());
    }

    #[test]
    fn a_psyker_drinks_what_it_reaches_for_and_its_foci_still_fire() {
        let mut battle = Battle::new(
            "b1".into(),
            EncounterClass::Standard,
            vec![psyker("p", 400, 1, 2)],
            vec![monster("m", 100000, 1)],
            &balance(),
            7,
        );
        let act = |battle: &mut Battle, id: &str, action, skill: Option<&str>, item: Option<&str>| {
            tick_to_ready(battle, "p");
            battle.submit("p", id.into(), action, None, skill.map(Into::into), item.map(Into::into)).expect("it resolves")
        };
        act(&mut battle, "a", BattleActionKind::Skill, Some("cast:gravity_well"), None);
        battle.fighters[0].hp = 5;
        let foe = battle.fighters[1].hp;
        let told = act(&mut battle, "b", BattleActionKind::Item, None, Some("bloom_salve"));
        assert!(battle.fighters[0].hp > 5, "the salve did nothing");
        assert!(battle.fighters[1].hp < foe, "the Focus held its fire");
        assert!(told.iter().any(|e| matches!(e, Event::Resolved(r) if r.action == BattleActionKind::Item && r.action_id.as_deref() == Some("b"))));
    }

    #[test]
    fn psyker_focus_cap_and_unlocks_are_enforced() {
        let b = balance();
        // Level-1 Psyker: mind_spike (unlock L3) can't be cast; two L1 slots fill.
        let mut battle = Battle::new(
            "b1".into(),
            EncounterClass::Standard,
            vec![psyker("p", 400, meld_proto::skills::unlock_level("kinetic_aegis"), 2)],
            vec![monster("m", 100000, 1)],
            &b,
            7,
        );
        let cast = |battle: &mut Battle, n: u32, kind: &str| {
            tick_to_ready(battle, "p");
            battle
                .submit(
                    "p",
                    format!("op{n}"),
                    BattleActionKind::Skill,
                    None,
                    Some(format!("cast:{kind}")),
                    None,
                )
                .expect("op resolves");
        };
        cast(&mut battle, 1, "reality_collapse"); // far past this level → ignored
        assert!(foci_of(&battle, "p").iter().all(|s| !s.contains("mind_spike")));
        cast(&mut battle, 2, "gravity_well");
        cast(&mut battle, 3, "kinetic_aegis");
        cast(&mut battle, 4, "temporal_anchor"); // slots full (2) → ignored
        let foci: Vec<String> = foci_of(&battle, "p")
            .into_iter()
            .filter(|s| s.starts_with("focus:"))
            .collect();
        assert_eq!(foci.len(), 2, "focus_max is respected");
    }

    #[test]
    fn kinetic_aegis_grants_barrier_each_turn() {
        let b = balance();
        let mut battle = Battle::new(
            "b1".into(),
            EncounterClass::Standard,
            vec![psyker("p", 110, meld_proto::skills::unlock_level("kinetic_aegis"), 2)],
            vec![monster("m", 1000, 1)],
            &b,
            7,
        );
        tick_to_ready(&mut battle, "p");
        let evs = battle
            .submit(
                "p",
                "a".into(),
                BattleActionKind::Skill,
                None,
                Some("cast:kinetic_aegis".into()),
                None,
            )
            .expect("aegis resolves");
        let barrier = evs.iter().find_map(|e| match e {
            Event::Resolved(r) => r
                .effects
                .iter()
                .find(|x| x.status.as_deref() == Some("barrier"))
                .and_then(|x| x.amount),
            _ => None,
        });
        assert_eq!(barrier, Some(1), "kinetic aegis puts a plate up on cast");
        assert!(foci_of(&battle, "p").iter().any(|s| s == "barrier:1"));
    }

    /// DG-172: one plate, one blow, whatever its size, and nothing that rode on it.
    #[test]
    fn a_plate_stops_one_whole_blow_and_breaks() {
        let mut battle = Battle::new("b1".into(), EncounterClass::Standard, vec![player("a", 110)], vec![monster("m", 1000, 1)], &balance(), 7);
        let hp = battle.fighters[0].hp;
        battle.fighters[0].barrier = 2;
        battle.active_actor = Some(1);
        let said = battle.apply_typed_damage(0, 5_000, DamageType::Slash);
        assert_eq!(said[0].status.as_deref(), Some(meld_proto::statuses::BLOCKED));
        assert!(battle.apply_typed_damage(0, 5_000, DamageType::Fire).is_empty(), "the rest of the same blow");
        assert_eq!((battle.fighters[0].hp, battle.fighters[0].barrier), (hp, 1));

        battle.warded.clear();
        let said = battle.apply_typed_damage(0, 5, DamageType::Mind);
        assert!(said.iter().any(|e| e.status.as_deref() == Some(meld_proto::statuses::THROUGH)));
        assert!(battle.fighters[0].hp < hp && battle.fighters[0].barrier == 1, "a thought goes past iron");

        battle.active_actor = Some(0);
        let before = battle.fighters[0].hp;
        battle.apply_typed_damage(0, 3, DamageType::Poison);
        assert!(battle.fighters[0].hp < before && battle.fighters[0].barrier == 1, "poison is already behind it");
    }

    #[test]
    fn a_plate_falls_off_every_few_turns() {
        let b = balance();
        let mut battle = Battle::new("b1".into(), EncounterClass::Standard, vec![player("a", 110)], vec![monster("m", 1000, 1)], &b, 7);
        battle.grant_barrier(0, 2);
        let left: Vec<i32> = (0..2 * b.battle.plate_lasts_turns)
            .map(|_| {
                battle.start_of_turn(0);
                battle.fighters[0].barrier
            })
            .collect();
        assert_eq!((left[left.len() / 2 - 1], left[left.len() - 1]), (1, 0), "{left:?}");
        assert_eq!(left[left.len() / 2 - 2], 2, "{left:?}");
    }

    #[test]
    fn an_unbeatable_boss_cannot_be_killed_or_fled_and_grows_angrier() {
        let b = Balance::load_default().unwrap();
        let mut boss = monster("m1", 100, 10);
        boss.unbeatable = true;
        let hero = player("h1", 60);
        let mut bt = Battle::new("b".into(), EncounterClass::Standard, vec![hero], vec![boss], &b, 7);
        let (h, m) = (bt.idx("h1").unwrap(), bt.idx("m1").unwrap());
        let told = |f: &Fighter| f.build_wire_statuses().iter().any(|s| s == meld_proto::statuses::UNBEATABLE);
        assert!(told(&bt.fighters[m]) && !told(&bt.fighters[h]));
        for _ in 0..3 {
            bt.apply_damage(m, 1_000_000);
        }
        assert!(bt.fighters[m].alive && bt.fighters[m].hp == 1);
        assert_eq!(bt.last_stand_mult(h), 1.0);
        bt.tick_count = (b.battle.unbeatable_patience_ms + 2 * b.battle.unbeatable_doubles_ms) / b.battle.tick_ms;
        assert!((bt.last_stand_mult(h) - 4.0).abs() < 1e-9);
        assert_eq!(bt.last_stand_mult(m), 1.0, "its own hide does not change");
        let _ = bt.resolve_flee(h, None);
        assert!(bt.fighters[h].alive && !bt.is_over(), "nobody leaves");
    }

    #[test]
    fn innate_regen_never_fades_and_a_boon_on_top_of_it_does() {
        let b = Balance::load_default().unwrap();
        let mut p = player("h1", 60);
        p.hp = 1;
        p.regen = 9;
        p.innate_regen = 2;
        let mut bt = Battle::new("b".into(), EncounterClass::Standard, vec![p], vec![monster("m1", 5_000, 1)], &b, 7);
        let h = bt.idx("h1").unwrap();
        bt.skip_opening();
        for f in &mut bt.fighters {
            f.speed_stat = 0;
        }
        for _ in 0..40 * bt.regen_fades_every {
            bt.tick();
        }
        assert_eq!((bt.fighters[h].regen, bt.fighters[h].regen_stacks), (2, 0));
        bt.fighters[h].hp = 1;
        for _ in 0..bt.regen_every {
            bt.tick();
        }
        assert_eq!(bt.fighters[h].hp, 3);
    }

    #[test]
    fn regen_drips_on_its_own_clock_and_not_on_a_turn() {
        let b = balance();
        let mut p = player("a", 0);
        (p.hp, p.regen, p.innate_regen) = (30, 5, 5);
        let mut m = monster("m", 1000, 0);
        m.speed_stat = 0;
        let mut battle = Battle::new("b1".into(), EncounterClass::Standard, vec![p], vec![m], &b, 7);
        battle.skip_opening();
        battle.fighters[0].speed_stat = 0;
        battle.fighters[0].gauge = 0.0;
        battle.start_of_turn(0);
        assert_eq!(battle.fighters[0].hp, 30, "a turn is not a drip");
        let mut drips = 0;
        for _ in 0..3 * battle.regen_every {
            drips += battle.tick().iter().filter(|e| matches!(e, Event::Resolved(_))).count();
        }
        assert_eq!((drips, battle.fighters[0].hp), (2, 40), "it stops at full health");
    }

    #[test]
    fn resonant_transfuse_heals_ally_at_own_hp_cost() {
        let b = balance();
        // Transfuse: heal = round(46 * 0.4) = 18 to the wounded ally; cost =
        // round(18 * 0.5) = 9 off the Resonant's own HP.
        let mut caster = classed(player("c", 400), "resonant");
        caster.hp = 46;
        caster.max_hp = 46;
        let mut ally = player("a", 1); // slow: never acts, stays wounded
        ally.hp = 10;
        let mut battle = Battle::new(
            "b1".into(),
            EncounterClass::Standard,
            vec![caster, ally],
            vec![monster("m", 1000, 1)],
            &b,
            7,
        );
        tick_to_ready(&mut battle, "c");
        battle
            .submit(
                "c",
                "t".into(),
                BattleActionKind::Skill,
                None,
                Some("transfuse".into()),
                None,
            )
            .expect("transfuse resolves");
        assert_eq!(player_hp(&battle, "a"), 28, "ally healed 18 (10 → 28)");
        assert_eq!(player_hp(&battle, "c"), 37, "resonant paid 9 (46 → 37)");
    }

    /// Regen Boon and Ward are paid for like the order's other gifts, and only when they are taken.
    #[test]
    fn regen_boon_and_ward_come_out_of_the_resonant() {
        let b = balance();
        for (skill, share) in [("regen_boon", b.battle.resonant_boon_self_cost), ("ward", b.battle.resonant_ward_self_cost)] {
            let mut caster = classed(player("c", 400), "resonant");
            (caster.hp, caster.max_hp, caster.level) = (1000, 1000, 20);
            let foes = vec![monster("m", 1000, 1)];
            let mut battle = Battle::new("b1".into(), EncounterClass::Standard, vec![caster, player("a", 1)], foes, &b, 7);
            let cost = (1000.0 * share).round() as i32;
            assert!(cost > 0);
            let (me, ally) = (battle.idx("c").unwrap(), battle.idx("a").unwrap());
            assert!(!battle.resolve_resonant(me, skill, ally).is_empty());
            assert_eq!(player_hp(&battle, "c"), 1000 - cost, "{skill}");
            while !battle.resolve_resonant(me, skill, ally).is_empty() {}
            let before = player_hp(&battle, "c");
            assert!(battle.resolve_resonant(me, skill, ally).is_empty(), "they can hold no more");
            assert_eq!(player_hp(&battle, "c"), before, "charged for a {skill} nobody took");
        }
    }

    #[test]
    fn aimed_heal_targets_the_chosen_ally_not_the_most_wounded() {
        let b = balance();
        // Two hurt allies: a1 is the most wounded (the auto-target), a2 is the one the
        // player aims at. Passing target_ids=[a2] must heal a2, leaving a1 untouched.
        let mut caster = classed(player("c", 400), "resonant");
        caster.hp = 46;
        caster.max_hp = 46; // → transfuse heal = round(46*0.4) = 18
        let mut a1 = player("a1", 1);
        a1.hp = 10; // most wounded
        let mut a2 = player("a2", 1);
        a2.hp = 20; // the chosen target
        let mut battle = Battle::new(
            "b1".into(),
            EncounterClass::Standard,
            vec![caster, a1, a2],
            vec![monster("m", 1000, 1)],
            &b,
            7,
        );
        tick_to_ready(&mut battle, "c");
        battle
            .submit(
                "c",
                "t".into(),
                BattleActionKind::Skill,
                Some(vec!["a2".into()]),
                Some("transfuse".into()),
                None,
            )
            .expect("transfuse resolves");
        assert_eq!(player_hp(&battle, "a2"), 38, "chosen ally healed 18 (20 → 38)");
        assert_eq!(player_hp(&battle, "a1"), 10, "most-wounded ally left untouched");
    }

    #[test]
    fn item_can_be_used_on_a_chosen_ally() {
        let b = balance();
        // Salve heals round(40*0.4)=16. The actor uses it on an ally, not itself.
        let mut actor = player("c", 400);
        actor.hp = 20;
        let mut ally = player("a", 1);
        ally.hp = 5;
        let mut battle = Battle::new(
            "b1".into(),
            EncounterClass::Standard,
            vec![actor, ally],
            vec![monster("m", 1000, 1)],
            &b,
            7,
        );
        tick_to_ready(&mut battle, "c");
        battle
            .submit(
                "c",
                "i".into(),
                BattleActionKind::Item,
                Some(vec!["a".into()]),
                None,
                Some("salve".into()),
            )
            .expect("item resolves");
        assert_eq!(player_hp(&battle, "a"), 21, "ally healed by the salve (5 → 21)");
        assert_eq!(player_hp(&battle, "c"), 20, "actor spent its turn, kept its own HP");
    }

    #[test]
    fn psyker_focus_hits_the_aimed_enemy_and_reinforce_redirects() {
        let b = balance();
        // Two enemies. Aim Gravity Well at m2 (not the first enemy): only m2 takes the
        // round(12*0.55)=7 tick. m1 is left alone, proving per-focus targeting.
        let mut battle = Battle::new(
            "b1".into(),
            EncounterClass::Standard,
            vec![psyker("p", 110, 1, 2)],
            vec![monster("m1", 1000, 1), monster("m2", 1000, 1)],
            &b,
            7,
        );
        tick_to_ready(&mut battle, "p");
        battle
            .submit(
                "p",
                "c1".into(),
                BattleActionKind::Skill,
                Some(vec!["m2".into()]),
                Some("cast:gravity_well".into()),
                None,
            )
            .expect("cast resolves");
        assert_eq!(player_hp(&battle, "m1"), 1000, "first enemy untouched");
        assert_eq!(player_hp(&battle, "m2"), 993, "aimed enemy took the 7 tick");

        // Reinforce aimed at m1 redirects the focus. Ticks fire at the start of the
        // turn (before the op), so the still-aimed-at-m2 stack lands its 7 on m2, then
        // the redirect applies and the freshly-added stack fires its 7 on m1.
        tick_to_ready(&mut battle, "p");
        battle
            .submit(
                "p",
                "r1".into(),
                BattleActionKind::Skill,
                Some(vec!["m1".into()]),
                Some("reinforce:gravity_well".into()),
                None,
            )
            .expect("reinforce resolves");
        assert_eq!(player_hp(&battle, "m2"), 986, "old target took this turn's existing tick");
        assert_eq!(player_hp(&battle, "m1"), 993, "redirected stack landed on m1");

        // A plain hold turn proves the redirect stuck: both stacks (round(12*0.55*2)=13)
        // now fire on m1, and m2 is no longer touched.
        tick_to_ready(&mut battle, "p");
        battle
            .submit(
                "p",
                "h1".into(),
                BattleActionKind::Skill,
                None,
                Some("hold".into()),
                None,
            )
            .expect("hold resolves");
        assert_eq!(player_hp(&battle, "m1"), 980, "both stacks now hit m1 (took 13)");
        assert_eq!(player_hp(&battle, "m2"), 986, "m2 untouched after the redirect stuck");
    }

    #[test]
    fn skill_hits_harder_than_a_plain_attack() {
        let b = balance();
        // atk 12, def 4 → attack = 8; Power Strike = round(12*1.75) - 4 = 21 - 4 = 17.
        // Power Strike now spends Adrenaline, so the Explorer must have it banked.
        let mut battle = Battle::new(
            "b1".into(),
            EncounterClass::Standard,
            vec![hunter("a", 110, 1)],
            vec![monster("m", 1000, 1)],
            &b,
            7,
        );
        let ai = battle.fighters.iter().position(|f| f.combatant_id == "a").unwrap();
        battle.fighters[ai].adrenaline = 40; // enough for Power Strike
        tick_to_ready(&mut battle, "a");
        let evs = battle
            .submit(
                "a",
                "s1".into(),
                BattleActionKind::Skill,
                Some(vec!["m".into()]),
                Some("power_strike".into()),
                None,
            )
            .expect("skill resolves");
        let dmg = evs.iter().find_map(|e| match e {
            Event::Resolved(r) if r.action == BattleActionKind::Skill => r.effects[0].amount,
            _ => None,
        });
        assert_eq!(dmg, Some(17), "power strike should use the 1.75x multiplier");
    }

    #[test]
    fn item_heals_the_wounded_actor_without_overhealing() {
        let b = balance();
        // A brisk monster (speed 200 → acts ~every 26 ticks) wounds the speed-110
        // player (ready at tick 48) exactly once (14 atk − 3 def = 11) before the
        // player's first turn: 40 → 29 hp.
        let mut battle = Battle::new(
            "b1".into(),
            EncounterClass::Standard,
            vec![player("a", 110)], // 40 max hp, def 3
            vec![monster("m", 1000, 200)],
            &b,
            7,
        );
        tick_to_ready(&mut battle, "a");
        let hp_before = battle
            .gauge_state()
            .into_iter()
            .find(|(id, _, _, _)| id == "a")
            .unwrap()
            .2;
        assert_eq!(hp_before, 29, "monster should have landed one 11-dmg hit");
        let evs = battle
            .submit(
                "a",
                "i1".into(),
                BattleActionKind::Item,
                None,
                None,
                Some("salve".into()),
            )
            .expect("item resolves");
        let eff = evs
            .iter()
            .find_map(|e| match e {
                Event::Resolved(r) if r.action == BattleActionKind::Item => Some(r.effects[0].clone()),
                _ => None,
            })
            .expect("item resolution present");
        assert_eq!(eff.kind, EffectKind::Heal);
        // Salve rolls 0.4*40 = 16, but only 11 is missing → heal 11, capped at max.
        assert_eq!(eff.amount, Some(11));
        assert_eq!(eff.hp_after, 40);
    }

    fn tick_times(battle: &mut Battle, n: usize) {
        for _ in 0..n {
            battle.tick();
        }
    }

    fn player_hp(battle: &Battle, cid: &str) -> i32 {
        battle
            .gauge_state()
            .into_iter()
            .find(|(id, _, _, _)| id == cid)
            .unwrap()
            .2
    }

    /// Sets up a speed-110 player wounded to 18 hp by two 11-dmg monster hits
    /// (monster speed 200 acts at ticks 26 & 52; player is awaiting from tick 48)
    /// and returns the heal effect of `submit`ing the given skill/item.
    fn wounded_heal(skill: Option<&str>, item: Option<&str>) -> ResolvedEffect {
        let b = balance();
        // Level 2 so Second Wind (unlocks at 2) is usable; Item is level-agnostic.
        let mut caster = player("a", 110);
        caster.level = 2;
        let mut battle = Battle::new(
            "b1".into(),
            EncounterClass::Standard,
            vec![caster],
            vec![monster("m", 1000, 200)],
            &b,
            7,
        );
        // Past the opening beat first — `[battle] open_grace_ms` means the first two
        // seconds of a fight resolve nothing, and this counts ticks from the bell.
        battle.skip_opening();
        tick_times(&mut battle, 55);
        assert_eq!(player_hp(&battle, "a"), 18, "two 11-dmg hits land by tick 55");
        let action = if skill.is_some() {
            BattleActionKind::Skill
        } else {
            BattleActionKind::Item
        };
        let evs = battle
            .submit(
                "a",
                "h".into(),
                action,
                Some(vec!["m".into()]),
                skill.map(String::from),
                item.map(String::from),
            )
            .expect("heal resolves");
        evs.into_iter()
            .find_map(|e| match e {
                Event::Resolved(r) if r.action == action => Some(r.effects[0].clone()),
                _ => None,
            })
            .expect("heal resolution present")
    }

    #[test]
    fn second_wind_skill_heals_a_fraction_of_max_hp() {
        let b = balance();
        // Second Wind is a Hunter Adrenaline spender: heal = 0.3 * 40 = 12; wounded to
        // 18 → 30. It costs 35 Adrenaline, so the Hunter must have it banked.
        let mut battle = Battle::new(
            "b1".into(),
            EncounterClass::Standard,
            vec![explorer("a", 400, meld_proto::skills::unlock_level("second_wind"))],
            vec![monster("m", 1000, 1)],
            &b,
            7,
        );
        let at = battle.idx("a").unwrap();
        battle.fighters[at].class_key = "hunter".into();
        let ai = battle.fighters.iter().position(|f| f.combatant_id == "a").unwrap();
        battle.fighters[ai].hp = 18;
        battle.fighters[ai].adrenaline = 35;
        tick_to_ready(&mut battle, "a");
        let evs = battle
            .submit("a", "sw".into(), BattleActionKind::Skill, None, Some("second_wind".into()), None)
            .expect("heal resolves");
        let eff = evs
            .into_iter()
            .find_map(|e| match e {
                Event::Resolved(r) if r.action == BattleActionKind::Skill => Some(r.effects[0].clone()),
                _ => None,
            })
            .expect("heal resolution present");
        assert_eq!(eff.kind, EffectKind::Heal);
        assert_eq!(eff.amount, Some(12));
        assert_eq!(eff.hp_after, 30);
    }

    #[test]
    fn locked_skill_is_rejected_until_leveled() {
        let b = balance();
        // A level-1 hero cannot use a level-2 skill (Second Wind unlocks at 2).
        let mut battle = Battle::new(
            "b1".into(),
            EncounterClass::Standard,
            vec![player("a", 110)], // level 1
            vec![monster("m", 1000, 1)],
            &b,
            7,
        );
        // Fill the gauge so the action is otherwise legal.
        tick_times(&mut battle, 20);
        let res = battle.submit(
            "a",
            "h".into(),
            BattleActionKind::Skill,
            None,
            Some("second_wind".to_string()),
            None,
        );
        assert!(res.is_err(), "level-1 Second Wind must be rejected");
    }

    #[test]
    fn high_dodge_target_avoids_some_hits() {
        let b = balance();
        // A fast monster hammers a dodgy, high-HP player; over many swings the
        // player's 35% dodge whiffs some of them (a `dodge` status, 0 HP loss).
        let mut dodgy = player("a", 1); // slow so it never acts; just soaks hits
        dodgy.dodge = 0.35;
        dodgy.hp = 100_000;
        dodgy.max_hp = 100_000;
        let mut battle = Battle::new(
            "b1".into(),
            EncounterClass::Standard,
            vec![dodgy],
            vec![monster("m", 1000, 400)], // fast attacker
            &b,
            7,
        );
        let mut dodges = 0;
        for _ in 0..300 {
            for ev in battle.tick() {
                if let Event::Resolved(r) = ev {
                    if r.effects.iter().any(|e| e.status.as_deref() == Some("dodge")) {
                        dodges += 1;
                    }
                }
            }
        }
        assert!(dodges > 0, "a 35%-dodge target should whiff at least one attack");
    }

    #[test]
    fn elixir_item_fully_heals() {
        // Full heal from 18 → 40 (gain 22).
        let eff = wounded_heal(None, Some("elixir"));
        assert_eq!(eff.kind, EffectKind::Heal);
        assert_eq!(eff.amount, Some(22));
        assert_eq!(eff.hp_after, 40);
    }

    #[test]
    fn timeout_triggers_auto_defend() {
        let b = balance();
        // timeout_ticks = 15000/100 = 150.
        let mut battle = Battle::new(
            "b1".into(),
            EncounterClass::Standard,
            vec![player("a", 400)],
            vec![monster("m", 100000, 1)],
            &b,
            7,
        );
        let mut auto_defend_seen = false;
        for _ in 0..200 {
            for ev in battle.tick() {
                if let Event::Resolved(r) = ev {
                    if r.auto && r.action == BattleActionKind::Defend && r.actor_id == "a" {
                        auto_defend_seen = true;
                    }
                }
            }
            if auto_defend_seen {
                break;
            }
        }
        assert!(auto_defend_seen, "AFK player should auto-defend after 15s");
    }

    #[test]
    fn duplicate_action_id_rejected() {
        let b = balance();
        let mut battle = Battle::new(
            "b1".into(),
            EncounterClass::Standard,
            vec![player("a", 400)],
            vec![monster("m", 1000, 1)],
            &b,
            7,
        );
            battle.skip_opening();
        // speed 400 / 5200 ≈ 0.077 per tick → full by tick 14 (float accumulation
        // lands tick-13's gauge a hair under 1.0).
        for _ in 0..14 {
            battle.tick();
        }
        let first = battle.submit(
            "a",
            "dup".into(),
            BattleActionKind::Attack,
            Some(vec!["m".into()]),
            None,
            None,
        );
        assert!(first.is_ok(), "first submit should resolve: {first:?}");
        // Re-ready and resubmit the same action_id (dup is rejected before the
        // gauge check, so it fails regardless of gauge state).
        for _ in 0..12 {
            battle.tick();
        }
        let second = battle.submit(
            "a",
            "dup".into(),
            BattleActionKind::Attack,
            Some(vec!["m".into()]),
            None,
            None,
        );
        assert_eq!(second, Err(Reject::DuplicateAction));
    }

    /// A combatant's gauge and wire statuses, read off the authoritative snapshot.
    fn gauge_of(battle: &Battle, cid: &str) -> f64 {
        battle.gauge_state().into_iter().find(|(id, ..)| id == cid).unwrap().1
    }
    fn statuses_of(battle: &Battle, cid: &str) -> Vec<String> {
        battle.gauge_state().into_iter().find(|(id, ..)| id == cid).unwrap().3
    }

    /// A player fighter at a chosen level (so level-gated skills are unlocked).
    fn classed(mut f: Fighter, class: &str) -> Fighter {
        f.class_key = class.into();
        f
    }

    /// DG-25: a hero casts its own class's kit and nothing else, whatever a patched client
    /// sends. Refused in `precheck`, so a refusal moves nothing and the turn comes back.
    #[test]
    fn a_hero_is_refused_every_skill_but_its_own_classes() {
        let b = balance();
        for class in meld_proto::skills::all_classes() {
            if class == "psyker" {
                continue;
            }
            let mut hero = classed(leveled_player("h", 10, 255), &class);
            hero.adrenaline_max = 100;
            hero.adrenaline = 100;
            let battle = Battle::new(
                "b".into(),
                EncounterClass::Standard,
                vec![hero],
                vec![monster("m", 500, 1)],
                &b,
                7,
            );
            for skill in meld_proto::skills::SKILLS {
                let refused = matches!(
                    battle.precheck(0, BattleActionKind::Skill, Some(skill.key), None, Some("m")),
                    Err(Reject::ValidationError("not this hero's skill"))
                );
                assert_eq!(refused, skill.class != class, "a {class} casting {}", skill.key);
            }
        }
    }

    fn leveled_player(id: &str, speed: i32, level: i32) -> Fighter {
        let mut f = player(id, speed);
        f.level = level;
        f
    }

    /// Backstab (Shifter) pierces most of the target's armour, so against a heavily
    /// armoured creature it lands far more than a plain attack that the armour eats.
    #[test]
    fn shifter_backstab_pierces_armour() {
        let b = balance();
        // atk 12 (the `player` helper) vs def 10. Plain: max(1, 12−10)=2. Backstab:
        // atk×1.5=18 minus def cut to 25% → 18−round(2.5)=15.
        let dmg = |skill: Option<&str>| -> i32 {
            let mut battle = Battle::new(
                "b".into(),
                EncounterClass::Standard,
                vec![classed(player("s", 400), "shifter")],
                vec![monster_def("m", 200, 1, 10)],
                &b,
                7,
            );
            tick_to_ready(&mut battle, "s");
            let action = if skill.is_some() { BattleActionKind::Skill } else { BattleActionKind::Attack };
            battle
                .submit("s", "a1".into(), action, Some(vec!["m".into()]), skill.map(String::from), None)
                .unwrap();
            200 - player_hp(&battle, "m")
        };
        // atk 12 vs def 10 leaves 2, but armour can never eat a whole blow — the
        // mitigation floor (25% of the attack) lands 3 instead.
        assert_eq!(dmg(None), 3, "a plain attack is mostly eaten by def 10");
        assert_eq!(dmg(Some("backstab")), 15, "Backstab pierces most of the armour");
        assert!(
            dmg(Some("backstab")) > dmg(None) * 4,
            "piercing armour should still be worth doing"
        );
    }

    /// Flicker (Shifter) grants Evasion — a dodge bonus surfaced on the wire that
    /// then decays a fixed step at the start of the Shifter's next turn.
    #[test]
    fn shifter_flicker_grants_and_decays_evasion() {
        let b = balance();
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![leveled_player("s", 400, meld_proto::skills::unlock_level("flicker"))],
            vec![monster("m", 500, 1)], // slow, harmless punching bag
            &b,
            7,
        );
        let at = battle.idx("s").unwrap();
        battle.fighters[at].class_key = "shifter".into();
        tick_to_ready(&mut battle, "s");
        battle
            .submit("s", "a1".into(), BattleActionKind::Skill, None, Some("flicker".into()), None)
            .unwrap();
        // shifter_flicker_evasion = 0.4 → "evasion:40".
        assert!(
            statuses_of(&battle, "s").iter().any(|x| x == "evasion:40"),
            "Flicker grants 40% evasion: {:?}",
            statuses_of(&battle, "s")
        );
        // Next turn's start-of-turn upkeep decays it by 0.15 → 0.25 before the action.
        tick_to_ready(&mut battle, "s");
        battle
            .submit("s", "a2".into(), BattleActionKind::Defend, None, None, None)
            .unwrap();
        assert!(
            statuses_of(&battle, "s").iter().any(|x| x == "evasion:25"),
            "evasion decays to 25%: {:?}",
            statuses_of(&battle, "s")
        );
    }

    #[test]
    fn a_shifter_s_two_blades_add_up_to_one_blow() {
        for skill in [None, Some("backstab"), Some("ransack"), Some("mug"), Some("assassinate"), Some("grand_larceny")] {
            let hits = |twin: bool| -> (Vec<(Id, i32)>, usize) {
                let mut s = leveled_player("s", 400, 100);
                s.class_key = "shifter".into();
                s.dex = -100;
                s.twin = twin;
                let foes = (0..2).map(|i| monster(&format!("m{i}"), 100_000, 1)).collect();
                let mut b = Battle::new("b".into(), EncounterClass::Standard, vec![s], foes, &balance(), 7);
                b.skip_opening();
                b.crit_chance_base = 0.0;
                let at = b.idx("s").unwrap();
                (b.fighters[at].gauge, b.fighters[at].awaiting) = (1.0, true);
                let kind = if skill.is_some() { BattleActionKind::Skill } else { BattleActionKind::Attack };
                let ev = b.submit("s", "a".into(), kind, Some(vec!["m0".into()]), skill.map(str::to_string), None).unwrap();
                let res = ev.iter().find_map(|e| match e { Event::Resolved(r) => Some(r), _ => None }).unwrap();
                let dealt = res.effects.iter().filter(|e| e.kind == EffectKind::Damage);
                let marks = res.effects.iter().filter(|e| e.status.as_deref() == Some(OTHER_HAND)).count();
                (dealt.map(|e| (e.target_id.clone(), e.amount.unwrap())).collect(), marks)
            };
            let ((one, none), (two, marks)) = (hits(false), hits(true));
            assert_eq!((none, marks, two.len()), (0, 1, one.len() * 2), "{skill:?}");
            for (who, whole) in one {
                let halves: Vec<i32> = two.iter().filter(|(t, _)| *t == who).map(|(_, n)| *n).collect();
                assert_eq!(halves.iter().sum::<i32>(), whole, "{skill:?}");
                assert!(halves[0] - halves[1] <= 1 && halves[1] > 0, "{skill:?} {halves:?}");
            }
        }
    }

    #[test]
    fn both_blades_share_a_combo_the_first_sets_off() {
        let dealt = |twin: bool| {
            let mut s = leveled_player("s", 400, 100);
            (s.class_key, s.twin, s.atk) = ("shifter".into(), twin, 200);
            let mut b = Battle::new("b".into(), EncounterClass::Standard, vec![s], vec![monster("m", 100_000, 1)], &balance(), 7);
            b.skip_opening();
            let m = b.idx("m").unwrap();
            b.active_skill = Some("snare".into());
            let _ = b.apply_damage(m, 1);
            b.active_skill = None;
            let (at, before) = (b.idx("s").unwrap(), b.fighters[m].hp);
            (b.fighters[at].gauge, b.fighters[at].awaiting) = (1.0, true);
            b.submit("s", "a".into(), BattleActionKind::Skill, Some(vec!["m".into()]), Some("backstab".into()), None).unwrap();
            assert!(b.other_hand_combo.is_none());
            before - b.fighters[m].hp
        };
        assert!((dealt(false) - dealt(true)).abs() <= 1, "{} and {}", dealt(false), dealt(true));
    }

    /// Ransack (Shifter) both damages and drains the surviving target's ATB gauge.
    #[test]
    fn shifter_ransack_drains_enemy_gauge() {
        let b = balance();
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![leveled_player("s", 400, meld_proto::skills::unlock_level("ransack"))],
            vec![monster("m", 500, 1)],
            &b,
            7,
        );
        let at = battle.idx("s").unwrap();
        battle.fighters[at].class_key = "shifter".into();
        tick_to_ready(&mut battle, "s");
        // Seed the monster with a partial gauge so the drain is observable.
        let mi = battle.fighters.iter().position(|f| f.combatant_id == "m").unwrap();
        battle.fighters[mi].gauge = 0.6;
        battle
            .submit("s", "a1".into(), BattleActionKind::Skill, Some(vec!["m".into()]), Some("ransack".into()), None)
            .unwrap();
        // shifter_ransack_drain = 0.35 → 0.6 − 0.35 = 0.25.
        assert!((gauge_of(&battle, "m") - 0.25).abs() < 1e-9, "Ransack drains the gauge to 0.25");
        assert!(player_hp(&battle, "m") < 500, "Ransack also deals damage");
    }

    /// A Hunter that cannot afford the row it pressed keeps its turn, its `action_id`, and
    /// its skin — and can act again immediately.
    ///
    /// ⚠️ THIS IS THE "SECOND WIND LOCKS THE HERO OUT" BUG. `submit` recorded the
    /// `action_id` and ran `start_of_turn` BEFORE resolving, then bailed on the rejection
    /// and threw those events away. So one refused press: ticked the hero's poison and
    /// decayed its Barrier with nobody told (client HP silently wrong), burned the
    /// `action_id` so re-sending the same order came back `DuplicateAction`, and left the
    /// hero `awaiting` on a full gauge — which the client had already dropped from `ready`,
    /// so it could not be commanded until the 15 s auto-defend spent its turn. Second Wind
    /// is the row that exposed it because it is the one you reach for when a hero is HURT,
    /// which is exactly when it has been taking hits instead of landing them and has no
    /// Adrenaline banked.
    #[test]
    fn a_refused_hunter_skill_costs_the_hero_nothing_and_keeps_its_turn() {
        let b = balance();
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            // Level 5 = Second Wind is unlocked, so the ONLY thing wrong is the cost.
            vec![hunter("h", 400, 5)],
            vec![monster("m", 5000, 1)],
            &b,
            7,
        );
        tick_to_ready(&mut battle, "h");
        // Poison and a Barrier, so "the refusal ran the start-of-turn upkeep" is visible.
        battle.fighters[0].timed_statuses.push(("poison".into(), u64::MAX));
        battle.fighters[0].barrier = 20;
        battle.fighters[0].adrenaline = 0; // one Adrenaline short of everything
        let hp = battle.fighters[0].hp;
        let barrier = battle.fighters[0].barrier;

        let err = battle
            .submit(
                "h",
                "sw1".into(),
                BattleActionKind::Skill,
                None,
                Some("second_wind".into()),
                None,
            )
            .expect_err("0 Adrenaline cannot pay for Second Wind");
        assert!(matches!(err, Reject::ValidationError("not enough adrenaline")));

        // Nothing was spent: not HP, not the Barrier, not the turn.
        assert_eq!(battle.fighters[0].hp, hp, "a refusal ticked the hero's poison");
        assert_eq!(battle.fighters[0].barrier, barrier, "a refusal decayed the hero's Barrier");
        assert!(
            battle.awaiting_turn("h"),
            "a refused action ate the hero's turn - it is uncommandable until the auto-act"
        );
        // And the SAME action_id is still usable, so the client's retry is not a duplicate.
        battle.fighters[0].adrenaline = b.battle.hunter_adrenaline_max;
        battle
            .submit(
                "h",
                "sw1".into(),
                BattleActionKind::Skill,
                None,
                Some("second_wind".into()),
                None,
            )
            .expect("the retry of a refused order is not a duplicate");
    }

    /// Pressing it a dozen times is not a dozen poison ticks. The per-press cost above is
    /// what makes a locked-out hero WORSE the more the player tries to un-stick it — which
    /// is exactly what a player does when a button appears to do nothing.
    #[test]
    fn refusals_do_not_accumulate_damage() {
        let b = balance();
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![hunter("h", 400, 5)],
            vec![monster("m", 5000, 1)],
            &b,
            7,
        );
        tick_to_ready(&mut battle, "h");
        battle.fighters[0].timed_statuses.push(("poison".into(), u64::MAX));
        battle.fighters[0].adrenaline = 0;
        let hp = battle.fighters[0].hp;
        for n in 0..12 {
            let _ = battle.submit(
                "h",
                format!("sw{n}"),
                BattleActionKind::Skill,
                None,
                Some("second_wind".into()),
                None,
            );
        }
        assert_eq!(battle.fighters[0].hp, hp, "12 refusals cost the hero 12 poison ticks");
        assert!(battle.awaiting_turn("h"), "the hero still owns its turn");
    }

    /// A skill the hero has not learned is refused the same free way — the case AUTOPLAY
    /// hit, since it bypasses the menu's greying entirely and used its own stale unlock
    /// table (`second_wind` at 2, really 5).
    #[test]
    fn a_locked_skill_is_refused_without_costing_the_turn() {
        let b = balance();
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![hunter("h", 400, 2)], // Second Wind unlocks at 5
            vec![monster("m", 5000, 1)],
            &b,
            7,
        );
        tick_to_ready(&mut battle, "h");
        battle.fighters[0].adrenaline = b.battle.hunter_adrenaline_max;
        battle.fighters[0].barrier = 20;
        let err = battle
            .submit("h", "x".into(), BattleActionKind::Skill, None, Some("second_wind".into()), None)
            .expect_err("level 2 has not learned Second Wind");
        assert!(matches!(err, Reject::ValidationError("skill not unlocked at this level")));
        assert_eq!(battle.fighters[0].barrier, 20, "a locked skill decayed the hero's Barrier");
        assert!(battle.awaiting_turn("h"), "a locked skill ate the hero's turn");
    }

    /// One table for what a Hunter row costs. The precheck refuses on it before anything
    /// moves and the resolver charges on it — two copies means a precheck that waves an
    /// action through for the resolver to refuse, which is the turn-eating case again.
    #[test]
    fn the_precheck_and_the_resolver_price_a_hunter_row_the_same() {
        let b = balance();
        let battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![hunter("h", 400, 255)],
            vec![monster("m", 5000, 1)],
            &b,
            7,
        );
        for d in meld_proto::skills::skills_for_class("hunter") {
            let cost = battle
                .hunter_skill_cost(d.key)
                .unwrap_or_else(|| panic!("{} has no Adrenaline price", d.key));
            assert!(cost > 0, "{} is free", d.key);
            // The client greys rows against `meld_run`'s table; it must be the same number.
            assert_eq!(
                Some(cost),
                meld_run_adrenaline_cost(d.key, &b),
                "{}: the engine and the client disagree about the price",
                d.key
            );
        }
    }

    /// `meld-battle` cannot depend on `meld-run` (it is the layer below), so the client's
    /// table is mirrored here and held to the engine's by the test above. A divergence is a
    /// row the menu shows as affordable and the engine refuses.
    fn meld_run_adrenaline_cost(key: &str, b: &Balance) -> Option<i32> {
        let bt = &b.battle;
        match key {
            "power_strike" | "crushing_blow" => Some(bt.hunter_power_strike_cost),
            "second_wind" | "iron_lung" => Some(bt.hunter_second_wind_cost),
            "snare" | "pin_the_prey" => Some(bt.hunter_snare_cost),
            "frenzy" | "apex_predator" => Some(bt.hunter_frenzy_cost),
            _ => None,
        }
    }

    /// A Hunter fighter at `level` with an Adrenaline pool, for the refusal tests.
    fn hunter(id: &str, speed: i32, level: i32) -> Fighter {
        let b = balance();
        let mut f = leveled_player(id, speed, level);
        f.class_key = "hunter".into();
        f.adrenaline_max = b.battle.hunter_adrenaline_max;
        f
    }

    /// A Explorer fighter with a banked Adrenaline pool, for the kit tests.
    fn explorer(id: &str, speed: i32, level: i32) -> Fighter {
        let b = balance();
        let mut f = leveled_player(id, speed, level);
        f.class_key = "explorer".into();
        f.adrenaline_max = b.battle.hunter_adrenaline_max;
        f
    }

    /// The Explorer banks Adrenaline on each basic attack, capped at its max, and
    /// surfaces the running total on the wire.
    #[test]
    fn explorer_banks_adrenaline_on_basic_attacks() {
        let b = balance();
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![explorer("h", 400, 1)],
            vec![monster("m", 5000, 1)],
            &b,
            7,
        );
        // Two attacks → 2 × hunter_adrenaline_per_attack (25) = 50.
        for n in 1..=2 {
            tick_to_ready(&mut battle, "h");
            battle
                .submit("h", format!("a{n}"), BattleActionKind::Attack, Some(vec!["m".into()]), None, None)
                .unwrap();
        }
        assert!(
            statuses_of(&battle, "h").iter().any(|x| x == "adrenaline:50"),
            "two attacks bank 50 Adrenaline: {:?}",
            statuses_of(&battle, "h")
        );
    }

    #[test]
    fn basic_attacks_can_crit_for_extra_damage() {
        let b = balance();
        let (mut saw_crit, mut base_dmg, mut crit_dmg) = (false, None, None);
        // Hammer a huge dummy across seeds; a crit tags the Damage effect + hits harder.
        'outer: for seed in 0..40u64 {
            let mut battle = Battle::new(
                "b".into(),
                EncounterClass::Standard,
                vec![explorer("h", 400, 5)],
                vec![monster("m", 1_000_000, 1)],
                &b,
                seed,
            );
            for n in 0..30 {
                tick_to_ready(&mut battle, "h");
                let events = battle
                    .submit("h", format!("a{seed}_{n}"), BattleActionKind::Attack, Some(vec!["m".into()]), None, None)
                    .unwrap();
                for r in events.iter().filter_map(|ev| match ev {
                    Event::Resolved(r) => Some(r),
                    _ => None,
                }) {
                    for eff in r.effects.iter().filter(|e| matches!(e.kind, EffectKind::Damage)) {
                        if eff.status.as_deref() == Some("crit") {
                            saw_crit = true;
                            crit_dmg = eff.amount;
                        } else {
                            base_dmg = eff.amount;
                        }
                    }
                }
                if saw_crit && base_dmg.is_some() {
                    break 'outer;
                }
            }
        }
        assert!(saw_crit, "crits fire across many attacks");
        if let (Some(bd), Some(cd)) = (base_dmg, crit_dmg) {
            assert!(cd > bd, "a crit ({cd}) hits harder than a normal blow ({bd})");
        }
    }

    /// A Explorer skill is rejected until enough Adrenaline is banked, then spends it.
    #[test]
    fn explorer_power_strike_spends_banked_adrenaline() {
        let b = balance();
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![hunter("h", 400, 1)],
            vec![monster_def("m", 5000, 1, 4)],
            &b,
            7,
        );
        // With 0 Adrenaline, Power Strike (cost 40) is rejected.
        tick_to_ready(&mut battle, "h");
        let early = battle.submit(
            "h", "x".into(), BattleActionKind::Skill, Some(vec!["m".into()]), Some("power_strike".into()), None,
        );
        assert!(early.is_err(), "no Adrenaline → Power Strike rejected");
        // Bank enough: two attacks (50 ≥ 40). The rejected submit didn't consume the
        // turn, so the hero is still ready for this first attack.
        for n in 1..=2 {
            battle
                .submit("h", format!("a{n}"), BattleActionKind::Attack, Some(vec!["m".into()]), None, None)
                .unwrap();
            tick_to_ready(&mut battle, "h");
        }
        let hp_before = player_hp(&battle, "m");
        battle
            .submit("h", "ps".into(), BattleActionKind::Skill, Some(vec!["m".into()]), Some("power_strike".into()), None)
            .unwrap();
        // 50 − 40 = 10 Adrenaline remains, and Power Strike (atk 12 × 1.75 = 21 − def 4
        // = 17) hits far harder than a basic attack (12 − 4 = 8).
        assert!(
            statuses_of(&battle, "h").iter().any(|x| x == "adrenaline:10"),
            "Power Strike spent 40: {:?}",
            statuses_of(&battle, "h")
        );
        assert_eq!(hp_before - player_hp(&battle, "m"), 17, "Power Strike lands atk×1.75 − def");
    }

    /// Phoenix Guard Swell Strike hits hard and staggers (drains the target's gauge).
    #[test]
    fn a_silvered_strike_hits_and_staggers() {
        let b = balance();
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![classed(player("k", 400), "phoenix_guard")], // atk 12
            vec![monster_def("m", 500, 1, 4)],
            &b,
            7,
        );
        tick_to_ready(&mut battle, "k");
        let mi = battle.fighters.iter().position(|f| f.combatant_id == "m").unwrap();
        battle.fighters[mi].gauge = 0.5;
        let hp0 = player_hp(&battle, "m");
        battle
            .submit("k", "a1".into(), BattleActionKind::Skill, Some(vec!["m".into()]), Some("silvered_strike".into()), None)
            .unwrap();
        // atk 12 × 1.4 = 16.8 → 17, − def 4 = 13.
        assert_eq!(hp0 - player_hp(&battle, "m"), 13, "Swell Strike lands atk×1.4 − def");
        // phoenix_guard_swell_drain = 0.3 → 0.5 − 0.3 = 0.2.
        assert!((gauge_of(&battle, "m") - 0.2).abs() < 1e-9, "Swell Strike drains the gauge");
    }

    #[test]
    fn the_rite_of_rest_grants_barrier() {
        let b = balance();
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![leveled_player("k", 400, meld_proto::skills::unlock_level("rite_of_rest"))], // max_hp 40
            vec![monster("m", 500, 1)],
            &b,
            7,
        );
        let at = battle.idx("k").unwrap();
        battle.fighters[at].class_key = "phoenix_guard".into();
        tick_to_ready(&mut battle, "k");
        battle
            .submit("k", "a1".into(), BattleActionKind::Skill, None, Some("rite_of_rest".into()), None)
            .unwrap();
        assert!(
            statuses_of(&battle, "k").iter().any(|x| *x == format!("barrier:{}", b.battle.phoenix_guard_root_plates)),
            "Root grants plates: {:?}",
            statuses_of(&battle, "k")
        );
    }

    /// Phoenix Guard Kinetic Shock fully resets the target's ATB gauge (hard stagger).
    #[test]
    fn holy_censure_zeroes_the_gauge() {
        let b = balance();
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            // Holy Censure sits at level 9 on the squares ladder.
            vec![leveled_player("k", 400, meld_proto::skills::unlock_level("holy_censure"))],
            vec![monster("m", 500, 1)],
            &b,
            7,
        );
        let at = battle.idx("k").unwrap();
        battle.fighters[at].class_key = "phoenix_guard".into();
        tick_to_ready(&mut battle, "k");
        let mi = battle.fighters.iter().position(|f| f.combatant_id == "m").unwrap();
        battle.fighters[mi].gauge = 0.9;
        battle
            .submit("k", "a1".into(), BattleActionKind::Skill, Some(vec!["m".into()]), Some("holy_censure".into()), None)
            .unwrap();
        assert_eq!(gauge_of(&battle, "m"), 0.0, "Holy Censure zeroes the gauge");
        assert!(player_hp(&battle, "m") < 500, "Holy Censure also deals damage");
    }

    /// Purging Light strikes every living enemy at once.
    #[test]
    fn purging_light_hits_all_enemies() {
        let b = balance();
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            // Purging Light sits at level 16.
            vec![leveled_player("k", 400, meld_proto::skills::unlock_level("purging_light"))],
            vec![monster("m1", 500, 1), monster("m2", 500, 1)],
            &b,
            7,
        );
        let at = battle.idx("k").unwrap();
        battle.fighters[at].class_key = "phoenix_guard".into();
        tick_to_ready(&mut battle, "k");
        battle
            .submit("k", "a1".into(), BattleActionKind::Skill, None, Some("purging_light".into()), None)
            .unwrap();
        assert!(player_hp(&battle, "m1") < 500, "Toll hit the first enemy");
        assert!(player_hp(&battle, "m2") < 500, "Toll hit the second enemy too");
    }

    // ------------------------------------------------ Creature AI spec §2 ---

    /// An instant ability (weight ≫ basic) with all effect kinds observable:
    /// the monster's turn resolves as an auto Skill carrying the callout.
    fn spec_ability(telegraph: i32, effects: Vec<meld_proto::abilities::AbilityEffect>) -> MonsterAbility {
        MonsterAbility {
            form: None,
            tell: None,
            ability_kind: "test_blast".into(),
            callout_text: "Test Blast!".into(),
            weight: 100_000, // overwhelms basic_attack_weight in the roll
            cooldown_ticks: 0,
            telegraph_ticks: telegraph,
            when: None,
            min_level: 1,
            effects: vec![],
        }
        .tap_effects(effects)
    }
    trait Tap {
        fn tap_effects(self, e: Vec<meld_proto::abilities::AbilityEffect>) -> Self;
    }
    impl Tap for MonsterAbility {
        fn tap_effects(mut self, e: Vec<meld_proto::abilities::AbilityEffect>) -> Self {
            self.effects = e;
            self
        }
    }
    fn dmg_effect(coeff: f64, ty: DamageType) -> meld_proto::abilities::AbilityEffect {
        meld_proto::abilities::AbilityEffect {
            effect_kind: AbilityEffectKind::Damage,
            scaling_base: Some(ScalingBase::Attack),
            coefficient: Some(coeff),
            damage_type: Some(ty),
            target: AbilityTarget::SingleEnemy,
            status_name: None,
            duration_ticks: None,
            steal_target_kind: None,
        }
    }

    /// Run ticks until the monster acts; return (callouts, resolutions).
    fn run_until_monster_acts(battle: &mut Battle, max_ticks: usize) -> (Vec<Event>, Vec<Resolution>) {
        let mut all = Vec::new();
        let mut resolutions = Vec::new();
        for _ in 0..max_ticks {
            for ev in battle.tick() {
                match &ev {
                    Event::Resolved(r) if r.actor_id.starts_with('m') => {
                        resolutions.push(r.clone());
                    }
                    _ => {}
                }
                all.push(ev);
            }
            if !resolutions.is_empty() {
                return (all, resolutions);
            }
        }
        (all, resolutions)
    }

    /// A pool with one wide row and one single-target row, both plainly available. The
    /// AUTHORED rarity puts the wide one rarest, which is the shape five of the ten authored
    /// boss kits actually have — and the shape that breaks if the bias is applied to the pool
    /// instead of to the roll.
    fn wide_and_single_pool() -> Vec<MonsterAbility> {
        let row = |kind: &str, weight: i32, target: meld_proto::abilities::AbilityTarget| {
            MonsterAbility {
                form: None,
                tell: None,
                ability_kind: kind.into(),
                callout_text: format!("{kind}!"),
                weight,
                cooldown_ticks: 40,
                telegraph_ticks: 0,
                when: None,
                min_level: 1,
                effects: vec![meld_proto::abilities::AbilityEffect {
                    effect_kind: meld_proto::abilities::AbilityEffectKind::Damage,
                    scaling_base: Some(meld_proto::abilities::ScalingBase::Attack),
                    coefficient: Some(0.5),
                    damage_type: Some(DamageType::Blunt),
                    target,
                    status_name: None,
                    duration_ticks: None,
                    steal_target_kind: None,
                }],
            }
        };
        vec![
            row("wide_sweep", 1, meld_proto::abilities::AbilityTarget::AllEnemies),
            row("single_poke", 2, meld_proto::abilities::AbilityTarget::SingleEnemy),
        ]
    }

    /// FS-4: a raid boss rolls its PARTY-WIDE half oftener, because that is the only half of
    /// its output that does not dilute as the crowd grows — a single-target blow is divided by
    /// however many heroes turned up and an all-enemy one is divided by nothing. Without it a
    /// boss sized for four parties is a longer fight and an *easier* one per hero.
    #[test]
    fn a_raid_boss_rolls_its_wide_half_oftener() {
        let b = Balance::load_default().unwrap();
        let wide_share = |parties: u8| {
            let mut boss = monster("m", 1_000_000, 400);
            boss.abilities = wide_and_single_pool();
            boss.raid_parties = parties;
            // Heroes that outlast the sample: the question is what the boss CHOOSES over many
            // turns, and a party that dies at turn ten answers it with noise.
            let bystander = |id: &str| {
                Fighter::new(
                    id.to_string(),
                    CombatantKind::Player,
                    Some(format!("p-{id}")),
                    None,
                    1,
                    10_000_000,
                    1,
                    0,
                    1,
                )
            };
            let mut battle = Battle::new(
                "b".into(),
                EncounterClass::Gatekeeper,
                vec![bystander("h1"), bystander("h2")],
                vec![boss],
                &b,
                7,
            );
            let (mut wide, mut total) = (0u32, 0u32);
            for _ in 0..40_000 {
                if battle.is_over() {
                    break;
                }
                for ev in battle.tick() {
                    if let Event::Resolved(r) = ev {
                        if r.actor_id != "m" {
                            continue;
                        }
                        total += 1;
                        let hit: std::collections::HashSet<&String> =
                            r.effects.iter().map(|e| &e.target_id).collect();
                        if hit.len() >= 2 {
                            wide += 1;
                        }
                    }
                }
            }
            assert!(total > 50, "{parties} parties gave only {total} turns to read");
            f64::from(wide) / f64::from(total)
        };
        let (one, four) = (wide_share(1), wide_share(4));
        assert!(
            four > one,
            "a four-party boss goes wide {:.1}% of the time and a one-party boss {:.1}% - the \
             raid tier is a health bar and a word",
            four * 100.0,
            one * 100.0
        );
    }

    /// ⚠️ THE CROSSING THIS GUARDS. `signature_ability` reads the pool's weights as *rarity*
    /// to pick the rebuke, so a raid tier that scaled those weights in place would change what
    /// counts as a boss's signature — and change it in the worst direction, since the rows a
    /// raid tier makes common are exactly the wide capstones. Measured on the authored roster
    /// at the time: five of ten bosses had their rebuke downgraded from their apocalypse
    /// (THE HYMN OF NOTHING, THE DEPTHS RECLAIM, IRONMAW RAMPAGE, COLLAPSING SORROW, ASHFALL
    /// APOCALYPSE) to a small single-target poke, so a Worldbreaker answered an interruption
    /// more weakly than the ordinary version of itself.
    ///
    /// The bias therefore lives on the ROLL and the pool stays authored content. A raid tier
    /// changes how often you see an ability, never what counts as its signature.
    #[test]
    fn a_raid_tier_never_changes_what_a_bosss_signature_is() {
        let b = Balance::load_default().unwrap();
        let signature_of = |parties: u8| {
            let mut boss = monster("m", 1000, 100);
            boss.abilities = wide_and_single_pool();
            boss.raid_parties = parties;
            let battle = Battle::new(
                "b".into(),
                EncounterClass::Gatekeeper,
                vec![player("h1", 100)],
                vec![boss],
                &b,
                7,
            );
            let i = battle.idx("m").expect("the boss is in the fight");
            let idx = battle.signature_ability(i).expect("a non-empty kit has a signature");
            battle.fighters[i].abilities[idx].ability_kind.clone()
        };
        assert_eq!(
            signature_of(1), "wide_sweep",
            "the rarest authored row is the signature"
        );
        for parties in 2..=meld_proto::warbands::max_parties() {
            assert_eq!(
                signature_of(parties), "wide_sweep",
                "{parties} parties changed the boss's signature - the bias reached the pool"
            );
        }
    }

    /// A raid-shortened cooldown may never dip below its own telegraph: a shout has to keep
    /// meaning something, and an ability ready again before the last cast has landed would
    /// announce itself into a fight that never sees it arrive.
    #[test]
    fn a_raid_shortened_cooldown_never_undercuts_its_own_telegraph() {
        let mut b = Balance::load_default().unwrap();
        // Far past anything tunable, to prove the floor rather than the current numbers.
        b.encounters.raid_wide_cooldown_per_party = 500.0;
        let mut boss = monster("m", 1_000_000, 400);
        boss.abilities = wide_and_single_pool();
        boss.abilities[0].telegraph_ticks = 20;
        boss.abilities[0].cooldown_ticks = 200;
        boss.raid_parties = 4;
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Gatekeeper,
            vec![player("h1", 1), player("h2", 1)],
            vec![boss],
            &b,
            7,
        );
        let i = battle.idx("m").expect("the boss is in the fight");
        // Drive it until the wide row has been committed at least once, then read back when
        // the engine says it may be used again.
        for _ in 0..40_000 {
            if battle.is_over() {
                break;
            }
            battle.tick();
            if let Some(ready_at) = battle.fighters[i].ability_ready_at.get(&0).copied() {
                assert!(
                    ready_at >= battle.tick_count(),
                    "the wide row was ready again before its own telegraph landed"
                );
                if ready_at > battle.tick_count() {
                    return;
                }
            }
        }
        panic!("the wide row never came up to check");
    }

    #[test]
    fn weighted_ai_picks_the_heavy_ability_and_shouts_its_callout() {
        let b = balance();
        let mut m = monster("m1", 500, 300);
        m.abilities = vec![spec_ability(0, vec![dmg_effect(1.0, DamageType::Slash)])];
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("a", 1)], // slow player: never acts first
            vec![m],
            &b,
            42,
        );
        let (_, resolutions) = run_until_monster_acts(&mut battle, 50);
        let res = resolutions.first().expect("monster acted");
        assert_eq!(res.action, BattleActionKind::Skill);
        assert!(res.auto);
        assert_eq!(res.callout_text.as_deref(), Some("Test Blast!"));
        assert_eq!(res.ability.as_deref(), Some("test_blast"));
        assert!(res
            .effects
            .iter()
            .any(|e| matches!(e.kind, EffectKind::Damage) && e.amount.unwrap_or(0) > 0));
    }

    #[test]
    fn a_hero_drained_while_it_waits_for_its_order_gets_its_turn_back() {
        let b = balance();
        let mut m = monster("m1", 5000, 300);
        let drain = meld_proto::abilities::AbilityEffect {
            effect_kind: AbilityEffectKind::AtbManipulation,
            ..dmg_effect(-0.3, DamageType::Mind)
        };
        m.abilities = vec![spec_ability(0, vec![drain])];
        m.abilities[0].cooldown_ticks = 10_000;
        let mut battle =
            Battle::new("b".into(), EncounterClass::Standard, vec![player("a", 100)], vec![m], &b, 42);
        battle.skip_opening();
        battle.fighters[0].gauge = 1.0;
        battle.tick();
        assert!(battle.awaiting_turn("a"));
        battle.fighters[1].gauge = 1.0;
        battle.tick();
        assert!(!battle.awaiting_turn("a"), "nothing was drained");
        let back = (0..200).any(|_| {
            battle.fighters[1].gauge = 0.0;
            battle.tick();
            battle.awaiting_turn("a")
        });
        assert!(back, "it never charges again");
    }

    #[test]
    fn telegraphed_ability_shouts_first_and_lands_at_executes_at_tick() {
        let b = balance();
        let mut m = monster("m1", 500, 300);
        m.abilities = vec![spec_ability(10, vec![dmg_effect(1.0, DamageType::Blunt)])];
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("a", 1)],
            vec![m],
            &b,
            42,
        );
        let mut telegraph_at = None;
        let mut executes_at_tick = 0;
        let mut landed_at = None;
        for _ in 0..140 {
            for ev in battle.tick() {
                match ev {
                    Event::TelegraphStarted {
                        callout_text,
                        executes_at_tick: at,
                        ..
                    } => {
                        assert_eq!(callout_text, "Test Blast!");
                        telegraph_at = Some(battle.tick_count());
                        executes_at_tick = at;
                    }
                    Event::Resolved(r) if r.actor_id == "m1" => {
                        // The channeled cast carries no callout (already shouted).
                        assert_eq!(r.callout_text, None);
                        landed_at = Some(battle.tick_count());
                    }
                    _ => {}
                }
            }
            if landed_at.is_some() {
                break;
            }
        }
        let (t, l) = (telegraph_at.expect("telegraphed"), landed_at.expect("landed"));
        assert_eq!(l, executes_at_tick, "cast lands exactly at executes_at_tick");
        assert!(l >= t + 10, "channel took the full telegraph window");
        assert!(player_hp(&battle, "a") < 40, "the channeled blow landed");
    }

    #[test]
    fn a_waking_salt_is_the_only_way_back_up() {
        let b = balance();
        let mut fallen = player("down", 5);
        fallen.hp = 0;
        fallen.alive = false;
        fallen.max_hp = 100;
        let standing = player("up", 5);
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![standing, fallen],
            vec![monster("m1", 900, 1)],
            &b,
            42,
        );
        let actor = battle.idx("up").unwrap();
        let down = battle.idx("down").unwrap();

        // A salve cannot reach the dead — every other item targets the living.
        let _ = battle.resolve_item(actor, Some("bloom_salve"), Some("down"), None);
        assert!(!battle.fighters[down].alive, "a salve raised the dead");

        // A Soul Urn does, at a fraction of max HP rather than a full heal.
        let fx = battle.resolve_item(actor, Some("waking_salt"), Some("down"), None);
        assert!(battle.fighters[down].alive, "the salt did not revive");
        let want = ((100.0 * b.consumable.revive_hp_fraction).round() as i32).max(1);
        assert_eq!(battle.fighters[down].hp, want);
        assert!(
            fx.effects.iter().any(|e| e.status.as_deref() == Some("revived")),
            "the revival was not announced: {:?}",
            fx.effects
        );
    }

    #[test]
    fn a_waking_salt_with_nobody_down_is_not_wasted() {
        let b = balance();
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("a", 5)],
            vec![monster("m1", 900, 1)],
            &b,
            42,
        );
        let i = battle.idx("a").unwrap();
        let before = battle.fighters[i].hp;
        // Nobody to raise: the bottle produces no effects, so the game loop (which
        // spends the item only when the action resolves with something) has nothing
        // to charge for.
        let res = battle.resolve_item(i, Some("waking_salt"), None, None);
        assert!(res.effects.is_empty(), "{:?}", res.effects);
        assert_eq!(battle.fighters[i].hp, before);
    }





    #[test]
    fn armour_never_absorbs_a_whole_blow_so_depth_stays_dangerous() {
        let b = balance();
        let battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("p", 400)],
            vec![monster("m", 100, 1)],
            &b,
            7,
        );
        // Defence grows about +1 per hero level while creature attack grows only with
        // distance, so a levelled hero used to stop taking damage entirely: a level-25
        // hero (def 30, 292 HP) took `min_damage` from everything out to roughly
        // distance 1100 and needed 292 hits to die. The floor is what keeps depth
        // dangerous without touching hero growth or the distance curve.
        let floor = b.combat_math.damage_floor_fraction;
        for atk in [10i32, 30, 60, 120, 400] {
            // Armour far above the attack still cannot reduce the hit to nothing.
            let overwhelmed = battle.damage(atk, atk * 10, false);
            assert!(
                overwhelmed as f64 >= (atk as f64 * floor).round() - 1.0,
                "atk {atk} against heavy armour landed {overwhelmed}, below the floor"
            );
            // And armour still MATTERS: unarmoured takes more than armoured.
            assert!(
                battle.damage(atk, 0, false) > battle.damage(atk, atk * 10, false),
                "armour stopped mattering at atk {atk}"
            );
        }
        // Deeper creatures hit a fixed hero harder, monotonically — the property the
        // whole difficulty-by-distance design rests on.
        let hero_def = 30;
        let mut last = 0;
        for atk in [7i32, 12, 17, 28, 52, 109] {
            let hit = battle.damage(atk, hero_def, false);
            assert!(hit >= last, "a deeper creature hit softer: {hit} after {last}");
            last = hit;
        }
        assert!(last > 20, "the deepest creature measured still only hit for {last}");
    }
    #[test]
    fn a_theft_is_reported_for_the_server_to_settle() {
        let b = balance();
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![{
                let mut f = leveled_player("s", 400, meld_proto::skills::unlock_level("mug"));
                // A hero with a player behind it: the engine reports the theft, and
                // the server decides what came off the body (it owns the economy).
                f.player_id = Some("p1".into());
                f
            }],
            vec![monster("m", 500, 1)],
            &b,
            7,
        );
        let at = battle.idx("s").unwrap();
        battle.fighters[at].class_key = "shifter".into();
        tick_to_ready(&mut battle, "s");
        let events = battle
            .submit(
                "s",
                "a1".into(),
                BattleActionKind::Skill,
                Some(vec!["m".into()]),
                Some("mug".into()),
                None,
            )
            .unwrap();
        let pilfered = events.iter().any(|e| {
            matches!(
                e,
                Event::Pilfered { thief_player_id, victim_combatant_id }
                    if thief_player_id == "p1" && victim_combatant_id == "m"
            )
        });
        assert!(pilfered, "Mug reported no theft: {events:?}");

        // A plain attack steals nothing — only the Shifter's own kit picks pockets.
        tick_to_ready(&mut battle, "s");
        let events = battle
            .submit("s", "a2".into(), BattleActionKind::Attack, Some(vec!["m".into()]), None, None)
            .unwrap();
        assert!(!events.iter().any(|e| matches!(e, Event::Pilfered { .. })));
    }

    #[test]
    fn mug_is_steal_with_a_hit_on_the_way_past() {
        let b = balance();
        let make = |level: i32| {
            Battle::new(
                "b".into(),
                EncounterClass::Standard,
                vec![classed(leveled_player("s", 400, level), "shifter")],
                vec![monster("m", 500, 1)],
                &b,
                7,
            )
        };
        // Steal takes tempo and nothing else — the foe keeps every hit point.
        let mut early = make(meld_proto::skills::unlock_level("steal"));
        tick_to_ready(&mut early, "s");
        let mi = early.fighters.iter().position(|f| f.combatant_id == "m").unwrap();
        early.fighters[mi].gauge = 0.9;
        early
            .submit("s", "a1".into(), BattleActionKind::Skill, Some(vec!["m".into()]), Some("steal".into()), None)
            .unwrap();
        assert!(gauge_of(&early, "m") < 0.9, "Steal took no tempo");
        assert_eq!(player_hp(&early, "m"), 500, "Steal drew blood; it should not");

        // Mug takes MORE tempo and draws blood: the same ability, grown up.
        let mut late = make(meld_proto::skills::unlock_level("mug"));
        tick_to_ready(&mut late, "s");
        let mi = late.fighters.iter().position(|f| f.combatant_id == "m").unwrap();
        late.fighters[mi].gauge = 0.9;
        late.fighters[mi].dodge = 0.0;
        late
            .submit("s", "a1".into(), BattleActionKind::Skill, Some(vec!["m".into()]), Some("mug".into()), None)
            .unwrap();
        assert!(player_hp(&late, "m") < 500, "Mug did not hit");
        assert!(
            gauge_of(&late, "m") <= gauge_of(&early, "m"),
            "Mug stole less tempo than plain Steal"
        );
    }

    #[test]
    fn an_upgraded_row_hits_harder_than_the_one_it_replaced() {
        let b = balance();
        let hit = |skill: &str, level: i32| {
            let mut battle = Battle::new(
                "b".into(),
                EncounterClass::Standard,
                vec![hunter("h", 400, level)],
                vec![monster("m", 4000, 1)],
                &b,
                7,
            );
            let hi = battle.fighters.iter().position(|f| f.combatant_id == "h").unwrap();
            battle.fighters[hi].adrenaline = 100;
            let mi = battle.fighters.iter().position(|f| f.combatant_id == "m").unwrap();
            battle.fighters[mi].dodge = 0.0;
            tick_to_ready(&mut battle, "h");
            battle
                .submit("h", "a1".into(), BattleActionKind::Skill, Some(vec!["m".into()]), Some(skill.into()), None)
                .unwrap();
            4000 - player_hp(&battle, "m")
        };
        // Crushing Blow replaces Power Strike, and must actually be an upgrade.
        assert!(
            hit("crushing_blow", meld_proto::skills::unlock_level("crushing_blow")) > hit("power_strike", 1),
            "Crushing Blow is not an upgrade on Power Strike"
        );
        // Apex Predator replaces Frenzy the same way — measured on ONE target, since
        // its whole point is that it also reaches the rest of the pack.
        assert!(
            hit("apex_predator", meld_proto::skills::unlock_level("apex_predator"))
                > hit("power_strike", 1),
            "Apex Predator is not an upgrade"
        );
    }

    #[test]
    fn a_casters_deep_kit_mends_the_whole_party_and_costs_the_caster() {
        let b = balance();
        // Eternal Bloom is the Resonant's deepest party heal: everyone whole and warded,
        // paid for out of the healer.
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![
                leveled_player("r", 400, meld_proto::skills::unlock_level("eternal_bloom")),
                leveled_player("a", 400, meld_proto::skills::unlock_level("eternal_bloom")),
                leveled_player("c", 400, meld_proto::skills::unlock_level("eternal_bloom")),
            ],
            vec![monster("m", 900, 1)],
            &b,
            7,
        );
        let at = battle.idx("r").unwrap();
        battle.fighters[at].class_key = "resonant".into();
        // Hurt the party, and the healer with them.
        let wounded = {
            let i = battle.fighters.iter().position(|f| f.combatant_id == "r").unwrap();
            battle.fighters[i].max_hp / 4
        };
        for id in ["r", "a", "c"] {
            let i = battle.fighters.iter().position(|f| f.combatant_id == id).unwrap();
            battle.fighters[i].hp = wounded;
        }
        tick_to_ready(&mut battle, "r");
        let healer_before = player_hp(&battle, "r");
        battle
            .submit(
                "r",
                "a1".into(),
                BattleActionKind::Skill,
                None,
                Some("eternal_bloom".into()),
                None,
            )
            .unwrap();
        // Everyone mended, including allies the caster never targeted…
        for id in ["a", "c"] {
            assert!(player_hp(&battle, id) > wounded, "{id} was not healed");
        }
        // …everyone warded…
        for id in ["r", "a", "c"] {
            let i = battle.fighters.iter().position(|f| f.combatant_id == id).unwrap();
            assert!(battle.fighters[i].barrier > 0, "{id} got no Barrier");
        }
        // …and the healer paid for it out of its own HP (net of its own healing).
        let healer_after = player_hp(&battle, "r");
        let full = battle.fighters[0].max_hp;
        assert!(
            healer_after < full,
            "the Resonant healed the party for free: {healer_before} -> {healer_after} of {full}"
        );
        assert!(healer_after >= 1, "the Resonant killed itself healing");
    }

    #[test]
    fn a_learner_resists_only_the_last_thing_that_hurt_it() {
        let b = balance();
        let mut m = monster("m", 400, 1);
        m.damage_modifiers.insert(DamageType::Fire, 1.5);
        m.learns = Some(Learns { mult: 0.2, was: None });
        let mut battle = Battle::new("b".into(), EncounterClass::Standard, vec![player("h", 1)], vec![m], &b, 7);
        let i = battle.fighters.iter().position(|f| f.combatant_id == "m").unwrap();
        let took = |battle: &mut Battle, ty| {
            let before = battle.fighters[i].hp;
            battle.apply_typed_damage(i, 100, ty);
            let took = before - battle.fighters[i].hp;
            battle.fighters[i].hp = before;
            took
        };
        assert_eq!([DamageType::Fire, DamageType::Fire, DamageType::Slash, DamageType::Slash, DamageType::Fire].map(|t| took(&mut battle, t)), [150, 20, 100, 20, 150]);
        assert_eq!(battle.fighters[i].hurt_by, Some(DamageType::Fire));
        assert!(battle.fighters[i].to_wire().statuses.contains(&"learned:FIRE".to_string()));
    }

    #[test]
    fn a_shepherd_spends_its_turn_standing_its_little_ones_up_and_not_every_turn() {
        let b = balance();
        let mut lead = monster("lead", 400, 1);
        lead.pack_role = PackRole::Leader;
        lead.gathers = Some(Gathers { every: 2, at: 0.5, wait: 0, machines: false });
        let mut little = monster("little", 100, 1);
        little.pack_role = PackRole::Minion;
        let mut battle = Battle::new("b".into(), EncounterClass::Standard, vec![player("h", 1)], vec![lead, little], &b, 7);
        let at = |battle: &Battle, id: &str| battle.fighters.iter().position(|f| f.combatant_id == id).unwrap();
        let (li, si) = (at(&battle, "lead"), at(&battle, "little"));
        assert!(battle.gather_up(li).is_none(), "nobody is down");
        for round in 0..2 {
            battle.fighters[si].hp = 0;
            battle.fighters[si].alive = false;
            let up = battle.resolve_monster_turn(li).expect("a turn");
            assert!(up.effects.iter().any(|e| e.status.as_deref() == Some("revived")), "round {round}: {up:?}");
            assert_eq!((battle.fighters[si].alive, battle.fighters[si].hp), (true, 50));
            battle.fighters[si].hp = 0;
            battle.fighters[si].alive = false;
            battle.fighters[li].called = true;
            for _ in 0..2 {
                battle.resolve_monster_turn(li);
                assert!(!battle.fighters[si].alive, "it did it again at once");
            }
        }
    }

    fn signal_fight(seed: u64) -> (Battle, usize) {
        let b = balance();
        let mut man = monster("man", 1000, 60);
        man.signals = Some(Signals { hit: 0.5, guarded: 0.0 });
        man.abilities = vec![MonsterAbility {
            form: None,
            tell: None,
            ability_kind: "lamp_strike".into(),
            callout_text: "Clear the line!".into(),
            weight: 1,
            cooldown_ticks: 0,
            telegraph_ticks: 1,
            when: None,
            min_level: 1,
            effects: Vec::new(),
        }];
        let party = vec![player("a", 1), player("b", 1)];
        let mut battle = Battle::new("b".into(), EncounterClass::Standard, party, vec![man], &b, seed);
        battle.skip_opening();
        let i = battle.idx("man").unwrap();
        (battle, i)
    }

    /// Lights a hero and returns who, leaving the blow one tick from landing.
    fn light(battle: &mut Battle, man: usize) -> usize {
        let mut events = Vec::new();
        assert!(battle.take_monster_turn(man, &mut events).is_none());
        assert!(matches!(events.last(), Some(Event::TelegraphStarted { target_id: Some(_), .. })), "{events:?}");
        let w = battle.fighters[man].channel.unwrap();
        battle.tick_count = w.lands_at - 1;
        w.aim.unwrap()
    }

    fn lit(battle: &Battle, i: usize) -> bool {
        battle.fighters[i].to_wire().statuses.iter().any(|s| s == LIT)
    }

    #[test]
    fn the_lit_hero_who_guards_takes_nothing_and_staggers_the_signalman() {
        let (mut battle, man) = signal_fight(7);
        let hero = light(&mut battle, man);
        assert!(lit(&battle, hero) && !lit(&battle, 1 - hero));
        battle.fighters[hero].braced = true;
        battle.tick();
        assert_eq!(battle.fighters[hero].hp, 40);
        assert!(battle.fighters[man].staggered && !lit(&battle, hero));
    }

    #[test]
    fn only_the_lit_heros_own_guard_answers_the_lamp() {
        let (mut battle, man) = signal_fight(7);
        let hero = light(&mut battle, man);
        battle.fighters[1 - hero].braced = true;
        battle.fighters[1 - hero].defending = true;
        battle.tick();
        assert_eq!((battle.fighters[hero].hp, battle.fighters[1 - hero].hp), (20, 40));
        assert!(!battle.fighters[man].staggered);
    }

    #[test]
    fn damage_does_not_stop_the_lamp_and_a_knock_only_delays_it() {
        let (mut battle, man) = signal_fight(7);
        light(&mut battle, man);
        battle.strain(0, man, true);
        let before = battle.fighters[man].channel.expect("still coming").lands_at;
        assert!(battle.deny_gauge(man, None));
        assert!(battle.fighters[man].channel.unwrap().lands_at > before);
        assert!(!battle.deny_gauge(man, None), "held off twice");
    }

    #[test]
    fn guarding_cannot_hold_the_signalman_down_for_good() {
        let (mut battle, man) = signal_fight(7);
        let mut staggers = Vec::new();
        for _ in 0..4 {
            let hero = light(&mut battle, man);
            battle.fighters[hero].braced = true;
            battle.tick();
            staggers.push(battle.fighters[man].staggered);
        }
        assert!(staggers.contains(&true) && staggers.contains(&false), "{staggers:?}");
    }

    #[test]
    fn the_lamp_moves_off_a_hero_who_leaves_and_goes_out_with_the_signalman() {
        let (mut battle, man) = signal_fight(7);
        let hero = light(&mut battle, man);
        battle.fall(hero);
        battle.tick();
        assert!(lit(&battle, 1 - hero) && !lit(&battle, hero));
        battle.fall(man);
        battle.show_machines();
        assert!(!lit(&battle, 1 - hero));
    }

    fn winder_fight(others: Vec<Fighter>) -> Battle {
        let b = balance();
        let mut winder = monster("winder", 60, 60);
        winder.gathers = Some(Gathers { every: 1, at: 0.5, wait: 0, machines: true });
        let mut foes = vec![winder];
        foes.extend(others);
        let mut battle = Battle::new("b".into(), EncounterClass::Standard, vec![player("h", 1)], foes, &b, 7);
        battle.skip_opening();
        battle
    }

    #[test]
    fn a_winder_winds_up_the_dead_and_not_the_one_that_ran() {
        let mut battle = winder_fight(vec![monster("dead", 100, 1), monster("ran", 100, 1), monster("up", 100, 1)]);
        let (w, dead, ran) = (battle.idx("winder").unwrap(), battle.idx("dead").unwrap(), battle.idx("ran").unwrap());
        battle.fighters[ran].alive = false;
        battle.fall(dead);
        let mut events = Vec::new();
        assert!(battle.take_monster_turn(w, &mut events).is_some());
        assert_eq!((battle.fighters[dead].alive, battle.fighters[dead].hp, battle.fighters[ran].alive), (true, 50, false));
        battle.fall(dead);
        assert!(battle.take_monster_turn(w, &mut events).is_none(), "it waits a turn");
        assert!(battle.take_monster_turn(w, &mut events).is_some());
        assert!(!battle.winder_got_away());
    }

    #[test]
    fn a_winder_left_alone_runs_and_the_fight_is_won() {
        let mut battle = winder_fight(vec![monster("dead", 100, 1)]);
        let dead = battle.idx("dead").unwrap();
        battle.fall(dead);
        let events: Vec<Event> = (0..400).flat_map(|_| battle.tick()).collect();
        assert!(events.iter().any(|e| matches!(e, Event::Ended { outcome: BattleOutcome::Victory })), "{events:?}");
        assert!(battle.winder_got_away() && !battle.fighters[dead].alive);
    }

    #[test]
    fn a_winder_that_was_broken_did_not_get_away() {
        let mut battle = winder_fight(vec![monster("up", 100, 1)]);
        let w = battle.idx("winder").unwrap();
        battle.fall(w);
        for _ in 0..50 {
            battle.tick();
        }
        assert!(!battle.winder_got_away());
    }

    fn boiler_fight() -> (Battle, usize, usize) {
        let b = balance();
        let mut boiler = monster("boiler", 1000, 1);
        boiler.boils = Some(Boils { heat: 0, skills_per_hero: 1.0, burst: 0.5, kin: 0.5 });
        let party = ["a", "b"].map(|id| {
            let mut p = player(id, 1);
            p.class_key = "explorer".into();
            p
        });
        let mut battle = Battle::new("b".into(), EncounterClass::Standard, party.into(), vec![boiler, monster("kin", 200, 1)], &b, 7);
        battle.skip_opening();
        let (boiler, kin) = (battle.idx("boiler").unwrap(), battle.idx("kin").unwrap());
        (battle, boiler, kin)
    }

    fn order(battle: &mut Battle, hero: &str, action: BattleActionKind, id: &str) {
        let i = battle.idx(hero).unwrap();
        battle.fighters[i].awaiting = true;
        battle.fighters[i].gauge = 1.0;
        let skill = (action == BattleActionKind::Skill).then(|| "trailblaze".to_string());
        battle.submit(hero, id.into(), action, Some(vec!["kin".into()]), skill, None).unwrap();
    }

    #[test]
    fn a_boiler_bursts_on_skills_and_a_guard_halves_it() {
        let (mut battle, boiler, kin) = boiler_fight();
        order(&mut battle, "a", BattleActionKind::Attack, "1");
        order(&mut battle, "b", BattleActionKind::Defend, "2");
        order(&mut battle, "a", BattleActionKind::Skill, "3");
        assert!(battle.fighters[boiler].statuses.contains(&"heat:1:2".to_string()), "{:?}", battle.fighters[boiler].statuses);
        assert!(battle.fighters[boiler].alive);
        let before = battle.fighters[kin].hp;
        order(&mut battle, "a", BattleActionKind::Skill, "4");
        assert!(!battle.fighters[boiler].alive);
        assert_eq!((battle.fighters[0].hp, battle.fighters[1].hp), (20, 30));
        assert!(before - battle.fighters[kin].hp >= 100);
    }

    #[test]
    fn a_plain_blow_or_a_guard_cools_a_boiler() {
        let (mut battle, boiler, _) = boiler_fight();
        let heat = |b: &Battle| b.fighters[boiler].statuses.iter().find(|s| s.starts_with("heat:")).cloned().unwrap();
        for turn in 0..6 {
            order(&mut battle, "a", BattleActionKind::Skill, &format!("s{turn}"));
            assert_eq!(heat(&battle), "heat:1:2");
            order(&mut battle, "b", if turn % 2 == 0 { BattleActionKind::Attack } else { BattleActionKind::Defend }, &format!("p{turn}"));
            assert_eq!(heat(&battle), "heat:0:2");
        }
        assert!(battle.fighters[boiler].alive);
    }

    #[test]
    fn a_broken_boiler_does_not_burst() {
        let (mut battle, boiler, _) = boiler_fight();
        battle.fall(boiler);
        order(&mut battle, "a", BattleActionKind::Skill, "1");
        order(&mut battle, "b", BattleActionKind::Skill, "2");
        assert_eq!((battle.fighters[0].hp, battle.fighters[1].hp), (40, 40));
    }

    fn dinner(mut foe: Fighter, set: impl Fn(&mut Fighter)) -> (Battle, usize) {
        let b = balance();
        set(&mut foe);
        let party = ["a", "b"].map(|id| {
            let mut p = player(id, 1);
            p.class_key = "explorer".into();
            p
        });
        let mut battle = Battle::new("b".into(), EncounterClass::Standard, party.into(), vec![foe, monster("kin", 5000, 1)], &b, 7);
        battle.skip_opening();
        let i = battle.idx("foe").unwrap();
        (battle, i)
    }

    fn swing(battle: &mut Battle, hero: &str, at: &str, id: &str) -> Vec<Event> {
        let i = battle.idx(hero).unwrap();
        battle.fighters[i].awaiting = true;
        battle.fighters[i].gauge = 1.0;
        battle.submit(hero, id.into(), BattleActionKind::Attack, Some(vec![at.into()]), None, None).unwrap()
    }

    fn waiter() -> (Battle, usize) {
        dinner(monster("foe", 5000, 1), |f| f.waits = Some(Waits { patience: 3, heal: 0.5, spill: 0.5, waited: 0, struck: 0 }))
    }

    #[test]
    fn a_waiter_struck_once_by_each_hero_sets_his_plate_down_and_goes() {
        let (mut battle, w) = waiter();
        for f in &mut battle.fighters[..2] {
            f.hp = 10;
        }
        swing(&mut battle, "a", "foe", "1");
        assert!(battle.fighters[w].statuses.contains(&"plate:1:2".to_string()), "{:?}", battle.fighters[w].statuses);
        assert!(battle.fighters[0].statuses.iter().any(|s| s == SERVED) && !battle.fighters[1].statuses.iter().any(|s| s == SERVED));
        swing(&mut battle, "a", "kin", "2");
        assert!(battle.fighters[w].alive, "a blow at somebody else is no blow at him");
        swing(&mut battle, "b", "foe", "3");
        assert!(!battle.fighters[w].alive);
        assert_eq!((battle.fighters[0].hp, battle.fighters[1].hp), (30, 30));
        assert!(battle.fighters[w].hp > 0);
        assert!(battle.gauge_state()[w].2 == 0 && battle.gauge_views().nth(w).unwrap().2 == 0 && battle.fighters[w].to_wire().hp == 0, "still drawn standing there");
        assert!(!battle.fighters[0].statuses.iter().any(|s| s == SERVED));
    }

    #[test]
    fn a_waiter_struck_twice_by_one_hero_throws_it_over_everybody_and_starts_again() {
        let (mut battle, w) = waiter();
        battle.fighters[1].braced = true;
        swing(&mut battle, "a", "foe", "1");
        swing(&mut battle, "a", "foe", "2");
        assert_eq!((battle.fighters[0].hp, battle.fighters[1].hp), (20, 30), "a guard halves it");
        assert!(battle.fighters[w].alive && battle.fighters[w].statuses.contains(&"plate:0:2".to_string()));
    }

    #[test]
    fn a_waiter_nobody_serves_loses_patience() {
        let (mut battle, w) = waiter();
        let mut events = Vec::new();
        assert!(battle.take_monster_turn(w, &mut events).is_none());
        assert!(battle.take_monster_turn(w, &mut events).is_none());
        assert_eq!(battle.fighters[0].hp, 40);
        assert!(battle.take_monster_turn(w, &mut events).is_some());
        assert_eq!(battle.fighters[0].hp, 20);
    }

    #[test]
    fn a_fallen_hero_is_not_waited_for() {
        let (mut battle, w) = waiter();
        battle.fall(1);
        swing(&mut battle, "a", "foe", "1");
        assert!(!battle.fighters[w].alive);
    }

    #[test]
    fn a_chair_squeezes_the_hero_it_holds_until_they_are_found_in_a_guard() {
        let (mut battle, c) = dinner(monster("foe", 5000, 1), |f| f.holds = Some(Holds { squeeze: 0.25, guards: 1, who: None, stood: 0 }));
        let mut events = Vec::new();
        battle.take_monster_turn(c, &mut events);
        let t = battle.fighters[c].holds.unwrap().who.expect("somebody");
        let held = |b: &Battle| b.fighters[t].statuses.iter().any(|s| s == HELD);
        assert!(held(&battle));
        battle.fighters[1 - t].braced = true;
        battle.take_monster_turn(c, &mut events);
        assert_eq!((battle.fighters[t].hp, battle.fighters[1 - t].hp), (30, 40));
        battle.fighters[t].braced = true;
        battle.take_monster_turn(c, &mut events);
        assert_eq!(battle.fighters[t].hp, 30);
        assert!(!held(&battle) && battle.fighters[c].staggered);
    }

    #[test]
    fn a_broken_chair_holds_nobody() {
        let (mut battle, c) = dinner(monster("foe", 5000, 1), |f| f.holds = Some(Holds { squeeze: 0.25, guards: 1, who: None, stood: 0 }));
        battle.take_monster_turn(c, &mut Vec::new());
        battle.fall(c);
        battle.show_machines();
        assert!(!battle.fighters.iter().any(|f| f.statuses.iter().any(|s| s == HELD)));
    }

    fn guest() -> (Battle, usize) {
        dinner(monster("foe", 1000, 1), |f| f.dines = Some(Dines { courses: 2, heals: 0.1, hit: 0.2, leaves_at: 0.5, eaten: 0 }))
    }

    #[test]
    fn a_guest_left_to_eat_gets_up_and_hits_for_every_course() {
        let (mut battle, g) = guest();
        battle.fighters[g].hp = 600;
        battle.fighters[1].braced = true;
        let mut events = Vec::new();
        for eaten in 1..=2 {
            battle.take_monster_turn(g, &mut events);
            battle.show_machines();
            assert_eq!((battle.fighters[0].hp, battle.fighters[g].hp), (40, 600 + 100 * eaten));
            assert!(battle.fighters[g].statuses.contains(&format!("courses:{eaten}:2")));
        }
        battle.take_monster_turn(g, &mut events);
        assert_eq!((battle.fighters[0].hp, battle.fighters[1].hp), (24, 32));
    }

    #[test]
    fn a_rabbit_leaves_hurt_and_no_blow_kills_it() {
        let rabbit = || dinner(monster("foe", 1000, 1), |f| f.bolts_at = Some(0.5));
        for (hp, stays) in [(800, true), (505, false), (3, false)] {
            let (mut battle, r) = rabbit();
            battle.fighters[r].hp = hp;
            swing(&mut battle, "a", "foe", "1");
            assert_eq!(battle.fighters[r].alive, stays, "from {hp}");
            assert!(battle.fighters[r].hp > 0 && battle.fighters[r].fade.is_none(), "from {hp}");
        }
        let (mut battle, r) = rabbit();
        battle.start_fading(r, 0);
        battle.take_monster_turn(r, &mut Vec::new());
        assert!(!battle.fighters[r].alive && battle.fighters[r].hp > 0, "venom only sends it off");

        let mut alone = monster("foe", 1000, 1);
        (alone.bolts_at, alone.hp) = (Some(0.5), 400);
        let mut battle = Battle::new("b".into(), EncounterClass::Standard, vec![player("a", 1)], vec![alone], &balance(), 7);
        battle.skip_opening();
        let told = swing(&mut battle, "a", "foe", "1");
        assert!(battle.ended && told.iter().any(|e| matches!(e, Event::Ended { outcome: BattleOutcome::Victory })), "{told:?}");
    }

    #[test]
    fn a_guest_hurt_early_leaves() {
        let (mut battle, g) = guest();
        battle.fighters[g].hp = 800;
        swing(&mut battle, "a", "foe", "1");
        assert!(battle.fighters[g].alive);
        battle.fighters[g].hp = 501;
        swing(&mut battle, "b", "foe", "2");
        assert!(!battle.fighters[g].alive && battle.fighters[g].hp > 0);
    }

    #[test]
    fn only_something_left_standing_and_hurt_has_got_away() {
        let b = balance();
        let mut battle = Battle::new("b".into(), EncounterClass::Standard, vec![player("h", 1)], vec![monster("m", 100, 1), monster("n", 100, 1)], &b, 7);
        assert_eq!(battle.got_away_hurt(), None);
        battle.apply_typed_damage(1, 5_000, DamageType::Fire);
        battle.fighters[1].hp = battle.fighters[1].hp.min(0);
        assert_eq!(battle.got_away_hurt(), None, "that one is dead");
        battle.apply_typed_damage(2, 10, DamageType::Slash);
        assert_eq!(battle.got_away_hurt(), Some(DamageType::Slash));
    }

    #[test]
    fn a_shepherd_leaves_one_that_ran_away_alone() {
        let b = balance();
        let mut lead = monster("lead", 400, 1);
        lead.gathers = Some(Gathers { every: 2, at: 0.5, wait: 0, machines: false });
        let mut ran = monster("ran", 100, 1);
        ran.pack_role = PackRole::Minion;
        ran.alive = false;
        let mut battle = Battle::new("b".into(), EncounterClass::Standard, vec![player("h", 1)], vec![lead, ran], &b, 7);
        assert!(battle.gather_up(1).is_none());
    }

    /// `CR-11` THE CALL: a pack leader that is losing spends its turn shouting for the
    /// rest of its pack, and reports the fact so the server can decide who answers.
    ///
    /// It COSTS THE TURN, which is the whole balance of the mechanic — reinforcements that
    /// were free would just be the pack's health written twice — and it happens **once**.
    #[test]
    fn a_losing_pack_leader_calls_for_its_pack_and_pays_its_turn_for_it() {
        let b = balance();
        let mut lead = monster("lead", 100, 120);
        lead.pack_role = PackRole::Leader;
        // With its escort intact — a leader standing ALONE is itself a reason to call, and
        // that is the very case the drift used to produce, so it needs a minion here or
        // this asserts nothing about the HP threshold.
        let mut escort = monster("min", 400, 1);
        escort.pack_role = PackRole::Minion;
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("h", 1)],
            vec![lead, escort],
            &b,
            7,
        );
        // At full health with its pack around it, it just fights: a call is what a beast in
        // trouble does, not its opener.
        let li = battle.fighters.iter().position(|f| f.combatant_id == "lead").unwrap();
        assert!(
            !battle.wants_to_call(li),
            "a healthy leader with minions should not be calling"
        );

        // Hurt it past the threshold and let it act.
        let max = battle.fighters[li].max_hp;
        battle.fighters[li].hp = (max as f64 * b.encounters.pack_call_hp_fraction * 0.5) as i32;
        let mut howls = 0;
        let mut player_hp_lost = false;
        let hp_before = battle.fighters[0].hp;
        for _ in 0..400 {
            for ev in battle.tick() {
                if let Event::Howled { combatant_id } = ev {
                    assert_eq!(combatant_id, "lead");
                    howls += 1;
                }
            }
            if battle.fighters[0].hp < hp_before {
                player_hp_lost = true;
            }
            if howls > 0 && player_hp_lost {
                break;
            }
        }
        assert_eq!(howls, 1, "a leader called {howls} times; the call is once a fight");
        assert!(
            player_hp_lost,
            "the leader never went back to fighting after calling"
        );
    }

    /// AND THE OTHER SHAPE OF LOSING COUNTS TOO.
    ///
    /// A pack fight has two lines: focus the leader (its HP drops) or clear the littles
    /// first (it ends up alone). Both are the moment a beast shouts for help, and arming
    /// only the HP reading would make the call invisible to the player who took the other
    /// line — which is the line `CR-7` deliberately made attractive.
    #[test]
    fn a_leader_left_without_its_minions_calls_even_at_full_health() {
        let b = balance();
        let mut lead = monster("lead", 100, 60);
        lead.pack_role = PackRole::Leader;
        let mut minion = monster("min", 20, 60);
        minion.pack_role = PackRole::Minion;
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("h", 1)],
            vec![lead, minion],
            &b,
            7,
        );
        let li = battle.fighters.iter().position(|f| f.combatant_id == "lead").unwrap();
        let mi = battle.fighters.iter().position(|f| f.combatant_id == "min").unwrap();
        // Full health, minion alive: nothing to shout about.
        assert!(!battle.wants_to_call(li));
        // Its escort is gone and it is untouched — it still calls.
        battle.fighters[mi].alive = false;
        assert!(
            battle.wants_to_call(li),
            "a leader whose whole escort is dead should call even at full HP"
        );
        // …and nothing that is not a leader ever calls, however badly it is doing.
        battle.fighters[mi].alive = true;
        battle.fighters[mi].hp = 1;
        assert!(!battle.wants_to_call(mi), "a minion called for a pack of its own");
    }

    /// A reinforcement wave is grouped AFTER everything already fighting (`CR-11`).
    ///
    /// Group ids drive group-target abilities, so a latecomer silently landing in the group
    /// of a creature already on the field would make an ability hit bodies the player never
    /// saw it aimed at.
    #[test]
    fn reinforcements_never_land_in_a_group_that_is_already_fighting() {
        let b = balance();
        let mut a = monster("a", 50, 10);
        a.group_id = Some(0);
        let mut c = monster("c", 50, 10);
        c.group_id = Some(1);
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("h", 10)],
            vec![a, c],
            &b,
            7,
        );
        assert_eq!(battle.next_group_id(), 2);
        let mut late = monster("late", 50, 10);
        late.group_id = Some(battle.next_group_id());
        battle.join(vec![late]);
        assert_eq!(battle.next_group_id(), 3, "a second wave would collide");
        // Every group id in the fight is still distinct per knot.
        let used: Vec<u32> = battle.fighters.iter().filter_map(|f| f.group_id).collect();
        let mut sorted = used.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), 3, "groups collided: {used:?}");
    }

    /// A RIFT KNIGHT MID-DIVE CANNOT BE REACHED — and is still in the fight.
    ///
    /// Phasing is deliberately not modelled as fleeing (which clears `alive`): a diving
    /// hero that read as dead would count toward a party wipe and END the battle its own
    /// ability was meant to win.
    #[test]
    fn a_diving_rift_knight_is_out_of_reach_without_being_out_of_the_fight() {
        let b = balance();
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            // TWO heroes: with a solo party the reach filter would empty and correctly
            // fall back (see `a_wholly_phased_party_is_still_a_fight`), so a second body
            // is what makes this a test of the DIVE rather than of the fallback. It is
            // also the real case — the party fights on one hero short.
            vec![
                leveled_player("k", 40, meld_proto::skills::unlock_level("dimensional_dive")),
                leveled_player("ally", 1, 10),
            ],
            vec![monster("m", 400_000, 40)],
            &b,
            7,
        );
        let at = battle.idx("k").unwrap();
        battle.fighters[at].class_key = "rift_knight".into();
        tick_to_ready(&mut battle, "k");
        let target = battle.fighters[1].combatant_id.clone();
        battle
            .submit(
                "k",
                "a1".into(),
                BattleActionKind::Skill,
                Some(vec![target]),
                Some("dimensional_dive".into()),
                None,
            )
            .expect("the Dive should resolve");
        let ki = battle.idx("k").unwrap();
        assert!(battle.fighters[ki].alive, "a diving knight was treated as dead");
        assert!(
            battle.fighters[ki].phased_until > battle.tick_count(),
            "the Dive did not take the knight out of reach"
        );
        // The creature cannot pick it while it is gone — it swings at whoever stayed.
        let mi = battle.idx("m").unwrap();
        let (picked, _) = battle.choose_target(mi);
        assert_eq!(
            picked,
            battle.idx("ally"),
            "a creature reached a phased hero instead of the one still standing there"
        );
        // …and the fight is emphatically still running.
        assert!(!battle.is_over(), "the Dive ended the battle");
        // It did land: the creature took real damage on the way out.
        assert!(battle.fighters[1].hp < battle.fighters[1].max_hp, "the Dive did no damage");
    }

    /// DG-171: what is winding up a blow has its back open to somebody who comes out behind it.
    #[test]
    fn a_blink_hits_harder_in_the_back_of_something_winding_up() {
        let b = balance();
        let stab = |winding: bool| {
            let level = meld_proto::skills::unlock_level("dimensional_dive");
            let mut battle = Battle::new("b".into(), EncounterClass::Standard, vec![leveled_player("k", 40, level)], vec![monster("m", 400_000, 40)], &b, 7);
            battle.fighters[0].class_key = "rift_knight".into();
            tick_to_ready(&mut battle, "k");
            battle.fighters[1].channel = winding.then(|| Windup::new(0, battle.tick_count, battle.tick_count + 50, None, None));
            let was = battle.fighters[1].hp;
            let said = battle.submit("k", "a1".into(), BattleActionKind::Skill, Some(vec!["m".into()]), Some("dimensional_dive".into()), None).unwrap();
            let told = format!("{said:?}").contains(meld_proto::statuses::FROM_BEHIND);
            battle.refresh_all_wire_statuses();
            assert!(battle.fighters[0].build_wire_statuses().iter().any(|s| s == meld_proto::statuses::PHASED));
            (was - battle.fighters[1].hp, told)
        };
        let ((plain, quiet), (busy, told)) = (stab(false), stab(true));
        assert!(!quiet && told);
        assert!((f64::from(busy) / f64::from(plain) - b.battle.behind_damage_mult).abs() < 0.03, "{busy} against {plain}");
    }

    /// AND BEING UNREACHABLE MUST NEVER BE A SOFT-LOCK.
    ///
    /// A whole party can be mid-dive at once. A creature with nobody to swing at is the
    /// same unbounded stall a gauge CAP causes — nothing acts, forever — so the reach
    /// filter falls back to the full list rather than returning nothing. Phasing is worth
    /// a turn, never the fight.
    #[test]
    fn a_wholly_phased_party_is_still_a_fight() {
        let b = balance();
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("a", 10), player("c", 10)],
            vec![monster("m", 500, 10)],
            &b,
            7,
        );
        let far = battle.tick_count() + 10_000;
        for i in [0usize, 1] {
            battle.fighters[i].phased_until = far;
        }
        let (picked, _) = battle.choose_target(2);
        assert!(
            picked.is_some(),
            "every hero was out of reach and the creature had nothing to do — that is the \
             soft-lock, not a defence"
        );
    }

    /// The Iron Hull answers a BACK RANK, which is the whole reason a melee order with no
    /// armour is worth fielding.
    ///
    /// Its acoustic capstones land as `Ethereal`, so the rank's physical halving does not
    /// apply — and they are emphatically NOT `DamageType::None`, which would bypass every
    /// resistance in the game and make them true damage.
    #[test]
    fn the_iron_hulls_sound_is_not_stopped_by_a_back_rank() {
        let b = balance();
        let hit = |back: bool, skill: &str| {
            let mut m = monster("m", 10_000_000, 1);
            m.back_row = back;
            let mut bt = Battle::new(
                "b".into(),
                EncounterClass::Standard,
                vec![classed(
                    leveled_player("h", 40, meld_proto::skills::unlock_level("resonant_wake")),
                    "iron_hull",
                )],
                vec![m],
                &b,
                7,
            );
            tick_to_ready(&mut bt, "h");
            let target = bt.fighters[1].combatant_id.clone();
            let before = bt.fighters[1].hp;
            bt.submit(
                "h",
                "a1".into(),
                BattleActionKind::Skill,
                Some(vec![target]),
                Some(skill.into()),
                None,
            )
            .expect("resolves");
            before - bt.fighters[1].hp
        };
        // Sound reaches the rear exactly as hard as the front.
        assert_eq!(
            hit(true, "resonant_wake"),
            hit(false, "resonant_wake"),
            "a back rank blunted the Resonant Wake, so it is being treated as physical"
        );
        // …while the order's ordinary oarwork is physical and IS blunted by it, or the
        // comparison above proves nothing about the rank rule still working.
        assert!(
            hit(true, "oar_fighter") < hit(false, "oar_fighter"),
            "the back rank stopped protecting against a physical blow"
        );
    }

    #[test]
    fn a_deep_ability_is_locked_until_the_caster_is_deep() {
        let b = balance();
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![leveled_player("r", 400, meld_proto::skills::unlock_level("mend_all"))],
            vec![monster("m", 900, 1)],
            &b,
            7,
        );
        tick_to_ready(&mut battle, "r");
        // Level 20 is nowhere near the L100 capstone: the server refuses it even
        // though the client would never offer the row.
        assert!(battle
            .submit(
                "r",
                "a1".into(),
                BattleActionKind::Skill,
                None,
                Some("eternal_bloom".into()),
                None,
            )
            .is_err());
    }

    #[test]
    fn a_boss_band_rides_the_wire_and_only_when_it_has_one() {
        let mut boss = monster("deep", 900, 1);
        boss.boss_band = 3;
        let plain = monster("plain", 900, 1);
        // The band rides the additive `statuses` convention, so the client can tint a
        // deep boss without a proto change…
        assert!(
            boss.build_wire_statuses().iter().any(|s| s == "boss_band:3"),
            "{:?}",
            boss.build_wire_statuses()
        );
        // …and an ordinary creature says nothing about a palette it does not have.
        assert!(
            plain.build_wire_statuses().iter().all(|s| !s.starts_with("boss_band:")),
            "{:?}",
            plain.build_wire_statuses()
        );
    }

    #[test]
    fn a_leader_is_shielded_by_its_living_minions() {
        let b = balance();
        let pack = |minions: usize| -> (Battle, usize) {
            let mut leader = monster("boss", 4000, 1);
            leader.pack_role = PackRole::Leader;
            leader.def = 0;
            let mut enemies = vec![leader];
            for i in 0..minions {
                let mut m = monster(&format!("min{i}"), 200, 1);
                m.pack_role = PackRole::Minion;
                enemies.push(m);
            }
            let battle = Battle::new(
                "b".into(),
                EncounterClass::Standard,
                vec![player("a", 5)],
                enemies,
                &b,
                42,
            );
            let li = battle.idx("boss").unwrap();
            (battle, li)
        };

        let hit = |bt: &mut Battle, i: usize| -> i32 {
            let before = bt.fighters[i].hp;
            let _ = bt.apply_damage(i, 100);
            before - bt.fighters[i].hp
        };

        // Alone, the leader eats the whole blow.
        let (mut solo, li) = pack(0);
        assert_eq!(hit(&mut solo, li), 100);

        // Two minions soak part of it; four soak more, up to the cap.
        let (mut two, li2) = pack(2);
        let with_two = hit(&mut two, li2);
        let (mut four, li4) = pack(4);
        let with_four = hit(&mut four, li4);
        assert!(with_two < 100, "minions did not shield the leader: {with_two}");
        assert!(with_four < with_two, "more minions should shield more: {with_four} vs {with_two}");
        // …but the cap means a pack is never immune.
        let (mut many, lim) = pack(9);
        let capped = hit(&mut many, lim);
        assert!(
            capped as f64 >= 100.0 * (1.0 - b.encounters.pack_guard_cap) - 1.0,
            "the guard cap did not hold: {capped}"
        );

        // Kill the minions and the leader is exposed again — the other valid line.
        for i in 0..four.fighters.len() {
            if four.fighters[i].pack_role == PackRole::Minion {
                four.fighters[i].alive = false;
            }
        }
        assert_eq!(hit(&mut four, li4), 100, "a leaderless guard still applied");
    }

    #[test]
    fn breaking_the_leader_routs_the_littles() {
        let b = balance();
        let mut leader = monster("boss", 30, 1);
        leader.pack_role = PackRole::Leader;
        leader.def = 0;
        let mut minion = monster("min0", 400, 1);
        minion.pack_role = PackRole::Minion;
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("a", 5)],
            vec![leader, minion],
            &b,
            42,
        );
        let li = battle.idx("boss").unwrap();
        let mi = battle.idx("min0").unwrap();

        // While the leader lives the minion fights above its weight.
        assert!(
            (battle.pack_attack_mult(mi) - b.encounters.pack_aura_atk_mult).abs() < 1e-9,
            "no leader aura"
        );
        assert!(!battle.fighters[mi].flees, "a minion does not start skittish");

        battle.apply_damage(li, battle.fighters[li].hp);
        assert!(!battle.fighters[mi].flees);
        assert!((battle.pack_attack_mult(mi) - b.encounters.pack_aura_atk_mult).abs() < 1e-9);

        // Break the leader: the fight turns, and the client is told so.
        let fx = battle.apply_damage(li, 9999);
        assert!(!battle.fighters[li].alive);
        assert!(
            fx.iter().any(|e| e.status.as_deref() == Some("routed")),
            "the rout was not announced: {fx:?}"
        );
        assert!(battle.fighters[mi].flees, "a routed minion should bolt when low");
        assert!(
            (battle.pack_attack_mult(mi) - b.encounters.pack_rout_atk_mult).abs() < 1e-9,
            "a routed minion still hits at full strength"
        );
        assert!(
            b.encounters.pack_rout_atk_mult < b.encounters.pack_aura_atk_mult,
            "routing must be a downgrade"
        );
    }

    #[test]
    fn pack_rules_leave_lone_creatures_and_heroes_alone() {
        let b = balance();
        let lone = monster("m1", 500, 1);
        assert_eq!(lone.pack_role, PackRole::None);
        let battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("a", 5)],
            vec![lone],
            &b,
            42,
        );
        let i = battle.idx("m1").unwrap();
        assert_eq!(battle.pack_attack_mult(i), 1.0);
        assert_eq!(battle.pack_guard_fraction(i), 0.0);
        let hero = battle.idx("a").unwrap();
        assert_eq!(battle.pack_attack_mult(hero), 1.0);
        assert_eq!(battle.pack_guard_fraction(hero), 0.0);
    }

    #[test]
    fn a_backstab_after_a_snare_hits_harder_than_one_without() {
        let b = balance();
        // Two identical fights. In one, the Explorer Snares first; in the other the
        // Shifter opens with Backstab cold. Same target, same stats.
        let setup = |snare_first: bool| -> i32 {
            let mut explorer = player("ex", 5);
            explorer.level = 3;
            explorer.adrenaline = 99;
            explorer.adrenaline_max = 99;
            let mut shifter = player("sh", 5);
            shifter.level = 3;
            let mut mob = monster("m1", 4000, 1);
            mob.def = 0;
            let mut battle = Battle::new(
                "b".into(),
                EncounterClass::Standard,
                vec![explorer, shifter],
                vec![mob],
                &b,
                42,
            );
            let mi = battle.idx("m1").unwrap();
            if snare_first {
                battle.active_skill = Some("snare".into());
                let _ = battle.apply_damage(mi, 1);
                battle.active_skill = None;
            }
            let before = battle.fighters[mi].hp;
            battle.active_skill = Some("backstab".into());
            let fx = battle.apply_damage(mi, 100);
            battle.active_skill = None;
            let dealt = before - battle.fighters[mi].hp;
            // The combo announces itself so the client can call it out.
            let announced = fx
                .iter()
                .any(|e| e.status.as_deref() == Some("combo:cut_the_snare"));
            assert_eq!(announced, snare_first, "combo announcement mismatch");
            dealt
        };
        let cold = setup(false);
        let comboed = setup(true);
        assert!(
            comboed > cold,
            "Cut the Snare must reward the sequence: {comboed} vs {cold}"
        );
        // 1.6x on the payoff, minus the 1 point the Snare itself did.
        assert_eq!(comboed, (cold as f64 * 1.6).round() as i32);
    }

    #[test]
    fn a_primer_expires_and_pays_only_once() {
        let b = balance();
        let mut shifter = player("sh", 5);
        shifter.level = 3;
        let mut mob = monster("m1", 9000, 1);
        mob.def = 0;
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![shifter],
            vec![mob],
            &b,
            42,
        );
        let mi = battle.idx("m1").unwrap();
        let hit = |bt: &mut Battle, skill: &str| -> i32 {
            let before = bt.fighters[mi].hp;
            bt.active_skill = Some(skill.to_string());
            let _ = bt.apply_damage(mi, 100);
            bt.active_skill = None;
            before - bt.fighters[mi].hp
        };

        // Prime, then cash in twice: the second Backstab is unamplified, because a
        // primer that paid repeatedly would make one setup turn worth infinite ones.
        battle.active_skill = Some("snare".into());
        let _ = battle.apply_damage(mi, 0);
        battle.active_skill = None;
        let first = hit(&mut battle, "backstab");
        let second = hit(&mut battle, "backstab");
        assert!(first > second, "the primer was not consumed: {first} vs {second}");

        // Prime again, then let the window lapse — a stale primer pays nothing.
        battle.active_skill = Some("snare".into());
        let _ = battle.apply_damage(mi, 0);
        battle.active_skill = None;
        battle.tick_count += b.adventure.combo_window_ticks + 1;
        let expired = hit(&mut battle, "backstab");
        assert_eq!(expired, second, "an expired primer still paid out");
    }

    #[test]
    fn the_wrong_follow_up_does_not_cash_a_primer() {
        let b = balance();
        let mut hero = player("h", 5);
        hero.level = 5;
        let mut mob = monster("m1", 9000, 1);
        mob.def = 0;
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![hero],
            vec![mob],
            &b,
            42,
        );
        let mi = battle.idx("m1").unwrap();
        battle.active_skill = Some("snare".into());
        let _ = battle.apply_damage(mi, 0);
        battle.active_skill = None;

        // Snare primes Backstab, not Frenzy — a different payoff finds nothing.
        let before = battle.fighters[mi].hp;
        battle.active_skill = Some("frenzy".into());
        let fx = battle.apply_damage(mi, 100);
        battle.active_skill = None;
        assert_eq!(before - battle.fighters[mi].hp, 100);
        assert!(fx.iter().all(|e| e.status.as_deref() != Some("combo:cut_the_snare")));

        // …and the primer is still there for the right one.
        let before = battle.fighters[mi].hp;
        battle.active_skill = Some("backstab".into());
        let _ = battle.apply_damage(mi, 100);
        assert_eq!(before - battle.fighters[mi].hp, 160);
    }

    #[test]
    fn each_potion_does_its_own_thing_not_just_healing() {
        let b = balance();
        let drink = |item: &str| -> Fighter {
            let mut hero = player("a", 5);
            hero.hp = 20;
            hero.max_hp = 100;
            hero.adrenaline_max = 20;
            let mut battle = Battle::new(
                "b".into(),
                EncounterClass::Standard,
                vec![hero],
                vec![monster("m1", 500, 1)],
                &b,
                42,
            );
            let i = battle.idx("a").unwrap();
            let _ = battle.resolve_item(i, Some(item), None, None);
            battle.fighters[i].clone()
        };

        // A salve heals a fraction; an elixir fills the bar.
        let salve = drink("bloom_salve");
        assert!(salve.hp > 20 && salve.hp < 100, "salve hp {}", salve.hp);
        assert_eq!(drink("elixir").hp, 100);

        // The others grant STATES, and leave HP alone — that is the point: a potion
        // you drink before the blow, not after.
        let tonic = drink("bulwark_tonic");
        assert_eq!(tonic.barrier, b.consumable.barrier_plates);
        assert_eq!(tonic.hp, 20, "a tonic is not a heal");
        assert_eq!(drink("mending_draught").mending.0, (100.0 * b.consumable.mending_share).round() as i32);
        let dust = drink("ghostdust");
        assert!((dust.evasion - b.consumable.evasion_pct as f64 / 100.0).abs() < 1e-9);
        let philtre = drink("fury_philtre");
        assert_eq!(philtre.adrenaline, b.consumable.adrenaline_amount.min(20));

        // An unknown id still heals, so an older client is never stranded.
        assert!(drink("mystery_bottle").hp > 20);

        // MS-1's trophy line: the same effects, a bigger dose. A potion made from a
        // monster part has to out-do the herb version or nobody would render one.
        assert!(drink("scarab_ward").barrier > tonic.barrier);
        assert!(drink("verdant_draught").mending.0 > drink("mending_draught").mending.0);
        assert!(drink("rimeglass_vial").evasion > dust.evasion);
        assert!(drink("cinderblood_philtre").adrenaline >= philtre.adrenaline);
        assert!(drink("ichor_salve").hp > salve.hp, "ichor should out-heal a salve");
    }

    #[test]
    fn a_mending_draught_gives_a_small_hero_and_a_big_one_the_same_share() {
        let b = balance();
        for max_hp in [37, 40, 500, 1042] {
            let mut hero = player("a", 0);
            (hero.hp, hero.max_hp) = (1, max_hp);
            let mut mob = monster("m1", 500, 0);
            mob.speed_stat = 0;
            let mut battle = Battle::new("b".into(), EncounterClass::Standard, vec![hero], vec![mob], &b, 42);
            battle.skip_opening();
            battle.fighters[0].speed_stat = 0;
            let _ = battle.resolve_item(0, Some("mending_draught"), None, None);
            let over = battle.regen_every * battle.mending_drips as u64;
            for _ in 0..over / 2 {
                battle.tick();
            }
            let half = battle.fighters[0].hp - 1;
            for _ in 0..over {
                battle.tick();
            }
            let due = (f64::from(max_hp) * b.consumable.mending_share).round() as i32;
            assert_eq!(battle.fighters[0].hp - 1, due, "of {max_hp}");
            assert!(half > due / 3 && half < due, "{half} of {due} half way");
            assert_eq!(battle.fighters[0].regen_stacks, 0, "a finished one leaves room for another");
        }
    }

    #[test]
    fn a_quintessence_raises_the_fallen_nearer_to_whole_than_a_salt_does() {
        let b = balance();
        let raise = |item: &str| -> i32 {
            let mut down = player("down", 5);
            down.alive = false;
            down.hp = 0;
            down.max_hp = 100;
            let mut battle = Battle::new(
                "b".into(),
                EncounterClass::Standard,
                vec![player("a", 5), down],
                vec![monster("m1", 500, 1)],
                &b,
                42,
            );
            let actor = battle.idx("a").unwrap();
            let _ = battle.resolve_item(actor, Some(item), Some("down"), None);
            let i = battle.idx("down").unwrap();
            assert!(battle.fighters[i].alive, "{item} did not revive");
            battle.fighters[i].hp
        };
        let salt = raise("waking_salt");
        let quint = raise("quintessence");
        assert!(quint > salt, "quintessence {quint} vs salt {salt}");
        assert!(quint <= 100, "a revive cannot overshoot max HP: {quint}");
    }

    #[test]
    fn a_fury_philtre_is_inert_on_a_class_with_no_adrenaline() {
        let b = balance();
        let mut caster = player("psy", 5);
        caster.adrenaline_max = 0;
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![caster],
            vec![monster("m1", 500, 1)],
            &b,
            42,
        );
        let i = battle.idx("psy").unwrap();
        let _ = battle.resolve_item(i, Some("fury_philtre"), None, None);
        assert_eq!(battle.fighters[i].adrenaline, 0, "banked rage it cannot hold");
    }

    /// **`def` answers a blade; `ward` answers a spell.** Both are subtracted from ABILITY
    /// damage, and each only from its own half — the split the whole stat exists for.
    ///
    /// Before `ward`, non-physical ability damage was subtracted by NOTHING: `def` is only
    /// consulted for a basic attack, so a boss that fights with fire and breath ignored every
    /// point of armour a party had earned, and no gear could gate it.
    #[test]
    fn def_answers_a_blade_and_ward_answers_a_spell() {
        let b = balance();
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("a", 1)],
            vec![monster("m", 500, 1)],
            &b,
            42,
        );
        let i = battle.idx("a").unwrap();
        battle.fighters[i].def = 30;
        battle.fighters[i].ward = 0;
        battle.fighters[i].max_hp = 100_000;
        battle.fighters[i].hp = 100_000;

        let hit = |bt: &mut Battle, ty: DamageType| -> i32 {
            let before = bt.fighters[i].hp;
            let _ = bt.apply_ability_damage(i, 100, ty);
            before - bt.fighters[i].hp
        };

        // Armour, and no ward: the sword is blunted, the fire is not.
        let slash = hit(&mut battle, DamageType::Slash);
        let fire = hit(&mut battle, DamageType::Fire);
        assert_eq!(slash, 70, "def should have taken 30 off a physical ability");
        assert_eq!(fire, 100, "def must NOT reduce fire — that is what ward is for");

        // Now swap which stat the hero has, and the answers swap with it.
        battle.fighters[i].def = 0;
        battle.fighters[i].ward = 30;
        assert_eq!(hit(&mut battle, DamageType::Slash), 100, "ward must not stop a blade");
        assert_eq!(hit(&mut battle, DamageType::Fire), 70, "ward should have blunted the fire");

        // True damage answers to neither, which is the whole point of it.
        battle.fighters[i].def = 60;
        battle.fighters[i].ward = 60;
        assert_eq!(hit(&mut battle, DamageType::None), 100, "true damage was mitigated");
    }

    /// Neither stat can make a hero untouchable: `damage_floor_fraction` bounds the
    /// subtraction the same way it bounds a basic attack, so stacking ward is a discount and
    /// never an immunity. (Immunity is what `damage_modifiers` is for, deliberately.)
    #[test]
    fn no_amount_of_ward_makes_an_ability_free() {
        let b = balance();
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("a", 1)],
            vec![monster("m", 500, 1)],
            &b,
            42,
        );
        let i = battle.idx("a").unwrap();
        battle.fighters[i].max_hp = 100_000;
        battle.fighters[i].hp = 100_000;
        battle.fighters[i].ward = 100_000;
        let before = battle.fighters[i].hp;
        let _ = battle.apply_ability_damage(i, 100, DamageType::Fire);
        let dealt = before - battle.fighters[i].hp;
        assert!(dealt >= 25, "the floor should keep at least a quarter through: {dealt}");
        assert!(dealt < 100);
    }

    /// "of the Furnace" pays on what you DEAL, and "of the Aegis" on what you take — the two
    /// halves the user asked for, and they compose: a bigger fire still meets the target's
    /// armour and its profile afterwards.
    #[test]
    fn element_affixes_cut_both_ways() {
        let b = balance();
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("a", 1)],
            vec![monster("m", 100_000, 1)],
            &b,
            42,
        );
        let a = battle.idx("a").unwrap();
        let m = battle.idx("m").unwrap();
        battle.active_actor = Some(a);

        let deal = |bt: &mut Battle| -> i32 {
            let before = bt.fighters[m].hp;
            let _ = bt.apply_ability_damage(m, 100, DamageType::Fire);
            before - bt.fighters[m].hp
        };
        let plain = deal(&mut battle);

        // +50% fire dealt.
        battle.fighters[a].element_power.insert(DamageType::Fire, 1.5);
        let hotter = deal(&mut battle);
        assert!(hotter > plain, "element power did nothing: {plain} -> {hotter}");

        // …and it is ELEMENT-specific, not a flat damage bonus.
        let ice_before = battle.fighters[m].hp;
        let _ = battle.apply_ability_damage(m, 100, DamageType::Ice);
        let ice = ice_before - battle.fighters[m].hp;
        assert_eq!(ice, plain, "fire power should not amplify ice");

        // The defensive twin: ward blunts what arrives, whatever the attacker stacked.
        battle.fighters[m].ward = 40;
        let warded = deal(&mut battle);
        assert!(warded < hotter, "ward did not reduce an amplified spell");
    }

    /// An AFFLICTION holds until something lifts it; a BOON still fades. Outlasting a debuff
    /// by standing still is not a decision, and a permanent Barrier is not a buff.
    #[test]
    fn afflictions_hold_and_boons_fade() {
        let b = balance();
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("a", 1)],
            vec![monster("m", 500, 1)],
            &b,
            42,
        );
        let i = battle.idx("a").unwrap();
        battle.fighters[i].max_hp = 100_000;
        battle.fighters[i].hp = 100_000;
        // Both applied with a SHORT expiry, so only the classification can save one.
        let soon = battle.tick_count + 1;
        battle.fighters[i].timed_statuses.push(("poison".into(), soon));
        battle.fighters[i].timed_statuses.push(("hasted".into(), soon));

        battle.tick_count += 10;
        let _ = battle.start_of_turn(i);

        let held: Vec<String> =
            battle.fighters[i].timed_statuses.iter().map(|(n, _)| n.clone()).collect();
        assert!(held.contains(&"poison".to_string()), "poison wore off on its own: {held:?}");
        assert!(!held.contains(&"hasted".to_string()), "haste never faded: {held:?}");
    }

    /// …and a cure is what lifts it, leaving boons alone — a cleanse that stripped your own
    /// Barrier would be a trap.
    #[test]
    fn a_cure_lifts_every_affliction_and_no_boon() {
        let b = balance();
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("a", 1)],
            vec![monster("m", 500, 1)],
            &b,
            42,
        );
        let i = battle.idx("a").unwrap();
        let far = battle.tick_count + 10_000;
        for n in ["poison", "web", "marked", "blinded", "hasted"] {
            battle.fighters[i].timed_statuses.push((n.to_string(), far));
        }
        let fx = battle.cure(i, meld_proto::statuses::Family::All);
        assert_eq!(fx.len(), 4, "should have lifted the four afflictions, got {fx:?}");
        let held: Vec<String> =
            battle.fighters[i].timed_statuses.iter().map(|(n, _)| n.clone()).collect();
        assert_eq!(held, vec!["hasted".to_string()], "left holding {held:?}");
    }

    /// The earliest mender row in the game has to be able to lift one, or a party that
    /// catches something at level 5 simply carries it for the rest of the dive.
    #[test]
    fn a_poultice_draws_the_poison_out() {
        let b = balance();
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("k", 5), player("h", 5)],
            vec![monster("m", 500, 1)],
            &b,
            42,
        );
        let keeper = battle.idx("k").unwrap();
        let hurt = battle.idx("h").unwrap();
        battle.fighters[keeper].class_key = "keeper".into();
        battle.fighters[hurt].hp = 1;
        let far = battle.tick_count + 10_000;
        battle.fighters[hurt].timed_statuses.push(("poison".into(), far));

        let target = battle.fighters[hurt].combatant_id.clone();
        let _ = battle
            .resolve_keeper(keeper, "poultice", Some(&target), None)
            .expect("poultice resolves");
        assert!(
            !battle.fighters[hurt]
                .timed_statuses
                .iter()
                .any(|(n, _)| n == "poison"),
            "the poultice healed but left the poison in"
        );
    }

    /// A cure answers a CONDITION, not a checklist. A poultice draws venom out and has
    /// nothing to say about being blinded — only a Panacea answers everything, and it is
    /// priced like it.
    #[test]
    fn a_cure_is_specific_and_only_a_panacea_is_not() {
        use meld_proto::statuses::Family;
        let b = balance();
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("a", 1)],
            vec![monster("m", 500, 1)],
            &b,
            42,
        );
        let i = battle.idx("a").unwrap();
        let far = battle.tick_count + 10_000;
        let load = |bt: &mut Battle| {
            bt.fighters[i].timed_statuses.clear();
            for n in ["poison", "web", "blinded", "dread", "hasted"] {
                bt.fighters[i].timed_statuses.push((n.to_string(), far));
            }
        };
        let held = |bt: &Battle| -> Vec<String> {
            bt.fighters[i].timed_statuses.iter().map(|(n, _)| n.clone()).collect()
        };

        load(&mut battle);
        let _ = battle.cure(i, Family::Venom);
        assert!(!held(&battle).contains(&"poison".into()), "venom should lift poison");
        assert!(held(&battle).contains(&"blinded".into()), "venom cured a blindness");
        assert!(held(&battle).contains(&"dread".into()), "venom cured a dread");

        load(&mut battle);
        let _ = battle.cure(i, Family::All);
        assert_eq!(held(&battle), vec!["hasted".to_string()], "a Panacea should answer all four");
    }

    fn submit(battle: &mut Battle, who: &str, action: BattleActionKind, at: Option<&str>, skill: Option<&str>, item: Option<&str>) -> Result<Vec<Event>, Reject> {
        let id = format!("{who}-{}", battle.tick_count());
        battle.submit(who, id, action, at.map(|t| vec![t.into()]), skill.map(Into::into), item.map(Into::into))
    }

    fn fell(battle: &mut Battle, who: &str) {
        let i = battle.idx(who).unwrap();
        battle.fighters[i].alive = false;
        battle.fighters[i].hp = 0;
    }

    #[test]
    fn an_item_that_can_do_nothing_is_refused_and_costs_no_turn() {
        let mut battle =
            Battle::new("b".into(), EncounterClass::Standard, vec![player("a", 50), player("d", 1)], vec![monster("m", 500, 1)], &balance(), 42);
        tick_to_ready(&mut battle, "a");
        for (item, why) in [("waking_salt", "nobody had fallen"), ("francisca", "only a Smithwright throws it")] {
            assert!(meld_proto::consumables::is_consumable(item), "{item}");
            assert!(submit(&mut battle, "a", BattleActionKind::Item, None, None, Some(item)).is_err(), "{why}");
            assert!(battle.awaiting_turn("a"), "{why}, and it cost the turn");
        }
        fell(&mut battle, "d");
        submit(&mut battle, "a", BattleActionKind::Item, Some("m"), None, Some("waking_salt")).expect("raises");
        let d = battle.idx("d").unwrap();
        assert!(battle.fighters[d].alive && battle.fighters[d].hp > 0);
    }

    #[test]
    fn a_revive_never_stands_a_beaten_creature_back_up() {
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("a", 50), player("d", 1)],
            vec![monster("m", 500, 1), monster("n", 500, 1)],
            &balance(),
            42,
        );
        fell(&mut battle, "d");
        fell(&mut battle, "m");
        tick_to_ready(&mut battle, "a");
        submit(&mut battle, "a", BattleActionKind::Item, Some("m"), None, Some("waking_salt")).expect("raises");
        assert!(!battle.fighters[battle.idx("m").unwrap()].alive, "the creature got up");
        assert!(battle.fighters[battle.idx("d").unwrap()].alive);
    }

    #[test]
    fn revitalize_raises_a_fallen_ally_when_it_is_ordered() {
        for aimed in [Some("d"), None] {
            let mut medic = player("r", 50);
            medic.class_key = "resonant".into();
            medic.level = 60;
            let mut battle =
                Battle::new("b".into(), EncounterClass::Standard, vec![medic, player("d", 1)], vec![monster("m", 500, 1)], &balance(), 42);
            fell(&mut battle, "d");
            tick_to_ready(&mut battle, "r");
            submit(&mut battle, "r", BattleActionKind::Skill, aimed, Some("revitalize"), None).expect("resolves");
            assert!(battle.fighters[battle.idx("d").unwrap()].alive, "aimed at {aimed:?}, and they are still down");
        }
    }

    #[test]
    fn a_knight_out_of_reach_is_out_of_reach_of_a_blow_at_everyone() {
        let mut battle =
            Battle::new("b".into(), EncounterClass::Standard, vec![player("a", 10), player("k", 10)], vec![monster("m", 500, 10)], &balance(), 7);
        let k = battle.idx("k").unwrap();
        battle.fighters[k].phased_until = battle.tick_count() + 100;
        let m = battle.idx("m").unwrap();
        assert_eq!(battle.ability_targets(m, AbilityTarget::AllEnemies), vec![battle.idx("a").unwrap()]);
    }

    #[test]
    fn paying_in_blood_to_mend_a_friend_does_not_end_a_streak() {
        let mut medic = player("r", 50);
        medic.class_key = "resonant".into();
        let mut hurt = player("d", 1);
        hurt.hp = 5;
        let mut battle = Battle::new("b".into(), EncounterClass::Standard, vec![medic, hurt], vec![monster("m", 500, 1)], &balance(), 42);
        tick_to_ready(&mut battle, "r");
        let r = battle.idx("r").unwrap();
        battle.fighters[r].streak = 3;
        submit(&mut battle, "r", BattleActionKind::Skill, Some("d"), Some("transfuse"), None).expect("mends");
        assert_eq!(battle.fighters[r].streak, 3);
    }

    #[test]
    fn an_execute_that_finds_its_target_dead_is_not_an_execute_on_the_next_one() {
        let took = |aimed: &str| {
            let mut guard = player("g", 50);
            guard.class_key = "phoenix_guard".into();
            guard.level = 60;
            let mut battle = Battle::new(
                "b".into(),
                EncounterClass::Standard,
                vec![guard],
                vec![monster("m", 5000, 1), monster("n", 5000, 1)],
                &balance(),
                42,
            );
            fell(&mut battle, "m");
            tick_to_ready(&mut battle, "g");
            submit(&mut battle, "g", BattleActionKind::Skill, Some(aimed), Some("eradication"), None).expect("lands");
            5000 - battle.fighters[battle.idx("n").unwrap()].hp
        };
        assert_eq!(took("m"), took("n"));
    }

    /// A revive at a REACHABLE rung. The only one in the game was a level-255 capstone, so a
    /// party that lost a hero at level 20 had nothing but a rare drop.
    #[test]
    fn a_mender_can_raise_the_fallen_at_rung_fifty() {
        let b = balance();
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("r", 50), player("d", 50)],
            vec![monster("m", 500, 1)],
            &b,
            42,
        );
        let medic = battle.idx("r").unwrap();
        let dead = battle.idx("d").unwrap();
        battle.fighters[medic].class_key = "resonant".into();
        battle.fighters[dead].alive = false;
        battle.fighters[dead].hp = 0;

        let _ = battle.resolve_resonant(medic, "revitalize", dead);
        assert!(battle.fighters[dead].alive, "revitalize left the hero down");
        assert!(battle.fighters[dead].hp > 0);
        // Back at the END of the queue, not with a free turn.
        assert_eq!(battle.fighters[dead].gauge, 0.0);
    }

    /// DREAD forbids going at the thing that frightened you and NOTHING else. The hero keeps
    /// every other option — that is what separates a fear from a stun.
    #[test]
    fn dread_stops_you_facing_the_enemy_and_leaves_the_rest() {
        let b = balance();
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("a", 20)],
            vec![monster("m", 500, 1)],
            &b,
            42,
        );
        let i = battle.idx("a").unwrap();
        battle.fighters[i].gauge = 1.0;
        battle.fighters[i].awaiting = true;
        battle.fighters[i].timed_statuses.push(("dread".into(), u64::MAX));
        let foe = battle.fighters[battle.idx("m").unwrap()].combatant_id.clone();

        let hit = battle.submit(
            &battle.fighters[i].combatant_id.clone(),
            "x1".into(),
            BattleActionKind::Attack,
            Some(vec![foe]),
            None,
            None,
        );
        assert!(hit.is_err(), "a frightened hero attacked the thing it fears");

        // …but defending is still its own choice.
        let guard = battle.submit(
            &battle.fighters[i].combatant_id.clone(),
            "x2".into(),
            BattleActionKind::Defend,
            None,
            None,
            None,
        );
        assert!(guard.is_ok(), "dread should not stop you defending: {guard:?}");
    }

    #[test]
    fn a_frightened_and_confused_hero_is_never_refused_a_defend() {
        let b = balance();
        for seed in 0..40 {
            let mut battle =
                Battle::new("b".into(), EncounterClass::Standard, vec![player("a", 20)], vec![monster("m", 500, 1)], &b, seed);
            let i = battle.idx("a").unwrap();
            (battle.fighters[i].gauge, battle.fighters[i].awaiting) = (1.0, true);
            for n in ["dread", "confused"] {
                battle.fighters[i].timed_statuses.push((n.into(), u64::MAX));
            }
            let guard = battle.submit("a", "x".into(), BattleActionKind::Defend, None, None, None);
            assert!(guard.is_ok(), "seed {seed}: {guard:?}");
            assert_eq!(battle.fighters[battle.idx("m").unwrap()].hp, 500, "seed {seed}: it went at what it fears");
        }
    }

    /// Striking a friend is still allowed, and a blow brings that friend round.
    #[test]
    fn a_dreaded_hero_may_strike_an_ally_but_not_through_a_fallen_one() {
        let b = balance();
        for (standing, allowed) in [(true, true), (false, false)] {
            let heroes = vec![player("a", 20), player("c", 20)];
            let mut battle = Battle::new(
                "b".into(),
                EncounterClass::Standard,
                heroes,
                vec![monster("m", 500, 1)],
                &b,
                42,
            );
            let (i, ally) = (battle.idx("a").unwrap(), battle.idx("c").unwrap());
            for h in [i, ally] {
                battle.fighters[h].timed_statuses.push(("dread".into(), u64::MAX));
            }
            battle.fighters[i].gauge = 1.0;
            battle.fighters[i].awaiting = true;
            (battle.fighters[ally].max_hp, battle.fighters[ally].hp) = (10_000, 10_000);
            battle.fighters[ally].dodge = 0.0;
            if !standing {
                (battle.fighters[ally].alive, battle.fighters[ally].hp) = (false, 0);
            }
            let foe_hp = battle.fighters[battle.idx("m").unwrap()].hp;
            let friend = Some(vec!["c".to_string()]);
            let hit = battle.submit("a", "x".into(), BattleActionKind::Attack, friend, None, None);
            assert_eq!(hit.is_ok(), allowed, "standing {standing}: {hit:?}");
            assert_eq!(battle.fighters[battle.idx("m").unwrap()].hp, foe_hp);
            assert_eq!(battle.has(ally, "dread"), !allowed);
        }
    }

    /// A BLOW BRINGS YOU ROUND — and a heal takes the wheel back from a frenzy. Both are how a
    /// party answers a condition without carrying the right bottle.
    #[test]
    fn a_hit_wakes_you_and_a_heal_calms_you() {
        let b = balance();
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("a", 20)],
            vec![monster("m", 500, 1)],
            &b,
            42,
        );
        let i = battle.idx("a").unwrap();
        battle.fighters[i].max_hp = 10_000;
        battle.fighters[i].hp = 5_000;
        for n in ["dread", "confused", "frenzied"] {
            battle.fighters[i].timed_statuses.push((n.to_string(), u64::MAX));
        }

        let _ = battle.apply_damage_reaching(i, 10, true);
        let held = |bt: &Battle| -> Vec<String> {
            bt.fighters[i].timed_statuses.iter().map(|(n, _)| n.clone()).collect()
        };
        assert!(!held(&battle).contains(&"dread".into()), "a blow left the dread");
        assert!(!held(&battle).contains(&"confused".into()), "a blow left the confusion");
        assert!(held(&battle).contains(&"frenzied".into()), "a blow should NOT calm a frenzy");

        let _ = battle.apply_heal(i, 50);
        assert!(!held(&battle).contains(&"frenzied".into()), "healing left the frenzy");
    }

    /// DG-22: a wasting is closed by a teammate's heal and by nothing a hero does for itself.
    #[test]
    fn only_a_teammates_heal_closes_a_wasting() {
        let b = balance();
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("a", 20), player("c", 20)],
            vec![monster("m", 500, 1)],
            &b,
            42,
        );
        let [me, friend, foe] = ["a", "c", "m"].map(|id| battle.idx(id).unwrap());
        battle.fighters[me].hp = 1;
        battle.fighters[me].timed_statuses.push(("wasting".into(), u64::MAX));
        for (healer, closes) in [(me, false), (foe, false), (friend, true)] {
            battle.active_actor = Some(healer);
            let _ = battle.apply_heal(me, 5);
            assert_eq!(!battle.has(me, "wasting"), closes, "healed by {healer}");
        }
        assert!(
            b.battle.wasting_dot_fraction > b.battle.explorer_field_dressing_fraction,
            "a lone Explorer heals itself faster than the wound drains it"
        );
    }

    /// A party where nobody can act is DEAD, not deadlocked. Paralysis skips the turn, so
    /// without this the creatures would work through a party standing still — the unbounded
    /// soft-lock a gauge cap used to cause.
    #[test]
    fn a_wholly_paralysed_party_is_a_defeat() {
        let b = balance();
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("a", 20), player("c", 20)],
            vec![monster("m", 500, 1)],
            &b,
            42,
        );
        let a = battle.idx("a").unwrap();
        let c = battle.idx("c").unwrap();
        battle.fighters[a].timed_statuses.push(("paralyzed".into(), u64::MAX));
        let mut events = Vec::new();
        battle.check_terminal(&mut events);
        assert!(events.is_empty(), "one paralysed hero is not a wipe");

        battle.fighters[c].timed_statuses.push(("paralyzed".into(), u64::MAX));
        battle.check_terminal(&mut events);
        assert!(
            events.iter().any(|e| matches!(
                e,
                Event::Ended { outcome: BattleOutcome::Defeat }
            )),
            "a wholly paralysed party should be a defeat, got {events:?}"
        );
    }

    /// CONFUSION rolls BOTH halves — what you do and who you do it to. A confusion that only
    /// mis-aims is a targeting penalty; the point is that the order you gave is not the order
    /// that happens.
    #[test]
    fn confusion_scrambles_the_action_and_the_target() {
        let b = balance();
        let mut actions = std::collections::HashSet::new();
        let mut targets = std::collections::HashSet::new();
        // Many rolls, because "random" is the assertion — one sample proves nothing.
        for seed in 0..60u64 {
            let mut battle = Battle::new(
                "b".into(),
                EncounterClass::Standard,
                vec![player("a", 40), player("b", 40)],
                vec![monster("m", 5_000, 1)],
                &b,
                seed,
            );
            let i = battle.idx("a").unwrap();
            battle.fighters[i].class_key = "resonant".into();
            battle.fighters[i].timed_statuses.push(("confused".into(), u64::MAX));
            let (act, skill, target) =
                battle.scramble(i, BattleActionKind::Attack, None);
            actions.insert(format!("{act:?}:{}", skill.unwrap_or_default()));
            targets.insert(target.map(|t| t[0].clone()).unwrap_or_default());
        }
        assert!(actions.len() > 2, "the action barely varies: {actions:?}");
        assert!(targets.len() > 1, "it always hits the same combatant: {targets:?}");
        // …and it can land on a friend, which is the whole flavour of the thing.
        assert!(targets.iter().any(|t| t == "b" || t == "a"), "never once hit its own side");
    }

    /// PARALYSIS can be broken by WILL — a slim hope, and a high-Will hero has a better one.
    /// Without a way out that is not a cure, a party with no mender simply loses.
    #[test]
    fn will_can_break_a_paralysis() {
        let b = balance();
        let odds = |wll: i32| -> f64 {
            (b.affliction.paralysis_break_base + b.affliction.paralysis_break_per_wll * wll as f64)
                .min(b.affliction.paralysis_break_cap)
        };
        assert!(odds(200) > odds(10), "Will should matter to breaking free");
        assert!(odds(10) > 0.0, "even a frail hero gets a chance");
        assert!(odds(100_000) <= b.affliction.paralysis_break_cap, "the cap should hold");
        assert!(
            b.affliction.paralysis_break_cap < 1.0,
            "paralysis must never be shruggable outright, or curing it is pointless"
        );

        // And it actually fires. TWO heroes on purpose: one paralysed hero alone IS a wholly
        // paralysed party, which is an instant defeat, so a solo fixture ends the battle
        // before a single break can be rolled.
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("a", 40), player("c", 40)],
            vec![monster("m", 5_000, 1)],
            &b,
            7,
        );
        let i = battle.idx("a").unwrap();
        battle.fighters[i].wll = 400;
        battle.fighters[i].timed_statuses.push(("paralyzed".into(), u64::MAX));
        // The fixture's second argument is SPEED, not level — at 40 the gauge takes ~130
        // ticks to fill, so a 400-tick budget only buys about three attempts and a run of bad
        // luck reads as a broken feature.
        let mut freed = false;
        for _ in 0..4_000 {
            let _ = battle.tick();
            if !battle.fighters[i].timed_statuses.iter().any(|(n, _)| n == "paralyzed") {
                freed = true;
                break;
            }
        }
        assert!(freed, "a 400-Will hero never broke a paralysis in 4000 ticks");
    }

    /// A passive Regen DRIP must not cancel a frenzy. It fires at the top of every turn, so
    /// letting it count would make any party carrying Regen — which the Resonant hands out
    /// party-wide — flatly immune to the condition, and a condition a passive cancels is not a
    /// condition. A DELIBERATE heal still ends it.
    #[test]
    fn regen_does_not_calm_a_frenzy_but_a_heal_does() {
        let b = balance();
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("a", 40), player("c", 40)],
            vec![monster("m", 5_000, 1)],
            &b,
            11,
        );
        let i = battle.idx("a").unwrap();
        battle.fighters[i].max_hp = 1_000;
        battle.fighters[i].hp = 500;
        battle.fighters[i].regen = 20;
        battle.fighters[i].timed_statuses.push(("frenzied".into(), u64::MAX));

        let _ = battle.start_of_turn(i);
        assert!(
            battle.has(i, "frenzied"),
            "the Regen drip cancelled a frenzy — any party with a Resonant would be immune"
        );

        let _ = battle.apply_heal(i, 50);
        assert!(!battle.has(i, "frenzied"), "a deliberate heal should end it");
    }

    /// A CONFUSED hero did not choose the order that gets rolled, so it must never be told no.
    /// Refusing it would report an Adrenaline cost for a skill the player never pressed, leave
    /// the turn unspent, and re-roll on the next attempt.
    #[test]
    fn a_scrambled_order_never_rejects_the_players_turn() {
        let b = balance();
        // A Hunter with NO banked Adrenaline: every skill it owns is refusable, so a scramble
        // lands on an unaffordable one often.
        for seed in 0..40u64 {
            let mut battle = Battle::new(
                "b".into(),
                EncounterClass::Standard,
                vec![player("a", 40), player("c", 40)],
                vec![monster("m", 5_000, 1)],
                &b,
                seed,
            );
            let i = battle.idx("a").unwrap();
            battle.fighters[i].class_key = "hunter".into();
            battle.fighters[i].level = 40;
            battle.fighters[i].adrenaline = 0;
            battle.fighters[i].gauge = 1.0;
            battle.fighters[i].awaiting = true;
            battle.fighters[i].timed_statuses.push(("confused".into(), u64::MAX));
            let me = battle.fighters[i].combatant_id.clone();
            let foe = battle.fighters[battle.idx("m").unwrap()].combatant_id.clone();

            let out = battle.submit(
                &me,
                format!("a{seed}"),
                BattleActionKind::Attack,
                Some(vec![foe]),
                None,
                None,
            );
            assert!(
                out.is_ok(),
                "seed {seed}: a confused hero was refused its own scrambled order: {out:?}"
            );
        }
    }

    #[test]
    fn a_branded_attack_exploits_a_creature_s_weakness() {
        let b = balance();
        // Creature elemental profiles already existed; what AD-3 adds is a hero
        // whose swing HAS a type, so the profile finally cuts both ways.
        let mut fire_weak = monster("m1", 500, 1);
        fire_weak.damage_modifiers.insert(DamageType::Fire, 2.0);
        let mut fire_tough = monster("m2", 500, 1);
        fire_tough.damage_modifiers.insert(DamageType::Fire, 0.5);

        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("a", 1)],
            vec![fire_weak, fire_tough],
            &b,
            42,
        );
        let raw = 60;
        let weak_i = battle.idx("m1").unwrap();
        let tough_i = battle.idx("m2").unwrap();

        // The same blow, branded FIRE, against opposite profiles.
        let hot = battle.apply_typed_damage(weak_i, raw, DamageType::Fire);
        assert_eq!(hot[0].modifier_flag, Some(ModifierFlag::Weak));
        let cold = battle.apply_typed_damage(tough_i, raw, DamageType::Fire);
        assert_eq!(cold[0].modifier_flag, Some(ModifierFlag::Resist));
        assert!(
            hot[0].amount.unwrap() > cold[0].amount.unwrap(),
            "a brand must matter: {:?} vs {:?}",
            hot[0].amount,
            cold[0].amount
        );

        // An UNBRANDED swing is untyped, so neither profile applies — which is
        // exactly the gap AD-3 closes.
        let plain = battle.apply_typed_damage(weak_i, raw, DamageType::None);
        assert_eq!(plain[0].modifier_flag, None);
    }

    #[test]
    fn elemental_modifiers_flag_weak_resist_immune_and_absorb() {
        let b = balance();
        // Four players with distinct FIRE profiles; one fire-slinging monster.
        let mk = |id: &str, m: Option<f64>| {
            let mut p = player(id, 1);
            p.hp = 400;
            p.max_hp = 400;
            if let Some(v) = m {
                p.damage_modifiers.insert(DamageType::Fire, v);
            }
            p
        };
        // Single-target picks the weakest; give distinct HP so targeting is fixed.
        // Instead: test via apply_typed_damage directly for precision.
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![
                mk("weak", Some(2.0)),
                mk("resist", Some(0.5)),
                mk("immune", Some(0.0)),
                mk("absorb", Some(-1.0)),
            ],
            vec![monster("m1", 500, 1)],
            &b,
            42,
        );
        let raw = 100;
        let idx = |bt: &Battle, id: &str| bt.idx(id).unwrap();

        let i = idx(&battle, "weak");
        let fx = battle.apply_typed_damage(i, raw, DamageType::Fire);
        assert_eq!(fx[0].modifier_flag, Some(ModifierFlag::Weak));
        assert_eq!(fx[0].amount, Some(200));

        let i = idx(&battle, "resist");
        let fx = battle.apply_typed_damage(i, raw, DamageType::Fire);
        assert_eq!(fx[0].modifier_flag, Some(ModifierFlag::Resist));
        assert_eq!(fx[0].amount, Some(50));

        let i = idx(&battle, "immune");
        let fx = battle.apply_typed_damage(i, raw, DamageType::Fire);
        assert_eq!(fx[0].modifier_flag, Some(ModifierFlag::Immune));
        assert_eq!(fx[0].amount, Some(0));
        assert_eq!(player_hp(&battle, "immune"), 400, "immunity takes nothing");

        let i = idx(&battle, "absorb");
        let hp_before = player_hp(&battle, "absorb");
        let fx = battle.apply_typed_damage(i, raw, DamageType::Fire);
        assert_eq!(fx[0].modifier_flag, Some(ModifierFlag::Absorb));
        assert!(matches!(fx[0].kind, EffectKind::Heal));
        assert!(player_hp(&battle, "absorb") >= hp_before, "absorption heals");

        // Untyped (pure) damage carries no flag and ignores the profile.
        let i = idx(&battle, "weak");
        let fx = battle.apply_typed_damage(i, raw, DamageType::None);
        assert_eq!(fx[0].modifier_flag, None);
        assert_eq!(fx[0].amount, Some(100));
    }

    #[test]
    fn hp_threshold_gates_a_desperation_ability() {
        let b = balance();
        let mut m = monster("m1", 500, 300);
        // Only ability: a self-heal gated to HP ≤ 50%. At full HP the pool is
        // empty, so the monster basic-attacks instead.
        m.abilities = vec![MonsterAbility {
            form: None,
            tell: None,
            ability_kind: "mend".into(),
            callout_text: "Mend!".into(),
            weight: 100_000,
            cooldown_ticks: 0,
            telegraph_ticks: 0,
            when: Some(Condition::Injured),
            min_level: 1,
            effects: vec![meld_proto::abilities::AbilityEffect {
                effect_kind: AbilityEffectKind::Heal,
                scaling_base: Some(ScalingBase::MaxHp),
                coefficient: Some(0.25),
                damage_type: None,
                target: AbilityTarget::SelfCast,
                status_name: None,
                duration_ticks: None,
                steal_target_kind: None,
            }],
        }];
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("a", 1)],
            vec![m],
            &b,
            42,
        );
        let (_, resolutions) = run_until_monster_acts(&mut battle, 50);
        assert_eq!(
            resolutions[0].action,
            BattleActionKind::Attack,
            "full-HP monster can't use its desperation heal"
        );
    }

    /// DG-37: a creature reads Injured at half health and Extremis at a tenth, says so on the
    /// wire, and a hero never does.
    #[test]
    fn a_creature_is_injured_at_half_and_in_extremis_at_a_tenth() {
        let b = balance();
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("a", 1)],
            vec![monster("m1", 1000, 1)],
            &b,
            42,
        );
        let m = battle.fighters.iter().position(|f| f.combatant_id == "m1").unwrap();
        let a = battle.fighters.iter().position(|f| f.combatant_id == "a").unwrap();
        let at = |battle: &mut Battle, hp: i32| {
            battle.fighters[m].hp = hp;
            (battle.fighters[m].condition(), battle.fighters[m].build_wire_statuses())
        };
        let injured = (b.battle.injured_hp_fraction * 1000.0) as i32;
        let extremis = (b.battle.extremis_hp_fraction * 1000.0) as i32;
        assert_eq!(at(&mut battle, injured + 1).0, None);
        let (c, wire) = at(&mut battle, injured);
        assert_eq!(c, Some(Condition::Injured));
        assert!(wire.iter().any(|s| s == "injured") && !wire.iter().any(|s| s == "extremis"));
        let (c, wire) = at(&mut battle, extremis);
        assert_eq!(c, Some(Condition::Extremis));
        assert!(wire.iter().any(|s| s == "extremis") && !wire.iter().any(|s| s == "injured"));
        battle.fighters[a].hp = 1;
        assert_eq!(battle.fighters[a].condition(), None, "a hero has no condition");
    }

    /// DG-37: an ability gated on Extremis stays out of the pool while the creature is only
    /// Injured, and an Injured one stays in it once the creature is in Extremis.
    #[test]
    fn an_extremis_skill_waits_for_extremis() {
        let b = balance();
        let pick = |hp: i32, when: Condition| {
            let mut m = monster("m1", 1000, 300);
            m.hp = hp;
            let mut nuke = spec_ability(0, vec![dmg_effect(1.0, DamageType::Fire)]);
            nuke.when = Some(when);
            m.abilities = vec![nuke];
            let mut battle =
                Battle::new("b".into(), EncounterClass::Standard, vec![player("a", 1)], vec![m], &b, 42);
            run_until_monster_acts(&mut battle, 50).1[0].action
        };
        let injured = (b.battle.injured_hp_fraction * 1000.0) as i32;
        let extremis = (b.battle.extremis_hp_fraction * 1000.0) as i32;
        assert_eq!(pick(injured, Condition::Extremis), BattleActionKind::Attack);
        assert_eq!(pick(extremis, Condition::Extremis), BattleActionKind::Skill);
        assert_eq!(pick(extremis, Condition::Injured), BattleActionKind::Skill);
    }

    #[test]
    fn min_level_gates_the_pool_like_the_spec_spider() {
        let b = balance();
        let mut young = monster("m1", 500, 300);
        young.level = 1;
        // A high-level-only nuke: the L1 spawn can't roll it.
        let mut nuke = spec_ability(0, vec![dmg_effect(5.0, DamageType::Poison)]);
        nuke.min_level = 20;
        young.abilities = vec![nuke];
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![player("a", 1)],
            vec![young],
            &b,
            42,
        );
        let (_, resolutions) = run_until_monster_acts(&mut battle, 50);
        assert_eq!(
            resolutions[0].action,
            BattleActionKind::Attack,
            "a L1 creature only knows its basic attack"
        );
    }

    #[test]
    fn poison_status_ticks_damage_at_the_victims_turn() {
        let b = balance();
        let mut m = monster("m1", 500, 300);
        m.abilities = vec![spec_ability(
            0,
            vec![meld_proto::abilities::AbilityEffect {
                effect_kind: AbilityEffectKind::Status,
                scaling_base: None,
                coefficient: None,
                damage_type: None,
                target: AbilityTarget::SingleEnemy,
                status_name: Some("poison".into()),
                duration_ticks: Some(600),
                steal_target_kind: None,
            }],
        )];
        let mut p = player("a", 120);
        p.hp = 400;
        p.max_hp = 400;
        let mut battle = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![p],
            vec![m],
            &b,
            42,
        );
        // Let the monster poison the player, then let the player's gauge fill
        // and submit an action — the DoT fires in its start-of-turn upkeep.
        let mut poisoned = false;
        for _ in 0..200 {
            for ev in battle.tick() {
                if let Event::Resolved(r) = &ev {
                    if r.effects.iter().any(|e| e.status.as_deref() == Some("poison")) {
                        poisoned = true;
                    }
                }
                if let Event::TurnReady { combatant_id } = &ev {
                    if combatant_id == "a" && poisoned {
                        let evs = battle
                            .submit("a", uuid_str(), BattleActionKind::Defend, None, None, None)
                            .unwrap();
                        let dot: i32 = evs
                            .iter()
                            .filter_map(|e| match e {
                                Event::Resolved(r) => Some(
                                    r.effects
                                        .iter()
                                        .filter(|fx| {
                                            fx.target_id == "a"
                                                && matches!(fx.kind, EffectKind::Damage)
                                        })
                                        .filter_map(|fx| fx.amount)
                                        .sum::<i32>(),
                                ),
                                _ => None,
                            })
                            .sum();
                        // poison_dot_fraction of 400 max HP (5% → 20).
                        let expected =
                            ((400.0_f64) * b.battle.poison_dot_fraction).round() as i32;
                        assert_eq!(dot, expected, "poison ticked at turn start");
                        return;
                    }
                }
            }
        }
        panic!("player never got a poisoned turn");
    }

    fn uuid_str() -> String {
        use std::sync::atomic::{AtomicU64, Ordering};
        static N: AtomicU64 = AtomicU64::new(0);
        format!("act-{}", N.fetch_add(1, Ordering::Relaxed))
    }

    /// ⚠️ STANDING HAS TO REACH THE CLIENT, and for a long time it did not.
    /// `Battle::encounter_class` classes the whole ENCOUNTER, so nothing told the client
    /// which creature in a fight was the champion — an elite was wire-identical to a
    /// footsoldier. Anything that wants to treat a champion differently in battle depends
    /// on this token existing.
    #[test]
    fn a_champions_standing_rides_the_wire() {
        let mut f = monster("m1", 40, 50);
        assert!(
            !f.to_wire().statuses.iter().any(|s| s.starts_with("enc:")),
            "the rank and file carry no standing"
        );
        f.encounter_class = EncounterClass::Elite;
        assert!(f.to_wire().statuses.contains(&"enc:elite".to_string()));
        f.encounter_class = EncounterClass::Gatekeeper;
        assert!(f.to_wire().statuses.contains(&"enc:gatekeeper".to_string()));
    }

    /// FS-4: a fighter's `boss_kind` rides the wire as a `boss:<key>` status,
    /// the same channel hero `class:` already uses — absent when it's empty
    /// (a plain creature, no boss identity).
    #[test]
    fn boss_kind_surfaces_as_a_wire_status() {
        let mut m = monster("m1", 500, 300);
        m.boss_kind = "ironmaw".to_string();
        let wire = m.to_wire();
        assert!(wire.statuses.contains(&"boss:ironmaw".to_string()));

        let plain = monster("m2", 500, 300);
        assert!(!plain.to_wire().statuses.iter().any(|s| s.starts_with("boss:")));
    }
}

#[cfg(test)]
mod profession_class_tests {
    use super::*;

    /// Two heroes and one slow creature. The classes are only a label here — the kits
    /// are resolved by skill key, so the resolver is what is under test.
    fn bench(count: usize) -> Battle {
        let b = Balance::load_default().unwrap();
        let allies: Vec<Fighter> = (0..count)
            .map(|i| {
                Fighter::new(
                    format!("h{i}"),
                    CombatantKind::Player,
                    Some("p".to_string()),
                    None,
                    1,
                    40,
                    12,
                    3,
                    10,
                )
            })
            .collect();
        let mut mob = Fighter::new(
            "m0".to_string(),
            CombatantKind::Monster,
            None,
            Some("beast".to_string()),
            1,
            200,
            5,
            2,
            1,
        );
        mob.faction = "beast".to_string();
        Battle::new("b".into(), EncounterClass::Standard, allies, vec![mob], &b, 7)
    }

    // A Smithwright's job in a fight is to keep everyone else upright: the Bulwark is
    // Barrier for the WHOLE party, and Tempering Blow makes somebody ELSE hit harder.
    // Neither costs a resource, because the class pays in its own slow turns.
    #[test]
    fn a_smithwright_shields_the_party_and_sharpens_an_ally() {
        let mut b = bench(2);
        let (smith, ally) = (0usize, 1usize);

        b.fighters[smith].level = 255; // the whole ladder, so every rung is testable
        b.fighters[smith].gauge = 1.0;
        let before = b.fighters[ally].atk;
        b.resolve_smithwright(smith, "tempering_blow", Some(&b.fighters[ally].combatant_id.clone()), None)
            .expect("temper");
        assert!(b.fighters[ally].atk > before, "an ally should swing harder");

        b.fighters[smith].gauge = 1.0;
        b.resolve_smithwright(smith, "bulwark", None, None).expect("bulwark");
        assert!(b.fighters[smith].barrier > 0, "the smith is behind it too");
        assert!(b.fighters[ally].barrier > 0, "and so is everyone else");

        // Hammer Fall staggers: it costs the target part of its turn, not just HP.
        let mob = b.fighters.iter().position(|f| f.kind != CombatantKind::Player).unwrap();
        b.fighters[mob].gauge = 0.9;
        b.fighters[smith].gauge = 1.0;
        b.resolve_smithwright(smith, "hammer_fall", Some(&b.fighters[mob].combatant_id.clone()), None)
            .expect("hammer");
        assert!(b.fighters[mob].gauge < 0.9, "dropped iron should stagger");
    }

    // A Keeper mends. Its damage rides Mnd rather than Str — the staff is a pestle —
    // and both of its damaging skills buy time rather than kills.
    #[test]
    fn a_keeper_mends_the_party_and_its_damage_rides_mnd() {
        let mut b = bench(2);
        let (keeper, ally) = (0usize, 1usize);
        b.fighters[keeper].level = 255;

        // Poultice heals AND leaves Regen behind.
        b.fighters[ally].hp = 5;
        b.fighters[keeper].gauge = 1.0;
        b.resolve_keeper(keeper, "poultice", Some(&b.fighters[ally].combatant_id.clone()), None)
            .expect("poultice");
        assert!(b.fighters[ally].hp > 5, "the ally should be mended");
        assert!(b.fighters[ally].regen > 0, "and keep mending");

        // Bloomfield is Regen for everyone.
        b.fighters[keeper].gauge = 1.0;
        b.resolve_keeper(keeper, "bloomfield", None, None).expect("bloomfield");
        assert!(b.fighters[keeper].regen > 0 && b.fighters[ally].regen > 0);

        // Root Snare pushes a foe's turn a long way off.
        let mob = b.fighters.iter().position(|f| f.kind != CombatantKind::Player).unwrap();
        b.fighters[mob].gauge = 0.95;
        b.fighters[keeper].gauge = 1.0;
        b.resolve_keeper(keeper, "root_snare", Some(&b.fighters[mob].combatant_id.clone()), None)
            .expect("snare");
        assert!(b.fighters[mob].gauge < 0.5, "the ground should hold it");
    }

    // Both kits are gated by the same ladder as every other class: a level-1 hero has
    // its first rung and nothing else, and the server is the backstop.
    #[test]
    fn the_new_ladders_gate_like_every_other() {
        for (class, first, later, deepest) in [
            ("smithwright", "hammer_fall", "one_true_forge", "great_work"),
            ("keeper", "thornlash", "terras_gift", "world_tree"),
        ] {
            let at_one = meld_proto::skills::skills_for_class_at(class, 1);
            assert_eq!(at_one.len(), 1, "{class} should open with one rung");
            assert_eq!(at_one[0].key, first);
            assert!(meld_proto::skills::is_unlocked(first, 1));
            assert!(!meld_proto::skills::is_unlocked(later, 1), "{later} is not a level-1 tool");
            // The full kit runs to the ladder's top like everyone else's, and stays
            // inside the width its archetype allows.
            let full = meld_proto::skills::skills_for_class_at(class, 255);
            assert!(full.iter().any(|s| s.key == deepest), "{class} stops short of the top");
            assert!(
                full.len()
                    <= meld_proto::skills::menu_width(meld_proto::skills::archetype(class)),
                "{class} fields {} rows",
                full.len()
            );
        }
    }
}

/// The deep rungs — every class learns something at 49 and again at 100. These fire each
/// one through the real resolver, because a row that reaches the menu and resolves to
/// "unknown skill" costs the player a turn and says nothing.
#[cfg(test)]
mod deep_ladder_tests {
    use super::*;

    /// `heroes` allies and `mobs` creatures, everyone at the level cap so nothing is
    /// gated. The creatures are fat and slow so a resolver's effects can be read off
    /// them without the fight ending underneath the assertion.
    fn field(heroes: usize, mobs: usize) -> Battle {
        let b = Balance::load_default().unwrap();
        let allies: Vec<Fighter> = (0..heroes)
            .map(|i| {
                let mut f = Fighter::new(
                    format!("h{i}"),
                    CombatantKind::Player,
                    Some("p".to_string()),
                    None,
                    255,
                    120,
                    20,
                    3,
                    10,
                );
                f.spell_power = 20;
                f.adrenaline_max = 100;
                f.adrenaline = 100;
                f
            })
            .collect();
        let enemies: Vec<Fighter> = (0..mobs)
            .map(|i| {
                let mut m = Fighter::new(
                    format!("m{i}"),
                    CombatantKind::Monster,
                    None,
                    Some("beast".to_string()),
                    1,
                    4000,
                    5,
                    2,
                    1,
                );
                m.faction = "beast".to_string();
                m
            })
            .collect();
        Battle::new("b".into(), EncounterClass::Standard, allies, enemies, &b, 7)
    }

    fn mobs(b: &Battle) -> Vec<usize> {
        b.fighters
            .iter()
            .enumerate()
            .filter(|(_, f)| f.kind != CombatantKind::Player)
            .map(|(i, _)| i)
            .collect()
    }

    /// Fire `skill` from hero 0 the way a player would — through `resolve_skill`, so the
    /// registry routing is under test too, not just the arm.
    fn cast(b: &mut Battle, skill: &str, target: Option<&str>) {
        b.fighters[0].gauge = 1.0;
        b.fighters[0].class_key = meld_proto::skills::skill_owner(skill).unwrap().into();
        let t = target.map(|s| s.to_string());
        b.resolve_skill(0, t.as_deref(), Some(skill), None)
            .unwrap_or_else(|e| panic!("{skill} did not resolve: {e:?}"));
    }

    /// Every enemy took damage — the shape shared by six of the eleven new rows.
    fn all_enemies_hit(b: &Battle, before: &[i32]) {
        for (n, i) in mobs(b).into_iter().enumerate() {
            assert!(
                b.fighters[i].hp < before[n],
                "enemy {n} was untouched by an ALL-enemy ability"
            );
        }
    }

    #[test]
    fn the_world_entire_marks_every_enemy_and_hastes_the_party() {
        let mut b = field(2, 3);
        cast(&mut b, "the_world_entire", None);
        for i in mobs(&b) {
            assert!(b.is_marked(i), "an enemy was left unmarked");
        }
        for a in [0usize, 1] {
            assert!(b.has_timed_status(a, HASTE_STATUS), "ally {a} was not hastened");
        }
    }

    #[test]
    fn iron_lung_heals_harder_than_second_wind_and_leaves_regen() {
        let mut b = field(1, 1);
        b.fighters[0].hp = 1;
        cast(&mut b, "second_wind", None);
        let plain = b.fighters[0].hp;
        assert_eq!(b.fighters[0].regen, 0, "Second Wind grants no Regen");

        let mut b = field(1, 1);
        b.fighters[0].hp = 1;
        cast(&mut b, "iron_lung", None);
        assert!(b.fighters[0].hp > plain, "the upgrade should heal harder");
        assert!(b.fighters[0].regen > 0, "and keep closing the wound");
        // The upgrade costs what the row it replaced cost — the economy does not move.
        assert_eq!(b.fighters[0].adrenaline, 100 - b.hunter_second_wind_cost);
    }

    #[test]
    fn apex_predator_is_frenzy_turned_on_the_whole_pack() {
        let mut b = field(1, 3);
        let before: Vec<i32> = mobs(&b).into_iter().map(|i| b.fighters[i].hp).collect();
        cast(&mut b, "apex_predator", None);
        all_enemies_hit(&b, &before);
        assert_eq!(b.fighters[0].adrenaline, 100 - b.hunter_frenzy_cost);
    }

    /// A Hunter skill is refused unless its cost is banked — the upgrades are Hunter
    /// abilities, so they answer to the same bank.
    #[test]
    fn the_deep_hunter_rows_still_answer_to_adrenaline() {
        for skill in ["iron_lung", "apex_predator"] {
            let mut b = field(1, 2);
            b.fighters[0].adrenaline = 0;
            b.fighters[0].gauge = 1.0;
            assert!(
                b.resolve_skill(0, None, Some(skill), None).is_err(),
                "{skill} resolved on an empty bank"
            );
        }
    }

    #[test]
    fn assassinate_ignores_armour_backstab_only_dents() {
        // A wall of armour is where the upgrade earns its level: Backstab leaves a
        // quarter of it standing, Assassinate leaves none.
        let armoured = |skill: &str| -> i32 {
            let mut b = field(1, 1);
            let m = mobs(&b)[0];
            b.fighters[m].def = 40;
            let before = b.fighters[m].hp;
            let id = b.fighters[m].combatant_id.clone();
            b.fighters[0].dodge = 0.0;
            b.fighters[m].hp = before;
            cast(&mut b, skill, Some(&id));
            before - b.fighters[m].hp
        };
        assert!(
            armoured("assassinate") > armoured("backstab"),
            "the upgrade should bite deeper through armour"
        );
    }

    #[test]
    fn grand_larceny_robs_every_enemy_at_once() {
        let mut b = field(1, 3);
        for i in mobs(&b) {
            b.fighters[i].gauge = 0.9;
        }
        let before: Vec<i32> = mobs(&b).into_iter().map(|i| b.fighters[i].hp).collect();
        cast(&mut b, "grand_larceny", None);
        all_enemies_hit(&b, &before);
        for i in mobs(&b) {
            assert!(b.fighters[i].gauge < 0.9, "an enemy kept its tempo");
        }
    }

    #[test]
    fn hallowed_ground_zeroes_every_gauge_and_ascendant_shields_the_party() {
        let mut b = field(2, 3);
        for i in mobs(&b) {
            b.fighters[i].gauge = 0.95;
        }
        let before: Vec<i32> = mobs(&b).into_iter().map(|i| b.fighters[i].hp).collect();
        cast(&mut b, "hallowed_ground", None);
        all_enemies_hit(&b, &before);
        for i in mobs(&b) {
            assert_eq!(b.fighters[i].gauge, 0.0, "a gauge survived the consecration");
        }

        let mut b = field(2, 3);
        let before: Vec<i32> = mobs(&b).into_iter().map(|i| b.fighters[i].hp).collect();
        cast(&mut b, "phoenix_ascendant", None);
        all_enemies_hit(&b, &before);
        for a in [0usize, 1] {
            assert!(b.fighters[a].barrier > 0, "ally {a} got no Barrier from the fire");
        }
    }

    #[test]
    fn anvil_chorus_sharpens_everyone_and_the_great_work_does_all_three() {
        let mut b = field(3, 1);
        let before: Vec<i32> = (0..3).map(|a| b.fighters[a].atk).collect();
        cast(&mut b, "anvil_chorus", None);
        for (a, was) in before.iter().enumerate() {
            assert!(b.fighters[a].atk > *was, "ally {a} was not sharpened");
        }

        let mut b = field(3, 1);
        for f in b.fighters.iter_mut().take(3) {
            f.hp = 10;
        }
        let before: Vec<i32> = (0..3).map(|a| b.fighters[a].atk).collect();
        cast(&mut b, "great_work", None);
        for (a, was) in before.iter().enumerate() {
            assert!(b.fighters[a].hp > 10, "ally {a} was not healed");
            assert!(b.fighters[a].barrier > 0, "ally {a} got no Barrier");
            assert!(b.fighters[a].atk > *was, "ally {a} was not sharpened");
        }
    }

    #[test]
    fn thorn_grove_holds_the_room_and_the_world_tree_does_all_three() {
        let mut b = field(2, 3);
        for i in mobs(&b) {
            b.fighters[i].gauge = 0.9;
        }
        let before: Vec<i32> = mobs(&b).into_iter().map(|i| b.fighters[i].hp).collect();
        cast(&mut b, "thorn_grove", None);
        all_enemies_hit(&b, &before);
        for i in mobs(&b) {
            assert!(b.fighters[i].gauge < 0.9, "an enemy walked through the thorns");
        }

        let mut b = field(2, 1);
        for a in [0usize, 1] {
            b.fighters[a].hp = 10;
        }
        cast(&mut b, "world_tree", None);
        for a in [0usize, 1] {
            assert!(b.fighters[a].hp > 10, "ally {a} was not healed");
            assert!(b.fighters[a].barrier > 0, "ally {a} got no Barrier");
            assert!(b.fighters[a].regen > 0, "ally {a} got no Regen");
        }
    }

    /// The Keeper's damage rides Mnd, not Str — including the new all-enemy rung, which
    /// would otherwise quietly become the one Keeper row that wants a sword.
    #[test]
    fn thorn_grove_rides_mnd_like_the_rest_of_the_kit() {
        let hit = |power: i32| -> i32 {
            let mut b = field(1, 1);
            b.fighters[0].spell_power = power;
            let m = mobs(&b)[0];
            let before = b.fighters[m].hp;
            cast(&mut b, "thorn_grove", None);
            before - b.fighters[m].hp
        };
        assert!(hit(60) > hit(20), "more Mnd should mean more thorns");
    }

    /// Gravity Vortex SLOWS the line rather than capping its gauge, and the difference is
    /// whether the enemy ever acts again. Creature speed is a fixed constant while a hero's
    /// climbs with Dex, so a deep Psyker takes several turns per creature turn — a cap at
    /// half would knock the creature back below the line every time it approached one.
    #[test]
    fn gravity_vortex_slows_the_line_but_never_locks_it() {
        let b = Balance::load_default().unwrap();
        // A Psyker four times the creature's speed: the worst case for a cap.
        let mut p = Fighter::new("p".into(), CombatantKind::Player, Some("pl".into()), None,
            255, 400, 20, 3, 400);
        p.focus_max = 5;
        p.spell_power = 20;
        let mut m = Fighter::new("m".into(), CombatantKind::Monster, None,
            Some("beast".into()), 1, 400000, 5, 2, 100);
        m.faction = "beast".into();
        let mut bt = Battle::new("b".into(), EncounterClass::Standard, vec![p], vec![m], &b, 7);
        // Seat the Focus through the real submit path (a Psyker never reaches
        // `resolve_skill`), then let the fight run and count the creature's turns.
        // The engine acts for creatures itself, so the proof that one still gets turns is
        // that the Psyker takes damage — and that the creature's gauge passes the halfway
        // line a cap would have pinned it under.
        let start_hp = bt.fighters[0].hp;
        let mut seated = false;
        let mut peak_gauge = 0.0f64;
        for n in 0..6000 {
            for ev in bt.tick() {
                if let Event::TurnReady { combatant_id } = ev {
                    if combatant_id == "p" {
                        let op = if seated { "hold" } else { "cast:gravity_vortex" };
                        seated = true;
                        let _ = bt.submit(
                            "p",
                            format!("a{n}"),
                            BattleActionKind::Skill,
                            Some(vec!["m".into()]),
                            Some(op.into()),
                            None,
                        );
                    }
                }
            }
            peak_gauge = peak_gauge.max(bt.fighters[1].gauge);
        }
        assert!(seated, "the Focus was never seated");
        assert!(
            bt.fighters[0].hp < start_hp,
            "Gravity Vortex locked the creature out entirely — it never landed a blow"
        );
        assert!(
            peak_gauge > 0.5,
            "the creature's gauge never passed 0.5 (peak {peak_gauge:.2}) — that is a cap, not a slow"
        );
    }

    /// A once-a-fight call is refused on the second ask — and it is SPENT centrally, on
    /// any successful resolve, rather than by each arm remembering to push its own key.
    #[test]
    fn a_once_a_fight_call_is_refused_the_second_time() {
        for key in [
            "now",
            "the_world_entire",
            "iron_lung",
            "pin_the_prey",
            "grand_larceny",
            "hallowed_ground",
            "phoenix_ascendant",
            "anvil_chorus",
            "great_work",
            "world_tree",
            "eternal_bloom",
        ] {
            let mut b = field(2, 3);
            let def = meld_proto::skills::skill(key).unwrap();
            b.fighters[0].class_key = def.class.to_string();
            b.fighters[0].adrenaline = 100;
            b.fighters[0].gauge = 1.0;
            b.resolve_skill(0, None, Some(key), None)
                .unwrap_or_else(|e| panic!("{key} did not resolve: {e:?}"));
            assert!(
                b.fighters[0].once_spent.iter().any(|s| s == key),
                "{key} was not marked spent"
            );
            b.fighters[0].adrenaline = 100;
            b.fighters[0].gauge = 1.0;
            assert!(
                b.resolve_skill(0, None, Some(key), None).is_err(),
                "{key} resolved twice in one battle"
            );
        }
    }

    /// Pin the Prey and Grand Larceny are the pack versions of Snare and Mug: everything
    /// on the other side is hit, slowed, and — for the Shifter — robbed.
    #[test]
    fn the_once_a_fight_calls_reach_the_whole_pack() {
        let mut b = field(1, 3);
        b.fighters[0].adrenaline = 100;
        for i in mobs(&b) {
            b.fighters[i].gauge = 0.9;
        }
        let before: Vec<i32> = mobs(&b).into_iter().map(|i| b.fighters[i].hp).collect();
        cast(&mut b, "pin_the_prey", None);
        all_enemies_hit(&b, &before);
        for i in mobs(&b) {
            assert!(b.fighters[i].gauge < 0.9, "Pin the Prey left an enemy its tempo");
        }

        let mut b = field(1, 3);
        for i in mobs(&b) {
            b.fighters[i].gauge = 0.9;
        }
        let before: Vec<i32> = mobs(&b).into_iter().map(|i| b.fighters[i].hp).collect();
        cast(&mut b, "grand_larceny", None);
        all_enemies_hit(&b, &before);
        // A Mug robs, so every enemy is pilfered rather than merely hit.
        let thefts = b
            .pending_events
            .iter()
            .filter(|e| matches!(e, Event::Pilfered { .. }))
            .count();
        assert_eq!(thefts, 3, "Grand Larceny picked {thefts} of 3 pockets");
    }

    /// Every heal, Barrier and Regen is a FRACTION of the recipient, so a deep hero gets
    /// proportionally what a shallow one does. Flat grants are what made the Keeper stop
    /// healing around level 30 while the Resonant kept scaling.
    #[test]
    fn a_mend_is_worth_the_same_share_at_any_level() {
        let share = |max_hp: i32, skill: &str| -> f64 {
            let mut b = field(2, 1);
            for a in [0usize, 1] {
                b.fighters[a].max_hp = max_hp;
                b.fighters[a].hp = max_hp / 2;
            }
            b.fighters[0].class_key = "keeper".into();
            let before = b.fighters[1].hp;
            cast(&mut b, skill, None);
            (b.fighters[1].hp - before) as f64 / max_hp as f64
        };
        for skill in ["terras_gift", "world_tree"] {
            let shallow = share(60, skill);
            let deep = share(600, skill);
            assert!(shallow > 0.0, "{skill} healed nothing");
            assert!(
                (shallow - deep).abs() < 0.02,
                "{skill} is worth {shallow:.3} of a shallow hero and {deep:.3} of a deep one"
            );
        }
    }

    /// The Smithwright's buff is a share of the ally's OWN attack, so it keeps mattering.
    #[test]
    fn a_temper_is_worth_the_same_share_at_any_attack() {
        let share = |atk: i32| -> f64 {
            let mut b = field(2, 1);
            b.fighters[0].class_key = "smithwright".into();
            b.fighters[1].atk = atk;
            b.fighters[1].base_atk = atk;
            let before = b.fighters[1].atk;
            let id = b.fighters[1].combatant_id.clone();
            b.fighters[0].gauge = 1.0;
            b.resolve_skill(0, Some(&id), Some("tempering_blow"), None).expect("temper");
            (b.fighters[1].atk - before) as f64 / atk as f64
        };
        let (weak, strong) = (share(20), share(300));
        assert!((weak - strong).abs() < 0.02, "temper is {weak:.3} then {strong:.3}");

        // Each stack is a share of BASE attack, so stacking is linear rather than
        // compounding — computed off the current value and added, five casts would be
        // 2x rather than 1.75x — and the sixth is refused by the shared ceiling.
        let mut b = field(2, 1);
        b.fighters[0].class_key = "smithwright".into();
        let base = b.fighters[1].atk;
        let id = b.fighters[1].combatant_id.clone();
        let per_stack = ((base as f64) * 0.15).round() as i32;
        for _ in 0..8 {
            b.fighters[0].gauge = 1.0;
            b.resolve_skill(0, Some(&id), Some("tempering_blow"), None).expect("temper");
        }
        let cap = b.max_effect_stacks as i32;
        assert_eq!(
            b.fighters[1].atk,
            base + per_stack * cap,
            "eight casts should be {cap} stacks of {per_stack} on {base}"
        );
        assert_eq!(b.fighters[1].atk_stacks, b.max_effect_stacks);
    }

    /// **Every lasting effect answers to ONE ceiling**, and Regen decays like the Barrier
    /// beside it. Regen used to have neither: it accumulated without limit and never
    /// faded, so turns spent on it bought permanent, ever-growing party sustain.
    #[test]
    fn a_lasting_effect_caps_at_five_stacks_and_regen_decays() {
        let b0 = Balance::load_default().unwrap();
        let cap = b0.battle.max_effect_stacks;
        assert_eq!(cap, 5, "the ceiling is the number the player learns once");

        // Regen: ten grants, five stacks, and each one a real increase.
        let mut b = field(1, 1);
        let mut seen = Vec::new();
        for _ in 0..10 {
            b.grant_regen(0, 0.05);
            seen.push(b.fighters[0].regen);
        }
        assert_eq!(b.fighters[0].regen_stacks, cap, "regen ignored the ceiling");
        assert_eq!(seen[cap as usize - 1], seen[9], "regen kept growing past the cap");
        assert!(seen[0] < seen[cap as usize - 1], "stacking did nothing");

        // …and it drains, handing the stacks back when it is spent.
        b.skip_opening();
        for f in &mut b.fighters {
            f.speed_stat = 0;
        }
        let mut sheds = 0;
        while b.fighters[0].regen > 0 && sheds < 200 {
            for _ in 0..b.regen_fades_every {
                b.tick();
            }
            sheds += 1;
        }
        assert!(sheds < 200, "Regen never decayed away");
        assert_eq!(b.fighters[0].regen_stacks, 0, "spent Regen kept its stacks");

        // Barrier and Evasion answer to the same number.
        let mut b = field(1, 1);
        for _ in 0..10 {
            b.grant_barrier(0, 10);
            b.grant_evasion(0, 0.05);
        }
        assert_eq!(b.fighters[0].barrier, cap as i32, "plates ignored the ceiling");
        assert_eq!(b.fighters[0].evasion_stacks, cap, "evasion ignored the ceiling");
    }

    /// The client does not ask the player to aim a party buff or an all-enemy sweep, so
    /// it sends no target for them. A resolver that still DEMANDS one rejects every real
    /// cast — which is how Grand Larceny shipped broken for exactly as long as its test
    /// passed a target the client would never send.
    #[test]
    fn an_ability_that_needs_no_aim_resolves_without_one() {
        for def in meld_proto::skills::SKILLS {
            if def.target.needs_pick() || def.class == "psyker" {
                continue;
            }
            let mut b = field(2, 2);
            b.fighters[0].class_key = def.class.to_string();
            b.fighters[0].gauge = 1.0;
            let out = b.resolve_skill(0, None, Some(def.key), None);
            assert!(
                out.is_ok(),
                "{} ({}) needs no aim but refused an unaimed cast: {out:?}",
                def.name,
                def.key
            );
        }
    }

    /// Every ability in the registry resolves. The routing is by owner now, but a class
    /// whose resolver has no arm for a key it owns still fails at the last moment — as
    /// a rejected turn, in a fight, which is the worst place to find out.
    #[test]
    fn every_registered_ability_resolves_rather_than_rejecting_as_unknown() {
        for def in meld_proto::skills::SKILLS {
            // The Psyker's Foci are seated through `resolve_psyker`, never here.
            if def.class == "psyker" {
                continue;
            }
            let mut b = field(2, 2);
            b.fighters[0].class_key = def.class.to_string();
            b.fighters[0].gauge = 1.0;
            let target = b.fighters[mobs(&b)[0]].combatant_id.clone();
            let out = b.resolve_skill(0, Some(&target), Some(def.key), None);
            assert!(
                !matches!(&out, Err(Reject::ValidationError(m)) if m.contains("unknown")),
                "{} ({}) has no resolver arm: {out:?}",
                def.name,
                def.key
            );
        }
    }

}

#[cfg(test)]
mod grouping_and_cover {
    use super::*;

    pub(super) fn balance() -> Balance {
        Balance::load_default().unwrap()
    }

    pub(super) fn hero(id: &str, player: &str) -> Fighter {
        let mut f = Fighter::new(
            id.into(),
            CombatantKind::Player,
            Some(player.into()),
            Some(id.into()),
            1,
            200,
            40,
            0,
            50,
        );
        f.basic_attack_type = DamageType::Slash;
        f
    }

    pub(super) fn foe(id: &str, group: u32, back: bool) -> Fighter {
        let mut f = Fighter::new(
            id.into(),
            CombatantKind::Monster,
            None,
            Some(id.into()),
            1,
            10_000,
            10,
            0,
            1,
        );
        f.group_id = Some(group);
        f.back_row = back;
        f
    }

    fn arena(allies: Vec<Fighter>, enemies: Vec<Fighter>) -> Battle {
        let b = balance();
        Battle::new("b".into(), EncounterClass::Standard, allies, enemies, &b, 7)
    }

    fn hp_of(b: &Battle, id: &str) -> i32 {
        b.fighters.iter().find(|f| f.combatant_id == id).map(|f| f.hp).unwrap()
    }

    fn strike(b: &mut Battle, attacker: &str, target: &str, dmg: i32) {
        let ai = b.fighters.iter().position(|f| f.combatant_id == attacker).unwrap();
        let ti = b.fighters.iter().position(|f| f.combatant_id == target).unwrap();
        b.active_actor = Some(ai);
        b.apply_damage_reaching(ti, dmg, true);
        b.active_actor = None;
    }

    /// The rank's whole point: a sword lands soft on the rear while the front takes it all.
    #[test]
    fn a_back_rank_softens_a_physical_blow_and_a_front_rank_does_not() {
        let mut b = arena(vec![hero("h", "p1")], vec![foe("front", 0, false), foe("rear", 0, true)]);
        strike(&mut b, "h", "front", 100);
        strike(&mut b, "h", "rear", 100);
        let (front_lost, rear_lost) = (10_000 - hp_of(&b, "front"), 10_000 - hp_of(&b, "rear"));
        assert_eq!(front_lost, 100, "the front rank took a softened blow");
        assert!(rear_lost < front_lost, "the rear took {rear_lost} of a 100 blow");
    }

    fn lost_to(b: &mut Battle, attacker: &str, target: &str) -> i32 {
        let before = hp_of(b, target);
        strike(b, attacker, target, 100);
        before - hp_of(b, target)
    }

    /// Read from what every tick sends, which is only rebuilt when something in it changed.
    fn says_surrounded(b: &mut Battle, id: &str) -> bool {
        b.tick();
        let mut views = b.gauge_views();
        views.find(|v| v.0 == id).unwrap().3.iter().any(|s| s == meld_proto::statuses::SURROUNDED)
    }

    /// However hard one party hits, it stands on one side.
    #[test]
    fn two_parties_strip_a_packs_back_row_until_one_of_them_is_down() {
        let mut b = arena(vec![hero("a", "p1"), hero("b", "p1")], vec![foe("rear", 0, true)]);
        let covered = lost_to(&mut b, "a", "rear");
        assert!(covered < 100 && lost_to(&mut b, "b", "rear") == covered && !says_surrounded(&mut b, "rear"));

        b.join(vec![hero("c", "p2")]);
        assert_eq!(lost_to(&mut b, "a", "rear"), 100);
        assert!(says_surrounded(&mut b, "rear") && !says_surrounded(&mut b, "a"));

        let c = b.idx("c").unwrap();
        b.fall(c);
        b.tick();
        assert_eq!(lost_to(&mut b, "a", "rear"), covered);
        assert!(!says_surrounded(&mut b, "rear"));
    }

    #[test]
    fn two_packs_strip_the_heroes_back_row_until_one_of_them_is_down() {
        let mut caster = hero("caster", "p1");
        caster.back_row = true;
        (caster.hp, caster.max_hp) = (10_000, 10_000);
        let mut b = arena(vec![hero("tank", "p1"), caster], vec![foe("m", 0, false)]);
        let covered = lost_to(&mut b, "m", "caster");
        assert!(covered < 100 && !says_surrounded(&mut b, "caster"));

        let mut late = foe("late", 1, false);
        late.front = 1;
        b.join(vec![late]);
        assert_eq!(lost_to(&mut b, "m", "caster"), 100);
        assert!(says_surrounded(&mut b, "caster") && !says_surrounded(&mut b, "m"));

        let late = b.idx("late").unwrap();
        b.fall(late);
        b.tick();
        assert_eq!(lost_to(&mut b, "m", "caster"), covered);
    }

    #[test]
    fn a_pack_at_the_partys_back_hits_harder_until_the_party_turns_to_it() {
        let harder = |b: &Battle| (100.0 * b.behind_damage_mult).round() as i32;
        let mut tank = hero("tank", "p1");
        (tank.hp, tank.max_hp) = (10_000, 10_000);
        let mut b = arena(vec![tank], vec![foe("m", 0, false)]);
        let (mut late, mut last) = (foe("late", 1, false), foe("last", 2, false));
        (late.front, last.front) = (1, 2);
        b.join(vec![late, last]);
        assert!(harder(&b) > 100);
        assert_eq!(lost_to(&mut b, "m", "tank"), 100, "the pack it is facing");
        assert_eq!(lost_to(&mut b, "late", "tank"), harder(&b));
        assert_eq!(lost_to(&mut b, "last", "tank"), harder(&b));
        assert_eq!(lost_to(&mut b, "tank", "late"), 100, "only heroes have their backs turned");

        let m = b.idx("m").unwrap();
        b.fall(m);
        assert_eq!(lost_to(&mut b, "late", "tank"), 100, "it has turned round");
        assert_eq!(lost_to(&mut b, "last", "tank"), harder(&b));
    }

    #[test]
    fn nobody_steps_in_front_of_a_surrounded_back_row() {
        let mut caster = hero("caster", "p1");
        caster.back_row = true;
        let mut b = arena(vec![hero("tank", "p1"), caster], vec![foe("m", 0, false)]);
        let stepped_in = |b: &mut Battle| (0..200).filter(|_| b.covered(&[0, 1], 1) == 0).count();
        assert!(stepped_in(&mut b) > 0);
        let mut late = foe("late", 1, false);
        late.front = 1;
        b.join(vec![late]);
        assert_eq!(stepped_in(&mut b), 0);
    }

    /// A spell reached the back rank at full force before any of this, and must still.
    #[test]
    fn the_rear_never_softened_anything_but_a_physical_blow() {
        let mut b = arena(vec![hero("h", "p1")], vec![foe("rear", 0, true)]);
        let ti = b.fighters.iter().position(|f| f.combatant_id == "rear").unwrap();
        b.active_actor = Some(0);
        b.apply_damage_reaching(ti, 100, false);
        assert_eq!(10_000 - hp_of(&b, "rear"), 100, "a spell was softened by a back rank");
    }

    /// The martial answer to a formation. Before ranged weapons the back rank was a
    /// caster's problem and a swordsman's wall; a bow shoots over the front line.
    #[test]
    fn a_reaching_weapon_lands_on_the_rear_at_full_force() {
        let mut b = arena(vec![hero("h", "p1")], vec![foe("rear", 0, true)]);
        strike(&mut b, "h", "rear", 100);
        let softened = 10_000 - hp_of(&b, "rear");
        assert!(softened < 100, "the rank did not soften a melee blow at all");

        let mut b = arena(vec![hero("archer", "p1")], vec![foe("rear", 0, true)]);
        b.fighters[0].reach = true;
        strike(&mut b, "archer", "rear", 100);
        assert_eq!(10_000 - hp_of(&b, "rear"), 100, "a bow was stopped by a front rank");
    }

    /// Reach is the ATTACKER's property, not the target's — it must not leak into what the
    /// rear does to everyone else's blows.
    #[test]
    fn one_archer_does_not_expose_the_rear_to_the_whole_party() {
        let mut b = arena(
            vec![hero("archer", "p1"), hero("swordsman", "p1")],
            vec![foe("rear", 0, true)],
        );
        b.fighters[0].reach = true;
        strike(&mut b, "archer", "rear", 100);
        let shot = 10_000 - hp_of(&b, "rear");
        strike(&mut b, "swordsman", "rear", 100);
        let swung = (10_000 - hp_of(&b, "rear")) - shot;
        assert_eq!(shot, 100, "the bow did not reach");
        assert!(swung < shot, "the swordsman inherited the archer's reach");
    }

    /// Reach answers a RANK. It is not a damage bonus, and must do nothing to a front rank.
    #[test]
    fn reach_is_worth_nothing_against_a_front_rank() {
        let mut b = arena(vec![hero("archer", "p1")], vec![foe("front", 0, false)]);
        b.fighters[0].reach = true;
        strike(&mut b, "archer", "front", 100);
        assert_eq!(10_000 - hp_of(&b, "front"), 100, "reach changed a front-rank blow");
    }

    /// The other half of reach, and the reason an archer stands at the back at all: a bow
    /// fired from the rear loses nothing. Without this a Hunter pays the back row's damage
    /// penalty for standing exactly where its weapon is meant to be used.
    #[test]
    fn a_ranged_weapon_loses_nothing_by_being_fired_from_the_back() {
        let b = arena(vec![hero("h", "p1")], vec![foe("x", 0, false)]);
        let front = b.rank_attack_mult(0, true);

        let mut b = arena(vec![hero("h", "p1")], vec![foe("x", 0, false)]);
        b.fighters[0].back_row = true;
        let swung_from_back = b.rank_attack_mult(0, true);

        let mut b = arena(vec![hero("h", "p1")], vec![foe("x", 0, false)]);
        b.fighters[0].back_row = true;
        b.fighters[0].reach = true;
        let shot_from_back = b.rank_attack_mult(0, true);

        assert!(swung_from_back < front, "the back row cost a melee swing nothing");
        assert_eq!(shot_from_back, front, "a bow was weakened by being fired from the back");
    }

    /// Reach cancels the RANK, not the rules. A non-physical hit was never weakened by the
    /// back row in the first place, and reach must not become a general damage bonus.
    #[test]
    fn reach_changes_nothing_a_rank_was_not_already_deciding() {
        let mut b = arena(vec![hero("h", "p1")], vec![foe("x", 0, false)]);
        b.fighters[0].reach = true;
        assert_eq!(b.rank_attack_mult(0, false), 1.0);
        assert_eq!(b.rank_attack_mult(0, true), 1.0, "a front-rank archer got a bonus");
    }

    /// The Keeper's kit rides Mnd — its own comments say so twice, "the staff is a pestle,
    /// not a sword" — and a caster gives up nothing against a back rank. Routed through the
    /// PHYSICAL path it did both wrong: answered `def` instead of `ward`, and once creatures
    /// had ranks it was halved against an enemy rear, which is the one thing a caster is
    /// meant to be immune to.
    #[test]
    fn a_keepers_damage_reaches_a_back_rank_like_every_other_caster() {
        let b = balance();
        let mut keeper = hero("k", "p1");
        keeper.class_key = "keeper".into();
        keeper.spell_power = 200;
        let front = foe("front", 0, false);
        let mut rear = foe("rear", 0, true);
        rear.max_hp = 10_000;
        let mut bt = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![keeper],
            vec![front, rear],
            &b,
            7,
        );
        let fi = bt.fighters.iter().position(|f| f.combatant_id == "front").unwrap();
        let ri = bt.fighters.iter().position(|f| f.combatant_id == "rear").unwrap();
        bt.active_actor = Some(0);
        bt.apply_ability_damage(fi, 300, DamageType::Mind);
        bt.apply_ability_damage(ri, 300, DamageType::Mind);
        let took = |i: usize| 10_000 - bt.fighters[i].hp;
        assert_eq!(
            took(fi),
            took(ri),
            "a Mind attack was softened by a rank: front {} vs rear {}",
            took(fi),
            took(ri)
        );
    }

    /// And the rank still means something to the things it is FOR. If this ever passes
    /// trivially, the rank has stopped working rather than the caster starting to.
    #[test]
    fn a_physical_blow_is_still_softened_by_the_same_rank() {
        let b = balance();
        let mut bt = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![hero("h", "p1")],
            vec![foe("front", 0, false), foe("rear", 0, true)],
            &b,
            7,
        );
        let fi = bt.fighters.iter().position(|f| f.combatant_id == "front").unwrap();
        let ri = bt.fighters.iter().position(|f| f.combatant_id == "rear").unwrap();
        bt.active_actor = Some(0);
        bt.apply_ability_damage(fi, 300, DamageType::Slash);
        bt.apply_ability_damage(ri, 300, DamageType::Slash);
        let took = |i: usize| 10_000 - bt.fighters[i].hp;
        assert!(took(ri) < took(fi), "the rank stopped softening physical blows");
    }
}

#[cfg(test)]
mod thrown_tests {
    use super::*;
    use super::grouping_and_cover::{balance, foe, hero};
    use meld_proto::consumables::{self as con, ConsumableEffect as E};

    /// The all-enemy tier lives on a limited consumable, never on a weapon. A basic attack
    /// that hit everything would scale with pack size, beat a single-target weapon at about
    /// four enemies, and make the back rank, the group tier and every level-20-and-up AoE
    /// ability pointless.
    #[test]
    fn nothing_a_hero_equips_hits_the_whole_encounter() {
        for f in [
            meld_proto::equipment::ItemFamily::Bow,
            meld_proto::equipment::ItemFamily::Sling,
            meld_proto::equipment::ItemFamily::ThrownSpear,
            meld_proto::equipment::ItemFamily::Sword,
            meld_proto::equipment::ItemFamily::Spear,
        ] {
            assert!(f.damage_type().is_some(), "{f:?} has no blow");
        }
        let all_enemy: Vec<&str> = con::CONSUMABLES
            .iter()
            .filter(|c| c.effect == E::ThrownAll)
            .map(|c| c.key)
            .collect();
        assert!(!all_enemy.is_empty(), "the all-enemy tier has nowhere to live");
    }

    /// Every throwable belongs to a profession, and answers armour its own way. Four items
    /// that all cut would be one item with four names.
    #[test]
    fn every_throwable_is_a_professions_work_and_lands_its_own_blow() {
        let thrown: Vec<_> =
            con::CONSUMABLES.iter().filter(|c| c.effect == E::ThrownAll).collect();
        let mut types = std::collections::HashSet::new();
        for t in &thrown {
            assert!(t.only_class.is_some(), "{} is a throwable anyone can use", t.key);
            let dt = t.damage_type.unwrap_or(DamageType::None);
            assert_ne!(dt, DamageType::None, "{} lands untyped — true damage", t.key);
            types.insert(dt);
        }
        assert!(types.len() > 1, "every throwable lands the same blow, so the set is one item");
    }

    /// A class gate that fizzles is a wasted item and a confused player: refuse instead.
    #[test]
    fn a_hero_who_cannot_use_a_throwable_does_not_spend_it() {
        let b = balance();
        let mut wrong = hero("h", "p1");
        wrong.class_key = "explorer".into();
        wrong.atk = 100;
        let mut bt = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![wrong],
            vec![foe("a", 0, false), foe("c", 0, false)],
            &b,
            7,
        );
        let before: Vec<i32> = bt.fighters.iter().map(|f| f.hp).collect();
        bt.active_actor = Some(0);
        let _ = bt.resolve_item(0, Some("francisca"), None, None);
        let after: Vec<i32> = bt.fighters.iter().map(|f| f.hp).collect();
        assert_eq!(before, after, "an Explorer threw a Smithwright's axe");
    }

    /// And in the right hands it lands on everything standing.
    #[test]
    fn a_smithwright_throwing_one_hits_the_whole_encounter() {
        let b = balance();
        let mut smith = hero("s", "p1");
        smith.class_key = "smithwright".into();
        smith.atk = 200;
        let mut bt = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![smith],
            vec![foe("a", 0, false), foe("c", 0, true)],
            &b,
            7,
        );
        bt.active_actor = Some(0);
        let _ = bt.resolve_item(0, Some("francisca"), None, None);
        for id in ["a", "c"] {
            let f = bt.fighters.iter().find(|f| f.combatant_id == id).unwrap();
            assert!(f.hp < f.max_hp, "{id} was not hit by a thrown axe");
        }
    }
}

#[cfg(test)]
mod sweep_tests {
    use super::grouping_and_cover::{balance, foe, hero};
    use super::*;

    fn arena_with(allies: Vec<Fighter>, enemies: Vec<Fighter>) -> Battle {
        Battle::new("b".into(), EncounterClass::Standard, allies, enemies, &balance(), 7)
    }

    fn took(b: &Battle, id: &str) -> i32 {
        let f = b.fighters.iter().find(|f| f.combatant_id == id).unwrap();
        f.max_hp - f.hp
    }

    /// One rank of one group — the intersection of the two structures an encounter already
    /// has. Not the whole group, and not the whole field.
    #[test]
    fn a_sweep_takes_one_rank_of_one_group_and_nothing_else() {
        let mut lasher = hero("h", "p1");
        lasher.sweeps = true;
        lasher.atk = 400;
        let mut b = arena_with(
            vec![lasher],
            vec![
                foe("front_a", 0, false),
                foe("front_b", 0, false),
                foe("rear_a", 0, true),
                foe("other_group", 1, false),
            ],
        );
        let id = b.fighters[0].combatant_id.clone();
        let target = b.fighters.iter().find(|f| f.combatant_id == "front_a").unwrap();
        let tid = target.combatant_id.clone();
        b.fighters[0].gauge = 1.0;
        b.fighters[0].awaiting = true;
        let _ = b.submit(
            &id,
            "a1".into(),
            BattleActionKind::Attack,
            Some(vec![tid]),
            None,
            None,
        );

        assert!(took(&b, "front_a") > 0, "the target was not hit");
        assert!(took(&b, "front_b") > 0, "the rest of the rank was not swept");
        assert_eq!(took(&b, "rear_a"), 0, "the sweep crossed into the other rank");
        assert_eq!(took(&b, "other_group"), 0, "the sweep crossed into another group");
    }

    /// A sweep is a WIDE blow, not several good ones: the bodies beyond the target take a
    /// share. If they took full damage the whip would simply be a better sword.
    #[test]
    fn the_rest_of_the_rank_takes_less_than_the_target() {
        let mut lasher = hero("h", "p1");
        lasher.sweeps = true;
        lasher.atk = 400;
        let mut b = arena_with(
            vec![lasher],
            vec![foe("a", 0, false), foe("c", 0, false)],
        );
        let id = b.fighters[0].combatant_id.clone();
        b.fighters[0].gauge = 1.0;
        b.fighters[0].awaiting = true;
        let _ = b.submit(
            &id,
            "a1".into(),
            BattleActionKind::Attack,
            Some(vec!["a".to_string()]),
            None,
            None,
        );
        assert!(
            took(&b, "c") < took(&b, "a"),
            "a swept body took as much as the target: {} vs {}",
            took(&b, "c"),
            took(&b, "a")
        );
        assert!(took(&b, "c") > 0, "the sweep did nothing to the rest of the rank");
    }

    /// A weapon that does not sweep must not, however many bodies share the rank. Without
    /// this the sweep would be a property of the ENCOUNTER rather than of the weapon.
    #[test]
    fn a_weapon_that_does_not_sweep_hits_one_body() {
        let mut b = arena_with(
            vec![hero("h", "p1")],
            vec![foe("a", 0, false), foe("c", 0, false)],
        );
        let id = b.fighters[0].combatant_id.clone();
        b.fighters[0].gauge = 1.0;
        b.fighters[0].awaiting = true;
        let _ = b.submit(
            &id,
            "a1".into(),
            BattleActionKind::Attack,
            Some(vec!["a".to_string()]),
            None,
            None,
        );
        assert_eq!(took(&b, "c"), 0, "a sword swept a rank");
    }

    /// The trade the whole axis exists for: a sweep should LOSE against one body and WIN
    /// against a full rank. This holds the relationship rather than `sweep_share`, which is
    /// an untuned placeholder pending an MCP measurement.
    #[test]
    fn a_sweep_loses_to_one_body_and_beats_a_full_rank() {
        let b = balance();
        let share = b.battle.sweep_share;
        assert!(share < 1.0, "a swept body takes a full blow, so the whip is a better sword");
        assert!(share > 0.0, "the sweep does nothing, so the axis is decoration");
        // Against a rank of four, the extras alone must be worth more than the single blow
        // the whip gave up — otherwise there is never a reason to carry one.
        assert!(
            share * 3.0 > 1.0,
            "even a full rank of four is worth less than one clean hit ({share} x 3)"
        );
    }
}

#[cfg(test)]
mod creature_aoe_tests {
    use super::grouping_and_cover::{balance, foe, hero};
    use super::*;

    /// A creature's all-enemy ability must not land on its own side. Playing a pack fight
    /// showed a thornback_boar's Trample apparently hitting another thornback_boar, which
    /// `creatures_hostile` says is impossible — so either the targeting is wrong or the
    /// harness is mislabelling. This settles which.
    #[test]
    fn a_creatures_all_enemy_ability_spares_its_own_faction() {
        let b = balance();
        let mut leader = foe("leader", 0, false);
        leader.faction = "beast".into();
        let mut minion = foe("minion", 0, false);
        minion.faction = "beast".into();
        let mut other = foe("fungal_one", 1, false);
        other.faction = "fungal".into();
        let mut bt = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            vec![hero("h", "p1")],
            vec![leader, minion, other],
            &b,
            7,
        );
        let li = bt.fighters.iter().position(|f| f.combatant_id == "leader").unwrap();
        let targets = bt.ability_targets(li, AbilityTarget::AllEnemies);
        let named: Vec<&str> = targets
            .iter()
            .map(|&i| bt.fighters[i].combatant_id.as_str())
            .collect();
        assert!(
            !named.contains(&"minion"),
            "a beast's all-enemy ability targeted another beast: {named:?}"
        );
        assert!(named.contains(&"h"), "it did not target the party at all: {named:?}");
    }
}
