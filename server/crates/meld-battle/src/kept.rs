//! What a boss builds up as its fight goes on (DG-209, docs/proposals/boss-stages.md), and the
//! bodies that stay by it between its moves. Nothing here runs for a boss that is not in
//! [`trials::builds`].

use super::*;
use meld_proto::trials::{self, Bodies, Built};

/// Bodies that stay until they are put down, or until a move of its boss is answered.
#[derive(Default)]
pub(super) struct Kept {
    pub(super) bodies: Vec<usize>,
    /// Turns of its own since it last called one, or picked one up.
    pub(super) turns: u32,
    /// Plates it has got back.
    pub(super) plates: usize,
}

impl Battle {
    pub(super) fn builds(&self) -> Option<Built> {
        self.trial.as_ref().and_then(|t| trials::builds(&self.fighters[t.boss].boss_kind))
    }

    pub(super) fn kept(&self) -> Vec<usize> {
        let up = |i: &usize| self.fighters[*i].alive && self.fighters[*i].fade.is_none();
        self.trial.as_ref().map_or_else(Vec::new, |t| t.stages.kept.bodies.iter().copied().filter(up).collect())
    }

    /// Steps of power it has now.
    pub(super) fn built(&self) -> usize {
        match self.builds() {
            Some(Built::Shades) => self.kept().len(),
            Some(Built::Plates) => self.plates_worn(),
            Some(Built::Voices) => self.voices(),
            Some(Built::Cinders | Built::Parts | Built::Growth) => self.kept().len(),
            Some(Built::Heat) => self.heat(),
            Some(Built::Appetite) => self.appetite(),
            Some(Built::Past) => self.shades().len(),
            None => 0,
        }
    }

    /// Added to what it casts. Its plain blow is as it was.
    pub(super) fn built_power(&self, boss: usize) -> f64 {
        let Some(t) = self.trial.as_ref().filter(|t| t.stages.casting && self.strikes(boss)) else {
            return 1.0;
        };
        let steps = self.built().min(t.stages.tune.power_steps as usize);
        1.0 + t.stages.tune.built_per_step * steps as f64
    }

    /// The bodies of a move, those already standing among them.
    pub(super) fn gather(&mut self, boss: usize, kind: Bodies, template: &Fighter) -> Vec<usize> {
        if self.builds().is_none() {
            return self.summon(boss, kind, template);
        }
        let mut all = self.kept();
        if all.len() < kind.count {
            let new = self.summon(boss, Bodies { count: kind.count - all.len(), ..kind }, template);
            all.extend(new);
        }
        if let Some(t) = self.trial.as_mut() {
            t.stages.kept = Kept { bodies: all.clone(), ..Kept::default() };
        }
        all
    }

    /// One more, on a turn of its own that opens no move. It costs the boss nothing.
    pub(super) fn call_another(&mut self, boss: usize) {
        let up = self.kept();
        let Some(Built::Shades) = self.builds() else { return };
        let Some(t) = self.trial.as_mut().filter(|t| t.boss == boss && t.open.is_none()) else { return };
        t.stages.kept.turns += 1;
        let (every, most) = (t.stages.tune.shade_every_turns, t.stages.tune.shades_most);
        if t.stages.kept.turns < every || up.len() >= most {
            return;
        }
        let kind = t.first_bodies();
        let Some((kind, body)) = kind.zip(t.body.clone()) else { return };
        self.gather(boss, Bodies { count: up.len() + 1, ..kind }, &body);
    }
}
