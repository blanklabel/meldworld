//! What a hero's ability does to the picture (DG-52), in the manner of [`crate::boss_scene`].
//!
//! Four heroes act every second or two where a boss performs once a minute, so most looks bend only
//! the ground round their target. [`Size`] says which may take the whole picture and [`Looks::call`]
//! keeps them apart. An open boss move always keeps the screen.

use std::collections::HashMap;

use bevy::core_pipeline::core_3d::{main_opaque_pass_3d, main_transparent_pass_3d};
use bevy::core_pipeline::fullscreen_material::FullscreenMaterial;
use bevy::core_pipeline::Core3dSystems;
use bevy::ecs::schedule::ScheduleConfigs;
use bevy::ecs::system::BoxedSystem;
use bevy::prelude::*;
use bevy::render::extract_component::ExtractComponent;
use bevy::render::render_resource::ShaderType;
use bevy::render::RenderApp;
use bevy::shader::ShaderRef;
use meld_proto::skills::{is_once_per_battle, skill, SkillDef, Target};

use crate::battle_fx::BattleFx;
use crate::boss_scene::BossPass;
use crate::boss_words::BossWords;
use crate::BattleData;

/// Numbers are the shader's.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub(crate) enum Motif {
    Impact,
    Slash,
    Ripple,
    Well,
    Time,
    Frost,
    Rift,
    Bloom,
    Pulse,
    Ward,
    Flame,
    Roots,
    Ghost,
    Shatter,
    Hunt,
    Chart,
    Forge,
    Mind,
    Light,
    Dark,
    Swell,
}

pub(crate) struct Row {
    pub(crate) key: &'static str,
    pub(crate) motif: Motif,
    /// How many cuts, spokes, claws, petals or roots it draws.
    count: u8,
    rgb: [f32; 3],
}

const fn row(key: &'static str, motif: Motif, count: u8, rgb: [f32; 3]) -> Row {
    Row { key, motif, count, rgb }
}

use Motif::*;

