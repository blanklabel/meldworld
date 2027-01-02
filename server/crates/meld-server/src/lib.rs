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
use meld_api::{ApiState, Carried, Dirty, Door, Sessions, Tickets, WorldBoard};
use meld_db::Db;
use tower_http::cors::CorsLayer;

pub use config::Config;

/// A fully-wired server: the HTTP + realtime router, plus the DB handle (so
/// callers/tests can run migrations or inspect state).
pub struct Built {
    pub router: Router,
    pub db: Db,
    saves: Saves,
}

/// The game loop and the task that saves what it hands out.
struct Saves {
    game: game::GameHandle,
    writer: tokio::task::JoinHandle<()>,
}

impl Saves {
    /// Stop the game and wait until everything it has queued is in the database. Runs in
    /// progress are not ended, so nobody pays for a restart as if they had died.
    async fn finish(self) {
        self.game.send(game::ServerEvent::Stop).await;
        if tokio::time::timeout(STOP_WITHIN, self.writer).await.is_err() {
            tracing::error!("stopped before everything was saved");
        }
    }
}

/// Docker kills a container this long after asking it to stop, less a margin
/// (`stop_grace_period` in host/compose.yml).
const STOP_WITHIN: std::time::Duration = std::time::Duration::from_secs(25);

/// The Apothecary's shelf, in display order: a heal, a Barrier, a Regen, a cure for dread,
/// and a way home — what a player who died with nothing needs. The way home is stocked
/// only once world mode opens: no delve takes a Town Portal.
pub(crate) const APOTHECARY_SHELF: &[&str] =
    &["bloom_salve", "bulwark_tonic", "mending_draught", "clarity_draught", "town_portal"];

/// Connect the DB, spawn the game loop, and assemble the combined router
/// (`/v1/*` HTTP API + `/v1/realtime` WebSocket).
pub async fn build(config: &Config) -> Result<Built, String> {
    build_behind(config, Door::from_env(&config.balance.auth)).await
}

async fn build_behind(config: &Config, door: Door) -> Result<Built, String> {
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
        door,
    });

    // Realtime gateway.
    let (game, writer) = game::spawn(balance.clone(), db.clone(), worlds, gear_dirty, guild_dirty, carried);
    let saves = Saves { game: game.clone(), writer };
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

    Ok(Built { router, db, saves })
}

/// Build and serve until the process is asked to stop, then save what is left.
pub async fn serve(config: Config) -> Result<(), String> {
    serve_until(
        config,
        |addr| tracing::info!("meldworld server listening on {addr}"),
        asked_to_stop(),
    )
    .await
}

/// Like [`serve`], but reports the **actually-bound** socket address through
/// `on_bound` just before it starts serving. Bind to a `…:0` port and this hands
/// back the OS-chosen port — which is how the self-contained, in-process client
/// build (the `embedded-server` feature) learns where to point itself without a
/// fixed port that could collide. It leaves the process's signals alone, since the
/// game window owns them.
pub async fn serve_reporting(
    config: Config,
    on_bound: impl FnOnce(std::net::SocketAddr),
) -> Result<(), String> {
    serve_until(config, on_bound, std::future::pending()).await
}

async fn serve_until(
    config: Config,
    on_bound: impl FnOnce(std::net::SocketAddr),
    stop: impl std::future::Future<Output = ()>,
) -> Result<(), String> {
    let built = build(&config).await?;
    let listener = tokio::net::TcpListener::bind(&config.bind_addr)
        .await
        .map_err(|e| format!("bind {}: {e}", config.bind_addr))?;
    let addr = listener
        .local_addr()
        .map_err(|e| format!("local_addr: {e}"))?;
    on_bound(addr);
    let router = built.router;
    tokio::select! {
        served = async { axum::serve(listener, router).await } => served.map_err(|e| format!("serve: {e}")),
        () = stop => {
            tracing::info!("stopping: saving what is left");
            built.saves.finish().await;
            tracing::info!("stopped");
            Ok(())
        }
    }
}

