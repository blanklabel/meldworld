//! The Weeping Colossus (DG-207, docs/proposals/boss-stages.md): what it grieves for, the chain it
//! ties two of its enemies with, and the hero it folds its wings round.

use super::*;
use crate::trial::Open;
use meld_balance::BossStages;
use meld_proto::trials::{self, Watch};
use std::collections::BTreeSet;

/// Who a boss weeps for: a step of power for each.
#[derive(Default)]
pub(super) struct Grief {
    pub(super) of: BTreeSet<usize>,
    /// Everybody below the line. One it has been made to forget is not wept for again until
    /// they have been mended and hurt once more.
    low: BTreeSet<usize>,
}

/// `Chained`: who is tied, and who has pulled. Alone, a hero is tied to the boss.
/// `Wings`: how far the hero inside has got.
#[derive(Default)]
pub(super) struct Tie {
    pub(super) ends: Vec<usize>,
    pulled: BTreeSet<usize>,
    pub(super) opened: bool,
}

impl Battle {
    /// Added to what a grieving boss casts. Its plain blow is as it was.
    pub(super) fn grief_power(&self, boss: usize) -> f64 {
        let Some(t) = self.trial.as_ref().filter(|t| t.stages.casting && self.active_actor == Some(boss)) else {
            return 1.0;
        };
        let steps = t.stages.grief.of.len().min(t.stages.tune.power_steps as usize);
        1.0 + t.stages.tune.grief_per_step * steps as f64
    }

    pub(super) fn grieve(&mut self) {
        let Some(t) = self.trial.as_ref().filter(|t| trials::grieves(&self.fighters[t.boss].boss_kind)) else { return };
        let line = t.stages.tune.grieves_below;
        let low: BTreeSet<usize> = (0..self.fighters.len())
            .filter(|i| {
                let f = &self.fighters[*i];
                let hurt = !f.alive || f64::from(f.hp) < f64::from(f.max_hp) * line;
                f.kind == CombatantKind::Player && !f.away && hurt
            })
            .collect();
        let Some(t) = self.trial.as_mut() else { return };
        let g = &mut t.stages.grief;
        g.of.retain(|i| low.contains(i));
        g.of.extend(low.difference(&g.low));
        g.low = low;
    }

    /// Whoever is at the other end of the chain from `i`.
    pub(super) fn tied_to(&self, i: usize) -> Option<usize> {
        let o = self.trial.as_ref()?.open.as_ref().filter(|o| o.row.watch == Watch::Chained)?;
        o.tie.ends.contains(&i).then(|| o.tie.ends.iter().copied().find(|e| *e != i))?
    }

    /// A guard at one end of the chain covers both.
    pub(super) fn covered_by_the_chain(&self, i: usize) -> bool {
        self.fighters[i].kind == CombatantKind::Player
            && self.tied_to(i).is_some_and(|o| self.fighters[o].defending || self.fighters[o].braced)
    }

    /// What one end takes, the other takes a share of.
    pub(super) fn down_the_chain(&mut self, i: usize, hp_loss: i32) -> Vec<ResolvedEffect> {
        let Some(other) = self.tied_to(i).filter(|o| hp_loss > 0 && self.fighters[*o].alive) else { return Vec::new() };
        // A hero alone pays for its blows in `trial_note_turn`: a share of what a boss takes would fell it.
        if self.fighters[i].kind != CombatantKind::Player {
            return Vec::new();
        }
        let Some(t) = self.trial.as_mut().filter(|t| !t.paying) else { return Vec::new() };
        let share = t.stages.tune.chain_share;
        t.paying = true;
        let raw = ((f64::from(hp_loss) * share).round() as i32).max(1);
        let effects = self.apply_damage_reaching(other, raw, false);
        if let Some(t) = self.trial.as_mut() {
            t.paying = false;
        }
        effects
    }

    pub(super) fn mends_down_the_chain(&mut self, i: usize, raw: i32) -> Vec<ResolvedEffect> {
        let other = self.tied_to(i).filter(|o| {
            let f = &self.fighters[*o];
            f.alive && f.kind == CombatantKind::Player && self.fighters[i].kind == CombatantKind::Player
        });
        other.map_or_else(Vec::new, |o| self.mend(o, raw))
    }

