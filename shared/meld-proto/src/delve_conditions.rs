//! What a player can make harder about a run of the deep delve before setting out (CANON D30,
//! `docs/behaviors/dungeons.md`). They stack: a run has a number of them on, and a number
//! means that one and every one before it.
//!
//! Which are open is kept with an account's unlocks. Beating the delve with none on opens the
//! first, and beating it with exactly `n` on opens the next.
//!
//! Not to be confused with `crate::statuses`, the poison and dread a fighter can be under.

use crate::unlocks::UnlockKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DelveCondition {
    /// The unlock that opens it.
    pub key: &'static str,
    pub name: &'static str,
    /// What it changes, in one short sentence.
    pub says: &'static str,
    /// Its picture on the item sheet.
    pub icon: &'static str,
    /// Whether it changes anything yet. A run with one on that does not is an ordinary run, so
    /// beating the delve on it opens nothing.
    pub built: bool,
}

/// In the order they stack.
pub const CONDITIONS: &[DelveCondition] = &[
    DelveCondition {
        key: "condition_journey",
        name: "Hero's Journey",
        says: "Set out with one hero. The rest of your party is somewhere below.",
        icon: "cond_journey",
        built: false,
    },
    DelveCondition {
        key: "condition_carry",
        name: "Only What You Can Carry",
        says: "There is no party bag. What your heroes cannot carry stays behind.",
        icon: "cond_carry",
        built: false,
    },
    DelveCondition {
        key: "condition_not_naive",
        name: "Monsters Aren't Naive",
        says: "Creatures know everything from the first floor on.",
        icon: "cond_not_naive",
        built: false,
    },
    DelveCondition {
        key: "condition_only_reds",
        name: "Only Reds",
        says: "Every piece that drops is red, and more of them drop. None of it comes home.",
        icon: "cond_only_reds",
        built: false,
    },
];

/// The one delve that takes them.
pub const DELVE: &str = crate::delves::DEEP;

pub fn takes_them(delve: Option<&str>) -> bool {
    delve == Some(DELVE)
}

/// How many an account may have on at once.
pub fn open_to(owned: &[String]) -> u8 {
    CONDITIONS.iter().take_while(|c| owned.iter().any(|o| o == c.key)).count() as u8
}

/// The ones that `n` of them means.
pub fn on(n: u8) -> &'static [DelveCondition] {
    &CONDITIONS[..usize::from(n).min(CONDITIONS.len())]
}

/// Whether beating the delve with `n` on counts for the next.
pub fn counts(n: u8) -> bool {
    on(n).iter().all(|c| c.built)
}

/// What a player does to open the condition at `i`, counted from 0.
pub fn how_to_open(i: usize) -> String {
    match i.checked_sub(1).and_then(|before| CONDITIONS.get(before)) {
        None => "Beat floor 10 of The Underfold.".to_string(),
        Some(before) => format!("Beat floor 10 with {} on.", before.name),
    }
}

/// The condition an unlock opens, counted from 0.
pub fn opened_by(kind: UnlockKind) -> Option<usize> {
    match kind {
        UnlockKind::DelveCondition(n) => usize::from(n).checked_sub(1),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::unlocks::{granted_by, unlock, Milestone, Trigger, UNLOCKS};

    fn beat(owned: &mut Vec<String>, conditions: u8) -> usize {
        let new = granted_by(Milestone::DelveBeaten { conditions }, owned);
        owned.extend(new.iter().map(|u| u.key.to_string()));
        new.len()
    }

    #[test]
    fn each_opens_only_by_beating_the_delve_with_exactly_the_ones_before_it() {
        let mut owned = Vec::new();
        assert_eq!(open_to(&owned), 0);
        for early in 1..=CONDITIONS.len() as u8 {
            assert_eq!(beat(&mut owned, early), 0, "nothing opens before the plain delve is beaten");
        }
        for n in 0..CONDITIONS.len() as u8 {
            for wrong in (0..=CONDITIONS.len() as u8).filter(|w| *w != n) {
                assert_eq!(beat(&mut owned, wrong), 0, "{wrong} on opened something when {n} were open");
            }
            assert_eq!(beat(&mut owned, n), 1);
            assert_eq!(open_to(&owned), n + 1);
        }
        assert_eq!(beat(&mut owned, CONDITIONS.len() as u8), 0, "there is nothing past the last");
    }

    #[test]
    fn a_gap_in_what_is_owned_opens_nothing_past_it() {
        assert_eq!(open_to(&["condition_carry".to_string()]), 0);
    }

    #[test]
    fn every_condition_has_its_own_unlock_in_the_same_order() {
        for (i, c) in CONDITIONS.iter().enumerate() {
            let u = unlock(c.key).unwrap_or_else(|| panic!("{} has no unlock", c.key));
            assert_eq!(opened_by(u.kind), Some(i));
            assert_eq!(u.name, c.name);
            assert_eq!(u.trigger, Trigger::DelveBeaten { conditions: i as u8 });
            assert_eq!(u.requires, i.checked_sub(1).map(|b| CONDITIONS[b].key));
            assert_eq!(u.trigger_text, how_to_open(i));
        }
        let unlocks = UNLOCKS.iter().filter(|u| opened_by(u.kind).is_some()).count();
        assert_eq!(unlocks, CONDITIONS.len());
    }

    #[test]
    fn one_that_changes_nothing_yet_does_not_count() {
        assert!(counts(0), "the plain delve always counts");
        for n in 1..=CONDITIONS.len() as u8 {
            assert_eq!(counts(n), CONDITIONS[..usize::from(n)].iter().all(|c| c.built));
        }
    }
}
