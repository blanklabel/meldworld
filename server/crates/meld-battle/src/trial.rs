//! Boss trials (FS-4, docs/proposals/boss-trials.md). Nothing here runs, and no RNG is drawn,
//! unless [`Battle::arm_trial`] was called.

use meld_proto::bosses::fights_as_he_always_did;
use super::*;
use meld_balance::BossTrials;
use meld_proto::trials::{self, Missed, Mode, Opens, Trial, Watch};
use std::collections::{BTreeMap, HashSet};

pub(super) struct TrialState {
    pub(super) boss: usize,
    rows: Vec<&'static Trial>,
    pub(super) tune: BossTrials,
    ticks_per_sec: u64,
    pub(super) body: Option<Fighter>,
    summoned: usize,
    pub(super) next_at: u64,
    /// Each is worth less than the last.
    heals: u32,
    /// Unanswered misses: each makes the next dearer.
    grudge: u32,
    /// Set while paying a miss, which is an exact share of a hero.
    pub(super) paying: bool,
    last_mark: Option<usize>,
    /// An answered boss lies open until this tick.
    pub(super) cracked_until: u64,
    /// How many have opened, so a boss with several to choose from takes them in turn.
    opened: usize,
    pub(super) open: Option<Open>,
    pub(super) arrivals: Vec<WireCombatant>,
    /// What bodies that got home have taught it, and how many times.
    taught: Vec<(DamageType, u32)>,
    /// Heroes in a guard they ordered. `defending` is not this: a turn nobody ordered sets it too.
    pub(super) stance: HashSet<usize>,
    pub(super) stages: stages::Stages,
}

pub(super) struct Open {
    pub(super) row: &'static Trial,
    pub(super) began_at: u64,
    pub(super) ends_at: u64,
    /// Tick: a `Timing` boss cracks, or a `Breath` is drawn and held.
    pub(super) turns_at: u64,
    pub(super) mark: Option<usize>,
    pub(super) bodies: Vec<usize>,
    pub(super) bare: Option<usize>,
    /// Who lifted it, and the tick it drops. For `Pods`, the pod cut and the tick it grows back.
    plates: Vec<(usize, u64)>,
    /// `Signals`: who each light stands on. `done` are out.
    lights: Vec<usize>,
    /// `Homeward`, `Homecoming`: each body still out, the tick it is home, and what last struck it.
    roads: Vec<(usize, u64, Option<DamageType>)>,
    got_home: usize,
    /// `Feed`: the tick of the last mouthful.
    fed_at: u64,
    /// `Echo`: each hero's last order.
    last: HashMap<usize, Kind>,
    heroes: usize,
    /// In HP, blows, guards or plates.
    pub(super) need: f64,
    pub(super) done: f64,
    pub(super) offences: HashMap<usize, u32>,
    /// Each hero that has spent a turn, and whether it guarded in one: in a `RefrainStrikes`, in a
    /// `Feed` once it is full, and in an `Echo` past the hero's first.
    braced: BTreeMap<usize, bool>,
    last_knock: Option<(u64, Option<usize>)>,
    pub(super) hands: stages::Pointing,
    pub(super) tie: sorrow::Tie,
    pub(super) dig: burial::Dig,
    pub(super) hunt: gloam::Hunt,
    pub(super) bowl: congregation::Bowl,
    pub(super) pull: magnet::Pull,
    pub(super) throws: magnet::Throws,
    pub(super) grip: mire::Grip,
    pub(super) deep_water: mire::Deep,
    pub(super) reach: scrap::Reach,
    pub(super) fire: cinders::Fire,
    pub(super) dive: worm::Dive,
    pub(super) draw: worm::Draw,
    pub(super) current: parts::Current,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Kind {
    Blow,
    Guard,
    Neither,
}

pub(super) struct Order<'a> {
    pub action: BattleActionKind,
    pub skill: Option<&'a str>,
    pub item: Option<&'a str>,
    pub target: Option<&'a str>,
}

impl Order<'_> {
    /// A Psyker's hold and revoke use none.
    pub(super) fn ability(&self, psyker: bool) -> Option<&str> {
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

    pub(super) fn kind(&self, psyker: bool) -> Kind {
        let holds = psyker && self.ability(true).is_none() && self.action == BattleActionKind::Skill;
        if self.action == BattleActionKind::Defend {
            Kind::Guard
        } else if holds || self.strikes(psyker, "") || self.aim(psyker).is_some() {
            Kind::Blow
        } else {
            Kind::Neither
        }
    }

    pub(super) fn at_everybody(&self, psyker: bool) -> bool {
        use meld_proto::skills::{target_of, Target};
        match self.ability(psyker) {
            Some(key) => target_of(key) == Target::AllEnemies,
            None => self.action == BattleActionKind::Item && self.strikes(psyker, ""),
        }
    }

    /// A draught and a guard do not.
    fn sounds(&self, psyker: bool) -> bool {
        match self.action {
            BattleActionKind::Attack | BattleActionKind::Skill => true,
            BattleActionKind::Item => self.strikes(psyker, ""),
            _ => false,
        }
    }

    /// The one enemy it is aimed at.
    pub(super) fn aim(&self, psyker: bool) -> Option<&str> {
        self.target.filter(|_| self.aims(psyker))
    }

    /// At one enemy, and the boss if it says nobody.
    fn aims(&self, psyker: bool) -> bool {
        use meld_proto::skills::{target_of, Target};
        match self.ability(psyker) {
            Some(key) => target_of(key) == Target::Enemy,
            None => !psyker && self.action == BattleActionKind::Attack,
        }
    }
}

impl TrialState {
    /// The first of its moves that is about bodies.
    pub(super) fn first_bodies(&self) -> Option<trials::Bodies> {
        self.rows.iter().find_map(|r| r.bodies)
    }
}

