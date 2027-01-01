//! A boss whose fight has several stages (DG-197, docs/proposals/boss-stages.md), and the moves
//! of the Briar Lord met again. Nothing here runs for a boss that is not in [`trials::STAGES`].

use super::*;
use crate::trial::Open;
use meld_balance::BossStages;
use meld_proto::trials::{self, Stage, Trial, Watch};
use std::collections::BTreeSet;

pub(super) struct Stages {
    all: Vec<&'static Stage>,
    pub(super) tune: BossStages,
    /// Index into `all`.
    at: usize,
    /// How many moves have opened in this stage.
    pub(super) moves: usize,
    pub(super) turning_until: u64,
    /// It has changed, and has yet to be given the turn it opens the stage with.
    fresh: bool,
    pub(super) roses: BTreeSet<usize>,
    pub(super) grief: sorrow::Grief,
    pub(super) storm: storm::Storm,
    pub(super) graves: burial::Graves,
    pub(super) kept: kept::Kept,
    pub(super) flock: congregation::Flock,
    pub(super) mane: magnet::Mane,
    pub(super) water: mire::Water,
    pub(super) choir: choir::Choir,
    pub(super) worm: worm::Worm,
    pub(super) works: parts::Works,
    pub(super) garden: sprouts::Garden,
    pub(super) table: table::Table,
    pub(super) hours: hours::Hours,
    /// The boss is landing an ability, not a plain blow.
    pub(super) casting: bool,
}

impl Stages {
    /// Three stages have lines of their own. More than that are spaced evenly.
    fn ends(&self) -> Option<f64> {
        let n = self.all.len();
        if n == 3 {
            return self.tune.ends_at.get(self.at).copied();
        }
        let of = if self.gets_up_again() { n - 1 } else { n + 1 };
        (self.at + 1 < n).then(|| 1.0 - (self.at + 1) as f64 / of as f64)
    }

    fn gets_up_again(&self) -> bool {
        self.all.first().is_some_and(|s| trials::gets_up_again(s.boss))
    }

    /// In the stage it gets up from, which only its health can end.
    fn is_about_to_fall(&self) -> bool {
        self.gets_up_again() && self.at + 2 == self.all.len()
    }

    /// In its last stage a boss that got up asks the first and the last of what it has asked again.
    pub(super) fn has_got_up(&self) -> bool {
        self.gets_up_again() && self.is_last()
    }

    /// A hard-hitting party takes a whole stage's health while he is still changing.
    fn has_yet_to_ask(&self) -> bool {
        self.moves == 0 && self.asks_to_the_end()
    }

    /// Being on its last point of health does not stop its move.
    pub(super) fn asks_to_the_end(&self) -> bool {
        self.is_about_to_fall() || self.has_got_up()
    }

    fn holds(&self) -> Option<f64> {
        if self.all.len() == 3 {
            return self.tune.holds_at.get(self.at).copied();
        }
        Some((self.ends()? - self.tune.holds_below).max(0.0))
    }

    pub(super) fn is_last(&self) -> bool {
        self.at + 1 >= self.all.len()
    }

    pub(super) fn new(boss: &str, tune: BossStages) -> Stages {
        Stages { all: trials::stages_of(boss).collect(), tune, at: 0, moves: 0, turning_until: 0, fresh: false, roses: BTreeSet::new(), grief: Default::default(), storm: Default::default(), kept: Default::default(), choir: Default::default(), worm: Default::default(), graves: Default::default(), works: Default::default(), garden: Default::default(), table: Default::default(), hours: Default::default(), flock: Default::default(), mane: Default::default(), water: Default::default(), casting: false }
    }

    /// The stage from 1, and the moves it has had.
    pub(super) fn now(&self) -> Option<(u8, usize)> {
        (!self.all.is_empty()).then_some((self.at as u8 + 1, self.moves))
    }

