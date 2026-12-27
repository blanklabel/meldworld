//! SOC-4: talking to other players. All of it is at the Router, because only the Router sees
//! people in town, in a lobby and in every delve at once.

use std::collections::VecDeque;

use super::*;

/// What chat keeps about one player who is online.
#[derive(Default)]
pub(super) struct ChatState {
    /// Names whose lines this player is never sent.
    pub(super) blocked: Vec<String>,
    /// When they last spoke, for the flood limit.
    said: VecDeque<u64>,
    /// The same for what they asked of a group.
    asked: VecDeque<u64>,
}

/// Whether one more fits in the last `window_ms`, counting it if so.
fn in_time(past: &mut VecDeque<u64>, now: u64, window_ms: u64, most: usize) -> bool {
    while past.front().is_some_and(|at| now.saturating_sub(*at) >= window_ms) {
        past.pop_front();
    }
    let ok = past.len() < most;
    if ok {
        past.push_back(now);
    }
    ok
}

impl ChatState {
    /// Whether they may say something at `now`, counting it if so.
    fn may_speak(&mut self, now: u64, tune: &meld_balance::Chat) -> bool {
        in_time(&mut self.said, now, tune.window_ms, tune.lines_per_window)
    }

    pub(super) fn may_ask(&mut self, now: u64, tune: &meld_balance::Chat) -> bool {
        in_time(&mut self.asked, now, tune.window_ms, tune.asks_per_window)
    }
}

impl GameState {
    /// The sender's name and the time are stamped HERE. A client that supplied either would
    /// be a client that can impersonate.
    pub(super) fn handle_say(&mut self, player_id: &str, raw: RawEnvelope) -> Vec<Outgoing> {
        let seq = Some(raw.seq);
        let Ok(req) = serde_json::from_value::<wc::Say>(raw.payload) else {
            return vec![error(player_id, ErrorCode::ValidationError, "bad chat.say", seq)];
        };
        let text: String = req.text.trim().chars().filter(|c| !c.is_control()).take(wc::TEXT_MAX).collect();
        if text.is_empty() {
            return vec![error(player_id, ErrorCode::ValidationError, "nothing to say", seq)];
        }
        let refuse = |why: String| vec![out_msg(player_id, &wc::Refused { why })];
        let tune = &self.balance.chat;
        let Some(me) = self.sessions.get_mut(player_id) else { return Vec::new() };
        if !me.chat.may_speak(now_ms(), tune) {
            return refuse("You're talking too fast. Wait a moment.".into());
        }
        let username = me.username.clone();
        let mut to = None;
        let room: Vec<String> = match req.channel {
            wc::Channel::World => self.sessions.keys().cloned().collect(),
            wc::Channel::Party => {
                let here = self.whereabouts(player_id);
                self.sessions.keys().filter(|p| self.whereabouts(p) == here).cloned().collect()
            }
            wc::Channel::Group => {
                let Some(lobby) = self.player_lobby.get(player_id).and_then(|c| self.lobbies.get(c)) else {
                    return refuse("You're not in a group.".into());
                };
                lobby.members.iter().map(|m| m.player_id.clone()).collect()
            }
            wc::Channel::Guild => {
                let Some(id) = self.sessions.get(player_id).and_then(|s| s.guild) else {
                    return refuse("You're not in a guild.".into());
                };
                self.online_in(id)
            }
            wc::Channel::Whisper => {
                let asked = req.to.as_deref().unwrap_or_default().trim();
                let Some((target, name)) = self.online_called(asked) else {
                    return refuse(format!("Nobody called {asked} is online."));
                };
                if target == player_id {
                    return refuse("That's you.".into());
                }
                to = Some(name);
                vec![player_id.to_string(), target]
            }
        };
        let hears = |p: &String| {
            self.sessions.get(p).is_some_and(|s| p == player_id || !s.chat.blocked.contains(&username))
        };
        let room: Vec<&str> = room.iter().filter(|p| hears(p)).map(String::as_str).collect();
        let (tag, flag) = self.guild_marks(player_id).unzip();
        broadcast(
            room,
            &wc::Line {
                player_id: player_id.to_string(),
                username: username.clone(),
                tag,
                flag,
                text,
                channel: req.channel,
                to,
                ts: now_ms(),
            },
        )
    }

