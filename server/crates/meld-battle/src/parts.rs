//! Termina (EB-2, docs/proposals/boss-stages.md): a Lamp, a Piston and a Boiler bolted to her, each
//! giving her something, the Cogwright who puts them back, and an engine that starts from cold.

use super::*;
use crate::trial::{Open, Order};
use meld_proto::trials::{self, Built, Watch, BOILER, LAMP, PARTS, PISTON};

/// What only the Boiler lets her do.
const ITS_FIRE: &[&str] = &["brimstone_vent", "overpressure"];

#[derive(Default)]
pub(super) struct Works {
    /// Turns of her own since something was last bolted on.
    turns: u32,
    /// Skills the Boiler has heard.
    heat: u32,
    begun: bool,
    had_lamp: bool,
    /// Blows at the Cogwright, in the move now open.
    at_him: usize,
    /// No signals before this, with the Lamp not long broken.
    dark_until: u64,
}

/// `ColdStart`: the current going round the parts.
#[derive(Default)]
pub(super) struct Current {
    /// It is in the part that is bare, until the clock runs out.
    pub(super) lit: bool,
    pub(super) from: u64,
    pub(super) beats: usize,
    /// Blows each part still takes.
    holds: HashMap<usize, u32>,
    last: Option<usize>,
}

impl Current {
    pub(super) fn blows_wanted(&self) -> f64 {
        f64::from(self.holds.values().sum::<u32>())
    }
}

impl Battle {
    fn machine(&self) -> bool {
        self.builds() == Some(Built::Parts)
    }

    fn part(&self, name: &str) -> Option<usize> {
        self.kept().into_iter().find(|b| self.fighters[*b].monster_kind.as_deref() == Some(name))
    }

    pub(super) fn has_part(&self, boss: usize, name: &str) -> bool {
        self.machine() && self.trial.as_ref().is_some_and(|t| t.boss == boss) && self.part(name).is_some()
    }

    /// Without her Boiler she has no fire.
    pub(super) fn has_the_part_for(&self, i: usize, ability: &str) -> bool {
        let hers = self.machine() && self.trial.as_ref().is_some_and(|t| t.boss == i);
        !hers || !ITS_FIRE.contains(&ability) || self.part(BOILER).is_some()
    }

    /// Her signals are the Lamp's.
    pub(super) fn is_dark_for(&self, row: &trials::Trial) -> bool {
        self.machine() && row.watch == Watch::Signals && (self.part(LAMP).is_none() || self.trial.as_ref().is_some_and(|t| self.tick_count < t.stages.works.dark_until))
    }

    fn bolts_on(&mut self, boss: usize, name: &str) -> Option<usize> {
        let t = self.trial.as_ref()?;
        let share = t.stages.tune.part_hp_mult;
        let mut body = t.body.clone()?;
        body.monster_kind = Some(name.to_string());
        body.max_hp = ((f64::from(body.max_hp) * share).round() as i32).max(1);
        body.hp = body.max_hp;
        let kind = trials::Bodies { name: "", count: 1, acts: false };
        let new = self.summon(boss, kind, &body).first().copied()?;
        if let Some(t) = self.trial.as_mut() {
            t.stages.kept.bodies.push(new);
            t.stages.works.heat = if name == BOILER { 0 } else { t.stages.works.heat };
        }
        Some(new)
    }

