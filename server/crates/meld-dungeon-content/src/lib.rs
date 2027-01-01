//! Compiled authored-dungeon registry (DG-2).
//!
//! The authored `content/**/*.dungeon.toml` files are parsed, validated (incl. the
//! solvability gate), and embedded **at build time** by [`build.rs`] — see there for
//! the compile-as-gate. This crate exposes the resulting registry: a `&'static`
//! slice of validated [`DungeonDef`]s, plus per-biome / by-name lookups the runtime
//! (DG-3) uses to place a dungeon behind an entrance.
//!
//! Types come from `meld-dungeon` and are re-exported, so downstream crates depend
//! only on this one.
//!
//! ```
//! // Every embedded dungeon is valid by construction (the build enforced it).
//! for d in meld_dungeon_content::all() {
//!     assert!(!d.grids.is_empty());
//! }
//! ```

use std::sync::OnceLock;

pub use meld_dungeon::*;

/// The validated registry, serialized at build time (see `build.rs`). Deserialized
/// once, lazily, on first access.
const REGISTRY_JSON: &str = include_str!(concat!(env!("OUT_DIR"), "/dungeons.json"));

fn registry() -> &'static [DungeonDef] {
    static REGISTRY: OnceLock<Vec<DungeonDef>> = OnceLock::new();
    REGISTRY
        .get_or_init(|| {
            serde_json::from_str(REGISTRY_JSON).expect("embedded dungeon registry is valid JSON")
        })
        .as_slice()
}

/// Every authored dungeon, ordered by name. Each is guaranteed well-formed and
/// solvable — the build refused to compile otherwise.
pub fn all() -> &'static [DungeonDef] {
    registry()
}

/// The authored dungeons whose `biome` matches `biome` (the per-biome pool the
/// runtime draws from when an entrance spawns in that biome).
pub fn for_biome(biome: &str) -> impl Iterator<Item = &'static DungeonDef> {
    // Own the key so the returned iterator borrows nothing but the 'static registry.
    let biome = biome.to_string();
    // A delve is never placed in the world on its own (DG-11).
    registry().iter().filter(move |d| !d.delve && d.biome == biome)
}

/// The delves (DG-11): the long, repeatable dungeons, kept apart from the world's own pool.
pub fn delves() -> impl Iterator<Item = &'static DungeonDef> {
    registry().iter().filter(|d| d.delve)
}

/// The delve a new party belongs in (DG-21): of those a player can choose, the one whose deepest
/// floor tops out lowest.
pub fn gentlest_delve() -> Option<&'static DungeonDef> {
    delves().filter(|d| meld_proto::delves::by_key(&d.name).is_some()).min_by_key(|d| d.grids.iter().filter_map(|g| g.levels).map(|[_, hi]| hi).max())
}

/// Look a dungeon up by its unique `name`.
pub fn by_name(name: &str) -> Option<&'static DungeonDef> {
    registry().iter().find(|d| d.name == name)
}

