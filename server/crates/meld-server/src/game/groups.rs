//! SOC-1: what makes a co-op lobby a **group**. It outlives its dives, asks people in by
//! name, puts them out again, and knows where each of them is.
//!
//! Forming up and starting (`lobby.create`, `join`, `ready`, `start`) are in the parent.

use super::*;

impl GameState {
    pub(super) fn new_member(&self, player_id: &str, party: Vec<CharacterClass>) -> LobbyMember {
        LobbyMember {
            player_id: player_id.to_string(),
            username: self.sessions.get(player_id).map(|s| s.username.clone()).unwrap_or_default(),
            party,
            ready: false,
            watching: false,
            shown: self.place_of(player_id),
        }
    }

    pub(super) fn place_of(&self, player_id: &str) -> wl::Place {
        match self.sessions.get(player_id) {
            None => wl::Place::Offline,
            Some(s) if s.world.is_some() => wl::Place::Run,
            Some(_) => wl::Place::Town,
        }
    }

    /// Which delve the group goes down next, so that what it is shown is where it lands: the
    /// first one while anybody playing in it has not finished that (DG-21, the rule `form_run` holds
    /// every dive to), else the one its host named, else the one the host is steered to.
    pub(super) fn group_delve(&self, lobby: &Lobby) -> Option<String> {
        use meld_proto::delves;
        if !lobby.dungeon_mode {
            return lobby.delve.clone();
        }
        let owned = |p: &str| self.sessions.get(p)?.unlocks.as_deref();
        let playing = lobby.members.iter().filter(|m| !m.watching);
        if playing.filter_map(|m| owned(&m.player_id)).any(|o| !delves::first_delve_done(o)) {
            return Some(delves::FIRST.to_string());
        }
        lobby.delve.clone().or_else(|| Some(delves::steer(owned(&lobby.host)?).to_string()))
    }

    /// The most delve conditions the group's next run can have on: what everybody playing in it
    /// has open. Somebody whose account is still loading is not counted here; `form_run` is
    /// what refuses.
    pub(super) fn group_conditions_open(&self, lobby: &Lobby) -> u8 {
        if !meld_proto::delve_conditions::takes_them(self.group_delve(lobby).as_deref()) {
            return 0;
        }
        let playing = lobby.members.iter().filter(|m| !m.watching);
        playing.filter_map(|m| self.conditions_open_to(&m.player_id)).min().unwrap_or(0)
    }

    pub(super) fn handle_lobby_conditions(&mut self, player_id: &str, raw: RawEnvelope) -> Vec<Outgoing> {
        let seq = Some(raw.seq);
        let refuse = |code: ErrorCode, why: &str| vec![error(player_id, code, why, seq)];
        let Ok(req) = serde_json::from_value::<wl::Conditions>(raw.payload) else {
            return refuse(ErrorCode::ValidationError, "bad conditions");
        };
        let Some(code) = self.player_lobby.get(player_id).cloned() else {
            return refuse(ErrorCode::InvalidState, "You're not in a group.");
        };
        let Some(lobby) = self.lobbies.get(&code) else {
            return refuse(ErrorCode::NotFound, "There is no group with that code.");
        };
        if lobby.host != player_id {
            return refuse(ErrorCode::Forbidden, "Only the leader can do that.");
        }
        let open = self.group_conditions_open(lobby);
        if req.conditions > open {
            return refuse(ErrorCode::Forbidden, "Not everybody here has opened that yet.");
        }
        let was = lobby.conditions.min(open);
        if let Some(lobby) = self.lobbies.get_mut(&code) {
            lobby.conditions = req.conditions;
            // They were ready for another run than this one.
            for m in lobby.members.iter_mut().filter(|m| was != req.conditions && m.player_id != player_id) {
                m.ready = false;
            }
        }
        self.broadcast_lobby(&code)
    }

