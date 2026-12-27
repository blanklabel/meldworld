//! `/v1/guilds`: SOC-2. The rules are `meld_db::guilds`; this says who is asking and leaves word
//! for the running game of everybody it touched.

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use meld_db::guild_bounties::Terms;
use meld_db::guild_stores::Limits;
use meld_db::DbError;
use meld_proto::guilds::{Act, Deal, Found, Ladder, Move, Rank, Registry, Share, Stores};
use uuid::Uuid;

use super::{authenticate, gear_view, ApiReject, ApiState};

pub fn ladder(tune: &meld_balance::Guild) -> Ladder {
    Ladder {
        step: tune.level_step,
        top: tune.max_level,
        members: tune.max_members,
        members_per_level: tune.members_per_level,
        places: tune.storage_places,
        places_per_level: tune.places_per_level,
    }
}

fn reject(e: DbError) -> ApiReject {
    match e {
        DbError::Refused(why) => ApiReject::new(StatusCode::CONFLICT, "conflict", why),
        e => ApiReject::internal(e),
    }
}

async fn caller(st: &ApiState, headers: &HeaderMap) -> Result<(Uuid, String), ApiReject> {
    let id = authenticate(st, headers)?;
    let row = st.db.get_player(id).await.map_err(ApiReject::internal)?;
    row.map(|r| (id, r.username)).ok_or_else(ApiReject::unauthorized)
}

pub(super) async fn registry(State(st): State<ApiState>, headers: HeaderMap) -> Result<Response, ApiReject> {
    authenticate(&st, &headers)?;
    let tune = &st.balance.guild;
    let guilds = st.db.list_guilds(&ladder(tune)).await.map_err(reject)?;
    Ok(Json(Registry { guilds, founding_cost: tune.founding_cost, max_members: tune.max_members }).into_response())
}

pub(super) async fn found(
    State(st): State<ApiState>,
    headers: HeaderMap,
    Json(req): Json<Found>,
) -> Result<Response, ApiReject> {
    let (id, name) = caller(&st, &headers).await?;
    let cost = st.balance.guild.founding_cost;
    let guild = st.db.found_guild((id, &name), &req.name, &req.tag, cost).await.map_err(reject)?;
    st.guild_dirty.mark(&id);
    Ok((StatusCode::CREATED, Json(serde_json::json!({ "id": guild.id }))).into_response())
}

pub(super) async fn act(
    State(st): State<ApiState>,
    headers: HeaderMap,
    Path(guild): Path<Uuid>,
    Json(act): Json<Act>,
) -> Result<Response, ApiReject> {
    let (id, name) = caller(&st, &headers).await?;
    let done = st.db.act_on_guild((id, &name), guild, &act, &ladder(&st.balance.guild)).await;
    st.guild_dirty.mark(&id);
    let done = done.map_err(reject)?;
    for p in &done.touched {
        st.guild_dirty.mark(p);
    }
    Ok(StatusCode::NO_CONTENT.into_response())
}

impl ApiState {
    /// What a rank may take out of a guild's storage in a day; `None` for no limit.
    fn guild_share(&self, rank: Rank) -> Option<Share> {
        let tune = &self.balance.guild;
        match rank {
            Rank::Leader => None,
            Rank::Officer => Some(Share { chits: tune.officer_chits_per_day, items: tune.officer_items_per_day }),
            Rank::Member => Some(Share { chits: tune.member_chits_per_day, items: tune.member_items_per_day }),
            Rank::Recruit => Some(Share::default()),
        }
    }
}

pub(super) async fn stores(
    State(st): State<ApiState>,
    headers: HeaderMap,
    Path(guild): Path<Uuid>,
) -> Result<Response, ApiReject> {
    let me = authenticate(&st, &headers)?;
    let limits = Limits { ladder: ladder(&st.balance.guild), share: &|r| st.guild_share(r) };
    let held = st.db.guild_stores(me, guild, &limits).await.map_err(reject)?;
    let log = st.db.guild_ledger(me, guild, None).await.map_err(reject)?;
    Ok(Json(Stores {
        chits: held.chits,
        items: held.items,
        gear: held.gear.into_iter().map(|g| gear_view(&st, g)).collect(),
        places: held.places,
        left: held.left,
        log,
    })
    .into_response())
}

pub(super) async fn move_goods(
    State(st): State<ApiState>,
    headers: HeaderMap,
    Path(guild): Path<Uuid>,
    Json(what): Json<Move>,
) -> Result<Response, ApiReject> {
    let (id, name) = caller(&st, &headers).await?;
    let limits = Limits { ladder: ladder(&st.balance.guild), share: &|r| st.guild_share(r) };
    st.db.move_goods((id, &name), guild, &what, &limits).await.map_err(reject)?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

pub(super) async fn deal(
    State(st): State<ApiState>,
    headers: HeaderMap,
    Path(guild): Path<Uuid>,
    Json(what): Json<Deal>,
) -> Result<Response, ApiReject> {
    let (id, name) = caller(&st, &headers).await?;
    let tune = &st.balance.guild;
    let limits = Limits { ladder: ladder(tune), share: &|r| st.guild_share(r) };
    let terms = Terms { at_once: tune.bounties_at_once, days: tune.bounty_days };
    let done = st.db.deal((id, &name), guild, &what, &limits, &terms).await;
    st.guild_dirty.mark(&id);
    done.map_err(reject)?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

#[derive(serde::Deserialize)]
pub(super) struct Older {
    before: Option<Uuid>,
}

pub(super) async fn ledger(
    State(st): State<ApiState>,
    headers: HeaderMap,
    Path(guild): Path<Uuid>,
    Query(q): Query<Older>,
) -> Result<Response, ApiReject> {
    let me = authenticate(&st, &headers)?;
    Ok(Json(st.db.guild_ledger(me, guild, q.before).await.map_err(reject)?).into_response())
}
