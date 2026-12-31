//! The Hollow Bishop (DG-214, docs/proposals/boss-stages.md): the Penitents who kneel for him, and
//! the bowl he drinks them out of.

use super::*;
use crate::trial::Open;
use meld_proto::trials::{self, Bodies, Watch};
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Flock {
    /// Praying. Each is a step of power.
    pub(super) kneeling: Vec<usize>,
    /// Struck, and on their feet.
    pub(super) up: Vec<usize>,
    /// The sounds each hero has made in his sermons, all fight.
    loud: BTreeMap<usize, u32>,
    /// Drunk since he last cast anything.
    pub(super) drunk: usize,
}

/// `Collects`: who he means to drink, the next one first.
#[derive(Default)]
pub(super) struct Bowl {
    pub(super) reaches: Vec<usize>,
    pub(super) of: usize,
    pub(super) from: u64,
    pub(super) at: u64,
    pub(super) drank: usize,
}

impl Bowl {
    pub(super) fn at_the_lip(&self) -> Option<usize> {
        self.reaches.first().copied()
    }
}

impl Battle {
    pub(super) fn prayer_power(&self, boss: usize) -> f64 {
        let Some(t) = self.trial.as_ref().filter(|t| t.stages.casting && t.boss == boss) else {
            return 1.0;
        };
        let (f, tune) = (&t.stages.flock, &t.stages.tune);
        let steps = f.kneeling.len().min(tune.power_steps as usize);
        1.0 + tune.prayer_per_step * steps as f64 + tune.drunk_per_step * f.drunk as f64
    }

    pub(super) fn kneels(&self, i: usize) -> bool {
        self.trial.as_ref().is_some_and(|t| t.stages.flock.kneeling.contains(&i))
    }

    fn of_the_flock(&self) -> Vec<usize> {
        self.trial.iter().flat_map(|t| t.stages.flock.kneeling.iter().chain(&t.stages.flock.up)).copied().collect()
    }

    /// The Penitents a move is about: everybody kneeling, once there are enough of them.
    pub(super) fn call_the_flock(&mut self, boss: usize, kind: Bodies, one: &Fighter) -> Vec<usize> {
        let Some(t) = self.trial.as_ref() else { return Vec::new() };
        let tune = t.stages.tune.clone();
        let (kneeling, here) = (t.stages.flock.kneeling.len(), self.of_the_flock().len());
        let short = kind.count.saturating_sub(kneeling).min(tune.flock_most.saturating_sub(here));
        let mut one = one.clone();
        one.max_hp = ((f64::from(one.max_hp) * tune.penitent_hp_mult).round() as i32).max(1);
        one.hp = one.max_hp;
        let new = self.summon(boss, Bodies { count: short, ..kind }, &one);
        let Some(t) = self.trial.as_mut() else { return Vec::new() };
        t.stages.flock.kneeling.extend(new);
        t.stages.flock.kneeling.clone()
    }

    /// Only a blow meant for one of them gets it off its knees.
    pub(super) fn wake_the_struck(&mut self, hero: usize, aimed: Option<usize>, res: &Resolution) {
        let sends = self.fighters[hero].focus_max > 0;
        let struck: Vec<usize> = res
            .effects
            .iter()
            .filter(|e| e.kind == EffectKind::Damage && e.status.as_deref() != Some("dodge"))
            .filter_map(|e| self.idx(&e.target_id))
            .filter(|i| self.kneels(*i) && (sends || aimed == Some(*i)))
            .collect();
        for i in struck {
            self.gets_up(i);
        }
    }

    fn gets_up(&mut self, i: usize) {
        let Some(t) = self.trial.as_mut() else { return };
        let (boss, share) = (t.boss, t.stages.tune.penitent_atk_share);
        t.stages.flock.kneeling.retain(|k| *k != i);
        if !t.stages.flock.up.contains(&i) {
            t.stages.flock.up.push(i);
        }
        let it = &self.fighters[boss];
        let (atk, speed, ty) = (f64::from(it.base_atk) * share, it.speed_stat, it.basic_attack_type);
        let f = &mut self.fighters[i];
        f.atk = (atk.round() as i32).max(1);
        (f.base_atk, f.speed_stat, f.basic_attack_type) = (f.atk, speed, ty);
    }

    pub(super) fn heard(&mut self, hero: usize) {
        if let Some(t) = self.trial.as_mut() {
            *t.stages.flock.loud.entry(hero).or_default() += 1;
        }
    }