    pub(super) fn handle_lobby_invite(&mut self, player_id: &str, raw: RawEnvelope) -> Vec<Outgoing> {
        let seq = Some(raw.seq);
        let refuse = |code: ErrorCode, why: &str| vec![error(player_id, code, why, seq)];
        let Ok(req) = serde_json::from_value::<wl::Invite>(raw.payload) else {
            return refuse(ErrorCode::ValidationError, "bad invite");
        };
        let Some(code) = self.player_lobby.get(player_id).cloned() else {
            return refuse(ErrorCode::InvalidState, "You're not in a group.");
        };
        let asked = req.username.trim();
        let Some((target, name)) = self.online_called(asked) else {
            return refuse(ErrorCode::NotFound, &format!("Nobody called {asked} is online."));
        };
        if target == player_id {
            return refuse(ErrorCode::InvalidState, "You're already here.");
        }
        match self.player_lobby.get(&target) {
            Some(theirs) if *theirs == code => {
                return refuse(ErrorCode::InvalidState, &format!("{name} is already in your group."));
            }
            Some(_) => return refuse(ErrorCode::InvalidState, &format!("{name} is in another group.")),
            None => {}
        }
        let from = self.sessions.get(player_id).map(|s| s.username.clone()).unwrap_or_default();
        let blocked = self.has_blocked(&target, &from);
        let Some(lobby) = self.lobbies.get_mut(&code) else {
            return refuse(ErrorCode::NotFound, "There is no group with that code.");
        };
        if lobby.is_full(false) {
            return refuse(ErrorCode::InvalidState, "Your group is full.");
        }
        let asked = lobby.invited.iter().any(|(id, _)| *id == target);
        if asked && (blocked || !lobby.unshown.contains(&target)) {
            return refuse(ErrorCode::InvalidState, &format!("{name} has been asked already."));
        }
        if lobby.declined.contains(&target) {
            return refuse(
                ErrorCode::InvalidState,
                &format!("{name} said no. They can still join with the code."),
            );
        }
        if lobby.kicked.contains(&target) && lobby.host != player_id {
            return refuse(ErrorCode::Forbidden, &format!("Only the leader can ask {name} back."));
        }
        lobby.kicked.remove(&target);
        if !asked {
            lobby.invited.push((target.clone(), name));
        }
        let invited = wl::Invited {
            code: code.clone(),
            from,
            members: lobby.members.iter().map(|m| m.username.clone()).collect(),
        };
        let mut out = Vec::new();
        if blocked {
            lobby.unshown.insert(target);
        } else {
            lobby.unshown.remove(&target);
            out.push(out_msg(&target, &invited));
        }
        out.extend(self.broadcast_lobby(&code));
        out
    }

    /// Who is online under this name. Two names may differ by case alone, so the
    /// exact one wins and a near one counts only when there is a single player it could mean.
    pub(super) fn online_called(&self, name: &str) -> Option<(String, String)> {
        let found = |(id, s): (&String, &Session)| (id.clone(), s.username.clone());
        if let Some(exact) = self.sessions.iter().find(|(_, s)| s.username == name) {
            return Some(found(exact));
        }
        let mut near = self.sessions.iter().filter(|(_, s)| s.username.eq_ignore_ascii_case(name));
        let only = near.next()?;
        near.next().is_none().then(|| found(only))
    }

    pub(super) fn handle_lobby_decline(&mut self, player_id: &str, raw: RawEnvelope) -> Vec<Outgoing> {
        let Ok(req) = serde_json::from_value::<wl::Decline>(raw.payload) else {
            return vec![error(player_id, ErrorCode::ValidationError, "bad decline", Some(raw.seq))];
        };
        let Some(lobby) = self.lobbies.get_mut(&req.code) else { return Vec::new() };
        let Some(i) = lobby.invited.iter().position(|(id, _)| id == player_id) else {
            return Vec::new();
        };
        let (_, username) = lobby.invited.remove(i);
        lobby.declined.insert(player_id.to_string());
        let said_no = wl::Declined { username };
        let members: Vec<String> = lobby.members.iter().map(|m| m.player_id.clone()).collect();
        let mut out = self.broadcast_lobby(&req.code);
        out.extend(members.iter().map(|m| out_msg(m, &said_no)));
        out
    }

    pub(super) fn handle_lobby_kick(&mut self, player_id: &str, raw: RawEnvelope) -> Vec<Outgoing> {
        let seq = Some(raw.seq);
        let refuse = |code: ErrorCode, why: &str| vec![error(player_id, code, why, seq)];
        let Ok(req) = serde_json::from_value::<wl::Kick>(raw.payload) else {
            return refuse(ErrorCode::ValidationError, "bad kick");
        };
        let Some(code) = self.player_lobby.get(player_id).cloned() else {
            return refuse(ErrorCode::InvalidState, "You're not in a group.");
        };
        let Some(lobby) = self.lobbies.get_mut(&code) else {
            return refuse(ErrorCode::NotFound, "There is no group with that code.");
        };
        if lobby.host != player_id {
            return refuse(ErrorCode::Forbidden, "Only the leader can do that.");
        }
        if req.player_id == player_id {
            return refuse(ErrorCode::InvalidState, "Leave the group instead.");
        }
        if !lobby.members.iter().any(|m| m.player_id == req.player_id) {
            return refuse(ErrorCode::NotFound, "They're not in your group.");
        }
        lobby.kicked.insert(req.player_id.clone());
        self.put_out(&req.player_id, true)
    }

    pub(super) fn handle_lobby_lead(&mut self, player_id: &str, raw: RawEnvelope) -> Vec<Outgoing> {
        let seq = Some(raw.seq);
        let refuse = |code: ErrorCode, why: &str| vec![error(player_id, code, why, seq)];
        let Ok(req) = serde_json::from_value::<wl::Lead>(raw.payload) else {
            return refuse(ErrorCode::ValidationError, "bad lead");
        };
        let Some(code) = self.player_lobby.get(player_id).cloned() else {
            return refuse(ErrorCode::InvalidState, "You're not in a group.");
        };
        let Some(lobby) = self.lobbies.get_mut(&code) else {
            return refuse(ErrorCode::NotFound, "There is no group with that code.");
        };
        if lobby.host != player_id {
            return refuse(ErrorCode::Forbidden, "Only the leader can do that.");
        }
        let Some(heir) = lobby.members.iter().find(|m| m.player_id == req.player_id) else {
            return refuse(ErrorCode::NotFound, "They're not in your group.");
        };
        if !self.sessions.contains_key(&heir.player_id) {
            return refuse(ErrorCode::InvalidState, &format!("{} is offline.", heir.username));
        }
        lobby.host = req.player_id;
        self.broadcast_lobby(&code)
    }

