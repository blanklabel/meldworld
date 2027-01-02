//! Who may sign up and sign in on a server strangers can reach (`SC-35`), and the check that a
//! game is new enough for it (`SC-36`).
//!
//! A server on a player's own computer has no limits. `MELD_PUBLIC=1` turns them on, and says that
//! a web server in front of this one writes `X-Forwarded-For`. Without that server anybody could
//! write it, so the port must not be reachable any other way (host/compose.yml).

use std::collections::HashMap;
use std::net::{IpAddr, Ipv6Addr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::http::{HeaderMap, StatusCode};
use meld_balance::Auth;
use tokio::sync::{Semaphore, SemaphorePermit};

use crate::ApiReject;

#[derive(Clone, Default)]
pub struct Door(Option<Arc<Watch>>);

type Who = (Count, Option<IpAddr>);

struct Watch {
    limits: Auth,
    takes_new_accounts: bool,
    seen: Mutex<HashMap<Who, Vec<Instant>>>,
    hashing: Semaphore,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Count {
    NewAccount,
    SignIn,
    WrongPassword,
}

impl Door {
    pub fn from_env(limits: &Auth) -> Door {
        if !std::env::var("MELD_PUBLIC").is_ok_and(|v| v.trim() == "1") {
            return Door::default();
        }
        Door::watched(limits, !std::env::var("MELD_SIGNUP").is_ok_and(|v| v.trim() == "closed"))
    }

    pub fn watched(limits: &Auth, takes_new_accounts: bool) -> Door {
        Door(Some(Arc::new(Watch {
            limits: limits.clone(),
            takes_new_accounts,
            seen: Mutex::default(),
            hashing: Semaphore::new(limits.passwords_at_once),
        })))
    }

    pub(crate) fn takes_new_accounts(&self) -> Result<(), ApiReject> {
        match &self.0 {
            Some(w) if !w.takes_new_accounts => {
                Err(ApiReject::new(StatusCode::FORBIDDEN, "forbidden", "This server is not taking new accounts."))
            }
            _ => Ok(()),
        }
    }

    /// Counted before the password is looked at, so guesses sent together are all counted.
    pub(crate) fn count(&self, what: Count, headers: &HeaderMap) -> Result<(), ApiReject> {
        let Some(w) = &self.0 else { return Ok(()) };
        if w.count(what, address(headers), Instant::now()) {
            return Ok(());
        }
        Err(too_many(match what {
            Count::NewAccount => "Too many new accounts from here today. Try again tomorrow.",
            Count::SignIn => "Too many sign-ins from here. Wait a few minutes.",
            Count::WrongPassword => "Too many wrong passwords. Wait a few minutes.",
        }))
    }

    pub(crate) fn forgive(&self, what: Count, headers: &HeaderMap) {
        let Some(w) = &self.0 else { return };
        if let Some(times) = w.seen.lock().unwrap().get_mut(&(what, address(headers))) {
            times.pop();
        }
    }

    /// Scrambling a password is slow on purpose, and the game runs on the same processor.
    pub(crate) async fn turn(&self) -> Result<Option<SemaphorePermit<'_>>, ApiReject> {
        let Some(w) = &self.0 else { return Ok(None) };
        let wait = Duration::from_secs(w.limits.password_wait_secs);
        match tokio::time::timeout(wait, w.hashing.acquire()).await {
            Ok(Ok(permit)) => Ok(Some(permit)),
            _ => Err(too_many("The server is busy. Try again in a moment.")),
        }
    }
}

impl Watch {
    fn count(&self, what: Count, from: Option<IpAddr>, now: Instant) -> bool {
        let (most, window) = self.limit(what);
        let mut seen = self.seen.lock().unwrap();
        if seen.len() > FORGET_ABOVE {
            seen.retain(|(what, _), times| {
                times.last().is_some_and(|t| now.duration_since(*t) < self.limit(*what).1)
            });
        }
        let times = seen.entry((what, from)).or_default();
        times.retain(|t| now.duration_since(*t) < window);
        let allowed = times.len() < most;
        if allowed {
            times.push(now);
        }
        allowed
    }

    fn limit(&self, what: Count) -> (usize, Duration) {
        let l = &self.limits;
        let (most, secs) = match what {
            Count::NewAccount => (l.new_accounts_per_address, l.new_accounts_window_secs),
            Count::SignIn => (l.sign_ins_per_address, l.sign_in_window_secs),
            Count::WrongPassword => (l.wrong_passwords_per_address, l.sign_in_window_secs),
        };
        (most, Duration::from_secs(secs))
    }
}

/// How many addresses are remembered before the ones with nothing left to count are dropped.
const FORGET_ABOVE: usize = 10_000;

fn too_many(words: &str) -> ApiReject {
    ApiReject::new(StatusCode::TOO_MANY_REQUESTS, "rate_limit_exceeded", words)
}

/// The last address is the one our own web server wrote. Anything before it came from the caller.
/// Callers with none share one count.
fn address(headers: &HeaderMap) -> Option<IpAddr> {
    let said = headers.get_all("x-forwarded-for").iter().next_back()?.to_str().ok()?;
    let ip: IpAddr = said.rsplit(',').next()?.trim().parse().ok()?;
    Some(match ip.to_canonical() {
        // One home gets a whole /64, so each address in it would be a fresh start.
        IpAddr::V6(v6) => IpAddr::V6(Ipv6Addr::from_bits(v6.to_bits() & !u128::from(u64::MAX))),
        v4 => v4,
    })
}

/// A game that does not say is let in: test bots and older tools do not.
pub(crate) fn same_protocol(headers: &HeaderMap) -> Result<(), ApiReject> {
    use meld_proto::{PROTOCOL, PROTOCOL_HEADER};
    let said = headers.get(PROTOCOL_HEADER).and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<u32>().ok());
    let words = match said {
        Some(theirs) if theirs < PROTOCOL => "This game is too old for the server. Download the new one.",
        Some(theirs) if theirs > PROTOCOL => "This game is newer than the server. Try again later.",
        _ => return Ok(()),
    };
    Err(ApiReject::new(StatusCode::UPGRADE_REQUIRED, "update_required", words))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn from(said: &str) -> HeaderMap {
        HeaderMap::from_iter([("x-forwarded-for".parse().unwrap(), said.parse().unwrap())])
    }

    fn limits() -> Auth {
        meld_balance::Balance::load_default().unwrap().auth
    }

    #[test]
    fn only_the_address_our_web_server_wrote_counts() {
        assert_eq!(address(&from("203.0.113.7")), address(&from("1.1.1.1, 203.0.113.7")));
        assert_ne!(address(&from("203.0.113.7")), address(&from("203.0.113.8")));
        let mut two = from("203.0.113.7");
        two.append("x-forwarded-for", "203.0.113.9".parse().unwrap());
        assert_eq!(address(&two), address(&from("203.0.113.9")));
        assert_eq!(address(&HeaderMap::new()), None);
    }

    #[test]
    fn a_home_with_many_addresses_is_one_address() {
        assert_eq!(address(&from("2001:db8:1:2::1")), address(&from("2001:db8:1:2:ffff::9")));
        assert_ne!(address(&from("2001:db8:1:2::1")), address(&from("2001:db8:1:3::1")));
        assert_eq!(address(&from("::ffff:203.0.113.7")), address(&from("203.0.113.7")));
    }

    #[test]
    fn a_full_count_empties_with_time_and_is_nobody_elses() {
        let door = Door::watched(&limits(), true);
        let w = door.0.as_ref().unwrap();
        let (here, there) = (address(&from("203.0.113.7")), address(&from("203.0.113.8")));
        let (most, window) = w.limit(Count::WrongPassword);
        let start = Instant::now();
        for _ in 0..most {
            assert!(w.count(Count::WrongPassword, here, start));
        }
        assert!(!w.count(Count::WrongPassword, here, start));
        assert!(w.count(Count::WrongPassword, there, start));
        assert!(w.count(Count::NewAccount, here, start));
        assert!(w.count(Count::WrongPassword, here, start + window));
    }

    #[test]
    fn a_server_nobody_else_can_reach_has_no_limits() {
        let door = Door::default();
        for _ in 0..1000 {
            assert!(door.count(Count::NewAccount, &HeaderMap::new()).is_ok());
        }
    }
}
