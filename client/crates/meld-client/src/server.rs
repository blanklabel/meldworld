//! Which server the game plays on: the Server box on the login screen, and where it starts.

use std::path::{Path, PathBuf};

use bevy::prelude::*;
use meld_proto::address;
use serde::{Deserialize, Serialize};

/// The server a build was made for (`MELD_DEFAULT_SERVER` while compiling), since a phone has no
/// environment to say it in.
const BUILT_FOR: Option<&str> = option_env!("MELD_DEFAULT_SERVER");

#[derive(Resource, Debug)]
pub(crate) struct Server {
    /// Where an empty box plays.
    here: String,
    /// `here` is the server inside this game, which forgets every account when it closes.
    inside: bool,
    /// The Server box, as typed.
    pub(crate) typed: String,
    /// `MELD_SERVER` chose, so nothing is read from the last time or kept for the next.
    told: bool,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    server: String,
}

impl Server {
    /// `boot` starts the server inside this game, in a build that has one.
    pub(crate) fn at_launch(boot: Option<fn() -> String>) -> Server {
        let told = std::env::var("MELD_SERVER").ok().filter(|s| !s.trim().is_empty());
        let kept = file().and_then(|p| read(&p));
        Server::choose(told, kept, BUILT_FOR, boot)
    }

    fn choose(told: Option<String>, kept: Option<String>, built_for: Option<&str>, boot: Option<fn() -> String>) -> Server {
        if let Some(near) = told.as_deref().and_then(address::base_of).filter(|b| address::is_this_computer(b)) {
            return Server { here: near, inside: false, typed: String::new(), told: true };
        }
        Server {
            here: boot.map_or_else(|| "http://127.0.0.1:8080".to_string(), |boot| boot()),
            inside: boot.is_some(),
            told: told.is_some(),
            typed: told.or(kept).or_else(|| built_for.map(str::to_string)).unwrap_or_default().trim().to_string(),
        }
    }

    #[cfg(test)]
    pub(crate) fn inside_for_tests() -> Server {
        Server::choose(None, None, None, Some(|| "http://127.0.0.1:5000".to_string()))
    }

    fn is_here(&self) -> bool {
        self.typed.trim().is_empty()
    }

    /// None while the box holds something that is no address.
    pub(crate) fn base(&self) -> Option<String> {
        if self.is_here() {
            Some(self.here.clone())
        } else {
            address::base_of(&self.typed)
        }
    }

    /// Two blank boxes are enough to play where no account is kept, and on a phone, which has no
    /// way to fill them in yet.
    pub(crate) fn takes_guests(&self) -> bool {
        (self.inside && self.is_here()) || cfg!(any(target_os = "android", target_os = "ios"))
    }

    /// What the login screen says under the box, and whether it is a warning. Never nothing, or
    /// the panel moves while somebody types.
    pub(crate) fn note(&self) -> (&'static str, bool) {
        match self.base() {
            _ if self.is_here() => ("Leave Server empty to play on this computer.", false),
            None => ("That is not a server address.", true),
            Some(b) if address::is_exposed(&b) => ("Not encrypted: others on the way can read your password.", true),
            Some(b) if b.starts_with("https://") => ("The connection will be encrypted.", false),
            Some(_) => ("On your own network.", false),
        }
    }

    pub(crate) fn remember(&self) {
        if self.told {
            return;
        }
        let Some(path) = file() else { return };
        if let Err(e) = write(&path, self.typed.trim()) {
            warn!("could not save the server to {}: {e}", path.display());
        }
    }
}

/// None for a run that signs in by itself, which must never turn up on a player's server.
fn file() -> Option<PathBuf> {
    if crate::flags::autoplay_flag() || crate::flags::city_idle_flag() {
        return None;
    }
    crate::volume::settings_file("server.json")
}

fn read(path: &Path) -> Option<String> {
    let kept: Kept = serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
    Some(kept.server)
}

fn write(path: &Path, server: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, serde_json::to_string_pretty(&Kept { server: server.to_string() })?)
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
        write(&path, "play.example").unwrap();
        assert_eq!(read(&path), some("play.example"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
