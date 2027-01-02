//! HTTP API (axum) — auth + player surface for the today-slice
//! (docs/interfaces/http-api.md, auth-players.md; CANON.md D17).
//!
//! Also owns the two short-lived credential stores the realtime gateway needs:
//! opaque Bearer **session tokens** (24 h) and single-use **realtime tickets**
//! (60 s). Both live here so the gateway (which depends on this crate) validates
//! against the same state.

mod door;
mod guilds;
mod selling;
pub mod tokens;

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use door::Count;
use meld_db::{Db, DbError, EquipResult, PlayerRow};
use meld_proto::enums::CharacterClass;
use meld_proto::http::*;
use meld_proto::limits;
use meld_proto::materials as mat;
use uuid::Uuid;

pub use door::Door;
pub use guilds::ladder as guild_ladder;
pub use tokens::{Carried, Dirty, Sessions, Tickets, WorldBoard};

/// Shared HTTP state. Cheap to clone (pool handle + Arc stores).
#[derive(Clone)]
pub struct ApiState {
    pub db: Db,
    pub tickets: Tickets,
    pub sessions: Sessions,
    pub session_ttl_secs: i32,
    pub meld_xp_per_level: i64,
    pub meld_forging_xp: i64,
    /// Bounds-checks the `hero_slot` an equip request targets.
    pub party_size_per_player: i32,
    /// The tuned balance table, for the Forge's own maths (MS-1).
    pub balance: std::sync::Arc<meld_balance::Balance>,
    /// The Apothecary's shelf: item kind -> chit price. The map IS the stock list,
    /// so a client cannot buy something the vendor does not sell by naming it.
    /// Injected by the server from `[consumable]` balance.
    pub shop_prices: Vec<(String, i64)>,
    /// SC-9 — the game loop's published occupancy snapshot, for `GET /v1/worlds`.
    pub worlds: WorldBoard,
    /// Where a Vault equip leaves word that a player's gear moved, so a dive already in
    /// progress picks it up on the next tick instead of on the next dive.
    pub gear_dirty: Dirty,
    pub carried: Carried,
    /// The same, for everybody a change to a guild touched (SOC-2).
    pub guild_dirty: Dirty,
    pub door: Door,
}

pub fn router(state: ApiState) -> Router {
    Router::new()
        .route("/v1/healthz", get(healthz))
        .route("/v1/auth/register", post(register))
        .route("/v1/auth/login", post(login))
        .route("/v1/players/me", get(players_me))
        .route("/v1/vault", get(vault))
        .route("/v1/vault/materials/:item_kind/withdraw", post(withdraw_material))
        .route("/v1/vault/gear", get(vault_gear))
        .route("/v1/vault/gear/:gear_id/equip", post(equip))
        .route("/v1/vault/gear/:gear_id/unequip", post(unequip))
        .route("/v1/party/heroes/:slot/equip-best", post(equip_best))
        .route("/v1/party/heroes/:slot/class", axum::routing::put(choose_class))
        .route("/v1/meld-skills", get(meld_skills))
        .route("/v1/heroes", get(heroes))
        .route("/v1/heroes/:slot", axum::routing::put(rename_hero))
        .route("/v1/party/loadouts", get(list_loadouts).post(save_loadout))
        .route("/v1/party/loadouts/:name", axum::routing::delete(delete_loadout))
        .route("/v1/party/loadouts/:name/apply", post(apply_loadout))
        // axum 0.7: `:name`, not `{name}` — a braced param silently 404s with an empty body.
        .route("/v1/party/loadouts/:name/rename", post(rename_loadout))
        .route("/v1/crafting/craft", post(craft))
        .route("/v1/crafting/recipes", get(recipes))
        .route("/v1/crafting/forge", post(forge))
        .route("/v1/vault/gear/:gear_id/reroll", post(reroll))
        .route("/v1/vault/gear/:gear_id/repair", post(repair))
        .route("/v1/vault/gear/:gear_id/sell", post(selling::sell))
        .route("/v1/vault/gear/:gear_id/break-down", post(selling::break_down))
        .route("/v1/vendors/apothecary", get(vendor_stock))
        .route("/v1/vendors/apothecary/buy", post(vendor_buy))
        .route("/v1/vendors/requisition", get(requisition_stock))
        .route("/v1/vendors/requisition/buy", post(requisition_buy))
        .route("/v1/vendors/broker", get(broker_prices))
        .route("/v1/vendors/broker/sell", post(broker_sell))
        .route("/v1/hunts", get(hunt_board))
        .route("/v1/bestiary", get(bestiary))
        .route("/v1/hunts/:key/accept", post(accept_hunt))
        .route("/v1/hunts/:key/claim", post(claim_hunt))
        .route("/v1/bounties", get(bounty_board))
        .route("/v1/bounties/:bounty_id/claim", post(claim_bounty))
        .route("/v1/worlds", get(world_list))
        .route("/v1/guilds", get(guilds::registry).post(guilds::found))
        .route("/v1/guilds/:guild/act", post(guilds::act))
        .route("/v1/guilds/:guild/vault", get(guilds::stores).post(guilds::move_goods))
        .route("/v1/guilds/:guild/vault/ledger", get(guilds::ledger))
        .route("/v1/guilds/:guild/bounties", post(guilds::deal))
        // ⚠️ `:seed`, not `{seed}` — this is axum 0.7, where the braces form is not a
        // path parameter at all and the route silently 404s with an empty body.
        .route("/v1/leaderboards/world/:seed", get(world_board))
        .route("/v1/leaderboards/vanguard", get(vanguard_board))
        .route("/v1/leaderboards/vanguard/me", get(vanguard_me))
        .route("/v1/leaderboards/vanguard/:season", get(vanguard_season))
        .route("/v1/leaderboards/delves", get(delve_boards))
        .with_state(state)
}

async fn healthz() -> impl IntoResponse {
    (StatusCode::OK, "ok")
}

async fn register(
    State(st): State<ApiState>,
    headers: HeaderMap,
    Json(req): Json<RegisterRequest>,
) -> Result<Response, ApiReject> {
    door::same_protocol(&headers)?;
    if !limits::is_valid_username(&req.username) {
        return Err(ApiReject::validation(
            "Username must be 3–20 chars of [a-zA-Z0-9_].",
        ));
    }
    if !limits::is_valid_password(&req.password) {
        return Err(ApiReject::validation("Password must be 8–128 chars."));
    }
    // The game asks for an account every time it signs in, so a name that is taken comes first
    // and costs nothing.
    if st.db.is_name_taken(&req.username).await.map_err(ApiReject::internal)? {
        return Err(ApiReject::name_taken(&req.username));
    }
    st.door.takes_new_accounts()?;
    st.door.count(Count::NewAccount, &headers)?;
    let made = {
        let _turn = st.door.turn().await.inspect_err(|_| st.door.forgive(Count::NewAccount, &headers))?;
        st.db.register(&req.username, &req.password).await
    };
    if made.is_err() {
        st.door.forgive(Count::NewAccount, &headers);
    }
    match made {
        Ok(row) => {
            fill_the_purse(&st.db, &st.balance, row.player_id).await.map_err(ApiReject::internal)?;
            Ok((
                StatusCode::CREATED,
                Json(RegisterResponse {
                    player: to_player(row, default_skills()),
                }),
            )
                .into_response())
        }
        Err(DbError::Conflict) => Err(ApiReject::name_taken(&req.username)),
        Err(e) => Err(ApiReject::internal(e)),
    }
}

/// `MELD_PURSE=<chits>`: a new account starts with that much, some of every material, both
/// trades learned, every unlock, and an Explorer's worn-down insured armor, so the counters can be tested. Only where accounts live in memory.
async fn fill_the_purse(db: &Db, balance: &meld_balance::Balance, player: Uuid) -> Result<(), DbError> {
    let Some(chits) = std::env::var("MELD_PURSE").ok().and_then(|n| n.parse().ok()) else { return Ok(()) };
    if !db.in_memory() {
        return Ok(());
    }
    let stock: Vec<(String, i32)> =
        meld_proto::materials::MATERIALS.iter().map(|m| (m.key.to_string(), 20)).collect();
    db.bank_extraction(player, &stock, chits).await?;
    for trade in ["forging", "alchemy"] {
        db.add_skill_xp(player, trade, 1_000_000).await?;
    }
    for slot in ["chest", "head"] {
        let mut worn = crafted_row(&meld_world::rolled_gear(balance, 1, "rare", 0.0, slot, "explorer", "forest", 7));
        worn.insurance = meld_proto::Insurance::Insured;
        worn.max_durability /= 2;
        db.insert_looted_gear(player, std::slice::from_ref(&worn)).await?;
        db.set_equipped(player, worn.gear_id, Some(0)).await?;
    }
    // `MELD_CONDITIONS_OPEN=<n>` leaves the delve conditions past the `n`th shut.
    let open = std::env::var("MELD_CONDITIONS_OPEN").ok().and_then(|n| n.parse::<usize>().ok()).unwrap_or(usize::MAX);
    let open = if balance.worldgen.delve_conditions_on { open } else { 0 };
    let given = |u: &&meld_proto::unlocks::UnlockDef| meld_proto::delve_conditions::opened_by(u.kind).is_none_or(|i| i < open);
    let all: Vec<String> = meld_proto::unlocks::UNLOCKS.iter().filter(given).map(|u| u.key.to_string()).collect();
    db.grant_unlocks(player, &all).await.map(drop)
}

async fn login(
    State(st): State<ApiState>,
    headers: HeaderMap,
    Json(req): Json<LoginRequest>,
) -> Result<Response, ApiReject> {
    door::same_protocol(&headers)?;
    if req.username.is_empty() || req.password.is_empty() {
        return Err(ApiReject::validation("Username and password are required."));
    }
    st.door.count(Count::SignIn, &headers)?;
    st.door.count(Count::WrongPassword, &headers)?;
    let found = {
        let _turn = st.door.turn().await.inspect_err(|_| st.door.forgive(Count::WrongPassword, &headers))?;
        st.db.verify_login(&req.username, &req.password).await
    };
    if !matches!(found, Ok(None)) {
        st.door.forgive(Count::WrongPassword, &headers);
    }
    // Identical response for unknown-username and wrong-password (D17, M1.9).
    let row = match found {
        Ok(Some(row)) => row,
        Ok(None) => return Err(ApiReject::unauthorized_login()),
        Err(e) => return Err(ApiReject::internal(e)),
    };
    let session_token = st.sessions.mint(row.player_id, st.session_ttl_secs as i64);
    let realtime_ticket = st.tickets.mint(row.player_id);
    Ok((
        StatusCode::OK,
        Json(LoginResponse {
            session_token,
            token_type: "Bearer".to_string(),
            expires_in: st.session_ttl_secs,
            realtime_ticket,
            player: to_player(row, default_skills()),
        }),
    )
        .into_response())
}

async fn players_me(State(st): State<ApiState>, headers: HeaderMap) -> Result<Response, ApiReject> {
    let player_id = authenticate(&st, &headers)?;
    // The two lookups are independent — run them concurrently (one RTT, not two).
    let (row_opt, skills) = tokio::try_join!(
        st.db.get_player(player_id),
        st.db.get_skills(player_id),
    )
    .map_err(ApiReject::internal)?;
    let row = match row_opt {
        Some(row) => row,
        None => return Err(ApiReject::unauthorized()),
    };
    let entries = skill_entries(skills, st.meld_xp_per_level);
    Ok((StatusCode::OK, Json(to_player(row, entries))).into_response())
}

async fn meld_skills(State(st): State<ApiState>, headers: HeaderMap) -> Result<Response, ApiReject> {
    let player_id = authenticate(&st, &headers)?;
    match st.db.get_skills(player_id).await {
        Ok(skills) => {
            let data = skill_entries(skills, st.meld_xp_per_level);
            Ok((StatusCode::OK, Json(serde_json::json!({ "data": data }))).into_response())
        }
        Err(e) => Err(ApiReject::internal(e)),
    }
}

/// How many rows one Vanguard Board read returns. The spec's title grant covers
/// the top 100 instances, so 100 is the meaningful board depth; the paginated
/// envelope lands with AD-6's full board suite.
const VANGUARD_BOARD_LIMIT: i64 = 100;

/// `GET /v1/worlds` — **the worlds you can see, rather than the codes you have to be
/// told** (`SC-9`).
///
/// A world's identity is its seed (CANON §W1), and until this there was no way to
/// enumerate them: you could only reach a world somebody read a number out to you for.
///
/// Two sources, one list, and the merge is the point:
///
/// - **LIVE** worlds come from the game loop's published snapshot, because occupancy is
///   the only thing that makes this worth opening — "3 divers on this seed" is what makes
///   one world a different proposition from another.
/// - **HIBERNATED** worlds come from Postgres. A world outlives its divers (§W1) and
///   sleeps when empty; it is a real place with real player-built structures in it, and
///   omitting it would hide most of the game's worlds from the only screen that lists
///   them. It wakes at *now* when somebody dives in, so it is a smaller decision than it
///   looks — but the browser still says which, because joining people and starting alone
///   are different things to choose.
///
/// A world that is live is listed from the LIVE row: the loop's occupancy is current
/// while the saved row's is a snapshot of whenever it was last flushed. Ordered live
/// first, busiest first — a browser sorted by seed is a list of numbers again.
///
/// Open to anyone: which worlds exist is not private, and requiring a session to read it
/// would mean a player cannot see where their friends are before logging in.
async fn world_list(State(st): State<ApiState>) -> Result<Response, ApiReject> {
    let mut rows = st.worlds.live();
    let live: std::collections::HashSet<u64> = rows.iter().map(|r| r.seed).collect();
    match st.db.list_worlds().await {
        Ok(saved) => {
            for w in saved {
                // A tutorial corridor is onboarding rather than a place, and is never
                // persisted — but the key namespace is the thing that says so, so filter
                // on it rather than trusting that no such row can exist.
                if w.world_key.starts_with("tutorial:") {
                    continue;
                }
                let seed = w.seed as u64;
                if live.contains(&seed) {
                    continue;
                }
                rows.push(meld_proto::http::WorldRow {
                    seed,
                    players: 0,
                    queued: 0,
                    live: false,
                    reach: 0,
                    updated_at: w.updated_at_ms,
                });
            }
        }
        // A browser that shows the live worlds is far better than one that 500s because
        // the archive was unreadable — and the live half is the half people act on.
        Err(e) => tracing::error!("world list: reading hibernated worlds failed: {e}"),
    }
    rows.sort_by(|a, b| {
        b.live
            .cmp(&a.live)
            .then(b.players.cmp(&a.players))
            .then(b.updated_at.cmp(&a.updated_at))
            .then(a.seed.cmp(&b.seed))
    });
    Ok(Json(rows).into_response())
}

