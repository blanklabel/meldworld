//! The Ashen Leviathan (DG-198, docs/proposals/boss-stages.md): a worm of fire that heats up ring
//! by ring, goes under the floor, and draws a breath that can be let out through its broken rings.

use super::*;
use crate::trial::Open;
use meld_proto::trials::{self, Built, Watch, CRACKED_RINGS, MOUTH};

#[derive(Default)]
pub(super) struct Worm {
    heat: usize,
    turns: u32,
    /// Rings broken open. They stay so for the whole fight.
    pub(super) cracks: usize,
}

/// `Under`: where it is, and where it stopped.
#[derive(Default)]
pub(super) struct Dive {
    swells: usize,
    pub(super) stopped: bool,
    pub(super) from: u64,
    pub(super) over: bool,
    pub(super) held: bool,
}

/// `Inhale`: the ring its fire has climbed to.
#[derive(Default)]
pub(super) struct Draw {
    pub(super) ring: usize,
    pub(super) from: u64,
    next: u64,
    /// The fire is at a broken ring, and a blow lets some out.
    pub(super) spills: bool,
    pub(super) full: bool,
}

impl Battle {
    fn worm(&self) -> bool {
        self.builds() == Some(Built::Heat)
    }

    /// To everybody, when a move of its is missed: it has three to learn in one fight.
    pub(super) fn worm_hit(&self) -> Option<f64> {
        self.trial.as_ref().filter(|_| self.worm()).map(|t| t.stages.tune.worm_hit)
    }

    /// Rings lit. A broken one holds no heat.
    pub(super) fn heat(&self) -> usize {
        let Some(t) = self.trial.as_ref().filter(|_| self.worm()) else { return 0 };
        t.stages.worm.heat.min(t.stages.tune.heat_most.saturating_sub(t.stages.worm.cracks))
    }

    /// On turns of its own that open no move.
    pub(super) fn grows_hotter(&mut self, boss: usize) {
        if !self.worm() {
            return;
        }
        let Some(t) = self.trial.as_mut().filter(|t| t.boss == boss && t.open.is_none()) else { return };
        t.stages.worm.turns += 1;
        if t.stages.worm.turns >= t.stages.tune.heat_every_turns {
            t.stages.worm.turns = 0;
            t.stages.worm.heat = (t.stages.worm.heat + 1).min(t.stages.tune.heat_most);
        }
    }

    /// Every move answered leaves one more ring broken, and lets the heat out.
    pub(super) fn a_ring_cracks(&mut self) {
        if !self.worm() {
            return;
        }
        if let Some(t) = self.trial.as_mut() {
            t.stages.worm.heat = 0;
            t.stages.worm.cracks = (t.stages.worm.cracks + 1).min(CRACKED_RINGS.len());
        }
    }

    fn diving(&mut self) -> Option<&mut Open> {
        self.trial.as_mut()?.open.as_mut().filter(|o| o.row.watch == Watch::Under)
    }

    /// `Under`: the floor swells beneath one hero and then another, and then it stops.
    pub(super) fn the_floor_swells(&mut self, events: &mut Vec<Event>) {
        let now = self.tick_count;
        let Some((boss, tune)) = self.trial.as_ref().map(|t| (t.boss, t.stages.tune.clone())) else { return };
        if self.ended || !self.fighters[boss].alive {
            return;
        }
        let able = self.able();
        let Some(o) = self.diving().filter(|o| !o.dive.over) else { return };
        let (mark, due, stopped, swells) = (o.mark, o.turns_at, o.dive.stopped, o.dive.swells);
        let lost = mark.is_none_or(|m| !able.contains(&m));
        if able.is_empty() {
            o.dive.over = true;
            return;
        }
        if !lost && now < due {
            return;
        }
        if stopped && !lost {
            self.comes_up(boss, mark.unwrap_or_default(), events);
            return;
        }
        let hops = if able.len() == 1 { tune.lone_swells } else { tune.swells };
        if !lost && swells + 1 >= hops {
            if let Some(o) = self.diving() {
                o.dive.stopped = true;
                (o.dive.from, o.turns_at) = (now, now + tune.swell_stops_ticks);
                o.ends_at = o.ends_at.max(o.turns_at + 1);
            }
            return;
        }
        let others: Vec<usize> = able.iter().copied().filter(|h| Some(*h) != mark).collect();
        let next = self.one_of(if others.is_empty() { &able } else { &others });
        let Some(o) = self.diving() else { return };
        o.dive.swells += usize::from(!lost);
        o.dive.stopped = false;
        let quicker = tune.swell_quicker.powi(o.dive.swells as i32);
        (o.mark, o.dive.from, o.turns_at) = (next, now, now + (tune.swell_ticks as f64 * quicker) as u64);
        o.ends_at = o.ends_at.max(o.turns_at + tune.swell_stops_ticks * 2);
    }

    fn comes_up(&mut self, boss: usize, hero: usize, events: &mut Vec<Event>) {
        let Some(t) = self.trial.as_ref() else { return };
        let held = t.stance.contains(&hero);
        let share = if held { t.stages.tune.swell_held } else { t.stages.tune.swell_hit };
        if let Some(o) = self.diving() {
            (o.dive.over, o.dive.held) = (true, held);
        }
        let mut effects = self.trial_hit(hero, share);
        effects.push(self.trial_effect(boss, trials::CAME_UP_STATUS));
        let res = self.trial_words(boss, None, effects);
        events.push(Event::Resolved(res));
        self.check_terminal(events);
    }

    /// How long it lies where it came up.
    pub(super) fn lies_until(&self, o: &Open) -> u64 {
        let lies = self.trial.as_ref().map_or(0, |t| t.stages.tune.lies_ticks);
        if o.row.watch == Watch::Under { self.tick_count + lies } else { 0 }
    }

    fn drawing(&mut self) -> Option<&mut Open> {
        self.trial.as_mut()?.open.as_mut().filter(|o| o.row.watch == Watch::Inhale)
    }

    /// A ring further up. It lingers at one that is broken.
    fn climbs(&mut self) {
        let now = self.tick_count;
        let Some((tune, cracks)) = self.trial.as_ref().map(|t| (t.stages.tune.clone(), t.stages.worm.cracks)) else { return };
        let Some(o) = self.drawing() else { return };
        let d = &mut o.draw;
        d.ring += 1;
        d.from = now;
        d.full = d.ring >= MOUTH;
        d.spills = CRACKED_RINGS[..cracks].contains(&d.ring);
        d.next = now + if d.spills { tune.crack_lingers_ticks } else { tune.ring_ticks };
        if d.full {
            o.ends_at = now + tune.mouth_ticks;
        }
    }

    pub(super) fn the_fire_climbs(&mut self) {
        let now = self.tick_count;
        if self.drawing().is_some_and(|o| !o.draw.full && now >= o.draw.next) {
            self.climbs();
        }
    }

    /// A blow while it draws: whether it let some of the fire out. If not, it drove it on.
    pub(super) fn struck_as_it_draws(&mut self) -> bool {
        let now = self.tick_count;
        let ticks = self.trial.as_ref().map_or(0, |t| t.stages.tune.ring_ticks);
        let Some(o) = self.drawing().filter(|o| !o.draw.full) else { return false };
        if std::mem::take(&mut o.draw.spills) {
            o.draw.next = now + ticks;
            return true;
        }
        self.climbs();
        false
    }
}
