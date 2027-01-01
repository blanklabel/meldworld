//! One live game: a server booted in-process, a real WebSocket, and the state a tool reads.
//!
//! Nothing here is a shortcut into the engine. The session registers an account over the
//! HTTP API, opens `/v1/realtime`, and speaks the same `meld-proto` envelopes the Bevy
//! client does — so a tool call is a **player input**, and everything a tool reports came
//! back from the authoritative loop. A "play the game" harness that reached into
//! `MazeInstance` directly would measure the model rather than the game, which is the exact
//! mistake the end fight already shipped twice.
//!
//! The database is `memory://`, so a game costs nothing to start, needs no Postgres, and
//! cannot collide with another agent's server (the port is ephemeral). Every `new_game`
//! boots a fresh one and drops the last.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};

use crate::account;
use crate::companion::{pilot, Duty, Lobby, Orders};
use tokio::net::TcpListener;
use tokio::sync::{mpsc, Mutex, Notify};
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;

/// How a game is set up. Everything optional is a DEV/QA override — the defaults are the
/// game as a player meets it.
#[derive(Debug, Clone)]
pub struct Boot {
    pub party: Vec<String>,
    pub seed: Option<u64>,
    pub tutorial: bool,
    /// Start every hero at this level instead of 1 (`MELD_START_LEVEL`). The deep content
    /// is authored for level ~100, and walking there takes an hour.
    pub start_level: Option<i32>,
    /// Dress every hero in a full six-slot set of tier-`n` insured epics (`MELD_GEAR_TIER`).
    pub gear_tier: Option<i32>,
    /// Place the end fight at this distance instead of d3200 (`MELD_END_FIGHT`).
    pub end_fight_at: Option<f64>,
    pub biome: Option<String>,
    pub dungeon: Option<String>,
    /// Salves and elixirs each hero's pouch is dealt at the start (`MELD_POTIONS`). A party
    /// that walked to the end-world has been looting for an hour and can shop before it
    /// dives, so measuring the apex against the 3-salve starting kit measures an
    /// unprepared party — and a salve is 40% of a hero's max HP.
    pub potions: Option<i32>,
    /// Dress the harness set with an elemental ward (`MELD_GEAR_WARD`) — what a player who
    /// knew what they were walking into would bring. Armour weight only answers blades,
    /// points and hammers, so without this a fire fight cannot show gear mattering at all.
    pub ward: Option<String>,
    pub delve: Option<String>,
    /// How many of `meld_proto::delve_conditions` the delve has on.
    pub conditions: u8,
    /// The unlocks the account starts with, beyond the Explorer it is born with. `None`
    /// grants everything, so a requested party is fielded as asked; `Some(vec![])` is a
    /// brand-new account, and what it earns is what the run reports.
    pub unlocks: Option<Vec<String>>,
}

impl Default for Boot {
    fn default() -> Self {
        Boot {
            party: ["explorer", "hunter", "psyker", "resonant"]
                .iter()
                .map(|s| s.to_string())
                .collect(),
            seed: None,
            tutorial: false,
            start_level: None,
            gear_tier: None,
            end_fight_at: None,
            biome: None,
            dungeon: None,
            potions: None,
            ward: None,
            delve: None,
            conditions: 0,
            unlocks: None,
        }
    }
}

/// One thing standing in the world, as the snapshot describes it.
#[derive(Debug, Clone)]
pub struct Ent {
    pub id: String,
    /// `avatar_state`: `mob:<kind>:<faction>`, `resource:<kind>`, `portal`, `chest`, …
    pub state: String,
    pub x: f64,
    pub y: f64,
    pub level: i64,
    pub encounter_class: String,
    pub elevation: i64,
    /// Creature health, when the snapshot carries it (`CR-2`). A wound PERSISTS and mends
    /// only slowly, so "is that thing already hurt" is a real decision about where to
    /// walk — and a harness that cannot read it cannot measure whether the decision is
    /// ever worth making.
    pub hp: i64,
    pub max_hp: i64,
    pub player: Option<(String, String)>,
}

impl Ent {
    /// `mob:dune_wyrm:beast` → `dune_wyrm`.
    pub fn kind(&self) -> &str {
        self.state.split(':').nth(1).unwrap_or(&self.state)
    }
    pub fn is_mob(&self) -> bool {
        self.state.starts_with("mob:")
    }
    /// FS-4: which of the ten named bosses this creature IS (`ironmaw`), or `None` for
    /// ordinary fauna.
    ///
    /// A boss OVERLAYS a host creature, so [`Self::kind`] is the wildlife it rode in on —
    /// which is why matching boss names against `look` output found nothing: the end
    /// fight, every Gatekeeper and every bounty mark printed as `bog_stinger` and could
    /// only be identified by the `[world_end]` bracket beside them. Reads the same
    /// `boss:<key>` token the client renders from, so what the harness can see and what a
    /// player can see are the same fact.
    pub fn boss(&self) -> Option<&str> {
        let mut parts = self.state.split(':').skip(2);
        while let Some(p) = parts.next() {
            if p == "boss" {
                return parts.next().filter(|k| !k.is_empty());
            }
        }
        None
    }
    /// CR-2: this creature is trading blows with another right now. A harness that cannot
    /// see the brawl cannot measure whether waiting it out and taking what falls is ever
    /// the right play — which is the only interesting question a clash asks.
    pub fn clashing(&self) -> bool {
        self.state.split(':').skip(2).any(|m| m == "clash")
    }
    /// How hurt it is, as a whole percent of its own max — `None` when it is untouched
    /// or the snapshot carried no health for it.
    pub fn hurt_pct(&self) -> Option<i64> {
        (self.max_hp > 0 && self.hp < self.max_hp)
            .then(|| 100 - (self.hp * 100 / self.max_hp))
    }
    pub fn dist_to(&self, p: (f64, f64)) -> f64 {
        ((self.x - p.0).powi(2) + (self.y - p.1).powi(2)).sqrt()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Ally,
    Enemy,
}

/// One fighter in the arena.
#[derive(Debug, Clone)]
pub struct Comb {
    pub id: String,
    pub side: Side,
    pub name: String,
    pub class: String,
    pub level: i32,
    pub hp: i32,
    pub max_hp: i32,
    pub gauge: f64,
    pub statuses: Vec<String>,
    /// Whether this is one of MINE — the heroes this session commands.
    pub mine: bool,
}

impl Comb {
    fn from_json(v: &Value, side: Side, mine: bool) -> Comb {
        let statuses: Vec<String> = v["statuses"]
            .as_array()
            .map(|a| a.iter().filter_map(|s| s.as_str().map(String::from)).collect())
            .unwrap_or_default();
        let tok = |p: &str| {
            statuses
                .iter()
                .find_map(|s| s.strip_prefix(p).map(String::from))
                .unwrap_or_default()
        };
        let name = {
            let n = tok("name:");
            if !n.is_empty() {
                n
            } else {
                v["monster_kind"].as_str().unwrap_or("creature").to_string()
            }
        };
        Comb {
            id: v["combatant_id"].as_str().unwrap_or_default().to_string(),
            side,
            name,
            class: tok("class:"),
            level: v["level"].as_i64().unwrap_or(0) as i32,
            hp: v["hp"].as_i64().unwrap_or(0) as i32,
            max_hp: v["max_hp"].as_i64().unwrap_or(0) as i32,
            gauge: v["gauge"].as_f64().unwrap_or(0.0),
            statuses,
            mine,
        }
    }
    pub fn alive(&self) -> bool {
        self.hp > 0
    }