/// `GET /v1/leaderboards/world/:seed` — **the board for ONE world** (`SC-9`).
///
/// The Vanguard Wall ranks a season across the whole game; this ranks the place you are
/// standing in. That is the half worth having for a browsable world list: "deepest anyone
/// has got here" is a reason to keep diving THIS seed rather than a number about the game.
///
/// Public for the same reason the seasonal board is: it is a leaderboard, and the world
/// browser that links to it is reachable before anybody logs in.
///
/// A world nobody has posted in returns an empty board rather than a 404 — the world
/// exists (you can dive into it), it simply has no history yet, and 404 would read as
/// "no such world".
async fn world_board(
    State(st): State<ApiState>,
    Path(seed): Path<String>,
) -> Result<Response, ApiReject> {
    let season = meld_db::current_season();
    let rows = st
        .db
        .world_vanguard_board(season, &seed, VANGUARD_BOARD_LIMIT)
        .await
        .map_err(ApiReject::internal)?;
    let data: Vec<VanguardEntry> = rows
        .into_iter()
        .enumerate()
        .map(|(i, r)| VanguardEntry {
            rank: i as i32 + 1,
            player_id: r.player_id.to_string(),
            username: r.username,
            max_distance: r.max_distance,
            achieved_at: r.achieved_at.timestamp_millis(),
            at_level: r.at_level,
            fights: r.fights,
            flees: r.flees,
            star: r.star.clone(),
            clear_ms: r.clear_ms,
        })
        .collect();
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({ "seed": seed, "season": season, "data": data })),
    )
        .into_response())
}

/// `GET /v1/leaderboards/vanguard` — the live board for the open season
/// (http-api/leaderboards.md; roadmap P1-1's basic cut).
async fn vanguard_board(State(st): State<ApiState>) -> Result<Response, ApiReject> {
    // PUBLIC, unlike every other route here. The login screen shows the season's
    // board — that is the reason to log in — and a login screen is by definition
    // unauthenticated. It exposes exactly what a leaderboard is for: usernames and
    // how deep they got. `/vanguard/me` and the archived seasons stay authenticated.
    vanguard_body(&st, meld_db::current_season()).await
}

/// `GET /v1/leaderboards/vanguard/:season` — an earlier season's archived standings.
async fn vanguard_season(
    State(st): State<ApiState>,
    headers: HeaderMap,
    Path(season): Path<i32>,
) -> Result<Response, ApiReject> {
    authenticate(&st, &headers)?;
    if season < 0 || season > meld_db::current_season() {
        return Err(ApiReject::new(
            StatusCode::NOT_FOUND,
            "not_found",
            "No such season.",
        ));
    }
    vanguard_body(&st, season).await
}

/// `GET /v1/leaderboards/vanguard/me` — the caller's own placement this season.
/// A caller with no ranked run is a `200` with `entry: null` (the season exists;
/// the placement doesn't) — spec http-api/leaderboards.md.
async fn vanguard_me(State(st): State<ApiState>, headers: HeaderMap) -> Result<Response, ApiReject> {
    let player_id = authenticate(&st, &headers)?;
    let season = meld_db::current_season();
    // Ranked against the whole season, NOT by scanning the board's first page: a player
    // outside the top `VANGUARD_BOARD_LIMIT` is exactly who needs to be told where they
    // stand, and searching a limited page reports them as unranked.
    let entry = st
        .db
        .vanguard_placement(season, player_id)
        .await
        .map_err(ApiReject::internal)?
        .map(|(r, rank)| VanguardEntry {
            rank: rank as i32,
            player_id: r.player_id.to_string(),
            username: r.username,
            max_distance: r.max_distance,
            achieved_at: r.achieved_at.timestamp_millis(),
            at_level: r.at_level,
            fights: r.fights,
            flees: r.flees,
            star: r.star.clone(),
            clear_ms: r.clear_ms,
        });
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({ "season": season, "entry": entry })),
    )
        .into_response())
}

fn delve_entry(r: meld_db::DelveRow, rank: i64, tick_ms: u64) -> DelveEntry {
    DelveEntry {
        rank: rank as i32,
        player_id: r.player_id.to_string(),
        username: r.username,
        depth: r.posting.depth,
        ticks: r.posting.ticks,
        time_ms: r.posting.ticks.saturating_mul(tick_ms as i64),
        group_size: r.posting.group_size,
        classes: r.posting.classes,
        achieved_at: r.achieved_at.timestamp_millis(),
    }
}

/// `GET /v1/leaderboards/delves` — this season's two boards for every delve (AD-6), and its
/// guilds by renown (SOC-7). Public like the Vanguard Board; a caller with a session also gets
/// their own standing and their guild's.
async fn delve_boards(State(st): State<ApiState>, headers: HeaderMap) -> Result<Response, ApiReject> {
    let me = authenticate(&st, &headers).ok();
    let season = meld_db::current_season();
    let tick_ms = st.balance.battle.tick_ms;
    let mut delves = Vec::new();
    for delve in meld_proto::delves::DELVES.iter().chain([&meld_proto::delves::BELOW]) {
        let mut boards = Vec::new();
        for kind in [meld_db::DelveBoard::Deepest, meld_db::DelveBoard::Fastest] {
            let entries = st
                .db
                .delve_board(season, delve.key, kind, VANGUARD_BOARD_LIMIT)
                .await
                .map_err(ApiReject::internal)?
                .into_iter()
                .zip(1i64..)
                .map(|(r, rank)| delve_entry(r, rank, tick_ms))
                .collect();
            let you = match me {
                Some(pid) => st
                    .db
                    .delve_placement(season, delve.key, kind, pid)
                    .await
                    .map_err(ApiReject::internal)?
                    .map(|(r, rank)| delve_entry(r, rank, tick_ms)),
                None => None,
            };
            boards.push(DelveStandings { entries, you });
        }
        let (Some(fastest), Some(deepest)) = (boards.pop(), boards.pop()) else { continue };
        delves.push(DelveBoards {
            delve: delve.key.to_string(),
            name: delve.name.to_string(),
            deepest,
            fastest,
        });
    }
    let guilds = st
        .db
        .guild_board(season, VANGUARD_BOARD_LIMIT, me, &guild_ladder(&st.balance.guild))
        .await
        .map_err(ApiReject::internal)?;
    let body = DelveBoardsResponse {
        season,
        guilds,
        world_mode_open: st.balance.release.world_mode_open,
        delves,
    };
    Ok((StatusCode::OK, Json(body)).into_response())
}

async fn vanguard_entries(st: &ApiState, season: i32) -> Result<Vec<VanguardEntry>, ApiReject> {
    let rows = st
        .db
        .vanguard_board(season, VANGUARD_BOARD_LIMIT)
        .await
        .map_err(ApiReject::internal)?;
    Ok(rows
        .into_iter()
        .enumerate()
        .map(|(i, r)| VanguardEntry {
            rank: i as i32 + 1,
            player_id: r.player_id.to_string(),
            username: r.username,
            max_distance: r.max_distance,
            achieved_at: r.achieved_at.timestamp_millis(),
            at_level: r.at_level,
            fights: r.fights,
            flees: r.flees,
            star: r.star.clone(),
            clear_ms: r.clear_ms,
        })
        .collect())
}

/// `GET /v1/hunts` — the Hunt Board: every posted hunt with the caller's progress
/// against it (roadmap AD-4).
///
/// The registry supplies the rows and the DB only supplies progress, so a hunt nobody
/// has touched is still on the board — a board that only listed what you had started
/// would have nothing on it for a new account.
async fn hunt_board(State(st): State<ApiState>, headers: HeaderMap) -> Result<Response, ApiReject> {
    let player_id = authenticate(&st, &headers)?;
    let rows = st.db.get_hunts(player_id).await.map_err(ApiReject::internal)?;
    let open = st.balance.release.world_mode_open;
    let data = meld_proto::hunts::HUNTS
        .iter()
        // A hunt that is not posted stays for whoever holds it and has not been paid.
        .filter(|def| {
            def.posted(open)
                || rows.iter().any(|r| {
                    r.hunt_key == def.key && !r.claimed && (r.accepted || r.progress > 0)
                })
        })
        .map(|def| {
            let row = rows.iter().find(|r| r.hunt_key == def.key);
            let progress = row.map_or(0, |r| r.progress);
            let claimed = row.is_some_and(|r| r.claimed);
            let accepted = row.is_some_and(|r| r.accepted);
            let target = def.goal.target();
            HuntView {
                key: def.key.to_string(),
                name: def.name.to_string(),
                objective: meld_proto::hunts::objective(def),
                blurb: def.blurb.to_string(),
                tier: def.tier,
                progress,
                target,
                claimable: progress >= target && !claimed,
                claimed,
                reward_chits: st.balance.hunt.reward_chits(def.tier),
                reward_material: def.reward_material.unwrap_or_default().to_string(),
                reward_material_qty: def
                    .reward_material
                    .map_or(0, |_| st.balance.hunt.reward_qty(def.tier)),
                reward_gear: def.reward_gear,
                where_to_look: where_to_look(&st.balance, def),
                accepted,
            }
        })
        .collect();
    Ok((StatusCode::OK, Json(HuntBoardResponse { data })).into_response())
}

/// `GET /v1/bestiary`: what the caller has killed, and what killing it taught them (DG-106).
async fn bestiary(State(st): State<ApiState>, headers: HeaderMap) -> Result<Response, ApiReject> {
    let player_id = authenticate(&st, &headers)?;
    let kills = st.db.get_bestiary(player_id).await.map_err(ApiReject::internal)?;
    let data = kills.into_iter().map(|(creature, killed)| beast(creature, killed)).collect();
    Ok((StatusCode::OK, Json(BestiaryResponse { data })).into_response())
}

fn beast(creature: String, killed: i32) -> BeastView {
    use meld_world::abilities;
    let answers = abilities::creature_damage_modifiers(&creature);
    let those = |is: fn(f64) -> bool| answers.iter().filter(|(_, m)| is(*m)).map(|(ty, _)| *ty).collect();
    BeastView {
        killed,
        boss: meld_proto::bosses::sprite_is_loadable(&creature),
        lives_in: meld_world::biomes_of_creature(&creature).into_iter().map(str::to_string).collect(),
        hurt_by: those(|m| m > 1.0),
        shrugs_off: those(|m| m > 0.0 && m < 1.0),
        immune_to: those(|m| m == 0.0),
        healed_by: those(|m| m < 0.0),
        winds_up: abilities::heavy_windup(&creature).map(|a| a.callout_text).unwrap_or_default(),
        creature,
    }
}

/// The caller's hunter rank and banked XP (AD-4). Rank 0 is an unblooded hunter, so it is
/// the `hunting` skill level minus one — a level ladder starts at 1, a rank at none.
async fn hunter_rank(st: &ApiState, player_id: Uuid) -> Result<(i32, i64), ApiReject> {
    let skills = st.db.get_skills(player_id).await.map_err(ApiReject::internal)?;
    let xp = skills.iter().find(|(k, _)| k == "hunting").map(|(_, xp)| *xp).unwrap_or(0);
    Ok(((meld_balance::meld_skill_level(xp, st.meld_xp_per_level) - 1).max(0), xp))
}

/// Whether this account has earned the Den's board at all. The bounty surface is the
/// Hunter's, so it opens with the class (CL-1) rather than being handed to everyone.
async fn owns_the_den(st: &ApiState, player_id: Uuid) -> bool {
    st.db
        .get_unlocks(player_id)
        .await
        .map(|owned| owned.iter().any(|k| k == "class_hunter"))
        .unwrap_or(false)
}

fn bounty_view(
    row: &meld_db::BountyRow,
    spec: &meld_proto::bounties::BountySpec,
    now: chrono::DateTime<chrono::Utc>,
) -> BountyView {
    let standing = spec_state(row).is_some_and(|s| s.is_standing());
    BountyView {
        bounty_id: row.bounty_id.to_string(),
        state: row.state.clone(),
        mark_name: spec.mark_name(meld_world::boss_display_name(&spec.boss_kind)),
        boss_kind: spec.boss_kind.clone(),
        creature: spec.creature.clone(),
        biome: spec.biome.clone(),
        distance: spec.distance,
        venue: spec.venue.wire().to_string(),
        // A descent contract is gated on the door being at least as deep as the sighting,
        // so it says "past" — the depth is a condition there, not just a report.
        where_to_look: match spec.venue {
            meld_proto::bounties::Venue::Dungeon => format!(
                "Waiting {} past d{}, in the {}.",
                spec.venue.phrasing(),
                spec.distance,
                spec.biome
            ),
            meld_proto::bounties::Venue::Overworld => format!(
                "Sighted at d{} in the {}, {}.",
                spec.distance,
                spec.biome,
                spec.venue.phrasing()
            ),
        },
        power: spec.power,
        expires_in_secs: if standing {
            (row.expires_at - now).num_seconds().max(0)
        } else {
            0
        },
        reward_chits: spec.reward_chits,
        reward_material: spec.reward_material.clone(),
        reward_material_qty: spec.reward_material_qty,
        reward_gear: spec.reward_gear,
        reward_rank_xp: spec.reward_rank_xp,
    }
}

fn spec_state(row: &meld_db::BountyRow) -> Option<meld_proto::bounties::BountyState> {
    meld_proto::bounties::BountyState::from_wire(&row.state)
}

