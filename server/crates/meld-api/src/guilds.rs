//! `/v1/guilds`: SOC-2. The rules are `meld_db::guilds`; this says who is asking and leaves word
//! for the running game of everybody it touched.

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use meld_db::DbError;
use meld_proto::guilds::{Act, Found, Registry};
use uuid::Uuid;

use super::{authenticate, ApiReject, ApiState};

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
    let guilds = st.db.list_guilds().await.map_err(reject)?;
    let tune = &st.balance.guild;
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
    let done = st.db.act_on_guild((id, &name), guild, &act, st.balance.guild.max_members).await.map_err(reject)?;
    for p in &done.touched {
        st.guild_dirty.mark(p);
    }
    Ok(StatusCode::NO_CONTENT.into_response())
}
