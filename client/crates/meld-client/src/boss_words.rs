//! A boss's line about its special move, performed. It never tells the player what to do: the
//! performance is the only clue. One mesh and draw ([`compose`], `boss_words.wesl`), in the 3D
//! pass so it never covers UI.

use bevy::camera::visibility::NoFrustumCulling;
use bevy::image::{ImageLoaderSettings, ImageSampler};
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, CompareFunction};
use bevy::shader::ShaderRef;
use std::collections::{HashMap, HashSet};
use std::f32::consts::{FRAC_PI_2, PI};

use meld_proto::bosses::BRIAR_RETURNED;
use meld_proto::trials::{fill, trials_of, Trial, Watch, BACK_LINE, MOVED_LINE, PARTED_LINE};

mod burial;
mod gloam;
mod congregation;
mod depths;
mod magnet;
mod scrap;
mod choir;
mod cinders;
mod worm;
mod engine;
mod garden;
mod table;
mod hours;
mod little;
mod major;
mod sorrow;

pub(crate) use gloam::lid;

use crate::boss_glyphs as glyphs;
use crate::sfx::{Cue, Sfx};
use crate::BattleData;


#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Phase {
    #[default]
    Open,
    Answered,
    Missed,
}

/// Set [`BossWords::input`] every frame while the move is open. An ending plays itself out, so
/// the verdict can be set once or cleared.
#[derive(Clone, PartialEq, Debug, Default)]
pub(crate) struct WordsInput {
    /// Boss registry key and move index from 0.
    pub(crate) boss: String,
    pub(crate) row: usize,
    pub(crate) boss_id: String,
    pub(crate) marked: Option<String>,
    /// The hero a hand beckons.
    pub(crate) called: Option<String>,
    /// How often the server has said the finger moved.
    pub(crate) moves: u32,
    /// In summon order.
    pub(crate) bodies: Vec<String>,
    /// The body with its hide showing.
    pub(crate) bare: Option<String>,
    /// Every body so marked: for the Choirmother, whoever is singing.
    pub(crate) loud: Vec<String>,
    /// Both ends of a chain, each with whether it is taut and whether it has been pulled.
    pub(crate) tied: Vec<(String, bool, bool)>,
    /// Heroes standing in the guard the move reads.
    pub(crate) guarded: Vec<String>,
    /// The breath is in, and held; or the wings are open.
    pub(crate) holding: bool,
    /// How often it has been driven back into the ground, and how often it came up under somebody.
    pub(crate) driven: u32,
    pub(crate) rose: u32,
    /// How many it has drunk since it last cast anything.
    pub(crate) drunk: u32,
    /// Its fire is at a broken ring, and coming out.
    pub(crate) spills: bool,
    /// Blows needed (plates to draw). 0 = unknown.
    pub(crate) goal: u32,
    /// What he is doing for the party to do after him ([`meld_proto::trials::SHOWS_TOKEN`]).
    pub(crate) shows: Option<&'static str>,
    /// 0..1 in tenths, rounded down: toward answered, or for a restraint move, how badly it is failing.
    pub(crate) progress: f32,
    /// How many of the bodies got where they were going.
    pub(crate) home: usize,
    /// 1..0 in whole seconds, rounded up. Stays 1 with no clock.
    pub(crate) left: f32,
    pub(crate) phase: Phase,
}


/// Numbers are the shader's `KIND_*`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub(crate) enum Kind {
    Thorn,
    Song,
    Fire,
    Hush,
    Grave,
    Water,
    Shade,
    Plate,
    Jaw,
    Fold,
    Scale,
    Breath,
    Signal,
    Cog,
    Pod,
    Spore,
    Feast,
    Seat,
    Echo,
    Crawl,
    Gather,
    Chase,
    Chain,
    Wings,
    Haunt,
    Burrow,
    Kneel,
    Bowl,
    Pole,
    Spike,
    Eyes = 30,
    Prey = 31,
    Reach = 32,
    Duet = 33,
    Verse = 34,
    Passed = 35,
    Both = 36,
    Under = 37,
    Drowned = 40,
    Sunk = 41,
    Cold = 45,
    Vat = 46,
    Seed = 47,
    Undying = 48,
    Dishes = 49,
    Mimic = 50,
    Bill = 51,
    Late = 52,
    Round = 53,
}

impl Kind {
    /// The All-Father's, who fights alone with only his own little ones about.
    fn is_his(self) -> bool {
        matches!(self, Kind::Crawl | Kind::Gather)
    }
}

/// Numbers are the shader's `PART_*`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
enum Part {
    None,
    Halo,
    Face,
    Plain,
    Ghost,
    Flame,
    Body,
    Strip,
    Cover,
    Dark,
    Pool,
    Bubble,
    Plate,
    Tooth,
    Scale,
    Spark,
    Tear,
    Thorn,
    Note,
    Glow,
    Ring,
    Held,
    Link,
    Feather,
    Soil,
    Bowl,
    Eye = 30,
}

pub(crate) struct Row {
    pub(crate) boss: &'static str,
    pub(crate) row: usize,
    pub(crate) kind: Kind,
    /// Seconds it stands plain before performing.
    pub(crate) hold: f32,
    pub(crate) opens: Cue,
    /// Replays for as long as the move lasts.
    pub(crate) turns: Option<Cue>,
    pub(crate) bed: Option<Cue>,
    pub(crate) hit: Option<Cue>,
    pub(crate) answered: Cue,
    pub(crate) missed: Cue,
}

impl Row {
    pub(crate) fn trial(&self) -> &'static Trial {
        trials_of(self.boss).nth(self.row).expect("every row performs a trial")
    }
}

pub(crate) const ROWS: &[Row] = &[
    Row {
        boss: BRIAR_RETURNED,
        row: 0,
        kind: Kind::Thorn,
        hold: 3.0,
        opens: Cue::ThornWither,
        turns: Some(Cue::ThornCreak),
        bed: None,
        hit: None,
        answered: Cue::ThornWither,
        missed: Cue::ThornLash,
    },
    Row {
        boss: BRIAR_RETURNED,
        row: 1,
        kind: Kind::Thorn,
        hold: 1.4,
        opens: Cue::ThornWither,
        turns: Some(Cue::ThornCreak),
        bed: None,
        hit: None,
        answered: Cue::ThornWither,
        missed: Cue::ThornLash,
    },
    Row {
        boss: BRIAR_RETURNED,
        row: 2,
        kind: Kind::Thorn,
        hold: 1.4,
        opens: Cue::PlatesLock,
        turns: Some(Cue::ThornCreak),
        bed: None,
        hit: Some(Cue::PlateHit),
        answered: Cue::PlatesFall,
        missed: Cue::ThornLash,
    },
    Row {
        boss: BRIAR_RETURNED,
        row: 3,
        kind: Kind::Thorn,
        hold: 1.0,
        opens: Cue::CryptGrind,
        turns: Some(Cue::ThornCreak),
        bed: None,
        hit: Some(Cue::PlateHit),
        answered: Cue::StoneShatter,
        missed: Cue::ThornLash,
    },
    Row {
        boss: "briarlord",
        row: 0,
        kind: Kind::Thorn,
        hold: 3.0,
        opens: Cue::ThornWither,
        turns: Some(Cue::ThornCreak),
        bed: None,
        hit: None,
        answered: Cue::ThornWither,
        missed: Cue::ThornLash,
    },
    Row {
        boss: "choirmother",
        row: 0,
        kind: Kind::Song,
        hold: 1.0,
        opens: Cue::Song,
        turns: None,
        bed: Some(Cue::Song),
        hit: None,
        answered: Cue::SongFalter,
        missed: Cue::SongSwell,
    },
    Row {
        boss: "choirmother",
        row: 1,
        kind: Kind::Duet,
        hold: 1.0,
        opens: Cue::Song,
        turns: None,
        bed: Some(Cue::Song),
        hit: None,
        answered: Cue::SongFalter,
        missed: Cue::SongSwell,
    },
    Row {
        boss: "choirmother",
        row: 2,
        kind: Kind::Verse,
        hold: 1.0,
        opens: Cue::Hush,
        turns: None,
        bed: Some(Cue::Song),
        hit: Some(Cue::SongFalter),
        answered: Cue::Hush,
        missed: Cue::SongSwell,
    },
    Row {
        boss: "pyrewarden",
        row: 0,
        kind: Kind::Fire,
        hold: 0.7,
        opens: Cue::FireWhoosh,
        turns: None,
        bed: Some(Cue::FireBed),
        hit: Some(Cue::FireFlare),
        answered: Cue::FireOut,
        missed: Cue::FireBurst,
    },
    Row {
        boss: "hollowbishop",
        row: 0,
        kind: Kind::Hush,
        hold: 1.1,
        opens: Cue::HushJolt,
        turns: Some(Cue::Hush),
        bed: None,
        hit: Some(Cue::HushJolt),
        answered: Cue::HushLift,
        missed: Cue::HushSeal,
    },
    Row {
        boss: "hollowbishop",
        row: 1,
        kind: Kind::Kneel,
        hold: 1.0,
        opens: Cue::HushJolt,
        turns: None,
        bed: None,
        hit: Some(Cue::HushJolt),
        answered: Cue::HushLift,
        missed: Cue::HushSeal,
    },
    Row {
        boss: "hollowbishop",
        row: 2,
        kind: Kind::Bowl,
        hold: 1.0,
        opens: Cue::Goblet,
        turns: Some(Cue::Goblet),
        bed: None,
        hit: Some(Cue::Goblet),
        answered: Cue::HushLift,
        missed: Cue::Gorge,
    },
    Row {
        boss: "pyrewarden",
        row: 1,
        kind: Kind::Passed,
        hold: 0.9,
        opens: Cue::FireWhoosh,
        turns: None,
        bed: Some(Cue::FireBed),
        hit: None,
        answered: Cue::FireOut,
        missed: Cue::FireBurst,
    },
    Row {
        boss: "pyrewarden",
        row: 2,
        kind: Kind::Both,
        hold: 0.9,
        opens: Cue::FireBurst,
        turns: None,
        bed: Some(Cue::FireBed),
        hit: Some(Cue::FireFlare),
        answered: Cue::FireOut,
        missed: Cue::FireBurst,
    },
    Row {
        boss: "sepulcher",
        row: 0,
        kind: Kind::Grave,
        hold: 0.9,
        opens: Cue::CryptGrind,
        turns: None,
        bed: None,
        hit: Some(Cue::StoneCrack),
        answered: Cue::StoneShatter,
        missed: Cue::GraveMoan,
    },
    Row {
        boss: "sepulcher",
        row: 1,
        kind: Kind::Haunt,
        hold: 1.3,
        opens: Cue::CryptGrind,
        turns: Some(Cue::GraveMoan),
        bed: None,
        hit: Some(Cue::StoneCrack),
        answered: Cue::StoneShatter,
        missed: Cue::GraveMoan,
    },
    Row {
        boss: "sepulcher",
        row: 2,
        kind: Kind::Burrow,
        hold: 1.2,
        opens: Cue::CryptGrind,
        turns: Some(Cue::StoneSettle),
        bed: None,
        hit: None,
        answered: Cue::StoneShatter,
        missed: Cue::GraveMoan,
    },
    Row {
        boss: "miredrowned",
        row: 0,
        kind: Kind::Water,
        hold: 0.9,
        opens: Cue::Bubbles,
        turns: None,
        bed: Some(Cue::Bubbles),
        hit: Some(Cue::WaterDrop),
        answered: Cue::WaterDrop,
        missed: Cue::Wave,
    },
    Row {
        boss: "miredrowned",
        row: 1,
        kind: Kind::Drowned,
        hold: 0.9,
        opens: Cue::GraveMoan,
        turns: Some(Cue::WaterDrop),
        bed: Some(Cue::Bubbles),
        hit: None,
        answered: Cue::WaterDrop,
        missed: Cue::Wave,
    },
    Row {
        boss: "miredrowned",
        row: 2,
        kind: Kind::Sunk,
        hold: 0.9,
        opens: Cue::Wave,
        turns: Some(Cue::GraveMoan),
        bed: Some(Cue::Bubbles),
        hit: Some(Cue::Gulp),
        answered: Cue::Wave,
        missed: Cue::GraveMoan,
    },
    Row {
        boss: "gloamhound",
        row: 0,
        kind: Kind::Shade,
        hold: 1.1,
        opens: Cue::Howl,
        turns: Some(Cue::ShadeTear),
        bed: None,
        hit: Some(Cue::ShadeFade),
        answered: Cue::ShadeFade,
        missed: Cue::ShadeTear,
    },
    Row {
        boss: "gloamhound",
        row: 1,
        kind: Kind::Eyes,
        hold: 1.1,
        opens: Cue::Howl,
        turns: Some(Cue::ShadeTear),
        bed: None,
        hit: Some(Cue::ShadeFade),
        answered: Cue::ShadeFade,
        missed: Cue::ShadeTear,
    },
    Row {
        boss: "gloamhound",
        row: 2,
        kind: Kind::Prey,
        hold: 1.0,
        opens: Cue::FireOut,
        turns: Some(Cue::Howl),
        bed: None,
        hit: Some(Cue::JawsCrunch),
        answered: Cue::JawsBreak,
        missed: Cue::JawsCrunch,
    },
    Row {
        boss: "rustfang",
        row: 0,
        kind: Kind::Plate,
        hold: 1.0,
        opens: Cue::PlateHit,
        turns: Some(Cue::PlatesClang),
        bed: None,
        hit: Some(Cue::PlateHit),
        answered: Cue::PlatesFall,
        missed: Cue::PlatesLock,
    },
    Row {
        boss: "rustfang",
        row: 1,
        kind: Kind::Reach,
        hold: 1.0,
        opens: Cue::PlatesFall,
        turns: Some(Cue::PlatesClang),
        bed: None,
        hit: Some(Cue::PlateHit),
        answered: Cue::PlatesFall,
        missed: Cue::PlatesLock,
    },
    Row {
        boss: "rustfang",
        row: 2,
        kind: Kind::Plate,
        hold: 1.0,
        opens: Cue::PlateHit,
        turns: Some(Cue::PlatesClang),
        bed: None,
        hit: Some(Cue::PlateHit),
        answered: Cue::PlatesFall,
        missed: Cue::PlatesClang,
    },
    Row {
        boss: "ironmaw",
        row: 0,
        kind: Kind::Jaw,
        hold: 1.0,
        opens: Cue::JawsStrain,
        turns: Some(Cue::JawsSnap),
        bed: None,
        hit: Some(Cue::JawsStrain),
        answered: Cue::JawsBreak,
        missed: Cue::JawsCrunch,
    },
    Row {
        boss: "ironmaw",
        row: 1,
        kind: Kind::Pole,
        hold: 1.0,
        opens: Cue::PlatesLock,
        turns: Some(Cue::PlateHit),
        bed: None,
        hit: None,
        answered: Cue::PlatesFall,
        missed: Cue::PlatesClang,
    },
    Row {
        boss: "ironmaw",
        row: 2,
        kind: Kind::Spike,
        hold: 1.0,
        opens: Cue::PlatesClang,
        turns: Some(Cue::JawsStrain),
        bed: None,
        hit: Some(Cue::HitPierce),
        answered: Cue::PlatesFall,
        missed: Cue::FireFlare,
    },
    Row {
        boss: "weepingcolossus",
        row: 0,
        kind: Kind::Fold,
        hold: 1.0,
        opens: Cue::StoneSettle,
        turns: Some(Cue::FoldShut),
        bed: Some(Cue::Weep),
        hit: Some(Cue::StoneCrack),
        answered: Cue::CrackWide,
        missed: Cue::StoneSettle,
    },
    Row {
        boss: "weepingcolossus",
        row: 1,
        kind: Kind::Chain,
        hold: 1.4,
        opens: Cue::PlatesClang,
        turns: Some(Cue::PlatesLock),
        bed: Some(Cue::Weep),
        hit: Some(Cue::PlateHit),
        answered: Cue::PlatesFall,
        missed: Cue::PlatesLock,
    },
    Row {
        boss: "weepingcolossus",
        row: 2,
        kind: Kind::Wings,
        hold: 1.4,
        opens: Cue::StoneSettle,
        turns: Some(Cue::FoldShut),
        bed: Some(Cue::Weep),
        hit: Some(Cue::StoneCrack),
        answered: Cue::CrackWide,
        missed: Cue::FoldShut,
    },
    Row {
        boss: "ashenleviathan",
        row: 0,
        kind: Kind::Scale,
        hold: 1.0,
        opens: Cue::ScalesClose,
        turns: None,
        bed: None,
        hit: Some(Cue::ScaleBreak),
        answered: Cue::PlatesFall,
        missed: Cue::FireBurst,
    },
    Row {
        boss: "ashenleviathan",
        row: 1,
        kind: Kind::Under,
        hold: 0.8,
        opens: Cue::StoneCrack,
        turns: None,
        bed: Some(Cue::FireBed),
        hit: None,
        answered: Cue::StoneSettle,
        missed: Cue::StoneShatter,
    },
    Row {
        boss: "ashenleviathan",
        row: 2,
        kind: Kind::Breath,
        hold: 1.0,
        opens: Cue::BreathIn,
        turns: None,
        bed: Some(Cue::BreathIn),
        hit: Some(Cue::FireFlare),
        answered: Cue::BreathChoke,
        missed: Cue::BreathBlast,
    },
    Row {
        boss: "termina",
        row: 0,
        kind: Kind::Signal,
        hold: 1.0,
        opens: Cue::SignalBell,
        turns: Some(Cue::SignalBell),
        bed: Some(Cue::TrainBed),
        hit: Some(Cue::SignalBell),
        answered: Cue::TrainPass,
        missed: Cue::TrainHit,
    },
    Row {
        boss: "termina",
        row: 1,
        kind: Kind::Cog,
        hold: 1.0,
        opens: Cue::CogWind,
        turns: Some(Cue::CogWind),
        bed: None,
        hit: Some(Cue::AnvilMiss),
        answered: Cue::CogSnap,
        missed: Cue::CogWind,
    },
    Row {
        boss: "termina",
        row: 2,
        kind: Kind::Cold,
        hold: 1.0,
        opens: Cue::CogSnap,
        turns: None,
        bed: None,
        hit: Some(Cue::PlateHit),
        answered: Cue::PlatesFall,
        missed: Cue::TrainHit,
    },
    Row {
        boss: "termina",
        row: 3,
        kind: Kind::Signal,
        hold: 1.0,
        opens: Cue::SignalBell,
        turns: Some(Cue::TrainBed),
        bed: Some(Cue::TrainBed),
        hit: Some(Cue::SignalBell),
        answered: Cue::TrainPass,
        missed: Cue::TrainHit,
    },
    Row {
        boss: "nestiph",
        row: 0,
        kind: Kind::Pod,
        hold: 1.0,
        opens: Cue::PodSplit,
        turns: Some(Cue::PodSplit),
        bed: None,
        hit: Some(Cue::PodWither),
        answered: Cue::PodWither,
        missed: Cue::PodSplit,
    },
    Row {
        boss: "nestiph",
        row: 1,
        kind: Kind::Spore,
        hold: 1.0,
        opens: Cue::SporeBloom,
        turns: Some(Cue::SporeBloom),
        bed: None,
        hit: Some(Cue::PodWither),
        answered: Cue::PodWither,
        missed: Cue::SporeBloom,
    },
    Row {
        boss: "nestiph",
        row: 2,
        kind: Kind::Vat,
        hold: 1.0,
        opens: Cue::SporeBloom,
        turns: Some(Cue::PodSplit),
        bed: None,
        hit: Some(Cue::PodWither),
        answered: Cue::PodWither,
        missed: Cue::PodSplit,
    },
    Row {
        boss: "nestiph",
        row: 3,
        kind: Kind::Seed,
        hold: 1.0,
        opens: Cue::PodSplit,
        turns: Some(Cue::SporeBloom),
        bed: None,
        hit: None,
        answered: Cue::PodWither,
        missed: Cue::SporeBloom,
    },
    Row {
        boss: "nestiph",
        row: 4,
        kind: Kind::Undying,
        hold: 1.6,
        opens: Cue::SporeBloom,
        turns: Some(Cue::PodSplit),
        bed: None,
        hit: Some(Cue::PodWither),
        answered: Cue::PodWither,
        missed: Cue::SporeBloom,
    },
    Row {
        boss: "slake",
        row: 0,
        kind: Kind::Feast,
        hold: 1.0,
        opens: Cue::Goblet,
        turns: Some(Cue::Goblet),
        bed: None,
        hit: Some(Cue::Gulp),
        answered: Cue::Goblet,
        missed: Cue::Gorge,
    },
    Row {
        boss: "slake",
        row: 1,
        kind: Kind::Dishes,
        hold: 1.0,
        opens: Cue::DoorOpen,
        turns: Some(Cue::Goblet),
        bed: None,
        hit: Some(Cue::PlatesLock),
        answered: Cue::PlatesFall,
        missed: Cue::Gorge,
    },
    Row {
        boss: "slake",
        row: 2,
        kind: Kind::Seat,
        hold: 1.0,
        opens: Cue::Goblet,
        turns: Some(Cue::JawsStrain),
        bed: None,
        hit: None,
        answered: Cue::ThornWither,
        missed: Cue::JawsSnap,
    },
    Row {
        boss: "slake",
        row: 3,
        kind: Kind::Mimic,
        hold: 0.9,
        opens: Cue::Goblet,
        turns: Some(Cue::PlateHit),
        bed: None,
        hit: Some(Cue::SignalBell),
        answered: Cue::StoneShatter,
        missed: Cue::Gulp,
    },
    Row {
        boss: "slake",
        row: 4,
        kind: Kind::Bill,
        hold: 1.0,
        opens: Cue::Coins,
        turns: Some(Cue::Tick),
        bed: None,
        hit: Some(Cue::Coins),
        answered: Cue::HushLift,
        missed: Cue::Gorge,
    },
    Row {
        boss: "ometus",
        row: 0,
        kind: Kind::Echo,
        hold: 1.0,
        opens: Cue::Rewind,
        turns: Some(Cue::Tick),
        bed: Some(Cue::Tick),
        hit: Some(Cue::Rewind),
        answered: Cue::MomentPass,
        missed: Cue::Rewind,
    },
    Row {
        boss: "ometus",
        row: 1,
        kind: Kind::Signal,
        hold: 0.8,
        opens: Cue::SignalBell,
        turns: Some(Cue::SignalBell),
        bed: Some(Cue::TrainBed),
        hit: Some(Cue::SignalBell),
        answered: Cue::TrainPass,
        missed: Cue::TrainHit,
    },
    Row {
        boss: "ometus",
        row: 2,
        kind: Kind::Pod,
        hold: 0.8,
        opens: Cue::PodSplit,
        turns: Some(Cue::PodSplit),
        bed: None,
        hit: Some(Cue::PodWither),
        answered: Cue::PodWither,
        missed: Cue::PodSplit,
    },
    Row {
        boss: "ometus",
        row: 3,
        kind: Kind::Feast,
        hold: 0.8,
        opens: Cue::Goblet,
        turns: Some(Cue::Goblet),
        bed: None,
        hit: Some(Cue::Gulp),
        answered: Cue::Goblet,
        missed: Cue::Gorge,
    },
    Row {
        boss: "ometus",
        row: 4,
        kind: Kind::Late,
        hold: 1.0,
        opens: Cue::Rewind,
        turns: Some(Cue::Tick),
        bed: Some(Cue::Tick),
        hit: Some(Cue::JawsSnap),
        answered: Cue::MomentPass,
        missed: Cue::StoneShatter,
    },
    Row {
        boss: "ometus",
        row: 5,
        kind: Kind::Round,
        hold: 1.0,
        opens: Cue::SignalBell,
        turns: Some(Cue::Tick),
        bed: Some(Cue::Tick),
        hit: Some(Cue::Rewind),
        answered: Cue::MomentPass,
        missed: Cue::Rewind,
    },
    Row {
        boss: "hindmost",
        row: 0,
        kind: Kind::Chase,
        hold: 1.0,
        opens: Cue::SlimeHop,
        turns: Some(Cue::JawsSnap),
        bed: Some(Cue::SlimeHop),
        hit: Some(Cue::JawsStrain),
        answered: Cue::ShadeFade,
        missed: Cue::JawsCrunch,
    },
    Row {
        boss: "allfather",
        row: 0,
        kind: Kind::Crawl,
        hold: 0.9,
        opens: Cue::SlimeRoll,
        turns: Some(Cue::SlimeHop),
        bed: Some(Cue::SlimeHop),
        hit: Some(Cue::SlimePop),
        answered: Cue::SlimeSulk,
        missed: Cue::SlimeHome,
    },
    Row {
        boss: "allfather",
        row: 1,
        kind: Kind::Gather,
        hold: 0.9,
        opens: Cue::SlimeCall,
        turns: Some(Cue::SlimeCall),
        bed: Some(Cue::SlimeHop),
        hit: Some(Cue::SlimePop),
        answered: Cue::SlimeSulk,
        missed: Cue::Gorge,
    },
];