const BOUNTIES_WAIT: &str = "The Den's marks are sighted in world mode, which is not open \
                            yet. No new contracts until it is.";

/// `GET /v1/bounties` — the Den's board: standing contracts, your history, your rank.
///
/// Withdraws whatever expired and tops the list back up to `[bounty] active_slots` on the
/// way through, so the offers are always live without a scheduler anywhere.
async fn bounty_board(
    State(st): State<ApiState>,
    headers: HeaderMap,
) -> Result<Response, ApiReject> {
    let player_id = authenticate(&st, &headers)?;
    if !owns_the_den(&st, player_id).await {
        return Err(ApiReject::new(
            StatusCode::FORBIDDEN,
            "forbidden",
            "The Den takes its own. Earn the Hunter first.",
        ));
    }
    let now = chrono::Utc::now();
    st.db
        .expire_bounties(player_id, now)
        .await
        .map_err(ApiReject::internal)?;
    let (rank, rank_xp) = hunter_rank(&st, player_id).await?;

    let mut rows = st.db.list_bounties(player_id).await.map_err(ApiReject::internal)?;
    let standing = |r: &meld_db::BountyRow| spec_state(r).is_some_and(|s| s.is_standing());
    // Every mark is sighted in world mode, and a descent contract waits for an ordinary
    // dungeon, which is only found there: none can be finished while it is locked.
    let open = st.balance.release.world_mode_open;
    let slots = if open { st.balance.bounty.active_slots } else { 0 };
    let missing = slots.saturating_sub(rows.iter().filter(|r| standing(r)).count());
    if missing > 0 {
        let window = chrono::Duration::hours(st.balance.bounty.window_hours.max(1));
        for i in 0..missing {
            let bounty_id = Uuid::now_v7();
            let spec = meld_world::roll_bounty(
                &st.balance,
                rank,
                seed_now() ^ ((i as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15)),
            );
            let Ok(json) = serde_json::to_string(&spec) else { continue };
            st.db
                .insert_bounty(player_id, bounty_id, &json, now + window)
                .await
                .map_err(ApiReject::internal)?;
        }
        rows = st.db.list_bounties(player_id).await.map_err(ApiReject::internal)?;
    }

    let (mut active, mut history) = (Vec::new(), Vec::new());
    for row in &rows {
        let Ok(spec) = serde_json::from_str::<meld_proto::bounties::BountySpec>(&row.spec) else {
            continue;
        };
        let view = bounty_view(row, &spec, now);
        match row.state.as_str() {
            "active" | "completed" => active.push(view),
            _ => history.push(view),
        }
    }
    let per = st.meld_xp_per_level.max(1);
    Ok((
        StatusCode::OK,
        Json(BountyBoardResponse {
            rank,
            rank_title: meld_proto::bounties::rank_title(rank).to_string(),
            rank_xp,
            rank_xp_to_next: (per - rank_xp % per).max(0),
            notice: if open { String::new() } else { BOUNTIES_WAIT.to_string() },
            active,
            history,
        }),
    )
        .into_response())
}

/// `POST /v1/bounties/:bounty_id/claim` — take the Den's payment for a felled mark.
async fn claim_bounty(
    State(st): State<ApiState>,
    headers: HeaderMap,
    Path(bounty_id): Path<String>,
) -> Result<Response, ApiReject> {
    let player_id = authenticate(&st, &headers)?;
    let Ok(id) = Uuid::parse_str(&bounty_id) else {
        return Err(ApiReject::new(StatusCode::NOT_FOUND, "not_found", "No such contract."));
    };
    let rows = st.db.list_bounties(player_id).await.map_err(ApiReject::internal)?;
    let Some(row) = rows.iter().find(|r| r.bounty_id == id) else {
        return Err(ApiReject::new(StatusCode::NOT_FOUND, "not_found", "No such contract."));
    };
    let spec: meld_proto::bounties::BountySpec = serde_json::from_str(&row.spec)
        .map_err(|e| ApiReject::internal(format!("unreadable bounty spec: {e}")))?;
    let (rank_before, _) = hunter_rank(&st, player_id).await?;

    let tier = band_of(spec.distance);
    let drop = if spec.reward_gear {
        award_gear(&st, player_id, tier).await
    } else {
        None
    };
    let piece = drop.as_ref().map(crafted_row);
    let material = (!spec.reward_material.is_empty())
        .then_some((spec.reward_material.as_str(), spec.reward_material_qty));
    match st
        .db
        .claim_bounty(
            player_id,
            id,
            spec.reward_chits,
            material,
            piece.as_ref(),
            spec.reward_rank_xp,
        )
        .await
        .map_err(ApiReject::internal)?
    {
        meld_db::BountyClaim::Paid { chits } => {
            let (rank, _) = hunter_rank(&st, player_id).await?;
            Ok((
                StatusCode::OK,
                Json(BountyClaimResponse {
                    bounty_id,
                    mark_name: spec.mark_name(meld_world::boss_display_name(&spec.boss_kind)),
                    reward_chits: spec.reward_chits,
                    reward_material: spec.reward_material.clone(),
                    reward_material_qty: spec.reward_material_qty,
                    reward_gear: drop.as_ref().map(|d| d.name.clone()).unwrap_or_default(),
                    chits,
                    rank,
                    rank_title: meld_proto::bounties::rank_title(rank).to_string(),
                    ranked_up: rank > rank_before,
                }),
            )
                .into_response())
        }
        meld_db::BountyClaim::AlreadyClaimed => Err(ApiReject::new(
            StatusCode::CONFLICT,
            "conflict",
            "The Den has already paid for that one.",
        )),
        meld_db::BountyClaim::NotCompleted => Err(ApiReject::new(
            StatusCode::CONFLICT,
            "conflict",
            format!(
                "{} is still standing.",
                spec.mark_name(meld_world::boss_display_name(&spec.boss_kind))
            ),
        )),
        meld_db::BountyClaim::Missing => {
            Err(ApiReject::new(StatusCode::NOT_FOUND, "not_found", "No such contract."))
        }
    }
}

/// `POST /v1/hunts/:key/accept` — TAKE a posted hunt, so its progress starts counting.
///
/// Idempotent: accepting one you already hold is a success and changes nothing, so a
/// double-press at the board is not an error and cannot reset your progress.
async fn accept_hunt(
    State(st): State<ApiState>,
    headers: HeaderMap,
    Path(key): Path<String>,
) -> Result<Response, ApiReject> {
    let player_id = authenticate(&st, &headers)?;
    let Some(def) = meld_proto::hunts::hunt(&key) else {
        return Err(ApiReject::new(StatusCode::NOT_FOUND, "not_found", "No such hunt."));
    };
    if !def.posted(st.balance.release.world_mode_open) {
        let rows = st.db.get_hunts(player_id).await.map_err(ApiReject::internal)?;
        if !rows.iter().any(|r| r.hunt_key == def.key) {
            return Err(ApiReject::new(
                StatusCode::CONFLICT,
                "conflict",
                format!("{} is not posted until world mode opens.", def.name),
            ));
        }
    }
    st.db.accept_hunt(player_id, def.key).await.map_err(ApiReject::internal)?;
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({ "key": def.key, "accepted": true })),
    )
        .into_response())
}

/// `POST /v1/hunts/:key/claim` — take the reward for a hunt you have finished.
async fn claim_hunt(
    State(st): State<ApiState>,
    headers: HeaderMap,
    Path(key): Path<String>,
) -> Result<Response, ApiReject> {
    let player_id = authenticate(&st, &headers)?;
    let Some(def) = meld_proto::hunts::hunt(&key) else {
        return Err(ApiReject::new(StatusCode::NOT_FOUND, "not_found", "No such hunt."));
    };
    let chits = st.balance.hunt.reward_chits(def.tier);
    let qty = st.balance.hunt.reward_qty(def.tier);
    let material = def.reward_material.map(|m| (m, qty));
    // The deep hunts pay a piece as well. Rolled for a class the caller actually fields
    // (GR-7's recorded roster), at the hunt's own band, from the ordinary pool — the
    // board is a reliable source of good gear, never a better one than a champion.
    let drop = if def.reward_gear { hunt_gear(&st, player_id, def).await } else { None };
    let piece = drop.as_ref().map(crafted_row);
    match st
        .db
        .claim_hunt(
            player_id,
            def.key,
            def.goal.target(),
            chits,
            material,
            piece.as_ref(),
        )
        .await
        .map_err(ApiReject::internal)?
    {
        meld_db::HuntClaim::Paid { chits: after } => Ok((
            StatusCode::OK,
            Json(HuntClaimResponse {
                key: def.key.to_string(),
                reward_chits: chits,
                reward_material: def.reward_material.unwrap_or_default().to_string(),
                reward_material_qty: def.reward_material.map_or(0, |_| qty),
                reward_gear: drop.as_ref().map(|d| d.name.clone()).unwrap_or_default(),
                chits: after,
            }),
        )
            .into_response()),
        meld_db::HuntClaim::AlreadyClaimed => Err(ApiReject::new(
            StatusCode::CONFLICT,
            "conflict",
            format!("{} has already been paid out.", def.name),
        )),
        meld_db::HuntClaim::NotEarned { progress } => Err(ApiReject::new(
            StatusCode::CONFLICT,
            "conflict",
            format!(
                "{} is not finished — {progress}/{}. {}.",
                def.name,
                def.goal.target(),
                meld_proto::hunts::objective(def)
            ),
        )),
    }
}

/// Where to go to work a hunt, in one line — derived from the content the world or the
/// delves are built from, never written down twice.
fn where_to_look(balance: &meld_balance::Balance, def: &meld_proto::hunts::HuntDef) -> String {
    if balance.release.world_mode_open {
        if let Some(line) = world_directions(balance, def) {
            return line;
        }
    }
    if !def.goal.delve_can_finish() {
        return "Waits for world mode, which is not open yet.".to_string();
    }
    delve_directions(def)
}

/// The overworld's answer, or `None` for a goal only a delve raises.
fn world_directions(
    balance: &meld_balance::Balance,
    def: &meld_proto::hunts::HuntDef,
) -> Option<String> {
    use meld_proto::hunts::HuntGoal;
    Some(match def.goal {
        HuntGoal::Fell { creature, .. } => {
            let biomes = meld_world::biomes_of_creature(creature);
            if biomes.is_empty() {
                return None;
            }
            // The shallowest gate among the biomes that hold it: the first depth at
            // which the world will even offer you the ground it lives on.
            let from = biomes
                .iter()
                .map(|b| balance.biome_gate.get(*b).copied().unwrap_or(0))
                .min()
                .unwrap_or(0);
            let named = biomes.join(" or ");
            if from > 0 {
                format!("Found in the {named} — which the world opens from d{from}.")
            } else {
                format!("Found in the {named}, from the first ring out.")
            }
        }
        HuntGoal::FellClass { class, .. } => match class {
            // A gatekeeper is not a lucky roll: one stands in the door at every biome
            // seam, on the clear path, and there is no way past it but through.
            "gatekeeper" => format!(
                "One stands in the pass at every biome border, on the path itself, from \
                 d{}. There is no way through but through it.",
                balance.encounters.gatekeeper_min_distance
            ),
            "elite" => format!(
                "Promoted from ordinary creatures no shallower than d{}, so they thicken \
                 the further out you work.",
                balance.encounters.elite_min_distance
            ),
            _ => return None,
        },
        HuntGoal::ClearDungeon { .. } => {
            "Take any descent you find and put down what is keeping the door.".to_string()
        }
        HuntGoal::Depth { .. } | HuntGoal::ExtractFrom { .. } => String::new(),
        HuntGoal::ClearFloor { .. }
        | HuntGoal::EscapeFloor { .. }
        | HuntGoal::ExtractCleared { .. } => return None,
    })
}

fn delve_directions(def: &meld_proto::hunts::HuntDef) -> String {
    use meld_proto::hunts::HuntGoal;
    let delves: Vec<_> = meld_dungeon_content::delves()
        .filter_map(|d| meld_proto::delves::by_key(&d.name).map(|named| (named, d)))
        .collect();
    let lines: Vec<String> = match def.goal {
        HuntGoal::Fell { creature, .. } => {
            let homes = meld_world::biomes_of_creature(creature);
            delves
                .iter()
                .filter_map(|(named, d)| {
                    let at = depths_where(d, |f| homes.contains(&d.floor_biome(f)));
                    (!at.is_empty()).then(|| format!("{}, {}", named.name, depth_words(&at)))
                })
                .collect()
        }
        HuntGoal::FellClass { class: "elite", .. } => {
            delves.iter().map(|(named, _)| format!("{} has one on every floor", named.name)).collect()
        }
        HuntGoal::ClearDungeon { .. } | HuntGoal::FellClass { .. } => delves
            .iter()
            .map(|(named, d)| {
                let at = depths_where(d, |f| d.bosses_on(f).next().is_some());
                format!("{} has a boss at {}", named.name, depth_words(&at))
            })
            .collect(),
        HuntGoal::ClearFloor { delve, depth } => delves
            .iter()
            .filter(|(named, _)| named.key == delve)
            .map(|(named, d)| {
                let boss = depths_where(d, |f| d.bosses_on(f).next().is_some());
                let held = if boss.contains(&(depth as usize)) { ", past its boss" } else { "" };
                format!("Down {}, then on from depth {depth}{held}", named.name)
            })
            .collect(),
        HuntGoal::EscapeFloor { .. } => delves
            .iter()
            .filter(|(_, d)| d.drawn || d.grids.iter().any(|g| g.goals.time_limit.is_some()))
            .map(|(named, _)| {
                format!(
                    "Some floors of {} are escapes, and which ones changes every run: reach \
                     the way down before the clock ends",
                    named.name
                )
            })
            .collect(),
        HuntGoal::ExtractCleared { delve, depth } => delves
            .iter()
            .filter(|(named, _)| named.key == delve)
            .map(|(named, d)| {
                if d.drawn && !d.door_leads_home() {
                    let last = d.depth_of(d.finishing_floor());
                    return format!(
                        "The ways home from {} are at its shops, between different floors every run and always under depth {last}",
                        named.name
                    );
                }
                if let Some(inn) = d.exits.iter().map(|e| e.floor).find(|f| d.grids[*f].shop) {
                    return format!("The way home from {} is at its inn, under depth {}", named.name, d.depth_of(inn));
                }
                let ways = depths_where(d, |f| d.exits.iter().any(|e| e.floor == f));
                let from: Vec<usize> =
                    ways.into_iter().filter(|w| *w >= depth as usize).collect();
                format!("A way home from {} stands at {}", named.name, depth_words(&from))
            })
            .collect(),
        HuntGoal::Depth { .. } | HuntGoal::ExtractFrom { .. } => Vec::new(),
    };
    let mut line = lines.join("; ");
    if line.is_empty() {
        return line;
    }
    line.push('.');
    let deep_only = matches!(
        def.goal,
        HuntGoal::ClearFloor { delve: meld_proto::delves::DEEP, .. }
            | HuntGoal::ExtractCleared { delve: meld_proto::delves::DEEP, .. }
            | HuntGoal::EscapeFloor { .. }
    );
    if deep_only {
        if let Some(first) = meld_proto::delves::by_key(meld_proto::delves::FIRST) {
            line.push_str(&format!(" It opens once you have finished {}.", first.name));
        }
    }
    line
}

