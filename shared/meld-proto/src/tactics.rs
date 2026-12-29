//! What a hero on auto-battle does with its turn (TX-2, `docs/proposals/tactics.md`).
//!
//! A hero has a list of rules read top to bottom, and the first that applies and can be done
//! right now is its order. The abilities come from [`crate::skills`], by what they are for, so a
//! new one is used the day it is written.
//!
//! It is never told that a boss's special move is open: finding out what a boss wants is the
//! player's part of the game.

use crate::common::Combatant;
use crate::consumables::{consumable, ConsumableDef, ConsumableEffect};
use crate::equipment::class_from_key;
use crate::skills::{is_once_per_battle, skills_for_class, skills_for_class_at, Purpose, SkillDef, Target};
use crate::statuses::{cures, family_of, is_affliction, Family, FADING, WEARS_DOWN};

/// One fighter, as the screen knows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Body {
    pub id: String,
    pub hero: bool,
    pub hp: i32,
    pub max_hp: i32,
    pub level: i32,
    pub statuses: Vec<String>,
}

impl Body {
    pub fn of(c: Combatant, hero: bool) -> Self {
        Body { id: c.combatant_id, hero, hp: c.hp, max_hp: c.max_hp, level: c.level, statuses: c.statuses }
    }

    fn wears(&self, status: &str) -> bool {
        self.statuses.iter().any(|s| s == status)
    }

    fn told(&self, token: &str) -> Option<&str> {
        self.statuses.iter().find_map(|s| s.strip_prefix(token))
    }

    fn number(&self, token: &str) -> i32 {
        self.told(token).and_then(|n| n.parse().ok()).unwrap_or(0)
    }

    fn standing(&self) -> bool {
        self.hp > 0 || self.fading()
    }

    fn fading(&self) -> bool {
        self.told(FADING).is_some()
    }

    fn fallen(&self) -> bool {
        self.hero && !self.standing()
    }

    /// Health left, out of 100. One that is dying has none.
    fn health(&self) -> i32 {
        if self.fading() {
            return 0;
        }
        (self.hp as i64 * 100 / self.max_hp.max(1) as i64) as i32
    }

    fn sheltered(&self) -> bool {
        ["barrier:", "regen:", "evasion:"].iter().any(|t| self.number(t) > 0)
    }

    fn great(&self) -> bool {
        ["enc:elite", "enc:gatekeeper"].iter().any(|s| self.wears(s)) || self.told("boss:").is_some()
    }

    /// Being held off, or knocked down already: another knock would do nothing.
    fn steady(&self) -> bool {
        ["gauge_guard", "staggered", "cut_off"].iter().any(|s| self.wears(s))
    }
}

/// When a rule applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    Always,
    /// A living ally, the hero included, has less than this percent of its health.
    AllyBelow(i32),
    MeBelow(i32),
    AllyDown,
    AllyAiling,
    FoeBelow(i32),
    /// An elite or a boss is here.
    GreatFoe,
}

/// What it has the hero do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Do {
    Attack,
    Guard,
    BestBlow,
    Finish,
    Knock,
    Heal,
    Raise,
    Cure,
    Protect,
    Boost,
    /// A call that can be made once a fight.
    Call,
    Potion,
    /// A Psyker's own turn: raise a Focus, deepen one, or let them run.
    Focus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rule {
    pub when: When,
    pub act: Do,
}

const fn rule(when: When, act: Do) -> Rule {
    Rule { when, act }
}

/// How a hero plays when auto-battle gives its orders (TX-5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stance {
    AllOut,
    #[default]
    Steady,
    Careful,
    Save,
}

impl Stance {
    pub const ALL: [Stance; 4] = [Stance::AllOut, Stance::Steady, Stance::Careful, Stance::Save];

    pub fn name(self) -> &'static str {
        match self {
            Stance::AllOut => "All out",
            Stance::Steady => "Steady",
            Stance::Careful => "Careful",
            Stance::Save => "Save strength",
        }
    }

    /// The health an ally drops below before it is healed, and before a bottle is spent on it.
    fn mends_below(self) -> (i32, i32) {
        match self {
            Stance::AllOut => (15, 1),
            Stance::Steady => (35, 35),
            Stance::Careful => (75, 50),
            Stance::Save => (50, 1),
        }
    }

    /// What every class does before anything of its own.
    fn first(self) -> Vec<Rule> {
        let (heal, drink) = self.mends_below();
        vec![
            rule(When::AllyDown, Do::Raise),
            rule(When::AllyBelow(1), Do::Heal),
            rule(When::AllyBelow(1), Do::Potion),
            rule(When::AllyBelow(heal), Do::Heal),
            rule(When::AllyBelow(drink), Do::Potion),
            rule(When::AllyAiling, Do::Cure),
        ]
    }

    /// A class's own rule, as this stance has it.
    fn bend(self, own: Rule) -> Option<Rule> {
        let Rule { when, act } = own;
        let when = match (self, act, when) {
            (Stance::AllOut, Do::Heal | Do::Protect, _) | (Stance::Save, Do::Call, _) => return None,
            (Stance::AllOut, Do::Call, _) | (Stance::Careful, Do::Protect, _) => When::Always,
            (Stance::Careful, Do::Heal, When::AllyBelow(n)) => When::AllyBelow(n.max(75)),
            (Stance::Careful, Do::Heal, When::MeBelow(n)) => When::MeBelow(n.max(75)),
            _ => when,
        };
        Some(Rule { when, act })
    }
}

