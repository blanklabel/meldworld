//! Creature ability pools + elemental profiles (Creature AI spec §1).
//!
//! Content-side of the monster AI: every creature kind owns a permanent pool
//! of [`MonsterAbility`] options that *expands with level* (`min_level` gates —
//! a young creature knows its opener; the deep-world veteran of the same kind
//! layers on channelled devastation), plus a `damage_modifiers` elemental
//! profile (weakness / resistance / immunity / absorption) and a typed basic
//! attack. Execution lives in `meld-battle`; this module is pure data.

use meld_proto::abilities::{
    AbilityEffect, AbilityEffectKind, AbilityTarget, Condition, MonsterAbility, ScalingBase,
    StealTargetKind, Tell,
};
use Condition::{Extremis, Injured};
use meld_proto::enums::{DamageType, TargetProfile};

/// Shorthand constructors — the tables below stay readable.
fn dmg(base: ScalingBase, coeff: f64, ty: DamageType, target: AbilityTarget) -> AbilityEffect {
    AbilityEffect {
        effect_kind: AbilityEffectKind::Damage,
        scaling_base: Some(base),
        coefficient: Some(coeff),
        damage_type: Some(ty),
        target,
        status_name: None,
        duration_ticks: None,
        steal_target_kind: None,
    }
}
fn heal(base: ScalingBase, coeff: f64, target: AbilityTarget) -> AbilityEffect {
    AbilityEffect {
        effect_kind: AbilityEffectKind::Heal,
        scaling_base: Some(base),
        coefficient: Some(coeff),
        damage_type: None,
        target,
        status_name: None,
        duration_ticks: None,
        steal_target_kind: None,
    }
}
fn status(name: &str, ticks: i32, target: AbilityTarget) -> AbilityEffect {
    AbilityEffect {
        effect_kind: AbilityEffectKind::Status,
        scaling_base: None,
        coefficient: None,
        damage_type: None,
        target,
        status_name: Some(name.to_string()),
        duration_ticks: Some(ticks),
        steal_target_kind: None,
    }
}
/// `coeff` is the gauge fraction added (positive) or drained (negative).
fn atb(coeff: f64, target: AbilityTarget) -> AbilityEffect {
    AbilityEffect {
        effect_kind: AbilityEffectKind::AtbManipulation,
        scaling_base: None,
        coefficient: Some(coeff),
        damage_type: None,
        target,
        status_name: None,
        duration_ticks: None,
        steal_target_kind: None,
    }
}
fn steal(kind: StealTargetKind, target: AbilityTarget) -> AbilityEffect {
    AbilityEffect {
        effect_kind: AbilityEffectKind::Steal,
        scaling_base: None,
        coefficient: None,
        damage_type: None,
        target,
        status_name: None,
        duration_ticks: None,
        steal_target_kind: Some(kind),
    }
}
#[allow(clippy::too_many_arguments)]
fn ability(
    kind: &str,
    callout: &str,
    weight: i32,
    cooldown_ticks: i32,
    telegraph_ticks: i32,
    min_level: i32,
    when: Option<Condition>,
    effects: Vec<AbilityEffect>,
) -> MonsterAbility {
    MonsterAbility {
        ability_kind: kind.to_string(),
        callout_text: callout.to_string(),
        weight,
        cooldown_ticks,
        telegraph_ticks,
        when,
        min_level,
        form: None,
        tell: None,
        effects,
    }
}

/// What answers `a` while it winds up.
fn tells(tell: Tell, a: MonsterAbility) -> MonsterAbility {
    MonsterAbility { tell: Some(tell), ..a }
}

fn only_as(form: Form, a: MonsterAbility) -> MonsterAbility {
    MonsterAbility { form: Some(form), ..a }
}

use meld_proto::abilities::Form;
use Tell::{Eye, Jaws, Plates, Swell};
use AbilityTarget::{AllAllies, AllEnemies, MonsterGroup, SelfCast, SingleEnemy};
// No glob import: `DamageType::None` would shadow `Option::None`.
use DamageType::{
    Blunt, Celestial, Earth, Ethereal, Fire, Ice, Infernal, Lightning, Mind, Pierce, Poison,
    Shadow, Slash, Water, Wind,
};
use ScalingBase::{Attack, Level, Magic, MaxHp};

/// The creature level at which POISON and WEB first appear — `[encounters]
/// affliction_min_distance` (200) read through `Scaling::mlevel`.
///
/// Neither of those two wears off (`meld_proto::statuses`): an affliction holds until
/// something CURES it, and the cures that answer them — a Keeper's Poultice, a Resonant's
/// Sanctuary, a bought antidote — are not reliably in a party's hands in the on-ramp. A
/// bog serpent's bite at d20 was therefore a condition with no reachable answer, which is
/// a delayed loss rather than a decision. Below this the creature CLAWS, exactly as the
/// tutorial-band stalker's own comment already established.
///
/// Damage of the Poison TYPE is deliberately untouched: it resolves and is over, so it is
/// a hit like any other. It is the lingering half that had to wait.
///
/// A creature whose signature row WAS the venomous one keeps the blow and loses only the
/// lingering half — a bog serpent still bites at d20, and gains its venom at d200 as a row
/// of its own. Stripping the row outright would have left four kinds with nothing authored
/// to do in the on-ramp, which
/// `every_creature_kind_has_a_pool_and_all_pools_are_well_formed` already forbids.
///
/// Written here rather than derived because this table is authored content with no balance
/// in reach; `no_affliction_lands_before_the_depth_it_is_gated_to` holds it to the
/// `[TUNABLE]` so the two cannot drift.
pub const AFFLICTION_MIN_LEVEL: i32 = 16;

/// The full (level-unfiltered) ability pool for a creature kind. The battle
/// engine gates entries by the spawn's level (`min_level`), cooldown, and
/// its `when` condition at selection time — the pool itself is permanent per
/// kind across all runs.
pub fn creature_abilities(kind: &str) -> Vec<MonsterAbility> {
    let mut pool = authored_abilities(kind);
    pool.extend(heavy_windup(kind));
    pool
}

/// The one heavy blow every ordinary creature knows from level 1, always wound up so a party
/// can answer it from its first fight. How is its [`Tell`]: mouths and coils are guarded
/// against, stone and hide take a lot of hitting, whoever takes aim is put off by a crit, and
/// what is swollen or live is best not touched. Last in the pool and no rarer than the
/// opener, so a creature's rarest ability, which is its rebuke, stays what its own kit says.
/// Its size is measured (`delve_sim`): a party that plays the bar beats as many packs as before
/// there were wind-ups, or more, and one that ignores it beats fewer.
pub fn heavy_windup(kind: &str) -> Option<MonsterAbility> {
    let bite = |c, ty| dmg(Attack, c, ty, SingleEnemy);
    let sweep = |c, ty| dmg(Attack, c, ty, AllEnemies);
    let knock = |c: f64| atb(-c, SingleEnemy);
    let feed = |c| heal(MaxHp, c, SelfCast);
    let (key, callout, tell, blow) = match kind {
        "forest_bloom_stalker" => ("briar_pounce", "Briar Pounce!", Eye, vec![bite(1.8, Slash), knock(0.25)]),
        "thornback_boar" => ("thorn_charge", "Thorn Charge!", Plates, vec![bite(1.8, Pierce), knock(0.25)]),
        "sporeling" => ("spore_swell", "Spore Swell!", Swell, vec![sweep(0.75, Poison)]),
        "verdant_ooze" => ("engulf", "Engulf!", Jaws, vec![bite(1.8, Poison), feed(0.15)]),
        "slimeling" => ("big_bounce", "Big Bounce!", Swell, vec![bite(1.3, Blunt), sweep(0.4, Blunt)]),
        "learner" => ("long_look", "Long Look!", Eye, vec![bite(1.8, Mind), atb(0.3, SelfCast)]),
        "shepherd" => ("sit_on_it", "Sit On It!", Plates, vec![bite(1.8, Blunt), knock(0.5)]),
        "grey_echo" => ("same_again", "Same Again!", Jaws, vec![bite(0.9, Shadow), bite(0.9, Shadow)]),
        "late_one" => ("long_ago", "Long Ago!", Jaws, vec![bite(1.8, Blunt), knock(0.3)]),
        "undone" => ("never_was", "Never Was!", Eye, vec![bite(1.8, Ethereal), feed(0.2)]),
        "signalman" => ("lamp_strike", "Clear the line!", Jaws, vec![bite(1.8, Lightning)]),
        "boiler" => ("steam_jet", "Steam Jet!", Plates, vec![sweep(0.8, Fire)]),
        "triplet" => ("three_as_one", "All Together!", Plates, vec![bite(1.8, Blunt), heal(MaxHp, 0.1, AllAllies)]),
        "taken" => ("breathe_out", "Breathe In!", Jaws, vec![bite(1.8, Poison)]),
        "sower" => ("root_lash", "Root Lash!", Plates, vec![bite(1.8, Blunt), knock(0.3)]),
        "dune_wyrm" => ("breach", "Breach!", Jaws, vec![bite(1.8, Earth), atb(-0.15, AllEnemies)]),
        "sand_shade" => ("long_shadow", "Long Shadow!", Eye, vec![bite(1.8, Shadow), steal(StealTargetKind::Chits, SingleEnemy)]),
        "dune_colossus" => ("stone_heave", "Stone Heave!", Plates, vec![sweep(0.9, Blunt)]),
        "cinder_imp" => ("fire_pitch", "Fire Pitch!", Swell, vec![bite(1.2, Fire), sweep(0.45, Fire)]),
        "magma_golem" => ("slag_hammer", "Slag Hammer!", Plates, vec![bite(1.8, Blunt), knock(0.3)]),
        "ember_wisp" => ("kindle", "Kindle!", Swell, vec![bite(1.8, Fire), atb(0.4, SelfCast)]),
        "frost_lurker" => ("icicle_drop", "Icicle Drop!", Eye, vec![bite(1.8, Ice), knock(0.4)]),
        "ice_revenant" => ("frozen_verdict", "Frozen Verdict!", Plates, vec![sweep(0.8, Ice)]),
        "glacier_maw" => ("deep_bite", "Deep Bite!", Jaws, vec![bite(1.8, Blunt), feed(0.15)]),
        "bog_serpent" => ("coil_and_strike", "Coil and Strike!", Jaws, vec![bite(1.8, Pierce), knock(0.5)]),
        "myconid" => ("uproot", "Uproot!", Plates, vec![bite(1.8, Blunt), heal(MaxHp, 0.1, AllAllies)]),
        "bog_stinger" => ("dive_sting", "Dive Sting!", Eye, vec![bite(1.8, Pierce), atb(0.25, MonsterGroup)]),
        "bog_ooze" => ("swallow", "Swallow!", Jaws, vec![bite(1.8, Poison), feed(0.2)]),
        "frog_tribesman" => ("leaping_club", "Leaping Club!", Eye, vec![bite(1.8, Blunt), steal(StealTargetKind::Consumable, SingleEnemy)]),
        "amber_stag" => ("antler_rush", "Antler Rush!", Plates, vec![bite(2.0, Pierce)]),
        "tinder_wolf" => ("ember_lunge", "Ember Lunge!", Jaws, vec![bite(1.8, Fire), atb(0.2, MonsterGroup)]),
        "leaf_rook" => ("razor_dive", "Razor Dive!", Eye, vec![bite(1.8, Slash), steal(StealTargetKind::Material, SingleEnemy)]),
        "cog_sentry" => ("piston_slam", "Piston Slam!", Plates, vec![bite(1.8, Blunt), knock(0.35)]),
        "rail_hound" => ("rail_charge", "Rail Charge!", Plates, vec![bite(1.8, Pierce), knock(0.35)]),
        "arc_phantom" => ("arc_surge", "Arc Surge!", Swell, vec![sweep(0.8, Lightning)]),
        "rot_grub" => ("bile_burst", "Bile Burst!", Swell, vec![sweep(0.75, Poison)]),
        "bloat_carrier" => ("rupture", "Rupture!", Swell, vec![sweep(0.7, Poison), heal(MaxHp, 0.1, AllAllies)]),
        "spore_midwife" => ("birthing_scream", "Birthing Scream!", Eye, vec![sweep(0.55, Mind), atb(-0.25, AllEnemies)]),
        "velvet_lure" => ("velvet_grasp", "Velvet Grasp!", Jaws, vec![bite(1.8, Mind), knock(0.4)]),
        "thorn_paramour" => ("last_embrace", "Last Embrace!", Jaws, vec![bite(1.8, Pierce), feed(0.15)]),
        "gilded_hound" => ("golden_maul", "Golden Maul!", Jaws, vec![bite(1.8, Slash), steal(StealTargetKind::Chits, SingleEnemy)]),
        "briarling" => ("briar_whip", "Briar Whip!", Jaws, vec![bite(1.8, Slash), atb(0.2, MonsterGroup)]),
        "white_rabbit" => ("big_hop", "Big Hop!", Eye, vec![bite(1.8, Blunt), atb(0.4, SelfCast)]),
        "odd_rabbit" => ("thump", "Thump!", Plates, vec![bite(1.8, Blunt), knock(0.3)]),
        "tall_rabbit" => ("it_reaches", "It Reaches!", Jaws, vec![bite(1.8, Slash), knock(0.4)]),
        "not_a_rabbit" => ("too_many_teeth", "Too Many Teeth!", Jaws, vec![bite(1.8, Pierce), feed(0.15)]),
        _ => return None,
    };
    // The Taken is there for its spores, so it breathes them out all the time.
    let (weight, cooldown) = if kind == "taken" { (9, 60) } else { (3, 130) };
    Some(tells(tell, ability(key, callout, weight, cooldown, 30, 1, None, blow)))
}

