//! Rooms that take a side in a fight (DG-55): one registry both sides read. How hard and how
//! often a room strikes is `[rooms]` in balance.toml.

use crate::enums::DamageType;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoomDef {
    pub key: &'static str,
    pub name: &'static str,
    /// What the player is told as the fight opens.
    pub warning: &'static str,
    /// What it hurts with. A body that absorbs this heals instead.
    pub element: DamageType,
}

pub const ACID_MIST: &str = "acid_mist";

pub const ROOMS: &[RoomDef] = &[RoomDef {
    key: ACID_MIST,
    name: "Acid Mist",
    warning: "The mist burns everyone. Slimes drink it in.",
    element: DamageType::Poison,
}];

pub fn room(key: &str) -> Option<&'static RoomDef> {
    ROOMS.iter().find(|r| r.key == key)
}