/// Every depth a run may put a floor matching `holds`.
fn depths_where(
    d: &meld_dungeon_content::DungeonDef,
    holds: impl Fn(usize) -> bool,
) -> Vec<usize> {
    let set: std::collections::BTreeSet<usize> = (0..d.grids.len())
        .filter(|&f| holds(f))
        .flat_map(|f| meld_dungeon::possible_depths(d, f))
        .collect();
    set.into_iter().collect()
}

/// "depth 3", "depths 1-4", "depths 2, 4 or 6".
fn depth_words(at: &[usize]) -> String {
    match at {
        [] => "no depth".to_string(),
        [one] => format!("depth {one}"),
        [first, .., last] if last - first + 1 == at.len() => format!("depths {first}-{last}"),
        [rest @ .., last] => {
            let rest: Vec<String> = rest.iter().map(usize::to_string).collect();
            format!("depths {} or {last}", rest.join(", "))
        }
    }
}

/// Roll the piece a deep hunt hands over.
///
/// Rolled for a class the caller **fields** (GR-7's recorded roster) into a slot that
/// class can actually use, so a Resonant is never paid in off-hands. Tier is the hunt's
/// own band and the pool is the ordinary one; the spread is a master smith's
/// (`gear_variance_floor`) rather than an apprentice's, because the board's promise is
/// dependability — a champion is still the better source of a great item.
async fn hunt_gear(
    st: &ApiState,
    player_id: Uuid,
    def: &meld_proto::hunts::HuntDef,
) -> Option<meld_world::GearDrop> {
    award_gear(st, player_id, def.tier).await
}

/// The one roll behind every piece a **board** hands over, hunt or bounty.
async fn award_gear(
    st: &ApiState,
    player_id: Uuid,
    tier: i32,
) -> Option<meld_world::GearDrop> {
    let roster = st.db.get_hero_classes(player_id).await.unwrap_or_default();
    let fielded: Vec<&str> = roster
        .iter()
        .map(String::as_str)
        .filter(|k| meld_proto::equipment::class_from_key(k).is_some())
        .collect();
    // The seed is the only randomness here, so both picks are drawn off it rather than
    // from a second source that would not be reproducible from the reply.
    let seed = seed_now();
    let class_key = if fielded.is_empty() {
        "explorer"
    } else {
        fielded[(seed as usize) % fielded.len()]
    };
    let class = meld_proto::equipment::class_from_key(class_key)?;
    let wearable: Vec<&str> = meld_proto::equipment::SLOT_CATEGORIES
        .iter()
        .copied()
        .filter(|slot| {
            meld_proto::equipment::is_armor_slot(slot)
                || *slot == "accessory"
                || !meld_proto::equipment::families_for_slot(class, slot).is_empty()
        })
        .collect();
    let slot = wearable[((seed >> 32) as usize) % wearable.len()];
    let biome = meld_world::biome_for_distance(band_distance(tier));
    Some(meld_world::rolled_gear(
        &st.balance,
        tier,
        "rare",
        st.balance.forge.gear_variance_floor,
        slot,
        class_key,
        biome,
        seed,
    ))
}

/// Which biome band a distance falls in — the inverse of [`band_distance`], sharing
/// `meld_world::biome_for_distance`'s own boundaries so a bounty's reward tier matches the
/// ground its mark stands on.
fn band_of(distance: i32) -> i32 {
    match distance.max(0) {
        0..=99 => 0,
        100..=299 => 1,
        300..=499 => 2,
        500..=999 => 3,
        _ => 4,
    }
}

/// A representative distance inside a biome band, for anything that has a `tier` and
/// needs the band's own biome (`meld_world::biome_for_distance` owns the boundaries).
fn band_distance(tier: i32) -> i64 {
    match tier.max(0) {
        0 => 0,
        1 => 100,
        2 => 300,
        3 => 500,
        _ => 1000,
    }
}

async fn vanguard_body(st: &ApiState, season: i32) -> Result<Response, ApiReject> {
    let body = VanguardBoardResponse {
        season,
        archived: season < meld_db::current_season(),
        data: vanguard_entries(st, season).await?,
    };
    Ok((StatusCode::OK, Json(body)).into_response())
}

/// GET the caller's persistent hero names (by slot).
async fn heroes(State(st): State<ApiState>, headers: HeaderMap) -> Result<Response, ApiReject> {
    let player_id = authenticate(&st, &headers)?;
    // Classes ride alongside the names (GR-7) so the inventory UI can grey what a
    // hero may not wear using the same table the server enforces (GR-5), instead of
    // guessing from the party builder and disagreeing with the server.
    let (names, classes) = tokio::try_join!(
        st.db.get_hero_names(player_id),
        st.db.get_hero_classes(player_id),
    )
    .map_err(ApiReject::internal)?;
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({ "names": names, "classes": classes })),
    )
        .into_response())
}

#[derive(serde::Deserialize)]
struct RenameHero {
    name: String,
}

/// PUT a hero slot's name (persistent, per-account).
async fn rename_hero(
    State(st): State<ApiState>,
    headers: HeaderMap,
    Path(slot): Path<i16>,
    Json(req): Json<RenameHero>,
) -> Result<Response, ApiReject> {
    let player_id = authenticate(&st, &headers)?;
    if !(0..4).contains(&slot) {
        return Err(ApiReject::new(StatusCode::BAD_REQUEST, "bad_request", "Invalid hero slot."));
    }
    let name: String = req.name.trim().chars().take(24).collect();
    if name.is_empty() {
        return Err(ApiReject::new(StatusCode::BAD_REQUEST, "bad_request", "Name cannot be empty."));
    }
    match st.db.set_hero_name(player_id, slot, &name).await {
        Ok(()) => Ok((StatusCode::OK, Json(serde_json::json!({ "slot": slot, "name": name }))).into_response()),
        Err(e) => Err(ApiReject::internal(e)),
    }
}

#[derive(serde::Deserialize)]
struct ChooseClass {
    class_key: String,
}

/// `PUT /v1/party/heroes/:slot/class` — field a class in a slot. Gear is worn against the
/// saved class, so it is saved as it is picked and not at the next dive (DG-63).
async fn choose_class(
    State(st): State<ApiState>,
    headers: HeaderMap,
    Path(slot): Path<i16>,
    Json(req): Json<ChooseClass>,
) -> Result<Response, ApiReject> {
    let player_id = authenticate(&st, &headers)?;
    let owned = st.db.get_unlocks(player_id).await.map_err(ApiReject::internal)?;
    let slots = meld_proto::unlocks::party_slots(&owned) as i16;
    let fieldable = meld_proto::equipment::class_from_key(&req.class_key)
        .is_some_and(|c| meld_proto::unlocks::owned_classes(&owned).contains(&c));
    if !(0..slots).contains(&slot) || !fieldable {
        return Err(ApiReject::new(StatusCode::BAD_REQUEST, "bad_request", "You have not earned that hero."));
    }
    st.db.set_hero_class(player_id, slot, &req.class_key).await.map_err(ApiReject::internal)?;
    Ok((StatusCode::OK, Json(serde_json::json!({ "slot": slot, "class_key": req.class_key }))).into_response())
}

/// The most loadouts one account may keep. A cap so a client cannot turn the table
/// into unbounded per-account storage; well past what anyone builds by hand.
const MAX_LOADOUTS: usize = 12;

/// `GET /v1/party/loadouts` — the caller's saved party compositions (PT-2).
async fn list_loadouts(State(st): State<ApiState>, headers: HeaderMap) -> Result<Response, ApiReject> {
    let player_id = authenticate(&st, &headers)?;
    let rows = st.db.list_loadouts(player_id).await.map_err(ApiReject::internal)?;
    let data: Vec<_> = rows
        .into_iter()
        .map(|l| {
            serde_json::json!({
                "name": l.name,
                "classes": l.classes,
                "gear_count": l.gear.len(),
            })
        })
        .collect();
    Ok((StatusCode::OK, Json(serde_json::json!({ "data": data }))).into_response())
}

#[derive(serde::Deserialize)]
struct SaveLoadout {
    name: String,
    classes: Vec<String>,
}

/// `POST /v1/party/loadouts` — save (or overwrite) a named composition.
///
/// Validated against the account's OWN unlocks, not just the class registry: saving a
/// party you cannot field would store a loadout that silently changes the moment you
/// load it, since `clamp_party_to_unlocks` rewrites it at dive time. Better to refuse
/// than to keep a lie on disk.
async fn save_loadout(
    State(st): State<ApiState>,
    headers: HeaderMap,
    Json(req): Json<SaveLoadout>,
) -> Result<Response, ApiReject> {
    let player_id = authenticate(&st, &headers)?;
    let name: String = req.name.trim().chars().take(24).collect();
    if name.is_empty() {
        return Err(ApiReject::validation("A loadout needs a name."));
    }
    if req.classes.is_empty() {
        return Err(ApiReject::validation("A loadout needs at least one hero."));
    }
    let owned = st.db.get_unlocks(player_id).await.map_err(ApiReject::internal)?;
    let slots = meld_proto::unlocks::party_slots(&owned) as usize;
    if req.classes.len() > slots {
        return Err(ApiReject::validation(format!(
            "That is {} heroes; this account has earned {slots} party slot(s).",
            req.classes.len()
        )));
    }
    let fieldable = meld_proto::unlocks::owned_classes(&owned);
    for c in &req.classes {
        let Some(class) = meld_proto::equipment::class_from_key(c) else {
            return Err(ApiReject::validation(format!("No such class: {c}.")));
        };
        if !fieldable.contains(&class) {
            return Err(ApiReject::validation(format!("This account has not earned the {c}.")));
        }
    }
    let existing = st.db.list_loadouts(player_id).await.map_err(ApiReject::internal)?;
    // Overwriting an existing name is always allowed; only a NEW name can hit the cap.
    if existing.len() >= MAX_LOADOUTS && !existing.iter().any(|l| l.name == name) {
        return Err(ApiReject::validation(format!(
            "That is {MAX_LOADOUTS} loadouts already — delete one first."
        )));
    }
    // The gear snapshot is taken from the DB, NOT from the request. A client that
    // could name the gear in a loadout could name gear it does not own, or gear it
    // owns but cannot legally wear, and get it equipped on the next load. What is
    // currently equipped is a fact the server already holds.
    let gear: Vec<(i32, uuid::Uuid)> = st
        .db
        .get_gear(player_id)
        .await
        .map_err(ApiReject::internal)?
        .into_iter()
        .filter_map(|g| g.equipped_hero_slot.map(|slot| (slot, g.gear_id)))
        .filter(|(slot, _)| (*slot as usize) < req.classes.len())
        .collect();
    st.db
        .save_loadout(player_id, &name, &req.classes, &gear)
        .await
        .map_err(ApiReject::internal)?;
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({ "name": name, "classes": req.classes, "gear_count": gear.len() })),
    )
        .into_response())
}

/// `POST /v1/party/loadouts/:name/apply` — set the party to a saved composition and
/// re-equip what it wore, as far as that is still possible.
///
/// The client sends a NAME and nothing else. Everything applied is read from the
/// server's own tables and re-validated here, because a loadout is a promise made in
/// the past: gear gets broken, sold, lost on death, and classes get re-clamped. Each
/// piece is checked again at load time and skipped if it no longer qualifies, so the
/// worst case is an unequipped slot rather than a wrong one.
async fn apply_loadout(
    State(st): State<ApiState>,
    headers: HeaderMap,
    Path(name): Path<String>,
) -> Result<Response, ApiReject> {
    let player_id = authenticate(&st, &headers)?;
    let all = st.db.list_loadouts(player_id).await.map_err(ApiReject::internal)?;
    let Some(l) = all.into_iter().find(|l| l.name == name) else {
        return Err(ApiReject::new(StatusCode::NOT_FOUND, "not_found", "No such loadout."));
    };
    let owned = st.db.get_unlocks(player_id).await.map_err(ApiReject::internal)?;
    let slots = meld_proto::unlocks::party_slots(&owned) as usize;
    let fieldable = meld_proto::unlocks::owned_classes(&owned);

    // Re-clamp the composition: it was legal when saved, and the account may have
    // changed since.
    let classes: Vec<String> = l
        .classes
        .iter()
        .take(slots)
        .map(|c| match meld_proto::equipment::class_from_key(c) {
            Some(k) if fieldable.contains(&k) => c.clone(),
            _ => "explorer".to_string(),
        })
        .collect();
    for (slot, key) in classes.iter().enumerate() {
        st.db
            .set_hero_class(player_id, slot as i16, key)
            .await
            .map_err(ApiReject::internal)?;
    }

    // Re-equip. `set_equipped` re-checks ownership, brokenness and class legality in
    // one place, so anything that no longer qualifies simply does not go on.
    let (mut restored, mut skipped) = (0, 0);
    let owned_gear = st.db.get_gear(player_id).await.map_err(ApiReject::internal)?;
    let (worn, off) = loadout_order(&owned_gear, l.gear);
    for gear_id in off {
        st.db.set_equipped(player_id, gear_id, None).await.map_err(ApiReject::internal)?;
    }
    for (slot, gear_id) in worn {
        if (slot as usize) >= classes.len() || st.carried.left_behind(&player_id, &gear_id) {
            skipped += 1;
            continue;
        }
        match st.db.set_equipped(player_id, gear_id, Some(slot)).await {
            Ok(meld_db::EquipResult::Ok) => restored += 1,
            Ok(_) => skipped += 1,
            Err(e) => return Err(ApiReject::internal(e)),
        }
    }
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "name": name,
            "classes": classes,
            "gear_restored": restored,
            "gear_missing": skipped,
        })),
    )
        .into_response())
}