    fn missing(&self) -> Option<&'static str> {
        PARTS.into_iter().find(|p| self.part(p).is_none())
    }

    /// The Lamp is on her from the start, and the Piston too if a Winder got away to her.
    pub(super) fn the_works_start(&mut self) {
        let Some(boss) = self.trial.as_ref().filter(|t| self.machine() && !t.stages.works.begun && !self.ended).map(|t| t.boss) else { return };
        if let Some(t) = self.trial.as_mut() {
            t.stages.works.begun = true;
        }
        self.bolts_on(boss, LAMP);
        if self.cogwright_mult > 1.0 {
            self.bolts_on(boss, PISTON);
        }
    }

    /// One more, on turns of her own that open no move.
    pub(super) fn bolts_another_on(&mut self, boss: usize) {
        if !self.machine() {
            return;
        }
        let Some(t) = self.trial.as_mut().filter(|t| t.boss == boss && t.open.is_none()) else { return };
        t.stages.works.turns += 1;
        if t.stages.works.turns < t.stages.tune.part_every_turns {
            return;
        }
        t.stages.works.turns = 0;
        if let Some(name) = self.missing() {
            self.bolts_on(boss, name);
        }
    }

    /// The Piston brings her next blow on behind a plain one.
    pub(super) fn the_piston_follows(&mut self, boss: usize) {
        if self.has_part(boss, PISTON) {
            let charged = self.trial.as_ref().map_or(0.0, |t| t.stages.tune.piston_charges);
            self.fighters[boss].gauge = self.fighters[boss].gauge.max(charged);
        }
    }

    /// The Lamp has gone out: she has no signals until there is another, and not at once.
    pub(super) fn mind_the_lamp(&mut self) {
        if !self.machine() {
            return;
        }
        let (now, lamp) = (self.tick_count, self.part(LAMP).is_some());
        let Some(t) = self.trial.as_mut() else { return };
        if t.stages.works.had_lamp && !lamp {
            t.stages.works.dark_until = now + t.stages.tune.lamp_rest_ticks;
        }
        t.stages.works.had_lamp = lamp;
    }

    /// Skills used near the Boiler heat it, until it bursts over everybody and is gone.
    pub(super) fn heats_the_boiler(&mut self, i: usize, order: &Order) -> Vec<ResolvedEffect> {
        let psyker = self.fighters[i].focus_max > 0;
        let Some(boiler) = self.part(BOILER).filter(|_| self.machine() && order.ability(psyker).is_some()) else { return Vec::new() };
        let Some(t) = self.trial.as_mut() else { return Vec::new() };
        t.stages.works.heat += 1;
        let tune = &t.stages.tune;
        let (most, hit) = (tune.boiler_skills, tune.boiler_burst);
        if t.stages.works.heat < most || t.open.as_ref().is_some_and(|o| o.row.watch == Watch::ColdStart) {
            return Vec::new();
        }
        t.stages.works.heat = 0;
        let mut effects = vec![self.trial_effect(boiler, trials::BURST_STATUS)];
        effects.extend(self.fall(boiler));
        for h in self.standing() {
            effects.extend(self.trial_hit(h, hit));
        }
        effects
    }

    /// From 1, for the Boiler to wear.
    pub(super) fn boiler_heat(&self) -> Option<(usize, u32)> {
        let boiler = self.part(BOILER).filter(|_| self.machine())?;
        let t = self.trial.as_ref()?;
        let worn = (f64::from(t.stages.works.heat) / f64::from(t.stages.tune.boiler_skills.max(1)) * 3.0).ceil();
        Some((boiler, worn as u32))
    }

    fn standing(&self) -> Vec<usize> {
        (0..self.fighters.len()).filter(|i| self.fighters[*i].kind == CombatantKind::Player && self.fighters[*i].alive && !self.fighters[*i].away).collect()
    }

    fn mending(&mut self) -> Option<&mut Open> {
        let hers = self.machine();
        self.trial.as_mut()?.open.as_mut().filter(|o| hers && o.row.watch == Watch::Body)
    }

    /// A blow at the Cogwright. Enough of them fell him, however soft they are.
    pub(super) fn strikes_the_cogwright(&mut self) -> Vec<ResolvedEffect> {
        self.knocked_off_it();
        let few = self.able().len() == 1;
        let Some(him) = self.mending().and_then(|o| o.bodies.first().copied()).filter(|b| self.fighters[*b].fade.is_none()) else { return Vec::new() };
        let Some(t) = self.trial.as_mut() else { return Vec::new() };
        t.stages.works.at_him += 1;
        let most = if few { t.stages.tune.lone_mender_blows } else { t.stages.tune.mender_blows };
        let left = 1.0 - t.stages.works.at_him as f64 / (most as f64 * self.cogwright_mult.max(1.0));
        if left <= 0.0 {
            return self.fall(him);
        }
        let over = f64::from(self.fighters[him].hp) / f64::from(self.fighters[him].max_hp.max(1)) - left;
        if over > 0.0 { self.trial_hit(him, over) } else { Vec::new() }
    }

    pub(super) fn he_sets_to_work(&mut self) {
        self.trial.iter_mut().for_each(|t| t.stages.works.at_him = 0);
    }

    fn knocked_off_it(&mut self) {
        let (now, ticks) = (self.tick_count, self.trial.as_ref().map_or(0, |t| t.stages.tune.mend_ticks));
        if let Some(o) = self.mending() {
            o.turns_at = now + ticks;
        }
    }

    /// He puts back what is missing, then what is worst off, and then sees to her.
    pub(super) fn the_cogwright_mends(&mut self, events: &mut Vec<Event>) {
        let now = self.tick_count;
        let Some((boss, tune)) = self.trial.as_ref().map(|t| (t.boss, t.stages.tune.clone())) else { return };
        if self.ended || !self.fighters[boss].alive {
            return;
        }
        let Some(him) = self.mending().filter(|o| now >= o.turns_at).and_then(|o| o.bodies.first().copied()) else { return };
        if !self.fighters[him].alive || self.fighters[him].fade.is_some() {
            return;
        }
        self.knocked_off_it();
        let hurt = |b: &usize| self.fighters[*b].max_hp - self.fighters[*b].hp;
        let worst = self.kept().into_iter().filter(|b| hurt(b) > 0).max_by_key(hurt);
        let effects = if let Some(name) = self.missing() {
            let on = self.bolts_on(boss, name).unwrap_or(boss);
            vec![self.trial_effect(on, trials::MENDED_STATUS)]
        } else {
            let (who, share) = worst.map_or((boss, tune.mend_her), |b| (b, 1.0));
            let raw = self.scaled_to(who, share);
            let mut effects = self.apply_heal(who, raw);
            effects.push(self.trial_effect(who, trials::MENDED_STATUS));
            effects
        };
        events.push(Event::Resolved(self.trial_words(boss, None, effects)));
    }

    /// She is off, and nothing of hers moves but what is bolted to her.
    pub(super) fn stands_dark(&self) -> bool {
        self.trial.as_ref().and_then(|t| t.open.as_ref()).is_some_and(|o| o.row.watch == Watch::ColdStart)
    }

    /// Whatever is missing goes back on in a hurry, and comes off at a touch.
    pub(super) fn goes_cold(&mut self, boss: usize, able: usize) -> (Vec<usize>, Current) {
        let most = if able == 1 { 1 } else { 2 };
        let mut holds = HashMap::new();
        for name in PARTS {
            if let Some(b) = self.part(name) {
                self.fighters[b].hp = self.fighters[b].max_hp;
                holds.insert(b, most);
            } else if let Some(b) = self.bolts_on(boss, name) {
                self.fighters[b].hp = (self.fighters[b].max_hp / 2).max(1);
                holds.insert(b, 1);
            }
        }
        let now = self.tick_count;
        let mut bodies: Vec<usize> = holds.keys().copied().collect();
        bodies.sort_unstable();
        (bodies, Current { from: now, holds, ..Current::default() })
    }

    fn turning_over(&mut self) -> Option<&mut Open> {
        self.trial.as_mut()?.open.as_mut().filter(|o| o.row.watch == Watch::ColdStart)
    }

    /// `ColdStart`: into one part and then the next, quicker each time. A part nobody struck while it
    /// was in it does what it is for.
    pub(super) fn the_current_runs(&mut self, events: &mut Vec<Event>) {
        let now = self.tick_count;
        let alone = self.able().len() <= 1;
        let Some((boss, tune)) = self.trial.as_ref().map(|t| (t.boss, t.stages.tune.clone())) else { return };
        if self.ended || !self.fighters[boss].alive {
            return;
        }
        let Some(o) = self.turning_over().filter(|o| now >= o.turns_at) else { return };
        if o.current.lit {
            let was = o.bare;
            self.goes_dark();
            if let Some(part) = was {
                let effects = self.does_its_work(part, &tune);
                events.push(Event::Resolved(self.trial_words(part, None, effects)));
                self.check_terminal(events);
            }
            return;
        }
        if o.current.beats >= tune.start_beats {
            return;
        }
        let up = self.kept();
        let Some(o) = self.turning_over() else { return };
        let after = o.current.last.and_then(|l| up.iter().position(|b| *b > l)).unwrap_or(0);
        let Some(next) = up.get(after).copied() else { return };
        let long = if alone { tune.lone_spark_ticks } else { tune.spark_ticks };
        let quicker = tune.spark_quicker.powi(o.current.beats as i32);
        o.current.beats += 1;
        (o.current.lit, o.current.last, o.current.from, o.bare) = (true, Some(next), now, Some(next));
        o.turns_at = now + ((long as f64 * quicker) as u64).max(tune.spark_least_ticks);
        o.ends_at = o.ends_at.max(o.turns_at + tune.spark_gap_ticks);
    }

    fn goes_dark(&mut self) {
        let now = self.tick_count;
        let gap = self.trial.as_ref().map_or(0, |t| t.stages.tune.spark_gap_ticks);
        if let Some(o) = self.turning_over() {
            (o.current.lit, o.current.from, o.bare, o.turns_at) = (false, now, None, now + gap);
        }
    }

    pub(super) fn she_starts(&self, o: &Open) -> bool {
        let most = self.trial.as_ref().map_or(0, |t| t.stages.tune.start_beats);
        o.row.watch == Watch::ColdStart && !o.current.lit && o.current.beats >= most && self.tick_count >= o.turns_at
    }

    fn does_its_work(&mut self, part: usize, tune: &meld_balance::BossStages) -> Vec<ResolvedEffect> {
        let all = self.standing();
        if self.fighters[part].monster_kind.as_deref() == Some(BOILER) {
            return all.into_iter().flat_map(|h| self.trial_hit(h, tune.cold_vent)).collect();
        }
        self.one_of(&all).map_or_else(Vec::new, |h| self.trial_hit(h, tune.cold_blow))
    }

    /// A blow at a part. True if the current was in it.
    pub(super) fn struck_a_part(&mut self, part: usize) -> bool {
        let Some(o) = self.turning_over().filter(|o| o.current.lit && o.bare == Some(part)) else { return false };
        let left = o.current.holds.get_mut(&part).map_or(0, |n| {
            *n = n.saturating_sub(1);
            *n
        });
        self.goes_dark();
        if left > 0 {
            self.fighters[part].hp = (self.fighters[part].max_hp / 2).max(1);
        } else {
            self.fall(part);
        }
        true
    }

    /// How much of her comes back, for each part still on.
    pub(super) fn comes_back_with(&self) -> f64 {
        self.trial.as_ref().map_or(0.0, |t| t.stages.tune.start_heal) * self.kept().len() as f64
    }
}
