//! Rustfang (DG-210, docs/proposals/boss-stages.md): its plates come off, it reaches for them one
//! at a time, and what it gets back is what it shuts behind.

use super::*;
use crate::trial::Open;
use meld_proto::trials::{self, Built, Watch};

/// `Reach`: rests between reaches, and what came of each.
#[derive(Default)]
pub(super) struct Reach {
    /// It has its arm out until this tick.
    pub(super) out_until: u64,
    /// When the clock now running began.
    pub(super) from: u64,
    /// The plate of this reach has been knocked away.
    pub(super) knocked: bool,
    pub(super) won: usize,
    pub(super) lost: usize,
    /// It snatched one up, and has yet to be seen to.
    snatched: bool,
    /// Blows on their way as it drew back are nobody's mistake.
    spared_until: u64,
}

impl Reach {
    pub(super) fn begin(now: u64) -> Reach {
        Reach { from: now, ..Reach::default() }
    }

    pub(super) fn over(&self, tune: &meld_balance::BossStages) -> bool {
        self.won + self.lost >= tune.reaches
    }
}

impl Battle {
    /// Plates on it, for a boss that comes apart. All of them until its first stage ends.
    pub(super) fn plates_worn(&self) -> usize {
        let Some(t) = self.trial.as_ref() else { return 0 };
        if t.stages.now().is_some_and(|(n, _)| n == 1) { t.stages.tune.plates_most } else { t.stages.kept.plates }
    }

    fn wears_plates(&self, i: usize) -> bool {
        self.trial.as_ref().is_some_and(|t| t.boss == i && t.stages.now().is_some_and(|(n, _)| n > 1)) && self.builds() == Some(Built::Plates)
    }

    /// Bare it is quick, and each plate slows it.
    pub(super) fn plates_drag(&self, i: usize) -> f64 {
        let Some(t) = self.trial.as_ref().filter(|_| self.wears_plates(i)) else { return 1.0 };
        t.stages.tune.bare_quick - t.stages.tune.plate_slows * self.plates_worn() as f64
    }

    /// Bare it is soft, and each plate takes some of a blow.
    pub(super) fn plates_soften(&self, i: usize) -> f64 {
        let Some(t) = self.trial.as_ref().filter(|_| self.wears_plates(i)) else { return 1.0 };
        t.stages.tune.bare_soft - t.stages.tune.plate_softens * self.plates_worn() as f64
    }

    pub(super) fn puts_on(&mut self, plates: usize) {
        if let Some(t) = self.trial.as_mut() {
            t.stages.kept.plates = (t.stages.kept.plates + plates).min(t.stages.tune.plates_most);
        }
    }

    /// In its last stage it goes on picking them up, on turns that open no move.
    pub(super) fn picks_one_up(&mut self, boss: usize) {
        if self.builds() != Some(Built::Plates) {
            return;
        }
        let Some(t) = self.trial.as_mut().filter(|t| t.boss == boss && t.open.is_none() && t.stages.now().is_some_and(|(n, _)| n > 2)) else { return };
        t.stages.kept.turns += 1;
        if t.stages.kept.turns >= t.stages.tune.plate_every_turns {
            t.stages.kept.turns = 0;
            self.puts_on(1);
        }
    }

    fn reaching(&mut self) -> Option<&mut Open> {
        self.trial.as_mut()?.open.as_mut().filter(|o| o.row.watch == Watch::Reach)
    }

    pub(super) fn arm_is_out(&self) -> bool {
        let open = self.trial.as_ref().and_then(|t| t.open.as_ref());
        open.is_some_and(|o| o.row.watch == Watch::Reach && self.tick_count < o.reach.out_until)
    }

    /// A blow landed on it. Returns the share it costs whoever struck.
    pub(super) fn struck_at_a_reach(&mut self) -> f64 {
        let (now, out) = (self.tick_count, self.arm_is_out());
        let Some(tune) = self.trial.as_ref().map(|t| t.stages.tune.clone()) else { return 0.0 };
        let Some(o) = self.reaching().filter(|o| !o.reach.over(&tune)) else { return 0.0 };
        if out {
            o.reach.knocked = true;
            o.reach.out_until = now;
            return 0.0;
        }
        if now < o.reach.spared_until {
            return 0.0;
        }
        o.reach.lost += 1;
        o.reach.snatched = true;
        (o.reach.from, o.reach.spared_until) = (now, now + tune.reach_spares_ticks);
        o.turns_at = now + tune.reach_rest_ticks;
        self.puts_on(1);
        tune.reach_swipe
    }

    /// Beaten into its next stage with some still on the floor, it has those too.
    pub(super) fn takes_the_rest(&mut self, o: &Open) {
        if o.row.watch == Watch::Reach {
            let most = self.trial.as_ref().map_or(0, |t| t.stages.tune.reaches);
            self.puts_on(most.saturating_sub(o.reach.won + o.reach.lost));
        }
    }

    /// Beaten through the stage before it could reach for any, it has them all.
    pub(super) fn never_reached(&mut self) {
        let all = self.trial.as_ref().filter(|t| t.stages.now() == Some((2, 0))).map_or(0, |t| t.stages.tune.plates_most);
        if self.builds() == Some(Built::Plates) {
            self.puts_on(all);
        }
    }

    fn says_it_has_one(&mut self, boss: usize, events: &mut Vec<Event>) {
        let effects = vec![self.trial_effect(boss, trials::PICKED_UP_STATUS)];
        events.push(Event::Resolved(self.trial_words(boss, None, effects)));
    }

    pub(super) fn reach_out(&mut self, events: &mut Vec<Event>) {
        let now = self.tick_count;
        let alone = self.able().len() <= 1;
        let Some((boss, tune)) = self.trial.as_ref().map(|t| (t.boss, t.stages.tune.clone())) else { return };
        if self.ended || !self.fighters[boss].alive {
            return;
        }
        let Some(o) = self.reaching() else { return };
        if std::mem::take(&mut o.reach.snatched) {
            self.says_it_has_one(boss, events);
            return;
        }
        if o.reach.over(&tune) {
            return;
        }
        let r = &mut o.reach;
        if r.out_until > 0 && now >= r.out_until {
            let got = !r.knocked;
            if got { r.lost += 1 } else { r.won += 1 }
            (r.out_until, r.from, r.spared_until) = (0, now, now + tune.reach_spares_ticks);
            o.turns_at = now + tune.reach_rest_ticks;
            if got {
                self.puts_on(1);
                self.says_it_has_one(boss, events);
            }
        } else if r.out_until == 0 && now >= o.turns_at {
            r.knocked = false;
            (r.from, r.out_until) = (now, now + if alone { tune.lone_reach_ticks } else { tune.reach_ticks });
        }
    }
}
