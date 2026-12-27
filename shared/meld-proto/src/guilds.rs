//! SOC-2: what a guild is, as both sides of the wire read it, and who in one may do what.

use serde::{Deserialize, Serialize};

use crate::flags::Flag;

pub const NAME_MIN: usize = 3;
pub const NAME_MAX: usize = 24;
pub const TAG_MIN: usize = 2;
pub const TAG_MAX: usize = 5;
pub const MOTTO_MAX: usize = 140;
/// The most a bounty can ask for, and the most it can pay for each.
pub const BOUNTY_MOST: i32 = 9_999;
pub const BOUNTY_PAY_MOST: i64 = 99_999;
/// Lines of a guild's ledger read at once.
pub const LEDGER_PAGE: usize = 50;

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
    Flag,
    /// Leave things in the guild's storage.
    Put,
    /// Take them out, up to a rank's share of a day.
    Take,
    /// Put up a bounty with the guild's chits, and end one.
    Post,
    /// How people join, handing the guild over, and ending it.
    Own,
}

impl Rank {
    pub const ALL: [Rank; 4] = [Rank::Leader, Rank::Officer, Rank::Member, Rank::Recruit];

    pub fn may(self, right: Right) -> bool {
        let lowest = match right {
            Right::Own => Rank::Leader,
            Right::Admit | Right::Manage | Right::Motto | Right::Flag | Right::Post => Rank::Officer,
            Right::Invite | Right::Take => Rank::Member,
            Right::Put => Rank::Recruit,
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

/// How renown becomes levels, and what a level gives. The numbers are `[guild]` in the balance.
#[derive(Debug, Clone, Copy)]
pub struct Ladder {
    /// Going from level `n` to the next takes `n` times this.
    pub step: i64,
    pub top: u32,
    pub members: usize,
    pub members_per_level: usize,
    pub places: usize,
    pub places_per_level: usize,
}

/// Where a guild stands on its [`Ladder`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Growth {
    pub level: u32,
    /// Renown earned since this level began.
    pub renown: i64,
    /// What the next level takes in all. Absent at the top.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub needs: Option<i64>,
    pub max_members: usize,
    pub places: usize,
}

impl Ladder {
    pub fn at(&self, renown: i64) -> Growth {
        let (mut level, mut renown) = (1, renown.max(0));
        while level < self.top && renown >= self.step * i64::from(level) {
            renown -= self.step * i64::from(level);
            level += 1;
        }
        let gained = level as usize - 1;
        Growth {
            level,
            renown,
            needs: (level < self.top).then(|| self.step * i64::from(level)),
            max_members: self.members + self.members_per_level * gained,
            places: self.places + self.places_per_level * gained,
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
    Flag { flag: Flag },
    Joining { how: Joining },
    Disband,
}

/// One guild in the registry: `GET /v1/guilds`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Listing {
    pub id: String,
    pub name: String,
    pub tag: String,
    pub flag: Flag,
    pub motto: String,
    pub joining: Joining,
    pub members: usize,
    pub max_members: usize,
    pub level: u32,
    pub leader: String,
}

/// A guild's place on a season's board.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Standing {
    pub rank: i64,
    /// Earned this season, where a guild's level counts everything it ever earned.
    pub renown: i64,
    pub guild: Listing,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Standings {
    pub entries: Vec<Standing>,
    /// The caller's own guild, once it has earned something this season.
    pub yours: Option<Standing>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Registry {
    pub guilds: Vec<Listing>,
    pub founding_cost: i64,
    /// What a new guild holds.
    pub max_members: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Way {
    Put,
    Take,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "what", rename_all = "snake_case")]
pub enum Goods {
    Chits { amount: i64 },
    Item { kind: String, amount: i32 },
    Gear { id: String },
}

/// `POST /v1/guilds/:id/vault`: one thing from the caller's Vault to the guild's, or back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Move {
    pub way: Way,
    #[serde(flatten)]
    pub goods: Goods,
}

/// `GET /v1/guilds/:id/vault`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Stores {
    pub chits: i64,
    pub items: Vec<(String, i32)>,
    pub gear: Vec<crate::http::GearView>,
    /// A kind of item takes one place however many there are, and a piece of gear takes one.
    pub places: usize,
    /// What the caller may still take today. Absent for whoever has no limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left: Option<Share>,
    pub log: Vec<Entry>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Share {
    pub chits: i64,
    pub items: i64,
}

/// One line of a guild's ledger, which is only ever added to. Newest first when read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    pub who: String,
    pub way: Way,
    /// `chits`, `gear`, or a kind of item.
    pub kind: String,
    /// What the piece was called, for gear.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub amount: i64,
    pub chits_after: i64,
    /// Milliseconds since 1970.
    pub at: i64,
    /// Set when it was moved for a bounty: what was paid for bringing it, and 0 for chits set
    /// aside or given back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bounty: Option<i64>,
}

/// SOC-9: a material the guild will pay its members for. The chits for what is still to come are
/// set aside from the guild's storage while it stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bounty {
    pub id: String,
    pub by: String,
    pub kind: String,
    pub amount: i32,
    pub brought: i32,
    /// Chits for each one.
    pub pay: i64,
    /// Milliseconds since 1970.
    pub ends_at: i64,
}

impl Bounty {
    pub fn wanted(&self) -> i32 {
        (self.amount - self.brought).max(0)
    }
}

/// `POST /v1/guilds/:id/bounties`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Deal {
    Post { kind: String, amount: i32, pay: i64 },
    /// Hand over some or all of what is wanted, from the caller's Vault.
    Bring { id: String, amount: i32 },
    End { id: String },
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
    fn each_level_takes_more_and_gives_more() {
        let ladder = Ladder { step: 100, top: 3, members: 20, members_per_level: 5, places: 50, places_per_level: 10 };
        let at = |renown| {
            let g = ladder.at(renown);
            (g.level, g.renown, g.needs, g.max_members, g.places)
        };
        assert_eq!(at(0), (1, 0, Some(100), 20, 50));
        assert_eq!(at(99), (1, 99, Some(100), 20, 50));
        assert_eq!(at(100), (2, 0, Some(200), 25, 60));
        assert_eq!(at(299), (2, 199, Some(200), 25, 60));
        assert_eq!(at(1000), (3, 700, None, 30, 70));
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