/// A saved kit in the order it can be put on, weapons first, and what has to come off
/// before it: an off-hand under a two-hander, and accessories in the way of the saved ones.
fn loadout_order(owned: &[meld_db::GearRow], mut kit: Vec<(i32, Uuid)>) -> (Vec<(i32, Uuid)>, Vec<Uuid>) {
    let piece = |id: &Uuid| owned.iter().find(|g| g.gear_id == *id);
    kit.sort_by_key(|(_, id)| piece(id).is_none_or(|g| g.slot != "main_hand"));
    let off = owned
        .iter()
        .filter(|g| !kit.iter().any(|(slot, id)| *id == g.gear_id && Some(*slot) == g.equipped_hero_slot))
        .filter(|g| {
            kit.iter().filter(|(slot, _)| Some(*slot) == g.equipped_hero_slot).filter_map(|(_, id)| piece(id)).any(|new| {
                let both_hands = meld_proto::equipment::ItemFamily::from_wire(&new.family)
                    .is_some_and(|f| f.reserves_off_hand());
                (g.slot == "off_hand" && both_hands) || (g.slot == "accessory" && new.slot == "accessory")
            })
        })
        .map(|g| g.gear_id)
        .collect();
    (kit, off)
}

#[derive(serde::Deserialize)]
struct RenameLoadout {
    new_name: String,
}

/// `POST /v1/party/loadouts/:name/rename` — rename one, keeping what it stored.
///
/// A saved party had no rename at all: the only way to change a name was to save the
/// current party under the new one and delete the old, which **re-snapshots the gear** —
/// and remembering a kit you are not wearing is the entire reason a loadout stores gear.
/// So correcting a typo silently rewrote the loadout's contents.
async fn rename_loadout(
    State(st): State<ApiState>,
    headers: HeaderMap,
    Path(name): Path<String>,
    Json(req): Json<RenameLoadout>,
) -> Result<Response, ApiReject> {
    let player_id = authenticate(&st, &headers)?;
    // The same trim and the same 24-character cap a save applies, or a name typed in one
    // place and a name typed in the other would not be the same name.
    let to: String = req.new_name.trim().chars().take(24).collect();
    if to.is_empty() {
        return Err(ApiReject::validation("A loadout needs a name."));
    }
    if to == name {
        // Nothing to do, and not an error — the caller asked for a state that already holds.
        return Ok((StatusCode::OK, Json(serde_json::json!({ "renamed": to }))).into_response());
    }
    let done = st
        .db
        .rename_loadout(player_id, &name, &to)
        .await
        .map_err(ApiReject::internal)?;
    if !done {
        // Either there was no such loadout or the new name is taken. Refusing beats
        // silently destroying whichever saved party already owned the name.
        return Err(ApiReject::validation(
            "No such saved party, or that name is already taken.",
        ));
    }
    Ok((StatusCode::OK, Json(serde_json::json!({ "renamed": to }))).into_response())
}

/// `DELETE /v1/party/loadouts/:name` — forget one.
async fn delete_loadout(
    State(st): State<ApiState>,
    headers: HeaderMap,
    Path(name): Path<String>,
) -> Result<Response, ApiReject> {
    let player_id = authenticate(&st, &headers)?;
    st.db.delete_loadout(player_id, &name).await.map_err(ApiReject::internal)?;
    Ok((StatusCode::OK, Json(serde_json::json!({ "deleted": name }))).into_response())
}

#[derive(serde::Deserialize)]
struct CraftReq {
    /// Which recipe to run (`meld_proto::consumables::RECIPES`). Absent keeps the
    /// slice's single recipe, so an older client still crafts a Bloom Salve.
    #[serde(default)]
    recipe: Option<String>,
}

/// `POST /v1/crafting/craft` — run one recipe (MS-1). The recipe decides its own
/// inputs, output and which Meld skill the craft credits: a potion is Alchemy.
async fn craft(
    State(st): State<ApiState>,
    headers: HeaderMap,
    body: Option<Json<CraftReq>>,
) -> Result<Response, ApiReject> {
    let player_id = authenticate(&st, &headers)?;
    let key = body
        .and_then(|Json(b)| b.recipe)
        .unwrap_or_else(|| "bloom_salve".to_string());
    let Some(r) = meld_proto::consumables::recipe(&key) else {
        return Err(ApiReject::new(
            StatusCode::NOT_FOUND,
            "not_found",
            "No such recipe.",
        ));
    };
    // The recipe book opens with the crafter's own permanent level (crafting-meld.md:
    // a level gate is a 403, not a 409 — the materials are not the problem).
    let level = skill_level(&st, player_id, r.skill).await?;
    if level < r.min_level {
        return Err(ApiReject::new(
            StatusCode::FORBIDDEN,
            "forbidden",
            format!(
                "{} level {} is below the required level {} for recipe '{}'.",
                r.skill, level, r.min_level, r.key
            ),
        ));
    }
    let inputs: Vec<(String, i32)> = r
        .inputs
        .iter()
        .map(|(k, q)| ((*k).to_string(), *q))
        .collect();
    match st
        .db
        .craft(
            player_id,
            &inputs,
            (r.output, r.output_qty),
            r.skill,
            st.meld_forging_xp,
        )
        .await
    {
        Ok(true) => Ok((
            StatusCode::OK,
            Json(serde_json::json!({
                "crafted": r.output,
                "name": r.name,
                "quantity": r.output_qty,
                "skill": r.skill,
                "skill_level": level,
                // Itemised inputs, so a caller can say "2 dune iron became 1 ingot"
                // without holding the recipe table itself.
                "spent": inputs
                    .iter()
                    .map(|(kind, qty)| serde_json::json!({
                        "item_kind": kind,
                        "quantity": qty,
                    }))
                    .collect::<Vec<_>>(),
            })),
        )
            .into_response()),
        Ok(false) => {
            let needed = r
                .inputs
                .iter()
                .map(|(k, q)| format!("{q} {k}"))
                .collect::<Vec<_>>()
                .join(", ");
            Err(ApiReject::new(
                StatusCode::CONFLICT,
                "conflict",
                format!("Insufficient materials (need {needed})."),
            ))
        }
        Err(e) => Err(ApiReject::internal(e)),
    }
}

#[derive(serde::Deserialize)]
struct ForgeReq {
    slot: String,
    /// Which class's kit to forge for; defaults to the martial baseline.
    #[serde(default)]
    class_key: Option<String>,
    /// The piece's BODY: a **`refined`**-class material out of the Vault. Raw ore is
    /// volatile — a Smelter stabilises it first (the smelt recipes) — so the anvil
    /// takes stock, not what came out of the ground. A smith uses whichever stock they
    /// have, so the client names it rather than the server guessing.
    material: String,
    /// Optional **catalyst**: a `trophy` (combat drop) quenched into the piece,
    /// buying `catalyst_tier_bonus` tiers past the smith's own reach and the better
    /// affix pool. This is what a monster part is *for*.
    #[serde(default)]
    catalyst: Option<String>,
}

/// Whether a piece can be made as asked: something this class can hold, out of refined metal,
/// quenched in a trophy if in anything. The smith and the player's own anvil both ask this.
pub fn check_order(slot: &str, class_key: &str, material: &str, catalyst: Option<&str>) -> Result<(), String> {
    use meld_proto::equipment as eq;
    if !eq::SLOT_CATEGORIES.contains(&slot) {
        return Err("Unknown equipment slot.".into());
    }
    let Some(class) = eq::class_from_key(class_key) else {
        return Err("Unknown class.".into());
    };
    if slot == "off_hand" && !eq::has_off_hand(class) {
        return Err(format!("A {class_key} has no off hand to put it in.").replace('_', " "));
    }
    if !mat::is_class(material, mat::MaterialClass::Refined) {
        // Name the smelt if they brought raw ore: "wrong class" is useless advice when
        // the fix is one craft away.
        let hint = mat::refined_form(material).map(|r| format!(" Smelt it into {r} first.")).unwrap_or_default();
        return Err(format!("The forge builds from refined stock, not raw material.{hint}"));
    }
    if catalyst.is_some_and(|c| !mat::is_class(c, mat::MaterialClass::Trophy)) {
        return Err("Only a trophy — a part cut from a creature — can catalyze a forge.".into());
    }
    Ok(())
}

/// `POST /v1/crafting/forge` — forge one piece of gear (MS-1). Forging level sets
/// both the tier a smith can reach and how tightly the stats roll, so levelling the
/// skill is what makes the Forge worth visiting.
async fn forge(
    State(st): State<ApiState>,
    headers: HeaderMap,
    Json(req): Json<ForgeReq>,
) -> Result<Response, ApiReject> {
    let player_id = authenticate(&st, &headers)?;
    let class_key = req.class_key.unwrap_or_else(|| "explorer".to_string());
    check_order(&req.slot, &class_key, &req.material, req.catalyst.as_deref()).map_err(ApiReject::validation)?;
    let catalyzed = req.catalyst.is_some();
    let level = forging_level(&st, player_id).await?;
    let drop = meld_world::forge_gear(
        &st.balance,
        level,
        &req.slot,
        &class_key,
        "forest",
        catalyzed,
        None,
        seed_now(),
    );
    let piece = crafted_row(&drop);
    let mut materials = vec![(req.material.clone(), st.balance.forge.gear_material_cost)];
    if let Some(c) = &req.catalyst {
        materials.push((c.clone(), st.balance.forge.catalyst_material_cost));
    }
    match st
        .db
        .forge_gear(player_id, &materials, st.balance.forge.gear_chit_cost, &piece)
        .await
    {
        Ok(true) => {
            Ok((
                StatusCode::OK,
                Json(serde_json::json!({
                    "forged": piece.name,
                    "gear_id": piece.gear_id,
                    "slot": piece.slot,
                    "class_key": piece.class_key,
                    "tier": piece.tier,
                    "rarity": drop.rarity,
                    "catalyzed": catalyzed,
                    "forging_level": level,
                    // What you actually MADE. Without these the caller is told a name
                    // and a tier and has to go re-read the Vault to learn whether the
                    // roll was any good — and a player is owed the numbers they just
                    // paid for.
                    "stats": {
                        "atk": piece.atk_bonus,
                        "def": piece.def_bonus,
                        "spd": piece.spd_bonus,
                    },
                    "max_durability": piece.max_durability,
                    "family": piece.family,
                    "armor_weight": piece.armor_weight,
                    "affixes": drop.affixes,
                    // …and what it cost, itemised, so "how much of what" never needs
                    // a second request.
                    "spent": {
                        "materials": materials
                            .iter()
                            .map(|(kind, qty)| serde_json::json!({
                                "item_kind": kind,
                                "quantity": qty,
                            }))
                            .collect::<Vec<_>>(),
                        "chits": st.balance.forge.gear_chit_cost,
                    },
                })),
            )
                .into_response())
        }
        Ok(false) => {
            let catalyst_cost = req
                .catalyst
                .as_ref()
                .map(|c| format!(", {} {c}", st.balance.forge.catalyst_material_cost))
                .unwrap_or_default();
            Err(ApiReject::new(
                StatusCode::CONFLICT,
                "conflict",
                format!(
                    "The forge needs {} {}{} and {} chits.",
                    st.balance.forge.gear_material_cost,
                    req.material,
                    catalyst_cost,
                    st.balance.forge.gear_chit_cost
                ),
            ))
        }
        Err(e) => Err(ApiReject::internal(e)),
    }
}

#[derive(serde::Deserialize)]
struct RerollReq {
    material: String,
}

