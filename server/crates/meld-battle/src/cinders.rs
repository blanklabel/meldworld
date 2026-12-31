//! The Pyrewarden (DG-212, docs/proposals/boss-stages.md): Cinders out of every mistake, a fire
//! that goes from hero to hero, and one hero who burns as he does.

use super::*;
use crate::trial::Open;
use meld_proto::trials::{self, Bodies, Built, Watch};

/// `Passed`: where the fire has been.
#[derive(Default)]
pub(super) struct Fire {
    /// Heroes it has been on and left.
    pub(super) been: usize,
    burned: usize,
    last: Option<usize>,
    /// When the clock now running began, and when it burns whoever holds it.
    pub(super) from: u64,
    pub(super) at: u64,
}

impl Fire {
    pub(super) fn begin(now: u64, first: u64) -> Fire {
        Fire { from: now, at: now + first, ..Fire::default() }
    }

    pub(super) fn clean(&self) -> bool {
        self.burned == 0
    }

    pub(super) fn over(&self, tune: &meld_balance::BossStages) -> bool {
        self.been >= tune.fire_jumps
    }
}

impl Battle {
    /// One more, for a blow that fed his fire.
    pub(super) fn throws_a_cinder(&mut self, boss: usize) {
        if self.builds() != Some(Built::Cinders) {
            return;
        }
        let up = self.kept().len();
        let Some(kind) = trials::bodies_of(&self.fighters[boss].boss_kind) else { return };
        let Some(t) = self.trial.as_ref().filter(|t| up < t.stages.tune.cinders_most) else { return };
        let Some(mut body) = t.body.clone() else { return };
        body.max_hp = ((f64::from(body.max_hp) * t.stages.tune.cinder_hp_mult).round() as i32).max(1);
        body.hp = body.max_hp;
        self.gather(boss, Bodies { count: up + 1, ..kind }, &body);
    }

    fn afire(&mut self) -> Option<&mut Open> {
        self.trial.as_mut()?.open.as_mut().filter(|o| o.row.watch == Watch::Passed)
    }

    /// `Both`, with one friend or none to hold off. Every blow then has to come out of a guard, or a
    /// party that only ever strikes and mends would do it by itself.
    pub(super) fn burns_with_few(&self) -> bool {
        self.able().len() < 3
    }

    pub(super) fn both_wants(&self, o: &Open) -> f64 {
        let Some(tune) = self.trial.as_ref().map(|t| &t.stages.tune) else { return o.need };
        let need = if self.burns_with_few() { o.need.min(tune.lone_both_blows as f64) } else { o.need };
        need + f64::from(o.offended()) * tune.both_others_ask as f64
    }

    /// His fire is on somebody else, and there is nothing over his core.
    pub(super) fn core_is_bare(&self) -> bool {
        self.trial.as_ref().and_then(|t| t.open.as_ref()).is_some_and(|o| o.row.watch == Watch::Passed)
    }

    /// `Passed`: whoever holds it put up a guard, and it goes to the next.
    pub(super) fn passes_it_on(&mut self, from: usize, burned: bool) {
        let now = self.tick_count;
        let Some(tune) = self.trial.as_ref().map(|t| t.stages.tune.clone()) else { return };
        let able = self.able();
        let fresh: Vec<usize> = able.iter().copied().filter(|h| *h != from).collect();
        let next = self.one_of(if fresh.is_empty() { &able } else { &fresh });
        let Some(o) = self.afire() else { return };
        o.fire.been += 1;
        o.fire.burned += usize::from(burned);
        (o.fire.last, o.fire.from) = (Some(from), now);
        o.fire.at = now + if fresh.is_empty() { tune.lone_fire_ticks } else { tune.fire_ticks };
        o.mark = next;
        o.ends_at = o.ends_at.max(o.fire.at + tune.fire_ticks);
    }

    pub(super) fn the_fire_burns(&mut self, events: &mut Vec<Event>) {
        let now = self.tick_count;
        let Some((boss, burn)) = self.trial.as_ref().map(|t| (t.boss, t.stages.tune.fire_burn)) else { return };
        if self.ended || !self.fighters[boss].alive {
            return;
        }
        let Some((mark, at)) = self.afire().map(|o| (o.mark, o.fire.at)) else { return };
        let Some(hero) = mark else { return };
        if !self.can_answer(hero) {
            // Nothing is owed for a hero who could not have done it.
            self.passes_it_on(hero, false);
            return;
        }
        if now < at {
            return;
        }
        let mut effects = self.trial_hit(hero, burn);
        effects.push(self.trial_effect(hero, trials::BURNED_STATUS));
        events.push(Event::Resolved(self.trial_words(boss, None, effects)));
        self.throws_a_cinder(boss);
        self.passes_it_on(hero, true);
        self.check_terminal(events);
    }
}
