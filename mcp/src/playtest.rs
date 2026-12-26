//! Two agents on one live server, over the real wire and in real time, which is why these
//! are ignored by default: `MELD_DELVE_SEED=1 cargo test -p meld-mcp --lib -- --ignored --nocapture playtest`.
//! Pick a seed whose first floor is a race: a hold or a level to reach takes longer than the test has.

use std::sync::Arc;
use std::time::Duration;

use serde_json::json;

use crate::companion::Duty;
use crate::session::Session;
use crate::Policy;

async fn a_server() -> (String, meld_db::Db) {
    let config = meld_server::Config {
        bind_addr: "127.0.0.1:0".to_string(),
        database_url: "memory://playtest".to_string(),
        balance: Arc::new(meld_balance::Balance::load_default().unwrap()),
    };
    let built = meld_server::build(&config).await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, built.router).await });
    (addr.to_string(), built.db)
}

/// An account that has earned a full party, so the run is about the pilot and not about
/// how a first dive goes.
async fn a_veteran(server: &str, db: &meld_db::Db, name: &str) {
    let base = crate::account::base_of(server).unwrap();
    let me = crate::account::sign_in_as_agent(&base, name).await.unwrap();
    let keys: Vec<String> = meld_proto::unlocks::UNLOCKS.iter().map(|u| u.key.to_string()).collect();
    db.grant_unlocks(uuid::Uuid::parse_str(&me.player_id).unwrap(), &keys).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "plays in real time"]
async fn an_agent_joins_by_code_and_finishes_a_floor_beside_its_leader() {
    let home = std::env::temp_dir().join(format!("meld-agents-{}", uuid::Uuid::new_v4().simple()));
    std::env::set_var("MELD_AGENT_HOME", &home);
    let (server, db) = a_server().await;
    let party: Vec<String> = ["phoenix_guard", "hunter", "resonant", "psyker"].map(String::from).to_vec();
    for name in ["Host", "Ember"] {
        a_veteran(&server, &db, name).await;
    }
    let host = Session::join(&server, "Host", None, party.clone()).await.unwrap();
    let code = host.state.lock().await.lobby.code.clone();
    let agent = Session::join(&server, "Ember", Some(code), party).await.unwrap();
    for s in [&host, &agent] {
        s.state.lock().await.orders.fight = Some(Policy { kit: true, answers: true });
    }
    host.state.lock().await.orders.duty = Duty::Explore;
    host.wait_until(Duration::from_secs(10), |s| s.lobby.members.iter().filter(|m| m.ready).count() == 2).await;
    host.send(json!({ "type": "lobby.start", "payload": {} }));
    assert!(agent.wait_until(Duration::from_secs(120), |s| s.run_active).await, "the run never reached the agent");
    assert_eq!(agent.state.lock().await.orders.duty, Duty::Follow(None));

    let began = tokio::time::Instant::now();
    let mut together = 0;
    let mut looked = 0;
    let mut stuck = 0;
    let mut last = Default::default();
    while began.elapsed() < Duration::from_secs(240) {
        tokio::time::sleep(Duration::from_secs(5)).await;
        let (h, a) = (host.state.lock().await, agent.state.lock().await);
        looked += 1;
        let now = (h.pos, a.pos, h.in_battle(), a.in_battle());
        stuck = if now == last && !h.in_battle() && !a.in_battle() { stuck + 1 } else { 0 };
        last = now;
        together += i32::from(a.in_battle() == h.in_battle() && h.floor == a.floor);
        println!(
            "{:>4}s host f{:?} {:?} {} | agent f{:?} {:?} {} | {}",
            began.elapsed().as_secs(), h.floor, h.pos, if h.in_battle() { "fighting" } else { "" },
            a.floor, a.pos, if a.in_battle() { "fighting" } else { "" }, h.floor_goal,
        );
        if h.floor.unwrap_or(0) >= 1 && a.floor.unwrap_or(0) >= 1 || !h.run_active || !a.run_active || stuck >= 2 {
            println!("host {}\nagent {}", crate::companion::plan(&h), crate::companion::plan(&a));
            break;
        }
    }
    let a = agent.state.lock().await;
    println!("together {together} of {looked} looks; agent result {:?}; log:\n{}", a.run_result, a.log.join("\n"));
    let _ = std::fs::remove_dir_all(&home);
    assert!(a.floor.unwrap_or(0) >= 1, "the agent never left the first floor");
}
