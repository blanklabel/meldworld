//! The rain the Weeping Colossus stands in through its second stage (DG-207,
//! docs/proposals/boss-stages.md). It mends it, harder for each hero it weeps for, until the chain
//! is answered or fire or holy light finds it.

use super::*;
use meld_proto::trials;

#[derive(Default)]
pub(super) struct Storm {
    /// The health it began the stage with. The rain never gives it more.
    pub(super) most: i32,
    pub(super) dry_until: u64,
    /// Its chain came apart, and it has yet to throw another.
    pub(super) broken: bool,
}

impl stages::Stages {
    /// How hard it is raining: a step, and one more for each hero wept for.
    pub(super) fn rain(&self, tick: u64) -> usize {
        let falls = self.look() == Some(trials::RAIN_LOOK) && !self.storm.broken && tick >= self.storm.dry_until;
        if falls { 1 + self.grief.of.len() } else { 0 }
    }
}

impl Battle {
    /// The rain, on a clock of its own.
    pub(super) fn rain_falls(&mut self, events: &mut Vec<Event>) {
        let now = self.tick_count;
        let Some(t) = self.trial.as_ref().filter(|t| now >= t.stages.turning_until) else { return };
        let (boss, s) = (t.boss, &t.stages);
        let rain = s.rain(now);
        let f = &self.fighters[boss];
        if rain == 0 || !now.is_multiple_of(s.tune.rain_every_ticks) || self.ended || !f.alive || f.fade.is_some() || f.hp >= s.storm.most {
            return;
        }
        let (share, room) = (s.tune.rain_heal * rain as f64, s.storm.most - f.hp);
        let raw = self.scaled_to(boss, share).min(room);
        let effects = self.mend(boss, raw);
        events.push(Event::Resolved(Resolution { damage_type: None, ..self.upkeep_only(boss, effects) }));
    }

    pub(super) fn dry_the_rain(&mut self, res: &Resolution) {
        let now = self.tick_count;
        if !res.damage_type.is_some_and(|ty| trials::DRIES.contains(&ty)) {
            return;
        }
        let Some(boss) = self.trial.as_ref().filter(|t| t.stages.rain(now) > 0).map(|t| t.boss) else { return };
        let him = &self.fighters[boss].combatant_id;
        let by_a_hero = self.idx(&res.actor_id).is_some_and(|i| self.fighters[i].kind == CombatantKind::Player);
        let burned = res.effects.iter().any(|e| e.target_id == *him && matches!(e.kind, EffectKind::Damage) && e.amount.unwrap_or(0) > 0);
        if by_a_hero && burned {
            if let Some(t) = self.trial.as_mut() {
                t.stages.storm.dry_until = now + t.stages.tune.rain_dry_ticks;
            }
        }
    }
}