fn authored_abilities(kind: &str) -> Vec<MonsterAbility> {
    match kind {
        // ---------------------------------------------------------- forest --
        "forest_bloom_stalker" => vec![
            // The shallow stalker just claws — its webs come out at
            // `AFFLICTION_MIN_LEVEL` (d200), which keeps the first fights legible AND
            // keeps a permanent binding out of the hands of a party with no cure.
            ability("thorn_lash", "Thorn Lash!", 3, 40, 0, 1, None,
                vec![dmg(Attack, 1.1, Slash, SingleEnemy)]),
            ability("web_bind", "Web Bind!", 3, 60, 0, AFFLICTION_MIN_LEVEL, None,
                vec![status("web", 60, SingleEnemy)]),
            tells(Plates, ability("toxic_spores", "Toxic Spores!", 2, 100, 10, AFFLICTION_MIN_LEVEL, None,
                vec![dmg(Magic, 0.9, Poison, AllEnemies), status("poison", 60, AllEnemies)])),
            ability("verdant_mend", "Verdant Mend!", 2, 150, 0, 15, Some(Injured),
                vec![heal(MaxHp, 0.25, SelfCast)]),
            ability("bloom_frenzy", "Bloom Frenzy!", 2, 50, 0, 20, None,
                vec![dmg(Attack, 1.4, Slash, SingleEnemy)]),
        ],
        "thornback_boar" => vec![
            ability("gore", "Gore!", 3, 30, 0, 1, None,
                vec![dmg(Attack, 1.2, Pierce, SingleEnemy)]),
            tells(Plates, ability("trample", "Trample!", 2, 120, 20, 12, None,
                vec![dmg(Attack, 0.8, Blunt, AllEnemies)])),
            tells(Plates, ability("squeal", "Rallying Squeal!", 1, 200, 10, 30, None,
                vec![atb(0.3, MonsterGroup)])),
        ],
        "sporeling" => vec![
            ability("spore_burst", "Spore Burst!", 3, 40, 0, 1, None,
                vec![dmg(Magic, 0.7, Poison, SingleEnemy)]),
            ability("quicken", "Quicken!", 2, 150, 0, 10, None,
                vec![atb(0.25, MonsterGroup)]),
            tells(Plates, ability("mycotoxin", "Mycotoxin!", 2, 180, 15, 25, None,
                vec![status("poison", 80, AllEnemies)])),
        ],
        "briarling" => vec![
            ability("thorn_dart", "Thorn Dart!", 3, 40, 0, 1, None,
                vec![dmg(Attack, 1.1, Pierce, SingleEnemy)]),
            ability("reed_tune", "Reed Tune!", 2, 140, 0, 10, None,
                vec![atb(0.25, MonsterGroup)]),
            ability("root_hold", "Root Hold!", 2, 110, 0, AFFLICTION_MIN_LEVEL, None,
                vec![dmg(Attack, 0.6, Pierce, SingleEnemy), status("bind", 50, SingleEnemy)]),
            tells(Plates, ability("thorn_round", "Thorn Round!", 2, 180, 20, 24, None,
                vec![dmg(Attack, 0.7, Pierce, AllEnemies)])),
        ],
        // ---------------------------------------------------------- desert --
        "dune_wyrm" => vec![
            ability("sand_jet", "Sand Jet!", 3, 40, 0, 1, None,
                vec![dmg(Magic, 0.9, Earth, SingleEnemy)]),
            tells(Jaws, ability("burrow_strike", "Burrow Strike!", 2, 100, 15, 14, None,
                vec![dmg(Attack, 1.8, Pierce, SingleEnemy)])),
            tells(Plates, ability("sandstorm", "Sandstorm!", 1, 200, 25, 28, None,
                vec![dmg(Magic, 0.7, Wind, AllEnemies), status("sand_veil", 60, AllEnemies)])),
        ],
        "sand_shade" => vec![
            ability("shadow_rake", "Shadow Rake!", 3, 40, 0, 1, None,
                vec![dmg(Magic, 1.0, Shadow, SingleEnemy)]),
            ability("mirage", "Mirage!", 2, 150, 0, 12, Some(Injured),
                vec![heal(MaxHp, 0.15, SelfCast)]),
            ability("chit_snatch", "Chit Snatch!", 1, 120, 0, 18, None,
                vec![steal(StealTargetKind::Chits, SingleEnemy)]),
            tells(Plates, ability("umbral_howl", "Umbral Howl!", 2, 180, 20, 35, None,
                vec![dmg(Magic, 0.8, Shadow, AllEnemies)])),
        ],
        "dune_colossus" => vec![
            ability("boulder_fist", "Boulder Fist!", 3, 50, 0, 1, None,
                vec![dmg(Attack, 1.3, Blunt, SingleEnemy)]),
            tells(Plates, ability("quake", "Quake!", 2, 200, 30, 20, None,
                vec![dmg(Attack, 0.9, Earth, AllEnemies)])),
            tells(Plates, ability("stone_skin", "Stone Skin!", 1, 250, 10, 30, Some(Injured),
                vec![heal(MaxHp, 0.3, SelfCast)])),
        ],
        // --------------------------------------------------------- ashfall --
        "cinder_imp" => vec![
            ability("ember_flick", "Ember Flick!", 3, 30, 0, 1, None,
                vec![dmg(Magic, 0.9, Fire, SingleEnemy)]),
            ability("cackle", "Cackle!", 2, 90, 0, 10, None,
                vec![atb(-0.3, SingleEnemy)]),
            ability("pilfer", "Pilfer!", 1, 140, 0, 16, None,
                vec![steal(StealTargetKind::Consumable, SingleEnemy)]),
            tells(Plates, ability("fire_dance", "Fire Dance!", 2, 150, 15, 22, None,
                vec![dmg(Magic, 0.6, Fire, AllEnemies), status("burn", 50, AllEnemies)])),
        ],
        "magma_golem" => vec![
            ability("molten_slam", "Molten Slam!", 3, 40, 0, 1, None,
                vec![dmg(Attack, 1.2, Blunt, SingleEnemy)]),
            tells(Plates, ability("lava_surge", "Lava Surge!", 2, 180, 25, 15, None,
                vec![dmg(Magic, 1.0, Fire, AllEnemies), status("burn", 60, AllEnemies)])),
            tells(Plates, ability("core_vent", "CORE VENT!", 2, 250, 30, 30, Some(Injured),
                vec![dmg(Magic, 1.5, Fire, AllEnemies)])),
        ],
        "ember_wisp" => vec![
            ability("flicker_burn", "Flicker Burn!", 3, 50, 0, 1, None,
                vec![dmg(Magic, 0.8, Fire, SingleEnemy), status("burn", 40, SingleEnemy)]),
            ability("wisp_haste", "Wisp Haste!", 2, 100, 0, 12, None,
                vec![atb(0.4, SelfCast)]),
            tells(Jaws, ability("flare_pop", "Flare Pop!", 2, 300, 10, 26, Some(Injured),
                vec![dmg(Magic, 1.8, Fire, SingleEnemy)])),
        ],
        // ---------------------------------------------------------- tundra --
        "frost_lurker" => vec![
            ability("ice_shard", "Ice Shard!", 3, 40, 0, 1, None,
                vec![dmg(Magic, 0.9, Ice, SingleEnemy)]),
            ability("chilling_grasp", "Chilling Grasp!", 2, 90, 0, 10, None,
                vec![status("chill", 60, SingleEnemy)]),
            tells(Jaws, ability("shatter_pounce", "Shatter Pounce!", 2, 120, 15, 24, None,
                vec![dmg(Attack, 1.7, Pierce, SingleEnemy)])),
        ],
        "ice_revenant" => vec![
            ability("grave_frost", "Grave Frost!", 3, 40, 0, 1, None,
                vec![dmg(Magic, 1.0, Ice, SingleEnemy)]),
            ability("soul_siphon", "Soul Siphon!", 2, 110, 0, 15, None,
                vec![dmg(Magic, 0.7, Shadow, SingleEnemy), heal(MaxHp, 0.1, SelfCast)]),
            tells(Plates, ability("blizzard", "BLIZZARD!", 1, 220, 30, 32, None,
                vec![dmg(Magic, 0.8, Ice, AllEnemies), status("chill", 60, AllEnemies)])),
        ],
        "glacier_maw" => vec![
            ability("crushing_jaws", "Crushing Jaws!", 3, 50, 0, 1, None,
                vec![dmg(Attack, 1.3, Blunt, SingleEnemy)]),
            tells(Plates, ability("glacial_bellow", "Glacial Bellow!", 2, 180, 20, 18, None,
                vec![atb(-0.4, AllEnemies)])),
            tells(Plates, ability("avalanche", "AVALANCHE!", 2, 240, 30, 36, None,
                vec![dmg(Attack, 1.0, Ice, AllEnemies)])),
        ],
        // ------------------------------------------------------------ mire --
        "bog_serpent" => vec![
            ability("fang", "Fang!", 3, 50, 0, 1, None,
                vec![dmg(Attack, 1.0, Poison, SingleEnemy)]),
            ability("venom_fang", "Venom Fang!", 2, 70, 0, AFFLICTION_MIN_LEVEL, None,
                vec![dmg(Attack, 1.0, Poison, SingleEnemy), status("poison", 60, SingleEnemy)]),
            ability("constrict", "Constrict!", 2, 100, 0, 12, None,
                vec![dmg(Attack, 0.6, Blunt, SingleEnemy), status("bind", 50, SingleEnemy)]),
            tells(Plates, ability("miasma", "Miasma!", 1, 200, 20, 30, None,
                vec![status("poison", 80, AllEnemies)])),
        ],
        "myconid" => vec![
            ability("fungal_smash", "Fungal Smash!", 3, 40, 0, 1, None,
                vec![dmg(Attack, 1.25, Blunt, SingleEnemy)]),
            tells(Plates, ability("spore_cloud", "Spore Cloud!", 2, 160, 15, 16, None,
                vec![dmg(Magic, 0.6, Poison, AllEnemies), status("poison", 60, AllEnemies)])),
            ability("regrowth", "Regrowth!", 2, 200, 0, 22, Some(Injured),
                vec![heal(MaxHp, 0.25, SelfCast)]),
        ],
        "bog_stinger" => vec![
            ability("sting", "Sting!", 3, 30, 0, 1, None,
                vec![dmg(Attack, 1.0, Pierce, SingleEnemy)]),
            ability("venom_sting", "Venom Sting!", 2, 60, 0, AFFLICTION_MIN_LEVEL, None,
                vec![dmg(Attack, 1.0, Pierce, SingleEnemy), status("poison", 40, SingleEnemy)]),
            ability("swarm_frenzy", "Swarm Frenzy!", 2, 140, 0, 14, None,
                vec![atb(0.3, MonsterGroup)]),
            tells(Jaws, ability("neurotoxin", "Neurotoxin!", 2, 150, 10, 28, None,
                vec![dmg(Magic, 1.2, Poison, SingleEnemy), status("numb", 50, SingleEnemy)])),
        ],
        // -------------------------------------------------- bosses (FS-4) --
        // The 10 named bosses (`client::world_render::BOSS_KEYS`): "elite" tier
        // (gloamhound/rustfang) fights as an Elite champion; the other 8 (two
        // per miniboss/dungeon/region/biome tier) fight as Gatekeepers, picked
        // by `pick_elite_boss_kind`/`pick_gatekeeper_boss_kind`. Each gets a
        // bespoke kit — a real signature move, not just bigger stats.
        "gloamhound" => vec![
            ability("gloom_bite", "Gloom Bite!", 3, 40, 0, 1, None,
                vec![dmg(Attack, 1.1, Shadow, SingleEnemy)]),
            tells(Eye, ability("dusk_howl", "Dusk Howl!", 2, 130, 12, 8, None,
                vec![status("chill", 50, SingleEnemy), atb(-0.2, SingleEnemy)])),
            tells(Jaws, ability("umbral_pounce", "Umbral Pounce!", 2, 180, 12, 8, None,
                vec![dmg(Magic, 1.5, Shadow, SingleEnemy)])),
            tells(Swell, ability("gloom_bay", "GLOOM BAY!", 2, 240, 24, 12, None,
                vec![dmg(Magic, 0.8, Shadow, AllEnemies), status("chill", 60, AllEnemies)])),
            tells(Plates, ability("umbral_pack", "UMBRAL PACK!", 2, 300, 30, 45, None,
                vec![dmg(Attack, 1.05, Shadow, AllEnemies), status("dread", 80, AllEnemies)])),
            ability("hunted_howl", "Hunted Howl!", 2, 200, 0, 8, Some(Injured),
                vec![status("hasted", 80, SelfCast), atb(0.3, SelfCast)]),
            tells(Eye, ability("last_light_devoured", "LAST LIGHT DEVOURED!", 3, 400, 24, 12, Some(Extremis),
                vec![dmg(Attack, 1.1, Shadow, AllEnemies), atb(-0.2, AllEnemies)])),
            // Appended, so what it rebukes with stays the same.
            tells(Plates, ability("shadow_rush", "Shadow Rush!", 2, 340, 20, 8, None,
                vec![dmg(Attack, 0.8, Shadow, AllEnemies)])),
            tells(Swell, ability("gloom_gorge", "It Gorges On The Dark!", 2, 380, 20, 8, None,
                vec![dmg(Magic, 0.8, Shadow, AllEnemies)])),
        ],
        "rustfang" => vec![
            ability("rust_gnash", "Rust Gnash!", 3, 40, 0, 1, None,
                vec![dmg(Attack, 1.1, Blunt, SingleEnemy)]),
            tells(Eye, ability("spark_coil", "Spark Coil!", 2, 140, 12, 8, None,
                vec![dmg(Magic, 1.0, Lightning, SingleEnemy), atb(0.2, SelfCast)])),
            tells(Jaws, ability("overdrive_maul", "Overdrive Maul!", 2, 200, 14, 16, Some(Injured),
                vec![dmg(Attack, 2.05, Lightning, SingleEnemy)])),
            tells(Plates, ability("scrapstorm", "SCRAPSTORM!", 2, 250, 24, 12, None,
                vec![dmg(Attack, 1.2, Pierce, AllEnemies), status("corrode", 60, AllEnemies)])),
            tells(Swell, ability("corrosion_bloom", "CORROSION BLOOM!", 2, 300, 30, 45, None,
                vec![dmg(Magic, 1.65, Water, AllEnemies), status("corrode", 90, AllEnemies)])),
            tells(Swell, ability("exposed_coil", "Exposed Coil!", 2, 200, 12, 8, Some(Injured),
                vec![dmg(Magic, 1.2, Lightning, SingleEnemy), status("hasted", 60, SelfCast)])),
            tells(Plates, ability("meltdown", "MELTDOWN!", 3, 400, 24, 12, Some(Extremis),
                vec![dmg(Attack, 1.95, Lightning, AllEnemies)])),
        ],
        "choirmother" => vec![
            ability("discordant_note", "Discordant Note!", 3, 40, 0, 1, None,
                vec![dmg(Magic, 0.9, Mind, SingleEnemy)]),
            ability("mournful_hymn", "Mournful Hymn!", 2, 160, 0, 6, Some(Injured),
                vec![heal(MaxHp, 0.2, SelfCast), status("resolve", 80, SelfCast)]),
            tells(Plates, ability("choir_of_the_lost", "CHOIR OF THE LOST!", 2, 260, 24, 12, None,
                vec![dmg(Magic, 1.1, Mind, AllEnemies), status("dread", 60, AllEnemies)])),
            tells(Eye, ability("requiem_unending", "REQUIEM UNENDING!", 2, 300, 30, 45, None,
                vec![dmg(Magic, 1.4, Mind, AllEnemies), status("dread", 90, AllEnemies), atb(-0.2, AllEnemies)])),
            tells(Swell, ability("dirge_for_the_living", "Dirge for the Living!", 2, 200, 16, 8, Some(Injured),
                vec![dmg(Magic, 0.8, Mind, AllEnemies), atb(-0.15, AllEnemies)])),
            tells(Eye, ability("final_verse", "THE FINAL VERSE!", 3, 400, 24, 12, Some(Extremis),
                vec![dmg(Magic, 1.6, Mind, AllEnemies)])),
            tells(Jaws, ability("lulling_hand", "A Lulling Hand!", 2, 200, 12, 12, None,
                vec![dmg(Magic, 1.3, Mind, SingleEnemy), atb(-0.3, SingleEnemy)])),
            tells(Eye, ability("her_gaze", "Her Eyes Find You!", 2, 220, 16, 12, None,
                vec![dmg(Magic, 1.4, Mind, SingleEnemy), heal(MaxHp, 0.04, SelfCast)])),
        ],
        "pyrewarden" => vec![
            ability("cinder_lash", "Cinder Lash!", 3, 40, 0, 1, None,
                vec![dmg(Attack, 1.1, Fire, SingleEnemy)]),
            tells(Plates, ability("kindled_shell", "Kindled Shell!", 2, 180, 16, 6, Some(Injured),
                vec![heal(MaxHp, 0.15, SelfCast), status("burn_ward", 80, SelfCast)])),
            tells(Swell, ability("pyre_eruption", "PYRE ERUPTION!", 2, 260, 24, 12, None,
                vec![dmg(Magic, 1.2, Fire, AllEnemies), status("burn", 60, AllEnemies)])),
            tells(Jaws, ability("banked_coals", "Banked Coals!", 2, 200, 12, AFFLICTION_MIN_LEVEL, Some(Injured),
                vec![dmg(Attack, 1.2, Fire, SingleEnemy), status("burn", 60, SingleEnemy)])),
            tells(Plates, ability("second_kindling", "SECOND KINDLING!", 3, 400, 30, 12, Some(Extremis),
                vec![dmg(Magic, 1.6, Fire, AllEnemies), status("hasted", 80, SelfCast)])),
            tells(Eye, ability("ember_stare", "His Coals Take Aim!", 2, 210, 16, 12, None,
                vec![dmg(Magic, 1.4, Fire, SingleEnemy), atb(0.3, SelfCast)])),
        ],
        "sepulcher" => vec![
            ability("tomb_claw", "Tomb Claw!", 3, 40, 0, 1, None,
                vec![dmg(Attack, 1.1, Shadow, SingleEnemy)]),
            tells(Jaws, ability("grave_siphon", "Grave Siphon!", 2, 150, 12, 6, None,
                vec![dmg(Magic, 1.1, Shadow, SingleEnemy), heal(MaxHp, 0.12, SelfCast)])),
            tells(Eye, ability("epitaph_of_ruin", "EPITAPH OF RUIN!", 1, 300, 28, 14, Some(Injured),
                vec![dmg(Magic, 1.8, Ethereal, SingleEnemy), status("dread", 70, SingleEnemy)])),
            // Its mid-tier WIDE row. Every other boss has one around this rung; these three
            // (sepulcher, rustfang, gloamhound) had their only party-wide ability gated at
            // level 45, and a gatekeeper stands at `gatekeeper_min_distance` = level 24 — so
            // for three bosses in ten a Worldbreaker label sat on a creature that could only
            // ever hit one hero at a time, which at sixteen heroes is a sixteenth of a fight.
            tells(Swell, ability("grave_pall", "GRAVE PALL!", 2, 250, 24, 12, None,
                vec![dmg(Magic, 1.2, Ethereal, AllEnemies), status("dread", 60, AllEnemies)])),
            tells(Plates, ability("mausoleum_collapse", "MAUSOLEUM COLLAPSE!", 2, 330, 34, 45, None,
                vec![dmg(Attack, 1.9, Earth, AllEnemies), status("dread", 90, AllEnemies)])),
            ability("open_graves", "Open Graves!", 2, 200, 0, AFFLICTION_MIN_LEVEL, Some(Injured),
                vec![dmg(Magic, 1.0, Shadow, AllEnemies), status("chill", 60, AllEnemies)]),
            tells(Plates, ability("last_interment", "THE LAST INTERMENT!", 3, 400, 28, 12, Some(Extremis),
                vec![dmg(Attack, 2.05, Earth, AllEnemies)])),
        ],
        "hollowbishop" => vec![
            ability("hollow_gaze", "Hollow Gaze!", 3, 40, 0, 1, None,
                vec![dmg(Magic, 0.9, Mind, SingleEnemy)]),
            tells(Jaws, ability("last_rites", "Last Rites!", 2, 170, 12, 6, None,
                vec![dmg(Magic, 0.8, Mind, SingleEnemy), status("curse", 90, SingleEnemy), atb(-0.25, SingleEnemy)])),
            tells(Eye, ability("sermon_of_silence", "THE HYMN OF NOTHING!", 1, 280, 26, 14, None,
                vec![dmg(Magic, 1.0, Mind, AllEnemies), status("numb", 60, AllEnemies)])),
            tells(Plates, ability("excommunication", "EXCOMMUNICATION!", 2, 320, 32, 45, None,
                vec![dmg(Magic, 1.5, Ethereal, AllEnemies), status("curse", 120, AllEnemies)])),
            tells(Swell, ability("penitence", "Penitence!", 2, 200, 12, 8, Some(Injured),
                vec![dmg(Magic, 1.2, Mind, SingleEnemy), atb(0.4, SelfCast)])),
            tells(Swell, ability("benediction_of_ash", "BENEDICTION OF ASH!", 3, 400, 26, 12, Some(Extremis),
                vec![dmg(Magic, 1.6, Ethereal, AllEnemies), atb(-0.25, AllEnemies)])),
        ],
        "ironmaw" => vec![
            ability("crush_bite", "Crush Bite!", 3, 40, 0, 1, None,
                vec![dmg(Attack, 1.15, Blunt, SingleEnemy)]),
            tells(Jaws, ability("chain_lash", "Chain Lash!", 2, 160, 10, 8, None,
                vec![dmg(Attack, 1.5, Lightning, SingleEnemy), status("bind", 50, SingleEnemy)])),
            tells(Eye, ability("magnetic_surge", "Magnetic Surge!", 2, 220, 16, 14, None,
                vec![atb(-0.35, AllEnemies)])),
            tells(Plates, ability("ironmaw_rampage", "IRONMAW RAMPAGE!", 1, 320, 30, 20, Some(Injured),
                vec![dmg(Attack, 1.85, Lightning, AllEnemies)])),
            tells(Plates, ability("scrap_avalanche", "SCRAP AVALANCHE!", 2, 320, 32, 45, None,
                vec![dmg(Attack, 1.85, Blunt, AllEnemies), status("stagger", 80, AllEnemies)])),
            tells(Swell, ability("overclock", "Overclock!", 2, 200, 16, 8, Some(Injured),
                vec![dmg(Magic, 0.7, Fire, AllEnemies), status("hasted", 100, SelfCast)])),
            tells(Swell, ability("core_breach", "CORE BREACH!", 3, 400, 28, 12, Some(Extremis),
                vec![dmg(Attack, 2.05, Blunt, AllEnemies)])),
        ],
        "weepingcolossus" => vec![
            ability("tremor_step", "Tremor Step!", 3, 50, 0, 1, None,
                vec![dmg(Attack, 1.1, Earth, SingleEnemy)]),
            tells(Eye, ability("sorrow_wail", "Sorrow Wail!", 2, 170, 14, 8, None,
                vec![dmg(Magic, 0.8, Ethereal, AllEnemies), status("dread", 50, AllEnemies)])),
            tells(Jaws, ability("crushing_grief", "Crushing Grief!", 2, 210, 12, 14, None,
                vec![atb(-0.3, SingleEnemy), dmg(Attack, 0.7, Earth, SingleEnemy)])),
            tells(Plates, ability("collapsing_sorrow", "COLLAPSING SORROW!", 1, 340, 32, 22, Some(Injured),
                vec![dmg(Attack, 1.7, Earth, AllEnemies)])),
            tells(Swell, ability("flood_of_years", "FLOOD OF YEARS!", 2, 340, 34, 45, None,
                vec![dmg(Magic, 1.5, Water, AllEnemies), atb(-0.3, AllEnemies)])),
            ability("cracked_shell_weeps", "The Cracked Shell Weeps!", 2, 200, 0, AFFLICTION_MIN_LEVEL, Some(Injured),
                vec![dmg(Magic, 1.0, Water, AllEnemies), status("chill", 60, AllEnemies)]),
            tells(Plates, ability("the_last_tear", "THE LAST TEAR!", 3, 400, 34, 12, Some(Extremis),
                vec![dmg(Attack, 1.8, Earth, AllEnemies)])),
        ],
        "miredrowned" => vec![
            ability("silt_claw", "Silt Claw!", 3, 40, 0, 1, None,
                vec![dmg(Attack, 1.0, Poison, SingleEnemy)]),
            ability("rot_claw", "Rot Claw!", 2, 70, 0, AFFLICTION_MIN_LEVEL, None,
                vec![dmg(Attack, 1.0, Poison, SingleEnemy), status("poison", 60, SingleEnemy)]),
            tells(Jaws, ability("drowning_grip", "Drowning Grip!", 2, 170, 10, 8, None,
                vec![dmg(Attack, 1.1, Water, SingleEnemy), status("bind", 60, SingleEnemy)])),
            tells(Swell, ability("bog_miasma", "Bog Miasma!", 2, 220, 16, AFFLICTION_MIN_LEVEL, None,
                vec![status("poison", 100, AllEnemies)])),
            tells(Eye, ability("depths_reclaim", "THE DEPTHS RECLAIM!", 1, 340, 30, 24, Some(Injured),
                vec![dmg(Magic, 2.1, Poison, AllEnemies), status("poison", 80, AllEnemies)])),
            tells(Plates, ability("drowning_procession", "DROWNING PROCESSION!", 2, 300, 30, 45, None,
                vec![dmg(Magic, 2.1, Water, AllEnemies), status("numb", 90, AllEnemies)])),
            ability("undertow", "Undertow!", 2, 200, 0, AFFLICTION_MIN_LEVEL, Some(Injured),
                vec![status("bind", 60, AllEnemies), atb(-0.2, AllEnemies)]),
            tells(Swell, ability("swallowed_by_the_mire", "SWALLOWED BY THE MIRE!", 3, 400, 28, AFFLICTION_MIN_LEVEL, Some(Extremis),
                vec![dmg(Magic, 2.45, Water, AllEnemies), status("poison", 80, AllEnemies)])),
        ],
        "ashenleviathan" => vec![
            ability("ash_maw", "Ash Maw!", 3, 40, 0, 1, None,
                vec![dmg(Attack, 1.15, Fire, SingleEnemy)]),
            tells(Plates, ability("cinder_wave", "Cinder Wave!", 2, 180, 14, 8, None,
                vec![dmg(Magic, 0.9, Fire, AllEnemies), status("burn", 60, AllEnemies)])),
            tells(Jaws, ability("infernal_maw", "Infernal Maw!", 2, 240, 12, 16, Some(Injured),
                vec![dmg(Magic, 1.3, Infernal, SingleEnemy)])),
            tells(Eye, ability("ashfall_apocalypse", "ASHFALL APOCALYPSE!", 1, 360, 34, 26, Some(Injured),
                vec![dmg(Level, 0.35, Infernal, AllEnemies), status("burn", 100, AllEnemies)])),
            tells(Swell, ability("molten_scales", "Molten Scales!", 2, 200, 12, 8, Some(Injured),
                vec![dmg(Magic, 1.0, Fire, SingleEnemy), status("hasted", 80, SelfCast)])),
            tells(Swell, ability("last_breath_of_ash", "THE LAST BREATH OF ASH!", 3, 400, 30, 12, Some(Extremis),
                vec![dmg(Magic, 1.7, Infernal, AllEnemies)])),
        ],
        // THE BRIAR LORD — a fae court sealed in a barrow (dungeon-only, see
        // `meld_proto::bosses::DUNGEON_ONLY`). Its shape is CONTROL rather than tonnage:
        // it binds, it charms, and it takes back what you spend, which is what a fight in
        // someone else's hall should feel like. `Bindings` and `Mind` afflictions do not
        // wear off (`meld_proto::statuses`), so this kit is the reason to carry a
        // Keeper's Poultice or a Resonant's Sanctuary down there.
        "briarlord" => vec![
            ability("thorn_hand", "Thorn Hand!", 3, 40, 0, 1, None,
                vec![dmg(Attack, 1.1, Slash, SingleEnemy)]),
            // Takes the turn AND the tempo: the court does not hurry, so it makes sure
            // you do not either.
            ability("bramble_bind", "Bramble Bind!", 2, 150, 0, AFFLICTION_MIN_LEVEL, None,
                vec![status("web", 90, SingleEnemy), atb(-0.25, SingleEnemy)]),
            ability("courtly_glamour", "Courtly Glamour!", 2, 190, 12, 14, None,
                vec![dmg(Magic, 1.2, Mind, SingleEnemy), status("confused", 70, SingleEnemy)]),
            // Its mid-tier WIDE row, reachable at the level the first gate stands and NOT
            // hp-gated — `every_boss_can_go_wide_at_the_level_a_gatekeeper_is_first_met`.
            ability("briar_court", "THE BRIAR COURT!", 2, 250, 22, AFFLICTION_MIN_LEVEL, None,
                vec![dmg(Magic, 1.0, Earth, AllEnemies), status("web", 60, AllEnemies)]),
            // The RAREST row, so `signature_ability` picks it as the rebuke (CN-7) — and
            // it is deliberately not a bigger hit: interrupt a fae lord and it takes the
            // wound back out of the ground rather than answering in kind.
            ability("barrow_tithe", "THE BARROW'S TITHE!", 1, 300, 26, 30, None,
                vec![heal(MaxHp, 0.2, SelfCast), status("dread", 80, AllEnemies)]),
            ability("thorns_of_the_deep_wood", "THORNS OF THE DEEP WOOD!", 2, 330, 34, 45, Some(Injured),
                vec![dmg(Attack, 1.5, Slash, AllEnemies), status("poison", 90, AllEnemies)]),
            ability("the_court_rises", "The Court Rises!", 2, 200, 0, AFFLICTION_MIN_LEVEL, Some(Injured),
                vec![status("hasted", 80, SelfCast), status("web", 60, SingleEnemy)]),
            ability("winter_comes_to_court", "WINTER COMES TO THE COURT!", 3, 400, 30, AFFLICTION_MIN_LEVEL, Some(Extremis),
                vec![dmg(Magic, 1.6, Ice, AllEnemies), status("chill", 60, AllEnemies)]),
        ],
        // `trials::STAGES` says which of these he has in one stage only (DG-197).
        "briarlord_returned" => vec![
            ability("a_gloved_hand", "A Gloved Hand!", 3, 40, 0, 1, None,
                vec![dmg(Attack, 1.1, Slash, SingleEnemy)]),
            ability("still_in_bloom", "Still In Bloom!", 2, 150, 0, AFFLICTION_MIN_LEVEL, None,
                vec![status("web", 90, SingleEnemy), atb(-0.25, SingleEnemy)]),
            tells(Swell, ability("you_remember_me", "YOU REMEMBER ME!", 2, 250, 22, AFFLICTION_MIN_LEVEL, None,
                vec![dmg(Magic, 1.0, Earth, AllEnemies), status("web", 60, AllEnemies)])),
            tells(Eye, ability("old_manners", "OLD MANNERS!", 1, 300, 26, 30, None,
                vec![heal(MaxHp, 0.08, SelfCast)])),
            ability("iron_hand", "Iron Hand!", 3, 50, 0, 1, None,
                vec![dmg(Attack, 1.25, Blunt, SingleEnemy)]),
            tells(Jaws, ability("iron_roses", "Iron Roses!", 2, 180, 12, 14, None,
                vec![dmg(Attack, 1.2, Pierce, SingleEnemy), status("bind", 60, SingleEnemy)])),
            tells(Plates, ability("rung_like_a_bell", "RUNG LIKE A BELL!", 2, 240, 24, AFFLICTION_MIN_LEVEL, None,
                vec![dmg(Attack, 1.0, Blunt, AllEnemies), atb(-0.2, AllEnemies)])),
            ability("finger_bones", "Finger Bones!", 3, 40, 0, 1, None,
                vec![dmg(Attack, 1.2, Pierce, SingleEnemy)]),
            tells(Eye, ability("hollow_embrace", "Hollow Embrace!", 2, 190, 12, 14, None,
                vec![dmg(Magic, 1.3, Shadow, SingleEnemy), status("chill", 70, SingleEnemy)])),
            tells(Jaws, ability("the_laughing_teeth", "THE LAUGHING TEETH!", 2, 260, 22, AFFLICTION_MIN_LEVEL, Some(Injured),
                vec![dmg(Magic, 1.1, Shadow, AllEnemies)])),
            tells(Plates, ability("nobody_at_all", "NOBODY AT ALL!", 3, 400, 30, AFFLICTION_MIN_LEVEL, Some(Extremis),
                vec![dmg(Magic, 1.6, Shadow, AllEnemies)])),
        ],
        "termina" => vec![
            ability("piston_fist", "Piston Fist!", 3, 40, 0, 1, None,
                vec![dmg(Attack, 1.15, Blunt, SingleEnemy)]),
            tells(Jaws, ability("third_rail", "Third Rail!", 2, 170, 10, 8, None,
                vec![dmg(Magic, 1.25, Lightning, SingleEnemy), status("bind", 50, SingleEnemy)])),
            tells(Eye, ability("brimstone_vent", "Brimstone Vent!", 2, 210, 16, 14, None,
                vec![dmg(Magic, 1.05, Infernal, AllEnemies), status("burn", 60, AllEnemies)])),
            tells(Plates, ability("midnight_express", "THE MIDNIGHT EXPRESS!", 1, 320, 30, 24, None,
                vec![dmg(Attack, 1.7, Blunt, AllEnemies)])),
            tells(Swell, ability("overpressure", "Overpressure!", 2, 200, 16, 8, Some(Injured),
                vec![dmg(Magic, 1.05, Fire, SingleEnemy), status("hasted", 100, SelfCast)])),
            tells(Plates, ability("runaway_engine", "RUNAWAY ENGINE!", 2, 330, 32, 45, Some(Injured),
                vec![dmg(Attack, 1.7, Lightning, AllEnemies), atb(-0.25, AllEnemies)])),
            tells(Plates, ability("end_of_the_line", "END OF THE LINE!", 3, 400, 28, 12, Some(Extremis),
                vec![dmg(Attack, 1.9, Infernal, AllEnemies)])),
        ],
        "nestiph" => vec![
            ability("pale_hand", "Pale Hand!", 3, 40, 0, 1, None,
                vec![dmg(Attack, 1.1, Shadow, SingleEnemy)]),
            tells(Jaws, ability("grave_bloom", "Grave Bloom!", 2, 180, 12, 8, None,
                vec![dmg(Magic, 1.1, Poison, SingleEnemy), status("numb", 60, SingleEnemy)])),
            tells(Swell, ability("spore_fall", "Spore Fall!", 2, 220, 16, AFFLICTION_MIN_LEVEL, None,
                vec![dmg(Magic, 0.6, Poison, AllEnemies), status("poison", 90, AllEnemies)])),
            // The rarest, so interrupted she takes back what she has lost.
            tells(Eye, ability("the_dead_feed_her", "THE DEAD FEED HER!", 1, 300, 26, 20, None,
                vec![heal(MaxHp, 0.08, SelfCast), dmg(Magic, 0.9, Shadow, AllEnemies)])),
            ability("root_and_rise", "Root and Rise!", 2, 210, 0, AFFLICTION_MIN_LEVEL, Some(Injured),
                vec![dmg(Magic, 1.0, Earth, SingleEnemy), status("web", 60, SingleEnemy)]),
            tells(Plates, ability("the_cradle_opens", "THE CRADLE OPENS!", 2, 330, 32, 45, None,
                vec![dmg(Magic, 1.5, Poison, AllEnemies), status("chill", 60, AllEnemies)])),
            tells(Eye, ability("nothing_stays_buried", "NOTHING STAYS BURIED!", 3, 400, 30, 12, Some(Extremis),
                vec![dmg(Magic, 1.7, Shadow, AllEnemies)])),
        ],
        "slake" => vec![
            ability("carving_hand", "Carving Hand!", 3, 40, 0, 1, None,
                vec![dmg(Attack, 1.1, Slash, SingleEnemy)]),
            tells(Eye, ability("the_deep_cup", "The Deep Cup!", 2, 180, 12, 14, None,
                vec![dmg(Magic, 0.8, Poison, SingleEnemy), status("confused", 60, SingleEnemy)])),
            tells(Swell, ability("eight_cups", "Eight Cups!", 2, 210, 18, 14, None,
                vec![dmg(Magic, 0.7, Infernal, AllEnemies), status("burn", 60, AllEnemies)])),
            // The rarest, so interrupted he only grows more eager.
            tells(Eye, ability("another_course", "ANOTHER COURSE!", 1, 300, 22, 20, None,
                vec![dmg(Attack, 0.9, Slash, SingleEnemy), status("hasted", 100, SelfCast)])),
            tells(Jaws, ability("velvet_rope", "Velvet Rope!", 2, 200, 12, 8, Some(Injured),
                vec![dmg(Attack, 0.7, Slash, SingleEnemy), status("bind", 60, SingleEnemy)])),
            tells(Plates, ability("the_whole_feast", "THE WHOLE FEAST!", 2, 330, 32, 45, None,
                vec![dmg(Attack, 1.1, Blunt, AllEnemies), atb(-0.25, AllEnemies)])),
            tells(Plates, ability("the_bill_comes_due", "THE BILL COMES DUE!", 3, 400, 28, 12, Some(Extremis),
                vec![dmg(Magic, 1.25, Infernal, AllEnemies)])),
        ],
        "allfather" => vec![
            tells(Jaws, ability("taken_in", "Taken In!", 2, 210, 20, 8, Some(Injured),
                vec![dmg(Attack, 1.4, Poison, SingleEnemy)])),
            tells(Plates, ability("all_of_him_at_once", "ALL OF HIM AT ONCE!", 3, 400, 30, 12, Some(Extremis),
                vec![dmg(Attack, 1.5, Blunt, AllEnemies)])),
            only_as(Form::Heap, ability("lean_on_you", "He Leans!", 3, 40, 0, 1, None,
                vec![dmg(Attack, 1.1, Blunt, SingleEnemy)])),
            only_as(Form::Heap, tells(Swell, ability("the_floor_is_him", "The Floor Is Him!", 2, 160, 14, 14, None,
                vec![dmg(Magic, 0.7, Water, AllEnemies), atb(-0.2, AllEnemies)]))),
            only_as(Form::Giant, tells(Jaws, ability("two_fists", "TWO FISTS!", 5, 40, 26, 1, None,
                vec![dmg(Attack, 2.1, Blunt, SingleEnemy)]))),
            only_as(Form::Giant, tells(Plates, ability("he_sits_down", "HE SITS DOWN!", 1, 200, 28, 14, None,
                vec![dmg(Attack, 1.3, Blunt, AllEnemies)]))),
            only_as(Form::Beast, ability("run_you_down", "Run You Down!", 4, 30, 0, 1, None,
                vec![dmg(Attack, 0.9, Slash, SingleEnemy), atb(-0.15, SingleEnemy)])),
            only_as(Form::Beast, tells(Eye, ability("shake_you", "He Shakes You!", 2, 90, 12, 14, None,
                vec![dmg(Attack, 0.6, Pierce, SingleEnemy), dmg(Attack, 0.6, Pierce, SingleEnemy)]))),
            only_as(Form::Heads, tells(Swell, ability("a_head_of_fire", "A Head Of Fire!", 3, 90, 12, 14, None,
                vec![dmg(Magic, 0.9, Fire, AllEnemies)]))),
            only_as(Form::Heads, tells(Plates, ability("a_head_of_frost", "A Head Of Frost!", 3, 90, 12, 14, None,
                vec![dmg(Magic, 0.9, Ice, AllEnemies)]))),
            only_as(Form::Heads, tells(Eye, ability("a_head_of_spit", "A Head Of Spit!", 3, 90, 12, 14, None,
                vec![dmg(Magic, 0.9, Poison, AllEnemies)]))),
            only_as(Form::Heads, tells(Eye, ability("every_mouth", "EVERY MOUTH AT ONCE!", 1, 300, 26, 20, None,
                vec![dmg(Magic, 1.5, Ethereal, AllEnemies)]))),
        ],
        "white_rabbit" => vec![
            ability("back_feet", "Back Feet!", 3, 40, 0, 1, None,
                vec![dmg(Attack, 1.1, Blunt, SingleEnemy)]),
            ability("off_like_a_shot", "Off Like A Shot!", 2, 160, 0, 1, None,
                vec![status("hasted", 60, SelfCast)]),
        ],
        "odd_rabbit" => vec![
            ability("nip", "Nip!", 3, 40, 0, 1, None,
                vec![dmg(Attack, 1.15, Pierce, SingleEnemy)]),
            tells(Jaws, ability("it_smiles", "It Smiles!", 2, 150, 10, AFFLICTION_MIN_LEVEL, None,
                vec![dmg(Magic, 0.6, Mind, SingleEnemy), status("distracted", 60, SingleEnemy)])),
        ],
        "tall_rabbit" => vec![
            ability("long_arm", "Long Arm!", 3, 40, 0, 1, None,
                vec![dmg(Attack, 1.15, Slash, SingleEnemy)]),
            tells(Plates, ability("it_bends_the_wrong_way", "It Bends The Wrong Way!", 2, 140, 14, 8, None,
                vec![dmg(Attack, 0.7, Slash, AllEnemies)])),
            ability("it_stands_up", "It Stands Up!", 2, 170, 0, 14, None,
                vec![atb(-0.25, SingleEnemy), dmg(Attack, 0.8, Blunt, SingleEnemy)]),
        ],
        "not_a_rabbit" => vec![
            ability("wet_mouth", "Wet Mouth!", 3, 40, 0, 1, None,
                vec![dmg(Attack, 1.2, Pierce, SingleEnemy)]),
            tells(Plates, ability("it_hums_along", "It Hums Along!", 2, 150, 14, 8, None,
                vec![dmg(Magic, 0.75, Mind, AllEnemies)])),
            ability("it_knows_your_name", "It Knows Your Name!", 2, 180, 10, AFFLICTION_MIN_LEVEL, None,
                vec![dmg(Magic, 0.7, Ethereal, SingleEnemy), status("dread", 60, SingleEnemy)]),
        ],
        "hindmost" => vec![
            ability("hind_leg", "Hind Leg!", 3, 40, 0, 1, None,
                vec![dmg(Attack, 1.15, Blunt, SingleEnemy)]),
            tells(Jaws, ability("it_sings_your_part", "It Sings Your Part!", 2, 180, 12, 14, None,
                vec![dmg(Magic, 0.75, Mind, SingleEnemy), status("confused", 60, SingleEnemy)])),
            tells(Eye, ability("it_was_never_running", "IT WAS NEVER RUNNING!", 2, 210, 18, 14, None,
                vec![dmg(Magic, 0.65, Ethereal, AllEnemies), atb(-0.15, AllEnemies)])),
            // The rarest, so interrupted it makes everybody the hare.
            tells(Plates, ability("take_the_last", "IT TAKES THE LAST!", 1, 300, 26, 20, None,
                vec![dmg(Attack, 1.0, Shadow, SingleEnemy), status("dread", 60, AllEnemies)])),
            ability("all_its_ears", "All Its Ears!", 2, 200, 0, 8, Some(Injured),
                vec![dmg(Attack, 1.0, Slash, SingleEnemy), status("bind", 60, SingleEnemy)]),
            tells(Plates, ability("every_rabbit_there_was", "EVERY RABBIT THERE EVER WAS!", 2, 330, 32, 45, None,
                vec![dmg(Attack, 1.05, Blunt, AllEnemies)])),
            tells(Swell, ability("the_bottom_of_the_hole", "THE BOTTOM OF THE HOLE!", 3, 400, 30, 12, Some(Extremis),
                vec![dmg(Magic, 1.2, Shadow, AllEnemies)])),
            // Appended, so what it rebukes with stays the same.
            tells(Swell, ability("it_holds_its_breath", "It Holds Its Breath!", 2, 240, 20, 14, None,
                vec![dmg(Magic, 0.65, Shadow, AllEnemies)])),
        ],
        "ometus" => vec![
            ability("broken_ring", "Broken Ring!", 3, 40, 0, 1, None,
                vec![dmg(Attack, 1.15, Blunt, SingleEnemy)]),
            tells(Jaws, ability("borrowed_hour", "Borrowed Hour!", 2, 180, 10, 8, None,
                vec![dmg(Magic, 0.95, Ethereal, SingleEnemy), atb(-0.35, SingleEnemy)])),
            tells(Eye, ability("weeping_light", "Weeping Light!", 2, 210, 18, 14, None,
                vec![dmg(Magic, 0.95, Celestial, AllEnemies), status("distracted", 60, AllEnemies)])),
            // The rarest, so interrupted he simply takes the moment again.
            tells(Swell, ability("the_hour_repeats", "THE HOUR REPEATS!", 1, 300, 26, 20, None,
                vec![atb(0.5, SelfCast), dmg(Magic, 1.1, Ethereal, AllEnemies)])),
            ability("unmade_moment", "Unmade Moment!", 2, 200, 0, 8, Some(Injured),
                vec![dmg(Magic, 1.3, Shadow, SingleEnemy), status("hasted", 80, SelfCast)]),
            tells(Plates, ability("chains_of_the_first_shift", "CHAINS OF THE FIRST SHIFT!", 2, 330, 32, 45, None,
                vec![dmg(Attack, 1.4, Shadow, AllEnemies), status("bind", 60, AllEnemies)])),
            tells(Plates, ability("the_ground_forgets", "THE GROUND FORGETS YOU!", 2, 330, 30, 45, Some(Injured),
                vec![dmg(Attack, 1.5, Earth, AllEnemies)])),
            tells(Eye, ability("the_still_point", "THE STILL POINT!", 3, 400, 32, 12, Some(Extremis),
                vec![dmg(Magic, 1.75, Ethereal, AllEnemies)])),
        ],
        // Unknown kinds fight with basic attacks only (still a full combatant).
        _ => vec![],
    }
}