pub(crate) const ROWS: &[Row] = &[
    row("trailblaze", Chart, 4, [1.5, 1.1, 0.4]),
    row("field_dressing", Bloom, 3, [1.3, 1.2, 0.8]),
    row("misdirection", Ghost, 1, [0.5, 1.2, 1.1]),
    row("stable_ground", Chart, 6, [1.2, 0.85, 0.45]),
    row("safe_passage", Ghost, 2, [0.8, 1.1, 1.3]),
    row("a_world_known", Chart, 12, [0.5, 1.1, 1.5]),
    row("now", Time, 12, [1.6, 1.2, 0.5]),
    row("the_world_entire", Chart, 24, [1.7, 1.3, 0.6]),
    row("power_strike", Impact, 1, [1.6, 0.8, 0.3]),
    row("second_wind", Pulse, 1, [1.4, 0.7, 0.3]),
    row("snare", Roots, 3, [1.1, 0.85, 0.5]),
    row("frenzy", Hunt, 3, [1.7, 0.25, 0.15]),
    row("crushing_blow", Impact, 3, [1.7, 0.55, 0.2]),
    row("iron_lung", Pulse, 2, [1.5, 0.9, 0.5]),
    row("apex_predator", Hunt, 4, [1.8, 0.18, 0.10]),
    row("pin_the_prey", Hunt, 5, [1.6, 0.75, 0.2]),
    row("gravity_well", Well, 1, [0.9, 0.5, 1.5]),
    row("gravity", Well, 2, [0.6, 0.5, 1.6]),
    row("anchor", Well, 3, [0.4, 0.6, 1.6]),
    row("shield", Ward, 1, [0.9, 0.7, 1.5]),
    row("acceleration", Time, 8, [0.5, 1.4, 1.5]),
    row("freeze", Frost, 1, [0.7, 1.1, 1.6]),
    row("brittle", Shatter, 14, [1.1, 1.3, 1.5]),
    row("blackout", Dark, 1, [0.6, 0.5, 1.3]),
    row("kinetic_aegis", Ward, 2, [0.5, 0.8, 1.6]),
    row("mind_spike", Mind, 1, [1.6, 0.5, 1.3]),
    row("temporal_anchor", Time, 6, [0.8, 0.9, 1.6]),
    row("kinetic_wave", Ripple, 1, [0.6, 0.8, 1.6]),
    row("thermal_flux", Flame, 1, [1.7, 0.6, 0.2]),
    row("matter_dissolution", Shatter, 22, [0.6, 1.5, 0.6]),
    row("phase_shift", Ghost, 3, [0.9, 0.6, 1.5]),
    row("dominate_mind", Mind, 3, [1.5, 0.3, 1.0]),
    row("reality_collapse", Shatter, 9, [1.5, 0.5, 1.6]),
    row("gravity_vortex", Well, 4, [1.0, 0.4, 1.7]),
    row("transfuse", Pulse, 3, [1.6, 0.4, 0.5]),
    row("regen_boon", Bloom, 4, [0.6, 1.5, 0.7]),
    row("ward", Ward, 3, [1.5, 1.4, 1.0]),
    row("mend_all", Bloom, 6, [0.8, 1.5, 0.8]),
    row("sanctuary", Light, 1, [0.9, 1.4, 1.1]),
    row("revitalize", Bloom, 8, [1.4, 1.5, 0.8]),
    row("lifewell", Swell, 1, [0.5, 1.4, 1.3]),
    row("bloodbond", Pulse, 4, [1.7, 0.2, 0.3]),
    row("martyr", Pulse, 5, [1.7, 0.5, 0.3]),
    row("eternal_bloom", Bloom, 12, [1.6, 0.9, 1.1]),
    row("second_life", Light, 7, [1.6, 1.5, 1.1]),
    row("backstab", Slash, 1, [1.4, 0.4, 0.6]),
    row("flicker", Ghost, 4, [0.7, 0.9, 1.4]),
    row("ransack", Slash, 2, [1.3, 1.0, 0.4]),
    row("steal", Dark, 2, [1.5, 1.2, 0.4]),
    row("assassinate", Slash, 4, [1.6, 0.15, 0.25]),
    row("grand_larceny", Dark, 4, [1.7, 1.3, 0.4]),
    row("mug", Dark, 3, [1.4, 0.8, 0.4]),
    row("oar_fighter", Impact, 2, [1.4, 0.8, 0.45]),
    row("sea_legs", Swell, 2, [0.6, 1.1, 1.3]),
    row("swell_step", Swell, 3, [0.7, 1.3, 1.4]),
    row("structural_rooting", Ward, 4, [1.1, 0.8, 0.5]),
    row("kinetic_shock", Impact, 5, [1.5, 0.95, 0.5]),
    row("hull_resonance", Ripple, 2, [1.4, 0.8, 0.4]),
    row("resonant_wake", Swell, 5, [0.6, 1.2, 1.5]),
    row("toll_of_the_deep", Ripple, 5, [1.6, 1.0, 0.45]),
    row("blink_lance", Rift, 1, [0.5, 1.2, 1.6]),
    row("recall_blade", Rift, 2, [0.6, 1.0, 1.7]),
    row("dimensional_dive", Rift, 3, [0.7, 0.8, 1.7]),
    row("blast_gate", Ward, 5, [0.8, 1.2, 1.5]),
    row("kinetic_payload", Rift, 4, [1.6, 0.9, 0.4]),
    row("breach_point", Rift, 5, [1.6, 0.6, 0.5]),
    row("phase_delay", Time, 4, [0.6, 0.7, 1.7]),
    row("grand_cataclysm", Well, 5, [0.5, 1.1, 1.7]),
    row("silvered_strike", Slash, 3, [1.4, 1.5, 1.6]),
    row("rite_of_rest", Light, 2, [1.5, 1.3, 0.8]),
    row("holy_censure", Light, 3, [1.7, 1.4, 0.7]),
    row("purging_light", Light, 4, [1.7, 1.5, 1.0]),
    row("unbroken_vigil", Ward, 6, [1.6, 1.2, 0.5]),
    row("hallowed_ground", Light, 5, [1.8, 1.4, 0.6]),
    row("phoenix_ascendant", Flame, 5, [1.8, 0.8, 0.2]),
    row("eradication", Shatter, 18, [1.7, 1.4, 0.8]),
    row("hammer_fall", Impact, 4, [1.6, 0.75, 0.25]),
    row("quench", Flame, 2, [0.8, 1.1, 1.3]),
    row("bulwark", Ward, 7, [1.2, 0.9, 0.7]),
    row("tempering_blow", Forge, 1, [1.7, 0.8, 0.25]),
    row("slag_spray", Flame, 3, [1.8, 0.7, 0.15]),
    row("anvil_chorus", Forge, 3, [1.8, 1.0, 0.35]),
    row("great_work", Forge, 4, [1.8, 1.25, 0.6]),
    row("one_true_forge", Forge, 2, [1.8, 0.9, 0.3]),
    row("thornlash", Roots, 2, [0.6, 1.2, 0.4]),
    row("poultice", Bloom, 5, [0.9, 1.4, 0.6]),
    row("bloomfield", Bloom, 7, [1.4, 1.1, 1.2]),
    row("root_snare", Roots, 5, [0.9, 1.0, 0.45]),
    row("vital_draught", Bloom, 9, [0.5, 1.5, 1.1]),
    row("thorn_grove", Roots, 9, [0.7, 1.2, 0.35]),
    row("world_tree", Roots, 12, [1.0, 1.5, 0.5]),
    row("terras_gift", Light, 6, [1.0, 1.6, 0.7]),
];