    /// Remove a player from whatever group they're in.
    pub(super) fn leave_lobby(&mut self, player_id: &str) -> Vec<Outgoing> {
        self.put_out(player_id, false)
    }

    fn put_out(&mut self, player_id: &str, kicked: bool) -> Vec<Outgoing> {
        let Some(code) = self.player_lobby.remove(player_id) else {
            return Vec::new();
        };
        if let Some(lobby) = self.lobbies.get_mut(&code) {
            lobby.members.retain(|m| m.player_id != player_id);
        }
        let mut out = self.regroup(&code);
        if self.queues.values().flatten().any(|g| g.party.len() > 1 && g.party.iter().any(|p| p == player_id)) {
            out.extend(self.dequeue(&[player_id.to_string()], Some("left")));
        }
        out.extend(self.run_watchers.stop(player_id, "stopped"));
        if self.sessions.contains_key(player_id) {
            out.push(out_msg(player_id, &wl::Closed { kicked }));
        }
        out
    }

    /// Set a group right after somebody left it or went offline: it goes when nobody in it
    /// is online, and its host is always somebody who is.
    fn regroup(&mut self, code: &str) -> Vec<Outgoing> {
        let Some(lobby) = self.lobbies.get_mut(code) else { return Vec::new() };
        let sessions = &self.sessions;
        let Some(heir) = lobby.members.iter().find(|m| sessions.contains_key(&m.player_id)) else {
            for m in &lobby.members {
                self.player_lobby.remove(&m.player_id);
            }
            return self.lobbies.remove(code).map(|l| self.withdraw(&l.invited, &l.unshown, code)).unwrap_or_default();
        };
        if !sessions.contains_key(&lobby.host) || !lobby.members.iter().any(|m| m.player_id == lobby.host) {
            lobby.host = heir.player_id.clone();
        }
        self.broadcast_lobby(code)
    }

    fn withdraw(&self, invited: &[(String, String)], unshown: &HashSet<String>, code: &str) -> Vec<Outgoing> {
        invited
            .iter()
            .filter(|(id, _)| self.sessions.contains_key(id) && !unshown.contains(id))
            .map(|(id, _)| out_msg(id, &wl::Uninvited { code: code.to_string() }))
            .collect()
    }

    /// Somebody just took a seat in `code`: every other group's invitation to them is
    /// answered, and this group's own lapse with its last seat.
    pub(super) fn settle_invites(&mut self, code: &str, player_id: &str) -> Vec<Outgoing> {
        let mut out = self.forget_invites_to(player_id, code);
        let Some(lobby) = self.lobbies.get_mut(code) else { return out };
        lobby.invited.retain(|(id, _)| id != player_id);
        lobby.declined.remove(player_id);
        if lobby.is_full(false) {
            let lapsed = std::mem::take(&mut lobby.invited);
            let unshown = std::mem::take(&mut lobby.unshown);
            out.extend(self.withdraw(&lapsed, &unshown, code));
        }
        out
    }

    /// Take `player_id` off every invitation list but `except`'s, and tell those groups.
    fn forget_invites_to(&mut self, player_id: &str, except: &str) -> Vec<Outgoing> {
        let mut asked = Vec::new();
        for (code, l) in self.lobbies.iter_mut().filter(|(code, _)| *code != except) {
            let before = l.invited.len();
            l.invited.retain(|(id, _)| id != player_id);
            if l.invited.len() != before {
                asked.push(code.clone());
            }
        }
        asked.iter().flat_map(|code| self.broadcast_lobby(code)).collect()
    }

    /// A socket closed. The seat is kept, because a dropped connection is not a decision to
    /// leave. Called while the session still stands, so it is taken as gone here.
    pub(super) fn member_went_offline(&mut self, player_id: &str) -> Vec<Outgoing> {
        let session = self.sessions.remove(player_id);
        let mut out = self.forget_invites_to(player_id, "");
        if let Some(code) = self.player_lobby.get(player_id).cloned() {
            if let Some(m) = self.member_mut(&code, player_id) {
                m.ready = false;
                m.shown = wl::Place::Offline;
            }
            out.extend(self.regroup(&code));
        }
        if let Some(s) = session {
            self.sessions.insert(player_id.to_string(), s);
        }
        out
    }

