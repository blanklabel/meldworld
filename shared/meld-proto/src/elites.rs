//! What sorts of elite there are, and what a creature's own attacks are made of. The world gives
//! an elite its twist and the client draws it by both (DG-202).

/// The twist an elite can have, which is the first word of its name in a fight.
pub const TWISTS: &[&str] = &["Swift", "Brutal", "Armored", "Giant", "Vicious", "Regenerating", "Burning", "Poisonous"];

/// The ones that only change its numbers, which are all that a boss can have: what the others do
/// in a fight is sized for something that falls sooner (DG-206).
pub const OF_NUMBERS: &[&str] = TWISTS.split_at(5).0;

/// The twist called `word`, however it is written.
pub fn twist(word: &str) -> Option<&'static str> {
    TWISTS.iter().copied().find(|t| t.eq_ignore_ascii_case(word))
}

/// The twist a fighter's name starts with ("Swift dune_wyrm").
pub fn twist_of(name: &str) -> Option<&'static str> {
    name.split_once(' ').and_then(|(first, _)| twist(first))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Element {
    Fire,
    Poison,
    Frost,
    Storm,
}

impl Element {
    pub const ALL: [Element; 4] = [Element::Fire, Element::Poison, Element::Frost, Element::Storm];
}

/// What a creature fights with, if it is an element. `meld-world` holds this to its abilities.
pub fn element_of(kind: &str) -> Option<Element> {
    Some(match kind {
        "cinder_imp" | "magma_golem" | "ember_wisp" | "tinder_wolf" | "boiler" => Element::Fire,
        "forest_bloom_stalker" | "sporeling" | "verdant_ooze" | "bog_ooze" | "bog_serpent" | "bog_stinger" | "myconid"
        | "rot_grub" | "bloat_carrier" | "taken" => Element::Poison,
        "frost_lurker" | "ice_revenant" | "glacier_maw" => Element::Frost,
        "arc_phantom" | "signalman" => Element::Storm,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_twist_is_read_off_the_front_of_a_name() {
        assert_eq!(twist_of("Swift dune_wyrm"), Some("Swift"));
        assert_eq!(twist_of("Forest Bloom Stalker"), None);
        assert_eq!(twist("giant"), Some("Giant"));
    }
}
