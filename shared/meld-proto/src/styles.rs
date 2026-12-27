//! How a player's own interface looks: the menus, the order wheel, the rings at their heroes'
//! feet and the wheel's icons, each chosen apart (UX-33). A style is earned once and kept on
//! the account, and it gives nothing but its looks.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    Menu,
    Wheel,
    Rings,
    Icons,
}

impl Part {
    pub const ALL: [Part; 4] = [Part::Menu, Part::Wheel, Part::Rings, Part::Icons];

    pub fn label(self) -> &'static str {
        match self {
            Part::Menu => "Menus",
            Part::Wheel => "Order wheel",
            Part::Rings => "Battle rings",
            Part::Icons => "Order icons",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StyleDef {
    pub key: &'static str,
    pub name: &'static str,
    /// The unlock that earns it (`unlocks::UNLOCKS`). Everybody has one without.
    pub unlock: Option<&'static str>,
}

pub const FIRST: &str = "timber";

pub const STYLES: &[StyleDef] = &[
    StyleDef { key: FIRST, name: "Timber and Brass", unlock: None },
    StyleDef { key: "drowned_temple", name: "Drowned Temple", unlock: Some("style_drowned_temple") },
    StyleDef { key: "overgrown_ruin", name: "Overgrown Ruin", unlock: Some("style_overgrown_ruin") },
    StyleDef { key: "buried_tomb", name: "Buried Tomb", unlock: Some("style_buried_tomb") },
    StyleDef { key: "ice_cave", name: "Ice Cave", unlock: Some("style_ice_cave") },
    StyleDef { key: "lava_cave", name: "Lava Cave", unlock: Some("style_lava_cave") },
    StyleDef { key: "swamp", name: "Sunken Mire", unlock: Some("style_swamp") },
    StyleDef { key: "hollow_tree", name: "Hollow Tree", unlock: Some("style_hollow_tree") },
    StyleDef { key: "bone_hive", name: "Bone Hive", unlock: Some("style_bone_hive") },
    StyleDef { key: "panopticon", name: "Panopticon", unlock: Some("style_panopticon") },
    StyleDef { key: "machine_works", name: "Machine Works", unlock: Some("style_machine_works") },
    StyleDef { key: "velvet_hall", name: "Velvet Hall", unlock: Some("style_velvet_hall") },
    StyleDef { key: "termina", name: "Termina", unlock: Some("style_termina") },
    StyleDef { key: "nestiph", name: "Nestiph", unlock: Some("style_nestiph") },
    StyleDef { key: "slake", name: "Slake", unlock: Some("style_slake") },
    StyleDef { key: "ometus", name: "Ometus", unlock: Some("style_ometus") },
    StyleDef { key: "allfather", name: "The All-Father", unlock: Some("style_allfather") },
];

pub fn style(key: &str) -> Option<&'static StyleDef> {
    STYLES.iter().find(|s| s.key == key)
}

pub fn owns(owned: &[String], style: &StyleDef) -> bool {
    style.unlock.is_none_or(|u| owned.iter().any(|o| o == u))
}

/// Whether the Look page lists `style` for this account at all.
pub fn shown(owned: &[String], style: &StyleDef) -> bool {
    owns(owned, style) || !style.unlock.and_then(crate::unlocks::unlock).is_some_and(|u| u.is_secret())
}

/// What an account has on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Wearing {
    pub menu: String,
    pub wheel: String,
    pub rings: String,
    pub icons: String,
}

impl Default for Wearing {
    fn default() -> Self {
        let first = || FIRST.to_string();
        Wearing { menu: first(), wheel: first(), rings: first(), icons: first() }
    }
}

impl Wearing {
    pub fn on(&self, part: Part) -> &str {
        match part {
            Part::Menu => &self.menu,
            Part::Wheel => &self.wheel,
            Part::Rings => &self.rings,
            Part::Icons => &self.icons,
        }
    }

    fn slot(&mut self, part: Part) -> &mut String {
        match part {
            Part::Menu => &mut self.menu,
            Part::Wheel => &mut self.wheel,
            Part::Rings => &mut self.rings,
            Part::Icons => &mut self.icons,
        }
    }

    /// Put `key` on one part. False, and nothing changes, if there is no such style or the
    /// account has not earned it.
    pub fn wear(&mut self, part: Part, key: &str, owned: &[String]) -> bool {
        let Some(s) = style(key).filter(|s| owns(owned, s)) else { return false };
        *self.slot(part) = s.key.to_string();
        true
    }

    /// What was saved, with anything this account may not wear put back to the first style.
    pub fn read(saved: &str, owned: &[String]) -> Wearing {
        let saved: Wearing = serde_json::from_str(saved).unwrap_or_default();
        let mut out = Wearing::default();
        for part in Part::ALL {
            out.wear(part, saved.on(part), owned);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::unlocks::{unlock, UnlockKind, UNLOCKS};

    #[test]
    fn every_style_is_free_or_earned_and_every_style_unlock_gives_one() {
        assert_eq!(STYLES[0].key, FIRST);
        assert_eq!(STYLES[0].unlock, None);
        for (i, s) in STYLES.iter().enumerate() {
            assert!(STYLES[..i].iter().all(|o| o.key != s.key), "{} twice", s.key);
            if let Some(u) = s.unlock {
                assert_eq!(unlock(u).map(|u| u.kind), Some(UnlockKind::Style), "{}", s.key);
            }
        }
        for u in UNLOCKS.iter().filter(|u| u.kind == UnlockKind::Style) {
            assert!(STYLES.iter().any(|s| s.unlock == Some(u.key)), "{} gives nothing", u.key);
        }
    }

    #[test]
    fn a_part_takes_only_what_has_been_earned_and_leaves_the_rest_alone() {
        let mut w = Wearing::default();
        assert!(!w.wear(Part::Rings, "drowned_temple", &[]));
        assert!(!w.wear(Part::Rings, "a style of my own", &[]));
        assert_eq!(w, Wearing::default());
        let owned = vec!["style_drowned_temple".to_string()];
        assert!(w.wear(Part::Rings, "drowned_temple", &owned));
        assert_eq!((w.on(Part::Rings), w.on(Part::Menu)), ("drowned_temple", FIRST));
        assert!(w.wear(Part::Rings, FIRST, &[]));
        assert_eq!(w, Wearing::default());
    }

    #[test]
    fn only_the_all_fathers_look_goes_unlisted_until_it_is_owned() {
        let hidden: Vec<&str> = STYLES.iter().filter(|s| !shown(&[], s)).map(|s| s.key).collect();
        assert_eq!(hidden, ["allfather"]);
        assert!(shown(&["style_allfather".to_string()], style("allfather").unwrap()));
    }

    #[test]
    fn what_was_saved_comes_back_and_nonsense_does_not() {
        let owned = vec!["style_drowned_temple".to_string()];
        let mut w = Wearing::default();
        w.wear(Part::Icons, "drowned_temple", &owned);
        let saved = serde_json::to_string(&w).unwrap();
        assert_eq!(Wearing::read(&saved, &owned), w);
        assert_eq!(Wearing::read(&saved, &[]), Wearing::default());
        for odd in ["", "not json", "{}", r#"{"menu":"gone","tomorrow":1}"#] {
            assert_eq!(Wearing::read(odd, &owned), Wearing::default(), "{odd}");
        }
    }
}
