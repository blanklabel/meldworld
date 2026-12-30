//! Field-station conformance (roadmap `MS-1`): a smith who carries ore can raise a
//! forge out in the maze, and then work a piece at it — over the real wire, with the
//! real game loop deciding all of it. The claims this carries:
//!
//! 1. Raising one is **refused** without the ore, in words that say what it wants.
//! 2. Ore **carried out of town** (a Vault withdrawal riding into the run) pays for it,
//!    and the backpack is debited.
//! 3. The station appears in the world as `station:smith:<jobs>` for the whole instance.
//! 4. Work done at it lands on the requester's OWN gear — the reply names what changed —
//!    and the station's jobs count down.
//! 5. **Ownership never moves**: the piece is still in the same Vault afterwards.
//!
//! Requires Postgres: set `MELD_DATABASE_URL` (see qa/scripts/local_pg.sh).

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

/// Register + log in a fresh account, returning `(token, ticket, player_id)`.
async fn account(http: &reqwest::Client, base: &str, prefix: &str) -> (String, String, String) {
    let username = format!("{prefix}{}", &uuid::Uuid::new_v4().simple().to_string()[..10]);
    let body = json!({ "username": username, "password": meld_qa::password() });
    assert_eq!(
        http.post(format!("{base}/v1/auth/register")).json(&body).send().await.unwrap().status(),
        201
    );
    let login: Value = http
        .post(format!("{base}/v1/auth/login"))
        .json(&body)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    (
        login["session_token"].as_str().unwrap().to_string(),
        login["realtime_ticket"].as_str().unwrap().to_string(),
        login["player"]["player_id"].as_str().unwrap().to_string(),
    )
}

/// A forge is built from ore you are CARRYING, so a smith who walked out empty-handed
/// is refused — in words that say what it wants, not a silent no-op.
#[tokio::test]
async fn a_field_forge_needs_ore_in_hand() {
    let addr = start_server().await;
    let http = reqwest::Client::new();
    let base = format!("http://{addr}");
    let (_token, ticket, _pid) = account(&http, &base, "sr_").await;

    let (mut ws, _) = connect_async(format!("ws://{addr}/v1/realtime")).await.unwrap();
    let mut seq = 1u32;
    macro_rules! send {
        ($t:expr, $p:tt) => {{
            ws.send(Message::Text(
                json!({"type":$t,"seq":seq,"ts":0,"payload":$p}).to_string(),
            ))
            .await
            .unwrap();
            seq += 1;
        }};
    }
    ws.send(Message::Text(
        json!({"type":"session.authenticate","seq":seq,"ts":0,"payload":{"ticket":ticket,"resume":null}}).to_string(),
    ))
    .await
    .unwrap();
    seq += 1;

    let deadline = tokio::time::Instant::now() + Duration::from_secs(45);
    loop {
        assert!(tokio::time::Instant::now() < deadline, "no answer to a bare build");
        let Some(Ok(Message::Text(t))) = ws.next().await else { panic!("ws closed") };
        let v: Value = serde_json::from_str(&t).unwrap();
        match v["type"].as_str().unwrap_or("") {
            "session.authenticated" => send!("run.enter_maze", {"tutorial": true}),
            "run.started" => send!("run.build_station", {"kind": "smith"}),
            "session.error" => {
                let msg = v["payload"]["message"].as_str().unwrap_or_default();
                // Any of the three gates is a legitimate answer for a fresh account: no
                // Smithwright in the party, no Forging level, no ore. What matters is that
                // the refusal NAMES what is missing. The party gate is the one it hits
                // first now — the menu used to offer "Set up a smith station" to a party
                // with no smith in it, and the server took it.
                assert!(
                    msg.contains("ore")
                        || msg.contains("Forging")
                        || msg.contains("Smithwright"),
                    "a refusal has to say what a forge wants: {msg}"
                );
                assert!(!msg.is_empty());
                return;
            }
            "run.smith_result" => panic!("built a forge out of nothing: {v}"),
            _ => {}
        }
    }
}