impl Open {
    pub(super) fn offended(&self) -> u32 {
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
            opened: 0,
            open: None,
            arrivals: Vec::new(),
            taught: Vec::new(),
            stance: HashSet::new(),
            stages: stages::Stages::new(&self.fighters[i].boss_kind, balance.boss_stages.clone()),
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

    pub(super) fn opened(&self) -> Option<&Open> {
        self.trial.as_ref()?.open.as_ref()
    }

    fn opened_by(&mut self, i: usize) -> Option<(&mut Open, &BossTrials)> {
        let t = self.trial.as_mut().filter(|t| t.boss == i)?;
        t.open.as_mut().map(|o| (o, &t.tune))
    }

    /// The boss lying open, whose gauge stands still.
    pub(super) fn trial_cracked(&self) -> Option<usize> {
        let t = self.trial.as_ref()?;
        let still = self.tick_count < t.cracked_until || self.tick_count < t.stages.turning_until || self.hangs() || self.stands_dark() || self.is_down();
        still.then_some(t.boss)
    }

    /// Whether `i` is holding a trial open that leaves it nothing but plain blows.
    pub(super) fn trial_only_strikes(&self, i: usize) -> bool {
        self.trial.as_ref().is_some_and(|t| t.boss == i)
            && fights_as_he_always_did(&self.fighters[i].boss_kind)
            && self.opened().is_some_and(|o| o.row.mode == Mode::Channel)
    }

    /// A boss with moves of its own fills its bar quicker, or they would be all it ever did.
    pub(super) fn boss_tempo(&self) -> Option<(usize, f64)> {
        let t = self.trial.as_ref()?;
        (!fights_as_he_always_did(&self.fighters[t.boss].boss_kind)).then_some((t.boss, t.tune.acts_quicker))
    }

    /// Whether the blow being dealt is that boss's own, in its turn or as its wind-up lands.
    pub(super) fn strikes(&self, boss: usize) -> bool {
        self.active_actor == Some(boss) || self.landing_by == Some(boss)
    }

    /// What pays for it: each blow of its own is softer. A missed move costs what it did.
    fn acts_softer(&self, t: &TrialState) -> f64 {
        let own = self.strikes(t.boss) && !fights_as_he_always_did(&self.fighters[t.boss].boss_kind);
        if own { t.tune.acts_softer } else { 1.0 }
    }

    /// Dread refuses attacks, so it cannot land while a trial asks for them.
    pub(super) fn trial_wants_strikes(&self) -> bool {
        self.opened().is_some_and(|o| o.row.watch.wants_strikes())
    }

    /// 1.0 in a fight without trials.
    pub(super) fn trial_damage_mult(&self, i: usize) -> f64 {
        let known = self.known_mult(i);
        let Some(t) = self.trial.as_ref().filter(|t| !t.paying) else { return known };
        let rage = 1.0 + t.tune.rage_growth * self.rage_steps() as f64;
        // The first miss only costs itself.
        let held = f64::from(t.grudge.saturating_sub(1));
        let open = t.open.as_ref();
        let mult = if i == t.boss {
            let cracked = |o: &Open| o.row.watch == Watch::Timing && self.tick_count >= o.turns_at;
            if open.is_some_and(|o| o.row.watch == Watch::Among) && !self.sweeping() {
                return 0.0;
            }
            let hangs = self.hangs();
            let shut = open.is_some_and(|o| o.row.shell && !cracked(o)) && !hangs;
            let shell = if shut { t.tune.shell_damage_mult } else { 1.0 };
            let cracked = if self.tick_count < t.cracked_until || hangs || self.core_is_bare() { t.tune.open_damage_mult } else { 1.0 };
            if self.underground(i) || self.too_far_up() {
                return 0.0;
            }
            shell * cracked * t.tune.grudge_hide.powf(held) * self.plates_soften(i) * self.sweetness()
        } else if self.fighters[i].kind == CombatantKind::Player {
            if self.enfolded(i) {
                return 0.0;
            }
            (1.0 + t.tune.grudge_wrath * held) * self.acts_softer(t) * self.dying_power(t.boss) * self.grief_power(t.boss) * self.built_power(t.boss) * self.dead_power(t.boss) * self.prayer_power(t.boss) * self.metal_power(t.boss) * self.water_power(t.boss)
        } else if self.is_ghost(i) {
            0.0
        } else if self.kneels(i) {
            if self.sweeping() || !self.meant_for(i) { t.tune.body_splash_mult } else { t.stages.tune.kneeling_hurt_mult }
        } else if self.is_headstone(i) || open.is_some_and(|o| o.bodies.contains(&i)) || t.stages.kept.bodies.contains(&i) {
            if open.is_some_and(|o| o.row.watch.bodies_are_proof()) || self.is_of_the_choir(i) || self.focused_elsewhere(i) {
                0.0
            } else if self.sweeping() || self.grazes_a_headstone(i) {
                if self.is_headstone(i) { t.stages.tune.grave_splash_mult } else { t.tune.body_splash_mult }
            } else {
                1.0
            }
        } else {
            1.0
        };
        mult * rage * known
    }

    /// A Focus held on something else grinds a body down unasked.
    fn focused_elsewhere(&self, body: usize) -> bool {
        let Some(f) = self.active_actor.map(|a| &self.fighters[a]).filter(|f| f.focus_max > 0) else {
            return false;
        };
        let on = Some(&self.fighters[body].combatant_id);
        let kind = self.active_skill.as_deref().map(|k| k.rsplit(':').next().unwrap_or(k));
        !f.foci.iter().any(|x| Some(x.kind.as_str()) == kind && x.target_id.as_ref() == on)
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

    /// Whether what this turn does to the boss forces the jaws.
    fn trial_braced(&self) -> bool {
        self.trial.as_ref().is_some_and(|t| {
            t.open.as_ref().is_some_and(|o| {
                o.row.watch == Watch::Brace
                    && o.mark.is_some_and(|m| t.stance.contains(&m) && self.active_actor != Some(m))
            })
        })
    }

    pub(super) fn trial_note_hurt(&mut self, i: usize, hp_loss: i32) {
        let ty = self.last_damage_type;
        let open = self.trial.as_mut().and_then(|t| t.open.as_mut());
        if let Some(r) = open.and_then(|o| o.roads.iter_mut().find(|r| r.0 == i)) {
            r.2 = ty.or(r.2);
        }
        let braced = self.trial_braced();
        if let Some((o, _)) = self.opened_by(i).filter(|_| braced) {
            o.done += f64::from(hp_loss);
        }
    }

    /// Once per actor per tick: one turn of a Psyker's Foci can knock several times.
    pub(super) fn trial_note_knock(&mut self, i: usize) {
        let by = Some((self.tick_count, self.active_actor));
        let braced = self.trial_braced();
        if let Some((o, tune)) = self.opened_by(i).filter(|_| braced) {
            if o.last_knock != by {
                o.last_knock = by;
                o.done += o.need * tune.knock_break_share;
            }
        }
    }

    /// `order` is `None` for timeout, frenzy or confusion: neither answers nor offends.
    pub(super) fn trial_note_turn(&mut self, i: usize, order: Option<Order>, res: &mut Resolution) {
        if self.fighters[i].kind != CombatantKind::Player {
            return;
        }
        self.note_again(i, order.as_ref(), res);
        self.wake_the_struck(i, order.as_ref().and_then(|o| self.idx(o.target?)), res);
        if let Some(order) = &order {
            self.quiet_the_choir(i, order);
            let burst = self.heats_the_boiler(i, order);
            res.effects.extend(burst);
            let cut = self.cuts_a_growth(i, order);
            res.effects.extend(cut);
        }
        let guards = order.as_ref().is_some_and(|o| o.action == BattleActionKind::Defend);
        let Some(t) = self.trial.as_mut() else { return };
        let boss = t.boss;
        let guarded = t.stance.contains(&i);
        if guards {
            t.stance.insert(i);
        } else if !res.auto {
            // A timeout leaves a hero as it stood.
            t.stance.remove(&i);
        }
        let (Some(order), Some(o)) = (order, t.open.as_ref()) else { return };
        let (watch, turns_at, mark, bare) = (o.row.watch, o.turns_at, o.mark, o.bare);
        let boss_id = self.fighters[boss].combatant_id.clone();
        let psyker = self.fighters[i].focus_max > 0;
        let landed = res.effects.iter().any(|e| {
            e.kind == EffectKind::Damage && e.target_id == boss_id && e.status.as_deref() != Some("dodge")
        });
        let strikes = order.strikes(psyker, &boss_id);
        let early = self.tick_count < turns_at;
        let alone = !self.others_can_answer(i);
        let aimed = order.aim(psyker).and_then(|id| self.idx(id));
        let body = aimed.filter(|b| self.opened().is_some_and(|o| o.bodies.contains(b)));

        let tune = self.trial.as_ref().map(|t| t.tune.clone());
        let Some(tune) = tune else { return };
        let (mut hurts, mut vented) = (0.0, false);
        let braced = self.trial_braced();
        let kind = order.kind(psyker);
        let repeats = self.opened().is_some_and(|o| o.last.get(&i) == Some(&kind));
        self.sweetness_goes(i, kind);
        self.he_sees_it(i, kind);
        let done = match watch {
            Watch::Signals | Watch::Express if guards && mark == Some(i) => 1.0,
            Watch::Signals if guards => -self.opened().map_or(0.0, |o| o.done),
            Watch::Express if guards => self.opened().map_or(0.0, |o| -(o.done % (o.need / 2.0).max(1.0))),
            Watch::Seed | Watch::Undying | Watch::Bill | Watch::Overdue | Watch::Replays => 0.0,
            Watch::Dishes => {
                let more = match body {
                    Some(dish) => self.takes_a_dish(i, dish),
                    None if guards => self.sends_it_back(i),
                    None => Vec::new(),
                };
                res.effects.extend(more);
                0.0
            }
            Watch::Mimic => {
                let more = self.does_as_he_does(i, kind);
                res.effects.extend(more);
                0.0
            }
            Watch::ColdStart if body.is_some_and(|b| self.struck_a_part(b)) => 1.0,
            Watch::ColdStart => {
                hurts = body.and(self.trial.as_ref()).map_or(0.0, |t| t.stages.tune.cold_shock);
                0.0
            }
            Watch::Body if body.is_some() => {
                let more = self.strikes_the_cogwright();
                res.effects.extend(more);
                0.0
            }
            Watch::Pods => {
                let (pods, able) = (self.opened().map_or(1, |o| o.bodies.len()), self.able().len());
                let short = pods as f64 / able.clamp(1, pods.max(1)) as f64;
                let grows = self.tick_count + (tune.pod_ticks as f64 * short * self.pods_mult) as u64;
                if let (Some(pod), Some((o, _))) = (body, self.opened_by(boss)) {
                    o.plates.retain(|(p, _)| *p != pod);
                    o.plates.push((pod, grows));
                }
                0.0
            }
            Watch::Feed if landed && strikes => {
                let now = self.tick_count;
                self.opened_by(boss).into_iter().for_each(|(o, _)| o.fed_at = now);
                1.0
            }
            Watch::Echo => {
                hurts = if repeats { tune.echo_hit } else { 0.0 };
                0.0
            }
            Watch::Brace if braced && landed && strikes => {
                let dealt: i32 = res
                    .effects
                    .iter()
                    .filter(|e| e.kind == EffectKind::Damage && e.target_id == boss_id)
                    .filter_map(|e| e.amount)
                    .sum();
                let others = self.able().into_iter().filter(|h| Some(*h) != mark).count().max(1);
                let blows = f64::from(tune.brace_blows_per_hero) * others as f64;
                let least = self.opened().map_or(0.0, |o| o.need) / blows.max(1.0);
                (least - f64::from(dealt)).max(0.0)
            }
            Watch::Passed if mark == Some(i) && (guards || landed && strikes) => {
                if !guards {
                    hurts = self.trial.as_ref().map_or(0.0, |t| t.stages.tune.fire_returns);
                    self.throws_a_cinder(boss);
                }
                self.passes_it_on(i, !guards);
                0.0
            }
            Watch::Inhale if landed && strikes => {
                vented = self.struck_as_it_draws();
                f64::from(vented)
            }
            Watch::Both if landed && strikes && mark == Some(i) => f64::from(!self.burns_with_few() || guarded),
            Watch::Both if landed && strikes => {
                hurts = self.trial.as_ref().map_or(0.0, |t| t.stages.tune.both_burn);
                0.0
            }
            Watch::Reach if landed && strikes => {
                hurts = self.struck_at_a_reach();
                0.0
            }
            Watch::Plates | Watch::Patched if landed && strikes && guarded => {
                let drops = self.tick_count + tune.plate_ticks;
                if let Some((o, _)) = self.opened_by(boss) {
                    if !alone {
                        o.plates.retain(|(who, _)| *who != i);
                    }
                    o.plates.push((i, drops));
                }
                0.0
            }
            Watch::Plates | Watch::Patched => {
                hurts = if landed && strikes { tune.plate_bounce } else { 0.0 };
                0.0
            }
            Watch::Wake | Watch::Duet => f64::from(guards && alone && mark == Some(i)),
            Watch::Brace if guards && alone && mark == Some(i) => {
                self.opened().map_or(0.0, |o| o.need) / f64::from(tune.lone_braces.max(1))
            }
            Watch::Bare if body.is_some() && body == bare => 1.0,
            Watch::Bare => {
                hurts = if body.is_some() { tune.scale_burn } else { 0.0 };
                0.0
            }
            Watch::Among if body.is_some() && body == bare => 1.0,
            Watch::Among => {
                hurts = if order.aims(psyker) { self.bitten_back() } else { 0.0 };
                0.0
            }
            Watch::Marked => f64::from(guards && mark == Some(i)),
            Watch::Wavers => f64::from(guards && mark == Some(i) && !early),
            Watch::Hands => {
                self.answer_a_hand(boss, i, guards, landed && strikes);
                0.0
            }
            Watch::Chained if landed && strikes => {
                let (done, snags) = self.pull(i, guarded);
                hurts = snags;
                done
            }
            Watch::Wings if landed && strikes => self.opened().map_or(0.0, |o| self.strike_the_heart(o, i, guarded)),
            Watch::Sinks => f64::from(landed && strikes && self.at_the_bottom(i)),
            Watch::Burrows => f64::from(body.is_some() && self.opened().is_some_and(|o| o.dig.place == body)),
            Watch::Guards => f64::from(guards),
            Watch::Timing => f64::from(landed && strikes && !early && guarded),
            Watch::Brace
            | Watch::Body
            | Watch::RefrainStrikes
            | Watch::Silence
            | Watch::Signals
            | Watch::Express
            | Watch::Feed
            | Watch::Homeward
            | Watch::Homecoming
            | Watch::Chained
            | Watch::Wings
            | Watch::Haunted
            | Watch::Prey
            | Watch::Kneels
            | Watch::Collects
            | Watch::Poles
            | Watch::Spikes
            | Watch::Holds
            | Watch::Reach
            | Watch::Verse
            | Watch::Passed
            | Watch::Both
            | Watch::Under
            | Watch::Inhale
            | Watch::Volley => 0.0,
        };
        let offends = match watch {
            Watch::RefrainStrikes => strikes,
            Watch::Silence => order.sounds(psyker),
            Watch::Timing => early && strikes,
            Watch::Wings => strikes && self.opened().is_some_and(|o| !o.tie.opened && o.mark != Some(i)),
            Watch::Echo => repeats,
            Watch::Both => landed && strikes && mark != Some(i),
            Watch::Inhale => landed && strikes && !vented,
            _ => false,
        };
        if watch == Watch::Silence && offends {
            self.heard(i);
        }
        if offends {
            self.throws_a_cinder(boss);
        }
        let next = (matches!(watch, Watch::Bare | Watch::Among) && done > 0.0).then(|| self.another_bare()).flatten();
        if let Some((o, _)) = self.opened_by(boss) {
            o.done += done;
            let first = o.last.insert(i, kind).is_none();
            o.bare = next.or(o.bare);
            if offends {
                *o.offences.entry(i).or_default() += 1;
            }
            let counts = match watch {
                Watch::RefrainStrikes => guards || order.sounds(psyker),
                Watch::Feed => o.done - done >= o.need,
                Watch::Echo => guards || !first,
                _ => false,
            };
            if counts {
                *o.braced.entry(i).or_default() |= guards;
            }
        }
        self.swings_at_the_pull(i, guards, landed && strikes);
        if watch == Watch::Brace && braced && landed && strikes {
            res.effects.extend(self.shake_the_mane(boss));
        }
        self.pass_lights();
        if hurts > 0.0 {
            res.effects.extend(self.trial_hit(i, hurts));
        }
        if watch == Watch::Among && done > 0.0 {
            res.effects.extend(self.found_out(boss));
        }
    }

    /// Never the one that is bare now.
    pub(super) fn another_bare(&mut self) -> Option<usize> {
        let o = self.opened()?;
        let from: Vec<usize> = o.bodies.iter().copied().filter(|b| Some(*b) != o.bare).collect();
        self.one_of(&from)
    }

    pub(super) fn one_of(&mut self, from: &[usize]) -> Option<usize> {
        let n = (self.next_rand_unit() * from.len() as f64) as usize;
        from.get(n.min(from.len().saturating_sub(1))).copied()
    }

    /// Lost in a `Wake` song: its turns are spent swaying while anybody else could wake it.
    pub(super) fn trial_taken(&self, i: usize) -> bool {
        self.opened().is_some_and(|o| o.row.watch.takes_a_hero() && o.mark == Some(i))
            && self.others_can_answer(i)
    }

    /// The turn of a hero set on their friends, or `None` for one that only sways.
    pub(super) fn trial_turned(&mut self, i: usize) -> Option<Resolution> {
        let share = self.trial.as_ref()?.tune.turned_hit;
        self.opened().filter(|o| o.row.turns_the_taken())?;
        let others: Vec<usize> = self.able().into_iter().filter(|h| *h != i).collect();
        let friend = self.one_of(&others)?;
        let mut res = self.skipped_turn(i, "taken");
        res.action = BattleActionKind::Attack;
        res.effects.extend(self.trial_hit(friend, share));
        self.last_damage_type = Some(self.fighters[i].basic_attack_type);
        Some(res)
    }

    /// A Psyker has no plain blow, so an offensive Focus sent at the taken hero is one.
    pub(super) fn trial_wakes(&self, i: usize, order: &Order) -> Option<usize> {
        let mark = self.opened().filter(|o| o.row.watch.takes_a_hero())?.mark?;
        let aim = order.aim(self.fighters[i].focus_max > 0)?;
        (mark != i && self.idx(aim) == Some(mark)).then_some(mark)
    }

    /// Fixed and past every multiplier, so it can never fell or fade a friend.
    pub(super) fn trial_wake(&mut self, mark: usize) -> Vec<ResolvedEffect> {
        let share = self.trial.as_ref().map_or(0.0, |t| t.tune.wake_hit);
        let raw = self.scaled_to(mark, share);
        if let Some(o) = self.trial.as_mut().and_then(|t| t.open.as_mut()) {
            o.done = o.need;
        }
        let f = &mut self.fighters[mark];
        let hp_loss = raw.min(f.hp - 1).max(0);
        f.hp -= hp_loss;
        f.damage_taken += hp_loss;
        vec![ResolvedEffect {
            target_id: f.combatant_id.clone(),
            kind: EffectKind::Damage,
            amount: Some(hp_loss),
            status: None,
            hp_after: f.hp,
            modifier_flag: None,
        }]
    }

    pub(crate) fn able(&self) -> Vec<usize> {
        (0..self.fighters.len()).filter(|i| self.can_answer(*i)).collect()
    }

    pub(super) fn others_can_answer(&self, i: usize) -> bool {
        self.able().into_iter().any(|o| o != i)
    }

    /// `(have, want)`. Never more than the heroes able to act now could give.
    fn plates_up(&self, o: &Open, tune: &BossTrials) -> (usize, usize) {
        let have = o.plates.iter().filter(|(_, drops)| *drops > self.tick_count).count();
        let heroes = self.able().len().clamp(1, o.heroes);
        let want = if heroes == 1 { tune.lone_plates } else { heroes };
        (have, if o.row.watch == Watch::Patched { want.min(self.plates_worn()) } else { want })
    }

    fn blows_wanted(&self, o: &Open, tune: &BossTrials, heroes: usize) -> f64 {
        match o.row.watch {
            Watch::Bare | Watch::Among => (heroes * tune.scale_blows_per_hero).max(tune.scale_blows_min) as f64,
            Watch::Sinks => self.deep_blows(heroes),
            _ => o.need,
        }
    }

    pub(super) fn can_answer(&self, i: usize) -> bool {
        let f = &self.fighters[i];
        f.kind == CombatantKind::Player
            && f.alive
            && f.fade.is_none()
            && !f.away
            && f.spored == 0
            && !["paralyzed", "frenzied", "confused"].iter().any(|s| self.has(i, s))
    }

    /// From the last stage the boss has reached.
    fn trial_due(&self, boss: usize) -> Option<&'static Trial> {
        let t = self.trial.as_ref().filter(|t| t.boss == boss)?;
        if t.open.is_none() && self.will_not_stay_down() && self.at_its_least(boss) {
            return t.rows.iter().find(|r| r.watch == Watch::Undying).copied();
        }
        let condition = self.fighters[boss].condition();
        if t.open.is_some()
            || self.tick_count < t.next_at.max(t.stages.turning_until)
            || self.tick_count >= t.tune.rage_after_ticks
            || (condition == Some(Condition::Extremis) && t.stages.now().is_none())
        {
            return None;
        }
        if let Some((n, gone)) = t.stages.now() {
            let again = |r: &Trial| t.stages.has_got_up() && matches!(r.watch, Watch::Echo | Watch::Replays);
            let rows: Vec<_> = t.rows.iter().filter(|r| (r.opens == Opens::Stage(n) || again(r)) && r.watch != Watch::Undying).copied().collect();
            return rows.get(gone % rows.len().max(1)).copied().filter(|r| !self.is_dark_for(r));
        }
        let stage = if condition >= Some(Condition::Injured) && t.rows.iter().any(|r| r.opens == Opens::AtInjured) {
            Opens::AtInjured
        } else {
            Opens::Every
        };
        let rows: Vec<_> = t.rows.iter().filter(|r| r.opens == stage).copied().collect();
        rows.get(t.opened % rows.len().max(1)).copied()
    }

    /// Spends the boss's turn. `Err` when nothing opened.
    pub(super) fn begin_trial(
        &mut self,
        boss: usize,
        events: &mut Vec<Event>,
    ) -> Result<Option<Resolution>, ()> {
        let row = self.trial_due(boss).ok_or(())?;
        let able = self.able();
        if able.is_empty() {
            return Err(());
        }
        let t = self.trial.as_ref().ok_or(())?;
        let (tune, last_mark) = (t.tune.clone(), t.last_mark);
        let t_stages = t.stages.tune.clone();
        let template = t.body.clone();
        if row.bodies.is_some() && template.is_none() {
            return Err(());
        }

        if row.watch == Watch::Homecoming {
            self.take_form(boss, Some(meld_proto::abilities::Form::Heap), events);
        }
        let honored = self.guests_of_honor(&able).filter(|_| row.watch == Watch::Marked);
        let mark = row.names_a_hero().then(|| {
            if let Some(from) = &honored {
                return self.one_of(from);
            }
            let fresh: Vec<usize> =
                able.iter().copied().filter(|i| Some(*i) != last_mark).collect();
            self.one_of(if fresh.is_empty() { &able } else { &fresh })
        });
        let mark = mark.flatten();
        let bodies = match (row.bodies, template) {
            (Some(b), Some(f)) if trials::buries(&self.fighters[boss].boss_kind) => self.open_graves(boss, row, b, &f),
            (Some(b), Some(f)) if trials::preaches(&self.fighters[boss].boss_kind) => self.call_the_flock(boss, b, &f),
            (Some(_), Some(_)) if row.watch == Watch::Dishes => self.lays_it_out(boss, &able),
            (Some(b), Some(f)) if row.watch == Watch::Holds => self.call_the_drowned(boss, b, &f, able.len()),
            (Some(b), Some(mut f)) => {
                if b.name == trials::COGWRIGHT {
                    f.max_hp = ((f64::from(f.max_hp) * self.cogwright_mult).round() as i32).max(1);
                }
                let share = match row.watch {
                    Watch::Homeward => tune.homeward_hp_mult,
                    Watch::Homecoming => tune.homecoming_hp_mult,
                    _ => 1.0,
                };
                f.max_hp = ((f64::from(f.max_hp) * share).round() as i32).max(1);
                f.hp = f.max_hp;
                if b.name == trials::COGWRIGHT {
                    self.he_sets_to_work();
                    self.summon(boss, b, &f)
                } else if b.name == trials::VATMOTHER {
                    self.brings_the_vatmother(boss)
                } else if matches!(self.builds(), Some(trials::Built::Growth | trials::Built::Past)) {
                    self.summon(boss, b, &f)
                } else { self.gather(boss, b, &f) }
            }
            _ => Vec::new(),
        };
        let (bodies, current) = if row.watch == Watch::ColdStart { self.goes_cold(boss, able.len()) } else { (bodies, Default::default()) };
        let bodies = if row.watch == Watch::Undying { self.all_of_it_flowers(able.len()) } else { bodies };
        self.plants_a_seed();
        let bare = if matches!(row.watch, Watch::Bare | Watch::Among) { self.one_of(&bodies) } else { bodies.first().copied().filter(|_| row.watch == Watch::Undying) };
        let heroes = able.len() as f64;
        let bodies_called = bodies.len();
        let window = match row.watch {
            Watch::Marked => tune.marked_window_ticks,
            Watch::Plates | Watch::Patched => tune.plates_window_ticks,
            Watch::Reach => (t_stages.reach_rest_ticks + t_stages.lone_reach_ticks) * (t_stages.reaches as u64 + 1),
            Watch::Wake | Watch::Duet => tune.wake_window_ticks,
            Watch::Verse => t_stages.verse_ticks,
            Watch::Passed => t_stages.fire_first_ticks * 2,
            Watch::Both => t_stages.both_ticks,
            Watch::Under | Watch::Inhale => t_stages.worm_ticks,
            Watch::RefrainStrikes | Watch::Silence => tune.refrain_window_ticks,
            Watch::Timing => tune.fold_ticks + tune.crack_ticks,
            Watch::Signals => tune.signals_window_ticks,
            Watch::Express => t_stages.express_ticks,
            Watch::ColdStart => t_stages.cold_first_ticks + t_stages.lone_spark_ticks,
            Watch::Pods => tune.pods_window_ticks,
            Watch::Seed => t_stages.seed_first_ticks + t_stages.seed_every_ticks * u64::from(t_stages.seed_bites),
            Watch::Undying => self.the_last_opens_at().map_or(0, |at| at - self.tick_count) + 1,
            Watch::Body if row.bodies.is_some_and(|b| b.name == trials::VATMOTHER) => if able.len() == 1 { t_stages.lone_vat_window_ticks } else { t_stages.vat_window_ticks },
            Watch::Feed => tune.feed_window_ticks,
            Watch::Dishes if able.len() == 1 => t_stages.lone_dishes_ticks,
            Watch::Dishes => t_stages.dishes_ticks,
            Watch::Echo => tune.echo_window_ticks,
            Watch::Homeward => {
                tune.homeward_first_ticks + tune.homeward_gap_ticks * bodies.len().saturating_sub(1) as u64
            }
            Watch::Homecoming => tune.homecoming_ticks,
            Watch::Wavers => t_stages.waver_after_ticks + t_stages.waver_window_ticks,
            Watch::Hands => t_stages.hands_window_ticks,
            Watch::Chained => t_stages.chain_window_ticks,
            Watch::Wings => t_stages.wings_window_ticks,
            Watch::Haunted => t_stages.haunted_window_ticks,
            Watch::Kneels => t_stages.kneel_window_ticks,
            Watch::Sinks => t_stages.air_ticks,
            Watch::Burrows => t_stages.rises as u64 * (t_stages.rise_quiet_ticks + t_stages.lone_rise_stirs_ticks),
            Watch::Prey => t_stages.bite_first_ticks * 2,
            Watch::Body if row.bodies.is_some_and(|b| b.name == trials::COGWRIGHT) => t_stages.mender_ticks,
            Watch::Body if self.builds().is_some() => tune.window_ticks * bodies.len().max(able.len()) as u64 / able.len() as u64,
            _ => tune.window_ticks,
        };
        let window = if row.quick { (window as f64 * tune.quick_mult).round() as u64 } else { window };
        let tie = self.tie(row.watch, boss, &able);
        let hands = self.point(row, &able, mark, &t_stages);
        let dig = self.dig(row.watch);
        let bowl = self.pour(row.watch, &able);
        let (pull, throws) = (self.draw_together(row.watch, &able), self.bristle(row.watch, &able));
        let grip = self.take_hold(row.watch, &able, &bodies);
        let deep_water = self.go_under(row.watch);
        let (mark, window) = match row.watch {
            Watch::Mimic => (None, self.takes_the_lead(able.len())),
            Watch::Bill => self.reads_it_out(&able),
            Watch::Overdue => (None, self.struck_a_while_ago(&able)),
            Watch::Replays => (None, self.the_hours_light(able.len())),
            Watch::Holds => (None, t_stages.held_ticks + 1),
            Watch::Poles => (pull.ends.first().copied(), t_stages.poles_ticks + t_stages.poles_again_ticks * u64::from(t_stages.poles_bounces) + 1),
            Watch::Spikes => (throws.shots.first().copied(), t_stages.spikes_first_ticks + t_stages.spikes_gap_ticks * throws.of as u64 + 1),
            Watch::Collects => (None, (bowl.at - bowl.from) * bowl.reaches.len().max(1) as u64 + 1),
            Watch::Volley => (hands.shots.first().copied(), t_stages.volley_first_ticks * hands.shots.len() as u64),
            _ => (mark, window),
        };
        let lights = match row.watch {
            Watch::Signals => self.lights(&able, &tune),
            Watch::Express => self.lit_twice(&able, &tune),
            _ => Vec::new(),
        };
        let mark = lights.first().copied().or(mark);
        let now = self.tick_count;
        let gap = if row.watch == Watch::Homeward { tune.homeward_gap_ticks } else { 0 };
        let roads = if row.watch.goes_home() {
            bodies.iter().rev().enumerate().map(|(n, b)| (*b, now + window - gap * n as u64, None)).rev().collect()
        } else {
            Vec::new()
        };
        let seen = if row.watch == Watch::Echo { self.take_foreseen(&able) } else { HashMap::new() };
        let mut open = Open {
            row,
            began_at: now,
            ends_at: now + window,
            turns_at: now
                + match row.watch {
                    Watch::Wavers => t_stages.waver_after_ticks,
                    Watch::Among => t_stages.eyes_move_ticks,
                    Watch::Prey => t_stages.bite_first_ticks,
                    Watch::Reach => t_stages.reach_first_ticks,
                    Watch::ColdStart => t_stages.cold_first_ticks,
                    Watch::Body if self.builds() == Some(trials::Built::Growth) => t_stages.vat_ticks,
                    Watch::Seed => t_stages.seed_first_ticks,
                    Watch::Body => t_stages.mend_ticks,
                    _ => tune.fold_ticks,
                },
            mark,
            bodies,
            bare,
            plates: Vec::new(),
            roads,
            got_home: 0,
            fed_at: now,
            last: seen,
            heroes: able.len(),
            need: match row.watch {
                Watch::Brace => (f64::from(self.fighters[boss].max_hp) * tune.brace_hp_share).max(1.0),
                Watch::Guards => heroes,
                Watch::Timing => (heroes * tune.crack_blows_per_hero).ceil(),
                Watch::Signals | Watch::Express => lights.len() as f64,
                Watch::ColdStart => current.blows_wanted(),
                Watch::Pods | Watch::Undying => bodies_called as f64,
                Watch::Volley => hands.shots.len() as f64,
                Watch::Chained => Battle::chain_needs(&tie.ends, boss, &t_stages),
                Watch::Wings => t_stages.heart_blows as f64,
                Watch::Both => t_stages.both_blows as f64,
                Watch::Inhale if able.len() == 1 => t_stages.lone_vents as f64,
                Watch::Inhale => t_stages.vents as f64,
                Watch::Feed => (able.len() * tune.feed_blows_per_hero).max(tune.feed_least) as f64,
                _ => 1.0,
            },
            lights,
            done: 0.0,
            offences: HashMap::new(),
            braced: BTreeMap::new(),
            last_knock: None,
            hands,
            tie,
            dig,
            hunt: gloam::Hunt::begin(now),
            bowl,
            pull,
            throws,
            grip,
            deep_water,
            reach: scrap::Reach::begin(now),
            fire: cinders::Fire::begin(now, t_stages.fire_first_ticks),
            dive: worm::Dive::default(),
            draw: worm::Draw::default(),
            current,
        };
        open.need = self.blows_wanted(&open, &tune, able.len());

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
            t.opened += 1;
            t.stages.moves += 1;
            t.stages.storm.broken = false;
            t.open = Some(open);
        }
        effects.extend(self.pull_metal(boss));
        let kept = self.boss_tempo().map_or(0.0, |_| self.trial.as_ref().map_or(0.0, |t| t.tune.opens_charged));
        self.reset_gauge(boss);
        self.fighters[boss].gauge = kept;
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

    /// The heroes the lights stand on, in turn.
    fn lights(&mut self, able: &[usize], tune: &BossTrials) -> Vec<usize> {
        if let [alone] = able {
            return vec![*alone; tune.lone_signals];
        }
        let mut left = able.to_vec();
        let mut out = Vec::new();
        while out.len() < tune.signals_max {
            let Some(next) = self.one_of(&left) else { break };
            left.retain(|h| *h != next);
            out.push(next);
        }
        out
    }

    /// Nobody twice running, where there is anybody else.
    fn lit_twice(&mut self, able: &[usize], tune: &BossTrials) -> Vec<usize> {
        let first = self.lights(able, tune);
        let mut again = self.lights(able, tune);
        if again.len() > 1 && first.last() == again.first() {
            again.rotate_left(1);
        }
        first.into_iter().chain(again).collect()
    }

    /// A light on a hero who cannot answer passes on by itself, but for the last of them: it
    /// goes to somebody who can, or a party could get through by falling.
    fn pass_lights(&mut self) {
        let Some(o) = self.opened().filter(|o| matches!(o.row.watch, Watch::Signals | Watch::Express)) else { return };
        let mut at = o.done as usize;
        let last = o.lights.len().saturating_sub(1);
        while at < last && !self.can_answer(o.lights[at]) {
            at += 1;
        }
        let stuck = at == last && !self.can_answer(o.lights[at]);
        let heir = stuck.then(|| self.able().first().copied()).flatten();
        let mark = heir.or_else(|| o.lights.get(at).copied());
        if let Some(o) = self.trial.as_mut().and_then(|t| t.open.as_mut()) {
            if let Some(h) = heir {
                o.lights[at] = h;
            }
            (o.done, o.mark) = (at as f64, mark);
        }
    }

    fn pods_down(&self, o: &Open) -> usize {
        o.plates.iter().filter(|(_, grows)| *grows > self.tick_count).count()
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
                target_id: o.mark.map(|m| self.fighters[m].combatant_id.clone()),
            },
        })
    }

    pub(super) fn summon(&mut self, boss: usize, kind: trials::Bodies, template: &Fighter) -> Vec<usize> {
        let boss_id = self.fighters[boss].combatant_id.clone();
        let group = self.next_group_id();
        let first = self.fighters.len();
        let from = self.trial.as_ref().map_or(0, |t| t.summoned);
        let new = (from..from + kind.count)
            .map(|n| {
                let mut f = template.clone();
                f.combatant_id = format!("{boss_id}-body-{n}");
                f.group_id = Some(group);
                if !kind.acts {
                    (f.atk, f.speed_stat) = (0, 0);
                }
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
            matches!(o.row.missed, Missed::GripsTheMarked | Missed::CrushesTheMarked).then_some((o.mark?, tune.grip_bite))
        });
        if let Some((hero, share)) = held {
            let effects = self.trial_hit(hero, share);
            let res = self.trial_words(boss, None, effects);
            events.push(Event::Resolved(res));
        }
    }

    /// Called as each turn and tick ends.
    pub(super) fn settle_trial(&mut self, events: &mut Vec<Event>) {
        self.pass_lights();
        self.the_choir_comes_in();
        self.the_works_start();
        self.mind_the_lamp();
        self.the_cogwright_mends(events);
        self.the_current_runs(events);
        self.what_died_sprouts();
        self.nothing_goes_to_waste(events);
        self.the_seed_bites(events);
        self.they_open_in_turn(events);
        self.clears_away();
        self.the_lead_moves_on();
        self.the_bill_is_read(events);
        self.the_hours_run_out(events);
        self.it_comes_round(events);
        self.the_choir_breathes_in();
        self.come_home(events);
        self.move_the_finger(events);
        self.loose_the_thorns(events);
        self.open_the_wings(events);
        self.slip_away();
        self.lunge(events);
        self.reach_out(events);
        self.the_fire_burns(events);
        self.the_floor_swells(events);
        self.the_fire_climbs();
        self.grieve();
        self.rain_falls(events);
        self.lay_to_rest(events);
        self.stir_the_graves(events);
        self.thin_the_flock(events);
        self.pass_the_bowl(events);
        self.they_meet(events);
        self.let_fly(events);
        self.the_water_moves();
        self.pull_under(events);
        self.sink_or_float();
        self.hold_the_stage();
        self.open_the_stage();
        self.turn_the_stage(events);
        self.she_falls(events);
        let Some(t) = self.trial.as_ref() else { return };
        let boss = t.boss;
        let Some(o) = t.open.as_ref() else { return };
        if self.ended {
            return;
        }
        let row = o.row;
        let gorged = row.watch == Watch::Feed && o.done > o.need;
        let none_left = row.watch.goes_home() && o.roads.iter().all(|r| !self.crawls(r.0));
        let spent = row.watch == Watch::Volley && o.hands.shots.is_empty();
        let burrows = row.watch == Watch::Burrows;
        let (dug, driven_out) = if burrows { self.dug_out(o) } else { (false, false) };
        let (withered, opens) = self.the_seed_is_done();
        let drained = row.watch == Watch::Collects && o.bowl.reaches.is_empty();
        let (clear, something_opened) = self.the_floor_is_clear();
        let thrown = row.watch == Watch::Spikes && o.throws.shots.is_empty();
        let let_go = row.watch == Watch::Holds && o.grip.of.is_empty();
        let finished = self.he_has_finished(o).or_else(|| self.time_is_up(o));
        let over = finished.is_some() || let_go || thrown || o.pull.met.is_some() || gorged || none_left || spent || dug || drained || o.hunt.over || o.reach.over(&t.stages.tune) || o.fire.over(&t.stages.tune) || o.dive.over || self.she_starts(o) || withered || opens || clear || self.tick_count >= o.ends_at;
        // A fading hero may never get another turn. With nobody else up, one of them must answer.
        let here = |f: &&Fighter| f.kind == CombatantKind::Player && f.alive && !f.away;
        let up = self.fighters.iter().filter(here).filter(|f| f.fade.is_none()).count();
        let up = up.max(self.fighters.iter().filter(here).count().min(1));
        let standing = up as f64;
        let exposed: Vec<usize> =
            o.braced.iter().filter(|(i, held)| !**held && self.can_answer(**i)).map(|(i, _)| *i).collect();
        let answered = match row.watch {
            Watch::Plates => {
                let (have, want) = self.plates_up(o, &t.tune);
                have >= want
            }
            Watch::Patched => {
                let (have, want) = self.plates_up(o, &t.tune);
                have >= want && self.tick_count >= o.began_at + t.stages.tune.breath_ticks
            }
            Watch::Reach => o.reach.over(&t.stages.tune) && o.reach.lost == 0,
            Watch::Marked | Watch::Wake | Watch::Duet | Watch::Brace => o.done >= o.need,
            Watch::Passed => o.fire.over(&t.stages.tune) && o.fire.clean(),
            Watch::Both => o.done >= self.both_wants(o),
            Watch::Under => o.dive.over && o.dive.held,
            Watch::Inhale => {
                let able = self.able();
                o.done >= o.need + f64::from(o.offended()) || over && !able.is_empty() && able.iter().all(|i| t.stance.contains(i))
            }
            Watch::Verse => over && self.singing().is_empty(),
            // Capped at what the standing heroes could give.
            Watch::Prey => o.hunt.over && !o.hunt.lost && o.hunt.missed == 0,
            Watch::Bare | Watch::Among | Watch::Sinks => o.done >= o.need.min(self.blows_wanted(o, &t.tune, up)),
            Watch::Guards => o.done >= o.need.min(standing),
            Watch::Signals | Watch::Express => o.done >= o.need,
            Watch::ColdStart => self.kept().is_empty(),
            Watch::Seed => withered,
            Watch::Dishes | Watch::Mimic | Watch::Bill | Watch::Overdue | Watch::Replays => finished == Some(true),
            Watch::Undying => clear && !something_opened,
            Watch::Wavers => {
                let held = o.heroes > 1 && o.mark.is_some_and(|m| t.stance.contains(&m));
                o.done >= o.need || (o.hands.moved && held)
            }
            Watch::Hands => self.hands_unanswered(o).is_empty(),
            Watch::Chained => o.done >= o.need,
            Watch::Wings => o.tie.opened && o.done >= o.need.min((standing * t.stages.tune.wings_blows_per_hero).ceil().max(1.0)),
            Watch::Volley => spent && o.hands.missed == 0 && !o.hands.wasted,
            Watch::Pods => self.pods_down(o) >= o.bodies.len(),
            Watch::Feed => o.done == o.need && exposed.is_empty() && self.tick_count >= o.fed_at + t.tune.feed_rest_ticks,
            Watch::Burrows => driven_out,
            Watch::Kneels => !o.bodies.iter().any(|b| self.kneels(*b)),
            Watch::Collects => drained && o.bowl.drank == 0,
            Watch::Poles => o.pull.met == Some(true),
            Watch::Spikes => thrown && o.throws.landed == 0,
            Watch::Holds => let_go && o.grip.took == 0 && o.grip.guarded,
            Watch::Body | Watch::Haunted => o.bodies.iter().all(|b| {
                let f = &self.fighters[*b];
                !f.alive || f.fade.is_some()
            }),
            Watch::Homeward | Watch::Homecoming => o.got_home == 0 && o.roads.iter().all(|r| !self.crawls(r.0)),
            Watch::RefrainStrikes | Watch::Silence | Watch::Echo => over && o.offences.is_empty() && exposed.is_empty(),
            Watch::Timing => {
                let need = o.need.min((standing * t.tune.crack_blows_per_hero).ceil());
                o.done >= need + o.tighter(&t.tune)
            }
        };
        let void = !self.fighters[boss].alive
            || (self.at_its_least(boss) && row.watch != Watch::Undying && !t.stages.asks_to_the_end())
            || self.is_dark_for(row)
            || self.a_hand_is_lost(o)
            || self.nobody_was_asked(o)
            || (let_go && o.grip.took == 0 && !o.grip.guarded)
            || (self.fighters[boss].condition() == Some(Condition::Extremis) && t.stages.now().is_none())
            || self.fighters[boss].fade.is_some()
            || o.mark.filter(|_| !matches!(row.watch, Watch::Hands | Watch::Volley | Watch::Wings | Watch::Burrows | Watch::Prey | Watch::Poles | Watch::Spikes | Watch::Passed | Watch::Under | Watch::Bill | Watch::Replays)).is_some_and(|m| {
                let f = &self.fighters[m];
                let helpless = match row.watch {
                    Watch::Marked | Watch::Brace | Watch::Wavers => !self.can_answer(m),
                    Watch::Wake | Watch::Duet => f.fade.is_some(),
                    _ => false,
                };
                !f.alive || f.away || helpless
            });
        // A cast in the air lands first, or it would spend the opening an answer buys.
        let casting = self.fighters[boss].channel.is_some();
        if !void && (casting || !(answered || over)) {
            return;
        }
        let Some(t) = self.trial.as_mut() else { return };
        let Some(mut o) = t.open.take() else { return };
        for i in exposed {
            *o.offences.entry(i).or_default() += 1;
        }
        t.next_at = self.tick_count + t.tune.every_ticks;
        if void {
            self.takes_the_rest(&o);
        }
        let stays = trials::buries(&self.fighters[boss].boss_kind);
        let prays = trials::preaches(&self.fighters[boss].boss_kind);
        let fallen = match (stays, answered) {
            _ if prays => if answered { self.prayers_end() } else { Vec::new() },
            (true, true) => self.close_the_graves(),
            (true, false) => Vec::new(),
            (false, _) => {
                let kept = self.kept();
                let mut falls = if self.builds().is_none() { o.bodies.clone() } else if answered && !self.choir() { kept } else { Vec::new() };
                if row.bodies.is_some_and(|b| b.name == trials::COGWRIGHT) || matches!(self.builds(), Some(trials::Built::Growth | trials::Built::Appetite | trials::Built::Past)) {
                    falls.extend(&o.bodies);
                }
                self.bodies_fall(&falls)
            }
        };
        self.leaves_lying(&o, answered || void);
        if !void {
            self.a_shade_stays(row, answered);
        }
        if row.watch == Watch::Overdue {
            self.show_again();
        }
        if answered && row.watch == Watch::Undying {
            let mut effects = vec![self.trial_effect(boss, "trial_answered")];
            effects.extend(fallen);
            effects.extend(self.dies_of_it(boss));
            events.push(Event::Resolved(self.trial_words(boss, Some(row.answered_text.to_string()), effects)));
            self.check_terminal(events);
            return;
        }
        let as_ever = fights_as_he_always_did(&self.fighters[boss].boss_kind);
        let res = if answered && self.fighters[boss].alive {
            self.reset_gauge(boss);
            self.fighters[boss].staggered |= as_ever;
            if let Some(t) = self.trial.as_mut() {
                t.grudge = t.grudge.saturating_sub(1);
                t.stages.grief.of.clear();
                t.stages.storm.broken = true;
                t.stages.kept.plates = 0;
            }
            self.the_choir_stops();
            self.a_ring_cracks();
            self.he_is_full();
            let lies = self.lies_until(&o);
            if let Some(t) = self.trial.as_mut().filter(|_| !as_ever) {
                // A colossus cracked early stays open to the end of its window.
                let owed = if row.watch == Watch::Timing { o.ends_at } else { lies };
                t.cracked_until = owed.max(self.tick_count + t.tune.open_ticks);
                t.next_at = t.cracked_until.max(self.tick_count) + t.tune.every_ticks;
            }
            let mut effects = vec![self.trial_effect(boss, "trial_answered")];
            effects.extend(fallen);
            effects.extend(self.all_falls_out());
            effects.extend(self.water_drains());
            let line = trials::fill(row.answered_text, &self.name_of(o.mark));
            Some(self.trial_words(boss, Some(line), effects))
        } else if void {
            let mut effects = vec![self.trial_effect(boss, "trial_over")];
            effects.extend(fallen);
            Some(self.trial_words(boss, None, effects))
        } else {
            let mut effects = vec![self.trial_effect(boss, "trial_missed")];
            effects.extend(fallen);
            let took = row.watch == Watch::Dishes && !self.snubbed();
            self.stayed_for_it(&o);
            self.ate_too_much(&o);
            effects.extend(self.pay_for(boss, &o));
            effects.extend(self.pull_metal(boss));
            effects.extend(self.poison_washes_out());
            if let Some(t) = self.trial.as_mut() {
                t.grudge = (t.grudge + u32::from(!row.watch.forgives() && !took)).min(t.tune.grudge_max);
                t.next_at = self.tick_count + t.tune.again_ticks;
            }
            let line = trials::fill(row.missed_text, &self.name_of(o.mark));
            Some(self.trial_words(boss, Some(line), effects))
        };
        events.extend(res.map(Event::Resolved));
        self.check_terminal(events);
        self.take_form(boss, None, events);
    }

    /// The boss shrugs off a little more of `ty` for the rest of the fight. Nothing to one with no trials.
    pub fn teach(&mut self, ty: DamageType) {
        let Some(t) = self.trial.as_mut() else { return };
        match t.taught.iter_mut().find(|(was, _)| *was == ty) {
            Some((_, times)) => *times += 1,
            None => t.taught.push((ty, 1)),
        }
        let him = &mut self.fighters[t.boss];
        let was = him.damage_modifiers.get(&ty).copied().unwrap_or(1.0);
        him.damage_modifiers.insert(ty, (was * t.tune.taught_mult).max(t.tune.taught_floor.min(was)));
    }

    fn crawls(&self, body: usize) -> bool {
        self.fighters[body].alive && self.fighters[body].fade.is_none()
    }

    /// The bodies whose time is up are home: each heals the boss and teaches it what hurt it.
    fn come_home(&mut self, events: &mut Vec<Event>) {
        let now = self.tick_count;
        let Some(t) = self.trial.as_mut() else { return };
        let (boss, tune) = (t.boss, t.tune.clone());
        let Some(o) = t.open.as_mut().filter(|o| o.row.watch.goes_home()) else { return };
        let mut due = Vec::new();
        o.roads.retain(|r| {
            let home = r.1 <= now;
            if home {
                due.push((r.0, r.2));
            }
            !home
        });
        due.retain(|(b, _)| self.crawls(*b));
        if due.is_empty() || !self.fighters[boss].alive || self.ended {
            return;
        }
        let mut effects = Vec::new();
        for (body, taught) in due {
            effects.push(self.trial_effect(body, trials::HOME_STATUS));
            effects.extend(self.bodies_fall(&[body]));
            let raw = self.scaled_to(boss, tune.home_heal);
            effects.extend(self.apply_heal(boss, raw));
            if let Some(ty) = taught {
                self.teach(ty);
            }
            if let Some(o) = self.trial.as_mut().and_then(|t| t.open.as_mut()) {
                o.got_home += 1;
            }
        }
        events.push(Event::Resolved(self.trial_words(boss, None, effects)));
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
            &mut tune.wide_hit_guarded,
            &mut tune.crush_hit,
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
            Missed::CrushesTheMarked => {
                o.mark.map_or_else(Vec::new, |i| self.trial_hit(i, tune.crush_hit))
            }
            Missed::HitsAll => {
                if o.row.watch == Watch::Verse {
                    let share = (self.verse_hit() * dearer).min(tune.miss_max);
                    return heroes.into_iter().flat_map(|i| self.trial_hit(i, share)).collect();
                }
                let stance = self.trial.as_ref().map(|t| t.stance.clone()).unwrap_or_default();
                let mut effects = Vec::new();
                for i in heroes {
                    let guarded = stance.contains(&i) || self.fighters[i].defending;
                    let braced = o.row.watch == Watch::Inhale && guarded;
                    let share = if braced { tune.wide_hit_guarded } else { self.worm_hit().unwrap_or(tune.wide_hit) };
                    effects.extend(self.trial_hit(i, share));
                }
                effects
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
            Missed::HungersOrGorges if o.done < o.need => {
                heroes.into_iter().flat_map(|i| self.trial_hit(i, tune.wide_hit)).collect()
            }
            Missed::PaidOnTheWay => Vec::new(),
            Missed::StartsOnWhatIsLeft => {
                let raw = self.scaled_to(boss, if o.row.watch == Watch::Undying { self.rises_with() } else { self.comes_back_with() });
                self.apply_heal(boss, raw)
            }
            Missed::GoesCold => {
                let share = self.trial.as_ref().map_or(0.0, |t| t.stages.tune.dish_hit);
                self.left_to_go_cold((share * dearer).min(tune.miss_max))
            }
            Missed::Drowns => self.drowns(heroes, dearer, tune.miss_max),
            Missed::EachHandPays => self.plant_roses(o),
            Missed::BothEndsPay => {
                let share = self.trial.as_ref().map_or(0.0, |t| t.stages.tune.chain_hit);
                self.chain_hurts(o, (share * dearer).min(tune.miss_max))
            }
            Missed::HealsTheBoss | Missed::HungersOrGorges => {
                let more = if o.row.missed == Missed::HungersOrGorges { self.feast_mult } else { 1.0 };
                let raw = self.scaled_to(boss, tune.missed_heal * more);
                let raw = self.trial_tires(boss, raw);
                self.apply_heal(boss, raw)
            }
        }
    }

    /// Share of max HP: rank and armour do not soften it, a Barrier does.
    pub(super) fn trial_hit(&mut self, hero: usize, share: f64) -> Vec<ResolvedEffect> {
        let raw = self.scaled_to(hero, share).max(self.min_damage);
        self.trial.iter_mut().for_each(|t| t.paying = true);
        let effects = self.apply_damage_reaching(hero, raw, false);
        self.trial.iter_mut().for_each(|t| t.paying = false);
        effects
    }

    /// Whether an open `Echo` has just seen hero `i` strike.
    pub(super) fn echo_minds(&self, i: usize) -> bool {
        self.opened().is_some_and(|o| o.row.watch == Watch::Echo && o.last.get(&i) == Some(&Kind::Blow))
    }

    /// Bodies die with the boss, or the fight would outlive it.
    pub(super) fn trial_boss_fell(&mut self, boss: usize) -> Vec<ResolvedEffect> {
        let mut bodies = self.opened_by(boss).map_or_else(Vec::new, |(o, _)| o.bodies.clone());
        bodies.extend(self.trial.as_ref().filter(|t| t.boss == boss).iter().flat_map(|t| &t.stages.kept.bodies));
        let mut effects = self.bodies_fall(&bodies);
        if self.trial.as_ref().is_some_and(|t| t.boss == boss) {
            effects.extend(self.close_the_graves());
            let grubs = self.hatched();
            effects.extend(self.bodies_fall(&grubs));
            effects.extend(self.flock_falls());
            effects.extend(self.the_table_is_cleared());
            effects.extend(self.all_falls_out());
        }
        effects
    }

    pub(super) fn bodies_fall(&mut self, bodies: &[usize]) -> Vec<ResolvedEffect> {
        let mut effects = Vec::new();
        for &i in bodies {
            effects.extend(self.fall(i));
        }
        effects
    }

    pub(super) fn name_of(&self, hero: Option<usize>) -> String {
        hero.map(|i| self.fighters[i].display_name()).unwrap_or_default()
    }

    pub(super) fn trial_effect(&self, i: usize, status: &str) -> ResolvedEffect {
        ResolvedEffect {
            target_id: self.fighters[i].combatant_id.clone(),
            kind: EffectKind::StatusApplied,
            amount: None,
            status: Some(status.to_string()),
            hp_after: self.fighters[i].hp,
            modifier_flag: None,
        }
    }

    pub(super) fn trial_words(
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
        let fighters = &self.fighters;
        let Some(t) = self.trial.as_mut() else { return };
        t.stance.retain(|i| fighters[*i].alive);
        let Some(t) = self.trial.as_ref() else { return };
        let mut wanted: BTreeMap<usize, Vec<String>> = BTreeMap::new();
        let on_boss = wanted.entry(t.boss).or_default();
        for (token, n) in [(trials::GRUDGE_TOKEN, u64::from(t.grudge)), ("trial_rage:", self.rage_steps())] {
            if n > 0 {
                on_boss.push(format!("{token}{n}"));
            }
        }
        for (ty, times) in &t.taught {
            on_boss.push(format!("{}{}:{times}", trials::TAUGHT_TOKEN, ty.to_wire()));
        }
        if self.tick_count < t.cracked_until {
            on_boss.push(trials::OPEN_TOKEN.to_string());
        }
        on_boss.extend(t.stages.worn(self.tick_count, f64::from(fighters[t.boss].hp) / f64::from(fighters[t.boss].max_hp.max(1)), self.built()));
        on_boss.extend(self.shades().iter().filter_map(|w| trials::shade_of(*w)).map(|s| format!("{}{s}", trials::SHADE_TOKEN)));
        if t.stages.worm.cracks > 0 {
            on_boss.push(format!("{}{}", trials::CRACKS_TOKEN, t.stages.worm.cracks));
        }
        for hero in &t.stages.roses {
            wanted.entry(*hero).or_default().push(trials::ROSE_TOKEN.to_string());
        }
        if let Some((boiler, heat)) = self.boiler_heat().filter(|(_, n)| *n > 0) {
            wanted.entry(boiler).or_default().push(format!("{}{heat}", trials::HEAT_TOKEN));
        }
        if let Some((hero, fed)) = self.seed_worn() {
            wanted.entry(hero).or_default().push(format!("{}{fed}", trials::SEED_TOKEN));
        }
        for (who, token) in self.table_worn().into_iter().chain(self.hours_worn()) {
            wanted.entry(who).or_default().push(token);
        }
        for voice in self.singing() {
            wanted.entry(voice).or_default().push(trials::BARE_TOKEN.to_string());
        }
        for hero in &t.stages.grief.of {
            wanted.entry(*hero).or_default().push(trials::WEPT_TOKEN.to_string());
        }
        for (stone, ghost) in &t.stages.graves.stones {
            if let Some(g) = ghost {
                let of = format!("{}{}", trials::GHOST_TOKEN, fighters[*stone].combatant_id);
                wanted.entry(*g).or_default().push(of);
            }
        }
        for i in &t.stages.flock.kneeling {
            wanted.entry(*i).or_default().push(trials::KNEELS_TOKEN.to_string());
        }
        for taken in &t.stages.mane.held {
            let on = wanted.entry(taken.of).or_default();
            if self.is_disarmed(taken.of) && !on.iter().any(|s| s == trials::DISARMED_TOKEN) {
                on.push(trials::DISARMED_TOKEN.to_string());
            }
        }
        let lip = t.open.as_ref().and_then(|o| o.bowl.at_the_lip());
        let asked = lip.filter(|i| fighters[*i].kind == CombatantKind::Player);
        if let Some(h) = asked {
            wanted.entry(h).or_default().push(trials::MARK_TOKEN.to_string());
        }
        let on_boss = wanted.entry(t.boss).or_default();
        if let Some(o) = &t.open {
            on_boss.push(format!("trial:{}", o.row.watch.token()));
            let early = self.tick_count < o.turns_at;
            let turned = match o.row.watch {
                Watch::Feed => o.done >= o.need,
                Watch::Wings => o.tie.opened,
                Watch::Burrows => o.dig.place.is_some(),
                Watch::Prey => self.hangs(),
                Watch::Collects => asked.is_some(),
                Watch::Reach => self.arm_is_out(),
                Watch::Both => self.burns_with_few(),
                Watch::Under => o.dive.stopped,
                Watch::Inhale => o.draw.spills,
                Watch::ColdStart => o.current.lit,
                Watch::Mimic => self.he_shows().is_some_and(|(_, counts)| counts),
                Watch::Replays => self.hours_are_lit(),
                _ => false,
            };
            let need = o.need + o.tighter(&t.tune);
            let to_go = |have: f64, want: f64| (1.0 - have / want.max(1.0), Some((want - have).max(0.0)));
            // The share left, and how many if it is counted.
            let left = match o.row.watch {
                Watch::Burrows => Some((o.dig.left as f64 / t.stages.tune.rises.max(1) as f64, None)),
                Watch::Body | Watch::Haunted => {
                    let (hp, max) = o.bodies.iter().fold((0, 0), |(hp, max), b| {
                        (hp + self.fighters[*b].hp, max + self.fighters[*b].max_hp)
                    });
                    Some((f64::from(hp) / f64::from(max.max(1)), None))
                }
                Watch::Kneels => {
                    let left = o.bodies.iter().filter(|b| self.kneels(**b)).count();
                    Some((left as f64 / o.bodies.len().max(1) as f64, None))
                }
                Watch::Spikes => Some((o.throws.shots.len() as f64 / o.throws.of.max(1) as f64, None)),
                Watch::Poles => None,
                Watch::Dishes | Watch::Mimic | Watch::Bill => self.left_of_it(o).map(|left| (left, None)),
                Watch::Overdue | Watch::Replays => self.hours_left(o).map(|left| (left, None)),
                Watch::Holds => Some((o.grip.of.len() as f64 / o.grip.all.max(1) as f64, None)),
                Watch::Collects => Some((o.bowl.reaches.len() as f64 / o.bowl.of.max(1) as f64, None)),
                Watch::Passed => Some((to_go(o.fire.been as f64, t.stages.tune.fire_jumps as f64).0, None)),
                Watch::Both => Some((to_go(o.done, self.both_wants(o)).0, None)),
                Watch::Under => None,
                Watch::ColdStart => Some((to_go(o.done, need).0, None)),
                Watch::Seed => Some((1.0 - f64::from(self.seed_worn().map_or(0, |(_, fed)| fed)) / 100.0, None)),
                Watch::Undying => Some((self.kept().len() as f64 / need.max(1.0), None)),
                Watch::Inhale => Some((to_go(o.done, o.need + f64::from(o.offended())).0, None)),
                Watch::Reach => Some(to_go((o.reach.won + o.reach.lost) as f64, t.stages.tune.reaches as f64)),
                Watch::Plates | Watch::Patched => {
                    let (have, want) = self.plates_up(o, &t.tune);
                    Some(to_go(have as f64, want as f64))
                }
                Watch::Homeward | Watch::Homecoming => {
                    let out = o.roads.iter().filter(|r| self.crawls(r.0)).count();
                    Some(to_go((o.bodies.len() - out) as f64, o.bodies.len() as f64))
                }
                Watch::Pods => Some(to_go(self.pods_down(o) as f64, o.need)),
                Watch::Timing if early => None,
                Watch::Verse => Some((self.singing().len() as f64 / self.kept().len().max(1) as f64, None)),
                w if w.runs_to_the_end() => None,
                Watch::Marked | Watch::Wake | Watch::Duet | Watch::Brace | Watch::Wavers => Some((to_go(o.done, need).0, None)),
                Watch::Hands => Some((self.hands_unanswered(o).len() as f64 / 2.0, None)),
                Watch::Volley => Some((o.hands.shots.len() as f64 / need.max(1.0), None)),
                Watch::Chained => Some((to_go(o.done, need).0, None)),
                Watch::Wings if turned => Some(to_go(o.done, need)),
                Watch::Wings => Some((to_go(o.done, need + f64::from(o.offended()) * t.stages.tune.heart_early_asks).0, None)),
                Watch::Prey => {
                    let left = self.bites_left(o) as f64;
                    Some((left / (left + o.hunt.done() as f64).max(1.0), None))
                }
                Watch::Bare | Watch::Among | Watch::Guards | Watch::Timing | Watch::Signals | Watch::Express | Watch::Feed | Watch::Sinks => {
                    Some(to_go(o.done, need))
                }
                Watch::RefrainStrikes | Watch::Silence | Watch::Echo => None,
            };
            if let Some((share, count)) = left {
                let share = share.clamp(0.0, 1.0);
                // A count is exact, or a goal cannot be read back from the two.
                let percent =
                    if count.is_some() { (share * 100.0).ceil() } else { (share * 10.0).ceil() * 10.0 };
                on_boss.push(format!("trial_left:{}", percent as i32));
                if let Some(n) = count.filter(|n| *n > 0.0) {
                    on_boss.push(format!("trial_count:{}", n as i32));
                }
            }
            if turned {
                on_boss.push(trials::HOLD_TOKEN.to_string());
            }
            if o.row.watch == Watch::Burrows {
                on_boss.push(trials::UNDER_TOKEN.to_string());
            }
            if let Some((what, _)) = self.he_shows() {
                on_boss.push(format!("{}{what}", trials::SHOWS_TOKEN));
            }
            if o.row.watch == Watch::Inhale {
                on_boss.push(format!("{}{}", trials::RING_TOKEN, o.draw.ring));
            }
            if o.offended() > 0 {
                on_boss.push(format!("trial_offences:{}", o.offended()));
            }
            let secs = |ticks: u64| ticks.div_ceil(t.ticks_per_sec);
            on_boss.push(format!("trial_secs:{}", secs(o.ends_at.saturating_sub(self.tick_count))));
            let (from, to) = match o.row.watch {
                Watch::Timing => (o.began_at, o.turns_at),
                Watch::Wavers if early => (o.began_at, o.turns_at),
                Watch::Volley => (o.hands.from, o.hands.at),
                Watch::Burrows => (o.dig.from, o.dig.at),
                Watch::Prey if turned => (o.hunt.from, o.hunt.hangs_until),
                Watch::Prey => (o.hunt.from, o.turns_at),
                Watch::Collects => (o.bowl.from, o.bowl.at),
                Watch::Poles => (o.pull.from, o.pull.at),
                Watch::Holds => (o.grip.from, o.grip.at),
                Watch::Spikes => (o.throws.from, o.throws.at),
                Watch::Passed => (o.fire.from, o.fire.at),
                Watch::Under => (o.dive.from, o.turns_at),
                Watch::ColdStart => (o.current.from, o.turns_at),
                Watch::Seed => (o.turns_at.saturating_sub(t.stages.tune.seed_every_ticks).max(o.began_at), o.turns_at),
                Watch::Mimic | Watch::Bill => self.his_clock(o).unwrap_or((o.began_at, o.ends_at)),
                Watch::Replays => self.round_clock().unwrap_or((o.began_at, o.ends_at)),
                Watch::Undying => self.next_opens().unwrap_or((o.began_at, o.ends_at)),
                Watch::Inhale if o.draw.full => (o.draw.from, o.ends_at),
                Watch::Inhale => (o.began_at, o.ends_at),
                Watch::Reach if turned => (o.reach.from, o.reach.out_until),
                Watch::Reach => (o.reach.from, o.turns_at),
                Watch::Wavers => (o.turns_at, o.ends_at),
                Watch::Wings if turned => (o.turns_at, o.ends_at),
                _ => (o.began_at, o.ends_at),
            };
            let (left, of) = (to.saturating_sub(self.tick_count), to - from);
            on_boss.push(format!("{}{}/{}", trials::CLOCK_TOKEN, secs(left), secs(of)));
            let nobody_yet = o.row.watch == Watch::Burrows && !turned;
            if let Some(m) = o.mark.filter(|_| !o.tie.opened && !nobody_yet) {
                wanted.entry(m).or_default().push(trials::MARK_TOKEN.to_string());
            }
            for (hero, token) in o.hands.worn(o).into_iter().chain(self.chain_wears(o, |i| t.stance.contains(&i))) {
                wanted.entry(hero).or_default().push(token.to_string());
            }
            if let Some(h) = o.pull.called() {
                wanted.entry(h).or_default().push(trials::CALLED_TOKEN.to_string());
            }
            if o.row.watch == Watch::Sinks {
                for h in self.able() {
                    wanted.entry(h).or_default().push(format!("{}{}/{}", trials::DEPTH_TOKEN, o.deep_water.steps(h), o.deep_water.bottom));
                }
            }
            for (it, hero) in &o.grip.of {
                wanted.entry(*hero).or_default().push(trials::HELD_TOKEN.to_string());
                let whom = format!("{}{}", trials::HOLDS_TOKEN, fighters[*hero].combatant_id);
                wanted.entry(*it).or_default().push(whom);
            }
            if o.row.watch == Watch::Spikes {
                for h in o.throws.passed(&self.able()) {
                    wanted.entry(h).or_default().push(trials::PASSED_TOKEN.to_string());
                }
            }
            let first = t.stages.flock.kneeling.first().copied().filter(|_| o.row.watch == Watch::Kneels);
            if let Some(b) = o.bare.or(o.dig.place).or(first).or(lip.filter(|_| asked.is_none())) {
                wanted.entry(b).or_default().push(trials::BARE_TOKEN.to_string());
            }
            if o.row.watch == Watch::Pods {
                let up = |b: &&usize| !o.plates.iter().any(|(p, grows)| p == *b && *grows > self.tick_count);
                for b in o.bodies.iter().filter(up) {
                    wanted.entry(*b).or_default().push(trials::BARE_TOKEN.to_string());
                }
            }
            for (b, home, _) in o.roads.iter().filter(|r| self.crawls(r.0)) {
                let (left, of) = (home.saturating_sub(self.tick_count), home - o.began_at);
                let road = format!("{}{}/{}", trials::ROAD_TOKEN, secs(left), secs(of));
                wanted.entry(*b).or_default().push(road);
            }
            let held: Vec<usize> = match o.row.watch {
                Watch::Echo => {
                    o.last.iter().filter(|(_, k)| **k == Kind::Guard).map(|(i, _)| *i).collect()
                }
                Watch::Plates
                | Watch::Patched
                | Watch::Brace
                | Watch::Timing
                | Watch::Wavers
                | Watch::Hands
                | Watch::Chained
                | Watch::Wings
                | Watch::Burrows
                | Watch::Prey
                | Watch::Collects
                | Watch::Poles
                | Watch::Spikes
                | Watch::Holds
                | Watch::Sinks
                | Watch::Passed
                | Watch::Both
                | Watch::Under
                | Watch::Inhale
                | Watch::Dishes
                | Watch::Bill
                | Watch::Overdue
                | Watch::Replays
                | Watch::Volley => t.stance.iter().copied().collect(),
                Watch::RefrainStrikes | Watch::Feed => o.braced.iter().filter(|(_, held)| **held).map(|(i, _)| *i).collect(),
                _ => Vec::new(),
            };
            for i in held {
                wanted.entry(i).or_default().push(trials::GUARD_TOKEN.to_string());
            }
        }
        for (i, f) in self.fighters.iter_mut().enumerate() {
            let want = wanted.get(&i).map_or(&[][..], |v| v);
            if f.statuses.iter().filter(|s| s.starts_with("trial") || s.starts_with(trials::TAUGHT_TOKEN)).eq(want.iter()) {
                continue;
            }
            f.statuses.retain(|s| !s.starts_with("trial") && !s.starts_with(trials::TAUGHT_TOKEN));
            f.statuses.extend(want.iter().cloned());
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::stages_tests::{brought_to, opens};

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
    pub(crate) fn facing(kind: &str, heroes: Vec<Fighter>, b: &Balance) -> Battle {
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

    /// A boss that never gets a turn of its own, so only what its move costs is counted.
    pub(crate) fn quiet(mut battle: Battle) -> Battle {
        let i = at(&battle, "boss");
        battle.fighters[i].speed_stat = 0;
        battle
    }

    pub(crate) fn party(n: usize) -> Vec<Fighter> {
        (0..n).map(|i| hero(&format!("h{i}"), 100)).collect()
    }

    pub(crate) fn at(battle: &Battle, id: &str) -> usize {
        battle.idx(id).unwrap()
    }

    pub(crate) fn token(battle: &Battle, id: &str, key: &str) -> Option<String> {
        let f = &battle.fighters[at(battle, id)];
        f.statuses.iter().find_map(|s| s.strip_prefix(key).map(str::to_string))
    }

    pub(crate) fn order(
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

    pub(crate) fn defend(battle: &mut Battle, id: &str) -> Vec<Event> {
        order(battle, id, BattleActionKind::Defend, None, None)
    }

    pub(crate) fn strike(battle: &mut Battle, id: &str) -> Vec<Event> {
        order(battle, id, BattleActionKind::Attack, None, Some("boss"))
    }

    fn strike_all(battle: &mut Battle, ids: &[&str]) -> Vec<Event> {
        ids.iter().flat_map(|id| strike(battle, id)).collect()
    }

    pub(crate) fn said(events: &[Event], status: &str) -> usize {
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

    pub(crate) fn marked(battle: &Battle) -> Option<String> {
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
        assert_eq!(battle.open_trial().map(|t| t.watch), Some(Watch::Plates));
        assert_eq!(said(&events, "trial_opened"), 1);
        assert_eq!(battle.fighters[i].gauge, b.boss_trials.opens_charged, "opening one spends the turn, and it is on its way to the next");
        assert_eq!(token(&battle, "boss", "trial:").as_deref(), Some("plates"));
    }

    pub(crate) fn cut(battle: &mut Battle, id: &str, pod: &str) -> Vec<Event> {
        order(battle, id, BattleActionKind::Attack, None, Some(pod))
    }

    /// Lower than Injured, so its last stage opens.
    fn wounded(kind: &str, heroes: Vec<Fighter>, b: &Balance) -> Battle {
        let mut battle = facing(kind, heroes, b);
        let i = at(&battle, "boss");
        battle.fighters[i].hp = battle.fighters[i].max_hp / 3;
        assert_eq!(battle.fighters[i].condition(), Some(Condition::Injured));
        battle
    }

    #[test]
    fn the_signals_are_answered_in_turn_and_a_guard_out_of_turn_puts_them_out() {
        let b = balance();
        let mut battle = facing("termina", party(4), &b);
        battle.tick();
        opens(&mut battle, Watch::Signals);
        let first = marked(&battle).expect("a light");
        defend(&mut battle, &first);
        let second = marked(&battle).expect("the next light");
        assert_ne!(first, second);
        assert_eq!(token(&battle, "boss", "trial_count:").as_deref(), Some("3"));
        let wrong = (0..4).map(|i| format!("h{i}")).find(|h| *h != second && *h != first).unwrap();
        defend(&mut battle, &wrong);
        assert_eq!(token(&battle, "boss", "trial_count:").as_deref(), Some("4"), "all out again");
        assert_eq!(marked(&battle), Some(first), "and lit from the start");
        let mut events = Vec::new();
        for _ in 0..4 {
            let lit = marked(&battle).unwrap();
            events.extend(defend(&mut battle, &lit));
        }
        assert_eq!(said(&events, "trial_answered"), 1);
    }

    #[test]
    fn a_boss_goes_on_striking_through_its_own_move_and_does_nothing_else() {
        let mut b = balance();
        b.boss_trials.marked_window_ticks = 400;
        let mut battle = facing("briarlord", party(4), &b);
        battle.tick();
        assert!(battle.open_trial().is_some_and(|t| t.mode == Mode::Channel));
        let boss = at(&battle, "boss");
        let mut blows = 0;
        while battle.open_trial().is_some() {
            battle.fighters.iter_mut().filter(|f| f.combatant_id != "boss").for_each(|f| (f.gauge, f.hp) = (0.0, 1000));
            for e in battle.tick() {
                match e {
                    Event::Resolved(r) if r.actor_id == "boss" && battle.open_trial().is_some() => {
                        assert_eq!((r.action, r.ability), (BattleActionKind::Attack, None));
                        blows += 1;
                    }
                    Event::TelegraphStarted { .. } => panic!("it began something else"),
                    _ => {}
                }
            }
            assert!(battle.fighters[boss].channel.is_none());
        }
        assert!(blows >= 2, "it struck {blows} times in its own move");
    }

    #[test]
    fn a_light_passes_over_a_hero_who_falls_and_a_lone_hero_passes_several() {
        let b = balance();
        let mut battle = facing("termina", party(3), &b);
        opens(&mut battle, Watch::Signals);
        let lit = marked(&battle).unwrap();
        let i = at(&battle, &lit);
        battle.fall(i);
        battle.tick();
        assert!(marked(&battle).is_some_and(|m| m != lit));
        for _ in 0..2 {
            assert!(battle.open_trial().is_some(), "answered by falling");
            let next = marked(&battle).unwrap();
            let i = at(&battle, &next);
            if battle.able().len() > 1 {
                battle.fall(i);
                battle.tick();
            }
        }
        let left = marked(&battle).expect("the last light moves to whoever is left");
        assert!(battle.fighters[at(&battle, &left)].alive);
        assert_eq!(said(&defend(&mut battle, &left), "trial_answered"), 1);

        let mut alone = facing("termina", party(1), &b);
        opens(&mut alone, Watch::Signals);
        for n in 1..=b.boss_trials.lone_signals {
            let events = defend(&mut alone, "h0");
            assert_eq!(said(&events, "trial_answered"), usize::from(n == b.boss_trials.lone_signals));
        }
    }

    #[test]
    fn a_winder_that_got_away_makes_the_cogwright_tougher_and_nothing_else() {
        let b = balance();
        let climbs = |mult: Option<f64>| {
            let mut battle = facing("termina", party(3), &b);
            if let Some(m) = mult {
                battle.wind_tighter(m);
            }
            let boss = battle.fighters[at(&battle, "boss")].max_hp;
            let mut battle = brought_to(battle, 0.6, "2");
            opens(&mut battle, Watch::Body);
            let worn = battle.fighters[at(&battle, "boss")].statuses.iter().any(|s| s == "wound_up");
            let him = &battle.fighters[battle.trial.as_ref().unwrap().open.as_ref().unwrap().bodies[0]];
            (him.max_hp, boss, worn)
        };
        let (plain, boss, worn) = climbs(None);
        assert!(!worn);
        assert_eq!(climbs(Some(2.0)), (plain * 2, boss, true));
    }

    #[test]
    fn her_pods_grow_back_sooner_while_something_raised_is_up() {
        let b = balance();
        let back = |mult: Option<f64>| {
            let mut battle = facing("nestiph", party(3), &b);
            if let Some(m) = mult {
                battle.feed_her(m);
            }
            battle.tick();
            cut(&mut battle, "h0", "boss-body-0");
            let worn = battle.fighters[at(&battle, "boss")].statuses.iter().any(|s| s == "in_bloom");
            let grown = |b: &Battle| token(b, "boss-body-0", trials::BARE_TOKEN).is_some();
            (0..400).find(|_| {
                battle.fighters.iter_mut().for_each(|f| f.gauge = 0.0);
                battle.tick();
                grown(&battle)
            }).map(|n| (n, worn))
        };
        let (plain, fed) = (back(None).unwrap(), back(Some(0.5)).unwrap());
        assert!(!plain.1 && fed.1);
        assert!(fed.0 < plain.0 * 6 / 10, "{fed:?} against {plain:?}");
    }

    #[test]
    fn pods_fall_only_when_they_are_all_down_together() {
        let b = balance();
        let mut battle = facing("nestiph", party(3), &b);
        battle.tick();
        assert_eq!(battle.open_trial().map(|t| t.watch), Some(Watch::Pods));
        let pods: Vec<String> = (0..3).map(|n| format!("boss-body-{n}")).collect();
        assert!(pods.iter().all(|p| token(&battle, p, trials::BARE_TOKEN).is_some()));
        cut(&mut battle, "h0", &pods[0]);
        assert!(token(&battle, &pods[0], trials::BARE_TOKEN).is_none(), "it is down");
        for _ in 0..b.boss_trials.pod_ticks {
            battle.fighters.iter_mut().for_each(|f| f.gauge = 0.0);
            battle.tick();
        }
        assert!(token(&battle, &pods[0], trials::BARE_TOKEN).is_some(), "it grew back");
        cut(&mut battle, "h0", &pods[1]);
        cut(&mut battle, "h1", &pods[2]);
        assert!(battle.open_trial().is_some());
        let events = cut(&mut battle, "h2", &pods[0]);
        assert_eq!(said(&events, "trial_answered"), 1);
    }

    #[test]
    fn a_hero_the_spores_take_strikes_a_friend_until_one_wakes_them() {
        let b = balance();
        let mut battle = brought_to(facing("nestiph", party(2), &b), 0.7, "2");
        opens(&mut battle, Watch::Wake);
        assert!(battle.open_trial().is_some_and(|t| t.turns_the_taken()));
        let taken = marked(&battle).unwrap();
        let friend = if taken == "h0" { "h1" } else { "h0" };
        let i = at(&battle, &taken);
        let before = battle.fighters[at(&battle, friend)].hp;
        battle.fighters[i].gauge = 1.0;
        battle.tick();
        assert!(battle.fighters[at(&battle, friend)].hp < before, "it only swayed");
        let events = order(&mut battle, friend, BattleActionKind::Attack, None, Some(&taken));
        assert_eq!(said(&events, "trial_answered"), 1);
    }

    #[test]
    fn he_is_fed_exactly_and_then_let_be() {
        let b = balance();
        let full = |battle: &Battle| token(battle, "boss", trials::HOLD_TOKEN).is_some();
        let mut battle = facing("slake", party(4), &b);
        battle.tick();
        strike_all(&mut battle, &["h0", "h1", "h2"]);
        assert!(!full(&battle));
        strike(&mut battle, "h3");
        assert!(full(&battle));
        assert_eq!(said(&run_out(&mut battle), "trial_answered"), 1);

        let mut battle = facing("slake", party(4), &b);
        battle.tick();
        let i = at(&battle, "boss");
        strike_all(&mut battle, &["h0", "h1", "h2", "h3"]);
        battle.fighters[i].hp = 8_000;
        let events = strike(&mut battle, "h0");
        assert_eq!(said(&events, "trial_missed"), 1, "one too many ends it at once");
        assert!(battle.fighters[i].hp > 8_000, "and he is the better for it");

        let mut battle = facing("slake", party(4), &b);
        battle.tick();
        strike(&mut battle, "h0");
        assert_eq!(said(&run_out(&mut battle), "trial_missed"), 1);
        assert!(battle.fighters.iter().filter(|f| f.kind == CombatantKind::Player).all(|f| f.hp < f.max_hp));
    }

    #[test]
    fn a_greedy_party_feeds_him_twice_as_well() {
        let b = balance();
        let gained = |mult: Option<f64>| {
            let mut battle = facing("slake", party(4), &b);
            if let Some(m) = mult {
                battle.lay_it_on(m);
            }
            battle.tick();
            let i = at(&battle, "boss");
            strike_all(&mut battle, &["h0", "h1", "h2", "h3"]);
            battle.fighters[i].hp = 8_000;
            strike(&mut battle, "h0");
            (battle.fighters[i].hp - 8_000, battle.fighters[i].statuses.iter().any(|s| s == meld_proto::statuses::GREEDY))
        };
        let (plain, greedy) = (gained(None), gained(Some(2.0)));
        assert!(greedy.0 > plain.0 && !plain.1 && greedy.1, "{plain:?} {greedy:?}");
    }

    /// Nobody acts until the first body is home, or until `ticks` have gone.
    fn wait_for_a_homecoming(battle: &mut Battle, ticks: u64) {
        for _ in 0..ticks {
            battle.fighters.iter_mut().for_each(|f| f.gauge = 0.0);
            battle.tick();
        }
    }

    #[test]
    fn one_that_gets_home_heals_him_and_teaches_him_what_hurt_it() {
        let b = balance();
        let mut battle = facing("allfather", party(4), &b);
        battle.tick();
        assert_eq!(battle.open_trial().map(|t| t.watch), Some(Watch::Homeward));
        let (him, first) = (at(&battle, "boss"), at(&battle, "boss-body-0"));
        battle.fighters[him].hp = 5_000;
        (battle.fighters[first].max_hp, battle.fighters[first].hp) = (500, 500);
        cut(&mut battle, "h0", "boss-body-0");
        assert!(battle.fighters[first].alive);
        wait_for_a_homecoming(&mut battle, b.boss_trials.homeward_first_ticks);
        assert!(!battle.fighters[first].alive, "it is part of him again");
        assert!(battle.fighters[him].hp > 5_000);
        assert_eq!(battle.fighters[him].damage_modifiers.get(&DamageType::Slash), Some(&b.boss_trials.taught_mult));
        assert_eq!(token(&battle, "boss", trials::TAUGHT_TOKEN).as_deref(), Some("SLASH:1"));
        assert!(battle.open_trial().is_some(), "the others are still out");
        assert_eq!(said(&run_out(&mut battle), "trial_missed"), 1);
        let resists = |b: &Battle| b.fighters[him].damage_modifiers.len();
        assert_eq!(resists(&battle), 1, "one nobody touched has nothing to tell");
        assert!(token(&battle, "boss", trials::TAUGHT_TOKEN).is_some(), "and he does not forget");
    }

    #[test]
    fn he_can_walk_in_already_taught() {
        let b = balance();
        let mut battle = facing("allfather", party(4), &b);
        for _ in 0..40 {
            battle.teach(DamageType::Pierce);
        }
        battle.tick();
        let him = at(&battle, "boss");
        assert_eq!(battle.fighters[him].damage_modifiers.get(&DamageType::Pierce), Some(&b.boss_trials.taught_floor));
        assert_eq!(token(&battle, "boss", trials::TAUGHT_TOKEN).as_deref(), Some("PIERCE:40"));
    }

    #[test]
    fn cut_off_none_of_them_gets_home() {
        let b = balance();
        let mut battle = facing("allfather", party(4), &b);
        battle.tick();
        let him = at(&battle, "boss");
        battle.fighters[him].hp = 5_000;
        for f in battle.fighters.iter_mut().filter(|f| f.combatant_id.starts_with("boss-body")) {
            f.hp = 1;
        }
        let mut events = Vec::new();
        for n in 0..3 {
            events = cut(&mut battle, "h0", &format!("boss-body-{n}"));
        }
        assert_eq!(said(&events, "trial_answered"), 1, "the last one fell and it is over");
        assert_eq!(battle.fighters[him].hp, 5_000);
        assert!(token(&battle, "boss", trials::TAUGHT_TOKEN).is_none());
    }

    #[test]
    fn badly_hurt_he_calls_them_all_home_at_once() {
        let b = balance();
        let mut battle = wounded("allfather", party(4), &b);
        battle.tick();
        assert_eq!(battle.open_trial().map(|t| t.watch), Some(Watch::Homecoming));
        let roads: Vec<Option<String>> = (0..6)
            .map(|n| token(&battle, &format!("boss-body-{n}"), trials::ROAD_TOKEN))
            .collect();
        assert!(roads[0].is_some() && roads.iter().all(|r| *r == roads[0]), "{roads:?}");
        let him = at(&battle, "boss");
        let before = battle.fighters[him].hp;
        assert_eq!(said(&run_out(&mut battle), "trial_missed"), 1);
        assert!(battle.fighters[him].hp > before);
        assert!((0..6).all(|n| !battle.fighters[at(&battle, &format!("boss-body-{n}"))].alive));
    }

    #[test]
    fn a_hero_who_repeats_itself_pays_there_and_then() {
        let b = balance();
        let mut battle = facing("ometus", party(2), &b);
        battle.tick();
        assert_eq!(battle.open_trial().map(|t| t.watch), Some(Watch::Echo));
        let hp = |battle: &Battle| battle.fighters[at(battle, "h0")].hp;
        let i = at(&battle, "boss");
        battle.fighters[i].gauge = 0.0;
        let whole = hp(&battle);
        strike(&mut battle, "h0");
        defend(&mut battle, "h0");
        strike(&mut battle, "h0");
        assert_eq!(hp(&battle), whole);
        strike(&mut battle, "h0");
        assert!(hp(&battle) < whole);
        assert_eq!(said(&run_out(&mut battle), "trial_missed"), 1);
    }

    #[test]
    fn the_first_trial_waits_its_time_and_the_next_waits_from_the_last() {
        let mut b = balance();
        b.boss_trials.first_ticks = 100_000;
        let mut battle = facing("rustfang", party(4), &b);
        battle.tick();
        assert!(battle.open_trial().is_none());

        b.boss_trials.first_ticks = 0;
        for (kind, lies) in [("briarlord", 0), ("briarlord_returned", b.boss_trials.open_ticks)] {
            let mut battle = facing(kind, party(1), &b);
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
            assert_eq!(battle.tick_count - closed, lies + b.boss_trials.every_ticks, "{kind}");
        }
    }

    #[test]
    fn an_answer_leaves_the_boss_open_and_owes_it_no_rebuke() {
        let b = balance();
        for (kind, opens) in [("briarlord", false), ("briarlord_returned", true)] {
            let mut battle = facing(kind, party(4), &b);
            let opened = battle.tick();
            let who = marked(&battle).expect("somebody is marked");
            let points = format!("The briarlord points at {}", battle.name_of(Some(at(&battle, &who))));
            assert!(opened.iter().any(|e| match e {
                Event::TelegraphStarted { callout_text, .. } => *callout_text == points,
                Event::Resolved(r) => r.callout_text.as_ref() == Some(&points),
                _ => false,
            }));
            let other = (0..4).map(|i| format!("h{i}")).find(|h| *h != who).unwrap();
            defend(&mut battle, &other);
            assert!(battle.open_trial().is_some(), "somebody else answered for the marked hero");

            let events = defend(&mut battle, &who);
            assert_eq!((said(&events, "trial_answered"), said(&events, "trial_missed")), (1, 0));
            let f = &battle.fighters[at(&battle, "boss")];
            assert!(!f.rebuke_pending && f.gauge == 0.0 && f.gauge_guard_turns == 0);
            assert_eq!((lies_open(&battle), f.staggered), (opens, !opens), "{kind}");
            assert!(marked(&battle).is_none() && token(&battle, "boss", "trial:").is_none());
            assert!(battle.fighters.iter().all(|f| f.kind == CombatantKind::Monster || f.hp == 1000));
        }
    }

    #[test]
    fn a_miss_is_paid_once_as_a_share_and_guarding_softens_it() {
        let b = balance();
        let t = &b.boss_trials;
        for (guarding, share) in [(false, t.marked_hit), (true, t.marked_hit_guarded)] {
            let mut battle = quiet(facing("briarlord", party(2), &b));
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
        let mut battle = facing("briarlord", party(2), &b);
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
        let mut battle = quiet(facing("termina", party(2), &b));
        let i = at(&battle, "boss");
        battle.tick();
        assert_eq!(battle.fighters.len(), 4, "her Lamp");
        let (caller, arrived) = battle.take_trial_arrivals().expect("the server is told");
        assert_eq!((caller.as_str(), arrived.len()), ("boss", 1));
        assert!(battle.take_trial_arrivals().is_none());
        let mut battle = brought_to(battle, 0.3, "3");
        opens(&mut battle, Watch::ColdStart);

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

    fn lies_open(battle: &Battle) -> bool {
        battle.trial_cracked() == Some(at(battle, "boss"))
    }

    #[test]
    fn felling_the_bodies_answers_and_drops_the_shell() {
        let b = balance();
        let mut battle = facing("gloamhound", party(1), &b);
        let i = at(&battle, "boss");
        battle.tick();
        assert!(battle.trial_damage_mult(i) < 1.0);
        for n in 0..2 {
            let id = format!("boss-body-{n}");
            let s = at(&battle, &id);
            battle.fighters[s].hp = 1;
            order(&mut battle, "h0", BattleActionKind::Attack, None, Some(&id));
        }
        assert!(battle.open_trial().is_none() && lies_open(&battle));
        assert_eq!(battle.trial_damage_mult(i), b.boss_trials.open_damage_mult);
    }

    #[test]
    fn a_headstone_never_takes_a_turn_and_stands_until_it_is_broken() {
        let b = balance();
        let mut battle = facing("sepulcher", party(1), &b);
        battle.tick();
        let stone = at(&battle, "boss-body-0");
        run_out(&mut battle);
        assert_eq!(battle.fighters[stone].gauge, 0.0);
        assert!(battle.fighters[stone].alive);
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
        for (kind, asks) in [("miredrowned", 2), ("rustfang", 2)] {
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
        for kind in ["briarlord", "ironmaw", "choirmother"] {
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
            let mut battle = quiet(facing("pyrewarden", party(2), &b));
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
    fn the_fire_asks_a_guard_of_whoever_takes_a_turn() {
        let b = balance();
        let tend = |battle: &mut Battle| order(battle, "h0", BattleActionKind::Skill, Some("transfuse"), Some("h1"));
        let healing = || {
            let mut heroes = party(2);
            (heroes[0].class_key, heroes[0].level) = ("resonant".into(), 50);
            let mut battle = facing("pyrewarden", heroes, &b);
            battle.tick();
            tend(&mut battle);
            assert!(battle.opened().unwrap().offences.is_empty(), "a heal fed it");
            battle
        };
        assert_eq!(said(&run_out(&mut healing()), "trial_missed"), 1, "healing alone waited it out");

        let mut battle = healing();
        defend(&mut battle, "h0");
        tend(&mut battle);
        assert!(token(&battle, "h0", trials::GUARD_TOKEN).is_some(), "its guard does not show");
        assert_eq!(said(&run_out(&mut battle), "trial_answered"), 1, "h1 had no turn and owes none");
    }

    #[test]
    fn a_sermon_charges_whoever_makes_a_sound_and_nobody_else() {
        let b = balance();
        for (action, skill) in [
            (BattleActionKind::Attack, None),
            (BattleActionKind::Skill, Some("trailblaze")),
        ] {
            let mut battle = quiet(facing("hollowbishop", party(2), &b));
            battle.tick();
            battle.fighters[1].class_key = "explorer".into();
            defend(&mut battle, "h0");
            order(&mut battle, "h1", action, skill, Some("boss"));
            assert_eq!(said(&run_out(&mut battle), "trial_missed"), 1, "{action:?}");
            assert_eq!(battle.fighters[0].hp, 1000);
            assert!(battle.fighters[1].hp < 1000);
        }
        let mut battle = facing("hollowbishop", vec![psyker("h0")], &b);
        battle.tick();
        order(&mut battle, "h0", BattleActionKind::Skill, Some("hold"), None);
        assert_eq!(battle.opened().unwrap().offences.len(), 1, "a Hold is heard");
    }

    #[test]
    fn a_focus_fells_a_body_only_when_it_is_sent_at_it() {
        let b = balance();
        let mut battle = facing("sepulcher", vec![psyker("h0")], &b);
        let well = Some("cast:gravity_well");
        order(&mut battle, "h0", BattleActionKind::Skill, well, Some("boss"));
        let i = at(&battle, "boss");
        battle.fighters[i].gauge = 1.0;
        battle.tick();
        let stone = at(&battle, "boss-body-0");
        battle.psyker_expansion_at = 1;
        battle.psyker_expansion_per_level = 1;
        let whole = battle.fighters[stone].hp;
        defend(&mut battle, "h0");
        assert_eq!(battle.fighters[stone].hp, whole, "its Focus spilled over");
        let more = Some("reinforce:gravity_well");
        order(&mut battle, "h0", BattleActionKind::Skill, more, Some("boss-body-0"));
        assert!(battle.fighters[stone].hp < whole);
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
        let mut battle = quiet(facing("briarlord", party(3), &b));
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
        while battle.tick_count < battle.opened().expect("open").turns_at {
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
        let closes = battle.opened().unwrap().ends_at;
        assert_eq!(said(&strike_all(&mut battle, &["h0", "h1"]), "trial_answered"), 0, "nobody had guarded");
        defend(&mut battle, "h0");
        strike(&mut battle, "h0");
        assert_eq!(said(&strike(&mut battle, "h0"), "trial_answered"), 0, "the guard was spent");
        defend(&mut battle, "h1");
        assert_eq!(said(&strike(&mut battle, "h1"), "trial_answered"), 1);

        // It lies open for what is left of the window, so sooner is better.
        while battle.tick_count + 1 < closes {
            battle.fighters.iter_mut().filter(|f| f.combatant_id != "boss").for_each(|f| f.gauge = 0.0);
            battle.tick();
            assert!(battle.fighters[boss].gauge == 0.0 && lies_open(&battle));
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
            [("choirmother", b.boss_trials.wake_window_ticks), ("weepingcolossus", b.boss_trials.fold_ticks)]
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
        for h in ["h0", "h1", "h2", "h3"] {
            defend(&mut battle, h);
        }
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
        assert_eq!(battle.trial_damage_mult(stone), b.boss_stages.grave_splash_mult, "a blow at somebody else");
        battle.aims_at(Some("boss-body-0"));
        for (skill, mult) in [("purging_light", b.boss_stages.grave_splash_mult), ("power_strike", 1.0)] {
            battle.active_skill = Some(skill.into());
            assert_eq!(battle.trial_damage_mult(stone), mult, "{skill}");
        }
    }

    #[test]
    fn a_shell_softens_the_blow() {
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
    }

    fn wait(battle: &mut Battle, ticks: u64) {
        for _ in 0..ticks {
            battle.fighters.iter_mut().for_each(|f| f.gauge = 0.0);
            battle.tick();
        }
    }

    fn open(kind: &str, heroes: Vec<Fighter>, b: &Balance) -> Battle {
        let mut battle = facing(kind, heroes, b);
        battle.tick();
        assert!(battle.open_trial().is_some(), "{kind}");
        battle
    }

    fn ids(battle: &Battle) -> Vec<String> {
        let heroes = battle.fighters.iter().filter(|f| f.kind == CombatantKind::Player);
        heroes.map(|f| f.combatant_id.clone()).collect()
    }

    /// The held or taken hero, and the rest.
    fn held(battle: &Battle) -> (String, Vec<String>) {
        let who = marked(battle).expect("a hero is named");
        let rest = ids(battle).into_iter().filter(|h| *h != who).collect();
        (who, rest)
    }

    fn hp(battle: &Battle, id: &str) -> i32 {
        battle.fighters[at(battle, id)].hp
    }

    #[test]
    fn plates_are_held_up_by_every_hero_striking_out_of_a_guard() {
        let b = balance();
        let mut battle = open("rustfang", party(3), &b);
        for h in ids(&battle) {
            defend(&mut battle, &h);
            assert_eq!(token(&battle, &h, trials::GUARD_TOKEN).as_deref(), Some(""));
        }
        strike(&mut battle, "h0");
        assert_eq!(token(&battle, "h0", trials::GUARD_TOKEN), None);
        assert_eq!(token(&battle, "boss", "trial_count:").as_deref(), Some("2"));
        defend(&mut battle, "h0");
        strike(&mut battle, "h0");
        assert_eq!(token(&battle, "boss", "trial_count:").as_deref(), Some("2"), "one hero, one plate");
        strike(&mut battle, "h1");
        assert_eq!(said(&strike(&mut battle, "h2"), "trial_answered"), 1);
        assert_eq!(hp(&battle, "h0"), 1000);
    }

    #[test]
    fn a_plate_struck_without_a_guard_stays_shut_and_hurts() {
        let b = balance();
        let mut battle = open("rustfang", party(2), &b);
        strike(&mut battle, "h0");
        assert_eq!(hp(&battle, "h0"), 1000 - (1000.0 * b.boss_trials.plate_bounce) as i32);
        assert_eq!(token(&battle, "boss", "trial_count:").as_deref(), Some("2"));
        for _ in 0..10 {
            strike(&mut battle, "h0");
            strike(&mut battle, "h1");
        }
        assert_eq!(said(&run_out(&mut battle), "trial_missed"), 1);
    }

    #[test]
    fn a_plate_drops_again() {
        let b = balance();
        let mut battle = open("rustfang", party(2), &b);
        for h in ["h0", "h1"] {
            defend(&mut battle, h);
        }
        strike(&mut battle, "h0");
        wait(&mut battle, b.boss_trials.plate_ticks);
        assert_eq!(token(&battle, "boss", "trial_count:").as_deref(), Some("2"));
        assert_eq!(said(&strike(&mut battle, "h1"), "trial_answered"), 0);
    }

    #[test]
    fn a_hero_alone_lifts_more_than_one_plate() {
        let b = balance();
        let mut battle = open("rustfang", party(1), &b);
        for n in 1..=b.boss_trials.lone_plates {
            assert!(battle.open_trial().is_some(), "{n} was enough");
            defend(&mut battle, "h0");
            strike(&mut battle, "h0");
        }
        assert!(battle.open_trial().is_none() && lies_open(&battle));
    }

    #[test]
    fn a_blow_from_another_wakes_the_taken_hero_and_costs_them_little() {
        let b = balance();
        for psychic in [false, true] {
            let heroes = if psychic { vec![psyker("h0"), psyker("h1")] } else { party(2) };
            let mut battle = open("choirmother", heroes, &b);
            let (who, rest) = held(&battle);
            let i = at(&battle, &who);
            battle.fighters[i].barrier = 5;
            let events = if psychic {
                order(&mut battle, &rest[0], BattleActionKind::Skill, Some("cast:gravity_well"), Some(&who))
            } else {
                order(&mut battle, &rest[0], BattleActionKind::Attack, None, Some(&who))
            };
            assert_eq!(said(&events, "trial_answered"), 1, "psychic {psychic}");
            assert_eq!(hp(&battle, &who), 1000 - (1000.0 * b.boss_trials.wake_hit) as i32);
            assert!(battle.fighters.iter().all(|f| f.foci.is_empty()), "a Focus took hold of a friend");
        }
    }

    #[test]
    fn a_friend_at_death_s_door_is_woken_and_not_felled() {
        let b = balance();
        let mut battle = open("choirmother", party(2), &b);
        let (who, rest) = held(&battle);
        let i = at(&battle, &who);
        battle.fighters[i].hp = 1;
        battle.fighters[i].staggered = true;
        let events = order(&mut battle, &rest[0], BattleActionKind::Attack, None, Some(&who));
        assert_eq!(said(&events, "trial_answered"), 1);
        assert!(battle.fighters[i].hp == 1 && battle.fighters[i].fade.is_none());
    }

    #[test]
    fn the_taken_hero_sways_through_its_turns_and_blows_at_the_singer_do_not_break_the_song() {
        let b = balance();
        let mut battle = open("choirmother", party(3), &b);
        let (who, rest) = held(&battle);
        let i = at(&battle, &who);
        battle.fighters[i].gauge = 1.0;
        battle.fighters[i].awaiting = true;
        assert!(battle.submit(&who, "x".into(), BattleActionKind::Defend, None, None, None).is_err());
        assert_eq!(said(&battle.tick(), "taken"), 1);
        assert_eq!(battle.fighters[i].gauge, 0.0);
        for _ in 0..10 {
            strike(&mut battle, &rest[0]);
            defend(&mut battle, &rest[1]);
        }
        let was = hp(&battle, "boss");
        assert_eq!(said(&run_out(&mut battle), "trial_missed"), 1);
        assert!(hp(&battle, "boss") > was);
    }

    #[test]
    fn a_song_over_a_hero_with_nobody_to_wake_it_is_broken_by_its_guard() {
        let b = balance();
        let mut battle = open("choirmother", party(1), &b);
        strike(&mut battle, "h0");
        assert!(battle.open_trial().is_some());
        assert_eq!(said(&defend(&mut battle, "h0"), "trial_answered"), 1);

        let mut battle = open("choirmother", party(2), &b);
        let (who, rest) = held(&battle);
        let other = at(&battle, &rest[0]);
        battle.fall(other);
        assert_eq!(said(&defend(&mut battle, &who), "trial_answered"), 1, "the other fell mid-song");
        let mut battle = open("choirmother", party(2), &b);
        let (who, rest) = held(&battle);
        battle.set_away(&rest[0]);
        assert_eq!(said(&defend(&mut battle, &who), "trial_answered"), 1, "the other left mid-song");
    }

    #[test]
    fn the_jaws_give_only_while_the_held_hero_braces_them() {
        let b = balance();
        let mut battle = open("ironmaw", party(2), &b);
        let (who, rest) = held(&battle);
        let boss = at(&battle, "boss");
        let need = battle.opened().unwrap().need as i32;
        let hit = |battle: &mut Battle, by: &str| {
            battle.active_actor = Some(at(battle, by));
            battle.apply_damage_reaching(boss, need / 2, false);
            battle.active_actor = None;
            battle.opened().unwrap().done
        };
        for _ in 0..4 {
            assert_eq!(hit(&mut battle, &rest[0]), 0.0, "nobody braced");
        }
        defend(&mut battle, &rest[0]);
        assert_eq!(hit(&mut battle, &rest[0]), 0.0, "the wrong hero braced");
        defend(&mut battle, &who);
        assert_eq!(hit(&mut battle, &who), 0.0, "the held hero cannot do both");
        assert!(hit(&mut battle, &rest[0]) > 0.0);
        strike(&mut battle, &who);
        let done = battle.opened().unwrap().done;
        assert_eq!(hit(&mut battle, &rest[0]), done, "the guard was dropped");
        defend(&mut battle, &who);
        while battle.opened().unwrap().done < f64::from(need) {
            hit(&mut battle, &rest[0]);
        }
        assert_eq!(said(&battle.tick(), "trial_answered"), 1);
    }

    #[test]
    fn a_gauge_knock_forces_braced_jaws_once_a_turn() {
        let b = balance();
        let mut battle = open("ironmaw", party(2), &b);
        let (who, rest) = held(&battle);
        let boss = at(&battle, "boss");
        defend(&mut battle, &who);
        battle.active_actor = Some(at(&battle, &rest[0]));
        for _ in 0..2 {
            battle.fighters[boss].gauge = 0.5;
            battle.fighters[boss].gauge_guard_turns = 0;
            battle.deny_gauge(boss, None);
        }
        let o = battle.opened().unwrap();
        assert!((o.done / o.need - b.boss_trials.knock_break_share).abs() < 1e-9, "{}", o.done / o.need);
    }

    #[test]
    fn a_hero_held_alone_forces_the_jaws_by_guarding_more_than_once() {
        let b = balance();
        let mut battle = open("ironmaw", party(1), &b);
        for n in 1..=b.boss_trials.lone_braces {
            assert!(battle.open_trial().is_some(), "{n} was enough");
            defend(&mut battle, "h0");
        }
        assert!(battle.open_trial().is_none());
        assert!(b.boss_trials.lone_braces > 1);
    }

    fn bare(battle: &Battle) -> String {
        let wears = |f: &&Fighter| f.statuses.iter().any(|s| s == trials::BARE_TOKEN);
        let mut on = battle.fighters.iter().filter(wears);
        let id = on.next().expect("one is bare").combatant_id.clone();
        assert!(on.next().is_none(), "two are bare");
        id
    }

    fn strike_at(battle: &mut Battle, id: &str, body: &str) -> Vec<Event> {
        order(battle, id, BattleActionKind::Attack, None, Some(body))
    }

    #[test]
    fn the_bare_scale_takes_the_blow_and_moves_and_a_closed_one_burns() {
        let b = balance();
        let mut battle = open("ashenleviathan", party(4), &b);
        let burn = (1000.0 * b.boss_trials.scale_burn) as i32;
        let closed = |battle: &Battle| {
            let on = bare(battle);
            (0..3).map(|n| format!("boss-body-{n}")).find(|id| *id != on).unwrap()
        };
        let wrong = closed(&battle);
        strike_at(&mut battle, "h0", &wrong);
        assert_eq!(hp(&battle, "h0"), 1000 - burn);
        assert_eq!(hp(&battle, &wrong), 30, "a scale was worn down");
        strike(&mut battle, "h1");
        assert_eq!((hp(&battle, "h1"), battle.opened().unwrap().done), (1000, 0.0));
        for n in 0..4 {
            assert!(battle.open_trial().is_some(), "{n} was enough");
            let on = bare(&battle);
            strike_at(&mut battle, "h2", &on);
            if battle.open_trial().is_some() {
                assert_ne!(bare(&battle), on, "it stayed bare");
            }
        }
        assert!(battle.open_trial().is_none() && lies_open(&battle));
        assert_eq!(hp(&battle, "h2"), 1000);
        assert!((0..3).all(|n| !battle.fighters[at(&battle, &format!("boss-body-{n}"))].alive));
    }

    #[test]
    fn a_blow_at_everything_finds_no_scale_and_burns_nobody() {
        let b = balance();
        let mut battle = open("ashenleviathan", party(2), &b);
        battle.fighters[0].class_key = "phoenix_guard".into();
        battle.fighters[0].level = 100;
        order(&mut battle, "h0", BattleActionKind::Skill, Some("purging_light"), None);
        assert_eq!((hp(&battle, "h0"), battle.opened().unwrap().done), (1000, 0.0));
    }

    /// Auto-battle aims at the first living enemy, whichever that is.
    #[test]
    fn one_scale_struck_again_and_again_never_answers() {
        let b = balance();
        for seed in 0..30 {
            for n in 0..3 {
                for heroes in [1, 4] {
                    let mut battle = facing("ashenleviathan", party(heroes), &b);
                    (0..seed).for_each(|_| { battle.next_rand_unit(); });
                    battle.tick();
                    for turn in 0..12 {
                        battle.fighters[0].hp = 1000;
                        strike_at(&mut battle, &format!("h{}", turn % heroes), &format!("boss-body-{n}"));
                        battle.fighters[turn % heroes].hp = 1000;
                    }
                    assert_eq!(said(&run_out(&mut battle), "trial_missed"), 1);
                }
            }
        }
    }

    #[test]
    fn those_who_stand_are_asked_only_for_what_they_can_give() {
        let b = balance();
        for leaves in [false, true] {
            let gone = |battle: &mut Battle, h: usize| {
                if leaves {
                    battle.set_away(&format!("h{h}"));
                } else {
                    battle.fall(h);
                }
            };
            let mut battle = open("rustfang", party(3), &b);
            for h in ["h0", "h1"] {
                defend(&mut battle, h);
                strike(&mut battle, h);
            }
            assert!(battle.open_trial().is_some());
            gone(&mut battle, 2);
            assert_eq!(said(&battle.tick(), "trial_answered"), 1, "plates, leaves {leaves}");

            let mut battle = open("ashenleviathan", party(3), &b);
            for _ in 0..2 {
                let on = bare(&battle);
                strike_at(&mut battle, "h0", &on);
            }
            assert!(battle.open_trial().is_some());
            gone(&mut battle, 2);
            assert_eq!(said(&battle.tick(), "trial_answered"), 1, "scales, leaves {leaves}");
        }
    }

    #[test]
    fn a_timeout_neither_starts_nor_ends_a_guard() {
        let b = balance();
        let mut battle = open("ironmaw", party(2), &b);
        for (ordered, stands) in [(false, false), (true, true)] {
            if ordered {
                defend(&mut battle, "h0");
            }
            let mut res = battle.resolve_defend(0, None, true);
            battle.trial_note_turn(0, None, &mut res);
            assert_eq!(battle.trial.as_ref().unwrap().stance.contains(&0), stands);
        }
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
    }

    #[test]
    fn a_turn_nobody_ordered_neither_answers_nor_offends() {
        let b = balance();
        let mut battle = facing("miredrowned", party(1), &b);
        battle.tick();
        let mut res = battle.trial_words(0, None, Vec::new());
        battle.trial_note_turn(0, None, &mut res);
        assert_eq!(battle.opened().unwrap().done, 0.0);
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
