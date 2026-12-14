//! DG-12 end-to-end: a bot asks for a dungeon-mode dive (what the Last City's Long Stair
//! district sends), lands inside a delve with no env var, walks back out the door, and is
//! extracted home rather than dropped on the overworld.
//!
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
    let mut balance = meld_balance::Balance::load_default().unwrap();
    balance.battle.party_size_per_player = 1;
    // No fights: the bot only walks to the door and back.
    balance.world.touch_radius_tiles = -1.0;
    balance.worldgen.delve_fight_reach = -1;
    let balance = Arc::new(balance);
    let config = meld_server::Config {
        bind_addr: "127.0.0.1:0".to_string(),
        database_url: db_url,
        balance,
    };
    let built = meld_server::build(&config).await.expect("server builds");
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, built.router).await.unwrap();
    });
    format!("{addr}")
}

async fn http_login(addr: &str, username: &str) -> (String, String) {
    let client = reqwest::Client::new();
    let base = format!("http://{addr}");
    let body = json!({ "username": username, "password": "correct-horse-battery" });
    let reg = client.post(format!("{base}/v1/auth/register")).json(&body).send().await.unwrap();
    assert_eq!(reg.status(), 201);
    let login = client.post(format!("{base}/v1/auth/login")).json(&body).send().await.unwrap();
    assert_eq!(login.status(), 200);
    let v: Value = login.json().await.unwrap();
    (
        v["realtime_ticket"].as_str().unwrap().to_string(),
        v["player"]["player_id"].as_str().unwrap().to_string(),
    )
}

type Ws =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

struct Bot {
    ws: Ws,
    seq: u32,
    input_seq: u32,
}

impl Bot {
    async fn connect(addr: &str, ticket: &str) -> Self {
        let (ws, _) = connect_async(format!("ws://{addr}/v1/realtime")).await.unwrap();
        let mut bot = Bot { ws, seq: 1, input_seq: 0 };
        bot.send("session.authenticate", json!({ "ticket": ticket, "resume": null })).await;
        bot.recv_type("session.authenticated").await;
        bot
    }

    async fn send(&mut self, msg_type: &str, payload: Value) {
        let env = json!({ "type": msg_type, "seq": self.seq, "ts": 0u64, "payload": payload });
        self.seq += 1;
        self.ws.send(Message::Text(env.to_string())).await.unwrap();
    }

    async fn recv_type(&mut self, msg_type: &str) -> Value {
        loop {
            let msg = tokio::time::timeout(Duration::from_secs(10), self.ws.next())
                .await
                .expect("timed out")
                .expect("closed")
                .expect("ws error");
            if let Message::Text(t) = msg {
                let v: Value = serde_json::from_str(&t).unwrap();
                if v["type"] == json!(msg_type) {
                    return v;
                }
            }
        }
    }

    async fn move_dir(&mut self, x: f64, y: f64) {
        self.input_seq += 1;
        self.send(
            "movement.move_intent",
            json!({ "input_seq": self.input_seq, "move_dir": { "x": x, "y": y }, "client_pos": { "x": 0.0, "y": 0.0 } }),
        )
        .await;
    }
}

#[tokio::test]
async fn a_dungeon_mode_dive_starts_in_a_delve_and_its_way_out_goes_home() {
    let addr = start_server().await;
    let name = format!("dmode_{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
    let (ticket, _pid) = http_login(&addr, &name).await;
    let mut bot = Bot::connect(&addr, &ticket).await;
    bot.send("run.enter_maze", json!({ "dungeon_mode": true })).await;
    let scene = bot.recv_type("world.dungeon_scene").await;
    assert_eq!(scene["payload"]["active"], json!(true), "the dive starts inside a dungeon");
    assert_eq!(scene["payload"]["delve"], json!(true), "and it is a delve");
    assert_eq!(scene["payload"]["floor"], json!(0));

    // Step off the door and back onto it, whichever way the passage runs.
    let mut ticker = tokio::time::interval(Duration::from_millis(100));
    let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
    let dirs = [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)];
    let mut step = 0usize;
    loop {
        assert!(tokio::time::Instant::now() < deadline, "never came home through the door");
        tokio::select! {
            _ = ticker.tick() => {
                let (dx, dy) = dirs[(step / 16) % dirs.len()];
                let back = step % 16 >= 6;
                bot.move_dir(if back { -dx } else { dx }, if back { -dy } else { dy }).await;
                step += 1;
            }
            msg = bot.ws.next() => {
                let Some(Ok(Message::Text(txt))) = msg else { panic!("socket closed") };
                let v: Value = serde_json::from_str(&txt).unwrap();
                if v["type"] == json!("run.member_result") {
                    assert_eq!(v["payload"]["result"], json!("extracted"), "leaving a delve is going home");
                    return;
                }
            }
        }
    }
}
