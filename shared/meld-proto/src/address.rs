//! A server's address as somebody types it, read the same way by the game and by an agent.

use std::net::{IpAddr, Ipv6Addr};

/// `play.example.com` as `https://play.example.com`, or none when it is no address. Without a
/// scheme, a computer nearby gets `http://` and anything on the internet gets `https://`.
pub fn base_of(typed: &str) -> Option<String> {
    let typed = typed.trim().trim_end_matches('/').to_ascii_lowercase();
    let (scheme, place) = match typed.split_once("://") {
        Some((scheme @ ("http" | "https"), place)) => (Some(scheme), place),
        Some(_) => return None,
        None => (None, typed.as_str()),
    };
    let host = host_of(place)?;
    let scheme = scheme.unwrap_or(if is_nearby(host) { "http" } else { "https" });
    Some(format!("{scheme}://{place}"))
}

/// Would a password sent here cross the internet where anybody on the way can read it?
pub fn is_exposed(base: &str) -> bool {
    base.strip_prefix("http://").and_then(host_of).is_some_and(|host| !is_nearby(host))
}

pub fn is_this_computer(base: &str) -> bool {
    let host = base.split_once("://").and_then(|(_, place)| host_of(place));
    host.is_some_and(|h| h == "localhost" || ip(h).is_some_and(|ip| ip.is_loopback()))
}

/// The host in `host` or `host:port`, with an IPv6 one in its brackets.
fn host_of(place: &str) -> Option<&str> {
    let (host, port) = match place.rfind(':') {
        Some(at) if !place.ends_with(']') => (&place[..at], Some(&place[at + 1..])),
        _ => (place, None),
    };
    if port.is_some_and(|p| !p.bytes().all(|b| b.is_ascii_digit()) || p.parse::<u16>().map_or(true, |n| n == 0)) {
        return None;
    }
    let named = host.split('.').all(|part| {
        !part.is_empty() && !part.starts_with('-') && !part.ends_with('-') && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    });
    // `127.0.0.1.18221` is a slip for `127.0.0.1:18221`, and no name ends in a number.
    let named = named && !(host.contains('.') && host.rsplit('.').next().is_some_and(|last| last.bytes().all(|b| b.is_ascii_digit())));
    (named || ip(host).is_some()).then_some(host)
}

fn ip(host: &str) -> Option<IpAddr> {
    match host.strip_prefix('[').and_then(|h| h.strip_suffix(']')) {
        Some(six) => six.parse::<Ipv6Addr>().ok().map(IpAddr::V6),
        None => host.parse().ok().filter(IpAddr::is_ipv4),
    }
}

/// This computer, the same house, or the same Tailscale network, which encrypts for itself.
fn is_nearby(host: &str) -> bool {
    match ip(host) {
        Some(IpAddr::V4(ip)) => {
            let [a, b, ..] = ip.octets();
            ip.is_loopback() || ip.is_private() || ip.is_link_local() || (a == 100 && (64..128).contains(&b))
        }
        Some(IpAddr::V6(ip)) => ip.is_loopback() || matches!(ip.segments()[0], 0xfc00..=0xfdff | 0xfe80..=0xfebf),
        None => !host.contains('.') || host.ends_with(".local"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_read_with_or_without_its_scheme() {
        for (typed, base) in [
            ("play.example.com", "https://play.example.com"),
            (" Play.Example.com/ ", "https://play.example.com"),
            ("play.example.com:8443", "https://play.example.com:8443"),
            ("http://play.example.com", "http://play.example.com"),
            ("203.0.113.9:18090", "https://203.0.113.9:18090"),
            ("127.0.0.1:18090", "http://127.0.0.1:18090"),
            ("https://localhost:8443", "https://localhost:8443"),
            ("192.168.1.20:8080", "http://192.168.1.20:8080"),
            ("100.101.102.103:8080", "http://100.101.102.103:8080"),
            ("my-mac.local:8080", "http://my-mac.local:8080"),
            ("my-mac:8080", "http://my-mac:8080"),
            ("[::1]:8080", "http://[::1]:8080"),
        ] {
            assert_eq!(base_of(typed).as_deref(), Some(base), "{typed}");
        }
    }

    #[test]
    fn what_is_no_address_is_refused() {
        for bad in ["", "https://", "http://a@b.com", "host/path", "two words", "ftp://a.com", "a.com:", "a.com:0", "a.com:99999", "a.com:80x", "a..com", "127.0.0.1.18221", "1.2.3", "::1", "a.com?x"] {
            assert_eq!(base_of(bad), None, "{bad} was taken for an address");
        }
    }

    #[test]
    fn only_plain_http_across_the_internet_is_exposed() {
        assert!(is_exposed("http://play.example.com"));
        assert!(is_exposed("http://203.0.113.9:18090"));
        for safe in ["https://play.example.com", "http://127.0.0.1:18090", "http://192.168.1.20:8080", "http://100.101.102.103"] {
            assert!(!is_exposed(safe), "{safe}");
        }
    }

    #[test]
    fn this_computer_is_known_by_all_its_names() {
        for here in ["http://127.0.0.1:18090", "http://localhost:8080", "https://localhost", "http://[::1]:80"] {
            assert!(is_this_computer(here), "{here}");
        }
        for away in ["https://play.example.com", "http://192.168.1.20", "https://localhost.example.com"] {
            assert!(!is_this_computer(away), "{away}");
        }
    }
}