/// The bosses' own. They stay round whoever they hit: a boss takes the screen for its special
/// move ([`crate::boss_scene`]) and not for its turns.
const BOSS_ROWS: &[Row] = &[
    row("gloom_bite", Hunt, 2, [0.8, 0.4, 1.5]),
    row("dusk_howl", Ripple, 2, [0.5, 0.5, 1.5]),
    row("umbral_pounce", Hunt, 4, [1.0, 0.3, 1.6]),
    row("gloom_bay", Ripple, 4, [0.6, 0.4, 1.6]),
    row("umbral_pack", Hunt, 5, [0.9, 0.2, 1.5]),
    row("hunted_howl", Pulse, 3, [1.5, 0.3, 0.7]),
    row("last_light_devoured", Dark, 4, [1.2, 0.5, 1.4]),
    row("shadow_rush", Slash, 5, [0.8, 0.3, 1.5]),
    row("gloom_gorge", Well, 5, [0.7, 0.3, 1.4]),
    row("rust_gnash", Hunt, 3, [1.6, 0.7, 0.25]),
    row("spark_coil", Rift, 2, [0.5, 1.3, 1.8]),
    row("overdrive_maul", Impact, 5, [1.7, 0.8, 0.3]),
    row("scrapstorm", Shatter, 18, [1.5, 0.8, 0.4]),
    row("corrosion_bloom", Bloom, 9, [0.7, 1.4, 0.4]),
    row("exposed_coil", Rift, 4, [0.4, 1.2, 1.7]),
    row("meltdown", Flame, 5, [1.8, 0.55, 0.15]),
    row("discordant_note", Mind, 1, [1.6, 0.6, 1.4]),
    row("mournful_hymn", Light, 3, [1.3, 1.0, 1.5]),
    row("choir_of_the_lost", Ripple, 5, [1.2, 0.6, 1.6]),
    row("requiem_unending", Ghost, 4, [1.3, 0.5, 1.4]),
    row("dirge_for_the_living", Dark, 3, [0.7, 0.5, 1.4]),
    row("final_verse", Light, 7, [1.7, 0.7, 1.4]),
    row("lulling_hand", Pulse, 3, [1.2, 0.7, 1.5]),
    row("her_gaze", Mind, 5, [1.6, 0.5, 1.5]),
    row("cinder_lash", Slash, 1, [1.8, 0.6, 0.15]),
    row("kindled_shell", Ward, 5, [1.7, 0.75, 0.25]),
    row("pyre_eruption", Flame, 5, [1.8, 0.45, 0.1]),
    row("banked_coals", Forge, 2, [1.7, 0.4, 0.1]),
    row("second_kindling", Flame, 3, [1.8, 1.0, 0.3]),
    row("ember_stare", Mind, 4, [1.8, 0.6, 0.15]),
    row("tomb_claw", Slash, 3, [0.7, 1.0, 0.9]),
    row("grave_siphon", Pulse, 4, [0.5, 1.3, 0.8]),
    row("epitaph_of_ruin", Well, 5, [0.6, 1.3, 0.9]),
    row("grave_pall", Ghost, 4, [0.6, 1.0, 1.0]),
    row("mausoleum_collapse", Impact, 5, [1.1, 1.0, 0.8]),
    row("open_graves", Dark, 5, [0.5, 1.2, 0.8]),
    row("last_interment", Shatter, 9, [1.1, 1.0, 0.7]),
    row("hollow_gaze", Mind, 2, [1.3, 1.0, 0.4]),
    row("last_rites", Light, 2, [1.5, 1.2, 0.5]),
    row("sermon_of_silence", Ripple, 3, [1.1, 1.1, 1.3]),
    row("excommunication", Dark, 4, [1.7, 0.9, 0.3]),
    row("penitence", Pulse, 2, [1.5, 0.8, 0.4]),
    row("benediction_of_ash", Shatter, 18, [1.2, 1.1, 0.9]),
    row("crush_bite", Hunt, 4, [1.2, 1.3, 1.5]),
    row("chain_lash", Rift, 1, [0.5, 1.2, 1.7]),
    row("magnetic_surge", Well, 3, [0.5, 0.9, 1.7]),
    row("ironmaw_rampage", Rift, 5, [0.4, 1.1, 1.8]),
    row("scrap_avalanche", Shatter, 14, [1.1, 1.1, 1.2]),
    row("overclock", Time, 8, [0.5, 1.4, 1.7]),
    row("core_breach", Flame, 5, [0.6, 1.2, 1.8]),
    row("tremor_step", Impact, 3, [1.1, 1.0, 0.8]),
    row("sorrow_wail", Ripple, 3, [0.6, 1.0, 1.5]),
    row("crushing_grief", Well, 2, [0.5, 0.8, 1.4]),
    row("collapsing_sorrow", Shatter, 9, [0.8, 0.9, 1.2]),
    row("flood_of_years", Swell, 5, [0.5, 1.1, 1.5]),
    row("cracked_shell_weeps", Frost, 1, [0.6, 1.0, 1.5]),
    row("the_last_tear", Impact, 5, [0.6, 1.0, 1.6]),
    row("silt_claw", Slash, 3, [0.8, 1.1, 0.4]),
    row("rot_claw", Hunt, 3, [0.9, 1.3, 0.3]),
    row("drowning_grip", Roots, 3, [0.4, 1.1, 1.0]),
    row("bog_miasma", Bloom, 7, [0.8, 1.4, 0.3]),
    row("depths_reclaim", Swell, 5, [0.6, 1.3, 0.5]),
    row("drowning_procession", Ghost, 4, [0.5, 1.2, 1.2]),
    row("undertow", Well, 4, [0.4, 1.0, 1.1]),
    row("swallowed_by_the_mire", Dark, 5, [0.6, 1.1, 0.4]),
    row("ash_maw", Hunt, 3, [1.7, 0.6, 0.25]),
    row("cinder_wave", Flame, 3, [1.7, 0.7, 0.25]),
    row("infernal_maw", Hunt, 5, [1.8, 0.3, 0.1]),
    row("ashfall_apocalypse", Shatter, 22, [1.5, 0.6, 0.35]),
    row("molten_scales", Forge, 3, [1.8, 0.7, 0.2]),
    row("last_breath_of_ash", Flame, 5, [1.5, 0.4, 0.3]),
    row("thorn_hand", Slash, 4, [0.9, 1.3, 0.5]),
    row("bramble_bind", Roots, 5, [0.7, 1.1, 0.4]),
    row("courtly_glamour", Mind, 3, [1.6, 0.6, 1.2]),
    row("briar_court", Roots, 9, [0.6, 1.2, 0.4]),
    row("barrow_tithe", Pulse, 5, [1.0, 1.3, 0.5]),
    row("thorns_of_the_deep_wood", Roots, 12, [0.8, 1.0, 0.3]),
    row("the_court_rises", Light, 6, [1.0, 1.5, 0.7]),
    row("winter_comes_to_court", Frost, 1, [0.7, 1.2, 1.6]),
    row("a_gloved_hand", Slash, 1, [1.4, 1.3, 1.1]),
    row("still_in_bloom", Bloom, 5, [1.7, 0.3, 0.5]),
    row("you_remember_me", Roots, 9, [1.4, 0.4, 0.45]),
    row("old_manners", Light, 3, [1.6, 1.1, 0.5]),
    row("iron_hand", Impact, 4, [0.8, 1.1, 1.5]),
    row("iron_roses", Bloom, 7, [0.8, 1.1, 1.4]),
    row("rung_like_a_bell", Ripple, 5, [1.0, 1.3, 1.6]),
    row("finger_bones", Hunt, 4, [1.5, 1.4, 1.1]),
    row("hollow_embrace", Dark, 3, [1.2, 0.3, 0.35]),
    row("the_laughing_teeth", Hunt, 5, [1.6, 1.4, 1.0]),
    row("nobody_at_all", Dark, 5, [1.6, 0.25, 0.2]),
    row("piston_fist", Impact, 3, [1.7, 0.75, 0.25]),
    row("third_rail", Rift, 3, [0.4, 1.3, 1.8]),
    row("brimstone_vent", Flame, 3, [1.8, 0.5, 0.12]),
    row("midnight_express", Ripple, 4, [1.7, 1.1, 0.5]),
    row("overpressure", Flame, 1, [0.6, 1.2, 1.7]),
    row("runaway_engine", Impact, 5, [0.4, 1.2, 1.8]),
    row("end_of_the_line", Flame, 5, [1.8, 0.35, 0.10]),
    row("pale_hand", Ghost, 2, [0.8, 1.1, 1.0]),
    row("grave_bloom", Bloom, 5, [0.9, 1.4, 0.3]),
    row("spore_fall", Bloom, 9, [1.1, 1.4, 0.4]),
    row("the_dead_feed_her", Dark, 3, [0.6, 1.4, 0.5]),
    row("root_and_rise", Roots, 5, [0.8, 1.0, 0.3]),
    row("the_cradle_opens", Bloom, 12, [0.7, 1.6, 0.5]),
    row("nothing_stays_buried", Roots, 12, [0.6, 1.1, 0.7]),
    row("carving_hand", Slash, 2, [1.7, 1.2, 0.4]),
    row("the_deep_cup", Swell, 2, [1.4, 0.25, 0.5]),
    row("eight_cups", Swell, 5, [1.6, 0.3, 0.4]),
    row("another_course", Slash, 3, [1.7, 0.5, 0.3]),
    row("velvet_rope", Roots, 3, [1.5, 0.15, 0.35]),
    row("the_whole_feast", Hunt, 5, [1.7, 0.9, 0.3]),
    row("the_bill_comes_due", Flame, 2, [1.8, 0.9, 0.3]),
    row("broken_ring", Ripple, 2, [1.7, 1.3, 0.5]),
    row("borrowed_hour", Time, 6, [0.8, 1.4, 1.5]),
    row("weeping_light", Light, 5, [1.0, 1.5, 1.6]),
    row("the_hour_repeats", Time, 12, [0.7, 1.3, 1.6]),
    row("unmade_moment", Shatter, 14, [0.7, 0.9, 1.4]),
    row("chains_of_the_first_shift", Dark, 4, [0.6, 1.1, 1.3]),
    row("the_ground_forgets", Impact, 4, [1.3, 1.1, 0.8]),
    row("the_still_point", Well, 5, [0.9, 1.6, 1.7]),
    row("hind_leg", Impact, 2, [1.5, 1.2, 1.1]),
    row("it_sings_your_part", Mind, 5, [1.5, 0.7, 1.0]),
    row("it_was_never_running", Ghost, 5, [1.3, 1.1, 1.4]),
    row("take_the_last", Dark, 6, [1.3, 0.25, 0.4]),
    row("all_its_ears", Slash, 5, [1.6, 0.7, 0.7]),
    row("every_rabbit_there_was", Ripple, 7, [1.5, 1.4, 1.3]),
    row("the_bottom_of_the_hole", Well, 9, [0.8, 0.3, 1.1]),
    row("it_holds_its_breath", Swell, 4, [0.7, 0.5, 1.4]),
];

