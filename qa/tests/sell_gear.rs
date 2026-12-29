use std::sync::Arc;

use serde_json::{json, Value};
use tokio::net::TcpListener;

async fn start_server() -> String {
    let database_url = std::env::var("MELD_DATABASE_URL").expect("set MELD_DATABASE_URL (see qa/scripts/local_pg.sh)");
    let balance = Arc::new(meld_balance::Balance::load_default().unwrap());
    let config = meld_server::Config { bind_addr: "127.0.0.1:0".to_string(), database_url, balance };
    let built = meld_server::build(&config).await.expect("server builds");
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, built.router).await.unwrap() });
    format!("http://{addr}/v1")
}

struct Player {
    http: reqwest::Client,
    base: String,
    token: String,
}

impl Player {
    async fn new(base: &str) -> Self {
        let http = reqwest::Client::new();
        let username = format!("sg_{}", &uuid::Uuid::new_v4().simple().to_string()[..10]);
        let body = json!({ "username": username, "password": meld_qa::password() });
        assert_eq!(http.post(format!("{base}/auth/register")).json(&body).send().await.unwrap().status(), 201);
        let login = http.post(format!("{base}/auth/login")).json(&body).send().await.unwrap();
        let login: Value = login.json().await.unwrap();
        Self { http, base: base.into(), token: login["session_token"].as_str().unwrap().into() }
    }

    async fn get(&self, path: &str) -> Value {
        let res = self.http.get(format!("{}/{path}", self.base)).bearer_auth(&self.token).send().await.unwrap();
        assert_eq!(res.status(), 200, "GET {path}");
        res.json().await.unwrap()
    }

    async fn post(&self, path: &str, body: Value) -> (u16, Value) {
        let req = self.http.post(format!("{}/{path}", self.base)).bearer_auth(&self.token);
        let res = req.json(&body).send().await.unwrap();
        (res.status().as_u16(), res.json().await.unwrap_or(Value::Null))
    }

    async fn piece(&self, id: &str) -> Option<Value> {
        let gear = self.get("vault/gear").await;
        gear["data"].as_array().unwrap().iter().find(|g| g["gear_id"] == id).cloned()
    }

    async fn chits(&self) -> i64 {
        self.get("vault").await["chits"].as_i64().unwrap()
    }
}

#[tokio::test]
async fn gear_sells_and_breaks_down_once_and_never_off_somebody_s_back() {
    let base = start_server().await;
    let p = Player::new(&base).await;
    let me = p.get("players/me").await;
    let id = uuid::Uuid::parse_str(me["player_id"].as_str().unwrap()).unwrap();
    let db = meld_db::Db::connect(&std::env::var("MELD_DATABASE_URL").unwrap(), 4).await.unwrap();
    db.bank_extraction(id, &[], 1_000).await.unwrap();

    let buy = |slot: &'static str, wear: Option<i32>| {
        let p = &p;
        async move {
            let body = json!({ "slot": slot, "class_key": "explorer", "hero_slot": wear });
            let (status, bought) = p.post("vendors/requisition/buy", body).await;
            assert_eq!(status, 200, "{bought}");
            bought["gear_id"].as_str().unwrap().to_string()
        }
    };
    let [worn, sold, stripped] = [buy("head", Some(0)).await, buy("chest", None).await, buy("legs", None).await];

    for how in ["sell", "break-down"] {
        let (status, said) = p.post(&format!("vault/gear/{worn}/{how}"), json!({})).await;
        assert_eq!(status, 409, "{how}: {said}");
        assert!(said["error"]["message"].as_str().unwrap().contains("Take it off"), "{said}");
    }
    assert!(p.piece(&worn).await.is_some());

    let stranger = Player::new(&base).await;
    assert_eq!(stranger.post(&format!("vault/gear/{sold}/sell"), json!({})).await.0, 404);

    let quoted = p.piece(&sold).await.unwrap()["sale_chits"].as_i64().unwrap();
    let before = p.chits().await;
    let (status, said) = p.post(&format!("vault/gear/{sold}/sell"), json!({})).await;
    assert_eq!((status, said["earned_chits"].as_i64()), (200, Some(quoted)), "{said}");
    assert_eq!(p.chits().await, before + quoted);
    assert_eq!(p.post(&format!("vault/gear/{sold}/sell"), json!({})).await.0, 404, "sold twice");

    let parts = p.piece(&stripped).await.unwrap()["parts"].clone();
    let (status, said) = p.post(&format!("vault/gear/{stripped}/break-down"), json!({})).await;
    assert_eq!((status, &said["parts"]), (200, &parts), "{said}");
    let vault = p.get("vault").await;
    let held = vault["materials"].as_array().unwrap().iter().find(|m| m["item_kind"] == parts["item_kind"]);
    assert_eq!(held.unwrap()["quantity"], parts["quantity"], "{vault}");
    assert_eq!(p.chits().await, before + quoted, "breaking down pays no chits");

    let gear = p.get("vault/gear").await;
    let kit = gear["data"].as_array().unwrap().iter().find(|g| g["name"] == "Novice Cap" && g["equipped_hero_slot"].is_null());
    let kit = kit.expect("the cap it took off");
    assert_eq!((&kit["sale_chits"], &kit["parts"]), (&json!(0), &Value::Null));
    let cap = kit["gear_id"].as_str().unwrap();
    assert_eq!(p.post(&format!("vault/gear/{cap}/break-down"), json!({})).await.0, 409);
    assert_eq!(p.post(&format!("vault/gear/{cap}/sell"), json!({})).await.0, 200);
    assert!(p.piece(cap).await.is_none());
}
