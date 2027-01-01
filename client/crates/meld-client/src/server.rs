//! Which server the game plays on: the Server box on the login screen, and where it starts.

use std::path::{Path, PathBuf};

use bevy::prelude::*;
use meld_proto::address;
use serde::{Deserialize, Serialize};

/// Our own server, where a downloaded game starts. host/meld.env.example says it too.
const OURS: &str = "play.meldworld.net";

/// Another server to start at (`MELD_DEFAULT_SERVER` while compiling), since a phone has no
/// environment to say it in. Empty starts at none.
const BUILT_FOR: Option<&str> = option_env!("MELD_DEFAULT_SERVER");

const EMPTY_PLAYS_HERE: &str = if crate::phone_keys::PHONE {
    "Leave Server empty to play on this phone."
} else {
    "Leave Server empty to play on this computer."
};

const OURS_OR_HERE: &str = if crate::phone_keys::PHONE {
    "Online. Leave the name and password empty to just play on this phone."
} else {
    "Online. Leave the name and password empty to just play on this computer."
};

#[derive(Resource, Debug)]
pub(crate) struct Server {
    /// Where an empty box plays.
    here: String,
    /// `here` is the server inside this game, which forgets every account when it closes.
    inside: bool,
    /// Where the box starts for somebody who has never changed it.
    start: String,
    /// The Server box, as typed.
    pub(crate) typed: String,
    /// Who signed in last, on a server that keeps accounts.
    name: String,
    /// `MELD_SERVER` chose, so nothing is read from the last time or kept for the next.
    told: bool,
}

#[derive(Default, Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    /// Empty while the box is where it started, so that can change in a later version.
    server: String,
    /// The box was emptied on purpose. A file from before our server was built in says no.
    here: bool,
    name: String,
}

impl Kept {
    fn chosen(&self) -> Option<String> {
        (self.here || !self.server.is_empty()).then(|| self.server.clone())
    }
}

impl Server {
    /// `boot` starts the server inside this game, in a build that has one.
    pub(crate) fn at_launch(boot: Option<fn() -> String>) -> Server {
        let told = std::env::var("MELD_SERVER").ok().filter(|s| !s.trim().is_empty());
        let kept = file().and_then(|p| read(&p));
        let name = kept.as_ref().map(|k| k.name.clone()).unwrap_or_default();
        let ours = (boot.is_some() && !signs_in_by_itself()).then_some(OURS);
        let mut server = Server::choose(told, kept.and_then(|k| k.chosen()), BUILT_FOR.or(ours), boot);
        if !server.told {
            server.name = name;
        }
        server
    }

    fn choose(told: Option<String>, kept: Option<String>, built_for: Option<&str>, boot: Option<fn() -> String>) -> Server {
        if let Some(near) = told.as_deref().and_then(address::base_of).filter(|b| address::is_this_computer(b)) {
            return Server { here: near, inside: false, start: String::new(), typed: String::new(), name: String::new(), told: true };
        }
        let start = built_for.unwrap_or_default().trim().to_string();
        Server {
            here: boot.map_or_else(|| "http://127.0.0.1:8080".to_string(), |boot| boot()),
            inside: boot.is_some(),
            told: told.is_some(),
            name: String::new(),
            typed: told.or(kept).unwrap_or_else(|| start.clone()).trim().to_string(),
            start,
        }
    }

    #[cfg(test)]
    pub(crate) fn inside_for_tests() -> Server {
        Server::choose(None, None, None, Some(|| "http://127.0.0.1:5000".to_string()))
    }

    fn is_here(&self) -> bool {
        self.typed.trim().is_empty()
    }

    fn is_where_it_started(&self) -> bool {
        !self.is_here() && self.typed.trim().eq_ignore_ascii_case(&self.start)
    }

    /// The server inside this game forgets everybody when it closes.
    fn forgets(&self) -> bool {
        self.inside && self.is_here()
    }

    /// None while the box holds something that is no address.
    pub(crate) fn base(&self) -> Option<String> {
        if self.is_here() {
            Some(self.here.clone())
        } else {
            address::base_of(&self.typed)
        }
    }

    /// Whether a blank name and password are enough to play on the server inside this game. They
    /// are not with a server somebody typed in: they meant to go there.
    pub(crate) fn takes_guests(&self) -> bool {
        self.inside && (self.is_here() || self.is_where_it_started())
    }

    /// Where a guest plays.
    pub(crate) fn guest_base(&self) -> Option<String> {
        if self.takes_guests() { Some(self.here.clone()) } else { self.base() }
    }

    /// The name to start with, where there is an account to come back to.
    pub(crate) fn last_name(&self) -> &str {
        if self.forgets() { "" } else { &self.name }
    }

    /// What the login screen says under the box, and whether it is a warning. Never nothing, or
    /// the panel moves while somebody types.
    pub(crate) fn note(&self) -> (&'static str, bool) {
        match self.base() {
            _ if self.is_here() => (EMPTY_PLAYS_HERE, false),
            Some(b) if b.starts_with("https://") && self.takes_guests() => (OURS_OR_HERE, false),
            None => ("That is not a server address.", true),
            Some(b) if address::is_exposed(&b) => ("Not encrypted: others on the way can read your password.", true),
            Some(b) if b.starts_with("https://") => ("The connection will be encrypted.", false),
            Some(_) => ("On your own network.", false),
        }
    }

    fn kept(&self) -> Kept {
        let server = if self.is_where_it_started() { String::new() } else { self.typed.trim().to_string() };
        Kept { server, here: self.is_here(), name: self.name.clone() }
    }

    pub(crate) fn remember(&mut self, name: &str) {
        if !self.forgets() && !name.is_empty() {
            self.name = name.to_string();
        }
        if self.told {
            return;
        }
        let Some(path) = file() else { return };
        if let Err(e) = write(&path, &self.kept()) {
            warn!("could not save the server to {}: {e}", path.display());
        }
    }
}