/// Where the teleporter pad on `at` puts you, if it leads anywhere on this floor.
#[cfg(test)]
fn pad(d: &DungeonDef, floor: usize, at: (usize, usize)) -> Option<(usize, usize)> {
    let id = d.grids[floor].at(at.0, at.1).object.as_ref()?;
    let ends = || d.placements.iter().filter(|p| p.id == *id && p.floor == floor);
    let from = ends().any(|p| (p.x, p.y) == at && p.dir == Some(StairDir::Down));
    let to = ends().find(|p| p.dir == Some(StairDir::Up))?;
    (from && matches!(d.objects.get(id), Some(ObjectKind::Teleporter { .. }))).then_some((to.x, to.y))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_loads_and_is_nonempty() {
        assert!(!all().is_empty(), "DG-2 ships at least one authored dungeon");
    }

    #[test]
    fn the_gardens_supplies_are_things_a_new_account_can_use() {
        use meld_proto::consumables::{consumable, is_of_use, ConsumableEffect};
        for d in all() {
            for k in d.grids.iter().flat_map(|g| &g.supplies) {
                assert!(consumable(k).is_some(), "{}: {k} is not a supply", d.name);
            }
        }
        let d = by_name(meld_proto::delves::FIRST).unwrap();
        let climb: Vec<_> = d.grids[..d.grids.len() - 1].iter().filter(|g| !g.shop).collect();
        for (i, g) in climb.iter().enumerate() {
            assert!(g.supplies.iter().any(|k| k == "bloom_salve"), "floor {} heals nobody", i + 1);
            for def in g.supplies.iter().filter_map(|k| consumable(k)) {
                assert!(is_of_use(def, &[meld_proto::CharacterClass::Explorer]), "{} on floor {}", def.key, i + 1);
            }
        }
        let raises = |g: &meld_dungeon::Grid| {
            g.supplies.iter().filter_map(|k| consumable(k)).any(|c| c.effect == ConsumableEffect::Revive)
        };
        assert!(climb.iter().any(|g| raises(g)), "nothing down there raises the fallen");
    }

    #[test]
    fn a_co_op_gate_is_visible_from_the_definition() {
        // `verdant_barrow`'s G1 is `all[P1,P2,P3]` over momentary plates: three bodies.
        // The runtime currently latches plates so one player clears it, but the
        // AUTHORED requirement is what a party is warned about at the entrance — and
        // what binds again the moment `momentary` is honoured.
        let d = by_name("verdant_barrow").unwrap();
        assert_eq!(d.bodies_required(), 3, "its gate wants three plates held at once");

        // Every shipped dungeon reports something sane, and a soloable one says 1.
        for d in all() {
            let n = d.bodies_required();
            assert!((1..=4).contains(&n), "{} wants {n} bodies", d.name);
        }
        assert_eq!(by_name("guardia_forest").unwrap().bodies_required(), 1);
    }

    /// `qa/tests/dungeon_trap_death.rs` marches a bot EAST from the entry and expects to
    /// die, and it pins `verdant_barrow` to get a trap on that line. That is a dependency on
    /// this floor's SHAPE, and nothing here was holding it: the test used to pin a seed
    /// instead, the roll drifted to `guardia_forest` — whose entry row is deliberately clear,
    /// because it is the tutorial's dungeon — and the bot marched into the far wall and sat
    /// there until a 90-second deadline. A content edit could do the same again.
    ///
    /// Asserted here so the break is a one-line failure in a unit test rather than a timeout
    /// in a Postgres-backed bot run.
    #[test]
    fn the_barrow_still_opens_onto_a_trap_the_trap_test_can_walk_into() {
        let d = by_name("verdant_barrow").expect("verdant_barrow is shipped content");
        let entry = d
            .entrances
            .iter()
            .find(|p| p.floor == 0)
            .expect("floor 0 has the overworld entry");
        // A trap on the same row, east of the entry, with clear floor the whole way to it —
        // which is exactly what "march east and die" needs.
        let trap = d
            .placements
            .iter()
            .filter(|p| matches!(d.objects.get(&p.id), Some(crate::ObjectKind::Trap { .. })))
            .filter(|p| p.floor == 0 && p.y == entry.y && p.x > entry.x)
            .min_by_key(|p| p.x)
            .unwrap_or_else(|| {
                panic!(
                    "no trap east of the entry on floor 0 — `dungeon_trap_death` marches east \
                     and would time out rather than fail"
                )
            });
        for x in (entry.x + 1)..trap.x {
            assert_eq!(
                d.grids[0].at(x, entry.y).tile,
                meld_dungeon::Tile::Floor,
                "something blocks the walk east at x={x}; the bot would stop short of the trap"
            );
        }
    }

    /// EVERY AUTHORED `sprite` MUST BE ART THE CLIENT ACTUALLY LOADS.
    ///
    /// `[boss.B1] sprite` is a free string — the parser takes anything, and the
    /// solvability gate does not care what a boss looks like. So a typo (`sepulchre`)
    /// compiles, validates, ships, and then `creature_sprite` HASHES the unknown kind
    /// into the fallback pool: the set piece the whole dungeon points at renders as a
    /// random 32px billboard, and nothing anywhere says so. `twingolem` did exactly that
    /// in the Ocean Palace for a long time.
    ///
    /// Held against `meld_proto::bosses::sprite_is_loadable` because that is the same list
    /// the client's `boss_keys()` loads from — the two sides cannot drift.
    #[test]
    fn every_authored_boss_sprite_has_art() {
        let mut checked = 0;
        for d in all() {
            for (id, kind) in &d.objects {
                if let ObjectKind::Boss { sprite, .. } = kind {
                    assert!(
                        meld_proto::bosses::sprite_is_loadable(sprite),
                        "{}'s {id} names sprite {sprite:?}, which the client loads no art \
                         for — it would draw as a hashed fallback billboard. Use a \
                         `meld_proto::bosses` key, or declare it in `bosses::DUNGEON_SPRITES` \
                         and install the art under `client/.../assets/bosses/{sprite}/`.",
                        d.name,
                    );
                    checked += 1;
                }
            }
        }
        assert!(checked > 0, "the pool has bosses to check");
    }

    /// A drawn boss (DG-34) stands on a floor authored for another, so it has to be a NAMED
    /// boss: one with art, a kit and a title. A bespoke dungeon sprite has no kit of its own.
    #[test]
    fn every_drawn_boss_is_a_named_boss() {
        let mut checked = 0;
        for d in all() {
            for b in d.boss_tiers.iter().flatten() {
                assert!(meld_proto::bosses::is_boss(b), "{}'s boss_tiers names {b:?}, not a named boss", d.name);
                checked += 1;
            }
        }
        assert!(checked > 0, "a delve draws its bosses");
    }

    /// A TRAP'S `kind` PICKS ITS ART, and there are exactly six sets drawn.
    ///
    /// Same free-string trap as the sprite above, one object type over: `kind` reaches the
    /// client as `trap:<kind>` and selects `trap_<kind>_0..3`. An unauthored kind draws
    /// nothing recognisable, and a trap is the one thing whose warning has to be legible
    /// before you step on it.
    #[test]
    fn every_authored_trap_kind_has_art() {
        // The four-sprite sets installed under the client's assets (world_render::PROP_KEYS).
        const DRAWN: &[&str] = &["thorns", "dart", "snare", "rune", "acid", "pit"];
        for d in all() {
            for (id, kind) in &d.objects {
                if let ObjectKind::Trap { kind: k, .. } = kind {
                    assert!(
                        DRAWN.contains(&k.as_str()),
                        "{}'s {id} is a {k:?} trap, and only {DRAWN:?} have art",
                        d.name,
                    );
                }
            }
        }
    }

    /// THE POOL ACTUALLY USES ITS OWN MECHANICS. A vocabulary nothing authors is a
    /// vocabulary that rots: `room_clear` sat in the DG-1 grammar with no runtime for as
    /// long as it existed, and `seq` meant `all` for as long as anything used it. A
    /// mechanic with no instance passes every test it has.
    #[test]
    fn the_pool_exercises_the_vocabulary_it_ships() {
        let uses = |f: &dyn Fn(&ObjectKind) -> bool| all().iter().any(|d| d.objects.values().any(f));
        assert!(
            uses(&|k| matches!(k, ObjectKind::Spawn { .. })),
            "no dungeon places a room SPAWN, so DG-10's ordinary encounter is dead content"
        );
        let clears = all().iter().any(|d| {
            d.objects.values().filter_map(|k| k.condition()).any(|c| {
                let mut refs = Vec::new();
                c.referenced(&mut refs);
                refs.iter().any(|(id, _)| {
                    matches!(d.objects.get(id), Some(ObjectKind::Spawn { .. }))
                })
            })
        });
        assert!(clears, "no barrier is held by a room_clear, so nothing gates on a fight");
        assert!(uses(&|k| matches!(k, ObjectKind::Boss { .. })));
        assert!(uses(&|k| matches!(k, ObjectKind::Key)));
        assert!(uses(&|k| matches!(k, ObjectKind::Trap { .. })));
    }

    #[test]
    fn every_embedded_dungeon_revalidates_at_runtime() {
        // Belt-and-suspenders: the build already validated these, but prove the
        // embedded form round-trips back to a still-valid def.
        for d in all() {
            assert!(validate(d).is_empty(), "embedded dungeon {:?} must stay valid", d.name);
            assert!(!d.entrances.is_empty() && !d.exits.is_empty());
        }
    }

    #[test]
    fn names_are_unique_and_lookups_work() {
        for d in all() {
            assert!(by_name(&d.name).is_some(), "by_name finds {:?}", d.name);
        }
        let names: Vec<&str> = all().iter().map(|d| d.name.as_str()).collect();
        let mut deduped = names.clone();
        deduped.sort_unstable();
        deduped.dedup();
        assert_eq!(names.len(), deduped.len(), "dungeon names are unique");
    }

    #[test]
    fn for_biome_filters() {
        // Delves are the exception: they are kept out on purpose (DG-11).
        for d in all().iter().filter(|d| !d.delve) {
            assert!(
                for_biome(&d.biome).any(|x| x.name == d.name),
                "{:?} appears in its biome pool {:?}",
                d.name,
                d.biome
            );
        }
        assert_eq!(for_biome("no_such_biome").count(), 0);
    }
}

#[cfg(test)]
mod delve_tests {
    use super::*;
    use std::collections::{HashSet, VecDeque};