/// One hero's tactic (TX-4): how it plays by itself, or `None` to follow the player's orders.
pub type Tactic = Option<Stance>;

/// Every tactic there is, in the order they are offered.
pub const TACTICS: [Tactic; 5] =
    [None, Some(Stance::Steady), Some(Stance::AllOut), Some(Stance::Careful), Some(Stance::Save)];

pub fn tactic_name(tactic: Tactic) -> &'static str {
    tactic.map_or("Follow orders", Stance::name)
}

pub fn tactic_about(tactic: Tactic) -> &'static str {
    match tactic {
        None => "You choose every move.",
        Some(Stance::Steady) => "Fights with care, and keeps the big moves for big enemies.",
        Some(Stance::AllOut) => "Uses the big moves right away and rarely heals.",
        Some(Stance::Careful) => "Heals and drinks early, and shields whenever it can.",
        Some(Stance::Save) => "Never uses the big moves, and saves potions for the dying.",
    }
}

/// Each hero's tactic, by place in the party.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct PartyTactics {
    pub heroes: [Tactic; 4],
}

impl PartyTactics {
    /// What was saved. A word this build does not know is a hero who follows orders.
    pub fn read(saved: &str) -> Self {
        let mut kept = Self::default();
        let words = serde_json::from_str::<serde_json::Value>(saved).unwrap_or_default();
        for (at, hero) in kept.heroes.iter_mut().enumerate() {
            *hero = serde_json::from_value(words["heroes"][at].clone()).unwrap_or_default();
        }
        kept
    }

    pub fn of(&self, slot: usize) -> Tactic {
        self.heroes.get(slot).copied().flatten()
    }

    pub fn set(&mut self, slot: Option<usize>, tactic: Tactic) {
        match slot {
            Some(slot) => self.heroes.iter_mut().skip(slot).take(1).for_each(|h| *h = tactic),
            None => self.heroes = [tactic; 4],
        }
    }
}

/// How long auto-battle waits between one order and the next, for the whole party: a person
/// giving every order by hand is no quicker.
pub const BEAT_MS: u64 = 700;

const EXPLORER: &[Rule] = &[
    rule(When::GreatFoe, Do::Call),
    rule(When::Always, Do::Boost),
    rule(When::GreatFoe, Do::Protect),
];
const HUNTER: &[Rule] = &[
    rule(When::MeBelow(40), Do::Heal),
    rule(When::GreatFoe, Do::Call),
    rule(When::Always, Do::BestBlow),
];
const PSYKER: &[Rule] = &[rule(When::Always, Do::Focus)];
const RESONANT: &[Rule] = &[
    rule(When::AllyBelow(60), Do::Heal),
    rule(When::GreatFoe, Do::Protect),
];
const SHIFTER: &[Rule] = &[
    rule(When::MeBelow(75), Do::Protect),
    rule(When::GreatFoe, Do::Call),
    rule(When::Always, Do::BestBlow),
];
const PHOENIX_GUARD: &[Rule] = &[
    rule(When::FoeBelow(50), Do::Finish),
    rule(When::GreatFoe, Do::Call),
    rule(When::GreatFoe, Do::Protect),
    rule(When::Always, Do::Knock),
    rule(When::Always, Do::BestBlow),
];
const SMITHWRIGHT: &[Rule] = &[
    rule(When::AllyBelow(50), Do::Heal),
    rule(When::GreatFoe, Do::Call),
    rule(When::GreatFoe, Do::Protect),
    rule(When::GreatFoe, Do::Boost),
    rule(When::Always, Do::BestBlow),
];
const KEEPER: &[Rule] = &[
    rule(When::AllyBelow(60), Do::Heal),
    rule(When::GreatFoe, Do::Protect),
    rule(When::Always, Do::Knock),
    rule(When::Always, Do::BestBlow),
];
const IRON_HULL: &[Rule] = &[
    rule(When::GreatFoe, Do::Call),
    rule(When::GreatFoe, Do::Protect),
    rule(When::MeBelow(75), Do::Protect),
    rule(When::Always, Do::Knock),
    rule(When::Always, Do::BestBlow),
];
const RIFT_KNIGHT: &[Rule] = &[
    rule(When::MeBelow(50), Do::Protect),
    rule(When::GreatFoe, Do::Call),
    rule(When::GreatFoe, Do::Boost),
    rule(When::Always, Do::BestBlow),
];
/// A class nobody has written habits for still fights.
const ANYONE: &[Rule] = &[rule(When::Always, Do::BestBlow)];

