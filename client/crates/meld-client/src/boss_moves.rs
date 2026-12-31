//! Which of its drawn clips a boss plays for each of its abilities (DG-91). One that is in no row
//! is its plain attack.

/// The end bosses' second clip, for whatever they do without striking.
pub(crate) const CAST: &str = "cast";

const MOVES: &[(&str, &str, &[&str])] = &[
    ("gloamhound", "howl", &["dusk_howl", "gloom_bay", "umbral_pack", "hunted_howl"]),
    ("gloamhound", "pounce", &["umbral_pounce", "last_light_devoured"]),
    ("rustfang", "slam", &["overdrive_maul", "meltdown"]),
    ("rustfang", "overcharge", &["spark_coil", "scrapstorm", "corrosion_bloom", "exposed_coil"]),
    ("choirmother", "wail", &["mournful_hymn", "choir_of_the_lost", "requiem_unending", "final_verse"]),
    ("choirmother", "grasp", &["dirge_for_the_living"]),
    ("pyrewarden", "furnace_slam", &["pyre_eruption", "second_kindling"]),
    ("pyrewarden", "ember_burst", &["kindled_shell", "banked_coals"]),
    ("sepulcher", "rend", &["mausoleum_collapse", "last_interment"]),
    ("sepulcher", "phantom", &["grave_siphon", "epitaph_of_ruin", "grave_pall", "open_graves"]),
    ("hollowbishop", "soulfire", &["hollow_gaze", "last_rites", "penitence"]),
    ("hollowbishop", "bone_nova", &["sermon_of_silence", "excommunication", "benediction_of_ash"]),
    ("ironmaw", "devour", &["crush_bite", "ironmaw_rampage"]),
    ("ironmaw", "reactor_roar", &["magnetic_surge", "scrap_avalanche", "overclock", "core_breach"]),
    ("weepingcolossus", "chain_sweep", &["sorrow_wail", "flood_of_years", "cracked_shell_weeps"]),
    ("weepingcolossus", "sorrow_quake", &["crushing_grief", "collapsing_sorrow", "the_last_tear"]),
    ("ashenleviathan", "cinder_charge", &["cinder_wave", "ashfall_apocalypse", "last_breath_of_ash"]),
    ("termina", CAST, &["third_rail", "brimstone_vent", "overpressure", "runaway_engine", "end_of_the_line"]),
    ("nestiph", CAST, &["spore_fall", "the_dead_feed_her", "root_and_rise", "the_cradle_opens", "nothing_stays_buried"]),
    ("slake", CAST, &["the_deep_cup", "eight_cups", "the_whole_feast", "the_bill_comes_due"]),
    ("ometus", CAST, &["borrowed_hour", "weeping_light", "the_hour_repeats", "chains_of_the_first_shift", "the_still_point"]),
    ("hindmost", CAST, &["it_sings_your_part", "it_was_never_running", "every_rabbit_there_was", "the_bottom_of_the_hole"]),
];

pub(crate) fn clip_of(ability: &str) -> Option<&'static str> {
    MOVES.iter().find(|(_, _, abilities)| abilities.contains(&ability)).map(|(_, clip, _)| *clip)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::world_render::boss_clips;

    /// Read from the server's own list, which this crate does not build.
    pub(crate) fn abilities_of(boss: &str) -> Vec<String> {
        let list = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../server/crates/meld-world/src/abilities.rs");
        let list = std::fs::read_to_string(list).unwrap();
        let kit = list.split(&format!("\n        \"{boss}\" => vec![")).nth(1).unwrap_or_else(|| panic!("{boss} has no kit"));
        let kit = kit.split("\n        ],").next().unwrap();
        kit.split("ability(\"").skip(1).map(|a| a.split('"').next().unwrap().to_string()).collect()
    }

    #[test]
    fn a_boss_plays_every_clip_it_has() {
        let standing = |clip: &str| ["walk", "attack", "idle"].contains(&clip);
        for boss in meld_proto::bosses::keys() {
            let kit = abilities_of(boss);
            assert!(kit.len() >= 5, "{boss}: {kit:?}");
            for (clip, ..) in boss_clips(boss).iter().filter(|(c, ..)| !standing(c)) {
                assert!(kit.iter().any(|a| clip_of(a) == Some(clip)), "{boss} never plays {clip}");
            }
        }
        for (boss, clip, abilities) in MOVES {
            assert!(boss_clips(boss).iter().any(|(c, ..)| c == clip), "{boss} has no {clip}");
            let kit = abilities_of(boss);
            abilities.iter().for_each(|a| assert!(kit.iter().any(|k| k == a), "{boss} has no {a}"));
        }
    }

    #[test]
    fn an_end_boss_both_strikes_and_casts() {
        for boss in meld_proto::bosses::MAJOR {
            let kit = abilities_of(boss);
            assert!(kit.iter().any(|a| clip_of(a) == Some(CAST)) && kit.iter().any(|a| clip_of(a).is_none()), "{boss}");
        }
    }
}