    fn underfold() -> &'static DungeonDef {
        by_name("underfold").expect("the delve is embedded")
    }

    /// The floors that are depths: every one but the shop, each by its first level.
    fn depths(d: &DungeonDef) -> Vec<usize> {
        (0..d.grids.len()).filter(|f| !d.grids[*f].shop && !d.grids[*f].continues).collect()
    }

    /// Every level of every depth (DG-35): what a party walks, fights and loots.
    fn levels(d: &DungeonDef) -> Vec<usize> {
        (0..d.grids.len()).filter(|f| !d.grids[*f].shop).collect()
    }

    #[test]
    fn every_trade_has_somebody_of_its_own_on_every_shop_floor() {
        use meld_proto::keepers::Keeper;
        for name in ["sunken_garden", "underfold", "still_point"] {
            let d = by_name(name).expect("a delve");
            for f in (0..d.grids.len()).filter(|f| d.grids[*f].shop) {
                let people: Vec<_> = d
                    .placements
                    .iter()
                    .filter(|p| p.floor == f)
                    .filter_map(|p| match d.objects.get(&p.id) {
                        Some(ObjectKind::Vendor(k)) => Some((*k, p.x as f64, p.y as f64)),
                        _ => None,
                    })
                    .collect();
                assert_eq!(people.len(), Keeper::ALL.len(), "{name}");
                for k in Keeper::ALL {
                    assert_eq!(people.iter().filter(|(who, ..)| *who == k).count(), 1, "{name}: {k:?}");
                }
                for (i, a) in people.iter().enumerate() {
                    for b in &people[i + 1..] {
                        assert!((a.1 - b.1).hypot(a.2 - b.2) >= 4.0, "{name}: {:?} and {:?} talk over each other", a.0, b.0);
                    }
                }
            }
        }
    }

    #[test]
    fn nothing_fights_in_either_of_the_underfolds_shops() {
        let d = underfold();
        let shops: Vec<usize> = (0..d.grids.len()).filter(|f| d.grids[*f].shop).collect();
        assert_eq!(shops.len(), 2, "one that is copied between floors, and one under the last");
        for f in shops {
            assert_eq!(on_floor(d, f, |k| matches!(k, ObjectKind::Spawn { .. } | ObjectKind::Boss { .. })), 0);
            assert!(!d.grids[f].goals.any());
        }
    }

    fn on_floor(d: &DungeonDef, floor: usize, want: impl Fn(&ObjectKind) -> bool) -> usize {
        d.placements
            .iter()
            .filter(|p| p.floor == floor && d.objects.get(&p.id).is_some_and(&want))
            .count()
    }

    /// A delve is played on purpose. If one ever turned up behind an ordinary entrance, a
    /// first-time player would walk into a hundred-level dungeon.
    #[test]
    fn a_delve_is_never_placed_in_the_world() {
        assert!(delves().any(|d| d.name == "underfold"));
        for d in all().iter().filter(|d| d.delve) {
            assert!(for_biome(&d.biome).all(|found| found.name != d.name), "{} is in the pool", d.name);
        }
    }

    #[test]
    fn ten_floors_climb_ten_levels_each() {
        let d = underfold();
        assert_eq!(depths(d).len(), 10);
        for (depth, &floor) in depths(d).iter().enumerate() {
            let lo = depth as u32 * 10 + 1;
            assert_eq!(d.grids[floor].levels, Some([lo, lo + 9]), "depth {}", depth + 1);
        }
    }

    #[test]
    fn a_boss_holds_every_second_floor_and_no_other() {
        let d = underfold();
        for (depth, &floor) in depths(d).iter().enumerate() {
            let bosses: usize =
                d.floor_span(floor).map(|l| on_floor(d, l, |k| matches!(k, ObjectKind::Boss { .. }))).sum();
            assert_eq!(bosses, usize::from(depth % 2 == 1), "depth {}", depth + 1);
        }
    }

    #[test]
    fn every_floor_has_fights_and_enough_spots_for_its_chests_and_nodes() {
        let d = underfold();
        for floor in levels(d) {
            let g = &d.grids[floor];
            assert!(on_floor(d, floor, |k| matches!(k, ObjectKind::Spawn { .. })) >= 6);
            let chests = on_floor(d, floor, |k| matches!(k, ObjectKind::Chest { .. }));
            let nodes = on_floor(d, floor, |k| matches!(k, ObjectKind::Node));
            // More spots than appear, or there is nothing random about it.
            assert!(g.chests.is_some_and(|n| n > 0 && n < chests), "floor {} chests", floor + 1);
            assert!(g.nodes.is_some_and(|n| n > 0 && n < nodes), "floor {} nodes", floor + 1);
        }
    }

    /// Shortest walk from `from` to `to` over open floor, doors shut, avoiding `blocked`.
    fn walk(
        d: &DungeonDef,
        floor: usize,
        from: (usize, usize),
        to: (usize, usize),
        blocked: &HashSet<(usize, usize)>,
    ) -> Option<Vec<(usize, usize)>> {
        use crate::pad;
        let g = &d.grids[floor];
        let open = |(x, y): (usize, usize)| {
            let c = g.at(x, y);
            c.tile == Tile::Floor
                && !c.object.as_ref().is_some_and(|id| d.objects[id].is_barrier())
        };
        let mut came = std::collections::HashMap::from([(from, from)]);
        let mut queue = VecDeque::from([from]);
        while let Some(at) = queue.pop_front() {
            if at == to {
                let mut path = vec![at];
                while *path.last().unwrap() != from {
                    path.push(came[path.last().unwrap()]);
                }
                return Some(path);
            }
            let (x, y) = at;
            for next in [(x + 1, y), (x.wrapping_sub(1), y), (x, y + 1), (x, y.wrapping_sub(1))].into_iter().chain(pad(d, floor, at)) {
                if next.0 < g.width && next.1 < g.height && open(next) && !blocked.contains(&next) && !came.contains_key(&next) {
                    came.insert(next, at);
                    queue.push_back(next);
                }
            }
        }
        None
    }

    /// `d` with what a floor's own puzzle opens standing open, and the dark drawn back: the
    /// content check proves them all.
    fn worked(d: &DungeonDef) -> DungeonDef {
        let mut d = d.clone();
        let opens = |id: &str| matches!(d.objects.get(id), Some(ObjectKind::Buffer | ObjectKind::SignalBox | ObjectKind::Heart | ObjectKind::Table | ObjectKind::Seating));
        let gone: HashSet<String> = d
            .objects
            .iter()
            .filter(|(_, k)| k.is_barrier() && matches!(k.condition(), Some(Condition::Ref(id)) if opens(id)))
            .chain(d.objects.iter().filter(|(_, k)| **k == ObjectKind::Dark))
            .map(|(id, _)| id.clone())
            .collect();
        for c in d.grids.iter_mut().flat_map(|g| g.cells.iter_mut()).filter(|c| c.object.as_ref().is_some_and(|id| gone.contains(id))) {
            c.object = None;
        }
        d
    }

    /// A pack walled off can never fall, and a floor that asks for all of them never opens.
    #[test]
    fn nothing_on_a_delve_floor_is_walled_off() {
        for d in delves() {
            let d = &worked(d);
            for floor in 0..d.grids.len() {
                let on: Vec<_> = d.placements.iter().filter(|p| p.floor == floor).collect();
                for p in &on[1..] {
                    let way = walk(d, floor, (on[0].x, on[0].y), (p.x, p.y), &HashSet::new());
                    assert!(way.is_some(), "{} grid {floor}: {} at {},{} is walled off", d.name, p.id, p.x, p.y);
                }
            }
        }
    }

    /// Shut off the middle of the shortest route and there is still a way through: from
    /// where you arrive to whatever takes you on (the boss, or the stair down). The fifteen
    /// cells round each end are left open, since every route has to leave and arrive. What
    /// is shut reaches six cells either side, the whole width of a passage.
    #[test]
    fn every_floor_has_more_than_one_way_through() {
        let d = underfold();
        for floor in levels(d) {
            let cell = |want: &dyn Fn(&Placement) -> bool| {
                d.placements.iter().find(|p| p.floor == floor && want(p)).map(|p| (p.x, p.y))
            };
            let from = cell(&|p| p.dir == Some(StairDir::Up))
                .unwrap_or((d.entrances[0].x, d.entrances[0].y));
            let to = cell(&|p| matches!(d.objects[&p.id], ObjectKind::Boss { .. }))
                .or_else(|| cell(&|p| p.dir == Some(StairDir::Down)))
                .expect("every floor leads somewhere");
            let route = walk(d, floor, from, to, &HashSet::new())
                .unwrap_or_else(|| panic!("floor {}: no way through", floor + 1));
            let far = |a: (usize, usize), b: (usize, usize)| a.0.abs_diff(b.0).max(a.1.abs_diff(b.1)) > 15;
            let blocked: HashSet<_> = route
                .iter()
                .filter(|c| far(**c, from) && far(**c, to))
                .flat_map(|&(x, y)| {
                    (x.saturating_sub(6)..=x + 6)
                        .flat_map(move |bx| (y.saturating_sub(6)..=y + 6).map(move |by| (bx, by)))
                })
                // Not past the ends' own allowance, or the radius eats the first junction.
                .filter(|c| far(*c, from) && far(*c, to))
                .collect();
            assert!(!blocked.is_empty(), "floor {}: too short to test", floor + 1);
            assert!(
                walk(d, floor, from, to, &blocked).is_some(),
                "floor {}: only one way through",
                floor + 1
            );
        }
    }
}