/// The bite of a boss authored with `wasting = true` (DG-22): the fight that asks for a
/// healer. It is added to that one boss rather than written into a kind's pool, so the same
/// beast met anywhere else is unchanged.
///
/// Its weight is above every boss's rarest row, so it can never become what the boss answers
/// an interruption with (`CN-7`).
pub fn wasting_bite() -> MonsterAbility {
    ability("wasting_bite", "Wasting Bite! An ally must heal it.", 4, 40, 0, 1, None,
        vec![dmg(Attack, 0.5, Shadow, SingleEnemy), status("wasting", 60, SingleEnemy)])
}

/// What a named boss actually IS (FS-4). A boss overlays a host creature, and used
/// to inherit that host's faction — so a Choirmother riding a forest beast fought as
/// a beast. Lineage is the boss's own: it drives overworld skirmishing, battle
/// targeting, and (with `PG-2`) which unlock an encounter can grant.
pub fn boss_faction(boss_kind: &str) -> Option<&'static str> {
    Some(match boss_kind {
        // The dead: a choir, a bishop, a drowned congregation, a tomb.
        "choirmother" | "hollowbishop" | "miredrowned" | "sepulcher" | "nestiph" => "undead",
        // The made: jaws, teeth, hounds, colossi and wardens of metal and fire.
        "ironmaw" | "rustfang" | "gloamhound" | "weepingcolossus" | "pyrewarden" | "termina" => {
            "construct"
        }
        "slake" | "ometus" | "hindmost" => "fiend",
        "allfather" => "slime",
        // The leviathan is neither built nor buried — it is dragon-blooded.
        "ashenleviathan" => meld_proto::factions::DRACONIC,
        // The briar court: older than the city, hostile to rot, appetite and the risen.
        "briarlord" | "briarlord_returned" => meld_proto::factions::FAE,
        _ => return None,
    })
}

