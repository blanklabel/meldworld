//! HTTP request/response DTOs (docs/interfaces/http-api.md, auth-players.md).
//! Only the auth + player surface the today-slice needs is modelled.

use serde::{Deserialize, Serialize};

use crate::enums::CharacterClass;
use crate::Id;

/// Standard HTTP error envelope (CANON.md §I).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiError {
    pub error: ApiErrorBody,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiErrorBody {
    pub code: String,
    pub message: String,
    pub request_id: Id,
}

/// One meld-skill entry embedded in `Player` (crafting-meld.md shape).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeldSkillEntry {
    pub skill_kind: String,
    pub level: i32,
    pub xp: i64,
}

/// The player account representation (auth-players.md Shared object: Player).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Player {
    pub player_id: Id,
    pub username: String,
    pub created_at: String,
    pub active_title: Option<String>,
    pub class_unlocks: Vec<CharacterClass>,
    pub meld_skills: Vec<MeldSkillEntry>,
}

/// `POST /v1/auth/register` request.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegisterRequest {
    pub username: String,
    pub password: String,
}

/// `POST /v1/auth/register` response — `201 Created`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegisterResponse {
    pub player: Player,
}

/// `POST /v1/auth/login` request.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
}

/// One banked item stack in the Vault.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultItemStack {
    pub item_kind: String,
    pub quantity: i32,
}

/// `GET /v1/vault` response — chits balance + banked item stacks (slice subset
/// of the full vault-gear surface).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultSummary {
    pub chits: i64,
    pub materials: Vec<VaultItemStack>,
    /// Materials withdrawn from the Vault (storage chest), staged to seed the
    /// player's next run's Backpack.
    #[serde(default)]
    pub pending: Vec<VaultItemStack>,
}

/// A gear item (vault-gear.md subset — blue-chest, durability, per-slot stat).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GearView {
    pub gear_id: Id,
    pub name: String,
    pub slot: String,
    /// Which class this item is for (`meld_world::CLASS_KEYS`); empty means
    /// unrestricted (e.g. the starter weapon).
    #[serde(default)]
    pub class_key: String,
    pub insurance: String,
    /// Loot tier band at generation (`floor(d/100)`); 0 for the starter weapon.
    #[serde(default)]
    pub tier: i32,
    pub atk_bonus: i32,
    #[serde(default)]
    pub def_bonus: i32,
    #[serde(default)]
    pub spd_bonus: i32,
    pub base_max_durability: i32,
    pub max_durability: i32,
    /// Which of the owner's heroes has this equipped, if any.
    pub equipped_hero_slot: Option<i32>,
    /// The owner is down in a delve and this stayed in the Vault, so nobody can put it on
    /// until a Vault clerk brings it down (DG-152).
    #[serde(default)]
    pub away: bool,
    /// GR-5 weapon family wire word (`sword`, `staff`, …); empty = unrestricted.
    #[serde(default)]
    pub family: String,
    /// GR-5 armor weight wire word (`heavy`, `robe`, …); empty = unrestricted.
    #[serde(default)]
    pub armor_weight: String,
    /// AD-1 rolled affixes — what makes this piece worth chasing.
    #[serde(default)]
    pub affixes: Vec<crate::affixes::Affix>,
    #[serde(default)]
    pub unique_key: String,
    #[serde(default)]
    pub set_key: String,
    /// Materials one affix reroll on this piece would eat. The cost climbs with the
    /// piece's tier, and the formula is the server's ([`meld_balance`] `[forge]`), so
    /// it rides the row rather than being re-derived by every client.
    #[serde(default)]
    pub reroll_cost: i32,
    /// `DG-139`: what the Broker pays for it today. `0` for the starting kit.
    #[serde(default)]
    pub sale_chits: i64,
    /// What breaking it down leaves, if anything.
    #[serde(default)]
    pub parts: Option<GearParts>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GearParts {
    pub item_kind: String,
    pub quantity: i32,
}

/// `GET /v1/vault/gear` response.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GearListResponse {
    pub data: Vec<GearView>,
}

/// `POST /v1/auth/login` response — `200 OK`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoginResponse {
    pub session_token: String,
    pub token_type: String,
    pub expires_in: i32,
    pub realtime_ticket: String,
    pub player: Player,
}