#[cfg(test)]
mod first_delve_tests {
    use super::*;
    use meld_proto::delves;
    use meld_proto::unlocks::{self, Trigger};

    fn garden() -> &'static DungeonDef {
        by_name(delves::FIRST).expect("the first delve is shipped content")
    }

    fn bosses_on(d: &DungeonDef, floor: usize) -> Vec<Option<u32>> {
        d.placements
            .iter()
            .filter(|p| p.floor == floor)
            .filter_map(|p| match d.objects.get(&p.id) {
                Some(ObjectKind::Boss { hp_percent, .. }) => Some(*hp_percent),
                _ => None,
            })
            .collect()
    }

    fn largest_pack_on(d: &DungeonDef, floor: usize) -> u32 {
        d.placements
            .iter()
            .filter(|p| p.floor == floor)
            .filter_map(|p| match d.objects.get(&p.id) {
                Some(ObjectKind::Spawn { count, .. }) => Some(*count),
                _ => None,
            })
            .max()
            .unwrap_or(0)
    }

    /// The two registries agree: every delve the client can offer is content the server
    /// can load, and every delve in content is one the town knows how to name.
    #[test]
    fn the_named_delves_are_the_shipped_delves() {
        let mut content: Vec<&str> = delves().map(|d| d.name.as_str()).collect();
        let mut named: Vec<&str> = delves::DELVES.iter().chain([&delves::BELOW, &delves::BESIDE, &delves::DETOUR]).map(|d| d.key).collect();
        content.sort_unstable();
        named.sort_unstable();
        assert_eq!(content, named);
    }

    /// A party that names no delve goes down the gentle one.
    #[test]
    fn the_first_delve_is_the_gentlest() {
        assert_eq!(
            gentlest_delve().map(|d| d.name.as_str()),
            Some(delves::FIRST)
        );
    }

    #[test]
    fn its_floors_climb_gently_from_level_one() {
        let d = garden();
        let floors: Vec<_> = d.grids.iter().filter(|g| !g.shop).collect();
        assert_eq!(floors.len(), 6);
        let levels: Vec<[u32; 2]> = floors
            .iter()
            .map(|g| g.levels.expect("levelled"))
            .collect();
        assert_eq!(levels[0][0], 1, "floor 1 opens on level-1 creatures");
        for w in levels.windows(2) {
            assert!(
                w[0][0] <= w[1][0] && w[0][1] <= w[1][1],
                "levels only climb: {levels:?}"
            );
        }
        for f in 0..3 {
            assert!(
                largest_pack_on(d, f) <= 2,
                "floor {} meets a lone hero two bodies at a time at most",
                f + 1
            );
        }
    }

    /// Floor 2's boss is the first boss a new player meets, sized for one hero.
    #[test]
    fn the_first_boss_is_a_small_one() {
        let d = garden();
        let bosses = bosses_on(d, 1);
        assert_eq!(bosses.len(), 1);
        assert!(
            bosses[0].is_some_and(|p| p < 100),
            "it is smaller than an ordinary boss"
        );
        assert!(
            d.floor_goals(1).beat_boss,
            "and it stands between you and the way on"
        );
    }

    #[test]
    fn the_second_floors_boss_earns_the_hunter_and_the_climb_stops_at_the_third_and_fourth_slots() {
        let d = garden();
        let hunter = unlocks::unlock("class_hunter").unwrap();
        let Trigger::BossBeaten { boss } = hunter.trigger else { panic!("{:?}", hunter.trigger) };
        assert_eq!(hunter.requires, None, "a lone hero can earn it");
        let on: Vec<usize> = d
            .placements
            .iter()
            .filter(|p| matches!(d.objects.get(&p.id), Some(ObjectKind::Boss { sprite, .. }) if sprite == boss))
            .map(|p| p.floor)
            .collect();
        assert_eq!(on, [1]);
        for (floor, slot) in [(4, "party_slot_3"), (5, "party_slot_4")] {
            let opens = unlocks::unlock(slot).unwrap().trigger;
            let Trigger::HeroesAtLevel { heroes: 1, level } = opens else { panic!("{opens:?}") };
            assert_eq!(d.floor_goals(floor).reach_level, Some(level as u32), "{slot}");
        }
    }

    /// DG-130, owner's rule: the inn is the one chance to go home.
    #[test]
    fn the_only_way_home_is_at_the_inn_under_the_healer_boss() {
        let d = garden();
        let inns: Vec<usize> = (0..d.grids.len()).filter(|f| d.grids[*f].shop).collect();
        assert_eq!(inns, [3]);
        assert_eq!(d.depth_of(3), 3, "it is no floor of its own");
        assert!((0..d.grids.len()).all(|f| (d.ways_home(f).count() > 0) == (f == 3)), "the door on floor 1 included");
    }

    /// DG-126: three meetings, one for each place beside the first hero, all before the last
    /// floor, and each on a floor that has what it is about.
    #[test]
    fn a_lone_hero_meets_three_others_before_the_last_floor() {
        let d = garden();
        let meets: Vec<_> = d.grids.iter().map(|g| g.meet).collect();
        let (fight, trap, elite) = (Some(Meeting::Fight), Some(Meeting::Trap), Some(Meeting::Elite));
        assert_eq!(meets, [None, None, fight, None, elite, trap, None]);
        assert_eq!(bosses_on(d, 2).len(), 1);
        assert!(d.grids[5].traps.is_some_and(|n| n > 0));
        for floor in [2, 4, 5] {
            assert!(d.floor_goals(floor).gates(), "a meeting missed on floor {floor} is made up for at its gate");
        }
    }

    #[test]
    fn the_third_floor_ends_on_a_boss_a_lone_hero_may_fall_to() {
        let d = garden();
        assert_eq!(bosses_on(d, 2).len(), 1);
        assert!(d.floor_goals(2).beat_boss);
        let resonant = unlocks::unlock("class_resonant").unwrap();
        assert!(matches!(resonant.trigger, Trigger::PartyWipe { heroes: 1 }));
        assert_eq!(resonant.requires, None, "a lone hero can earn it");
    }

    #[test]
    fn the_garden_ends_at_level_thirty_on_a_fight_nobody_can_win() {
        let d = garden();
        assert_eq!(d.floor_goals(5).reach_level, Some(30));
        let last: Vec<usize> = (0..d.grids.len()).filter(|&f| d.last_stand(f)).map(|f| d.depth_of(f)).collect();
        assert_eq!(last, [delves::LAST_STAND_FLOOR as usize]);
        assert_eq!(d.depth_of(d.finishing_floor()), 3, "beating the healer boss is still what finishes it");
        assert!(delves().filter(|d| d.name != "sunken_garden").all(|d| d.finishing_floor() == d.grids.len() - 1));
        // The client says what a boss's wound is by the floor it is on.
        let wasting = d.placements.iter().find(|p| {
            matches!(d.objects.get(&p.id), Some(ObjectKind::Boss { wasting: true, .. }))
        });
        assert_eq!(wasting.map(|p| p.floor as u32 + 1), Some(delves::FIRST_WASTING_FLOOR));
    }
}

