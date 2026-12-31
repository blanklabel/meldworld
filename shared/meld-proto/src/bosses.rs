//! The ten NAMED bosses (FS-4) — one registry both sides read.
//!
//! A boss OVERLAYS a host creature: the spawn keeps `monster_kind` (whatever biome
//! creature it rode in on) and carries a separate boss identity that decides its
//! ability pool, its lineage, its sprite set and its title. That identity is what the
//! player is actually walking out there to meet, so it has to reach the client — on the
//! overworld snapshot (`mob:<kind>:<faction>:boss:<key>`) as well as in battle
//! (`boss:<key>` on the combatant's `statuses`).
//!
//! The key/title table lives HERE rather than server-side because the client needs the
//! title to draw a name plate, and a second copy of ten names is a second copy that goes
//! stale. `meld_world::boss_display_name` and `client::world_render::BOSS_KEYS` both read
//! this.

/// Every named boss as `(key, title)`, in tier order: elite (gloamhound, rustfang),
/// miniboss (choirmother, pyrewarden), dungeon (sepulcher, hollowbishop), region
/// (ironmaw, weepingcolossus), biome (miredrowned, ashenleviathan), then the
/// dungeon-only courts ([`DUNGEON_ONLY`]): the major bosses of The Still Point ([`MAJOR`]), what
/// a rabbit turns out to be (DG-200), and then the hidden one ([`HIDDEN`]). Each key has a PixelLab sprite set under the
/// client's `assets/bosses/<key>/`.
pub const BOSSES: [(&str, &str); 18] = [
    ("gloamhound", "Gloamhound"),
    ("rustfang", "Rustfang"),
    ("choirmother", "Choirmother"),
    ("pyrewarden", "Pyrewarden"),
    ("sepulcher", "Sepulcher"),
    ("hollowbishop", "Hollow Bishop"),
    ("ironmaw", "Ironmaw"),
    ("weepingcolossus", "Weeping Colossus"),
    ("miredrowned", "Miredrowned"),
    ("ashenleviathan", "Ashen Leviathan"),
    ("briarlord", "The Briar Lord"),
    (BRIAR_RETURNED, "The Briar Lord"),
    ("termina", "Termina"),
    ("nestiph", "Nestiph"),
    ("slake", "Slake"),
    ("ometus", "Ometus"),
    ("hindmost", "The Hindmost"),
    ("allfather", "The All-Father"),
];

/// The major bosses, in the order The Still Point stands them in (CANON D28). Beating the
/// last beats the game.
pub const MAJOR: [&str; 4] = ["termina", "nestiph", "slake", "ometus"];

/// The boss whose fall beats the game.
pub const LAST: &str = "ometus";

/// The one nobody is told about (DG-87). No list, hint or locked row may name it to an account
/// that has not beaten it.
pub const HIDDEN: &str = "allfather";

/// The Briar Lord met again in The Underfold (DG-197): the same gentleman to look at, and another
/// fight. A key of its own, so nothing about him can reach the one in the Sunken Garden.
pub const BRIAR_RETURNED: &str = "briarlord_returned";

/// Whose fight is never to change (owner's rule): his wind-ups all want a guard, and he is
/// staggered by an answered move and never lies open (DG-195).
pub fn fights_as_he_always_did(key: &str) -> bool {
    key == "briarlord"
}

/// Who a kill is written down as.
pub fn remembered_as(key: &str) -> &str {
    if key == BRIAR_RETURNED { "briarlord" } else { key }
}

/// Bosses an account remembers beating, each leaving everyone who fought it something to keep.
pub fn leaves_a_keepsake(key: &str) -> Option<&'static str> {
    MAJOR.into_iter().chain([HIDDEN]).find(|k| *k == key)
}

