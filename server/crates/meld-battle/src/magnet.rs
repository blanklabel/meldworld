//! Ironmaw (DG-215, docs/proposals/boss-stages.md): what it pulls off the party and wears in its
//! mane, two heroes drawn together, and all of it coming back out at once.

use super::*;
use crate::trial::Open;
use meld_proto::trials::{self, Watch};

/// Classes with nothing in their hands for it to pull at.
const NO_METAL: [&str; 4] = ["psyker", "resonant", "keeper", "iron_hull"];

pub(super) enum Kind {
    Weapon { atk: i32, ty: DamageType, reaches: bool, sweeps: bool, twin: bool },
    Plates(i32),
}

pub(super) struct Taken {
    pub(super) of: usize,
    what: Kind,
}

#[derive(Default)]
pub(super) struct Mane {
    pub(super) held: Vec<Taken>,
    /// Good blows since the last thing fell out of it.
    shaken: u32,
}

impl Mane {
    /// How many weapons, and how many sets of plates.
    pub(super) fn count(&self) -> (usize, usize) {
        let blades = self.held.iter().filter(|t| matches!(t.what, Kind::Weapon { .. })).count();
        (blades, self.held.len() - blades)
    }

    fn has_the_weapon_of(&self, hero: usize) -> bool {
        self.held.iter().any(|t| t.of == hero && matches!(t.what, Kind::Weapon { .. }))
    }
}

/// `Poles`: the two being drawn together, the one the red end pulls first. One hero alone is drawn
/// to a needle in the floor.
#[derive(Default)]
pub(super) struct Pull {
    pub(super) ends: Vec<usize>,
    /// Whose last order was a blow.
    struck: Vec<usize>,
    pub(super) from: u64,
    pub(super) at: u64,
    bounces: u32,
    /// How it went, once they have met.
    pub(super) met: Option<bool>,
}

/// `Spikes`: whose are still to come, the next first.
#[derive(Default)]
pub(super) struct Throws {
    pub(super) shots: Vec<usize>,
    pub(super) of: usize,
    pub(super) from: u64,
    pub(super) at: u64,
    pub(super) landed: usize,
}

impl Pull {
    /// The one to strike. The other wears the mark.
    pub(super) fn called(&self) -> Option<usize> {
        self.ends.get(1).copied().filter(|_| self.met.is_none())
    }
}

impl Throws {
    pub(super) fn passed(&self, everybody: &[usize]) -> Vec<usize> {
        everybody.iter().copied().filter(|h| !self.shots.contains(h)).collect()
    }
}

impl Battle {
    pub(super) fn metal_power(&self, boss: usize) -> f64 {
        let Some(t) = self.trial.as_ref().filter(|t| t.stages.casting && t.boss == boss) else {
            return 1.0;
        };
        let steps = t.stages.mane.held.len().min(t.stages.tune.power_steps as usize);
        1.0 + t.stages.tune.metal_per_step * steps as f64
    }

    pub(super) fn is_disarmed(&self, hero: usize) -> bool {
        self.trial.as_ref().is_some_and(|t| t.stages.mane.has_the_weapon_of(hero))
    }

    /// Plates come off before a weapon does, and whoever has lost least goes first.
    pub(super) fn pull_metal(&mut self, boss: usize) -> Vec<ResolvedEffect> {
        let Some(t) = self.trial.as_ref().filter(|t| trials::pulls_metal(&self.fighters[t.boss].boss_kind)) else {
            return Vec::new();
        };
        if t.boss != boss || t.stages.mane.held.len() >= t.stages.tune.power_steps as usize {
            return Vec::new();
        }
        let (mane, bare) = (&t.stages.mane, t.stages.tune.bare_hands_mult);
        let lost = |h: usize| mane.held.iter().filter(|t| t.of == h).count();
        let has = |h: usize| {
            let f = &self.fighters[h];
            f.barrier > 0 || (!NO_METAL.contains(&f.class_key.as_str()) && !mane.has_the_weapon_of(h))
        };
        let may: Vec<usize> = self.able().into_iter().filter(|h| has(*h)).collect();
        let Some(least) = may.iter().map(|h| lost(*h)).min() else { return Vec::new() };
        let may: Vec<usize> = may.into_iter().filter(|h| lost(*h) == least).collect();
        let Some(hero) = self.one_of(&may) else { return Vec::new() };
        let f = &mut self.fighters[hero];
        let what = if f.barrier > 0 {
            Kind::Plates(std::mem::take(&mut f.barrier))
        } else {
            let atk = (f64::from(f.atk) * (1.0 - bare)).round() as i32;
            let was = Kind::Weapon { atk, ty: f.basic_attack_type, reaches: f.reach, sweeps: f.sweeps, twin: f.twin };
            f.atk -= atk;
            (f.basic_attack_type, f.reach, f.sweeps, f.twin) = (DamageType::Blunt, false, false, false);
            was
        };
        if let Some(t) = self.trial.as_mut() {
            t.stages.mane.held.push(Taken { of: hero, what });
        }
        vec![self.trial_effect(hero, trials::PULLED_OFF_STATUS)]
    }

