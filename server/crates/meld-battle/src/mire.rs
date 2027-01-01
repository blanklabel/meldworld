//! The Mire Drowned (DG-216, docs/proposals/boss-stages.md): the water that rises round the party,
//! the Drowned who climb out of it, and the fight at the bottom of it.

use super::*;
use crate::trial::Open;
use meld_proto::trials::{self, Bodies, Watch};

#[derive(Default)]
pub(super) struct Water {
    /// Each is a step of power.
    pub(super) deep: u32,
    rises_at: u64,
    ebbs_at: u64,
}

/// `Holds`: each of the Drowned, and the hero it has hold of.
#[derive(Default)]
pub(super) struct Grip {
    pub(super) of: Vec<(usize, usize)>,
    pub(super) all: usize,
    pub(super) from: u64,
    /// When they pull whoever they still have under.
    pub(super) at: u64,
    drains_at: u64,
    pub(super) took: usize,
    /// Killing them all with nobody standing guard answers nothing.
    pub(super) guarded: bool,
}

/// `Sinks`: how far down each hero is, in steps.
#[derive(Default)]
pub(super) struct Deep {
    pub(super) bottom: u32,
    down: HashMap<usize, f64>,
}

impl Deep {
    pub(super) fn steps(&self, hero: usize) -> u32 {
        self.down.get(&hero).map_or(0, |d| (d + 1e-6) as u32).min(self.bottom)
    }

    fn reached(&self, hero: usize) -> bool {
        self.steps(hero) >= self.bottom
    }
}

impl Battle {
    pub(super) fn water_power(&self, boss: usize) -> f64 {
        let Some(t) = self.trial.as_ref().filter(|t| t.stages.casting && t.boss == boss) else {
            return 1.0;
        };
        1.0 + t.stages.tune.water_per_step * f64::from(t.stages.water.deep)
    }

    fn water_rises(&mut self) {
        let now = self.tick_count;
        if let Some(t) = self.trial.as_mut() {
            let w = &mut t.stages.water;
            w.deep = (w.deep + 1).min(t.stages.tune.power_steps);
            w.rises_at = now + t.stages.tune.water_rise_ticks;
        }
    }

    pub(super) fn water_drains(&mut self) -> Vec<ResolvedEffect> {
        let Some(t) = self.trial.as_mut() else { return Vec::new() };
        t.stages.water = Water { rises_at: self.tick_count + t.stages.tune.water_rise_ticks, ..Default::default() };
        self.poison_washes_out()
    }

    /// Answered or not, a wave that has come down takes the boss's poison back with it. Nothing else ends it.
    pub(super) fn poison_washes_out(&mut self) -> Vec<ResolvedEffect> {
        if !self.trial.as_ref().is_some_and(|t| trials::floods(&self.fighters[t.boss].boss_kind)) {
            return Vec::new();
        }
        let heroes: Vec<usize> = (0..self.fighters.len()).filter(|i| self.fighters[*i].kind == CombatantKind::Player).collect();
        heroes.into_iter().flat_map(|h| self.shake_off(h, &["poison"])).collect()
    }

    /// It rises by itself. Everybody standing in a guard sends it down.
    pub(super) fn the_water_moves(&mut self) {
        let now = self.tick_count;
        let able = self.able();
        let Some(t) = self.trial.as_mut() else { return };
        if !trials::floods(&self.fighters[t.boss].boss_kind) || self.ended {
            return;
        }
        // Over their heads already, and a guard is for something else.
        if t.open.as_ref().is_some_and(|o| o.row.watch == Watch::Sinks) {
            t.stages.water.rises_at = now + t.stages.tune.water_rise_ticks;
            return;
        }
        let (all_guard, tune) = (!able.is_empty() && able.iter().all(|h| t.stance.contains(h)), &t.stages.tune);
        let w = &mut t.stages.water;
        if w.rises_at == 0 {
            w.rises_at = now + tune.water_rise_ticks;
        }
        if all_guard && w.deep > 0 && now >= w.ebbs_at {
            w.deep -= 1;
            (w.ebbs_at, w.rises_at) = (now + tune.water_ebb_ticks, now + tune.water_rise_ticks);
        } else if now >= w.rises_at {
            self.water_rises();
        }
    }

    /// One fewer than there are heroes, so there is somebody to help.
    pub(super) fn call_the_drowned(&mut self, boss: usize, kind: Bodies, one: &Fighter, able: usize) -> Vec<usize> {
        let mult = self.trial.as_ref().map_or(1.0, |t| t.stages.tune.drowned_hp_mult);
        let mut one = one.clone();
        one.max_hp = ((f64::from(one.max_hp) * mult).round() as i32).max(1);
        one.hp = one.max_hp;
        self.gather(boss, Bodies { count: kind.count.min(able.saturating_sub(1)).max(1), ..kind }, &one)
    }

    pub(super) fn take_hold(&mut self, watch: Watch, able: &[usize], bodies: &[usize]) -> Grip {
        let Some(tune) = self.trial.as_ref().map(|t| t.stages.tune.clone()).filter(|_| watch == Watch::Holds) else {
            return Grip::default();
        };
        let now = self.tick_count;
        let of: Vec<(usize, usize)> = bodies.iter().copied().zip(self.shuffled(able)).collect();
        Grip { all: of.len(), of, from: now, at: now + tune.held_ticks, drains_at: now + tune.drain_every_ticks, took: 0, guarded: false }
    }