fn row_of(key: &str) -> Option<&'static Row> {
    ROWS.iter().chain(BOSS_ROWS).find(|r| r.key == key)
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) enum Size {
    /// Stays round its target.
    Near,
    /// The whole picture, with its name.
    Wide,
    /// The same at full strength, for the calls made once a fight.
    Grand,
}

impl Size {
    fn secs(self) -> f32 {
        match self {
            Size::Near => 0.8,
            Size::Wide => 1.3,
            Size::Grand => 2.3,
        }
    }
    fn light(self) -> f32 {
        match self {
            Size::Near => 0.75,
            Size::Wide => 0.40,
            Size::Grand => 0.45,
        }
    }
}

fn size_of(def: &SkillDef) -> Size {
    if is_once_per_battle(def.key) || def.unlock >= 100 {
        Size::Grand
    } else if def.unlock >= 35 || matches!(def.target, Target::AllEnemies | Target::Party) {
        Size::Wide
    } else {
        Size::Near
    }
}

/// An ability that has just resolved, queued by the wire handler.
pub(crate) struct Called {
    pub(crate) ability: String,
    pub(crate) actor: String,
    pub(crate) touched: Vec<String>,
    /// Seconds until whoever used it gets there.
    pub(crate) wait: f32,
}

const CALLS: usize = 3;
const BODIES: usize = 5;
/// No body may be lost, as in `boss_scene`.
const LEAST_LIGHT: f32 = 0.45;
/// Seconds between two that take the picture. Keeps any run of them under three flashes a second.
const APART: f32 = 0.6;
/// Seconds before the same ability may take the picture again.
const AGAIN: f32 = 9.0;
const CUT: f32 = 0.18;

struct Live {
    row: &'static Row,
    size: Size,
    age: f32,
    cut: Option<f32>,
    seed: f32,
    actor: String,
    on: Vec<String>,
    spots: Vec<Option<(Vec2, f32)>>,
    from: Option<Vec2>,
}