pub(crate) fn row_of(boss: &str, row: usize) -> Option<&'static Row> {
    ROWS.iter().find(|r| r.boss == boss && r.row == row)
}

/// With other parties in, "you" is ambiguous.
const JAWS_AMONG: &str = "The jaws close on {hero}";

const AND_YOU: &str = "And you, {hero}";
/// Seconds the finger takes to swing from one hero to another.
const SWING: f32 = 0.45;

const TICK: f32 = 1.0;
const TENTH: f32 = 0.1;

/// Seconds, last words included.
const ENDING: f32 = 3.6;
/// Seconds into the ending.
const LAST_WORDS: f32 = 1.0;


/// `(cell, middle, width)`, in cap heights.
#[derive(Clone, Default)]
struct Line {
    glyphs: Vec<(usize, f32, f32)>,
    width: f32,
}

impl Line {
    fn new(text: &str) -> Line {
        let mut x = 0.0;
        let mut out = Vec::new();
        for ch in text.chars() {
            if ch == ' ' {
                x += 0.46;
                continue;
            }
            // A name in a script the atlas lacks keeps its width.
            let code = if (33..=126).contains(&(ch as u32)) { ch as u32 } else { '*' as u32 };
            let cell = (code - glyphs::FIRST) as usize;
            let w = glyphs::INK[cell];
            out.push((cell, x + w * 0.5, w));
            x += w + 0.17;
        }
        let width = (x - 0.17).max(0.1);
        for g in &mut out {
            g.1 -= width * 0.5;
        }
        Line { glyphs: out, width }
    }

    /// The first letter of chunk `j` of `count`, between two words where there is a gap close by.
    fn cut(&self, j: usize, count: usize) -> usize {
        let even = (j * self.glyphs.len()) as f32 / count as f32;
        let far = |i: &usize| (*i as f32 - even).abs();
        let gap = |i: &usize| {
            let (a, b) = (self.glyphs[i - 1], self.glyphs[*i]);
            b.1 - b.2 * 0.5 - (a.1 + a.2 * 0.5) > 0.4
        };
        (1..self.glyphs.len())
            .filter(|i| gap(i) && far(i) < self.glyphs.len() as f32 / count as f32 * 0.5)
            .min_by(|a, b| far(a).total_cmp(&far(b)))
            .unwrap_or(even.ceil() as usize)
    }
}

struct Show {
    row: &'static Row,
    input: WordsInput,
    you: String,
    line: Line,
    last: Line,
    age: f32,
    over: Option<f32>,
    /// Seconds since the move vanished without a verdict (the boss fell mid-move).
    cut: Option<f32>,
    /// Eased, since the input arrives in steps.
    left: f32,
    progress: f32,
    /// Clock step size once seen, and seconds since the last.
    step_of: Option<f32>,
    since: f32,
    /// `blow` goes 1 to 0; what is drawn lags its rise by a few frames.
    blow: f32,
    kick: f32,
    others: usize,
    pieces: Vec<Piece>,
    turned: bool,
    /// Eased 0 to 1: the named hero is braced; the breath is held.
    braced: f32,
    held: f32,
    /// Eased, for each end of a chain: taut, and pulled.
    ties: [(f32, f32); 2],
    /// Who the finger was on before, and seconds since it left them.
    was: Option<String>,
    swung: f32,
    /// What he was doing before this.
    did: Option<&'static str>,
    said_to: Option<String>,
    heard: u32,
}

/// A plate or a stretch of scales, in the order they come off.
#[derive(Clone, Copy, Default)]
struct Piece {
    off: bool,
    home: bool,
    /// `Show::age` when it last moved.
    at: Option<f32>,
}

impl Show {
    fn crowded(&self, stage: &Stage) -> bool {
        match self.row.kind {
            // Stones, a dive or its own size move the camera, so where it stands says nothing.
            Kind::Grave | Kind::Haunt | Kind::Burrow | Kind::Kneel | Kind::Bowl | Kind::Pole | Kind::Spike | Kind::Drowned | Kind::Sunk => self.others > 0,
            _ => stage.surrounded(),
        }
    }

    fn new(row: &'static Row, input: &WordsInput, you: &str, others: usize) -> Show {
        let say = if others > 0 && row.kind == Kind::Jaw { JAWS_AMONG } else { row.trial().tell };
        Show {
            row,
            others,
            you: you.to_string(),
            line: Line::new(&fill(say, you)),
            last: Line::default(),
            age: 0.0,
            over: None,
            cut: None,
            left: input.left,
            progress: input.progress,
            step_of: None,
            since: 0.0,
            blow: 0.0,
            kick: 0.0,
            pieces: Vec::new(),
            turned: false,
            braced: 0.0,
            held: 0.0,
            ties: [(0.0, 0.0); 2],
            was: None,
            swung: SWING,
            did: None,
            said_to: input.marked.clone(),
            heard: input.moves,
            input: WordsInput { phase: Phase::Open, ..input.clone() },
        }
    }

    fn chunks(&self) -> usize {
        let n = match self.row.kind {
            Kind::Crawl | Kind::Gather | Kind::Kneel | Kind::Drowned if !self.input.bodies.is_empty() => self.input.bodies.len(),
            Kind::Haunt => 2,
            _ if self.input.goal == 0 => 5,
            _ => self.input.goal as usize,
        };
        n.clamp(2, 10).min(self.line.glyphs.len())
    }

    fn bared(&self) -> usize {
        self.pieces.iter().filter(|p| p.off).count()
    }

    fn lost(&self) -> Option<f32> {
        self.over.filter(|_| self.input.phase == Phase::Missed)
    }

    fn step(&mut self, dt: f32, now: Option<&WordsInput>, mut play: impl FnMut(Cue)) {
        if self.age == 0.0 {
            play(self.row.opens);
        }
        self.age += dt;
        self.since += dt;
        self.swung += dt;
        self.blow = (self.blow - dt * 2.6).max(0.0);
        if let Some(over) = &mut self.over {
            *over += dt;
        } else if let Some(cut) = &mut self.cut {
            *cut += dt;
        }
        if self.over.is_none() && self.cut.is_none() {
            match now {
                None => self.cut = Some(0.0),
                Some(now) => {
                    if now.phase == Phase::Open && now.home > self.input.home {
                        play(match self.row.kind {
                            Kind::Reach => Cue::PlatesLock,
                            Kind::Passed => Cue::FireBurst,
                            _ => Cue::SlimeHome,
                        });
                    } else if now.phase == Phase::Open && now.holding && !self.input.holding && self.row.kind == Kind::Wings {
                        // Nobody is marked once they are open.
                        self.was = self.input.marked.clone();
                        self.line = Line::new(PARTED_LINE);
                        play(Cue::StoneShatter);
                    } else if now.phase == Phase::Open && now.drunk > self.input.drunk {
                        self.blow = 1.0;
                        play(Cue::Gulp);
                    } else if now.phase == Phase::Open && self.row.kind == Kind::Burrow {
                        if now.driven > self.input.driven {
                            self.blow = 1.0;
                            play(Cue::StoneShatter);
                        } else if now.rose > self.input.rose {
                            self.blow = 1.0;
                            play(Cue::StoneCrack);
                        } else if now.holding && !self.input.holding {
                            self.was = now.bare.clone();
                            play(Cue::CryptGrind);
                        }
                    } else if now.phase == Phase::Open && now.holding && !self.input.holding && self.row.kind == Kind::Prey {
                        self.was = self.input.marked.clone();
                        play(Cue::JawsSnap);
                        play(Cue::PlateHit);
                    } else if now.phase == Phase::Open && now.holding && !self.input.holding {
                        play(match self.row.kind {
                            Kind::Reach => Cue::JawsStrain,
                            Kind::Mimic => Cue::PlateHit,
                            _ => Cue::Hush,
                        });
                    } else if now.phase == Phase::Open && now.progress > self.input.progress + 1e-3 {
                        self.blow = 1.0;
                        self.row.hit.into_iter().for_each(&mut play);
                    }
                    if now.phase != Phase::Open {
                        self.over = Some(0.0);
                        let (row, said) = (self.row, self.row.trial());
                        let (text, cue) = if now.phase == Phase::Answered {
                            (said.answered_text, row.answered)
                        } else {
                            (said.missed_text, row.missed)
                        };
                        self.last = Line::new(&fill(text, &self.you));
                        play(cue);
                    }
                    if now.left != self.input.left {
                        self.since = 0.0;
                        // Take the smallest drop: one spanning a lost message is two steps.
                        let drop = self.input.left - now.left;
                        if drop > 1e-4 {
                            self.step_of = Some(self.step_of.map_or(drop, |s| s.min(drop)));
                        }
                    }
                    if now.phase == Phase::Open && now.marked != self.input.marked && now.marked.is_some() && self.points_on() {
                        (self.was, self.swung) = (self.input.marked.clone(), 0.0);
                        play(match self.row.kind {
                            Kind::Prey => Cue::JawsStrain,
                            Kind::Passed => Cue::FireFlare,
                            Kind::Under => Cue::StoneCrack,
                            _ => Cue::ThornCreak,
                        });
                    }
                    if now.shows != self.input.shows && now.shows.is_some() {
                        (self.did, self.swung) = (self.input.shows, 0.0);
                        play(Cue::JawsStrain);
                    }
                    if self.row.kind == Kind::Cold && now.phase == Phase::Open && now.bare.is_some() && now.bare != self.input.bare {
                        play(Cue::HitLightning);
                    }
                    self.input = now.clone();
                }
            }
        }
        if self.over.is_none() && self.cut.is_none() {
            if self.age >= self.row.hold && !self.turned {
                self.turned = true;
                self.row.turns.into_iter().for_each(&mut play);
            }
            if self.age >= self.row.hold && !self.input.holding {
                self.row.bed.into_iter().for_each(&mut play);
            }
            let ease = |shown: f32, want: f32, rate: f32| shown + (want - shown) * (1.0 - (-dt * rate).exp());
            // Never run past the next step.
            let ahead = self.step_of.unwrap_or(0.0) * (self.since / TICK).min(1.0);
            self.left = ease(self.left, (self.input.left - ahead).max(0.0), 8.0);
            self.progress = ease(self.progress, self.input.progress, 5.0);
            let braced = self.input.marked.as_ref().is_some_and(|m| self.input.guarded.contains(m));
            self.braced = ease(self.braced, f32::from(u8::from(braced)), 9.0);
            self.held = ease(self.held, f32::from(u8::from(self.input.holding)), 7.0);
            for (shown, (_, taut, pulled)) in self.ties.iter_mut().zip(&self.input.tied) {
                shown.0 = ease(shown.0, f32::from(u8::from(*taut)), 6.0);
                shown.1 = ease(shown.1, f32::from(u8::from(*pulled)), 6.0);
            }
        }
        self.kick = if self.kick < self.blow { (self.kick + dt * 16.0).min(self.blow) } else { self.blow };
        let n = self.chunks();
        // Two blows of three arrive as six tenths, and are still two plates.
        let mut off = ((self.input.progress + TENTH - 1e-4) * n as f32).floor() as usize;
        match self.phase() {
            Phase::Answered => off = n,
            Phase::Missed => off = 0,
            Phase::Open => {}
        }
        self.pieces.resize(n.max(self.pieces.len()), Piece::default());
        while self.bared() < off.min(n) {
            let home = self.pieces.iter().filter(|p| p.home).count() < self.input.home;
            let Some(next) = self.pieces.iter_mut().find(|p| !p.off) else { break };
            *next = Piece { off: true, home, at: Some(self.age) };
        }
        // Plates and pods go back: the one longest off first.
        if matches!(self.row.kind, Kind::Plate | Kind::Pod) && self.phase() == Phase::Open {
            while self.bared() > off {
                let up = self.pieces.iter_mut().filter(|p| p.off);
                let Some(first) = up.min_by(|a, b| a.at.partial_cmp(&b.at).unwrap_or(std::cmp::Ordering::Equal)) else { break };
                *first = Piece { at: Some(self.age), ..default() };
                self.row.turns.into_iter().for_each(&mut play);
            }
        }
    }

    fn points_on(&self) -> bool {
        matches!(self.row.trial().watch, Watch::Wavers | Watch::Volley | Watch::Prey | Watch::Spikes | Watch::Passed | Watch::Under)
    }

    fn say_again(&mut self, name: &str) {
        let line = match self.row.trial().watch {
            Watch::Wavers if self.said_to == self.input.marked => BACK_LINE,
            Watch::Wavers => MOVED_LINE,
            _ => AND_YOU,
        };
        // "Or you, you?"
        let text = if name == "you" { line.replace(", {hero}", "") } else { fill(line, name) };
        self.you = name.to_string();
        self.line = Line::new(&text);
    }

    fn finished(&self) -> bool {
        self.over.is_some_and(|o| o > ENDING) || self.cut.is_some_and(|c| c > 0.35)
    }

    fn act(&self) -> f32 {
        smooth((self.age - self.row.hold) / 0.7)
    }

    fn phase(&self) -> Phase {
        if self.over.is_some() { self.input.phase } else { Phase::Open }
    }

    /// 0..1 through `secs`, 0 before the verdict.
    fn end(&self, want: Phase, from: f32, secs: f32) -> f32 {
        match self.over {
            Some(o) if self.input.phase == want => ((o - from) / secs).clamp(0.0, 1.0),
            _ => 0.0,
        }
    }

    fn burn(&self) -> f32 {
        let lit = smooth((self.age - 0.15) / 0.9);
        let out = smooth(self.end(Phase::Answered, 0.0, 0.8));
        let burst = (self.end(Phase::Missed, 0.0, 0.9) * PI).sin() * 1.1;
        lit * (0.36 + 0.55 * self.progress + 0.6 * self.kick + burst) * (1.0 - out)
    }
}


/// Pixels; `half` is half its height.
#[derive(Clone, Copy, Debug)]
struct Spot {
    at: Vec2,
    tall: f32,
}

#[derive(Clone, Debug)]
struct Stage {
    size: Vec2,
    /// Lower edge of the turn bar or allies' panel.
    top: f32,
    boss: Option<Spot>,
    /// Clockwise from top left.
    boss_quad: Option<[Vec2; 4]>,
    marked: Option<Spot>,
    /// Where the finger was, and whom it beckons.
    was: Option<Spot>,
    called: Option<Spot>,
    tied: Vec<Spot>,
    bodies: Vec<Option<Spot>>,
    bare: Option<Spot>,
    loud: Vec<Spot>,
    guarded: Vec<Spot>,
}


/// Fixed so the mesh never changes shape; [`Page::push`] drops the overflow.
const QUADS: usize = 480;

#[derive(Clone, Copy)]
struct Quad {
    p: [Vec2; 4],
    uv: Rect,
    at: Rect,
    tag: [f32; 4],
    color: [f32; 4],
}

const WHOLE: Rect = Rect { min: Vec2::ZERO, max: Vec2::ONE };
const DARK: Vec3 = Vec3::new(0.015, 0.015, 0.03);

/// Middle of the cap-height box, pixels and radians.
#[derive(Clone, Copy)]
struct Pose {
    at: Vec2,
    cap: f32,
    /// Scale over natural size.
    wide: f32,
    tall: f32,
    turn: f32,
    lean: f32,
    alpha: f32,
}

impl Pose {
    fn axes(&self) -> (Vec2, Vec2) {
        let x = Vec2::from_angle(self.turn);
        let y = x.perp() + x * self.lean;
        (x * self.cap * self.wide, y * self.cap * self.tall)
    }
}

const TALL: f32 = 1.24;

impl Stage {
    /// With allies the boss stands mid-ring and the only room is below, nearest the camera.
    fn surrounded(&self) -> bool {
        self.boss.is_some_and(|b| b.at.y > self.size.y * 0.36)
    }
}

#[derive(Default)]
struct Page {
    quads: Vec<Quad>,
}

impl Page {
    fn push(&mut self, q: Quad) {
        if self.quads.len() < QUADS {
            self.quads.push(q);
        }
    }

    fn prop(&mut self, part: Part, at: Vec2, size: Vec2, turn: f32, tag: [f32; 3], rgb: Vec3, alpha: f32) {
        if alpha <= 0.003 {
            return;
        }
        let x = Vec2::from_angle(turn);
        let (hx, hy) = (x * size.x * 0.5, x.perp() * size.y * 0.5);
        self.push(Quad {
            p: [at - hx - hy, at + hx - hy, at + hx + hy, at - hx + hy],
            uv: WHOLE,
            at: WHOLE,
            tag: [part as u8 as f32, tag[0], tag[1], tag[2]],
            color: [rgb.x, rgb.y, rgb.z, alpha],
        });
    }

    fn stroke(&mut self, a: Vec2, b: Vec2, thick: f32, light: bool, round: bool, rgb: Vec3, alpha: f32) {
        let d = b - a;
        let flags = [f32::from(u8::from(light)), f32::from(u8::from(round)), 0.0];
        self.prop(Part::Strip, (a + b) * 0.5, Vec2::new(d.length(), thick), d.to_angle(), flags, rgb, alpha);
    }