    /// The people a player is among: everybody in town, or in the same delve of the same
    /// world, or out in the open in it. Somebody watching a run is where the player they watch is.
    fn whereabouts(&self, player_id: &str) -> (Option<&str>, Option<u64>) {
        let player_id = self.run_watchers.watched_by(player_id).unwrap_or(player_id);
        let world = self.sessions.get(player_id).and_then(|s| s.world.as_deref());
        (world, self.world_of(player_id).and_then(|w| w.dungeon_of(player_id)).map(|(key, _)| key))
    }

    /// Put the name in a block as its owner spells it, since that is what is compared.
    pub(super) async fn spell_out(&mut self, raw: &mut RawEnvelope) {
        let Some(asked) = raw.payload["username"].as_str().map(|n| n.trim().to_string()) else { return };
        let known = self.db.player_called(&asked).await.ok().flatten();
        if let Some((_, name)) = known.or_else(|| self.online_called(&asked).map(|(_, n)| (Uuid::nil(), n))) {
            raw.payload["username"] = name.into();
        }
    }

    /// Never tells the person blocked: they are answered as if they had been heard.
    pub(super) fn handle_chat_block(&mut self, player_id: &str, raw: RawEnvelope) -> Vec<Outgoing> {
        let Ok(req) = serde_json::from_value::<wc::Block>(raw.payload) else {
            return vec![error(player_id, ErrorCode::ValidationError, "bad chat.block", Some(raw.seq))];
        };
        let refuse = |why: String| vec![out_msg(player_id, &wc::Refused { why })];
        let name = req.username.trim().to_string();
        if !meld_proto::limits::is_valid_username(&name) {
            return refuse(format!("There is nobody called {name}."));
        }
        let tune = &self.balance.chat;
        let Some(me) = self.sessions.get_mut(player_id) else { return Vec::new() };
        if me.username == name {
            return refuse("That's you.".into());
        }
        let had = me.chat.blocked.contains(&name);
        if had != req.blocked {
            if !me.chat.may_speak(now_ms(), tune) {
                return refuse("Wait a moment, then try again.".into());
            }
            if req.blocked && me.chat.blocked.len() >= tune.max_blocked {
                return refuse("You have blocked as many people as you can.".into());
            }
            me.chat.blocked.retain(|b| *b != name);
            if req.blocked {
                me.chat.blocked.push(name.clone());
            }
            let _ = self.db_writes.send(DbWrite::ChatBlock(player_id.to_string(), name, req.blocked));
            self.pending_guild_load.push(player_id.to_string());
        }
        self.sessions.get(player_id).map(|s| blocked_msg(player_id, s)).into_iter().collect()
    }

    pub(super) async fn load_chat_blocks(&mut self, player_id: &str, uid: Uuid) {
        let Ok(names) = self.db.get_chat_blocks(uid).await else { return };
        let Some(s) = self.sessions.get_mut(player_id) else { return };
        s.chat.blocked = names;
        let msg = blocked_msg(player_id, s);
        self.dispatch(vec![msg]);
    }

    /// Whether `player_id` has blocked whoever is called `name`.
    pub(super) fn has_blocked(&self, player_id: &str, name: &str) -> bool {
        self.sessions.get(player_id).is_some_and(|s| s.chat.blocked.iter().any(|b| b == name))
    }
}

fn blocked_msg(player_id: &str, s: &Session) -> Outgoing {
    out_msg(player_id, &wc::Blocked { names: s.chat.blocked.clone() })
}

#[cfg(test)]
mod tests {
    use super::super::sharding_tests::router;
    use super::*;
    use serde_json::json;

    fn send(g: &mut GameState, from: &str, t: &str, payload: serde_json::Value) -> Vec<Outgoing> {
        let seq = g.sessions[from].last_client_seq + 1;
        g.handle_client(from, RawEnvelope { msg_type: t.into(), seq, ts: 0, payload })
    }

