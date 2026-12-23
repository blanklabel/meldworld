//! Boss trials (FS-4, docs/proposals/boss-trials.md). Nothing here runs, and no RNG is drawn,
//! unless [`Battle::arm_trial`] was called.

use super::*;
use meld_balance::BossTrials;
use meld_proto::trials::{self, Missed, Mode, Opens, Trial, Watch};

pub(super) struct TrialState {
    boss: usize,
    rows: Vec<&'static Trial>,
    tune: BossTrials,
    ticks_per_sec: u64,
    body: Option<Fighter>,
    summoned: usize,
    next_at: u64,
    /// Each is worth less than the last.
    heals: u32,
    /// Unanswered misses: each makes the next dearer.
    grudge: u32,
    /// Set while paying a miss, which is an exact share of a hero.
    paying: bool,
    last_mark: Option<usize>,
    /// A cracked `Timing` boss lies open until this tick.
    cracked_until: u64,
    open: Option<Open>,
    arrivals: Vec<WireCombatant>,
}

struct Open {
    row: &'static Trial,
    began_at: u64,
    ends_at: u64,
    /// Tick: blows before it fold a `Timing` boss tighter, blows after crack it.
    shows_at: u64,
    mark: Option<usize>,
    bodies: Vec<usize>,
    /// In HP, blows or guards.
    need: f64,
    done: f64,
    offences: HashMap<usize, u32>,
    last_knock: Option<(u64, Option<usize>)>,
}

pub(super) struct Order<'a> {
    pub action: BattleActionKind,
    pub skill: Option<&'a str>,
    pub item: Option<&'a str>,
    pub target: Option<&'a str>,
}

impl Order<'_> {
    /// A Psyker's hold and revoke use none.
    fn ability(&self, psyker: bool) -> Option<&str> {
        if self.action == BattleActionKind::Flee || (!psyker && self.action != BattleActionKind::Skill) {
            return None;
        }
        let key = self.skill?;
        if !psyker {
            return Some(key);
        }
        key.strip_prefix("cast:").or_else(|| key.strip_prefix("reinforce:"))
    }

    fn strikes(&self, psyker: bool, boss: &str) -> bool {
        use meld_proto::consumables::{consumable, ConsumableEffect};
        use meld_proto::skills::{target_of, Target};
        let at_boss = self.target.is_none_or(|t| t == boss);
        if let Some(key) = self.ability(psyker) {
            return match target_of(key) {
                Target::AllEnemies => true,
                Target::Enemy => at_boss,
                _ => false,
            };
        }
        match self.action {
            BattleActionKind::Attack => !psyker && at_boss,
            BattleActionKind::Item => self
                .item
                .and_then(consumable)
                .is_some_and(|c| c.effect == ConsumableEffect::ThrownAll),
            _ => false,
        }
    }
}

impl Open {
    fn offended(&self) -> u32 {
        self.offences.values().sum()
    }

    /// Extra blows for striking a `Timing` boss while shut.
    fn tighter(&self, tune: &BossTrials) -> f64 {
        if self.row.watch == Watch::Timing { f64::from(self.offended()) * tune.early_blow_asks } else { 0.0 }
    }
}

impl Battle {
    /// `body` is the `Body` summon template; without it such a trial never opens.
    pub fn arm_trial(&mut self, boss: &str, body: Option<Fighter>, balance: &Balance) {
        let Some(i) = self.idx(boss) else { return };
        let rows: Vec<_> = trials::trials_of(&self.fighters[i].boss_kind).collect();
        if rows.is_empty() {
            return;
        }
        let tune = balance.boss_trials.clone();
        self.trial = Some(Box::new(TrialState {
            boss: i,
            rows,
            next_at: tune.first_ticks,
            tune,
            ticks_per_sec: (1000 / balance.battle.tick_ms.max(1)).max(1),
            body,
            summoned: 0,
            heals: 0,
            grudge: 0,
            paying: false,
            last_mark: None,
            cracked_until: 0,
            open: None,
            arrivals: Vec::new(),
        }));
    }

    /// Drains arrivals for `battle.reinforcements`, with the calling boss.
    pub fn take_trial_arrivals(&mut self) -> Option<(Id, Vec<WireCombatant>)> {
        let t = self.trial.as_mut()?;
        if t.arrivals.is_empty() {
            return None;
        }
        let new = std::mem::take(&mut t.arrivals);
        Some((self.fighters[t.boss].combatant_id.clone(), new))
    }