    /// Back in the hands it came from, whether or not they are still standing.
    fn give_back(&mut self, taken: Taken) -> Vec<ResolvedEffect> {
        let f = &mut self.fighters[taken.of];
        let mut effects = Vec::new();
        match taken.what {
            Kind::Weapon { atk, ty, reaches, sweeps, twin } => {
                f.atk += atk;
                (f.basic_attack_type, f.reach, f.sweeps, f.twin) = (ty, reaches, sweeps, twin);
            }
            Kind::Plates(n) if f.alive => effects = self.grant_barrier(taken.of, n),
            Kind::Plates(_) => {}
        }
        effects.push(self.trial_effect(taken.of, trials::GIVEN_BACK_STATUS));
        effects
    }

    /// The oldest thing in it, or somebody's own.
    fn falls_out(&mut self, of: Option<usize>) -> Vec<ResolvedEffect> {
        let Some(t) = self.trial.as_mut() else { return Vec::new() };
        let held = &mut t.stages.mane.held;
        let Some(k) = held.iter().position(|t| of.is_none_or(|h| t.of == h)) else { return Vec::new() };
        let taken = held.remove(k);
        self.give_back(taken)
    }

    /// `Brace`: a blow that counts shakes it, and enough of them shake something loose.
    pub(super) fn shake_the_mane(&mut self, boss: usize) -> Vec<ResolvedEffect> {
        let Some(t) = self.trial.as_mut().filter(|t| t.boss == boss) else { return Vec::new() };
        t.stages.mane.shaken += 1;
        if t.stages.mane.shaken < t.stages.tune.shake_blows {
            return Vec::new();
        }
        t.stages.mane.shaken = 0;
        self.falls_out(None)
    }

    pub(super) fn all_falls_out(&mut self) -> Vec<ResolvedEffect> {
        let mut effects = Vec::new();
        while self.trial.as_ref().is_some_and(|t| !t.stages.mane.held.is_empty()) {
            effects.extend(self.falls_out(None));
        }
        effects
    }

    pub(super) fn draw_together(&mut self, watch: Watch, able: &[usize]) -> Pull {
        let Some(tune) = self.trial.as_ref().map(|t| t.stages.tune.clone()).filter(|_| watch == Watch::Poles) else {
            return Pull::default();
        };
        let first = self.one_of(able);
        let others: Vec<usize> = able.iter().copied().filter(|h| Some(*h) != first).collect();
        let ends: Vec<usize> = first.into_iter().chain(self.one_of(&others)).collect();
        Pull { ends, from: self.tick_count, at: self.tick_count + tune.poles_ticks, ..Default::default() }
    }

    fn poles(&mut self) -> Option<&mut Open> {
        self.trial.as_mut()?.open.as_mut().filter(|o| o.row.watch == Watch::Poles)
    }

    pub(super) fn swings_at_the_pull(&mut self, hero: usize, guards: bool, strikes: bool) {
        let Some(o) = self.poles().filter(|o| o.pull.ends.contains(&hero)) else { return };
        if guards || strikes {
            o.pull.struck.retain(|h| *h != hero);
        }
        if strikes {
            o.pull.struck.push(hero);
        }
    }