    pub(super) fn look(&self) -> Option<&'static str> {
        self.all.get(self.at)?.look
    }

    pub(super) fn worn(&self, tick: u64, health: f64, built: usize) -> Vec<String> {
        let Some((n, _)) = self.now() else { return Vec::new() };
        let mut out = vec![format!("{}{n}", trials::STAGE_TOKEN)];
        if !self.grief.of.is_empty() {
            out.push(format!("{}{}", trials::GRIEF_TOKEN, self.grief.of.len()));
        }
        if !self.graves.stones.is_empty() {
            out.push(format!("{}{}", trials::DEAD_TOKEN, self.graves.stones.len()));
        }
        let (blades, mail) = self.mane.count();
        for (token, n) in [
            (trials::PRAYER_TOKEN, self.flock.kneeling.len()),
            (trials::BOWL_TOKEN, self.flock.drunk),
            (trials::BLADES_TOKEN, blades),
            (trials::MAIL_TOKEN, mail),
            (trials::WATER_TOKEN, self.water.deep as usize),
        ] {
            out.extend((n > 0).then(|| format!("{token}{n}")));
        }
        out.extend(self.look().map(|l| format!("{}{l}", trials::LOOK_TOKEN)));
        let rain = self.rain(tick);
        if rain > 0 {
            out.push(format!("{}{rain}", trials::RAIN_TOKEN));
        }
        if built > 0 {
            out.push(format!("{}{built}", trials::BUILT_TOKEN));
        }
        if tick < self.turning_until {
            out.push(trials::TURNING_TOKEN.to_string());
        } else if self.at + 1 < self.all.len() {
            let near = self.ends().is_some_and(|line| health <= line + self.tune.shows_within);
            if near || self.moves >= self.tune.ends_after_moves && !self.is_about_to_fall() {
                out.push(trials::SHOWING_TOKEN.to_string());
            }
        }
        out
    }
}

/// Who the hands of an open move are for.
#[derive(Default)]
pub(super) struct Pointing {
    /// `Wavers`: the finger has moved.
    pub(super) moved: bool,
    called: Option<usize>,
    guarded: bool,
    struck: bool,
    /// `Volley`: whoever is still to come, the next first.
    pub(super) shots: Vec<usize>,
    pub(super) from: u64,
    pub(super) at: u64,
    gap: f64,
    pub(super) missed: usize,
    /// A thorn was for somebody who could no longer answer it.
    pub(super) wasted: bool,
    everybody: Vec<usize>,
}

impl Pointing {
    pub(super) fn worn(&self, o: &Open) -> Vec<(usize, &'static str)> {
        match o.row.watch {
            Watch::Hands => self.called.filter(|_| !self.struck).map(|h| (h, trials::CALLED_TOKEN)).into_iter().collect(),
            Watch::Volley => {
                let done = self.everybody.iter().filter(|h| !self.shots.contains(h));
                done.map(|h| (*h, trials::PASSED_TOKEN)).collect()
            }
            _ => Vec::new(),
        }
    }
}

impl Battle {
    pub(super) fn casts(&mut self, on: bool) {
        if let Some(s) = self.trial.as_mut().map(|t| &mut t.stages) {
            if s.casting && !on {
                s.flock.drunk = 0;
            }
            s.casting = on;
        }
    }

    /// Added to every blow of a boss that gets stronger as it dies. Nothing takes it away but health.
    pub(super) fn dying_power(&self, boss: usize) -> f64 {
        let f = &self.fighters[boss];
        if !self.strikes(boss) || !trials::stronger_as_it_dies(&f.boss_kind) {
            return 1.0;
        }
        let Some(tune) = self.trial.as_ref().map(|t| &t.stages.tune) else { return 1.0 };
        let left = f64::from(f.hp.max(0)) / f64::from(f.max_hp.max(1));
        let steps = ((1.0 - left) * f64::from(tune.power_steps) + 1e-9).floor();
        1.0 + tune.power_per_step * steps
    }