/// Such a run must never turn up on a player's server, or on ours.
fn signs_in_by_itself() -> bool {
    crate::flags::autoplay_flag() || crate::flags::city_idle_flag()
}

fn file() -> Option<PathBuf> {
    if signs_in_by_itself() {
        return None;
    }
    crate::volume::settings_file("server.json")
}

fn read(path: &Path) -> Option<Kept> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

fn write(path: &Path, kept: &Kept) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, serde_json::to_string_pretty(kept)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    const INSIDE: Option<fn() -> String> = Some(|| "http://127.0.0.1:5000".to_string());
    const NEVER: Option<fn() -> String> = Some(|| panic!("started a server nobody plays on"));

    fn some(s: &str) -> Option<String> {
        Some(s.to_string())
    }

    #[test]
    fn nothing_said_plays_on_this_computer() {
        let dev = Server::choose(None, None, None, None);
        assert_eq!(dev.base(), some("http://127.0.0.1:8080"));
        assert!(!dev.takes_guests());
        let downloaded = Server::choose(None, None, None, INSIDE);
        assert_eq!(downloaded.base(), some("http://127.0.0.1:5000"));
        assert!(downloaded.takes_guests());
    }

    #[test]
    fn a_downloaded_game_goes_where_it_is_told_first_then_where_it_was_then_where_it_was_made_for() {
        let (told, kept, made) = (some("https://told.example"), some("kept.example"), Some("made.example"));
        assert_eq!(Server::choose(told, kept.clone(), made, INSIDE).base(), some("https://told.example"));
        assert_eq!(Server::choose(None, kept, made, INSIDE).base(), some("https://kept.example"));
        assert_eq!(Server::choose(None, None, made, INSIDE).base(), some("https://made.example"));
        assert!(Server::choose(None, some(""), made, INSIDE).is_here(), "a box somebody emptied stays empty");
    }

    #[test]
    fn a_server_on_this_computer_is_used_in_place_of_the_one_inside() {
        let s = Server::choose(some("http://127.0.0.1:18090"), some("kept.example"), None, NEVER);
        assert_eq!(s.base(), some("http://127.0.0.1:18090"));
        assert!(s.typed.is_empty() && !s.takes_guests(), "its accounts are kept, so a guest there is a mistake");
    }

    #[test]
    fn emptying_the_box_comes_back_to_the_server_inside() {
        let mut s = Server::choose(None, some("play.example"), None, INSIDE);
        assert!(!s.takes_guests());
        s.typed.clear();
        assert_eq!(s.base(), some("http://127.0.0.1:5000"));
        assert!(s.takes_guests());
    }

    #[test]
    fn a_name_is_offered_only_where_its_account_still_is() {
        let mut s = Server::choose(None, some("play.example"), None, INSIDE);
        s.name = "ember".into();
        assert_eq!(s.last_name(), "ember");
        s.typed.clear();
        assert_eq!(s.last_name(), "", "the server inside has forgotten everybody");
    }

    #[test]
    fn a_new_player_can_go_online_or_just_play() {
        let mut s = Server::choose(None, None, Some(OURS), INSIDE);
        assert_eq!(s.base(), some("https://play.meldworld.net"));
        assert!(s.takes_guests());
        assert_eq!(s.guest_base(), some("http://127.0.0.1:5000"));
        assert_eq!(s.note(), (OURS_OR_HERE, false));
        s.name = "ember".into();
        assert_eq!(s.last_name(), "ember", "our server keeps accounts");
        s.typed = "play.example".into();
        assert!(!s.takes_guests(), "a server somebody typed in is where they meant to go");
        assert_eq!(s.guest_base(), some("https://play.example"));
    }

    #[test]
    fn only_a_box_somebody_changed_is_kept() {
        let old: Kept = serde_json::from_str(r#"{ "server": "", "name": "" }"#).unwrap();
        assert_eq!(old.chosen(), None, "somebody from before our server was built in starts there now");
        let mut s = Server::choose(None, old.chosen(), Some(OURS), INSIDE);
        assert_eq!(s.typed, OURS);
        assert_eq!(s.kept().chosen(), None, "and is not held to this name for good");
        for typed in ["", "play.example"] {
            s.typed = typed.to_string();
            assert_eq!(s.kept().chosen(), some(typed));
        }
    }

    #[test]
    fn the_server_package_is_set_up_for_the_same_name() {
        let settings = include_str!("../../../../host/meld.env.example");
        assert!(settings.lines().any(|l| l == format!("MELD_SITE={OURS}")));
    }

    #[test]
    fn the_player_is_warned_before_a_password_goes_out_in_the_open() {
        let mut s = Server::choose(None, None, None, None);
        for (typed, warned) in [("", false), ("play.example", false), ("http://play.example", true), ("192.168.1.20:8080", false), ("play example", true)] {
            s.typed = typed.to_string();
            assert!(!s.note().0.is_empty(), "{typed}");
            assert_eq!(s.note().1, warned, "{typed}: {}", s.note().0);
        }
    }

    #[test]
    fn the_server_is_there_next_time() {
        let dir = std::env::temp_dir().join(format!("meld-server-{}", uuid::Uuid::new_v4().simple()));
        let path = dir.join("server.json");
        assert_eq!(read(&path), None);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&path, r#"{ "server": "play.example" }"#).unwrap();
        let older = Kept { server: "play.example".into(), ..Kept::default() };
        assert_eq!(read(&path), Some(older.clone()), "a file from before names were kept");
        let kept = Kept { name: "ember".into(), ..older };
        write(&path, &kept).unwrap();
        assert_eq!(read(&path), Some(kept));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
