//! Realtime C2S/S2C message payloads, grouped by domain
//! (docs/interfaces/realtime-protocol.md and its detail files).
//!
//! Each payload struct binds to its wire `type` string via [`Message::TYPE`],
//! so the gateway can peek a [`crate::RawEnvelope`], match the string, and
//! decode into the right struct. Only the subset the today-slice uses is
//! modelled; the rest land as their systems do.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::common::{Combatant, ItemStack, LootGear, Position};
use crate::enums::*;
use crate::Id;

/// Binds a payload struct to its canonical `<domain>.<verb>` wire type.
pub trait Message: Serialize + DeserializeOwned {
    const TYPE: &'static str;
}

// ---------------------------------------------------------------- session ---

fn is_zero_u8(n: &u8) -> bool {
    *n == 0
}

pub mod session {
    use super::*;

    /// C2S — first frame on a socket; presents a realtime ticket (session.md).
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Authenticate {
        pub ticket: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub resume: Option<Resume>,
    }
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Resume {
        pub session_id: Id,
        pub last_server_seq: u32,
    }
    impl Message for Authenticate {
        const TYPE: &'static str = "session.authenticate";
    }

    /// S2C — handshake success + session parameters.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Authenticated {
        pub client_seq: u32,
        pub session_id: Id,
        pub player_id: Id,
        pub resumed: bool,
        pub heartbeat_interval_ms: i32,
        pub grace_window_ms: i32,
        pub server_ts: u64,
        pub last_client_seq: u32,
    }
    impl Message for Authenticated {
        const TYPE: &'static str = "session.authenticated";
    }

    /// C2S — keepalive ping (empty payload).
    #[derive(Debug, Clone, Default, Serialize, Deserialize)]
    pub struct Heartbeat {}
    impl Message for Heartbeat {
        const TYPE: &'static str = "session.heartbeat";
    }

    /// S2C — keepalive pong.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct HeartbeatAck {
        pub client_seq: u32,
        pub server_ts: u64,
    }
    impl Message for HeartbeatAck {
        const TYPE: &'static str = "session.heartbeat_ack";
    }

    /// S2C — the single rejection message for any failed C2S intent.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Error {
        pub code: ErrorCode,
        pub message: String,
        pub client_seq: Option<u32>,
    }
    impl Message for Error {
        const TYPE: &'static str = "session.error";
    }

    /// S2C — server-initiated close notice.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Terminated {
        pub reason: TerminateReason,
        pub resumable: bool,
    }
    impl Message for Terminated {
        const TYPE: &'static str = "session.terminated";
    }
}

// --------------------------------------------------------------- movement ---

pub mod movement {
    use super::*;

    /// C2S — a movement input sample (movement-world.md).
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct MoveIntent {
        pub input_seq: u32,
        pub move_dir: MoveDir,
        pub client_pos: Position,
    }
    #[derive(Debug, Clone, Copy, Serialize, Deserialize)]
    pub struct MoveDir {
        pub x: f64,
        pub y: f64,
    }
    impl Message for MoveIntent {
        const TYPE: &'static str = "movement.move_intent";
    }

    /// S2C — authoritative position override.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct PositionCorrection {
        pub position: Position,
        pub last_input_seq: u32,
    }
    impl Message for PositionCorrection {
        const TYPE: &'static str = "movement.position_correction";
    }

    /// S2C — periodic dynamic-entity snapshot in interest radius.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Snapshot {
        pub server_tick: i64,
        pub entities: Vec<SnapshotEntity>,
        /// The last `MoveIntent::input_seq` of **this recipient's own** that the server
        /// had applied when it took this snapshot — so a predicting client can tell which
        /// of its inputs this position already contains, drop those, and re-apply only
        /// the ones still in flight.
        ///
        /// ⚠️ **THE PROTOCOL ALWAYS HAD THE OTHER THREE QUARTERS OF THIS.** `MoveIntent`
        /// has carried `input_seq` AND `client_pos` from the start, the avatar has stored
        /// `last_input_seq`, and `PositionCorrection` reports it — but a correction is
        /// only sent for an authoritative teleport, so on the ordinary walking path the
        /// client was never told what the server had seen. It therefore could not predict,
        /// and rendered its own avatar at the server's position: every input cost a round
        /// trip, reported from play as the overworld waiting to "hear back".
        ///
        /// Per-message rather than per-entity: it describes the SESSION this snapshot is
        /// addressed to, and putting it on `SnapshotEntity` would repeat one player's
        /// bookkeeping on every creature in the cull.
        #[serde(default)]
        pub last_input_seq: u32,
        /// **A DELTA, for a session that asked for one** (`SnapshotMode`). When `true`,
        /// `entities` holds only what changed since this session's previous snapshot — new
        /// in range, moved, or re-tagged — and `removed` names what left; everything else the
        /// client already holds is still exactly right. When `false` (the default, and every
        /// snapshot to a session that never opted in) the message is the complete visible set,
        /// and a client replaces its world with it.
        ///
        /// Why: a full snapshot at 10 Hz re-sent every static tree, rock, chest and node in a
        /// 128-unit disc — measured at **70.9 KB per tick, 709 KB/s per player** at d1269 — and
        /// the client re-parsed and re-inserted all of it ten times a second. Almost none of it
        /// had changed. The first snapshot after any gap (a battle, a dungeon, a fresh
        /// connection) is always full, so a client can never be left holding a stale world.
        #[serde(default)]
        pub delta: bool,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub removed: Vec<Id>,
        /// A delve floor's fog of war round the player this is addressed to (DG-20).
        /// Absent everywhere else.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub fog: Option<DelveFog>,
    }

    /// What the group knows of a window of a delve floor (DG-20). `cells` is `w × h`
    /// characters, row by row from `(x0, y0)`: `'0'` never seen, `'1'` explored but out of
    /// sight now, `'2'` in sight. What stands on a cell out of sight is never sent, so the
    /// client draws the floor it remembers dimmed and the rest black.
    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
    pub struct DelveFog {
        pub floor: u32,
        pub x0: u32,
        pub y0: u32,
        pub w: u32,
        pub h: u32,
        pub cells: String,
    }

    impl DelveFog {
        /// What the group knows of cell `(x, y)`: 0 never seen, 1 explored, 2 in sight.
        /// Outside the window, 0.
        pub fn at(&self, x: u32, y: u32) -> u8 {
            if x < self.x0 || y < self.y0 || x >= self.x0 + self.w || y >= self.y0 + self.h {
                return 0;
            }
            let i = ((y - self.y0) * self.w + (x - self.x0)) as usize;
            self.cells.as_bytes().get(i).map_or(0, |c| c.saturating_sub(b'0'))
        }
    }

    /// C2S — ask for [`Snapshot::delta`] snapshots (or back to full ones). The next
    /// snapshot after this lands is full either way, so the client's world is rebuilt from
    /// a known baseline before the deltas begin.
    #[derive(Debug, Clone, Default, Serialize, Deserialize)]
    pub struct SnapshotMode {
        pub delta: bool,
    }
    impl Message for SnapshotMode {
        const TYPE: &'static str = "movement.snapshot_mode";
    }
    #[derive(Debug, Clone, Default, Serialize, Deserialize)]
    pub struct SnapshotEntity {
        pub entity_id: Id,
        pub position: Position,
        pub velocity: Velocity,
        pub avatar_state: Option<String>,
        /// Elevation level this entity stands on (terraced verticality). Absent →
        /// ground level 0; old clients ignore it. The client raises the entity's
        /// render height by `level × step_height`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub level: Option<u8>,
        /// Overworld mob intel (Explorer/Psyker perks). All absent for non-mobs and
        /// old wire; the client renders each only when its own party perk unlocks
        /// it (nameplates gated by `run.perks`). `mob_level` is the creature's
        /// combat level; `hp`/`max_hp` drive the pre-fight HP bar (mobs already
        /// lose HP to hostile-faction skirmishes out of battle); `encounter_class`
        /// (standard|elite|gatekeeper) and `aggression` (passive|territorial|
        /// aggressive) drive the Psyker threat marker.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub mob_level: Option<i32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub hp: Option<i32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub max_hp: Option<i32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub encounter_class: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub aggression: Option<String>,
        /// Players only (SOC-5): who this is, and the class of the hero at the front of
        /// their line, the first one still living.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub player_name: Option<String>,
        /// The flag of their guild.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub player_flag: Option<crate::flags::Flag>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub player_class: Option<String>,
        /// How that hero looks, left out for one as they were drawn.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub player_look: Option<crate::styles::HeroLook>,
    }
    #[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
    pub struct Velocity {
        pub x: f64,
        pub y: f64,
    }
    impl Message for Snapshot {
        const TYPE: &'static str = "world.snapshot";
    }
}

// ------------------------------------------------------------------ world ---

/// Static section geometry for terraced verticality (docs/proposals/verticality.md).
/// The overworld streams in as a sequence of **sections**; each carries a coarse
/// elevation grid + the connectors (ladders/ropes/slopes) that join levels. The
/// client builds one stepped ground+cliff mesh per section and spawns the
/// connector props. Sent per initial section at run start, and again for each new
/// section the server streams in as the player advances (endless world).
pub mod world {
    use super::*;

    fn is_zero(n: &u32) -> bool {
        *n == 0
    }

