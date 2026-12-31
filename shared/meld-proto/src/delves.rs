//! The floors themselves are authored content (`meld-dungeon-content`), which the client
//! does not have. This is the part both sides read: the name a delve goes by in town, and
//! the rule that sends a new account to the gentle one first. `meld-dungeon-content` holds
//! the two lists to each other, so a delve cannot ship without a row here.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Delve {
    /// Its content name, which is what `run.enter_maze` carries.
    pub key: &'static str,
    pub name: &'static str,
    /// What it is for, in a few words, for the district and the lobby.
    pub purpose: &'static str,
}

pub const FIRST: &str = "sunken_garden";

pub const DEEP: &str = "underfold";

pub const DELVES: &[Delve] = &[
    Delve {
        key: FIRST,
        name: "The Sunken Garden",
        purpose: "the first delve: earn your party here",
    },
    Delve {
        key: DEEP,
        name: "The Underfold",
        purpose: "ten floors, deeper and harder",
    },
];

/// The floors under [`DEEP`]'s last (CANON D28). In no list a player can choose from: the only
/// way in is down from there.
pub const BELOW: Delve = Delve {
    key: "still_point",
    name: "The Still Point",
    purpose: "under the Underfold, and the end of it",
};

/// The floor beside one of [`DEEP`]'s deep ones (DG-87). In no list, and nothing may say it is
/// there: the only way in is to follow the slime that knows it.
pub const BESIDE: Delve = Delve {
    key: "gathering",
    name: "The Gathering",
    purpose: "where they all go home to",
};

/// What some runs of [`DEEP`] have in place of one of its floors (DG-200). In no list: it is
/// come upon.
pub const DETOUR: Delve = Delve {
    key: "rabbit_run",
    name: "The Rabbit Run",
    purpose: "a warren, and something that will not be caught",
};

/// The number of [`BELOW`]'s first floor, counted on from the Underfold's last.
pub const BELOW_FROM: u32 = 11;

/// The floor of the first delve, from 1, whose boss opens a wound only another hero closes.
pub const FIRST_WASTING_FLOOR: u32 = 3;

/// The floor of the first delve, from 1, whose fight nobody can win.
pub const LAST_STAND_FLOOR: u32 = 6;

/// What opens the deep delve.
pub const FIRST_DELVE_EARNS: &[&str] = &[crate::unlocks::DELVE_UNDERFOLD];

/// Kept with an account's unlocks, though nothing earns it: the deep delve was open to this
/// account under an earlier rule (two slots and the Hunter, or all four slots), and stays open.
pub const OPEN_BEFORE: &str = "underfold_open";

pub fn by_key(key: &str) -> Option<&'static Delve> {
    DELVES.iter().find(|d| d.key == key)
}

pub fn first_delve_done(owned: &[String]) -> bool {
    let owns = |k: &str| owned.iter().any(|o| o == k);
    owns(OPEN_BEFORE) || FIRST_DELVE_EARNS.iter().all(|k| owns(k))
}

pub fn steer(owned: &[String]) -> &'static str {
    if first_delve_done(owned) {
        DEEP
    } else {
        FIRST
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_account_is_sent_to_the_first_delve_until_it_has_what_it_offers() {
        assert_eq!(steer(&["class_explorer".to_string()]), FIRST);
        let mut owned = vec!["class_explorer".to_string()];
        for k in FIRST_DELVE_EARNS {
            assert_eq!(steer(&owned), FIRST, "still short of {k}");
            owned.push(k.to_string());
        }
        assert_eq!(steer(&owned), DEEP);
        assert!(first_delve_done(&owned));
    }

    #[test]
    fn two_slots_and_the_hunter_open_the_deep_delve_only_for_those_it_was_open_to() {
        let mut owned: Vec<String> = ["class_explorer", "class_hunter", "party_slot_2"].map(String::from).to_vec();
        assert_eq!(steer(&owned), FIRST);
        owned.push(OPEN_BEFORE.into());
        assert_eq!(steer(&owned), DEEP);
        assert!(crate::unlocks::unlock(OPEN_BEFORE).is_none(), "nothing announces it");
    }

    #[test]
    fn a_party_of_four_has_not_finished_until_it_reaches_the_last_stand() {
        let owned: Vec<String> = ["party_slot_2", "party_slot_3", "party_slot_4"].map(String::from).to_vec();
        assert!(!first_delve_done(&owned), "all three join on the way down to it");
    }

    #[test]
    fn finishing_the_first_delve_never_waits_on_a_wipe() {
        for k in FIRST_DELVE_EARNS {
            let u = crate::unlocks::unlock(k).unwrap();
            assert!(
                !matches!(u.trigger, crate::unlocks::Trigger::PartyWipe { .. }),
                "{k}: a player who never loses could never leave the first delve"
            );
        }
    }

    #[test]
    fn what_the_first_delve_earns_is_real_unlocks() {
        for k in FIRST_DELVE_EARNS {
            assert!(crate::unlocks::unlock(k).is_some(), "{k} is no unlock");
        }
    }

    #[test]
    fn both_named_delves_are_listed_and_the_one_below_is_not() {
        assert!(by_key(FIRST).is_some() && by_key(DEEP).is_some());
        assert!(by_key(BELOW.key).is_none());
    }
}