/// Bosses that are **sealed behind a dungeon door** and never placed in the open world.
///
/// The distinction is load-bearing rather than flavour: the end fight draws its three
/// peers from "every named boss", so a boss whose whole identity is that you have to go
/// down into its barrow to find it would otherwise turn up standing in a field at d3200.
/// The open-world pools ask [`wanders_the_overworld`]; a dungeon claims its own by name
/// in its `[boss.B1] sprite`.
pub const DUNGEON_ONLY: &[&str] = &["briarlord", BRIAR_RETURNED, "termina", "nestiph", "slake", "ometus", "hindmost", HIDDEN];

/// Bespoke DUNGEON sprites: an authored dungeon's `[boss.B1] sprite` that gets a real
/// animated sprite set but is NOT one of the named bosses.
///
/// A dungeon may name any `sprite`, and naming one is not the same as being an FS-4 boss:
/// [`display_name`] returns `None` for these, so they draw no name plate — deliberately,
/// since a plate reading `Unknown Horror` over a set piece is worse than no plate.
///
/// ⚠️ **IT LIVES HERE, BESIDE THE NAMED BOSSES, BECAUSE BOTH SIDES HAVE TO AGREE.** The
/// client decides what art to LOAD and the content decides what art to ASK FOR, and until
/// this list was shared the client owned it privately — so a typo in a `sprite` was not a
/// compile error, not a test failure, and not visible: `creature_sprite` hashes an unknown
/// kind into the fallback pool, and the boss draws as a random 32px billboard. That is not
/// hypothetical, it is what `twingolem` did in the Ocean Palace for a long time, with
/// nothing anywhere saying so. [`sprite_is_loadable`] is the check, and
/// `meld-dungeon-content` holds every authored dungeon to it.
pub const DUNGEON_SPRITES: &[&str] = &["twingolem"];

/// Will the client load an animated sprite set for this `[boss.B1] sprite`?
///
/// True for a named boss (including the lieutenants, whose art ships) and
/// for a declared bespoke [`DUNGEON_SPRITES`] entry. Anything else has no art and would
/// render as a hashed fallback billboard, so authored content is held to this.
pub fn sprite_is_loadable(key: &str) -> bool {
    is_boss(key) || DUNGEON_SPRITES.contains(&key)
}

/// A world boss's LIEUTENANT, and the biome it is bound to.
///
/// Each of these is a generation that was superseded when its master was re-rolled — the
/// first Termina before she was female, the bloated Nestiph before she was gaunt, the
/// Slake that lost to a better one. They are good art for a fight that will need more than
/// one body in it, so they keep their master's arena rather than being deleted.
///
/// The BIOME is recorded here rather than in the placement code because that is the whole
/// point of them: a lieutenant belongs to one arena and must never turn up anywhere else.
pub const LIEUTENANTS: [(&str, &str, &str); 3] = [
    ("cogwright", "The Cogwright", "seized_engine"),
    ("vatmother", "The Vatmother", "nestiphian_cradle"),
    ("velvetmaw", "Velvetmaw", "hearth_plains"),
];

/// Can this boss be placed in the OPEN WORLD — an elite champion, a Gatekeeper in a
/// pass, an undead rite, a peer at the end fight? False for a dungeon's own boss.
pub fn wanders_the_overworld(key: &str) -> bool {
    !DUNGEON_ONLY.contains(&key)
        && !LIEUTENANTS.iter().any(|(k, _, _)| *k == key)
}

/// The title a named boss is shown under, or `None` for anything that is not one of
/// the ten — a dungeon's authored `sprite`, say, which may be bespoke art with no boss
/// identity behind it. `None` means "draw no name plate" rather than "draw a guess":
/// a plate reading `Unknown Horror` over ordinary scenery is worse than no plate.
pub fn display_name(key: &str) -> Option<&'static str> {
    BOSSES
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, title)| *title)
        .or_else(|| LIEUTENANTS.iter().find(|(k, _, _)| *k == key).map(|(_, t, _)| *t))
}

