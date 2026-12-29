//! TX-6: a hero's tactic is kept with the account, so signing in again gets it back. Requires
//! Postgres: set `MELD_DATABASE_URL`.

use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::net::TcpListener;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;

async fn start_server() -> String {
    let db_url = std::env::var("MELD_DATABASE_URL").expect("set MELD_DATABASE_URL (see qa/scripts/local_pg.sh)");
    let config = meld_server::Config {
        bind_addr: "127.0.0.1:0".to_string(),
        database_url: db_url,
        balance: Arc::new(meld_balance::Balance::load_default().unwrap()),
    };
    let built = meld_server::build(&config).await.expect("server builds");
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, built.router).await.unwrap() });
    addr.to_string()
}

/// Sign in, hear what was kept, and leave `set` behind.
async fn visit(addr: &str, account: &Value, set: Option<Value>) -> Value {
    let login = reqwest::Client::new().post(format!("http://{addr}/v1/auth/login")).json(account).send().await.unwrap();
    let login: Value = login.json().await.unwrap();
    let (mut ws, _) = connect_async(format!("ws://{addr}/v1/realtime")).await.unwrap();
    let hello = json!({ "type": "session.authenticate", "seq": 1, "ts": 0, "payload": { "ticket": login["realtime_ticket"], "resume": null } });
    ws.send(Message::Text(hello.to_string())).await.unwrap();
    let kept = tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            let Some(Ok(Message::Text(t))) = ws.next().await else { continue };
            let v: Value = serde_json::from_str(&t).unwrap();
            if v["type"] == "tactics.kept" {
                return v["payload"]["tactics"].clone();
            }
        }
    })
    .await
    .expect("never told what was kept");
    if let Some(tactics) = set {
        let msg = json!({ "type": "tactics.set", "seq": 2, "ts": 0, "payload": { "tactics": tactics } });
        ws.send(Message::Text(msg.to_string())).await.unwrap();
        tokio::time::sleep(Duration::from_millis(800)).await;
    }
    ws.close(None).await.ok();
    kept
}

#[tokio::test]
async fn tactics_are_back_after_signing_in_again() {
    let addr = start_server().await;
    let name = format!("tk_{}", &uuid::Uuid::new_v4().simple().to_string()[..10]);
    let account = json!({ "username": name, "password": meld_qa::password() });
    let made = reqwest::Client::new().post(format!("http://{addr}/v1/auth/register")).json(&account).send().await.unwrap();
    assert_eq!(made.status(), 201);
    let want = json!({ "heroes": ["careful", null, "all_out", "steady"] });
    assert_eq!(visit(&addr, &account, Some(want.clone())).await, json!({ "heroes": [null, null, null, null] }));
    // Another server on the same database, so nothing is remembered but what was saved.
    assert_eq!(visit(&start_server().await, &account, None).await, want);
}