    /// `cut` is the band down the cell to draw.
    fn letter(&mut self, part: Part, cell: usize, pose: &Pose, tag: [f32; 3], rgb: Vec3, cut: (f32, f32)) {
        if pose.alpha <= 0.003 {
            return;
        }
        let (x, y) = pose.axes();
        // A cell's middle sits a little below its letter's.
        let mid = pose.at + y * (0.5 - glyphs::BASELINE);
        let (hx, h) = (x * glyphs::CELL.0 * 0.5, y * glyphs::CELL.1);
        let (a, b) = (h * (cut.0 - 0.5), h * (cut.1 - 0.5));
        let (col, line) = ((cell % glyphs::COLS) as f32, (cell / glyphs::COLS) as f32);
        let (w, t) = (1.0 / glyphs::COLS as f32, 1.0 / glyphs::ROWS as f32);
        self.push(Quad {
            p: [mid - hx + a, mid + hx + a, mid + hx + b, mid - hx + b],
            uv: Rect {
                min: Vec2::new(col * w, (line + cut.0) * t),
                max: Vec2::new((col + 1.0) * w, (line + cut.1) * t),
            },
            at: Rect { min: Vec2::new(0.0, cut.0), max: Vec2::new(1.0, cut.1) },
            tag: [part as u8 as f32, tag[0], tag[1], tag[2]],
            color: [rgb.x, rgb.y, rgb.z, pose.alpha],
        });
    }

    fn halo(&mut self, cell: usize, pose: &Pose, dark: f32) {
        let p = Pose { alpha: pose.alpha * dark, ..*pose };
        self.letter(Part::Halo, cell, &p, [0.0; 3], DARK, (0.0, 1.0));
    }

    fn face(&mut self, cell: usize, pose: &Pose, tag: [f32; 3]) {
        self.letter(Part::Face, cell, pose, tag, Vec3::ONE, (0.0, 1.0));
    }

    /// The quad is taller than its cell; the shader samples inside it.
    fn flame(&mut self, cell: usize, pose: &Pose, burn: f32, seed: f32) {
        let (x, y) = pose.axes();
        let mid = pose.at + y * (0.5 - glyphs::BASELINE);
        let (hx, h) = (x * glyphs::CELL.0 * 0.5, y * glyphs::CELL.1);
        let (a, b) = (h * -1.05, h * 0.5);
        self.push(Quad {
            p: [mid - hx + a, mid + hx + a, mid + hx + b, mid - hx + b],
            uv: WHOLE,
            at: Rect { min: Vec2::new(0.0, -0.55), max: Vec2::ONE },
            tag: [Part::Flame as u8 as f32, cell as f32, burn, seed],
            color: [1.0, 1.0, 1.0, pose.alpha],
        });
    }
}


fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

fn back(x: f32) -> f32 {
    let u = x.clamp(0.0, 1.0) - 1.0;
    1.0 + 2.7 * u * u * u + 1.7 * u * u
}

fn rand(i: usize, stream: u32) -> f32 {
    let mut h = (i as u32).wrapping_mul(0x9E37_79B9) ^ stream.wrapping_mul(0x85EB_CA6B);
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    ((h ^ (h >> 15)) >> 8) as f32 / (1u32 << 24) as f32
}

/// -1..1.
fn swing(i: usize, stream: u32) -> f32 {
    rand(i, stream) * 2.0 - 1.0
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Position after `t` seconds, in cap heights.
fn thrown(t: f32, v: Vec2, fall: f32) -> Vec2 {
    v * t + Vec2::Y * fall * t * t
}


struct Scene<'a> {
    show: &'a Show,
    stage: &'a Stage,
    /// Pixels per design pixel (800-high window).
    s: f32,
    t: f32,
    /// 0 while plain, 1 once performing.
    act: f32,
    cap: f32,
    at: Vec2,
    alpha: f32,
}

impl Scene<'_> {
    fn n(&self) -> usize {
        self.show.line.glyphs.len()
    }

    fn cell(&self, i: usize) -> usize {
        self.show.line.glyphs[i].0
    }

    fn plain(&self, i: usize) -> Pose {
        let (_, x, _) = self.show.line.glyphs[i];
        let pop = back((self.t - i as f32 * 0.012) / 0.26);
        Pose {
            at: self.at + Vec2::new(x * self.cap, 0.0),
            cap: self.cap * mix(1.7, 1.0, pop),
            wide: 1.0,
            tall: TALL,
            turn: 0.0,
            lean: 0.0,
            alpha: self.alpha * ((self.t - i as f32 * 0.012) / 0.12).clamp(0.0, 1.0),
        }
    }

    fn along(&self, i: usize) -> f32 {
        self.show.line.glyphs[i].1 / self.show.line.width + 0.5
    }

    fn half(&self) -> f32 {
        self.show.line.width * self.cap * 0.5
    }

    fn chunk(&self, i: usize) -> usize {
        match self.show.row.kind {
            k if k.is_his() || k == Kind::Haunt => (1..self.show.chunks()).filter(|&j| self.show.line.cut(j, self.show.chunks()) <= i).count(),
            _ => i * self.show.chunks() / self.n(),
        }
    }

    /// Chunks come off out of order.
    fn piece(&self, j: usize) -> Piece {
        let n = self.show.chunks();
        let order = (0..n).filter(|&k| (rand(k, 77), k) < (rand(j, 77), j)).count();
        self.show.pieces.get(order).copied().unwrap_or_default()
    }

    /// Seconds since it came off, if it is off.
    fn off(&self, j: usize) -> Option<f32> {
        let p = self.piece(j);
        p.at.filter(|_| p.off).map(|at| self.show.age - at)
    }

    /// Seconds since it dropped back, if it has.
    fn dropped(&self, j: usize) -> Option<f32> {
        let p = self.piece(j);
        p.at.filter(|_| !p.off).map(|at| self.show.age - at)
    }

    /// Steel light at the feet of whoever stands in a guard the move reads.
    fn guards(&self, page: &mut Page) {
        if self.show.over.is_some() {
            return;
        }
        for spot in &self.stage.guarded {
            let foot = spot.at + Vec2::Y * spot.tall * 1.05;
            let beat = 0.80 + 0.20 * (self.t * 3.0).sin();
            page.prop(Part::Glow, foot, Vec2::new(4.4, 1.7) * spot.tall, 0.0, [0.0; 3], Vec3::new(0.30, 0.80, 1.7), self.alpha * self.act * 0.55 * beat);
        }
    }

    fn bits(&self, page: &mut Page, count: usize, stream: u32, f: impl Fn(usize, f32) -> (Vec2, f32, Vec3, f32, bool)) {
        for k in 0..count {
            let life = 0.9 + rand(k, stream) * 0.9;
            let u = ((self.t + rand(k, stream + 1) * life) / life).fract();
            let (at, size, rgb, alpha, light) = f(k, u);
            let tag = [f32::from(u8::from(light)), 0.0, 0.0];
            page.prop(Part::Spark, at, Vec2::splat(size), 0.0, tag, rgb, alpha * self.alpha);
        }
    }
}

fn scene<'a>(show: &'a Show, stage: &'a Stage) -> Scene<'a> {
    let s = stage.size.y / 800.0;
    let (w, h) = (stage.size.x, stage.size.y);
    let t = show.age;
    let act = show.act();
    let open = (60.0 * s).min(w * 0.80 / show.line.width);
    let perch = (44.0 * s).min(w * 0.54 / show.line.width);
    let low = stage.top + 70.0 * s;
    let cap = mix(open, perch, act);
    // The hound's doubles need air between the line and the shades.
    let under = show.crowded(stage) && !show.row.kind.is_his();
    let rest = if under { 0.80 } else {
        match show.row.kind {
            Kind::Shade | Kind::Haunt | Kind::Kneel => 0.502,
            Kind::Crawl => 0.39,
            _ => 0.464,
        }
    };
    let opens = if under { 0.835 } else { 0.475 };
    let at = Vec2::new(w * 0.5, h * mix(opens, rest, act)).max(Vec2::new(0.0, low));
    let alpha = 1.0 - show.cut.map_or(0.0, |c| smooth(c / 0.35));
    Scene { show, stage, s, t, act, cap, at, alpha }
}

/// Pure, so tests need no window.
fn compose(show: &Show, stage: &Stage, page: &mut Page) {
    page.quads.clear();
    let scene = scene(show, stage);
    scene.guards(page);
    match show.row.kind {
        Kind::Thorn => thorn(&scene, page),
        Kind::Song => song(&scene, page),
        Kind::Fire => fire(&scene, page),
        Kind::Hush => hush(&scene, page),
        Kind::Grave => grave(&scene, page),
        Kind::Water => water(&scene, page),
        Kind::Shade => shade(&scene, page),
        Kind::Plate => plates(&scene, page),
        Kind::Jaw => jaws(&scene, page),
        Kind::Fold => fold(&scene, page),
        Kind::Scale => scales(&scene, page),
        Kind::Breath => breath(&scene, page),
        Kind::Signal => major::signal(&scene, page),
        Kind::Cog => major::cog(&scene, page),
        Kind::Pod => major::pod(&scene, page),
        Kind::Spore => major::spore(&scene, page),
        Kind::Feast => major::feast(&scene, page),
        Kind::Seat => major::seat(&scene, page),
        Kind::Echo => major::echo(&scene, page),
        Kind::Chase => major::chase(&scene, page),
        Kind::Chain => sorrow::chain(&scene, page),
        Kind::Wings => sorrow::wings(&scene, page),
        Kind::Haunt => burial::haunt(&scene, page),
        Kind::Burrow => burial::burrow(&scene, page),
        Kind::Eyes => gloam::eyes(&scene, page),
        Kind::Prey => gloam::prey(&scene, page),
        Kind::Kneel => congregation::kneel(&scene, page),
        Kind::Bowl => congregation::bowl(&scene, page),
        Kind::Pole => magnet::poles(&scene, page),
        Kind::Spike => magnet::spikes(&scene, page),
        Kind::Drowned => depths::drowned(&scene, page),
        Kind::Sunk => depths::sunk(&scene, page),
        Kind::Reach => scrap::reach(&scene, page),
        Kind::Duet => choir::duet(&scene, page),
        Kind::Verse => choir::verse(&scene, page),
        Kind::Passed => cinders::passed(&scene, page),
        Kind::Both => cinders::both(&scene, page),
        Kind::Under => worm::under(&scene, page),
        Kind::Cold => engine::cold(&scene, page),
        Kind::Vat => garden::vat(&scene, page),
        Kind::Seed => garden::seed(&scene, page),
        Kind::Undying => garden::undying(&scene, page),
        Kind::Dishes => table::dishes(&scene, page),
        Kind::Mimic => table::mimic(&scene, page),
        Kind::Bill => table::bill(&scene, page),
        Kind::Late => hours::late(&scene, page),
        Kind::Round => hours::round(&scene, page),
        Kind::Crawl => little::crawl(&scene, page),
        Kind::Gather => little::gather(&scene, page),
    }
    last_words(&scene, page);
}

fn last_words(c: &Scene, page: &mut Page) {
    let Some(over) = c.show.over else { return };
    let (stage, line) = (c.stage, &c.show.last);
    let alpha = smooth((over - LAST_WORDS) / 0.35) * smooth((ENDING - over) / 0.4);
    let cap = (30.0 * c.s).min(stage.size.x * 0.56 / line.width);
    let rest = match c.show.row.kind {
        k if k.is_his() => 0.39,
        _ if c.show.crowded(stage) => 0.78,
        _ => 0.462,
    };
    let at = Vec2::new(stage.size.x * 0.5, stage.size.y * rest).max(Vec2::new(0.0, stage.top + 50.0 * c.s));
    let good = c.show.phase() == Phase::Answered;
    let rgb = if good { Vec3::new(0.86, 0.95, 0.90) } else { Vec3::new(1.0, 0.70, 0.58) };
    let rise = Vec2::Y * (1.0 - smooth((over - LAST_WORDS) / 0.5)) * 10.0 * c.s;
    let pose = |x: f32| Pose {
        at: at + Vec2::new(x * cap, 0.0) + rise,
        cap,
        wide: 1.0,
        tall: TALL,
        turn: 0.0,
        lean: 0.0,
        alpha,
    };
    for (cell, x, _) in &line.glyphs {
        page.halo(*cell, &pose(*x), 0.8);
    }
    for (cell, x, _) in &line.glyphs {
        page.letter(Part::Plain, *cell, &pose(*x), [0.0; 3], rgb, (0.0, 1.0));
    }
}

fn thorn(c: &Scene, page: &mut Page) {
    beckon(c, page);
    let (show, stage, s) = (c.show, c.stage, c.s);
    let chest = |m: Spot| m.at - Vec2::Y * m.tall * 0.25;
    let hero = stage.marked.map_or(stage.size * Vec2::new(0.65, 0.66), chest);
    let hero = stage.was.map_or(hero, |was| chest(was).lerp(hero, smooth(show.swung / SWING)));
    // A teammate behind the allies' panel would have their name hidden.
    let hero = hero.max(Vec2::new(0.0, stage.top + 22.0 * s));
    // From the roomier side (below the boss there is no room). Decided off the middle, or a lone
    // hero's lunge flips it back and forth.
    let roomier = if hero.x < stage.size.x * 0.46 { 1.0 } else { -1.0 };
    // In a ring the boss is in the way, so come from the hero's side of it.
    let past = stage.boss.filter(|_| stage.surrounded()).map(|b| (hero.x - b.at.x) / stage.size.x);
    let side = match past {
        Some(d) if d.abs() < 0.25 => if d < -0.03 { -1.0 } else { 1.0 },
        _ => roomier,
    };
    let root = Vec2::new((hero.x + side * 660.0 * s).clamp(40.0 * s, stage.size.x - 40.0 * s), hero.y + if stage.surrounded() { 215.0 } else { -215.0 } * s);
    let aim = (hero - root).normalize_or(Vec2::Y);
    let turn = back((c.t - show.row.hold) / 0.55);
    let (hit, held) = (show.end(Phase::Missed, 0.0, 0.14), show.end(Phase::Answered, 0.0, 0.16));
    let gone = smooth(show.end(Phase::Missed, 0.5, 0.5)).max(smooth(show.end(Phase::Answered, 0.55, 0.5)));
    let near = 1.0 - show.left;
    let hurry = smooth((near - 0.65) / 0.35) * f32::from(u8::from(show.over.is_none()));
    let shiver = Vec2::new((c.t * 47.0).sin(), (c.t * 39.0).cos()) * 2.2 * s * hurry;
    let gap = mix(86.0, 34.0, near) * s - 60.0 * s * smooth(hit) + 74.0 * s * back(held) + 16.0 * s * show.kick;
    let tip = hero - aim * gap + shiver;
    let reach = ((hero - root).length() - 105.0 * s).clamp(250.0 * s, 560.0 * s);
    let head = 40.0 * s;
    let cap_aimed = (reach / show.line.width).min(62.0 * s);
    // Read left to right whichever way it points.
    let flip = if aim.x < -0.02 { -1.0 } else { 1.0 };
    let (along, angle) = (aim * flip, (aim * flip).to_angle());
    let middle = tip - aim * (head + reach * 0.5);
    let grown = smooth((c.t - show.row.hold - 0.05) / 0.5);

    let side = along.perp();
    let bend = |u: f32| (u * 9.0 + c.t * 0.8).sin() * 4.5 * s * (1.0 - u) + (u * PI).sin() * 4.0 * s;
    let tail = tip - aim * (head + reach + 34.0 * s);
    let spot = |u: f32| tail.lerp(tip - aim * head * 0.6, u) + side * (bend(u) + 33.0 * s * (1.0 - u * 0.62));
    let (dead, seen) = (smooth(show.end(Phase::Answered, 0.0, 0.5)), c.alpha * grown * (1.0 - gone));
    let (live, husk, barb) = match (show.row.boss, show.row.row) {
        (BRIAR_RETURNED, 2) => (Vec3::new(0.34, 0.44, 0.54), Vec3::new(0.30, 0.30, 0.34), Vec3::new(0.85, 1.05, 1.35)),
        (BRIAR_RETURNED, 3) => (Vec3::new(0.80, 0.74, 0.60), Vec3::new(0.45, 0.40, 0.34), Vec3::new(1.7, 1.6, 1.35)),
        _ => (Vec3::new(0.22, 0.32, 0.10), Vec3::new(0.36, 0.25, 0.15), Vec3::ONE),
    };
    let bark = live.lerp(husk, dead);
    for k in 0..16usize {
        let (a, b) = (k as f32 / 16.0, (k + 1) as f32 / 16.0);
        if b > grown + 0.01 {
            break;
        }
        page.stroke(spot(a), spot(b) + aim * 2.0 * s, mix(8.0, 13.0, a) * s, false, true, bark, seen);
        let out = if k.is_multiple_of(2) { -1.0 } else { 1.0 };
        let long = mix(17.0, 32.0, near) * s * (0.8 + 0.4 * rand(k, 3));
        let lean = aim.rotate(Vec2::from_angle(out * mix(1.15, 0.75, near)));
        let root = spot((a + b) * 0.5);
        page.prop(Part::Thorn, root + lean * long * 0.5, Vec2::new(long, 13.0 * s), lean.to_angle(), [out, near, dead], barb, seen);
    }
    let sharp = seen * smooth((grown - 0.8) / 0.2);
    for (turned, long, broad) in [(2.55, 44.0, 18.0), (-2.55, 44.0, 18.0)] {
        let d = aim.rotate(Vec2::from_angle(turned));
        page.prop(Part::Thorn, tip - aim * head * 0.35 + d * long * 0.5 * s, Vec2::new(long, broad) * s, d.to_angle(), [0.4 * turned.signum(), 0.4, dead], barb, sharp);
    }
    page.prop(Part::Thorn, tip - aim * head * 0.5, Vec2::new(head * 1.7, 34.0 * s), aim.to_angle(), [0.0, 1.0, dead], barb, sharp);
    let beat = 0.5 + 0.5 * (c.t * mix(4.0, 11.0, near)).sin();
    page.prop(Part::Glow, tip + aim * 12.0 * s, Vec2::splat(74.0 * s), 0.0, [0.0; 3], Vec3::new(1.5, 0.16, 0.08), sharp * (0.2 + 0.35 * beat) * (1.0 - held));

    let pose = |i: usize| {
        let flat = c.plain(i);
        let (_, x, _) = show.line.glyphs[i];
        // Big at the tail, small at the point: the line is dart-shaped.
        let u = (x / show.line.width) * flip + 0.5;
        let taper = mix(1.32, 0.74, u);
        let slid = (x + flip * 0.10 * show.line.width * (0.25 - (u - 0.5) * (u - 0.5))) * cap_aimed;
        let to = middle + along * slid;
        let drop = show.end(Phase::Answered, 0.12 + rand(i, 5) * 0.25, 0.8);
        let fall = thrown(drop, Vec2::new(swing(i, 6) * 1.5, -0.8), 5.0) * c.cap;
        Pose {
            at: flat.at.lerp(to, turn) + fall,
            cap: mix(flat.cap, cap_aimed * taper * 1.02, turn),
            turn: angle * turn + drop * swing(i, 8) * 2.0,
            alpha: flat.alpha * (1.0 - gone) * (1.0 - smooth((drop - 0.5) * 2.0)),
            ..flat
        }
    };
    for i in 0..c.n() {
        page.halo(c.cell(i), &pose(i), 0.85);
    }
    for i in 0..c.n() {
        let red = smooth(hit) * (1.0 - gone);
        page.letter(Part::Face, c.cell(i), &pose(i), [dead, red, rand(i, 9)], barb, (0.0, 1.0));
    }
    let burst = show.end(Phase::Missed, 0.05, 0.5);
    ring(page, hero, 190.0 * s, burst, Vec3::new(2.4, 0.3, 0.16));
    let ward = show.end(Phase::Answered, 0.0, 0.5);
    ring(page, tip + aim * 20.0 * s, 150.0 * s, ward, Vec3::new(0.9, 1.5, 2.2));
}

fn beckon(c: &Scene, page: &mut Page) {
    let (Some(hero), Some(boss)) = (c.stage.called, c.stage.boss) else { return };
    let (s, t) = (c.s, c.t);
    let seen = c.alpha * c.act * (1.0 - smooth(c.show.over.unwrap_or(0.0) / 0.3));
    let from = hero.at - Vec2::Y * hero.tall * 0.2;
    let to = boss.at + Vec2::Y * boss.tall * 0.15;
    let way = to - from;
    let side = way.normalize_or(Vec2::NEG_Y).perp();
    let steel = Vec3::new(0.95, 1.35, 1.9);
    for k in 0..7usize {
        let u = (t * 0.55 + k as f32 / 7.0).fract();
        let fade = seen * smooth(u / 0.12) * smooth((1.0 - u) / 0.3);
        let at = from + way * (0.10 + 0.72 * u) + side * (u * PI).sin() * 26.0 * s;
        let along = way.to_angle();
        for turned in [2.45f32, -2.45] {
            let d = Vec2::from_angle(along + turned);
            page.stroke(at, at + d * mix(26.0, 15.0, u) * s, 5.0 * s, false, true, steel, fade);
        }
    }
    let pull = (t * 1.1).fract();
    page.prop(Part::Ring, from, Vec2::splat(mix(150.0, 60.0, smooth(pull)) * s), 0.0, [0.08, 0.0, 0.0], steel, seen * (1.0 - pull) * 0.8);
}

