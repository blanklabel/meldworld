//! What answers a wind-up (DG-123): a guard, enough blows, a crit, or being left alone.

use meld_proto::bosses::fights_as_he_always_did;
use super::*;
use meld_proto::abilities::{Grows, Tell, Told};

/// A telegraphed ability in the air.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Windup {
    pub(super) ability: usize,
    pub(super) began_at: u64,
    pub(super) lands_at: u64,
    /// Who a single-target one is going to hit, chosen as it starts so it can be braced for.
    pub(super) aim: Option<usize>,
    /// `None` when nothing a hero does in time answers it.
    pub(super) tell: Option<Tell>,
    pub(super) plates: u8,
    pub(super) broken: u8,
    pub(super) burst: bool,
    /// A boss's: answering it weakens it and it still lands.
    pub(super) boss: bool,
    /// An eye on a boss that a crit has shut.
    pub(super) met: bool,
    /// It ends in another of itself and not in a blow ([`crate::multiply`]).
    pub(super) grows: Option<Grows>,
}

impl Windup {
    pub(super) fn new(ability: usize, began_at: u64, lands_at: u64, aim: Option<usize>, tell: Option<Tell>) -> Self {
        Windup { ability, began_at, lands_at, aim, tell, plates: 0, broken: 0, burst: false, boss: false, met: false, grows: None }
    }

    pub(super) fn growing(by: Grows, began_at: u64, lands_at: u64) -> Self {
        Windup { grows: Some(by), ..Self::new(0, began_at, lands_at, None, None) }
    }

    /// The Signalman's: whoever is lit guards.
    pub(super) fn lamp(began_at: u64, lands_at: u64, aim: usize) -> Self {
        Self::new(0, began_at, lands_at, Some(aim), Some(Tell::Jaws))
    }

    pub(super) fn told(&self) -> Option<Told> {
        self.tell.map(|tell| Told { tell, left: self.plates - self.broken, of: self.plates })
    }

    pub(super) fn broken_pct(&self) -> u32 {
        u32::from(self.broken) * 100 / u32::from(self.plates.max(1))
    }
}

impl Battle {
    /// What a wind-up says answers it. An ordinary creature's next one after a stopped one
    /// cannot be stopped, so that one asks for a guard, if it hurts anybody.
    fn asks_for(&self, i: usize, idx: usize) -> Option<Tell> {
        let f = &self.fighters[i];
        let a = &f.abilities[idx];
        if fights_as_he_always_did(&f.boss_kind) {
            return (a.aims_at_one() || a.reaches_the_whole_party()).then_some(Tell::Jaws);
        }
        let tell = a.tell?;
        if f.boss_kind.is_empty() && f.gauge_guard_turns > 0 && tell != Tell::Swell {
            return (a.aims_at_one() || a.reaches_the_whole_party()).then_some(Tell::Jaws);
        }
        Some(tell)
    }

    /// Whether an open trial asks the opposite of what this wind-up would.
    pub(super) fn trial_bars(&self, i: usize, idx: usize) -> bool {
        let tell = self.fighters[i].abilities[idx].tell;
        self.open_trial().zip(tell).is_some_and(|(t, tell)| t.watch.bars(tell))
    }

    pub(super) fn start_wind_up(&mut self, i: usize, idx: usize) {
        let tell = self.asks_for(i, idx);
        let a = &self.fighters[i].abilities[idx];
        let (shout, single) = (a.telegraph_ticks.max(0) as u64, a.aims_at_one() && tell != Some(Tell::Swell));
        let ordinary = self.fighters[i].boss_kind.is_empty();
        let aim = if single { self.pick_weakest_hostile(i) } else { None };
        let aim = if ordinary && tell == Some(Tell::Jaws) { aim.map(|t| self.one_who_can_guard(i, t)) } else { aim };
        let ticks = match (tell, aim) {
            (Some(Tell::Plates), _) => self.windups.plates_ticks,
            (Some(Tell::Eye), _) => self.windups.eye_ticks,
            (Some(Tell::Swell), _) => self.windups.swell_ticks,
            (Some(Tell::Jaws), Some(t)) if ordinary => {
                (self.ticks_to_turn(t) + self.windups.jaws_notice_ticks).min(self.windups.jaws_ticks_max)
            }
            _ => 0,
        };
        let now = self.tick_count;
        let mut w = Windup::new(idx, now, now + ticks.max(shout).max(self.windup_ticks_min), aim, tell);
        w.boss = !ordinary;
        if tell == Some(Tell::Plates) {
            let more = self.fighters[i].level.max(1) / self.windups.plates_every_levels.max(1);
            let grown = (i32::from(self.windups.plates) + more).min(self.windups.plates_most.into()) as u8;
            w.plates = if w.boss { self.windups.boss_plates } else { grown };
        }
        self.fighters[i].channel = Some(w);
        *self.fighters[i].wound_up.entry(idx).or_default() += 1;
    }

    /// `t`, or whoever acts soonest if `t`'s turn is too far off to guard in.
    fn one_who_can_guard(&self, i: usize, t: usize) -> usize {
        let in_time = self.windups.jaws_ticks_max.saturating_sub(self.windups.jaws_notice_ticks);
        if self.ticks_to_turn(t) <= in_time {
            return t;
        }
        let able = (0..self.fighters.len())
            .filter(|&k| self.hostile_to(i, k) && self.there_at(k, self.tick_count) && self.fighters[k].fade.is_none());
        able.min_by_key(|&k| self.ticks_to_turn(k)).unwrap_or(t)
    }

    pub(super) fn ticks_to_turn(&self, i: usize) -> u64 {
        match 1.0 - self.fighters[i].gauge {
            short if short <= 0.0 => 0,
            short => self.charge_ticks(i, short),
        }
    }