    /// S2C — **what tick the world is on** (`FS-5`). The sky's whole payload.
    ///
    /// Time of day and the weather phase are pure functions of `(seed, tick)`
    /// ([`crate::sky`]), so the only thing that has to cross the wire is the clock — and
    /// rarely, because the client runs its own estimate forward between these and
    /// derives everything locally. A 60 Hz sky on the wire would be absurd, and a sky the
    /// server interpolated *for* the client would be a second clock able to disagree with
    /// the first.
    ///
    /// The constants and the seed arrive once, on `run.started`. This is the correction.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct SkyTick {
        pub tick: u64,
    }
    impl Message for SkyTick {
        const TYPE: &'static str = "world.sky";
    }


    /// S2C — one streamed section's LANDFORMS (and its trail contribution).
    ///
    /// ⚠️ **IT USED TO CARRY AN ELEVATION GRID, AND THAT IS GONE** (`WG-11` stage 5).
    /// `levels` (row-major `levels[gx*rows + gy]`), `connectors`, and the `cell`/`cols`/
    /// `rows`/`y_min` that described the grid went with discrete TERRACES, which are retired
    /// (`[worldgen] terraces_per_area = 0`): `raise_terrace` was the only writer, so the grid
    /// was provably all zeros and the client's stepped-ground/cliff mesh sat behind an
    /// `if any(level > 0)` that could never fire.
    ///
    /// Relief is the continuous **heightmap** plus **PEAKS** now — both world-space and both
    /// cell-agnostic, which is what "cells replace `Area` as the structural unit" means for
    /// terrain. What is left here is genuinely per-section only as a DELIVERY envelope: the
    /// landform lists are all world-space, and the section is the unit the world streams in.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct TerrainSection {
        pub index: u32,
        pub start_x: f64,
        pub end_x: f64,
        /// This section's clear-path waypoints, so a streamed section extends the
        /// trail. Empty for initial-chain sections (already in `run.started.path`).
        #[serde(default)]
        pub path: Vec<Position>,
        /// The section's biome theme (`forest`/`desert`/`ashfall`/`tundra`/`mire`).
        /// Since a section occupies a radius ring (radius = corridor x in the radial
        /// world), the client keys the ground texture + biome HUD off the ACTUAL
        /// per-section biome from these, not the fixed distance bands — so ground,
        /// label, and the section's creatures/obstacles finally agree.
        #[serde(default)]
        pub biome: String,
        /// WG-4 radial world: half the fan arc in **radians** (0 ⇒ flat corridor, no
        /// bend). `path` above is in un-bent corridor coords, so the client bends each
        /// waypoint by the same arc the server used to fan entity positions.
        #[serde(default)]
        pub radial_half: f64,
        /// The corridor half-extent the arc maps against (corridor y ∈ [−lat, lat] ↦
        /// bearing ∈ [−radial_half, radial_half]). Pairs with `radial_half` for the bend.
        #[serde(default)]
        pub corridor_lateral: f64,
        /// **THE BRIDGES** ([`crate::coast::Bridge`]) — spans of forced land carrying the
        /// trail across a strait. The client both raises the deck and paints it, so a span the
        /// renderer has not been told about is an invisible causeway.
        #[serde(default)]
        pub bridges: Vec<crate::coast::Bridge>,
        /// **THE RANGES this section raises** ([`crate::terrain::Ridge`]) — world-space
        /// `[x0, z0, x1, z1, half_width, height]`. Replaced per section exactly like `peaks`,
        /// so a Shift retile must carry them forward unchanged.
        ///
        /// A range is a WALL: its falloff is linear, so `height / half_width` is its slope at
        /// every point on the flank, and above `terrain::WALKABLE_SLOPE` that flank cannot be
        /// walked. The client needs them to DRAW the mountain and to put entities on top of
        /// the right ground — a barrier the renderer has not been told about is an invisible
        /// wall, which is worse than no wall at all.
        #[serde(default)]
        pub ridges: Vec<crate::terrain::Ridge>,
        /// Authored CLIMBABLE landmark peaks this section adds (world-space
        /// `[cx, cz, radius, height]`; see `terrain::peak_height` / `run.started.peaks`).
        #[serde(default)]
        pub peaks: Vec<[f32; 4]>,
        /// **CONTINENTS (WG-7):** the STRAITS this section holds — inland seas that
        /// separate one landmass from the next, each pierced by isthmuses. See
        /// [`crate::coast::Strait`] for the eight numbers.
        ///
        /// ⚠️ A re-sent section REPLACES its own straits, exactly as it replaces its own
        /// peaks — so a **retile must carry them forward unchanged**. A Shift re-cuts a
        /// region's topography and does not move its coastline (a continent does not
        /// wander), so an empty list here on a retile would delete a sea the server still
        /// collides against, and the client would draw walkable ground over water.
        #[serde(default)]
        pub straits: Vec<crate::coast::Strait>,
        /// **The coast's own shape:** bays bitten into this section's rim and isles standing
        /// off it ([`crate::coast::Lobe`] — one type for both, since they differ only in
        /// which side of the waterline the disc adds to).
        ///
        /// ⚠️ Replaced per section like `straits` and `peaks`, so a retile must carry them
        /// forward unchanged — an empty list deletes a bay the server still collides with.
        #[serde(default)]
        pub lobes: Vec<crate::coast::Lobe>,
        /// **Inland water** this section holds: standing bodies ([`crate::coast::Basin`]) and
        /// the chains of flowing ones ([`crate::coast::RiverNode`]). Replaced per section
        /// like everything else here, so a retile must carry them forward.
        #[serde(default)]
        pub basins: Vec<crate::coast::Basin>,
        #[serde(default)]
        pub rivers: Vec<crate::coast::RiverNode>,
    }
    impl Message for TerrainSection {
        const TYPE: &'static str = "world.terrain_section";
    }

    /// WG-1/DG-6b: the client's cue to re-skin the whole environment as a
    /// **secluded dungeon** rather than the open overworld. The playable floor is
    /// still just the server's `Snapshot` walls (a thin blocking perimeter); this
    /// message tells the client the *theme* + *bounds* so it can, client-side only,
    /// swap the ground, dim the sky, and ring the play area with a dense,
    /// collision-free biome enclosure (a forest wall for a `forest` dungeon) so no
    /// overworld shows through. Sent on descent and on every floor change with
    /// `active = true`; sent once with `active = false` on exit/death to restore the
    /// overworld look. Purely presentational — no gameplay rides on it.
    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    pub struct DungeonScene {
        /// `true` while inside a dungeon floor; `false` once returned to the overworld.
        pub active: bool,
        /// The dungeon's biome theme (`forest`/`desert`/`ashfall`/`tundra`/`mire`),
        /// keying the floor material + enclosure props. Empty when `active = false`.
        #[serde(default)]
        pub theme: String,
        /// Current floor index (0-based), for a subtle depth cue.
        #[serde(default)]
        pub floor: u32,
        /// Floor grid bounds in tiles — the client rings the enclosure just outside
        /// `[0,width] × [0,height]` (tile = 1 world unit, matching `dungeon_snapshot`).
        #[serde(default)]
        pub width: u32,
        #[serde(default)]
        pub height: u32,
        /// This floor belongs to a delve (DG-11). The client draws its walls low, so a
        /// wide passage does not hide the party, and maps the floor as it is walked.
        #[serde(default)]
        pub delve: bool,
        /// Which drawn floor this is, from 1, a shop counting as one (DG-35). 0 when not
        /// sent, and the client counts `floor + 1`.
        #[serde(default, skip_serializing_if = "is_zero")]
        pub number: u32,
        /// Which level of a floor of several this is, from 1, and how many it has. Both 0
        /// on a floor of one level.
        #[serde(default, skip_serializing_if = "is_zero")]
        pub level: u32,
        #[serde(default, skip_serializing_if = "is_zero")]
        pub levels: u32,
        /// What kind of place a delve's floor is built as (DG-76), a key of [`crate::looks`].
        /// Empty when not sent, and the client takes its biome's first.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        pub look: String,
    }
    impl Message for DungeonScene {
        const TYPE: &'static str = "world.dungeon_scene";
    }

    /// S2C — the goals of the delve floor the player stands on, and how far along they
    /// are (DG-13, CANON D26). Sent when the player reaches a floor, when any part of it
    /// changes, and every few seconds while a clock runs; once with no goals when the
    /// floor has none or the player leaves.
    #[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
    pub struct FloorGoal {
        /// The floor index (0-based).
        #[serde(default)]
        pub floor: u32,
        /// `Some` when the floor must have its bosses beaten: whether they are.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub boss_beaten: Option<bool>,
        /// The floor's level goal, when it has one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub reach_level: Option<u32>,
        /// While no hero of this player's party has reached `reach_level`, the one nearest
        /// it: name and levels short (DG-36). Empty once one has.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub short: Vec<(String, u32)>,
        /// How long the floor must be held against its waves, in milliseconds, when it is a
        /// survive floor (DG-32). Its clock is `remaining_ms`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub survive_ms: Option<u64>,
        /// `Some` on a floor whose elites are hunted (DG-219): how many are still standing.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub elites_left: Option<u32>,
        /// Which way the nearest of them is: `north-east`, or `level 2` when it is on another
        /// level of the floor.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub elite_way: Option<String>,
        /// The floor's time limit in milliseconds, when it has one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub time_limit_ms: Option<u64>,
        /// Milliseconds left on the shared clock as of this message. `None` before it starts.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub remaining_ms: Option<u64>,
        /// With this much of an escape clock left the floor starts to shake, and with that
        /// much it starts to fall (DG-64). Both `None` without an escape clock.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub shaking_ms: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub falling_ms: Option<u64>,
        /// Whether this player may take the floor's way on now.
        #[serde(default)]
        pub way_on_open: bool,
        /// A shop floor (DG-33): no goal, and a vendor with an inn (DG-36).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        pub shop: bool,
        /// Which drawn floor this is, from 1, a shop counting as one (DG-35). 0 when not
        /// sent, and the client counts `floor + 1`.
        #[serde(default, skip_serializing_if = "is_zero")]
        pub number: u32,
        /// Which level of a floor of several this is, from 1, and how many it has. Both 0
        /// on a floor of one level.
        #[serde(default, skip_serializing_if = "is_zero")]
        pub level: u32,
        #[serde(default, skip_serializing_if = "is_zero")]
        pub levels: u32,
        /// `Some` on a floor with a rabbit to run down (DG-200): how often it has got away.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub chase: Option<u32>,
    }
    impl Message for FloorGoal {
        const TYPE: &'static str = "world.floor_goal";
    }

    /// S2C: the player stands on a delve's stair down, or on its way home, and is asked before
    /// being taken (`run.take_stair` is the yes; walking off is the no). Sent only to a client
    /// that asked to be asked with `run.stair_mode`.
    #[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
    pub struct StairAsk {
        /// The floor the stair leads to, from 1.
        pub number: u32,
        /// The lowest and highest creature level down there.
        pub levels: (u32, u32),
        /// A boss stands on that floor.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        pub boss: bool,
        /// That boss cannot be beaten: whoever goes down loses there, and keeps their haul.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        pub last_stand: bool,
        /// The floor the player stands on has a way home, and none below it has.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        pub last_way_home: bool,
        /// Not a stair at all but the way home, which ends the run (DG-162).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        pub home: bool,
    }
    impl Message for StairAsk {
        const TYPE: &'static str = "world.stair_ask";
    }

    /// S2C — the tell. A region of the Shifting Lands is about to swap (CANON D20/§W2):
    /// the sky over the ring `[inner_radius, outer_radius]` turns, and the player has
    /// `lands_in_ms` to be somewhere else.
    ///
    /// Sent to everyone in the world, not only to whoever is standing in it: a Shift is
    /// weather, and knowing that the desert three rings out is about to become tundra is
    /// how a party decides where to walk next.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct ShiftWarning {
        pub generation: u64,
        pub inner_radius: f64,
        pub outer_radius: f64,
        /// What it is about to become, so the tell can name it.
        pub biome: String,
        pub lands_in_ms: u64,
        /// Whether the receiving player is standing inside the doomed region right now.
        /// The client owns how loud to be about it; the server owns the fact.
        #[serde(default)]
        pub caught: bool,
        /// The doomed BEARING wedge, in radians — centre and half-width. Without it the
        /// tell is drawn as a full ring while a patch of it is what actually goes, which
        /// sends everyone at that depth running from weather that was never coming.
        #[serde(default)]
        pub arc_center: f64,
        #[serde(default)]
        pub arc_half: f64,
    }
    impl Message for ShiftWarning {
        const TYPE: &'static str = "world.shift_warning";
    }

    /// S2C — it landed. The region is now `biome`, everything in `wiped` is gone, and
    /// `damage` is the Force blast this player's party just took (0 if they got out).
    ///
    /// ⚠️ **THIS COMMENT USED TO SAY THE RETILE REPAINTS THE GROUND FOR FREE** — "the
    /// client already keys its biome ground and HUD label off per-section radius rings, so
    /// a section-granular Shift needs no new rendering path at all". True when it was
    /// written; false from `WG-7` on, where a cell's biome became ANALYTIC (derived from
    /// the grid and the gate, so a streaming world needs no lookup table). From then until
    /// `WG-11` a Shift swapped `Area.biome`, re-scattered the props, printed "Mire became
    /// Desert" — and the floor stayed mire for the life of the world, because nothing on
    /// the wire could move a derivation that only reads the seed.
    ///
    /// `repaints` is what moves it, and it is the whole reason this message matters
    /// beyond its banner.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Shifted {
        pub generation: u64,
        pub inner_radius: f64,
        pub outer_radius: f64,
        /// The bearing wedge the region occupied, in radians. A region is a PATCH of cells
        /// now rather than a whole annulus, so the radii alone describe a ring around it.
        #[serde(default)]
        pub arc_center: f64,
        #[serde(default)]
        pub arc_half: f64,
        /// **The cells that changed, and what they became** — the delta the client folds
        /// into its own decomposition so its ground agrees with the server's.
        #[serde(default)]
        pub repaints: Vec<crate::regions::Repaint>,
        pub biome: String,
        /// The biome it stopped being, for the message the client prints.
        #[serde(default)]
        pub from_biome: String,
        /// Entity ids the Shift removed, so a client drops them on the same frame the
        /// ground changes instead of one snapshot later.
        #[serde(default)]
        pub wiped: Vec<Id>,
        /// HP this player's heroes each lost to the Force blast, parallel to the party.
        #[serde(default)]
        pub damage: Vec<i32>,
    }
    impl Message for Shifted {
        const TYPE: &'static str = "world.shift";
    }

    /// S2C — the Shift arrived and **an anchor stopped it** (CANON §W3, `BD-3`). The
    /// region did not retile; the land took it out of whatever was holding it instead.
    ///
    /// This is the payoff message of the whole building epic, so it names the cost: an
    /// anchor is not permanence you buy once, it is permanence you keep paying for.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct ShiftHeld {
        pub generation: u64,
        pub inner_radius: f64,
        pub outer_radius: f64,
        /// Each anchor that held, and what holding cost it.
        pub anchors: Vec<HeldAnchor>,
    }

    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct HeldAnchor {
        pub entity_id: Id,
        pub damage: i32,
        pub hp: i32,
        pub max_hp: i32,
        /// It did not survive holding. The ground is shiftable again from here.
        pub destroyed: bool,
    }
    impl Message for ShiftHeld {
        const TYPE: &'static str = "world.shift_held";
    }
}

// ----------------------------------------------------------------- battle ---

pub mod battle {
    use super::*;

    /// S2C — a battle subscreen opened (battle.md).
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Started {
        pub battle_id: Id,
        pub encounter_class: EncounterClass,
        pub allies: Vec<Combatant>,
        pub enemies: Vec<Combatant>,
        /// The first combatant this player controls (back-compat single-hero id).
        pub your_combatant_id: Id,
        /// Every combatant this player controls (a solo player fields a party of
        /// four; in co-op each player controls their one hero).
        #[serde(default)]
        pub your_combatant_ids: Vec<Id>,
        pub triggered_by: Option<Id>,
        /// True when this feed is being WATCHED rather than fought (`SOC-3`). A
        /// spectator controls nothing, so `your_combatant_ids` is empty — but empty
        /// is also what a malformed roster looks like, and the client's back-compat
        /// fallback turns that into `vec![""]`. The flag is what makes "I am not in
        /// this fight" a fact on the wire instead of an inference.
        #[serde(default)]
        pub spectating: bool,
        /// **HOW THIS FIGHT OPENED**, so the client can say so. A mechanic the player is
        /// never told about does not exist to them — the same rule the `pack:` token and
        /// the gang-up shout are here for — and an ambush is the one opening that costs
        /// them a round, so it is the one they most need explained.
        ///
        /// `"rolled"` / `"surprise"` / `"ambush"`. A string rather than a new enum on the
        /// wire because the client only ever prints it; `#[serde(default)]` so an older
        /// client reads a fight that opened before it knew the field existed.
        #[serde(default)]
        pub opening: String,
        /// The key of the room this is fought in, if it is one of [`crate::rooms`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub room: Option<String>,
        /// Milliseconds until that room next strikes.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub room_ms: Option<u32>,
    }
    impl Message for Started {
        const TYPE: &'static str = "battle.started";
    }

    /// S2C — a second party merged into an active battle (raid merge).
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct PartyJoined {
        pub battle_id: Id,
        pub joining_instance_id: Id,
        pub joining_allies: Vec<Combatant>,
        /// A delve boss's health grows when a party joins.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub grown_enemies: Vec<Combatant>,
    }
    impl Message for PartyJoined {
        const TYPE: &'static str = "battle.party_joined";
    }