fn ring(page: &mut Page, at: Vec2, size: f32, u: f32, rgb: Vec3) {
    if u > 0.0 && u < 1.0 {
        let open = 1.0 - (1.0 - u) * (1.0 - u);
        page.prop(Part::Ring, at, Vec2::splat(size * mix(0.3, 1.0, open)), 0.0, [mix(0.16, 0.05, u), 0.0, 0.0], rgb, (1.0 - u) * 0.55);
    }
}

fn song(c: &Scene, page: &mut Page) {
    const TUNE: [f32; 8] = [0.0, 1.0, 3.0, 2.0, 4.0, 3.0, 1.0, 2.0];
    let (show, cap, act) = (c.show, c.cap, c.act);
    let (good, bad) = (show.end(Phase::Answered, 0.0, 0.9), show.end(Phase::Missed, 0.0, 1.1));
    let swell = smooth(bad * 1.4);
    let fade = smooth((good.max(bad) - 0.7) / 0.3);
    let hurt = show.progress.max(good);
    let left = c.at.x - c.half() - 1.7 * cap;
    let right = c.at.x + c.half() + 0.7 * cap;
    let gap = 0.33 * cap * (1.0 + 0.35 * swell);
    let floor = c.at.y + 0.72 * cap;
    let drift = |x: f32| ((x / cap) * 0.55 - c.t * 1.7).sin() * cap * (0.07 + 0.16 * swell);
    let seen = c.alpha * act * (1.0 - fade);

    for k in 0..5 {
        for seg in 0..12 {
            let (a, b) = (seg as f32 / 12.0, (seg + 1) as f32 / 12.0);
            let y = |u: f32| {
                let x = mix(left, right, u);
                let slack = (u * PI).sin() * hurt * cap * (0.12 + 0.11 * k as f32) * swing(k, 12).abs();
                let snap = smooth(good * 1.6) * (0.5 - (u - 0.5).abs()) * cap * (3.0 + 1.5 * swing(k, 13));
                Vec2::new(x, floor - k as f32 * gap + drift(x) + slack + snap)
            };
            let reached = smooth((act - a * 0.6) / 0.4);
            let rgb = Vec3::new(0.80, 0.78, 0.92).lerp(Vec3::new(1.5, 1.15, 0.5), swell);
            page.stroke(y(a), y(b), 2.3 * c.s, false, false, rgb, seen * reached * 0.62);
        }
    }
    let clef = Pose {
        at: Vec2::new(left + 0.62 * cap, floor - 1.85 * gap + drift(left)),
        cap: gap * 3.1,
        wide: 1.0,
        tall: 1.0,
        turn: -hurt * 0.25,
        lean: 0.0,
        alpha: seen,
    };
    page.halo(glyphs::CLEF, &clef, 0.6);
    page.face(glyphs::CLEF, &clef, [swell, hurt * 0.6, 0.0]);

    let sung = 1.0 - show.left;
    let n = c.n();
    let pose = |i: usize| {
        let flat = c.plain(i);
        let beat = c.t * 1.75 - i as f32 * 0.21 + 40.0;
        let (step, u) = (beat.floor() as usize, beat.fract());
        let pitch = |k: usize| TUNE[(k + i * 3) % 8] * gap * 0.42;
        let hop = (u * PI).sin() * cap * mix(0.42, 0.75, swell);
        let rest = floor - 0.62 * cap - 0.02 * cap;
        let on = rest - mix(pitch(step), pitch(step + 1), u) - hop + drift(flat.at.x);
        let rank = rand(i, 21) * 0.8;
        let slip = smooth((hurt - rank) / 0.2);
        let gone = show.end(Phase::Answered, rand(i, 22) * 0.3, 0.75);
        let y = mix(on, floor + 0.55 * cap + 0.12 * cap * swing(i, 23), slip);
        let squash = 1.0 - 0.16 * (1.0 - (u * PI).sin()).powi(4) * (1.0 - slip);
        Pose {
            at: Vec2::new(flat.at.x + swing(i, 24) * 0.2 * cap * slip, mix(flat.at.y, y, act)) + thrown(gone, Vec2::new(swing(i, 25), 0.3), 4.5) * cap,
            cap: flat.cap * (1.0 + 0.30 * swell),
            tall: flat.tall * mix(1.0, squash, act),
            turn: act * (mix((u * PI * 2.0).sin() * 0.10, swing(i, 26) * 1.15, slip) + gone * swing(i, 27) * 2.5),
            alpha: flat.alpha * (1.0 - fade),
            ..flat
        }
    };
    for i in 0..n {
        page.halo(c.cell(i), &pose(i), 0.85);
    }
    for i in 0..n {
        let slip = smooth((hurt - rand(i, 21) * 0.8) / 0.2);
        let lit = act * smooth((sung * 1.06 - c.along(i)) / 0.06).max(swell) * (1.0 - slip);
        page.face(c.cell(i), &pose(i), [lit, slip, 0.0]);
    }
    let count = if swell > 0.0 { 12 } else { 5 };
    for k in 0..count {
        let life = 1.7;
        let u = ((c.t + rand(k, 31) * life) / life).fract();
        let x = mix(left + cap, right, if swell > 0.0 { rand(k, 32) } else { sung.clamp(0.04, 0.96) }) + swing(k, 33) * cap * 0.6;
        let at = Vec2::new(x + (u * 5.0 + k as f32).sin() * 0.3 * cap, floor - 5.0 * gap - u * 1.9 * cap);
        page.prop(Part::Note, at, Vec2::splat(0.62 * cap), (u * 4.0).sin() * 0.25, [0.0; 3], Vec3::new(1.9, 1.4, 0.55), seen * (u * PI).sin() * (1.0 - hurt * 0.9));
    }
    taken(c, page, seen);
    ring(page, c.at, 900.0 * c.s, bad, Vec3::new(1.4, 1.05, 0.45));
    ring(page, c.at, 640.0 * c.s, show.end(Phase::Missed, 0.18, 0.8), Vec3::new(1.4, 1.05, 0.45));
}

/// The hero the song has: notes go round and round them on a thread of the stave.
fn taken(c: &Scene, page: &mut Page, seen: f32) {
    let Some(m) = c.stage.marked else { return };
    let at = m.at.max(Vec2::new(0.0, c.stage.top + 22.0 * c.s));
    let tall = m.tall;
    let loose = smooth(c.show.end(Phase::Answered, 0.0, 0.35));
    let beat = 0.5 + 0.5 * (c.t * 2.6).sin();
    let gold = Vec3::new(1.9, 1.4, 0.55);
    page.prop(Part::Glow, at, Vec2::new(3.4, 4.4) * tall, 0.0, [0.0; 3], Vec3::new(1.05, 0.45, 1.5), seen * (0.26 + 0.16 * beat) * (1.0 - loose));
    let round = |a: f32| {
        let wide = tall * (1.45 + 1.6 * loose);
        at + Vec2::new(a.cos() * wide, a.sin() * wide * 0.36 + tall * 0.12 * (a * 2.0 + c.t).sin())
    };
    for k in 0..20 {
        let (a, b) = (k as f32 / 20.0 * 2.0 * PI, (k + 1) as f32 / 20.0 * 2.0 * PI);
        for drop in [-0.16, 0.16] {
            let off = Vec2::Y * drop * tall;
            page.stroke(round(a) + off, round(b) + off, 2.6 * c.s, true, false, gold, seen * (0.62 + 0.30 * a.sin()) * (1.0 - loose));
        }
    }
    for k in 0..5 {
        let a = c.t * 1.5 + k as f32 / 5.0 * 2.0 * PI;
        let near = 0.65 + 0.35 * a.sin();
        page.prop(Part::Note, round(a) - Vec2::Y * 0.2 * tall, Vec2::splat(0.75 * tall * near.max(0.45)), (a * 1.3).sin() * 0.3, [0.0; 3], gold, seen * near * (1.0 - loose));
    }
    ring(page, at, 300.0 * c.s, c.show.end(Phase::Answered, 0.0, 0.5), Vec3::new(1.4, 1.05, 1.6));
}

fn fire(c: &Scene, page: &mut Page) {
    let (show, cap) = (c.show, c.cap);
    let (good, bad) = (show.end(Phase::Answered, 0.0, 1.0), show.end(Phase::Missed, 0.0, 0.9));
    let burn = show.burn();
    if let Some(p) = c.stage.boss_quad {
        let alpha = c.alpha * smooth((c.t - 0.2) / 0.6) * (1.0 - smooth(good * 1.2)) * (1.0 - smooth((bad - 0.6) / 0.4));
        page.push(Quad { p, uv: WHOLE, at: WHOLE, tag: [Part::Body as u8 as f32, 0.0, 0.0, 0.0], color: [1.0, 1.0, 1.0, alpha] });
    }
    let front = (1.0 - show.left).max(smooth(good * 2.0) * 1.2);
    let n = c.n();
    let pose = |i: usize| {
        let flat = c.plain(i);
        let shiver = Vec2::new((c.t * 23.0 + i as f32 * 2.1).sin(), (c.t * 19.0 + i as f32).cos()) * cap * 0.05 * (show.kick + 0.12);
        let crumble = show.end(Phase::Answered, 0.25 + c.along(i) * 0.35, 0.55);
        let blown = smooth(bad) * Vec2::new((c.along(i) - 0.5) * 5.0, swing(i, 41) * 1.6 + 0.6) * cap;
        Pose {
            at: flat.at + shiver * c.act + blown + Vec2::Y * crumble * crumble * 1.2 * cap,
            cap: flat.cap * (1.0 + 0.05 * show.kick + 0.7 * smooth(bad)),
            tall: flat.tall * (1.0 - 0.55 * crumble),
            turn: smooth(bad) * swing(i, 42) * 0.7,
            alpha: flat.alpha * (1.0 - smooth(crumble)) * (1.0 - smooth((bad - 0.35) / 0.65)),
            ..flat
        }
    };
    let char_of = |i: usize| c.act * smooth((front * 1.1 - c.along(i)) / 0.1) * (1.0 - smooth(bad * 3.0));
    for i in 0..n {
        page.halo(c.cell(i), &pose(i), 0.9);
    }
    // Flames behind as well as on the letters, so the word stays readable.
    for i in 0..n {
        let hot = burn * mix(1.0, 0.55, char_of(i)) + smooth(bad);
        page.flame(c.cell(i), &pose(i), hot.min(1.2), rand(i, 43) * 9.0);
    }
    for i in 0..n {
        page.face(c.cell(i), &pose(i), [char_of(i).max(1.0 - smooth(c.t / 0.5) * 1.0).min(1.0) * c.act, 0.0, rand(i, 44) * 9.0]);
    }
    let count = 14 + (18.0 * (show.kick + smooth(bad))) as usize;
    c.bits(page, count, 45, |k, u| {
        let from = if k.is_multiple_of(3) { c.stage.boss.map_or(c.at, |b| b.at) } else { c.at };
        let spread = if k.is_multiple_of(3) { 70.0 * c.s } else { c.half() };
        let at = from + Vec2::new(swing(k, 46) * spread + (u * 7.0 + k as f32).sin() * 0.25 * cap, -u * 2.6 * cap);
        let ash = smooth(good * 2.0);
        let rgb = Vec3::new(3.0, 1.0, 0.2).lerp(Vec3::new(0.22, 0.20, 0.20), ash);
        (at, cap * mix(0.20, 0.07, u) * (1.0 + ash), rgb, (1.0 - u) * burn.max(ash).min(1.0) * (1.0 - good) * (1.0 - bad), ash < 0.5)
    });
    ring(page, c.stage.boss.map_or(c.at, |b| b.at), 1100.0 * c.s, bad, Vec3::new(3.0, 1.0, 0.25));
}

fn hush(c: &Scene, page: &mut Page) {
    let (show, cap) = (c.show, c.cap);
    let (good, bad) = (show.end(Phase::Answered, 0.0, 0.9), show.end(Phase::Missed, 0.0, 0.18));
    let shut = show.end(Phase::Missed, 0.45, 0.35);
    let drop = smooth((c.t - show.row.hold) / 1.0);
    let quiver = Vec2::new((c.t * 41.0).sin(), (c.t * 33.0).cos()) * 0.07 * cap * show.kick;
    // Fraction of letter height covered, from the top.
    let under = drop * mix(0.60, 0.80, 1.0 - show.left) - 0.42 * (show.kick * PI * 0.5).sin() * drop;
    let under = mix(under, 1.55, smooth(bad)) - 2.6 * smooth(good);
    let (top, tall) = (c.at.y - 0.5 * TALL * cap, TALL * cap);
    let hem = top - 0.35 * cap + under * (tall + 0.35 * cap);
    let n = c.n();
    let pose = |i: usize| {
        let flat = c.plain(i);
        Pose {
            at: flat.at + quiver * swing(i, 51) + Vec2::Y * smooth(shut) * 0.4 * cap,
            tall: flat.tall * (1.0 - smooth(shut)),
            alpha: flat.alpha * (1.0 - smooth((good - 0.65) / 0.35)) * (1.0 - smooth(bad)),
            ..flat
        }
    };
    for i in 0..n {
        page.halo(c.cell(i), &pose(i), 0.85);
    }
    for i in 0..n {
        let bright = (show.kick * 0.9).max((good * PI).sin() * 0.7);
        page.face(c.cell(i), &pose(i), [bright, 0.0, 0.0]);
    }
    let deep = 2.1 * cap;
    let veil = c.alpha * smooth(drop * 5.0) * (1.0 - smooth((good - 0.3) / 0.5)) * (1.0 - smooth(shut));
    let wide = 2.0 * c.half() + 2.2 * cap;
    let at = Vec2::new(c.at.x, hem - deep * 0.5 * (1.0 - smooth(shut) * 0.8)) + quiver;
    page.prop(Part::Cover, at, Vec2::new(wide, deep * (1.0 - smooth(shut) * 0.9)), 0.0, [0.0; 3], Vec3::ONE, veil);
    if show.kick > 0.0 && show.over.is_none() {
        for k in 0..10 {
            let x = c.at.x + (k as f32 / 9.0 - 0.5) * wide * 0.92;
            let u = 1.0 - show.kick;
            let d = Vec2::new(swing(k, 52) * 0.5, 1.0).normalize();
            let a = Vec2::new(x, hem) + d * cap * (0.15 + 0.7 * u);
            page.stroke(a, a + d * cap * 0.42 * show.kick, 3.0 * c.s, true, false, Vec3::new(1.6, 1.4, 2.4), show.kick);
        }
    }
    ring(page, c.at, 880.0 * c.s, show.end(Phase::Missed, 0.12, 0.6), Vec3::new(0.9, 0.7, 1.9));
}

fn grave(c: &Scene, page: &mut Page) {
    /// Middle of a letter's height, down its cell.
    const MIDDLE: f32 = 0.5 + (glyphs::BASELINE - 0.5) / glyphs::CELL.1;
    let (show, cap) = (c.show, c.cap);
    let (good, bad) = (show.end(Phase::Answered, 0.0, 0.13), show.end(Phase::Missed, 0.0, 0.8));
    let grind = (c.t * 31.0).sin() * 0.02 * cap * c.act * f32::from(u8::from(c.t < 2.6));
    let part = c.act * mix(0.34, 1.05, 1.0 - show.left);
    let gap = (part * (1.0 - good * good) + 1.7 * smooth(bad) + 0.10 * show.kick) * cap + grind;
    let fall = |i: usize, half: usize| show.end(Phase::Answered, 0.16 + 0.35 * rand(i * 2 + half, 61), 0.65);
    let fade = smooth((bad - 0.55) / 0.45);
    let jolt = Vec2::new((c.t * 60.0).sin(), 0.0) * 0.08 * cap * (show.kick * 0.6 + (good * PI).sin());
    let pose = |i: usize, half: usize| {
        let flat = c.plain(i);
        let up = if half == 0 { -1.0 } else { 1.0 };
        let f = fall(i, half);
        let slide = if half == 0 { gap * 0.16 } else { 0.0 };
        Pose {
            at: flat.at + Vec2::new(slide, up * gap * 0.5) + jolt + thrown(f, Vec2::new(swing(i, 62) * 1.2, -0.3), 5.0) * cap,
            turn: f * swing(i * 2 + half, 63) * 2.4,
            alpha: flat.alpha * (1.0 - fade) * (1.0 - smooth((f - 0.55) / 0.45)),
            ..flat
        }
    };
    let bands = [(0.0, MIDDLE), (MIDDLE, 1.0)];
    if gap > 0.03 * cap {
        let size = Vec2::new(2.0 * c.half() + 1.5 * cap, gap + 0.34 * cap);
        page.prop(Part::Dark, c.at + Vec2::X * gap * 0.08, size, 0.0, [0.35 + 0.65 * (1.0 - show.left) + smooth(bad), 0.0, 0.0], Vec3::ONE, c.alpha * smooth(gap / (0.2 * cap)) * (1.0 - fade) * (1.0 - good));
    }
    for (half, band) in bands.into_iter().enumerate() {
        for i in 0..c.n() {
            let p = pose(i, half);
            let dim = Pose { alpha: p.alpha * 0.8, ..p };
            page.letter(Part::Halo, c.cell(i), &dim, [0.0; 3], DARK, band);
        }
    }
    let crack = show.progress.max(good);
    for (half, band) in bands.into_iter().enumerate() {
        for i in 0..c.n() {
            page.letter(Part::Face, c.cell(i), &pose(i, half), [crack, 0.0, rand(i, 64)], Vec3::ONE, band);
        }
    }
    let dusty = c.act * (1.0 - good) * (0.35 + 0.65 * f32::from(u8::from(c.t < 3.0)) + show.kick).min(1.0);
    c.bits(page, 16, 65, |k, u| {
        let at = c.at + Vec2::new(swing(k, 66) * c.half(), -gap * 0.5 + u * u * (gap + 0.9 * cap));
        (at, cap * 0.13 * (1.0 - u * 0.5), Vec3::new(0.50, 0.50, 0.52), dusty * (1.0 - u) * (1.0 - fade), false)
    });
    if let Some(Some(stone)) = c.stage.bodies.first() {
        let up = 1.0 - smooth((c.t - 0.3) / 1.6);
        c.bits(page, 14, 67, |k, u| {
            let foot = stone.at + Vec2::Y * stone.tall * 0.9;
            let at = foot + Vec2::new(swing(k, 68) * stone.tall * (0.7 + 0.5 * u), -(u * PI).sin() * stone.tall * (0.3 + 0.5 * rand(k, 69)));
            (at, 17.0 * c.s * (1.0 - 0.4 * u), Vec3::new(0.30, 0.22, 0.16), up * (1.0 - u) * smooth(c.t * 4.0), false)
        });
    }
    if bad > 0.0 {
        for k in 0..12 {
            let u = (bad * 1.3 - rand(k, 71) * 0.3).clamp(0.0, 1.0);
            let x = c.at.x + swing(k, 72) * c.half() + (u * 6.0 + k as f32).sin() * 0.5 * cap;
            let at = Vec2::new(x, c.at.y - u * 3.4 * cap);
            page.prop(Part::Glow, at, Vec2::new(0.9, 1.9) * cap, 0.0, [0.0; 3], Vec3::new(0.30, 1.7, 1.15), (u * PI).sin() * 0.8);
        }
    }
}

fn water_level(c: &Scene) -> f32 {
    let show = c.show;
    let (good, bad) = (show.end(Phase::Answered, 0.0, 0.8), show.end(Phase::Missed, 0.0, 0.55));
    let (floor, crest) = (c.at.y + 1.05 * c.cap, c.at.y - 0.95 * c.cap);
    let risen = c.act * (1.0 - show.left) * (1.0 - 0.72 * show.progress) - 0.10 * show.kick;
    mix(floor, crest, risen * (1.0 - smooth(good)) - 0.25 * smooth(good) + 1.1 * smooth(bad))
}