    /// A boss fought without its stages stays in its first.
    pub(super) fn in_stage(&self, i: usize, ability: &str) -> bool {
        let kind = &self.fighters[i].boss_kind;
        let Some(owner) = trials::stages_of(kind).position(|s| s.only_now.contains(&ability)) else { return true };
        owner == self.trial.as_ref().filter(|t| t.boss == i).map_or(0, |t| t.stages.at)
    }

    pub(super) fn stage_modifier(&self, i: usize, ty: DamageType) -> f64 {
        let Some(t) = self.trial.as_ref().filter(|t| t.boss == i) else { return 1.0 };
        match t.stages.all.get(t.stages.at) {
            Some(s) if s.weak.contains(&ty) => t.stages.tune.weak_mult,
            Some(s) if s.tough.contains(&ty) => t.stages.tune.tough_mult,
            _ => 1.0,
        }
    }

    /// A party that knocks it back every round could otherwise keep a stage's move from ever opening.
    pub(super) fn open_the_stage(&mut self) {
        let now = self.tick_count;
        let Some(t) = self.trial.as_mut().filter(|t| t.stages.fresh && now >= t.stages.turning_until) else { return };
        t.stages.fresh = false;
        let boss = t.boss;
        self.fighters[boss].gauge = 1.0;
    }

    /// Killed in an earlier stage, it would never show its last.
    pub(super) fn hold_the_stage(&mut self) {
        let Some(t) = self.trial.as_ref() else { return };
        let last = t.stages.at + 1 >= t.stages.all.len();
        let share = t.stages.holds().filter(|_| !last).unwrap_or(0.0);
        let least = i32::from(last && self.will_not_stay_down() || t.stages.is_about_to_fall() || t.stages.has_yet_to_ask());
        let boss = t.boss;
        let f = &mut self.fighters[boss];
        f.holds_at = ((f64::from(f.max_hp) * share).ceil() as i32).max(least);
    }

    /// A boss put on a skittish creature would run before its last stage was over.
    pub(super) fn fights_in_stages(&self, i: usize) -> bool {
        self.trial.as_ref().is_some_and(|t| t.boss == i && t.stages.now().is_some())
    }

    pub(super) fn at_its_least(&self, boss: usize) -> bool {
        let f = &self.fighters[boss];
        f.holds_at > 0 && f.hp <= f.holds_at
    }

    /// Never in the middle of a move, and never once it is going down.
    pub(super) fn turn_the_stage(&mut self, events: &mut Vec<Event>) {
        let now = self.tick_count;
        let Some(t) = self.trial.as_ref() else { return };
        let (boss, s) = (t.boss, &t.stages);
        let f = &self.fighters[boss];
        if s.at + 1 >= s.all.len() || t.open.is_some() || now < s.turning_until || self.ended || !f.alive || f.fade.is_some() {
            return;
        }
        // It gets up from an answered move first, unless there is nothing left to take from it.
        if now < t.cracked_until && !self.at_its_least(boss) {
            return;
        }
        let left = f64::from(f.hp) / f64::from(f.max_hp.max(1));
        let worn_down = s.ends().is_some_and(|line| left <= line);
        // A hard-hitting party would otherwise never see a stage's later moves.
        let owes = s.moves < trials::trials_of(&f.boss_kind).filter(|m| m.opens == trials::Opens::Stage(s.at as u8 + 1)).count();
        let goes_on = s.is_about_to_fall() || s.moves < s.tune.ends_after_moves && (owes || !worn_down);
        if goes_on && !self.at_its_least(boss) || s.has_yet_to_ask() {
            if let Some(t) = self.trial.as_mut().filter(|_| worn_down) {
                t.next_at = t.next_at.min(now + t.tune.again_ticks);
            }
            return;
        }
        let line = s.all[s.at + 1].line;
        let (falls, gets_up) = (s.at + 3 == s.all.len(), s.is_about_to_fall());
        let until = now + s.tune.breath_ticks;
        let f = &mut self.fighters[boss];
        f.channel = None;
        let hp = f.hp;
        self.reset_gauge(boss);
        self.never_reached();
        if let Some(t) = self.trial.as_mut() {
            t.stages.storm = storm::Storm { most: hp, ..Default::default() };
            (t.stages.at, t.stages.moves, t.stages.turning_until) = (t.stages.at + 1, 0, until);
            t.next_at = until;
            t.cracked_until = 0;
            t.stages.fresh = true;
        }
        let mut effects = vec![self.trial_effect(boss, trials::TURNED_STATUS)];
        if falls || gets_up {
            effects.extend(self.has_not_fallen(boss, gets_up));
        }
        events.push(Event::Resolved(self.trial_words(boss, Some(line.to_string()), effects)));
    }