/// Every boss whose lineage is `faction`.
/// Every named boss (FS-4), whatever its lineage — what the END FIGHT draws its three
/// peers from, since that encounter is the world itself resisting rather than one faction.
pub const ALL_BOSSES: &[&str] = &[
    "choirmother",
    "hollowbishop",
    "miredrowned",
    "sepulcher",
    "ironmaw",
    "rustfang",
    "gloamhound",
    "weepingcolossus",
    "pyrewarden",
    "ashenleviathan",
    "briarlord",
    "briarlord_returned",
    "termina",
    "nestiph",
    "slake",
    "ometus",
    "hindmost",
    "allfather",
];

pub fn all_bosses() -> &'static [&'static str] {
    ALL_BOSSES
}

/// Every boss of one lineage that can be placed in the OPEN WORLD — what the undead
/// rite draws its risen champion from.
///
/// It reads [`ALL_BOSSES`] rather than repeating it. This was a second hand-written copy
/// of the same ten keys sitting four lines below the first, which is the bug this repo
/// keeps re-learning: a boss added to one list and not the other is a boss with a lineage
/// that nothing ever rolls. Dungeon-only bosses are filtered here rather than at each
/// call site, because every caller of this is placing something outdoors.
pub fn bosses_of_faction(faction: &str) -> Vec<&'static str> {
    overworld_bosses().into_iter().filter(|k| boss_faction(k) == Some(faction)).collect()
}