    /// Somebody signed in again before their old connection was gone.
    pub(super) fn member_starts_over(&mut self, player_id: &str) -> Vec<Outgoing> {
        if let Some(code) = self.player_lobby.get(player_id).cloned() {
            if let Some(m) = self.member_mut(&code, player_id) {
                m.ready = false;
            }
        }
        self.forget_invites_to(player_id, "")
    }

    pub(super) fn group_of_a_returning_player(&mut self, player_id: &str) -> Vec<Outgoing> {
        let Some(code) = self.player_lobby.get(player_id).cloned() else {
            return Vec::new();
        };
        if let Some(m) = self.member_mut(&code, player_id) {
            m.shown = wl::Place::Town;
        }
        self.broadcast_lobby(&code)
    }

    fn member_mut(&mut self, code: &str, player_id: &str) -> Option<&mut LobbyMember> {
        self.lobbies.get_mut(code)?.members.iter_mut().find(|m| m.player_id == player_id)
    }

    /// The group's run has been asked for. Nothing changes if it did not start. If it did,
    /// everybody readies up afresh next time, and the place named for this run is spent:
    /// the same seed again would be the same delve again.
    pub(super) fn group_set_out(&mut self, code: &str) -> Vec<Outgoing> {
        let Some(lobby) = self.lobbies.get(code) else { return Vec::new() };
        if !lobby.members.iter().any(|m| self.in_instance(&m.player_id)) {
            return Vec::new();
        }
        if let Some(lobby) = self.lobbies.get_mut(code) {
            for m in &mut lobby.members {
                m.ready = false;
            }
            if lobby.dungeon_mode {
                lobby.seed = None;
                lobby.delve = None;
            }
        }
        self.announce_group_moves()
    }

    /// Tell each group when one of its members sets out, comes home or falls. Read off the
    /// routing entry each pass rather than sent from every way a run can end, so a new way
    /// cannot be left out.
    pub(super) fn announce_group_moves(&mut self) -> Vec<Outgoing> {
        let mut moved = Vec::new();
        for (code, lobby) in &self.lobbies {
            if lobby.members.iter().any(|m| m.shown != self.place_of(&m.player_id)) {
                moved.push(code.clone());
            }
        }
        let mut out = Vec::new();
        for code in moved {
            let places: Vec<wl::Place> =
                self.lobbies[&code].members.iter().map(|m| self.place_of(&m.player_id)).collect();
            if let Some(lobby) = self.lobbies.get_mut(&code) {
                for (m, place) in lobby.members.iter_mut().zip(places) {
                    m.shown = place;
                }
            }
            out.extend(self.broadcast_lobby(&code));
        }
        out
    }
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

    /// The payloads of type `t` that `to` was sent.
    fn told(out: &[Outgoing], to: &str, t: &str) -> Vec<serde_json::Value> {
        out.iter()
            .filter(|o| o.player_id == to && o.msg_type == t)
            .map(|o| serde_json::from_str(o.payload.get()).unwrap())
            .collect()
    }

    fn refusal(out: &[Outgoing], to: &str) -> String {
        told(out, to, "session.error").first().map(|e| e["message"].as_str().unwrap().to_string()).unwrap_or_default()
    }

    /// A dungeon-mode group of the first `n` players, led by the first.
    fn group(g: &mut GameState, ids: &[String], n: usize) -> String {
        send(g, &ids[0], "lobby.create", json!({ "dungeon_mode": true }));
        let code = g.player_lobby[&ids[0]].clone();
        for p in &ids[1..n] {
            send(g, p, "lobby.join", json!({ "code": code }));
        }
        code
    }

    fn all_ready(g: &mut GameState, who: &[String]) {
        for p in who {
            send(g, p, "lobby.ready", json!({ "ready": true }));
        }
    }

    #[tokio::test]
    async fn setting_out_takes_nobody_who_did_not_ask_to_go() {
        let (mut g, _rx, ids) = router(3).await;
        let asks = [
            json!({ "dungeon_mode": true }),
            json!({ "dungeon_mode": true, "solo": false }),
            json!({ "dungeon_mode": true, "party_ids": ids }),
        ];
        for (who, ask) in ids.iter().zip(asks) {
            let out = send(&mut g, who, "run.enter_maze", ask);
            let started = told(&out, who, "run.started");
            assert_eq!(started[0]["members"].as_array().unwrap().len(), 1);
            assert!(out.iter().all(|o| o.player_id == *who), "somebody else heard about it");
            let gone = ids.iter().filter(|p| g.in_instance(p)).count();
            assert_eq!(gone, 1 + ids.iter().position(|p| p == who).unwrap());
        }
    }

