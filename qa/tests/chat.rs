//! Requires Postgres: set `MELD_DATABASE_URL` (see qa/scripts/local_pg.sh).

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio_tungstenite::tungstenite::Message;

type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

struct Player {
    ws: Ws,
    seq: u32,
    name: String,
}

const PASSWORD: &str = "correct-horse-battery";

async fn start_server() -> String {
    let config = meld_server::Config {
        bind_addr: "127.0.0.1:0".to_string(),
        database_url: std::env::var("MELD_DATABASE_URL").expect("set MELD_DATABASE_URL"),
        balance: std::sync::Arc::new(meld_balance::Balance::load_default().unwrap()),
    };
    let built = meld_server::build(&config).await.expect("server builds");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    tokio::spawn(async move { axum::serve(listener, built.router).await.unwrap() });
    addr
}

impl Player {
    async fn register(addr: &str, tag: &str) -> Self {
        let name = format!("{tag}_{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
        let body = json!({ "username": name, "password": PASSWORD });
        let made = reqwest::Client::new().post(format!("http://{addr}/v1/auth/register")).json(&body).send().await;
        assert_eq!(made.unwrap().status(), 201);
        Self::login(addr, name).await
    }

    async fn login(addr: &str, name: String) -> Self {
        let body = json!({ "username": name, "password": PASSWORD });
        let v: Value = reqwest::Client::new()
            .post(format!("http://{addr}/v1/auth/login"))
            .json(&body)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let (ws, _) = tokio_tungstenite::connect_async(format!("ws://{addr}/v1/realtime")).await.unwrap();
        let mut p = Player { ws, seq: 1, name };
        p.send("session.authenticate", json!({ "ticket": v["realtime_ticket"], "resume": null })).await;
        p
    }

    async fn send(&mut self, t: &str, payload: Value) {
        let env = json!({ "type": t, "seq": self.seq, "ts": 0u64, "payload": payload });
        self.seq += 1;
        self.ws.send(Message::Text(env.to_string())).await.unwrap();
    }

    async fn next(&mut self, t: &str) -> Value {
        let wait = async {
            loop {
                if let Message::Text(m) = self.ws.next().await.expect("closed").expect("ws") {
                    let v: Value = serde_json::from_str(&m).unwrap();
                    if v["type"] == t {
                        return v["payload"].clone();
                    }
                }
            }
        };
        tokio::time::timeout(Duration::from_secs(10), wait).await.unwrap_or_else(|_| panic!("no {t}"))
    }
}

#[tokio::test]
async fn a_block_outlives_the_connection_it_was_made_on() {
    let addr = start_server().await;
    let mut anna = Player::register(&addr, "anna").await;
    let mut bert = Player::register(&addr, "bert").await;
    assert_eq!(anna.next("chat.blocked").await["names"], json!([]));
    bert.next("chat.blocked").await;

    let whisper = |to: &str, text: &str| json!({ "text": text, "channel": "whisper", "to": to });
    let (to_anna, to_bert) = (anna.name.clone(), bert.name.clone());
    bert.send("chat.say", whisper(&to_anna, "hello")).await;
    let line = anna.next("chat.line").await;
    assert_eq!((&line["text"], &line["username"]), (&json!("hello"), &json!(to_bert)));

    anna.send("chat.block", json!({ "username": to_bert, "blocked": true })).await;
    assert_eq!(anna.next("chat.blocked").await["names"], json!([to_bert]));
    tokio::time::sleep(Duration::from_millis(300)).await;
    drop(anna);
    let mut anna = Player::login(&addr, to_anna.clone()).await;
    assert_eq!(anna.next("chat.blocked").await["names"], json!([to_bert]), "the block was forgotten");

    bert.send("chat.say", whisper(&to_anna, "still there?")).await;
    assert_eq!(bert.next("chat.line").await["text"], "hello");
    assert_eq!(bert.next("chat.line").await["text"], "still there?");
    anna.send("chat.say", whisper(&to_bert, "last")).await;
    assert_eq!(anna.next("chat.line").await["text"], "last", "a blocked player was heard");
}
