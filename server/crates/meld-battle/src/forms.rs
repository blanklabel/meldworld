//! A creature that piles itself into one shape after another (DG-87).

use super::*;
use meld_proto::abilities::Form;

pub(super) fn speed(tune: &meld_balance::Forms, form: Form) -> f64 {
    match form {
        Form::Heap => 1.0,
        Form::Giant => tune.giant_speed_mult,
        Form::Beast => tune.beast_speed_mult,
        Form::Heads => tune.heads_speed_mult,
    }
}

impl Battle {
    /// Whether `a` is something it can do in the shape, and the stage, it is in.
    pub(super) fn in_form(&self, i: usize, a: &MonsterAbility) -> bool {
        (a.form.is_none() || a.form == self.fighters[i].form) && self.in_stage(i, &a.ability_kind) && self.has_the_part_for(i, &a.ability_kind)
    }

    pub(super) fn form_modifier(&self, i: usize, ty: DamageType) -> f64 {
        match self.fighters[i].form.and_then(Form::weak_and_strong) {
            Some((weak, _)) if weak == ty => self.form_tune.weak_mult,
            Some((_, strong)) if strong == ty => self.form_tune.shrug_mult,
            _ => 1.0,
        }
    }

    /// Whether its book has a page for more than one shape.
    pub(super) fn changes_form(&self, i: usize) -> bool {
        self.fighters[i].abilities.iter().any(|a| a.form.is_some())
    }

    /// Into `form`, or whichever it was not just in.
    pub(super) fn take_form(&mut self, i: usize, form: Option<Form>, events: &mut Vec<Event>) {
        if !self.changes_form(i) || !self.fighters[i].alive || self.ended {
            return;
        }
        let worn = self.fighters[i].form;
        let next = form.unwrap_or_else(|| {
            let mut left: Vec<Form> = Form::SHAPES.into_iter().filter(|f| !self.forms_worn.contains(f)).collect();
            if left.is_empty() {
                self.forms_worn.clear();
                left = Form::SHAPES.into_iter().filter(|f| Some(*f) != worn).collect();
            }
            let pick = (self.next_rand_unit() * left.len() as f64) as usize;
            left[pick.min(left.len() - 1)]
        });
        if worn == Some(next) {
            return;
        }
        if next != Form::Heap {
            self.forms_worn.push(next);
        }
        let f = &mut self.fighters[i];
        f.form = Some(next);
        f.channel = None;
        f.target_profile = match next {
            Form::Beast => TargetProfile::Weakest,
            _ => TargetProfile::Random,
        };
        let effects = vec![self.trial_effect(i, "form_taken")];
        events.push(Event::Resolved(self.trial_words(i, Some(next.shout().to_string()), effects)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn him() -> Battle {
        let b = Balance::load_default().unwrap();
        let hero = |id: &str| {
            Fighter::new(id.into(), CombatantKind::Player, Some("p".into()), Some("explorer".into()), 20, 100_000, 10, 0, 40)
        };
        let mut boss =
            Fighter::new("boss".into(), CombatantKind::Monster, None, Some("verdant_ooze".into()), 100, 100_000, 100, 0, 90);
        boss.boss_kind = "allfather".into();
        boss.faction = "slime".into();
        let page = |kind: &str, form| MonsterAbility {
            ability_kind: kind.into(),
            callout_text: kind.into(),
            weight: 5,
            cooldown_ticks: 0,
            telegraph_ticks: 0,
            when: None,
            min_level: 1,
            form,
            tell: None,
            effects: vec![],
        };
        boss.abilities = Form::SHAPES.map(|f| page(f.token(), Some(f))).into_iter().chain([page("any", None)]).collect();
        let mut battle = Battle::new("b".into(), EncounterClass::Standard, vec![hero("h0"), hero("h1")], vec![boss], &b, 7);
        battle.skip_opening();
        battle
    }

    #[test]
    fn it_wears_every_shape_before_it_wears_one_twice() {
        let mut battle = him();
        assert_eq!(battle.fighters[2].form, Some(Form::Heap), "it starts as a heap");
        let mut seen = Vec::new();
        for _ in 0..9 {
            let mut events = Vec::new();
            battle.take_form(2, None, &mut events);
            assert_eq!(events.len(), 1, "it says so");
            let now = battle.fighters[2].form.unwrap();
            assert_ne!(seen.last(), Some(&now));
            seen.push(now);
        }
        for three in seen.chunks(3) {
            assert!(Form::SHAPES.iter().all(|f| three.contains(f)), "{three:?}");
        }
    }

    #[test]
    fn a_shape_fights_its_own_way_and_has_its_own_weak_place() {
        let mut battle = him();
        for form in Form::SHAPES {
            battle.take_form(2, Some(form), &mut Vec::new());
            let own: Vec<&str> = battle.fighters[2]
                .abilities
                .iter()
                .filter(|a| battle.in_form(2, a))
                .map(|a| a.ability_kind.as_str())
                .collect();
            assert_eq!(own, [form.token(), "any"]);
            let (weak, strong) = form.weak_and_strong().unwrap();
            assert!(battle.modifier_for(2, weak).0 > 1.0 && battle.modifier_for(2, strong).0 < 1.0);
        }
    }

    #[test]
    fn nothing_else_has_a_shape_to_change() {
        let mut battle = him();
        assert_eq!(battle.fighters[0].form, None);
        battle.take_form(0, None, &mut Vec::new());
        assert_eq!(battle.fighters[0].form, None);
    }
}