    pub fn fading(&self) -> bool {
        self.statuses.iter().any(|s| s.starts_with("fading:"))
    }
}

/// A fight in progress, or the one that just finished.
#[derive(Debug, Clone, Default)]
pub struct Battle {
    pub id: String,
    pub encounter_class: String,
    pub combatants: Vec<Comb>,
    /// Combatants of mine whose gauge has filled and whose 15s window is open.
    pub ready: Vec<String>,
    pub ended: Option<String>,
    /// Turns MY heroes have been offered — the honest unit for "how long did this take".
    pub my_turns: usize,
    /// Party HP at the opening bell, so damage taken is a subtraction rather than a guess.
    pub opening_hp: i32,
    pub loot: Vec<String>,
    /// For the seconds-since-the-bell stamp on log lines.
    began: Option<std::time::Instant>,
}

impl Battle {
    /// Drop the fallen from the waiting list.
    ///
    /// A hero's gauge fills, then it is killed before it acts — and nothing takes its
    /// window back, because a window is only closed by a resolution and a corpse never
    /// resolves one. Commanding it gets `Reject::NotFound`, forever, which reads as the
    /// server rejecting a legal order rather than as the hero being dead.
    fn prune_ready(&mut self) {
        let fallen: Vec<String> = self
            .combatants
            .iter()
            .filter(|c| !c.alive())
            .map(|c| c.id.clone())
            .collect();
        self.ready.retain(|id| !fallen.contains(id));
    }

    pub fn get(&self, id: &str) -> Option<&Comb> {
        self.combatants.iter().find(|c| c.id == id)
    }
    pub fn mine(&self) -> Vec<&Comb> {
        self.combatants.iter().filter(|c| c.mine).collect()
    }
    pub fn enemies(&self) -> Vec<&Comb> {
        self.combatants.iter().filter(|c| c.side == Side::Enemy).collect()
    }
    pub fn party_hp(&self) -> i32 {
        self.combatants.iter().filter(|c| c.side == Side::Ally).map(|c| c.hp).sum()
    }
}

/// Everything a tool can look at. Rebuilt from authoritative messages only.
#[derive(Default)]
pub struct State {
    pub player_id: String,
    pub pos: (f64, f64),
    pub entities: Vec<Ent>,
    /// `run.party` heroes, verbatim — name/class/level/attributes/abilities.
    pub heroes: Vec<Value>,
    pub perks: Vec<String>,
    /// The last floor-goal line logged, so a resend that changed nothing says nothing.
    pub last_goal: String,
    /// The latest `world.floor_goal` and `world.dungeon_scene` payloads, for `dump`.
    pub floor_goal: Value,
    pub scene: Value,
    /// Chits gained less chits spent this run.
    pub chits: i64,
    /// Delve cells the party has explored, `(floor, x, y)`, off the snapshot's fog, and
    /// the ones no `dump` has reported yet.
    pub explored: std::collections::HashSet<(i64, i64, i64)>,
    pub newly_explored: Vec<(i64, i64, i64)>,
    pub backpack: HashMap<String, i64>,
    pub base_level: i32,
    pub run_active: bool,
    pub run_result: Option<String>,
    pub battle: Option<Battle>,
    pub last_battle: Option<Battle>,
    /// Everything worth reading since the last time a tool drained it.
    pub log: Vec<String>,
    /// The chat transcript, kept whole rather than drained — you can scroll back on what
    /// somebody said to you, and that is the difference between chat and a notification.
    pub chat: Vec<String>,
    /// Per-hero-slot pouch contents. A hero in a fight may only drink what IT carries —
    /// the shared bag is out of reach — so a policy that reads the backpack would offer
    /// potions no hero can actually reach.
    pub pouches: Vec<Vec<(String, i64)>>,
    /// Waypoints of the world's GUARANTEED clear path, hub to deep portal — obstacles are
    /// rejection-sampled out of its tube by construction, so following it is the one route
    /// that always exists. Marching due east instead wedges against a cliff: measured, a
    /// party aiming at d500 stalled at d222 doing exactly that.
    pub path: Vec<(f64, f64)>,
    /// Set the moment the end fight is felled — the one event this whole harness exists for.
    pub world_end: Option<String>,
    pub steering: String,
    /// Whether each ally-aimed skill restored HP to the hero it was aimed at, learned from
    /// what it did the last time it was cast. The registry does not say which skills heal,
    /// so the policy finds out the way a player does.
    pub mends: HashMap<String, bool>,
    /// The skill order in flight, as `(actor, skill, target)`, until it resolves.
    pub aimed: Option<(String, String, String)>,
    pub orders: Orders,
    /// The group this run formed up in, kept once it starts: it says who is who.
    pub lobby: Lobby,
    /// The delve floor stood on, and every wall and door frame seen on any.
    pub floor: Option<i64>,
    pub walls: std::collections::HashSet<(i64, i64, i64)>,
    /// Where each other player was last seen, `(floor, x, y)`.
    pub last_seen: HashMap<String, (i64, f64, f64)>,
    pub stairs: std::collections::HashSet<String>,
    pub tried_chests: std::collections::HashSet<String>,
    pub news: u64,
    pub refused: Option<String>,
    pub gone: bool,
}

impl State {
    fn note(&mut self, line: impl Into<String>) {
        let line = line.into();
        self.log.push(match self.battle.as_ref().and_then(|b| b.began) {
            Some(at) => format!("[{:.1}s] {line}", at.elapsed().as_secs_f64()),
            None => line,
        });
        if self.log.len() > 600 {
            self.log.drain(..200);
        }
    }
    fn tell(&mut self, line: impl Into<String>) {
        self.news += 1;
        self.note(line);
    }