/// The whole errand: carry ore out of town, raise a forge with it, and have a piece
/// worked at it — over the real wire, with the game loop deciding all of it.
#[tokio::test]
async fn a_smith_raises_a_forge_in_the_field_and_works_a_piece_at_it() {
    let addr = start_server().await;
    let http = reqwest::Client::new();
    let base = format!("http://{addr}");
    let (token, ticket, player_id) = account(&http, &base, "st_").await;
    let pid = uuid::Uuid::parse_str(&player_id).unwrap();

    // A smith with the skill, the stock and the chits — and ore withdrawn to carry out,
    // which is exactly how a field smith supplies themselves.
    let db_url = std::env::var("MELD_DATABASE_URL").unwrap();
    let balance = meld_balance::Balance::load_default().unwrap();
    let db = meld_db::Db::connect(&db_url, balance.auth.bcrypt_cost).await.unwrap();
    db.bank_extraction(pid, &[("dune_iron".into(), 20), ("dune_ingot".into(), 20)], 100_000)
        .await
        .unwrap();
    db.add_skill_xp(pid, "forging", 100_000).await.unwrap();
    // A forge is a Smithwright's bench, so the account has to be able to FIELD one — the
    // skill gate says how good the work is, the class gate says whose bench it is.
    db.grant_unlocks(pid, &["class_smithwright".to_string()]).await.unwrap();
    assert_eq!(
        http.post(format!("{base}/v1/vault/materials/dune_iron/withdraw"))
            .bearer_auth(&token)
            .json(&json!({ "quantity": 10 }))
            .send()
            .await
            .unwrap()
            .status(),
        200
    );

    let gear: Value = http
        .get(format!("{base}/v1/vault/gear"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let my_gear = gear["data"][0]["gear_id"].as_str().expect("starter gear").to_string();

    let (mut ws, _) = connect_async(format!("ws://{addr}/v1/realtime")).await.unwrap();
    let mut seq = 1u32;
    macro_rules! send {
        ($t:expr, $p:tt) => {{
            ws.send(Message::Text(
                json!({"type":$t,"seq":seq,"ts":0,"payload":$p}).to_string(),
            ))
            .await
            .unwrap();
            seq += 1;
        }};
    }
    ws.send(Message::Text(
        json!({"type":"session.authenticate","seq":seq,"ts":0,"payload":{"ticket":ticket,"resume":null}}).to_string(),
    ))
    .await
    .unwrap();
    seq += 1;

    let mut ore_removed = false;
    let mut asked = false;
    let mut station_id: Option<String> = None;
    let mut station_jobs_seen: Option<i64> = None;
    let mut result: Option<Value> = None;
    let mut heat_strikes = 0i64;
    let mut saw_build_channel = false;

    let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
    while result.is_none() {
        assert!(
            tokio::time::Instant::now() < deadline,
            "timed out (ore_removed={ore_removed}, station={station_id:?})"
        );
        let Some(Ok(Message::Text(t))) = ws.next().await else { panic!("ws closed") };
        let v: Value = serde_json::from_str(&t).unwrap();
        match v["type"].as_str().unwrap_or("") {
            // A forge is a Smithwright's bench, so field one.
            "session.authenticated" => {
                send!("run.enter_maze", {"tutorial": true, "party": ["smithwright"]})
            }
            "run.started" => send!("run.build_station", {"kind": "smith"}),
            "session.error" => panic!("refused: {v}"),
            // Raising a bench TAKES TIME: the station must not exist until the channel
            // completes, so the build announces itself like every other channel.
            "run.channel_started" => {
                let m = v["payload"]["method"].as_str().unwrap_or_default().to_string();
                if m.starts_with("build:") {
                    saw_build_channel = true;
                    assert!(
                        v["payload"]["fill_ms"].as_u64().unwrap_or(0) > 0,
                        "a channel the client draws a bar for needs a fill: {v}"
                    );
                }
            }
            "run.backpack_update" => {
                // The ore it was built from leaves the backpack, named and itemised.
                let changes = v["payload"]["changes"].as_array().cloned().unwrap_or_default();
                if changes.iter().any(|c| {
                    c["delta"] == json!("removed")
                        && c["cause"] == json!("station")
                        && c["item"]["item_kind"] == json!("dune_iron")
                }) {
                    ore_removed = true;
                }
            }
            "world.snapshot" if ore_removed && !asked => {
                let ents = v["payload"]["entities"].as_array().cloned().unwrap_or_default();
                if let Some(st) = ents.iter().find(|e| {
                    e["avatar_state"]
                        .as_str()
                        .is_some_and(|s| s.starts_with("station:smith:"))
                }) {
                    let tag = st["avatar_state"].as_str().unwrap().to_string();
                    station_jobs_seen = tag.rsplit(':').next().and_then(|n| n.parse::<i64>().ok());
                    let id = st["entity_id"].as_str().unwrap().to_string();
                    station_id = Some(id.clone());
                    asked = true;
                    send!("run.smith_request", {
                        "entity_id": id,
                        "gear_id": my_gear,
                        "service": "reroll",
                        "material": "dune_ingot"
                    });
                }
            }
            // Smithing is a HEAT now: the server hands over a bar of red with a yellow
            // band per blow, and the smith strikes. A bot can hit the middle of every
            // band, which is what a player with a good ear does — so this run should
            // grade as flawless.
            "run.tempo_started" => {
                let p = &v["payload"];
                let job_id = p["job_id"].as_str().unwrap().to_string();
                heat_strikes = p["strikes"].as_i64().unwrap_or(0);
                let bands = p["bands"].as_array().cloned().unwrap_or_default();
                assert!(heat_strikes > 0, "a heat with no blows is not a heat: {p}");
                assert_eq!(bands.len() as i64, heat_strikes, "one band per blow: {p}");
                assert!(p["sweep_ms"].as_i64().unwrap_or(0) > 0, "{p}");
                for b in &bands {
                    let (lo, hi) = (b["lo"].as_f64().unwrap(), b["hi"].as_f64().unwrap());
                    assert!(lo >= 0.0 && hi <= 1.0 && hi > lo, "band off the bar: {b}");
                    let at = (lo + hi) / 2.0;
                    send!("run.strike", {"job_id": job_id, "at": at});
                }
            }
            "run.smith_result" => result = Some(v["payload"].clone()),
            _ => {}
        }
    }

    assert!(ore_removed, "the station should have been paid for out of the backpack");
    assert!(saw_build_channel, "raising a bench should open a channel, not happen instantly");
    let station_id = station_id.expect("the station is in the world");
    assert!(station_id.starts_with("station-smith"), "{station_id}");
    assert_eq!(
        station_jobs_seen,
        Some(balance.forge.station_uses as i64),
        "a fresh station advertises its full run of jobs"
    );

    let result = result.expect("the smith answered");
    assert_eq!(result["ok"], json!(true), "the work should have happened: {result}");
    assert_eq!(result["gear_id"], json!(my_gear), "it worked the piece we asked about");
    assert!(
        result["message"].as_str().unwrap_or_default().contains("re-drew"),
        "the reply should say what changed: {result}"
    );
    // Every blow landed in the middle, so the work is flawless, and that is what buys the best
    // affix pool there is.
    assert!(heat_strikes > 0, "no heat was ever opened");
    assert_eq!(result["quality"].as_f64(), Some(1.0), "a clean run should grade 1.0: {result}");
    assert!(
        result["message"].as_str().unwrap_or_default().contains("legendary"),
        "a flawless heat should reach the legendary pool: {result}"
    );
    assert_eq!(
        result["uses_left"].as_i64(),
        Some(balance.forge.station_uses as i64 - 1),
        "a job done is a job spent: {result}"
    );

    // Ownership never moves: the piece is still in the same Vault, same id.
    let after: Value = http
        .get(format!("{base}/v1/vault/gear"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(
        after["data"].as_array().unwrap().iter().any(|g| g["gear_id"] == json!(my_gear)),
        "the piece left its owner's Vault"
    );
}

/// The Keeper's half of the same idea: a still raised from reagents you carry, and a
/// brew that is a COOK — graded like a smith's heat, and a good cook feeds more people
/// from the same reagents.
#[tokio::test]
async fn a_keeper_raises_a_still_and_a_good_cook_yields_more() {
    let addr = start_server().await;
    let http = reqwest::Client::new();
    let base = format!("http://{addr}");
    let (token, ticket, player_id) = account(&http, &base, "kp_").await;
    let pid = uuid::Uuid::parse_str(&player_id).unwrap();

    let db_url = std::env::var("MELD_DATABASE_URL").unwrap();
    let balance = meld_balance::Balance::load_default().unwrap();
    let db = meld_db::Db::connect(&db_url, balance.auth.bcrypt_cost).await.unwrap();
    // Reagents to build the still with AND to brew from, plus the Alchemy to do both.
    db.bank_extraction(pid, &[("bloom_herb".into(), 40)], 10_000).await.unwrap();
    db.add_skill_xp(pid, "alchemy", 100_000).await.unwrap();
    // Likewise the still is a Keeper's.
    db.grant_unlocks(pid, &["class_keeper".to_string()]).await.unwrap();
    assert_eq!(
        http.post(format!("{base}/v1/vault/materials/bloom_herb/withdraw"))
            .bearer_auth(&token)
            .json(&json!({ "quantity": 20 }))
            .send()
            .await
            .unwrap()
            .status(),
        200
    );

    let (mut ws, _) = connect_async(format!("ws://{addr}/v1/realtime")).await.unwrap();
    let mut seq = 1u32;
    macro_rules! send {
        ($t:expr, $p:tt) => {{
            ws.send(Message::Text(
                json!({"type":$t,"seq":seq,"ts":0,"payload":$p}).to_string(),
            ))
            .await
            .unwrap();
            seq += 1;
        }};
    }
    ws.send(Message::Text(
        json!({"type":"session.authenticate","seq":seq,"ts":0,"payload":{"ticket":ticket,"resume":null}}).to_string(),
    ))
    .await
    .unwrap();
    seq += 1;

    let mut built = false;
    let mut asked = false;
    let mut jobs_seen: Option<i64> = None;
    let mut result: Option<Value> = None;

    let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
    while result.is_none() {
        assert!(tokio::time::Instant::now() < deadline, "timed out (built={built})");
        let Some(Ok(Message::Text(t))) = ws.next().await else { panic!("ws closed") };
        let v: Value = serde_json::from_str(&t).unwrap();
        match v["type"].as_str().unwrap_or("") {
            // A still is a Keeper's bench, so field one.
            "session.authenticated" => {
                send!("run.enter_maze", {"tutorial": true, "party": ["keeper"]})
            }
            "run.started" => send!("run.build_station", {"kind": "alembic"}),
            "session.error" => panic!("refused: {v}"),
            "run.backpack_update" => {
                let changes = v["payload"]["changes"].as_array().cloned().unwrap_or_default();
                if changes.iter().any(|c| {
                    c["delta"] == json!("removed") && c["cause"] == json!("station")
                }) {
                    built = true;
                }
            }
            "world.snapshot" if built && !asked => {
                let ents = v["payload"]["entities"].as_array().cloned().unwrap_or_default();
                if let Some(st) = ents.iter().find(|e| {
                    e["avatar_state"]
                        .as_str()
                        .is_some_and(|s| s.starts_with("station:alembic:"))
                }) {
                    let tag = st["avatar_state"].as_str().unwrap();
                    jobs_seen = tag.rsplit(':').next().and_then(|n| n.parse::<i64>().ok());
                    asked = true;
                    send!("run.smith_request", {
                        "entity_id": st["entity_id"].as_str().unwrap(),
                        "gear_id": "",
                        "service": "brew",
                        "material": "",
                        "recipe": "bloom_salve"
                    });
                }
            }
            // A brew is a cook: the same bar, at the RECIPE's difficulty. Hit every band.
            "run.tempo_started" => {
                let p = &v["payload"];
                assert_eq!(p["service"], json!("brew"), "{p}");
                let job_id = p["job_id"].as_str().unwrap().to_string();
                for b in p["bands"].as_array().cloned().unwrap_or_default() {
                    let at = (b["lo"].as_f64().unwrap() + b["hi"].as_f64().unwrap()) / 2.0;
                    send!("run.strike", {"job_id": job_id, "at": at});
                }
            }
            "run.smith_result" => result = Some(v["payload"].clone()),
            _ => {}
        }
    }

    assert!(built, "the still should have been paid for out of the backpack");
    assert_eq!(
        jobs_seen,
        Some(balance.forge.station_uses as i64),
        "a fresh still advertises its full run of brews"
    );
    let result = result.expect("the Keeper answered");
    assert_eq!(result["ok"], json!(true), "{result}");
    assert_eq!(result["quality"].as_f64(), Some(1.0), "a clean cook grades 1.0: {result}");
    let msg = result["message"].as_str().unwrap_or_default();
    assert!(msg.contains("brewed"), "{msg}");
    // A flawless cook yields the recipe's doses PLUS the bonus — the whole point of
    // grading a cook rather than just charging for one.
    let bonus = balance.tempo.bonus_doses(1.0);
    assert!(bonus > 0, "a flawless cook should be worth something");
    assert!(msg.contains(&format!("+{bonus} dose")), "{msg}");

    // And the doses are in the Vault, where the requester's stock always was.
    let vault: Value = http
        .get(format!("{base}/v1/vault"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let salves = vault["materials"]
        .as_array()
        .into_iter()
        .flatten()
        .chain(vault["pending"].as_array().into_iter().flatten())
        .find(|m| m["item_kind"] == json!("bloom_salve"))
        .and_then(|m| m["quantity"].as_i64())
        .unwrap_or(0);
    assert!(salves > bonus as i64, "the doses should be banked: {vault}");
}

/// Work the town anvil by hand, answering every step in the middle of its band (or, `well` false,
/// missing all of them), and hand back what the smith said.
async fn worked_by_hand(addr: &str, ticket: &str, order: Value, well: bool) -> (Vec<Value>, Value) {
    let (mut ws, _) = connect_async(format!("ws://{addr}/v1/realtime")).await.unwrap();
    let say = |seq: u32, kind: &str, payload: Value| {
        Message::Text(json!({"type": kind, "seq": seq, "ts": 0, "payload": payload}).to_string())
    };
    ws.send(say(1, "session.authenticate", json!({"ticket": ticket, "resume": null}))).await.unwrap();
    let mut seq = 2;
    let mut bands = Vec::new();
    tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            let Some(Ok(Message::Text(t))) = ws.next().await else { panic!("ws closed") };
            let v: Value = serde_json::from_str(&t).unwrap();
            match v["type"].as_str().unwrap_or("") {
                "session.authenticated" => {
                    ws.send(say(seq, "run.smith_request", order.clone())).await.unwrap();
                    seq += 1;
                }
                "run.tempo_started" => {
                    bands = v["payload"]["bands"].as_array().cloned().unwrap_or_default();
                    for b in &bands {
                        let mid = (b["best_lo"].as_f64().unwrap() + b["best_hi"].as_f64().unwrap()) / 2.0;
                        let way = b["way"].as_u64().unwrap();
                        let crack = b["part"] == json!("crack");
                        let (at, way) = match (well, crack) {
                            (true, _) => (mid, way),
                            (false, true) => (mid, (way + 1) % 4),
                            (false, false) => (if b["lo"].as_f64().unwrap() > 0.0 { 0.0 } else { 1.0 }, way),
                        };
                        let strike = json!({"job_id": v["payload"]["job_id"], "at": at, "way": way});
                        ws.send(say(seq, "run.strike", strike)).await.unwrap();
                        seq += 1;
                    }
                }
                "run.smith_result" => return (std::mem::take(&mut bands), v["payload"].clone()),
                "session.error" => panic!("refused: {v}"),
                _ => {}
            }
        }
    })
    .await
    .expect("the anvil answers")
}

/// DG-147: made by hand a piece costs less than the smith asks, and good hands make one better
/// than a smith sells; a mend closes cracks, and a very worn piece mended well comes back better.
#[tokio::test]
async fn a_piece_made_and_mended_by_hand_is_as_good_as_the_hands() {
    let addr = start_server().await;
    let http = reqwest::Client::new();
    let base = format!("http://{addr}");
    let body = json!({
        "username": format!("hand_{}", &uuid::Uuid::new_v4().simple().to_string()[..10]),
        "password": meld_qa::password(),
    });
    let hello = http.post(format!("{base}/v1/auth/register")).json(&body).send().await.unwrap();
    assert_eq!(hello.status(), 201);
    // A ticket opens one connection, and signing in is what hands one out.
    let sign_in = || async {
        let r = http.post(format!("{base}/v1/auth/login")).json(&body).send().await.unwrap();
        r.json::<Value>().await.unwrap()
    };
    let ticket = || async { sign_in().await["realtime_ticket"].as_str().expect("a ticket").to_string() };
    let pid = uuid::Uuid::parse_str(sign_in().await["player"]["player_id"].as_str().unwrap()).unwrap();
    let balance = meld_balance::Balance::load_default().unwrap();
    let db = meld_db::Db::connect(&std::env::var("MELD_DATABASE_URL").unwrap(), balance.auth.bcrypt_cost).await.unwrap();
    let make = json!({"entity_id": "", "gear_id": "", "service": "make", "slot": "chest", "class_key": "hunter", "material": "dune_ingot", "catalyst": ""});

    let (_, broke) = worked_by_hand(&addr.to_string(), &ticket().await, make.clone(), true).await;
    assert_eq!(broke["ok"], json!(false), "made something out of nothing: {broke}");

    db.bank_extraction(pid, &[("dune_ingot".into(), 20)], 1_000).await.unwrap();
    let mut made = Vec::new();
    for well in [true, false] {
        let (bands, said) = worked_by_hand(&addr.to_string(), &ticket().await, make.clone(), well).await;
        let parts: Vec<&str> = bands.iter().filter_map(|b| b["part"].as_str()).collect();
        assert_eq!((parts[0], *parts.last().unwrap()), ("bellows", "quench"), "{parts:?}");
        assert!(parts.contains(&"hammer"), "{parts:?}");
        assert_eq!(said["ok"], json!(true), "{said}");
        let id = said["gear_id"].as_str().unwrap().to_string();
        made.push(db.get_gear(pid).await.unwrap().into_iter().find(|g| g.gear_id.to_string() == id).expect("it is in the Vault"));
    }
    let worth = |g: &meld_db::GearRow| g.atk_bonus + g.def_bonus + g.spd_bonus;
    assert!(made.iter().all(|g| g.class_key == "hunter"), "made for somebody else");
    assert!(worth(&made[0]) > worth(&made[1]) && made[0].tier > made[1].tier, "{made:?}");
    let spent = 1_000 - db.get_vault(pid).await.unwrap().0;
    assert_eq!(spent, 2 * balance.forge.hand_chit_cost);
    assert!(balance.forge.hand_chit_cost < balance.forge.gear_chit_cost);

    let made = made[1].clone();
    let worn = meld_db::LootedGear {
        gear_id: uuid::Uuid::new_v4(),
        max_durability: made.base_max_durability / 2,
        name: made.name,
        slot: made.slot,
        class_key: made.class_key,
        tier: made.tier,
        atk_bonus: made.atk_bonus,
        def_bonus: made.def_bonus,
        spd_bonus: made.spd_bonus,
        base_max_durability: made.base_max_durability,
        damage_modifiers: made.damage_modifiers,
        family: made.family,
        armor_weight: made.armor_weight,
        affixes: made.affixes,
        insurance: meld_proto::Insurance::Insured,
        unique_key: made.unique_key,
        set_key: made.set_key,
    };
    db.insert_looted_gear(pid, std::slice::from_ref(&worn)).await.unwrap();
    let mend = json!({"entity_id": "", "gear_id": worn.gear_id.to_string(), "service": "repair"});
    let (bands, said) = worked_by_hand(&addr.to_string(), &ticket().await, mend, true).await;
    assert!(!bands.is_empty() && bands.iter().all(|b| b["part"] == json!("crack")), "{bands:?}");
    assert_eq!(said["ok"], json!(true), "{said}");
    let back = db.get_gear(pid).await.unwrap().into_iter().find(|g| g.gear_id == worn.gear_id).unwrap();
    assert_eq!(back.max_durability, back.base_max_durability, "a perfect mend puts all of it back");
    let was = worn.atk_bonus + worn.def_bonus + worn.spd_bonus;
    assert!(worth(&back) > was, "and it comes back better: {back:?}");
}