#[cfg(test)]
mod drawn_delve_tests {
    use super::*;

    pub(super) const RULES: DrawRules = DrawRules {
        tiles_per_sec: 6.0,
        escape_walk_mult: 3.0,
        escape_secs_per_pack: 15.0,
        reach_level_share: 0.5,
        survive_wave_secs: 60,
        survive_wave_packs: 2,
        survive_pack_share: 0.15,
        shop_floors: 3,
    };

    fn underfold() -> &'static DungeonDef {
        by_name("underfold").expect("the delve is embedded")
    }

    #[test]
    fn only_the_underfold_is_drawn() {
        assert!(underfold().drawn);
        assert!(!by_name("sunken_garden").unwrap().drawn, "each of its floors is one step of the lesson");
    }

    #[test]
    fn every_draw_of_the_underfold_is_a_delve_the_gate_accepts() {
        for seed in 0..200 {
            let d = draw(underfold(), seed, &RULES);
            assert_eq!(validate(&d), Vec::new(), "seed {seed}");
            assert_eq!(check_time_limits(&d, RULES.tiles_per_sec), Vec::new(), "seed {seed}");
        }
    }

    fn depths(d: &DungeonDef) -> Vec<usize> {
        (0..d.grids.len()).filter(|f| !d.grids[*f].shop && !d.grids[*f].continues).collect()
    }

    fn joined(seed: u64) -> DungeonDef {
        let base = underfold();
        let below = by_name(base.below.as_deref().expect("something lies under it")).expect("shipped");
        join(draw(base, seed, &RULES), below)
    }

    #[test]
    fn four_floors_hang_under_the_tenth_and_change_nothing_above_it() {
        for seed in 0..200 {
            let (alone, d) = (draw(underfold(), seed, &RULES), joined(seed));
            assert_eq!(validate(&d), Vec::new(), "seed {seed}");
            let last = alone.grids.len() - 1;
            assert_eq!(d.beyond, Some(last + 1));
            assert_eq!(d.grids[..last], alone.grids[..last]);
            assert_eq!(d.depth_of(d.finishing_floor()), 10, "the tenth is still what finishes the Underfold");
            assert_eq!(d.depth_of(d.beyond.unwrap()), meld_proto::delves::BELOW_FROM as usize);
            assert_eq!(d.depth_of(d.bottom().unwrap()), 14);
            assert_eq!(alone.bottom(), None);
        }
    }

    #[test]
    fn every_run_hides_one_floor_beside_a_deep_one_and_changes_no_other() {
        let aside = by_name(underfold().aside.as_deref().expect("something lies beside it")).expect("shipped");
        for seed in 0..200 {
            let alone = joined(seed);
            let d = join_aside(alone.clone(), aside, seed);
            assert_eq!(validate(&d), Vec::new(), "seed {seed}");
            let at = d.hidden_floor().unwrap_or_else(|| panic!("seed {seed} hides nothing"));
            let host = d.grids[at].aside_of.unwrap();
            assert_eq!((at, d.grids.len()), (alone.grids.len(), at + 1));
            assert!((7..=9).contains(&d.depth_of(host)), "seed {seed}");
            assert_eq!(boss_on(&d, at), Some(meld_proto::bosses::HIDDEN));
            assert_eq!((d.bottom(), d.beyond), (alone.bottom(), alone.beyond));
            for f in 0..at {
                assert_eq!(d.depth_of(f), alone.depth_of(f));
                assert_eq!(d.way_on(f).collect::<Vec<_>>(), alone.way_on(f).collect::<Vec<_>>());
                if f != host {
                    assert_eq!(d.grids[f], alone.grids[f], "seed {seed} floor {f}");
                }
            }
        }
    }

    #[test]
    fn a_detour_takes_one_plain_floor_s_place_and_changes_no_other() {
        let base = underfold();
        let aside = by_name(base.aside.as_deref().unwrap()).unwrap();
        let guest = by_name(base.detour.as_deref().expect("some runs have one")).expect("shipped");
        let mut depths = std::collections::BTreeSet::new();
        for seed in 0..200 {
            let was = join_aside(joined(seed), aside, seed);
            let d = detour(was.clone(), guest, seed);
            assert_eq!(validate(&d), Vec::new(), "seed {seed}");
            let changed: Vec<usize> = (0..d.grids.len()).filter(|&f| d.grids[f] != was.grids[f]).collect();
            let [at] = changed[..] else { panic!("seed {seed} changed floors {changed:?}") };
            assert_eq!((d.grids.len(), d.beyond, d.bottom(), d.hidden_floor()), (was.grids.len(), was.beyond, was.bottom(), was.hidden_floor()));
            assert_eq!((boss_on(&was, at), boss_on(&d, at)), (None, Some("hindmost")), "seed {seed}");
            assert_eq!((d.grids[at].levels, d.grids[at].attack_percent), (was.grids[at].levels, was.grids[at].attack_percent));
            assert!(d.floor_goals(at).beat_boss && d.ways_home(at).count() == 0, "seed {seed}");
            assert_eq!(d.way_on(at).count(), 1, "seed {seed}");
            depths.insert(d.depth_of(at));
        }
        assert!(depths.len() >= 3, "it is met at different depths: {depths:?}");
    }

    #[test]
    fn past_the_tenth_each_boss_is_followed_by_a_way_home_and_a_way_down() {
        let d = joined(7);
        let from = d.finishing_floor();
        let bosses: Vec<&str> = (from + 1..d.grids.len()).filter_map(|f| boss_on(&d, f)).collect();
        assert_eq!(bosses, meld_proto::bosses::MAJOR);
        let mut top = 0;
        for f in (from + 1..d.grids.len()).filter(|f| !d.grids[*f].shop) {
            let home = d.exits.iter().any(|e| e.floor == f);
            let down = d.placements.iter().any(|p| p.floor == f && p.dir == Some(StairDir::Down));
            assert!(d.grids[f].goals.beat_boss && home, "floor {f}");
            assert_eq!(down, Some(f) != d.bottom(), "floor {f}");
            let [low, high] = d.grids[f].levels.unwrap();
            assert!(low > top, "floor {f} is no deeper than the last");
            top = high;
        }
        let shops: Vec<usize> = (from..d.grids.len()).filter(|f| d.grids[*f].shop).collect();
        assert_eq!(shops, [from, d.bottom().unwrap() - 1], "a stop before the first of them and before the last");
    }

    /// DG-138, owner's rule: above the Still Point, a shop is the only chance to go home.
    #[test]
    fn the_underfold_s_ways_home_are_all_at_its_shops() {
        let aside = by_name(underfold().aside.as_deref().unwrap()).unwrap();
        for seed in 0..200 {
            let d = join_aside(joined(seed), aside, seed);
            let above = |f: &usize| *f < d.beyond.unwrap() || Some(*f) == d.hidden_floor();
            for f in (0..d.grids.len()).filter(above) {
                assert_eq!(d.ways_home(f).count(), usize::from(d.grids[f].shop), "seed {seed} floor {f}");
            }
            let after: Vec<usize> = (0..d.grids.len()).filter(above).filter(|f| d.grids[*f].shop).map(|f| d.depth_of(f)).collect();
            assert!(
                matches!(after[..], [1..=3, 4..=6, 7..=9, 10]),
                "seed {seed}: ways home under floors {after:?}, so a party goes too long without one"
            );
        }
    }

    #[test]
    fn a_deeper_floor_has_more_traps_whichever_floor_is_drawn() {
        let on = |d: &DungeonDef, f: usize| -> usize { d.floor_span(f).filter_map(|l| d.grids[l].traps).sum() };
        for seed in 0..200 {
            let d = draw(underfold(), seed, &RULES);
            let traps: Vec<usize> = depths(&d).into_iter().map(|f| on(&d, f)).collect();
            assert_eq!(traps, std::iter::once(4).chain(7..=15).collect::<Vec<_>>(), "seed {seed}");
        }
        let garden = by_name("sunken_garden").unwrap();
        assert_eq!(depths(garden).into_iter().map(|f| on(garden, f)).collect::<Vec<_>>(), [0, 2, 2, 5, 4, 0]);
    }

    /// The hearth plains floor once walled off four rooms: a `clear` drawn there could not
    /// be met.
    #[test]
    fn everything_on_a_delve_floor_can_be_walked_to() {
        for d in delves() {
            for (floor, g) in d.grids.iter().enumerate() {
                let here: Vec<&Placement> =
                    d.placements.iter().chain(&d.entrances).chain(&d.exits).filter(|p| p.floor == floor).collect();
                let mut seen = std::collections::HashSet::from([(here[0].x, here[0].y)]);
                let mut queue = vec![(here[0].x, here[0].y)];
                while let Some((x, y)) = queue.pop() {
                    for n in [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)].into_iter().chain(crate::pad(d, floor, (x, y))) {
                        if n.0 < g.width && n.1 < g.height && g.at(n.0, n.1).tile == Tile::Floor && seen.insert(n) {
                            queue.push(n);
                        }
                    }
                }
                for p in here {
                    assert!(seen.contains(&(p.x, p.y)), "{} floor {floor}: {} is walled off", d.name, p.id);
                }
            }
        }
    }

    #[test]
    fn a_draw_moves_the_floors_but_not_the_depths() {
        let base = underfold();
        let at = depths(base);
        let n = at.len();
        let mut orders = std::collections::HashSet::new();
        for seed in 0..200 {
            let d = draw(base, seed, &RULES);
            assert_eq!(d, draw(base, seed, &RULES), "a seed draws one Underfold");
            let here = depths(&d);
            assert_eq!(here.len(), n, "every depth is still there");
            let b: Vec<String> = here.iter().map(|f| d.floor_biome(*f).to_string()).collect();
            assert_eq!(b[0], base.floor_biome(at[0]), "the entrance floor stays first");
            assert_eq!(b[n - 1], base.floor_biome(at[n - 1]), "the last floor stays last");
            for (depth, (&f, &was)) in here.iter().zip(&at).enumerate() {
                for level in d.floor_span(f) {
                    let of = |g: &Grid| (g.levels, g.attack_percent, g.health_percent);
                    assert_eq!(of(&d.grids[level]), of(&base.grids[was]), "how strong it is belongs to the depth");
                }
                let last = d.last_level(f);
                assert!((f..last).all(|l| !d.grids[l].goals.any()), "seed {seed}: a goal above the last level");
                let boss = d.bosses_on(last).next().is_some();
                assert_eq!(boss, base.bosses_on(base.last_level(was)).next().is_some(), "a boss every other depth");
                let g = d.grids[last].goals;
                if boss {
                    assert!(g.beat_boss && g.time_limit.is_none() && g.reach_level.is_none() && g.survive.is_none());
                    assert!(!g.hunt_elites);
                } else {
                    let drawn = [g.time_limit.is_some(), g.reach_level.is_some(), g.survive.is_some(), g.hunt_elites];
                    assert!(!g.beat_boss && drawn.iter().filter(|x| **x).count() <= 1, "seed {seed} depth {depth}");
                }
            }
            orders.insert(b);
        }
        assert!(orders.len() > 20, "only {} orders in 200 draws", orders.len());
    }

    /// CANON D27 (DG-35): the desert floor is three levels, drawn as one floor wherever
    /// it lands, paying what its depth pays across all three.
    #[test]
    fn a_floor_of_three_levels_is_drawn_as_one() {
        let base = underfold();
        let deep: Vec<usize> = depths(base).into_iter().filter(|&f| base.floor_span(f).count() > 1).collect();
        assert_eq!(deep.len(), 1, "one floor of several levels");
        assert_eq!(base.floor_span(deep[0]).count(), 3);
        let paid = |d: &DungeonDef, f: usize| -> u64 {
            d.floor_span(f)
                .map(|l| {
                    let bodies: u64 = d
                        .placements
                        .iter()
                        .filter(|p| p.floor == l)
                        .filter_map(|p| match d.objects.get(&p.id) {
                            Some(ObjectKind::Spawn { count, .. }) => Some(u64::from(*count)),
                            _ => None,
                        })
                        .sum();
                    bodies * u64::from(d.grids[l].xp_percent.unwrap_or(100))
                })
                .sum()
        };
        let mut slots = std::collections::HashSet::new();
        for seed in 0..200 {
            let d = draw(base, seed, &RULES);
            let at = depths(&d);
            let (depth, &f) = at.iter().enumerate().find(|(_, &f)| d.floor_span(f).count() == 3).expect("drawn whole");
            slots.insert(depth);
            for (i, level) in d.floor_span(f).enumerate() {
                assert_eq!(d.floor_biome(level), "desert", "seed {seed}");
                let (number, at_level, of) = d.place_of(level);
                assert_eq!((at_level, of), (i + 1, 3));
                assert_eq!(number, d.place_of(f).0, "one floor number for every level");
            }
            let slot = depths(base)[depth];
            let (want, have) = (paid(base, slot), paid(&d, f));
            assert!(have.abs_diff(want) * 50 <= want, "seed {seed}: pays {have} at a depth worth {want}");
        }
        assert!(slots.len() >= 3, "it stands at more than one depth: {slots:?}");
    }

    #[test]
    fn shops_stand_between_floors_where_the_seed_puts_them() {
        let base = underfold();
        let n = depths(base).len();
        let grids = (0..base.grids.len()).filter(|f| !base.grids[*f].shop).count();
        let mut gaps = std::collections::HashSet::new();
        for seed in 0..200 {
            let d = draw(base, seed, &RULES);
            let shops: Vec<usize> = (0..d.grids.len()).filter(|f| d.grids[*f].shop).collect();
            assert_eq!(shops.len(), RULES.shop_floors as usize + 1, "seed {seed}");
            assert_eq!(d.grids.len(), grids + shops.len());
            let (&foot, between) = shops.split_last().unwrap();
            assert_eq!(foot + 1, d.grids.len(), "one stands under the last floor in every run");
            for &f in between {
                assert!(f > 0 && f + 1 < foot, "a shop is between floors");
                assert!(!d.grids[f - 1].shop && !d.grids[f + 1].shop, "never two in a row");
                assert!(!d.grids[f].goals.any());
                gaps.insert(depths(&d).iter().filter(|x| **x < f).count());
            }
            let after: Vec<usize> = shops.iter().map(|f| depths(&d).iter().filter(|x| *x < f).count()).collect();
            assert!(
                (1..=3).contains(&after[0]) && (4..=6).contains(&after[1]) && (7..=9).contains(&after[2]),
                "seed {seed}: one shop in each third, not after floors {after:?}"
            );
        }
        assert_eq!(gaps.len(), n - 1, "every gap between floors gets a shop in some run");
    }

    #[test]
    fn a_drawn_goal_takes_its_number_from_the_floor() {
        let base = underfold();
        let (mut escapes, mut gates, mut holds, mut hunts, mut plain) = (0, 0, 0, 0, 0);
        for seed in 0..200 {
            let d = draw(base, seed, &RULES);
            for f in 0..d.grids.len() {
                let g = d.grids[f].goals;
                if g.hunt_elites {
                    hunts += 1;
                    let packs = d
                        .placements
                        .iter()
                        .filter(|p| p.floor == f && matches!(d.objects.get(&p.id), Some(ObjectKind::Spawn { .. })))
                        .count();
                    assert!(packs > 0, "seed {seed} floor {f}: a hunt with no elite to find");
                }
                let last = d.last_level(f) == f;
                if last && !d.grids[f].shop && !g.any() {
                    plain += 1;
                }
                if let Some(limit) = g.time_limit {
                    escapes += 1;
                    let cells: usize = d.floor_span(f).map(|l| fastest_walk(&d, l).unwrap()).sum();
                    let walk = cells as f64 / RULES.tiles_per_sec;
                    assert!(limit as f64 >= walk * RULES.escape_walk_mult, "seed {seed} floor {f}");
                }
                if let Some(level) = g.reach_level {
                    gates += 1;
                    let [lo, hi] = d.grids[f].levels.unwrap();
                    assert!(lo < level && level < hi, "seed {seed} floor {f}: {level} not inside {lo}-{hi}");
                }
                if let Some(secs) = g.survive {
                    holds += 1;
                    let packs = d
                        .placements
                        .iter()
                        .filter(|p| p.floor == f && matches!(d.objects.get(&p.id), Some(ObjectKind::Spawn { .. })))
                        .count() as f64;
                    let sent = (secs / RULES.survive_wave_secs * RULES.survive_wave_packs) as f64;
                    assert!(secs % RULES.survive_wave_secs == 0, "a hold is whole waves");
                    assert!(sent >= packs * RULES.survive_pack_share, "seed {seed} floor {f}: {sent} of {packs}");
                    assert!(sent < packs * RULES.survive_pack_share + f64::from(RULES.survive_wave_packs));
                }
            }
        }
        assert!(
            [escapes, gates, holds, hunts, plain].iter().all(|n| *n > 150),
            "every goal is drawn: {escapes} escapes, {gates} gates, {holds} holds, {hunts} hunts, {plain} plain"
        );
    }

    fn boss_on(d: &DungeonDef, floor: usize) -> Option<&str> {
        d.bosses_on(floor).find_map(|id| match d.objects.get(id) {
            Some(ObjectKind::Boss { sprite, .. }) => Some(sprite.as_str()),
            _ => None,
        })
    }

    fn tier_of(d: &DungeonDef, boss: &str) -> Option<usize> {
        d.boss_tiers.iter().position(|t| t.iter().any(|b| b == boss))
    }

    /// CANON D27 (DG-34).
    #[test]
    fn a_harder_boss_is_only_met_deeper() {
        let base = underfold();
        let top = base.boss_tiers.len() - 1;
        assert!(top >= 2, "a ladder with depth to it");
        let last = boss_on(base, *depths(base).last().unwrap()).unwrap();
        assert_eq!(tier_of(base, last), None, "the final boss is not in the draw");
        let mut met = std::collections::BTreeSet::new();
        let mut at_rank: Vec<std::collections::BTreeSet<String>> = vec![Default::default(); 4];
        for seed in 0..200 {
            let d = draw(base, seed, &RULES);
            let floors: Vec<usize> = (0..d.grids.len()).filter(|&f| d.bosses_on(f).next().is_some()).collect();
            let (&end, middle) = floors.split_last().unwrap();
            assert_eq!(boss_on(&d, end), Some(last), "seed {seed}: the last floor keeps its boss");
            let mut seen = vec![last];
            for (rank, &f) in middle.iter().enumerate() {
                let boss = boss_on(&d, f).unwrap();
                let tier = tier_of(&d, boss).unwrap_or_else(|| panic!("seed {seed}: {boss} not in the ladder"));
                let deepest = rank.min(top);
                assert!(tier <= deepest, "seed {seed}: tier {tier} {boss} drawn shallow, at boss floor {rank}");
                assert!(tier + 1 >= deepest, "seed {seed}: tier {tier} {boss} drawn too deep, at boss floor {rank}");
                assert!(!seen.contains(&boss), "seed {seed}: {boss} met twice");
                let size = d.placements.iter().filter(|p| p.floor == f).find_map(|p| match d.objects.get(&p.id) {
                    Some(ObjectKind::Boss { hp_percent, .. }) => *hp_percent,
                    _ => None,
                });
                assert_eq!(size.as_ref(), base.boss_hp_percent.get(boss), "seed {seed}: {boss} left its size behind");
                seen.push(boss);
                met.insert(boss.to_string());
                if let Some(s) = at_rank.get_mut(rank) {
                    s.insert(boss.to_string());
                }
            }
        }
        let ladder: std::collections::BTreeSet<String> = base.boss_tiers.iter().flatten().cloned().collect();
        assert_eq!(met, ladder, "every boss in the ladder is drawn");
        assert!(at_rank.iter().all(|s| s.len() >= 2), "every boss floor varies: {at_rank:?}");
    }
}