/// `POST /v1/vault/gear/:gear_id/reroll` — buy another draw on a piece's affixes
/// (MS-1, and the last open thread of AD-1). The stats are untouched: what a smith
/// sells is a fresh roll, not a better item.
async fn reroll(
    State(st): State<ApiState>,
    headers: HeaderMap,
    Path(gear_id): Path<String>,
    Json(req): Json<RerollReq>,
) -> Result<Response, ApiReject> {
    let player_id = authenticate(&st, &headers)?;
    let gid = Uuid::parse_str(&gear_id)
        .map_err(|_| ApiReject::new(StatusCode::NOT_FOUND, "not_found", "Unknown gear."))?;
    let level = forging_level(&st, player_id).await?;
    if level < st.balance.forge.reroll_min_forging_level {
        return Err(ApiReject::new(
            StatusCode::CONFLICT,
            "conflict",
            format!(
                "Rerolling needs Forging level {}.",
                st.balance.forge.reroll_min_forging_level
            ),
        ));
    }
    let Some(row) = st
        .db
        .get_gear_by_id(player_id, gid)
        .await
        .map_err(ApiReject::internal)?
    else {
        return Err(ApiReject::new(
            StatusCode::NOT_FOUND,
            "not_found",
            "Gear not owned by caller.",
        ));
    };
    // Ephemeral gear burns the moment you reach the city, so a reroll on it is chits
    // and stock spent on an item you cannot keep. Standard and Insured both stay,
    // so both are worth re-drawing.
    if meld_proto::enums::Insurance::from_wire(&row.insurance)
        == Some(meld_proto::enums::Insurance::Ephemeral)
    {
        return Err(ApiReject::new(
            StatusCode::CONFLICT,
            "conflict",
            "Ephemeral gear burns when you reach the city - a reroll would burn with it.",
        ));
    }
    let class_key = if row.class_key.is_empty() {
        "explorer".to_string()
    } else {
        row.class_key.clone()
    };
    let rolled = meld_world::reroll_affixes(
        &st.balance,
        row.tier,
        &class_key,
        &row.slot,
        "forest",
        seed_now(),
    );
    let json = meld_proto::affixes::to_json(&rolled);
    let need = st.balance.forge.reroll_materials(row.tier);
    let materials = [(req.material.clone(), need)];
    match st
        .db
        .reroll_gear_affixes(player_id, gid, &materials, st.balance.forge.reroll_chit_cost, &json)
        .await
    {
        Ok(true) => {
            let _ = st
                .db
                .add_skill_xp(player_id, "forging", st.balance.forge.forge_xp_per_craft)
                .await;
            Ok((
                StatusCode::OK,
                Json(serde_json::json!({
                    "gear_id": gear_id,
                    "affixes": rolled,
                    "spent": {
                        "materials": [{ "item_kind": req.material, "quantity": need }],
                        "chits": st.balance.forge.reroll_chit_cost,
                    },
                })),
            )
                .into_response())
        }
        Ok(false) => Err(ApiReject::new(
            StatusCode::CONFLICT,
            "conflict",
            format!(
                "A reroll on a tier {} piece needs {} {} and {} chits.",
                row.tier, need, req.material, st.balance.forge.reroll_chit_cost
            ),
        )),
        Err(e) => Err(ApiReject::internal(e)),
    }
}

/// `POST /v1/vault/gear/:gear_id/repair` — pay the smith to give back all the max durability
/// deaths have chewed off (MS-1 / GR-2's repair sink). Mending it yourself is a game, played
/// over the realtime channel for a fraction of this (`DG-147`).
async fn repair(
    State(st): State<ApiState>,
    headers: HeaderMap,
    Path(gear_id): Path<String>,
) -> Result<Response, ApiReject> {
    let player_id = authenticate(&st, &headers)?;
    let gid = Uuid::parse_str(&gear_id)
        .map_err(|_| ApiReject::new(StatusCode::NOT_FOUND, "not_found", "Unknown gear."))?;
    // Only INSURED gear can be repaired, because it is the only tier that erodes:
    // insured gear is yours forever and loses a little max durability every death
    // (CANON: `Insurance::Insured`), which is exactly what a repair buys back.
    // Standard gear never degrades, so there is nothing to mend, and Ephemeral gear
    // burns on the walk home — mending either is chits into a hole.
    let Some(row) = st
        .db
        .get_gear_by_id(player_id, gid)
        .await
        .map_err(ApiReject::internal)?
    else {
        return Err(ApiReject::new(
            StatusCode::NOT_FOUND,
            "not_found",
            "Gear not owned by caller.",
        ));
    };
    match meld_proto::enums::Insurance::from_wire(&row.insurance) {
        Some(meld_proto::enums::Insurance::Insured) => {}
        Some(meld_proto::enums::Insurance::Standard) => {
            return Err(ApiReject::new(
                StatusCode::CONFLICT,
                "conflict",
                "Standard gear never wears down - there is nothing to repair.",
            ));
        }
        _ => {
            return Err(ApiReject::new(
                StatusCode::CONFLICT,
                "conflict",
                "Ephemeral gear burns when you reach the city - a repair would burn with it.",
            ));
        }
    }
    let points = row.base_max_durability - row.max_durability;
    match st
        .db
        .repair_gear(player_id, gid, points, st.balance.forge.repair_chit_cost_per_point)
        .await
    {
        Ok(0) => Err(ApiReject::new(
            StatusCode::CONFLICT,
            "conflict",
            "Nothing to repair, or not enough chits.",
        )),
        Ok(restored) => {
            // A piece mended off ZERO starts contributing again, so this changes what the
            // party is wearing exactly as an equip does.
            st.gear_dirty.mark(&player_id);
            Ok((
                StatusCode::OK,
                Json(serde_json::json!({
                    "gear_id": gear_id,
                    "restored": restored,
                    "spent_chits": restored as i64 * st.balance.forge.repair_chit_cost_per_point,
                })),
            )
                .into_response())
        }
        Err(e) => Err(ApiReject::internal(e)),
    }
}

/// A forged drop as the gear table wants it.
pub fn crafted_row(d: &meld_world::GearDrop) -> meld_db::LootedGear {
    meld_db::LootedGear {
        insurance: d.insurance,
        gear_id: Uuid::now_v7(),
        name: d.name.clone(),
        slot: d.slot.clone(),
        class_key: d.class_key.clone(),
        tier: d.tier,
        atk_bonus: d.atk_bonus,
        def_bonus: d.def_bonus,
        spd_bonus: d.spd_bonus,
        base_max_durability: d.max_durability,
        max_durability: d.max_durability,
        damage_modifiers: "{}".to_string(),
        family: d.family.clone(),
        armor_weight: d.armor_weight.clone(),
        affixes: meld_proto::affixes::to_json(&d.affixes),
        unique_key: String::new(),
        set_key: String::new(),
    }
}

/// The caller's level in one Meld skill, derived from banked XP. Permanent
/// progression: this is the number every crafting gate reads.
async fn skill_level(st: &ApiState, player_id: Uuid, kind: &str) -> Result<i32, ApiReject> {
    let skills = st.db.get_skills(player_id).await.map_err(ApiReject::internal)?;
    Ok(skill_entries(skills, st.meld_xp_per_level)
        .into_iter()
        .find(|s| s.skill_kind == kind)
        .map(|s| s.level)
        .unwrap_or(1))
}

async fn forging_level(st: &ApiState, player_id: Uuid) -> Result<i32, ApiReject> {
    skill_level(st, player_id, "forging").await
}

/// A seed for a craft. Crafting is not replayed, so wall-clock entropy is fine here
/// — unlike world generation, which must stay reproducible from its instance seed.
fn seed_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x5EED)
}

/// `GET /v1/crafting/recipes` — every recipe, so the Forge & Alembic UI can list
/// them instead of hard-coding a copy that drifts. Each row carries the level it
/// needs *and* the caller's level in that skill, so the UI can grey a locked row
/// without a second round trip.
async fn recipes(State(st): State<ApiState>, headers: HeaderMap) -> Result<Response, ApiReject> {
    let player_id = authenticate(&st, &headers)?;
    let skills = st.db.get_skills(player_id).await.map_err(ApiReject::internal)?;
    let levels = skill_entries(skills, st.meld_xp_per_level);
    let level_of = |kind: &str| -> i32 {
        levels
            .iter()
            .find(|s| s.skill_kind == kind)
            .map(|s| s.level)
            .unwrap_or(1)
    };
    let mut rows: Vec<&meld_proto::consumables::RecipeDef> =
        meld_proto::consumables::RECIPES.iter().collect();
    rows.sort_by_key(|r| (r.min_level, r.key));
    let data: Vec<serde_json::Value> = rows
        .iter()
        .map(|r| {
            let have = level_of(r.skill);
            serde_json::json!({
                "recipe": r.key,
                "name": r.name,
                "skill": r.skill,
                "required_level": r.min_level,
                "skill_level": have,
                "craftable": have >= r.min_level,
                "output": r.output,
                "output_quantity": r.output_qty,
                "inputs": r.inputs.iter().map(|(k, q)| serde_json::json!({
                    "item_kind": k,
                    "quantity": q,
                    "material_class": meld_proto::materials::material(k).map(|m| m.class.wire()),
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    let f = &st.balance.forge;
    let work = meld_proto::realtime::run::WorkPrices {
        own_stock: f.hand_material_cost,
        own_chits: f.hand_chit_cost,
        own_mend: f.hand_repair_chits_per_point,
        smith_stock: f.gear_material_cost,
        smith_chits: f.gear_chit_cost,
        smith_mend: f.repair_chit_cost_per_point,
    };
    Ok((StatusCode::OK, Json(serde_json::json!({ "data": data, "work": work }))).into_response())
}

/// `GET /v1/vendors/broker` — the Broker's standing offer on every material,
/// priced at the caller's Mercantile level (a better haggler is quoted better).
/// The floor under the whole material economy: nothing you carry home is
/// unspendable, even if you never learn a craft.
async fn broker_prices(
    State(st): State<ApiState>,
    headers: HeaderMap,
) -> Result<Response, ApiReject> {
    let player_id = authenticate(&st, &headers)?;
    let level = skill_level(&st, player_id, "mercantile").await?;
    let data: Vec<serde_json::Value> = meld_proto::materials::MATERIALS
        .iter()
        .map(|m| {
            serde_json::json!({
                "item_kind": m.key,
                "name": m.name,
                "description": m.description,
                "material_class": m.class.wire(),
                "tier": m.tier,
                "price_chits": broker_price(&st, m, level),
            })
        })
        .collect();
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "vendor": "broker",
            "name": "The Broker",
            "mercantile_level": level,
            "data": data,
        })),
    )
        .into_response())
}

fn broker_price(st: &ApiState, m: &mat::MaterialDef, mercantile_level: i32) -> i64 {
    st.balance.material.sale_price(m.tier, m.class.wire(), mercantile_level)
}

/// The class a hero slot takes when the roster has not been told otherwise, and what
/// the Requisition stocks for an account that has not named anything yet.
const DEFAULT_CLASS_KEY: &str = "explorer";

/// `GET /v1/vendors/requisition` — Silas's off-the-books counter at the Foundry: the
/// plainest gear in the game, for chits (EC-2).
///
/// Lore-consistent by construction — the Foundry makes gear for the military and the
/// state, so an outsider buys through a Requisition Officer who filters stock to the
/// highest bidder ([`docs/lore/factions.md`]). Mechanically it is the floor that lets a
/// player who died with nothing walk back out equipped, which is why every piece is
/// tier 0, common, affix-free and deliberately worse than anything forged or found.
async fn requisition_stock(
    State(st): State<ApiState>,
    headers: HeaderMap,
) -> Result<Response, ApiReject> {
    let player_id = authenticate(&st, &headers)?;
    // **STOCK FOR EVERY CLASS THE ACCOUNT HAS EARNED, not just the four it happens to be
    // fielding.** Stocking the live roster alone means the counter has nothing for a class
    // until you have already taken it into the maze undressed — which is backwards for the
    // one shop whose job is to get a player who died with nothing back out of the gate. It
    // is also the `AD-7`-shaped trap the party-slot ladder fell into: offering the answer
    // only to somebody who no longer needs it.
    //
    // ⚠️ Read through `unlocks::classes_owned` rather than by filtering the roster, so this
    // and the party builder cannot disagree about which classes exist for this player.
    let owned = st.db.get_unlocks(player_id).await.map_err(ApiReject::internal)?;
    let classes = st.db.get_hero_classes(player_id).await.map_err(ApiReject::internal)?;
    let mut stocked: std::collections::BTreeSet<&str> =
        meld_proto::unlocks::classes_owned(&owned).into_iter().collect();
    // Anything the roster is actually wearing stays stocked too, so a class fielded by a
    // route the unlock registry does not know about still has a shelf.
    stocked.extend(classes.iter().map(|c| c.as_str()).filter(|c| !c.is_empty()));
    if stocked.is_empty() {
        stocked.insert(DEFAULT_CLASS_KEY);
    }
    let mut data: Vec<serde_json::Value> = Vec::new();
    for class_key in stocked {
        for slot in meld_proto::equipment::SLOT_CATEGORIES {
            let Some(price) = st.balance.requisition.price(slot) else {
                continue;
            };
            let piece = meld_world::shop_gear(&st.balance, slot, class_key);
            if piece.family.is_empty() && !meld_proto::equipment::is_armor_slot(slot)
                && slot != "accessory"
            {
                continue; // this class has no legal weapon for that hand
            }
            data.push(serde_json::json!({
                "slot": slot,
                "class_key": class_key,
                "name": piece.name,
                "price_chits": price,
                "tier": piece.tier,
                "rarity": piece.rarity,
                "insurance": piece.insurance,
                "family": piece.family,
                "armor_weight": piece.armor_weight,
                "stats": {"atk": piece.atk_bonus, "def": piece.def_bonus, "spd": piece.spd_bonus},
            }));
        }
    }
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "vendor": "requisition",
            "name": "The Requisition",
            "data": data,
        })),
    )
        .into_response())
}

#[derive(serde::Deserialize)]
struct RequisitionBuyReq {
    slot: String,
    #[serde(default)]
    class_key: Option<String>,
    /// Put it straight ON this hero, in the same call.
    ///
    /// Buying and equipping were two round-trips with a Vault screen between them, which
    /// for the counter that exists to get an undressed player back out of the gate is six
    /// pieces bought and then six pieces found again in a list. The purchase already knows
    /// which class the piece is for; the only thing it was missing was which hero.
    #[serde(default)]
    hero_slot: Option<i32>,
}

