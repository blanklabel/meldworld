//! SOC-2: what the running game knows of guilds. They are kept and changed over HTTP
//! (`meld_api::guilds`), which leaves word of everybody a change touches; this reads it back and
//! tells them.

use super::*;
use meld_db::guilds::Guild;
use meld_proto::realtime::guild as wg;

/// A guild somebody online is in.
pub(super) struct Known {
    guild: Guild,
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
            match self.db.guild(id).await {
                Ok(Some(guild)) => drop(self.guilds.insert(id, Known { guild, shown: Vec::new() })),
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
            let nobody = now.iter().all(|p| *p == wl::Place::Offline);
            let Some(k) = self.guilds.get_mut(&id) else { continue };
            k.shown = now;
            if nobody {
                self.guilds.remove(&id);
            } else {
                out.extend(self.online_in(id).iter().filter_map(|p| self.guild_state(p)));
            }
        }
        out
    }

    /// Everybody online whose guild is `id`.
    pub(super) fn online_in(&self, id: Uuid) -> Vec<String> {
        self.sessions.iter().filter(|(_, s)| s.guild == Some(id)).map(|(p, _)| p.clone()).collect()
    }

    /// The tag a player wears beside their name.
    pub(super) fn guild_tag(&self, player_id: &str) -> Option<String> {
        let id = self.sessions.get(player_id)?.guild?;
        self.guilds.get(&id).map(|k| k.guild.tag.clone())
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
                motto: g.motto.clone(),
                joining: g.joining,
                rank,
                members: g
                    .members
                    .iter()
                    .map(|m| wg::Member {
                        username: m.username.clone(),
                        rank: m.rank,
                        place: self.place_of(&m.player_id.to_string()),
                    })
                    .collect(),
                asks: g
                    .asks
                    .iter()
                    .map(|a| wg::Asking { username: a.username.clone(), invited_by: a.invited_by.clone() })
                    .collect(),
            })
        });
        Some(out_msg(player_id, &wg::State { guild, asks: s.guild_asks.clone() }))
    }
}