    /// Who a move is aimed at, beyond the hero it marks.
    pub(super) fn point(&mut self, row: &Trial, able: &[usize], mark: Option<usize>, tune: &BossStages) -> Pointing {
        let mut p = Pointing::default();
        match row.watch {
            Watch::Hands => {
                let others: Vec<usize> = able.iter().copied().filter(|h| Some(*h) != mark).collect();
                p.called = self.one_of(&others).or(mark);
            }
            Watch::Volley => {
                p.shots = self.shuffled(able);
                if let [alone] = able {
                    p.shots = vec![*alone; tune.lone_volley];
                }
                let roses = self.trial.as_ref().map(|t| t.stages.roses.clone()).unwrap_or_default();
                let again: Vec<usize> = able.iter().copied().filter(|h| roses.contains(h)).collect();
                p.shots.extend(self.shuffled(&again));
                p.everybody = able.to_vec();
                p.gap = tune.volley_first_ticks as f64;
                p.from = self.tick_count;
                p.at = self.tick_count + tune.volley_first_ticks;
            }
            _ => {}
        }
        p
    }

    pub(super) fn shuffled(&mut self, from: &[usize]) -> Vec<usize> {
        let mut left = from.to_vec();
        let mut out = Vec::new();
        while let Some(next) = self.one_of(&left) {
            left.retain(|h| *h != next);
            out.push(next);
        }
        out
    }

    fn pointing(&mut self, watch: Watch) -> Option<&mut Open> {
        self.trial.as_mut()?.open.as_mut().filter(|o| o.row.watch == watch)
    }

    /// `Wavers`: half way through, somebody else.
    pub(super) fn move_the_finger(&mut self, events: &mut Vec<Event>) {
        let now = self.tick_count;
        let Some(was) = self.pointing(Watch::Wavers).filter(|o| !o.hands.moved && now >= o.turns_at).map(|o| o.mark) else {
            return;
        };
        let others: Vec<usize> = self.able().into_iter().filter(|h| Some(*h) != was).collect();
        let next = self.one_of(&others);
        let line = if next.is_some() { trials::MOVED_LINE } else { trials::BACK_LINE };
        let mark = next.or(was);
        if let Some(o) = self.pointing(Watch::Wavers) {
            (o.hands.moved, o.mark) = (true, mark);
        }
        let Some(boss) = self.trial.as_ref().map(|t| t.boss) else { return };
        let said = trials::fill(line, &self.name_of(mark));
        let effects = vec![self.trial_effect(boss, trials::MOVED_STATUS)];
        events.push(Event::Resolved(self.trial_words(boss, Some(said), effects)));
    }

    /// `Hands`: alone, the blow only counts after the guard.
    pub(super) fn answer_a_hand(&mut self, boss: usize, hero: usize, guards: bool, strikes: bool) {
        let Some(o) = self.trial.as_mut().filter(|t| t.boss == boss).and_then(|t| t.open.as_mut()) else { return };
        let (mark, p) = (o.mark, &mut o.hands);
        p.struck |= strikes && p.called == Some(hero) && (mark != Some(hero) || p.guarded);
        p.guarded |= guards && mark == Some(hero);
    }