    fn hang_up(&mut self) {
        self.gone = true;
        self.run_active = false;
        self.tell("the server closed the connection.");
    }

    pub fn drain_log(&mut self) -> Vec<String> {
        std::mem::take(&mut self.log)
    }
    pub fn in_battle(&self) -> bool {
        self.battle.as_ref().is_some_and(|b| b.ended.is_none())
    }
    /// The distance band the world scales everything off — floored, as every threshold is.
    pub fn distance(&self) -> i64 {
        (self.pos.0.powi(2) + self.pos.1.powi(2)).sqrt().floor() as i64
    }
    pub fn ent(&self, id: &str) -> Option<&Ent> {
        self.entities.iter().find(|e| e.id == id)
    }
}

/// Where the avatar is being walked.
#[derive(Debug, Clone)]
pub enum Steer {
    Stop,
    Dir(f64, f64),
    Toward(String),
    At(f64, f64),
}

enum Cmd {
    Send(Value),
    Steer(Steer),
}

/// The live connection: what the tools and the pilot both hold.
#[derive(Clone)]
pub struct Link {
    pub state: Arc<Mutex<State>>,
    /// Bumped on every authoritative message, so a tool can wait for one rather than poll.
    pub bump: Arc<Notify>,
    tx: mpsc::UnboundedSender<Cmd>,
    /// How many tools are driving right now, which the pilot stands aside for.
    driven: Arc<AtomicUsize>,
}

pub struct Driving(Arc<AtomicUsize>);

impl Drop for Driving {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// A live game. Dropping it drops the socket, and the server too if it booted one.
pub struct Session {
    link: Link,
    pub boot: Boot,
    pub addr: String,
    pilot: tokio::task::JoinHandle<()>,
    _shutdown: Option<mpsc::Sender<()>>,
}

impl std::ops::Deref for Session {
    type Target = Link;
    fn deref(&self) -> &Link {
        &self.link
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.pilot.abort();
    }
}

enum Entry {
    Dive(Value),
    Lobby { code: Option<String>, party: Vec<String> },
}

impl Entry {
    fn opening(&self) -> Vec<Value> {
        match self {
            Entry::Dive(payload) => vec![json!({ "type": "run.enter_maze", "payload": payload })],
            Entry::Lobby { code, party } => {
                let party = (!party.is_empty()).then_some(party);
                let enter = match code {
                    Some(code) => json!({ "type": "lobby.join", "payload": { "code": code, "party": party } }),
                    None => json!({ "type": "lobby.create", "payload": { "party": party, "dungeon_mode": true } }),
                };
                vec![enter]
            }
        }
    }
}

impl Session {
    /// Boot a server, register an account, dive, and return once the run has started.
    pub async fn start(boot: Boot) -> Result<Session, String> {
        // The world-shaping overrides are read at the server boundary (`run.enter_maze`),
        // so they must be in the environment before the dive — not before the build.
        set_or_clear("MELD_SEED", boot.seed.map(|s| s.to_string()));
        set_or_clear("MELD_BIOME", boot.biome.clone());
        set_or_clear("MELD_DUNGEON", boot.dungeon.clone());
        set_or_clear("MELD_GEAR_TIER", boot.gear_tier.map(|t| t.to_string()));
        set_or_clear("MELD_START_LEVEL", boot.start_level.map(|l| l.to_string()));
        set_or_clear("MELD_POTIONS", boot.potions.map(|n| n.to_string()));
        set_or_clear("MELD_GEAR_WARD", boot.ward.clone());
        match boot.end_fight_at {
            Some(d) => {
                std::env::set_var("MELD_END_FIGHT", "1");
                std::env::set_var("MELD_END_FIGHT_AT", d.to_string());
            }
            None => {
                std::env::remove_var("MELD_END_FIGHT");
                std::env::remove_var("MELD_END_FIGHT_AT");
            }
        }

        let balance = meld_balance::Balance::load_default().map_err(|e| format!("balance: {e}"))?;
        let config = meld_server::Config {
            bind_addr: "127.0.0.1:0".to_string(),
            // Ephemeral and dependency-free: a game costs nothing to start and nothing to
            // throw away, which is what makes "boot a fresh world per question" reasonable.
            database_url: "memory://meld-mcp".to_string(),
            balance: Arc::new(balance),
        };
        let built = meld_server::build(&config).await?;
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|e| format!("bind: {e}"))?;
        let addr = listener.local_addr().map_err(|e| e.to_string())?.to_string();
        let (shutdown, mut shutdown_rx) = mpsc::channel::<()>(1);
        tokio::spawn(async move {
            let _ = axum::serve(listener, built.router)
                .with_graceful_shutdown(async move {
                    let _ = shutdown_rx.recv().await;
                })
                .await;
        });

        let base = format!("http://{addr}");
        let username = format!("mcp_{}", &uuid::Uuid::new_v4().simple().to_string()[..10]);
        let me = account::sign_in(&base, &username, &uuid::Uuid::new_v4().to_string()).await?;
        let player_id = me.player_id.clone();

        // Every class and every party slot. `run.enter_maze` CLAMPS a party to what the
        // account owns, so without this a four-hero request silently collapses to one
        // Explorer — the composition would look honoured and simply not be.
        let keys: Vec<String> = boot.unlocks.clone().unwrap_or_else(|| {
            meld_proto::unlocks::UNLOCKS
                .iter()
                .map(|u| u.key.to_string())
                .collect()
        });
        if let (Ok(pid), false) = (uuid::Uuid::parse_str(&player_id), keys.is_empty()) {
            let _ = built.db.grant_unlocks(pid, &keys).await;
        }

        let mut dive = json!({"tutorial": boot.tutorial, "party": boot.party});
        if let Some(d) = &boot.delve {
            dive["dungeon_mode"] = json!(true);
            dive["delve"] = json!(d);
            dive["conditions"] = json!(boot.conditions);
        }
        let link = Link::open(&base, me, Entry::Dive(dive)).await?;
        let session = Session { pilot: tokio::spawn(pilot(link.clone())), link, boot, addr, _shutdown: Some(shutdown) };
        // A dive that never starts is the difference between "the game is hard" and "the
        // harness is broken", so surface it here rather than in whatever tool asks next.
        session
            .wait_until(Duration::from_secs(180), |s| s.run_active || s.run_result.is_some())
            .await;
        if !session.state.lock().await.run_active {
            return Err("the run never started (no run.started within 180s)".into());
        }
        session.first_sight().await;
        Ok(session)
    }

