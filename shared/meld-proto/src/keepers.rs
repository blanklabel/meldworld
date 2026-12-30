//! Who works a shop between a delve's floors (DG-142).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Keeper {
    /// Rests the party, and raises the fallen one at a time.
    Innkeeper,
    Apothecary,
    Shopkeeper,
    /// Mends what is worn down, and puts an edge on a weapon for the dive.
    Smith,
    /// A paid job on the next floor.
    Bounties,
    /// A red piece drawn blind, for the eyes of elites and nothing else. Not always there.
    Trader,
    /// Opens the party's own Vault, for a fee each way (DG-152).
    Vault,
}

impl Keeper {
    pub const ALL: [Keeper; 7] = [
        Keeper::Innkeeper,
        Keeper::Apothecary,
        Keeper::Shopkeeper,
        Keeper::Smith,
        Keeper::Bounties,
        Keeper::Trader,
        Keeper::Vault,
    ];

    pub fn wire(self) -> &'static str {
        match self {
            Keeper::Innkeeper => "innkeeper",
            Keeper::Apothecary => "apothecary",
            Keeper::Shopkeeper => "shopkeeper",
            Keeper::Smith => "smith",
            Keeper::Bounties => "bounties",
            Keeper::Trader => "trader",
            Keeper::Vault => "vault",
        }
    }

    pub fn from_wire(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.wire() == s)
    }

    pub fn title(self) -> &'static str {
        match self {
            Keeper::Innkeeper => "The Innkeeper",
            Keeper::Apothecary => "The Apothecary",
            Keeper::Shopkeeper => "The Shopkeeper",
            Keeper::Smith => "The Smith",
            Keeper::Bounties => "The Bounty Keeper",
            Keeper::Trader => "The Red Trader",
            Keeper::Vault => "The Vault Clerk",
        }
    }
}

const EYE: &str = "eye_of_";

/// What an elite of `kind` leaves (DG-144). The red trader takes the eye of any.
pub fn eye_of(kind: &str) -> String {
    format!("{EYE}{kind}")
}

/// Whose eye `item` is, if it is one.
pub fn whose_eye(item: &str) -> Option<&str> {
    item.strip_prefix(EYE)
}