fn water(c: &Scene, page: &mut Page) {
    let (show, cap) = (c.show, c.cap);
    let level = water_level(c);
    let (good, bad) = (show.end(Phase::Answered, 0.0, 1.0), show.end(Phase::Missed, 0.0, 1.0));
    let fade = smooth((good.max(bad) - 0.65) / 0.35);
    let pose = |i: usize| {
        let flat = c.plain(i);
        let sunk = smooth((flat.at.y - level) / (0.6 * cap));
        let sway = Vec2::new((c.t * 1.9 + i as f32 * 0.8).sin() * 0.07, (c.t * 1.4 + i as f32 * 1.3).cos() * 0.05) * cap * sunk;
        let swept = smooth((bad * 1.7 - c.along(i) * 0.7).clamp(0.0, 1.0));
        Pose {
            at: flat.at + sway + swept * Vec2::new(3.2, 0.9 + 0.8 * swing(i, 81)) * cap,
            turn: sunk * (c.t * 1.6 + i as f32).sin() * 0.05 + swept * (1.0 + swing(i, 82)),
            alpha: flat.alpha * (1.0 - fade) * (1.0 - smooth((swept - 0.6) / 0.4)),
            ..flat
        }
    };
    for i in 0..c.n() {
        page.halo(c.cell(i), &pose(i), 0.85);
    }
    for i in 0..c.n() {
        page.face(c.cell(i), &pose(i), [0.0; 3]);
    }
    let foot = c.at.y + 1.75 * cap;
    let head = level.min(c.at.y) - 0.5 * cap;
    let size = Vec2::new(2.0 * c.half() + (3.6 + 9.0 * smooth(bad)) * cap, foot - head);
    let wet = c.alpha * smooth((c.t - show.row.hold) / 0.5) * (1.0 - smooth((good - 0.5) / 0.4)) * (1.0 - fade);
    page.prop(Part::Pool, Vec2::new(c.at.x, (foot + head) * 0.5), size, 0.0, [smooth(bad * 3.0) + 0.5 * show.kick, 0.0, 0.0], Vec3::ONE, wet);
    for k in 0..18 {
        let life = 1.3 + rand(k, 83);
        let u = ((c.t + rand(k, 84) * life) / life).fract();
        let x = c.at.x + swing(k, 85) * c.half() + (u * 9.0 + k as f32).sin() * 0.09 * cap;
        let y = mix(foot - 0.45 * cap, level + 0.05 * cap, u);
        let deep = smooth((foot - 0.5 * cap - level) / (0.5 * cap));
        let size = cap * mix(0.10, 0.30, rand(k, 86)) * (0.6 + 0.4 * u);
        page.prop(Part::Bubble, Vec2::new(x, y), Vec2::splat(size), 0.0, [0.0; 3], Vec3::ONE, wet * deep * smooth(u * 8.0) * smooth((1.0 - u) * 12.0));
    }
    for k in 0..14 {
        if good > 0.0 {
            let u = (good * 1.4 - rand(k, 87) * 0.4).clamp(0.0, 1.0);
            let at = c.at + Vec2::new(swing(k, 88) * c.half(), 0.3 * cap + u * u * 2.2 * cap);
            page.prop(Part::Tear, at, Vec2::new(0.16, 0.30) * cap, 0.0, [0.0; 3], Vec3::ONE, (u * PI).sin());
        } else if bad > 0.0 {
            let u = (bad * 1.5 - rand(k, 87) * 0.5).clamp(0.0, 1.0);
            let at = Vec2::new(c.at.x + swing(k, 88) * c.half(), level) + thrown(u, Vec2::new(1.5 + swing(k, 89) * 2.0, -3.6), 4.2) * cap;
            page.prop(Part::Spark, at, Vec2::splat(0.26 * cap), 0.0, [0.4, 0.0, 0.0], Vec3::new(0.85, 1.1, 1.1), (u * PI).sin());
        }
    }
}

fn shade(c: &Scene, page: &mut Page) {
    let (show, cap) = (c.show, c.cap);
    let (good, bad) = (show.end(Phase::Answered, 0.0, 0.9), show.end(Phase::Missed, 0.0, 0.9));
    let fade = smooth((good.max(bad) - 0.6) / 0.4);
    let n = c.n();
    let side = |i: usize| usize::from(c.along(i) >= 0.5);
    let freed = |k: usize| smooth((show.progress - (k as f32 * 0.5 + 0.30)) / 0.2).max(smooth(good * 3.0));
    let torn = |i: usize| smooth((c.t - show.row.hold - 0.45 * rand(i, 161)) / 0.45) * (1.0 - freed(side(i)));
    let pose = |i: usize| {
        let flat = c.plain(i);
        Pose {
            at: flat.at + Vec2::Y * (c.t * 1.3 + i as f32 * 0.5).sin() * 0.03 * cap * c.act,
            cap: flat.cap * (1.0 + 0.10 * (good * PI).sin() - 0.18 * smooth(bad)),
            alpha: flat.alpha * (1.0 - fade),
            ..flat
        }
    };
    // Highest under the shade itself, so the row comes to a point there.
    let ghost = |i: usize| {
        let (from, k) = (pose(i), side(i));
        let out = [-1.0, 1.0][k];
        // At the shade's feet, clear of its health ring.
        let to = c.stage.bodies.get(k).copied().flatten().map_or(c.at + Vec2::new(out * 330.0, -80.0) * c.s, |b| b.at + Vec2::Y * (b.tall * 0.5 + 66.0 * c.s));
        let near = 1.0 - ((from.at.x - to.x).abs() / (0.62 * c.half())).min(1.0);
        let lift = (from.at.y - to.y).clamp(1.5 * cap, 2.6 * cap);
        let tug = 0.05 * (c.t * 5.0 + i as f32 * 1.9).sin() * (0.5 + 0.5 * (c.t * 1.3 + i as f32).sin());
        let u = (torn(i) * (1.0 - smooth(bad * 2.0)) * (1.0 + tug)).max(0.0);
        let rise = mix(1.22 * cap, lift, smooth(near));
        let lean = ((to.x - from.at.x) / (3.0 * cap)).clamp(-1.0, 1.0);
        Pose {
            at: from.at + Vec2::new((to.x - from.at.x) * 0.24, -rise) * u,
            cap: from.cap * (1.0 - 0.30 * u),
            turn: lean * 0.30 * u,
            alpha: from.alpha * smooth(torn(i) * 4.0),
            ..from
        }
    };
    for i in 0..n {
        page.halo(c.cell(i), &pose(i), 0.85);
    }
    for i in 0..n {
        let hollow = smooth(torn(i) * 2.0) * (1.0 - smooth(bad * 2.0));
        page.face(c.cell(i), &pose(i), [hollow, smooth(bad * 2.0), 0.0]);
    }
    for i in 0..n {
        let (a, b) = (pose(i), ghost(i));
        for x in [-0.17, 0.15] {
            let foot = a.at + Vec2::new(x * cap, -0.30 * cap);
            let hem = b.at + Vec2::new(x * 0.8 * b.cap, 0.36 * b.cap);
            page.stroke(foot, hem, 2.6 * c.s, false, false, Vec3::new(0.62, 0.32, 1.35), b.alpha * 0.8 * (1.0 - smooth(bad * 2.0)));
        }
    }
    for i in 0..n {
        page.letter(Part::Ghost, c.cell(i), &ghost(i), [torn(i) * (1.0 - smooth(bad * 2.0)), rand(i, 162), 0.0], Vec3::ONE, (0.0, 1.0));
    }
    ring(page, c.at, 760.0 * c.s, good, Vec3::new(1.1, 0.9, 1.8));
}

const BLOWS_AT: f32 = 0.60;

fn plates(c: &Scene, page: &mut Page) {
    let (show, cap) = (c.show, c.cap);
    let count = show.chunks();
    let (good, bad) = (show.end(Phase::Answered, 0.0, 1.0), show.end(Phase::Missed, BLOWS_AT, 0.45));
    let slam = show.lost().map_or(0.0, |t| smooth(t / 0.11));
    let hot = show.lost().map_or(0.0, |t| smooth((t - 0.06) / 0.14));
    let fade = smooth((good - 0.65) / 0.35);
    let squeeze = 1.0 - 0.07 * (1.0 - show.left) * c.act + 0.10 * back(good * 3.0);
    let late = smooth((0.3 - show.left) / 0.3) * f32::from(u8::from(show.over.is_none()));
    let rattle = |j: usize| {
        let a = (show.kick * 0.09 + late * 0.03 + hot * (1.0 - bad) * 0.045) * cap;
        Vec2::new((c.t * 57.0 + j as f32 * 2.0).sin(), (c.t * 49.0 + j as f32 * 3.0).cos()) * a
    };
    let shut = |j: usize| {
        let start = show.row.hold + 0.42 * j as f32 / (count - 1) as f32;
        smooth(((c.t - start) / 0.13).clamp(0.0, 1.0))
    };
    let raised = |j: usize| {
        let (sway, k) = ((c.t * 7.0 + j as f32 * 1.9).sin(), if j.is_multiple_of(2) { 1.0 } else { -1.0 });
        (Vec2::new(0.0, -1.62 + 0.05 * sway) * cap, k * 0.10 + 0.02 * sway)
    };
    let flight = |j: usize| -> (Vec2, f32, f32) {
        let up = if j.is_multiple_of(2) { -1.0 } else { 1.0 };
        let away = Vec2::new(0.0, up * 3.2) * cap * (1.0 - shut(j));
        let (lift, tilt) = raised(j);
        match c.off(j) {
            _ if bad > 0.0 => {
                let d = (j as f32 / (count - 1) as f32 - 0.5) * 2.0;
                (Vec2::new(d * 6.5, swing(j, 91) * 2.6) * bad * cap, bad * swing(j, 92) * 1.6, 1.0 - smooth((bad - 0.35) / 0.65))
            }
            Some(_) if slam > 0.0 => (lift * (1.0 - slam), tilt * (1.0 - slam), 1.0),
            None => {
                let high = c.dropped(j).map_or(0.0, |t| 1.0 - smooth(t / 0.10));
                (away + lift * high, tilt * high, 1.0)
            }
            Some(t) => {
                let gone = show.over.unwrap_or(0.0).min(t);
                let high = back((t - gone) / 0.22);
                let v = Vec2::new(swing(j, 91) * 2.4, -2.3 - rand(j, 93));
                (away + lift * high + thrown(gone, v, 7.5) * cap, tilt * high + gone * swing(j, 92) * 4.5, 1.0 - smooth((gone - 0.55) / 0.4))
            }
        }
    };
    let bare = |j: usize| c.off(j).is_some() && slam == 0.0;
    let base = |i: usize| {
        let flat = c.plain(i);
        Pose { at: Vec2::new(c.at.x + (flat.at.x - c.at.x) * squeeze, flat.at.y), wide: squeeze, alpha: flat.alpha * (1.0 - fade), ..flat }
    };
    if good > 0.0 {
        let size = Vec2::new(2.5 * c.half(), 4.2 * cap);
        page.prop(Part::Glow, c.at, size, 0.0, [0.0; 3], Vec3::new(1.9, 0.75, 0.20), 0.5 * smooth(good * 5.0) * (1.0 - fade));
    }
    for i in 0..c.n() {
        page.halo(c.cell(i), &base(i), 0.85 * (1.0 - slam));
    }
    for i in 0..c.n() {
        let j = c.chunk(i);
        if bare(j) || shut(j) < 1.0 {
            let cold = 1.0 - c.act * f32::from(u8::from(bare(j)));
            page.face(c.cell(i), &base(i), [cold, 0.0, rand(i, 94)]);
        }
    }
    // Shut plates first, so a loose one passes in front.
    let mut order: Vec<usize> = (0..count).collect();
    order.sort_by_key(|&j| bare(j));
    for j in order {
        let on: Vec<usize> = (0..c.n()).filter(|&i| c.chunk(i) == j).collect();
        let (Some(&a), Some(&b)) = (on.first(), on.last()) else { continue };
        let edge = |i: usize, out: f32| {
            let near = (i as i32 + out as i32).clamp(0, c.n() as i32 - 1) as usize;
            let own = base(i).at.x + out * (show.line.glyphs[i].2 * 0.5 + 0.10) * cap * squeeze;
            if near == i { own + out * 0.16 * cap } else { (base(i).at.x + out * show.line.glyphs[i].2 * 0.5 * cap * squeeze + base(near).at.x - out * show.line.glyphs[near].2 * 0.5 * cap * squeeze) * 0.5 }
        };
        let (x0, x1) = (edge(a, -1.0), edge(b, 1.0));
        let (shift, turn, solid) = flight(j);
        let shift = shift + rattle(j);
        let middle = Vec2::new((x0 + x1) * 0.5, c.at.y);
        let size = Vec2::new(x1 - x0 + 0.03 * cap, 2.05 * cap);
        let seen = c.alpha * solid * smooth((c.t - show.row.hold) / 0.05) * (1.0 - fade);
        let flash = (1.0 - smooth((c.t - show.row.hold - 0.42 * j as f32 / (count - 1) as f32 - 0.12) / 0.2)) * f32::from(u8::from(shut(j) >= 1.0));
        let flash = flash.max(c.dropped(j).map_or(0.0, |t| smooth(t / 0.10) * (1.0 - smooth((t - 0.10) / 0.3))));
        let struck = Vec3::splat(flash.max(show.kick * 0.35).max((slam * PI).sin()) * 0.55);
        let glow = Vec3::new(0.80, 0.035, 0.005) * hot * (0.85 + 0.15 * (c.t * 26.0 + j as f32).sin());
        page.prop(Part::Plate, middle + shift, size, turn, [size.x / cap, size.y / cap, rand(j, 95)], struck + glow, seen);
        // A lifted plate leaves its letters on the hide under it.
        let worn = 1.0 - c.off(j).filter(|_| slam == 0.0).map_or(0.0, |t| smooth(t / 0.15));
        if shut(j) >= 1.0 && worn > 0.0 {
            for i in on {
                let from = base(i);
                let arm = (from.at - middle).rotate(Vec2::from_angle(turn));
                page.face(c.cell(i), &Pose { at: middle + shift + arm, turn, alpha: seen * worn * from.alpha, ..from }, [1.0, hot, rand(i, 94)]);
            }
        }
    }
    let sparks = show.kick.max(hot * (1.0 - bad));
    if sparks > 0.0 {
        c.bits(page, 12, 96, |k, u| {
            let at = c.at + Vec2::new(swing(k, 97) * c.half(), swing(k, 98) * cap) + thrown(u, Vec2::new(swing(k, 99) * 3.0, -1.5), 3.0) * cap;
            (at, 0.17 * cap * (1.0 - u), Vec3::new(3.0, 1.7, 0.5), sparks * (1.0 - u), true)
        });
    }
    ring(page, c.at, 1000.0 * c.s, bad, Vec3::new(2.6, 0.35, 0.12));
}

/// With allies the held hero may be hidden behind their panel, so the mouth opens in clear
/// ground round a likeness of them and the hero wears a ring of teeth.
fn jaws(c: &Scene, page: &mut Page) {
    let (show, stage) = (c.show, c.stage);
    let among = show.others > 0;
    // The catch is drawn smaller with four parties.
    let s = c.s * if show.others >= 3 { 1.0 } else if among { 0.82 } else { stage.marked.map_or(1.0, |m| (m.tall / (60.0 * c.s)).clamp(0.6, 1.0)) };
    let (good, bad) = (show.end(Phase::Answered, 0.0, 0.35), show.end(Phase::Missed, 0.0, 0.09));
    let gone = smooth(show.end(Phase::Answered, 0.45, 0.55)).max(smooth(show.end(Phase::Missed, 0.55, 0.45)));
    let hero = match stage.marked {
        // With four parties the camera is far enough back to leave room below; with fewer, the right
        // side is empty.
        _ if show.others >= 3 => Vec2::new(stage.size.x * 0.5 + 95.0 * s, stage.size.y * 0.82),
        _ if among => Vec2::new(stage.size.x * 0.5 + 625.0 * s, stage.size.y * 0.515),
        Some(m) => m.at - Vec2::Y * m.tall * 0.62,
        None => stage.size * Vec2::new(0.6, 0.62),
    };
    // Hinge toward the arena's middle, so the mouth is what reaches out.
    let away = if hero.x > stage.size.x * 0.5 { -1.0 } else { 1.0 };
    let hinge = hero + Vec2::new(away * 232.0, if among { -8.0 } else { -46.0 }) * s;
    let aim = (hero - hinge).normalize_or(Vec2::X);
    let bite = ((1.0 - show.left) * (1.0 - 0.75 * show.braced)).clamp(0.0, 1.0);
    let open = mix(0.50, 0.16, bite) + show.braced * (0.14 + 0.34 * show.progress) + 0.12 * show.kick;
    let open = mix(mix(open, if among { 0.80 } else { 1.15 }, back(good)), 0.035, smooth(bad));
    let snap = back((c.t - show.row.hold) / 0.35);
    let open = mix(1.2, open, snap);
    let shake = Vec2::new((c.t * 53.0).sin(), (c.t * 44.0).cos()) * 3.0 * s * (show.kick + 0.6 * smooth((bite - 0.6) / 0.4) + (show.end(Phase::Missed, 0.05, 0.3) * PI).sin());
    let hinge = hinge + shake;

    // Broken at the second space.
    let (n, line) = (c.n(), &show.line);
    let space = |i: &usize| (line.glyphs[*i].1 - line.glyphs[*i].2 * 0.5) - (line.glyphs[i - 1].1 + line.glyphs[i - 1].2 * 0.5) > 0.4;
    let cut = (1..n).filter(space).nth(1).unwrap_or(n / 2);
    let cap = 35.0 * s;
    let long = 268.0 * s;
    let flip = if aim.x < 0.0 { -1.0 } else { 1.0 };
    let jaw = |upper: bool| {
        // The lower jaw gives less, or it lies across the next hero.
        let turn = if among { [0.46, if show.others >= 3 { -0.74 } else { -0.60 }][usize::from(upper)] } else if upper { -1.15 } else { 0.62 } * open * flip;
        aim.rotate(Vec2::from_angle(turn))
    };
    // Outward from the mouth, per jaw.
    let outside = |upper: bool| {
        let r = jaw(upper).perp();
        if (r.y < 0.0) == upper { r } else { -r }
    };
    let seen = c.alpha * smooth((c.t - show.row.hold + 0.05) / 0.25) * (1.0 - gone);
    let blood = smooth(bad).max(bite * 0.5);
    if among {
        let (up, low) = (hinge + jaw(true) * long, hinge + jaw(false) * long);
        let dark = [0.05, 0.008, 0.015, seen * 0.72 * (1.0 - smooth(good))];
        page.push(Quad { p: [hinge, up, low, hinge], uv: WHOLE, at: Rect::new(0.0, 0.5, 1.0, 0.5), tag: [Part::Strip as u8 as f32, 0.0, 0.0, 0.0], color: dark });
        let size = Vec2::new(1.0, 1.0 - 0.45 * smooth(bad)) * 230.0 * s * (1.0 + 0.25 * back(good));
        let at = hero + shake * 0.6 - Vec2::Y * 26.0 * s * back(good);
        page.prop(Part::Held, at, size, 0.0, [blood * 0.5 + 0.4 * smooth(bad), 0.0, 0.0], Vec3::ONE, seen);
        snare(c, page, bite, seen);
    }
    for upper in [true, false] {
        let (ray, out) = (jaw(upper), outside(upper));
        page.stroke(hinge - ray * 12.0 * s, hinge + ray * long, 17.0 * s, false, true, Vec3::new(0.42, 0.15, 0.17), seen);
        for k in 0..8usize {
            let u = (k as f32 + 0.6) / 8.2;
            let u = u + if upper { 0.0 } else { 0.055 };
            let tall = mix(15.0, 34.0, u) * s * if k == 6 { 1.45 } else { 1.0 };
            let fly = show.end(Phase::Answered, 0.12, 0.8) * f32::from(u8::from(k.is_multiple_of(2)));
            let at = hinge + ray * long * u - out * (tall * 0.5 + 4.0 * s) + thrown(fly, Vec2::new(swing(k, 101) * 5.0, -3.0), 9.0) * cap;
            // A tooth's root is its top edge.
            let turn = (-out).to_angle() - FRAC_PI_2 + fly * swing(k, 102) * 5.0;
            page.prop(Part::Tooth, at, Vec2::new(mix(13.0, 21.0, u) * s, tall), turn, [flip, blood, 0.0], Vec3::ONE, seen);
        }
    }
    let span = |r: std::ops::Range<usize>| {
        let (a, b) = (&line.glyphs[r.start], &line.glyphs[r.end - 1]);
        (a.1 - a.2 * 0.5, b.1 + b.2 * 0.5)
    };
    let pose = |i: usize| {
        let flat = c.plain(i);
        let upper = i < cut;
        let (x0, x1) = if upper { span(0..cut) } else { span(cut..n) };
        let (ray, out) = (jaw(upper), outside(upper));
        let fit = cap.min(long * 0.92 / (x1 - x0));
        let x = (line.glyphs[i].1 - (x0 + x1) * 0.5) * fit * flip;
        let at = hinge + ray * (long * 0.54 + x) + out * (0.62 * TALL * fit + 11.0 * s);
        Pose {
            at: flat.at.lerp(at, snap),
            cap: mix(flat.cap, fit, snap),
            turn: (ray * flip).to_angle() * snap,
            alpha: flat.alpha * (1.0 - gone),
            ..flat
        }
    };
    for i in 0..n {
        page.halo(c.cell(i), &pose(i), 0.85);
    }
    for i in 0..n {
        page.face(c.cell(i), &pose(i), [blood, 0.0, rand(i, 103)]);
    }
    ring(page, hero, 330.0 * s, show.end(Phase::Missed, 0.06, 0.5), Vec3::new(2.4, 0.35, 0.2));
    ring(page, hero, 420.0 * s, show.end(Phase::Answered, 0.0, 0.6), Vec3::new(1.4, 1.3, 1.0));
}

