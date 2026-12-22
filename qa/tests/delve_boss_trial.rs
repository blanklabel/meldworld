//! FS-4 over the wire, including a second player joining mid-trial.
//! Requires Postgres (`MELD_DATABASE_URL`; `qa/scripts/local_pg.sh` provides it).

use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::net::TcpListener;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;

async fn start_server() -> String {
    let db_url = std::env::var("MELD_DATABASE_URL")
        .expect("set MELD_DATABASE_URL (see qa/scripts/local_pg.sh)");
    let config = meld_server::Config {
        bind_addr: "127.0.0.1:0".to_string(),
        database_url: db_url,
        balance: Arc::new(meld_balance::Balance::load_default().unwrap()),
    };
    let built = meld_server::build(&config).await.expect("server builds");
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, built.router).await.unwrap();
    });
    format!("{addr}")
}

type Ws =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

struct Bot {
    ws: Ws,
    seq: u32,
}

impl Bot {
    async fn arrive(addr: &str) -> Self {
        let client = reqwest::Client::new();
        let name = format!("trial_{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
        let body = json!({ "username": name, "password": "correct-horse-battery" });
        let post = |path: &str| client.post(format!("http://{addr}/v1/auth/{path}")).json(&body).send();
        assert_eq!(post("register").await.unwrap().status(), 201);
        let login: Value = post("login").await.unwrap().json().await.unwrap();
        let (ws, _) = connect_async(format!("ws://{addr}/v1/realtime")).await.unwrap();
        let mut bot = Bot { ws, seq: 1 };
        bot.send("session.authenticate", json!({ "ticket": login["realtime_ticket"], "resume": null })).await;
        bot.until("session.authenticated", |_| true).await;
        bot
    }

    async fn send(&mut self, msg_type: &str, payload: Value) {
        let env = json!({ "type": msg_type, "seq": self.seq, "ts": 0u64, "payload": payload });
        self.seq += 1;
        self.ws.send(Message::Text(env.to_string())).await.unwrap();
    }

    async fn until(&mut self, what: &str, want: impl Fn(&Value) -> bool) -> Value {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
        loop {
            let msg = tokio::time::timeout_at(deadline, self.ws.next())
                .await
                .unwrap_or_else(|_| panic!("never saw {what}"))
                .expect("closed")
                .expect("ws error");
            let Message::Text(t) = msg else { continue };
            let v: Value = serde_json::from_str(&t).unwrap();
            assert_ne!(v["type"], json!("session.error"), "refused: {v}");
            if v["type"] == json!(what) && want(&v["payload"]) {
                return v["payload"].clone();
            }
        }
    }
}

fn boss_wears(started: &Value, token: &str) -> bool {
    let foes = started["enemies"].as_array().expect("enemies");
    foes.iter()
        .flat_map(|e| e["statuses"].as_array().into_iter().flatten())
        .any(|s| s.as_str().is_some_and(|s| s.starts_with(token)))
}

#[tokio::test]
async fn a_player_who_joins_a_boss_fight_is_told_its_open_trial() {
    std::env::set_var("MELD_SEED", "424242");
    std::env::set_var("MELD_DELVE_SEED", "7");
    std::env::set_var("MELD_DELVE_FLOOR", "d2:boss");
    std::env::set_var("MELD_START_LEVEL", "40");
    std::env::set_var("MELD_DELVE", "underfold");
    let addr = start_server().await;
    let (mut host, mut guest) = (Bot::arrive(&addr).await, Bot::arrive(&addr).await);

    let party = json!(["phoenix_guard", "explorer", "explorer", "explorer"]);
    host.send("lobby.create", json!({ "party": party, "dungeon_mode": true })).await;
    let code = host.until("lobby.state", |_| true).await["code"].clone();
    guest.send("lobby.join", json!({ "code": code, "party": party })).await;
    guest.until("lobby.state", |_| true).await;
    host.send("lobby.ready", json!({ "ready": true })).await;
    guest.send("lobby.ready", json!({ "ready": true })).await;
    host.until("lobby.state", |s| {
        let m = s["members"].as_array().unwrap();
        m.len() == 2 && m.iter().all(|m| m["ready"] == json!(true))
    })
    .await;
    host.send("lobby.start", json!({})).await;
    guest.until("run.started", |_| true).await;
    host.until("run.started", |_| true).await;

    // The boss waits a moment before it is met; the guest steps back so the fight is the host's.
    for input_seq in 1..=3 {
        guest.send(
            "movement.move_intent",
            json!({ "input_seq": input_seq, "move_dir": { "x": -1.0, "y": 0.0 }, "client_pos": { "x": 0.0, "y": 0.0 } }),
        )
        .await;
    }
    let opening = host.until("battle.started", |_| true).await;
    assert!(!boss_wears(&opening, "trial:"), "a trial at the bell");
    host.until("battle.gauge_update", |g| {
        let on = g["combatants"].as_array().unwrap();
        on.iter().any(|c| c["statuses"].to_string().contains("\"trial:"))
    })
    .await;

    guest.send("run.join_battle", json!({})).await;
    let joined = guest.until("battle.started", |_| true).await;
    assert!(boss_wears(&joined, "trial:"), "{joined}");
    assert!(boss_wears(&joined, "trial_secs:"), "{joined}");
    let said = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let Some(Ok(Message::Text(t))) = guest.ws.next().await else { panic!("closed") };
            let v: Value = serde_json::from_str(&t).unwrap();
            let opened = v["type"] == json!("battle.telegraph_started") || t.contains("trial_opened");
            if opened {
                return v["payload"]["callout_text"].as_str().unwrap_or_default().to_string();
            }
        }
    })
    .await
    .expect("the line it opened with");
    assert!(!said.is_empty());
}
