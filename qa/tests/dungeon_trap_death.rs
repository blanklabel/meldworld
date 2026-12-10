//! DG-3b (3/n) trap damage + death-in-dungeon: a bot descends, walks onto an armed
//! trap, and DIES — the run ends exactly like an overworld death (`run.member_result`
//! `result: "died"`, backpack forfeited). Trap damage is forced lethal here
//! (`dungeon_trap_damage` cranked) so one step kills, making death deterministic.
//! Requires Postgres.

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
    balance.worldgen.dungeon_spawn_chance = 1.0;
    // This test is about what happens INSIDE a dungeon, not where doors are allowed
    // to be, so it opts out of the hub exclusion that keeps them off the doorstep.
    balance.worldgen.dungeon_min_distance = 0.0;
    balance.worldgen.dungeon_trap_damage = 99999; // one step is lethal
    // No fights. The bot only walks: a creature on the road would kill it before the trap
    // could, and the test would be measuring the wrong death.
    balance.world.touch_radius_tiles = -1.0;
    // No side trails. A door anchors on one whenever there is one, and the bot walks only
    // the clear path, so without this it passes the door and never gets in.
    balance.worldgen.web_trails_per_area = 0.0;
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

async fn send(ws: &mut Ws, t: &str, p: Value, seq: &mut u32) {
    let env = json!({ "type": t, "seq": *seq, "ts": 0u64, "payload": p });
    *seq += 1;
    ws.send(Message::Text(env.to_string())).await.unwrap();
}

#[tokio::test]
async fn stepping_on_a_dungeon_trap_kills_the_run() {
    std::env::set_var("MELD_BIOME", "forest");
    // Pin the world so the walk to a door is reproducible.
    std::env::set_var("MELD_SEED", "1");
    // …and pin the DUNGEON, which is what actually decides whether marching east meets a
    // trap. Seed-pinning alone was never enough: the forest pool holds two authored floors
    // and the entrance rolls between them, so this passed only on the seeds that happened to
    // draw the barrow, and a content change quietly flipped seed 1 to the other one.
    //
    // The two floors open in deliberately opposite ways, which is the whole trap here:
    //
    //   guardia_forest  `#>......................#`   clear run east to the far wall
    //   verdant_barrow  `#>.t.a.X.k..........s#`      thorns two cells in, dead ahead
    //
    // `guardia_forest` is the TUTORIAL's dungeon (hand-placed in `place_entrance`, picked
    // because it is the one forest floor whose gate needs a single body), so its entry row
    // is clear on purpose — a guided first descent must not kill you two steps in. Drawing
    // it here meant the bot marched into the east wall and sat there until the 90s deadline.
    //
    // The barrow's own gate wants three bodies, which is why the tutorial cannot use it and
    // why that does not matter here: this run dies on FLOOR 0, long before the co-op plates
    // on floor 1.
    //
    // The subject is that a SPRUNG trap kills the run, not that a blind march finds one, so
    // the floor is content rather than a roll. Re-pinning the seed would only have held
    // until the next dungeon joined the pool.
    std::env::set_var("MELD_DUNGEON", "verdant_barrow");
    let addr = start_server().await;
    let (ticket, pid) =
        http_login(&addr, &format!("tbot_{}", &uuid::Uuid::new_v4().simple().to_string()[..8])).await;
    let (mut ws, _) = connect_async(format!("ws://{addr}/v1/realtime")).await.unwrap();

    let mut seq = 1u32;
    let mut input_seq = 0u32;
    send(&mut ws, "session.authenticate", json!({ "ticket": ticket, "resume": null }), &mut seq).await;
    // wait for authed
    loop {
        if let Some(Ok(Message::Text(t))) = ws.next().await {
            if serde_json::from_str::<Value>(&t).unwrap()["type"] == json!("session.authenticated") {
                break;
            }
        }
    }
    send(&mut ws, "run.enter_maze", json!({}), &mut seq).await;

    let mut my = (0.0f64, 0.0f64);
    let mut path: Vec<(f64, f64)> = Vec::new();
    let mut k = 1usize;
    let mut entrance: Option<(String, f64, f64)> = None;
    let mut entered = false;
    let mut ticker = tokio::time::interval(Duration::from_millis(100));
    let deadline = tokio::time::Instant::now() + Duration::from_secs(90);

    loop {
        assert!(tokio::time::Instant::now() < deadline, "never died to the trap (entered={entered})");
        tokio::select! {
            _ = ticker.tick() => {
                input_seq += 1;
                let (dx, dy) = if entered {
                    (1.0, 0.0) // once inside, march east across the trap corridor
                } else if let Some((id, ex, ey)) = &entrance {
                    let (dx, dy) = (ex - my.0, ey - my.1);
                    let d = (dx*dx + dy*dy).sqrt();
                    if d < 1.8 { send(&mut ws, "run.enter_dungeon", json!({"entity_id": id}), &mut seq).await; }
                    (dx / d.max(1e-6), dy / d.max(1e-6))
                } else if k < path.len() {
                    let (wx, wy) = path[k];
                    let (dx, dy) = (wx - my.0, wy - my.1);
                    let d = (dx*dx + dy*dy).sqrt();
                    if d < 1.5 { k += 1; }
                    (dx / d.max(1e-6), dy / d.max(1e-6))
                } else { (1.0, 0.0) };
                send(&mut ws, "movement.move_intent", json!({"input_seq": input_seq, "move_dir": {"x": dx, "y": dy}, "client_pos": {"x": 0.0, "y": 0.0}}), &mut seq).await;
            }
            msg = ws.next() => {
                let Some(Ok(Message::Text(txt))) = msg else { panic!("socket closed") };
                let v: Value = serde_json::from_str(&txt).unwrap();
                match v["type"].as_str().unwrap_or("") {
                    "run.member_result" => {
                        assert_eq!(v["payload"]["result"], json!("died"), "trap should kill the run");
                        return; // died as expected
                    }
                    "run.started" => {
                        if let Some(pts) = v["payload"]["path"].as_array() {
                            path = pts.iter().map(|p| (p["x"].as_f64().unwrap_or(0.0), p["y"].as_f64().unwrap_or(0.0))).collect();
                        }
                    }
                    "world.snapshot" => {
                        let empty = vec![];
                        for e in v["payload"]["entities"].as_array().unwrap_or(&empty) {
                            let state = e["avatar_state"].as_str().unwrap_or("");
                            let (ex, ey) = (e["position"]["x"].as_f64().unwrap_or(0.0), e["position"]["y"].as_f64().unwrap_or(0.0));
                            if e["entity_id"].as_str() == Some(pid.as_str()) { my = (ex, ey); }
                            // Only a door within reach: steering at a far one cuts through the trees.
                            if state.starts_with("entrance:") && (ex - my.0).hypot(ey - my.1) < 1.8 { entrance = Some((e["entity_id"].as_str().unwrap().to_string(), ex, ey)); }
                            if state.starts_with("obstacle:dungeon_wall") { entered = true; }
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}