/// Every named boss that can stand in the OPEN WORLD — the end fight's pool of peers.
/// A dungeon's own boss is sealed behind its door and must not turn up in a field.
pub fn overworld_bosses() -> Vec<&'static str> {
    ALL_BOSSES
        .iter()
        .copied()
        .filter(|k| meld_proto::bosses::wanders_the_overworld(k))
        .collect()
}

/// A boss's PALETTE band, from the monster level it is met at. A boss encountered
/// deep is the same boss wearing a worse mood: the client tints it by band, and the
/// deep-gated abilities in its pool come online around the same thresholds, so the
/// look and the fight escalate together.
pub fn boss_palette_band(monster_level: i32) -> u8 {
    match monster_level {
        l if l >= 120 => 3,
        l if l >= 80 => 2,
        l if l >= 40 => 1,
        _ => 0,
    }
}

/// What a creature is MADE OF, which is what decides how it answers a blade, a point and a
/// hammer. The creature-side mirror of a hero's `ArmorWeight`: same question, same answer
/// shape, so "plate turns an edge and fears a hammer" is one rule the whole game obeys
/// rather than a thing heroes happen to do.
///
/// This exists because the per-kind table had been authored as "a tough thing resists the
/// physical types", which is backwards for most materials — every colossus, golem and ice
/// maw in the game RESISTED blunt, when a hammer is exactly what shatters stone and ice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Body {
    /// Stone, ice, crystal, fired clay. Blades skid off it; it CRACKS.
    Rigid,
    /// Iron and steel constructs, heavy carapace. Turns an edge, dents and rings under
    /// impact — a hero's plate, worn on the inside.
    Plated,
    /// Thick hide, scale, fur over muscle. Spines and depth defeat a point; impact carries
    /// straight through it.
    Hide,
    /// Flesh, fungal mass, fat. Opens to an edge and absorbs a blow.
    Soft,
    /// Sand, smoke, shadow, flame-held-in-a-shape. There is very little there to hit at all,
    /// which is the whole reason the Phoenix Guard exists.
    Amorphous,
}