/// What a class does in `stance`, in the order it thinks of it.
pub fn habits(class: &str, stance: Stance) -> Habits {
    let own = match class {
        "explorer" => EXPLORER,
        "hunter" => HUNTER,
        "psyker" => PSYKER,
        "resonant" => RESONANT,
        "shifter" => SHIFTER,
        "phoenix_guard" => PHOENIX_GUARD,
        "smithwright" => SMITHWRIGHT,
        "keeper" => KEEPER,
        "iron_hull" => IRON_HULL,
        "rift_knight" => RIFT_KNIGHT,
        _ => ANYONE,
    };
    let mut rules = stance.first();
    rules.extend(own.iter().filter_map(|r| stance.bend(*r)));
    Habits { rules, sparing: stance == Stance::Save }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Habits {
    pub rules: Vec<Rule>,
    /// Nothing that can only be used once is, save a bottle for somebody who is dying.
    pub sparing: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Attack,
    Guard,
    Skill(&'static str),
    Item(&'static str),
    /// A Psyker's `cast` or `reinforce`, and which Focus.
    Focus(&'static str, &'static str),
    /// A Psyker's Foci run on and nothing is added.
    Hold,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub act: Act,
    pub target: Option<String>,
}

impl Choice {
    fn new(act: Act, target: Option<&Body>) -> Self {
        Choice { act, target: target.map(|b| b.id.clone()) }
    }
}

/// Everybody in the fight, as if the orders already given had landed.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    bodies: Vec<Body>,
}

impl Field {
    pub fn new(bodies: impl IntoIterator<Item = Body>) -> Self {
        let mut bodies: Vec<Body> = bodies.into_iter().collect();
        for b in &mut bodies {
            b.statuses.retain(|s| !s.starts_with("trial"));
        }
        Field { bodies }
    }

    /// Count an order somebody else has been given as done, so nobody does it twice.
    pub fn expect(&mut self, order: &Choice) {
        let (does, target): (&[Purpose], Target) = match order.act {
            Act::Skill(key) => match crate::skills::skill(key) {
                Some(def) => (def.does, def.target),
                None => return,
            },
            Act::Item(key) => match consumable(key).map(|d| d.effect) {
                Some(ConsumableEffect::Revive) => (&[Purpose::Raise], Target::Ally),
                Some(ConsumableEffect::Heal | ConsumableEffect::FullHeal) => (&[Purpose::Heal], Target::Ally),
                Some(ConsumableEffect::Cleanse) => (&[Purpose::Cure(Family::Mind)], Target::Ally),
                Some(ConsumableEffect::Panacea) => (&[Purpose::Cure(Family::All)], Target::Ally),
                _ => return,
            },
            _ => return,
        };
        for b in &mut self.bodies {
            let theirs = match target {
                Target::Party => b.hero,
                Target::AllEnemies => !b.hero,
                _ => order.target.as_deref() == Some(&b.id),
            };
            if !theirs {
                continue;
            }
            for p in does {
                match p {
                    Purpose::Raise if b.fallen() => b.hp = b.max_hp,
                    Purpose::Heal if b.standing() => {
                        b.hp = b.max_hp;
                        b.statuses.retain(|s| !s.starts_with(FADING));
                    }
                    Purpose::Cure(family) => b.statuses.retain(|s| !cures(*family, s)),
                    Purpose::Protect if b.hero => b.statuses.push("barrier:1".into()),
                    Purpose::Boost(left) if !left.is_empty() && (b.hero || target == Target::Enemy) => {
                        b.statuses.push(left.to_string());
                    }
                    Purpose::Knock if !b.hero => b.statuses.push("gauge_guard".into()),
                    _ => {}
                }
            }
        }
    }

    /// Hero `id`'s order. `pouch` is what it carries, and `cost` what an ability takes out of its
    /// Adrenaline, which only the server's own list knows.
    pub fn order(&self, id: &str, pouch: &[(String, i32)], cost: impl Fn(&str) -> i32, habits: &Habits) -> Choice {
        let Some(me) = self.bodies.iter().find(|b| b.id == id) else {
            return Choice::new(Act::Guard, None);
        };
        let turn = Turn { field: self, me, pouch, cost: &cost, sparing: habits.sparing };
        habits
            .rules
            .iter()
            .filter(|r| turn.applies(r.when))
            .find_map(|r| turn.carry_out(r))
            .or_else(|| turn.attack())
            .unwrap_or(Choice::new(Act::Guard, None))
    }

    fn heroes(&self) -> impl Iterator<Item = &Body> {
        self.bodies.iter().filter(|b| b.hero && b.standing())
    }

    fn foes(&self) -> impl Iterator<Item = &Body> {
        self.bodies.iter().filter(|b| !b.hero && b.standing())
    }

    /// The most hurt, and never one already dying while another stands.
    fn prey(&self) -> Option<&Body> {
        self.foes().min_by_key(|b| (b.fading(), b.health()))
    }

    fn great_foe(&self) -> bool {
        self.foes().any(Body::great)
    }
}

struct Turn<'a> {
    field: &'a Field,
    me: &'a Body,
    pouch: &'a [(String, i32)],
    cost: &'a dyn Fn(&str) -> i32,
    sparing: bool,
}

impl<'a> Turn<'a> {
    fn applies(&self, when: When) -> bool {
        let f = self.field;
        match when {
            When::Always => true,
            When::AllyBelow(n) => f.heroes().any(|b| b.health() < n),
            When::MeBelow(n) => self.me.health() < n,
            When::AllyDown => f.bodies.iter().any(Body::fallen),
            When::AllyAiling => f.heroes().any(|b| b.statuses.iter().any(|s| is_affliction(s))),
            When::FoeBelow(n) => f.prey().is_some_and(|b| b.health() < n),
            When::GreatFoe => f.great_foe(),
        }
    }

    fn carry_out(&self, rule: &Rule) -> Option<Choice> {
        let under = match rule.when {
            When::AllyBelow(n) | When::MeBelow(n) => n,
            _ => 101,
        };
        match rule.act {
            Do::Attack => self.attack(),
            Do::Guard => Some(Choice::new(Act::Guard, None)),
            Do::BestBlow => self.best_blow(),
            Do::Finish => self.at_prey(|d| d.is_for(Purpose::Finish)),
            Do::Knock => {
                let prey = self.field.prey().filter(|b| !b.steady() && b.told("boss:").is_none())?;
                let mut known = self.known().filter(|d| d.does.first() == Some(&Purpose::Knock) && d.blow() > 0);
                known.rfind(|d| d.target == Target::Enemy).map(|d| Choice::new(Act::Skill(d.key), Some(prey)))
            }
            Do::Heal => self.heal(under),
            Do::Raise => self.raise(),
            Do::Cure => self.cure(),
            Do::Protect => self.protect(),
            Do::Boost => self.boost(),
            Do::Call => {
                let call = self.once().rfind(|d| !d.is_for(Purpose::Heal))?;
                Some(Choice::new(Act::Skill(call.key), None))
            }
            Do::Potion => self.potion(under),
            Do::Focus => self.focus(),
        }
    }

    fn class(&self) -> &str {
        self.me.told("class:").unwrap_or_default()
    }

    fn afraid(&self) -> bool {
        self.me.wears("dread")
    }

    /// The server refuses a hero with dread anything aimed at an enemy.
    fn dares(&self, def: &SkillDef) -> bool {
        !self.afraid() || !matches!(def.target, Target::Enemy | Target::AllEnemies)
    }

    /// What it can use this turn, in the order it learned them.
    fn usable(&self) -> impl DoubleEndedIterator<Item = &'static SkillDef> + '_ {
        skills_for_class_at(self.class(), self.me.level)
            .into_iter()
            .filter(|d| (self.cost)(d.key) <= self.me.number("adrenaline:"))
            .filter(|d| self.dares(d))
            .filter(|d| !is_once_per_battle(d.key) || !(self.sparing || self.me.wears(&format!("spent:{}", d.key))))
    }

    fn known(&self) -> impl DoubleEndedIterator<Item = &'static SkillDef> + '_ {
        self.usable().filter(|d| !is_once_per_battle(d.key))
    }

    fn once(&self) -> impl DoubleEndedIterator<Item = &'static SkillDef> + '_ {
        self.usable().filter(|d| is_once_per_battle(d.key))
    }

    fn attack(&self) -> Option<Choice> {
        let prey = self.field.prey().filter(|_| !self.afraid())?;
        Some(Choice::new(Act::Attack, Some(prey)))
    }

    fn at_prey(&self, wanted: impl Fn(&SkillDef) -> bool) -> Option<Choice> {
        let prey = self.field.prey()?;
        let def = self.known().rfind(|d| wanted(d))?;
        Some(Choice::new(Act::Skill(def.key), (def.target == Target::Enemy).then_some(prey)))
    }

    /// The blow that does the most, all told. One it cannot pay for yet is saved for.
    fn best_blow(&self) -> Option<Choice> {
        let foes = self.field.foes().filter(|b| !b.fading()).count().max(1) as i32;
        let worth = |d: &SkillDef| {
            let spread = if d.target == Target::AllEnemies { 10 + 7 * (foes - 1) } else { 10 };
            d.blow() as i32 * spread
        };
        let best = skills_for_class_at(self.class(), self.me.level)
            .into_iter()
            .filter(|d| matches!(d.does.first(), Some(Purpose::Strike(_))) && !is_once_per_battle(d.key))
            .max_by_key(|d| worth(d))?;
        self.at_prey(|d| d.key == best.key)
    }

    fn hurt(&self, under: i32) -> Vec<&'a Body> {
        let mut hurt: Vec<&Body> = self.field.heroes().filter(|b| b.health() < under).collect();
        hurt.sort_by_key(|b| b.health());
        hurt
    }

    fn heal(&self, under: i32) -> Option<Choice> {
        let hurt = self.hurt(under);
        let first = *hurt.first()?;
        let mine = hurt.iter().any(|b| b.id == self.me.id);
        let heals: Vec<_> = self
            .usable()
            .filter(|d| d.is_for(Purpose::Heal) && (self.field.great_foe() || !is_once_per_battle(d.key)))
            .collect();
        // The deeper heals are paid for in the healer's own health.
        let pick = |target: Target| {
            let mut fit = heals.iter().filter(|d| d.target == target);
            if self.me.health() < 50 { fit.next() } else { fit.next_back() }
        };
        let (one, all, own) = (pick(Target::Ally), pick(Target::Party), pick(Target::Caster).filter(|_| mine));
        let (def, on) = match (one, all) {
            (_, Some(all)) if hurt.len() > 1 => (all, None),
            (Some(one), _) => (one, Some(first)),
            (None, Some(all)) => (all, None),
            (None, None) => (own?, None),
        };
        Some(Choice::new(Act::Skill(def.key), on))
    }

    fn raise(&self) -> Option<Choice> {
        let down = self.field.bodies.iter().find(|b| b.fallen())?;
        let def = self.usable().find(|d| d.is_for(Purpose::Raise));
        if let Some(def) = def {
            return Some(Choice::new(Act::Skill(def.key), (def.target == Target::Ally).then_some(down)));
        }
        let item = self.carried().find(|d| d.effect == ConsumableEffect::Revive && !self.sparing)?;
        Some(Choice::new(Act::Item(item.key), Some(down)))
    }

    fn cure(&self) -> Option<Choice> {
        let has = |b: &Body, family: Family| b.statuses.iter().any(|s| cures(family, s));
        for def in self.known() {
            for p in def.does {
                let Purpose::Cure(family) = *p else { continue };
                if let Some(ill) = self.field.heroes().find(|b| has(b, family)) {
                    return Some(Choice::new(Act::Skill(def.key), (def.target == Target::Ally).then_some(ill)));
                }
            }
        }
        if self.sparing {
            return None;
        }
        [(ConsumableEffect::Cleanse, Family::Mind), (ConsumableEffect::Panacea, Family::All)].into_iter().find_map(|(effect, family)| {
            let item = self.carried().find(|d| d.effect == effect)?;
            // Being worn down can wait until it has cost something. Not being able to act cannot.
            let needs = |b: &&Body| {
                b.statuses.iter().any(|s| cures(family, s) && (family_of(s) == Some(Family::Mind) || s == "paralyzed"))
                    || b.health() < 50 && b.statuses.iter().any(|s| WEARS_DOWN.contains(&s.as_str()))
            };
            let ill = self.field.heroes().find(needs)?;
            Some(Choice::new(Act::Item(item.key), Some(ill)))
        })
    }

    /// Shelter for whoever has none. The whole party's only when half of it is out in the open.
    fn protect(&self) -> Option<Choice> {
        let open = |b: &&Body| !b.sheltered();
        let (bare, all) = (self.field.heroes().filter(open).count(), self.field.heroes().count());
        let fit = |d: &&'static SkillDef| d.does.first() == Some(&Purpose::Protect);
        let of = |target: Target| self.known().filter(fit).rfind(|d| d.target == target);
        if let Some(def) = of(Target::Party).filter(|_| bare * 2 >= all) {
            return Some(Choice::new(Act::Skill(def.key), None));
        }
        if let Some(def) = of(Target::Caster).filter(|_| open(&self.me)) {
            return Some(Choice::new(Act::Skill(def.key), None));
        }
        if let Some((def, prey)) = of(Target::Enemy).filter(|_| open(&self.me)).zip(self.field.prey()) {
            return Some(Choice::new(Act::Skill(def.key), Some(prey)));
        }
        let def = of(Target::Ally)?;
        let ally = self.field.heroes().filter(open).min_by_key(|b| b.health())?;
        Some(Choice::new(Act::Skill(def.key), Some(ally)))
    }

    /// Whatever it leaves behind must not be there already.
    fn boost(&self) -> Option<Choice> {
        let great = self.field.great_foe();
        self.known().rev().find_map(|d| {
            let Some(Purpose::Boost(left)) = d.does.first() else { return None };
            if left.is_empty() || (!great && d.target != Target::Enemy) {
                return None;
            }
            let on = match d.target {
                Target::Enemy => Some(self.field.prey().filter(|b| !b.wears(left))?),
                Target::Ally => Some(self.field.heroes().find(|b| !b.wears(left))?),
                Target::Caster if self.me.wears(left) => return None,
                Target::Party if self.field.heroes().any(|b| b.wears(left)) => return None,
                _ => None,
            };
            Some(Choice::new(Act::Skill(d.key), on))
        })
    }

    fn carried(&self) -> impl Iterator<Item = &'static ConsumableDef> + '_ {
        let holder = class_from_key(self.class());
        self.pouch
            .iter()
            .filter(|(_, n)| *n > 0)
            .filter_map(|(k, _)| consumable(k))
            .filter(move |d| d.only_class.is_none_or(|only| holder == Some(only)))
    }

    /// The smallest bottle, or the biggest for somebody who is dying.
    fn potion(&self, under: i32) -> Option<Choice> {
        let first = *self.hurt(under).first()?;
        let mut bottles: Vec<_> =
            self.carried().filter(|d| matches!(d.effect, ConsumableEffect::Heal | ConsumableEffect::FullHeal)).collect();
        bottles.sort_by_key(|d| (d.effect == ConsumableEffect::FullHeal, d.potency));
        let item = if first.fading() { bottles.last() } else { bottles.first() }?;
        Some(Choice::new(Act::Item(item.key), Some(first)))
    }

    fn focus(&self) -> Option<Choice> {
        let held: Vec<(&str, i32)> = self
            .me
            .statuses
            .iter()
            .filter_map(|s| s.strip_prefix("focus:")?.rsplit_once(':'))
            .map(|(k, n)| (k, n.parse().unwrap_or(1)))
            .collect();
        let holds = |k: &str| held.iter().any(|(h, _)| *h == k);
        let known: Vec<&'static SkillDef> =
            skills_for_class(self.class()).into_iter().filter(|d| self.me.level >= d.unlock && self.dares(d)).collect();
        let worth = |d: &SkillDef| d.blow() as i32 * if d.target == Target::AllEnemies { 3 } else { 2 };
        let mut blows: Vec<_> = known.iter().copied().filter(|d| d.requires.is_none() && d.blow() > 0).collect();
        blows.sort_by_key(|d| -worth(d));
        let aim = |d: &SkillDef| match d.target {
            Target::Enemy => self.field.prey(),
            Target::Ally => self.field.heroes().find(|b| b.id != self.me.id),
            _ => None,
        };
        let go = |verb, d: &'static SkillDef| Some(Choice::new(Act::Focus(verb, d.key), aim(d)));
        let slots = self.me.number("focus_slots:").max(0) as usize;
        if held.len() < slots {
            let ward = known.iter().find(|d| d.requires.is_none() && d.is_for(Purpose::Protect) && !holds(d.key));
            let wanted = slots > 2 && !held.is_empty() && self.field.great_foe() || self.me.health() < 50 || self.afraid();
            if let Some(d) = ward.filter(|_| wanted && !self.me.sheltered()) {
                return go("cast", d);
            }
            let blow = blows.iter().find(|d| !holds(d.key));
            let aspect = known.iter().find(|d| !holds(d.key) && d.requires.is_some_and(holds));
            if let Some(d) = blow.or(aspect) {
                return go("cast", d);
            }
        }
        let thin = |d: &&&'static SkillDef| held.iter().any(|(k, n)| *k == d.key && *n < 2);
        if let Some(d) = blows.iter().find(thin).or_else(|| known.iter().find(thin)) {
            return go("reinforce", d);
        }
        if let Some(d) = blows.iter().find(|d| holds(d.key)) {
            return go("reinforce", d);
        }
        (!self.afraid()).then_some(Choice::new(Act::Hold, None))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::consumables::CONSUMABLES;
    use crate::skills::all_classes;

    fn hero(id: &str, class: &str, level: i32, health: i32, more: &[&str]) -> Body {
        let mut statuses = vec![format!("class:{class}")];
        if class == "hunter" {
            statuses.push("adrenaline:100".into());
        }
        if class == "psyker" {
            statuses.push("focus_slots:3".into());
        }
        statuses.extend(more.iter().map(|s| s.to_string()));
        Body { id: id.into(), hero: true, hp: health, max_hp: 100, level, statuses }
    }

    fn foe(id: &str, health: i32, more: &[&str]) -> Body {
        let statuses = more.iter().map(|s| s.to_string()).collect();
        Body { id: id.into(), hero: false, hp: health, max_hp: 100, level: 1, statuses }
    }

    fn cost(key: &str) -> i32 {
        if crate::skills::skill_owner(key) == Some("hunter") { 40 } else { 0 }
    }

    fn order(bodies: &[Body], id: &str, pouch: &[(String, i32)]) -> Choice {
        order_in(Stance::Steady, bodies, id, pouch)
    }

    fn order_in(stance: Stance, bodies: &[Body], id: &str, pouch: &[(String, i32)]) -> Choice {
        let class = bodies.iter().find(|b| b.id == id).unwrap().told("class:").unwrap().to_string();
        Field::new(bodies.to_vec()).order(id, pouch, cost, &habits(&class, stance))
    }

    fn says(act: Act, on: Option<&str>) -> Choice {
        Choice { act, target: on.map(String::from) }
    }

    fn fights(class: &str, level: i32) -> Vec<Vec<Body>> {
        let friend = |health, more: &[&str]| hero("b", "explorer", level, health, more);
        let mut out = Vec::new();
        for mine in [100, 60, 20] {
            for on_me in [&[][..], &["dread"], &["poison"], &["barrier:5", "evasion:20"], &["adrenaline:0"]] {
                for ally in [friend(100, &[]), friend(30, &["poison"]), friend(0, &[]), friend(10, &["fading:900:4"])] {
                    for foes in [
                        vec![foe("m", 100, &[])],
                        vec![foe("m", 100, &["enc:elite"]), foe("n", 40, &["marked"]), foe("o", 100, &["gauge_guard"])],
                        vec![foe("m", 90, &["boss:pyrewarden", "enc:gatekeeper"])],
                    ] {
                        let mut me = hero("a", class, level, mine, on_me);
                        if on_me.contains(&"adrenaline:0") {
                            me.statuses.retain(|s| s != "adrenaline:100");
                        }
                        out.push([vec![me, ally.clone()], foes].concat());
                    }
                }
            }
        }
        out
    }

    #[test]
    fn every_class_at_every_level_gives_only_orders_the_server_would_take() {
        for class in all_classes() {
            for level in 1..=255 {
                let mut skills = 0;
                for (n, bodies) in fights(&class, level).into_iter().enumerate() {
                    let stance = Stance::ALL[(n + level as usize) % 4];
                    let got = order_in(stance, &bodies, "a", &[("bloom_salve".into(), 1)]);
                    let me = &bodies[0];
                    let on = got.target.as_deref().map(|t| bodies.iter().find(|b| b.id == t).expect("aimed at nobody"));
                    let key = match got.act {
                        Act::Skill(k) | Act::Focus(_, k) => k,
                        Act::Attack | Act::Hold => {
                            assert!(!me.wears("dread"), "{class} {level}: sent at what frightens it");
                            continue;
                        }
                        _ => continue,
                    };
                    skills += 1;
                    let def = crate::skills::skill(key).unwrap();
                    assert_eq!(def.class, class, "{key}");
                    assert!(level >= def.unlock, "{class} {level}: {key}");
                    assert!(cost(key) <= me.number("adrenaline:"), "{key} was not paid for");
                    match def.target {
                        Target::Enemy => assert!(on.is_some_and(|b| !b.hero) && !me.wears("dread"), "{key}"),
                        Target::AllEnemies => assert!(!me.wears("dread"), "{key}"),
                        Target::Ally => {
                            let on = on.expect(key);
                            assert!(on.hero && (on.standing() || def.is_for(Purpose::Raise)), "{key}");
                        }
                        Target::Caster | Target::Party => {}
                    }
                }
                assert!(skills > 0, "{class} at {level} only ever swings");
            }
        }
    }

    #[test]
    fn a_call_made_once_is_not_made_again() {
        for class in all_classes() {
            for def in skills_for_class(&class).into_iter().filter(|d| is_once_per_battle(d.key)) {
                let spent = format!("spent:{}", def.key);
                for mut bodies in fights(&class, 255) {
                    bodies[0].statuses.push(spent.clone());
                    assert_ne!(order(&bodies, "a", &[]).act, Act::Skill(def.key));
                }
            }
        }
    }

    #[test]
    fn the_fallen_are_raised_by_whoever_can_and_then_by_a_bottle() {
        let fight = |class: &str, level| [hero("a", class, level, 100, &[]), hero("b", "hunter", 9, 0, &[]), foe("m", 100, &[])];
        let salt = [("waking_salt".to_string(), 1)];
        assert_eq!(order(&fight("resonant", 50), "a", &salt), says(Act::Skill("revitalize"), Some("b")));
        assert_eq!(order(&fight("keeper", 50), "a", &salt).act, Act::Skill("terras_gift"));
        assert_eq!(order(&fight("shifter", 50), "a", &salt), says(Act::Item("waking_salt"), Some("b")));
        assert_eq!(order(&fight("shifter", 50), "a", &[]).act, Act::Skill("assassinate"));
    }

    #[test]
    fn somebody_near_death_drinks_and_the_dying_come_first() {
        let salve = [("bloom_salve".to_string(), 1)];
        let mut fight = vec![hero("a", "phoenix_guard", 1, 90, &[]), hero("b", "shifter", 1, 30, &[]), foe("m", 100, &[])];
        assert_eq!(order(&fight, "a", &salve), says(Act::Item("bloom_salve"), Some("b")));
        fight.push(hero("c", "shifter", 1, 80, &["fading:900:12"]));
        assert_eq!(order(&fight, "a", &salve), says(Act::Item("bloom_salve"), Some("c")));
        fight[1].hp = 60;
        fight.pop();
        assert_eq!(order(&fight, "a", &salve).act, Act::Skill("silvered_strike"), "a scratch is not worth a bottle");
    }

    #[test]
    fn a_stance_decides_when_to_heal_when_to_drink_and_when_to_spend() {
        let hurt = |class: &str, hp| [hero("a", class, 100, 100, &[]), hero("b", "hunter", 9, hp, &[]), foe("m", 100, &["enc:elite"])];
        let at = |stance, class: &str, hp| {
            order_in(stance, &hurt(class, hp), "a", &[("bloom_salve".into(), 1)]).act
        };
        let salve = Act::Item("bloom_salve");
        for (stance, drinks_at) in [(Stance::AllOut, 0), (Stance::Steady, 30), (Stance::Careful, 45), (Stance::Save, 0)] {
            for hp in [30, 45, 90] {
                assert_eq!(at(stance, "shifter", hp) == salve, hp <= drinks_at, "{stance:?} at {hp}");
            }
            let mut dying = hurt("shifter", 80);
            dying[1].statuses.push("fading:900:12".into());
            assert_eq!(order_in(stance, &dying, "a", &[("bloom_salve".into(), 1)]).act, salve, "{stance:?} lets nobody die");
        }
        let heals = |stance, hp| matches!(at(stance, "resonant", hp), Act::Skill(k) if crate::skills::skill(k).unwrap().is_for(Purpose::Heal));
        assert_eq!(Stance::ALL.map(|s| heals(s, 70)), [false, false, true, false]);
        assert_eq!(Stance::ALL.map(|s| heals(s, 45)), [false, true, true, true]);
        let calls = |stance, tough: &[&str]| {
            let fight = [hero("a", "shifter", 100, 100, &["evasion:20"]), foe("m", 100, tough)];
            matches!(order_in(stance, &fight, "a", &[]).act, Act::Skill(k) if is_once_per_battle(k))
        };
        assert_eq!(Stance::ALL.map(|s| calls(s, &[])), [true, false, false, false]);
        assert_eq!(Stance::ALL.map(|s| calls(s, &["enc:elite"])), [true, true, true, false]);
    }

    #[test]
    fn an_affliction_is_lifted_by_what_lifts_it() {
        let fight = |class: &str, on: &str| [hero("a", class, 40, 100, &[]), hero("b", "hunter", 9, 100, &[on]), foe("m", 100, &[])];
        assert_eq!(order(&fight("keeper", "poison"), "a", &[]), says(Act::Skill("poultice"), Some("b")));
        assert_eq!(order(&fight("resonant", "dread"), "a", &[]).act, Act::Skill("sanctuary"));
        assert_eq!(order(&fight("resonant", "poison"), "a", &[]).act, Act::Attack, "a calm mind does not draw venom");
        let bottle = CONSUMABLES.iter().find(|d| d.effect == ConsumableEffect::Panacea).unwrap().key;
        assert_eq!(order(&fight("shifter", "paralyzed"), "a", &[(bottle.into(), 1)]), says(Act::Item(bottle), Some("b")));
    }

    #[test]
    fn two_healers_do_not_heal_the_same_ally() {
        let fight = [
            hero("a", "resonant", 1, 100, &[]),
            hero("b", "keeper", 5, 100, &[]),
            hero("c", "hunter", 5, 30, &[]),
            hero("d", "hunter", 5, 40, &[]),
            foe("m", 100, &[]),
        ];
        let mut field = Field::new(fight);
        let one = field.order("a", &[], cost, &habits("resonant", Stance::Steady));
        assert_eq!(one, says(Act::Skill("transfuse"), Some("c")));
        field.expect(&one);
        assert_eq!(field.order("b", &[], cost, &habits("keeper", Stance::Steady)), says(Act::Skill("poultice"), Some("d")));
    }

    #[test]
    fn a_mark_is_not_laid_twice() {
        let mut field = Field::new([hero("a", "explorer", 1, 100, &[]), foe("m", 100, &[]), foe("n", 60, &[])]);
        let first = field.order("a", &[], cost, &habits("explorer", Stance::Steady));
        assert_eq!(first, says(Act::Skill("trailblaze"), Some("n")));
        field.expect(&first);
        assert_eq!(field.order("a", &[], cost, &habits("explorer", Stance::Steady)), says(Act::Attack, Some("n")));
    }

    #[test]
    fn a_hunter_saves_for_its_best_blow() {
        let fight = |banked: &str| {
            let mut me = hero("a", "hunter", 20, 100, &[banked]);
            me.statuses.retain(|s| s != "adrenaline:100");
            Field::new([me, foe("m", 100, &[])])
        };
        let price = |k: &str| if k == "frenzy" { 80 } else { 40 };
        assert_eq!(fight("adrenaline:75").order("a", &[], price, &habits("hunter", Stance::Steady)).act, Act::Attack);
        assert_eq!(fight("adrenaline:80").order("a", &[], price, &habits("hunter", Stance::Steady)).act, Act::Skill("frenzy"));
    }

    #[test]
    fn a_psyker_holds_what_hurts_and_keeps_what_the_player_raised() {
        let act = |foci: &[&str]| {
            let mut me = hero("a", "psyker", 20, 100, foci);
            me.statuses.retain(|s| s != "focus_slots:3");
            me.statuses.push("focus_slots:2".into());
            order(&[me, foe("m", 100, &[])], "a", &[]).act
        };
        assert_eq!(act(&[]), Act::Focus("cast", "mind_spike"));
        assert_eq!(act(&["focus:mind_spike:1"]), Act::Focus("cast", "gravity_well"));
        assert_eq!(act(&["focus:mind_spike:2", "focus:gravity_well:2"]), Act::Focus("reinforce", "mind_spike"));
        assert_eq!(act(&["focus:kinetic_aegis:2", "focus:shield:2"]), Act::Hold);
    }

    #[test]
    fn a_boss_with_its_special_move_open_changes_nothing() {
        let open = ["trial:no_strikes", "trial_clock:4/18", "trial_count:2", "trial_hold", "trial_bare"];
        for class in all_classes() {
            for level in [1, 20, 50, 100, 255] {
                for bodies in fights(&class, level) {
                    let mut told = bodies.clone();
                    told.last_mut().unwrap().statuses.extend(open.map(String::from));
                    told[0].statuses.push("trial_mark".into());
                    told[1].statuses.push("trial_guard".into());
                    assert_eq!(order(&told, "a", &[]), order(&bodies, "a", &[]), "{class} at {level} knew");
                }
            }
        }
    }

    #[test]
    fn saved_tactics_come_back_and_an_unknown_word_costs_one_hero_only() {
        let mut party = PartyTactics::default();
        party.set(None, Some(Stance::Careful));
        party.set(Some(2), None);
        party.set(Some(9), Some(Stance::Save));
        assert_eq!(PartyTactics::read(&serde_json::to_string(&party).unwrap()), party);
        let later = PartyTactics::read(r#"{"heroes":["all_out","juggle",null]}"#);
        assert_eq!(later.heroes, [Some(Stance::AllOut), None, None, None]);
        assert_eq!(PartyTactics::read(""), PartyTactics::default());
    }

    #[test]
    fn every_stance_is_offered_once_and_says_what_it_does() {
        assert_eq!(TACTICS.len(), Stance::ALL.len() + 1);
        assert!(Stance::ALL.iter().all(|s| TACTICS.contains(&Some(*s))));
        let said: std::collections::HashSet<_> = TACTICS.map(tactic_about).into();
        assert_eq!(said.len(), TACTICS.len());
    }
}