    /// Nothing outside the wings can reach the hero they are folded round.
    pub(super) fn enfolded(&self, i: usize) -> bool {
        let open = self.trial.as_ref().and_then(|t| t.open.as_ref());
        open.is_some_and(|o| o.row.watch == Watch::Wings && !o.tie.opened && o.mark == Some(i))
    }

    pub(super) fn tie(&mut self, watch: Watch, boss: usize, able: &[usize]) -> Tie {
        let mut tie = Tie::default();
        if watch == Watch::Chained {
            let first = self.one_of(able);
            let others: Vec<usize> = able.iter().copied().filter(|h| Some(*h) != first).collect();
            tie.ends = first.into_iter().chain(self.one_of(&others).or(Some(boss))).collect();
        }
        tie
    }

    /// A blow pulls while the other end is braced. Alone, the guard it was struck out of is what
    /// braces it, and one struck without hurts: `(progress, share of its health lost)`.
    pub(super) fn pull(&mut self, hero: usize, guarded: bool) -> (f64, f64) {
        let Some(other) = self.tied_to(hero) else { return (0.0, 0.0) };
        let Some(t) = self.trial.as_mut() else { return (0.0, 0.0) };
        let alone = other == t.boss;
        let braced = if alone { guarded } else { t.stance.contains(&other) };
        let snags = t.stages.tune.chain_snag;
        let Some(o) = t.open.as_mut() else { return (0.0, 0.0) };
        match (alone, braced) {
            (true, true) => (1.0, 0.0),
            (true, false) => (0.0, snags),
            (false, true) => (f64::from(o.tie.pulled.insert(hero)), 0.0),
            (false, false) => (0.0, 0.0),
        }
    }

    /// `Wings`: the hero inside strikes the chain. Once they are open, blows struck out of a guard.
    pub(super) fn strike_the_heart(&self, o: &Open, hero: usize, guarded: bool) -> f64 {
        f64::from(if o.tie.opened { guarded } else { o.mark == Some(hero) })
    }

    /// The chain through its heart is broken, and the wings fall open for a moment.
    pub(super) fn open_the_wings(&mut self, events: &mut Vec<Event>) {
        let (now, able) = (self.tick_count, self.able().len());
        let Some(t) = self.trial.as_mut() else { return };
        let (boss, s) = (t.boss, &t.stages.tune);
        let Some(o) = t.open.as_mut().filter(|o| o.row.watch == Watch::Wings && !o.tie.opened) else { return };
        if o.done < o.need + f64::from(o.offended()) * s.heart_early_asks {
            return;
        }
        o.tie.opened = true;
        o.offences.clear();
        o.done = 0.0;
        o.need = (able as f64 * s.wings_blows_per_hero).ceil().max(1.0);
        o.turns_at = now;
        o.ends_at = now + if able == 1 { s.lone_wings_open_ticks } else { s.wings_open_ticks };
        let effects = vec![self.trial_effect(boss, trials::PARTED_STATUS)];
        events.push(Event::Resolved(self.trial_words(boss, Some(trials::PARTED_LINE.into()), effects)));
    }

    pub(super) fn chain_wears(&self, o: &Open, stance: impl Fn(usize) -> bool) -> Vec<(usize, &'static str)> {
        let mut out = Vec::new();
        for &end in &o.tie.ends {
            out.push((end, trials::TIED_TOKEN));
            let other = o.tie.ends.iter().copied().find(|e| *e != end).unwrap_or(end);
            let alone = self.fighters[other].kind != CombatantKind::Player;
            if stance(if alone { end } else { other }) {
                out.push((end, trials::TAUT_TOKEN));
            }
            if o.tie.pulled.contains(&end) {
                out.push((end, trials::PULLED_TOKEN));
            }
        }
        out
    }

    pub(super) fn chain_hurts(&mut self, o: &Open, share: f64) -> Vec<ResolvedEffect> {
        let heroes: Vec<usize> =
            o.tie.ends.iter().copied().filter(|e| self.fighters[*e].kind == CombatantKind::Player && self.fighters[*e].alive).collect();
        heroes.into_iter().flat_map(|h| self.trial_hit(h, share)).collect()
    }

    pub(super) fn chain_needs(ends: &[usize], boss: usize, tune: &BossStages) -> f64 {
        if ends.contains(&boss) { tune.lone_pulls as f64 } else { ends.len() as f64 }
    }
}
