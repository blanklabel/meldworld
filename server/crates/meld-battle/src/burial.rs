//! The Sepulcher (DG-213, docs/proposals/boss-stages.md): the headstones it leaves standing, the
//! ghosts tied to them, and the graves it comes up out of.

use super::*;
use crate::trial::Open;
use meld_proto::trials::{self, Bodies, Trial, Watch};

/// Who gets up when nothing has been beaten on this floor.
const STRANGERS: [&str; 2] = ["sand_shade", "ice_revenant"];

#[derive(Default)]
pub(super) struct Graves {
    /// Each headstone standing, and the ghost tied to it.
    pub(super) stones: Vec<(usize, Option<usize>)>,
    /// The kinds of what the party has beaten on this floor.
    beaten: Vec<String>,
    raised: usize,
    /// What the order being carried out is aimed at.
    aimed: Option<usize>,
}

/// `Burrows`: where it will come up, and when.
#[derive(Default)]
pub(super) struct Dig {
    pub(super) place: Option<usize>,
    was: Option<usize>,
    pub(super) from: u64,
    pub(super) at: u64,
    pub(super) left: usize,
    got_through: usize,
}

impl Battle {
    /// Who a Sepulcher's ghosts are.
    pub fn remember_the_beaten(&mut self, kinds: Vec<String>) {
        if let Some(t) = self.trial.as_mut() {
            t.stages.graves.beaten = kinds;
        }
    }

    pub(super) fn aims_at(&mut self, target: Option<&str>) {
        let i = target.and_then(|t| self.idx(t));
        if let Some(t) = self.trial.as_mut() {
            t.stages.graves.aimed = i;
        }
    }

    /// A headstone only gives way to a blow meant for it. A Psyker's Foci have a rule of their own.
    pub(super) fn grazes_a_headstone(&self, i: usize) -> bool {
        self.is_headstone(i) && !self.meant_for(i)
    }

    pub(super) fn meant_for(&self, i: usize) -> bool {
        let sends = self.active_actor.is_some_and(|a| self.fighters[a].focus_max > 0);
        sends || self.trial.as_ref().is_none_or(|t| t.stages.graves.aimed == Some(i))
    }

    pub(super) fn dead_power(&self, boss: usize) -> f64 {
        let Some(t) = self.trial.as_ref().filter(|t| t.stages.casting && t.boss == boss) else {
            return 1.0;
        };
        let steps = t.stages.graves.stones.len().min(t.stages.tune.power_steps as usize);
        1.0 + t.stages.tune.dead_per_step * steps as f64
    }

    pub(super) fn is_headstone(&self, i: usize) -> bool {
        self.trial.as_ref().is_some_and(|t| t.stages.graves.stones.iter().any(|(s, _)| *s == i))
    }

    pub(super) fn is_ghost(&self, i: usize) -> bool {
        self.trial.as_ref().is_some_and(|t| t.stages.graves.stones.iter().any(|(_, g)| *g == Some(i)))
    }

    pub(super) fn underground(&self, i: usize) -> bool {
        let t = self.trial.as_ref().filter(|t| t.boss == i);
        t.and_then(|t| t.open.as_ref()).is_some_and(|o| o.row.watch == Watch::Burrows)
    }