    /// Who hears `text`, in order.
    fn heard(g: &mut GameState, from: &str, say: serde_json::Value) -> Vec<String> {
        let mut ids: Vec<String> = send(g, from, "chat.say", say)
            .into_iter()
            .filter(|o| o.msg_type == "chat.line")
            .map(|o| o.player_id)
            .collect();
        ids.sort();
        ids
    }

    fn why(out: &[Outgoing]) -> String {
        let o = out.iter().find(|o| o.msg_type == "chat.refused").expect("refused");
        serde_json::from_str::<serde_json::Value>(o.payload.get()).unwrap()["why"].as_str().unwrap().to_string()
    }

    /// The people you are actually among. It compared "are we both in some run" once, which
    /// leaks the moment there are two worlds.
    #[tokio::test]
    async fn party_chat_does_not_cross_worlds() {
        let (mut g, _rx, ids) = router(3).await;
        g.dive_as(vec![ids[0].clone()], &ids[0], false, Some(41));
        g.dive_as(vec![ids[1].clone()], &ids[1], false, Some(42));
        assert_eq!(heard(&mut g, &ids[0], json!({ "text": "hello" })), [ids[0].clone()]);
        assert_eq!(heard(&mut g, &ids[2], json!({ "text": "hello" })), [ids[2].clone()]);
        assert_eq!(heard(&mut g, &ids[0], json!({ "text": "hello", "channel": "world" })), ids);
    }

    #[tokio::test]
    async fn one_delve_does_not_hear_another_or_the_town() {
        let (mut g, _rx, ids) = router(4).await;
        let down = |who: &[String]| Dive { dungeon_mode: true, ..Dive::arriving(who.to_vec(), &who[0]) };
        g.form_run(down(&ids[..2]));
        g.form_run(down(&ids[2..3]));
        assert_eq!(heard(&mut g, &ids[0], json!({ "text": "hi" })), ids[..2]);
        assert_eq!(heard(&mut g, &ids[2], json!({ "text": "hi" })), ids[2..3]);
        assert_eq!(heard(&mut g, &ids[3], json!({ "text": "hi" })), ids[3..]);
    }

    #[tokio::test]
    async fn somebody_watching_a_run_talks_with_the_people_in_it() {
        let (mut g, _rx, ids) = router(3).await;
        g.dive_as(vec![ids[0].clone()], &ids[0], false, Some(41));
        let _ = g.run_watchers.start(&ids[1], &ids[0], "p0");
        assert_eq!(heard(&mut g, &ids[0], json!({ "text": "hi" })), ids[..2]);
        assert_eq!(heard(&mut g, &ids[1], json!({ "text": "hi" })), ids[..2]);
        assert_eq!(heard(&mut g, &ids[2], json!({ "text": "hi" })), ids[2..]);
        g.sessions.get_mut(&ids[1]).unwrap().chat.blocked.push("p0".into());
        assert_eq!(heard(&mut g, &ids[0], json!({ "text": "hi" })), ids[..1]);
    }

    #[tokio::test]
    async fn a_group_hears_each_other_wherever_they_are_and_nobody_else_does() {
        let (mut g, _rx, ids) = router(3).await;
        let out = send(&mut g, &ids[0], "chat.say", json!({ "text": "hi", "channel": "group" }));
        assert_eq!(why(&out), "You're not in a group.");
        send(&mut g, &ids[0], "lobby.create", json!({ "dungeon_mode": true }));
        let code = g.player_lobby[&ids[0]].clone();
        send(&mut g, &ids[1], "lobby.join", json!({ "code": code }));
        g.dive_as(vec![ids[0].clone()], &ids[0], false, Some(41));
        assert_eq!(heard(&mut g, &ids[0], json!({ "text": "hi", "channel": "group" })), ids[..2]);
    }