    /// S2C — `CR-11`: a pack LEADER called, and creatures answered from the overworld.
    ///
    /// The mirror of [`PartyJoined`], for the other side of the field. A separate message
    /// rather than a re-sent `battle.started`, because the client has to be able to tell
    /// "three more things just walked in" from "here is the fight" — a full restart would
    /// re-run the intro and throw away every bar the player was reading.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Reinforcements {
        pub battle_id: Id,
        /// The leader that called, so the client can point the shout at the right body.
        pub called_by: Id,
        pub joining_enemies: Vec<Combatant>,
        /// DG-57: nobody called. Another pack ran the party down, and `called_by` is the
        /// first of it.
        #[serde(default)]
        pub another_pack: bool,
    }
    impl Message for Reinforcements {
        const TYPE: &'static str = "battle.reinforcements";
    }

    /// S2C — a combatant's gauge filled; a player's 15s window opens.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct TurnReady {
        pub battle_id: Id,
        pub combatant_id: Id,
        pub timeout_at: Option<u64>,
    }
    impl Message for TurnReady {
        const TYPE: &'static str = "battle.turn_ready";
    }

    /// S2C — authoritative gauge/HP sync (event-driven + 1 Hz keepalive).
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct GaugeUpdate {
        pub battle_id: Id,
        pub server_tick: i64,
        pub combatants: Vec<GaugeEntry>,
    }
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct GaugeEntry {
        pub combatant_id: Id,
        pub gauge: f64,
        pub hp: i32,
        pub statuses: Vec<String>,
    }
    /// S2C: what each boss still standing is weak to, worst first, and strong against, strongest
    /// first, as it is this moment (UX-49). Only a player with a Hunter is sent it, when they come
    /// into the fight and each time it changes.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct BossProfiles {
        pub battle_id: Id,
        pub bosses: Vec<BossProfile>,
    }
    #[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
    pub struct BossProfile {
        pub combatant_id: Id,
        pub weak: Vec<DamageType>,
        pub resist: Vec<DamageType>,
        pub immune: Vec<DamageType>,
        pub heals: Vec<DamageType>,
    }
    impl Message for BossProfiles {
        const TYPE: &'static str = "battle.boss_profiles";
    }
    impl Message for GaugeUpdate {
        const TYPE: &'static str = "battle.gauge_update";
    }

    /// C2S — submit the acting player's chosen action.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct SubmitAction {
        pub battle_id: Id,
        pub action_id: Id,
        pub action: BattleActionKind,
        /// Which of the sender's combatants is acting. Optional for back-compat
        /// (absent → the player's first/only hero).
        #[serde(default)]
        pub actor_combatant_id: Option<Id>,
        #[serde(default)]
        pub skill_kind: Option<String>,
        #[serde(default)]
        pub item_id: Option<Id>,
        #[serde(default)]
        pub target_ids: Option<Vec<Id>>,
    }
    impl Message for SubmitAction {
        const TYPE: &'static str = "battle.submit_action";
    }

    /// C2S: the player is reading the battle explainer, so stop their fight (`hold`) or let
    /// it go on. Only a fight nobody else is in, on the first delve or a guided dive, waits.
    /// Outside a fight on the first delve it is the opening briefing: no pack comes meanwhile.
    #[derive(Debug, Clone, Default, Serialize, Deserialize)]
    pub struct Hold {
        pub hold: bool,
    }
    impl Message for Hold {
        const TYPE: &'static str = "battle.hold";
    }

    /// S2C — a monster shouted a telegraphed ability and entered channeling;
    /// the client shows a flashing shout bubble and a charging sprite until
    /// `executes_at_tick` (Creature AI spec §3).
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct TelegraphStarted {
        pub battle_id: Id,
        pub combatant_id: Id,
        pub callout_text: String,
        pub executes_at_tick: i64,
        /// How long until it lands.
        #[serde(default)]
        pub lands_in_ms: u32,
        /// Who it is going to hit, when it picks one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub target_id: Option<Id>,
    }
    impl Message for TelegraphStarted {
        const TYPE: &'static str = "battle.telegraph_started";
    }

    /// S2C — authoritative outcome of one resolved action.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct ActionResolved {
        pub battle_id: Id,
        pub action_id: Option<Id>,
        pub actor_id: Id,
        pub action: BattleActionKind,
        pub auto: bool,
        pub flee_success: Option<bool>,
        /// Shout text for *instant* monster abilities (telegraphed ones already
        /// shouted via `battle.telegraph_started`). `None` for plain actions.
        #[serde(default)]
        pub callout_text: Option<String>,
        /// **What the action was made of**, so the client can draw it: the type of the
        /// last blow it landed. `None` when it dealt no damage (a heal, a Defend, a spent
        /// turn) — the client reads those off the effects instead.
        ///
        /// Without this the client cannot tell a fireball from a sword: `action` is the
        /// `BattleActionKind` (Attack / Skill / Item), never the ability, and a creature's
        /// kit lives in `meld-world`, which the client does not have. So the element has to
        /// ride the wire or a fire blast and a hammer look identical.
        #[serde(default)]
        pub damage_type: Option<DamageType>,
        /// The ability this was, by its key: a hero's from [`crate::skills`], or a creature's own
        /// (`third_rail`), which is how the client knows what to play. `None` for anything else.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub ability: Option<String>,
        pub effects: Vec<Effect>,
    }
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Effect {
        pub target_id: Id,
        pub kind: EffectKind,
        pub amount: Option<i32>,
        pub status: Option<String>,
        pub hp_after: i32,
        /// How the target's damage_modifiers bent this effect
        /// (weak/resist/immune/absorb/normal). `None` when untyped.
        #[serde(default)]
        pub modifier_flag: Option<ModifierFlag>,
    }
    impl Message for ActionResolved {
        const TYPE: &'static str = "battle.action_resolved";
    }

    /// S2C — the room itself struck (DG-55). Nobody's turn was spent.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct RoomPulse {
        pub battle_id: Id,
        /// A key of [`crate::rooms`].
        pub room: String,
        pub effects: Vec<Effect>,
        /// Milliseconds until it strikes again.
        #[serde(default)]
        pub next_ms: u32,
    }
    impl Message for RoomPulse {
        const TYPE: &'static str = "battle.room_pulse";
    }

    /// S2C — one party's combatants left an ongoing battle.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct ParticipantLeft {
        pub battle_id: Id,
        pub combatant_ids: Vec<Id>,
        pub reason: String, // "fled" | "forced_flee"
    }
    impl Message for ParticipantLeft {
        const TYPE: &'static str = "battle.participant_left";
    }

    /// S2C — terminal battle resolution for the recipient's party.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Ended {
        pub battle_id: Id,
        pub outcome: BattleOutcome,
        pub xp_awards: Vec<XpAward>,
        pub loot: Vec<ItemStack>,
        /// Chits found by the recipient this encounter (economy.md S1). Banked on
        /// extraction, lost on death (it never entered circulation).
        #[serde(default)]
        pub chits_found: i64,
        /// Red-chest gear dropped to the recipient this encounter (deep fights only).
        #[serde(default)]
        pub gear_drops: Vec<LootGear>,
        pub class_emblem_drops: Vec<EmblemDrop>,
        pub gatekeeper_cleared: bool,
        /// What the fight COST the recipient in gear durability (GR-2): one entry per
        /// hero of theirs that fell. Its own field rather than a negative line in
        /// `loot`, because a cost is not a haul — and on the wire at all because a
        /// charge the player is never shown is a charge they will read as a bug when
        /// they next open the Vault.
        #[serde(default)]
        pub gear_worn: Vec<GearWorn>,
    }
    /// One hero's bill for going down (GR-2). `durability_lost` is points off EVERY
    /// insured piece that hero was wearing, not a total across the set: the tax is
    /// per piece, and a set of six loses this much six times over.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct GearWorn {
        pub hero_slot: i32,
        pub hero_name: String,
        /// More than one when a hero was revived and killed again in the same fight.
        pub falls: u32,
        pub durability_lost: i32,
        /// Names of the **ephemeral** pieces this hero was wearing, which burned with it.
        ///
        /// The two tiers pay for a death in the two ways they can: insured gear pays
        /// durability and can be repaired, ephemeral gear is simply gone. A cost the player
        /// is never shown is a cost they will read as the game cheating, and this one is the
        /// largest in the game — an ephemeral piece carries the widest affix spread there
        /// is, so losing one can end a build mid-fight. Additive; empty for a hero that was
        /// wearing none, which is most of them.
        #[serde(default)]
        pub ephemeral_burned: Vec<String>,
    }
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct XpAward {
        pub player_id: Id,
        pub xp: i64,
        pub run_level_after: i32,
        /// What the encounter pays flat, before anything about HOW it was won is applied.
        /// `xp` minus this is the whole story the bonuses below tell.
        #[serde(default)]
        pub base_xp: i64,
        /// The multipliers that took `base_xp` to `xp`, in the order they should be read.
        ///
        /// A reward the player cannot see the shape of is a reward they cannot aim at:
        /// punching up pays more and farming ground you have outgrown pays less, and
        /// neither fact is learnable from one number that is simply larger or smaller
        /// than the last one.
        #[serde(default)]
        pub bonuses: Vec<XpBonus>,
    }
    /// One line of an [`XpAward`]'s breakdown: what it is called and what it did to the
    /// award, as a signed percentage (`+60`, `-40`).
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct XpBonus {
        pub label: String,
        pub pct: i32,
    }
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct EmblemDrop {
        pub player_id: Id,
        pub emblem_kind: String,
    }
    impl Message for Ended {
        const TYPE: &'static str = "battle.ended";
    }

    /// S2C — the fight you were WATCHING is no longer yours to watch (`SOC-3`): it
    /// finished, you walked out of range, you were pulled into your own fight, or you
    /// asked to stop. Its own message rather than a `battle.ended`, because a watcher
    /// earned no XP and no loot: handing them an `Ended` would pop somebody else's
    /// haul over their screen as though it were theirs.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct WatchEnded {
        pub battle_id: Id,
        /// Why the feed closed — `finished`, `out_of_range`, `own_battle`, `stopped`.
        pub reason: String,
    }
    impl Message for WatchEnded {
        const TYPE: &'static str = "battle.watch_ended";
    }
}

// -------------------------------------------------------------------- run ---

pub mod run {
    use super::*;

    /// C2S — start a run for the sender alone; a group goes down together through
    /// `lobby.start`, where each player has readied up. Class selection is optional and back-compatible:
    /// `party` is the explicit per-hero composition from the party builder; if it is
    /// absent the server falls back to `character_class` as the party lead (building
    /// a default mixed party around it), and to Explorer if both are absent.
    #[derive(Debug, Clone, Default, Serialize, Deserialize)]
    pub struct EnterMaze {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub character_class: Option<crate::enums::CharacterClass>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub party: Option<Vec<crate::enums::CharacterClass>>,
        /// Per-slot hero names (persistent, per-account). Mirrors the player's saved
        /// roster; the server also reads/writes them via the `/v1/heroes` HTTP API.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub names: Option<Vec<String>>,
        /// Which departure hub to dive from (PG-2) — a `meld_proto::hubs` key. The server
        /// validates it against the caller's own deepest recorded distance and CLAMPS to
        /// the deepest they have actually reached rather than rejecting, the way
        /// `party` is clamped to owned classes: a stale client should get a dive, not an
        /// error. Absent means the Center Hub.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub hub: Option<String>,
        /// Request the guided TUTORIAL world (Forest-first ordered biomes + a centred,
        /// obstacle-free area 0) for this dive. Opt-in: absent/false gives a normal
        /// randomized run, so a returning player isn't dropped into the same onboarding
        /// corridor every time. The hub offers it but never forces it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub tutorial: Option<bool>,
        /// **Which WORLD to dive into** — its seed is its identity (CANON D19/§W1: a
        /// world is a *player-seeded* shard, and §W5 stores the number rather than the
        /// map because the baseline is a pure function of it). Absent asks for a fresh
        /// roll, which is what every dive did when there was exactly one world.
        ///
        /// It is a **request, not a fact**: a full world queues rather than auto-forking
        /// (§W1), and a tutorial dive never joins a named world at all — so the world you
        /// land in rides back on `Started.world_seed` and the client must display THAT.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub seed: Option<u64>,
        /// Start a dungeon-mode run (DG-12, CANON D26): the party goes straight into a
        /// delve. Absent, the dive is into the world.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        pub dungeon_mode: bool,
        /// Which delve a dungeon-mode run goes down (DG-21), by its content name. Absent,
        /// or naming no delve, the server sends the party down the gentlest one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub delve: Option<String>,
        /// How many of [`crate::delve_conditions`] to run it with. Refused past what the
        /// account has open, and nothing in a delve that takes none.
        #[serde(default, skip_serializing_if = "is_zero_u8")]
        pub conditions: u8,
        /// Play the first delve again as a new account does (DG-181): the lead goes in alone and
        /// the others are met on the way. Only for an account that has finished it.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        pub replay: bool,
    }
    impl Message for EnterMaze {
        const TYPE: &'static str = "run.enter_maze";
    }