    /// The headstones a move is about: new ones, and for `Haunted` any that has no ghost yet.
    pub(super) fn open_graves(&mut self, boss: usize, row: &Trial, kind: Bodies, stone: &Fighter) -> Vec<usize> {
        let Some(t) = self.trial.as_ref() else { return Vec::new() };
        let tune = t.stages.tune.clone();
        let standing = t.stages.graves.stones.clone();
        let quiet: Vec<usize> = standing.iter().filter(|(_, g)| g.is_none()).map(|(s, _)| *s).collect();
        let room = tune.graves_most.saturating_sub(standing.len());
        let count = match row.watch {
            Watch::Haunted => kind.count.saturating_sub(quiet.len()),
            Watch::Burrows => tune.graves_least.saturating_sub(standing.len()).max(kind.count),
            _ => kind.count,
        };
        let mut stone = stone.clone();
        if row.watch != Watch::Body {
            stone.max_hp = ((f64::from(stone.max_hp) * tune.grave_hp_mult).round() as i32).max(1);
            stone.hp = stone.max_hp;
        }
        let new = self.summon(boss, Bodies { count: count.min(room), ..kind }, &stone);
        if let Some(t) = self.trial.as_mut() {
            t.stages.graves.stones.extend(new.iter().map(|s| (*s, None)));
        }
        match row.watch {
            Watch::Haunted => {
                let mut asked: Vec<usize> = quiet.into_iter().chain(new).take(kind.count).collect();
                for s in &asked {
                    self.raise_a_ghost(boss, *s, tune.ghost_atk_share);
                }
                // With no room for more, it is about the last of those already up.
                let more = standing.iter().rev().map(|(s, _)| *s).filter(|s| !asked.contains(s)).collect::<Vec<_>>();
                let short = kind.count.saturating_sub(asked.len());
                asked.extend(more.into_iter().take(short));
                asked
            }
            Watch::Burrows => standing.iter().map(|(s, _)| *s).chain(new).collect(),
            _ => new,
        }
    }

    fn raise_a_ghost(&mut self, boss: usize, stone: usize, atk_share: f64) {
        let Some(t) = self.trial.as_mut() else { return };
        let g = &mut t.stages.graves;
        let kind = match g.beaten.len() {
            0 => STRANGERS[g.raised % STRANGERS.len()].to_string(),
            n => g.beaten[g.raised % n].clone(),
        };
        g.raised += 1;
        let (it, its) = (&self.fighters[boss], &self.fighters[stone]);
        let mut f = its.clone();
        f.combatant_id = format!("{}-ghost", its.combatant_id);
        f.monster_kind = Some(kind);
        f.max_hp = its.max_hp * 2;
        f.hp = f.max_hp;
        f.atk = ((f64::from(it.base_atk) * atk_share).round() as i32).max(1);
        f.base_atk = f.atk;
        f.speed_stat = it.speed_stat;
        f.basic_attack_type = it.basic_attack_type;
        f.statuses = vec![format!("{}{}", trials::GHOST_TOKEN, its.combatant_id)];
        let i = self.fighters.len();
        let views = self.join(vec![f]);
        if let Some(t) = self.trial.as_mut() {
            t.arrivals.extend(views);
            t.stages.graves.stones.iter_mut().filter(|(s, _)| *s == stone).for_each(|s| s.1 = Some(i));
        }
    }

    /// A ghost goes as its stone does.
    pub(super) fn lay_to_rest(&mut self, events: &mut Vec<Event>) {
        let Some(t) = self.trial.as_ref().filter(|_| !self.ended) else { return };
        let (boss, stones) = (t.boss, &t.stages.graves.stones);
        let broken = |s: &usize| !self.fighters[*s].alive || self.fighters[*s].fade.is_some();
        let gone: Vec<(usize, Option<usize>)> = stones.iter().filter(|(s, _)| broken(s)).copied().collect();
        if gone.is_empty() {
            return;
        }
        let bodies: Vec<usize> = gone.iter().flat_map(|(s, g)| [Some(*s), *g]).flatten().collect();
        let effects = self.bodies_fall(&bodies);
        if let Some(t) = self.trial.as_mut() {
            t.stages.graves.stones.retain(|s| !gone.contains(s));
        }
        if !effects.is_empty() {
            events.push(Event::Resolved(self.trial_words(boss, None, effects)));
        }
    }

    pub(super) fn close_the_graves(&mut self) -> Vec<ResolvedEffect> {
        let Some(t) = self.trial.as_mut() else { return Vec::new() };
        let stones = std::mem::take(&mut t.stages.graves.stones);
        let bodies: Vec<usize> = stones.into_iter().flat_map(|(s, g)| [Some(s), g]).flatten().collect();
        self.bodies_fall(&bodies)
    }

    pub(super) fn dig(&self, watch: Watch) -> Dig {
        let Some(tune) = self.trial.as_ref().map(|t| &t.stages.tune).filter(|_| watch == Watch::Burrows) else {
            return Dig::default();
        };
        let now = self.tick_count;
        Dig { left: tune.rises, from: now, at: now + tune.rise_quiet_ticks, ..Dig::default() }
    }