/// How a body answers each physical type — ABSOLUTE multipliers, not steps, because a
/// creature is one body wearing its own hide and there is nothing to stack (a hero's armour
/// is per-piece and folds; see `[armor_resist]`).
///
/// Every body resists something and fears something, exactly as every armour weight does
/// (`a_body_is_a_trade`).
pub fn body_profile(body: Body) -> &'static [(DamageType, f64)] {
    match body {
        // A hammer is what stone is for.
        Body::Rigid => &[(Blunt, 1.4), (Slash, 0.6), (Pierce, 0.7)],
        // An edge skids, a spike finds a seam, a hammer rings it like a bell.
        Body::Plated => &[(Blunt, 1.3), (Slash, 0.5), (Pierce, 0.85)],
        // Depth and spines beat a point; impact does not care how thick you are.
        Body::Hide => &[(Blunt, 1.15), (Pierce, 0.7), (Slash, 0.9)],
        // Cuts open, soaks a blow.
        Body::Soft => &[(Slash, 1.25), (Pierce, 1.1), (Blunt, 0.8)],
        // Nothing solid to swing at. Its answer to being hit is that it mostly is not.
        Body::Amorphous => &[(Slash, 0.5), (Blunt, 0.5), (Pierce, 0.75)],
    }
}

/// What each creature kind is made of. Unlisted kinds are [`Body::Hide`] — the ordinary
/// case of a living thing with skin, and the safest default for a new creature.
pub fn creature_body(kind: &str) -> Body {
    match kind {
        "dune_colossus" | "glacier_maw" | "weepingcolossus" | "late_one" | "chair" => Body::Rigid,
        "magma_golem" | "ironmaw" | "rustfang" | "termina" | "signalman" | "boiler" => Body::Plated,
        // An ooze has nothing solid to swing at; that IS its defence.
        "sand_shade" | "ember_wisp" | "gloamhound" | "verdant_ooze" | "bog_ooze"
        | "slimeling" | "shepherd" | "grey_echo" | "not_a_rabbit" => {
            Body::Amorphous
        }
        "sporeling" | "briarling" | "myconid" | "forest_bloom_stalker" | "bog_stinger" | "frog_tribesman"
        | "choirmother" | "hollowbishop" | "miredrowned" | "sepulcher" | "briarlord" | "briarlord_returned" | "nestiph"
        | "slake" | "allfather" | "triplet" | "taken" | "sower" | "tall_rabbit" | "hindmost" => {
            Body::Soft
        }
        _ => Body::Hide,
    }
}

/// A creature kind's elemental profile — `damage_modifiers` in the spec.
/// `> 1.0` weakness, `< 1.0` resistance, `0.0` immunity, `< 0.0` absorption
/// (heals for the absolute value). Types not listed default to `1.0`.
fn creature_elemental_modifiers(kind: &str) -> Vec<(DamageType, f64)> {
    match kind {
        "forest_bloom_stalker" => vec![(Fire, 2.0), (Water, 0.5), (Earth, 0.5)],
        "thornback_boar" => vec![(Mind, 1.5)],
        "sporeling" => vec![(Fire, 2.0), (Poison, 0.0)],
        "briarling" => vec![(Fire, 2.0), (Mind, 0.5), (Earth, 0.5)],
        "dune_wyrm" => vec![(Water, 2.0), (Earth, 0.5), (Fire, 0.75)],
        "sand_shade" => vec![(Celestial, 2.0), (Shadow, -0.5)],
        "dune_colossus" => vec![(Water, 1.5), (Lightning, 1.5)],
        "cinder_imp" => vec![(Water, 2.0), (Ice, 1.5), (Fire, -1.0)],
        "magma_golem" => vec![(Water, 2.0), (Ice, 2.0), (Fire, 0.0), (Poison, 0.0)],
        "ember_wisp" => vec![(Water, 2.0), (Wind, 1.5), (Fire, -1.0), (Earth, 0.75)],
        "frost_lurker" => vec![(Fire, 2.0), (Ice, 0.5)],
        "ice_revenant" => vec![(Fire, 1.5), (Celestial, 2.0), (Ice, -0.5), (Poison, 0.0), (Shadow, 0.5)],
        "glacier_maw" => vec![(Fire, 2.0), (Ice, 0.0)],
        "bog_serpent" => vec![(Ice, 1.5), (Poison, -0.5), (Earth, 0.75)],
        "myconid" => vec![(Fire, 2.0), (Poison, 0.0)],
        "bog_stinger" => vec![(Fire, 1.5), (Wind, 1.5), (Poison, 0.0)],
        // The ooze pays for shrugging off steel by having no answer at all to heat or
        // cold — which is the whole point of the archetype: it is the creature that
        // punishes a party carrying only swords, and folds to the one that packed a
        // brand. Acid is what it is made of, so it drinks acid in (DG-55).
        "verdant_ooze" => vec![(Fire, 2.0), (Ice, 1.75), (Poison, -1.0), (Earth, 0.5)],
        // Wet skin conducts: lightning is what a frog tribe fears, and the swamp's own
        // water and venom are what it grew up in.
        "frog_tribesman" => vec![(Lightning, 2.0), (Water, 0.25), (Poison, 0.5), (Fire, 1.25)],
        "bog_ooze" => vec![(Fire, 2.0), (Ice, 1.75), (Poison, -1.0), (Water, 0.25)],
        // -------------------------------------------------- bosses (FS-4) --
        "gloamhound" => vec![(Celestial, 1.5), (Shadow, -0.25), (Fire, 0.75)],
        "rustfang" => vec![(Water, 1.5), (Lightning, -0.25), (Earth, 0.75)],
        "choirmother" => vec![(Shadow, 1.5), (Mind, 0.0), (Celestial, 0.5)],
        "pyrewarden" => vec![(Water, 1.5), (Ice, 1.25), (Fire, 0.0)],
        "sepulcher" => vec![(Celestial, 2.0), (Shadow, -0.25), (Mind, 0.5)],
        "hollowbishop" => vec![(Celestial, 1.5), (Mind, -0.25), (Shadow, 0.5)],
        "ironmaw" => vec![(Water, 1.5), (Earth, 0.5), (Lightning, 0.0)],
        "weepingcolossus" => vec![(Celestial, 1.25), (Ethereal, 0.5)],
        "miredrowned" => vec![(Fire, 1.5), (Ice, 1.25), (Poison, 0.0), (Water, -0.25)],
        "ashenleviathan" => vec![(Water, 2.0), (Ice, 1.5), (Fire, 0.0), (Infernal, 0.0)],
        // COLD IRON AND FIRE burn a briar court; the wood's own elements do not. Earth
        // HEALS it outright, which is the fae half of the trade: fight it on its own
        // ground with the wrong damage and you are feeding it.
        "briarlord" | "briarlord_returned" => vec![(Fire, 2.0), (Ice, 1.25), (Earth, -0.25), (Poison, 0.5), (Mind, 0.5)],
        "termina" => vec![(Water, 1.5), (Ice, 1.25), (Lightning, -0.25), (Infernal, 0.5)],
        "nestiph" => vec![(Fire, 1.75), (Celestial, 1.5), (Poison, -0.5), (Shadow, 0.5)],
        "slake" => vec![(Celestial, 1.75), (Ice, 1.25), (Infernal, 0.0), (Mind, 0.5)],
        "allfather" => vec![(Poison, 0.25), (Fire, 1.25), (Ice, 1.25)],
        "slimeling" | "shepherd" => vec![(Fire, 1.5), (Ice, 1.5), (Poison, -1.0)],
        "grey_echo" => vec![(Celestial, 1.75), (Mind, 1.25), (Shadow, 0.25)],
        "late_one" => vec![(Lightning, 1.5), (Ice, 1.25), (Poison, 0.0)],
        "undone" => vec![(Celestial, 1.5), (Fire, 1.25), (Shadow, 0.5)],
        "triplet" | "taken" | "sower" => vec![(Fire, 1.5), (Ice, 1.25), (Poison, -0.5)],
        "signalman" => vec![(Water, 1.5), (Lightning, 0.5), (Poison, 0.0)],
        "winder" => vec![(Lightning, 1.5), (Poison, 0.0)],
        "waiter" => vec![(Ice, 1.25), (Mind, 0.5)],
        "chair" => vec![(Fire, 1.5), (Poison, 0.0), (Mind, 0.0)],
        "guest" => vec![(Poison, 1.5), (Ice, 1.25)],
        "boiler" => vec![(Water, 1.75), (Ice, 1.5), (Fire, 0.25), (Poison, 0.0)],
        "white_rabbit" => vec![(Lightning, 1.5), (Wind, 1.25)],
        "odd_rabbit" => vec![(Lightning, 1.5), (Mind, 0.5)],
        "tall_rabbit" => vec![(Fire, 1.5), (Mind, 0.5)],
        "not_a_rabbit" => vec![(Celestial, 1.5), (Fire, 1.5), (Mind, 0.25), (Shadow, 0.5)],
        "hindmost" => vec![(Celestial, 1.5), (Fire, 1.25), (Mind, 0.25), (Shadow, -0.25)],
        "ometus" => vec![(Celestial, 1.5), (Lightning, 1.25), (Mind, 0.25), (Ethereal, 0.5), (Shadow, -0.25)],
        _ => vec![],
    }
}
/// A creature kind's full damage profile: what its BODY does about blades, points and
/// hammers, plus what its nature does about the elements.
///
/// The physical half comes from [`creature_body`] and is no longer authored per kind — it
/// had been, and it was wrong in the same direction almost everywhere (every colossus and
/// golem resisted Blunt). A per-kind ELEMENTAL entry still wins over the body, so an
/// authored exception is possible; a per-kind physical entry is not, because that is the
/// mistake this split exists to prevent.
pub fn creature_damage_modifiers(kind: &str) -> Vec<(DamageType, f64)> {
    let mut out: Vec<(DamageType, f64)> = body_profile(creature_body(kind)).to_vec();
    for (ty, m) in creature_elemental_modifiers(kind) {
        match out.iter_mut().find(|(t, _)| *t == ty) {
            Some(slot) => slot.1 = m,
            None => out.push((ty, m)),
        }
    }
    out
}


