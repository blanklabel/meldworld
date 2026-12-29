//! Every class's between-fight perks, and WHERE each one works (`CL-4`).
//!
//! A perk is earned by having its class in the party and grows with run level
//! (`compute_perks` on the server, `[perks]` in balance). This table is the part both sides
//! read: its name, the sentence a player is told, and its [`Venue`].
//!
//! The venue is the point of it. The perks were written for the open world, where range,
//! chase and node sense are what matter; on a delve floor most of that did nothing, so a
//! class lost its whole between-fight identity the moment it went underground, and nothing
//! on screen said so. Every class must now have something on a delve floor
//! (`every_class_has_a_perk_in_a_delve`), and the class blurbs are built from this table so
//! they cannot promise a perk where it does not work.

/// Where a perk does anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Venue {
    /// On a delve floor only.
    Delve,
    /// In the open world only.
    World,
    /// In both.
    Both,
}

impl Venue {
    pub fn in_delve(self) -> bool {
        matches!(self, Venue::Delve | Venue::Both)
    }

    pub fn in_world(self) -> bool {
        matches!(self, Venue::World | Venue::Both)
    }

    pub fn label(self) -> &'static str {
        match self {
            Venue::Delve => "In a delve",
            Venue::World => "In the world",
            Venue::Both => "Everywhere",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PerkDef {
    pub key: &'static str,
    /// The class key (`meld_proto::skills` spelling) whose presence earns it.
    pub class: &'static str,
    pub name: &'static str,
    pub venue: Venue,
    /// What it does, in the player's words.
    pub text: &'static str,
}

pub const PERKS: &[PerkDef] = &[
    PerkDef {
        key: "explorer_lantern",
        class: "explorer",
        name: "Lantern",
        venue: Venue::Both,
        text: "a brighter lamp: the party sees further on a dark delve floor and at night",
    },
    PerkDef {
        key: "explorer_map",
        class: "explorer",
        name: "The Map",
        venue: Venue::Both,
        text: "a map of the delve floor, and a minimap in the world that adds chests, then resources",
    },
    PerkDef {
        key: "hunter_prey_sense",
        class: "hunter",
        name: "Prey-Sense",
        venue: Venue::Both,
        text: "in a delve, how many are in a group and what they are, and what a boss is weak to; in the world, a monster's level, then its HP",
    },
    PerkDef {
        key: "hunter_threat",
        class: "hunter",
        name: "Threat Sense",
        venue: Venue::World,
        text: "flags dangerous monsters and spots them from farther away",
    },
    PerkDef {
        key: "shifter_trap_sense",
        class: "shifter",
        name: "Trap Sense",
        venue: Venue::Delve,
        text: "reveals armed traps nearby, even the hidden ones nobody else can see",
    },
    PerkDef {
        key: "shifter_way_sense",
        class: "shifter",
        name: "Way Sense",
        venue: Venue::Delve,
        text: "feels the stairs, pads and ways out of a delve floor before anyone has found them",
    },
    PerkDef {
        key: "shifter_item_sense",
        class: "shifter",
        name: "Check the Weight",
        venue: Venue::Delve,
        text: "can tell whether an unopened delve chest holds gear, and how rare",
    },
    PerkDef {
        key: "shifter_light_feet",
        class: "shifter",
        name: "Light Feet",
        venue: Venue::Both,
        text: "monsters and delve packs notice the party from a shorter range",
    },
    PerkDef {
        key: "shifter_door_sense",
        class: "shifter",
        name: "Door Sense",
        venue: Venue::World,
        text: "senses dungeon entrances from range",
    },
    PerkDef {
        key: "psyker_pin",
        class: "psyker",
        name: "Telekinesis",
        venue: Venue::Both,
        text: "pins a monster or a delve pack where it stands; walking into a pinned one opens the fight on the party's turn",
    },
    PerkDef {
        key: "psyker_mind_link",
        class: "psyker",
        name: "Mind Link",
        venue: Venue::World,
        text: "keeps co-op teammates visible however far off they wander",
    },
    PerkDef {
        key: "resonant_regen",
        class: "resonant",
        name: "Walking Regen",
        venue: Venue::Both,
        text: "regenerates its own HP between fights, no potions needed",
    },
    PerkDef {
        key: "smithwright_ore_sense",
        class: "smithwright",
        name: "Prospector's Eye",
        venue: Venue::World,
        text: "senses ore veins from farther away than anyone else",
    },
    PerkDef {
        key: "smithwright_bench",
        class: "smithwright",
        name: "Efficient Setup",
        venue: Venue::Both,
        text: "raises a field forge quicker and cheaper, in a delve as in the world, gets the whole stock back on packing it up, and its benches serve more jobs",
    },
    PerkDef {
        key: "keeper_reagent_sense",
        class: "keeper",
        name: "Forager's Path",
        venue: Venue::World,
        text: "senses reagent beds from farther away than anyone else",
    },
    PerkDef {
        key: "keeper_yield",
        class: "keeper",
        name: "Green Thumb",
        venue: Venue::Both,
        text: "a gathering node sometimes gives an extra unit, or one that costs the node nothing",
    },
    PerkDef {
        key: "keeper_rooted",
        class: "keeper",
        name: "Rooted Ground",
        venue: Venue::Both,
        text: "its field still, in a delve as in the world, heals harder and further",
    },
    PerkDef {
        key: "phoenix_guard_bulwark",
        class: "phoenix_guard",
        name: "Bulwark",
        venue: Venue::Both,
        text: "monsters and delve packs notice the party from a shorter range",
    },
    PerkDef {
        key: "iron_hull_wake",
        class: "iron_hull",
        name: "Resonant Wake",
        venue: Venue::Both,
        text: "monsters and delve packs notice the party from a shorter range",
    },
    PerkDef {
        key: "iron_hull_listen",
        class: "iron_hull",
        name: "Hull-Listening",
        venue: Venue::Both,
        text: "hears delve packs moving behind walls, and spots monsters in the world from farther away",
    },
    PerkDef {
        key: "rift_knight_recall",
        class: "rift_knight",
        name: "Recall Blade",
        venue: Venue::World,
        text: "pulls loose loot on the ground to hand from range",
    },
    PerkDef {
        key: "rift_knight_unambushed",
        class: "rift_knight",
        name: "Rift-Ready",
        venue: Venue::Both,
        text: "is never caught from behind: a monster that runs the party down opens an ordinary fight, not an ambush",
    },
];

/// A class's perks, in table order.
pub fn perks_for_class(class: &str) -> Vec<&'static PerkDef> {
    PERKS.iter().filter(|p| p.class == class).collect()
}

pub fn perk(key: &str) -> Option<&'static PerkDef> {
    PERKS.iter().find(|p| p.key == key)
}

