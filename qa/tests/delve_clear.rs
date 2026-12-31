//! Requires Postgres: set `MELD_DATABASE_URL` (see qa/scripts/local_pg.sh).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::net::TcpListener;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;

#[derive(Clone, Copy, PartialEq)]
enum Ending {
    WalkOut,
    Die,
}

/// Beside a boss whose floor is the one to clear.
struct Dive {
    delve: &'static str,
    /// Paid for clearing that floor.
    hunt: &'static str,
    depth: i64,
    seed: &'static str,
    level: &'static str,
}

impl Ending {
    fn dive(self) -> Dive {
        match self {
            // The garden's only way home is the inn under floor 3 (DG-130).
            Ending::WalkOut => {
                Dive { delve: "sunken_garden", hunt: "past_the_briar", depth: 3, seed: "4242", level: "80" }
            }
            // Nobody dies in the garden before its last fight (DG-180). This seed has a pack near
            // the top of the floor under the boss.
            Ending::Die => {
                Dive { delve: "underfold", hunt: "the_long_way_down", depth: 6, seed: "2", level: "150" }
            }
        }
    }
}

/// Where a dive starts is read from the environment, which both tests share.
static ONE_AT_A_TIME: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn start_server(ending: Ending) -> String {
    let dive = ending.dive();
    let db_url = std::env::var("MELD_DATABASE_URL")
        .expect("set MELD_DATABASE_URL (see qa/scripts/local_pg.sh)");
    for (k, v) in [
        ("MELD_SEED", "4242"),
        ("MELD_DELVE_SEED", dive.seed),
        ("MELD_DELVE_FLOOR", &format!("d{}:boss", dive.depth)),
        ("MELD_START_LEVEL", dive.level),
    ] {
        std::env::set_var(k, v);
    }
    // A new account is sent down the garden with one hero. Only a dive under test skips it.
    for (k, v) in [("MELD_DELVE", dive.delve), ("MELD_PARTY", "explorer")] {
        match ending {
            Ending::WalkOut => std::env::remove_var(k),
            Ending::Die => std::env::set_var(k, v),
        }
    }
    let balance = Arc::new(meld_balance::Balance::load_default().unwrap());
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

async fn get(http: &reqwest::Client, url: &str, token: &str) -> Value {
    let res = http.get(url).bearer_auth(token).send().await.unwrap();
    assert_eq!(res.status(), 200, "GET {url}");
    res.json().await.unwrap()
}

fn hunt_row(board: &Value, hunt: &str) -> Value {
    board["data"].as_array().unwrap().iter().find(|r| r["key"] == hunt).cloned().unwrap()
}

#[derive(Default)]
struct View {
    me: (f64, f64),
    /// entity id → (avatar_state, x, y), for the floor's latest snapshot.
    seen: HashMap<String, (String, f64, f64)>,
}

impl View {
    fn nearest(&self, id_prefix: &str) -> Option<(f64, f64)> {
        let d = |p: &(f64, f64)| (p.0 - self.me.0).hypot(p.1 - self.me.1);
        self.seen
            .iter()
            .filter(|(id, _)| id.starts_with(id_prefix))
            .map(|(_, (_, x, y))| (*x, *y))
            .min_by(|a, b| d(a).total_cmp(&d(b)))
    }
}

async fn play(ending: Ending) {
    let _alone = ONE_AT_A_TIME.lock().await;
    let Dive { delve, hunt, depth, .. } = ending.dive();
    let addr = start_server(ending).await;
    let base = format!("http://{addr}");
    let http = reqwest::Client::new();
    let username = format!("dc_{}", &uuid::Uuid::new_v4().simple().to_string()[..10]);
    let body = json!({ "username": username, "password": meld_qa::password() });
    let reg = http.post(format!("{base}/v1/auth/register")).json(&body).send().await.unwrap();
    assert_eq!(reg.status(), 201);
    let login: Value = http
        .post(format!("{base}/v1/auth/login"))
        .json(&body)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let token = login["session_token"].as_str().unwrap().to_string();
    let ticket = login["realtime_ticket"].as_str().unwrap().to_string();
    let pid = login["player"]["player_id"].as_str().unwrap().to_string();

    let taken = http
        .post(format!("{base}/v1/hunts/{hunt}/accept"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    assert_eq!(taken.status(), 200);
    let before = hunt_row(&get(&http, &format!("{base}/v1/hunts"), &token).await, hunt);
    assert_eq!(before["progress"], json!(0));

    let (mut ws, _) = connect_async(format!("ws://{addr}/v1/realtime")).await.unwrap();
    let mut seq = 0u32;
    let mut input_seq = 0u32;
    macro_rules! send {
        ($t:expr, $p:expr) => {{
            seq += 1;
            let env = json!({ "type": $t, "seq": seq, "ts": 0u64, "payload": $p });
            ws.send(Message::Text(env.to_string())).await.unwrap();
        }};
    }
    send!("session.authenticate", json!({ "ticket": ticket, "resume": null }));

    let mut view = View::default();
    let mut in_delve = false;
    let mut battle = String::new();
    let mut mine: Vec<String> = Vec::new();
    let mut foes: Vec<String> = Vec::new();
    let mut down: HashSet<String> = HashSet::new();
    let mut floor = 1;
    let mut boss_beaten = false;
    let mut cleared = false;
    let mut result: Option<Value> = None;

    let mut ticker = tokio::time::interval(Duration::from_millis(100));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let patience = Duration::from_secs(150);
    let mut deadline = tokio::time::Instant::now() + patience;

    while result.is_none() {
        assert!(
            tokio::time::Instant::now() < deadline,
            "stuck: floor={floor} boss_beaten={boss_beaten} cleared={cleared} battle={battle:?} at {:?}, sees {:?}",
            view.me,
            view.seen.iter().filter(|(k, _)| !k.starts_with("dwall-")).collect::<Vec<_>>()
        );
        tokio::select! {
            _ = ticker.tick(), if in_delve && battle.is_empty() => {
                let target = match (boss_beaten, ending) {
                    (false, _) => view.nearest("dboss-"),
                    (true, Ending::WalkOut) => view.nearest("dexit-").or_else(|| view.nearest("dstair-")),
                    // The stair's room opens on the boss's row: along it first, then to the stair.
                    (true, Ending::Die) if !cleared => view.nearest("dstair-").map(|(x, y)| {
                        (x, if (x - view.me.0).abs() > 0.5 { view.me.1 } else { y })
                    }),
                    (true, Ending::Die) => view.nearest("dspawn-"),
                };
                // Not in sight yet: everything wanted lies further along the floor.
                let (tx, ty) = target.unwrap_or((view.me.0 + 5.0, view.me.1));
                let (dx, dy) = (tx - view.me.0, ty - view.me.1);
                let d = dx.hypot(dy).max(1e-6);
                input_seq += 1;
                send!("movement.move_intent", json!({
                    "input_seq": input_seq,
                    "move_dir": { "x": dx / d, "y": dy / d },
                    "client_pos": { "x": 0.0, "y": 0.0 }
                }));
            }
            msg = ws.next() => {
                let Some(Ok(msg)) = msg else { panic!("socket closed") };
                let Message::Text(t) = msg else { continue };
                let v: Value = serde_json::from_str(&t).unwrap();
                let p = &v["payload"];
                match v["type"].as_str().unwrap_or("") {
                    "session.authenticated" => {
                        send!("run.enter_maze", json!({ "dungeon_mode": true, "party": ["explorer"] }));
                    }
                    // Making the world can take a minute on a busy machine.
                    "run.started" => deadline = tokio::time::Instant::now() + patience,
                    "world.dungeon_scene" => {
                        in_delve = p["active"] == json!(true);
                        floor = p["floor"].as_i64().unwrap_or(floor);
                        view.seen.clear();
                    }
                    "world.floor_goal" if p["floor"] == json!(floor) => {
                        boss_beaten |= p["boss_beaten"] == json!(true);
                    }
                    "world.snapshot" => {
                        view.seen.clear();
                        for e in p["entities"].as_array().into_iter().flatten() {
                            let id = e["entity_id"].as_str().unwrap_or_default().to_string();
                            let x = e["position"]["x"].as_f64().unwrap_or(0.0);
                            let y = e["position"]["y"].as_f64().unwrap_or(0.0);
                            if id == pid {
                                view.me = (x, y);
                            }
                            let state = e["avatar_state"].as_str().unwrap_or_default();
                            view.seen.insert(id, (state.to_string(), x, y));
                        }
                    }
                    "battle.started" => {
                        let ids = |k: &str| -> Vec<String> {
                            p[k].as_array().into_iter().flatten()
                                .filter_map(|c| c["combatant_id"].as_str().map(String::from))
                                .collect()
                        };
                        battle = p["battle_id"].as_str().unwrap().to_string();
                        mine = vec![p["your_combatant_id"].as_str().unwrap().to_string()];
                        foes = ids("enemies");
                        down.clear();
                    }
                    "battle.party_joined" => {
                        for c in p["joining_allies"].as_array().into_iter().flatten() {
                            mine.push(c["combatant_id"].as_str().unwrap().to_string());
                        }
                    }
                    "battle.gauge_update" => {
                        for c in p["combatants"].as_array().into_iter().flatten() {
                            if c["hp"].as_i64() == Some(0) {
                                down.insert(c["combatant_id"].as_str().unwrap().to_string());
                            }
                        }
                    }
                    "battle.turn_ready" => {
                        let actor = p["combatant_id"].as_str().unwrap_or_default().to_string();
                        if !mine.contains(&actor) {
                            continue;
                        }
                        // Floor 3's boss leaves a wound that only another hero can close.
                        if actor != mine[0] && !down.contains(&mine[0]) {
                            send!("battle.submit_action", json!({
                                "battle_id": battle,
                                "action_id": uuid::Uuid::new_v4().to_string(),
                                "action": "skill",
                                "skill_kind": "transfuse",
                                "item_id": null,
                                "target_ids": [mine[0]]
                            }));
                            continue;
                        }
                        // To die, the hero turns its own weapon on itself, a floor down.
                        let target = if cleared && ending == Ending::Die {
                            Some(actor)
                        } else {
                            foes.iter().find(|f| !down.contains(*f)).cloned()
                        };
                        let Some(target) = target else { continue };
                        send!("battle.submit_action", json!({
                            "battle_id": battle,
                            "action_id": uuid::Uuid::new_v4().to_string(),
                            "action": "attack",
                            "skill_kind": null,
                            "item_id": null,
                            "target_ids": [target]
                        }));
                    }
                    "battle.ended" => {
                        if !cleared {
                            assert_eq!(p["outcome"], json!("victory"), "lost the boss fight: {p}");
                        }
                        battle.clear();
                    }
                    "run.hunt_progress" if p["key"] == json!(hunt) => {
                        assert_eq!(p["complete"], json!(true));
                        cleared = true;
                    }
                    "run.member_result" => result = Some(p.clone()),
                    "error" => println!("error {p}"),
                    _ => {}
                }
            }
        }
    }
    let result = result.unwrap();
    assert!(cleared, "the run ended before the floor was cleared");
    let expected = match ending {
        Ending::WalkOut => "extracted",
        Ending::Die => "died",
    };
    assert_eq!(result["result"], json!(expected));

    // Back in town. Both writes leave the loop fire-and-forget.
    let mut row = Value::Null;
    let mut board = Value::Null;
    for _ in 0..50 {
        row = hunt_row(&get(&http, &format!("{base}/v1/hunts"), &token).await, hunt);
        board = get(&http, &format!("{base}/v1/leaderboards/delves"), &token).await;
        if row["progress"] == json!(1) && !standing(&board, delve)["deepest"]["you"].is_null() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(row["progress"], json!(1));
    assert_eq!(row["claimable"], json!(true));

    let you = standing(&board, delve)["deepest"]["you"].clone();
    assert_eq!(you["depth"], json!(depth));
    assert!(you["time_ms"].as_i64().unwrap() > 0 && you["time_ms"].as_i64().unwrap() < 240_000);
    assert_eq!(you["group_size"], json!(1));
    assert_eq!(you["classes"][0], json!("explorer"));
    // Beating floor 3 is what finishes the garden on the boards.
    let finished = !standing(&board, delve)["fastest"]["you"].is_null();
    assert_eq!(finished, ending == Ending::WalkOut, "{board}");

    let claim = format!("{base}/v1/hunts/{hunt}/claim");
    let paid = http.post(&claim).bearer_auth(&token).send().await.unwrap();
    assert_eq!(paid.status(), 200);
    let paid: Value = paid.json().await.unwrap();
    assert!(paid["reward_chits"].as_i64().unwrap() > 0, "{paid}");
    let again = http.post(&claim).bearer_auth(&token).send().await.unwrap();
    assert_eq!(again.status(), 409);
}

fn standing(board: &Value, delve: &str) -> Value {
    board["delves"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["delve"] == delve)
        .cloned()
        .unwrap()
}

#[tokio::test]
async fn a_cleared_floor_reaches_the_hunt_and_the_delve_board_after_walking_out() {
    play(Ending::WalkOut).await;
}

#[tokio::test]
async fn a_cleared_floor_still_counts_when_the_hero_then_dies() {
    play(Ending::Die).await;
}