    #[tokio::test]
    async fn a_whisper_reaches_one_player_and_says_who_it_was_for() {
        let (mut g, _rx, ids) = router(3).await;
        let out = send(&mut g, &ids[0], "chat.say", json!({ "text": "psst", "channel": "whisper", "to": "P1" }));
        assert_eq!(out.len(), 2);
        for o in &out {
            let v: serde_json::Value = serde_json::from_str(o.payload.get()).unwrap();
            assert_eq!((v["to"].as_str(), v["username"].as_str()), (Some("p1"), Some("p0")));
        }
        let out = send(&mut g, &ids[0], "chat.say", json!({ "text": "psst", "channel": "whisper", "to": "nobody" }));
        assert_eq!(why(&out), "Nobody called nobody is online.");
    }

    #[tokio::test]
    async fn a_blocked_player_is_never_heard_and_is_not_told() {
        let (mut g, _rx, _) = router(0).await;
        for name in ["anna", "bert"] {
            let (tx, rx) = mpsc::channel(64);
            std::mem::forget(rx);
            let id = name.to_string();
            let ev = ServerEvent::Connected {
                player_id: id.clone(),
                username: id,
                session_id: "s".into(),
                out: tx,
            };
            g.handle_event(ev).await;
        }
        send(&mut g, "anna", "chat.block", json!({ "username": "bert", "blocked": true }));
        for say in [
            json!({ "text": "x", "channel": "world" }),
            json!({ "text": "x", "channel": "party" }),
            json!({ "text": "x", "channel": "whisper", "to": "anna" }),
        ] {
            assert_eq!(heard(&mut g, "bert", say), ["bert"]);
        }
        assert_eq!(heard(&mut g, "anna", json!({ "text": "x", "channel": "world" })), ["anna", "bert"]);
        send(&mut g, "bert", "lobby.create", json!({ "dungeon_mode": true }));
        let out = send(&mut g, "bert", "lobby.invite", json!({ "username": "anna" }));
        assert!(!out.iter().any(|o| o.player_id == "anna"), "a blocked player's invitation got through");

        send(&mut g, "anna", "chat.block", json!({ "username": "bert", "blocked": false }));
        assert_eq!(heard(&mut g, "bert", json!({ "text": "x", "channel": "world" })), ["anna", "bert"]);
    }

    #[tokio::test]
    async fn talking_too_fast_is_stopped_and_only_for_whoever_does() {
        let (mut g, _rx, ids) = router(2).await;
        let most = g.balance.chat.lines_per_window;
        let line = || json!({ "text": "spam", "channel": "world" });
        for _ in 0..most {
            assert_eq!(heard(&mut g, &ids[0], line()), ids);
        }
        assert!(why(&send(&mut g, &ids[0], "chat.say", line())).contains("too fast"));
        assert_eq!(heard(&mut g, &ids[1], line()), ids);
        let tune = g.balance.chat.clone();
        assert!(g.sessions.get_mut(&ids[0]).unwrap().chat.may_speak(now_ms() + tune.window_ms, &tune));
    }

    #[tokio::test]
    async fn a_line_is_cut_to_length_and_cannot_break_out_of_its_row() {
        let (mut g, _rx, ids) = router(1).await;
        let long = format!("a\nb\u{7}{}", "x".repeat(wc::TEXT_MAX * 2));
        let out = send(&mut g, &ids[0], "chat.say", json!({ "text": long }));
        let v: serde_json::Value = serde_json::from_str(out[0].payload.get()).unwrap();
        let said = v["text"].as_str().unwrap();
        assert!(said.starts_with("abx") && said.chars().count() == wc::TEXT_MAX);
    }

    #[tokio::test]
    async fn somebody_offline_is_blocked_whatever_case_their_name_was_typed_in() {
        let (mut g, _rx, ids) = router(1).await;
        g.db.register("Bert", &Uuid::new_v4().to_string()).await.unwrap();
        let raw = RawEnvelope {
            msg_type: "chat.block".into(),
            seq: 1,
            ts: 0,
            payload: json!({ "username": "bert", "blocked": true }),
        };
        g.handle_event(ServerEvent::Client { player_id: ids[0].clone(), raw }).await;
        assert!(g.has_blocked(&ids[0], "Bert"));
    }
}