    /// S2C — **you asked for a full world, and you are in line for it** (`SC-3`,
    /// CANON §W1).
    ///
    /// Worlds are capped and horizontal scale is MANY worlds, but a world holds unique
    /// player-built structures, so a full one can never be auto-forked into a second copy
    /// under the same name — it QUEUES. This is the only place in the game where waiting
    /// is the answer, so it says how long the line is rather than only that there is one:
    /// a wait with no position is indistinguishable from a hang.
    ///
    /// Re-sent whenever the caller's position changes, so the number on screen is never
    /// stale. `run.started` arrives when they are admitted; nothing else is needed to
    /// enter, and the client must not re-send `run.enter_maze` while queued.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Queued {
        /// The world being waited for — its seed, its name (CANON §W1).
        pub world_seed: u64,
        /// 1-based place in line. `1` means next.
        pub position: usize,
        /// Divers that have to leave before this group fits. Distinct from `position`
        /// because the queue holds GROUPS: a party of four waits for four places, so
        /// being second in line can mean waiting longer than being first implies.
        pub seats_needed: usize,
    }
    impl Message for Queued {
        const TYPE: &'static str = "run.queued";
    }

    /// C2S — give up waiting for a full world.
    #[derive(Debug, Clone, Default, Serialize, Deserialize)]
    pub struct LeaveQueue {}
    impl Message for LeaveQueue {
        const TYPE: &'static str = "run.leave_queue";
    }

    /// S2C — you are no longer in line, and why. Sent on an explicit `leave_queue` and
    /// whenever the server drops a group (the world went away, the host left).
    ///
    /// A separate message from [`Queued`] rather than a `position: 0`: leaving a queue is
    /// a state change the client has to act on (close the waiting screen), and encoding
    /// it as a sentinel inside the progress message is how a client ends up waiting
    /// forever on a line it is no longer in.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct QueueLeft {
        /// `left` (they asked), `world_gone`, or `party_left`.
        pub reason: String,
    }
    impl Message for QueueLeft {
        const TYPE: &'static str = "run.queue_left";
    }

    /// S2C — authoritative run/instance state at entry.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Started {
        /// How many of [`crate::delve_conditions`] this run has on.
        #[serde(default, skip_serializing_if = "is_zero_u8")]
        pub conditions: u8,
        /// **THE REGION DECOMPOSITION** ([`crate::regions`]) — how this world is partitioned
        /// into cells, and the gate that decides which biome each may wear.
        ///
        /// A biome is a property of a CELL, not of a radius ring, so the client cannot infer
        /// the ground's theme from a section's band any more: it derives the cell itself, in
        /// its ground shader, from these numbers. They are balance (`[region]`,
        /// `[biome_gate]`) and the client has no `balance.toml`, which is why they cross the
        /// wire rather than being mirrored.
        ///
        /// It rides ENTRY rather than each `world.terrain_section`, because the decomposition
        /// is a property of the world and fixed for its lifetime: copying it onto every one of
        /// thirty-odd streamed sections is thirty chances for the copies to disagree about
        /// what the world is.
        #[serde(default)]
        pub regions: crate::regions::Regions,
        pub client_seq: Option<u32>,
        pub run_id: Id,
        pub instance_id: Id,
        pub departure_hub_distance: i32,
        pub base_run_level: i32,
        pub members: Vec<Member>,
        pub backpack: Vec<ItemStack>,
        /// Chits carried in the run backpack at entry (always 0 — chits is found
        /// in the maze and banked on extraction, economy.md S1).
        #[serde(default)]
        pub chits: i64,
        /// Red-chest gear carried in the run backpack at entry (always empty at
        /// entry; grows as deep creatures drop loot).
        #[serde(default)]
        pub backpack_gear: Vec<LootGear>,
        /// Waypoints of the guaranteed clear path from the hub to the deep portal.
        /// The client draws this as a faint trail so the feasible route is legible.
        #[serde(default)]
        pub path: Vec<Position>,
        /// The WEB of extra trails (edges `(a, b)`) woven through the field — branches,
        /// loops and spurs off the backbone. The client draws these as trail dots too,
        /// so the overworld reads as an interconnected maze of routes, not one lane.
        #[serde(default)]
        pub web: Vec<(Position, Position)>,
        /// Walkable bounds — the client frames the map (edge cliffs/water + end
        /// walls) from these so it reads as a contained map, not an endless plain.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub bounds: Option<WorldBounds>,
        /// Biome-boundary chokepoints (a walled seam with one gap you pass through).
        #[serde(default)]
        pub seams: Vec<SeamView>,
        /// Per-run world-space offset into the shared terrain height field
        /// (`terrain::seed_offset`, hub-validated). The client feeds it to the ground
        /// shader + entity/camera Y so it renders the SAME hills/mesas the server placed
        /// content on — and so the world looks DIFFERENT every run (fixed function of
        /// position otherwise). `[0, 0]` = the un-shifted hand-tuned field.
        #[serde(default)]
        pub terrain_offset: [f32; 2],
        /// Whether the world this run entered is the guided **tutorial** world (a fixed
        /// biome order, a centred obstacle-free area 0, one hand-placed dungeon entrance).
        ///
        /// It is a property of the WORLD, not of the request: the flag is decided only when
        /// a world is created, so a diver who asked for a normal run and joined a live
        /// tutorial world gets the tutorial, and a diver who asked for the tutorial while a
        /// normal world was up does not. It never left the server, so the client had to
        /// guess from its own keypress — which is how a walkthrough ended up armed over a
        /// randomized dive. Say it, and the client can stop guessing.
        #[serde(default)]
        pub tutorial: bool,
        /// **THE BRIDGES** ([`crate::coast::Bridge`]) — spans of forced land carrying the
        /// trail across a strait. The client both raises the deck and paints it, so a span the
        /// renderer has not been told about is an invisible causeway.
        #[serde(default)]
        pub bridges: Vec<crate::coast::Bridge>,
        /// **THE RANGES of the initial chain** ([`crate::terrain::Ridge`]), as `peaks` ride
        /// here — world-space `[x0, z0, x1, z1, half_width, height]`.
        #[serde(default)]
        pub ridges: Vec<crate::terrain::Ridge>,
        /// Authored CLIMBABLE landmark peaks (mountains), each `[cx, cz, radius, height]`
        /// in world space (see `terrain::peak_height`). The client sums them onto the
        /// ground so each mountain renders + you climb it; a boss or treasure sits on the
        /// summit. Streamed sections append more via `world.terrain_section`.
        #[serde(default)]
        pub peaks: Vec<[f32; 4]>,
        /// **CONTINENTS (WG-7):** this world's STRAITS — the inland seas that separate one
        /// landmass from the next ([`crate::coast::Strait`]). The initial chain's ride
        /// here; streamed sections append theirs via `world.terrain_section`.
        ///
        /// The client needs them for the same reason it needs `terrain_off`: its ground
        /// shader ramps a beach and tints a depth over `coast::sea_depth_with`, and its
        /// prop placement asks the same predicate the server collides with. A shoreline
        /// the client has not been told about is walkable ground drawn over open water.
        #[serde(default)]
        pub straits: Vec<crate::coast::Strait>,
        /// **The WORLD's seed — its public name** (CANON D19: the overworld is a
        /// *player-seeded* World, and §W5 stores this number instead of a map because the
        /// baseline is a pure function of it).
        ///
        /// It rides here because it is **the world's own fact, not the caller's request** —
        /// the same rule `tutorial` above exists to enforce. A diver who asks for seed X and
        /// is placed in a live world seeded Y must be TOLD Y; a client that displays what it
        /// asked for is the bug that pattern was added to prevent.
        #[serde(default)]
        pub world_seed: u64,
        /// **The coast's own shape:** this world's bays and isles ([`crate::coast::Lobe`]).
        /// The initial chain's ride here; streamed sections append theirs.
        #[serde(default)]
        pub lobes: Vec<crate::coast::Lobe>,
        /// **Inland water:** this world's standing bodies and river chains. Lakes, ponds,
        /// bogs, marshes, lagoons, oases, creeks, springs and rivers are all one of these
        /// two — the name is emergent from size, slope, biome and adjacency.
        #[serde(default)]
        pub basins: Vec<crate::coast::Basin>,
        #[serde(default)]
        pub rivers: Vec<crate::coast::RiverNode>,
        /// **THE SKY'S CONSTANTS** ([`crate::sky::Sky`]) — day length, the weather
        /// cycle's phase durations, and each biome's chance of actually being rained on.
        ///
        /// They ride here for the same reason `regions` does: they are balance
        /// (`[weather]`) and the client has no `balance.toml`, and they are a property of
        /// the WORLD fixed for its lifetime, so copying them onto a periodic message
        /// would be one more chance for two copies to disagree about what the sky is.
        ///
        /// `None` means the server did not say — an older build. The type carries that
        /// rather than a zeroed `Sky`, because a degenerate sky would render as a world
        /// stuck at midnight and read as a bug in the shader.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub sky: Option<crate::sky::Sky>,
        /// The world's tick at entry — the clock everything above is derived from. The
        /// client advances its own estimate from here, and `world.sky` corrects it.
        #[serde(default)]
        pub world_tick: u64,
    }
    /// Walkable extent of the instance (world-generation.md corridor bounds).
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct WorldBounds {
        pub x_min: f64,
        pub x_max: f64,
        /// Half-height of the corridor: walkable `y ∈ [-lateral, lateral]`.
        pub lateral: f64,
        /// Crossing west of this world-x returns you to Last City. The client draws
        /// the city's **wall + gate** here so you can see the boundary coming.
        #[serde(default)]
        pub west_return_border: f64,
        /// WG-4 radial fan arc (degrees); 0 = flat corridor. The content fans across
        /// this arc, leaving the western `360 - arc` sliver for Last City. The client
        /// uses it to place the city wall/gate as an ARC clipped to that western
        /// wedge (radius = `|west_return_border|`), instead of a straight wall that
        /// would spill across the fan's western content.
        #[serde(default)]
        pub radial_arc_degrees: f64,
    }
    /// One biome seam for the client to wall + gate.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct SeamView {
        pub x: f64,
        pub gap_y: f64,
        pub gap_half_width: f64,
        pub biome_from: String,
        pub biome_to: String,
    }
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Member {
        pub player_id: Id,
        pub username: String,
        pub character_class: CharacterClass,
        pub spawn_position: Position,
    }
    impl Message for Started {
        const TYPE: &'static str = "run.started";
    }

    /// S2C — **the world is being drawn, and this is the pass it is on.**
    ///
    /// ⚠️ **BEFORE THIS, THE CLIENT WAS SENT NOTHING UNTIL GENERATION FINISHED**, so the
    /// descent screen could only offer an elapsed clock — which reads as a hang rather than
    /// as work. And the wait is not short: measured in RELEASE, the initial eight-section
    /// chain takes **3.4-4.2 s**, and a world whose guaranteed route does not hold is thrown
    /// away and drawn again from scratch (up to twelve times), which is the one thing that
    /// can multiply that.
    ///
    /// It reaches the player *while the work is happening* because the game loop and each
    /// session's writer are **separate tasks**: the loop is blocked solid through generation,
    /// but the writer is polled on another worker and puts these on the socket as they are
    /// queued. Anything batched into the loop's normal dispatch would arrive with
    /// `run.started` and say nothing.
    ///
    /// **Structured, not a sentence.** The words are presentation and belong to the client;
    /// `index`/`total` is what makes an HONEST progress bar possible — the thing the old
    /// screen deliberately refused to draw, because a bar that fills on a timer is a lie
    /// that gets found out the first time a world takes twice as long.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Generating {
        /// Which pass: `maze` | `section` | `bend` | `route` | `restart`.
        pub step: String,
        /// For `section`, which one — 1-based, of `total`. Both `0` when the pass has no
        /// count of its own, which is how the client knows not to draw a bar.
        #[serde(default)]
        pub index: u32,
        #[serde(default)]
        pub total: u32,
        /// The theme of the ground just laid, when the pass has one. Real detail: this is
        /// the section's own representative biome, so the readout names the country being
        /// made rather than counting anonymous steps.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub biome: Option<String>,
        /// Which attempt this is, 1-based. A re-draw is invisible otherwise and looks
        /// exactly like the first one taking forever.
        #[serde(default)]
        pub attempt: u32,
    }
    impl Message for Generating {
        const TYPE: &'static str = "run.generating";
    }
    impl Generating {
        /// Every pass the server can report, and the ONE list both sides read.
        ///
        /// ⚠️ A step the client has no words for renders as a bare key — which is this
        /// repo's oldest failure mode wearing a new hat (`pack:` drove combat for a release
        /// without reaching the client). The keys live here so the client can be held to
        /// covering all of them by test, rather than to whatever the server happened to send
        /// the day someone last looked.
        ///
        /// ⚠️ **A RESTORE IS NOT A QUIETER BUILD — IT IS A LONGER ONE.** The last four keys
        /// are the passes of a fresh draw; `stream` and `shift` are the two a RESTORED world
        /// adds on top of them, because §W5 keeps only a seed and a small delta and rebuilding
        /// from that runs the whole generator and *then* walks the frontier back out and
        /// replays the Shift log. That path used to report nothing at all, so every re-dive
        /// into a persisted seed — which is most of them — sat on the descent screen's
        /// wordless fallback for the entire wait, the one case where the wait is longest.
        pub const STEPS: [&'static str; 7] =
            ["maze", "section", "bend", "route", "restart", "stream", "shift"];
    }

    /// One of the caller's heroes, for the party/roster panel: persistent name,
    /// class, level, and the four attributes at that level. Stats live here (the
    /// inventory party screen) rather than cluttering the battle HUD.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct HeroView {
        pub slot: i32,
        pub name: String,
        pub class_key: String,
        pub level: i32,
        pub str_: i32,
        pub mnd: i32,
        pub dex: i32,
        pub wll: i32,
        pub max_hp: i32,
        /// Current HP this run (wounds persist across battles until healed).
        #[serde(default)]
        pub hp: i32,
        /// This run's total XP and the level curve's threshold to advance —
        /// level (like XP) is tracked per player, not per individual hero, so
        /// every hero on the same player's roster carries the same values.
        #[serde(default)]
        pub xp: i64,
        #[serde(default)]
        pub xp_to_next: i64,
        /// Formation rank: `true` = back row (halved damage, targeted less). The
        /// player sets this per hero on the party screen; defaults to the class
        /// default (casters back) until overridden. See [`SetFormation`].
        #[serde(default)]
        pub back_row: bool,
        /// Afflictions this hero is carrying RIGHT NOW, out of combat included — they no
        /// longer expire, so one caught in a fight follows the hero down the road. The client
        /// needs them out here to reverse the controls of a distracted hero and black out a
        /// blinded one, and to grey a cure that would lift nothing.
        #[serde(default)]
        pub afflictions: Vec<String>,
    }

    /// S2C — the caller's current party roster (sent at run start and refreshed on
    /// level-up), for the inventory party panel.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Party {
        pub heroes: Vec<HeroView>,
        /// Every ability the party's classes can hold, with its magnitudes resolved
        /// from `balance.toml` (`meld_run::ability_effects`). The registry's prose can
        /// only say what KIND of thing an ability is — the numbers are `[TUNABLE]`s and
        /// the client has no balance file — so without this a row could not say what
        /// Power Strike costs or how much Trailblaze's mark is worth. Additive; a
        /// client that does not render it just shows the prose.
        #[serde(default)]
        pub abilities: Vec<AbilityView>,
        /// AD-2: the class-pair synergies this composition has ACTIVE, and the
        /// sequenced combos it can perform. The build feedback loop — a player has
        /// to see what their comp enables to chase a better one. Additive; older
        /// clients simply don't render them.
        #[serde(default)]
        pub synergies: Vec<SynergyView>,
        #[serde(default)]
        pub combos: Vec<ComboView>,
        /// How far along the track a creature has to be for any blow to send it back, and by
        /// how much: what the turn bar needs to show where a blow would leave it.
        #[serde(default)]
        pub cut_off: (f64, f64),
    }

    /// One ability, as the battle menu and the abilities panel need it: the registry's
    /// prose plus the magnitudes the server resolved from balance.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct AbilityView {
        pub key: String,
        /// The one-line magnitude ("1.75× damage · 40 of 100 Adrenaline (25 per Attack)").
        pub effect: String,
        /// Hunter only: what this skill costs in banked Adrenaline. `None` for every
        /// other class/key. Lets the client grey out a row it can't currently afford
        /// instead of letting the player submit it and be turn-lessly refused.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub adrenaline_cost: Option<i32>,
        /// The share of a turn it takes off each creature it hits, 1.0 for all of it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub knock: Option<f64>,
    }

    /// One active class-pair synergy, described for the party screen.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct SynergyView {
        pub key: String,
        pub name: String,
        pub description: String,
        /// The one-line mechanical effect ("every hero opens with 10 Barrier").
        pub effect: String,
    }

    /// One combo this comp can run, as setup -> payoff.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct ComboView {
        pub key: String,
        pub name: String,
        /// e.g. "Snare (Explorer) then Backstab (Shifter)".
        pub sequence: String,
        pub description: String,
        /// Damage multiplier on the payoff, as a percentage bonus (60 = +60%).
        pub bonus_pct: i32,
    }
    impl Message for Party {
        const TYPE: &'static str = "run.party";
    }

    /// S2C — the caller's earned **overworld class perks** ("party sense"). The
    /// server computes these from the party's class composition × shared
    /// `run_level` against the `[perks]` balance thresholds, and re-sends on run
    /// start and every level-up (alongside `run.party`). Each field is 0/absent
    /// when the gating class isn't in the party. The client gates all client-side
    /// perk rendering (avatar glow, mob nameplates, minimap, battle ATB reveal) by
    /// these values; `resonant_regen`/`phoenix_guard_aggro_mult` are enforced
    /// server-side and mirrored here only for a HUD hint. See CANON class taxonomy.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Perks {
        /// Explorer avatar-light intensity factor (0 = no Explorer in party).
        #[serde(default)]
        pub explorer_glow: f32,
        /// Explorer minimap tier: 0 none · 1 map+mob/portal · 2 +chests · 3 +harvestables.
        /// The Explorers are the order that maps and reclaims the world
        /// (docs/lore/factions.md), so the map is theirs.
        #[serde(default)]
        pub explorer_map: u8,
        /// World-units the Explorer minimap covers (0 when no map).
        #[serde(default)]
        pub explorer_map_radius: f32,
        /// Hunter prey-sense tier: 0 none · 1 mob level · 2 +HP bar · 3 +battle ATB
        /// reveal. Knowing what you are hunting is the Hunters' guild's whole job. On a delve
        /// floor any tier also reads a pack's size and kinds and what a boss is weak to and strong
        /// against, which ride the creature's tag (`group:`/`kinds:`, and
        /// `weak:`/`resist:`/`immune:`/`heals:`, `CL-4`).
        #[serde(default)]
        pub hunter_intel: u8,
        /// World-units within which a Shifter reveals DUNGEON entrances (0 = none).
        /// Shift-sense reads the instability that a door leaks.
        #[serde(default)]
        pub shifter_dungeon_radius: f32,
        /// Whether a Shifter can tell what an unopened delve chest holds — "check the
        /// weight", in the crew's own cant. The chest's tag carries it (`CL-4`).
        #[serde(default)]
        pub shifter_item_sense: bool,
        /// Dungeon CELLS within which a Shifter reveals armed traps (0 = none). The
        /// class was already the best at disarming; this is what lets it find one
        /// before somebody stands on it.
        #[serde(default)]
        pub shifter_trap_radius: f32,
        /// Hunter threat tier: 0 none · 1 elites/gatekeepers · 2 +aggressive mobs.
        /// Sits with `hunter_intel` because both are the same trade — sizing up what
        /// you are walking toward. The `psyker_*` aliases keep an older payload parsing.
        #[serde(default, alias = "psyker_threat")]
        pub hunter_threat: u8,
        /// Extended mob interest radius the Hunter reveals (0 when no Hunter).
        #[serde(default, alias = "psyker_reveal_radius")]
        pub hunter_reveal_radius: f32,
        /// Resonant overworld regen applied server-side, in HP/sec (display hint).
        #[serde(default)]
        pub resonant_regen: f32,
        /// Creatures a Psyker may hold pinned at once (0 = no Psyker in the party).
        #[serde(default)]
        pub psyker_hold_targets: u8,
        /// Seconds each pin lasts.
        #[serde(default)]
        pub psyker_hold_seconds: f32,
        /// Seconds between pins.
        #[serde(default)]
        pub psyker_hold_cooldown: f32,
        /// World-units within which a Psyker can reach a creature to pin it.
        #[serde(default)]
        pub psyker_hold_radius: f32,
        /// Whether the party's Psyker links minds with its co-op teammates — their
        /// positions ride the snapshot however far away they are. Positions only: the
        /// MAP belongs to the Explorer.
        #[serde(default)]
        pub psyker_mind_link: bool,
        /// World-units within which a Smithwright reveals ORE veins (0 = none). The
        /// Foundry reads rock; the Open Flower reads growing things, so the two
        /// crafters see the half of the world their own trade is built on.
        #[serde(default)]
        pub smithwright_ore_radius: f32,
        /// Multiplier on the channel to RAISE a station (1 = no Smithwright).
        #[serde(default = "one_f64")]
        pub smithwright_setup_mult: f64,
        /// Ore knocked off what raising a station costs (0 = none).
        #[serde(default)]
        pub smithwright_stock_discount: i32,
        /// Whether packing a bench up returns its WHOLE stock rather than part.
        #[serde(default)]
        pub smithwright_pack_full: bool,
        /// Extra jobs a Smithwright's bench serves before it is spent.
        #[serde(default)]
        pub smithwright_bench_uses: i32,
        /// World-units within which a Keeper reveals REAGENT beds (0 = none).
        #[serde(default)]
        pub keeper_reagent_radius: f32,
        /// Chance a harvest tick yields a second unit (0 = no Keeper).
        #[serde(default)]
        pub keeper_extra_unit_chance: f32,
        /// Multipliers on the alembic's regen field — how far it reaches and how
        /// hard it heals (1 = no Keeper, or not deep enough yet).
        #[serde(default = "one_f32")]
        pub keeper_field_radius_mult: f32,
        #[serde(default = "one_f32")]
        pub keeper_field_regen_mult: f32,
        /// Chance a harvested unit costs the node no stock at all (0 = none).
        #[serde(default)]
        pub keeper_free_unit_chance: f32,
        /// Phoenix Guard skirmish/aggro radius multiplier (≤1; 1 = no Phoenix Guard).
        #[serde(default = "one_f32")]
        pub phoenix_guard_aggro_mult: f32,
        /// Iron Hull — the Resonant Wake: how fast whatever is close and coming at this party
        /// moves, as a share of its speed (≤1; 1 = no Iron Hull) (DG-165).
        #[serde(default = "one_f32")]
        pub iron_hull_slow_mult: f32,
        /// Iron Hull — Hull-Listening: the order presses an ear to the deck and feels what
        /// is moving through it. Creatures are force-included in this player's snapshot out
        /// to this radius (the node-sense pattern, never a wider shared cull).
        #[serde(default)]
        pub iron_hull_listen_radius: f32,
        /// Rift Knight — Recall Blade, applied to the ground: loose loot comes to your hand
        /// through a micro-portal from this far away, instead of being walked over.
        #[serde(default)]
        pub rift_knight_recall_radius: f32,
        /// Rift Knight — Rift-Ready: a creature or delve pack that runs the party down opens
        /// an ordinary fight rather than an ambush (`CL-4`).
        #[serde(default)]
        pub rift_knight_unambushed: bool,
        /// Shifter — Way Sense: delve CELLS within which stairs, pads and exits show
        /// themselves before anyone has found them (0 = none).
        #[serde(default)]
        pub shifter_way_radius: f32,
        /// Iron Hull — Hull-Listening underground: delve CELLS within which a moving pack is
        /// heard, and drawn, through walls and out of sight (0 = none).
        #[serde(default)]
        pub iron_hull_hear_radius: f32,
    }
    fn one_f32() -> f32 {
        1.0
    }
    fn one_f64() -> f64 {
        1.0
    }
    /// Neutral perks (no gating class in the party). Note `phoenix_guard_aggro_mult`
    /// defaults to 1.0 (no aggro reduction), NOT 0.0 — so a derived `Default`
    /// would be wrong; this is hand-written to match the serde `default`. The same holds
    /// for the Smithwright's `setup_mult` and the Keeper's two field multipliers.
    impl Default for Perks {
        fn default() -> Self {
            Self {
                explorer_glow: 0.0,
                explorer_map: 0,
                explorer_map_radius: 0.0,
                hunter_intel: 0,
                shifter_dungeon_radius: 0.0,
                shifter_item_sense: false,
                shifter_trap_radius: 0.0,
                hunter_threat: 0,
                hunter_reveal_radius: 0.0,
                resonant_regen: 0.0,
                psyker_hold_targets: 0,
                psyker_hold_seconds: 0.0,
                psyker_hold_cooldown: 0.0,
                psyker_hold_radius: 0.0,
                psyker_mind_link: false,
                smithwright_ore_radius: 0.0,
                smithwright_setup_mult: 1.0,
                smithwright_stock_discount: 0,
                smithwright_pack_full: false,
                smithwright_bench_uses: 0,
                keeper_reagent_radius: 0.0,
                keeper_extra_unit_chance: 0.0,
                keeper_field_radius_mult: 1.0,
                keeper_field_regen_mult: 1.0,
                keeper_free_unit_chance: 0.0,
                phoenix_guard_aggro_mult: 1.0,
                iron_hull_slow_mult: 1.0,
                iron_hull_listen_radius: 0.0,
                rift_knight_recall_radius: 0.0,
                rift_knight_unambushed: false,
                shifter_way_radius: 0.0,
                iron_hull_hear_radius: 0.0,
            }
        }
    }

    impl Message for Perks {
        const TYPE: &'static str = "run.perks";
    }

    /// S2C — the party gained one or more levels this victory. Carries the
    /// before/after stats per hero so the client can play the classic JRPG
    /// "LEVEL UP!" stat-gain sequence. Sent alongside the refreshed `run.party`.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct LevelUp {
        pub new_run_level: i32,
        pub levels_gained: i32,
        pub heroes: Vec<HeroLevelUp>,
    }
    /// One hero's stat gains across a level-up (before → after).
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct HeroLevelUp {
        pub slot: i32,
        pub name: String,
        pub class_key: String,
        /// The level this hero rose from; absent (0) if the sender does not say.
        #[serde(default)]
        pub level_before: i32,
        pub level: i32,
        pub max_hp_before: i32,
        pub max_hp_after: i32,
        pub str_before: i32,
        pub str_after: i32,
        pub mnd_before: i32,
        pub mnd_after: i32,
        pub dex_before: i32,
        pub dex_after: i32,
        pub wll_before: i32,
        pub wll_after: i32,
    }
    impl Message for LevelUp {
        const TYPE: &'static str = "run.level_up";
    }

    /// S2C — a party slot opened in the middle of a dive and somebody walks up to take it
    /// (DG-107), or runs into the fight the party is in (DG-126), and then `path` is empty. They
    /// are in the party already: this is only what it looks like.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct HeroJoins {
        pub slot: i32,
        pub class_key: String,
        pub name: String,
        /// What they say when they get here.
        pub says: String,
        /// The way they come, over ground they can walk, ending beside the party.
        pub path: Vec<Position>,
        pub walk_ms: u64,
        pub says_ms: u64,
    }
    impl Message for HeroJoins {
        const TYPE: &'static str = "run.hero_joins";
    }

    /// S2C — one or more account-permanent unlocks just landed (roadmap `CL-1`).
    /// Sent the moment the milestone is met, not at extraction, so the reward
    /// arrives while the player still remembers what earned it. Also sent on
    /// connect with `banner: false` so the client knows what the account owns.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Unlocked {
        pub unlocks: Vec<UnlockView>,
        /// Everything the account owns now, so the party builder never has to
        /// accumulate deltas to know what it can field.
        pub owned: Vec<String>,
        pub party_slots: i32,
        /// Whether to announce these with the banner. False on the connect-time
        /// inventory: nobody wants four banners at login.
        pub banner: bool,
        /// PG-2: the deepest distance this account has ever reached, all-time. A departure
        /// hub is a thing the account owns, so it rides the inventory — and the client
        /// derives the hub LIST from `meld_proto::hubs` rather than being sent one, so the
        /// two sides cannot disagree about which hubs exist.
        #[serde(default)]
        pub deepest_ever: i32,
    }
    /// One unlock, described well enough for the banner and the locked row.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct UnlockView {
        pub key: String,
        pub name: String,
        /// `party_slot`, `class`, `title` or `style`.
        pub kind: String,
        /// The class key, when `kind == "class"`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub class_key: Option<String>,
        /// The slot number, when `kind == "party_slot"`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub slot: Option<i32>,
        pub trigger_text: String,
        pub banner: String,
        /// The unlock that has to be held FIRST, as a display name (`"Third party slot"`),
        /// or `None` when this one stands on its own.
        ///
        /// `granted_by` refuses an unlock whose prerequisite is not owned, and this view
        /// used to carry only `trigger_text` — so the locked row told a player to work a
        /// node dry for the Keeper, they did, and nothing happened, with nothing on screen
        /// naming the seat they were actually missing. A condition that is necessary but
        /// not sufficient has to say so.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub requires_name: Option<String>,
        /// Whether the caller already holds that prerequisite. The row is the only place
        /// that knows enough to say "next" rather than "later".
        #[serde(default)]
        pub requires_met: bool,
    }
    impl Message for Unlocked {
        const TYPE: &'static str = "run.unlocked";
    }

    /// S2C — a posted hunt moved (`AD-4`). Sent to the player whose progress changed,
    /// as it changes, so a hunt is something you watch fill rather than something you
    /// discover finished on your next walk past the board.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct HuntProgress {
        pub key: String,
        pub name: String,
        pub progress: i32,
        pub target: i32,
        /// True on the credit that finished it — the reward is waiting at the board.
        pub complete: bool,
    }
    impl Message for HuntProgress {
        const TYPE: &'static str = "run.hunt_progress";
    }

    /// C2S — begin working a resource node the avatar is standing next to (MS-2).
    /// Opens a **channel** that yields one unit per tick until the node is empty, the
    /// player moves, a fight starts, or [`CancelHarvest`] arrives — so this starts a
    /// gather rather than completing one. The node's
    /// `material` banks into the backpack and its `skill` gains XP (world-gen.md).
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Harvest {
        pub entity_id: Id,
    }
    impl Message for Harvest {
        const TYPE: &'static str = "run.harvest";
    }

    /// S2C — the END FIGHT is down (EW, first cut). The dive ends here: you are put back in
    /// Last City holding what you carried out plus `pieces` insured rewards, and your heroes
    /// are level 1 again, because levels were only ever dive-scoped.
    ///
    /// `omen` is deliberately unexplained. Three of the world's bosses stood together and
    /// the ground still is not still — whatever that means is EW-4's to answer.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct WorldEndFelled {
        pub omen: String,
        /// Milliseconds from the dive starting to the fight ending — what the board stars.
        pub clear_ms: i64,
        pub pieces: i32,
    }
    impl Message for WorldEndFelled {
        const TYPE: &'static str = "run.world_end_felled";
    }

    /// What a Vanguard posting records: not only how deep, but HOW. A run that fought 500
    /// encounters and one that fought none reach the same tile by completely different
    /// means, and both are worth reading on the board.
    #[derive(Debug, Clone, Copy, Serialize, Deserialize)]
    pub struct VanguardStamp {
        pub distance: i32,
        /// The player's headline level (their best hero's) at the moment of the posting.
        pub level: i32,
        pub fights: i32,
        pub flees: i32,
    }

    /// C2S — a Psyker PINS a creature where it stands (CL-2). Telekinesis is the one
    /// thing this order does that nobody else can, so its overworld perk is a verb
    /// rather than another way to see. The creature stops moving for
    /// `psyker_hold_seconds` and cannot close on the party — but it can still be walked
    /// into and fought, and a fight begun against a pinned creature opens with the whole
    /// party's gauges FULL: you chose the moment, so you get the first move.
    ///
    /// Refused (silently, as a no-op) when the party has no Psyker, when the cooldown is
    /// still running, when the target is out of reach, or when every hold is spent.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct PsykerHold {
        pub entity_id: Id,
    }
    impl Message for PsykerHold {
        const TYPE: &'static str = "run.psyker_hold";
    }

    /// C2S — open a treasure chest the avatar is standing next to. Rolls loot
    /// (chits + materials + deep-enough red gear) into the backpack (economy.md S2).
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct OpenChest {
        pub entity_id: Id,
    }
    impl Message for OpenChest {
        const TYPE: &'static str = "run.open_chest";
    }

    /// C2S — trade with a delve shop's vendor (DG-33). With no `item_kind` it only asks
    /// what is for sale; with one it buys `quantity` of it for the chits carried this dive.
    /// Either way the answer is a [`ShopStock`].
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Shop {
        pub entity_id: Id,
        #[serde(default)]
        pub item_kind: Option<String>,
        #[serde(default = "one_unit")]
        pub quantity: i32,
    }
    impl Message for Shop {
        const TYPE: &'static str = "run.shop";
    }

    fn one_unit() -> i32 {
        1
    }

    /// S2C — what a delve shop's vendor sells and at what price, and the chits the party
    /// carries (DG-33). Prices already include the depth the shop stands at.
    #[derive(Debug, Clone, Default, Serialize, Deserialize)]
    pub struct ShopStock {
        pub entity_id: Id,
        /// Whose counter it is, as `keepers::Keeper` puts it.
        #[serde(default)]
        pub keeper: String,
        pub rows: Vec<ShopRow>,
        pub chits: i64,
        /// Eyes of elites carried, which the red trader takes and nobody else does.
        #[serde(default)]
        pub trophies: i32,
        /// At the red trader's: how much likelier an epic or better is than on a first pull,
        /// in percent more.
        #[serde(default)]
        pub luck: i32,
        /// The party has just slept here (DG-161).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        pub slept: bool,
    }
    impl Message for ShopStock {
        const TYPE: &'static str = "run.shop_stock";
    }

    /// The row a delve shop's vendor rents its inn under (DG-36): buying it rests the party
    /// rather than putting anything in the pack.
    pub const INN_REST: &str = "inn_rest";

    #[derive(Debug, Clone, Default, Serialize, Deserialize)]
    pub struct ShopRow {
        pub item_kind: String,
        pub price: i64,
        /// Paid in the eyes of elites instead (DG-144).
        #[serde(default)]
        pub trophies: i32,
        /// The word on the button.
        #[serde(default)]
        pub verb: String,
        /// Empty where `item_kind` is an item, which has a name, a picture and words of its own.
        #[serde(default)]
        pub name: String,
        #[serde(default)]
        pub icon: String,
        #[serde(default)]
        pub about: String,
        /// Why it cannot be had, if it cannot.
        #[serde(default)]
        pub blocked: String,
        /// Chits this pays the player: a bounty done, or something sold.
        #[serde(default)]
        pub pays: i64,
        /// How many of it there are, where that matters.
        #[serde(default)]
        pub count: i32,
        /// The class of the hero this row is about, to show whose it is (DG-158).
        #[serde(default)]
        pub whose: String,
        /// The piece on this row, if it is gear (DG-109). `item_kind` is then only the
        /// row's own name, to buy it by.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub gear: Option<Box<LootGear>>,
    }

    /// C2S — attempt to DISARM the dungeon trap the avatar is standing on (DG-4).
    ///
    /// A Dex check the **Shifter** is far better at, and **failure springs the trap** — so
    /// this is a gamble against the alternative of routing around the cell, not a free
    /// cleanup. Deliberate and explicit: the trap is a hazard you choose to touch.
    ///
    /// ⚠️ The engine for this (`meld_dungeon_run::attempt_disarm`) shipped with DG-4a and
    /// had **no call site anywhere** until this message existed, so every
    /// `disarmable = true` in every authored dungeon was inert.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct DisarmTrap {
        pub entity_id: Id,
    }
    impl Message for DisarmTrap {
        const TYPE: &'static str = "run.disarm_trap";
    }

    /// C2S: whether to be asked before a stair down in the first delve (`world.stair_ask`).
    /// Off until sent, so a harness that walks onto a stair is still taken down it.
    #[derive(Debug, Clone, Default, Serialize, Deserialize)]
    pub struct StairMode {
        pub ask: bool,
    }
    impl Message for StairMode {
        const TYPE: &'static str = "run.stair_mode";
    }

    /// C2S: yes, take the stair, or the way home, the player is standing on.
    #[derive(Debug, Clone, Default, Serialize, Deserialize)]
    pub struct TakeStair {}
    impl Message for TakeStair {
        const TYPE: &'static str = "run.take_stair";
    }

    /// S2C: a trap went off under the caller's party (DG-47). `hp_lost` is the most any one
    /// hero lost; the roster that follows carries the rest.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct TrapSprung {
        pub kind: String,
        pub hp_lost: i32,
        /// It went off in the hands of whoever was disarming it.
        #[serde(default)]
        pub fumbled: bool,
        /// It put the whole party down, and Tansy stood it up again.
        #[serde(default)]
        pub rescued: bool,
    }
    impl Message for TrapSprung {
        const TYPE: &'static str = "run.trap_sprung";
    }

    /// S2C: the caller has beaten a delve floor (DG-137): how it went and what it paid. Any
    /// [`LevelUp`] it brought follows.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct FloorBeaten {
        pub floor: u32,
        /// `S`, `A`, `B`, `C` or `D`.
        pub grade: String,
        /// Of a hundred.
        pub points: i32,
        /// The most any one hero was paid.
        pub xp: i64,
        pub dealt: i64,
        pub taken: i64,
        pub secs: i64,
        /// Packs on the floor, and how many were beaten. A boss is one.
        pub packs: u32,
        pub beaten: u32,
        pub falls: u32,
        pub traps_sprung: u32,
        pub traps_disarmed: u32,
        /// What a bounty on this floor paid: nothing if it was not done.
        #[serde(default)]
        pub bounty: Option<i64>,
        /// Somebody standing has next to nothing left.
        pub close: bool,
        pub quick: bool,
        pub clean: bool,
    }
    impl Message for FloorBeaten {
        const TYPE: &'static str = "run.floor_beaten";
    }

    /// S2C: the caller's Shifter made a trap safe (DG-134).
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct TrapDisarmed {
        pub kind: String,
    }
    impl Message for TrapDisarmed {
        const TYPE: &'static str = "run.trap_disarmed";
    }

    /// C2S — raise a field workstation where the avatar stands (MS-1). Costs ore from
    /// the run backpack and a Meld skill level in the trade, both checked server-side.
    /// Deliberate and explicit (a menu choice, not a hotkey) because it spends what you
    /// gathered — the same reasoning that put the Town Portal on the menu.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct BuildStation {
        /// Which bench to raise (`smith`).
        pub kind: String,
    }
    impl Message for BuildStation {
        const TYPE: &'static str = "run.build_station";
    }

    /// C2S — raise a `Structure` where the avatar stands (CANON D21/§W3, `BD-2`). One
    /// intent for every function, because there is one primitive: what varies is the
    /// `function` key, from `meld_proto::structures`.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct BuildStructure {
        pub function: String,
        /// **Where** to put it (BD-9's aimed placement). Absent means the player's own
        /// feet, which is what the keyboard row still means and what every pre-BD-9 client
        /// sends — so this stayed optional rather than becoming a required field.
        ///
        /// Server-bounded by `[building] build_reach`: the client asking for a position is
        /// not the client choosing one, or you could build across the map.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub at: Option<crate::common::Position>,
        /// Facing, in degrees. A wall run has to be able to lie along its drag.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub yaw: Option<f64>,
    }
    impl Message for BuildStructure {
        const TYPE: &'static str = "run.build_structure";
    }

    /// C2S — spend one unit of ore repairing a structure you are standing at. The counter
    /// to attrition, and the reason held ground needs supply rather than just a builder.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct RepairStructure {
        pub entity_id: Id,
    }
    impl Message for RepairStructure {
        const TYPE: &'static str = "run.repair_structure";
    }

    /// C2S — pack a structure you own back down, for part of its materials.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct DemolishStructure {
        pub entity_id: Id,
    }
    impl Message for DemolishStructure {
        const TYPE: &'static str = "run.demolish_structure";
    }

    /// C2S — pack up a bench you raised. Its own channel (`[forge] station_teardown_ms`),
    /// and a bench with work left in it hands back part of the stock. Anyone may WORK at
    /// a station; only its owner may take it down.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct TeardownStation {
        pub entity_id: Id,
    }
    impl Message for TeardownStation {
        const TYPE: &'static str = "run.teardown_station";
    }

    /// C2S — ask whoever raised this station to do a piece of work for you. Anyone
    /// standing at one may ask; the station **owner's** skill is what the job is done at,
    /// and they take the XP — a station is a service its owner provides. **Ownership never
    /// moves**: the server only ever touches the requester's own gear and Vault.
    ///
    /// A smith's forge does `reroll` / `repair` / `enhance` on a piece; a Keeper's alembic
    /// does `brew` on a recipe.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct SmithRequest {
        /// The station being worked at (a `station:<kind>:<uses>` snapshot entity).
        pub entity_id: Id,
        /// The requester's own Vault gear.
        pub gear_id: Id,
        /// `make`, `reroll`, `repair` or `enhance` (a temporary edge that dies with the run).
        pub service: String,
        /// Material to spend on a reroll (ignored by a repair).
        #[serde(default)]
        pub material: String,
        /// The recipe a **brew** cooks, at a Keeper's alembic. Ignored by the smith's
        /// services, and `gear_id` is ignored by a brew — a pot has no piece in it.
        #[serde(default)]
        pub recipe: String,
        /// What to **make**, and which class it is for. Only a `make` reads these.
        #[serde(default)]
        pub slot: String,
        #[serde(default)]
        pub class_key: String,
        /// A trophy to quench it in, or empty.
        #[serde(default)]
        pub catalyst: String,
    }
    impl Message for SmithRequest {
        const TYPE: &'static str = "run.smith_request";
    }

    /// S2C — the heat is open: strike on the yellow. The bar is **red** and each blow
    /// has one **yellow** band on it; the marker sweeps the bar in `sweep_ms`. The server
    /// laid this out (from a seed it picked) and it is the only thing that grades a blow —
    /// a client renders the bar, it does not decide what happened on it.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct TempoStarted {
        pub job_id: Id,
        /// What is being worked, for the panel's own words.
        pub service: String,
        /// How many blows the piece takes.
        pub strikes: i32,
        /// One full pass of the marker, in milliseconds.
        pub sweep_ms: i64,
        /// One step each, in the order they are played.
        pub bands: Vec<TempoBand>,
        /// What is on the anvil: a gear slot, or what a recipe makes. For the picture.
        #[serde(default)]
        pub piece: String,
    }

    /// What the town anvil asks, whoever swings the hammer: stock and chits to make a piece, and
    /// chits a point to mend one. Rides `GET /v1/crafting/recipes`.
    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
    pub struct WorkPrices {
        pub own_stock: i32,
        pub own_chits: i64,
        pub own_mend: i64,
        pub smith_stock: i32,
        pub smith_chits: i64,
        pub smith_mend: i64,
    }

    /// What the player does in one step of the work.
    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum TempoPart {
        /// Hold to raise the fire, let go inside the band.
        Bellows,
        /// The marker swings to and fro; strike inside the band.
        #[default]
        Hammer,
        /// The heat falls away once; plunge it inside the band.
        Quench,
        /// A crack opens one `way`; answer that way before it cools. Sooner is better.
        Crack,
    }

    /// One step, as fractions of its bar (`0.0`–`1.0`): where it counts, and the narrower
    /// part of that where it counts for most.
    #[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
    pub struct TempoBand {
        pub lo: f64,
        pub hi: f64,
        #[serde(default)]
        pub best_lo: f64,
        #[serde(default)]
        pub best_hi: f64,
        #[serde(default)]
        pub part: TempoPart,
        /// Which way a crack runs: 0 up, 1 right, 2 down, 3 left.
        #[serde(default)]
        pub way: u8,
        /// How long this step's bar takes to cross once.
        #[serde(default)]
        pub sweep_ms: i64,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Landed {
        Best,
        Good,
        Missed,
    }

    impl TempoBand {
        /// How a strike at `at` landed. The server grades with this and the client draws with it.
        pub fn landed(&self, at: f64, way: u8) -> Landed {
            if at < self.lo || at > self.hi || (self.part == TempoPart::Crack && way != self.way) {
                Landed::Missed
            } else if at >= self.best_lo && at <= self.best_hi {
                Landed::Best
            } else {
                Landed::Good
            }
        }
    }
    impl Message for TempoStarted {
        const TYPE: &'static str = "run.tempo_started";
    }

    /// C2S — a blow, at the marker's position on the bar when the player struck.
    /// Out-of-range values are clamped, and blows past the last one are ignored: spam
    /// can neither raise nor lower a heat's quality.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Strike {
        pub job_id: Id,
        /// Where the marker was, as a fraction of the bar.
        pub at: f64,
        /// Which way the player answered a crack. Nothing else reads it.
        #[serde(default)]
        pub way: u8,
    }
    impl Message for Strike {
        const TYPE: &'static str = "run.strike";
    }

    /// S2C — what the smith did, or why they would not: one line, already written for
    /// the player, plus the station's remaining jobs so the prompt can count down.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct SmithResult {
        pub player_id: Id,
        pub entity_id: Id,
        pub gear_id: Id,
        pub service: String,
        pub ok: bool,
        pub message: String,
        pub uses_left: i32,
        /// The heat's quality, `0.0`–`1.0` — the blows that landed on yellow. What it
        /// bought depends on the service (the affix pool, the points restored, the size
        /// of a temporary edge).
        #[serde(default)]
        pub quality: f64,
    }
    impl Message for SmithResult {
        const TYPE: &'static str = "run.smith_result";
    }

    /// C2S — descend into a hand-designed dungeon whose entrance (`entity_id`, an
    /// `entrance:<dungeon>` snapshot entity) the avatar is standing next to
    /// (WG-1/DG-3b). A committed space: you leave by the exit or by dying, never a
    /// Town Portal. Deliberate (a keypress), never automatic on walking past.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct EnterDungeon {
        pub entity_id: Id,
    }
    impl Message for EnterDungeon {
        const TYPE: &'static str = "run.enter_dungeon";
    }

    /// C2S — opt into the fight already in progress nearby (the avatar must be
    /// within join range of the battle). The whole of the caller's party joins the
    /// existing side; teammates are never auto-pulled in.
    #[derive(Debug, Clone, Default, Serialize, Deserialize)]
    pub struct JoinBattle {}
    impl Message for JoinBattle {
        const TYPE: &'static str = "run.join_battle";
    }

    /// C2S — WATCH the nearest fight in reach without entering it (`SOC-3`). Joining
    /// is a commitment: it puts your heroes in the queue, splits the XP and can kill
    /// them. Watching costs nothing, which is the point — a fight you can see is a
    /// fight you can learn from, and reading whether the party over there is winning
    /// is how you decide whether to walk in.
    ///
    /// The target is whatever is nearest within `[ai] watch_radius`: another player's
    /// battle, or a creature-vs-creature **clash** (`CR-2`) — two mobs tearing at each
    /// other is a fight too, and the loot it leaves is why you would wait it out.
    /// Refused while you are in a fight of your own; you cannot watch and swing.
    #[derive(Debug, Clone, Default, Serialize, Deserialize)]
    pub struct WatchBattle {}
    impl Message for WatchBattle {
        const TYPE: &'static str = "run.watch_battle";
    }

    /// C2S — stop watching whatever fight this session was watching. Idempotent: a
    /// caller watching nothing is a no-op, not an error, because the client fires it
    /// off the same key that opened the feed.
    #[derive(Debug, Clone, Default, Serialize, Deserialize)]
    pub struct StopWatching {}
    impl Message for StopWatching {
        const TYPE: &'static str = "run.stop_watching";
    }

    /// S2C — the caller is now watching `player_id`'s whole run (`AX-8`): every
    /// `world.*`, `battle.*` and run message that player is sent comes to the caller too,
    /// until `run.watching_ended`. `run.stop_watching` ends it early.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Watching {
        pub player_id: Id,
        pub username: String,
    }
    impl Message for Watching {
        const TYPE: &'static str = "run.watching";
    }

    /// S2C — a watched run is over for the caller: `finished`, `left` (the player
    /// disconnected) or `stopped` (the caller asked).
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct WatchingEnded {
        pub player_id: Id,
        pub reason: String,
    }
    impl Message for WatchingEnded {
        const TYPE: &'static str = "run.watching_ended";
    }

    /// C2S — rename one of the caller's heroes (persistent, per-account). Takes
    /// effect immediately (the roster is re-sent) and is saved to the account.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct RenameHero {
        pub slot: i32,
        pub name: String,
    }
    impl Message for RenameHero {
        const TYPE: &'static str = "run.rename_hero";
    }

    /// C2S — set one of the caller's heroes to the front (`back_row=false`) or back
    /// (`back_row=true`) row. Persistent per-account, like [`RenameHero`]: takes
    /// effect immediately (the roster is re-sent) and applies to the next/active
    /// battle's Fighter, overriding the class default.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct SetFormation {
        pub slot: i32,
        pub back_row: bool,
    }
    impl Message for SetFormation {
        const TYPE: &'static str = "run.set_formation";
    }

    /// C2S — start an extraction channel. `method` is `"portal"` (stand at the
    /// single deep portal) or `"town_portal"` (consume a Town Portal item, works
    /// anywhere — the primary way out).
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct BeginExtraction {
        pub method: String, // "portal" | "town_portal"
        #[serde(default)]
        pub portal_entity_id: Option<Id>,
        #[serde(default)]
        pub item_id: Option<Id>,
    }
    impl Message for BeginExtraction {
        const TYPE: &'static str = "run.begin_extraction";
    }

    /// C2S — drink a potion on the overworld, out of combat. Same item menu, same
    /// backpack, same registry as the battle Item command — you just don't have to
    /// be bleeding in front of a monster to use one.
    ///
    /// Only the potions whose effect OUTLIVES a fight work here: heals, a full heal,
    /// a revive, an Insight Mote. Barrier/Regen/Evasion/Adrenaline are battle state
    /// that would evaporate before the next encounter, so the server refuses them
    /// rather than letting a player waste the bottle.
    ///
    /// The client sends only *what* and *on whom*; the server owns the magnitude,
    /// the stock check, and whether the effect applies at all.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct UseItem {
        pub item_kind: String,
        /// Which of the caller's heroes drinks it (0-based party slot).
        pub hero_slot: i32,
    }
    impl Message for UseItem {
        const TYPE: &'static str = "run.use_item";
    }

    /// C2S — stop an in-progress harvest channel on purpose (the "click away"
    /// gesture). Movement stops one too; this is for putting the tool down while
    /// standing still.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct CancelHarvest {}
    impl Message for CancelHarvest {
        const TYPE: &'static str = "run.cancel_harvest";
    }

    /// S2C — a channel began (interruptible; visible to the whole instance). Covers
    /// extraction *and* harvesting; `method` distinguishes them.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct ChannelStarted {
        pub client_seq: Option<u32>,
        pub player_id: Id,
        pub method: String,
        pub completes_at: u64,
        /// Milliseconds per **fill** — how long the client's progress bar takes to go
        /// from empty to full once. Extraction fills once and completes; a harvest
        /// repeats it, paying a unit each time, until `completes_at` (or an interrupt).
        /// `0` = unknown, draw no bar.
        #[serde(default)]
        pub fill_ms: u64,
    }
    impl Message for ChannelStarted {
        const TYPE: &'static str = "run.channel_started";
    }

    /// S2C — an extraction channel broke before completing.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct ChannelInterrupted {
        pub player_id: Id,
        pub reason: String, // damage_taken | battle_started | moved | cancelled | disconnected
    }
    impl Message for ChannelInterrupted {
        const TYPE: &'static str = "run.channel_interrupted";
    }

    /// S2C — a member's run reached a terminal state.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct MemberResult {
        pub run_id: Id,
        pub player_id: Id,
        pub result: RunResult,
        pub max_distance_reached: i32,
        pub banked: Option<Vec<ItemStack>>,
        pub lost: Option<Vec<ItemStack>>,
        /// Chits banked (on `extracted`) or forfeited (on `died`/`abandoned`) with
        /// this run. Minted into the persistent economy only on extraction.
        #[serde(default)]
        pub chits: i64,
        /// Red-chest gear banked into the Vault on extraction (empty on death, unless `banked`
        /// says the haul went home from the fight nobody can win).
        #[serde(default)]
        pub gear_banked: Vec<LootGear>,
        /// Whether this run cost any INSURED gear max durability. The tax rides hero
        /// FALLS rather than the run's outcome (GR-2, CANON D6), so this is `true` on
        /// an EXTRACTION in which a hero went down and was carried home — it is not a
        /// second way of saying `died`.
        pub durability_loss_applied: bool,
        /// Home from felling the last boss: this run beat the game (CANON D28).
        #[serde(default)]
        pub beat_the_game: bool,
    }
    impl Message for MemberResult {
        const TYPE: &'static str = "run.member_result";
    }

    /// S2C — authoritative delta to the recipient's own backpack.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct BackpackUpdate {
        pub changes: Vec<BackpackChange>,
        /// Signed change to the run's chits total (economy.md S1). Positive on a
        /// loot drop, negative when chits leaves the backpack (banked/dropped).
        #[serde(default)]
        pub chits_delta: i64,
        /// Red-chest gear added to the backpack by this update (loot drops).
        #[serde(default)]
        pub gear_added: Vec<LootGear>,
    }
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct BackpackChange {
        pub item: ItemStack,
        pub delta: String, // "added" | "removed"
        pub cause: String,
    }
    impl Message for BackpackUpdate {
        const TYPE: &'static str = "run.backpack_update";
    }

    /// One hero's POUCH: the items that hero can actually reach in a fight.
    ///
    /// The bag and the pouches are separate containers, not one pile with a bigger
    /// number. Loot always lands in the shared bag; moving it into a pouch is a
    /// deliberate overworld act, which is what makes "who is carrying the heals"
    /// a decision you make before the fight rather than during it.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct PouchView {
        pub hero_slot: i32,
        pub items: Vec<ItemStack>,
        /// Slots this pouch holds (`[runs] hero_pouch_slots`), so the client can show
        /// `4/10` without knowing balance.
        pub capacity: i32,
    }

    /// S2C — the caller's per-hero pouches, whole. Sent at run start and after any
    /// change (a transfer, or a potion drunk in battle). A snapshot rather than a
    /// delta: a pouch is small and bounded, so re-sending it costs less than the
    /// desync a dropped delta would cause.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Pouches {
        pub pouches: Vec<PouchView>,
    }
    impl Message for Pouches {
        const TYPE: &'static str = "run.pouches";
    }

    /// C2S — move `quantity` of `item_kind` between the shared bag and one hero's
    /// pouch. Overworld only: the server refuses it while the caller is in a battle,
    /// so a fight cannot be re-supplied from the bag mid-turn.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct MoveItem {
        pub item_kind: String,
        /// Which hero's pouch is the other end of the move.
        pub hero_slot: i32,
        /// `true` = bag → pouch, `false` = pouch → bag.
        pub to_pouch: bool,
        /// Defaults to 1 when absent.
        #[serde(default)]
        pub quantity: i32,
    }
    impl Message for MoveItem {
        const TYPE: &'static str = "run.move_item";
    }

    /// C2S — equip (or unequip) a piece of this run's not-yet-banked loot gear
    /// onto one of the caller's hero slots. Unlike Vault equip (HTTP,
    /// persistent, effective from the next dive), this is run-scoped: it
    /// applies immediately to the caller's remaining battles this run, and —
    /// like the rest of the backpack — is lost on death; only a successful
    /// extraction banks it (already equipped, if worn) into the Vault.
    /// `hero_slot: None` unequips.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct EquipLoot {
        pub gear_id: Id,
        #[serde(default)]
        pub hero_slot: Option<i32>,
    }
    impl Message for EquipLoot {
        const TYPE: &'static str = "run.equip_loot";
    }

    /// C2S — dress one hero in the best of THIS RUN'S loot, the run-scoped twin of
    /// `POST /v1/party/heroes/:slot/equip-best`.
    ///
    /// The HTTP one dresses a hero from the **Vault**, and a Vault loadout only takes
    /// effect from the next dive — so pressing "Equip best" during a run changed nothing
    /// the player could see and ignored every piece the dive had just turned up. Loot is
    /// the world actor's state, not the database's, so its "best" is decided here.
    /// Same narrowness as the Vault version: only pieces nobody is wearing (or that this
    /// hero already has on), never a teammate's.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct EquipLootBest {
        pub hero_slot: i32,
    }
    impl Message for EquipLootBest {
        const TYPE: &'static str = "run.equip_loot_best";
    }

    /// S2C — authoritative snapshot of the recipient's current run-loot gear
    /// (found this run, not yet banked): sent whenever it changes (new loot,
    /// an equip/unequip) so the Equip tab always reflects the truth.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct RunGear {
        pub gear: Vec<LootGear>,
    }
    impl Message for RunGear {
        const TYPE: &'static str = "run.gear";
    }
}

