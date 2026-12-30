//! In-memory credential stores: opaque session tokens (24 h) and single-use
//! realtime tickets (60 s). Opaque + server-side (D17) — clients never parse
//! them. Shared (Arc) so the realtime gateway validates against the same state.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use uuid::Uuid;

fn random_token(prefix: &str) -> String {
    // 128 bits of randomness, hex-encoded. Opaque to clients.
    let a: u64 = rand::random();
    let b: u64 = rand::random();
    format!("{prefix}{a:016x}{b:016x}")
}

/// Single-use realtime tickets consumed by `session.authenticate`.
#[derive(Clone)]
pub struct Tickets {
    inner: Arc<Mutex<HashMap<String, (Uuid, Instant)>>>,
    ttl: Duration,
}

impl Tickets {
    pub fn new(ttl_ms: i64) -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
            ttl: Duration::from_millis(ttl_ms.max(0) as u64),
        }
    }

    /// Mint a fresh ticket for `player_id`.
    pub fn mint(&self, player_id: Uuid) -> String {
        let ticket = random_token("rt-");
        let mut m = self.inner.lock().unwrap();
        m.retain(|_, (_, exp)| *exp > Instant::now());
        m.insert(ticket.clone(), (player_id, Instant::now() + self.ttl));
        ticket
    }

    /// Consume a ticket exactly once. `None` if unknown, expired, or reused.
    pub fn consume(&self, ticket: &str) -> Option<Uuid> {
        let mut m = self.inner.lock().unwrap();
        match m.remove(ticket) {
            Some((pid, exp)) if exp > Instant::now() => Some(pid),
            _ => None,
        }
    }
}

/// Opaque Bearer session tokens for the HTTP API.
///
/// `RwLock` (not `Mutex`) because `resolve` — hit on *every* authenticated HTTP
/// request — is a non-consuming read, so many requests can validate concurrently;
/// only the infrequent `mint` takes the write lock.
#[derive(Clone, Default)]
pub struct Sessions {
    inner: Arc<RwLock<HashMap<String, (Uuid, Instant)>>>,
}

impl Sessions {
    pub fn new() -> Self {
        Self::default()
    }

    /// Mint a session token valid for `ttl_secs`.
    pub fn mint(&self, player_id: Uuid, ttl_secs: i64) -> String {
        let token = random_token("mw-sess-");
        let mut m = self.inner.write().unwrap();
        m.retain(|_, (_, exp)| *exp > Instant::now());
        m.insert(
            token.clone(),
            (
                player_id,
                Instant::now() + Duration::from_secs(ttl_secs.max(0) as u64),
            ),
        );
        token
    }

    /// Resolve a token to its player id, if valid and unexpired. Non-consuming.
    pub fn resolve(&self, token: &str) -> Option<Uuid> {
        let m = self.inner.read().unwrap();
        match m.get(token) {
            Some((pid, exp)) if *exp > Instant::now() => Some(*pid),
            _ => None,
        }
    }
}

/// **WHO IS IN WHICH WORLD, FOR THE BROWSER** (`SC-9`).
///
/// The game loop owns every world and nothing else may touch them (CANON §S), but the
/// HTTP handler that renders a world list is a different task entirely — so the loop
/// PUBLISHES a read-only snapshot here each tick and the handler reads it. A snapshot
/// rather than a query: answering an HTTP request by asking the loop would put a
/// round-trip on the one task that must never wait for anything, to produce a number
/// that is a tick old either way.
///
/// ⚠️ **It is a cache, and it is allowed to be a tick stale.** Occupancy is a fact about
/// a moving world; a browser showing "3 divers" a tenth of a second late is correct
/// enough to choose by, and treating it as authoritative for anything — admission, the
/// cap, the queue — would be reading a copy to make a decision the loop owns. Admission
/// goes through `form_run`, always.
#[derive(Clone, Default)]
pub struct WorldBoard {
    inner: Arc<RwLock<Vec<meld_proto::http::WorldRow>>>,
}

impl WorldBoard {
    pub fn new() -> Self {
        Self::default()
    }

    /// Replace the published snapshot. Called by the game loop; cheap because the vector
    /// is one row per LIVE world, not per player.
    pub fn publish(&self, rows: Vec<meld_proto::http::WorldRow>) {
        *self.inner.write().unwrap() = rows;
    }