    /// Whoever has been loudest, if anybody has been loud enough to be asked for.
    fn loudest(&self, able: &[usize]) -> Option<usize> {
        let t = self.trial.as_ref()?;
        let loud = &t.stages.flock.loud;
        let of = |h: &usize| loud.get(h).copied().unwrap_or(0);
        able.iter().copied().filter(|h| of(h) >= t.stages.tune.loud_from).max_by_key(|h| (of(h), std::cmp::Reverse(*h)))
    }

    pub(super) fn pour(&self, watch: Watch, able: &[usize]) -> Bowl {
        let Some(t) = self.trial.as_ref().filter(|_| watch == Watch::Collects) else { return Bowl::default() };
        let reaches: Vec<usize> = t.stages.flock.kneeling.iter().copied().chain(self.loudest(able)).collect();
        Bowl { of: reaches.len(), reaches, from: self.tick_count, at: self.tick_count + self.reach_ticks(able.len()), drank: 0 }
    }

    fn reach_ticks(&self, able: usize) -> u64 {
        let Some(tune) = self.trial.as_ref().map(|t| &t.stages.tune) else { return 0 };
        if able < 2 { tune.lone_reach_ticks } else { tune.reach_ticks }
    }

    fn collecting(&mut self) -> Option<&mut Open> {
        self.trial.as_mut()?.open.as_mut().filter(|o| o.row.watch == Watch::Collects)
    }

    /// `Collects`: the bowl comes round to each of them in turn.
    pub(super) fn pass_the_bowl(&mut self, events: &mut Vec<Event>) {
        let now = self.tick_count;
        let Some((boss, hit)) = self.trial.as_ref().map(|t| (t.boss, t.stages.tune.drink_hit)) else { return };
        if self.ended || !self.fighters[boss].alive || self.fighters[boss].fade.is_some() {
            return;
        }
        let Some((next, at)) = self.collecting().and_then(|o| Some((o.bowl.at_the_lip()?, o.bowl.at))) else { return };
        let hero = self.fighters[next].kind == CombatantKind::Player;
        let gone = if hero { !self.can_answer(next) } else { !self.kneels(next) };
        if !gone && now < at {
            return;
        }
        let refused = gone || (hero && self.trial.as_ref().is_some_and(|t| t.stance.contains(&next)));
        let wait = self.reach_ticks(self.able().len());
        if let Some(o) = self.collecting() {
            o.bowl.reaches.remove(0);
            o.bowl.drank += usize::from(!refused);
            (o.bowl.from, o.bowl.at) = (now, now + wait);
        }
        if refused {
            return;
        }
        let mut effects = vec![self.trial_effect(next, trials::DRUNK_STATUS)];
        if hero {
            effects.extend(self.trial_hit(next, hit));
        } else {
            effects.extend(self.bodies_fall(&[next]));
        }
        if let Some(t) = self.trial.as_mut() {
            t.stages.flock.drunk += 1;
            t.stages.flock.kneeling.retain(|k| *k != next);
        }
        events.push(Event::Resolved(self.trial_words(boss, None, effects)));
        self.check_terminal(events);
    }

    /// Any that are cut down leave the count, and a dying one does not linger.
    pub(super) fn thin_the_flock(&mut self, events: &mut Vec<Event>) {
        if self.ended {
            return;
        }
        let gone: Vec<usize> =
            self.of_the_flock().into_iter().filter(|i| !self.fighters[*i].alive || self.fighters[*i].fade.is_some()).collect();
        if gone.is_empty() {
            return;
        }
        let effects = self.bodies_fall(&gone);
        let Some(t) = self.trial.as_mut() else { return };
        let boss = t.boss;
        t.stages.flock.kneeling.retain(|i| !gone.contains(i));
        t.stages.flock.up.retain(|i| !gone.contains(i));
        if !effects.is_empty() {
            events.push(Event::Resolved(self.trial_words(boss, None, effects)));
        }
    }

    /// Whoever still prays stops, and goes.
    pub(super) fn prayers_end(&mut self) -> Vec<ResolvedEffect> {
        let Some(t) = self.trial.as_mut() else { return Vec::new() };
        t.stages.flock.drunk = 0;
        let kneeling = std::mem::take(&mut t.stages.flock.kneeling);
        self.bodies_fall(&kneeling)
    }

    pub(super) fn flock_falls(&mut self) -> Vec<ResolvedEffect> {
        let all = self.of_the_flock();
        if let Some(t) = self.trial.as_mut() {
            t.stages.flock = Flock::default();
        }
        self.bodies_fall(&all)
    }
}