impl Live {
    fn done(&self) -> bool {
        self.age >= self.size.secs() || self.cut.is_some_and(|c| c >= CUT)
    }
    fn whole(&self) -> bool {
        self.size > Size::Near && self.cut.is_none()
    }
    fn amount(&self) -> f32 {
        let u = self.age / self.size.secs();
        smooth(self.age / 0.07) * (1.0 - smooth((u - 0.82) / 0.18)) * self.cut.map_or(1.0, |c| 1.0 - smooth(c / CUT))
    }
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

#[derive(Resource, Default)]
pub(crate) struct Looks {
    live: Vec<Live>,
    now: f32,
    took_at: Option<f32>,
    taken: HashMap<&'static str, f32>,
    count: u32,
    /// `MELD_ABILITY` is holding one moment still.
    pub(crate) held: Option<f32>,
}

impl Looks {
    /// `ours` is a hero of this player's. Returns the size it was given.
    fn call(&mut self, row: &'static Row, actor: String, on: Vec<String>, ours: bool, boss: bool) -> Size {
        let mut size = skill(row.key).map_or(Size::Near, size_of);
        let apart = self.took_at.is_none_or(|t| self.now - t >= APART);
        let fresh = self.taken.get(row.key).is_none_or(|t| self.now - t >= AGAIN);
        let outranked = self.live.iter().any(|l| l.whole() && l.size > size && l.age < l.size.secs() * 0.75);
        if boss || !ours || !apart || !fresh || outranked {
            size = Size::Near;
        }
        if size > Size::Near {
            self.took_at = Some(self.now);
            self.taken.insert(row.key, self.now);
            for l in self.live.iter_mut().filter(|l| l.whole()) {
                l.cut = Some(0.0);
            }
        }
        self.count += 1;
        let spots = vec![None; on.len()];
        self.live.push(Live { row, size, age: 0.0, cut: None, seed: (self.count % 61) as f32, actor, on, spots, from: None });
        while self.live.len() > CALLS {
            let oldest = self.live.iter().position(|l| !l.whole()).unwrap_or(0);
            self.live.remove(oldest);
        }
        size
    }

    fn step(&mut self, dt: f32, boss: bool) {
        self.now += dt;
        for l in &mut self.live {
            l.age += dt;
            if boss && l.whole() {
                l.cut = Some(0.0);
            } else if let Some(c) = &mut l.cut {
                *c += dt;
            }
        }
        self.live.retain(|l| !l.done());
    }

