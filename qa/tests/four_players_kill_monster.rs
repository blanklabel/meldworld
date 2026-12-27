//! End-to-end conformance (BUILD-PLAN T6): four headless bot clients register +
//! log in over HTTP, authenticate the realtime socket, enter one MazeInstance,
//! walk into the monster, and cooperatively kill it via `battle.submit_action` —
//! no client-side combat math. Asserts a `battle.ended` with `outcome: victory`.
//!
//! Requires Postgres: set `MELD_DATABASE_URL`. `qa/scripts/local_pg.sh` boots a
//! throwaway instance and runs this for you.

use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::net::TcpListener;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;

const PARTY: usize = 4;

/// Boot the real server on an ephemeral port; return `host:port`.
async fn start_server() -> String {
    let db_url = std::env::var("MELD_DATABASE_URL")
        .expect("set MELD_DATABASE_URL (see qa/scripts/local_pg.sh)");
    // One hero per player: four separate players each start solo and OPT INTO the
    // same fight (no auto-pull), so four parties, exactly the merge cap
    // (`merge_cap_parties`). Each bot commands its own hero.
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

/// Register + login over HTTP; returns (realtime_ticket, player_id).
async fn http_login(addr: &str, username: &str) -> (String, String) {
    let client = reqwest::Client::new();
    let base = format!("http://{addr}");
    let body = json!({ "username": username, "password": "correct-horse-battery" });

    let reg = client
        .post(format!("{base}/v1/auth/register"))
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(reg.status(), 201, "register should 201");

    let login = client
        .post(format!("{base}/v1/auth/login"))
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(login.status(), 200, "login should 200");
    let v: Value = login.json().await.unwrap();
    (
        v["realtime_ticket"].as_str().unwrap().to_string(),
        v["player"]["player_id"].as_str().unwrap().to_string(),
    )
}

type Ws =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// A scripted bot session: greedily walks east into the monster, then attacks on
/// every turn-ready until the party wins.
struct Bot {
    ws: Ws,
    seq: u32,
    input_seq: u32,
    my_combatant: Option<String>,
    monster_combatant: Option<String>,
    battle_id: String,
    in_battle: bool,
    members_at_start: usize,
    /// Where we are, and the nearest creature we can see. The bot STEERS at prey
    /// rather than marching east: the CR-6 encounter ramp deliberately leaves the
    /// shallow ring sparse, so a straight line out of the hub can miss every fight
    /// in the run and time out having never found one.
    pos: (f64, f64),
    prey: Option<(f64, f64)>,
}

impl Bot {
    async fn connect(addr: &str, ticket: &str) -> Self {
        let (ws, _) = connect_async(format!("ws://{addr}/v1/realtime"))
            .await
            .unwrap();
        let mut bot = Bot {
            ws,
            seq: 1,
            input_seq: 0,
            my_combatant: None,
            monster_combatant: None,
            battle_id: String::new(),
            in_battle: false,
            members_at_start: 0,
            pos: (0.0, 0.0),
            prey: None,
        };
        // seq 1: authenticate.
        bot.send(
            "session.authenticate",
            json!({ "ticket": ticket, "resume": null }),
        )
        .await;
        let authed = bot.recv_type("session.authenticated").await;
        assert_eq!(authed["payload"]["resumed"], json!(false));
        bot
    }

    async fn send(&mut self, msg_type: &str, payload: Value) {
        let env = json!({ "type": msg_type, "seq": self.seq, "ts": 0u64, "payload": payload });
        self.seq += 1;
        self.ws.send(Message::Text(env.to_string())).await.unwrap();
    }

    /// Read frames until one of `msg_type` arrives; returns the full envelope.
    async fn recv_type(&mut self, msg_type: &str) -> Value {
        loop {
            let msg = tokio::time::timeout(Duration::from_secs(10), self.ws.next())
                .await
                .expect("timed out waiting for message")
                .expect("stream closed")
                .expect("ws error");
            if let Message::Text(t) = msg {
                let v: Value = serde_json::from_str(&t).unwrap();
                if v["type"] == json!(msg_type) {
                    return v;
                }
            }
        }
    }

    /// Head for the nearest creature; failing that, keep walking east to find one.
    async fn move_toward_prey(&mut self) {
        let (dx, dy) = match self.prey {
            Some((tx, ty)) => (tx - self.pos.0, ty - self.pos.1),
            None => (1.0, 0.0),
        };
        self.input_seq += 1;
        self.send(
            "movement.move_intent",
            json!({
                "input_seq": self.input_seq,
                "move_dir": { "x": dx, "y": dy },
                "client_pos": { "x": 0.0, "y": 0.0 }
            }),
        )
        .await;
    }

    /// Opt into the nearby ongoing fight. Harmless (server-rejected) when there's
    /// no battle yet or we're too far / already in it.
    async fn try_join(&mut self) {
        self.send("run.join_battle", json!({})).await;
    }

    async fn attack_monster(&mut self) {
        let battle_id = self.battle_id.clone();
        let target = self.monster_combatant.clone().unwrap();
        self.send(
            "battle.submit_action",
            json!({
                "battle_id": battle_id,
                "action_id": uuid::Uuid::now_v7().to_string(),
                "action": "attack",
                "skill_kind": null,
                "item_id": null,
                "target_ids": [target]
            }),
        )
        .await;
    }

    /// Drive to victory.
    async fn play(mut self) -> Outcome {
        let mut move_timer = tokio::time::interval(Duration::from_millis(80));
        let deadline = tokio::time::Instant::now() + Duration::from_secs(60);

        loop {
            if tokio::time::Instant::now() > deadline {
                return Outcome::Timeout;
            }
            tokio::select! {
                _ = move_timer.tick(), if !self.in_battle => {
                    // Walk east toward the monster; the first to touch it starts the
                    // fight, and everyone else opts in (players are no longer
                    // auto-pulled into each other's battles).
                    self.move_toward_prey().await;
                    self.try_join().await;
                }
                msg = self.ws.next() => {
                    let Some(Ok(Message::Text(t))) = msg else { return Outcome::Closed };
                    let v: Value = serde_json::from_str(&t).unwrap();
                    match v["type"].as_str().unwrap_or("") {
                        "world.snapshot" => {
                            let ents = v["payload"]["entities"].as_array().cloned().unwrap_or_default();
                            for e in &ents {
                                let state = e["avatar_state"].as_str().unwrap_or("");
                                if state == "active" && e["position"]["x"].is_number() {
                                    self.pos = (
                                        e["position"]["x"].as_f64().unwrap_or(self.pos.0),
                                        e["position"]["y"].as_f64().unwrap_or(self.pos.1),
                                    );
                                }
                            }
                            self.prey = ents
                                .iter()
                                .filter(|e| {
                                    e["avatar_state"].as_str().is_some_and(|s| s.starts_with("mob:"))
                                })
                                .map(|e| {
                                    let x = e["position"]["x"].as_f64().unwrap_or(0.0);
                                    let y = e["position"]["y"].as_f64().unwrap_or(0.0);
                                    (x, y, (x - self.pos.0).powi(2) + (y - self.pos.1).powi(2))
                                })
                                .min_by(|a, b| a.2.total_cmp(&b.2))
                                .map(|(x, y, _)| (x, y));
                        }
                        "run.started" => {
                            self.members_at_start = v["payload"]["members"].as_array().map(|a| a.len()).unwrap_or(0);
                        }
                        "battle.started" => {
                            self.in_battle = true;
                            self.my_combatant = v["payload"]["your_combatant_id"].as_str().map(String::from);
                            self.battle_id = v["payload"]["battle_id"].as_str().unwrap_or("").to_string();
                            self.monster_combatant = v["payload"]["enemies"][0]["combatant_id"].as_str().map(String::from);
                        }
                        "battle.turn_ready"
                            if v["payload"]["combatant_id"].as_str().map(String::from) == self.my_combatant => {
                                self.attack_monster().await;
                            }
                        "battle.ended" => {
                            return match v["payload"]["outcome"].as_str() {
                                Some("victory") => Outcome::Victory { members: self.members_at_start },
                                Some("defeat") => Outcome::Defeat,
                                _ => Outcome::Fled,
                            };
                        }
                        _ => {}
                    }
                }
            }
        }
    }
}

#[derive(Debug, PartialEq)]
enum Outcome {
    Victory { members: usize },
    Defeat,
    Fled,
    Timeout,
    Closed,
}

/// Form a co-op group of all of them, led by the first, and start its run.
async fn go_down_together(bots: &mut [Bot]) {
    let n = bots.len();
    bots[0].send("lobby.create", json!({})).await;
    let code = bots[0].recv_type("lobby.state").await["payload"]["code"].clone();
    for bot in &mut bots[1..] {
        bot.send("lobby.join", json!({ "code": code })).await;
        bot.recv_type("lobby.state").await;
    }
    for bot in bots.iter_mut() {
        bot.send("lobby.ready", json!({ "ready": true })).await;
    }
    loop {
        let state = bots[0].recv_type("lobby.state").await;
        let members = state["payload"]["members"].as_array().unwrap();
        if members.len() == n && members.iter().all(|m| m["ready"] == json!(true)) {
            break;
        }
    }
    bots[0].send("lobby.start", json!({})).await;
}

#[tokio::test]
async fn four_players_join_and_kill_the_monster() {
    // Pin the world: FOUR bots have to converge on the same creature and all observe
    // the merged party, and whether the roll puts one within reach of all of them
    // decides it. Seeds 1-3 pass every time; unseeded it failed about two runs in
    // three. The subject is the four-way merge, not a cooperative map.
    std::env::set_var("MELD_SEED", "1");
    let addr = start_server().await;

    let mut bots = Vec::new();
    for i in 0..PARTY {
        let username = format!("bot{i}_{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
        let (ticket, _pid) = http_login(&addr, &username).await;
        bots.push(Bot::connect(&addr, &ticket).await);
    }
    go_down_together(&mut bots).await;
    let handles: Vec<_> = bots.into_iter().map(|b| tokio::spawn(b.play())).collect();

    let mut victories = 0;
    let mut roster = 0;
    for h in handles {
        match h.await.unwrap() {
            Outcome::Victory { members } => {
                victories += 1;
                roster = roster.max(members);
            }
            other => panic!("a bot did not win: {other:?}"),
        }
    }
    assert_eq!(victories, PARTY, "all four bots should observe victory");
    assert_eq!(
        roster, PARTY,
        "the party should have formed with all four members"
    );
}