    #[tokio::test]
    async fn the_leader_can_hand_the_group_to_somebody_who_is_there() {
        let (mut g, _rx, ids) = router(3).await;
        let code = group(&mut g, &ids, 3);
        let give = |to: &str| json!({ "player_id": to });
        let out = send(&mut g, &ids[1], "lobby.lead", give(&ids[1]));
        assert_eq!(refusal(&out, &ids[1]), "Only the leader can do that.");
        g.handle_event(ServerEvent::Disconnected { player_id: ids[2].clone(), session_id: ids[2].clone() }).await;
        send(&mut g, &ids[0], "lobby.lead", give(&ids[2]));
        assert_eq!(g.lobbies[&code].host, ids[0], "handed to somebody offline");

        let out = send(&mut g, &ids[0], "lobby.lead", give(&ids[1]));
        assert_eq!(told(&out, &ids[1], "lobby.state")[0]["host_player_id"], ids[1]);
        let out = send(&mut g, &ids[0], "lobby.start", json!({}));
        assert_eq!(refusal(&out, &ids[0]), "Only the leader can start.");
    }

    #[tokio::test]
    async fn a_group_is_still_a_group_when_it_comes_home_and_goes_down_again() {
        let (mut g, _rx, ids) = router(2).await;
        let code = group(&mut g, &ids, 2);
        all_ready(&mut g, &ids);
        let out = send(&mut g, &ids[0], "lobby.start", json!({}));
        let first = g.sessions[&ids[0]].world.clone().expect("the leader is on a run");
        assert_eq!(g.sessions[&ids[1]].world.as_ref(), Some(&first));
        let state = told(&out, &ids[1], "lobby.state").pop().expect("told the group has set out");
        for m in state["members"].as_array().unwrap() {
            assert_eq!((&m["place"], &m["ready"]), (&json!("run"), &json!(false)));
        }

        g.release_from_run(&ids[1]);
        let home = told(&g.announce_group_moves(), &ids[0], "lobby.state").pop().expect("told who is home");
        assert_eq!(home["members"][1]["place"], json!("town"));
        assert!(g.announce_group_moves().is_empty(), "a move is told once");

        all_ready(&mut g, &ids[1..]);
        let early = send(&mut g, &ids[0], "lobby.start", json!({}));
        assert_eq!(refusal(&early, &ids[0]), "p0 is still on a run.");
        assert!(!refusal(&send(&mut g, &ids[0], "lobby.ready", json!({ "ready": true })), &ids[0]).is_empty());

        g.release_from_run(&ids[0]);
        assert_eq!(g.player_lobby.get(&ids[0]), Some(&code));
        all_ready(&mut g, &ids);
        send(&mut g, &ids[0], "lobby.start", json!({}));
        let second = g.sessions[&ids[0]].world.clone().expect("down again");
        assert_ne!(second, first, "a new run is a new delve");
        assert_eq!(g.sessions[&ids[1]].world.as_ref(), Some(&second));
    }

    #[tokio::test]
    async fn the_leader_turns_on_what_everybody_playing_has_open() {
        use super::super::sharding_tests::opened;
        let (mut g, _rx, ids) = router(3).await;
        for (who, n) in ids.iter().zip([4, 2, 1]) {
            g.sessions.get_mut(who).unwrap().unlocks = Some(opened(n));
        }
        let code = group(&mut g, &ids, 2);
        let set = |n: u8| json!({ "conditions": n });
        let shown = |out: &[Outgoing], who: &str| {
            let s = told(out, who, "lobby.state").pop().expect("told how the group stands");
            let n = |k: &str| s[k].as_u64().unwrap_or(0);
            (n("conditions"), n("conditions_open"))
        };
        all_ready(&mut g, &ids[..2]);
        assert_eq!(refusal(&send(&mut g, &ids[1], "lobby.conditions", set(1)), &ids[1]), "Only the leader can do that.");
        let out = send(&mut g, &ids[0], "lobby.conditions", set(3));
        assert_eq!(refusal(&out, &ids[0]), "Not everybody here has opened that yet.");
        assert!(g.lobbies[&code].members.iter().all(|m| m.ready), "a refusal changes nothing");

        let out = send(&mut g, &ids[0], "lobby.conditions", set(2));
        assert_eq!(shown(&out, &ids[1]), (2, 2));
        let ready = |g: &GameState| g.lobbies[&code].members.iter().map(|m| m.ready).collect::<Vec<_>>();
        assert_eq!(ready(&g), [true, false], "the other was ready for a run without them");

        // Somebody behind them holds it down for as long as they play.
        let out = send(&mut g, &ids[2], "lobby.join", json!({ "code": code }));
        assert_eq!(shown(&out, &ids[0]), (1, 1));
        let out = send(&mut g, &ids[2], "lobby.watch", json!({ "watching": true }));
        assert_eq!(shown(&out, &ids[0]), (2, 2));
        let out = send(&mut g, &ids[2], "lobby.watch", json!({ "watching": false }));
        assert_eq!(shown(&out, &ids[0]), (1, 1));

        all_ready(&mut g, &ids);
        send(&mut g, &ids[0], "lobby.start", json!({}));
        let world = g.sessions[&ids[2]].world.clone().expect("all three went down");
        assert_eq!(g.worlds[&world].conditions, 1);
    }