#[cfg(test)]
mod arena_tests {
    use super::*;
    use meld_dungeon::arena::{raise, stands};
    use std::collections::{BTreeMap, BTreeSet, HashSet, VecDeque};

    /// A fight starts within this of its boss (`[worldgen] delve_fight_reach`): nothing may be nearer.
    const REACH: i32 = 2;

    /// The garden's rooms are drawn on its floors, so have no `before`.
    struct Room {
        at: String,
        boss: String,
        before: Option<Grid>,
        after: Grid,
        spot: (usize, usize),
    }

    fn rooms() -> Vec<Room> {
        let mut out = Vec::new();
        for d in all().iter().filter(|d| d.delve) {
            for (floor, x, y, boss) in stands(d) {
                let before = d.grids[floor].clone();
                let mut after = before.clone();
                let arena = d.arenas.get(&boss);
                if let Some(a) = arena {
                    raise(&mut after, (x, y), a);
                }
                let at = format!("{} floor {floor}", d.name);
                out.push(Room { at, boss, before: arena.map(|_| before), after, spot: (x, y) });
            }
        }
        out
    }

    /// Walkable three abreast.
    fn abreast(g: &Grid, from: (usize, usize)) -> HashSet<(usize, usize)> {
        let fits = |x: usize, y: usize| {
            (1..g.width - 1).contains(&x)
                && (1..g.height - 1).contains(&y)
                && (y - 1..=y + 1).all(|y| (x - 1..=x + 1).all(|x| g.at(x, y).tile == Tile::Floor))
        };
        let mut seen = HashSet::from([from]);
        let mut queue = VecDeque::from([from]);
        while let Some((x, y)) = queue.pop_front() {
            for (nx, ny) in [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)] {
                if fits(nx, ny) && seen.insert((nx, ny)) {
                    queue.push_back((nx, ny));
                }
            }
        }
        seen
    }

    #[test]
    fn every_delve_boss_has_a_room_of_its_own() {
        let mut shapes: BTreeMap<Vec<[i32; 2]>, String> = BTreeMap::new();
        for d in all().iter().filter(|d| d.delve && d.drawn) {
            let met: BTreeSet<String> = stands(d).into_iter().map(|s| s.3).collect();
            for boss in met {
                let arena = d.arenas.get(&boss).unwrap_or_else(|| panic!("{boss} is met in an ordinary room"));
                if let Some(other) = shapes.insert(arena.clone(), boss.clone()) {
                    panic!("{boss} and {other} are met in the same room");
                }
            }
        }
        assert_eq!(shapes.len(), 11);
    }

    #[test]
    fn a_party_can_walk_up_to_every_delve_boss_and_past_it() {
        let rooms = rooms();
        assert!(rooms.len() > 30, "{} rooms", rooms.len());
        for Room { at, boss, before, after, spot: (x, y) } in rooms {
            let near = |dx: i32, dy: i32| after.at((x as i32 + dx) as usize, (y as i32 + dy) as usize);
            for dy in -REACH..=REACH {
                for dx in -REACH..=REACH {
                    assert_eq!(near(dx, dy).tile, Tile::Floor, "{at}: a wall {dx},{dy} from {boss}");
                }
            }
            let now = abreast(&after, (x, y));
            let far = |c: &&(usize, usize)| c.0.abs_diff(x).max(c.1.abs_diff(y)) > 12;
            if let Some(before) = before {
                let lost = abreast(&before, (x, y)).into_iter().filter(|c| far(&c) && !now.contains(c)).count();
                assert_eq!(lost, 0, "{at}: {boss}'s arena narrows the way");
            }
            assert!(now.iter().filter(far).count() > 50, "{at}: no wide way to {boss}");
        }
    }

    #[test]
    fn a_draw_stands_the_arena_round_its_boss() {
        let base = by_name("underfold").expect("the delve is embedded");
        for seed in 0..20 {
            let d = draw(base, seed, &super::drawn_delve_tests::RULES);
            assert!(d.arenas.is_empty(), "raised, so nothing is left to raise");
            for p in &d.placements {
                let Some(ObjectKind::Boss { sprite, .. }) = d.objects.get(&p.id) else { continue };
                for [dx, dy] in &base.arenas[sprite] {
                    let (x, y) = ((p.x as i32 + dx) as usize, (p.y as i32 + dy) as usize);
                    assert_eq!(d.grids[p.floor].at(x, y).tile, Tile::Wall, "seed {seed}: {sprite} {dx},{dy}");
                }
            }
        }
    }
}

