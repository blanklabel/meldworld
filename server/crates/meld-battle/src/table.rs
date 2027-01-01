//! Slake (DG-222, docs/proposals/boss-stages.md): what everybody has had of him, and what he makes of
//! it. Nothing here runs for any other boss.

use std::collections::{BTreeMap, BTreeSet};

use meld_proto::enums::CombatantKind;
use meld_proto::trials::{self, Bodies, Built, Watch, GOBLET, ROAST, SWEET, VELVETMAW};

use super::trial::{Kind, Open};
use crate::{Battle, Event, ResolvedEffect};

#[derive(Default)]
pub(super) struct Table {
    /// Steps of power.
    appetite: usize,
    /// What each hero has had, until he has been paid for it.
    bill: BTreeMap<usize, u32>,
    /// He has read it out before.
    settled: bool,
    waiter: Option<usize>,
    /// Turns of his own since she last brought him something.
    turns: u32,
    laid: Vec<Dish>,
    taken: usize,
    refused: usize,
    /// Who has sent something back.
    declined: BTreeSet<usize>,
    /// Whose next blow is doubled.
    sweet: BTreeSet<usize>,
    lead: Lead,
    /// Whoever he has still to come to, the next first.
    owed: Vec<usize>,
    of: usize,
    struck: usize,
    met: usize,
    from: u64,
    at: u64,
}

struct Dish {
    body: usize,
    whose: usize,
    what: &'static str,
}

/// What he is doing for the party to do after him.
#[derive(Default)]
struct Lead {
    shows: Option<Kind>,
    beat: u32,
    from: u64,
    /// It counts from here.
    at: u64,
    ends: u64,
    long: f64,
    /// Somebody did something else in this beat.
    heard: bool,
    copied: u32,
    ignored: u32,
}

#[cfg(test)]
impl Table {
    pub(super) fn becomes(&mut self, body: usize, what: &str) {
        let what = trials::DISHES.into_iter().find(|d| *d == what).unwrap();
        self.laid.iter_mut().find(|d| d.body == body).unwrap().what = what;
    }

    pub(super) fn charge(&mut self, hero: usize, n: u32) {
        self.bill.insert(hero, n);
    }

    pub(super) fn declines(&mut self, hero: usize) {
        self.declined.insert(hero);
    }
}

const NOTHING_OWED_TICKS: u64 = 30;

impl Battle {
    fn dines(&self) -> bool {
        self.builds() == Some(Built::Appetite)
    }

    fn table(&mut self) -> Option<&mut Table> {
        let his = self.dines();
        self.trial.as_mut().filter(|_| his).map(|t| &mut t.stages.table)
    }

    fn laid(&self) -> Option<&Table> {
        self.trial.as_ref().filter(|_| self.dines()).map(|t| &t.stages.table)
    }

    pub(super) fn appetite(&self) -> usize {
        self.laid().map_or(0, |t| t.appetite)
    }

    fn hungrier(&mut self) {
        let most = self.trial.as_ref().map_or(0, |t| t.stages.tune.appetite_most);
        self.table().into_iter().for_each(|t| t.appetite = (t.appetite + 1).min(most));
    }

    pub(super) fn he_is_full(&mut self) {
        self.table().into_iter().for_each(|t| t.appetite = 0);
    }

    fn on_the_bill(&mut self, hero: usize) {
        let most = self.trial.as_ref().map_or(0, |t| t.stages.tune.bill_most);
        if let Some(t) = self.table() {
            let had = t.bill.entry(hero).or_default();
            *had = (*had + 1).min(most);
        }
    }

    /// What the party had of his floor on its way to him.
    pub(super) fn had_some_already(&mut self) {
        let heroes: Vec<usize> = (0..self.fighters.len()).filter(|i| self.fighters[*i].kind == CombatantKind::Player).collect();
        heroes.into_iter().for_each(|h| self.on_the_bill(h));
    }

    /// Of whoever could have the chair, those who have had the most.
    pub(super) fn guests_of_honor(&self, able: &[usize]) -> Option<Vec<usize>> {
        let bill = &self.laid()?.bill;
        let had = |h: &usize| bill.get(h).copied().unwrap_or(0);
        let most = able.iter().map(had).max().filter(|n| *n > 0)?;
        Some(able.iter().copied().filter(|h| had(h) == most).collect())
    }