    #[tokio::test]
    async fn the_party_you_ready_up_with_is_the_one_you_bring() {
        let (mut g, _rx, ids) = router(1).await;
        group(&mut g, &ids, 1);
        send(&mut g, &ids[0], "lobby.ready", json!({ "ready": true, "party": ["psyker"] }));
        send(&mut g, &ids[0], "lobby.start", json!({}));
        assert_eq!(g.sessions[&ids[0]].character_class, CharacterClass::Psyker);
    }

    #[tokio::test]
    async fn an_invitation_is_answered_by_joining_or_by_saying_no() {
        let (mut g, _rx, ids) = router(4).await;
        let code = group(&mut g, &ids, 2);
        let out = send(&mut g, &ids[1], "lobby.invite", json!({ "username": "P2" }));
        let asked = told(&out, &ids[2], "lobby.invited").pop().expect("any member may ask, in any case");
        assert_eq!(asked, json!({ "code": code, "from": "p1", "members": ["p0", "p1"] }));
        assert_eq!(told(&out, &ids[0], "lobby.state")[0]["invited"], json!(["p2"]));
        let again = send(&mut g, &ids[0], "lobby.invite", json!({ "username": "p2" }));
        assert!(told(&again, &ids[2], "lobby.invited").is_empty(), "asked once, not once per press");
        send(&mut g, &ids[2], "lobby.join", json!({ "code": code }));
        assert!(g.lobbies[&code].invited.is_empty());

        send(&mut g, &ids[0], "lobby.invite", json!({ "username": "p3" }));
        let no = send(&mut g, &ids[3], "lobby.decline", json!({ "code": code }));
        assert_eq!(told(&no, &ids[2], "lobby.declined"), vec![json!({ "username": "p3" })]);
        let pester = send(&mut g, &ids[0], "lobby.invite", json!({ "username": "p3" }));
        assert!(told(&pester, &ids[3], "lobby.invited").is_empty(), "no means no");
        send(&mut g, &ids[3], "lobby.join", json!({ "code": code }));
        assert_eq!(g.lobbies[&code].members.len(), 4, "they may still change their mind");
    }

    #[tokio::test]
    async fn an_invitation_lapses_with_the_last_seat() {
        let (mut g, _rx, ids) = router(6).await;
        let code = group(&mut g, &ids, 3);
        send(&mut g, &ids[0], "lobby.invite", json!({ "username": "p4" }));
        let out = send(&mut g, &ids[3], "lobby.join", json!({ "code": code }));
        assert_eq!(told(&out, &ids[4], "lobby.uninvited").len(), 1);
        for (who, t, payload) in [
            (0, "lobby.invite", json!({ "username": "p5" })),
            (5, "lobby.join", json!({ "code": code })),
        ] {
            assert!(refusal(&send(&mut g, &ids[who], t, payload), &ids[who]).contains("full"));
        }
        assert_eq!(g.lobbies[&code].members.len(), 4);
    }

    #[tokio::test]
    async fn only_the_leader_puts_somebody_out_and_only_the_leader_lets_them_back() {
        let (mut g, _rx, ids) = router(3).await;
        let code = group(&mut g, &ids, 3);
        send(&mut g, &ids[1], "lobby.kick", json!({ "player_id": ids[2] }));
        assert_eq!(g.lobbies[&code].members.len(), 3, "a member is not the leader");
        all_ready(&mut g, &ids);
        send(&mut g, &ids[0], "lobby.start", json!({}));
        let run = g.sessions[&ids[2]].world.clone();

        let out = send(&mut g, &ids[0], "lobby.kick", json!({ "player_id": ids[2] }));
        assert_eq!(told(&out, &ids[2], "lobby.closed"), vec![json!({ "kicked": true })]);
        assert!(!g.player_lobby.contains_key(&ids[2]));
        assert!(run.is_some() && g.sessions[&ids[2]].world == run, "their run goes on");

        g.release_from_run(&ids[2]);
        send(&mut g, &ids[2], "lobby.join", json!({ "code": code }));
        assert_eq!(g.lobbies[&code].members.len(), 2, "the code does not undo it");
        send(&mut g, &ids[1], "lobby.invite", json!({ "username": "p2" }));
        send(&mut g, &ids[2], "lobby.join", json!({ "code": code }));
        assert_eq!(g.lobbies[&code].members.len(), 2, "nor does another member");
        send(&mut g, &ids[0], "lobby.invite", json!({ "username": "p2" }));
        send(&mut g, &ids[2], "lobby.join", json!({ "code": code }));
        assert_eq!(g.lobbies[&code].members.len(), 3);
    }

