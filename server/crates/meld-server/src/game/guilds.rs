//! SOC-2: what the running game knows of guilds. They are kept and changed over HTTP
//! (`meld_api::guilds`), which leaves word of everybody a change touches; this reads it back and
//! tells them.

use super::*;
use meld_db::guilds::Guild;
use meld_proto::flags::Flag;
use meld_proto::guilds::Bounty;
use meld_proto::realtime::guild as wg;

/// A guild somebody online is in.
pub(super) struct Known {
    guild: Guild,
    bounties: Vec<Bounty>,
    /// Where its members were when they were last told, in the guild's order.
    shown: Vec<wl::Place>,
}

impl GameState {
    /// Read again what has changed for `pending_guild_load`, and tell everybody it is about.
    pub(super) async fn flush_guild_loads(&mut self) {
        let who = std::mem::take(&mut self.pending_guild_load);
        let mut guilds: HashSet<Uuid> = HashSet::new();
        let mut alone: Vec<String> = Vec::new();
        for pid in who {
            let Ok(uid) = Uuid::parse_str(&pid) else { continue };
            if !self.sessions.contains_key(&pid) {
                continue;
            }
            let Ok((mine, asks)) = self.db.guilds_of(uid).await else { continue };
            let Some(s) = self.sessions.get_mut(&pid) else { continue };
            s.guild = mine;
            s.guild_asks = asks
                .into_iter()
                .filter(|(_, a)| !a.invited_by.as_ref().is_some_and(|by| s.chat.blocked.contains(by)))
                .map(|(g, a)| wg::Pending {
                    id: g.id.to_string(),
                    name: g.name,
                    tag: g.tag,
                    invited_by: a.invited_by,
                })
                .collect();
            match mine {
                Some(g) => drop(guilds.insert(g)),
                None => alone.push(pid),
            }
        }
        for id in guilds {
            let bounties = self.db.guild_bounties(id).await.unwrap_or_else(|e| {
                tracing::error!("the bounties of guild {id} could not be read: {e}");
                Vec::new()
            });
            match self.db.guild(id).await {
                Ok(Some(guild)) => drop(self.guilds.insert(id, Known { guild, bounties, shown: Vec::new() })),
                Ok(None) => drop(self.guilds.remove(&id)),
                Err(e) => tracing::error!("guild {id} could not be read: {e}"),
            }
        }
        let out = alone.iter().filter_map(|p| self.guild_state(p)).collect();
        self.dispatch(out);
    }

    /// Tell each guild whose members have come, gone or changed, and forget the ones nobody
    /// online is in.
    pub(super) fn announce_guilds(&mut self) -> Vec<Outgoing> {
        let in_use: HashSet<Uuid> = self.sessions.values().filter_map(|s| s.guild).collect();
        self.guilds.retain(|id, _| in_use.contains(id));
        let mut moved: Vec<(Uuid, Vec<wl::Place>)> = Vec::new();
        for (id, k) in &self.guilds {
            let now: Vec<wl::Place> =
                k.guild.members.iter().map(|m| self.place_of(&m.player_id.to_string())).collect();
            if now != k.shown {
                moved.push((*id, now));
            }
        }
        let mut out = Vec::new();
        for (id, now) in moved {
            let Some(k) = self.guilds.get_mut(&id) else { continue };
            k.shown = now;
            out.extend(self.online_in(id).iter().filter_map(|p| self.guild_state(p)));
        }
        out
    }

    /// Everybody online whose guild is `id`.
    pub(super) fn online_in(&self, id: Uuid) -> Vec<String> {
        self.sessions.iter().filter(|(_, s)| s.guild == Some(id)).map(|(p, _)| p.clone()).collect()
    }

    /// The tag and the flag a player wears beside their name.
    pub(super) fn guild_marks(&self, player_id: &str) -> Option<(String, Flag)> {
        let id = self.sessions.get(player_id)?.guild?;
        self.guilds.get(&id).map(|k| (k.guild.tag.clone(), k.guild.flag))
    }

    /// Let every world know whose flag each of its players walks under, and how their heroes look.
    pub(super) fn hand_out_flags(&mut self) {
        for (pid, s) in &self.sessions {
            let Some(w) = s.world.as_ref().and_then(|w| self.worlds.get_mut(w)) else { continue };
            match s.guild.and_then(|id| self.guilds.get(&id)) {
                Some(k) => drop(w.flags.insert(pid.clone(), k.guild.flag)),
                None => drop(w.flags.remove(pid)),
            }
            if w.looks.get(pid) != Some(&s.wearing.heroes) {
                w.looks.insert(pid.clone(), s.wearing.heroes.clone());
            }
        }
    }