/// One world on the browser (`GET /v1/worlds`) — `SC-9`.
///
/// A world's identity is its SEED (CANON §W1), so this is what you need to decide which
/// one to dive into and what to type into the lobby's World field to get there.
///
/// ⚠️ **Occupancy is the whole reason this endpoint is worth opening.** A list of numbers
/// is not a browser; "3 divers on this seed" is what makes one world a different
/// proposition from another, and it is the one fact nothing before this could answer.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorldRow {
    /// The world's name. Type it into the lobby's World field to go there.
    pub seed: u64,
    /// Divers in it right now. `0` for a hibernated world — one that outlived its divers
    /// and is asleep in Postgres, which is a real world you can wake by diving into it.
    pub players: i64,
    /// Groups waiting for a seat. Non-zero means the world is at cap and you will queue.
    pub queued: i64,
    /// Whether the world is standing up in memory right now. A dormant world is not a
    /// worse world — it wakes at *now* when somebody dives in — but it is the difference
    /// between joining people and starting alone, so the browser has to say which.
    pub live: bool,
    /// How far the world has been streamed, as a distance. The closest thing to "how
    /// explored is this place" that does not require reading anyone's run.
    pub reach: i64,
    /// Server time (unix millis) the world was last saved. For a dormant world this is
    /// how long ago anybody was in it.
    pub updated_at: i64,
}

/// One ranked row on the Vanguard Board (`GET /v1/vanguard[/:season]`) —
/// the seasonal deepest-distance leaderboard (behaviors/endgame-seasons.md,
/// roadmap P1-1). Rank is 1-based and assigned by the server.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VanguardEntry {
    pub rank: i32,
    pub player_id: String,
    pub username: String,
    /// Deepest integer distance reached in a single run this season.
    pub max_distance: i32,
    /// Server time (unix millis) the record was first reached — the tie-break.
    pub achieved_at: i64,
    /// HOW the run got there. The board ranks on distance, but a posting reached at level
    /// 255 after 500 fights and one reached at level 1 after none are the same tile by
    /// completely different means — and walking past everything is a real way to travel,
    /// not an exploit. Defaults to 0 on postings made before the board recorded a route.
    #[serde(default)]
    pub at_level: i32,
    #[serde(default)]
    pub fights: i32,
    #[serde(default)]
    pub flees: i32,
    /// The END FIGHT's mark — `"wood"` for felling three of the world's bosses together,
    /// and room above it for whatever the real end is worth. Absent on a posting that has
    /// not felled it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub star: Option<String>,
    /// Milliseconds the cleared run took. Absent unless starred.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clear_ms: Option<i64>,
}

/// `GET /v1/vanguard` / `GET /v1/vanguard/:season` response.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VanguardBoardResponse {
    /// Which season this board covers (0-based, 13-week windows).
    pub season: i32,
    /// True once the season has closed — archived boards never change again.
    pub archived: bool,
    pub data: Vec<VanguardEntry>,
}

/// One row of a delve board (`GET /v1/leaderboards/delves`) — AD-6.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DelveEntry {
    pub rank: i32,
    pub player_id: String,
    pub username: String,
    /// Floors finished, from 1.
    pub depth: i32,
    /// World ticks from the start of the run to that floor being finished.
    pub ticks: i64,
    /// `ticks` at the server's tick length, for showing.
    pub time_ms: i64,
    /// How many players went down together.
    pub group_size: i32,
    /// The class keys of this player's own party.
    pub classes: Vec<String>,
    /// Server time (unix millis) the record was set — the last tie-break.
    pub achieved_at: i64,
}

/// One board: its top rows, and the caller's own standing when they have one.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DelveStandings {
    pub entries: Vec<DelveEntry>,
    pub you: Option<DelveEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DelveBoards {
    pub delve: String,
    pub name: String,
    pub deepest: DelveStandings,
    pub fastest: DelveStandings,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DelveBoardsResponse {
    pub season: i32,
    /// Whether the overworld's Vanguard Board is the one the town should show.
    pub world_mode_open: bool,
    pub delves: Vec<DelveBoards>,
    #[serde(default)]
    pub guilds: crate::guilds::Standings,
}

/// One creature or boss the player has killed (DG-106). One they have not is never sent.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BeastView {
    pub creature: String,
    pub killed: i32,
    pub boss: bool,
    /// The biomes it lives in. Empty for one that belongs to a place of its own.
    pub lives_in: Vec<String>,
    pub hurt_by: Vec<crate::enums::DamageType>,
    pub shrugs_off: Vec<crate::enums::DamageType>,
    /// What does nothing to it at all.
    pub immune_to: Vec<crate::enums::DamageType>,
    /// What mends it.
    pub healed_by: Vec<crate::enums::DamageType>,
    /// What it shouts as it winds up its heavy blow. Empty for one that has none.
    pub winds_up: String,
}

/// `GET /v1/bestiary`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BestiaryResponse {
    pub data: Vec<BeastView>,
}