/// Ctrl-C, or the SIGTERM a host sends when it stops a server.
async fn asked_to_stop() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        if let Ok(mut term) = signal(SignalKind::terminate()) {
            tokio::select! {
                _ = term.recv() => {}
                _ = tokio::signal::ctrl_c() => {}
            }
            return;
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn stopping_the_server_ends_the_game_and_its_saves() {
        let config = Config {
            bind_addr: "127.0.0.1:0".into(),
            database_url: "memory://stop".into(),
            balance: std::sync::Arc::new(meld_balance::Balance::load_default().unwrap()),
        };
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        let serving = tokio::spawn(serve_until(config, |_| {}, async move {
            let _ = stopped.await;
        }));
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        assert!(!serving.is_finished());
        stop.send(()).unwrap();
        let ended = tokio::time::timeout(std::time::Duration::from_secs(5), serving).await;
        assert_eq!(ended.expect("it stops promptly").unwrap(), Ok(()));
    }

    fn quick() -> meld_balance::Balance {
        let mut balance = meld_balance::Balance::load_default().unwrap();
        balance.auth.bcrypt_cost = 4;
        balance
    }

    async fn public(balance: meld_balance::Balance, takes_new_accounts: bool) -> Router {
        let door = Door::watched(&balance.auth, takes_new_accounts);
        let config = Config {
            bind_addr: "127.0.0.1:0".into(),
            database_url: "memory://door".into(),
            balance: std::sync::Arc::new(balance),
        };
        build_behind(&config, door).await.unwrap().router
    }

    /// The status, and what the login screen shows.
    async fn ask(to: &Router, what: &str, name: &str, password: &str, headers: &[(&str, &str)]) -> (u16, String) {
        use tower::ServiceExt as _;
        let body = serde_json::json!({ "username": name, "password": password }).to_string();
        let mut request = axum::http::Request::post(format!("/v1/auth/{what}")).header("content-type", "application/json");
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let reply = to.clone().oneshot(request.body(axum::body::Body::from(body)).unwrap()).await.unwrap();
        let status = reply.status().as_u16();
        let body = axum::body::to_bytes(reply.into_body(), 1 << 20).await.unwrap();
        let body: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
        (status, body["error"]["message"].as_str().unwrap_or_default().to_string())
    }

    fn password() -> String {
        uuid::Uuid::new_v4().to_string()
    }

    const HERE: (&str, &str) = ("x-forwarded-for", "203.0.113.7");
    const ELSEWHERE: (&str, &str) = ("x-forwarded-for", "203.0.113.8");

    #[tokio::test]
    async fn one_address_makes_only_so_many_accounts() {
        let balance = quick();
        let most = balance.auth.new_accounts_per_address;
        let server = public(balance, true).await;
        let right = password();
        for n in 0..most {
            assert_eq!(ask(&server, "register", &format!("ember_{n}"), &right, &[HERE]).await.0, 201);
            assert_eq!(ask(&server, "register", "ember_0", &right, &[HERE]).await.0, 409, "coming back is not a new account");
        }
        let (status, words) = ask(&server, "register", "one_more", &right, &[HERE]).await;
        assert_eq!((status, words.as_str()), (429, "Too many new accounts from here today. Try again tomorrow."));
        let forged = ("x-forwarded-for", "198.51.100.1, 203.0.113.7");
        assert_eq!(ask(&server, "register", "one_more", &right, &[forged]).await.0, 429);
        assert_eq!(ask(&server, "register", "ember_0", &right, &[HERE]).await.0, 409, "who has an account can still sign in");
        assert_eq!(ask(&server, "register", "one_more", &right, &[ELSEWHERE]).await.0, 201);
    }

    #[tokio::test]
    async fn one_address_guesses_only_so_many_passwords_even_all_at_once() {
        let balance = quick();
        let most = balance.auth.wrong_passwords_per_address;
        let server = public(balance, true).await;
        let (right, wrong) = (password(), password());
        ask(&server, "register", "ember", &right, &[ELSEWHERE]).await;
        for _ in 0..most + 1 {
            assert_eq!(ask(&server, "login", "ember", &right, &[HERE]).await.0, 200, "a right password is not a guess");
        }
        let tries = (0..most * 2).map(|_| ask(&server, "login", "ember", &wrong, &[HERE]));
        let answers = futures_util::future::join_all(tries).await;
        assert_eq!(answers.iter().filter(|a| a.0 == 401).count(), most);
        assert_eq!(answers.iter().filter(|a| a.0 == 429).count(), most);
        assert_eq!(ask(&server, "login", "ember", &right, &[HERE]).await.1, "Too many wrong passwords. Wait a few minutes.");
        assert_eq!(ask(&server, "login", "ember", &right, &[ELSEWHERE]).await.0, 200);
    }

    #[tokio::test]
    async fn closing_sign_up_turns_away_only_new_names() {
        let server = public(quick(), false).await;
        let right = password();
        let (status, words) = ask(&server, "register", "ember", &right, &[HERE]).await;
        assert_eq!((status, words.as_str()), (403, "This server is not taking new accounts."));
    }

    #[tokio::test]
    async fn a_game_the_server_cannot_play_with_is_told_so() {
        let server = public(quick(), true).await;
        let right = password();
        let (older, same, newer) =
            [meld_proto::PROTOCOL - 1, meld_proto::PROTOCOL, meld_proto::PROTOCOL + 1].map(|n| n.to_string()).into();
        for what in ["register", "login"] {
            let old = ask(&server, what, "ember", &right, &[HERE, (meld_proto::PROTOCOL_HEADER, &older)]).await;
            assert_eq!(old, (426, "This game is too old for the server. Download the new one.".into()));
            let new = ask(&server, what, "ember", &right, &[HERE, (meld_proto::PROTOCOL_HEADER, &newer)]).await;
            assert_eq!(new, (426, "This game is newer than the server. Try again later.".into()));
        }
        assert_eq!(ask(&server, "register", "ember", &right, &[HERE, (meld_proto::PROTOCOL_HEADER, &same)]).await.0, 201);
    }
}