    /// The one whose name is being performed, with how strongly it is still there.
    pub(crate) fn speaking(&self) -> Option<(&'static Row, Size, f32, f32)> {
        let l = self.live.iter().rev().find(|l| l.size > Size::Near)?;
        Some((l.row, l.size, l.age / l.size.secs(), l.amount()))
    }
}

/// Everybody the ability is about, from the registry's word for who it lands on.
fn aimed(def: &SkillDef, actor: &str, touched: &[String], battle: &BattleData) -> Vec<String> {
    let side = |player: bool| {
        battle.combatants.iter().filter(move |c| c.is_player == player && c.hp > 0).map(|c| c.id.clone())
    };
    let is_hero = |id: &str| battle.view(id).is_some_and(|c| c.is_player);
    let one = |hero: bool| touched.iter().find(|t| is_hero(t) == hero && (!hero || t.as_str() != actor)).cloned();
    let on: Vec<String> = match def.target {
        Target::Enemy => one(false).into_iter().collect(),
        Target::Ally => one(true).into_iter().collect(),
        Target::Caster => vec![],
        Target::AllEnemies => side(false).collect(),
        Target::Party => battle.your_ids.iter().filter(|id| battle.view(id).is_some_and(|c| c.hp > 0)).cloned().collect(),
    };
    if on.is_empty() { vec![actor.to_string()] } else { on }
}

/// Each body a boss's ability touched, once.
fn hit_by(actor: &str, touched: &[String]) -> Vec<String> {
    let mut on: Vec<String> = vec![];
    for id in touched.iter().filter(|id| *id != actor) {
        if !on.contains(id) {
            on.push(id.clone());
        }
    }
    if on.is_empty() { vec![actor.to_string()] } else { on }
}

#[derive(ShaderType, Clone, Copy, Default, PartialEq, Debug)]
struct CallView {
    head: Vec4,
    tint: Vec4,
    at: Vec4,
    more: Vec4,
    bodies: [Vec4; BODIES],
}

/// Layout is `ability_scene.wesl`'s `Scene`, which names each number.
#[derive(Component, ExtractComponent, ShaderType, Clone, Copy, Default, PartialEq, Debug)]
#[extract_app(RenderApp)]
pub(crate) struct AbilityScene {
    frame: Vec4,
    calls: [CallView; CALLS],
}

impl FullscreenMaterial for AbilityScene {
    fn fragment_shader() -> ShaderRef {
        "shaders/ability_scene.wesl".into()
    }
    fn schedule_configs(system: ScheduleConfigs<BoxedSystem>) -> ScheduleConfigs<BoxedSystem> {
        system
            .in_set(Core3dSystems::MainPass)
            .after(main_opaque_pass_3d)
            .after(BossPass)
            .before(main_transparent_pass_3d)
    }
}

fn view(l: &Live, strength: f32) -> CallView {
    let spots: Vec<(Vec2, f32)> = l.spots.iter().flatten().copied().collect();
    let Some(&(first, tall)) = spots.first() else { return CallView::default() };
    let n = spots.len() as f32;
    let middle = spots.iter().map(|s| s.0).sum::<Vec2>() / n;
    let from = l.from.unwrap_or(first);
    let reach = if l.size == Size::Near { 0.0 } else { 1.0 };
    let strength = strength.clamp(0.0, 1.0) * if l.size == Size::Wide { 0.85 } else { 1.0 };
    let wide = spots.iter().map(|s| s.0.distance(middle)).fold(0.0, f32::max);
    let mut bodies = [Vec4::ZERO; BODIES];
    for (b, (at, tall)) in bodies.iter_mut().zip(&spots) {
        *b = Vec4::new(at.x, at.y, tall * 1.25, 1.0);
    }
    let mut own = [l.row.rgb[0], l.row.rgb[1], l.row.rgb[2]];
    own.iter_mut().for_each(|c| *c = c.max(0.02));
    CallView {
        head: Vec4::new(l.row.motif as u8 as f32, l.age, l.age / l.size.secs(), l.amount() * strength),
        tint: Vec4::new(own[0], own[1], own[2], l.row.count as f32),
        at: Vec4::new(middle.x, middle.y, tall * 1.7 + wide * 0.6, reach),
        more: Vec4::new(from.x, from.y, l.seed, l.size.light()),
        bodies,
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn drive_ability_scene(
    mut commands: Commands,
    time: Res<bevy::time::Time>,
    battle: Res<BattleData>,
    words: Res<BossWords>,
    feel: Res<crate::feel::BattleFeel>,
    mut fx: ResMut<BattleFx>,
    mut looks: ResMut<Looks>,
    mut cam: Query<(Entity, &Camera, Option<&mut AbilityScene>), With<Camera3d>>,
    bodies: Query<(Entity, &crate::battle::SpriteQuad, Option<&crate::stature::ArtSpan>)>,
    places: TransformHelper,
) {
    let boss = words.moment().is_some();
    if looks.held.is_none() {
        looks.step(time.delta_secs().min(0.1), boss);
    }
    if !fx.called.is_empty() {
        for c in std::mem::take(&mut fx.called) {
            let Some(row) = row_of(&c.ability) else { continue };
            let on = match skill(&c.ability) {
                Some(def) => aimed(def, &c.actor, &c.touched, &battle),
                None => hit_by(&c.actor, &c.touched),
            };
            let ours = battle.your_ids.contains(&c.actor);
            looks.call(row, c.actor, on, ours, boss);
            // A rift opens where they leave from, and everything else is drawn by the blow.
            if let Some(l) = looks.live.last_mut().filter(|_| !matches!(row.motif, Motif::Rift)) {
                l.age = -c.wait;
            }
        }
        if let Some(at) = looks.held {
            looks.live.iter_mut().for_each(|l| l.age += at);
        }
    }
    let Ok((cam_entity, camera, worn)) = cam.single_mut() else { return };
    if looks.live.is_empty() || feel.ability_scene <= 0.0 {
        if worn.is_some() {
            commands.entity(cam_entity).remove::<AbilityScene>();
        }
        return;
    }
    let Some(size) = camera.logical_viewport_size() else { return };
    let Ok(cam_tf) = places.compute_global_transform(cam_entity) else { return };
    // Share of the picture, and half a body's height in picture heights.
    let spot = |id: &str| {
        let (body, _, span) = bodies.iter().find(|(_, s, _)| s.id == id)?;
        let gt = places.compute_global_transform(body).ok()?;
        let at = |y: f32| camera.world_to_viewport(&cam_tf, gt.transform_point(Vec3::Y * y)).ok();
        let (head, feet) = span.copied().unwrap_or_default().ends();
        let (top, foot) = (at(head)?, at(feet)?);
        Some(((top + foot) * 0.5 / size, (foot.y - top.y).abs() * 0.5 / size.y))
    };
    let mut scene = AbilityScene { frame: Vec4::new(size.x / size.y, LEAST_LIGHT, 0.0, 0.0), ..default() };
    for (l, out) in looks.live.iter_mut().zip(&mut scene.calls) {
        for (id, was) in l.on.iter().zip(&mut l.spots) {
            *was = spot(id).or(*was);
        }
        l.from = spot(&l.actor).map(|s| s.0).or(l.from);
        *out = view(l, feel.ability_scene);
    }
    match worn {
        Some(mut worn) => {
            worn.set_if_neq(scene);
        }
        None => {
            commands.entity(cam_entity).insert(scene);
        }
    }
}

/// See [`crate::boss_scene::warm_boss_scene`].
pub(crate) fn warm_ability_scene(mut commands: Commands, cam: Query<Entity, (With<Camera3d>, Without<AbilityScene>)>) {
    if let Ok(cam) = cam.single() {
        commands.entity(cam).insert(AbilityScene::default());
    }
}

pub(crate) fn clear_ability_scene(mut commands: Commands, mut looks: ResMut<Looks>, cam: Query<Entity, With<AbilityScene>>) {
    *looks = Looks::default();
    for cam in &cam {
        commands.entity(cam).remove::<AbilityScene>();
    }
}

/// How one letter stands, `u` through its ability's life. `i` of `n`.
struct Pose {
    /// Share of the letter's own height.
    off: Vec2,
    scale: Vec2,
    turn: f32,
    alpha: f32,
}

fn pose(motif: Motif, i: usize, n: usize, u: f32) -> Pose {
    let k = i as f32;
    let side = if n > 1 { k / (n - 1) as f32 * 2.0 - 1.0 } else { 0.0 };
    let odd = if i.is_multiple_of(2) { 1.0 } else { -1.0 };
    let into = smooth((u * 5.0 - 0.5 * k / n.max(1) as f32) / 0.6);
    let out = smooth((u - 0.76) / 0.24);
    let (away, wave) = (1.0 - into, (u * 14.0 - k * 0.6).sin());
    let mut p = Pose { off: Vec2::ZERO, scale: Vec2::ONE, turn: 0.0, alpha: into * (1.0 - out) };
    match motif {
        Impact | Forge => {
            p.scale = Vec2::splat(1.0 + 1.8 * away);
            p.off.y = -0.8 * away + 0.10 * odd * (1.0 - smooth(u * 3.0)) + 0.6 * out;
            p.turn = 0.10 * odd * (1.0 - out);
        }
        Slash => p.off = Vec2::new(-3.0 * away + 1.4 * out * odd, 0.35 * odd * smooth((u - 0.3) / 0.15)),
        Ripple | Swell => {
            p.off.y = 0.28 * wave * (1.0 - out) + 0.8 * away;
            p.turn = 0.10 * (u * 14.0 - k * 0.6).cos();
        }
        Well => {
            p.off = Vec2::new(-side * n as f32 * 0.30 * out, 0.5 * side * side * out);
            p.scale = Vec2::splat((1.0 - 0.9 * out) * (0.4 + 0.6 * into));
            p.turn = 2.4 * out * side;
        }
        Time => p.scale = Vec2::new(into * (1.0 - out), 1.0),
        Frost => p.off.y = 1.6 * out * (0.5 + 0.5 * wave.abs()),
        Rift => {
            p.scale.x = (0.05 + 0.95 * into) * (1.0 - 0.95 * out);
            p.off.y = 1.2 * odd * (away + out);
        }
        Bloom | Light => {
            p.off.y = 0.9 * away - 0.7 * out;
            p.scale = Vec2::splat(0.7 + 0.3 * into);
        }
        Pulse => p.scale = Vec2::splat(1.0 + 0.14 * (-(u * 3.0).fract() * 5.0).exp()),
        Ward => p.off.x = side * 2.2 * away,
        Flame => {
            p.off.y = 0.12 * wave - 1.1 * out;
            p.scale.y = 1.0 + 0.16 * wave.abs();
        }
        Roots => {
            p.scale.y = into;
            p.off.y = 0.5 * away + 0.6 * out;
            p.turn = 0.12 * odd * into;
        }
        Ghost => {
            p.off.x = 0.5 * away * odd + 0.12 * wave + 1.8 * out * odd;
            p.alpha *= 0.72 + 0.28 * wave;
        }
        Shatter => {
            p.off = Vec2::new(side * 2.0, 1.6 * odd + 1.4 * out) * out;
            p.turn = 1.7 * odd * out;
        }
        Hunt => {
            p.off = Vec2::new(0.0, -1.3 * away + 0.12 * odd);
            p.turn = -0.16;
            p.scale = Vec2::splat(1.0 + 0.8 * away);
        }
        Chart => p.off.x = -0.6 * away,
        Mind => {
            p.turn = 0.32 * wave * (1.0 - into * 0.55);
            p.scale = Vec2::splat(1.0 + 0.12 * wave);
        }
        Dark => {
            p.off.y = -0.2 * away;
            p.alpha *= 0.85;
        }
    }
    p
}

#[derive(Component)]
pub(crate) struct NamePage(&'static str);

#[derive(Component)]
pub(crate) struct NameLetter(usize);

/// The name of an ability that took the picture, acted out a letter at a time.
pub(crate) fn drive_ability_name(
    mut commands: Commands,
    looks: Res<Looks>,
    windows: Query<&Window>,
    page: Query<(Entity, &NamePage)>,
    mut letters: Query<(&NameLetter, &mut UiTransform, &mut TextColor, &mut TextShadow)>,
) {
    let said = looks.speaking();
    let shown = page.iter().next();
    if shown.map(|(_, p)| p.0) != said.map(|s| s.0.key) {
        for (e, _) in &page {
            commands.entity(e).despawn();
        }
    }
    let Some((row, size, u, there)) = said else { return };
    let name = skill(row.key).map_or(row.key, |d| d.name);
    let px = windows.iter().next().map_or(1.0, |w| (w.height() / 800.0).clamp(0.7, 1.8))
        * if size == Size::Grand { 78.0 } else { 44.0 };
    let n = name.chars().count();
    if shown.is_none_or(|(_, p)| p.0 != row.key) {
        commands
            .spawn((
                NamePage(row.key),
                Node {
                    position_type: PositionType::Absolute,
                    top: Val::Percent(if size == Size::Grand { 37.0 } else { 40.0 }),
                    width: Val::Percent(100.0),
                    justify_content: JustifyContent::Center,
                    ..default()
                },
                GlobalZIndex(4),
                Pickable::IGNORE,
            ))
            .with_children(|p| {
                for (i, ch) in name.chars().enumerate() {
                    p.spawn((
                        NameLetter(i),
                        Text::new(if ch == ' ' { '\u{a0}' } else { ch }.to_string()),
                        TextFont { font_size: FontSize::Px(px), ..default() },
                        TextColor(Color::NONE),
                        TextShadow { offset: Vec2::splat(px * 0.05), color: Color::NONE },
                        UiTransform::IDENTITY,
                        Pickable::IGNORE,
                    ));
                }
            });
        return;
    }
    let [r, g, b] = row.rgb;
    let top = r.max(g).max(b);
    let face = |c: f32| 0.45 + 0.55 * (c / top);
    for (letter, mut tf, mut color, mut shadow) in &mut letters {
        let p = pose(row.motif, letter.0, n, u);
        let alpha = (p.alpha * there.max(0.0).sqrt()).clamp(0.0, 1.0);
        tf.translation = Val2::px(p.off.x * px, p.off.y * px);
        tf.scale = p.scale;
        tf.rotation = Rot2::radians(p.turn);
        color.0 = Color::srgba(face(r), face(g), face(b), alpha);
        shadow.color = Color::srgba(0.02, 0.02, 0.05, alpha * 0.85);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use meld_proto::skills::SKILLS;
    use std::collections::HashSet;

    const FRAME: f32 = 1.0 / 60.0;

    fn call(l: &mut Looks, key: &str) -> Size {
        l.call(row_of(key).unwrap(), "h1".into(), vec!["m1".into()], true, false)
    }

    #[test]
    fn every_ability_has_a_look_and_no_two_are_the_same() {
        for def in SKILLS {
            assert!(row_of(def.key).is_some(), "{} has no look", def.key);
        }
        let mut seen = HashSet::new();
        for r in ROWS {
            assert!(skill(r.key).is_some(), "{} is no ability", r.key);
            assert!(seen.insert((r.motif, r.count)), "{} looks like another", r.key);
        }
        assert_eq!(ROWS.len(), SKILLS.len());
        for class in meld_proto::skills::all_classes() {
            let kinds: HashSet<Motif> =
                SKILLS.iter().filter(|d| d.class == class).map(|d| row_of(d.key).unwrap().motif).collect();
            assert!(kinds.len() >= 3, "{class} does only {kinds:?}");
        }
    }

    #[test]
    fn every_boss_ability_has_a_look_and_stays_round_whoever_it_hit() {
        let mut had = 0;
        // The All-Father's come with his own fight.
        for boss in meld_proto::bosses::keys().filter(|b| *b != "allfather") {
            let mut kinds = HashSet::new();
            for key in crate::boss_moves::tests::abilities_of(boss) {
                let row = row_of(&key).unwrap_or_else(|| panic!("{boss}'s {key} has no look"));
                assert!(kinds.insert((row.motif, row.count)), "{key} looks like another of {boss}'s");
                assert_eq!(Looks::default().call(row, "m1".into(), vec!["h1".into()], false, false), Size::Near);
                had += 1;
            }
        }
        assert_eq!(had, BOSS_ROWS.len());
        let on = |ids: &[&str]| hit_by("m1", &ids.iter().map(|i| i.to_string()).collect::<Vec<_>>());
        assert_eq!(on(&["h1", "h2", "h1", "m1"]), ["h1", "h2"]);
        assert_eq!(on(&["m1"]), ["m1"]);
    }

    #[test]
    fn a_first_ability_stays_small_and_a_once_a_fight_call_takes_the_screen() {
        for def in SKILLS {
            let size = size_of(def);
            if def.unlock == 1 {
                assert_eq!(size, Size::Near, "{}", def.key);
            }
            if is_once_per_battle(def.key) {
                assert_eq!(size, Size::Grand, "{}", def.key);
            }
        }
    }

    #[test]
    fn no_run_of_abilities_flashes() {
        let mut l = Looks::default();
        let mut took = vec![];
        for f in 0..(60 * 40usize) {
            if f.is_multiple_of(7) {
                let def = &SKILLS[(f / 7) % SKILLS.len()];
                if call(&mut l, def.key) > Size::Near {
                    took.push(f as f32 * FRAME);
                }
            }
            l.step(FRAME, false);
            assert!(l.live.len() <= CALLS);
            assert!(l.live.iter().filter(|l| l.whole()).count() <= 1);
        }
        assert!(took.len() > 10, "nothing took the picture");
        for w in took.windows(3) {
            assert!(w[2] - w[0] >= 1.0, "three in a second at {w:?}");
        }
    }

    #[test]
    fn a_boss_s_open_move_keeps_the_screen() {
        let mut l = Looks::default();
        assert_eq!(call(&mut l, "world_tree"), Size::Grand);
        l.step(FRAME, true);
        assert!(!l.live.iter().any(|l| l.whole()));
        l.step(CUT, true);
        assert!(l.live.is_empty() && l.speaking().is_none());
        let size = l.call(row_of("great_work").unwrap(), "h1".into(), vec![], true, true);
        assert_eq!(size, Size::Near);
        assert!(l.speaking().is_none());
    }

    #[test]
    fn a_teammate_s_ability_and_a_repeat_stay_small() {
        let mut l = Looks::default();
        assert_eq!(l.call(row_of("mend_all").unwrap(), "a1".into(), vec![], false, false), Size::Near);
        assert_eq!(call(&mut l, "mend_all"), Size::Wide);
        for _ in 0..120 {
            l.step(FRAME, false);
        }
        assert!(l.live.is_empty());
        assert_eq!(call(&mut l, "mend_all"), Size::Near, "again after two seconds");
        for _ in 0..(AGAIN / FRAME) as usize {
            l.step(FRAME, false);
        }
        assert_eq!(call(&mut l, "mend_all"), Size::Wide);
    }

    #[test]
    fn a_name_is_read_whole_in_the_middle_of_its_look() {
        for r in ROWS {
            let n = skill(r.key).unwrap().name.chars().count();
            for i in 0..n {
                let p = pose(r.motif, i, n, 0.5);
                assert!(p.alpha > 0.4, "{} letter {i} is faint", r.key);
                assert!(p.off.length() < 0.6 && p.turn.abs() < 0.5, "{} letter {i} has wandered", r.key);
                assert!(p.scale.min_element() > 0.8, "{} letter {i} is squashed", r.key);
                let gone = pose(r.motif, i, n, 1.0);
                assert!(gone.alpha <= 0.001, "{} letter {i} stays", r.key);
            }
        }
    }

    #[test]
    fn the_shader_agrees_on_every_kind() {
        let src = include_str!("../assets/shaders/ability_scene.wesl");
        for r in ROWS {
            let line = format!("const {}: i32 = {};", format!("{:?}", r.motif).to_uppercase(), r.motif as u8);
            assert!(src.contains(&line), "the shader has no `{line}`");
        }
        assert!(src.contains(&format!("const CALLS: i32 = {CALLS};")) && src.contains(&format!("calls: array<Call, {CALLS}>")));
        assert!(src.contains(&format!("const BODIES: i32 = {BODIES};")) && src.contains(&format!("bodies: array<vec4<f32>, {BODIES}>")));
        assert!(src.contains("if (raw.a >= KEPT)"));
    }
}
