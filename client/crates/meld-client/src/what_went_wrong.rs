//! DG-182: what a party did wrong in the fight that put it down, for Tansy to say (`guide`).

use meld_proto::abilities::{Tell, Told};

use super::*;
use crate::goal_hud::SALVE;
use meld_client::net::HitEffect;

/// Told more than this at once, nobody takes any of it in.
const AT_ONCE: usize = 3;
/// So many levels over the party's best is too strong for it.
const TOO_FAR_ABOVE: i32 = 4;
const RESISTED_A_LOT: u32 = 3;

#[derive(Default, Clone, Debug)]
pub(crate) struct Wrongs {
    began_hurt: bool,
    /// Something far above the party: its name and level, and the party's best.
    outmatched: Option<(String, i32, i32)>,
    surrounded: bool,
    resisted: u32,
    /// Who bit somebody that was not guarding.
    bitten: Option<String>,
    /// Who was hit while swollen.
    burst: Option<String>,
    /// Whose heavy blow landed that breaking its plates, or a critical hit, would have stopped.
    let_land: Option<(String, Tell)>,
}

fn told(c: &CombatantView) -> Option<Tell> {
    Told::read(&c.statuses).map(|t| t.tell)
}

/// What `actor` just did, while the wind-up it may have been is still on record.
pub(crate) fn note(battle: &mut BattleData, actor: &str, effects: &[HitEffect]) {
    let ours = |id: &str| battle.your_ids.iter().any(|h| h == id);
    let hurt = |e: &&HitEffect| e.kind.eq_ignore_ascii_case("damage") && e.amount.unwrap_or(0) > 0;
    let mut wrongs = battle.wrongs.clone();
    if ours(actor) {
        let mut struck = effects.iter().filter(|e| !ours(&e.target)).filter_map(|e| battle.view(&e.target));
        if let Some(foe) = struck.find(|c| told(c) == Some(Tell::Swell)) {
            wrongs.burst = Some(foe.name.clone());
        }
        wrongs.resisted += u32::from(effects.iter().any(|e| e.status.as_deref() == Some("steadied")));
    } else if let Some(foe) = battle.view(actor).filter(|_| battle.windups.iter().any(|w| w.who == actor)) {
        let mut hit = effects.iter().filter(hurt).filter(|e| ours(&e.target)).peekable();
        let open = |id: &str| battle.view(id).is_some_and(|c| !c.statuses.iter().any(|s| s == "braced"));
        match told(foe) {
            Some(Tell::Jaws) if hit.any(|e| open(&e.target)) => wrongs.bitten = Some(foe.name.clone()),
            Some(tell @ (Tell::Plates | Tell::Eye)) if hit.peek().is_some() => wrongs.let_land = Some((foe.name.clone(), tell)),
            _ => {}
        }
    }
    let caught = |c: &CombatantView| c.statuses.iter().any(|s| s == meld_proto::statuses::SURROUNDED);
    wrongs.surrounded |= battle.your_ids.iter().filter_map(|h| battle.view(h)).any(caught);
    battle.wrongs = wrongs;
}

/// What the party could have drunk in the fight.
pub(crate) fn salves_to_hand(bag: &RunBackpack) -> i32 {
    bag.pouches.iter().flatten().filter(|(kind, _)| kind == SALVE).map(|(_, n)| *n).sum()
}

impl Wrongs {
    pub(crate) fn at_the_start(battle: &BattleData) -> Self {
        let ours = || battle.your_ids.iter().filter_map(|h| battle.view(h));
        let (hp, max) = ours().fold((0, 0), |(hp, max), c| (hp + c.hp, max + c.max_hp));
        let best = ours().map(|c| c.level).max().unwrap_or(1);
        let worst = battle.combatants.iter().filter(|c| !c.is_player).max_by_key(|c| c.level);
        let outmatched = worst.filter(|c| c.level >= best + TOO_FAR_ABOVE).map(|c| (c.name.clone(), c.level, best));
        Wrongs { began_hurt: (hp as f32) < max as f32 * delve_coach::HURT, outmatched, ..default() }
    }