/// At the hero's feet, where the health ring shows even if the body is behind a panel.
fn snare(c: &Scene, page: &mut Page, bite: f32, seen: f32) {
    let Some(m) = c.stage.marked else { return };
    let (good, bad) = (c.show.end(Phase::Answered, 0.0, 0.4), smooth(c.show.end(Phase::Missed, 0.0, 0.09)));
    let foot = m.at + Vec2::Y * m.tall * 0.80;
    let wide = m.tall * mix(mix(1.85, 1.50, bite), 1.20, bad) * (1.0 + 0.8 * smooth(good));
    let beat = 0.5 + 0.5 * (c.t * mix(4.0, 9.0, bite)).sin();
    page.prop(Part::Glow, foot, Vec2::new(5.2, 2.9) * m.tall, 0.0, [0.0; 3], Vec3::new(1.9, 0.14, 0.08), seen * (0.35 + 0.35 * beat) * (1.0 - good));
    for k in 0..10 {
        let around = Vec2::from_angle(k as f32 / 10.0 * 2.0 * PI);
        let at = foot + around * Vec2::new(1.0, 0.55) * wide;
        let turn = (foot - at).to_angle() - FRAC_PI_2;
        page.prop(Part::Tooth, at, Vec2::new(0.56, 0.86) * m.tall, turn, [0.0, 0.35 + 0.5 * bad, 0.0], Vec3::ONE, seen * (1.0 - smooth(good)));
    }
}

fn fold(c: &Scene, page: &mut Page) {
    let (show, n) = (c.show, c.n());
    let (good, bad) = (show.end(Phase::Answered, 0.0, 1.0), show.end(Phase::Missed, 0.0, 0.7));
    let wide = back(good * 2.6);
    let shut = smooth((c.t - show.row.hold) / 1.1) * (1.0 - wide * f32::from(u8::from(good > 0.0)));
    let shut = shut + 0.10 * show.kick + 0.35 * smooth(bad);
    let fade = smooth((good - 0.55) / 0.45).max(smooth((bad - 0.5) / 0.5));
    let light = if good > 0.0 { 1.0 } else { (1.0 - show.left).powf(1.7) * (1.0 - smooth(bad)) };
    let near = smooth((light - 0.55) / 0.45) * f32::from(u8::from(show.over.is_none()));
    let cap = c.cap * (1.0 - 0.20 * shut) * (1.0 + 0.45 * wide * f32::from(u8::from(good > 0.0)));
    let tremble = Vec2::new((c.t * 43.0).sin(), (c.t * 37.0).cos()) * 0.04 * cap * (near + show.kick);
    let sunk = c.at + Vec2::Y * (0.35 * shut * c.cap + (c.t * 1.1).sin() * 0.05 * c.cap * shut) + tremble;
    let blast = smooth(good * 2.2);
    page.prop(Part::Glow, c.at, Vec2::new(2.0 * c.half() * mix(0.7, 1.5, blast), 3.4 * cap), 0.0, [0.0; 3], Vec3::new(0.55, 1.5, 2.1), c.alpha * (1.0 - fade) * (light * 0.35 * c.act + (good * PI).sin() * 0.35));
    let pose = |i: usize| {
        let flat = c.plain(i);
        let (_, x, _) = show.line.glyphs[i];
        let crease = if i.is_multiple_of(2) { 1.0 } else { -1.0 };
        let burst = Vec2::new((c.along(i) - 0.5) * 2.4, swing(i, 111) * 1.3) * blast * c.cap;
        Pose {
            at: sunk + Vec2::new(x * cap * (1.0 - 0.52 * shut), crease * 0.10 * shut * cap) + burst,
            cap: flat.cap / c.cap * cap,
            wide: 1.0 - 0.44 * shut,
            turn: blast * swing(i, 112) * 0.5,
            lean: 0.0,
            alpha: flat.alpha * (1.0 - fade),
            ..flat
        }
    };
    for i in 0..n {
        page.halo(c.cell(i), &pose(i), 0.85);
    }
    for i in 0..n {
        let p = pose(i);
        let crease = if i.is_multiple_of(2) { 1.0 } else { -1.0 };
        let half = Vec2::new(0.47 * cap * (1.0 - 0.44 * shut), 1.05 * cap);
        let skew = Vec2::Y * crease * 0.24 * cap * shut.min(1.0);
        let (hx, hy) = (Vec2::X * half.x, Vec2::Y * half.y);
        let tone = if i.is_multiple_of(2) { 0.30 } else { 0.17 };
        page.push(Quad {
            p: [p.at - hx - hy - skew, p.at + hx - hy + skew, p.at + hx + hy + skew, p.at - hx + hy - skew],
            uv: WHOLE,
            at: WHOLE,
            tag: [Part::Strip as u8 as f32, 0.0, 0.0, 0.0],
            color: [tone * 0.80, tone * 0.95, tone * 1.25, c.alpha * shut.clamp(0.0, 1.0) * (1.0 - fade) * 0.92],
        });
    }
    for i in 0..n {
        let p = pose(i);
        let crease = if i.is_multiple_of(2) { 1.0 } else { -1.0 };
        let (x, _) = p.axes();
        // Sheared with its pleat.
        let lean = crease * 0.24 * cap * shut.min(1.0) / (0.47 * cap * (1.0 - 0.44 * shut)).max(1.0);
        let shaded = mix(1.0, if i.is_multiple_of(2) { 1.12 } else { 0.70 }, shut.clamp(0.0, 1.0));
        page.letter(Part::Face, c.cell(i), &p, [light, shaded, rand(i, 113)], Vec3::ONE, (0.0, 1.0));
        if let Some(q) = page.quads.last_mut() {
            for (k, v) in q.p.iter_mut().enumerate() {
                v.y += lean * x.x * glyphs::CELL.0 * 0.5 * if k == 0 || k == 3 { -1.0 } else { 1.0 };
            }
        }
    }
    for k in 0..9 {
        let life = 1.5 + rand(k, 114);
        let u = ((c.t + rand(k, 115) * life) / life).fract();
        let x = sunk.x + swing(k, 116) * c.half() * 0.48;
        let drop = smooth(u * 4.0) * 0.1 + (u - 0.2).max(0.0).powi(2) * 3.4;
        let at = Vec2::new(x, sunk.y + (0.55 + drop) * c.cap);
        page.prop(Part::Tear, at, Vec2::new(0.25, 0.46) * c.cap * smooth(u * 5.0), 0.0, [0.0; 3], Vec3::ONE, c.alpha * c.act * smooth((1.0 - u) * 4.0) * (1.0 - fade) * f32::from(u8::from(good == 0.0)));
    }
    ring(page, c.at, 1050.0 * c.s, good, Vec3::new(0.7, 1.7, 2.3));
    ring(page, c.at, 700.0 * c.s, show.end(Phase::Answered, 0.12, 0.6), Vec3::new(0.7, 1.7, 2.3));
}

fn scales(c: &Scene, page: &mut Page) {
    let (show, cap, n) = (c.show, c.cap, c.n());
    let (good, bad) = (show.end(Phase::Answered, 0.0, 1.0), show.end(Phase::Missed, BLOWS_AT, 0.45));
    let slam = |i: usize| show.lost().map_or(0.0, |t| smooth((t - 0.08 * c.along(i)) / 0.12));
    let hot = show.lost().map_or(0.0, |t| smooth((t - 0.08) / 0.15));
    let fade = smooth((good - 0.65) / 0.35).max(smooth(bad));
    let ripple = |i: usize| smooth((c.t - show.row.hold - c.along(i) * 0.75) / 0.22);
    let late = smooth((0.35 - show.left) / 0.35);
    let pose = |i: usize| {
        let flat = c.plain(i);
        let breath = 1.0 + 0.012 * (c.t * 2.2).sin() - 0.05 * hot + 0.10 * back(good * 3.0);
        Pose {
            at: Vec2::new(c.at.x + (flat.at.x - c.at.x) * mix(1.0, 0.94, c.act) * breath * (1.0 + 0.25 * bad), flat.at.y),
            cap: flat.cap * (1.0 + 0.25 * bad),
            alpha: flat.alpha * (1.0 - fade),
            ..flat
        }
    };
    if good > 0.0 {
        let size = Vec2::new(2.6 * c.half(), 4.2 * cap);
        page.prop(Part::Glow, c.at, size, 0.0, [0.0; 3], Vec3::new(1.9, 0.75, 0.20), 0.5 * smooth(good * 5.0) * (1.0 - fade));
    }
    for i in 0..n {
        page.halo(c.cell(i), &pose(i), 0.85);
    }
    for i in 0..n {
        if c.off(c.chunk(i)).is_some() && slam(i) < 1.0 {
            page.face(c.cell(i), &pose(i), [c.act, 0.0, rand(i, 121)]);
        }
    }
    // Draw order: each scale lies over the one to its right and the row above.
    for row in 0..3usize {
        for i in (0..n).rev() {
            let (p, on) = (pose(i), ripple(i));
            let half = if row == 1 { 0.40 } else { 0.0 };
            let down = [-0.92, -0.42, 0.10][row];
            let rest = p.at + Vec2::new(half * cap, down * cap + 0.42 * cap);
            let k = i * 3 + row;
            let mut at = rest + Vec2::new(0.0, -0.7 * cap * (1.0 - on));
            let mut turn = 0.6 * (1.0 - on) + 0.035 * (c.t * 2.2 - i as f32 * 0.45).sin();
            let mut seen = c.alpha * on * (1.0 - fade);
            if show.lost().is_some() {
                turn = 0.0;
                if c.off(c.chunk(i)).is_some() {
                    at.y -= 1.6 * cap * (1.0 - slam(i));
                    seen *= slam(i);
                }
            } else if let Some(t) = c.off(c.chunk(i)) {
                let v = Vec2::new(swing(k, 122) * 3.4, -2.6 - 1.8 * rand(k, 123));
                at += thrown(t, v, 6.5) * cap;
                turn += t * swing(k, 124) * 9.0;
                seen *= 1.0 - smooth((t - 0.35) / 0.4);
            }
            let glow = Vec3::new(1.7, 0.55, 0.15) * late * 0.10 + Vec3::new(2.6, 1.25, 0.34) * hot * (0.80 + 0.35 * rand(k, 126)) + Vec3::splat(show.kick * 0.10);
            page.prop(Part::Scale, at, Vec2::new(0.98, 1.10) * p.cap, turn, [0.0, 0.0, rand(k, 125)], glow, seen);
        }
    }
    for i in 0..n {
        if c.off(c.chunk(i)).is_none() || slam(i) >= 1.0 {
            page.face(c.cell(i), &pose(i), [0.0, hot, rand(i, 121)]);
        }
    }
    if let Some(b) = c.stage.bare.filter(|_| show.over.is_none()) {
        let beat = 0.5 + 0.5 * (c.t * 3.4).sin();
        page.prop(Part::Glow, b.at, Vec2::splat(3.6 * b.tall), 0.0, [0.0; 3], Vec3::new(2.2, 0.62, 0.30), c.alpha * c.act * (0.30 + 0.25 * beat));
    }
    ring(page, c.at, 1050.0 * c.s, bad, Vec3::new(3.0, 1.2, 0.35));
}

fn breath(c: &Scene, page: &mut Page) {
    let (show, stage, cap, n) = (c.show, c.stage, c.cap, c.n());
    let mouth = stage.boss.map_or(stage.size * Vec2::new(0.35, 0.25), |b| b.at - Vec2::Y * b.tall * 0.30);
    let mouth = mouth.max(Vec2::new(0.0, stage.top * 0.86));
    let (good, bad) = (show.end(Phase::Answered, 0.0, 1.0), show.end(Phase::Missed, 0.05, 0.85));
    let fade = smooth((good.max(bad) - 0.6) / 0.4);
    let held = show.held * f32::from(u8::from(show.over.is_none()));
    let near = smooth(1.0 - show.left);
    let drawn = c.act * (1.0 - show.left) * (1.0 - 0.45 * show.progress) * (1.0 - show.held);
    let far = |i: usize| (c.plain(i).at - mouth).length();
    let (least, most) = (0..n).fold((f32::MAX, 0.0f32), |(a, b), i| (a.min(far(i)), b.max(far(i))));
    let gulp = 0.5 + 0.5 * (c.t * 5.0).sin();
    let swallowed = |i: usize| {
        let rank = (far(i) - least) / (most - least).max(1.0);
        let u = ((drawn * 1.35 - rank * 0.62) / 0.66).clamp(0.0, 1.0);
        (u * u * (0.92 + 0.08 * gulp) - 0.22 * show.kick * u).clamp(0.0, 1.0)
    };
    // Held, the line stands swollen and hot, straining on the spot.
    let strain = held * mix(0.4, 1.0, near) * (1.0 - 0.6 * show.progress);
    let puff = |i: usize, at: Vec2| {
        let shake = Vec2::new((c.t * 41.0 + i as f32 * 2.3).sin(), (c.t * 37.0 + i as f32 * 1.7).cos()) * 0.05 * strain;
        (Vec2::new((at.x - c.at.x) / cap * 0.16 * held, 0.0) + shake) * cap
    };
    let pose = |i: usize| {
        let flat = c.plain(i);
        let u = swallowed(i);
        let to = mouth - flat.at;
        let dir = to.normalize_or(Vec2::NEG_Y);
        let tug = (1.0 - held) * c.act * (0.12 + 0.10 * (c.t * 9.0 + i as f32 * 1.7).sin()) * cap;
        let curl = to.perp() * 0.16 * (u * PI).sin();
        let at = flat.at + to * u * 0.97 + curl + dir * tug;
        let small = 1.0 - 0.72 * u;
        let from = mouth;
        let (out, spin) = if bad > 0.0 {
            let v = Vec2::new((c.along(i) - 0.5) * 1.7 + 0.12, 0.85 + 0.5 * rand(i, 131)) * stage.size.y * 0.62;
            (from + v * (1.0 - (1.0 - bad) * (1.0 - bad)) - at, swing(i, 132) * 1.2 * bad)
        } else {
            (thrown(good, Vec2::new(swing(i, 133) * 7.0, -3.2 - 2.0 * rand(i, 134)), 9.5) * cap, good * swing(i, 132) * 6.0)
        };
        Pose {
            at: at + out + puff(i, flat.at),
            cap: flat.cap * (1.0 + held * mix(0.16, 0.34, near)) * if bad > 0.0 { mix(0.4, 2.0, bad) } else { mix(small, 1.0, smooth(good * 2.0)) },
            wide: 1.0 - 0.25 * u * (1.0 - bad),
            turn: u * swing(i, 135) * 0.8 + spin,
            lean: -dir.x.signum() * (0.10 * c.act * (1.0 - held) + 0.5 * u) * (1.0 - bad.max(good)),
            alpha: flat.alpha * (1.0 - fade) * if show.over.is_none() { 1.0 - smooth((u - 0.93) / 0.05) * 0.8 } else { 1.0 },
            ..flat
        }
    };
    let full = drawn.max(held * mix(0.75, 1.15, near) * (1.0 - 0.35 * show.progress)) * (1.0 - fade) * (1.0 - smooth(good * 3.0));
    let hot = Vec3::new(2.8, 0.85, 0.18);
    page.prop(Part::Glow, mouth, Vec2::splat(mix(60.0, 250.0, full) * c.s * (0.94 + 0.10 * gulp)), 0.0, [0.0; 3], hot, c.alpha * full * 0.95);
    worm::pours(c, page, c.alpha * c.act);
    if show.over.is_none() {
        for k in 0..if held > 0.5 { 0 } else { 16 } {
            let u = ((c.t * 1.1 + rand(k, 136)) / 1.0).fract();
            let a = c.at + Vec2::new(swing(k, 137) * c.half() * 1.15, swing(k, 138) * 1.6 * cap);
            let v = u * u;
            let (p, q) = (a.lerp(mouth, v), a.lerp(mouth, (v + 0.10 + 0.10 * u).min(1.0)));
            page.stroke(p, q, mix(3.4, 1.4, u) * c.s, true, false, Vec3::new(1.5, 0.95, 0.65), c.alpha * c.act * (u * PI).sin() * (0.25 + 0.6 * drawn));
        }
    }
    for i in 0..n {
        page.halo(c.cell(i), &pose(i), 0.85 * (1.0 - bad));
    }
    if bad > 0.0 {
        for i in 0..n {
            page.flame(c.cell(i), &pose(i), 1.2, rand(i, 139) * 9.0);
        }
        c.bits(page, 60, 140, |k, u| {
            let v = Vec2::new(swing(k, 141) * 1.0, 0.7 + 0.5 * rand(k, 142)) * stage.size.y * 0.75;
            (mouth + v * u, cap * mix(0.4, 1.3, u), hot, 0.75 * (1.0 - u) * (1.0 - fade), true)
        });
    } else if good > 0.0 {
        c.bits(page, 20, 143, |k, u| {
            let at = mouth + Vec2::new(swing(k, 144) * 1.8, -u * 1.6 + 0.4) * cap * (1.0 + u);
            (at, cap * mix(0.5, 1.5, u), Vec3::new(0.16, 0.15, 0.16), 0.75 * (1.0 - u) * (1.0 - good), false)
        });
    }
    for i in 0..n {
        page.face(c.cell(i), &pose(i), [(swallowed(i) * 0.9).max(held * mix(0.45, 0.95, near)).max(smooth(bad * 5.0)) * (1.0 - smooth(good * 3.0)), smooth(good * 2.0), 0.0]);
    }
    ring(page, mouth, 1300.0 * c.s, bad, hot);
}


#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub(crate) struct WordsMaterial {
    /// `(kind, seconds, waterline px, cap px)`.
    #[uniform(100)]
    a: Vec4,
    /// `(view px, burn, time left)`.
    #[uniform(100)]
    b: Vec4,
    #[texture(101)]
    #[sampler(102)]
    glyphs: Handle<Image>,
    #[texture(103)]
    #[sampler(104)]
    body: Option<Handle<Image>>,
}

impl WordsMaterial {
    pub(crate) fn with(glyphs: Handle<Image>) -> Self {
        Self { a: Vec4::ZERO, b: Vec4::ONE, glyphs, body: None }
    }
}

impl Material for WordsMaterial {
    fn vertex_shader() -> ShaderRef {
        "shaders/boss_words.wesl".into()
    }
    fn fragment_shader() -> ShaderRef {
        "shaders/boss_words.wesl".into()
    }
    /// Premultiplied: one blend state for iron and firelight.
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Premultiplied
    }
    /// Same reason as `battle_fx::AbilityFx`.
    fn enable_oit() -> bool {
        false
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn specialize(
        _pipeline: &bevy::pbr::MaterialPipeline,
        descriptor: &mut bevy::render::render_resource::RenderPipelineDescriptor,
        _layout: &bevy::mesh::MeshVertexBufferLayoutRef,
        _key: bevy::pbr::MaterialPipelineKey<Self>,
    ) -> Result<(), bevy::render::render_resource::SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = None;
        if let Some(depth) = &mut descriptor.depth_stencil {
            depth.depth_compare = Some(CompareFunction::Always);
            depth.depth_write_enabled = Some(false);
        }
        Ok(())
    }
}

#[derive(Component)]
pub(crate) struct WordsPage;

#[derive(Resource, Default)]
pub(crate) struct BossWords {
    pub(crate) input: Option<WordsInput>,
    show: Option<Show>,
    page: Page,
    drawn: Option<(Handle<Mesh>, Handle<WordsMaterial>)>,
    /// Outlives body respawns (every roster change), so a stone rises only once.
    risen: HashMap<String, f32>,
    /// `MELD_WORDS` is holding one moment still.
    pub(crate) held: bool,
    /// Logical pixels.
    area: Option<Rect>,
    /// Picture size, the boss, the named hero. Logical pixels.
    placed: Option<(Vec2, Option<Vec2>, Option<Vec2>)>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Moment {
    pub(crate) kind: Kind,
    pub(crate) age: f32,
    /// 0 while the line stands plain, 1 once it performs.
    pub(crate) act: f32,
    pub(crate) left: f32,
    pub(crate) progress: f32,
    pub(crate) kick: f32,
    pub(crate) braced: f32,
    pub(crate) held: f32,
    pub(crate) phase: Phase,
    /// Seconds since the verdict, or since the move vanished without one.
    pub(crate) over: Option<f32>,
    pub(crate) cut: Option<f32>,
    pub(crate) size: Vec2,
    pub(crate) boss: Option<Vec2>,
    pub(crate) marked: Option<Vec2>,
    /// The Briar Lord met again: which stage this is, or 0 for anybody else.
    pub(crate) again: usize,
}

impl BossWords {
    pub(crate) fn moment(&self) -> Option<Moment> {
        let (show, (size, boss, marked)) = (self.show.as_ref()?, self.placed?);
        Some(Moment {
            kind: show.row.kind,
            age: show.age,
            act: show.act(),
            left: show.left,
            progress: show.progress,
            kick: show.kick,
            braced: show.braced,
            held: show.held,
            phase: show.phase(),
            over: show.over,
            cut: show.cut,
            size,
            boss,
            marked,
            again: if show.row.boss == BRIAR_RETURNED { show.row.row.max(1) } else { 0 },
        })
    }

    pub(crate) fn speaking(&self) -> bool {
        self.show.is_some()
    }

    pub(crate) fn speaker(&self) -> Option<&str> {
        self.input.as_ref().filter(|i| i.phase == Phase::Open).map(|i| i.boss_id.as_str())
    }

    pub(crate) fn area(&self) -> Option<Rect> {
        self.area
    }
}

impl BossWords {
    /// For the fixture.
    pub(crate) fn restart(&mut self) {
        self.show = None;
        self.input = None;
        self.risen.clear();
        self.held = false;
    }

