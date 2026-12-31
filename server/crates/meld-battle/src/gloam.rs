//! The Gloamhound (DG-209, docs/proposals/boss-stages.md): lost among its own Shades, and hunting
//! in a dark where only its prey can be seen.

use super::*;
use crate::trial::Open;
use meld_balance::BossStages;
use meld_proto::trials::{self, Watch};

/// `Prey`: how many times it has come, and what it has its teeth in.
#[derive(Default)]
pub(super) struct Hunt {
    bites: usize,
    /// Whoever it came for last.
    last: Option<usize>,
    pub(super) missed: usize,
    /// It hangs from a guard until this tick.
    pub(super) hangs_until: u64,
    /// When the clock now running began.
    pub(super) from: u64,
    pub(super) over: bool,
    /// Nobody was left who could have caught it.
    pub(super) lost: bool,
}

impl Hunt {
    pub(super) fn begin(now: u64) -> Hunt {
        Hunt { from: now, ..Hunt::default() }
    }

    pub(super) fn done(&self) -> usize {
        self.bites
    }
}

impl Battle {
    /// The right pair of eyes: the boss is struck wherever it stands, and is somewhere else after.
    pub(super) fn found_out(&mut self, boss: usize) -> Vec<ResolvedEffect> {
        let now = self.tick_count;
        let Some(t) = self.trial.as_mut() else { return Vec::new() };
        let tune = &t.stages.tune;
        let (share, moves) = (tune.eyes_hit, tune.eyes_move_ticks);
        t.open.iter_mut().for_each(|o| o.turns_at = now + moves);
        self.trial_hit(boss, share)
    }

    /// `Among`: a wrong pair of eyes, or the boss's own empty place.
    pub(super) fn bitten_back(&self) -> f64 {
        self.trial.as_ref().map_or(0.0, |t| t.stages.tune.eyes_bite)
    }

    pub(super) fn slip_away(&mut self) {
        let now = self.tick_count;
        let Some(t) = self.trial.as_ref() else { return };
        let moves = t.stages.tune.eyes_move_ticks;
        if t.open.as_ref().is_none_or(|o| o.row.watch != Watch::Among || now < o.turns_at) {
            return;
        }
        let next = self.another_bare();
        if let Some(o) = self.trial.as_mut().and_then(|t| t.open.as_mut()) {
            (o.bare, o.turns_at) = (next.or(o.bare), now + moves);
        }
    }

    fn hunting(&mut self) -> Option<&mut Open> {
        self.trial.as_mut()?.open.as_mut().filter(|o| o.row.watch == Watch::Prey)
    }

    pub(super) fn hangs(&self) -> bool {
        let open = self.trial.as_ref().and_then(|t| t.open.as_ref());
        open.is_some_and(|o| o.row.watch == Watch::Prey && self.tick_count < o.hunt.hangs_until)
    }

    /// One for itself and one for each Shade still up, as things stand.
    pub(super) fn bites_left(&self, o: &Open) -> usize {
        if o.hunt.over { 0 } else { (1 + self.kept().len()).saturating_sub(o.hunt.bites) }
    }

    /// `Prey`: it comes for the hero it can see, and then for another.
    pub(super) fn lunge(&mut self, events: &mut Vec<Event>) {
        let now = self.tick_count;
        let Some((boss, tune)) = self.trial.as_ref().map(|t| (t.boss, t.stages.tune.clone())) else { return };
        if self.ended || !self.fighters[boss].alive {
            return;
        }
        let Some(o) = self.hunting().filter(|o| !o.hunt.over && now >= o.hunt.hangs_until) else { return };
        let (mark, due) = (o.mark, o.turns_at);
        let Some(hero) = mark.filter(|m| self.can_answer(*m)) else {
            self.pick_its_prey(&tune);
            return;
        };
        // Whatever it had begun lands first.
        if now < due || self.fighters[boss].channel.is_some() {
            return;
        }
        let caught = self.trial.as_ref().is_some_and(|t| t.stance.contains(&hero));
        let alone = self.able().len() == 1;
        if let Some(o) = self.hunting() {
            o.hunt.bites += 1;
            o.hunt.last = Some(hero);
            o.hunt.missed += usize::from(!caught);
            if caught {
                o.hunt.from = now;
                o.hunt.hangs_until = now + if alone { tune.lone_hang_ticks } else { tune.hang_ticks };
                o.mark = None;
            }
        }
        let mut effects = self.trial_hit(hero, if caught { tune.bite_caught } else { tune.bite_hit });
        if caught {
            self.reset_gauge(boss);
            effects.push(self.trial_effect(boss, trials::CAUGHT_STATUS));
        }
        let res = self.trial_words(boss, None, effects);
        events.push(Event::Resolved(res));
        if !caught {
            self.pick_its_prey(&tune);
        }
        self.check_terminal(events);
    }

    /// The next hero it comes for, or the end of the hunt.
    fn pick_its_prey(&mut self, tune: &BossStages) {
        let now = self.tick_count;
        let Some(o) = self.trial.as_ref().and_then(|t| t.open.as_ref()) else { return };
        let (last, left) = (o.hunt.last, self.bites_left(o));
        let able = self.able();
        let fresh: Vec<usize> = able.iter().copied().filter(|h| Some(*h) != last).collect();
        let next = self.one_of(if fresh.is_empty() { &able } else { &fresh });
        let Some(o) = self.hunting() else { return };
        if left == 0 || next.is_none() {
            o.hunt.over = true;
            o.hunt.lost = left > 0;
            return;
        }
        (o.mark, o.hunt.from, o.turns_at) = (next, now, now + tune.bite_next_ticks);
        o.ends_at = o.ends_at.max(o.turns_at + tune.bite_first_ticks);
    }
}
