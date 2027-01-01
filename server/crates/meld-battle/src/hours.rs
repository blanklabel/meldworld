//! Ometus (DG-223, docs/proposals/boss-stages.md): the others' shades, blows struck a while ago, what he
//! does back, and the once he has not fallen. Nothing here runs for any other boss.

use meld_proto::enums::CombatantKind;
use meld_proto::trials::{self, Built, Trial, Watch};

use super::trial::{Kind, Open};
use crate::{Battle, EffectKind, Event, ResolvedEffect};

#[derive(Default)]
pub(super) struct Hours {
    /// The moves of the others' that have beaten the party.
    shades: Vec<Watch>,
    /// Blows he has swung already, the next to land first.
    swung: Vec<Hour>,
    /// What was done while the hours were lit, and has yet to be done back.
    round: Vec<(usize, Kind)>,
    lit_until: u64,
    of: usize,
    struck: usize,
    met: usize,
    from: u64,
    at: u64,
    /// His health as the stage he gets up from began.
    stood: i32,
}

#[derive(Clone, Copy)]
struct Hour {
    hero: usize,
    from: u64,
    at: u64,
}

impl Battle {
    fn keeps_time(&self) -> bool {
        self.builds() == Some(Built::Past)
    }

    fn hours(&self) -> Option<&Hours> {
        self.trial.as_ref().filter(|_| self.keeps_time()).map(|t| &t.stages.hours)
    }

    fn hours_mut(&mut self) -> Option<&mut Hours> {
        let his = self.keeps_time();
        self.trial.as_mut().filter(|_| his).map(|t| &mut t.stages.hours)
    }

    pub(super) fn shades(&self) -> &[Watch] {
        self.hours().map_or(&[], |h| &h.shades)
    }

    /// One that is solved leaves for good, and one that is not stays by him.
    pub(super) fn a_shade_stays(&mut self, row: &Trial, answered: bool) {
        if trials::shade_of(row.watch).is_none() {
            return;
        }
        let Some(h) = self.hours_mut() else { return };
        h.shades.retain(|w| *w != row.watch);
        h.shades.extend((!answered).then_some(row.watch));
    }

    /// Every hero's in turn, and then again. How long it is until the last of them.
    pub(super) fn struck_a_while_ago(&mut self, able: &[usize]) -> u64 {
        let Some(tune) = self.trial.as_ref().map(|t| t.stages.tune.clone()) else { return 0 };
        let laps = if able.len() == 1 { tune.lone_hours } else { tune.hours_each };
        let lap = (tune.hours_gap_ticks * able.len() as u64).max(tune.hours_lap_ticks);
        let now = self.tick_count;
        let order = self.shuffled(able);
        let mut swung = Vec::new();
        for n in 0..laps as u64 {
            for (k, hero) in order.iter().enumerate() {
                let at = now + tune.hours_first_ticks + lap * n + tune.hours_gap_ticks * k as u64;
                swung.push(Hour { hero: *hero, from: if n == 0 { now } else { at - lap }, at });
            }
        }
        let last = swung.last().map_or(now, |h| h.at);
        if let Some(h) = self.hours_mut() {
            (h.of, h.struck, h.met, h.swung) = (swung.len(), 0, 0, swung);
        }
        self.show_again();
        last - now + 1
    }

    /// The next one for a hero: from when, and until when.
    pub(super) fn hour_over(&self, hero: usize) -> Option<(u64, u64)> {
        self.opened().filter(|o| o.row.watch == Watch::Overdue)?;
        self.hours()?.swung.iter().find(|h| h.hero == hero).map(|h| (h.from, h.at))
    }

    /// A guard meets one, and is spent on it.
    pub(super) fn the_hours_run_out(&mut self, events: &mut Vec<Event>) {
        if self.ended || self.opened().is_none_or(|o| o.row.watch != Watch::Overdue) {
            return;
        }
        let now = self.tick_count;
        let able = self.able();
        let Some((boss, tune)) = self.trial.as_ref().map(|t| (t.boss, t.stages.tune.clone())) else { return };
        let Some(h) = self.hours_mut() else { return };
        h.swung.retain(|s| able.contains(&s.hero));
        let due: Vec<usize> = h.swung.iter().filter(|s| s.at <= now).map(|s| s.hero).collect();
        h.swung.retain(|s| s.at > now);
        for hero in due {
            let guards = self.trial.as_mut().is_some_and(|t| t.stance.remove(&hero));
            if let Some(h) = self.hours_mut() {
                h.met += usize::from(guards);
                h.struck += usize::from(!guards);
            }
            let hit = self.trial_hit(hero, if guards { tune.hour_hit_guarded } else { tune.hour_hit });
            let f = &mut self.fighters[hero];
            (f.defending, f.braced) = (false, false);
            events.push(Event::Resolved(self.trial_words(boss, None, hit)));
            self.check_terminal(events);
        }
        self.show_again();
    }

    /// How long they stay lit.
    pub(super) fn the_hours_light(&mut self, able: usize) -> u64 {
        let Some(tune) = self.trial.as_ref().map(|t| t.stages.tune.clone()) else { return 0 };
        let lit = if able == 1 { tune.lone_lit_ticks } else { tune.lit_ticks };
        let now = self.tick_count;
        if let Some(h) = self.hours_mut() {
            (h.round, h.of, h.struck, h.met) = (Vec::new(), 0, 0, 0);
            (h.lit_until, h.from, h.at) = (now + lit, now, now + lit);
        }
        lit + 1
    }