    /// Advance to `at` seconds in one go and freeze.
    pub(crate) fn hold_at(&mut self, at: f32, battle: &BattleData, script: impl Fn(f32) -> WordsInput) {
        let first = script(0.0);
        let Some(row) = row_of(&first.boss, first.row) else { return };
        let mut show = Show::new(row, &first, &named(battle, first.marked.as_deref()), joined(battle));
        while show.age < at {
            show.step(1.0 / 60.0, Some(&script(show.age)), |_| {});
        }
        for body in &first.bodies {
            self.risen.insert(body.clone(), at);
        }
        self.show = Some(show);
        self.input = Some(script(at));
        self.held = true;
    }
}

pub(crate) fn blank_mesh() -> Mesh {
    let n = QUADS * 4;
    let index: Vec<u16> = (0..QUADS as u16).flat_map(|q| [0, 1, 2, 0, 2, 3].map(|k| q * 4 + k)).collect();
    Mesh::new(PrimitiveTopology::TriangleList, default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0f32; 3]; n])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0f32; 2]; n])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, vec![[0.0f32; 2]; n])
        .with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, vec![[0.0f32; 4]; n])
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[0.0f32; 4]; n])
        .with_inserted_indices(Indices::U16(index))
}

fn write_mesh(mesh: &mut Mesh, quads: &[Quad]) {
    let n = QUADS * 4;
    let (mut p, mut uv, mut at, mut tag, mut color) = (
        Vec::with_capacity(n),
        Vec::with_capacity(n),
        Vec::with_capacity(n),
        Vec::with_capacity(n),
        Vec::with_capacity(n),
    );
    let corner = |r: &Rect, k: usize| match k {
        0 => [r.min.x, r.min.y],
        1 => [r.max.x, r.min.y],
        2 => [r.max.x, r.max.y],
        _ => [r.min.x, r.max.y],
    };
    for q in quads {
        for k in 0..4 {
            p.push([q.p[k].x, q.p[k].y, 0.0]);
            uv.push(corner(&q.uv, k));
            at.push(corner(&q.at, k));
            tag.push(q.tag);
            color.push(q.color);
        }
    }
    p.resize(n, [0.0; 3]);
    uv.resize(n, [0.0; 2]);
    at.resize(n, [0.0; 2]);
    tag.resize(n, [Part::None as u8 as f32, 0.0, 0.0, 0.0]);
    color.resize(n, [0.0; 4]);
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, p);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, at);
    mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT, tag);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, color);
}

fn named(battle: &BattleData, marked: Option<&str>) -> String {
    match marked {
        Some(id) if !battle.your_ids.iter().any(|m| m == id) => {
            battle.view(id).map(|c| c.name.clone()).filter(|n| n.is_ascii() && !n.is_empty()).unwrap_or_else(|| "one of you".into())
        }
        _ => "you".into(),
    }
}