// ------------------------------------------------------------------ guild ---

/// SOC-2. A guild is changed over HTTP (`crate::guilds`); this is how its members hear of it.
pub mod guild {
    use super::*;
    use crate::guilds::{Bounty, Growth, Joining, Rank};

    /// S2C: the player's guild and who has invited them, whenever either changes.
    #[derive(Debug, Clone, Default, Serialize, Deserialize)]
    pub struct State {
        #[serde(default)]
        pub guild: Option<View>,
        #[serde(default)]
        pub asks: Vec<Pending>,
    }
    impl Message for State {
        const TYPE: &'static str = "guild.state";
    }

    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    pub struct View {
        pub id: Id,
        pub name: String,
        pub tag: String,
        pub flag: crate::flags::Flag,
        pub motto: String,
        pub joining: Joining,
        pub growth: Growth,
        /// The rank of whoever this is sent to.
        pub rank: Rank,
        pub members: Vec<Member>,
        pub asks: Vec<Asking>,
        #[serde(default)]
        pub bounties: Vec<Bounty>,
    }

    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    pub struct Member {
        pub username: String,
        pub rank: Rank,
        /// What they have earned the guild since they joined it.
        pub renown: i64,
        pub place: super::lobby::Place,
    }

    /// Somebody on the way into the guild. `invited_by` is absent when they asked themself.
    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    pub struct Asking {
        pub username: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub invited_by: Option<String>,
    }

