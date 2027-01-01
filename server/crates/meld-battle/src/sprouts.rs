//! Nestiph (DG-221, docs/proposals/boss-stages.md): what dies by her sprouts, and each body in
//! flower is a step of power. Nothing here runs for any other boss.

use std::collections::HashMap;

use meld_proto::enums::CombatantKind;
use meld_proto::trials::{self, Bodies, Built, Watch, GROWTH, GRUB, VATMOTHER};

use super::trial::{Open, Order};
use crate::{Battle, Event, ResolvedEffect};

#[derive(Default)]
pub(super) struct Garden {
    /// Turns of her own since the last Grub.
    turns: u32,
    /// Of hers, and up when last seen. They sprout where they fall.
    watched: Vec<usize>,
    /// Who has fallen, and what sprouted from them.
    heroes: HashMap<usize, Option<usize>>,
    seed: Seed,
    /// She has been down once.
    lain: bool,
    /// What is still to open while she is down, and when.
    opening: Vec<(usize, u64)>,
    opened: usize,
}

#[derive(Default)]
struct Seed {
    /// 1 and it opens.
    fed: f64,
    bites: u32,
}

impl Battle {
    fn grows(&self) -> bool {
        self.builds() == Some(Built::Growth)
    }

    fn garden(&mut self) -> Option<&mut Garden> {
        let hers = self.grows();
        self.trial.as_mut().filter(|_| hers).map(|t| &mut t.stages.garden)
    }

    fn up(&self, i: usize) -> bool {
        self.fighters[i].alive && self.fighters[i].fade.is_none()
    }

    fn calls(&mut self, boss: usize, name: &str, share: f64, acts: bool) -> Option<usize> {
        let mut body = self.trial.as_ref()?.body.clone()?;
        body.monster_kind = Some(name.to_string());
        body.max_hp = ((f64::from(body.max_hp) * share).round() as i32).max(1);
        body.hp = body.max_hp;
        self.summon(boss, Bodies { name: "", count: 1, acts }, &body).first().copied()
    }

    fn sprouts(&mut self) -> Option<usize> {
        let (boss, share, most) = self.trial.as_ref().map(|t| (t.boss, t.stages.tune.growth_hp_mult, t.stages.tune.growths_most))?;
        if !self.fighters[boss].alive || self.ended || self.kept().len() >= most {
            return None;
        }
        let new = self.calls(boss, GROWTH, share, false)?;
        self.trial.as_mut()?.stages.kept.bodies.push(new);
        Some(new)
    }

    /// Whatever has died since the last look is in flower, and a hero who has got up takes theirs along.
    pub(super) fn what_died_sprouts(&mut self) {
        let Some(g) = self.garden() else { return };
        let (watched, heroes) = (std::mem::take(&mut g.watched), g.heroes.clone());
        let (up, down): (Vec<usize>, Vec<usize>) = watched.into_iter().partition(|i| self.fighters[*i].alive);
        if let Some(g) = self.garden() {
            g.watched = up;
        }
        for _ in down {
            self.sprouts();
        }
        for (hero, growth) in heroes.iter().filter(|(h, _)| self.fighters[**h].alive).map(|(h, g)| (*h, *g)).collect::<Vec<_>>() {
            growth.into_iter().for_each(|g| drop(self.fall(g)));
            self.garden().into_iter().for_each(|g| { g.heroes.remove(&hero); });
        }
        let fallen = |i: &usize| self.fighters[*i].kind == CombatantKind::Player && !self.fighters[*i].alive && !self.fighters[*i].away;
        let fallen: Vec<usize> = (0..self.fighters.len()).filter(fallen).filter(|i| !heroes.contains_key(i)).collect();
        for hero in fallen {
            let growth = self.sprouts();
            self.garden().into_iter().for_each(|g| { g.heroes.insert(hero, growth); });
        }
    }

    /// Her pods are not hers to keep, unless nobody had them all down.
    pub(super) fn leaves_lying(&mut self, o: &Open, answered: bool) {
        if !self.grows() || answered {
            return;
        }
        if o.row.watch == Watch::Pods {
            for _ in &o.bodies {
                self.sprouts();
            }
        }
    }

    /// One more, on turns of her own that open no move.
    pub(super) fn a_grub_hatches(&mut self, boss: usize) {
        let Some(t) = self.trial.as_ref().filter(|t| t.boss == boss && t.open.is_none()) else { return };
        let (every, most, share) = (t.stages.tune.grub_every_turns, t.stages.tune.grubs_most, t.stages.tune.grub_hp_mult);
        let Some(g) = self.garden() else { return };
        g.turns += 1;
        if g.turns < every || g.watched.len() >= most {
            return;
        }
        g.turns = 0;
        self.hatches(boss, share);
    }

    fn hatches(&mut self, boss: usize, share: f64) -> Option<usize> {
        let new = self.calls(boss, GRUB, share, true)?;
        self.garden()?.watched.push(new);
        Some(new)
    }

