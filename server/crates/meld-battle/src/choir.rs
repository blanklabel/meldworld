//! The Choirmother (DG-211, docs/proposals/boss-stages.md): Choristers who cannot be killed and can
//! be hushed, a hero who sings for her, and a verse as big as whoever is still singing.

use super::*;
use crate::trial::{Open, Order};
use meld_proto::trials::{self, Bodies, Built, Watch};
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Choir {
    /// Each Chorister, and the tick it finds its voice again.
    hushed: BTreeMap<usize, u64>,
    /// The verse a blow at everybody has already quieted them in, by the tick it began. A Focus held
    /// on everybody would otherwise keep them quiet by itself.
    swept: Option<u64>,
    /// The verse they have all breathed in for.
    breathed: Option<u64>,
    /// What a hero has sung for her: voices she keeps until a move of hers is answered.
    pub(super) saved: usize,
}

impl Choir {
    pub(super) fn quiet(&mut self, who: &[usize], until: u64) {
        for b in who {
            let now = self.hushed.entry(*b).or_default();
            *now = (*now).max(until);
        }
    }
}

impl Battle {
    pub(super) fn choir(&self) -> bool {
        self.builds() == Some(Built::Voices)
    }

    /// Choristers singing now.
    pub(super) fn singing(&self) -> Vec<usize> {
        let Some(t) = self.trial.as_ref().filter(|_| self.choir()) else { return Vec::new() };
        let quiet = |b: &usize| t.stages.choir.hushed.get(b).is_some_and(|until| self.tick_count < *until);
        self.kept().into_iter().filter(|b| !quiet(b)).collect()
    }

    pub(super) fn voices(&self) -> usize {
        self.singing().len() + self.trial.as_ref().map_or(0, |t| t.stages.choir.saved)
    }

    /// Nothing kills them.
    pub(super) fn is_of_the_choir(&self, i: usize) -> bool {
        self.choir() && self.trial.as_ref().is_some_and(|t| t.stages.kept.bodies.contains(&i))
    }

    fn verse(&self) -> Option<&Open> {
        self.trial.as_ref()?.open.as_ref().filter(|o| o.row.watch == Watch::Verse)
    }

    /// Whoever was quiet as she drew breath sings again, or one could find its voice too late for
    /// anybody to answer it.
    pub(super) fn the_choir_breathes_in(&mut self) {
        let began = self.verse().map(|o| o.began_at);
        let Some(t) = self.trial.as_mut().filter(|t| began.is_some() && t.stages.choir.breathed != began) else { return };
        t.stages.choir.breathed = began;
        t.stages.choir.hushed.clear();
    }

    /// They come in at the start of the fight, and the rest of them with the second stage.
    pub(super) fn the_choir_comes_in(&mut self) {
        if !self.choir() || self.ended {
            return;
        }
        let Some(t) = self.trial.as_ref().filter(|t| self.fighters[t.boss].alive && self.tick_count >= t.stages.turning_until) else { return };
        let boss = t.boss;
        let stage = t.stages.now().map_or(1, |(n, _)| usize::from(n));
        let want = t.stages.tune.choristers.get(stage - 1).or(t.stages.tune.choristers.last()).copied().unwrap_or(0);
        if self.kept().len() >= want {
            return;
        }
        let kind = trials::bodies_of(&self.fighters[boss].boss_kind);
        if let Some((kind, body)) = kind.zip(t.body.clone()) {
            self.gather(boss, Bodies { count: want, ..kind }, &body);
        }
    }

    fn hush(&mut self, who: &[usize], ticks: u64) {
        let until = self.tick_count + ticks;
        self.trial.iter_mut().for_each(|t| t.stages.choir.quiet(who, until));
    }

    /// A blow at one of them, whether or not a move of hers is running.
    pub(super) fn quiet_the_choir(&mut self, i: usize, order: &Order) {
        if !self.choir() {
            return;
        }
        let Some(tune) = self.trial.as_ref().map(|t| t.stages.tune.clone()) else { return };
        let psyker = self.fighters[i].focus_max > 0;
        let all = self.kept();
        let hit = order.aim(psyker).and_then(|id| self.idx(id)).filter(|b| all.contains(b));
        let few = self.able().len() < 3;
        let to_its_end = self.verse().map_or(0, |o| (o.ends_at + 2).saturating_sub(self.tick_count));
        let longer = |ticks: u64| if few { (ticks as f64 * tune.few_hush_mult) as u64 } else { ticks };
        match hit {
            Some(b) => self.hush(&[b], longer(tune.hush_ticks).max(to_its_end)),
            None if order.at_everybody(psyker) && self.sweeps_them() => self.hush(&all, longer(tune.hush_all_ticks)),
            None => {}
        }
        if hit.is_some() && psyker {
            self.focus_on_her(i, &all);
        }
    }

    fn sweeps_them(&mut self) -> bool {
        let Some(t) = self.trial.as_mut() else { return false };
        let verse = t.open.as_ref().filter(|o| o.row.watch == Watch::Verse).map(|o| o.began_at);
        verse.is_none() || t.stages.choir.swept.replace(verse.unwrap_or_default()) != verse
    }

    /// A Focus held on what cannot be hurt would be thrown away.
    fn focus_on_her(&mut self, i: usize, choir: &[usize]) {
        let Some(her) = self.trial.as_ref().map(|t| self.fighters[t.boss].combatant_id.clone()) else { return };
        let theirs: Vec<String> = choir.iter().map(|b| self.fighters[*b].combatant_id.clone()).collect();
        for f in &mut self.fighters[i].foci {
            if f.target_id.as_ref().is_some_and(|t| theirs.contains(t)) {
                f.target_id = Some(her.clone());
            }
        }
    }

    /// `Duet`: a turn of the hero she has taken is another voice for her.
    pub(super) fn sings_along(&mut self, i: usize) {
        let Some(t) = self.trial.as_mut() else { return };
        let most = t.stages.tune.saved_most;
        if t.open.as_ref().is_some_and(|o| o.row.watch == Watch::Duet && o.mark == Some(i)) {
            t.stages.choir.saved = (t.stages.choir.saved + 1).min(most);
        }
    }

    /// Answered, she has lost her place, and so have they.
    pub(super) fn the_choir_stops(&mut self) {
        let all = self.kept();
        let Some(ticks) = self.trial.as_ref().filter(|_| self.choir()).map(|t| t.stages.tune.hush_ticks) else { return };
        self.hush(&all, ticks);
        self.trial.iter_mut().for_each(|t| t.stages.choir.saved = 0);
    }

    /// `Verse`, as she lets it go.
    pub(super) fn verse_hit(&self) -> f64 {
        self.trial.as_ref().map_or(0.0, |t| t.stages.tune.verse_hit + t.stages.tune.verse_per_voice * self.voices() as f64)
    }
}
