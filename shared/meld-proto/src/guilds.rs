//! SOC-2: what a guild is, as both sides of the wire read it, and who in one may do what.

use serde::{Deserialize, Serialize};

pub const NAME_MIN: usize = 3;
pub const NAME_MAX: usize = 24;
pub const TAG_MIN: usize = 2;
pub const TAG_MAX: usize = 5;
pub const MOTTO_MAX: usize = 140;

/// Highest first, so `a < b` reads "a outranks b".
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rank {
    Leader,
    Officer,
    Member,
    Recruit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Right {
    Invite,
    /// Say yes or no to somebody who asked to join.
    Admit,
    /// Put out, promote or demote whoever ranks below.
    Manage,
    Motto,
    /// How people join, handing the guild over, and ending it.
    Own,
}

impl Rank {
    pub const ALL: [Rank; 4] = [Rank::Leader, Rank::Officer, Rank::Member, Rank::Recruit];

    pub fn may(self, right: Right) -> bool {
        let lowest = match right {
            Right::Own => Rank::Leader,
            Right::Admit | Right::Manage | Right::Motto => Rank::Officer,
            Right::Invite => Rank::Member,
        };
        self <= lowest
    }

    pub fn title(self) -> &'static str {
        match self {
            Rank::Leader => "Leader",
            Rank::Officer => "Officer",
            Rank::Member => "Member",
            Rank::Recruit => "Recruit",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Rank::Leader => "leader",
            Rank::Officer => "officer",
            Rank::Member => "member",
            Rank::Recruit => "recruit",
        }
    }

    pub fn from_key(key: &str) -> Option<Rank> {
        Rank::ALL.into_iter().find(|r| r.key() == key)
    }

    /// The rank `up` or down from this one that can be given: there is one leader, and
    /// the lead is handed over rather than promoted into.
    pub fn next(self, up: bool) -> Option<Rank> {
        match (self, up) {
            (Rank::Member, true) => Some(Rank::Officer),
            (Rank::Recruit, true) | (Rank::Officer, false) => Some(Rank::Member),
            (Rank::Member, false) => Some(Rank::Recruit),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Joining {
    Open,
    /// Somebody who may admit has to say yes.
    #[default]
    Ask,
    /// Only whoever is invited.
    Closed,
}

impl Joining {
    pub const ALL: [Joining; 3] = [Joining::Open, Joining::Ask, Joining::Closed];

    pub fn key(self) -> &'static str {
        match self {
            Joining::Open => "open",
            Joining::Ask => "ask",
            Joining::Closed => "closed",
        }
    }

    pub fn from_key(key: &str) -> Option<Joining> {
        Joining::ALL.into_iter().find(|j| j.key() == key)
    }

    pub fn words(self) -> &'static str {
        match self {
            Joining::Open => "Anyone can join",
            Joining::Ask => "Ask to join",
            Joining::Closed => "By invitation",
        }
    }
}

/// `POST /v1/guilds`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Found {
    pub name: String,
    pub tag: String,
}

/// `POST /v1/guilds/:id/act`: everything that can be done to a guild that exists. Whom it is
/// about goes by name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Act {
    /// Join, ask to, or say yes to an invitation, whichever the guild allows.
    Join,
    /// Leave, take back having asked, or say no to an invitation.
    Leave,
    Invite { username: String },
    /// Say yes to somebody who asked.
    Admit { username: String },
    /// Put a member out, turn away somebody who asked, or take an invitation back.
    Remove { username: String },
    SetRank { username: String, rank: Rank },
    HandOver { username: String },
    Motto { text: String },
    Joining { how: Joining },
    Disband,
}

/// One guild in the registry: `GET /v1/guilds`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Listing {
    pub id: String,
    pub name: String,
    pub tag: String,
    pub motto: String,
    pub joining: Joining,
    pub members: usize,
    pub leader: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Registry {
    pub guilds: Vec<Listing>,
    pub founding_cost: i64,
    pub max_members: usize,
}

/// Runs of spaces become one, so two names cannot differ only in how wide they are.
pub fn tidy_name(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn is_valid_name(name: &str) -> bool {
    (NAME_MIN..=NAME_MAX).contains(&name.len())
        && tidy_name(name) == name
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == ' ')
}

pub fn is_valid_tag(tag: &str) -> bool {
    (TAG_MIN..=TAG_MAX).contains(&tag.len()) && tag.chars().all(|c| c.is_ascii_alphanumeric())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_tags() {
        for good in ["Ash", "The Iron Hull 2", &"x".repeat(NAME_MAX)] {
            assert!(is_valid_name(good), "{good}");
        }
        for bad in ["ab", " Ash", "The  Hull", "Ash!", "emoji😀", &"x".repeat(NAME_MAX + 1)] {
            assert!(!is_valid_name(bad), "{bad}");
        }
        assert!(is_valid_tag("IRON") && !is_valid_tag("A") && !is_valid_tag("A B") && !is_valid_tag("TOOBIG"));
    }

    #[test]
    fn nobody_is_promoted_into_the_lead() {
        assert!(Rank::ALL.iter().all(|r| r.next(true) != Some(Rank::Leader)));
        assert_eq!(Rank::Leader.next(false), None);
        for r in Rank::ALL {
            assert_eq!(Rank::from_key(r.key()), Some(r));
        }
    }
}