    /// The worst of it first: too strong a creature, a move with an answer, then what was never used, then where and
    /// when the party chose to fight.
    pub(crate) fn say(&self, salves: i32) -> String {
        let mut all: Vec<String> = Vec::new();
        if let Some((name, theirs, ours)) = &self.outmatched {
            all.push(format!(
                "You're too low a level for this one: the {name} is level {theirs}, and your best hero is level {ours}. \
                 Beat easier packs first."
            ));
        }
        if let Some(name) = &self.bitten {
            all.push(format!(
                "The {name} bit somebody who wasn't guarding. When the teeth close round a hero's feet, Defend [D] with them."
            ));
        }
        if let Some(name) = &self.burst {
            all.push(format!("Somebody hit the {name} while it was swollen, and it burst. Leave it alone until it goes flat."));
        }
        match &self.let_land {
            Some((name, Tell::Plates)) => all.push(format!(
                "The {name}'s big blow landed with its stone plates still up. Everybody hit it until the last one breaks."
            )),
            Some((name, _)) => all.push(format!(
                "The {name}'s big blow landed. While its eye is open, keep hitting it: one critical hit shuts it."
            )),
            None => {}
        }
        if salves > 0 {
            let some = if salves == 1 { "a Bloom Salve".to_string() } else { format!("{salves} Bloom Salves") };
            all.push(format!("You still have {some} nobody drank. Choose Item [I] as soon as a hero is under half."));
        }
        if self.surrounded {
            all.push("You had packs on more than one side. Finish one pack before you go near another.".into());
        }
        if self.began_hurt {
            all.push("You were already hurt when it began. Heal up before you walk into a fight.".into());
        }
        if self.resisted >= RESISTED_A_LOT {
            all.push("It resisted a lot of your hits. Try a skill, or a different weapon.".into());
        }
        if salves == 0 && !all.is_empty() {
            all.push("And you had no Bloom Salves to drink. Look in chests and at the inn, and give every hero a few.".into());
        }
        if all.is_empty() {
            all.push(
                "You did nothing foolish: they're just stronger than you for now. Beat easier packs first to gain \
                 levels, and wear the best of what you find."
                    .into(),
            );
        }
        all.truncate(AT_ONCE);
        all.join("\n\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(id: &str, statuses: &[&str]) -> CombatantView {
        CombatantView {
            id: id.into(),
            name: if id == "m1" { "Thornback Boar" } else { "Ada" }.into(),
            hp: 50,
            max_hp: 100,
            gauge: 0.0,
            is_player: id != "m1",
            player_id: None,
            level: 1,
            statuses: statuses.iter().map(|s| s.to_string()).collect(),
        }
    }

    fn fight(hero: &[&str], foe: &[&str], winding: bool) -> BattleData {
        let up = turn_preview::WindupView { who: "m1".into(), target: None, left: 0.0, total: 3.0 };
        BattleData {
            your_ids: vec!["h1".into()],
            combatants: vec![body("h1", hero), body("m1", foe)],
            windups: winding.then_some(up).into_iter().collect(),
            ..default()
        }
    }

    fn hit(target: &str) -> HitEffect {
        HitEffect { target: target.into(), kind: "damage".into(), amount: Some(9), hp_after: 1, crit: false, modifier: None, status: None }
    }

    fn after(mut b: BattleData, actor: &str, target: &str) -> String {
        note(&mut b, actor, &[hit(target)]);
        b.wrongs.say(0)
    }

    #[test]
    fn a_heavy_blow_is_blamed_on_whatever_would_have_answered_it() {
        assert!(after(fight(&[], &["tell:jaws"], true), "m1", "h1").contains("Defend [D]"));
        assert!(after(fight(&[], &["tell:plates:2:4"], true), "m1", "h1").contains("plates"));
        assert!(after(fight(&[], &["tell:eye"], true), "m1", "h1").contains("critical"));
        assert!(after(fight(&[], &["tell:swell"], true), "h1", "m1").contains("swollen"));
    }

    #[test]
    fn nobody_is_blamed_for_what_they_did_right() {
        let blameless = Wrongs::default().say(0);
        assert!(blameless.contains("nothing foolish"));
        assert_eq!(after(fight(&["braced"], &["tell:jaws"], true), "m1", "h1"), blameless, "they guarded");
        assert_eq!(after(fight(&[], &[], false), "m1", "h1"), blameless, "an ordinary blow");
        assert_eq!(after(fight(&[], &["tell:plates:2:4"], true), "h1", "m1"), blameless, "breaking the plates");
    }

    #[test]
    fn it_says_when_the_party_was_too_low_a_level() {
        let mut b = fight(&[], &[], false);
        b.combatants[1].level = 1 + TOO_FAR_ABOVE;
        b.combatants[0].hp = 100;
        let said = Wrongs::at_the_start(&b).say(1);
        assert!(said.starts_with("You're too low a level") && said.contains("level 5") && said.contains("a Bloom Salve"), "{said}");
        assert!(Wrongs::at_the_start(&b).say(0).contains("no Bloom Salves"));
        b.combatants[1].level -= 1;
        assert!(Wrongs::at_the_start(&b).outmatched.is_none());
    }

    #[test]
    fn it_says_the_worst_three_things_and_no_more() {
        let mut b = fight(&[meld_proto::statuses::SURROUNDED], &["tell:jaws"], true);
        b.combatants[0].hp = 40;
        b.wrongs = Wrongs::at_the_start(&b);
        note(&mut b, "m1", &[hit("h1")]);
        let said = b.wrongs.say(2);
        assert!(said.contains("teeth") && said.contains("2 Bloom Salves") && said.contains("more than one side"), "{said}");
        assert!(!said.contains("already hurt"), "{said}");
        let without = Wrongs { bitten: None, ..b.wrongs.clone() }.say(0);
        assert!(without.contains("more than one side") && without.contains("already hurt"), "{without}");
    }
}