/// Is this one of the ten named bosses?
pub fn is_boss(key: &str) -> bool {
    display_name(key).is_some()
}

/// Every boss key, in tier order.
pub fn keys() -> impl Iterator<Item = &'static str> {
    BOSSES.iter().map(|(k, _)| *k)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every key resolves to a title, and no two share either half — the table is the
    /// one place a boss is named, so a copy-paste slip here would show up as two
    /// different bosses wearing one name.
    #[test]
    fn every_boss_has_its_own_key_and_its_own_title() {
        for (key, title) in BOSSES {
            assert_eq!(display_name(key), Some(title));
            assert!(!key.is_empty() && !title.is_empty());
            assert_eq!(BOSSES.iter().filter(|(k, _)| *k == key).count(), 1, "{key} is listed twice");
            let same = |k: &str| remembered_as(k) == remembered_as(key);
            assert!(BOSSES.iter().all(|(k, t)| *t != title || same(k)), "{title} is used twice");
        }
        assert_eq!(display_name("twingolem"), None, "a bespoke dungeon sprite is not a named boss");
        assert_eq!(display_name(""), None);
    }

    /// A BESPOKE DUNGEON SPRITE IS NOT A NAMED BOSS, and the two lists must stay disjoint.
    ///
    /// The split is what [`sprite_is_loadable`] is made of: a named boss draws a name plate
    /// and a bespoke sprite deliberately does not. A key in both would be loaded twice by
    /// the client's `boss_keys()` and would mean the two halves disagree about whether it
    /// has a title. If one of these ever earns a name, it moves to [`BOSSES`] rather than
    /// being listed in both.
    #[test]
    fn a_bespoke_dungeon_sprite_is_not_one_of_the_named_bosses() {
        for key in DUNGEON_SPRITES {
            assert!(!key.is_empty());
            assert_eq!(
                display_name(key), None,
                "{key} is in DUNGEON_SPRITES but is also a NAMED boss — pick one"
            );
            assert!(sprite_is_loadable(key), "{key} is declared, so its art is loaded");
        }
        // A named boss is loadable too, and an invented key is not — which is the whole
        // point: an authored `sprite` typo has to be answerable with a `false`.
        assert!(sprite_is_loadable("sepulcher"));
        assert!(!sprite_is_loadable("sepulchre"), "a typo must not pass as art");
        assert!(!sprite_is_loadable(""));
    }

    /// A dungeon-only boss has to BE a boss — the flag narrows where it is placed, it
    /// does not make it a second kind of thing with its own half of the registry.
    /// A lieutenant names the arena it belongs to, and a name with no biome behind it is
    /// a body that can never be placed anywhere. Held against `regions::BIOMES` because
    /// that list is the world's own, and a typo here would fail silently forever.
    #[test]
    fn every_lieutenant_is_bound_to_a_real_biome() {
        for (key, _, biome) in LIEUTENANTS {
            assert!(
                crate::regions::biome_index(biome).is_some(),
                "{key} is bound to {biome}, which is not a biome"
            );
            assert!(!wanders_the_overworld(key), "{key} must not be in the open-world pool");
        }
    }

    #[test]
    fn the_major_bosses_are_met_only_in_a_dungeon_and_the_last_ends_the_game() {
        assert_eq!(MAJOR.last(), Some(&LAST));
        for key in MAJOR {
            assert!(keys().any(|k| k == key) && DUNGEON_ONLY.contains(&key), "{key}");
        }
    }

    #[test]
    fn a_dungeon_only_boss_is_still_a_named_boss() {
        for key in DUNGEON_ONLY {
            assert!(is_boss(key), "{key} is dungeon-only but is not in the roster");
            assert!(!wanders_the_overworld(key));
        }
        assert!(wanders_the_overworld("ashenleviathan"));
        assert!(
            keys().any(wanders_the_overworld),
            "every boss is dungeon-only - the overworld pools would be empty"
        );
    }
}