    /// An aimed blow, however soft, and there is nothing left of it.
    pub(super) fn cuts_a_growth(&mut self, i: usize, order: &Order) -> Vec<ResolvedEffect> {
        let psyker = self.fighters[i].focus_max > 0;
        let at = order.aim(psyker).and_then(|id| self.idx(id)).filter(|b| self.grows() && self.kept().contains(b));
        at.map_or_else(Vec::new, |b| self.fall(b))
    }

    pub(super) fn brings_the_vatmother(&mut self, boss: usize) -> Vec<usize> {
        let Some(share) = self.trial.as_ref().map(|t| t.stages.tune.vatmother_hp_mult) else { return Vec::new() };
        let Some(her) = self.calls(boss, VATMOTHER, share, true) else { return Vec::new() };
        for _ in self.kept().len()..2 {
            self.sprouts();
        }
        vec![her]
    }

    /// While she stands, one of what is lying there gets up again.
    pub(super) fn nothing_goes_to_waste(&mut self, events: &mut Vec<Event>) {
        let now = self.tick_count;
        let Some((boss, tune)) = self.trial.as_ref().map(|t| (t.boss, t.stages.tune.clone())) else { return };
        if !self.grows() || self.ended || !self.fighters[boss].alive {
            return;
        }
        let Some(o) = self.trial.as_mut().and_then(|t| t.open.as_mut()).filter(|o| o.row.watch == Watch::Body && now >= o.turns_at) else { return };
        o.turns_at = now + tune.vat_ticks;
        let her = o.bodies.first().copied();
        if !her.is_some_and(|b| self.up(b)) || self.garden().is_none_or(|g| g.watched.len() >= tune.vat_grubs_most) {
            return;
        }
        let Some(growth) = self.kept().into_iter().find(|b| !self.was_a_hero(*b)) else { return };
        self.fall(growth);
        if let Some(grub) = self.hatches(boss, tune.grub_hp_mult) {
            let rose = vec![self.trial_effect(grub, trials::ROSE_STATUS)];
            events.push(Event::Resolved(self.trial_words(boss, None, rose)));
        }
    }

    /// Her Grubs fall when she does.
    pub(super) fn hatched(&mut self) -> Vec<usize> {
        self.garden().map_or_else(Vec::new, |g| std::mem::take(&mut g.watched))
    }

    fn was_a_hero(&self, growth: usize) -> bool {
        self.trial.as_ref().is_some_and(|t| t.stages.garden.heroes.values().any(|g| *g == Some(growth)))
    }

    fn seeded(&self) -> Option<usize> {
        self.opened().filter(|o| o.row.watch == Watch::Seed)?.mark
    }

    pub(super) fn plants_a_seed(&mut self) {
        self.garden().into_iter().for_each(|g| g.seed = Seed::default());
    }

    /// What a friend, a bottle or the hero's own skill gives a hero with a seed in them goes to the seed.
    pub(super) fn the_seed_drinks(&mut self, i: usize, raw: i32) -> Option<Vec<ResolvedEffect>> {
        if raw <= 0 || self.active_actor.is_none() || self.seeded() != Some(i) {
            return None;
        }
        let whole = self.trial.as_ref()?.stages.tune.seed_drinks;
        let share = f64::from(raw) / f64::from(self.fighters[i].max_hp.max(1));
        self.garden()?.seed.fed += share / whole.max(f64::EPSILON);
        Some(vec![self.trial_effect(i, trials::DRANK_STATUS)])
    }

    pub(super) fn the_seed_bites(&mut self, events: &mut Vec<Event>) {
        let now = self.tick_count;
        let Some(hero) = self.seeded().filter(|_| !self.ended) else { return };
        let Some((boss, tune)) = self.trial.as_ref().map(|t| (t.boss, t.stages.tune.clone())) else { return };
        let guards = self.trial.as_ref().is_some_and(|t| t.stance.contains(&hero));
        let Some(o) = self.trial.as_mut().and_then(|t| t.open.as_mut()).filter(|o| now >= o.turns_at) else { return };
        o.turns_at = now + tune.seed_every_ticks;
        let Some(g) = self.garden().filter(|g| g.seed.bites < tune.seed_bites) else { return };
        g.seed.bites += 1;
        if !guards {
            g.seed.fed += tune.seed_roots;
        }
        let hit = self.trial_hit(hero, if guards { tune.seed_hit_guarded } else { tune.seed_hit });
        events.push(Event::Resolved(self.trial_words(boss, None, hit)));
        self.check_terminal(events);
    }

    /// `(has withered, has opened)`.
    pub(super) fn the_seed_is_done(&self) -> (bool, bool) {
        let Some(t) = self.trial.as_ref().filter(|_| self.seeded().is_some()) else { return (false, false) };
        let opens = t.stages.garden.seed.fed >= 1.0;
        (t.stages.garden.seed.bites >= t.stages.tune.seed_bites && !opens, opens)
    }