    fn held(&mut self) -> Option<&mut Open> {
        self.trial.as_mut()?.open.as_mut().filter(|o| o.row.watch == Watch::Holds)
    }

    pub(super) fn pull_under(&mut self, events: &mut Vec<Event>) {
        let now = self.tick_count;
        let Some((boss, tune)) = self.trial.as_ref().map(|t| (t.boss, t.stages.tune.clone())) else { return };
        if self.ended || !self.fighters[boss].alive || self.fighters[boss].fade.is_some() {
            return;
        }
        let Some(of) = self.held().map(|o| o.grip.of.clone()).filter(|of| !of.is_empty()) else { return };
        let down = |b: &Battle, i: usize| !b.fighters[i].alive || b.fighters[i].fade.is_some();
        let (killed, rest): (Vec<_>, Vec<_>) = of.into_iter().partition(|(it, _)| down(self, *it));
        killed.iter().for_each(|_| self.water_rises());
        // Nobody is held who could not do anything about it.
        let (kept, lost): (Vec<_>, Vec<_>) = rest.into_iter().partition(|(_, hero)| self.can_answer(*hero));
        let mut sinks: Vec<usize> = lost.iter().map(|(it, _)| *it).collect();
        let guards = |b: &Battle, h: usize| b.trial.as_ref().is_some_and(|t| t.stance.contains(&h));
        let mut effects = Vec::new();
        let over = self.held().is_some_and(|o| now >= o.grip.at);
        let drains = self.held().is_some_and(|o| now >= o.grip.drains_at);
        let mut took = 0;
        let guarded = kept.iter().any(|(_, hero)| guards(self, *hero));
        for (it, hero) in &kept {
            sinks.extend(over.then_some(*it));
            if guards(self, *hero) {
                continue;
            }
            if over {
                took += 1;
                effects.push(self.trial_effect(*hero, trials::UNDERWATER_STATUS));
                effects.extend(self.trial_hit(*hero, tune.drag_hit));
            } else if drains {
                effects.extend(self.trial_hit(*hero, tune.drain_hit));
            }
        }
        if let Some(o) = self.held() {
            o.grip.of = if over { Vec::new() } else { kept };
            o.grip.took += took;
            o.grip.guarded |= guarded;
            if drains {
                o.grip.drains_at = now + tune.drain_every_ticks;
            }
        }
        effects.extend(self.bodies_fall(&sinks));
        if !effects.is_empty() {
            events.push(Event::Resolved(self.trial_words(boss, None, effects)));
            self.check_terminal(events);
        }
    }

    pub(super) fn go_under(&self, watch: Watch) -> Deep {
        let Some(s) = self.trial.as_ref().map(|t| &t.stages).filter(|_| watch == Watch::Sinks) else {
            return Deep::default();
        };
        Deep { bottom: s.tune.deep_least + s.water.deep, down: HashMap::new() }
    }

    fn deep_water(&self) -> Option<&Deep> {
        let o = self.trial.as_ref()?.open.as_ref()?;
        (o.row.watch == Watch::Sinks).then_some(&o.deep_water)
    }

    /// Whose blow passes over the boss.
    pub(super) fn too_far_up(&self) -> bool {
        let hero = self.active_actor.filter(|a| self.fighters[*a].kind == CombatantKind::Player);
        hero.zip(self.deep_water()).is_some_and(|(h, d)| !d.reached(h))
    }

    pub(super) fn at_the_bottom(&self, hero: usize) -> bool {
        self.deep_water().is_some_and(|d| d.reached(hero))
    }

    /// Everybody's bar, the boss's too.
    pub(super) fn under_slow(&self) -> f64 {
        self.deep_water().and(self.trial.as_ref()).map_or(1.0, |t| t.stages.tune.under_slow)
    }

    pub(super) fn sink_or_float(&mut self) {
        if self.deep_water().is_none() {
            return;
        }
        let able = self.able();
        let Some(t) = self.trial.as_mut() else { return };
        let (sinks, floats) = (1.0 / t.stages.tune.sink_ticks as f64, 1.0 / t.stages.tune.float_ticks as f64);
        let Some(o) = t.open.as_mut() else { return };
        let bottom = f64::from(o.deep_water.bottom);
        for h in able {
            let d = o.deep_water.down.entry(h).or_default();
            *d = (*d + if t.stance.contains(&h) { sinks } else { -floats }).clamp(0.0, bottom);
        }
    }

    /// Never more than those still up could strike.
    pub(super) fn deep_blows(&self, standing: usize) -> f64 {
        let Some(tune) = self.trial.as_ref().map(|t| &t.stages.tune) else { return 1.0 };
        if standing <= 1 { f64::from(tune.lone_deep_blows) } else { (standing as f64 * tune.deep_blows_per_hero).ceil() }
    }

    pub(super) fn drowns(&mut self, heroes: Vec<usize>, dearer: f64, most: f64) -> Vec<ResolvedEffect> {
        let share = self.trial.as_ref().map_or(0.0, |t| t.stages.tune.drown_hit);
        heroes.into_iter().flat_map(|h| self.trial_hit(h, (share * dearer).min(most))).collect()
    }
}