/// A class's perks as one paragraph, grouped by where they work: what a class card says
/// about life between fights.
pub fn class_blurb(class: &str) -> String {
    let mine = perks_for_class(class);
    [Venue::Both, Venue::Delve, Venue::World]
        .into_iter()
        .filter_map(|v| {
            let lines: Vec<&str> = mine.iter().filter(|p| p.venue == v).map(|p| p.text).collect();
            (!lines.is_empty()).then(|| format!("{}: {}.", v.label(), lines.join("; ")))
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_class_has_a_perk_in_a_delve() {
        for class in crate::skills::all_classes() {
            assert!(
                perks_for_class(&class).iter().any(|p| p.venue.in_delve()),
                "{class} has nothing to do on a delve floor"
            );
        }
    }

    #[test]
    fn every_perk_belongs_to_a_real_class_and_keys_are_unique() {
        let classes = crate::skills::all_classes();
        for (i, p) in PERKS.iter().enumerate() {
            assert!(classes.iter().any(|c| c == p.class), "{} names no class", p.key);
            assert!(PERKS[i + 1..].iter().all(|q| q.key != p.key), "{} twice", p.key);
            assert!(!p.text.is_empty() && !p.name.is_empty(), "{} says nothing", p.key);
        }
    }

    #[test]
    fn a_blurb_says_where_each_perk_works() {
        let b = class_blurb("shifter");
        assert!(b.contains("In a delve:") && b.contains("In the world:"), "{b}");
        assert!(!class_blurb("rift_knight").contains("ledge"), "a dead perk is still advertised");
    }
}