    /// A guild the player has asked to join, or been invited to.
    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    pub struct Pending {
        pub id: Id,
        pub name: String,
        pub tag: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub invited_by: Option<String>,
    }
}

// ------------------------------------------------------------------- chat ---

/// Saying something to the other people on the server.
///
/// Deliberately NOT proximity: distance would make a line silently vanish, and "did that
/// send?" is the worst possible first experience of a chat box. A channel is a named room
/// you can reason about.
pub mod chat {
    use super::*;

    /// Which room a line goes to.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum Channel {
        /// Everyone the sender is among: in the same delve, or in town. The default.
        #[default]
        Party,
        /// Every authenticated session, in a dive or not — so someone in town can answer
        /// someone who is deep, which is the whole reason to have a second channel.
        World,
        /// The sender's co-op group (SOC-1), wherever its members are.
        Group,
        /// One player, by name.
        Whisper,
        /// The sender's guild (SOC-2), wherever its members are.
        Guild,
    }

    /// C2S — say something. The server stamps who and when; a client that claimed either
    /// would be a client that can impersonate.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Say {
        pub text: String,
        #[serde(default)]
        pub channel: Channel,
        /// Whom a whisper is for.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub to: Option<String>,
    }
    impl Message for Say {
        const TYPE: &'static str = "chat.say";
    }

    /// S2C — somebody said something. Echoed to the sender too, so the transcript every
    /// client holds is the server's, in the server's order.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Line {
        pub player_id: Id,
        pub username: String,
        pub text: String,
        pub channel: Channel,
        /// Whom a whisper was for.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub to: Option<String>,
        /// The tag of the speaker's guild.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub tag: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub flag: Option<crate::flags::Flag>,
        pub ts: u64,
    }
    impl Message for Line {
        const TYPE: &'static str = "chat.line";
    }

    /// S2C — why a line was not sent, in words for the player.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Refused {
        pub why: String,
    }
    impl Message for Refused {
        const TYPE: &'static str = "chat.refused";
    }

    /// C2S — stop hearing somebody (`blocked`), or hear them again. Kept with the account.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Block {
        pub username: String,
        pub blocked: bool,
    }
    impl Message for Block {
        const TYPE: &'static str = "chat.block";
    }

    /// S2C — everybody the caller has blocked: on connect, and whenever it changes.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Blocked {
        pub names: Vec<String>,
    }
    impl Message for Blocked {
        const TYPE: &'static str = "chat.blocked";
    }

    /// The longest thing anyone may say at once. A cap belongs on the wire type rather
    /// than at the one call site that happens to enforce it today.
    pub const TEXT_MAX: usize = 400;
}