    /// `Poles`: they meet. One guard and one blow turn it away, two guards bounce, and anything
    /// else is the two of them running into each other.
    pub(super) fn they_meet(&mut self, events: &mut Vec<Event>) {
        let now = self.tick_count;
        let Some((boss, tune)) = self.trial.as_ref().map(|t| (t.boss, t.stages.tune.clone())) else { return };
        if self.ended || !self.fighters[boss].alive || self.fighters[boss].fade.is_some() {
            return;
        }
        let Some(o) = self.poles().filter(|o| now >= o.pull.at && o.pull.met.is_none()) else { return };
        let (ends, struck, bounces) = (o.pull.ends.clone(), o.pull.struck.clone(), o.pull.bounces);
        let ends: Vec<usize> = ends.into_iter().filter(|h| self.can_answer(*h)).collect();
        let guards = ends.iter().filter(|h| self.trial.as_ref().is_some_and(|t| t.stance.contains(h))).count();
        let blows = ends.iter().filter(|h| struck.contains(h)).count();
        let right = if ends.len() == 1 { guards == 1 } else { guards == 1 && blows == 1 };
        if !right && ends.len() == 2 && guards == 2 && bounces < tune.poles_bounces {
            let effects = vec![self.trial_effect(boss, trials::BOUNCED_STATUS)];
            if let Some(o) = self.poles() {
                (o.pull.from, o.pull.at, o.pull.bounces) = (now, now + tune.poles_again_ticks, bounces + 1);
            }
            events.push(Event::Resolved(self.trial_words(boss, None, effects)));
            return;
        }
        if let Some(o) = self.poles() {
            o.pull.met = Some(right);
        }
        if right {
            return;
        }
        let effects: Vec<ResolvedEffect> = ends.iter().flat_map(|h| self.trial_hit(*h, tune.poles_hit)).collect();
        events.push(Event::Resolved(self.trial_words(boss, None, effects)));
        self.check_terminal(events);
    }

    /// `Spikes`: a needle for each thing it has, at whoever that came from. With too little to
    /// throw it throws its own.
    pub(super) fn bristle(&mut self, watch: Watch, able: &[usize]) -> Throws {
        let Some(t) = self.trial.as_ref().filter(|_| watch == Watch::Spikes) else { return Throws::default() };
        let tune = t.stages.tune.clone();
        let mut shots: Vec<usize> = t.stages.mane.held.iter().map(|t| t.of).filter(|h| able.contains(h)).collect();
        while shots.len() < tune.spikes_least {
            let fewest = able.iter().map(|h| shots.iter().filter(|s| *s == h).count()).min().unwrap_or(0);
            let may: Vec<usize> = able.iter().copied().filter(|h| shots.iter().filter(|s| *s == h).count() == fewest).collect();
            let Some(next) = self.one_of(&may) else { break };
            shots.push(next);
        }
        let order = self.shuffled(&(0..shots.len()).collect::<Vec<_>>());
        let shots: Vec<usize> = order.into_iter().map(|k| shots[k]).collect();
        Throws { of: shots.len(), shots, from: self.tick_count, at: self.tick_count + tune.spikes_first_ticks, landed: 0 }
    }

    fn throwing(&mut self) -> Option<&mut Open> {
        self.trial.as_mut()?.open.as_mut().filter(|o| o.row.watch == Watch::Spikes)
    }

    pub(super) fn let_fly(&mut self, events: &mut Vec<Event>) {
        let now = self.tick_count;
        let Some((boss, tune)) = self.trial.as_ref().map(|t| (t.boss, t.stages.tune.clone())) else { return };
        if self.ended || !self.fighters[boss].alive || self.fighters[boss].fade.is_some() {
            return;
        }
        let Some((hero, at)) = self.throwing().and_then(|o| Some((*o.throws.shots.first()?, o.throws.at))) else { return };
        let gone = !self.can_answer(hero);
        if !gone && now < at {
            return;
        }
        let caught = !gone && self.trial.as_ref().is_some_and(|t| t.stance.contains(&hero));
        if let Some(o) = self.throwing() {
            o.throws.shots.remove(0);
            o.mark = o.throws.shots.first().copied().or(o.mark);
            o.throws.landed += usize::from(!gone && !caught);
            (o.throws.from, o.throws.at) = (now, now + tune.spikes_gap_ticks);
        }
        if gone {
            return;
        }
        let mut effects = Vec::new();
        if caught {
            effects.extend(self.falls_out(Some(hero)));
            effects.extend(self.trial_hit(boss, tune.spike_return));
        } else {
            effects.extend(self.trial_hit(hero, tune.spike_hit));
        }
        events.push(Event::Resolved(self.trial_words(boss, None, effects)));
        self.check_terminal(events);
    }
}