    #[tokio::test]
    async fn a_dropped_connection_keeps_its_seat_and_does_not_hold_up_the_group() {
        let (mut g, _rx, ids) = router(3).await;
        let code = group(&mut g, &ids, 2);
        send(&mut g, &ids[1], "lobby.invite", json!({ "username": "p2" }));
        let out = g.handle_event(ServerEvent::Disconnected { player_id: ids[0].clone(), session_id: ids[0].clone() }).await;
        let state = told(&out, &ids[1], "lobby.state").pop().unwrap();
        assert_eq!(state["host_player_id"], json!(ids[1]), "somebody online leads");
        assert_eq!(state["members"][0]["place"], json!("offline"));
        assert_eq!(state["members"][0]["username"], json!("p0"));

        all_ready(&mut g, &ids[1..2]);
        send(&mut g, &ids[1], "lobby.start", json!({}));
        assert!(g.sessions[&ids[1]].world.is_some(), "nobody waits for somebody who is not there");

        let (tx, _back) = mpsc::channel(64);
        let out = g
            .handle_event(ServerEvent::Connected {
                player_id: ids[0].clone(),
                username: "p0".into(),
                session_id: "again".into(),
                out: tx,
            })
            .await;
        let state = told(&out, &ids[0], "lobby.state").pop().expect("back in the group on login");
        assert_eq!((&state["code"], &state["members"][0]["place"]), (&json!(code), &json!("town")));

        g.handle_event(ServerEvent::Disconnected { player_id: ids[0].clone(), session_id: "again".into() }).await;
        let out = send(&mut g, &ids[1], "lobby.leave", json!({}));
        assert!(g.lobbies.is_empty() && g.player_lobby.is_empty(), "a group with nobody online is gone");
        assert_eq!(told(&out, &ids[2], "lobby.uninvited").len(), 1);
    }

    #[tokio::test]
    async fn a_group_moves_on_from_the_first_delve_with_its_leader() {
        use meld_proto::delves;
        let (mut g, _rx, ids) = router(2).await;
        g.sessions.get_mut(&ids[0]).unwrap().unlocks = Some(vec!["class_explorer".into()]);
        send(&mut g, &ids[0], "lobby.create", json!({ "dungeon_mode": true, "delve": delves::FIRST }));
        let code = g.player_lobby[&ids[0]].clone();
        all_ready(&mut g, &ids[..1]);
        send(&mut g, &ids[0], "lobby.start", json!({}));
        assert_eq!(g.group_delve(&g.lobbies[&code]).as_deref(), Some(delves::FIRST));
        let earned = delves::FIRST_DELVE_EARNS.iter().map(|k| k.to_string()).collect();
        g.sessions.get_mut(&ids[0]).unwrap().unlocks = Some(earned);
        assert_eq!(g.group_delve(&g.lobbies[&code]).as_deref(), Some(delves::DEEP));
        g.sessions.get_mut(&ids[1]).unwrap().unlocks = Some(vec!["class_explorer".into()]);
        send(&mut g, &ids[1], "lobby.join", json!({ "code": code }));
        assert_eq!(g.group_delve(&g.lobbies[&code]).as_deref(), Some(delves::FIRST), "a newcomer is shown the way");
    }

    #[tokio::test]
    async fn two_groups_can_stand_at_once() {
        let (mut g, _rx, ids) = router(3).await;
        for p in &ids {
            send(&mut g, p, "lobby.create", json!({}));
        }
        let codes: HashSet<&String> = ids.iter().map(|p| &g.player_lobby[p]).collect();
        assert_eq!(codes.len(), 3);
    }

    /// `n` players: the first is alone in world 8, which holds `cap`, and the rest are in line for it.
    async fn in_line(n: usize, cap: usize) -> (GameState, Vec<mpsc::Receiver<String>>, Vec<String>) {
        let (mut g, rx, ids) = router(n).await;
        let mut b = (*g.balance).clone();
        b.world.max_divers_per_world = cap;
        g.balance = Arc::new(b);
        g.dive_as(vec![ids[0].clone()], &ids[0], false, Some(8));
        g.dive_as(ids[1..].to_vec(), &ids[1], false, Some(8));
        assert_eq!(g.queues["8"][0].party, ids[1..]);
        (g, rx, ids)
    }

    #[tokio::test]
    async fn whoever_sets_out_elsewhere_gives_up_their_place_in_line() {
        let (mut g, _rx, ids) = in_line(2, 1).await;
        g.form_run(Dive { dungeon_mode: true, ..Dive::arriving(ids[1..].to_vec(), &ids[1]) });
        let delve = g.sessions[&ids[1]].world.clone();
        g.release_from_run(&ids[0]);
        g.admit_waiting();
        assert!(delve.is_some() && g.sessions[&ids[1]].world == delve, "taken out of the run they were on");
    }

    #[tokio::test]
    async fn one_who_drops_out_of_line_leaves_the_others_in_it() {
        let (mut g, _rx, ids) = in_line(3, 2).await;
        gone(&mut g, &ids[2]).await;
        g.admit_waiting();
        assert_eq!(g.sessions[&ids[1]].world.as_deref(), Some("8"), "there is room for one");
    }