    pub(super) fn stayed_for_it(&mut self, o: &Open) {
        let Some(hero) = o.mark.filter(|_| self.dines() && o.row.watch == Watch::Marked) else { return };
        self.on_the_bill(hero);
        self.hungrier();
    }

    pub(super) fn ate_too_much(&mut self, o: &Open) {
        if o.row.watch == Watch::Feed && o.done > o.need {
            self.hungrier();
        }
    }

    fn brings(&mut self, boss: usize, name: &str, share: f64, acts: bool) -> Option<usize> {
        let mut body = self.trial.as_ref()?.body.clone()?;
        body.monster_kind = Some(name.to_string());
        body.max_hp = ((f64::from(body.max_hp) * share).round() as i32).max(1);
        body.hp = body.max_hp;
        self.summon(boss, Bodies { name: "", count: 1, acts }, &body).first().copied()
    }

    fn waiting_on_him(&self) -> bool {
        self.laid().and_then(|t| t.waiter).is_some_and(|w| self.fighters[w].alive && self.fighters[w].fade.is_none())
    }

    /// What each of them wants most.
    fn tempts(&mut self, hero: usize) -> &'static str {
        let f = &self.fighters[hero];
        if f.hp * 5 < f.max_hp * 3 {
            return ROAST;
        }
        if f.adrenaline_max > 0 && f.adrenaline * 2 < f.adrenaline_max {
            return GOBLET;
        }
        if self.next_rand_unit() < 0.5 { GOBLET } else { SWEET }
    }

    /// A dish in front of everybody who could take one, and somebody to bring them round.
    pub(super) fn lays_it_out(&mut self, boss: usize, able: &[usize]) -> Vec<usize> {
        let Some(tune) = self.trial.as_ref().map(|t| t.stages.tune.clone()) else { return Vec::new() };
        if !self.waiting_on_him() {
            let her = self.brings(boss, VELVETMAW, tune.waiter_hp_mult, true);
            self.table().into_iter().for_each(|t| (t.waiter, t.turns) = (her, 0));
        }
        let guests = if let [alone] = able { vec![*alone; tune.lone_dishes] } else { able.to_vec() };
        let mut laid = Vec::new();
        for whose in guests {
            let what = self.tempts(whose);
            if let Some(body) = self.brings(boss, what, 1.0, false) {
                laid.push(Dish { body, whose, what });
            }
        }
        let bodies = laid.iter().map(|d| d.body).collect();
        if let Some(t) = self.table() {
            (t.laid, t.taken, t.refused) = (laid, 0, 0);
        }
        bodies
    }

    /// As good as it looks.
    pub(super) fn takes_a_dish(&mut self, hero: usize, body: usize) -> Vec<ResolvedEffect> {
        let Some(t) = self.table() else { return Vec::new() };
        let Some(at) = t.laid.iter().position(|d| d.body == body) else { return Vec::new() };
        let what = t.laid.remove(at).what;
        t.taken += 1;
        self.on_the_bill(hero);
        self.hungrier();
        let mut effects = vec![self.trial_effect(hero, trials::TOOK_STATUS)];
        match what {
            ROAST => {
                let whole = self.fighters[hero].max_hp;
                effects.extend(self.apply_heal(hero, whole));
            }
            GOBLET => {
                let f = &mut self.fighters[hero];
                (f.gauge, f.adrenaline) = (1.0, f.adrenaline_max);
            }
            _ => self.table().into_iter().for_each(|t| t.sweet.extend([hero])),
        }
        effects.extend(self.fall(body));
        effects
    }

    pub(super) fn sends_it_back(&mut self, hero: usize) -> Vec<ResolvedEffect> {
        let Some(t) = self.table() else { return Vec::new() };
        let Some(at) = t.laid.iter().position(|d| d.whose == hero) else { return Vec::new() };
        let body = t.laid.remove(at).body;
        t.refused += 1;
        t.declined.insert(hero);
        let mut effects = vec![self.trial_effect(hero, trials::REFUSED_STATUS)];
        effects.extend(self.fall(body));
        effects
    }

    /// Nobody is left to take it or to send it back.
    pub(super) fn clears_away(&mut self) {
        let able = self.able();
        let Some(t) = self.table() else { return };
        let (stay, gone): (Vec<Dish>, Vec<Dish>) = std::mem::take(&mut t.laid).into_iter().partition(|d| able.contains(&d.whose));
        t.laid = stay;
        gone.into_iter().for_each(|d| drop(self.fall(d.body)));
    }

    /// What nobody touched he has himself, and takes it badly.
    pub(super) fn left_to_go_cold(&mut self, share: f64) -> Vec<ResolvedEffect> {
        let Some(t) = self.table() else { return Vec::new() };
        let cold = std::mem::take(&mut t.laid);
        let mut effects = Vec::new();
        for d in cold {
            self.hungrier();
            effects.extend(self.trial_hit(d.whose, share));
        }
        effects
    }

    /// Something was on the table to the end.
    pub(super) fn snubbed(&self) -> bool {
        self.laid().is_some_and(|t| !t.laid.is_empty())
    }

    /// For a blow at him from somebody who has had the sweet.
    pub(super) fn sweetness(&self) -> f64 {
        let Some(t) = self.trial.as_ref() else { return 1.0 };
        let has = self.active_actor.is_some_and(|a| t.stages.table.sweet.contains(&a));
        if has { t.stages.tune.sweet_mult } else { 1.0 }
    }

    pub(super) fn sweetness_goes(&mut self, hero: usize, kind: Kind) {
        if kind == Kind::Blow {
            self.table().into_iter().for_each(|t| t.sweet.retain(|h| *h != hero));
        }
    }

    /// While she is on her feet, on turns of his own that open no move.
    pub(super) fn is_waited_on(&mut self, boss: usize, events: &mut Vec<Event>) {
        let Some(t) = self.trial.as_ref().filter(|t| t.boss == boss && t.open.is_none()) else { return };
        let every = t.stages.tune.serves_every_turns;
        if !self.waiting_on_him() {
            return;
        }
        let Some(t) = self.table() else { return };
        t.turns += 1;
        if t.turns < every {
            return;
        }
        t.turns = 0;
        self.hungrier();
        let served = vec![self.trial_effect(boss, trials::SERVED_STATUS)];
        events.push(Event::Resolved(self.trial_words(boss, None, served)));
    }

    /// She goes when he does.
    pub(super) fn the_table_is_cleared(&mut self) -> Vec<ResolvedEffect> {
        let Some(t) = self.table() else { return Vec::new() };
        let mut all: Vec<usize> = std::mem::take(&mut t.laid).into_iter().map(|d| d.body).collect();
        all.extend(t.waiter.take());
        self.bodies_fall(&all)
    }

    /// Never the same twice running.
    fn another_gesture(&mut self, was: Option<Kind>) -> Option<Kind> {
        let from: Vec<Kind> = [Kind::Blow, Kind::Guard, Kind::Neither].into_iter().filter(|k| Some(*k) != was).collect();
        from.get((self.next_rand_unit() * from.len() as f64) as usize).copied()
    }

    /// How long it all takes.
    pub(super) fn takes_the_lead(&mut self, able: usize) -> u64 {
        let Some(tune) = self.trial.as_ref().map(|t| t.stages.tune.clone()) else { return 0 };
        let long = tune.lead_first_ticks as f64 * if able == 1 { tune.lone_lead_mult } else { 1.0 };
        let shows = self.another_gesture(None);
        let now = self.tick_count;
        if let Some(t) = self.table() {
            t.lead = Lead { shows, from: now, at: now + tune.lead_raise_ticks, ends: now + tune.lead_raise_ticks + long as u64, long, ..Lead::default() };
        }
        (tune.lead_raise_ticks + long as u64) * u64::from(tune.lead_beats) + 1
    }

    /// What a hero did while he was doing something himself.
    pub(super) fn does_as_he_does(&mut self, hero: usize, kind: Kind) -> Vec<ResolvedEffect> {
        let now = self.tick_count;
        let Some(tune) = self.trial.as_ref().map(|t| t.stages.tune.clone()) else { return Vec::new() };
        let Some(t) = self.table().filter(|t| now >= t.lead.at && now < t.lead.ends) else { return Vec::new() };
        t.lead.heard = true;
        if t.lead.shows != Some(kind) {
            return Vec::new();
        }
        t.lead.copied += 1;
        self.on_the_bill(hero);
        self.hungrier();
        let others: Vec<usize> = self.able().into_iter().filter(|h| *h != hero).collect();
        let friend = self.one_of(&others).unwrap_or(hero);
        let mut effects = vec![self.trial_effect(hero, trials::COPIED_STATUS)];
        effects.extend(self.trial_hit(friend, tune.copied_hit));
        effects
    }

    pub(super) fn the_lead_moves_on(&mut self) {
        let now = self.tick_count;
        let Some(tune) = self.opened().filter(|o| o.row.watch == Watch::Mimic).and(self.trial.as_ref()).map(|t| t.stages.tune.clone()) else { return };
        let Some(was) = self.table().filter(|t| now >= t.lead.ends && t.lead.beat < tune.lead_beats).map(|t| t.lead.shows) else { return };
        let next = self.another_gesture(was);
        let mut idle = false;
        if let Some(t) = self.table() {
            let l = &mut t.lead;
            idle = !l.heard;
            l.ignored += u32::from(idle);
            l.beat += 1;
            l.long *= tune.lead_quicker;
            (l.shows, l.heard) = (next.filter(|_| l.beat < tune.lead_beats), false);
            (l.from, l.at) = (now, now + tune.lead_raise_ticks);
            l.ends = l.at + l.long as u64;
        }
        if idle {
            self.hungrier();
        }
    }

    /// What he is doing, and whether it counts yet.
    pub(super) fn he_shows(&self) -> Option<(&'static str, bool)> {
        self.opened().filter(|o| o.row.watch == Watch::Mimic)?;
        let l = &self.laid()?.lead;
        let what = match l.shows? {
            Kind::Blow => trials::KNIFE,
            Kind::Guard => trials::PLATE,
            Kind::Neither => trials::CUP,
        };
        Some((what, self.tick_count >= l.at))
    }

    /// Everybody once, and then again whoever has had more. How long it takes him, and who is first.
    pub(super) fn reads_it_out(&mut self, able: &[usize]) -> (Option<usize>, u64) {
        let Some(tune) = self.trial.as_ref().map(|t| t.stages.tune.clone()) else { return (None, 0) };
        let Some(t) = self.table() else { return (None, 0) };
        let again = std::mem::replace(&mut t.settled, true);
        // Or a party that hits him hard enough never to be asked would owe nothing.
        let sat_down = |h: &&usize| again || !t.declined.contains(h) && t.bill.get(h).is_none_or(|n| *n == 0);
        let pays: Vec<usize> = able.iter().filter(sat_down).copied().collect();
        pays.into_iter().for_each(|h| self.on_the_bill(h));
        let bill = self.laid().map(|t| t.bill.clone()).unwrap_or_default();
        let mut owed = Vec::new();
        for lap in 1..=tune.bill_most {
            let due: Vec<usize> = able.iter().copied().filter(|h| bill.get(h).is_some_and(|n| *n >= lap)).collect();
            owed.extend(self.shuffled(&due));
        }
        let (now, first, n) = (self.tick_count, owed.first().copied(), owed.len());
        let wait = if first.is_some() { tune.bill_first_ticks } else { NOTHING_OWED_TICKS };
        if let Some(t) = self.table() {
            (t.owed, t.of, t.struck, t.met, t.from, t.at) = (owed, n, 0, 0, now, now + wait);
        }
        (first, wait + tune.bill_gap_ticks * n as u64 + 1)
    }

    /// One line of it after another.
    pub(super) fn the_bill_is_read(&mut self, events: &mut Vec<Event>) {
        let now = self.tick_count;
        if self.ended || self.opened().is_none_or(|o| o.row.watch != Watch::Bill) {
            return;
        }
        let Some((boss, tune)) = self.trial.as_ref().map(|t| (t.boss, t.stages.tune.clone())) else { return };
        let Some(hero) = self.laid().and_then(|t| t.owed.first().copied()) else { return };
        let gone = !self.can_answer(hero);
        if !gone && self.laid().is_none_or(|t| now < t.at) {
            return;
        }
        let guards = self.trial.as_ref().is_some_and(|t| t.stance.contains(&hero));
        let Some(t) = self.table() else { return };
        t.owed.remove(0);
        if let Some(n) = t.bill.get_mut(&hero) {
            *n = n.saturating_sub(1);
        }
        t.struck += usize::from(!gone && !guards);
        t.met += usize::from(!gone && guards);
        if !gone {
            (t.from, t.at) = (now, now + tune.bill_gap_ticks);
        }
        let next = t.owed.first().copied();
        if let Some(o) = self.trial.as_mut().and_then(|t| t.open.as_mut()) {
            o.mark = next;
        }
        if gone {
            return;
        }
        let hit = self.trial_hit(hero, if guards { tune.bill_hit_guarded } else { tune.bill_hit });
        events.push(Event::Resolved(self.trial_words(boss, None, hit)));
        self.check_terminal(events);
    }

    /// Whether a move of his is over, and how it went.
    pub(super) fn he_has_finished(&self, o: &Open) -> Option<bool> {
        let t = self.laid()?;
        let beats = self.trial.as_ref()?.stages.tune.lead_beats;
        match o.row.watch {
            Watch::Dishes => t.laid.is_empty().then_some(t.taken == 0 && t.refused > 0),
            Watch::Mimic => (t.lead.beat >= beats).then_some(t.lead.copied + t.lead.ignored == 0),
            Watch::Bill => (t.owed.is_empty() && self.tick_count >= t.at.min(o.began_at + NOTHING_OWED_TICKS)).then_some(t.struck == 0 && (t.met > 0 || t.of == 0)),
            _ => None,
        }
    }

    /// Everybody who was asked is past answering.
    pub(super) fn nobody_was_asked(&self, o: &Open) -> bool {
        o.row.watch == Watch::Dishes && self.laid().is_some_and(|t| t.laid.is_empty() && t.taken + t.refused == 0)
    }

    /// The share of a move of his still to come.
    pub(super) fn left_of_it(&self, o: &Open) -> Option<f64> {
        let t = self.laid()?;
        let beats = self.trial.as_ref()?.stages.tune.lead_beats;
        Some(match o.row.watch {
            Watch::Dishes => t.laid.len() as f64 / o.bodies.len().max(1) as f64,
            Watch::Mimic => f64::from(beats.saturating_sub(t.lead.beat)) / f64::from(beats.max(1)),
            Watch::Bill => t.owed.len() as f64 / t.of.max(1) as f64,
            _ => return None,
        })
    }

    pub(super) fn his_clock(&self, o: &Open) -> Option<(u64, u64)> {
        let t = self.laid()?;
        match o.row.watch {
            Watch::Mimic if self.tick_count < t.lead.at => Some((t.lead.from, t.lead.at)),
            Watch::Mimic => Some((t.lead.at, t.lead.ends)),
            Watch::Bill => Some((t.from, t.at)),
            _ => None,
        }
    }

    pub(super) fn table_worn(&self) -> Vec<(usize, String)> {
        let Some(t) = self.laid() else { return Vec::new() };
        let mut out = Vec::new();
        for (hero, n) in t.bill.iter().filter(|(_, n)| **n > 0) {
            out.push((*hero, format!("{}{n}", trials::BILL_TOKEN)));
        }
        out.extend(t.sweet.iter().map(|h| (*h, trials::SWEET_TOKEN.to_string())));
        for d in &t.laid {
            if !out.iter().any(|(h, s)| *h == d.whose && s == trials::SERVED_TOKEN) {
                out.push((d.whose, trials::SERVED_TOKEN.to_string()));
            }
            out.push((d.body, format!("{}{}", trials::FOR_TOKEN, self.fighters[d.whose].combatant_id)));
        }
        out
    }
}