    /// Play on somebody's running server (`AX-8`): in the lobby with this code, or in one
    /// of our own that others can join.
    pub async fn join(server: &str, name: &str, code: Option<String>, party: Vec<String>) -> Result<Session, String> {
        let base = account::base_of(server)?;
        let me = account::sign_in_as_agent(&base, name).await?;
        let link = Link::open(&base, me, Entry::Lobby { code: code.clone(), party: party.clone() }).await?;
        let wanted = code.as_deref().map(|c| c.trim().to_uppercase());
        let elsewhere = |s: &State| wanted.as_ref().is_some_and(|w| s.lobby.code != *w);
        let session = Session {
            pilot: tokio::spawn(pilot(link.clone())),
            link,
            boot: Boot { party: party.clone(), ..Boot::default() },
            addr: base,
            _shutdown: None,
        };
        session
            .wait_until(Duration::from_secs(10), |s| !s.lobby.members.is_empty() || s.refused.is_some() || s.gone)
            .await;
        // A dropped connection keeps its seat, so this may be an older group's.
        let mut st = session.state.lock().await;
        if !st.lobby.members.is_empty() && elsewhere(&st) {
            st.refused = None;
            st.lobby = Default::default();
            drop(st);
            session.send(json!({ "type": "lobby.leave", "payload": {} }));
            for v in (Entry::Lobby { code, party }).opening() {
                session.send(v);
            }
            session.wait_until(Duration::from_secs(10), |s| !elsewhere(s) || s.refused.is_some() || s.gone).await;
            st = session.state.lock().await;
        }
        if !st.lobby.members.is_empty() {
            // The ready goes out on the server's answer, so what is reported is after it.
            drop(st);
            session.wait_until(Duration::from_secs(3), |s| !s.lobby.waits_for(&s.player_id) || s.gone).await;
            st = session.state.lock().await;
        }
        if st.lobby.members.is_empty() {
            return Err(st.refused.clone().unwrap_or_else(|| "the server never answered".to_string()));
        }
        drop(st);
        Ok(session)
    }
}

impl Link {
    /// `run.started` precedes the first snapshot by a tick, so an opening view taken on it
    /// alone is of an empty world, which reads exactly like one that failed to generate.
    pub async fn first_sight(&self) {
        self.wait_until(Duration::from_secs(5), |s| !s.entities.is_empty() && !s.heroes.is_empty()).await;
    }

    pub fn drive(&self) -> Driving {
        self.driven.fetch_add(1, Ordering::SeqCst);
        Driving(self.driven.clone())
    }

    pub fn is_driven(&self) -> bool {
        self.driven.load(Ordering::SeqCst) > 0
    }

    async fn open(base: &str, me: account::SignedIn, entry: Entry) -> Result<Link, String> {
        let (mut ws, _) = connect_async(format!("{}/v1/realtime", base.replacen("http", "ws", 1)))
            .await
            .map_err(|e| format!("realtime connect: {e}"))?;

        let state = Arc::new(Mutex::new(State { player_id: me.player_id, ..Default::default() }));
        let bump = Arc::new(Notify::new());
        let (tx, mut rx) = mpsc::unbounded_channel::<Cmd>();
        let ticket = me.ticket;
        let st = state.clone();
        let nudge = bump.clone();
        tokio::spawn(async move {
            let mut seq = 1u32;
            let mut input_seq = 0u32;
            let mut steer = Steer::Stop;
            let _ = send_env(
                &mut ws,
                &mut seq,
                json!({"type":"session.authenticate",
                       "payload":{"ticket":ticket,"resume":null}}),
            )
            .await;

            let mut mover = tokio::time::interval(Duration::from_millis(80));
            mover.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                tokio::select! {
                    cmd = rx.recv() => {
                        match cmd {
                            None => break,
                            Some(Cmd::Steer(s)) => {
                                let mut g = st.lock().await;
                                g.steering = match &s {
                                    Steer::Stop => String::new(),
                                    Steer::Dir(x, y) => format!("heading ({x:.2}, {y:.2})"),
                                    Steer::Toward(id) => format!("walking at {id}"),
                                    Steer::At(x, y) => format!("walking to ({x:.0}, {y:.0})"),
                                };
                                steer = s;
                            }
                            Some(Cmd::Send(v)) => { let _ = send_env(&mut ws, &mut seq, v).await; }
                        }
                    }
                    _ = mover.tick() => {
                        let heading = {
                            let g = st.lock().await;
                            if g.in_battle() || !g.run_active { None } else { heading_for(&g, &steer) }
                        };
                        if let Some((dx, dy)) = heading {
                            input_seq += 1;
                            let _ = send_env(&mut ws, &mut seq, json!({"type":"movement.move_intent",
                                "payload":{"input_seq":input_seq,"move_dir":{"x":dx,"y":dy},
                                           "client_pos":{"x":0.0,"y":0.0}}})).await;
                        }
                    }
                    msg = ws.next() => {
                        let t = match msg {
                            Some(Ok(Message::Text(t))) => t,
                            Some(Ok(Message::Ping(_) | Message::Pong(_) | Message::Binary(_))) => continue,
                            _ => {
                                st.lock().await.hang_up();
                                nudge.notify_waiters();
                                break;
                            }
                        };
                        let Ok(v) = serde_json::from_str::<Value>(&t) else { continue };
                        let mut g = st.lock().await;
                        let dive = apply(&mut g, &v);
                        let ready = v["type"] == "lobby.state" && g.lobby.waits_for(&g.player_id);
                        drop(g);
                        if ready {
                            let ready = json!({ "type": "lobby.ready", "payload": { "ready": true } });
                            let _ = send_env(&mut ws, &mut seq, ready).await;
                        }
                        if dive {
                            for v in entry.opening() {
                                let _ = send_env(&mut ws, &mut seq, v).await;
                            }
                        }
                        nudge.notify_waiters();
                    }
                }
            }
        });

        Ok(Link { state, bump, tx, driven: Arc::new(AtomicUsize::new(0)) })
    }