    fn digging(&mut self) -> Option<&mut Open> {
        self.trial.as_mut()?.open.as_mut().filter(|o| o.row.watch == Watch::Burrows && o.dig.left > 0)
    }

    /// `Burrows`: the earth stirs over a grave, and then it is driven back down or comes up.
    pub(super) fn stir_the_graves(&mut self, events: &mut Vec<Event>) {
        let now = self.tick_count;
        let Some((boss, tune)) = self.trial.as_ref().map(|t| (t.boss, t.stages.tune.clone())) else { return };
        if self.ended || !self.fighters[boss].alive || self.fighters[boss].fade.is_some() {
            return;
        }
        let stones: Vec<usize> = self.trial.iter().flat_map(|t| t.stages.graves.stones.iter().map(|s| s.0)).collect();
        let Some(o) = self.digging() else { return };
        let (place, was, at, mark) = (o.dig.place, o.dig.was, o.dig.at, o.mark);
        let done = o.done >= o.need;
        let Some(place) = place else {
            if now >= at && !stones.is_empty() {
                self.stir(&stones, was, mark, &tune);
            }
            return;
        };
        let driven = done || !stones.contains(&place);
        if driven {
            self.goes_under(tune.rise_quicker_ticks, false);
            let mut effects = vec![self.trial_effect(place, trials::DRIVEN_STATUS)];
            effects.extend(self.trial_hit(boss, tune.rise_driven));
            events.push(Event::Resolved(self.trial_words(boss, None, effects)));
            self.check_terminal(events);
            return;
        }
        let there = |b: &Battle, h: usize| b.fighters[h].alive && !b.fighters[h].away;
        let mark = match mark.filter(|m| there(self, *m)) {
            Some(m) => m,
            None => {
                let able = self.able();
                let next = self.one_of(&able);
                let Some(o) = self.digging() else { return };
                o.mark = next;
                let Some(next) = next else { return };
                next
            }
        };
        if now < at {
            return;
        }
        let held = self.trial.as_ref().is_some_and(|t| t.stance.contains(&mark));
        self.goes_under(tune.rise_quiet_ticks, true);
        let mut effects = vec![self.trial_effect(place, trials::ROSE_UP_STATUS)];
        effects.extend(self.trial_hit(mark, if held { tune.rise_hit_guarded } else { tune.rise_hit }));
        events.push(Event::Resolved(self.trial_words(boss, None, effects)));
        self.check_terminal(events);
    }

    /// Somewhere else than last time, for somebody else, wherever there is a choice.
    fn stir(&mut self, stones: &[usize], was: Option<usize>, last: Option<usize>, tune: &meld_balance::BossStages) {
        let able = self.able();
        let but = |from: &[usize], not: Option<usize>| -> Vec<usize> {
            let rest: Vec<usize> = from.iter().copied().filter(|x| Some(*x) != not).collect();
            if rest.is_empty() { from.to_vec() } else { rest }
        };
        let place = self.one_of(&but(stones, was));
        let mark = self.one_of(&but(&able, last));
        let now = self.tick_count;
        let Some(o) = self.digging() else { return };
        o.mark = mark;
        o.done = 0.0;
        o.need = (able.len() as f64 * tune.rise_blows_per_hero).ceil().max(1.0);
        let stirs = if able.len() < 2 { tune.lone_rise_stirs_ticks } else { tune.rise_stirs_ticks };
        (o.dig.place, o.dig.was, o.dig.from, o.dig.at) = (place, place, now, now + stirs);
    }

    fn goes_under(&mut self, quiet: u64, got_through: bool) {
        let now = self.tick_count;
        let Some(o) = self.digging() else { return };
        o.dig.left -= 1;
        o.dig.got_through += usize::from(got_through);
        o.dig.place = None;
        o.done = 0.0;
        (o.dig.from, o.dig.at) = (now, now + quiet);
    }

    /// `(over, answered)`.
    pub(super) fn dug_out(&self, o: &Open) -> (bool, bool) {
        let nowhere = self.trial.as_ref().is_none_or(|t| t.stages.graves.stones.is_empty());
        (nowhere || o.dig.left == 0, nowhere || (o.dig.left == 0 && o.dig.got_through == 0))
    }
}
