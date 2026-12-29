//! How a party did on a delve floor, and what that is worth (DG-137).

use super::*;
use meld_balance::FloorScore;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Tally {
    since: u64,
    dealt: i64,
    taken: i64,
    /// Packs, and a boss.
    beaten: u32,
    falls: u32,
    traps_sprung: u32,
    traps_disarmed: u32,
}

impl Tally {
    pub(super) fn new(now: u64) -> Self {
        Tally { since: now, ..Default::default() }
    }
}

/// What a floor held, and how much of its clock is left if it has one.
#[derive(Clone, Copy, Debug)]
pub(super) struct Par {
    pub(super) packs: usize,
    pub(super) clock_left: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Score {
    /// Of a hundred.
    pub(super) points: f64,
    /// What the time was worth, from -1 for far too long to 1 for next to none.
    pub(super) time: f64,
    pub(super) secs: f64,
}

/// `at` on the way from `worst` to `best`, 0 to 1.
fn between(worst: f64, best: f64, at: f64) -> f64 {
    ((at - worst) / (best - worst)).clamp(0.0, 1.0)
}

pub(super) fn score(t: Tally, now: u64, tick_ms: u64, par: Par, s: &FloorScore) -> Score {
    let secs = (now.saturating_sub(t.since) * tick_ms) as f64 / 1000.0;
    let packs = par.packs as f64;
    let played = if par.packs == 0 { 1.0 } else { between(0.0, s.played_whole * packs, f64::from(t.beaten)) };
    let trade = match t.dealt + t.taken {
        0 => 1.0,
        all => between(s.trade_worst, s.trade_best, t.dealt as f64 / all as f64),
    };
    let time = match par.clock_left {
        Some(left) => between(s.quick_clock[0], s.quick_clock[1], left) - between(s.slow_clock[0], s.slow_clock[1], left),
        None => {
            let each = secs / packs.max(1.0);
            between(s.quick_secs_per_pack[0], s.quick_secs_per_pack[1], each) - between(s.slow_secs_per_pack[0], s.slow_secs_per_pack[1], each)
        }
    };
    let falls = (s.fall_points - s.each_fall * f64::from(t.falls)).max(0.0);
    // Half to begin with, so a party with nobody to disarm one can still do well.
    let traps = s.trap_points / 2.0 + s.each_disarmed * f64::from(t.traps_disarmed) - s.each_sprung * f64::from(t.traps_sprung);
    // A floor run past is not a floor fought well, so the trade counts for as much as was played.
    let points = played * (s.played_points + s.trade_points * trade)
        + falls
        + traps.clamp(0.0, s.trap_points)
        + time * if time < 0.0 { s.slow_costs } else { s.quick_earns };
    Score { points: points.clamp(0.0, 100.0), time, secs }
}

impl Score {
    pub(super) fn grade(&self, s: &FloorScore) -> &'static str {
        ["S", "A", "B", "C"].into_iter().zip(s.grades).find(|(_, from)| self.points >= *from).map_or("D", |(g, _)| g)
    }

    /// Of what a floor pays.
    pub(super) fn pays(&self, s: &FloorScore) -> f64 {
        s.pays_least + (s.pays_most - s.pays_least) * self.points / 100.0
    }
}

impl WorldActor {
    pub(super) fn begin_floor(&mut self, pid: &str) {
        self.floor_tally.insert(pid.to_string(), Tally::new(self.tick_count));
    }

    fn tally(&mut self, pid: &str) -> Option<&mut Tally> {
        self.dungeon_of(pid)?;
        let now = self.tick_count;
        Some(self.floor_tally.entry(pid.to_string()).or_insert_with(|| Tally::new(now)))
    }

    pub(super) fn note_hurt(&mut self, pid: &str, hp: i64, falls: usize) {
        if let Some(t) = self.tally(pid) {
            t.taken += hp;
            t.falls += falls as u32;
        }
    }

    pub(super) fn note_beaten(&mut self, pid: &str, packs: usize) {
        if let Some(t) = self.tally(pid) {
            t.beaten += packs as u32;
        }
    }

    pub(super) fn note_trap(&mut self, pid: &str, disarmed: bool) {
        if let Some(t) = self.tally(pid) {
            *(if disarmed { &mut t.traps_disarmed } else { &mut t.traps_sprung }) += 1;
        }
    }

    /// `by` is nobody for a room that strikes.
    pub(super) fn note_blows(&mut self, battle_id: &str, by: Option<&str>, effects: &[meld_battle::ResolvedEffect]) {
        let Some(slot) = self.battle_by_id(battle_id).filter(|s| s.dungeon.is_some()) else { return };
        let of = |id: &str| slot.combatant_player.get(id).cloned();
        let by = by.and_then(of);
        let mut hurt: Vec<(String, i64, usize)> = Vec::new();
        let mut dealt = 0;
        for e in effects {
            let hp = i64::from(e.amount.unwrap_or(0).max(0));
            match (e.kind, of(&e.target_id)) {
                (EffectKind::Damage, Some(pid)) => hurt.push((pid, hp, 0)),
                (EffectKind::Ko, Some(pid)) => hurt.push((pid, 0, 1)),
                (EffectKind::Damage, None) => dealt += hp,
                _ => {}
            }
        }
        for (pid, hp, falls) in hurt {
            self.note_hurt(&pid, hp, falls);
        }
        if let Some(t) = by.and_then(|pid| self.tally(&pid)) {
            t.dealt += dealt;
        }
    }

