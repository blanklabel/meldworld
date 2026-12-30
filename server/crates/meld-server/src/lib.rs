//! `meld-server` — the WS gateway + authoritative game loop + HTTP mount.
//! [`build`] wires everything into an axum router and the game loop; the binary
//! and the QA integration tests both build on it.

pub(crate) mod building;
pub mod config;
pub mod game;
pub mod gateway;
pub mod prof;
mod watch;

use axum::routing::get;
use axum::Router;
use meld_api::{ApiState, Carried, Dirty, Sessions, Tickets, WorldBoard};
use meld_db::Db;
use tower_http::cors::CorsLayer;

pub use config::Config;

/// A fully-wired server: the HTTP + realtime router, plus the DB handle (so
/// callers/tests can run migrations or inspect state).
pub struct Built {
    pub router: Router,
    pub db: Db,
}

/// The Apothecary's shelf, in display order: a heal, a Barrier, a Regen, a cure for dread,
/// and a way home — what a player who died with nothing needs. The way home is stocked
/// only once world mode opens: no delve takes a Town Portal.
pub(crate) const APOTHECARY_SHELF: &[&str] =
    &["bloom_salve", "bulwark_tonic", "mending_draught", "clarity_draught", "town_portal"];

/// Connect the DB, spawn the game loop, and assemble the combined router
/// (`/v1/*` HTTP API + `/v1/realtime` WebSocket).
pub async fn build(config: &Config) -> Result<Built, String> {
    let balance = config.balance.clone();
    let db = Db::connect(&config.database_url, balance.auth.bcrypt_cost)
        .await
        .map_err(|e| format!("db connect: {e}"))?;
    db.migrate().await.map_err(|e| format!("migrate: {e}"))?;
    if balance.worldgen.delve_conditions_on {
        db.credit_who_beat_the_deep_delve().await.map_err(|e| format!("conditions: {e}"))?;
    }

    let tickets = Tickets::new(balance.session.realtime_ticket_ttl_ms);
    let sessions = Sessions::new();
    // SC-9 — the loop publishes its occupancy here and `GET /v1/worlds` reads it. Built
    // before both so the same handle reaches the API state and the game loop; a snapshot
    // rather than a query, because the loop must never wait on an HTTP request.
    let worlds = WorldBoard::new();
    // …and the note HTTP leaves for the loop when a Vault equip moves what a hero is
    // wearing. The opposite direction to `worlds` above, built here for the same reason:
    // one handle has to reach both the API state and the game loop.
    let gear_dirty = Dirty::new();
    let guild_dirty = Dirty::new();
    let carried = Carried::default();

    // HTTP API (auth, players/me, healthz).
    let api = meld_api::router(ApiState {
        db: db.clone(),
        tickets: tickets.clone(),
        sessions: sessions.clone(),
        session_ttl_secs: balance.auth.session_token_ttl_secs,
        meld_xp_per_level: balance.meld.xp_per_level,
        meld_forging_xp: balance.meld.forging_xp_per_craft,
        party_size_per_player: balance.battle.party_size_per_player as i32,
        balance: balance.clone(),
        shop_prices: APOTHECARY_SHELF
            .iter()
            .filter(|k| balance.release.world_mode_open || **k != "town_portal")
            .filter_map(|k| balance.consumable.price(k).map(|p| ((*k).to_string(), p)))
            .collect(),
        worlds: worlds.clone(),
        gear_dirty: gear_dirty.clone(),
        carried: carried.clone(),
        guild_dirty: guild_dirty.clone(),
    });

    // Realtime gateway.
    let game = game::spawn(balance.clone(), db.clone(), worlds, gear_dirty, guild_dirty, carried);
    let gateway_state = gateway::GatewayState {
        db: db.clone(),
        tickets,
        game,
        heartbeat_interval_ms: balance.session.heartbeat_interval_ms,
        moves_per_sec: balance.world.overworld_sim_hz as f64,
        move_burst: balance.world.move_burst,
        grace_window_ms: balance.session.grace_window_ms,
        auth_timeout_ms: balance.session.auth_timeout_ms.max(0) as u64,
    };
    let realtime = Router::new()
        .route("/v1/realtime", get(gateway::realtime_handler))
        .with_state(gateway_state);

    // Permissive CORS on the HTTP API only, so a browser client on another
    // origin can call it. The WS route is left bare — CORS middleware corrupts
    // the 101 upgrade, and cross-origin WebSockets aren't CORS-governed anyway.
    let router = realtime.merge(api.layer(CorsLayer::permissive()));

    Ok(Built { router, db })
}

/// Build and serve until the process is killed.
pub async fn serve(config: Config) -> Result<(), String> {
    serve_reporting(config, |addr| {
        tracing::info!("meldworld server listening on {addr}");
    })
    .await
}

/// Like [`serve`], but reports the **actually-bound** socket address through
/// `on_bound` just before it starts serving. Bind to a `…:0` port and this hands
/// back the OS-chosen port — which is how the self-contained, in-process client
/// build (the `embedded-server` feature) learns where to point itself without a
/// fixed port that could collide.
pub async fn serve_reporting(
    config: Config,
    on_bound: impl FnOnce(std::net::SocketAddr),
) -> Result<(), String> {
    let built = build(&config).await?;
    let listener = tokio::net::TcpListener::bind(&config.bind_addr)
        .await
        .map_err(|e| format!("bind {}: {e}", config.bind_addr))?;
    let addr = listener
        .local_addr()
        .map_err(|e| format!("local_addr: {e}"))?;
    on_bound(addr);
    axum::serve(listener, built.router)
        .await
        .map_err(|e| format!("serve: {e}"))
}