    #[tokio::test]
    async fn whoever_is_put_out_of_a_group_is_out_of_its_line() {
        let (mut g, _rx, ids) = router(3).await;
        let mut b = (*g.balance).clone();
        b.world.max_divers_per_world = 2;
        g.balance = Arc::new(b);
        g.dive_as(vec![ids[2].clone()], &ids[2], false, Some(8));
        send(&mut g, &ids[0], "lobby.create", json!({ "seed": 8 }));
        let code = g.player_lobby[&ids[0]].clone();
        send(&mut g, &ids[1], "lobby.join", json!({ "code": code }));
        all_ready(&mut g, &ids[..2]);
        send(&mut g, &ids[0], "lobby.start", json!({}));
        assert_eq!(g.queues["8"][0].party.len(), 2);
        let out = send(&mut g, &ids[0], "lobby.kick", json!({ "player_id": ids[1] }));
        assert_eq!(told(&out, &ids[1], "run.queue_left").len(), 1);
        g.admit_waiting();
        assert_eq!(g.sessions[&ids[0]].world.as_deref(), Some("8"));
        assert!(g.sessions[&ids[1]].world.is_none());
    }

    #[tokio::test]
    async fn signing_in_again_ends_the_old_run_and_keeps_the_new_session() {
        let (mut g, _rx, ids) = router(2).await;
        let (tx, mut writes) = mpsc::unbounded_channel();
        g.db_writes = tx;
        let code = group(&mut g, &ids, 1);
        g.dive_as(ids.clone(), &ids[0], false, Some(8));
        let (tx, _back) = mpsc::channel(64);
        let again = ServerEvent::Connected {
            player_id: ids[0].clone(),
            username: "p0".into(),
            session_id: "again".into(),
            out: tx,
        };
        g.handle_event(again).await;
        assert!(g.worlds["8"].run.runs.iter().all(|r| r.player_id != ids[0]), "a run nobody is playing goes on");
        assert!(std::iter::from_fn(|| writes.try_recv().ok()).any(|w| matches!(w, DbWrite::BurnEphemeral(p) if p == ids[0])));
        assert_eq!(g.player_lobby.get(&ids[0]), Some(&code), "their group is kept");
        gone(&mut g, &ids[0]).await;
        assert!(g.sessions.contains_key(&ids[0]), "the old socket closing ended the new session");
    }

    #[tokio::test]
    async fn a_client_that_stops_reading_leaves_its_run_properly() {
        let (mut g, _rx, ids) = router(2).await;
        let (tx, mut writes) = mpsc::unbounded_channel();
        g.db_writes = tx;
        g.dive_as(ids.clone(), &ids[0], false, Some(8));
        for _ in 0..300 {
            let line = out_msg(&ids[0], &wl::Closed { kicked: false });
            g.dispatch(vec![line]);
        }
        g.drop_slow_clients();
        assert!(!g.sessions.contains_key(&ids[0]) && g.sessions.contains_key(&ids[1]));
        assert!(g.worlds["8"].run.runs.iter().all(|r| r.player_id != ids[0]));
        assert!(std::iter::from_fn(|| writes.try_recv().ok()).any(|w| matches!(w, DbWrite::BurnEphemeral(p) if p == ids[0])));
    }

    #[tokio::test]
    async fn whoever_is_blocked_is_answered_as_if_they_had_asked() {
        let (mut g, _rx, ids) = router(3).await;
        group(&mut g, &ids, 2);
        g.sessions.get_mut(&ids[2]).unwrap().chat.blocked.push("p0".into());
        let out = send(&mut g, &ids[0], "lobby.invite", json!({ "username": "p2" }));
        assert_eq!(refusal(&out, &ids[0]), "");
        assert_eq!(told(&out, &ids[0], "lobby.state")[0]["invited"], json!(["p2"]));
        assert!(out.iter().all(|o| o.player_id != ids[2]));
        let out = send(&mut g, &ids[1], "lobby.invite", json!({ "username": "p2" }));
        assert_eq!(told(&out, &ids[2], "lobby.invited").len(), 1, "a friend in the same group still can");
        let out = send(&mut g, &ids[1], "lobby.invite", json!({ "username": "p2" }));
        assert!(told(&out, &ids[2], "lobby.invited").is_empty());
    }

    #[tokio::test]
    async fn a_member_cannot_flood_the_group() {
        let (mut g, _rx, ids) = router(2).await;
        group(&mut g, &ids, 2);
        let mut states = 0;
        for seq in 10..510 {
            let raw = RawEnvelope { msg_type: "lobby.ready".into(), seq, ts: 0, payload: json!({ "ready": true }) };
            let out = g.handle_event(ServerEvent::Client { player_id: ids[1].clone(), raw }).await;
            states += told(&out, &ids[0], "lobby.state").len();
        }
        assert!((10..100).contains(&states), "{states}");
    }

    #[tokio::test]
    async fn a_delve_nobody_has_heard_of_is_not_passed_round() {
        let (mut g, _rx, ids) = router(1).await;
        let out = send(&mut g, &ids[0], "lobby.create", json!({ "delve": "x".repeat(5000) }));
        assert!(told(&out, &ids[0], "lobby.state")[0]["delve"].is_null());
    }

    async fn gone(g: &mut GameState, player_id: &str) {
        g.handle_event(ServerEvent::Disconnected { player_id: player_id.into(), session_id: player_id.into() }).await;
    }
}