    pub fn send(&self, v: Value) {
        let _ = self.tx.send(Cmd::Send(v));
    }

    pub fn steer(&self, s: Steer) {
        let _ = self.tx.send(Cmd::Steer(s));
    }

    /// Block until `cond` holds or `budget` runs out. Returns whether it held.
    ///
    /// Registers for the wake-up BEFORE testing the condition, so a message that lands
    /// between the test and the wait is not missed — the bug that makes this kind of
    /// helper hang forever roughly one time in fifty.
    pub async fn wait_until<F>(&self, budget: Duration, mut cond: F) -> bool
    where
        F: FnMut(&State) -> bool,
    {
        let deadline = tokio::time::Instant::now() + budget;
        loop {
            let waiter = self.bump.notified();
            let held = self.state.lock().await;
            let ok = cond(&held);
            drop(held);
            if ok {
                return true;
            }
            let left = deadline.saturating_duration_since(tokio::time::Instant::now());
            if left.is_zero() {
                return false;
            }
            let _ = tokio::time::timeout(left, waiter).await;
        }
    }
}

type Ws = tokio_tungstenite::WebSocketStream<
    tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
>;

async fn send_env(ws: &mut Ws, seq: &mut u32, v: Value) -> Result<(), ()> {
    let env = json!({"type": v["type"], "seq": *seq, "ts": 0, "payload": v["payload"]});
    *seq += 1;
    ws.send(Message::Text(env.to_string())).await.map_err(|_| ())
}

fn set_or_clear(key: &str, val: Option<String>) {
    match val {
        Some(v) => std::env::set_var(key, v),
        None => std::env::remove_var(key),
    }
}

/// The direction to walk this tick, or `None` to stand still.
fn heading_for(s: &State, steer: &Steer) -> Option<(f64, f64)> {
    match steer {
        Steer::Stop => None,
        Steer::Dir(x, y) => Some((*x, *y)),
        Steer::At(x, y) => {
            let (dx, dy) = (x - s.pos.0, y - s.pos.1);
            let d = (dx * dx + dy * dy).sqrt();
            (d > 0.3).then_some((dx / d, dy / d))
        }
        Steer::Toward(id) => {
            // A target that has left the snapshot is a target that has been fought, felled
            // or culled — keep walking at its last known spot and the avatar marches into
            // the fog, so stop instead.
            let e = s.ent(id)?;
            let (dx, dy) = (e.x - s.pos.0, e.y - s.pos.1);
            let d = (dx * dx + dy * dy).sqrt();
            if d < 1e-6 {
                return None;
            }
            Some((dx / d, dy / d))
        }
    }
}

