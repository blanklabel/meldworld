//! Delve board conformance (AD-6): the personal-best and ordering rules on Postgres, and
//! the shape of `GET /v1/leaderboards/delves`.
//!
//! The bots cannot clear a delve floor, so rows are written through `meld-db`, the same
//! call the game loop's writer makes; the loop's side is covered in `delve_tests`.
//!
//! Requires Postgres: set `MELD_DATABASE_URL` (see qa/scripts/local_pg.sh).

use std::sync::Arc;

use meld_db::{Db, DelveBoard, DelvePosting};
use serde_json::{json, Value};
use tokio::net::TcpListener;
use uuid::Uuid;

fn db_url() -> String {
    std::env::var("MELD_DATABASE_URL").expect("set MELD_DATABASE_URL (see qa/scripts/local_pg.sh)")
}

async fn start_server() -> String {
    let balance = Arc::new(meld_balance::Balance::load_default().unwrap());
    let config = meld_server::Config {
        bind_addr: "127.0.0.1:0".to_string(),
        database_url: db_url(),
        balance,
    };
    let built = meld_server::build(&config).await.expect("server builds");
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, built.router).await.unwrap();
    });
    format!("http://{addr}")
}

/// (player_id, username, session_token) of a fresh account.
async fn account(http: &reqwest::Client, base: &str) -> (Uuid, String, String) {
    let username = format!("db_{}", &Uuid::new_v4().simple().to_string()[..10]);
    let body = json!({ "username": username, "password": "correct-horse-battery" });
    let res = http.post(format!("{base}/v1/auth/register")).json(&body).send().await.unwrap();
    assert_eq!(res.status(), 201);
    let login: Value = http
        .post(format!("{base}/v1/auth/login"))
        .json(&body)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let id = Uuid::parse_str(login["player"]["player_id"].as_str().unwrap()).unwrap();
    (id, username, login["session_token"].as_str().unwrap().to_string())
}

fn posting(depth: i32, ticks: i64, group_size: i32) -> DelvePosting {
    DelvePosting { depth, ticks, group_size, classes: vec!["explorer".into(), "keeper".into()] }
}

#[tokio::test]
async fn delve_boards_keep_personal_bests_in_order_and_serve_them() {
    let base = start_server().await;
    let http = reqwest::Client::new();
    let db = Db::connect(&db_url(), 4).await.unwrap();
    let season = meld_db::current_season();
    let (a, _, a_token) = account(&http, &base).await;
    let (b, b_name, _) = account(&http, &base).await;
    let (c, _, _) = account(&http, &base).await;

    // A delve of this test's own, so the shared database's other rows are not in the way.
    let delve = format!("qa-{}", Uuid::new_v4().simple());
    let post = |pid, p: DelvePosting, last| {
        let (db, delve) = (&db, delve.clone());
        async move { db.record_delve_floor(pid, season, &delve, &p, last).await.unwrap() }
    };
    assert_eq!(post(a, posting(3, 900, 1), false).await, (true, false));
    assert_eq!(post(a, posting(2, 10, 1), false).await, (false, false), "shallower");
    assert_eq!(post(a, posting(3, 900, 1), false).await, (false, false), "equal");
    assert_eq!(post(a, posting(3, 950, 1), false).await, (false, false), "slower");
    assert_eq!(post(a, posting(3, 800, 2), false).await, (true, false), "quicker");
    assert_eq!(post(b, posting(5, 5000, 1), true).await, (true, true));
    assert_eq!(post(b, posting(5, 6000, 1), true).await, (false, false));
    assert_eq!(post(c, posting(3, 800, 1), false).await, (true, false), "ties a, later");
    assert_eq!(post(c, posting(5, 4000, 1), true).await, (true, true));

    let deepest = db.delve_board(season, &delve, DelveBoard::Deepest, 10).await.unwrap();
    let order: Vec<_> = deepest.iter().map(|r| r.player_id).collect();
    assert_eq!(order, [c, b, a], "depth, then time");
    assert_eq!(deepest[2].posting, posting(3, 800, 2));
    let fastest = db.delve_board(season, &delve, DelveBoard::Fastest, 10).await.unwrap();
    assert_eq!(fastest.iter().map(|r| r.player_id).collect::<Vec<_>>(), [c, b]);
    let (row, rank) =
        db.delve_placement(season, &delve, DelveBoard::Deepest, a).await.unwrap().unwrap();
    assert_eq!((rank, row.posting.ticks), (3, 800));
    assert!(db.delve_placement(season, &delve, DelveBoard::Fastest, a).await.unwrap().is_none());

    // The same depth and time: whoever got there first stays ahead.
    let tie = format!("qa-{}", Uuid::new_v4().simple());
    for pid in [b, a] {
        db.record_delve_floor(pid, season, &tie, &posting(2, 100, 1), false).await.unwrap();
    }
    let rows = db.delve_board(season, &tie, DelveBoard::Deepest, 10).await.unwrap();
    assert_eq!(rows.iter().map(|r| r.player_id).collect::<Vec<_>>(), [b, a]);

    // Over HTTP, on a real delve. Other rows share this board, so read the standings.
    db.record_delve_floor(a, season, "underfold", &posting(2, 250, 2), false).await.unwrap();
    db.record_delve_floor(b, season, "underfold", &posting(9, 7000, 1), true).await.unwrap();
    let url = format!("{base}/v1/leaderboards/delves");
    let mine: Value =
        http.get(&url).bearer_auth(&a_token).send().await.unwrap().json().await.unwrap();
    assert_eq!(mine["season"].as_i64(), Some(season as i64));
    assert_eq!(mine["world_mode_open"], json!(false));
    let names: Vec<_> =
        mine["delves"].as_array().unwrap().iter().map(|d| d["delve"].as_str().unwrap()).collect();
    let all = meld_proto::delves::DELVES.iter().chain([&meld_proto::delves::BELOW]);
    assert_eq!(names, all.map(|d| d.key).collect::<Vec<_>>());
    let under = &mine["delves"][1];
    let you = &under["deepest"]["you"];
    assert!(you["rank"].as_i64().unwrap() >= 1, "{you}");
    assert_eq!(you["depth"], 2);
    assert_eq!(you["ticks"], 250);
    let tick_ms = meld_balance::Balance::load_default().unwrap().battle.tick_ms as i64;
    assert_eq!(you["time_ms"].as_i64(), Some(250 * tick_ms));
    assert_eq!(you["group_size"], 2);
    assert_eq!(you["classes"], json!(["explorer", "keeper"]));
    assert!(under["fastest"]["you"].is_null(), "{under}");
    assert!(under["fastest"]["entries"].as_array().unwrap().iter().all(|e| e["username"].is_string()));
    assert!(!under["fastest"]["entries"].as_array().unwrap().is_empty(), "{b_name} finished it");

    // Public: no session, no standing.
    let public: Value = http.get(&url).send().await.unwrap().json().await.unwrap();
    assert!(public["delves"][1]["deepest"]["you"].is_null());
}
