//! Rooms that take a side in a fight (DG-55, DG-59): one registry both sides read. Each is what
//! one kind of floor trap does to a fight on its ground. How hard and how often is `[rooms]`
//! in balance.toml.

use crate::enums::DamageType;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    /// A little, to everyone, over and over.
    Drip,
    /// One body at a time, and it leaves poison.
    Dart,
    /// A share of everyone's health, when the clock runs out, again and again.
    Blast,
    /// Every hero, once, when the clock runs out.
    Crush,
}

impl Act {
    /// Whether the player is shown the time left.
    pub fn counts_down(self) -> bool {
        matches!(self, Act::Blast | Act::Crush)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoomDef {
    pub key: &'static str,
    pub name: &'static str,
    /// What the player is told as the fight opens.
    pub warning: &'static str,
    /// The kind of floor trap that rigs it.
    pub trap: &'static str,
    pub act: Act,
    /// What it hurts with. A body that absorbs this heals instead.
    pub element: DamageType,
}

pub const ACID_MIST: &str = "acid_mist";
pub const POISON_DARTS: &str = "poison_darts";
pub const FURNACE: &str = "furnace";
pub const CRUSHING_WALLS: &str = "crushing_walls";

pub const ROOMS: &[RoomDef] = &[
    RoomDef {
        key: ACID_MIST,
        name: "Acid Mist",
        warning: "The mist burns everyone. Slimes drink it in.",
        trap: "acid",
        act: Act::Drip,
        element: DamageType::Poison,
    },
    RoomDef {
        key: POISON_DARTS,
        name: "Poison Darts",
        warning: "Darts fly from the walls at anyone. Each one poisons.",
        trap: "dart",
        act: Act::Dart,
        element: DamageType::Poison,
    },
    RoomDef {
        key: FURNACE,
        name: "Furnace",
        warning: "Fire fills the room each time the clock runs out.",
        trap: "rune",
        act: Act::Blast,
        element: DamageType::Fire,
    },
    RoomDef {
        key: CRUSHING_WALLS,
        name: "Crushing Walls",
        warning: "Win or flee before the clock runs out, or every hero dies.",
        trap: "snare",
        act: Act::Crush,
        element: DamageType::Blunt,
    },
];

pub fn room(key: &str) -> Option<&'static RoomDef> {
    ROOMS.iter().find(|r| r.key == key)
}

/// The room a floor trap of this kind rigs, if it rigs one.
pub fn rigged_by(trap: &str) -> Option<&'static RoomDef> {
    ROOMS.iter().find(|r| r.trap == trap)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_trap_rigs_one_room_and_each_room_has_its_own_name() {
        for (i, r) in ROOMS.iter().enumerate() {
            assert_eq!(rigged_by(r.trap), Some(r));
            assert_eq!(room(r.key), Some(r));
            assert!(ROOMS[..i].iter().all(|o| o.name != r.name && o.act != r.act));
        }
        assert_eq!(rigged_by("pit"), None);
    }
}