// --------------------------------------------------------------- onboarding ---

/// The account-permanent "have I seen this yet" popups: the town welcome tour
/// and the first-dive briefing. Deliberately not named "tutorial" anywhere in
/// this wire surface — that word already means something else in this protocol
/// (`run::EnterMaze.tutorial`, a silent world-generation flag).
pub mod onboarding {
    use super::*;

    /// C2S — the caller dismissed the town welcome tour (finished it, or ticked
    /// "don't show again"). Empty payload; the account comes from the socket.
    #[derive(Debug, Clone, Default, Serialize, Deserialize)]
    pub struct TownSeen {}
    impl Message for TownSeen {
        const TYPE: &'static str = "onboarding.town_seen";
    }

    /// C2S — the caller dismissed the first-dive briefing.
    #[derive(Debug, Clone, Default, Serialize, Deserialize)]
    pub struct RunSeen {}
    impl Message for RunSeen {
        const TYPE: &'static str = "onboarding.run_seen";
    }

    /// Everything the first delve explains once per account, by key. The server keeps no
    /// other, so a client cannot fill an account with words of its own.
    pub const LESSONS: &[&str] = &[
        "heal", "help", "wound", "boss", "creature", "room", "trap", "equip", "chest", "gather", "inn", "exit",
        "gear", "vault", "stair", "goal", "goal_level", "walk", "fight", "homecoming", "defeat", "last_stand", "jaws",
        "plates", "eye", "swell", "ambush", "surprise", "surrounded", "unbeatable",
        "resisted", "rescued",
    ];

    /// C2S — the caller has learned one of [`LESSONS`]. Idempotent; an unknown key is dropped.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct LessonLearned {
        pub lesson: String,
    }
    impl Message for LessonLearned {
        const TYPE: &'static str = "onboarding.lesson_learned";
    }

    /// S2C — what this account has already dismissed. Sent once, right after the
    /// account's post-connect DB load lands (never on the immediate `Connected`
    /// message, which fires before that load could possibly have finished) — so
    /// a returning player's client never has to guess whether the real flags
    /// have arrived yet before deciding whether to show either popup.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Status {
        pub town_seen: bool,
        pub run_seen: bool,
        /// The [`LESSONS`] this account has learned.
        #[serde(default)]
        pub lessons: Vec<String>,
    }
    impl Message for Status {
        const TYPE: &'static str = "onboarding.status";
    }
}

// --------------------------------------------------------------------- look ---

/// How the caller's own interface looks and what colors their heroes wear (`crate::styles`).
/// Others are told only of the heroes, on their map row and in a fight.
pub mod look {
    use super::*;
    use crate::styles::{Part, Wearing};

    /// C2S. Wear `style` on one part. Answered with [`Worn`] either way.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Wear {
        pub part: Part,
        pub style: String,
    }
    impl Message for Wear {
        const TYPE: &'static str = "look.wear";
    }

    /// S2C. What this account has on: once after connecting, and after every [`Wear`].
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Worn {
        pub wearing: Wearing,
    }
    impl Message for Worn {
        const TYPE: &'static str = "look.worn";
    }
}

// ----------------------------------------------------------------- tactics ---

/// Who gives each of the caller's heroes its orders in a fight (`crate::tactics`). The client
/// gives them; the server only remembers.
pub mod tactics {
    use super::*;
    use crate::tactics::PartyTactics;

    /// C2S. Keep these with the account. Not answered: a late answer would undo a newer choice.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Set {
        pub tactics: PartyTactics,
    }
    impl Message for Set {
        const TYPE: &'static str = "tactics.set";
    }

    /// S2C. What this account last set, once after connecting.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Kept {
        pub tactics: PartyTactics,
    }
    impl Message for Kept {
        const TYPE: &'static str = "tactics.kept";
    }
}

// ---------------------------------------------------------------- supplies ---

/// What each item really does (UX-50). [`crate::consumables`] says what kind of thing an item
/// is; how much is balance's, which the client does not have.
pub mod supplies {
    use super::*;

    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    pub struct Supply {
        /// A [`crate::consumables::CONSUMABLES`] key.
        pub key: String,
        /// Its effect with its numbers: "Heals 40% of max HP".
        pub effect: String,
        /// The share of their max HP a hero gets from it at once, healed or stood back up.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub hp_share: Option<f64>,
    }

    /// S2C. Every item, once after connecting.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Known {
        pub supplies: Vec<Supply>,
    }
    impl Message for Known {
        const TYPE: &'static str = "supplies.known";
    }
}

// -------------------------------------------------------------------- lobby ---

/// A co-op group (SOC-1): up to four players who form up by code or by invitation, ready
/// up, and go down together. It outlives the dive: `lobby.start` empties nobody out of it,
/// so the same group is there when its members come home. Solo play skips this entirely
/// via `run.enter_maze`.
pub mod lobby {
    use super::*;

    /// C2S — create a new lobby (caller becomes host + first member).
    #[derive(Debug, Clone, Default, Serialize, Deserialize)]
    pub struct Create {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub party: Option<Vec<CharacterClass>>,
        /// **Which WORLD this group is forming up to dive into** — a seed, the world's
        /// own identity (CANON §W1). Absent rolls a fresh one at `lobby.start`.
        ///
        /// It is settled by the HOST at create time rather than at start, because it is
        /// the one thing a joiner needs to know BEFORE they ready up: which place they
        /// are agreeing to go to. It rides back on every `lobby.state`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub seed: Option<u64>,
        /// The group is forming up for a dungeon-mode run (DG-12), not a world dive.
        /// Settled at create time for the same reason as `seed`.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        pub dungeon_mode: bool,
        /// Which delve the group goes down (DG-21). Absent, the gentlest.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub delve: Option<String>,
        /// How many of [`crate::delve_conditions`] to start the group on.
        #[serde(default, skip_serializing_if = "is_zero_u8")]
        pub conditions: u8,
    }
    impl Message for Create {
        const TYPE: &'static str = "lobby.create";
    }