    pub fn open_trial(&self) -> Option<&'static Trial> {
        self.opened().map(|o| o.row)
    }

    fn opened(&self) -> Option<&Open> {
        self.trial.as_ref()?.open.as_ref()
    }

    fn opened_by(&mut self, i: usize) -> Option<(&mut Open, &BossTrials)> {
        let t = self.trial.as_mut().filter(|t| t.boss == i)?;
        t.open.as_mut().map(|o| (o, &t.tune))
    }

    /// Gauge frozen: channelling, or cracked.
    pub(super) fn trial_channels(&self) -> Option<usize> {
        let t = self.trial.as_ref()?;
        let channels = t.open.as_ref().is_some_and(|o| o.row.mode == Mode::Channel);
        (channels || self.tick_count < t.cracked_until).then_some(t.boss)
    }

    /// Dread refuses attacks, so it cannot land while a trial asks for them.
    pub(super) fn trial_wants_strikes(&self) -> bool {
        self.opened().is_some_and(|o| o.row.watch.wants_strikes())
    }

    /// 1.0 in a fight without trials.
    pub(super) fn trial_damage_mult(&self, i: usize) -> f64 {
        let Some(t) = self.trial.as_ref().filter(|t| !t.paying) else { return 1.0 };
        let rage = 1.0 + t.tune.rage_growth * self.rage_steps() as f64;
        // The first miss only costs itself.
        let held = f64::from(t.grudge.saturating_sub(1));
        let open = t.open.as_ref();
        let mult = if i == t.boss {
            let cracked = |o: &Open| o.row.watch == Watch::Timing && self.tick_count >= o.shows_at;
            let shut = open.is_some_and(|o| o.row.shell && !cracked(o));
            let shell = if shut { t.tune.shell_damage_mult } else { 1.0 };
            shell * t.tune.grudge_hide.powf(held)
        } else if self.fighters[i].kind == CombatantKind::Player {
            1.0 + t.tune.grudge_wrath * held
        } else if open.is_some_and(|o| o.bodies.contains(&i)) && self.sweeping() {
            t.tune.body_splash_mult
        } else {
            1.0
        };
        mult * rage
    }

    fn sweeping(&self) -> bool {
        use meld_proto::skills::{target_of, Target};
        let key = self.active_skill.as_deref().map(|k| k.rsplit(':').next().unwrap_or(k));
        key.is_some_and(|k| target_of(k) == Target::AllEnemies)
    }

    /// Both sides hit harder per step, so two that out-heal each other still finish.
    fn rage_steps(&self) -> u64 {
        self.trial.as_ref().map_or(0, |t| {
            self.tick_count.saturating_sub(t.tune.rage_after_ticks) / t.tune.rage_step_ticks.max(1)
        })
    }

    /// `self_heal_fade` less for each heal the boss has had.
    pub(super) fn trial_tires(&mut self, i: usize, raw: i32) -> i32 {
        let Some(t) = self.trial.as_mut().filter(|t| t.boss == i) else { return raw };
        let left = t.tune.self_heal_fade.powi(t.heals as i32);
        t.heals += 1;
        (f64::from(raw) * left).round() as i32
    }

    pub(super) fn trial_note_hurt(&mut self, i: usize, hp_loss: i32) {
        if let Some((o, _)) = self.opened_by(i) {
            if o.row.watch == Watch::Damage {
                o.done += f64::from(hp_loss);
            }
        }
    }

    /// A knock takes nothing from a channelling boss, so it breaks the bar. Once per actor per tick:
    /// one turn of a Psyker's Foci can knock several times.
    pub(super) fn trial_note_knock(&mut self, i: usize) {
        let by = Some((self.tick_count, self.active_actor));
        if let Some((o, tune)) = self.opened_by(i) {
            if o.row.watch == Watch::Damage && o.last_knock != by {
                o.last_knock = by;
                o.done += o.need * tune.knock_break_share;
            }
        }
    }

    /// `order` is `None` for timeout, frenzy or confusion: neither answers nor offends.
    pub(super) fn trial_note_turn(&mut self, i: usize, order: Option<Order>, res: &Resolution) {
        let Some(t) = self.trial.as_ref() else { return };
        let boss = t.boss;
        if self.fighters[i].kind != CombatantKind::Player {
            return;
        }
        let boss_id = self.fighters[boss].combatant_id.clone();
        let psyker = self.fighters[i].focus_max > 0;
        let landed = res.effects.iter().any(|e| {
            e.kind == EffectKind::Damage && e.target_id == boss_id && e.status.as_deref() != Some("dodge")
        });
        let now = self.tick_count;
        let guards = order.as_ref().is_some_and(|o| o.action == BattleActionKind::Defend);
        let Some((o, _)) = self.opened_by(boss) else { return };
        let done = match o.row.watch {
            Watch::Blows => landed,
            Watch::Marked => guards && o.mark == Some(i),
            Watch::Guards => guards,
            Watch::Timing => landed && now >= o.shows_at,
            _ => false,
        };
        if done {
            o.done += 1.0;
        }
        let offends = order.is_some_and(|ord| match o.row.watch {
            Watch::RefrainStrikes => ord.strikes(psyker, &boss_id),
            Watch::RefrainSkills => ord.ability(psyker).is_some(),
            Watch::Timing => now < o.shows_at && ord.strikes(psyker, &boss_id),
            _ => false,
        });
        if offends {
            *o.offences.entry(i).or_default() += 1;
        }
    }

    fn can_answer(&self, i: usize) -> bool {
        let f = &self.fighters[i];
        f.kind == CombatantKind::Player
            && f.alive
            && f.fade.is_none()
            && !f.away
            && !["paralyzed", "frenzied", "confused"].iter().any(|s| self.has(i, s))
    }

    /// The last row the boss has reached.
    fn trial_due(&self, boss: usize) -> Option<&'static Trial> {
        let t = self.trial.as_ref().filter(|t| t.boss == boss)?;
        let condition = self.fighters[boss].condition();
        if t.open.is_some()
            || self.tick_count < t.next_at
            || self.tick_count >= t.tune.rage_after_ticks
            || condition == Some(Condition::Extremis)
        {
            return None;
        }
        t.rows
            .iter()
            .rfind(|r| r.opens == Opens::Every || condition >= Some(Condition::Injured))
            .copied()
    }

    /// Spends the boss's turn. `Err` when nothing opened.
    pub(super) fn begin_trial(
        &mut self,
        boss: usize,
        events: &mut Vec<Event>,
    ) -> Result<Option<Resolution>, ()> {
        let row = self.trial_due(boss).ok_or(())?;
        let able: Vec<usize> = (0..self.fighters.len()).filter(|i| self.can_answer(*i)).collect();
        if able.is_empty() {
            return Err(());
        }
        let t = self.trial.as_ref().ok_or(())?;
        let (tune, last_mark) = (t.tune.clone(), t.last_mark);
        let template = t.body.clone();
        if row.bodies.is_some() && template.is_none() {
            return Err(());
        }

        let mark = row.names_a_hero().then(|| {
            let fresh: Vec<usize> =
                able.iter().copied().filter(|i| Some(*i) != last_mark).collect();
            let from = if fresh.is_empty() { &able } else { &fresh };
            from[((self.next_rand_unit() * from.len() as f64) as usize).min(from.len() - 1)]
        });
        let bodies = match (row.bodies, template) {
            (Some(b), Some(f)) => self.summon(boss, b, &f),
            _ => Vec::new(),
        };
        let heroes = able.len() as f64;
        let need = match row.watch {
            Watch::Damage => (f64::from(self.fighters[boss].max_hp) * tune.break_hp_share).max(1.0),
            Watch::Blows => heroes * f64::from(tune.blows_per_hero),
            Watch::Guards => heroes,
            Watch::Timing => (heroes * tune.crack_blows_per_hero).ceil(),
            _ => 1.0,
        };
        let window = match row.watch {
            Watch::Marked => tune.marked_window_ticks,
            Watch::RefrainStrikes | Watch::RefrainSkills => tune.refrain_window_ticks,
            Watch::Timing => tune.fold_ticks + tune.crack_ticks,
            _ => tune.window_ticks,
        };
        let ends_at = self.tick_count + window;
        let shows_at = self.tick_count + tune.fold_ticks;

        let mut effects = Vec::new();
        if row.watch.wants_strikes() {
            for i in 0..self.fighters.len() {
                if self.fighters[i].kind == CombatantKind::Player {
                    effects.extend(self.shake_off(i, &["dread"]));
                }
            }
        }
        if let Some(t) = self.trial.as_mut() {
            t.last_mark = mark.or(last_mark);
            t.open = Some(Open {
                row,
                began_at: self.tick_count,
                ends_at,
                shows_at,
                mark,
                bodies,
                need,
                done: 0.0,
                offences: HashMap::new(),
                last_knock: None,
            });
        }
        self.reset_gauge(boss);
        self.show_trial();
        match self.trial_opening() {
            Some(Event::Resolved(mut res)) => {
                res.effects.extend(effects);
                Ok(Some(res))
            }
            said => {
                events.extend(said);
                Ok((!effects.is_empty()).then(|| self.trial_words(boss, None, effects)))
            }
        }
    }

    /// For late arrivals.
    pub fn trial_opening(&self) -> Option<Event> {
        let boss = self.trial.as_ref()?.boss;
        let o = self.opened()?;
        let tell = trials::fill(o.row.tell, &self.name_of(o.mark));
        Some(match o.row.mode {
            Mode::Acts => {
                let opened = vec![self.trial_effect(boss, "trial_opened")];
                Event::Resolved(self.trial_words(boss, Some(tell), opened))
            }
            Mode::Channel => Event::TelegraphStarted {
                combatant_id: self.fighters[boss].combatant_id.clone(),
                callout_text: tell,
                executes_at_tick: o.ends_at,
            },
        })
    }

    fn summon(&mut self, boss: usize, kind: trials::Bodies, template: &Fighter) -> Vec<usize> {
        let boss_id = self.fighters[boss].combatant_id.clone();
        let group = self.next_group_id();
        let first = self.fighters.len();
        let from = self.trial.as_ref().map_or(0, |t| t.summoned);
        let new = (from..from + kind.count)
            .map(|n| {
                let mut f = template.clone();
                f.combatant_id = format!("{boss_id}-body-{n}");
                f.group_id = Some(group);
                f.base_atk = f.atk;
                f
            })
            .collect();
        let views = self.join(new);
        if let Some(t) = self.trial.as_mut() {
            t.summoned += kind.count;
            t.arrivals.extend(views);
        }
        (first..self.fighters.len()).collect()
    }

    pub(super) fn trial_grip(&mut self, boss: usize, events: &mut Vec<Event>) {
        let held = self.opened_by(boss).and_then(|(o, tune)| {
            (o.row.missed == Missed::GripsTheMarked).then_some((o.mark?, tune.grip_bite))
        });
        if let Some((hero, share)) = held {
            let effects = self.trial_hit(hero, share);
            let res = self.trial_words(boss, None, effects);
            events.push(Event::Resolved(res));
        }
    }

    /// Called as each turn and tick ends.
    pub(super) fn settle_trial(&mut self, events: &mut Vec<Event>) {
        let Some(t) = self.trial.as_ref() else { return };
        let boss = t.boss;
        let Some(o) = t.open.as_ref() else { return };
        if self.ended {
            return;
        }
        let row = o.row;
        let over = self.tick_count >= o.ends_at;
        // A fading hero may never get another turn. With nobody else up, one of them must answer.
        let here = |f: &&Fighter| f.kind == CombatantKind::Player && f.alive && !f.away;
        let up = self.fighters.iter().filter(here).filter(|f| f.fade.is_none()).count();
        let standing = up.max(self.fighters.iter().filter(here).count().min(1)) as f64;
        let answered = match row.watch {
            Watch::Damage | Watch::Marked => o.done >= o.need,
            // Capped at what the standing heroes could give.
            Watch::Blows => o.done >= o.need.min(standing * f64::from(t.tune.blows_per_hero)),
            Watch::Guards => o.done >= o.need.min(standing),
            Watch::Body => o.bodies.iter().all(|b| {
                let f = &self.fighters[*b];
                !f.alive || f.fade.is_some()
            }),
            Watch::RefrainStrikes | Watch::RefrainSkills => over && o.offences.is_empty(),
            Watch::Timing => {
                let need = o.need.min((standing * t.tune.crack_blows_per_hero).ceil());
                o.done >= need + o.tighter(&t.tune)
            }
        };
        let void = !self.fighters[boss].alive
            || self.fighters[boss].condition() == Some(Condition::Extremis)
            || o.mark.is_some_and(|m| {
                let f = &self.fighters[m];
                !f.alive || f.away || (row.watch == Watch::Marked && !self.can_answer(m))
            });
        // A cast in the air lands first, or it would spend the opening an answer buys.
        let casting = self.fighters[boss].channel.is_some();
        if !void && (casting || !(answered || over)) {
            return;
        }
        let Some(t) = self.trial.as_mut() else { return };
        let Some(o) = t.open.take() else { return };
        t.next_at = self.tick_count + t.tune.every_ticks;
        let fallen = self.bodies_fall(&o.bodies);
        let res = if answered && self.fighters[boss].alive {
            self.reset_gauge(boss);
            self.fighters[boss].staggered = true;
            if let Some(t) = self.trial.as_mut() {
                t.grudge = t.grudge.saturating_sub(1);
                if row.watch == Watch::Timing {
                    t.cracked_until = o.ends_at;
                }
            }
            let mut effects = vec![self.trial_effect(boss, "trial_answered")];
            effects.extend(fallen);
            let line = trials::fill(row.answered_text, &self.name_of(o.mark));
            Some(self.trial_words(boss, Some(line), effects))
        } else if void {
            let mut effects = vec![self.trial_effect(boss, "trial_over")];
            effects.extend(fallen);
            Some(self.trial_words(boss, None, effects))
        } else {
            let mut effects = vec![self.trial_effect(boss, "trial_missed")];
            effects.extend(fallen);
            effects.extend(self.pay_for(boss, &o));
            if let Some(t) = self.trial.as_mut() {
                t.grudge = (t.grudge + 1).min(t.tune.grudge_max);
                t.next_at = self.tick_count + t.tune.again_ticks;
            }
            let line = trials::fill(row.missed_text, &self.name_of(o.mark));
            Some(self.trial_words(boss, Some(line), effects))
        };
        events.extend(res.map(Event::Resolved));
        self.check_terminal(events);
    }

    fn pay_for(&mut self, boss: usize, o: &Open) -> Vec<ResolvedEffect> {
        let Some((mut tune, grudge)) = self.trial.as_ref().map(|t| (t.tune.clone(), t.grudge)) else {
            return Vec::new();
        };
        let dearer = 1.0 + tune.miss_growth * f64::from(grudge);
        for cost in [
            &mut tune.marked_hit,
            &mut tune.marked_hit_guarded,
            &mut tune.wide_hit,
            &mut tune.offence_hit,
            &mut tune.offence_cap,
            &mut tune.missed_heal,
        ] {
            *cost = (*cost * dearer).min(tune.miss_max);
        }
        let heroes: Vec<usize> = (0..self.fighters.len())
            .filter(|i| self.fighters[*i].kind == CombatantKind::Player && self.fighters[*i].alive)
            .collect();
        let per_offence = |n: u32| (tune.offence_hit * f64::from(n)).min(tune.offence_cap);
        match o.row.missed {
            Missed::HitsTheMarked => o.mark.map_or_else(Vec::new, |i| {
                let guarded = self.fighters[i].defending;
                self.trial_hit(i, if guarded { tune.marked_hit_guarded } else { tune.marked_hit })
            }),
            Missed::GripsTheMarked => {
                o.mark.map_or_else(Vec::new, |i| self.trial_hit(i, tune.wide_hit))
            }
            Missed::HitsAll => {
                heroes.into_iter().flat_map(|i| self.trial_hit(i, tune.wide_hit)).collect()
            }
            Missed::AllPayPerOffence => {
                let share = per_offence(o.offended());
                heroes.into_iter().flat_map(|i| self.trial_hit(i, share)).collect()
            }
            Missed::OffendersPay => heroes
                .into_iter()
                .filter_map(|i| Some((i, per_offence(*o.offences.get(&i)?))))
                .flat_map(|(i, share)| self.trial_hit(i, share))
                .collect(),
            Missed::HealsTheBoss => {
                let raw = self.scaled_to(boss, tune.missed_heal);
                let raw = self.trial_tires(boss, raw);
                self.apply_heal(boss, raw)
            }
        }
    }

    /// Share of max HP: rank and armour do not soften it, a Barrier does.
    fn trial_hit(&mut self, hero: usize, share: f64) -> Vec<ResolvedEffect> {
        let raw = self.scaled_to(hero, share).max(self.min_damage);
        self.trial.iter_mut().for_each(|t| t.paying = true);
        let effects = self.apply_damage_reaching(hero, raw, false);
        self.trial.iter_mut().for_each(|t| t.paying = false);
        effects
    }

    /// Bodies die with the boss, or the fight would outlive it.
    pub(super) fn trial_boss_fell(&mut self, boss: usize) -> Vec<ResolvedEffect> {
        let bodies = match self.opened_by(boss) {
            Some((o, _)) => o.bodies.clone(),
            None => return Vec::new(),
        };
        self.bodies_fall(&bodies)
    }

    fn bodies_fall(&mut self, bodies: &[usize]) -> Vec<ResolvedEffect> {
        let mut effects = Vec::new();
        for &i in bodies {
            effects.extend(self.fall(i));
        }
        effects
    }

    fn name_of(&self, hero: Option<usize>) -> String {
        hero.map(|i| self.fighters[i].display_name()).unwrap_or_default()
    }

    fn trial_effect(&self, i: usize, status: &str) -> ResolvedEffect {
        ResolvedEffect {
            target_id: self.fighters[i].combatant_id.clone(),
            kind: EffectKind::StatusApplied,
            amount: None,
            status: Some(status.to_string()),
            hp_after: self.fighters[i].hp,
            modifier_flag: None,
        }
    }

    fn trial_words(
        &self,
        boss: usize,
        callout_text: Option<String>,
        effects: Vec<ResolvedEffect>,
    ) -> Resolution {
        let hurt = effects.iter().any(|e| e.kind == EffectKind::Damage);
        Resolution { ability: None,
            action_id: None,
            actor_id: self.fighters[boss].combatant_id.clone(),
            action: BattleActionKind::Skill,
            auto: true,
            flee_success: None,
            callout_text,
            damage_type: hurt.then_some(self.fighters[boss].basic_attack_type),
            effects,
        }
    }

    /// Coarse, so the statuses change about once a second.
    pub(super) fn show_trial(&mut self) {
        let Some(t) = self.trial.as_ref() else { return };
        let mut wanted: Vec<(usize, Vec<String>)> = vec![(t.boss, Vec::new())];
        for (token, n) in [(trials::GRUDGE_TOKEN, u64::from(t.grudge)), ("trial_rage:", self.rage_steps())] {
            if n > 0 {
                wanted[0].1.push(format!("{token}{n}"));
            }
        }
        if let Some(o) = &t.open {
            let on_boss = &mut wanted[0].1;
            on_boss.push(format!("trial:{}", o.row.watch.token()));
            let need = o.need + o.tighter(&t.tune);
            let left = match o.row.watch {
                Watch::Body => {
                    let (hp, max) = o.bodies.iter().fold((0, 0), |(hp, max), b| {
                        (hp + self.fighters[*b].hp, max + self.fighters[*b].max_hp)
                    });
                    Some(f64::from(hp) / f64::from(max.max(1)))
                }
                Watch::Timing if self.tick_count < o.shows_at => None,
                w if w.runs_to_the_end() => None,
                _ => Some(1.0 - o.done / need.max(1.0)),
            };
            if let Some(left) = left {
                on_boss.push(format!("trial_left:{}", (left.clamp(0.0, 1.0) * 10.0).ceil() as i32 * 10));
            }
            if left.is_some() && matches!(o.row.watch, Watch::Blows | Watch::Guards | Watch::Timing) {
                on_boss.push(format!("trial_count:{}", (need - o.done).max(0.0) as i32));
            }
            if o.offended() > 0 {
                on_boss.push(format!("trial_offences:{}", o.offended()));
            }
            let secs = |ticks: u64| ticks.div_ceil(t.ticks_per_sec);
            on_boss.push(format!("trial_secs:{}", secs(o.ends_at.saturating_sub(self.tick_count))));
            let runs_to = if o.row.watch == Watch::Timing { o.shows_at } else { o.ends_at };
            let (left, of) = (runs_to.saturating_sub(self.tick_count), runs_to - o.began_at);
            on_boss.push(format!("{}{}/{}", trials::CLOCK_TOKEN, secs(left), secs(of)));
            if let Some(m) = o.mark {
                wanted.push((m, vec![trials::MARK_TOKEN.to_string()]));
            }
        }
        for (i, f) in self.fighters.iter_mut().enumerate() {
            let want = wanted.iter().find(|(w, _)| *w == i).map_or(&[][..], |(_, v)| v);
            if f.statuses.iter().filter(|s| s.starts_with("trial")).eq(want.iter()) {
                continue;
            }
            f.statuses.retain(|s| !s.starts_with("trial"));
            f.statuses.extend(want.iter().cloned());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn balance() -> Balance {
        let mut b = Balance::load_default().unwrap();
        b.boss_trials.first_ticks = 0;
        b
    }

    fn hero(id: &str, speed: i32) -> Fighter {
        let mut f = Fighter::new(
            id.into(),
            CombatantKind::Player,
            Some("p".into()),
            Some("explorer".into()),
            20,
            1000,
            10,
            0,
            speed,
        );
        f.basic_attack_type = DamageType::Slash;
        f
    }

    fn boss(kind: &str) -> Fighter {
        let mut f = Fighter::new(
            "boss".into(),
            CombatantKind::Monster,
            None,
            Some("verdant_ooze".into()),
            20,
            10_000,
            20,
            0,
            90,
        );
        f.boss_kind = kind.into();
        f.faction = "beast".into();
        f.basic_attack_type = DamageType::Pierce;
        f
    }

    fn body(acts: bool) -> Fighter {
        let mut f = boss("");
        f.max_hp = 30;
        f.hp = 30;
        f.monster_kind = Some("Shade".into());
        if !acts {
            f.atk = 0;
            f.speed_stat = 0;
        }
        f
    }

    /// `kind` at full gauge, heroes at empty.
    fn facing(kind: &str, heroes: Vec<Fighter>, b: &Balance) -> Battle {
        let foes = vec![boss(kind)];
        let mut battle =
            Battle::new("b".into(), EncounterClass::Standard, heroes, foes, b, 7);
        battle.skip_opening();
        let acts = trials::trials_of(kind).any(|t| t.bodies.is_some_and(|b| b.acts));
        battle.arm_trial("boss", Some(body(acts)), b);
        for f in &mut battle.fighters {
            f.gauge = if f.combatant_id == "boss" { 1.0 } else { 0.0 };
        }
        battle
    }

    fn party(n: usize) -> Vec<Fighter> {
        (0..n).map(|i| hero(&format!("h{i}"), 100)).collect()
    }

    fn at(battle: &Battle, id: &str) -> usize {
        battle.idx(id).unwrap()
    }

    fn token(battle: &Battle, id: &str, key: &str) -> Option<String> {
        let f = &battle.fighters[at(battle, id)];
        f.statuses.iter().find_map(|s| s.strip_prefix(key).map(str::to_string))
    }

    fn order(
        battle: &mut Battle,
        id: &str,
        action: BattleActionKind,
        skill: Option<&str>,
        target: Option<&str>,
    ) -> Vec<Event> {
        let i = at(battle, id);
        battle.fighters[i].gauge = 1.0;
        battle.fighters[i].awaiting = true;
        let n = battle.seen_actions.len();
        battle
            .submit(
                id,
                format!("a{n}"),
                action,
                target.map(|t| vec![t.to_string()]),
                skill.map(str::to_string),
                None,
            )
            .unwrap()
    }

    fn defend(battle: &mut Battle, id: &str) -> Vec<Event> {
        order(battle, id, BattleActionKind::Defend, None, None)
    }

    fn strike(battle: &mut Battle, id: &str) -> Vec<Event> {
        order(battle, id, BattleActionKind::Attack, None, Some("boss"))
    }

    fn said(events: &[Event], status: &str) -> usize {
        events
            .iter()
            .filter_map(|e| match e {
                Event::Resolved(r) => Some(&r.effects),
                _ => None,
            })
            .flatten()
            .filter(|e| e.status.as_deref() == Some(status))
            .count()
    }

    fn run_out(battle: &mut Battle) -> Vec<Event> {
        let mut events = Vec::new();
        for _ in 0..1000 {
            if battle.open_trial().is_none() {
                return events;
            }
            for f in battle.fighters.iter_mut().filter(|f| f.kind == CombatantKind::Player) {
                f.gauge = 0.0;
            }
            events.extend(battle.tick());
        }
        panic!("the trial never closed");
    }

    fn marked(battle: &Battle) -> Option<String> {
        battle
            .fighters
            .iter()
            .find(|f| f.statuses.iter().any(|s| s == trials::MARK_TOKEN))
            .map(|f| f.combatant_id.clone())
    }

    #[test]
    fn a_trial_opens_on_the_boss_s_own_turn_and_never_during_a_cast() {
        let b = balance();
        let mut battle = facing("rustfang", party(4), &b);
        let i = at(&battle, "boss");
        battle.fighters[i].gauge = 0.5;
        battle.tick();
        assert!(battle.open_trial().is_none(), "opened off its turn");
        battle.fighters[i].gauge = 1.0;
        let events = battle.tick();
        assert_eq!(battle.open_trial().map(|t| t.watch), Some(Watch::Blows));
        assert_eq!(said(&events, "trial_opened"), 1);
        assert_eq!(battle.fighters[i].gauge, 0.0, "opening one spends the turn");
        assert_eq!(token(&battle, "boss", "trial:").as_deref(), Some("blows"));
    }

    #[test]
    fn the_first_trial_waits_its_time_and_the_next_waits_from_the_last() {
        let mut b = balance();
        b.boss_trials.first_ticks = 100_000;
        let mut battle = facing("rustfang", party(4), &b);
        battle.tick();
        assert!(battle.open_trial().is_none());

        b.boss_trials.first_ticks = 0;
        let mut battle = facing("briarlord", party(1), &b);
        battle.tick();
        defend(&mut battle, "h0");
        let closed = battle.tick_count;
        assert!(battle.open_trial().is_none());
        while battle.open_trial().is_none() {
            let i = at(&battle, "boss");
            battle.fighters[i].gauge = 1.0;
            battle.fighters[0].hp = 1000;
            battle.tick();
        }
        assert_eq!(battle.tick_count - closed, b.boss_trials.every_ticks);
    }

    #[test]
    fn an_answer_leaves_the_boss_open_and_owes_it_no_rebuke() {
        let b = balance();
        let mut battle = facing("briarlord", party(4), &b);
        let opened = battle.tick();
        let who = marked(&battle).expect("somebody is marked");
        assert!(opened.iter().any(|e| matches!(e, Event::TelegraphStarted { callout_text, .. }
            if *callout_text == format!("The briarlord points at {}", battle.name_of(Some(at(&battle, &who)))))));
        let other = (0..4).map(|i| format!("h{i}")).find(|h| *h != who).unwrap();
        defend(&mut battle, &other);
        assert!(battle.open_trial().is_some(), "somebody else answered for the marked hero");

        let events = defend(&mut battle, &who);
        assert_eq!((said(&events, "trial_answered"), said(&events, "trial_missed")), (1, 0));
        let f = &battle.fighters[at(&battle, "boss")];
        assert!(f.staggered && !f.rebuke_pending && f.gauge == 0.0 && f.gauge_guard_turns == 0);
        assert!(marked(&battle).is_none() && token(&battle, "boss", "trial").is_none());
        assert!(battle.fighters.iter().all(|f| f.kind == CombatantKind::Monster || f.hp == 1000));
    }

    #[test]
    fn a_miss_is_paid_once_as_a_share_and_guarding_softens_it() {
        let b = balance();
        let t = &b.boss_trials;
        for (guarding, share) in [(false, t.marked_hit), (true, t.marked_hit_guarded)] {
            let mut battle = facing("briarlord", party(2), &b);
            battle.tick();
            let who = at(&battle, &marked(&battle).unwrap());
            battle.fighters[who].defending = guarding;
            let events = run_out(&mut battle);
            assert_eq!(said(&events, "trial_missed"), 1);
            assert_eq!(battle.fighters[who].hp, 1000 - (1000.0 * share) as i32);
            assert!(!battle.fighters[at(&battle, "boss")].staggered);
        }
    }

    #[test]
    fn extremis_ends_the_open_trial_unpaid_and_opens_no_more() {
        let b = balance();
        let mut battle = facing("rustfang", party(2), &b);
        battle.tick();
        let i = at(&battle, "boss");
        battle.fighters[i].hp = 500;
        let events = run_out(&mut battle);
        assert_eq!((said(&events, "trial_over"), said(&events, "trial_missed")), (1, 0));
        for _ in 0..600 {
            battle.fighters[i].gauge = 1.0;
            battle.fighters.iter_mut().for_each(|f| f.hp = f.hp.max(500));
            battle.fighters[i].hp = 500;
            battle.tick();
            assert!(battle.open_trial().is_none());
        }
    }

    #[test]
    fn dread_is_lifted_for_a_trial_that_asks_to_be_struck() {
        let b = balance();
        for (kind, lifted) in [("rustfang", true), ("briarlord", false)] {
            let mut battle = facing(kind, party(1), &b);
            let h = at(&battle, "h0");
            battle.fighters[h].timed_statuses.push(("dread".into(), u64::MAX));
            battle.tick();
            assert!(battle.open_trial().is_some());
            assert_eq!(!battle.has(h, "dread"), lifted, "{kind}");
        }
    }

    #[test]
    fn a_summoned_body_dies_with_its_boss_and_the_fight_ends() {
        let b = balance();
        let mut battle = facing("gloamhound", party(2), &b);
        let i = at(&battle, "boss");
        battle.fighters[i].hp = 4000;
        battle.tick();
        assert_eq!(battle.fighters.len(), 5, "two shades");
        let (caller, arrived) = battle.take_trial_arrivals().expect("the server is told");
        assert_eq!((caller.as_str(), arrived.len()), ("boss", 2));
        assert!(battle.take_trial_arrivals().is_none());

        battle.fighters[i].hp = 1;
        battle.fighters[i].def = 0;
        let mut events = strike(&mut battle, "h0");
        assert!(battle.fighters[i].alive, "it is fading");
        for _ in 0..200 {
            events.extend(battle.tick());
        }
        assert_eq!(said(&events, "trial_missed"), 0, "nobody pays for a dying boss's trial");
        assert!(events.iter().any(|e| matches!(e, Event::Ended { outcome: BattleOutcome::Victory })));
        assert!(battle.fighters.iter().all(|f| f.kind == CombatantKind::Player || !f.alive));
    }

    #[test]
    fn felling_the_bodies_answers_and_drops_the_shell() {
        let b = balance();
        let mut battle = facing("gloamhound", party(1), &b);
        let i = at(&battle, "boss");
        battle.fighters[i].hp = 4000;
        battle.tick();
        assert!(battle.trial_damage_mult(i) < 1.0);
        for n in 0..2 {
            let id = format!("boss-body-{n}");
            let s = at(&battle, &id);
            battle.fighters[s].hp = 1;
            order(&mut battle, "h0", BattleActionKind::Attack, None, Some(&id));
        }
        assert!(battle.open_trial().is_none() && battle.fighters[i].staggered);
        assert_eq!(battle.trial_damage_mult(i), 1.0);
    }

    #[test]
    fn a_headstone_never_takes_a_turn() {
        let b = balance();
        let mut battle = facing("sepulcher", party(1), &b);
        battle.tick();
        let stone = at(&battle, "boss-body-0");
        run_out(&mut battle);
        assert_eq!(battle.fighters[stone].gauge, 0.0);
        assert!(!battle.fighters[stone].alive, "it outlived its trial");
    }

    #[test]
    fn an_unarmed_fight_is_untouched() {
        let b = balance();
        let play = |arm: Option<&str>| {
            let foes = vec![boss("rustfang")];
            let mut battle =
                Battle::new("b".into(), EncounterClass::Standard, party(4), foes, &b, 99);
            if let Some(who) = arm {
                battle.arm_trial(who, None, &b);
            }
            let mut log = String::new();
            for n in 0..400 {
                log += &format!("{:?}", battle.tick());
                for h in 0..4 {
                    if battle.awaiting_turn(&format!("h{h}")) {
                        let foe = Some(vec!["boss".to_string()]);
                        let sent = battle.submit(
                            &format!("h{h}"),
                            format!("{n}-{h}"),
                            BattleActionKind::Attack,
                            foe,
                            None,
                            None,
                        );
                        log += &format!("{sent:?}");
                    }
                }
            }
            (log, battle.next_rand_unit())
        };
        let plain = play(None);
        // A hero has no row, so arming one must leave the fight and its dice alone.
        assert!(plain == play(Some("h0")));
        assert!(plain != play(Some("boss")), "arming the boss changed nothing");
        assert!(play(Some("boss")) == play(Some("boss")), "the same seed played differently");
    }

    #[test]
    fn a_marked_window_holds_a_turn_for_the_slowest_class() {
        let b = Balance::load_default().unwrap();
        let slowest = b
            .player
            .values()
            .map(|p| p.speed_stat)
            .min()
            .expect("there are classes");
        for (webbed, least) in [(false, 2), (true, 1)] {
            let mut battle = facing("briarlord", vec![hero("h0", slowest)], &balance());
            if webbed {
                battle.fighters[0].timed_statuses.push(("web".into(), u64::MAX));
            }
            battle.tick();
            battle.fighters[0].gauge = 0.0;
            let mut turns = 0;
            while battle.open_trial().is_some() {
                battle.tick();
                if battle.awaiting_turn("h0") {
                    turns += 1;
                    battle.fighters[0].gauge = 0.0;
                    battle.fighters[0].awaiting = false;
                }
            }
            assert!(turns >= least, "webbed {webbed}: {turns} turns, just out of the last one");
        }
    }

    #[test]
    fn the_mark_falls_on_a_hero_who_can_answer() {
        let b = balance();
        for cannot in ["paralyzed", "frenzied", "confused", "down"] {
            for seed in 0..20 {
                let mut battle = facing("briarlord", party(3), &b);
                for _ in 0..seed {
                    battle.next_rand_unit();
                }
                for f in &mut battle.fighters[..2] {
                    match cannot {
                        "down" => (f.alive, f.hp) = (false, 0),
                        s => f.timed_statuses.push((s.into(), u64::MAX)),
                    }
                }
                battle.tick();
                assert_eq!(marked(&battle).as_deref(), Some("h2"), "{cannot}");
            }
        }
    }

    #[test]
    fn the_mark_moves_on() {
        let b = balance();
        let mut battle = facing("briarlord", party(3), &b);
        let mut last = None;
        for _ in 0..6 {
            battle.trial.as_mut().unwrap().next_at = 0;
            let i = at(&battle, "boss");
            battle.fighters[i].gauge = 1.0;
            battle.tick();
            let who = marked(&battle).unwrap();
            assert_ne!(Some(&who), last.as_ref());
            defend(&mut battle, &who);
            last = Some(who);
        }
    }

    #[test]
    fn no_trial_opens_on_a_party_that_cannot_answer() {
        let b = balance();
        for t in trials::TRIALS.iter().filter(|t| t.opens == Opens::Every) {
            let mut battle = facing(t.boss, party(3), &b);
            for f in &mut battle.fighters[..3] {
                f.timed_statuses.push(("confused".into(), u64::MAX));
            }
            battle.tick();
            assert!(battle.open_trial().is_none(), "{}", t.boss);
        }
    }

    #[test]
    fn a_marked_hero_struck_helpless_owes_nothing() {
        let b = balance();
        let mut battle = facing("briarlord", party(2), &b);
        battle.tick();
        let who = at(&battle, &marked(&battle).unwrap());
        battle.fighters[who].timed_statuses.push(("paralyzed".into(), u64::MAX));
        let events = battle.tick();
        assert_eq!((said(&events, "trial_over"), battle.fighters[who].hp), (1, 1000));
    }

    #[test]
    fn guards_asks_for_no_more_than_can_act() {
        let b = balance();
        let mut battle = facing("miredrowned", party(4), &b);
        battle.fighters[0].timed_statuses.push(("paralyzed".into(), u64::MAX));
        battle.fighters[1].alive = false;
        battle.fighters[1].hp = 0;
        battle.tick();
        assert_eq!(token(&battle, "boss", "trial_count:").as_deref(), Some("2"));
        defend(&mut battle, "h2");
        assert_eq!(token(&battle, "boss", "trial_count:").as_deref(), Some("1"));
        assert_eq!(token(&battle, "boss", "trial_left:").as_deref(), Some("50"));
        assert_eq!(said(&defend(&mut battle, "h3"), "trial_answered"), 1);
    }

    #[test]
    fn nothing_is_asked_of_a_hero_whose_player_left() {
        let b = balance();
        for seed in 0..20 {
            let mut battle = facing("briarlord", party(3), &b);
            for _ in 0..seed {
                battle.next_rand_unit();
            }
            battle.set_away("h0");
            battle.set_away("h1");
            battle.tick();
            assert_eq!(marked(&battle).as_deref(), Some("h2"));
        }
        for (kind, asks) in [("miredrowned", 2), ("rustfang", 2 * b.boss_trials.blows_per_hero)] {
            let mut battle = facing(kind, party(4), &b);
            battle.set_away("h0");
            battle.set_away("h1");
            battle.tick();
            assert_eq!(token(&battle, "boss", "trial_count:"), Some(asks.to_string()), "{kind}");
        }
        let mut battle = facing("miredrowned", party(2), &b);
        battle.set_away("h0");
        battle.set_away("h1");
        battle.tick();
        assert!(battle.open_trial().is_none(), "asked of an empty table");
    }

    #[test]
    fn a_player_leaving_mid_trial_closes_a_mark_unpaid_and_lowers_a_count() {
        let b = balance();
        for kind in ["briarlord", "ironmaw"] {
            let mut battle = facing(kind, party(2), &b);
            battle.tick();
            let who = marked(&battle).unwrap();
            battle.set_away(&who);
            let events = battle.tick();
            assert_eq!((said(&events, "trial_over"), said(&events, "trial_missed")), (1, 0), "{kind}");
            assert_eq!(battle.fighters[at(&battle, &who)].hp, 1000, "{kind}");
            assert_eq!(token(&battle, "boss", "trial_grudge:"), None, "{kind}");
        }
        let mut battle = facing("miredrowned", party(2), &b);
        battle.tick();
        defend(&mut battle, "h0");
        battle.set_away("h1");
        assert_eq!(said(&battle.tick(), "trial_answered"), 1);
    }

    #[test]
    fn losing_a_hero_lowers_what_guards_asks() {
        let b = balance();
        let mut battle = facing("miredrowned", party(2), &b);
        battle.tick();
        defend(&mut battle, "h0");
        assert!(battle.open_trial().is_some());
        battle.fighters[1].alive = false;
        battle.fighters[1].hp = 0;
        assert_eq!(said(&battle.tick(), "trial_answered"), 1);
    }

    fn psyker(id: &str) -> Fighter {
        let mut f = hero(id, 100);
        f.class_key = "psyker".into();
        f.focus_max = 3;
        f.spell_power = 10;
        f
    }

    #[test]
    fn a_psyker_s_defend_counts_and_its_held_foci_do_not_offend() {
        let b = balance();
        let mut battle = facing("miredrowned", vec![psyker("h0")], &b);
        battle.tick();
        assert_eq!(said(&defend(&mut battle, "h0"), "trial_answered"), 1);

        for kind in ["pyrewarden", "hollowbishop"] {
            let mut battle = facing(kind, vec![psyker("h0")], &b);
            let well = Some("cast:gravity_well");
            order(&mut battle, "h0", BattleActionKind::Skill, well, Some("boss"));
            let i = at(&battle, "boss");
            battle.fighters[i].gauge = 1.0;
            battle.tick();
            assert!(battle.open_trial().is_some());
            let before = battle.fighters[i].hp;
            defend(&mut battle, "h0");
            assert!(battle.fighters[i].hp < before, "the Focus went quiet");
            assert!(battle.opened().unwrap().offences.is_empty(), "{kind}: a tick offended");

            let more = Some("reinforce:gravity_well");
            order(&mut battle, "h0", BattleActionKind::Skill, more, Some("boss"));
            assert_eq!(battle.opened().unwrap().offences.len(), 1, "{kind}");
        }
    }

    #[test]
    fn holding_still_answers_a_refrain_and_offences_are_paid_to_a_ceiling() {
        let b = balance();
        for kind in ["pyrewarden", "hollowbishop"] {
            let mut battle = facing(kind, party(2), &b);
            battle.tick();
            defend(&mut battle, "h0");
            assert_eq!(said(&run_out(&mut battle), "trial_answered"), 1, "{kind}");
        }

        let loss = |strikes: usize| {
            let mut battle = facing("pyrewarden", party(2), &b);
            battle.tick();
            (0..strikes).for_each(|_| drop(strike(&mut battle, "h0")));
            assert_eq!(said(&run_out(&mut battle), "trial_missed"), 1);
            assert_eq!(battle.fighters[0].hp, battle.fighters[1].hp, "the whole party pays");
            1000 - battle.fighters[1].hp
        };
        assert!(loss(1) < loss(2));
        assert_eq!(loss(20), loss(40));
        assert_eq!(loss(40), (1000.0 * b.boss_trials.offence_cap) as i32);
    }

    #[test]
    fn a_sermon_charges_only_who_spoke_and_allows_a_plain_attack() {
        let b = balance();
        let mut battle = facing("hollowbishop", party(2), &b);
        battle.tick();
        strike(&mut battle, "h0");
        assert!(battle.opened().unwrap().offences.is_empty());
        battle.fighters[1].class_key = "explorer".into();
        order(&mut battle, "h1", BattleActionKind::Skill, Some("trailblaze"), Some("boss"));
        run_out(&mut battle);
        assert_eq!(battle.fighters[0].hp, 1000);
        assert!(battle.fighters[1].hp < 1000);
    }

    /// Returns the marked hero.
    fn next_trial(battle: &mut Battle, answer: bool) -> usize {
        let i = at(battle, "boss");
        battle.trial.as_mut().unwrap().next_at = 0;
        battle.fighters[i].gauge = 1.0;
        battle.fighters.iter_mut().for_each(|f| f.hp = f.max_hp);
        battle.tick();
        let who = marked(battle).expect("a trial that marks");
        if answer {
            defend(battle, &who);
        } else {
            run_out(battle);
        }
        at(battle, &who)
    }

    #[test]
    fn each_miss_costs_more_than_the_last_until_one_is_answered() {
        let b = balance();
        let t = &b.boss_trials;
        let mut battle = facing("briarlord", party(3), &b);
        let mut cost = |answer: bool| {
            let who = next_trial(&mut battle, answer);
            f64::from(1000 - battle.fighters[who].hp) / 1000.0
        };
        let near = |a: f64, b: f64| (a - b).abs() < 0.002;
        assert!(near(cost(false), t.marked_hit));
        assert!(near(cost(false), t.marked_hit * (1.0 + t.miss_growth)));
        cost(true);
        assert!(near(cost(false), t.marked_hit * (1.0 + t.miss_growth)), "an answer takes one back");
        for _ in 0..8 {
            assert!(cost(false) <= t.miss_max, "a hero at full health always survives one");
        }
    }

    #[test]
    fn one_miss_leaves_the_boss_no_harder_and_two_do() {
        let b = balance();
        let mut battle = facing("briarlord", party(3), &b);
        let boss = at(&battle, "boss");
        let mults = |battle: &Battle| (battle.trial_damage_mult(boss), battle.trial_damage_mult(0));
        next_trial(&mut battle, false);
        assert_eq!(mults(&battle), (1.0, 1.0));
        assert_eq!(token(&battle, "boss", "trial_grudge:").as_deref(), Some("1"));
        next_trial(&mut battle, false);
        let (on_boss, on_hero) = mults(&battle);
        assert!(on_boss < 1.0 && on_hero > 1.0, "{on_boss} {on_hero}");
        next_trial(&mut battle, true);
        assert_eq!(mults(&battle), (1.0, 1.0));
    }

    /// The same multiplier both ways: ends a stalemate without picking the winner.
    #[test]
    fn a_long_fight_wears_down_both_sides_alike_and_opens_no_more_trials() {
        let b = balance();
        let mut battle = facing("briarlord", party(2), &b);
        let boss = at(&battle, "boss");
        battle.tick_count = b.boss_trials.rage_after_ticks - 1;
        assert_eq!((battle.trial_damage_mult(boss), battle.trial_damage_mult(0)), (1.0, 1.0));
        battle.tick_count += 1 + 3 * b.boss_trials.rage_step_ticks;
        let mult = battle.trial_damage_mult(boss);
        assert!(mult > 1.0);
        assert_eq!(battle.trial_damage_mult(0), mult);
        battle.tick();
        assert!(battle.open_trial().is_none());
        assert_eq!(token(&battle, "boss", "trial_rage:").as_deref(), Some("3"));
    }

    #[test]
    fn each_time_a_boss_mends_itself_it_mends_less() {
        let b = balance();
        let mut battle = facing("choirmother", party(1), &b);
        let boss = at(&battle, "boss");
        let worth: Vec<i32> = (0..12).map(|_| battle.trial_tires(boss, 1000)).collect();
        assert_eq!(worth[0], 1000);
        assert!(worth.windows(2).all(|w| w[1] < w[0]), "{worth:?}");
        assert_eq!(battle.trial_tires(0, 1000), 1000, "a hero's healing never tires");
        let mut unarmed = Battle::new(
            "b".into(),
            EncounterClass::Standard,
            party(1),
            vec![super::tests::boss("choirmother")],
            &b,
            7,
        );
        assert!((0..3).all(|_| unarmed.trial_tires(1, 1000) == 1000));
    }

    fn until_it_cracks(battle: &mut Battle) {
        while battle.tick_count < battle.opened().expect("open").shows_at {
            battle.fighters.iter_mut().for_each(|f| f.gauge = 0.0);
            battle.tick();
        }
    }

    #[test]
    fn a_folded_colossus_is_cracked_by_blows_that_wait_for_the_light() {
        let b = balance();
        let mut battle = facing("weepingcolossus", party(4), &b);
        let boss = at(&battle, "boss");
        battle.tick();
        assert_eq!(battle.trial_damage_mult(boss), b.boss_trials.shell_damage_mult);
        assert!(token(&battle, "boss", "trial_count:").is_none(), "it says nothing while shut");
        until_it_cracks(&mut battle);
        battle.tick();
        assert_eq!(battle.trial_damage_mult(boss), 1.0);
        assert_eq!(token(&battle, "boss", "trial_count:").as_deref(), Some("2"));
        strike(&mut battle, "h0");
        let closes = battle.opened().unwrap().ends_at;
        assert_eq!(said(&strike(&mut battle, "h1"), "trial_answered"), 1);

        // It lies open for what is left of the window, so sooner is better.
        while battle.tick_count + 1 < closes {
            battle.fighters.iter_mut().filter(|f| f.combatant_id != "boss").for_each(|f| f.gauge = 0.0);
            battle.tick();
            assert!(battle.fighters[boss].gauge == 0.0 && battle.fighters[boss].staggered);
        }
        battle.tick();
        battle.tick();
        assert!(battle.fighters[boss].gauge > 0.0);
    }

    #[test]
    fn the_words_clock_runs_to_the_window_s_end_or_until_a_colossus_cracks() {
        let b = balance();
        let clock = |battle: &Battle| trials::clock_on(&battle.fighters[at(battle, "boss")].statuses);
        for (kind, runs) in
            [("choirmother", b.boss_trials.window_ticks), ("weepingcolossus", b.boss_trials.fold_ticks)]
        {
            let mut battle = facing(kind, party(2), &b);
            battle.tick();
            assert_eq!(clock(&battle), Some(1.0), "{kind}");
            let mut tick = |n: u64| {
                for _ in 0..n {
                    battle.fighters.iter_mut().for_each(|f| f.gauge = 0.0);
                    battle.tick();
                }
                clock(&battle)
            };
            let half = tick(runs / 2).unwrap();
            assert!((0.4..=0.65).contains(&half), "{kind} {half}");
            if kind == "weepingcolossus" {
                assert_eq!(tick(runs / 2), Some(0.0));
            }
        }
    }

    #[test]
    fn a_colossus_struck_while_it_is_shut_takes_more_to_crack() {
        let b = balance();
        let mut battle = facing("weepingcolossus", party(4), &b);
        battle.tick();
        strike(&mut battle, "h0");
        assert_eq!(token(&battle, "boss", "trial_offences:").as_deref(), Some("1"));
        until_it_cracks(&mut battle);
        battle.tick();
        assert_eq!(token(&battle, "boss", "trial_count:").as_deref(), Some("4"));
        for h in ["h0", "h1", "h2"] {
            assert_eq!(said(&strike(&mut battle, h), "trial_answered"), 0);
        }
        assert_eq!(said(&strike(&mut battle, "h3"), "trial_answered"), 1);
    }

    #[test]
    fn a_body_shrugs_off_a_blow_meant_for_everybody() {
        let b = balance();
        let mut battle = facing("sepulcher", party(2), &b);
        battle.tick();
        let stone = battle.opened().unwrap().bodies[0];
        for (skill, mult) in [("purging_light", b.boss_trials.body_splash_mult), ("power_strike", 1.0)] {
            battle.active_skill = Some(skill.into());
            assert_eq!(battle.trial_damage_mult(stone), mult, "{skill}");
        }
    }

    #[test]
    fn damage_breaks_the_song_and_a_gauge_knock_counts_once_a_turn() {
        let b = balance();
        let mut battle = facing("choirmother", party(1), &b);
        battle.tick();
        let i = at(&battle, "boss");
        battle.active_actor = Some(0);
        battle.deny_gauge(i, None);
        battle.deny_gauge(i, None);
        let o = battle.opened().unwrap();
        assert!((o.done / o.need - b.boss_trials.knock_break_share).abs() < 1e-9);
        assert_eq!(battle.fighters[i].gauge_guard_turns, 0);

        let need = o.need as i32;
        battle.apply_damage_reaching(i, need, false);
        assert_eq!(said(&battle.tick(), "trial_answered"), 1);
        assert!(battle.fighters[i].staggered);
    }

    #[test]
    fn a_shell_halves_the_blow_and_the_blows_are_counted() {
        let b = balance();
        let mut battle = facing("rustfang", party(2), &b);
        let i = at(&battle, "boss");
        let lost = |battle: &mut Battle| {
            let before = battle.fighters[i].hp;
            battle.apply_damage_reaching(i, 100, false);
            before - battle.fighters[i].hp
        };
        let bare = lost(&mut battle);
        battle.tick();
        assert_eq!(lost(&mut battle), (f64::from(bare) * b.boss_trials.shell_damage_mult) as i32);
        for n in 0..4 {
            assert!(battle.open_trial().is_some(), "broke after {n}");
            strike(&mut battle, if n % 2 == 0 { "h0" } else { "h1" });
        }
        assert!(battle.open_trial().is_none());
    }

    #[test]
    fn a_held_hero_is_bitten_each_turn_until_freed() {
        let b = balance();
        let mut battle = facing("ironmaw", party(2), &b);
        battle.tick();
        let who = at(&battle, &marked(&battle).unwrap());
        let i = at(&battle, "boss");
        battle.fighters[i].atk = 0;
        let mut events = Vec::new();
        battle.trial_grip(i, &mut events);
        assert_eq!(battle.fighters[who].hp, 1000 - (1000.0 * b.boss_trials.grip_bite) as i32);
        battle.apply_damage_reaching(i, 9000 / 2, false);
        let events = battle.tick();
        assert_eq!(said(&events, "trial_answered"), 1);
    }

    #[test]
    fn a_turn_nobody_ordered_neither_answers_nor_offends() {
        let b = balance();
        let mut battle = facing("miredrowned", party(1), &b);
        battle.tick();
        let res = battle.trial_words(0, None, Vec::new());
        battle.trial_note_turn(0, None, &res);
        assert_eq!(battle.opened().unwrap().done, 0.0);
    }

    #[test]
    fn the_leviathan_turns_to_its_breath_once_hurt() {
        let b = balance();
        for (hp, watch) in [(9000, Watch::Blows), (4000, Watch::Damage)] {
            let mut battle = facing("ashenleviathan", party(2), &b);
            let i = at(&battle, "boss");
            battle.fighters[i].hp = hp;
            battle.tick();
            assert_eq!(battle.open_trial().map(|t| t.watch), Some(watch));
        }
    }

    #[test]
    fn a_first_miss_never_takes_half_a_hero() {
        let b = Balance::load_default().unwrap().boss_trials;
        for share in [b.marked_hit, b.marked_hit_guarded, b.wide_hit, b.offence_cap, b.grip_bite] {
            assert!(share > 0.0 && share < 0.5, "{share}");
        }
        assert!(b.marked_hit_guarded < b.marked_hit && b.offence_hit <= b.offence_cap);
        assert!(b.miss_max < 1.0);
    }
}
