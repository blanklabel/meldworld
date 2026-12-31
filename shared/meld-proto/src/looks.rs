//! What kind of place each delve floor is built as (DG-76). The server picks one for every
//! floor, so a party sees the same walls; only the client draws it.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LookDef {
    pub key: &'static str,
    pub name: &'static str,
    /// The biomes whose floors may be built this way. A biome's first is what it is by itself.
    /// With none, only a floor that names it is.
    pub biomes: &'static [&'static str],
}

pub const LOOKS: &[LookDef] = &[
    LookDef { key: "overgrown_ruin", name: "Overgrown Ruin", biomes: &["forest", "field"] },
    LookDef { key: "swamp", name: "Sunken Mire", biomes: &["mire"] },
    LookDef { key: "drowned_temple", name: "Drowned Temple", biomes: &["forest", "field", "mire"] },
    LookDef { key: "buried_tomb", name: "Buried Tomb", biomes: &["desert"] },
    LookDef { key: "hollow_tree", name: "Hollow Tree", biomes: &["amber_wood"] },
    LookDef { key: "ice_cave", name: "Ice Cave", biomes: &["tundra"] },
    LookDef { key: "lava_cave", name: "Lava Cave", biomes: &["ashfall"] },
    LookDef { key: "machine_works", name: "Machine Works", biomes: &["seized_engine"] },
    LookDef { key: "bone_hive", name: "Bone Hive", biomes: &["nestiphian_cradle"] },
    LookDef { key: "velvet_hall", name: "Velvet Hall", biomes: &["hearth_plains"] },
    LookDef { key: "panopticon", name: "Panopticon", biomes: &["seraphic_oubliette"] },
    LookDef { key: "still_point", name: "The Still Point", biomes: &[] },
    LookDef { key: "gathering", name: "The Gathering", biomes: &[] },
    LookDef { key: "rabbit_run", name: "The Rabbit Run", biomes: &[] },
    LookDef { key: "long_burrow", name: "The Long Burrow", biomes: &[] },
    LookDef { key: "inside_it", name: "The Inside of It", biomes: &[] },
];

/// What the Rabbit Run is built as once its rabbit has got away so many times (DG-200). It is one
/// floor, and by the end it is not a warren.
pub const TURNS: [&str; 5] = ["rabbit_run", "rabbit_run", "long_burrow", "long_burrow", "inside_it"];

pub fn turned(escapes: u32) -> &'static str {
    TURNS[(escapes as usize).min(TURNS.len() - 1)]
}

pub fn look(key: &str) -> Option<&'static LookDef> {
    LOOKS.iter().find(|l| l.key == key)
}

/// Every way a floor of `biome` may be built. None for a name that is not a biome.
pub fn looks_of(biome: &str) -> impl Iterator<Item = &'static LookDef> + '_ {
    LOOKS.iter().filter(move |l| l.biomes.contains(&biome))
}

/// The look of the last of `biomes`, the floors of one run in the order they are met. No floor
/// is built like the one before it where its biome has another way.
pub fn look_after<'a>(biomes: impl IntoIterator<Item = &'a str>, seed: u64) -> Option<&'static LookDef> {
    let mut last = None;
    for (n, biome) in biomes.into_iter().enumerate() {
        let all: Vec<_> = looks_of(biome).collect();
        let fresh: Vec<_> = all.iter().copied().filter(|l| Some(*l) != last).collect();
        let from = if fresh.is_empty() { all } else { fresh };
        last = (!from.is_empty()).then(|| from[(mix(seed, n as u64) % from.len() as u64) as usize]);
    }
    last
}

fn mix(seed: u64, n: u64) -> u64 {
    let mut z = seed.wrapping_add((n + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_biome_can_be_built_and_every_look_is_used() {
        for b in crate::regions::BIOMES {
            assert!(looks_of(b).next().is_some(), "{b} has no look");
        }
        for (i, l) in LOOKS.iter().enumerate() {
            assert!(l.biomes.iter().all(|b| crate::regions::BIOMES.contains(b)), "{}", l.key);
            assert!(LOOKS[..i].iter().all(|o| o.key != l.key), "{}", l.key);
        }
    }

    #[test]
    fn every_turn_of_the_warren_is_a_look_and_none_goes_back() {
        assert!(TURNS.iter().all(|t| look(t).is_some()));
        let mut met = TURNS.to_vec();
        met.dedup();
        assert_eq!(met, ["rabbit_run", "long_burrow", "inside_it"]);
        assert_eq!(turned(99), "inside_it");
    }

    #[test]
    fn a_look_does_not_come_twice_running_if_there_is_another() {
        let floors = ["forest", "forest", "mire", "forest", "desert", "desert"];
        for seed in 0..200 {
            let looks: Vec<_> = (1..=floors.len())
                .map(|n| look_after(floors[..n].iter().copied(), seed).expect("a look").key)
                .collect();
            for (i, pair) in looks.windows(2).enumerate() {
                assert!(pair[0] != pair[1] || floors[i + 1] == "desert", "{looks:?}");
            }
        }
    }

    #[test]
    fn a_seed_always_builds_the_same_and_another_may_not() {
        let first = |seed| look_after(["forest"], seed).expect("a look").key;
        assert_eq!(first(7), first(7));
        assert!((0..20).any(|s| first(s) != first(7)));
    }
}