    pub(super) fn hours_are_lit(&self) -> bool {
        self.opened().is_some_and(|o| o.row.watch == Watch::Replays) && self.hours().is_some_and(|h| self.tick_count < h.lit_until)
    }

    pub(super) fn he_sees_it(&mut self, hero: usize, kind: Kind) {
        if !self.hours_are_lit() {
            return;
        }
        let most = self.trial.as_ref().map_or(0, |t| t.stages.tune.round_most);
        if let Some(h) = self.hours_mut().filter(|h| h.round.len() < most) {
            h.round.push((hero, kind));
        }
    }

    /// The same again, in the same order: a blow at whoever struck one, and care for himself.
    pub(super) fn it_comes_round(&mut self, events: &mut Vec<Event>) {
        if self.ended || self.hours_are_lit() || self.opened().is_none_or(|o| o.row.watch != Watch::Replays) {
            return;
        }
        let now = self.tick_count;
        let Some((boss, tune)) = self.trial.as_ref().map(|t| (t.boss, t.stages.tune.clone())) else { return };
        let Some(h) = self.hours_mut() else { return };
        if h.of == 0 && h.at == h.lit_until && !h.round.is_empty() {
            h.of = h.round.len();
            (h.from, h.at) = (now, now + tune.round_rest_ticks);
            let (first, over) = (h.next_struck(), h.at + tune.round_gap_ticks * h.of as u64 + 1);
            if let Some(o) = self.trial.as_mut().and_then(|t| t.open.as_mut()) {
                (o.mark, o.ends_at) = (first, over);
            }
            return;
        }
        let Some((hero, kind)) = h.round.first().copied().filter(|_| now >= h.at) else { return };
        h.round.remove(0);
        (h.from, h.at) = (now, now + tune.round_gap_ticks);
        let next = h.next_struck();
        if let Some(o) = self.trial.as_mut().and_then(|t| t.open.as_mut()) {
            o.mark = next;
        }
        let effects = match kind {
            Kind::Blow if self.can_answer(hero) => {
                let guards = self.trial.as_ref().is_some_and(|t| t.stance.contains(&hero));
                if let Some(h) = self.hours_mut() {
                    h.met += usize::from(guards);
                    h.struck += usize::from(!guards);
                }
                self.trial_hit(hero, if guards { tune.round_hit_guarded } else { tune.round_hit })
            }
            Kind::Neither => {
                let raw = self.scaled_to(boss, tune.round_mend);
                let raw = self.trial_tires(boss, raw);
                self.apply_heal(boss, raw)
            }
            _ => return,
        };
        events.push(Event::Resolved(self.trial_words(boss, None, effects)));
        self.check_terminal(events);
    }

    /// Whether either of them is over, and how it went.
    pub(super) fn time_is_up(&self, o: &Open) -> Option<bool> {
        let h = self.hours()?;
        let well = h.struck == 0 && h.met > 0;
        match o.row.watch {
            Watch::Overdue => h.swung.is_empty().then_some(well),
            Watch::Replays => (!self.hours_are_lit() && h.round.is_empty()).then_some(well),
            _ => None,
        }
    }

    pub(super) fn hours_left(&self, o: &Open) -> Option<f64> {
        let h = self.hours()?;
        match o.row.watch {
            Watch::Overdue => Some(h.swung.len() as f64 / h.of.max(1) as f64),
            Watch::Replays if h.of > 0 => Some(h.round.len() as f64 / h.of as f64),
            _ => None,
        }
    }

    pub(super) fn round_clock(&self) -> Option<(u64, u64)> {
        self.hours().map(|h| (h.from, h.at))
    }

    /// How many blows each hero has coming back to them.
    pub(super) fn hours_worn(&self) -> Vec<(usize, String)> {
        let Some(h) = self.hours().filter(|_| self.opened().is_some_and(|o| o.row.watch == Watch::Replays)) else { return Vec::new() };
        let owed = |i: usize| h.round.iter().filter(|(who, k)| *who == i && *k == Kind::Blow).count();
        let heroes = (0..self.fighters.len()).filter(|i| self.fighters[*i].kind == CombatantKind::Player);
        heroes.map(|i| (i, owed(i))).filter(|(_, n)| *n > 0).map(|(i, n)| (i, format!("{}{n}", trials::OWES_TOKEN))).collect()
    }

    /// He remembers where he stood as the last stage but one began, and is there again when it ends.
    pub(super) fn has_not_fallen(&mut self, boss: usize, next_is_last: bool) -> Vec<ResolvedEffect> {
        let hp = self.fighters[boss].hp;
        let Some(h) = self.hours_mut() else { return Vec::new() };
        if !next_is_last {
            h.stood = hp;
            return Vec::new();
        }
        let back = (h.stood - hp).max(0);
        let f = &mut self.fighters[boss];
        f.hp += back;
        vec![
            ResolvedEffect { kind: EffectKind::Heal, amount: Some(back), status: None, ..self.trial_effect(boss, "") },
            self.trial_effect(boss, trials::NOT_FALLEN_STATUS),
        ]
    }
}

#[cfg(test)]
impl Hours {
    pub(super) fn stood(&self) -> i32 {
        self.stood
    }
}

impl Hours {
    fn next_struck(&self) -> Option<usize> {
        self.round.iter().find(|(_, k)| *k == Kind::Blow).map(|(h, _)| *h)
    }
}
