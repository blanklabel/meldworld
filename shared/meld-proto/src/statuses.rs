//! Which lasting conditions are AFFLICTIONS and which are BOONS — one classification both
//! sides read.
//!
//! It decides two rules that pull in opposite directions:
//!
//! - **An affliction does not wear off.** Poison, a web, a mark: these hold until something
//!   removes them, so a party that catches one has to spend a turn on it instead of waiting
//!   out a timer. Outlasting a debuff by standing still is not a decision.
//! - **A boon does.** Haste, a Barrier, Regen — these expire and decay on purpose. A boon that
//!   never faded would make the opening turns of a fight the whole fight, and every buff in
//!   the game a thing you stack once and forget.
//!
//! It lives in `meld-proto` because the client colours a cell by condition and the server
//! decides expiry, and those two disagreeing is how a hero ends up rendered as poisoned by an
//! effect the engine already dropped. The client's palette used to carry its own hard-coded
//! list of names — the same "two lists, one goes stale" trap that shipped an ability menu
//! naming a class's abandoned kit.

/// What takes health off whoever has it, a little at a time.
pub const WEARS_DOWN: &[&str] = &["poison", "burn", "wasting"];

/// Conditions that are done TO a fighter and must be cured.
pub const AFFLICTIONS: &[&str] = &[
    // Damage over time.
    "poison", "burn", "wasting",
    // Slows — every rate cut the engine applies (`status_slow_mult` and the Psyker's tiers).
    "slowed", "web", "chill", "bind",
    // Being easier to hit, or worse at hitting.
    "marked", "distracted", "blinded",
    // Fear and rage: someone else is steering you.
    "dread", "frenzied", "confused",
    // Held still. Its own thing, and the most dangerous: a whole party paralyzed is dead.
    "paralyzed",
];

/// Conditions a fighter WANTS, which fade on purpose.
pub const BOONS: &[&str] = &[
    "hasted", "barrier", "regen", "evasion", "insight", "gauge_guard",
    // What a fighter that GUARDED carries until its own next turn: its gauge fills faster.
    // It is not on a timer like the rest — it is spent by the turn it bought — but it is
    // still a boon, so a client colouring by condition tints it as one.
    "braced",
    "steadied",
];

/// `fading:<ms left>:<HP below zero>`: a blow has killed this fighter and its HP is running out.
/// Neither an affliction nor a boon: no cure lifts it, and only healing stops it.
pub const FADING: &str = "fading";

/// The whole party was down, and whoever watches over it stood it up again.
pub const RESCUED: &str = "rescued";

/// What the engine reports when a heal stops a fade.
pub const SAVED: &str = "saved";

/// What follows in a blow's effects is the other hand's.
pub const OTHER_HAND: &str = "other_hand";

/// Said of a blow that went straight through a hero's plates (DG-172).
pub const THROUGH: &str = "through";

/// A plate took the whole of a blow and broke.
pub const BLOCKED: &str = "blocked";

/// Enemies stand on two or more sides of this fighter's side, so its back row has no cover.
pub const SURROUNDED: &str = "surrounded";

/// Gone into a rift: nothing reaches a Rift Knight until it is out again.
pub const PHASED: &str = "phased";

/// Said of a blow put in from behind something busy winding up (DG-171).
pub const FROM_BEHIND: &str = "from_behind";

/// The one a pack has marked, and goes for together.
pub const HUNTED: &str = "hunted";

/// Nothing kills it: the boss of the garden's last floor.
pub const UNBEATABLE: &str = "unbeatable";

/// `seen:<entity id>`: which body on the map this creature is, so it looks the same in the fight.
pub const SEEN_TOKEN: &str = "seen:";

/// What a Learner has learned to shrug off: a damage type (DG-89).
pub const LEARNED_TOKEN: &str = "learned:";

/// On a hero whose last turn was a blow, where a second one running will cost it (DG-100).
pub const AGAIN: &str = "again";

/// `wears:<class>`, on an Echo: the hero it is a copy of.
pub const WEARS_TOKEN: &str = "wears:";

/// `late:<left>/<of>`, on the hero a blow already swung is still on its way to.
pub const LATE_TOKEN: &str = "late:";

/// Worn by one that has yet to go back to how it began.
pub const UNDOES: &str = "undoes";

/// Worn by Ometus when he came to the fight having seen what the party does most.
pub const FORESEEN: &str = "foreseen";

/// The Signalman's lamp is on this hero (DG-95).
pub const LIT: &str = "lit";

/// Worn by a Signalman: nothing stops its blow.
pub const LAMP: &str = "lamp";

/// `heat:<now>:<at>`: a Boiler bursts when the first reaches the second.
pub const HEAT_TOKEN: &str = "heat:";

/// `plate:<blows>:<of>`: how many heroes have struck a Waiter, and how many he waits for (DG-97).
pub const PLATE_TOKEN: &str = "plate:";

/// This hero has struck a Waiter who is still waiting. A second blow from them spills it.
pub const SERVED: &str = "served";

/// A Chair has hold of this hero.
pub const HELD: &str = "held";

/// `courses:<eaten>:<of>`: a Guest gets up once the first reaches the second.
pub const COURSES_TOKEN: &str = "courses:";

/// Worn by Slake when the party took too much from his table.
pub const GREEDY: &str = "greedy";

/// Worn by Termina when a Winder got away to her.
pub const WOUND_UP: &str = "wound_up";

/// Full of spores (DG-96): its turns are lost until somebody strikes it.
pub const SPORED: &str = "spored";

/// `regrow:<tenths>`: a Triplet that fell, and how much of its HP it has grown back.
pub const REGROW_TOKEN: &str = "regrow:";

