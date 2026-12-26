//! Watching another player's whole run (`AX-8`): what they are sent, their watchers are
//! sent too, from the one place messages leave the server.

use std::collections::HashMap;

use meld_proto::realtime::{battle as wb, run as wr, Message};

use crate::game::{out_msg, Outgoing};

struct Watch {
    player: String,
    /// The watched player has been seen inside a run, so being outside one means it ended.
    begun: bool,
}

#[derive(Default)]
pub(crate) struct RunWatchers {
    by_watcher: HashMap<String, Watch>,
}

/// What belongs to the watched player's account or asks something of them, so it is not
/// part of the run a watcher is shown.
const PRIVATE: &[&str] = &[
    wr::Queued::TYPE,
    wr::QueueLeft::TYPE,
    wr::Unlocked::TYPE,
    wr::HuntProgress::TYPE,
    wr::TempoStarted::TYPE,
    wr::SmithResult::TYPE,
    wr::ShopStock::TYPE,
];

fn shown(msg_type: &str) -> bool {
    ["world.", "battle.", "run."].iter().any(|p| msg_type.starts_with(p)) && !PRIVATE.contains(&msg_type)
}

/// The same message as somebody who owns nobody in the fight reads it.
fn for_watcher(o: &Outgoing, watcher: &str) -> Option<Outgoing> {
    if !shown(o.msg_type) {
        return None;
    }
    if o.msg_type == wb::Started::TYPE {
        let mut b: wb::Started = serde_json::from_str(o.payload.get()).ok()?;
        b.spectating = true;
        b.your_combatant_id = String::new();
        b.your_combatant_ids.clear();
        return Some(out_msg(watcher, &b));
    }
    if o.msg_type == wb::Ended::TYPE {
        let b: serde_json::Value = serde_json::from_str(o.payload.get()).ok()?;
        let battle_id = b["battle_id"].as_str()?.to_string();
        return Some(out_msg(watcher, &wb::WatchEnded { battle_id, reason: "finished".to_string() }));
    }
    Some(Outgoing { player_id: watcher.to_string(), ..o.clone() })
}

fn ended(watcher: &str, player: String, reason: &str) -> Outgoing {
    out_msg(watcher, &wr::WatchingEnded { player_id: player, reason: reason.to_string() })
}

impl RunWatchers {
    pub(crate) fn start(&mut self, watcher: &str, player: &str, username: &str) -> Outgoing {
        self.by_watcher.insert(watcher.to_string(), Watch { player: player.to_string(), begun: false });
        out_msg(watcher, &wr::Watching { player_id: player.to_string(), username: username.to_string() })
    }

    pub(crate) fn is_watching(&self, watcher: &str) -> bool {
        self.by_watcher.contains_key(watcher)
    }

    pub(crate) fn watched_by(&self, watcher: &str) -> Option<&str> {
        self.by_watcher.get(watcher).map(|w| w.player.as_str())
    }

    pub(crate) fn stop(&mut self, watcher: &str, reason: &str) -> Option<Outgoing> {
        self.by_watcher.remove(watcher).map(|w| ended(watcher, w.player, reason))
    }

    pub(crate) fn forget(&mut self, watcher: &str) {
        self.by_watcher.remove(watcher);
    }

    fn of<'a>(&'a self, player: &'a str) -> impl Iterator<Item = &'a String> {
        self.by_watcher.iter().filter(move |(_, w)| w.player == player).map(|(id, _)| id)
    }

    pub(crate) fn with_watchers(&self, players: &[String]) -> Vec<String> {
        let watchers = players.iter().flat_map(|p| self.of(p)).cloned();
        players.iter().cloned().chain(watchers).collect()
    }

    pub(crate) fn copy_to_watchers(&self, out: Vec<Outgoing>) -> Vec<Outgoing> {
        if self.by_watcher.is_empty() {
            return out;
        }
        let mut all = Vec::with_capacity(out.len() * 2);
        for o in out {
            all.extend(self.of(&o.player_id).filter_map(|w| for_watcher(&o, w)));
            all.push(o);
        }
        all
    }

    /// End every watch whose player has gone or finished. `in_run` answers `None` for a
    /// player who is no longer connected.
    pub(crate) fn close_finished(&mut self, in_run: impl Fn(&str) -> Option<bool>) -> Vec<Outgoing> {
        let mut over = Vec::new();
        self.by_watcher.retain(|watcher, w| {
            let reason = match in_run(&w.player) {
                None => "left",
                Some(false) if w.begun => "finished",
                Some(running) => {
                    w.begun |= running;
                    return true;
                }
            };
            over.push(ended(watcher, w.player.clone(), reason));
            false
        });
        over
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(msg_type: &'static str, payload: serde_json::Value) -> Outgoing {
        Outgoing {
            player_id: "agent".to_string(),
            msg_type,
            payload: std::sync::Arc::from(serde_json::value::to_raw_value(&payload).unwrap()),
        }
    }

    fn shown_to_fan(o: Outgoing) -> Option<Outgoing> {
        let mut w = RunWatchers::default();
        w.start("fan", "agent", "Agent");
        w.copy_to_watchers(vec![o]).into_iter().find(|o| o.player_id == "fan")
    }

    #[test]
    fn a_watched_fight_offers_no_heroes_to_command() {
        let fight = wb::Started {
            battle_id: "b".to_string(),
            encounter_class: meld_proto::enums::EncounterClass::Standard,
            allies: Vec::new(),
            enemies: Vec::new(),
            your_combatant_id: "h1".to_string(),
            your_combatant_ids: vec!["h1".to_string()],
            triggered_by: None,
            spectating: false,
            opening: "rolled".to_string(),
            room: None,
            room_ms: None,
        };
        let seen = shown_to_fan(out_msg("agent", &fight)).unwrap();
        let seen: wb::Started = serde_json::from_str(seen.payload.get()).unwrap();
        assert!(seen.spectating && seen.your_combatant_ids.is_empty() && seen.your_combatant_id.is_empty());
    }

    #[test]
    fn a_watcher_is_shown_the_end_of_a_fight_and_not_the_haul() {
        let seen = shown_to_fan(raw(wb::Ended::TYPE, serde_json::json!({ "battle_id": "b", "chits_found": 9 }))).unwrap();
        assert_eq!(seen.msg_type, wb::WatchEnded::TYPE);
        assert!(!seen.payload.get().contains("chits"));
    }

    #[test]
    fn what_belongs_to_the_account_is_not_shown() {
        for t in PRIVATE.iter().copied().chain(["session.error", "lobby.state", "chat.line", "onboarding.status"]) {
            assert!(shown_to_fan(raw(t, serde_json::json!({}))).is_none(), "{t} went to a watcher");
        }
    }
}