    /// C2S — join an existing lobby by its code.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Join {
        pub code: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub party: Option<Vec<CharacterClass>>,
    }
    impl Message for Join {
        const TYPE: &'static str = "lobby.join";
    }

    /// C2S — toggle the caller's ready flag.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Ready {
        pub ready: bool,
        /// The heroes the caller is bringing now. Absent keeps the ones they joined with:
        /// a group outlives its dives, and a party is mustered again between them.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub party: Option<Vec<CharacterClass>>,
    }
    impl Message for Ready {
        const TYPE: &'static str = "lobby.ready";
    }

    /// C2S — ask an online player into the caller's group, by name. Any member may.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Invite {
        pub username: String,
    }
    impl Message for Invite {
        const TYPE: &'static str = "lobby.invite";
    }

    /// C2S — turn an invitation down. Accepting one is `lobby.join` with its code.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Decline {
        pub code: String,
    }
    impl Message for Decline {
        const TYPE: &'static str = "lobby.decline";
    }

    /// C2S — host only: put a member out of the group. A run they are on goes on.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Kick {
        pub player_id: Id,
    }
    impl Message for Kick {
        const TYPE: &'static str = "lobby.kick";
    }

    /// C2S — host only: hand the group to another member, who has to be online.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Lead {
        pub player_id: Id,
    }
    impl Message for Lead {
        const TYPE: &'static str = "lobby.lead";
    }

    /// C2S — host only: how many of [`crate::delve_conditions`] the group's runs have on. It
    /// is held to what everybody playing has open, and changing it takes back every "ready".
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Conditions {
        pub conditions: u8,
    }
    impl Message for Conditions {
        const TYPE: &'static str = "lobby.conditions";
    }

    /// C2S — choose between playing and only watching (`AX-8`). A watcher brings no
    /// heroes, does not have to be ready, and is shown the run a player in the lobby has.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Watch {
        pub watching: bool,
    }
    impl Message for Watch {
        const TYPE: &'static str = "lobby.watch";
    }

    /// C2S — leave the current lobby.
    #[derive(Debug, Clone, Default, Serialize, Deserialize)]
    pub struct Leave {}
    impl Message for Leave {
        const TYPE: &'static str = "lobby.leave";
    }

    /// C2S — host only: launch the dive with every member who is online. All of them have
    /// to be in town and ready.
    #[derive(Debug, Clone, Default, Serialize, Deserialize)]
    pub struct Start {}
    impl Message for Start {
        const TYPE: &'static str = "lobby.start";
    }

    /// Where a member of a group is.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum Place {
        #[default]
        Town,
        /// On a run, with the group or without it.
        Run,
        /// Disconnected. Their seat is kept while anybody else in the group is online.
        Offline,
    }

    /// One member in a lobby (S2C view).
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct MemberView {
        pub player_id: Id,
        pub username: String,
        pub party: Vec<CharacterClass>,
        pub ready: bool,
        #[serde(default)]
        pub place: Place,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        pub watching: bool,
    }

    /// S2C — authoritative lobby state, broadcast to all members on any change.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct State {
        pub code: String,
        pub host_player_id: Id,
        pub members: Vec<MemberView>,
        /// The world this group will dive into, if the host named one. `None` means a
        /// fresh roll at `lobby.start` — the seed is not decided yet, and a lobby that
        /// showed a number here before one was chosen would be inventing the answer.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub seed: Option<u64>,
        /// The group is going down a delve (DG-12) rather than into the world.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        pub dungeon_mode: bool,
        /// Which delve: the one the host named, or the one the host's account is steered to
        /// (DG-21).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub delve: Option<String>,
        /// Names of players who have been asked and have not answered.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub invited: Vec<String>,
        /// How many of [`crate::delve_conditions`] the next run will have on.
        #[serde(default, skip_serializing_if = "is_zero_u8")]
        pub conditions: u8,
        /// The most it could have: what everybody playing has open.
        #[serde(default, skip_serializing_if = "is_zero_u8")]
        pub conditions_open: u8,
    }
    impl Message for State {
        const TYPE: &'static str = "lobby.state";
    }

    /// S2C — somebody wants the recipient in their group.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Invited {
        pub code: String,
        /// Who asked, by name.
        pub from: String,
        /// Everybody in the group already, by name.
        pub members: Vec<String>,
    }
    impl Message for Invited {
        const TYPE: &'static str = "lobby.invited";
    }

    /// S2C — an invitation no longer stands: the group is gone or has no seat left.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Uninvited {
        pub code: String,
    }
    impl Message for Uninvited {
        const TYPE: &'static str = "lobby.uninvited";
    }

    /// S2C, to the whole group — somebody turned its invitation down.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Declined {
        pub username: String,
    }
    impl Message for Declined {
        const TYPE: &'static str = "lobby.declined";
    }

    /// S2C — the recipient is no longer in the group: they left, or the host put them out.
    #[derive(Debug, Clone, Default, Serialize, Deserialize)]
    pub struct Closed {
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        pub kicked: bool,
    }
    impl Message for Closed {
        const TYPE: &'static str = "lobby.closed";
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::envelope::Envelope;

    #[test]
    fn authenticate_type_string_matches_canon() {
        assert_eq!(session::Authenticate::TYPE, "session.authenticate");
        assert_eq!(battle::SubmitAction::TYPE, "battle.submit_action");
        assert_eq!(run::EnterMaze::TYPE, "run.enter_maze");
    }

    /// A CALL HAS TO REACH THE CLIENT AS ITS OWN EVENT (`CR-11`). Creatures appearing
    /// mid-fight with nothing on the wire to explain them is the `pack:` lesson again — a
    /// token nothing renders is a token that does not exist to the player — and re-sending
    /// `battle.started` instead would throw away every bar being read.
    #[test]
    fn reinforcements_round_trip_as_their_own_event() {
        assert_eq!(battle::Reinforcements::TYPE, "battle.reinforcements");
        let msg = battle::Reinforcements {
            battle_id: "b1".to_string(),
            called_by: "c-lead".to_string(),
            joining_enemies: Vec::new(),
            another_pack: false,
        };
        let json = serde_json::to_string(&msg).unwrap();
        let back: battle::Reinforcements = serde_json::from_str(&json).unwrap();
        assert_eq!(back.called_by, "c-lead");
        assert_eq!(back.battle_id, "b1");
        // snake_case on the wire (CANON §I).
        assert!(json.contains("\"called_by\""), "{json}");
        assert!(json.contains("\"joining_enemies\""), "{json}");
    }

    // The field-station pair, on the wire: a build is a kind, a request names the
    // station AND the requester's own gear (never anyone else's), and the reply is a
    // sentence plus the jobs the station has left.
    #[test]
    fn the_field_station_messages_round_trip() {
        assert_eq!(run::BuildStation::TYPE, "run.build_station");
        assert_eq!(run::TeardownStation::TYPE, "run.teardown_station");
        assert_eq!(run::SmithRequest::TYPE, "run.smith_request");
        assert_eq!(run::SmithResult::TYPE, "run.smith_result");

        let json = r#"{"type":"run.smith_request","seq":7,"ts":1,"payload":{"entity_id":"station-smith-0","gear_id":"0195d001-aaaa-7abc-8f01-23456789abcd","service":"reroll","material":"dune_ingot"}}"#;
        let env: Envelope<run::SmithRequest> = serde_json::from_str(json).unwrap();
        assert_eq!(env.payload.entity_id, "station-smith-0");
        assert_eq!(env.payload.service, "reroll");
        let back: run::SmithRequest =
            serde_json::from_str(&serde_json::to_string(&env.payload).unwrap()).unwrap();
        assert_eq!(back.material, "dune_ingot");

        // A repair carries no material, so the field is optional on the wire.
        let repair: run::SmithRequest = serde_json::from_str(
            r#"{"entity_id":"station-smith-0","gear_id":"g","service":"repair"}"#,
        )
        .unwrap();
        assert!(repair.material.is_empty());

        let reply: run::SmithResult = serde_json::from_str(
            r#"{"player_id":"p","entity_id":"station-smith-0","gear_id":"g","service":"repair","ok":true,"message":"mended +6 for 24c","uses_left":3}"#,
        )
        .unwrap();
        assert!(reply.ok && reply.uses_left == 3);
        assert_eq!(reply.quality, 0.0, "an old reply without a quality still parses");

        // The heat: the server hands over the bar, the client hands back blows.
        assert_eq!(run::TempoStarted::TYPE, "run.tempo_started");
        assert_eq!(run::Strike::TYPE, "run.strike");
        let heat: run::TempoStarted = serde_json::from_str(
            r#"{"job_id":"j1","service":"reroll","strikes":2,"sweep_ms":1400,"bands":[{"lo":0.1,"hi":0.4},{"lo":0.5,"hi":0.8}]}"#,
        )
        .unwrap();
        assert_eq!(heat.bands.len(), 2);
        assert!((heat.bands[1].hi - 0.8).abs() < 1e-9);
        let blow: run::Strike =
            serde_json::from_str(r#"{"job_id":"j1","at":0.25}"#).unwrap();
        assert!((blow.at - 0.25).abs() < 1e-9);
    }

    #[test]
    fn terrain_section_round_trips() {
        // ⚠️ **AND IT TOLERATES AN OLDER SERVER'S EXTRA FIELDS.** This payload still carries
        // the retired elevation grid (`y_min`/`cell`/`cols`/`rows`/`levels`/`connectors`),
        // which `WG-11` stage 5 removed along with discrete terraces — kept in the fixture on
        // purpose, because a client that refused to parse a message with unknown members
        // would drop every landform in it rather than the fields it no longer wants.
        let json = r#"{"type":"world.terrain_section","seq":5,"ts":1,"payload":{"index":2,"start_x":40.0,"end_x":72.0,"y_min":-28.0,"cell":2.0,"cols":16,"rows":28,"levels":[0,1,1],"connectors":[{"kind":"ladder","position":{"x":50.0,"y":-6.0},"lo":0,"hi":1,"radius":2.2}],"path":[{"x":40.0,"y":0.0},{"x":72.0,"y":3.0}]}}"#;
        let env: Envelope<world::TerrainSection> = serde_json::from_str(json).unwrap();
        assert_eq!(env.payload.index, 2);
        assert_eq!(env.payload.start_x, 40.0);
        assert_eq!(env.payload.path.len(), 2);
        // Round-trips back out — without the fields that are gone.
        let s = serde_json::to_string(&env.payload).unwrap();
        assert!(!s.contains("levels"), "the retired elevation grid is back on the wire: {s}");
        assert!(!s.contains("connectors"), "connectors are back on the wire: {s}");
        let back: world::TerrainSection = serde_json::from_str(&s).unwrap();
        assert_eq!(back.end_x, 72.0);
        assert_eq!(back.path.len(), 2);
    }

    #[test]
    fn dungeon_scene_round_trips() {
        assert_eq!(world::DungeonScene::TYPE, "world.dungeon_scene");
        let scene = world::DungeonScene {
            active: true,
            theme: "forest".to_string(),
            floor: 1,
            width: 24,
            height: 18,
            delve: true,
            number: 2,
            level: 2,
            levels: 3,
            look: "drowned_temple".to_string(),
        };
        let s = serde_json::to_string(&scene).unwrap();
        let back: world::DungeonScene = serde_json::from_str(&s).unwrap();
        assert_eq!(back, scene);
        // Exit form: minimal wire (only `active`) still decodes, theme defaults empty.
        let exit: world::DungeonScene =
            serde_json::from_str(r#"{"active":false}"#).unwrap();
        assert!(!exit.active);
        assert_eq!(exit.theme, "");
    }

    #[test]
    fn floor_goal_round_trips_and_a_bare_one_means_no_goals() {
        assert_eq!(world::FloorGoal::TYPE, "world.floor_goal");
        let goal = world::FloorGoal {
            floor: 3,
            boss_beaten: Some(false),
            reach_level: Some(30),
            short: vec![("Ada".to_string(), 2)],
            survive_ms: None,
            elites_left: Some(4),
            elite_way: Some("north-east".into()),
            time_limit_ms: Some(240_000),
            remaining_ms: Some(61_500),
            shaking_ms: Some(90_000),
            falling_ms: Some(30_000),
            way_on_open: false,
            shop: false,
            number: 3,
            level: 1,
            levels: 3,
            chase: None,
        };
        let s = serde_json::to_string(&goal).unwrap();
        assert_eq!(serde_json::from_str::<world::FloorGoal>(&s).unwrap(), goal);
        let none: world::FloorGoal = serde_json::from_str(r#"{"floor":0,"way_on_open":true}"#).unwrap();
        assert_eq!((none.boss_beaten, none.reach_level, none.time_limit_ms), (None, None, None));
        assert_eq!((none.elites_left, none.elite_way), (None, None), "nobody is hunted here");
        assert_eq!((none.number, none.level, none.levels), (0, 0, 0), "an older server sends no place");
        let one = world::FloorGoal { level: 0, levels: 0, ..goal };
        assert!(!serde_json::to_string(&one).unwrap().contains("levels"), "a floor of one level says nothing");
    }

    #[test]
    fn a_world_dive_does_not_say_dungeon_mode_on_the_wire() {
        let dive: run::EnterMaze = serde_json::from_str("{}").unwrap();
        assert!(!dive.dungeon_mode);
        assert!(!serde_json::to_string(&dive).unwrap().contains("dungeon_mode"));
    }

    #[test]
    fn snapshot_entity_level_is_optional_and_defaults() {
        // Old wire (no `level`) still decodes; absent → None.
        let json = r#"{"entity_id":"m","position":{"x":1.0,"y":2.0},"velocity":{"x":0.0,"y":0.0},"avatar_state":"active"}"#;
        let e: movement::SnapshotEntity = serde_json::from_str(json).unwrap();
        assert_eq!(e.level, None);
    }

    #[test]
    fn snapshot_entity_mob_intel_is_optional_and_round_trips() {
        // Old wire (no intel fields) still decodes; all absent → None.
        let json = r#"{"entity_id":"m","position":{"x":1.0,"y":2.0},"velocity":{"x":0.0,"y":0.0},"avatar_state":"mob:dune_wyrm:beasts"}"#;
        let e: movement::SnapshotEntity = serde_json::from_str(json).unwrap();
        assert_eq!(e.mob_level, None);
        assert_eq!(e.hp, None);
        assert_eq!(e.encounter_class, None);
        // A fully-populated mob round-trips.
        let full = movement::SnapshotEntity {
            entity_id: "m".into(),
            position: Position { x: 1.0, y: 2.0 },
            velocity: movement::Velocity { x: 0.0, y: 0.0 },
            avatar_state: Some("mob:dune_wyrm:beasts".into()),
            level: Some(1),
            mob_level: Some(7),
            hp: Some(30),
            max_hp: Some(52),
            encounter_class: Some("elite".into()),
            aggression: Some("aggressive".into()),
            player_name: None,
            player_flag: None,
            player_class: None,
            player_look: None,
        };
        let s = serde_json::to_string(&full).unwrap();
        let back: movement::SnapshotEntity = serde_json::from_str(&s).unwrap();
        assert_eq!(back.mob_level, Some(7));
        assert_eq!(back.hp, Some(30));
        assert_eq!(back.max_hp, Some(52));
        assert_eq!(back.encounter_class.as_deref(), Some("elite"));
        assert_eq!(back.aggression.as_deref(), Some("aggressive"));
    }

    #[test]
    fn perks_round_trips_and_defaults_sanely() {
        assert_eq!(run::Perks::TYPE, "run.perks");
        // Old/empty wire: aggro mult defaults to 1.0 (no Phoenix Guard), rest to 0.
        let empty: run::Perks = serde_json::from_str("{}").unwrap();
        assert_eq!(empty.phoenix_guard_aggro_mult, 1.0);
        assert_eq!(empty.hunter_intel, 0);
        assert_eq!(empty.explorer_map, 0);
        assert!(!empty.shifter_item_sense);
        let env_json = r#"{"type":"run.perks","seq":9,"ts":1,"payload":{"explorer_glow":2.5,"hunter_intel":3,"explorer_map":2,"explorer_map_radius":40.0,"shifter_dungeon_radius":55.0,"shifter_item_sense":true,"shifter_trap_radius":4.5,"psyker_threat":1,"psyker_reveal_radius":30.0,"resonant_regen":1.5,"phoenix_guard_aggro_mult":0.6}}"#;
        let env: Envelope<run::Perks> = serde_json::from_str(env_json).unwrap();
        assert_eq!(env.payload.hunter_intel, 3);
        assert_eq!(env.payload.shifter_dungeon_radius, 55.0);
        assert!(env.payload.shifter_item_sense);
        assert_eq!(env.payload.shifter_trap_radius, 4.5);
        assert_eq!(env.payload.phoenix_guard_aggro_mult, 0.6);
        assert_eq!(empty.iron_hull_slow_mult, 1.0);
        // Threat sense moved to the Hunter; this payload still names it `psyker_*`, so
        // the aliases are what keep an in-flight message from an older server readable.
        assert_eq!(env.payload.hunter_threat, 1);
        assert_eq!(env.payload.hunter_reveal_radius, 30.0);
        let s = serde_json::to_string(&env.payload).unwrap();
        let back: run::Perks = serde_json::from_str(&s).unwrap();
        assert_eq!(back.explorer_map, 2);
        assert_eq!(back.hunter_reveal_radius, 30.0);
    }

    /// The ability magnitudes ride the roster because the client has no `balance.toml`
    /// to compute them from. Additive: a payload minted before the field existed must
    /// still parse, and simply carry no numbers.
    #[test]
    fn the_roster_carries_ability_magnitudes_and_tolerates_a_payload_without_them() {
        let old = r#"{"heroes":[],"synergies":[],"combos":[]}"#;
        let p: run::Party = serde_json::from_str(old).unwrap();
        assert!(p.abilities.is_empty());

        let full = run::Party {
            heroes: Vec::new(),
            synergies: Vec::new(),
            cut_off: (0.0, 0.0),
            combos: Vec::new(),
            abilities: vec![run::AbilityView {
                key: "power_strike".into(),
                effect: "1.75× damage · 40 of 100 Adrenaline (25 per Attack)".into(),
                adrenaline_cost: Some(25), knock: None,
            }],
        };
        let back: run::Party =
            serde_json::from_str(&serde_json::to_string(&full).unwrap()).unwrap();
        assert_eq!(back.abilities[0].key, "power_strike");
        assert!(back.abilities[0].effect.contains("Adrenaline"));
    }

    #[test]
    fn submit_action_round_trips_against_spec_example() {
        // battle.md example, wrapped in the envelope.
        let json = r#"{"type":"battle.submit_action","seq":310,"ts":1783728115000,"payload":{"battle_id":"b","action_id":"a","action":"attack","skill_kind":null,"item_id":null,"target_ids":["t"]}}"#;
        let env: Envelope<battle::SubmitAction> = serde_json::from_str(json).unwrap();
        assert_eq!(env.payload.action, BattleActionKind::Attack);
        assert_eq!(env.payload.target_ids.as_ref().unwrap()[0], "t");
    }
}