/// `pod:<tenths>`: a Sower's pod, and how near it is to hatching.
pub const POD_TOKEN: &str = "pod:";

/// `halved:<n>`: a slime that has come apart this many times. Every half wears it.
pub const HALVED_TOKEN: &str = "halved:";

/// `off:<combatant id>`: whose body this one came out of, so it can be seen to.
pub const OFF_TOKEN: &str = "off:";

/// `called:<combatant id>`: whose howl this one came to. It runs in from outside the fight.
pub const CALLED_TOKEN: &str = "called:";

/// Worn by Nestiph while something raised on her floor is still up.
pub const IN_BLOOM: &str = "in_bloom";

/// Whether `name` is an affliction — and therefore whether it needs curing rather than
/// waiting out. Unknown conditions are treated as BOONS, because the failure mode matters:
/// a new boon mistaken for an affliction becomes permanent and breaks every fight, while a
/// new affliction mistaken for a boon merely keeps the old expiring behaviour.
pub fn is_affliction(name: &str) -> bool {
    AFFLICTIONS.contains(&name)
}

pub fn is_boon(name: &str) -> bool {
    BOONS.contains(&name)
}


/// What KIND of affliction something is, and therefore what lifts it.
///
/// A cure answers a condition, not a checklist: a poultice draws venom out and has nothing to
/// say about being blinded, and a draught that cleared everything for the price of a salve
/// would make every affliction in the game a non-event. Only a **Panacea** answers all four,
/// and it is priced like it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    /// Something is in your blood or on your skin, and it is burning through you.
    Venom,
    /// Something is holding you: webbed, chilled, bound, slowed.
    Bindings,
    /// You cannot see straight, or you are lit up for everyone else.
    Senses,
    /// Someone else is steering: dread, or a rage that is not yours.
    Mind,
    /// Everything. A Panacea, and nothing cheaper.
    All,
}

/// Which family an affliction belongs to. `None` for anything that is not an affliction.
pub fn family_of(name: &str) -> Option<Family> {
    Some(match name {
        "poison" | "burn" | "wasting" => Family::Venom,
        // Paralysis is a binding taken to its end — the same answer frees you.
        "slowed" | "web" | "chill" | "bind" | "paralyzed" => Family::Bindings,
        "marked" | "distracted" | "blinded" => Family::Senses,
        // Someone else is steering: afraid, enraged, or turned around.
        "dread" | "frenzied" | "confused" => Family::Mind,
        _ => return None,
    })
}

/// Whether a cure of `family` lifts `name`.
pub fn cures(family: Family, name: &str) -> bool {
    match family_of(name) {
        None => false,
        Some(_) if family == Family::All => true,
        Some(f) => f == family,
    }
}


/// Conditions a **physical blow** knocks out of someone — theirs or yours.
///
/// Being struck brings you round. It is the answer that is not a bottle: a martial party with
/// no mender can still slap a frightened ally back into the fight, and the same is true of the
/// creature you are hitting, so it cuts both ways.
pub const CLEARED_BY_A_HIT: &[&str] = &["dread", "confused"];

/// Conditions that **healing** ends. A frenzy is someone else steering; care takes the wheel
/// back, which is what makes a mender the answer to it rather than a damage race.
pub const CLEARED_BY_HEALING: &[&str] = &["frenzied"];

/// Conditions that healing ends only when **somebody else** does it (DG-22). A wasting
/// drains faster than a hero can mend itself, so a hero fighting alone has no answer to it
/// and a party with a healer has an easy one: it is how a fight asks for a healer.
pub const CLEARED_BY_ANOTHERS_HEALING: &[&str] = &["wasting"];

#[cfg(test)]
mod tests {
    use super::*;

    /// A condition cannot be both, and the two lists are the whole vocabulary — a name in
    /// neither silently keeps the old timer, so this is what makes adding one deliberate.
    #[test]
    fn nothing_is_both_a_curse_and_a_blessing() {
        for a in AFFLICTIONS {
            assert!(!BOONS.contains(a), "{a} is listed as both");
            assert!(is_affliction(a) && !is_boon(a));
        }
        for b in BOONS {
            assert!(is_boon(b) && !is_affliction(b));
        }
    }

    /// Every affliction must be curable BY SOMETHING, or it is a permanent condition wearing
    /// a cure's clothes.
    #[test]
    fn every_affliction_belongs_to_a_family() {
        for a in AFFLICTIONS {
            let f = family_of(a).unwrap_or_else(|| panic!("{a} has no family, so nothing cures it"));
            assert!(cures(f, a), "{a}'s own family does not cure it");
            assert!(cures(Family::All, a), "a Panacea should answer {a}");
            // …and a cure is SPECIFIC: some other family must not lift it.
            let other = [Family::Venom, Family::Bindings, Family::Senses, Family::Mind]
                .into_iter()
                .find(|o| *o != f)
                .unwrap();
            assert!(!cures(other, a), "{a} is lifted by {other:?}, which cures everything");
        }
        assert!(family_of("hasted").is_none(), "a boon should have no cure family");
    }

    #[test]
    fn nothing_but_healing_stops_a_fade() {
        for word in [FADING, SAVED] {
            assert!(!is_affliction(word) && !is_boon(word) && !cures(Family::All, word), "{word}");
        }
    }

    /// The safe default is "boon", so an unrecognised condition keeps expiring rather than
    /// becoming a permanent one nobody can remove.
    #[test]
    fn an_unknown_condition_is_not_a_permanent_curse() {
        assert!(!is_affliction("something_new"));
    }
}