/// One row on the Hunt Board (`GET /v1/hunts`) — roadmap AD-4.
///
/// Progress and the reward are both the server's answer: the client draws the row it
/// is handed rather than re-deriving either, so a retuned `[hunt]` retunes the board.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HuntView {
    pub key: String,
    pub name: String,
    /// What the hunt wants, with its number in it ("Fell 8 Bloom Stalkers").
    pub objective: String,
    pub blurb: String,
    /// Biome band, shallow 0 … deep 4.
    pub tier: i32,
    pub progress: i32,
    pub target: i32,
    /// Earned, and the reward is still on the board.
    pub claimable: bool,
    pub claimed: bool,
    pub reward_chits: i64,
    /// Item kind of the stack paid alongside the chits; empty for chits alone.
    #[serde(default)]
    pub reward_material: String,
    #[serde(default)]
    pub reward_material_qty: i32,
    /// Whether finishing this one also hands over a rolled piece of gear.
    #[serde(default)]
    pub reward_gear: bool,
    /// Where to go to work it, derived server-side from the world's own placement
    /// tables. Empty when the objective already says it (a depth).
    #[serde(default)]
    pub where_to_look: String,
    /// Whether the player has TAKEN this hunt. Only an accepted hunt is credited, so an
    /// unaccepted one sits on the board at 0 however many of its quarry you fell — the board
    /// used to sign you up for all eight the moment you had an account.
    #[serde(default)]
    pub accepted: bool,
}

/// `GET /v1/hunts` response.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HuntBoardResponse {
    pub data: Vec<HuntView>,
}

/// One bounty contract on the Quests panel (`GET /v1/bounties`) — roadmap AD-4.
///
/// Everything a player reads about a mark, resolved server-side: what it is called, where
/// it was sighted, how hard it is and what it pays. The client renders the row it is
/// handed and never re-derives a number.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BountyView {
    pub bounty_id: String,
    /// `active` · `completed` · `claimed` · `expired`.
    pub state: String,
    /// The mark's full name — "Ironmaw the Unburied".
    pub mark_name: String,
    /// FS-4 boss key, for the client's boss portrait.
    pub boss_kind: String,
    pub creature: String,
    pub biome: String,
    pub distance: i32,
    /// `overworld` or `dungeon`.
    pub venue: String,
    /// Where to go, in a sentence.
    pub where_to_look: String,
    /// How much harder than a standard creature at that depth the mark is.
    pub power: f64,
    /// Seconds until the contract is withdrawn; `0` once it is no longer standing.
    pub expires_in_secs: i64,
    pub reward_chits: i64,
    #[serde(default)]
    pub reward_material: String,
    #[serde(default)]
    pub reward_material_qty: i32,
    #[serde(default)]
    pub reward_gear: bool,
    pub reward_rank_xp: i64,
}

/// `GET /v1/bounties` response: the Den's standing offers, your history, and your rank.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BountyBoardResponse {
    /// Hunter rank — raised only by finished board work, never by levelling a party.
    pub rank: i32,
    pub rank_title: String,
    pub rank_xp: i64,
    /// XP still owed for the next rank.
    pub rank_xp_to_next: i64,
    /// Why the Den is offering nothing, when it is not; empty otherwise.
    #[serde(default)]
    pub notice: String,
    /// Standing and finished-but-unpaid contracts, newest first.
    pub active: Vec<BountyView>,
    /// Everything that is over: paid, or withdrawn unfought.
    pub history: Vec<BountyView>,
}

/// `POST /v1/bounties/:id/claim` response — `200 OK`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BountyClaimResponse {
    pub bounty_id: String,
    pub mark_name: String,
    pub reward_chits: i64,
    #[serde(default)]
    pub reward_material: String,
    #[serde(default)]
    pub reward_material_qty: i32,
    #[serde(default)]
    pub reward_gear: String,
    /// The Vault's chit balance after the Den paid.
    pub chits: i64,
    /// Hunter rank after banking this contract's XP, and whether it just went up.
    pub rank: i32,
    pub rank_title: String,
    pub ranked_up: bool,
}

/// `POST /v1/hunts/:key/claim` response — `200 OK`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HuntClaimResponse {
    pub key: String,
    pub reward_chits: i64,
    #[serde(default)]
    pub reward_material: String,
    #[serde(default)]
    pub reward_material_qty: i32,
    /// Name of the piece the board handed over; empty when the hunt pays no gear.
    #[serde(default)]
    pub reward_gear: String,
    /// The Vault's chit balance after the board paid out.
    pub chits: i64,
}