    pub(super) fn hands_unanswered(&self, o: &Open) -> Vec<usize> {
        let p = &o.hands;
        let owed = [(o.mark, p.guarded), (p.called, p.struck)];
        owed.into_iter().filter(|(_, done)| !done).filter_map(|(h, _)| h).collect()
    }

    /// Somebody can no longer do their part, and nobody else has got it wrong.
    pub(super) fn a_hand_is_lost(&self, o: &Open) -> bool {
        match o.row.watch {
            Watch::Hands => self.hands_unanswered(o).into_iter().any(|h| !self.can_answer(h)),
            Watch::Volley => o.hands.shots.is_empty() && o.hands.wasted && o.hands.missed == 0,
            Watch::Chained => o.tie.ends.iter().any(|e| self.fighters[*e].kind == CombatantKind::Player && !self.can_answer(*e)),
            Watch::Prey => o.hunt.over && o.hunt.lost && o.hunt.missed == 0,
            Watch::Reach | Watch::Patched | Watch::Passed | Watch::Under | Watch::Inhale | Watch::ColdStart => self.able().is_empty(),
            Watch::Both => o.mark.is_none_or(|m| !self.can_answer(m)),
            Watch::Wings => !o.tie.opened && o.mark.is_some_and(|m| !self.can_answer(m)),
            _ => false,
        }
    }

    pub(super) fn plant_roses(&mut self, o: &Open) -> Vec<ResolvedEffect> {
        let Some(share) = self.trial.as_ref().map(|t| t.stages.tune.hand_hit) else { return Vec::new() };
        let owed = self.hands_unanswered(o);
        let mut effects = Vec::new();
        for hero in owed {
            effects.extend(self.trial_hit(hero, share));
            if let Some(t) = self.trial.as_mut() {
                t.stages.roses.insert(hero);
            }
        }
        effects
    }

    /// `Volley`: the next thorn lands, or comes back.
    pub(super) fn loose_the_thorns(&mut self, events: &mut Vec<Event>) {
        let now = self.tick_count;
        let Some((boss, tune)) = self.trial.as_ref().map(|t| (t.boss, t.stages.tune.clone())) else { return };
        if self.ended || !self.fighters[boss].alive {
            return;
        }
        let Some(hero) = self.pointing(Watch::Volley).and_then(|o| o.hands.shots.first().copied()) else { return };
        if !self.can_answer(hero) {
            if let Some(o) = self.pointing(Watch::Volley) {
                o.hands.wasted = true;
            }
            self.next_thorn(1.0, &tune);
            return;
        }
        if self.pointing(Watch::Volley).is_none_or(|o| now < o.hands.at) {
            return;
        }
        let held = self.trial.as_ref().is_some_and(|t| t.stance.contains(&hero));
        let effects = if held {
            self.next_thorn(tune.volley_quicker, &tune);
            self.trial_hit(boss, tune.volley_return)
        } else {
            if let Some(o) = self.pointing(Watch::Volley) {
                o.hands.missed += 1;
            }
            self.next_thorn(1.0, &tune);
            self.trial_hit(hero, tune.volley_hit)
        };
        events.push(Event::Resolved(self.trial_words(boss, None, effects)));
        self.check_terminal(events);
    }

    fn next_thorn(&mut self, quicker: f64, tune: &BossStages) {
        let now = self.tick_count;
        let Some(o) = self.pointing(Watch::Volley) else { return };
        let p = &mut o.hands;
        p.shots.remove(0);
        p.gap = (p.gap * quicker).max(tune.volley_least_ticks as f64);
        (p.from, p.at) = (now, now + p.gap.round() as u64);
        o.mark = p.shots.first().copied();
        o.ends_at = o.ends_at.max(p.at + 1);
    }
}