    /// The live worlds, as of the last publish.
    pub fn live(&self) -> Vec<meld_proto::http::WorldRow> {
        self.inner.read().unwrap().clone()
    }
}

/// **WHOSE VAULT GEAR CHANGED OVER HTTP AND WHOSE LIVE DIVE HAS NOT BEEN TOLD.**
///
/// The game loop refreshes a player's `gear_bonuses` from a queue it drains each tick
/// (`pending_gear_load`), and that queue was pushed to in exactly two places: a player
/// connecting, and a run forming. The Vault's equip/unequip/equip-best/repair all live on
/// the HTTP side, which had no way to reach the loop at all — so equipping a piece while
/// standing in the maze wrote Postgres, re-rendered the row as worn, and changed nothing
/// whatsoever about the hero holding it until the NEXT dive. Reported from play as gear
/// not being equippable in the field: the only honest reading of a row that lights up,
/// says it is worn, and does nothing.
///
/// The direction is the mirror of [`WorldBoard`]: that one is the loop publishing a
/// snapshot for HTTP to read, this one is HTTP leaving a note for the loop to collect.
/// Both are deliberately a handoff rather than a query, for the same reason — the loop is
/// the single task that owns all ephemeral state and must never wait on a web request.
///
/// ⚠️ **It carries a player id and nothing else, which is what keeps it safe.** The note
/// says only *this player's gear is stale*; the loop then re-reads the Vault itself,
/// through the same `equipped_gear_bonuses` path a fresh connection uses. Sending the
/// CHANGE instead would put a second copy of the equip rules on the HTTP side, and the
/// two would drift the way `GearBonus`'s two definitions already do.
#[derive(Clone, Default)]
pub struct Dirty {
    inner: Arc<Mutex<std::collections::HashSet<String>>>,
}

impl Dirty {
    pub fn new() -> Self {
        Self::default()
    }

    /// Note that `player_id`'s equipped set moved. Cheap and idempotent: a player who
    /// re-equips six times between two ticks is reloaded once.
    pub fn mark(&self, player_id: &uuid::Uuid) {
        self.inner.lock().unwrap().insert(player_id.to_string());
    }

    /// Take every player noted since the last drain. Called by the loop.
    pub fn drain(&self) -> Vec<String> {
        let mut g = self.inner.lock().unwrap();
        g.drain().collect()
    }
}

type GearSet = Arc<std::collections::HashSet<Uuid>>;

/// The stored gear each player down in a delve has with them (DG-152). The loop publishes it
/// whole, so a player who is home again is simply not in it.
#[derive(Clone, Default)]
pub struct Carried {
    inner: Arc<Mutex<HashMap<Uuid, GearSet>>>,
    anew: Arc<Mutex<std::collections::HashSet<Uuid>>>,
}

impl Carried {
    pub fn publish(&self, all: HashMap<Uuid, GearSet>, anew: std::collections::HashSet<Uuid>) {
        *self.inner.lock().unwrap() = all;
        *self.anew.lock().unwrap() = anew;
    }

    /// Whether the player is down the first delve again, in the starting kit (DG-181).
    pub fn starts_anew(&self, player_id: &Uuid) -> bool {
        self.anew.lock().unwrap().contains(player_id)
    }

    /// Everything the player can put on now, or `None` for somebody who is not in a delve.
    pub fn of(&self, player_id: &Uuid) -> Option<GearSet> {
        self.inner.lock().unwrap().get(player_id).cloned()
    }

    pub fn left_behind(&self, player_id: &Uuid, gear_id: &Uuid) -> bool {
        self.of(player_id).is_some_and(|with| !with.contains(gear_id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ticket_is_single_use() {
        let t = Tickets::new(60_000);
        let pid = Uuid::now_v7();
        let ticket = t.mint(pid);
        assert_eq!(t.consume(&ticket), Some(pid));
        assert_eq!(t.consume(&ticket), None, "second use must fail");
    }

    #[test]
    fn session_resolves_until_expiry() {
        let s = Sessions::new();
        let pid = Uuid::now_v7();
        let tok = s.mint(pid, 86_400);
        assert_eq!(s.resolve(&tok), Some(pid));
        assert_eq!(s.resolve("mw-sess-nope"), None);
    }
}