    pub(super) fn guarded(&self, i: usize) -> bool {
        self.fighters[i].defending || self.fighters[i].braced || self.covered_by_the_chain(i)
    }

    /// What the eye adds to the chance of a crit on `i`: more the nearer it is to striking.
    pub(super) fn eye_opens(&self, i: usize) -> f64 {
        let Some(w) = self.fighters[i].channel.filter(|w| w.tell == Some(Tell::Eye) && !w.met) else {
            return 0.0;
        };
        let whole = w.lands_at.saturating_sub(w.began_at).max(1) as f64;
        let gone = (self.tick_count.saturating_sub(w.began_at) as f64 / whole).min(1.0);
        self.windups.eye_crit_first + (self.windups.eye_crit_last - self.windups.eye_crit_first) * gone
    }

    /// A standing plate takes a blow whole and breaks, and stops the rest of that blow too. What
    /// burns or bleeds it is already behind them.
    pub(super) fn plate_takes(&mut self, t: usize) -> Option<Vec<ResolvedEffect>> {
        let by = self.active_actor.filter(|&by| by != t)?;
        if self.out_of_patience(by) {
            return None;
        }
        if self.warded.contains(&t) {
            return Some(Vec::new());
        }
        if self.fighters[t].barrier > 0 && !self.last_damage_type.is_some_and(meld_proto::abilities::goes_through_plates) {
            self.fighters[t].barrier -= 1;
            self.warded.push(t);
            return Some(vec![self.mark(t, BLOCKED)]);
        }
        let first = !self.plates_hit.contains(&t);
        // A boss's wind-up goes on with every plate gone, and then nothing is left to stop a blow.
        let w = self.fighters[t]
            .channel
            .as_mut()
            .filter(|w| w.tell == Some(Tell::Plates) && (!first || w.broken < w.plates))?;
        if first {
            w.broken = (w.broken + 1).min(w.plates);
            let stopped = w.broken == w.plates && !w.boss;
            self.plates_hit.push(t);
            if stopped {
                self.interrupt(t);
            }
        }
        Some(if first { vec![self.mark(t, BLOCKED)] } else { Vec::new() })
    }

    /// One blow by `by` on something winding up, however many times it landed.
    pub(super) fn strain(&mut self, by: usize, t: usize, crit: bool) {
        // What a held Focus goes on doing is not another blow.
        let held = self.fighters[by].focus_max > 0 && !self.aimed_at.contains(&self.fighters[t].combatant_id);
        let Some(w) = self.fighters[t].channel.as_mut() else { return };
        match w.tell {
            Some(Tell::Eye) if crit && w.boss => w.met = true,
            Some(Tell::Eye) if crit => {
                self.interrupt(t);
            }
            Some(Tell::Swell) if !held && !w.burst => {
                w.burst = true;
                w.aim = Some(by);
                w.lands_at = self.tick_count + self.windups.swell_bursts_ticks;
                let told = self.wind_up_of(t);
                self.pending_events.extend(told);
            }
            _ => {}
        }
    }

    pub(super) fn land_wind_up(&mut self, i: usize, w: Windup, events: &mut Vec<Event>) -> Resolution {
        if w.tell == Some(Tell::Swell) && !w.burst && !w.boss {
            let res = self.skipped_turn(i, INTERRUPTED_STATUS);
            self.fighters[i].staggered = true;
            return res;
        }
        self.landing = (!fights_as_he_always_did(&self.fighters[i].boss_kind)).then_some(w);
        self.landing_by = self.landing.map(|_| i);
        let mut res = self.resolve_ability(i, w.ability, w.aim, events);
        (self.landing, self.landing_by) = (None, None);
        if w.tell == Some(Tell::Jaws) && !w.boss && self.fighters[i].alive && self.met_only_guards(&res) {
            self.fighters[i].staggered = true;
            let open = self.mark(i, "staggered");
            res.effects.push(open);
        }
        res
    }

    fn met_only_guards(&self, res: &Resolution) -> bool {
        let mut struck = res.effects.iter().filter(|e| e.kind == EffectKind::Damage).peekable();
        struck.peek().is_some() && struck.all(|e| self.idx(&e.target_id).is_some_and(|t| self.guarded(t)))
    }

    /// The share of the blow landing on `t` that its answer left, which what rides on it takes too.
    pub(super) fn answered_share(&self, t: usize) -> f64 {
        let Some(w) = self.landing else { return 1.0 };
        let floor = if w.boss { self.windups.boss_answered } else { 0.0 };
        match w.tell {
            Some(Tell::Plates) => 1.0 - (1.0 - floor) * f64::from(w.broken) / f64::from(w.plates.max(1)),
            Some(Tell::Jaws) if self.guarded(t) => self.windups.jaws_guarded,
            Some(Tell::Eye) if w.met => floor,
            Some(Tell::Swell) if w.boss && !w.burst => floor,
            _ => 1.0,
        }
    }

    /// `raw` on `t`, as a wind-up lands it.
    pub(super) fn what_lands(&self, raw: i32, t: usize) -> i32 {
        let Some(w) = self.landing else { return raw };
        let hits = if w.boss { self.windups.boss_hits } else { self.windups.hits };
        (f64::from(raw) * hits * self.answered_share(t)).round() as i32
    }

    /// Whether a rider on a wind-up takes hold of `t`: the less of the blow lands, the less often.
    pub(super) fn takes_hold(&mut self, t: usize) -> bool {
        let share = self.answered_share(t);
        share >= 1.0 || self.next_rand_unit() < share
    }
}