/// The [`DamageType`] a creature kind's *basic* attack carries (the fallback
/// swing the AI mixes into every pool). Physical for most; a few exotics burn.
/// The targeting profile a creature of `kind` fights with at `level`, in an encounter of
/// `encounter_class` (CR-9).
///
/// Three inputs, in order of authority:
///
/// 1. **The kind's own nature.** An ambusher goes for the back rank; a pack animal
///    converges; a mindless thing swings at whatever is nearest. This is the creature's
///    character and it never changes.
/// 2. **The encounter class.** An Elite, a Gatekeeper or a boss is *smarter than the trash
///    around it* — it is promoted to a tactical profile even when its kind is not.
/// 3. **Level.** Deeper creatures are smarter ON AVERAGE: past `[ai] smart_level_floor` a
///    share of ordinary spawns rolls into a tactical profile, and the share climbs with
///    level to a ceiling. Rolled off the creature's own id + level so it is reproducible
///    rather than wall-clock — the same creature in the same fight always thinks the same
///    way.
pub fn creature_target_profile(
    kind: &str,
    encounter_class: &str,
    level: i32,
    seed: u64,
    b: &meld_balance::Ai,
) -> TargetProfile {
    // 1. The kind's own nature.
    let innate = match kind {
        // Ambushers and skirmishers slip past the front line by trade.
        "sand_shade" | "gloamhound" | "forest_bloom_stalker" | "hindmost" => TargetProfile::Backline,
        // Pack animals converge on one mark.
        "thornback_boar" | "rustfang" | "ironmaw" | "termina" => TargetProfile::GangUp,
        // Things that read minds go for the mind that matters.
        "choirmother" | "hollowbishop" | "sepulcher" | "briarlord" | "briarlord_returned" => TargetProfile::Role,
        // Big mindless bodies swing at whatever is in front of them.
        "dune_colossus" | "magma_golem" | "weepingcolossus" | "myconid" | "allfather" => {
            TargetProfile::Random
        }
        _ => TargetProfile::Weakest,
    };
    if innate.is_tactical() {
        return innate;
    }
    // 2. A champion is smarter than its escort, whatever it is.
    match encounter_class {
        // THE END FIGHT. Three peers, each hunting the role that makes the party work —
        // and `cap_role_hunters` then leaves exactly ONE of them doing it, which is the
        // whole reason that cap exists: three bosses independently deciding to kill the
        // healer ends the fight in about one round.
        "world_end" => return TargetProfile::Role,
        "gatekeeper" => return TargetProfile::Role,
        "elite" | "undead_rite" => return TargetProfile::GangUp,
        _ => {}
    }
    // 3. …and depth makes ordinary creatures smarter on average.
    if level < b.smart_level_floor {
        return innate;
    }
    let over = (level - b.smart_level_floor) as f64;
    let chance = (b.smart_chance_base + b.smart_chance_per_level * over).min(b.smart_chance_cap);
    // splitmix64 on the creature's own identity: reproducible, and independent of the
    // battle RNG so promoting a creature cannot shift any other roll in the fight.
    let mut h = seed ^ (level as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= h >> 31;
    if ((h >> 11) as f64 / (1u64 << 53) as f64) < chance {
        // Which kind of smart it becomes is also its own: half hunt the line, half converge.
        if h & 1 == 0 { TargetProfile::Backline } else { TargetProfile::GangUp }
    } else {
        innate
    }
}

pub fn creature_basic_attack_type(kind: &str) -> DamageType {
    match kind {
        "thornback_boar" | "dune_colossus" | "magma_golem" | "glacier_maw" | "myconid" => {
            Blunt
        }
        "forest_bloom_stalker" | "sand_shade" | "cinder_imp" | "ice_revenant" => Slash,
        "ember_wisp" => Fire,
        // A tribe carries tools: a hafted stone club, not teeth.
        "frog_tribesman" => Blunt,
        // It engulfs rather than bites: acid, not a point.
        "verdant_ooze" | "bog_ooze" | "slimeling" | "shepherd" => Poison,
        "learner" => Mind,
        "grey_echo" | "undone" | "hindmost" => Shadow,
        "white_rabbit" => Blunt,
        "late_one" => Blunt,
        "signalman" | "winder" | "boiler" | "triplet" | "sower" | "waiter" | "chair" | "guest" => Blunt,
        "taken" => Slash,
        // Bosses (FS-4): a fang/claw/maw basic, flavored per identity.
        "gloamhound" | "sepulcher" | "hollowbishop" | "nestiph" | "ometus" => Shadow,
        "rustfang" | "ironmaw" | "weepingcolossus" | "allfather" => Blunt,
        "pyrewarden" | "ashenleviathan" => Fire,
        "termina" => Lightning,
        "choirmother" => Mind,
        "miredrowned" => Poison,
        // A courtier's hands: thorn and claw, not a club.
        "briarlord" | "briarlord_returned" | "slake" => Slash,
        // Wyrms, lurkers, stingers, serpents, sporelings: piercing fangs/stings.
        _ => Pierce,
    }
}

#[cfg(test)]
mod tests {
    /// A body that is only ever better is a body nothing can fight. Same rule the hero's
    /// armour weights obey (`every_armor_weight_is_a_trade`) — this is the creature half of
    /// the symmetry.
    #[test]
    fn slimes_drink_in_the_acid_mist() {
        let mist = meld_proto::rooms::room(meld_proto::rooms::ACID_MIST).unwrap().element;
        for kind in ["verdant_ooze", "bog_ooze"] {
            let by = creature_damage_modifiers(kind).into_iter().find(|(ty, _)| *ty == mist);
            assert!(by.is_some_and(|(_, m)| m < 0.0), "{kind} is hurt by its own element: {by:?}");
        }
    }

    #[test]
    fn a_body_is_a_trade() {
        for b in [Body::Rigid, Body::Plated, Body::Hide, Body::Soft, Body::Amorphous] {
            let p = body_profile(b);
            assert!(p.iter().any(|(_, m)| *m < 1.0), "{b:?} resists nothing");
            assert!(
                p.iter().any(|(_, m)| *m > 1.0) || b == Body::Amorphous,
                "{b:?} fears nothing physical"
            );
            for (ty, _) in p {
                assert!(ty.is_physical(), "{b:?} claims {ty:?}, which is not a physical type");
            }
        }
    }

    /// **A hammer is what stone is for.** This is the bug the audit found: the per-kind table
    /// had every colossus, golem and ice maw RESISTING Blunt, because it was authored as
    /// "tough things resist physical" instead of by material. Nothing rigid or plated may
    /// resist a hammer again.
    #[test]
    fn nothing_made_of_stone_or_steel_shrugs_off_a_hammer() {
        for kind in ["dune_colossus", "glacier_maw", "weepingcolossus", "magma_golem", "ironmaw"] {
            let m: Vec<(DamageType, f64)> = creature_damage_modifiers(kind);
            let blunt = m.iter().find(|(t, _)| *t == Blunt).map(|(_, v)| *v).expect(kind);
            let slash = m.iter().find(|(t, _)| *t == Slash).map(|(_, v)| *v).expect(kind);
            assert!(blunt > 1.0, "{kind} resists Blunt at {blunt} — a hammer breaks stone");
            assert!(slash < 1.0, "{kind} should turn an edge, not take it at {slash}");
        }
    }

    /// And the other direction: soft things open to a blade and soak a blow.
    #[test]
    fn soft_things_fear_an_edge() {
        for kind in ["sporeling", "myconid", "forest_bloom_stalker"] {
            let m = creature_damage_modifiers(kind);
            let slash = m.iter().find(|(t, _)| *t == Slash).map(|(_, v)| *v).expect(kind);
            let blunt = m.iter().find(|(t, _)| *t == Blunt).map(|(_, v)| *v).expect(kind);
            assert!(slash > 1.0, "{kind} shrugs off a blade at {slash}");
            assert!(blunt < 1.0, "{kind} should soak impact, not take {blunt}");
        }
    }

    /// Every creature answers for all three physical types, so no weapon choice is ever
    /// simply irrelevant against something.
    #[test]
    fn every_creature_has_a_physical_stance() {
        for kind in crate::all_creature_kinds().into_iter().chain(ALL_BOSSES.iter().copied()) {
            let m = creature_damage_modifiers(kind);
            for ty in [Blunt, Slash, Pierce] {
                assert!(
                    m.iter().any(|(t, _)| *t == ty),
                    "{kind} has nothing to say about {ty:?}"
                );
            }
        }
    }

    /// An ELEMENTAL entry may override the body; a PHYSICAL one may not exist, because that
    /// is exactly how the backwards values got in.
    #[test]
    fn the_per_kind_table_no_longer_authors_physical_types() {
        for kind in crate::all_creature_kinds().into_iter().chain(ALL_BOSSES.iter().copied()) {
            for (ty, _) in creature_elemental_modifiers(kind) {
                assert!(
                    !ty.is_physical(),
                    "{kind} authors {ty:?} per-kind — physical answers come from its Body"
                );
            }
        }
    }

    use super::*;

    /// CR-9: a champion is smarter than its escort, and depth makes ordinary creatures
    /// smarter ON AVERAGE — the two rules that stop every fight in the game reading the
    /// same way.
    #[test]
    fn creatures_get_smarter_with_rank_and_with_depth() {
        let b = meld_balance::Balance::load_default().unwrap();
        let ai = &b.ai;
        // A champion is promoted whatever its kind, at any level.
        assert!(creature_target_profile("dune_wyrm", "elite", 1, 7, ai).is_tactical());
        assert!(creature_target_profile("dune_wyrm", "gatekeeper", 1, 7, ai).is_tactical());

        // A kind with its own nature keeps it regardless of rank — that IS its character.
        assert_eq!(
            creature_target_profile("sand_shade", "standard", 1, 7, ai),
            TargetProfile::Backline
        );

        // …and ordinary spawns get smarter with depth. Measured over many creatures rather
        // than asserted on one, because the roll is per creature.
        let share = |level: i32| {
            let n = 400;
            let smart = (0..n)
                .filter(|i| {
                    creature_target_profile("dune_wyrm", "standard", level, *i as u64, ai)
                        .is_tactical()
                })
                .count();
            smart as f64 / n as f64
        };
        assert_eq!(share(ai.smart_level_floor - 1), 0.0, "upgraded below the floor");
        let shallow = share(ai.smart_level_floor);
        let deep = share(200);
        assert!(deep > shallow, "depth bought no cunning: {shallow} -> {deep}");
        assert!(deep <= ai.smart_chance_cap + 0.1, "the cap is not a cap: {deep}");
    }

    /// The roll is off the creature's own identity, so the same creature in the same fight
    /// always thinks the same way — a profile that flickered between ticks would be a
    /// creature that changes its mind for no reason a player can see.
    #[test]
    fn a_creatures_profile_is_reproducible() {
        let b = meld_balance::Balance::load_default().unwrap();
        for seed in [1u64, 99, 12345] {
            let a = creature_target_profile("dune_wyrm", "standard", 60, seed, &b.ai);
            let again = creature_target_profile("dune_wyrm", "standard", 60, seed, &b.ai);
            assert_eq!(a, again);
        }
    }

    #[test]
    fn every_creature_kind_has_a_pool_and_all_pools_are_well_formed() {
        let kinds = [
            "forest_bloom_stalker", "thornback_boar", "sporeling",
            "dune_wyrm", "sand_shade", "dune_colossus",
            "cinder_imp", "magma_golem", "ember_wisp",
            "frost_lurker", "ice_revenant", "glacier_maw",
            "bog_serpent", "myconid", "bog_stinger",
            "gloamhound", "rustfang", "choirmother", "pyrewarden", "sepulcher",
            "hollowbishop", "ironmaw", "weepingcolossus", "miredrowned", "ashenleviathan",
        ];
        for kind in kinds {
            let pool = creature_abilities(kind);
            assert!(!pool.is_empty(), "{kind} has abilities");
            // Every pool opens early (the implicit basic attack covers L1;
            // a kind's first authored ability lands within the first band).
            assert!(
                pool.iter().any(|a| a.min_level <= 4),
                "{kind} has an early opener"
            );
            for a in &pool {
                assert!(a.weight > 0, "{kind}/{} weight", a.ability_kind);
                assert!(!a.callout_text.is_empty(), "{kind}/{} callout", a.ability_kind);
                assert!(!a.effects.is_empty(), "{kind}/{} effects", a.ability_kind);
                for e in &a.effects {
                    match e.effect_kind {
                        AbilityEffectKind::Damage => {
                            assert!(e.damage_type.is_some(), "{kind}/{} damage typed", a.ability_kind);
                            assert!(e.scaling_base.is_some() && e.coefficient.is_some());
                        }
                        AbilityEffectKind::Heal => {
                            assert!(e.scaling_base.is_some() && e.coefficient.is_some());
                        }
                        AbilityEffectKind::Status => {
                            assert!(e.status_name.is_some() && e.duration_ticks.is_some());
                        }
                        AbilityEffectKind::AtbManipulation => {
                            assert!(e.coefficient.is_some());
                        }
                        AbilityEffectKind::Steal => {
                            assert!(e.steal_target_kind.is_some());
                        }
                    }
                }
            }
        }
    }

    /// The client draws an elite burning or dripping by this table (DG-202).
    #[test]
    fn a_creature_s_element_is_what_its_attacks_are_made_of() {
        use meld_proto::elites::{element_of, Element};
        let hers = ["signalman", "boiler", "taken", "sower"];
        for kind in crate::all_creature_kinds().into_iter().chain(hers) {
            let mut count = std::collections::HashMap::<Element, u32>::new();
            for a in authored_abilities(kind).into_iter().chain(heavy_windup(kind)) {
                for e in &a.effects {
                    let of = match (e.damage_type, e.status_name.as_deref()) {
                        (Some(DamageType::Fire | DamageType::Infernal), _) | (_, Some("burn")) => Element::Fire,
                        (Some(DamageType::Poison), _) | (_, Some("poison")) => Element::Poison,
                        (Some(DamageType::Ice), _) | (_, Some("chill")) => Element::Frost,
                        (Some(DamageType::Lightning), _) => Element::Storm,
                        _ => continue,
                    };
                    *count.entry(of).or_default() += 1;
                }
            }
            let most = count.into_iter().max_by_key(|(_, n)| *n).map(|(e, _)| e);
            assert_eq!(element_of(kind), most, "{kind}");
        }
    }

    #[test]
    fn every_ordinary_creature_winds_something_up_from_level_one() {
        for kind in crate::all_creature_kinds() {
            let early: Vec<_> = creature_abilities(kind)
                .into_iter()
                .filter(|a| a.min_level <= 1 && a.telegraph_ticks > 0 && a.hurts())
                .collect();
            assert_eq!(early.len(), 1, "{kind}");
            let rarest = authored_abilities(kind).iter().map(|a| a.weight).min().unwrap_or(3);
            assert!(early[0].weight >= rarest, "{kind}'s wind-up became its rebuke");
        }
    }

    /// A new player meets every kind of wind-up on the first delve's floors, and a deeper floor
    /// never asks the same thing of a party all the way down.
    #[test]
    fn every_biome_asks_for_more_than_one_answer() {
        for biome in ["forest", "desert", "ashfall", "tundra", "mire"] {
            let tells: std::collections::HashSet<_> = crate::creatures_for_biome(biome)
                .iter()
                .filter_map(|k| heavy_windup(k).expect("a wind-up").tell)
                .collect();
            let least = if biome == "forest" { 4 } else { 2 };
            assert!(tells.len() >= least, "{biome}: {tells:?}");
        }
    }

    /// Every wind-up says what answers it, and teeth only close round somebody.
    #[test]
    fn every_wind_up_says_its_own_kind() {
        for kind in crate::all_creature_kinds().into_iter().chain(ALL_BOSSES.iter().copied()) {
            if meld_proto::bosses::fights_as_he_always_did(kind) {
                continue;
            }
            for a in creature_abilities(kind) {
                let key = &a.ability_kind;
                assert_eq!(a.tell.is_some(), a.telegraph_ticks > 0, "{kind}'s {key}");
                let on_heroes = a.aims_at_one() || a.reaches_the_whole_party();
                assert!(a.tell != Some(Jaws) || on_heroes, "{kind}'s {key} closes on nobody");
                // A swell bursts on whoever touched it, so it needs something to burst with.
                assert!(a.tell != Some(Swell) || a.hurts(), "{kind}'s {key} bursts with nothing");
            }
        }
    }

    /// Each named boss asks all four, each with a move of its own, by the level the delves first
    /// stand it at.
    #[test]
    fn every_boss_has_all_four_wind_ups() {
        for kind in ALL_BOSSES {
            let met = match *kind {
                "briarlord" => continue,
                "briarlord_returned" => 30,
                "hindmost" => 30,
                "gloamhound" => 9,
                "rustfang" => 20,
                "choirmother" | "pyrewarden" => 30,
                "sepulcher" | "hollowbishop" => 60,
                "ironmaw" | "weepingcolossus" | "miredrowned" => 80,
                "ashenleviathan" => 100,
                _ => 105,
            };
            let pool = creature_abilities(kind);
            for tell in Tell::ALL {
                let asks = pool.iter().any(|a| a.tell == Some(tell) && a.min_level <= met);
                assert!(asks, "{kind} never asks for {} by level {met}", tell.token());
            }
        }
    }

    #[test]
    fn pools_expand_with_level() {
        // The spec's spider example, transposed: a L1 stalker knows only its
        // opener tier; the L99 veteran's pool includes everything.
        let pool = creature_abilities("forest_bloom_stalker");
        let at = |lvl: i32| pool.iter().filter(|a| a.min_level <= lvl).count();
        assert!(at(1) < at(20), "higher level unlocks more abilities");
        assert_eq!(at(99), pool.len());
    }

    /// A REBUKE IS NOT ALWAYS A BLOW. The rebuke is a creature's rarest ability
    /// (`Battle::signature_ability`), so what a staggered boss answers with comes out of the
    /// kits already authored — and across the roster that has to include boss that MEND,
    /// SHIELD or hurry themselves as well as ones that swing. A roster whose every scarcest
    /// entry is damage makes the mechanic one note.
    #[test]
    fn the_rarest_thing_in_a_boss_book_is_not_always_damage() {
        use meld_proto::abilities::AbilityEffectKind as K;
        let mut kinds: std::collections::HashSet<&'static str> = Default::default();
        let mut bosses = 0;
        for key in meld_proto::bosses::keys() {
            let pool = creature_abilities(key);
            if pool.is_empty() {
                continue;
            }
            bosses += 1;
            // The same pick `signature_ability` makes: the rarest it could ever use.
            let rarest = pool.iter().min_by_key(|a| a.weight).expect("a non-empty kit");
            for e in &rarest.effects {
                kinds.insert(match e.effect_kind {
                    K::Damage => "damage",
                    K::Heal => "heal",
                    K::AtbManipulation => "atb",
                    K::Status => "status",
                    K::Steal => "steal",
                });
            }
        }
        assert!(bosses > 0, "no boss kits to check");
        assert!(
            kinds.len() > 1,
            "every boss's rarest ability does the same one thing ({kinds:?}) - the rebuke has \
             no variety in it, so staggering anything always means the same answer"
        );
    }

    /// FS-4: every named boss carries its own kit, distinct from any of the 15
    /// biome creatures, plus a signature telegraphed attack (not just a plain
    /// instant like the base creature kits mostly are).
    #[test]
    fn every_boss_has_a_distinct_kit_with_a_signature_telegraph() {
        let boss_keys = [
            "gloamhound", "rustfang", "choirmother", "pyrewarden", "sepulcher",
            "hollowbishop", "ironmaw", "weepingcolossus", "miredrowned", "ashenleviathan",
        ];
        for key in boss_keys {
            let pool = creature_abilities(key);
            assert!(!pool.is_empty(), "{key} has a kit");
            assert!(
                pool.iter().any(|a| a.telegraph_ticks > 0),
                "{key} has a telegraphed signature move"
            );
            assert_ne!(
                creature_basic_attack_type(key),
                DamageType::None,
                "{key} has a typed basic attack"
            );
        }
    }

    #[test]
    fn modifiers_cover_the_full_semantic_range() {
        // sand_shade absorbs shadow (< 0), magma_golem is immune to fire (0.0),
        // sporeling is weak to fire (> 1).
        let shade: std::collections::HashMap<_, _> =
            creature_damage_modifiers("sand_shade").into_iter().collect();
        assert!(shade[&Shadow] < 0.0);
        let golem: std::collections::HashMap<_, _> =
            creature_damage_modifiers("magma_golem").into_iter().collect();
        assert_eq!(golem[&Fire], 0.0);
        let spore: std::collections::HashMap<_, _> =
            creature_damage_modifiers("sporeling").into_iter().collect();
        assert!(spore[&Fire] > 1.0);
    }




    /// Nothing that APPLIES a poison or a web may be rolled before `[encounters]
    /// affliction_min_distance`.
    ///
    /// Both are afflictions: they hold until something CURES them, and the cures that answer
    /// them are not reliably in a party's hands in the on-ramp — so one taken at d20 is a
    /// condition with no reachable answer, which is a delayed loss rather than a decision.
    /// Reported from play as being poisoned and webbed by the first things you meet.
    ///
    /// The threshold is DERIVED from balance rather than written down twice, the same way
    /// `every_boss_can_go_wide_at_the_level_a_gatekeeper_is_first_met` derives its own: move
    /// the tunable and this test moves with it, so a new ability authored under the old
    /// number fails here rather than shipping.
    ///
    /// Damage of the Poison TYPE is deliberately NOT gated — it resolves and is over, so it
    /// is a hit like any other, and gating it would empty a swamp creature's whole kit.
    #[test]
    fn no_affliction_lands_before_the_depth_it_is_gated_to() {
        let b = meld_balance::Balance::load_default().unwrap();
        let gate = crate::Scaling::new(&b).mlevel(b.encounters.affliction_min_distance);
        assert_eq!(
            gate, AFFLICTION_MIN_LEVEL,
            "the authored gate and the [TUNABLE] disagree about what level d{} is",
            b.encounters.affliction_min_distance
        );
        for kind in crate::all_creature_kinds().into_iter().chain(ALL_BOSSES.iter().copied()) {
            for a in creature_abilities(kind) {
                let lingering: Vec<&str> = a
                    .effects
                    .iter()
                    .filter_map(|e| e.status_name.as_deref())
                    .filter(|s| *s == "poison" || *s == "web")
                    .collect();
                assert!(
                    lingering.is_empty() || a.min_level >= gate,
                    "{kind}'s {} applies {lingering:?} at level {}, below the level d{} \
                     grants ({gate}) - an affliction with no cure in reach is a delayed loss",
                    a.ability_kind,
                    a.min_level,
                    b.encounters.affliction_min_distance
                );
            }
        }
    }

    #[test]
    fn no_trial_speaks_the_words_of_an_ability() {
        for t in meld_proto::trials::TRIALS {
            for a in creature_abilities(t.boss) {
                for line in [t.tell, t.answered_text, t.missed_text] {
                    assert!(!line.eq_ignore_ascii_case(&a.callout_text), "{}: {line}", t.boss);
                }
            }
        }
    }

    /// The rebuke ignores conditions, so an Extremis rebuke would fire the last stand at full
    /// health; an Extremis heal would let a boss climb back out of it.
    #[test]
    fn every_boss_has_an_injured_and_an_extremis_skill() {
        for (boss, _) in meld_proto::bosses::BOSSES {
            let kit = creature_abilities(boss);
            for when in [Injured, Extremis] {
                assert!(kit.iter().any(|a| a.when == Some(when)), "{boss} has no {when:?} skill");
            }
            let rebuke = kit.iter().min_by_key(|a| a.weight).unwrap();
            assert_ne!(rebuke.when, Some(Extremis), "{boss}'s rebuke is its last stand");
            for a in kit.iter().filter(|a| a.when == Some(Extremis)) {
                assert!(
                    a.effects.iter().all(|e| e.effect_kind != AbilityEffectKind::Heal),
                    "{boss}'s {} heals in Extremis",
                    a.ability_kind
                );
            }
        }
    }

    /// A raid tier is only the wide half, so a boss needs a party-wide ability at the level the first
    /// gatekeeper stands, not merely somewhere in its pool.
    #[test]
    fn every_boss_can_go_wide_at_the_level_a_gatekeeper_is_first_met() {
        let b = meld_balance::Balance::load_default().unwrap();
        let first_gate =
            crate::Scaling::new(&b).mlevel(b.encounters.gatekeeper_min_distance);
        for kind in all_bosses() {
            let pool = creature_abilities(kind);
            assert!(
                pool.iter().any(|a| a.reaches_the_whole_party()),
                "{kind} has no party-wide ability, so a raid tier cannot reach it"
            );
            // An hp_threshold row does not count: a boss that can only go wide once it is
            // nearly dead spends the whole fight unable to answer a crowd.
            assert!(
                pool.iter().any(|a| a.reaches_the_whole_party()
                    && a.min_level <= first_gate
                    && a.when.is_none()),
                "{kind} cannot go wide at level {first_gate}, where the first gatekeeper \
                 stands - a raid tier has nothing to escalate"
            );
        }
    }

    /// One rides on an ordinary creature, and a sand shade runs when it is hurt.
    #[test]
    fn a_boss_never_runs() {
        let b = meld_balance::Balance::load_default().unwrap();
        for boss in meld_proto::bosses::keys() {
            assert!(!crate::MonsterSpawn::dungeon_boss(&b, "b".into(), "desert", boss, 300, 7).flees, "{boss}");
        }
    }
}