/// Fold one authoritative message into the state. Returns true when it is time to dive.
pub(crate) fn apply(s: &mut State, v: &Value) -> bool {
    let p = &v["payload"];
    let empty: Vec<Value> = Vec::new();
    match v["type"].as_str().unwrap_or("") {
        "session.authenticated" => return true,
        "session.error" => {
            let why = p["message"].as_str().unwrap_or("?").to_string();
            s.note(format!("! server refused: {why}"));
            s.refused = Some(why);
        }
        "lobby.state" => {
            let was = std::mem::replace(&mut s.lobby, Lobby::read(p));
            if was.describe() != s.lobby.describe() {
                let line = s.lobby.describe();
                s.tell(line);
            }
        }
        "lobby.closed" => {
            s.lobby = Lobby::default();
            let put_out = p["kicked"].as_bool().unwrap_or(false);
            s.tell(if put_out { "the leader put you out of the lobby" } else { "you are out of the lobby" }.to_string());
        }
        "lobby.invited" => {
            let text = |k: &str| p[k].as_str().unwrap_or("?");
            let line = format!("{} asks you into their lobby: join_game with code {}", text("from"), text("code"));
            s.tell(line);
        }
        "world.snapshot" => {
            let mut ents = Vec::new();
            let floor = p["fog"]["floor"].as_i64();
            s.floor = floor;
            for e in p["entities"].as_array().unwrap_or(&empty) {
                let id = e["entity_id"].as_str().unwrap_or_default().to_string();
                let (x, y) = (
                    e["position"]["x"].as_f64().unwrap_or(0.0),
                    e["position"]["y"].as_f64().unwrap_or(0.0),
                );
                if id == s.player_id {
                    s.pos = (x, y);
                }
                let state = e["avatar_state"].as_str().unwrap_or_default();
                if state == "stair" {
                    s.stairs.insert(id.clone());
                }
                if let Some(n) = floor {
                    if state.starts_with("obstacle:dungeon_wall") {
                        s.walls.insert((n, x.floor() as i64, y.floor() as i64));
                    } else if s.lobby.members.iter().any(|m| m.id == id) {
                        s.last_seen.insert(id.clone(), (n, x, y));
                    }
                }
                ents.push(Ent {
                    id,
                    state: e["avatar_state"].as_str().unwrap_or_default().to_string(),
                    x,
                    y,
                    level: e["mob_level"].as_i64().unwrap_or(0),
                    encounter_class: e["encounter_class"].as_str().unwrap_or("standard").to_string(),
                    elevation: e["level"].as_i64().unwrap_or(0),
                    hp: e["hp"].as_i64().unwrap_or(0),
                    max_hp: e["max_hp"].as_i64().unwrap_or(0),
                    player: e["player_name"].as_str().zip(e["player_class"].as_str()).map(|(n, c)| (n.to_string(), c.to_string())),
                });
            }
            s.entities = ents;
            if let Some(cells) = p["fog"]["cells"].as_str() {
                let n = |k: &str| p["fog"][k].as_i64().unwrap_or(0);
                let (floor, x0, y0, w) = (n("floor"), n("x0"), n("y0"), n("w").max(1));
                for (i, c) in cells.chars().enumerate() {
                    let cell = (floor, x0 + i as i64 % w, y0 + i as i64 / w);
                    if c != '0' && s.explored.insert(cell) {
                        s.newly_explored.push(cell);
                    }
                }
            }
        }
        "run.started" => {
            s.run_active = true;
            s.path = p["path"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|q| Some((q["x"].as_f64()?, q["y"].as_f64()?)))
                        .collect()
                })
                .unwrap_or_default();
            s.base_level = p["base_run_level"].as_i64().unwrap_or(1) as i32;
            s.explored.clear();
            s.walls.clear();
            s.last_seen.clear();
            s.tried_chests.clear();
            s.stairs.clear();
            if s.orders.duty == Duty::Off && !s.lobby.members.is_empty() {
                s.orders.duty = s.lobby.first_duty(&s.player_id);
            }
            s.tell(format!("dive started — heroes at level {}", s.base_level));
        }
        "run.party" => {
            if let Some(h) = p["heroes"].as_array() {
                s.heroes = h.clone();
            }
        }
        "run.pouches" => {
            let mut out: Vec<Vec<(String, i64)>> = Vec::new();
            for pv in p["pouches"].as_array().unwrap_or(&empty) {
                let slot = pv["hero_slot"].as_i64().unwrap_or(0).max(0) as usize;
                if out.len() <= slot {
                    out.resize(slot + 1, Vec::new());
                }
                out[slot] = pv["items"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .map(|i| {
                                (
                                    i["item_kind"].as_str().unwrap_or("?").to_string(),
                                    i["quantity"].as_i64().unwrap_or(0),
                                )
                            })
                            .collect()
                    })
                    .unwrap_or_default();
            }
            s.pouches = out;
        }
        // A streamed section extends the trail; without this the path runs out at the end of
        // the initial chain and travel goes blind again exactly when it gets interesting.
        "world.terrain_section" => {
            for q in p["path"].as_array().unwrap_or(&empty) {
                if let (Some(x), Some(y)) = (q["x"].as_f64(), q["y"].as_f64()) {
                    s.path.push((x, y));
                }
            }
        }
        // The banner-less copy at connect is the account's inventory, not news.
        "run.unlocked" if p["banner"].as_bool().unwrap_or(false) => {
            for u in p["unlocks"].as_array().unwrap_or(&empty) {
                s.note(format!(
                    "*** UNLOCKED: {} ***",
                    u["name"].as_str().unwrap_or("?")
                ));
            }
        }
        "world.dungeon_scene" => {
            s.scene = p.clone();
            if p["active"].as_bool().unwrap_or(false) {
                let number = p["number"].as_i64().filter(|n| *n > 0).unwrap_or(p["floor"].as_i64().unwrap_or(0) + 1);
                let level = match (p["level"].as_i64(), p["levels"].as_i64()) {
                    (Some(l), Some(of)) => format!(", level {l} of {of}"),
                    _ => String::new(),
                };
                s.tell(format!("now on floor {number}{level} ({})", p["theme"].as_str().unwrap_or("?")));
            }
        }
        "world.floor_goal" => {
            s.floor_goal = p.clone();
            let mut goal = Vec::new();
            if let Some(b) = p["boss_beaten"].as_bool() {
                goal.push(format!("boss {}", if b { "beaten" } else { "standing" }));
            }
            if let Some(l) = p["reach_level"].as_u64() {
                goal.push(format!("reach level {l} (one hero)"));
            }
            if let Some(n) = p["elites_left"].as_u64() {
                let way = p["elite_way"].as_str().map(|w| format!(", nearest {w}")).unwrap_or_default();
                goal.push(format!("hunt the elites: {n} left{way}"));
            }
            if p["shop"].as_bool() == Some(true) {
                goal.push("a SHOP floor: interact shop at a dvendor-* (innkeeper, apothecary, shopkeeper, smith, bounties, trader) to see what they have, then buy by item_kind".to_string());
            }
            let hold = p["survive_ms"].is_u64();
            if let Some(ms) = p["remaining_ms"].as_u64() {
                goal.push(format!("{}s {}", ms / 1000, if hold { "to hold" } else { "left" }));
            } else if hold {
                goal.push("hold out".to_string());
            }
            if !goal.is_empty() {
                let open = p["way_on_open"].as_bool().unwrap_or(false);
                let at = match p["levels"].as_i64() {
                    Some(of) => format!(" on level {of}"),
                    None => String::new(),
                };
                let line = format!(
                    "floor goal: {} — way on{at} {}",
                    goal.join(", "),
                    if open { "OPEN" } else { "shut" }
                );
                if s.last_goal != line {
                    s.last_goal = line.clone();
                    s.note(line);
                }
            }
        }
        "run.shop_stock" => {
            let rows: Vec<String> = p["rows"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .map(|r| format!("{} {}", r["item_kind"].as_str().unwrap_or("?"), r["price"]))
                        .collect()
                })
                .unwrap_or_default();
            s.note(format!("shop ({} chits carried): {}", p["chits"], rows.join(", ")));
        }
        "run.perks" => {
            s.perks = p["perks"]
                .as_array()
                .map(|a| a.iter().map(|x| x.to_string()).collect())
                .unwrap_or_default();
        }
        // `{new_run_level, levels_gained, heroes: [{slot, name, level, ..}]}` — it read
        // `hero_slot`/`level` off the top, which do not exist, so every level-up a played
        // session ever logged was "hero 0 is now 0".
        "run.level_up" => {
            for h in p["heroes"].as_array().unwrap_or(&empty) {
                s.note(format!(
                    "level up: hero {} ({}) is now L{}",
                    h["slot"].as_i64().unwrap_or(0),
                    h["name"].as_str().unwrap_or("?"),
                    h["level"].as_i64().unwrap_or(0)
                ));
            }
        }
        // The wire shape is `{changes: [{item, delta, cause}], chits_delta, gear_added}`
        // — NOT `{added, removed}` with a `count`, which is what this read for as long as
        // it has existed. Both lookups missed silently (`unwrap_or(&empty)`), so the
        // harness reported an empty bag no matter what you gathered, and every
        // measurement of gathering, loot or spending taken through it was blind.
        // Mirrors `meld-client`'s parser, which is the known-good reader of this message.
        "run.backpack_update" => {
            for ch in p["changes"].as_array().unwrap_or(&empty) {
                let k = ch["item"]["item_kind"].as_str().unwrap_or("").to_string();
                let n = ch["item"]["quantity"].as_i64().unwrap_or(0);
                if k.is_empty() || n == 0 {
                    continue;
                }
                if ch["delta"].as_str() == Some("removed") {
                    *s.backpack.entry(k.clone()).or_insert(0) -= n;
                    s.note(format!("-{n} {k}"));
                } else {
                    *s.backpack.entry(k.clone()).or_insert(0) += n;
                    s.note(format!("+{n} {k}"));
                }
            }
            s.backpack.retain(|_, n| *n > 0);
            s.chits += p["chits_delta"].as_i64().unwrap_or(0);
            match p["chits_delta"].as_i64().unwrap_or(0) {
                0 => {}
                c => s.note(format!("{c:+} chits")),
            }
        }
        // `name`/`progress`/`target`, not `hunt_key`/`goal`. Both wrong lookups failed
        // silently, so every hunt credit printed "hunt ?: 1/0" — the same shape as the
        // backpack bug: a field name nobody checked against the wire.
        "run.hunt_progress" => s.note(format!(
            "hunt {}: {}/{}{}",
            p["name"].as_str().unwrap_or("?"),
            p["progress"].as_i64().unwrap_or(0),
            p["target"].as_i64().unwrap_or(0),
            if p["complete"].as_bool().unwrap_or(false) { " COMPLETE" } else { "" }
        )),
        "run.channel_started" => {
            s.note(format!("channel: {}", p["kind"].as_str().unwrap_or("working")))
        }
        "run.channel_interrupted" => s.note("channel interrupted"),
        "chat.line" => {
            let who = p["username"].as_str().unwrap_or("?");
            let text = p["text"].as_str().unwrap_or("");
            let line = match (p["channel"].as_str(), p["to"].as_str()) {
                (Some("whisper"), Some(to)) => format!("<{who} to {to}> {text}"),
                (Some(room @ ("group" | "guild")), _) => format!("<{who}, {room}> {text}"),
                _ => format!("<{who}> {text}"),
            };
            // Kept apart from the event log as well as in it: everything else in that log
            // is the world reporting itself, and a person talking to you must not scroll
            // past inside a wall of damage numbers.
            s.chat.push(line.clone());
            if p["player_id"].as_str() == Some(s.player_id.as_str()) {
                s.note(line);
            } else {
                s.tell(line);
            }
        }
        "chat.refused" => s.note(format!("not said: {}", p["why"].as_str().unwrap_or("?"))),
        "run.world_end_felled" => {
            let omen = p["omen"].as_str().unwrap_or("").to_string();
            let ms = p["clear_ms"].as_i64().unwrap_or(0);
            let pieces = p["pieces"].as_i64().unwrap_or(0);
            s.note(format!(
                "*** THE END FIGHT IS DOWN *** {pieces} insured pieces, cleared in {:.1}s",
                ms as f64 / 1000.0
            ));
            s.note(format!("omen: {omen}"));
            s.world_end = Some(omen);
        }
        // The terminal message for ONE member. `run.ended` closes the whole instance and
        // does not arrive for a solo extraction at all, so watching only for that leaves a
        // successful dive looking like a channel that silently did nothing.
        "run.member_result" => {
            // Orders are for one run: who is playing and who is watching may change.
            s.orders.duty = Duty::Off;
            let r = p["result"].as_str().unwrap_or("?").to_string();
            let banked: Vec<String> = p["banked"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .map(|i| {
                            format!(
                                "{}x {}",
                                i["count"].as_i64().unwrap_or(1),
                                i["item_kind"].as_str().unwrap_or("?")
                            )
                        })
                        .collect()
                })
                .unwrap_or_default();
            s.note(format!(
                "run {r} at d{}{}",
                p["max_distance_reached"].as_i64().unwrap_or(0),
                if banked.is_empty() {
                    String::new()
                } else {
                    format!(" — banked {}", banked.join(", "))
                }
            ));
            s.run_active = false;
            s.run_result = Some(r);
            s.news += 1;
        }
        "run.ended" => {
            s.run_active = false;
            let r = p["result"].as_str().unwrap_or("?").to_string();
            s.note(format!("run ended: {r}"));
            s.run_result = Some(r);
        }
        "battle.started" => {
            let mine: Vec<String> = p["your_combatant_ids"]
                .as_array()
                .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
                .unwrap_or_default();
            let mut combatants = Vec::new();
            for a in p["allies"].as_array().unwrap_or(&empty) {
                let id = a["combatant_id"].as_str().unwrap_or_default();
                combatants.push(Comb::from_json(a, Side::Ally, mine.iter().any(|m| m == id)));
            }
            for e in p["enemies"].as_array().unwrap_or(&empty) {
                combatants.push(Comb::from_json(e, Side::Enemy, false));
            }
            let b = Battle {
                id: p["battle_id"].as_str().unwrap_or_default().to_string(),
                encounter_class: p["encounter_class"].as_str().unwrap_or("standard").to_string(),
                opening_hp: combatants
                    .iter()
                    .filter(|c| c.side == Side::Ally)
                    .map(|c| c.hp)
                    .sum(),
                combatants,
                began: Some(std::time::Instant::now()),
                ..Default::default()
            };
            // SOC-3: a WATCHED feed is somebody else's fight (or two mobs clawing at each
            // other). It arrives as the same message on purpose, so the harness sees it
            // the way the client does — but it must say so, or a spectator reads as a
            // party of zero heroes that has somehow stopped being able to act.
            if p["spectating"].as_bool().unwrap_or(false) {
                s.note(format!("WATCHING: {} in it (not your fight)", b.combatants.len()));
            } else {
                s.note(format!(
                    "battle: {} {} vs {} of yours",
                    b.enemies().len(),
                    b.encounter_class,
                    b.mine().len()
                ));
            }
            s.battle = Some(b);
        }
        // The feed closed: it finished, we walked out of range, or we asked to stop. Never
        // a `battle.ended` — a watcher earned nothing, so there is no outcome to record.
        "battle.watch_ended" => {
            s.battle = None;
            s.note(format!(
                "stopped watching ({})",
                p["reason"].as_str().unwrap_or("finished")
            ));
        }
        "battle.reinforcements" => {
            let joined = p["joining_enemies"].as_array().unwrap_or(&empty);
            if let Some(b) = s.battle.as_mut() {
                b.combatants.extend(joined.iter().map(|e| Comb::from_json(e, Side::Enemy, false)));
            }
            s.note(format!("{} more join the fight", joined.len()));
        }
        "battle.turn_ready" => {
            let id = p["combatant_id"].as_str().unwrap_or_default().to_string();
            if let Some(b) = s.battle.as_mut() {
                if b.get(&id).is_some_and(|c| c.mine) && !b.ready.contains(&id) {
                    b.ready.push(id);
                    b.my_turns += 1;
                }
            }
        }
        "battle.gauge_update" => {
            if let Some(b) = s.battle.as_mut() {
                for e in p["combatants"].as_array().unwrap_or(&empty) {
                    let id = e["combatant_id"].as_str().unwrap_or_default();
                    if let Some(c) = b.combatants.iter_mut().find(|c| c.id == id) {
                        c.hp = e["hp"].as_i64().unwrap_or(c.hp as i64) as i32;
                        c.gauge = e["gauge"].as_f64().unwrap_or(c.gauge);
                        if let Some(st) = e["statuses"].as_array() {
                            c.statuses =
                                st.iter().filter_map(|x| x.as_str().map(String::from)).collect();
                        }
                    }
                }
                b.prune_ready();
            }
        }
        "battle.telegraph_started" => s.note(format!(
            "\"{}\" — something is charging",
            p["callout_text"].as_str().unwrap_or("")
        )),
        "battle.room_pulse" => {
            if let Some(b) = s.battle.as_mut() {
                for e in p["effects"].as_array().unwrap_or(&empty) {
                    let tid = e["target_id"].as_str().unwrap_or_default();
                    if let Some(c) = b.combatants.iter_mut().find(|c| c.id == tid) {
                        c.hp = e["hp_after"].as_i64().unwrap_or(c.hp as i64) as i32;
                    }
                }
                b.prune_ready();
            }
            let line = describe_action(s, p, "", false);
            s.note(format!("the room ({}) strikes: {line}", p["room"].as_str().unwrap_or("?")));
        }
        "battle.action_resolved" => {
            let actor = p["actor_id"].as_str().unwrap_or_default().to_string();
            let auto = p["auto"].as_bool().unwrap_or(false);
            if let Some((who, skill, target)) = s.aimed.take_if(|(who, ..)| *who == actor) {
                // A heal on the caster could be its own regen ticking, so it proves nothing.
                // An empty target is a party-wide skill: it heals if anyone else gained HP.
                if target != who && p["skill_kind"].as_str() == Some(skill.as_str()) {
                    let healed = p["effects"].as_array().unwrap_or(&empty).iter().any(|e| {
                        let on = e["target_id"].as_str().unwrap_or_default();
                        e["kind"].as_str() == Some("heal")
                            && on != who
                            && (target.is_empty() || on == target)
                    });
                    s.mends.insert(skill, healed);
                }
            }
            if let Some(b) = s.battle.as_mut() {
                b.ready.retain(|r| *r != actor);
                for e in p["effects"].as_array().unwrap_or(&empty) {
                    let tid = e["target_id"].as_str().unwrap_or_default();
                    if let Some(c) = b.combatants.iter_mut().find(|c| c.id == tid) {
                        c.hp = e["hp_after"].as_i64().unwrap_or(c.hp as i64) as i32;
                    }
                }
                b.prune_ready();
            }
            let line = describe_action(s, p, &actor, auto);
            s.note(line);
        }
        "battle.ended" => {
            if let Some(mut b) = s.battle.take() {
                s.news += 1;
                b.ended = Some(p["outcome"].as_str().unwrap_or("?").to_string());
                b.loot = p["loot"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .map(|i| {
                                format!(
                                    "{}x {}",
                                    i["count"].as_i64().unwrap_or(1),
                                    i["item_kind"].as_str().unwrap_or("?")
                                )
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                // What the fight COST, beside what it paid (GR-2). A harness that cannot
                // see the bill cannot measure whether the durability sink is bearable, and
                // that is the one number this whole mechanic is tuned against.
                let worn: Vec<String> = p["gear_worn"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .map(|w| {
                                format!(
                                    "{} fell (-{} durability)",
                                    w["hero_name"].as_str().unwrap_or("?"),
                                    w["durability_lost"].as_i64().unwrap_or(0)
                                )
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                s.note(format!(
                    "battle {} after {} of your turns{}{}",
                    b.ended.clone().unwrap_or_default(),
                    b.my_turns,
                    if b.loot.is_empty() {
                        String::new()
                    } else {
                        format!(" — loot: {}", b.loot.join(", "))
                    },
                    if worn.is_empty() {
                        String::new()
                    } else {
                        format!(" — cost: {}", worn.join(", "))
                    }
                ));
                s.last_battle = Some(b);
            }
        }
        _ => {}
    }
    false
}

/// One resolved action as a line a reader can follow: who did what to whom, for how much.
fn describe_action(s: &State, p: &Value, actor: &str, auto: bool) -> String {
    // Two creatures of the same kind share a name, so an unqualified label makes a pack
    // fight unreadable: "thornback_boar -251" could be either boar, and a log you cannot
    // attribute is a log you cannot measure from. Duplicated names get their position among
    // their own kind appended — the leader and its minion become #1 and #2.
    let name = |id: &str| -> String {
        let Some(b) = s.battle.as_ref() else {
            return id.chars().take(6).collect();
        };
        let Some(c) = b.get(id) else {
            return id.chars().take(6).collect();
        };
        let same: Vec<&Comb> = b.combatants.iter().filter(|o| o.name == c.name).collect();
        if same.len() < 2 {
            return c.name.clone();
        }
        let nth = same.iter().position(|o| o.id == c.id).map(|i| i + 1).unwrap_or(0);
        format!("{}#{nth}", c.name)
    };
    let what = match p["action"].as_str().unwrap_or("") {
        "skill" => p["skill_kind"].as_str().unwrap_or("skill").to_string(),
        other => other.to_string(),
    };
    let mut parts: Vec<String> = Vec::new();
    for e in p["effects"].as_array().unwrap_or(&Vec::new()) {
        let tid = e["target_id"].as_str().unwrap_or_default();
        let kind = e["kind"].as_str().unwrap_or("");
        let amt = e["amount"].as_i64().unwrap_or(0);
        let flag = e["modifier_flag"].as_str().map(|f| format!(" [{f}]")).unwrap_or_default();
        parts.push(match kind {
            "damage" => format!(
                "{} -{amt}{flag} ({} left)",
                name(tid),
                e["hp_after"].as_i64().unwrap_or(0)
            ),
            "heal" => format!("{} +{amt}", name(tid)),
            "status" => format!("{} {}", name(tid), e["status"].as_str().unwrap_or("affected")),
            k => format!("{} {k}", name(tid)),
        });
    }
    let callout = p["callout_text"]
        .as_str()
        .map(|c| format!("\"{c}\" "))
        .unwrap_or_default();
    format!(
        "{callout}{}{} {what}{}",
        name(actor),
        if auto { " (auto)" } else { "" },
        if parts.is_empty() {
            String::new()
        } else {
            format!(" → {}", parts.join(", "))
        }
    )
}