/// `POST /v1/vendors/requisition/buy` — chits for a plain piece of gear, atomically.
async fn requisition_buy(
    State(st): State<ApiState>,
    headers: HeaderMap,
    Json(req): Json<RequisitionBuyReq>,
) -> Result<Response, ApiReject> {
    let player_id = authenticate(&st, &headers)?;
    let Some(price) = st.balance.requisition.price(&req.slot) else {
        return Err(ApiReject::validation("The Requisition does not stock that slot."));
    };
    let class_key = req.class_key.unwrap_or_else(|| DEFAULT_CLASS_KEY.to_string());
    if meld_proto::equipment::class_from_key(&class_key).is_none() {
        return Err(ApiReject::validation("Unknown class."));
    }
    let drop = meld_world::shop_gear(&st.balance, &req.slot, &class_key);
    let piece = crafted_row(&drop);
    // No materials — a counter takes coin. `forge_gear` with an empty material list is
    // exactly "spend chits, insert one row", atomically.
    match st.db.forge_gear(player_id, &[], price, &piece).await {
        Ok(true) => {
            // ONE STEP. The equip goes through `set_equipped` like every other, so every
            // legality rule still applies and a refusal is reported rather than assumed —
            // a counter that claimed to have dressed a hero it had not would be worse than
            // one that made you do it yourself.
            let worn = match req.hero_slot {
                Some(slot) if (0..st.party_size_per_player).contains(&slot) => {
                    matches!(
                        st.db.set_equipped(player_id, piece.gear_id, Some(slot)).await,
                        Ok(EquipResult::Ok)
                    )
                }
                _ => false,
            };
            if worn {
                // …and a dive already under way is told, exactly as a Vault equip is.
                st.gear_dirty.mark(&player_id);
            }
            Ok((
                StatusCode::OK,
                Json(serde_json::json!({
                    "bought": piece.name,
                    "gear_id": piece.gear_id,
                    "slot": piece.slot,
                    "class_key": piece.class_key,
                    "insurance": drop.insurance,
                    "stats": {
                        "atk": piece.atk_bonus,
                        "def": piece.def_bonus,
                        "spd": piece.spd_bonus,
                    },
                    "spent_chits": price,
                    "equipped_hero_slot": worn.then_some(req.hero_slot).flatten(),
                })),
            )
                .into_response())
        }
        Ok(false) => Err(ApiReject::new(
            StatusCode::CONFLICT,
            "conflict",
            format!("The Requisition wants {price} chits for that."),
        )),
        Err(e) => Err(ApiReject::internal(e)),
    }
}

#[derive(serde::Deserialize)]
struct SellReq {
    item_kind: String,
    #[serde(default = "one")]
    quantity: i32,
}

/// `POST /v1/vendors/broker/sell` — materials out, chits in, Mercantile XP earned.
/// Only *materials*: a potion or a Town Portal is refused, because a shop that buys
/// everything makes the Vault a pawn shop and the crafting economy pointless.
async fn broker_sell(
    State(st): State<ApiState>,
    headers: HeaderMap,
    Json(req): Json<SellReq>,
) -> Result<Response, ApiReject> {
    let player_id = authenticate(&st, &headers)?;
    if req.quantity <= 0 || req.quantity > 999 {
        return Err(ApiReject::validation("Quantity must be 1-999."));
    }
    let Some(def) = mat::material(&req.item_kind) else {
        return Err(ApiReject::new(
            StatusCode::BAD_REQUEST,
            "validation_error",
            "The Broker deals in crafting materials only.",
        ));
    };
    let level = skill_level(&st, player_id, "mercantile").await?;
    let unit = broker_price(&st, def, level);
    match st
        .db
        .sell_to_vendor(
            player_id,
            &req.item_kind,
            req.quantity,
            unit,
            "mercantile",
            st.balance.meld.mercantile_xp_per_sale,
        )
        .await
    {
        Ok(Some(paid)) => Ok((
            StatusCode::OK,
            Json(serde_json::json!({
                "sold": req.item_kind,
                "quantity": req.quantity,
                "unit_price": unit,
                "earned_chits": paid,
                "mercantile_level": level,
            })),
        )
            .into_response()),
        Ok(None) => Err(ApiReject::new(
            StatusCode::CONFLICT,
            "conflict",
            format!("The Vault does not hold {} {}.", req.quantity, req.item_kind),
        )),
        Err(e) => Err(ApiReject::internal(e)),
    }
}

/// The one NPC every new player needs: the Apothecary's shelf (EC-2). Lowest-tier
/// basics only — a heal, a Barrier, a Regen, and a way home — so a player who died
/// with nothing can walk back out equipped for chits alone.
fn apothecary_stock(st: &ApiState) -> Vec<serde_json::Value> {
    st.shop_prices
        .iter()
        .map(|(kind, price)| {
            let def = meld_proto::consumables::consumable(kind);
            serde_json::json!({
                "item_kind": kind,
                "name": def.map(|d| d.name).unwrap_or("Town Portal"),
                "description": def.map(|d| d.description).unwrap_or("Opens the way home."),
                "price_chits": price,
            })
        })
        .collect()
}

/// The shelf price of one unit, or `None` when the Apothecary does not stock it.
fn shelf_price(st: &ApiState, item_kind: &str) -> Option<i64> {
    st.shop_prices
        .iter()
        .find(|(k, _)| k == item_kind)
        .map(|(_, p)| *p)
}

/// `GET /v1/vendors/apothecary` — what the Apothecary has on the shelf today.
async fn vendor_stock(State(st): State<ApiState>, headers: HeaderMap) -> Result<Response, ApiReject> {
    authenticate(&st, &headers)?;
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "vendor": "apothecary",
            "name": "The Apothecary",
            "data": apothecary_stock(&st),
        })),
    )
        .into_response())
}

#[derive(serde::Deserialize)]
struct BuyReq {
    item_kind: String,
    #[serde(default = "one")]
    quantity: i32,
}

fn one() -> i32 {
    1
}

/// `POST /v1/vendors/apothecary/buy` — chits for goods, atomically.
async fn vendor_buy(
    State(st): State<ApiState>,
    headers: HeaderMap,
    Json(req): Json<BuyReq>,
) -> Result<Response, ApiReject> {
    let player_id = authenticate(&st, &headers)?;
    if req.quantity <= 0 || req.quantity > 99 {
        return Err(ApiReject::validation("Quantity must be 1-99."));
    }
    // Only what is actually on the shelf: the price table IS the stock list, so a
    // client cannot buy something the vendor does not sell by naming it.
    let Some(unit) = shelf_price(&st, &req.item_kind) else {
        return Err(ApiReject::new(
            StatusCode::NOT_FOUND,
            "not_found",
            "The Apothecary does not stock that.",
        ));
    };
    match st
        .db
        .buy_from_vendor(player_id, &req.item_kind, req.quantity, unit)
        .await
    {
        Ok(true) => Ok((
            StatusCode::OK,
            Json(serde_json::json!({
                "bought": req.item_kind,
                "quantity": req.quantity,
                "spent_chits": unit * req.quantity as i64,
            })),
        )
            .into_response()),
        Ok(false) => Err(ApiReject::new(
            StatusCode::CONFLICT,
            "conflict",
            "Not enough chits.",
        )),
        Err(e) => Err(ApiReject::internal(e)),
    }
}

fn skill_entries(skills: Vec<(String, i64)>, xp_per_level: i64) -> Vec<MeldSkillEntry> {
    let per = xp_per_level.max(1);
    skills
        .into_iter()
        .map(|(skill_kind, xp)| MeldSkillEntry {
            level: meld_balance::meld_skill_level(xp, per),
            xp,
            skill_kind,
        })
        .collect()
}

async fn vault(State(st): State<ApiState>, headers: HeaderMap) -> Result<Response, ApiReject> {
    let player_id = authenticate(&st, &headers)?;
    let (chits, items) = st.db.get_vault(player_id).await.map_err(ApiReject::internal)?;
    let pending = st
        .db
        .get_pending_backpack(player_id)
        .await
        .map_err(ApiReject::internal)?;
    let materials = items
        .into_iter()
        .map(|(item_kind, quantity)| VaultItemStack { item_kind, quantity })
        .collect();
    let pending = pending
        .into_iter()
        .map(|(item_kind, quantity)| VaultItemStack { item_kind, quantity })
        .collect();
    Ok((StatusCode::OK, Json(VaultSummary { chits, materials, pending })).into_response())
}

#[derive(serde::Deserialize)]
struct WithdrawRequest {
    quantity: i32,
}

/// Withdraw a material from the Vault (storage chest) into the caller's
/// pending-backpack queue, staged to seed their next run's Backpack.
async fn withdraw_material(
    State(st): State<ApiState>,
    headers: HeaderMap,
    Path(item_kind): Path<String>,
    Json(req): Json<WithdrawRequest>,
) -> Result<Response, ApiReject> {
    let player_id = authenticate(&st, &headers)?;
    if req.quantity <= 0 {
        return Err(ApiReject::new(StatusCode::BAD_REQUEST, "bad_request", "Invalid quantity."));
    }
    match st.db.withdraw_material(player_id, &item_kind, req.quantity).await {
        Ok(meld_db::WithdrawResult::Ok) => {
            Ok((StatusCode::OK, Json(serde_json::json!({ "withdrawn": req.quantity }))).into_response())
        }
        Ok(meld_db::WithdrawResult::InsufficientStock) => Err(ApiReject::new(
            StatusCode::CONFLICT,
            "conflict",
            "Not enough of that material in the Vault.",
        )),
        Err(e) => Err(ApiReject::internal(e)),
    }
}

fn gear_view(st: &ApiState, g: meld_db::GearRow) -> GearView {
    GearView {
        gear_id: g.gear_id.to_string(),
        name: g.name,
        slot: g.slot,
        class_key: g.class_key,
        // Stored rows keep the chest-colour words; the wire speaks the
        // player-facing tier so no client has to decode "red" (GR-6).
        insurance: meld_proto::enums::Insurance::from_wire(&g.insurance)
            .map(|i| i.wire().to_string())
            .unwrap_or(g.insurance),
        tier: g.tier,
        atk_bonus: g.atk_bonus,
        def_bonus: g.def_bonus,
        spd_bonus: g.spd_bonus,
        base_max_durability: g.base_max_durability,
        max_durability: g.max_durability,
        equipped_hero_slot: g.equipped_hero_slot,
        away: false,
        family: g.family,
        armor_weight: g.armor_weight,
        affixes: meld_proto::affixes::from_json(&g.affixes),
        unique_key: g.unique_key,
        set_key: g.set_key,
        reroll_cost: st.balance.forge.reroll_materials(g.tier),
        sale_chits: 0,
        parts: None,
    }
}

async fn vault_gear(State(st): State<ApiState>, headers: HeaderMap) -> Result<Response, ApiReject> {
    let player_id = authenticate(&st, &headers)?;
    // Self-heals accounts created before the starter kit existed (or that
    // otherwise ended up with a gap) — idempotent, so this is cheap once caught up.
    if let Err(e) = st.db.ensure_starter_gear(player_id, st.party_size_per_player).await {
        tracing::warn!("ensure_starter_gear failed for {player_id}: {e}");
    }
    let gear = if st.carried.starts_anew(&player_id) {
        Ok(meld_db::starting_kit(st.party_size_per_player))
    } else {
        st.db.get_gear(player_id).await
    };
    match gear {
        Ok(rows) => {
            let level = skill_level(&st, player_id, "mercantile").await?;
            let data = rows
                .into_iter()
                .map(|g| {
                    let away = g.equipped_hero_slot.is_none() && st.carried.left_behind(&player_id, &g.gear_id);
                    GearView { away, ..selling::quoted(&st, g, level) }
                })
                .collect();
            Ok((StatusCode::OK, Json(GearListResponse { data })).into_response())
        }
        Err(e) => Err(ApiReject::internal(e)),
    }
}

#[derive(serde::Deserialize)]
struct EquipRequest {
    hero_slot: i32,
}


/// `POST /v1/party/heroes/:slot/equip-best` — dress one hero from the SPARE gear.
///
/// Server-side on purpose. Every rule this needs already lives here — slot/family/weight
/// legality, the two-handed off-hand rule, "a broken piece cannot be worn" — and doing it in
/// the client would mean firing one equip call per slot and hoping they all land, which is
/// the same race that made saving a party look broken.
///
/// Deliberately narrow: it considers gear NOBODY is wearing (plus what this hero already has
/// on) and never strips a teammate, so a press is predictable and easy to undo. "Best" is the
/// class-weighted score in `[equip_best]`, because gear only carries atk/def/spd and a flat
/// sum would hand a Psyker a warhammer.
async fn equip_best(
    State(st): State<ApiState>,
    headers: HeaderMap,
    Path(slot): Path<i32>,
) -> Result<Response, ApiReject> {
    let player_id = authenticate(&st, &headers)?;
    if !(0..st.party_size_per_player).contains(&slot) {
        return Err(ApiReject::validation("No such hero slot."));
    }
    let (class_key, changed) = dress_best(&st.db, &st.balance, player_id, slot, st.carried.of(&player_id)).await?;
    if !changed.is_empty() {
        st.gear_dirty.mark(&player_id);
    }
    Ok((
        StatusCode::OK,
        Json(serde_json::json!({
            "data": { "hero_slot": slot, "class_key": class_key, "changed": changed }
        })),
    )
        .into_response())
}