fn joined(battle: &BattleData) -> usize {
    let theirs = battle.combatants.iter().filter(|c| c.is_player && !battle.your_ids.contains(&c.id));
    theirs.map(|c| &c.player_id).collect::<HashSet<_>>().len()
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn drive_boss_words(
    mut commands: Commands,
    time: Res<Time>,
    battle: Res<BattleData>,
    assets: Res<AssetServer>,
    mut words: ResMut<BossWords>,
    mut sfx: ResMut<Sfx>,
    mut fx: ResMut<crate::battle_fx::BattleFx>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<WordsMaterial>>,
    sprites: Res<Assets<StandardMaterial>>,
    cam: Query<(Entity, &Camera), With<Camera3d>>,
    bodies: Query<(Entity, &crate::battle::SpriteQuad)>,
    places: TransformHelper,
) {
    let words = &mut *words;
    let Ok((cam_entity, cam)) = cam.single() else { return };
    // Computed now: `GlobalTransform` is last frame's and trails a knocked-back boss.
    let Ok(cam_tf) = places.compute_global_transform(cam_entity) else { return };
    // Spawned with the boss, so the pipeline is compiled before the first move.
    if words.drawn.is_none() {
        let boss = battle.combatants.iter().any(|c| c.statuses.iter().any(|s| s.starts_with("boss:")));
        if !boss && words.input.is_none() {
            return;
        }
        let atlas = assets
            .load_builder()
            .with_settings(|s: &mut ImageLoaderSettings| {
                s.is_srgb = false;
                s.sampler = ImageSampler::linear();
            })
            .load("fx/words/glyphs.png");
        let mesh = meshes.add(blank_mesh());
        let mat = mats.add(WordsMaterial::with(atlas));
        commands.entity(cam_entity).with_children(|p| {
            // On the camera so it sorts in front of other transparents.
            p.spawn((
                WordsPage,
                Mesh3d(mesh.clone()),
                MeshMaterial3d(mat.clone()),
                Transform::from_xyz(0.0, 0.0, -0.2),
                NoFrustumCulling,
                NotShadowCaster,
                NotShadowReceiver,
            ));
        });
        words.drawn = Some((mesh, mat));
    }

    let opens = words.input.as_ref().filter(|i| i.phase == Phase::Open);
    if let Some(now) = opens {
        let stale = words.show.as_ref().is_none_or(|s| {
            s.over.is_some() || s.cut.is_some() || s.row.boss != now.boss || s.row.row != now.row || s.input.boss_id != now.boss_id
        });
        if stale {
            words.show = row_of(&now.boss, now.row).map(|row| Show::new(row, now, &named(&battle, now.marked.as_deref()), joined(&battle)));
        }
    }
    let Some(show) = &mut words.show else { return };
    // Someone may join mid-move.
    show.others = joined(&battle);
    if !words.held {
        let missed = show.over.is_none() && words.input.as_ref().is_some_and(|i| i.phase == Phase::Missed);
        show.step(time.delta_secs().min(0.1), words.input.as_ref(), |cue| sfx.play(cue));
        if missed {
            fx.shake = fx.shake.max(0.55);
        }
    }
    // Alone, it comes back to the hero it was on, so only the server's word shows it did.
    let lone = battle.combatants.iter().filter(|c| c.is_player && c.hp > 0).count() == 1;
    let back = lone && show.input.moves > show.heard;
    if show.points_on() && show.input.marked.is_some() && (back || show.said_to != show.input.marked) {
        let name = named(&battle, show.input.marked.as_deref());
        show.say_again(&name);
        (show.said_to, show.heard) = (show.input.marked.clone(), show.input.moves);
    }
    let Some((mesh, mat)) = &words.drawn else { return };
    if show.finished() {
        words.show = None;
        words.area = None;
        words.placed = None;
        words.page.quads.clear();
        if let Some(mut m) = meshes.get_mut(mesh) {
            write_mesh(&mut m, &[]);
        }
        return;
    }

    let Some(size) = cam.logical_viewport_size() else { return };
    let on_screen = |id: &str| {
        let gt = places.compute_global_transform(bodies.iter().find(|(_, s)| s.id == id)?.0).ok()?;
        let half = crate::hd2d::SPRITE_QUAD_HEIGHT * 0.5;
        let at = |x: f32, y: f32| cam.world_to_viewport(&cam_tf, gt.transform_point(Vec3::new(x * half, y * half, 0.0))).ok();
        // The art fills the middle half of its canvas.
        let (top, foot) = (at(0.0, 0.5)?, at(0.0, -0.5)?);
        let corners = [at(-1.0, 1.0)?, at(1.0, 1.0)?, at(1.0, -1.0)?, at(-1.0, -1.0)?];
        Some((Spot { at: (top + foot) * 0.5, tall: (foot.y - top.y).abs() * 0.5 }, corners))
    };
    let input = &show.input;
    let boss = on_screen(&input.boss_id);
    let stage = Stage {
        size,
        top: crate::turn_order::bar_bottom(&battle),
        boss: boss.map(|b| b.0),
        boss_quad: boss.map(|b| b.1),
        marked: input.marked.as_deref().and_then(on_screen).map(|m| m.0),
        was: show.was.as_deref().and_then(on_screen).map(|m| m.0),
        called: input.called.as_deref().and_then(on_screen).map(|m| m.0),
        tied: input.tied.iter().filter_map(|t| on_screen(&t.0).map(|t| t.0)).collect(),
        bodies: input.bodies.iter().map(|b| on_screen(b).map(|b| b.0)).collect(),
        bare: input.bare.as_deref().and_then(on_screen).map(|b| b.0),
        loud: input.loud.iter().filter_map(|b| on_screen(b).map(|b| b.0)).collect(),
        guarded: input.guarded.iter().filter_map(|g| on_screen(g).map(|g| g.0)).collect(),
    };
    words.placed = Some((size, stage.boss.map(|b| b.at), stage.marked.map(|m| m.at)));
    compose(show, &stage, &mut words.page);
    if let Some(mut m) = meshes.get_mut(mesh) {
        write_mesh(&mut m, &words.page.quads);
    }
    if let Some(mut m) = mats.get_mut(mat) {
        let laid = scene(show, &stage);
        words.area = Some(Rect::from_center_half_size(laid.at, Vec2::new(laid.half() + laid.cap, laid.cap * 1.3)));
        m.a = Vec4::new(show.row.kind as u8 as f32, show.age, water_level(&laid), laid.cap);
        m.b = Vec4::new(size.x, size.y, show.burn(), show.lost().map_or(show.left, |t| 1.8 * smooth(t / 0.2)));
        let whose = match show.row.kind {
            Kind::Fire => Some(&show.input.boss_id),
            Kind::Jaw => show.input.marked.as_ref(),
            _ => None,
        };
        if let Some(id) = whose {
            m.body = bodies.iter().find(|(_, s)| s.id == *id).and_then(|(_, s)| sprites.get(&s.mat)?.base_color_texture.clone());
        }
    }
}

pub(crate) fn reset_boss_words(mut words: ResMut<BossWords>) {
    *words = BossWords::default();
}


pub(crate) const HEADSTONE: &str = "Headstone";
pub(crate) const SHADE: &str = "Shade";
pub(crate) const PENITENT: &str = "Penitent";
pub(crate) const DROWNED: &str = "Drowned";
pub(crate) const CHORISTER: &str = "Chorister";
pub(crate) const CINDER: &str = "Cinder";
pub(crate) const SCALE: &str = "Scale";
pub(crate) use meld_proto::trials::{COGWRIGHT, GROWTH, GRUB, VATMOTHER, VELVETMAW};
pub(crate) const POD: &str = "Pod";
/// Seconds; the length of the grinding cue.
const RISE: f32 = 1.9;
const SPRUNG: f32 = 0.7;

/// `None` is an ordinary creature. Headstones, scales and pods come from
/// `client/scripts/make_headstone.py`, `make_scale.py`, `make_pod.py` and `make_penitent.py`.
pub(crate) fn summoned_look(
    wa: &crate::world_render::WorldAssets,
    name: &str,
    id: &str,
) -> Option<(crate::hd2d::CharacterFrames, Color, f32)> {
    match name {
        HEADSTONE => Some((still_frames(&wa.server, STONES[0]), Color::WHITE, 0.92)),
        SCALE => Some((still_frames(&wa.server, SHUT), Color::WHITE, 0.92)),
        PENITENT => Some((still_frames(&wa.server, KNEELING), Color::WHITE, 1.08)),
        DROWNED => Some((still_frames(&wa.server, REACHING), Color::WHITE, 1.12)),
        POD => Some((still_frames(&wa.server, RIPE), Color::srgb(1.35, 1.35, 1.35), 1.15)),
        COGWRIGHT => Some((wa.boss_frames("cogwright")?, Color::WHITE, 1.1)),
        VATMOTHER => Some((wa.boss_frames("vatmother")?, Color::WHITE, 1.15)),
        VELVETMAW => Some((wa.boss_frames("velvetmaw")?, Color::WHITE, 1.3)),
        name if meld_proto::trials::DISHES.contains(&name) => Some((crate::dining::frames(&wa.server, name), Color::WHITE, crate::dining::SIZE)),
        GROWTH => Some((crate::sprouting::frames(&wa.server, id), Color::WHITE, 1.1)),
        GRUB => Some((wa.creature_frames("rot_grub", crate::world_render::Rank::Alone, None)?, Color::WHITE, 0.7)),
        crate::allfather::SLIMELING => {
            Some((wa.creature_frames(crate::allfather::colour_of(id), crate::world_render::Rank::Alone, None)?, Color::srgb(0.86, 0.85, 0.88), 1.25))
        }
        name if meld_proto::trials::PARTS.contains(&name) => Some((crate::bolted::frames(&wa.server, name), Color::WHITE, crate::bolted::SIZE)),
        CINDER => Some((crate::cinders::frames(&wa.server), Color::WHITE, crate::cinders::SIZE)),
        CHORISTER => Some((crate::choir::frames(&wa.server), Color::WHITE, crate::choir::SIZE)),
        SHADE => Some((crate::gloam::shade_frames(&wa.server), Color::WHITE, crate::gloam::SHADE_SIZE)),
        _ => None,
    }
}

const STONES: [&str; 4] =
    ["fx/words/headstone_0.png", "fx/words/headstone_1.png", "fx/words/headstone_2.png", "fx/words/headstone_3.png"];
const SHUT: &str = "fx/words/scale_shut.png";
const BARE: &str = "fx/words/scale_bare.png";
const RIPE: &str = "fx/words/pod_ripe.png";
const CUT: &str = "fx/words/pod_cut.png";
const KNEELING: &str = "fx/words/penitent_kneels.png";
const REACHING: &str = "fx/words/drowned.png";
const STANDING: &str = "fx/words/penitent_stands.png";

fn still_frames(assets: &AssetServer, path: &'static str) -> crate::hd2d::CharacterFrames {
    let image: Handle<Image> = assets.load(path);
    crate::hd2d::CharacterFrames {
        idle: std::array::from_fn(|_| image.clone()),
        walk: std::array::from_fn(|_| Vec::new()),
        clips: HashMap::new(),
        glow: None,
        dyed: None,
        coat: None,
    }
}

fn stone_stage(hp: i32, max: i32) -> usize {
    match hp as f32 / max.max(1) as f32 {
        f if f > 0.85 => 0,
        f if f > 0.55 => 1,
        f if f > 0.25 => 2,
        _ => 3,
    }
}

pub(crate) fn tend_bodies(
    time: Res<Time>,
    battle: Res<BattleData>,
    assets: Res<AssetServer>,
    mut words: ResMut<BossWords>,
    mut stones: Query<
        (Entity, &crate::battle::BattleActor, &mut Transform, &mut crate::hd2d::CharSprite),
        Without<crate::battle::Dissolving>,
    >,
    mut worn: Local<HashMap<Entity, &'static str>>,
) {
    let ours = |c: &&meld_client::net::CombatantView| [HEADSTONE, SCALE, POD, PENITENT, DROWNED].contains(&c.name.as_str());
    if !battle.combatants.iter().any(|c| ours(&c)) {
        worn.clear();
        return;
    }
    let held = words.held;
    for (e, actor, mut tf, mut sprite) in &mut stones {
        let Some(c) = battle.view(&actor.id).filter(ours) else { continue };
        let age = words.risen.entry(actor.id.clone()).or_insert(0.0);
        if !held {
            *age += time.delta_secs();
        }
        let u = (*age / if c.name == HEADSTONE { RISE } else { SPRUNG }).clamp(0.0, 1.0);
        let up = smooth(u) + (u * PI * 7.0).sin() * 0.018 * (1.0 - u);
        let y = -2.35 * (1.0 - up);
        if tf.translation.y != y {
            tf.translation.y = y;
        }
        let bare = c.statuses.iter().any(|s| s == meld_proto::trials::BARE_TOKEN);
        let (first, now) = if c.name == SCALE {
            (SHUT, if bare { BARE } else { SHUT })
        } else if c.name == POD {
            (RIPE, if bare { RIPE } else { CUT })
        } else if c.name == PENITENT {
            (KNEELING, if c.statuses.iter().any(|s| s == meld_proto::trials::KNEELS_TOKEN) { KNEELING } else { STANDING })
        } else if c.name == DROWNED {
            (REACHING, REACHING)
        } else {
            (STONES[0], STONES[stone_stage(c.hp, c.max_hp)])
        };
        if worn.insert(e, now).unwrap_or(first) != now {
            sprite.frames = still_frames(&assets, now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stage(w: f32, h: f32) -> Stage {
        let at = |x: f32, y: f32, tall: f32| Spot { at: Vec2::new(w * x, h * y), tall: tall * h };
        let (l, t, r, b) = (w * 0.2, 0.0, w * 0.5, h * 0.5);
        Stage {
            size: Vec2::new(w, h),
            top: 140.0,
            boss: Some(at(0.35, 0.2, 0.11)),
            boss_quad: Some([Vec2::new(l, t), Vec2::new(r, t), Vec2::new(r, b), Vec2::new(l, b)]),
            marked: Some(at(0.62, 0.7, 0.07)),
            was: None,
            called: None,
            tied: vec![at(0.42, 0.7, 0.07), at(0.62, 0.7, 0.07)],
            bodies: vec![Some(at(0.2, 0.25, 0.07)), Some(at(0.6, 0.25, 0.07))],
            bare: Some(at(0.6, 0.25, 0.07)),
            loud: vec![at(0.2, 0.25, 0.07), at(0.6, 0.25, 0.07)],
            guarded: vec![at(0.62, 0.7, 0.07), at(0.4, 0.7, 0.07)],
        }
    }

    fn input(row: &Row) -> WordsInput {
        WordsInput { boss: row.boss.into(), row: row.row, boss_id: "b".into(), marked: Some("h".into()), goal: 5, left: 1.0, ..default() }
    }

    /// Returns every cue asked for.
    fn play(row: &'static Row, end: Phase, stage: &Stage, see: impl FnMut(&Show, &Page)) -> Vec<Cue> {
        play_among(row, end, stage, 0, see)
    }

    fn play_among(row: &'static Row, end: Phase, stage: &Stage, others: usize, mut see: impl FnMut(&Show, &Page)) -> Vec<Cue> {
        let (mut show, mut page, mut cues) = (Show::new(row, &input(row), "you", others), Page::default(), vec![]);
        let mut frames = 0;
        while !show.finished() {
            let at = show.age;
            let now = WordsInput {
                left: (12.0 - at).max(0.0).ceil() / 12.0,
                progress: ((at / 3.0).floor() * 2.0).min(10.0) / 10.0,
                phase: if at > 12.0 { end } else { Phase::Open },
                holding: row.kind == Kind::Wings && at > 8.0,
                tied: vec![("h".into(), at > 4.0, at > 7.0), ("b".into(), at > 9.0, false)],
                ..input(row)
            };
            show.step(1.0 / 30.0, Some(&now), |c| cues.push(c));
            compose(&show, stage, &mut page);
            see(&show, &page);
            frames += 1;
            assert!(frames < 2000, "{} never ends", row.boss);
        }
        cues
    }

    #[test]
    fn every_boss_has_its_words_and_no_words_lack_a_boss() {
        for key in meld_proto::bosses::keys() {
            let rows = ROWS.iter().filter(|r| r.boss == key).count();
            assert_eq!(rows, trials_of(key).count(), "{key}'s moves and its performances");
            assert!((0..rows).all(|i| row_of(key, i).is_some()), "{key} opens a move in silence");
        }
        for row in ROWS {
            assert!(meld_proto::bosses::is_boss(row.boss), "{} is no boss", row.boss);
            assert!(row.row == 0 || row_of(row.boss, row.row - 1).is_some());
            assert_eq!(ROWS.iter().filter(|r| r.boss == row.boss && r.row == row.row).count(), 1);
        }
        // The last boss borrows the others' moves, and their looks with them.
        for (i, a) in ROWS.iter().enumerate() {
            let own = meld_proto::bosses::remembered_as;
            let shares = |b: &&Row| b.kind == a.kind && b.boss != meld_proto::bosses::LAST && own(b.boss) != own(a.boss);
            assert_eq!(ROWS[i + 1..].iter().find(shares).map(|b| b.boss), None, "{} shares its look", a.boss);
        }
    }

    #[test]
    fn the_client_draws_the_registry_s_lines() {
        let said: Vec<&str> = ROWS.iter().map(|r| r.trial().tell).collect();
        for line in [
            "The briarlord points at {hero}",
            "She begins to sing",
            "He cloaks himself in fire!",
            "Sermon of silence!",
            "A grave opens",
            "The water is rising",
        ] {
            assert!(said.contains(&line), "{line} is gone");
        }
        let drawn = |line: &Line| -> Vec<usize> { line.glyphs.iter().map(|g| g.0).collect() };
        for row in ROWS {
            let t = row.trial();
            let mut show = Show::new(row, &input(row), "Ada", 0);
            assert_eq!(drawn(&show.line), drawn(&Line::new(&fill(t.tell, "Ada"))), "{}", row.boss);
            for (end, text) in [(Phase::Answered, t.answered_text), (Phase::Missed, t.missed_text)] {
                show = Show::new(row, &input(row), "Ada", 0);
                show.step(0.1, Some(&WordsInput { phase: end, ..input(row) }), |_| {});
                assert_eq!(drawn(&show.last), drawn(&Line::new(&fill(text, "Ada"))), "{} {end:?}", row.boss);
            }
        }
    }

    /// The words may be a clue, never an order or a count.
    #[test]
    fn no_line_tells_the_player_what_to_do() {
        const ORDERS: &[&str] = &[
            "attack", "strike", "hit", "defend", "block", "heal", "stop", "wait", "use", "kill", "hurt", "now", "must", "should",
            "need", "don't", "dont", "do", "not", "avoid", "keep", "hold", "press", "target", "focus", "quick", "hurry", "skill",
            "item", "turn", "turns", "times", "seconds",
        ];
        for row in ROWS {
            for line in [row.trial().tell, row.trial().answered_text, row.trial().missed_text, JAWS_AMONG] {
                assert!((8..=40).contains(&line.len()), "{line:?} is not a short line");
                assert!(!line.contains(|c: char| c.is_ascii_digit()), "{line:?} counts");
                for word in line.to_lowercase().split(|c: char| !c.is_alphabetic() && c != '\'') {
                    assert!(!ORDERS.contains(&word), "{line:?} gives an order: {word:?}");
                }
            }
        }
    }

    #[test]
    fn his_little_ones_carry_whole_words() {
        let line = Line::new("Little ones roll off to see the world");
        assert_eq!([line.cut(1, 3), line.cut(2, 3)], [10, 19]);
        for text in ["Little ones roll off to see the world", "He calls, and all of them set off home", "abcdefghijkl"] {
            let line = Line::new(text);
            for count in 2..=10 {
                let cuts: Vec<usize> = (1..count).map(|j| line.cut(j, count)).collect();
                assert!(cuts.is_sorted_by(|a, b| a < b) && cuts[0] > 0 && cuts[count - 2] < line.glyphs.len(), "{text} in {count}: {cuts:?}");
            }
        }
    }

    #[test]
    fn every_ending_is_reached_with_its_own_sound_and_leaves_nothing() {
        for row in ROWS {
            for (end, cue) in [(Phase::Answered, row.answered), (Phase::Missed, row.missed)] {
                let mut last = 0;
                let cues = play(row, end, &stage(1280.0, 800.0), |_, page| last = page.quads.iter().filter(|q| q.color[3] > 0.02).count());
                assert_eq!(cues.first(), Some(&row.opens), "{} opens without its sound", row.boss);
                assert!(cues.contains(&cue), "{} {end:?} is silent", row.boss);
                assert!(row.hit.is_none_or(|h| cues.contains(&h)), "{} does not answer a blow", row.boss);
                assert_eq!(last, 0, "{} {end:?} leaves something on screen", row.boss);
            }
        }
    }

    #[test]
    fn every_frame_fits_the_page_at_every_size_and_with_nobody_to_look_at() {
        let empty = |w, h| Stage { boss: None, boss_quad: None, marked: None, tied: vec![], bodies: vec![], bare: None, guarded: vec![], ..stage(w, h) };
        for stage in [stage(1280.0, 800.0), stage(3440.0, 1440.0), stage(900.0, 1200.0), empty(1280.0, 800.0)] {
            for row in ROWS {
                for end in [Phase::Answered, Phase::Missed] {
                    let see = |show: &Show, page: &Page| {
                        assert!(page.quads.len() < QUADS, "{} overflows at {}", row.boss, show.age);
                        for q in &page.quads {
                            assert!(q.p.iter().all(|p| p.is_finite()) && q.color.iter().chain(&q.tag).all(|v| v.is_finite()), "{} at {}", row.boss, show.age);
                        }
                    };
                    (0..4).for_each(|others| {
                        play_among(row, end, &stage, others, see);
                    });
                }
            }
        }
    }

    fn letters(page: &Page) -> Vec<&Quad> {
        page.quads.iter().filter(|q| q.tag[0] == Part::Face as u8 as f32).collect()
    }

    #[test]
    fn every_line_stands_level_and_whole_before_it_does_anything() {
        for row in ROWS {
            let need = fill(row.trial().tell, "you").chars().filter(|c| *c != ' ').count();
            let mut plain = 0;
            play(row, Phase::Missed, &stage(1280.0, 800.0), |show, page| {
                if (0.55..row.hold).contains(&show.age) {
                    plain += 1;
                    let faces = letters(page);
                    // The grave's line is two halves closed up.
                    assert_eq!(faces.len(), need * if row.kind == Kind::Grave { 2 } else { 1 }, "{}", row.boss);
                    for q in faces {
                        assert!((q.p[0].y - q.p[1].y).abs() < 1.5 && q.color[3] > 0.95, "{} is not plain at {}", row.boss, show.age);
                    }
                }
            });
            assert!(plain >= 4, "{} never stands still", row.boss);
        }
        assert_eq!(row_of("briarlord", 0).map(|r| r.hold), Some(3.0));
    }

    /// The briar, jaws, spores and chair reach for a hero and the breath for the boss, by design.
    #[test]
    fn a_settled_line_keeps_clear_of_the_bar_and_the_party() {
        let stage = stage(1280.0, 800.0);
        for row in ROWS.iter().filter(|r| !matches!(r.kind, Kind::Thorn | Kind::Jaw | Kind::Breath | Kind::Spore | Kind::Seat)) {
            play(row, Phase::Missed, &stage, |show, page| {
                // A plate knocked off falls where it likes.
                if show.age > row.hold + 0.8 && show.phase() == Phase::Open && show.bared() == 0 {
                    for q in letters(page) {
                        for p in q.p {
                            assert!(p.y > stage.top - 12.0 && p.y < 800.0 * 0.62, "{} has a letter at {p} at {}", row.boss, show.age);
                        }
                    }
                }
            });
        }
    }

    #[test]
    fn a_lone_hero_s_lunge_does_not_swing_the_briar_round() {
        let starts = |x: f32| {
            let stage = Stage { marked: Some(Spot { at: Vec2::new(x, 560.0), tall: 55.0 }), ..stage(1280.0, 800.0) };
            let mut at = 0.0;
            play(row_of("briarlord", 0).unwrap(), Phase::Missed, &stage, |show, page| {
                if show.phase() == Phase::Open && show.age > 6.0 {
                    at = letters(page)[0].p[0].x;
                }
            });
            at
        };
        assert!((starts(630.0) - starts(650.0)).abs() < 40.0);
    }

    #[test]
    fn the_briar_points_at_the_hero_it_is_for() {
        let row = row_of("briarlord", 0).unwrap();
        for x in [0.18, 0.4, 0.62, 0.85] {
            let mut stage = stage(1280.0, 800.0);
            let hero = Vec2::new(1280.0 * x, 560.0);
            stage.marked = Some(Spot { at: hero, tall: 55.0 });
            let mut nearest = f32::MAX;
            play(row, Phase::Missed, &stage, |show, page| {
                if show.phase() == Phase::Open && show.age > 6.0 {
                    let tip = page.quads.iter().filter(|q| q.tag[0] == Part::Thorn as u8 as f32).flat_map(|q| q.p);
                    nearest = tip.fold(nearest, |n, p| n.min(p.distance(hero)));
                }
            });
            assert!(nearest < 75.0, "a hero at {x} is missed by {nearest}");
        }
        // A hero behind the allies' panel is reached from below, where there is room to read.
        let mut stage = stage(1280.0, 800.0);
        stage.boss = Some(Spot { at: Vec2::new(640.0, 370.0), tall: 40.0 });
        stage.marked = Some(Spot { at: Vec2::new(640.0, 285.0), tall: 35.0 });
        play(row, Phase::Missed, &stage, |show, page| {
            if show.phase() == Phase::Open && show.age > 6.0 {
                assert!(letters(page).iter().flat_map(|q| q.p).all(|p| p.y > 262.0), "under the panel at {}", show.age);
            }
        });
    }

    #[test]
    fn what_the_party_does_shows() {
        // Five blows wanted, three landed: two plates.
        let row = row_of("rustfang", 0).unwrap();
        let mut show = Show::new(row, &input(row), "you", 0);
        for _ in 0..90 {
            show.step(1.0 / 30.0, Some(&input(row)), |_| {});
        }
        for progress in [0.2, 0.4, 0.6] {
            show.step(1.0 / 30.0, Some(&WordsInput { progress, ..input(row) }), |_| {});
            (0..3).for_each(|_| show.step(1.0 / 30.0, Some(&WordsInput { progress, ..input(row) }), |_| {}));
            assert!(show.kick > 0.6);
        }
        assert_eq!((show.chunks(), show.bared()), (5, 3));
        let row = row_of("miredrowned", 0).unwrap();
        let level = |progress| {
            let mut show = Show::new(row, &WordsInput { left: 0.4, progress, ..input(row) }, "you", 0);
            (0..120).for_each(|_| show.step(1.0 / 30.0, Some(&WordsInput { left: 0.4, progress, ..input(row) }), |_| {}));
            water_level(&scene(&show, &stage(1280.0, 800.0)))
        };
        assert!(level(0.8) > level(0.0) + 15.0);
    }

    fn after(show: &mut Show, secs: f32, now: &WordsInput) -> Vec<Cue> {
        let mut cues = vec![];
        (0..(secs * 30.0) as u32).for_each(|_| show.step(1.0 / 30.0, Some(now), |c| cues.push(c)));
        cues
    }

    fn drawn(show: &Show, part: Part) -> Vec<Quad> {
        let mut page = Page::default();
        compose(show, &stage(1280.0, 800.0), &mut page);
        page.quads.iter().filter(|q| q.tag[0] == part as u8 as f32 && q.color[3] > 0.02).copied().collect()
    }

    #[test]
    fn a_plate_hangs_open_and_the_first_one_up_is_the_first_to_drop() {
        let row = row_of("rustfang", 0).unwrap();
        let at = |progress| WordsInput { goal: 4, progress, ..input(row) };
        let mut show = Show::new(row, &at(0.0), "you", 0);
        after(&mut show, 3.0, &at(0.0));
        let tops = |show: &Show| drawn(show, Part::Plate).iter().map(|q| q.p[0].y.min(q.p[1].y)).collect::<Vec<_>>();
        let line = tops(&show)[0];
        let high = |show: &Show| tops(show).iter().filter(|y| **y < line - 30.0).count();
        after(&mut show, 1.0, &at(0.25));
        after(&mut show, 1.0, &at(0.5));
        assert_eq!((high(&show), tops(&show).len()), (2, 4), "a lifted plate left the line");
        let first = show.pieces[0].at;
        assert!(after(&mut show, 1.0, &at(0.25)).contains(&Cue::PlatesClang), "it dropped in silence");
        assert_eq!(high(&show), 1);
        assert!(!show.pieces[0].off && show.pieces[1].off && show.pieces[0].at > first);
    }

    #[test]
    fn the_jaws_give_only_while_the_hero_in_them_is_braced() {
        let row = row_of("ironmaw", 0).unwrap();
        let gape = |braced: bool, progress| {
            let guarded = if braced { vec!["h".to_string()] } else { vec![] };
            let now = WordsInput { left: 0.4, progress, guarded, ..input(row) };
            let mut show = Show::new(row, &now, "you", 0);
            after(&mut show, 4.0, &now);
            let teeth = drawn(&show, Part::Tooth);
            let y = |q: &Quad| q.p.iter().map(|p| p.y).sum::<f32>() / 4.0;
            let (least, most) = teeth.iter().map(y).fold((f32::MAX, 0.0f32), |(a, b), v| (a.min(v), b.max(v)));
            most - least
        };
        assert!(gape(true, 0.0) > gape(false, 0.0) + 20.0);
        assert!(gape(true, 0.6) > gape(true, 0.0) + 20.0);
        assert!((gape(false, 0.6) - gape(false, 0.0)).abs() < 5.0, "they opened with nobody braced");
    }

    #[test]
    fn a_held_breath_is_not_a_drawn_one() {
        let row = row_of("ashenleviathan", 2).unwrap();
        let (draw, hold) = (WordsInput { left: 0.2, ..input(row) }, WordsInput { left: 1.0, holding: true, ..input(row) });
        let mut show = Show::new(row, &draw, "you", 0);
        assert!(after(&mut show, 4.0, &draw).contains(&Cue::BreathIn));
        let (streaks, small) = (drawn(&show, Part::Strip).len(), letters_wide(&show));
        let cues = after(&mut show, 2.0, &hold);
        assert_eq!(cues.iter().filter(|c| **c == Cue::Hush).count(), 1, "it turns with one sound");
        assert!(!cues.contains(&Cue::BreathIn), "still drawing");
        assert!(streaks > 0 && drawn(&show, Part::Strip).is_empty());
        assert!(letters_wide(&show) > small * 1.5);
    }

    fn letters_wide(show: &Show) -> f32 {
        drawn(show, Part::Face).iter().map(|q| q.p[0].distance(q.p[1])).sum()
    }

    #[test]
    fn the_clock_runs_smoothly_between_whole_seconds() {
        for window in [8.0f32, 12.0, 45.0] {
            let row = row_of("miredrowned", 0).unwrap();
            let mut show = Show::new(row, &input(row), "you", 0);
            let (mut last, mut told, mut rates) = (1.0f32, 1.0f32, vec![]);
            while show.age < window - 0.05 {
                told = (window - show.age).ceil() / window;
                show.step(1.0 / 60.0, Some(&WordsInput { left: told, ..input(row) }), |_| {});
                assert!(show.left <= last + 1e-5 && show.left > told - 1.0 / window - 1e-4, "{} told {told} at {}", show.left, show.age);
                if show.age > 2.5 {
                    rates.push((last - show.left) * window * 60.0);
                }
                last = show.left;
            }
            let (least, most) = rates.iter().fold((f32::MAX, 0.0f32), |(a, b), r| (a.min(*r), b.max(*r)));
            assert!(least > 0.7 && most < 1.3, "a second passes at {least}..{most} times its speed");
            // A stopped clock is waited for, not run out.
            (0..600).for_each(|_| show.step(1.0 / 60.0, Some(&WordsInput { left: told, ..input(row) }), |_| {}));
            assert!(show.left > told - 1.0 / window - 1e-4);
        }
    }

    #[test]
    fn a_blow_is_a_plate_however_coarse_the_progress() {
        let row = row_of("rustfang", 0).unwrap();
        for goal in 2..=10u32 {
            let mut show = Show::new(row, &WordsInput { goal, ..input(row) }, "you", 0);
            for blow in 0..goal {
                let progress = (blow as f32 / goal as f32 * 10.0 + 1e-3).floor() / 10.0;
                show.step(0.02, Some(&WordsInput { goal, progress, ..input(row) }), |_| {});
                assert_eq!(show.bared(), blow as usize, "{blow} of {goal}");
            }
        }
    }

    /// A miss must show no bare letter and be covered again within a fifth of a second.
    #[test]
    fn a_miss_is_shut_where_an_answer_is_bare() {
        for boss in ["rustfang", "ashenleviathan"] {
            let row = row_of(boss, 0).unwrap();
            let covers = |page: &Page| page.quads.iter().filter(|q| [Part::Plate, Part::Scale].iter().any(|p| q.tag[0] == *p as u8 as f32) && q.color[3] > 0.5).count();
            let mut whole = 0;
            for end in [Phase::Missed, Phase::Answered] {
                let mut seen = 0;
                play(row, end, &stage(1280.0, 800.0), |show, page| {
                    if show.phase() == Phase::Open && show.bared() == 0 {
                        whole = whole.max(covers(page));
                    }
                    let Some(over) = show.over else { return };
                    // Steel wears its coat at 1, hide at 0.
                    let coat = if row.kind == Kind::Plate { 1.0 } else { 0.0 };
                    let bare = letters(page).iter().filter(|q| q.tag[1] != coat && q.color[3] > 0.5).count();
                    let burnt = letters(page).iter().filter(|q| q.tag[2] > 0.5).count();
                    if (0.22..0.55).contains(&over) {
                        seen += 1;
                        let all = show.line.glyphs.len();
                        if end == Phase::Missed {
                            assert_eq!((bare, burnt, covers(page)), (0, if over > 0.3 { all } else { burnt }, whole), "{boss} at {over}");
                        } else {
                            assert_eq!((bare, burnt), (all, 0), "{boss} at {over}");
                        }
                    }
                });
                assert!(seen > 5);
            }
        }
    }

    #[test]
    fn in_a_crowd_the_jaws_show_who_they_hold() {
        let row = row_of("ironmaw", 0).unwrap();
        let mut stage = stage(1280.0, 800.0);
        stage.boss = Some(Spot { at: Vec2::new(640.0, 370.0), tall: 40.0 });
        let heroes = [Vec2::new(640.0, 270.0), Vec2::new(450.0, 320.0), Vec2::new(700.0, 480.0)];
        for (hero, others) in heroes.into_iter().flat_map(|h| (1..4).map(move |n| (h, n))) {
            stage.marked = Some(Spot { at: hero, tall: 33.0 });
            // Below everybody, or right of the boss under the panel.
            let clear = if others == 3 { Rect::new(0.0, 480.0, 1280.0, 800.0) } else { Rect::new(690.0, 280.0, 1280.0, 530.0) };
            let mut drawn = Rect::EMPTY;
            play_among(row, Phase::Missed, &stage, others, |show, page| {
                if show.phase() == Phase::Open && show.age > row.hold + 0.8 {
                    let of = |part: Part| page.quads.iter().filter(move |q| q.tag[0] == part as u8 as f32);
                    assert_eq!(of(Part::Held).count(), 1);
                    for p in letters(page).iter().flat_map(|q| q.p).chain(of(Part::Held).flat_map(|q| q.p)) {
                        drawn = drawn.union_point(p);
                    }
                    let near = of(Part::Tooth).filter(|q| q.p[0].distance(hero) < 90.0).count();
                    assert_eq!(near, 10, "no teeth round the hero at {hero}");
                }
            });
            assert!(clear.contains(drawn.min) && clear.contains(drawn.max), "{drawn:?} with {others}");
        }
    }

    #[test]
    fn a_boss_that_falls_mid_line_takes_its_words_with_it() {
        let row = &ROWS[0];
        let mut show = Show::new(row, &input(row), "you", 0);
        show.step(0.1, Some(&input(row)), |_| {});
        (0..12).for_each(|_| show.step(0.05, None, |c| panic!("{c:?} after the boss fell")));
        assert!(show.finished());
    }

    #[test]
    fn the_numbers_match_the_shader() {
        let src = include_str!("../assets/shaders/boss_words.wesl");
        let number = |name: &str| -> f32 {
            let line = src.lines().find(|l| l.starts_with(&format!("const {name}:"))).unwrap_or_else(|| panic!("no {name} in the shader"));
            line.split('=').nth(1).unwrap().trim().trim_end_matches(';').parse().unwrap()
        };
        for row in ROWS {
            let name = format!("KIND_{:?}", row.kind).to_uppercase();
            assert_eq!(number(&name), row.kind as u8 as f32, "{name}");
        }
        use Part::*;
        let parts = [
            None, Halo, Face, Plain, Ghost, Flame, Body, Strip, Cover, Dark, Pool, Bubble, Plate, Tooth, Scale, Spark, Tear, Thorn, Note,
            Glow, Ring, Held, Link, Feather, Soil, Eye, Bowl,
        ];
        for part in parts {
            let name = format!("PART_{part:?}").to_uppercase();
            assert_eq!(number(&name), part as u8 as f32, "{name}");
            // A constant nothing reads is a prop that draws nothing.
            assert!(part == None || src.contains(&format!("part == {name}")), "{name} is never painted");
        }
        assert_eq!(src.matches("const PART_").count(), parts.len());
        let kinds: std::collections::HashSet<u8> = ROWS.iter().map(|r| r.kind as u8).collect();
        assert_eq!(src.matches("const KIND_").count(), kinds.len());
        assert_eq!((number("COLS"), number("ROWS")), (glyphs::COLS as f32, glyphs::ROWS as f32));
    }

    #[test]
    fn nothing_outlives_the_fight() {
        use crate::sfx::{stop_sfx, Voice};
        let mut app = App::new();
        app.init_resource::<BossWords>().init_resource::<Sfx>();
        app.add_systems(Update, (crate::netglue::despawn::<WordsPage>, reset_boss_words, stop_sfx));
        app.world_mut().spawn(WordsPage);
        app.world_mut().spawn(Voice(Cue::Wave));
        let mut words = app.world_mut().resource_mut::<BossWords>();
        words.input = Some(input(&ROWS[0]));
        words.show = Some(Show::new(&ROWS[0], &input(&ROWS[0]), "you", 0));
        words.risen.insert("stone".into(), 1.0);
        app.world_mut().resource_mut::<Sfx>().play(Cue::Wave);
        app.update();
        let world = app.world_mut();
        assert_eq!(world.query::<&WordsPage>().iter(world).count(), 0);
        assert_eq!(world.query::<&Voice>().iter(world).count(), 0);
        let words = world.resource::<BossWords>();
        assert!(words.input.is_none() && words.show.is_none() && words.drawn.is_none() && words.risen.is_empty());
        assert!(world.resource::<Sfx>().asked().is_empty());
        let hooks = concat!(include_str!("main.rs"), include_str!("sound.rs"));
        for hook in ["despawn::<boss_words::WordsPage>", "boss_words::reset_boss_words", "sfx::stop_sfx"] {
            assert!(hooks.contains(hook), "nothing runs {hook}");
        }
    }

    #[test]
    fn a_headstone_breaks_in_order() {
        assert_eq!([60, 45, 30, 10, 0].map(|hp| stone_stage(hp, 60)), [0, 1, 2, 3, 3]);
    }
}