#[cfg(test)]
mod gathering_tests {
    use std::collections::HashSet;

    use super::*;

    type Cell = (usize, usize);

    fn floor() -> &'static DungeonDef {
        by_name("gathering").unwrap()
    }

    fn at(d: &DungeonDef, want: impl Fn(&ObjectKind) -> bool) -> Vec<Cell> {
        d.placements.iter().filter(|p| want(&d.objects[&p.id])).map(|p| (p.x, p.y)).collect()
    }

    /// Everywhere a party can walk from the crack, corners included, with `shut` squares shut.
    fn walked(d: &DungeonDef, shut: &HashSet<Cell>, pads: bool) -> HashSet<Cell> {
        let g = &d.grids[0];
        let from = (d.entrances[0].x, d.entrances[0].y);
        let (mut seen, mut queue) = (HashSet::from([from]), vec![from]);
        while let Some((x, y)) = queue.pop() {
            let round = (y - 1..=y + 1).flat_map(|b| (x - 1..=x + 1).map(move |a| (a, b)));
            for n in round.chain(pad(d, 0, (x, y)).filter(|_| pads)) {
                if g.at(n.0, n.1).tile == Tile::Floor && !shut.contains(&n) && seen.insert(n) {
                    queue.push(n);
                }
            }
        }
        seen
    }

    #[test]
    fn nothing_gets_round_either_skin() {
        let d = floor();
        let skin = |plum| at(d, |k| *k == ObjectKind::Skin { plum });
        let shut: HashSet<Cell> = skin(false).into_iter().chain(skin(true)).collect();
        let out = walked(d, &shut, true);
        let him = at(d, |k| matches!(k, ObjectKind::Boss { .. }))[0];
        let hoard = d.placements.iter().find(|p| p.id == "hoard").map(|p| (p.x, p.y)).unwrap();
        assert!(!out.contains(&him) && !out.contains(&hoard));
        assert!(walked(d, &skin(true).into_iter().collect(), true).contains(&him));
        assert!(walked(d, &skin(false).into_iter().collect(), true).contains(&hoard));
    }

    #[test]
    fn one_chest_is_only_reached_by_being_swallowed_and_nobody_is_left_there() {
        let d = floor();
        let none = HashSet::new();
        let (afoot, all) = (walked(d, &none, false), walked(d, &none, true));
        let chests = at(d, |k| matches!(k, ObjectKind::Chest { .. }));
        assert_eq!(chests.iter().filter(|c| !afoot.contains(c)).count(), 1);
        assert!(chests.iter().all(|c| all.contains(c)));
        let mouths: Vec<Cell> = all.iter().copied().filter(|&c| pad(d, 0, c).is_some()).collect();
        let hidden = mouths.iter().filter(|c| !afoot.contains(c)).collect::<Vec<_>>();
        assert_eq!((mouths.len(), hidden.len()), (3, 1), "one of the three is the way out");
        assert!(afoot.contains(&pad(d, 0, *hidden[0]).unwrap()));
    }

    #[test]
    fn a_drip_can_be_walked_round() {
        let d = floor();
        for (x, y) in at(d, |k| *k == ObjectKind::Drip) {
            let near: HashSet<Cell> = (y - 1..=y + 1).flat_map(|b| (x - 1..=x + 1).map(move |a| (a, b))).collect();
            let him = at(d, |k| matches!(k, ObjectKind::Boss { .. }))[0];
            assert!(walked(d, &near, false).contains(&him), "the one at {x},{y}");
        }
    }
}