/// Put the best spare gear in `player_id`'s Vault on hero `slot`: what class the hero is,
/// and each piece that changed. `within` keeps it to the gear a player in a delve has with them.
pub async fn dress_best(
    db: &meld_db::Db,
    balance: &meld_balance::Balance,
    player_id: Uuid,
    slot: i32,
    within: Option<std::sync::Arc<std::collections::HashSet<Uuid>>>,
) -> Result<(String, Vec<serde_json::Value>), ApiReject> {
    let classes = db.get_hero_classes(player_id).await.map_err(ApiReject::internal)?;
    let class_key = classes
        .get(slot as usize)
        .filter(|k| !k.is_empty())
        .cloned()
        .unwrap_or_else(|| DEFAULT_CLASS_KEY.to_string());
    let class = meld_proto::equipment::class_from_key(&class_key)
        .ok_or_else(|| ApiReject::validation("That hero has no class."))?;
    let weights = balance
        .equip_best
        .get(&class_key)
        .copied()
        .unwrap_or([1.0, 1.0, 1.0]);

    let gear = db.get_gear(player_id).await.map_err(ApiReject::internal)?;
    // Candidates: unworn, or already on THIS hero. Never a teammate's.
    let spare: Vec<&meld_db::GearRow> = gear
        .iter()
        .filter(|g| g.equipped_hero_slot.is_none() || g.equipped_hero_slot == Some(slot))
        .filter(|g| g.max_durability > 0 && within.as_ref().is_none_or(|with| with.contains(&g.gear_id)))
        .filter(|g| {
            meld_proto::equipment::can_wear(class, &g.slot, &g.class_key, &g.family, &g.armor_weight)
        })
        .collect();

    let score = |g: &meld_db::GearRow| {
        meld_proto::equipment::gear_score(g.atk_bonus, g.def_bonus, g.spd_bonus, g.tier, weights)
    };
    let mut picks: Vec<(&meld_db::GearRow, &str)> = Vec::new();
    for wear_slot in meld_proto::equipment::SLOTS {
        if let Some(best) = spare
            .iter()
            .filter(|g| g.slot == wear_slot)
            .max_by(|a, b| score(a).total_cmp(&score(b)))
        {
            picks.push((best, wear_slot));
        }
    }
    // A two-hander reserves the off-hand, so drop the off-hand pick rather than leaving the
    // equip call to refuse one of the two (GR-5).
    let two_handed = picks.iter().any(|(g, wear_slot)| {
        *wear_slot == "main_hand"
            && meld_proto::equipment::ItemFamily::from_wire(&g.family)
                .is_some_and(|f| f.reserves_off_hand())
    });
    if two_handed {
        picks.retain(|(_, wear_slot)| *wear_slot != "off_hand");
        // It comes off first, or the weapon is refused.
        for g in gear.iter().filter(|g| g.slot == "off_hand" && g.equipped_hero_slot == Some(slot)) {
            db.set_equipped(player_id, g.gear_id, None).await.map_err(ApiReject::internal)?;
        }
    }

    let mut changed = Vec::new();
    for (g, wear_slot) in &picks {
        if g.equipped_hero_slot == Some(slot) {
            continue; // already wearing the best thing available
        }
        match db.set_equipped(player_id, g.gear_id, Some(slot)).await {
            // Only `Ok` means it went on. `SlotOccupied`/`ClassLocked`/`Broken` all come
            // back as `Ok(variant)`, so matching the Result alone reported gear it had not
            // put on — a haul of changes the Vault would then contradict.
            Ok(meld_db::EquipResult::Ok) => changed.push(serde_json::json!({
                "slot": wear_slot,
                "gear_id": g.gear_id.to_string(),
                "name": g.name.clone(),
            })),
            // A refusal here is not fatal: take what did fit and report honestly.
            Ok(refused) => {
                tracing::warn!("equip-best could not wear {}: {refused:?}", g.gear_id)
            }
            Err(e) => tracing::warn!("equip-best could not wear {}: {e}", g.gear_id),
        }
    }
    Ok((class_key, changed))
}

async fn equip(
    State(st): State<ApiState>,
    headers: HeaderMap,
    Path(gear_id): Path<String>,
    Json(req): Json<EquipRequest>,
) -> Result<Response, ApiReject> {
    if !(0..st.party_size_per_player).contains(&req.hero_slot) {
        return Err(ApiReject::new(StatusCode::BAD_REQUEST, "bad_request", "Invalid hero_slot."));
    }
    set_equipped(st, headers, gear_id, Some(req.hero_slot)).await
}

async fn unequip(
    State(st): State<ApiState>,
    headers: HeaderMap,
    Path(gear_id): Path<String>,
) -> Result<Response, ApiReject> {
    set_equipped(st, headers, gear_id, None).await
}

async fn set_equipped(
    st: ApiState,
    headers: HeaderMap,
    gear_id: String,
    target: Option<i32>,
) -> Result<Response, ApiReject> {
    let player_id = authenticate(&st, &headers)?;
    let gid = Uuid::parse_str(&gear_id)
        .map_err(|_| ApiReject::new(StatusCode::NOT_FOUND, "not_found", "Unknown gear."))?;
    if target.is_some() && st.carried.left_behind(&player_id, &gid) {
        return Err(ApiReject::new(
            StatusCode::CONFLICT,
            "conflict",
            "That is in the Vault. The clerk on a shop floor can bring it down.",
        ));
    }
    match st.db.set_equipped(player_id, gid, target).await {
        Ok(EquipResult::Ok) => {
            // The dive already under way reads its bonuses from the loop's own copy, and
            // the loop only reloads when something tells it to. Without this the piece is
            // worn in Postgres and on the row, and on nobody.
            st.gear_dirty.mark(&player_id);
            Ok((
                StatusCode::OK,
                Json(serde_json::json!({ "equipped_hero_slot": target })),
            )
                .into_response())
        }
        Ok(EquipResult::NotFound) => Err(ApiReject::new(
            StatusCode::NOT_FOUND,
            "not_found",
            "Gear not owned by caller.",
        )),
        Ok(EquipResult::Broken) => Err(ApiReject::new(
            StatusCode::CONFLICT,
            "conflict",
            "Gear at 0 max durability cannot be equipped until repaired.",
        )),
        Ok(EquipResult::SlotOccupied) => Err(ApiReject::new(
            StatusCode::CONFLICT,
            "conflict",
            "Another item already occupies this slot; unequip it first.",
        )),
        // GR-5: say WHICH rule refused the equip, so the UI can explain it.
        Ok(EquipResult::ClassLocked(rule)) => {
            use meld_proto::equipment::Legality;
            let msg = match rule {
                Legality::ClassFamily => "This hero's class cannot wield that kind of weapon.",
                Legality::ClassWeight => "This hero's class cannot wear armor that heavy.",
                Legality::ClassExclusive => "That piece belongs to another class.",
                Legality::SlotMismatch => "That item does not go in this slot.",
                Legality::Ok => "Cannot equip.",
            };
            Err(ApiReject::new(StatusCode::CONFLICT, "conflict", msg))
        }
        Ok(EquipResult::TwoHandedConflict) => Err(ApiReject::new(
            StatusCode::CONFLICT,
            "conflict",
            "A two-handed weapon needs both hands; unequip the off-hand first.",
        )),
        Err(e) => Err(ApiReject::internal(e)),
    }
}

/// Resolve the Bearer session token to a player id, or 401.
fn authenticate(st: &ApiState, headers: &HeaderMap) -> Result<Uuid, ApiReject> {
    let auth = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .ok_or_else(ApiReject::unauthorized)?;
    let token = auth
        .strip_prefix("Bearer ")
        .ok_or_else(ApiReject::unauthorized)?;
    st.sessions
        .resolve(token)
        .ok_or_else(ApiReject::unauthorized)
}

/// Build the wire `Player` from a DB row + its meld skills. `explorer` is always
/// unlocked (auth-players.md).
fn to_player(row: PlayerRow, meld_skills: Vec<MeldSkillEntry>) -> Player {
    Player {
        player_id: row.player_id.to_string(),
        username: row.username,
        created_at: row.created_at.to_rfc3339(),
        active_title: row.active_title,
        class_unlocks: vec![CharacterClass::Explorer],
        meld_skills,
    }
}

/// The three skills at level 1 / 0 xp — for a just-registered/just-logged-in
/// account (fresh) without a DB round-trip.
fn default_skills() -> Vec<MeldSkillEntry> {
    ["forging", "mercantile", "alchemy"]
        .iter()
        .map(|k| MeldSkillEntry {
            skill_kind: k.to_string(),
            level: 1,
            xp: 0,
        })
        .collect()
}

/// An HTTP rejection that renders the canonical error envelope (CANON.md §I).
pub struct ApiReject {
    status: StatusCode,
    code: &'static str,
    message: String,
}

impl ApiReject {
    fn new(status: StatusCode, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status,
            code,
            message: message.into(),
        }
    }
    fn validation(msg: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, "validation_error", msg)
    }
    fn unauthorized() -> Self {
        Self::new(
            StatusCode::UNAUTHORIZED,
            "unauthorized",
            "Missing or invalid session token.",
        )
    }
    /// The account-enumeration-safe login failure (identical for both causes).
    fn unauthorized_login() -> Self {
        Self::new(
            StatusCode::UNAUTHORIZED,
            "unauthorized",
            "Invalid username or password.",
        )
    }
    fn name_taken(name: &str) -> Self {
        Self::new(StatusCode::CONFLICT, "conflict", format!("Username '{name}' is already taken."))
    }
    fn internal(err: impl std::fmt::Display) -> Self {
        // Log server-side; never leak details to the client.
        tracing::error!("internal error: {err}");
        Self::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "Internal server error.",
        )
    }
}

impl IntoResponse for ApiReject {
    fn into_response(self) -> Response {
        let body = ApiError {
            error: ApiErrorBody {
                code: self.code.to_string(),
                message: self.message,
                request_id: Uuid::now_v7().to_string(),
            },
        };
        (self.status, Json(body)).into_response()
    }
}

// The stores are Arc-wrapped internally; alias for the server's convenience.
pub type SharedTickets = Arc<Tickets>;

#[cfg(test)]
mod hunt_direction_tests {
    use super::*;

    #[test]
    fn every_posted_hunt_says_which_delve_and_depth() {
        let b = meld_balance::Balance::load_default().unwrap();
        let open = b.release.world_mode_open;
        for def in meld_proto::hunts::HUNTS.iter().filter(|h| h.posted(open)) {
            let line = where_to_look(&b, def);
            println!("{}: {line}", def.key);
            assert!(line.contains("Underfold") || line.contains("Sunken Garden"), "{}: {line}", def.key);
            assert!(!line.contains("no depth"), "{}: {line}", def.key);
        }
    }

    /// DG-106: what the page says about a creature is what the fight does.
    #[test]
    fn a_beast_says_what_hurts_it_and_how_it_winds_up() {
        use meld_proto::enums::DamageType::{Earth, Fire, Lightning, Poison, Slash, Water};
        let ooze = beast("verdant_ooze".into(), 4);
        assert!(ooze.hurt_by.contains(&Fire) && ooze.shrugs_off.contains(&Earth) && ooze.shrugs_off.contains(&Slash));
        assert_eq!((ooze.healed_by, ooze.killed, ooze.boss), (vec![Poison], 4, false));
        assert!(!ooze.winds_up.is_empty() && !ooze.lives_in.is_empty());
        let boss = beast("ironmaw".into(), 1);
        assert!(boss.boss && boss.hurt_by.contains(&Water) && boss.winds_up.is_empty());
        assert_eq!(boss.immune_to, vec![Lightning]);
    }

    #[test]
    fn depths_read_as_words() {
        assert_eq!(depth_words(&[3]), "depth 3");
        assert_eq!(depth_words(&[2, 3, 4]), "depths 2-4");
        assert_eq!(depth_words(&[2, 4, 6]), "depths 2, 4 or 6");
    }
}

#[cfg(test)]
mod saved_kit_tests {
    use super::*;

    fn piece(slot: &str, family: &str, atk_bonus: i32) -> meld_db::LootedGear {
        meld_db::LootedGear {
            gear_id: Uuid::now_v7(),
            name: format!("{slot} {family}"),
            slot: slot.into(),
            class_key: String::new(),
            insurance: meld_proto::Insurance::Insured,
            tier: 1,
            base_max_durability: 100,
            max_durability: 100,
            damage_modifiers: "{}".into(),
            affixes: "[]".into(),
            atk_bonus,
            def_bonus: 0,
            spd_bonus: 0,
            family: family.into(),
            armor_weight: String::new(),
            unique_key: String::new(),
            set_key: String::new(),
        }
    }

    async fn worn(db: &meld_db::Db, id: Uuid) -> std::collections::BTreeSet<Uuid> {
        let all = db.get_gear(id).await.unwrap();
        all.into_iter().filter(|g| g.equipped_hero_slot == Some(0)).map(|g| g.gear_id).collect()
    }

    async fn hero(kit: &[meld_db::LootedGear]) -> (meld_db::Db, Uuid) {
        let db = meld_db::Db::connect("memory://kits", 4).await.unwrap();
        let id = db.register("wren", &Uuid::new_v4().to_string()).await.unwrap().player_id;
        db.set_hero_class(id, 0, "explorer").await.unwrap();
        db.insert_looted_gear(id, kit).await.unwrap();
        (db, id)
    }

    async fn put_on(db: &meld_db::Db, id: Uuid, kit: Vec<(i32, Uuid)>) {
        let (kit, off) = loadout_order(&db.get_gear(id).await.unwrap(), kit);
        for g in off {
            db.set_equipped(id, g, None).await.unwrap();
        }
        for (slot, g) in kit {
            assert_eq!(db.set_equipped(id, g, Some(slot)).await.unwrap(), meld_db::EquipResult::Ok);
        }
    }

    #[tokio::test]
    async fn a_saved_kit_goes_back_on_whatever_is_worn_now() {
        let [sword, shield, spear] = [piece("main_hand", "sword", 1), piece("off_hand", "shield", 0), piece("main_hand", "spear", 9)];
        let charms: Vec<_> = (0..4).map(|n| piece("accessory", "", n)).collect();
        let all: Vec<_> = [&sword, &shield, &spear].into_iter().chain(&charms).cloned().collect();
        let (db, id) = hero(&all).await;
        let one_handed: Vec<_> = [&shield, &sword, &charms[0], &charms[1]].iter().map(|g| (0, g.gear_id)).collect();
        let two_handed: Vec<_> = [&charms[2], &charms[3], &spear].iter().map(|g| (0, g.gear_id)).collect();
        for kit in [&one_handed, &two_handed, &one_handed] {
            put_on(&db, id, kit.clone()).await;
            let wearing = worn(&db, id).await;
            assert!(kit.iter().all(|(_, g)| wearing.contains(g)));
        }
    }

    #[tokio::test]
    async fn equip_best_takes_up_a_two_handed_weapon_over_a_sword_and_shield() {
        let [sword, shield, spear] = [piece("main_hand", "sword", 1), piece("off_hand", "shield", 0), piece("main_hand", "spear", 90)];
        let (db, id) = hero(&[sword.clone(), shield.clone(), spear.clone()]).await;
        put_on(&db, id, vec![(0, sword.gear_id), (0, shield.gear_id)]).await;
        let balance = meld_balance::Balance::load_default().unwrap();
        assert!(dress_best(&db, &balance, id, 0, None).await.is_ok());
        let wearing = worn(&db, id).await;
        assert!(wearing.contains(&spear.gear_id) && !wearing.contains(&shield.gear_id));
    }
}