    pub(super) fn earn_renown(&self, player_id: &str, fact: &HuntFact) {
        let worth = renown_for(&self.balance.guild, fact);
        if worth > 0 && self.sessions.get(player_id).is_some_and(|s| s.guild.is_some()) {
            let _ = self.db_writes.send(DbWrite::Renown(player_id.to_string(), worth));
        }
    }

    fn guild_state(&self, player_id: &str) -> Option<Outgoing> {
        let s = self.sessions.get(player_id)?;
        let guild = s.guild.and_then(|id| self.guilds.get(&id)).and_then(|k| {
            let g = &k.guild;
            let rank = g.members.iter().find(|m| m.player_id.to_string() == player_id)?.rank;
            Some(wg::View {
                id: g.id.to_string(),
                name: g.name.clone(),
                tag: g.tag.clone(),
                flag: g.flag,
                motto: g.motto.clone(),
                joining: g.joining,
                growth: meld_api::guild_ladder(&self.balance.guild).at(g.renown),
                rank,
                members: g
                    .members
                    .iter()
                    .map(|m| wg::Member {
                        username: m.username.clone(),
                        rank: m.rank,
                        renown: m.renown,
                        place: self.place_of(&m.player_id.to_string()),
                    })
                    .collect(),
                asks: g
                    .asks
                    .iter()
                    .map(|a| wg::Asking { username: a.username.clone(), invited_by: a.invited_by.clone() })
                    .collect(),
                bounties: k.bounties.clone(),
            })
        });
        Some(out_msg(player_id, &wg::State { guild, asks: s.guild_asks.clone() }))
    }
}