    pub(super) fn seed_worn(&self) -> Option<(usize, u32)> {
        let hero = self.seeded()?;
        let fed = self.trial.as_ref()?.stages.garden.seed.fed.clamp(0.0, 1.0);
        Some((hero, (fed * 100.0).round() as u32))
    }

    /// Nothing finishes her while there is something lying there for her to get up on.
    pub(super) fn will_not_stay_down(&self) -> bool {
        let Some(t) = self.trial.as_ref() else { return false };
        self.grows()
            && t.stages.is_last()
            && self.tick_count < t.tune.rage_after_ticks
            && (!t.stages.garden.lain || !self.kept().is_empty() || self.is_down())
    }

    pub(super) fn is_down(&self) -> bool {
        self.opened().is_some_and(|o| o.row.watch == Watch::Undying)
    }

    /// Her death opens the last of her moves. It is not a turn of hers.
    pub(super) fn she_falls(&mut self, events: &mut Vec<Event>) {
        let Some(t) = self.trial.as_ref() else { return };
        let (boss, last) = (t.boss, t.stages.is_last());
        if !self.grows() || !last || t.open.is_some() || self.ended || !self.fighters[boss].alive || !self.at_its_least(boss) {
            return;
        }
        if let Ok(Some(res)) = self.begin_trial(boss, events) {
            events.push(Event::Resolved(res));
        }
    }

    /// Everything lying there, and the first time there is always something.
    pub(super) fn all_of_it_flowers(&mut self, able: usize) -> Vec<usize> {
        let Some(tune) = self.trial.as_ref().map(|t| t.stages.tune.clone()) else { return Vec::new() };
        let least = if able == 1 { tune.lone_undying_least } else { tune.undying_least };
        let (first, every) = if able == 1 { (tune.lone_undying_first_ticks, tune.lone_undying_every_ticks) } else { (tune.undying_first_ticks, tune.undying_every_ticks) };
        let first_time = self.garden().is_some_and(|g| !std::mem::replace(&mut g.lain, true));
        if first_time {
            for _ in self.kept().len()..least {
                self.sprouts();
            }
        }
        let (now, all) = (self.tick_count, self.kept());
        let opening = all.iter().enumerate().map(|(n, b)| (*b, now + first + every * n as u64)).collect();
        if let Some(g) = self.garden() {
            (g.opening, g.opened) = (opening, 0);
        }
        all
    }

    pub(super) fn the_last_opens_at(&self) -> Option<u64> {
        self.trial.as_ref()?.stages.garden.opening.iter().map(|(_, at)| *at).max()
    }

    /// One opens, and then the next, unless it was cleared.
    pub(super) fn they_open_in_turn(&mut self, events: &mut Vec<Event>) {
        if !self.is_down() || self.ended {
            return;
        }
        let now = self.tick_count;
        let up = self.kept();
        let Some(g) = self.garden() else { return };
        g.opening.retain(|(b, _)| up.contains(b));
        let due: Vec<usize> = g.opening.iter().filter(|(_, at)| *at <= now).map(|(b, _)| *b).collect();
        g.opening.retain(|(_, at)| *at > now);
        g.opened += due.len();
        let next = g.opening.first().copied();
        let Some((boss, o)) = self.trial.as_mut().and_then(|t| Some((t.boss, t.open.as_mut()?))) else { return };
        o.bare = next.map(|(b, _)| b);
        for b in due {
            let mut effects = vec![self.trial_effect(b, trials::ROSE_STATUS)];
            effects.extend(self.fall(b));
            events.push(Event::Resolved(self.trial_words(boss, None, effects)));
        }
    }

    /// `(nothing is left to open, something did)`.
    pub(super) fn the_floor_is_clear(&self) -> (bool, bool) {
        let Some(t) = self.trial.as_ref().filter(|_| self.is_down()) else { return (false, false) };
        (t.stages.garden.opening.is_empty(), t.stages.garden.opened > 0)
    }

    pub(super) fn next_opens(&self) -> Option<(u64, u64)> {
        let t = self.trial.as_ref().filter(|_| self.is_down())?;
        let (_, at) = t.stages.garden.opening.first()?;
        let lone = self.able().len() <= 1;
        let of = if lone { t.stages.tune.lone_undying_first_ticks } else { t.stages.tune.undying_first_ticks };
        Some((at.saturating_sub(of), *at))
    }

    /// A share of her for each that opened.
    pub(super) fn rises_with(&self) -> f64 {
        self.trial.as_ref().map_or(0.0, |t| t.stages.tune.rise_heal * t.stages.garden.opened as f64)
    }

    pub(super) fn dies_of_it(&mut self, boss: usize) -> Vec<ResolvedEffect> {
        self.fighters[boss].holds_at = 0;
        self.fall(boss)
    }
}
