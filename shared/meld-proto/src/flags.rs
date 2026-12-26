//! A guild's flag (SOC-2): one choice from each of six lists, never an uploaded picture. It
//! travels as six letters, and every client draws it from those alone.
//!
//! The letters are places in the lists below and are what the database keeps, so a list may
//! grow at its end and must never be put in another order.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Part {
    Shape,
    Pattern,
    Cloth,
    Second,
    Emblem,
    Ink,
}

impl Part {
    pub const ALL: [Part; 6] = [Part::Shape, Part::Pattern, Part::Cloth, Part::Second, Part::Emblem, Part::Ink];

    pub fn title(self) -> &'static str {
        match self {
            Part::Shape => "Shape",
            Part::Pattern => "Pattern",
            Part::Cloth => "Cloth",
            Part::Second => "Second cloth",
            Part::Emblem => "Emblem",
            Part::Ink => "Emblem's color",
        }
    }

    pub fn choices(self) -> &'static [&'static str] {
        match self {
            Part::Shape => &SHAPES,
            Part::Pattern => &PATTERNS,
            Part::Cloth | Part::Second | Part::Ink => &COLOR_NAMES,
            Part::Emblem => &EMBLEMS,
        }
    }
}

pub const SHAPES: [&str; 4] = ["Straight", "Swallowtail", "Point", "Scallops"];

pub const PATTERNS: [&str; 12] = [
    "Plain", "Halves", "Bands", "Quarters", "Slash", "Chevron", "Cross", "Saltire", "Stripes", "Pillar", "Checks", "Border",
];

pub const EMBLEMS: [&str; 20] = [
    "None", "Sword", "Axe", "Hammer", "Bow", "Shield", "Crown", "Lantern", "Anchor", "Flower", "Tree", "Sun", "Moon",
    "Star", "Eye", "Key", "Tower", "Bird", "Fish", "Flame",
];

pub const COLOR_NAMES: [&str; 12] = [
    "Crimson", "Rust", "Gold", "Moss", "Pine", "Teal", "Sky", "Navy", "Violet", "Rose", "Bone", "Charcoal",
];

pub const COLORS: [(u8, u8, u8); 12] = [
    (166, 44, 48),
    (190, 96, 44),
    (220, 170, 72),
    (122, 146, 66),
    (44, 92, 66),
    (48, 138, 136),
    (110, 168, 210),
    (48, 66, 128),
    (112, 66, 142),
    (208, 116, 146),
    (226, 214, 186),
    (58, 52, 64),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Flag([u8; 6]);

impl Flag {
    pub fn part(self, part: Part) -> usize {
        self.0[part as usize].into()
    }

    /// This flag with one choice changed. A choice that is not on the list changes nothing.
    pub fn with(mut self, part: Part, choice: usize) -> Flag {
        if choice < part.choices().len() {
            self.0[part as usize] = choice as u8;
        }
        self
    }

    pub fn code(self) -> String {
        self.0.iter().map(|i| (b'a' + i) as char).collect()
    }

    pub fn from_code(code: &str) -> Option<Flag> {
        let at: [u8; 6] = code.bytes().map(|b| b.checked_sub(b'a')).collect::<Option<Vec<u8>>>()?.try_into().ok()?;
        let known = |p: &Part| usize::from(at[*p as usize]) < p.choices().len();
        Part::ALL.iter().all(known).then_some(Flag(at))
    }

    /// The flag `seed` stands for: what a guild flies until it chooses, and what the editor's
    /// dice give. Always an emblem, in a color that stands out from the cloth.
    pub fn of(seed: u128) -> Flag {
        let mut left = seed ^ (seed >> 61);
        let mut pick = |n: usize| {
            left = left.wrapping_mul(0x9E37_79B9_7F4A_7C15_F39C_C060_5CED_C835) ^ (left >> 67);
            ((left >> 96) as usize) % n
        };
        let n = COLORS.len();
        let cloth = pick(n);
        let second = (cloth + 1 + pick(n - 1)) % n;
        let from = pick(n);
        let ink = (0..n).map(|i| (from + i) % n).find(|c| *c != second && stands_out(*c, cloth)).unwrap_or(from);
        Flag([0; 6])
            .with(Part::Shape, pick(SHAPES.len()))
            .with(Part::Pattern, pick(PATTERNS.len()))
            .with(Part::Cloth, cloth)
            .with(Part::Second, second)
            .with(Part::Emblem, 1 + pick(EMBLEMS.len() - 1))
            .with(Part::Ink, ink)
    }
}

fn stands_out(ink: usize, cloth: usize) -> bool {
    let light = |i: usize| {
        let (r, g, b) = COLORS[i];
        (299 * i32::from(r) + 587 * i32::from(g) + 114 * i32::from(b)) / 1000
    };
    (light(ink) - light(cloth)).abs() >= 50
}

impl From<Flag> for String {
    fn from(f: Flag) -> String {
        f.code()
    }
}

impl TryFrom<String> for Flag {
    type Error = &'static str;

    fn try_from(code: String) -> Result<Flag, Self::Error> {
        Flag::from_code(&code).ok_or("no such flag")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flag_is_six_letters_there_and_back() {
        let f = Flag::of(7).with(Part::Emblem, 7);
        assert_eq!(serde_json::to_string(&f).unwrap(), format!("\"{}\"", f.code()));
        assert_eq!(Flag::from_code(&f.code()), Some(f));
        for bad in ["", "aaaaa", "aaaaaaa", "eaaaaa", "aaaaua", "AAAAAA", "aaa aa", "aaaaaé"] {
            assert_eq!(Flag::from_code(bad), None, "{bad}");
        }
        assert_eq!(f.with(Part::Shape, 99), f);
    }

    #[test]
    fn a_flag_nobody_chose_can_still_be_read() {
        let made: std::collections::HashSet<Flag> = (0..500u128).map(|i| Flag::of(i * 7919 + 1)).collect();
        assert!(made.len() > 450, "{} of 500 differ", made.len());
        for f in made {
            assert!(f.part(Part::Emblem) != 0);
            assert!(stands_out(f.part(Part::Ink), f.part(Part::Cloth)) && f.part(Part::Ink) != f.part(Part::Second), "{}", f.code());
            assert_ne!(f.part(Part::Cloth), f.part(Part::Second));
        }
    }
}