    /// How `pid` did on `floor`, which they have just beaten. Counting starts again after it.
    pub(super) fn floor_sheet(&mut self, pid: &str, key: u64, floor: usize) -> (wr::FloorBeaten, f64) {
        let (now, tick_ms) = (self.tick_count, self.balance.battle.tick_ms.max(1));
        let t = self.tally(pid).copied().unwrap_or_else(|| Tally::new(now));
        let views = self.party_views(pid);
        let hp = self.hero_hp.get(pid).cloned().unwrap_or_default();
        let party_hp: i64 = views.iter().map(|v| i64::from(v.max_hp)).sum();
        let mut par = Par { packs: 0, clock_left: None };
        let mut number = 0;
        if let Some(d) = self.dungeons.get(&key) {
            let def = d.def();
            let last = def.last_level(floor);
            number = def.place_of(floor).0;
            let packs = def.placements.iter().filter(|p| def.last_level(p.floor) == last && d.is_present(&p.id));
            par.packs = packs.filter(|p| matches!(def.objects.get(&p.id), Some(ObjectKind::Spawn { .. } | ObjectKind::Boss { .. }))).count();
            par.clock_left = def.floor_goals(floor).time_limit.zip(d.clock_left(floor, now, tick_ms)).map(|(secs, left)| {
                let limit = (u64::from(secs) * 1000).div_ceil(tick_ms).max(1);
                (left as f64 / limit as f64).clamp(0.0, 1.0)
            });
        }
        let s = &self.balance.floor_score;
        let sc = score(t, now, tick_ms, par, s);
        let lowest = views.iter().zip(&hp).filter(|(_, h)| **h > 0).map(|(v, h)| f64::from(*h) / f64::from(v.max_hp.max(1)));
        let sheet = wr::FloorBeaten {
            floor: number as u32,
            grade: sc.grade(s).to_string(),
            points: sc.points.round() as i32,
            xp: 0,
            dealt: t.dealt,
            taken: t.taken,
            secs: sc.secs.round() as i64,
            packs: par.packs as u32,
            beaten: t.beaten.min(par.packs as u32),
            falls: t.falls,
            traps_sprung: t.traps_sprung,
            traps_disarmed: t.traps_disarmed,
            bounty: None,
            close: lowest.fold(1.0, f64::min) < s.close_hp,
            quick: sc.time >= 0.5,
            clean: t.falls == 0 && (t.taken as f64) < s.clean_hp * party_hp as f64,
        };
        let pays = sc.pays(s);
        self.floor_tally.remove(pid);
        (sheet, pays)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAR: Par = Par { packs: 10, clock_left: None };
    const GOOD: Tally = Tally { since: 0, dealt: 3000, taken: 400, beaten: 4, falls: 1, traps_sprung: 1, traps_disarmed: 1 };

    fn tune() -> FloorScore {
        meld_balance::Balance::load_default().unwrap().floor_score
    }

    fn after(secs: u64, t: Tally) -> Score {
        score(t, secs * 10, 100, PAR, &tune())
    }

    #[test]
    fn every_line_of_the_sheet_moves_the_score() {
        let base = after(400, GOOD).points;
        for (better, worse, what) in [
            (Tally { dealt: 4000, ..GOOD }, Tally { dealt: 2000, ..GOOD }, "damage dealt"),
            (Tally { taken: 300, ..GOOD }, Tally { taken: 900, ..GOOD }, "damage taken"),
            (Tally { beaten: 5, ..GOOD }, Tally { beaten: 3, ..GOOD }, "packs beaten"),
            (Tally { falls: 0, ..GOOD }, Tally { falls: 2, ..GOOD }, "falls"),
            (Tally { traps_sprung: 0, ..GOOD }, Tally { traps_sprung: 2, ..GOOD }, "traps set off"),
            (Tally { traps_disarmed: 2, ..GOOD }, Tally { traps_disarmed: 0, ..GOOD }, "traps disarmed"),
        ] {
            assert!(after(400, better).points > base && base > after(400, worse).points, "{what}");
        }
        assert_eq!(after(300, GOOD).points, base, "an ordinary time is neither here nor there");
        assert!(after(60, GOOD).points > base && base > after(1400, GOOD).points, "time");
    }

    #[test]
    fn running_past_a_floor_is_never_worth_more_than_playing_it() {
        let ran = after(1, Tally::default());
        for beaten in 3..=10 {
            let played = after(1000, Tally { beaten, falls: 1, ..GOOD });
            assert!(played.points > ran.points, "{beaten} of 10 beaten: {} to {}", played.points, ran.points);
        }
        assert!(ran.pays(&tune()) < 1.0, "it pays less than an ordinary floor did");
        let s = tune();
        assert!(s.quick_earns < s.played_points / 2.0);
    }

    #[test]
    fn a_floor_done_well_is_an_s_and_one_done_badly_a_d() {
        let s = tune();
        let clean = Tally { dealt: 9000, beaten: 9, ..Default::default() };
        assert_eq!(after(400, clean).grade(&s), "S", "at an ordinary pace, with nobody to disarm a trap");
        let best = after(1, Tally { traps_disarmed: 9, ..clean });
        let worst = after(90_000, Tally { taken: 9000, falls: 9, traps_sprung: 9, ..Default::default() });
        assert_eq!((best.points, worst.points, worst.grade(&s)), (100.0, 0.0, "D"));
        assert!((best.pays(&s) - s.pays_most).abs() < 1e-9 && (worst.pays(&s) - s.pays_least).abs() < 1e-9);
        assert!(s.pays_least > 0.0 && s.pays_least < 1.0 && s.pays_most > 1.0);
        assert!(s.grades.is_sorted_by(|a, b| a > b));
    }

    #[test]
    fn a_clock_is_the_time_a_floor_with_one_is_judged_by() {
        let at = |left| score(GOOD, 5, 100, Par { clock_left: Some(left), ..PAR }, &tune()).points;
        assert!(at(0.95) > at(0.5) && at(0.5) > at(0.0));
        assert_eq!(at(0.5), at(0.4));
    }
}
