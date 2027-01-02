//! `meld-proto` — the single source of truth for every wire type shared by the
//! server and (eventually) the Bevy client. Plain Rust + serde derives, no
//! codegen, consumed directly by both sides (BUILD-PLAN T1).
//!
//! Layout mirrors CANON.md §I:
//! - [`envelope`] — the realtime `{type, seq, ts, payload}` frame.
//! - [`enums`] — canonical enums (`CharacterClass`, error codes, …).
//! - [`equipment`] — which gear each class may wear (GR-5).
//! - [`affixes`] — the rolled qualities that make a drop a build (AD-1).
//! - [`uniques`] — named uniques (with a drawback) and party-wide sets (AD-1).
//! - [`synergies`] — class-pair synergies and sequenced ability combos (AD-2).
//! - [`consumables`] — potions, what they do, and the recipes that make them (GR-4/MS-1).
//! - [`materials`] — every crafting material and its class (reagent/ore/trophy) (MS-1).
//! - [`trials`] — the timed test each named boss puts to the party (FS-4).
//! - [`tactics`] — what a hero on auto-battle does with its turn (TX-2).
//! - [`common`] — shared payload objects (`Position`, `ItemStack`, `Combatant`).
//! - [`realtime`] — C2S/S2C message payloads by domain.
//! - [`http`] — HTTP request/response DTOs.
//! - [`limits`] — field bounds and validators (docs/edge-cases/limits.md).

pub mod address;
pub mod abilities;
pub mod affixes;
pub mod bosses;
pub mod bounties;
pub mod common;
pub mod consumables;
pub mod delve;
pub mod delve_conditions;
pub mod delves;
pub mod elites;
pub mod enums;
pub mod envelope;
pub mod equipment;
pub mod factions;
pub mod flags;
pub mod guilds;
pub mod http;
pub mod hubs;
pub mod hunts;
pub mod keepers;
pub mod limits;
pub mod looks;
pub mod materials;
pub mod names;
pub mod perks;
pub mod realtime;
pub mod skills;
pub mod sky;
pub mod statuses;
pub mod structures;
pub mod styles;
pub mod synergies;
pub mod tactics;
pub mod coast;
pub mod regions;
pub mod rooms;
pub mod terrain;
pub mod trials;
pub mod unlocks;
pub mod warbands;
pub mod uniques;

pub use enums::*;
pub use envelope::{Envelope, RawEnvelope};

/// UUIDv7 string, server-generated (CANON.md §I). We carry ids as `String` on
/// the wire so the proto crate stays free of a uuid-version opinion; the server
/// mints them with `uuid::Uuid::now_v7()`.
pub type Id = String;

/// Which games and servers can play together (`SC-36`). Add one when a game already downloaded could
/// not play on the new server: a message or field it needs is gone or means something else, or a
/// new one it cannot read will reach it. `make host-package` says when to look.
pub const PROTOCOL: u32 = 1;

/// The header the game says its [`PROTOCOL`] in when it signs up or signs in.
pub const PROTOCOL_HEADER: &str = "x-meld-protocol";

/// Unix milliseconds UTC — the realtime timestamp type (CANON.md §I).
pub type UnixMillis = u64;

/// The obstacle kinds the world can place, and the only ones it may.
///
/// The server chooses which kinds a biome grows (`meld_world::obstacles_for_biome`) and the
/// client draws them (`props/obstacle_<kind>.png`, or a pool for the wooded ones) — two
/// sides that cannot see each other, so the set of legal names lives here where both do.
///
/// ⚠️ THE FAILURE MODE IS A NEW BIOME, NOT A NEW PROP. `obstacles_for_biome` ends in a
/// catch-all, so five biomes added for the deep world silently inherited the MIRE's bog
/// roots — an autumn wood full of swamp. Nothing failed, because every kind named did have
/// art; the kinds were simply wrong for the place. A biome that never chose has to name
/// kinds from this list, and both sides hold themselves to it.
pub mod obstacles {
    pub const KINDS: &[&str] = &[
        "tree",
        "amber_tree",
        "mire_tree",
        "snow_tree",
        "boulder",
        "pond",
        "dune",
        "rock_spire",
        "cactus",
        "cliff",
        "lava",
        "cinder_rock",
        "ice_spire",
        "frozen_pond",
        "snow_drift",
        "bog_pool",
        "mire_root",
        "fungal_wall",
    ];

    /// Wooded kinds draw from a POOL of art rather than one sprite, so a wood is a mix.
    pub const WOODED: &[&str] = &["tree", "amber_tree", "mire_tree", "snow_tree"];

    pub fn is_kind(k: &str) -> bool {
        KINDS.contains(&k)
    }
}