/// What a feat earns its guild.
fn renown_for(tune: &meld_balance::Guild, fact: &HuntFact) -> i64 {
    match fact {
        HuntFact::FloorCleared { mark, .. } => tune.renown_per_floor * i64::from(mark.depth),
        HuntFact::DelveExtracted(mark) => tune.renown_home_per_floor * i64::from(mark.depth),
        HuntFact::Extracted(deepest) => tune.renown_home_per_100m * i64::from(deepest.max(&0) / 100),
        // A dungeon's boss is one too, so clearing the dungeon adds nothing.
        HuntFact::Felled { class, .. } if class == "gatekeeper" => tune.renown_boss,
        HuntFact::Felled { .. } | HuntFact::DungeonCleared | HuntFact::Depth(_) => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::super::sharding_tests::router;
    use super::*;
    use meld_proto::guilds::Act;
    use serde_json::{json, Value};

    struct Player {
        id: Uuid,
        name: &'static str,
        rx: mpsc::Receiver<String>,
    }

    impl Player {
        /// The last word this player had on where they stand, if there is a new one.
        fn told(&mut self) -> Option<Value> {
            let mut last = None;
            while let Ok(m) = self.rx.try_recv() {
                let v: Value = serde_json::from_str(&m).unwrap();
                if v["type"] == "guild.state" {
                    last = Some(v["payload"].clone());
                }
            }
            last
        }
    }

    async fn arrive(g: &mut GameState, name: &'static str) -> Player {
        let id = g.db.register(name, &Uuid::new_v4().to_string()).await.unwrap().player_id;
        let (out, rx) = mpsc::channel(256);
        let ev = ServerEvent::Connected {
            player_id: id.to_string(),
            username: name.into(),
            session_id: "s".into(),
            out,
        };
        g.handle_event(ev).await;
        Player { id, name, rx }
    }

    async fn pass(g: &mut GameState) {
        g.pending_guild_load.extend(g.guild_dirty.drain());
        g.flush_guild_loads().await;
        let out = g.announce_guilds();
        g.dispatch(out);
    }

    async fn does(g: &mut GameState, who: &Player, guild: Uuid, act: Act) {
        for p in g.db.act_on_guild((who.id, who.name), guild, &act, &meld_api::guild_ladder(&g.balance.guild)).await.unwrap().touched {
            g.guild_dirty.mark(&p);
        }
        pass(g).await;
    }

    fn say(g: &mut GameState, who: &Player, t: &str, payload: Value) -> Vec<Outgoing> {
        let from = who.id.to_string();
        let seq = g.sessions[&from].last_client_seq + 1;
        g.handle_client(&from, RawEnvelope { msg_type: t.into(), seq, ts: 0, payload })
    }

    #[tokio::test]
    async fn members_hear_who_joins_who_leaves_and_what_is_said() {
        let (mut g, _rx, _) = router(0).await;
        let mut anna = arrive(&mut g, "anna").await;
        let mut bert = arrive(&mut g, "bert").await;
        let mut cleo = arrive(&mut g, "cleo").await;
        pass(&mut g).await;
        assert!(anna.told().unwrap()["guild"].is_null());

        let ash = g.db.found_guild((anna.id, "anna"), "Ash", "ASH", 0).await.unwrap().id;
        g.guild_dirty.mark(&anna.id);
        does(&mut g, &anna, ash, Act::Invite { username: "bert".into() }).await;
        assert_eq!(bert.told().unwrap()["asks"][0]["invited_by"], "anna");
        does(&mut g, &bert, ash, Act::Join).await;
        for p in [&mut anna, &mut bert] {
            let s = p.told().unwrap();
            assert_eq!(s["guild"]["members"].as_array().unwrap().len(), 2, "{s}");
            assert_eq!(s["guild"]["members"][1]["place"], "town");
        }

        let out = say(&mut g, &bert, "chat.say", json!({ "text": "hi", "channel": "guild" }));
        let mut heard: Vec<_> = out.iter().map(|o| o.player_id.clone()).collect();
        heard.sort();
        let mut both = vec![anna.id.to_string(), bert.id.to_string()];
        both.sort();
        assert_eq!(heard, both);
        assert_eq!(serde_json::from_str::<Value>(out[0].payload.get()).unwrap()["tag"], "ASH");
        let flies = |o: &Outgoing| serde_json::from_str::<Value>(o.payload.get()).unwrap()["flag"].clone();
        assert_eq!(flies(&out[0]), Flag::of(ash.as_u128()).code(), "a new guild has a flag");
        does(&mut g, &anna, ash, Act::Flag { flag: Flag::of(5) }).await;
        for p in [&mut anna, &mut bert] {
            assert_eq!(p.told().unwrap()["guild"]["flag"], Flag::of(5).code());
        }
        let out = say(&mut g, &anna, "chat.say", json!({ "text": "hi", "channel": "world" }));
        assert_eq!(flies(&out[0]), Flag::of(5).code());
        let out = say(&mut g, &cleo, "chat.say", json!({ "text": "hi", "channel": "world" }));
        assert!(flies(&out[0]).is_null());
        let out = say(&mut g, &cleo, "chat.say", json!({ "text": "hi", "channel": "guild" }));
        assert_eq!(out[0].msg_type, "chat.refused");

        cleo.told();
        g.handle_event(ServerEvent::Disconnected { player_id: bert.id.to_string(), session_id: "s".into() }).await;
        pass(&mut g).await;
        assert_eq!(anna.told().unwrap()["guild"]["members"][1]["place"], "offline");
        assert!(cleo.told().is_none(), "somebody outside the guild was told about it");
        pass(&mut g).await;
        assert!(anna.told().is_none(), "told again with nothing new");

        does(&mut g, &anna, ash, Act::Disband).await;
        assert!(anna.told().unwrap()["guild"].is_null());
        assert!(g.guilds.is_empty());
    }

    #[test]
    fn deeper_floors_and_getting_home_earn_more() {
        let b = meld_balance::Balance::load_default().unwrap();
        let mark = |depth| DelveMark { delve: "underfold".into(), depth, ticks: 0 };
        let floor = |depth| renown_for(&b.guild, &HuntFact::FloorCleared { mark: mark(depth), escape: false });
        assert!(floor(5) > floor(1) && floor(1) > 0);
        assert_eq!(renown_for(&b.guild, &HuntFact::DelveExtracted(mark(0))), 0, "straight back out of the door");
        assert!(renown_for(&b.guild, &HuntFact::DelveExtracted(mark(3))) > 0);
        assert_eq!(renown_for(&b.guild, &HuntFact::Extracted(99)), 0);
        assert!(renown_for(&b.guild, &HuntFact::Extracted(100)) > 0);
    }

    #[tokio::test]
    async fn a_floor_beaten_is_told_to_the_whole_guild() {
        let (mut g, _rx, _) = router(0).await;
        let mut anna = arrive(&mut g, "anna").await;
        let mut bert = arrive(&mut g, "bert").await;
        let cleo = arrive(&mut g, "cleo").await;
        let ash = g.db.found_guild((anna.id, "anna"), "Ash", "ASH", 0).await.unwrap().id;
        g.guild_dirty.mark(&anna.id);
        does(&mut g, &anna, ash, Act::Invite { username: "bert".into() }).await;
        does(&mut g, &bert, ash, Act::Join).await;
        let before = anna.told().unwrap()["guild"]["growth"].clone();
        assert_eq!((&before["level"], &before["renown"]), (&json!(1), &json!(0)));

        let (tx, rx) = mpsc::unbounded_channel();
        g.db_writes = tx;
        let beaten = HuntFact::FloorCleared {
            mark: DelveMark { delve: "underfold".into(), depth: 4, ticks: 0 },
            escape: false,
        };
        for p in [&bert, &cleo] {
            g.credit_feat(&p.id.to_string(), &beaten);
        }
        g.db_writes = mpsc::unbounded_channel().0;
        run_db_writer(g.db.clone(), g.balance.clone(), g.gear_dirty.clone(), g.guild_dirty.clone(), rx).await;
        pass(&mut g).await;
        let worth = 4 * g.balance.guild.renown_per_floor;
        for p in [&mut anna, &mut bert] {
            let s = p.told().unwrap();
            assert_eq!(s["guild"]["growth"]["renown"], worth);
            assert_eq!(s["guild"]["members"][1]["renown"], worth);
        }
    }

    #[tokio::test]
    async fn a_bounty_is_told_to_the_whole_guild() {
        use meld_db::guild_bounties::Terms;
        use meld_db::guild_stores::Limits;
        use meld_proto::guilds::{Deal, Goods, Move, Way};

        let (mut g, _rx, _) = router(0).await;
        let mut anna = arrive(&mut g, "anna").await;
        let mut bert = arrive(&mut g, "bert").await;
        let ash = g.db.found_guild((anna.id, "anna"), "Ash", "ASH", 0).await.unwrap().id;
        g.guild_dirty.mark(&anna.id);
        does(&mut g, &anna, ash, Act::Invite { username: "bert".into() }).await;
        does(&mut g, &bert, ash, Act::Join).await;
        assert_eq!(bert.told().unwrap()["guild"]["bounties"], json!([]));

        let limits = Limits { ladder: meld_api::guild_ladder(&g.balance.guild), share: &|_| None };
        let terms = Terms { at_once: 1, days: 1 };
        g.db.bank_extraction(anna.id, &[], 50).await.unwrap();
        let put = Move { way: Way::Put, goods: Goods::Chits { amount: 50 } };
        g.db.move_goods((anna.id, "anna"), ash, &put, &limits).await.unwrap();
        let post = Deal::Post { kind: "bloom_herb".into(), amount: 10, pay: 5 };
        g.db.deal((anna.id, "anna"), ash, &post, &limits, &terms).await.unwrap();
        g.guild_dirty.mark(&anna.id);
        pass(&mut g).await;
        for p in [&mut anna, &mut bert] {
            let up = p.told().unwrap()["guild"]["bounties"].clone();
            assert_eq!((&up[0]["kind"], &up[0]["amount"], &up[0]["by"]), (&json!("bloom_herb"), &json!(10), &json!("anna")));
        }
    }

    #[tokio::test]
    async fn a_blocked_player_cannot_invite_to_a_guild() {
        let (mut g, _rx, _) = router(0).await;
        let anna = arrive(&mut g, "anna").await;
        let mut bert = arrive(&mut g, "bert").await;
        let ash = g.db.found_guild((anna.id, "anna"), "Ash", "ASH", 0).await.unwrap().id;
        say(&mut g, &bert, "chat.block", json!({ "username": "anna", "blocked": true }));
        does(&mut g, &anna, ash, Act::Invite { username: "bert".into() }).await;
        assert_eq!(bert.told().unwrap()["asks"], json!([]));
        say(&mut g, &bert, "chat.block", json!({ "username": "anna", "blocked": false }));
        pass(&mut g).await;
        assert_eq!(bert.told().unwrap()["asks"][0]["name"], "Ash");
    }

    #[test]
    fn a_boss_is_worth_the_same_wherever_it_stood_and_once() {
        let tune = &meld_balance::Balance::load_default().unwrap().guild;
        let felled = |class: &str| HuntFact::Felled { creature: "bog_stinger".into(), class: class.into() };
        assert_eq!(renown_for(tune, &felled("gatekeeper")), tune.renown_boss);
        assert_eq!(renown_for(tune, &felled("standard")), 0);
        assert_eq!(renown_for(tune, &HuntFact::DungeonCleared), 0, "its boss was counted already");
    }
}
