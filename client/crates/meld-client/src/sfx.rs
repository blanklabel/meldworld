//! One-shot sound cues. Every file is synthesized by `client/scripts/make_sfx.py`, levelled
//! alike; [`Cue::spec`] is where a cue is made louder, quieter or more important in the game.
//! What each cue is FOR is `docs/proposals/sound.md`, and what asks for it is `sound.rs`.
//!
//! Ask with [`Sfx::play`]. **A cue never stacks on itself**: a long one asked again while it is
//! still sounding does nothing (which is also how a bed, bubbles or a song, repeats: ask every
//! frame), and a short one starts over instead of doubling.

use bevy::audio::{AudioSinkPlayback, PlaybackMode, Volume};
use bevy::prelude::*;

use crate::volume::{Knob, Volumes};

/// The music sits at 0.5 of files mastered near full scale; the cues are mastered lower.
const VOLUME: f32 = 0.8;

macro_rules! cues {
    ($($name:ident = $file:literal,)*) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub(crate) enum Cue { $($name,)* }

        impl Cue {
            pub(crate) const ALL: &'static [Cue] = &[$(Cue::$name,)*];

            pub(crate) fn file(self) -> &'static str {
                match self { $(Cue::$name => $file,)* }
            }
        }
    };
}

cues! {
    ThornCreak = "thorn_creak",
    ThornLash = "thorn_lash",
    ThornWither = "thorn_wither",
    Song = "song",
    SongFalter = "song_falter",
    SongSwell = "song_swell",
    FireWhoosh = "fire_whoosh",
    FireBed = "fire_bed",
    FireFlare = "fire_flare",
    FireBurst = "fire_burst",
    FireOut = "fire_out",
    Hush = "hush",
    HushJolt = "hush_jolt",
    HushLift = "hush_lift",
    HushSeal = "hush_seal",
    CryptGrind = "crypt_grind",
    StoneCrack = "stone_crack",
    StoneShatter = "stone_shatter",
    GraveMoan = "grave_moan",
    Bubbles = "bubbles",
    WaterDrop = "water_drop",
    Wave = "wave",
    Howl = "howl",
    ShadeTear = "shade_tear",
    ShadeFade = "shade_fade",
    PlatesClang = "plates_clang",
    PlateHit = "plate_hit",
    PlatesFall = "plates_fall",
    PlatesLock = "plates_lock",
    ScalesClose = "scales_close",
    ScaleBreak = "scale_break",
    BreathIn = "breath_in",
    BreathChoke = "breath_choke",
    BreathBlast = "breath_blast",
    JawsSnap = "jaws_snap",
    JawsStrain = "jaws_strain",
    JawsBreak = "jaws_break",
    JawsCrunch = "jaws_crunch",
    FoldShut = "fold_shut",
    Weep = "weep",
    Rain = "rain",
    CrackWide = "crack_wide",
    StoneSettle = "stone_settle",
    SignalBell = "signal_bell",
    TrainBed = "train_bed",
    TrainPass = "train_pass",
    TrainHit = "train_hit",
    CogWind = "cog_wind",
    CogSnap = "cog_snap",
    PodSplit = "pod_split",
    PodWither = "pod_wither",
    SporeBloom = "spore_bloom",
    Goblet = "goblet",
    Gulp = "gulp",
    Gorge = "gorge",
    Tick = "tick",
    Rewind = "rewind",
    MomentPass = "moment_pass",
    SlimeRoll = "slime_roll",
    SlimeHop = "slime_hop",
    SlimePop = "slime_pop",
    SlimeHome = "slime_home",
    SlimeSulk = "slime_sulk",
    SlimeCall = "slime_call",
    SlimeForm = "slime_form",
    UiMove = "ui_move",
    UiPress = "ui_press",
    UiRefuse = "ui_refuse",
    UiOpen = "ui_open",
    UiClose = "ui_close",
    Buy = "buy",
    Coins = "coins",
    Equip = "equip",
    Anvil = "anvil",
    AnvilMiss = "anvil_miss",
    Brew = "brew",
    Lullaby = "lullaby",
    Snore = "snore",
    StepStone = "step_stone",
    StepGrass = "step_grass",
    StepSand = "step_sand",
    StepSnow = "step_snow",
    StepMud = "step_mud",
    StepMetal = "step_metal",
    DoorOpen = "door_open",
    Stairs = "stairs",
    Trap = "trap",
    Disarm = "disarm",
    ChestOpen = "chest_open",
    Gather = "gather",
    Pickup = "pickup",
    Notice = "notice",
    LootCommon = "loot_common",
    LootRare = "loot_rare",
    LootEpic = "loot_epic",
    LootLegendary = "loot_legendary",
    FightStart = "fight_start",
    Ambush = "ambush",
    Surprise = "surprise",
    HitBlunt = "hit_blunt",
    HitSlash = "hit_slash",
    HitPierce = "hit_pierce",
    HitWater = "hit_water",
    HitIce = "hit_ice",
    HitFire = "hit_fire",
    HitLightning = "hit_lightning",
    HitWind = "hit_wind",
    HitEarth = "hit_earth",
    HitPoison = "hit_poison",
    HitHoly = "hit_holy",
    HitDark = "hit_dark",
    HitMind = "hit_mind",
    HitHeavy = "hit_heavy",
    Crit = "crit",
    Weak = "weak",
    Resist = "resist",
    Miss = "miss",
    Guard = "guard",
    Counter = "counter",
    Heal = "heal",
    Barrier = "barrier",
    Boon = "boon",
    Cure = "cure",
    AilVenom = "ail_venom",
    AilBind = "ail_bind",
    AilSenses = "ail_senses",
    AilMind = "ail_mind",
    TurnReady = "turn_ready",
    Surge = "surge",
    Knock = "knock",
    Stagger = "stagger",
    FoeDown = "foe_down",
    HeroDown = "hero_down",
    Raised = "raised",
    LowHealth = "low_health",
    Drink = "drink",
    Throw = "throw",
    WindUp = "wind_up",
    Focus = "focus",
    BigCall = "big_call",
    Victory = "victory",
    LevelUp = "level_up",
    Defeat = "defeat",
    Unlock = "unlock",
    Home = "home",
    FloorClear = "floor_clear",
    ClockLow = "clock_low",
    ClockToll = "clock_toll",
    Rumble = "rumble",
    Joined = "joined",
    Fled = "fled",
}

/// Who gives way when too much is sounding: the least of these goes first.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) enum Rank {
    /// Feet and the cursor: heard constantly, missed never.
    Step,
    /// Colour laid over something else that already sounded.
    Detail,
    Blow,
    /// News the player has to act on.
    Call,
    /// A moment. The music steps back for as long as it lasts.
    Moment,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Spec {
    pub(crate) knob: Knob,
    /// Beside a boss's move, which is 1.0.
    pub(crate) level: f32,
    pub(crate) rank: Rank,
    /// How far pitch may wander each time, so a repeat does not grate: 0.05 is about a semitone.
    pub(crate) vary: f32,
    /// Seconds before the same cue may start over. Endless: never while it still sounds.
    pub(crate) again: f32,
}

const fn fx(level: f32, rank: Rank, vary: f32) -> Spec {
    let again = match rank {
        Rank::Step => 0.12,
        Rank::Detail | Rank::Blow => 0.07,
        Rank::Call => 0.25,
        Rank::Moment => f32::INFINITY,
    };
    Spec { knob: Knob::Effects, level, rank, vary, again }
}

const fn ui(level: f32, rank: Rank, vary: f32) -> Spec {
    Spec { knob: Knob::Interface, again: 0.04, ..fx(level, rank, vary) }
}

impl Spec {
    /// A key held or mashed against something that says no.
    const fn every(self, again: f32) -> Spec {
        Spec { again, ..self }
    }
}

impl Cue {
    /// `scripts/check_sfx.py` reads these levels to add up the busiest moments.
    #[rustfmt::skip]
    pub(crate) fn spec(self) -> Spec {
        use Cue::*;
        use Rank::*;
        match self {
            UiMove => ui(0.48, Step, 0.03),
            UiPress => ui(0.71, Detail, 0.03),
            UiRefuse => ui(1.25, Call, 0.0).every(0.4),
            UiOpen => ui(0.85, Detail, 0.03),
            UiClose => ui(1.20, Detail, 0.03),
            Buy => ui(0.87, Detail, 0.03),
            Coins => ui(0.68, Detail, 0.03),
            Equip => ui(0.87, Detail, 0.03),
            Anvil => fx(0.61, Blow, 0.04),
            AnvilMiss => fx(1.45, Blow, 0.04),
            Brew => fx(0.74, Detail, 0.03),
            Lullaby => fx(0.90, Moment, 0.0),
            Snore => fx(0.85, Call, 0.06),
            StepStone => fx(0.38, Step, 0.06),
            StepGrass => fx(0.28, Step, 0.06),
            StepSand => fx(0.31, Step, 0.06),
            StepSnow => fx(0.27, Step, 0.06),
            StepMud => fx(0.60, Step, 0.06),
            StepMetal => fx(0.61, Step, 0.06),
            DoorOpen => fx(1.45, Blow, 0.03),
            Stairs => fx(0.81, Detail, 0.03),
            Trap => fx(0.74, Call, 0.03),
            Disarm => fx(0.98, Detail, 0.03),
            ChestOpen => fx(0.88, Blow, 0.03),
            Gather => fx(0.73, Detail, 0.03),
            Pickup => fx(1.00, Detail, 0.03),
            Notice => fx(1.13, Call, 0.03),
            LootCommon => fx(0.82, Detail, 0.0),
            LootRare => fx(0.91, Detail, 0.0),
            LootEpic => fx(1.11, Call, 0.0),
            LootLegendary => fx(0.85, Moment, 0.0),
            FightStart => fx(0.90, Call, 0.0),
            Ambush => fx(0.96, Moment, 0.0),
            Surprise => fx(0.76, Call, 0.0),
            HitBlunt => fx(1.15, Blow, 0.05),
            HitSlash => fx(0.74, Blow, 0.05),
            HitPierce => fx(1.17, Blow, 0.05),
            HitWater => fx(0.81, Blow, 0.05),
            HitIce => fx(0.72, Blow, 0.05),
            HitFire => fx(0.64, Blow, 0.05),
            HitLightning => fx(0.97, Blow, 0.05),
            HitWind => fx(0.97, Blow, 0.05),
            HitEarth => fx(0.75, Blow, 0.05),
            HitPoison => fx(1.26, Blow, 0.05),
            HitHoly => fx(0.70, Blow, 0.05),
            HitDark => fx(1.18, Blow, 0.05),
            HitMind => fx(1.05, Blow, 0.05),
            HitHeavy => fx(1.00, Blow, 0.05),
            Crit => fx(0.75, Blow, 0.03),
            Weak => fx(0.64, Detail, 0.03),
            Resist => fx(1.14, Detail, 0.03),
            Miss => fx(0.66, Detail, 0.03),
            Guard => fx(0.79, Detail, 0.03),
            Counter => fx(1.21, Blow, 0.03),
            Heal => fx(0.95, Detail, 0.03),
            Barrier => fx(1.02, Detail, 0.03),
            Boon => fx(1.05, Detail, 0.03),
            Cure => fx(0.71, Detail, 0.03),
            AilVenom => fx(1.43, Detail, 0.03),
            AilBind => fx(0.88, Detail, 0.03),
            AilSenses => fx(0.70, Detail, 0.03),
            AilMind => fx(0.62, Detail, 0.03),
            TurnReady => fx(0.51, Call, 0.0),
            Surge => fx(0.83, Call, 0.0),
            Knock => fx(1.14, Blow, 0.03),
            Stagger => fx(0.84, Blow, 0.03),
            FoeDown => fx(0.79, Blow, 0.03),
            HeroDown => fx(1.34, Moment, 0.0),
            Raised => fx(0.89, Call, 0.0),
            LowHealth => fx(1.45, Call, 0.0),
            Drink => fx(1.26, Detail, 0.03),
            Throw => fx(0.70, Detail, 0.03),
            WindUp => fx(1.42, Call, 0.03),
            Focus => fx(0.86, Detail, 0.03),
            BigCall => fx(1.15, Moment, 0.0),
            Victory => fx(0.87, Moment, 0.0),
            LevelUp => fx(0.80, Moment, 0.0),
            Defeat => fx(1.19, Moment, 0.0),
            Unlock => fx(0.91, Moment, 0.0),
            Home => fx(0.80, Moment, 0.0),
            FloorClear => fx(0.82, Moment, 0.0),
            ClockLow => fx(0.82, Call, 0.0),
            ClockToll => fx(1.0, Call, 0.0).every(1.0),
            Rumble => fx(0.9, Detail, 0.05).every(2.5),
            Joined => ui(0.74, Call, 0.0),
            Fled => fx(0.99, Call, 0.03),
            // A boss's own moves (`boss_words`): nothing outranks or alters them but a moment.
            _ => Spec { again: f32::INFINITY, ..fx(1.0, Call, 0.0) },
        }
    }

    /// One of a boss's own moves, which belongs to the fight and ends with it.
    pub(crate) fn of_a_boss(self) -> bool {
        (self as usize) < Cue::UiMove as usize
    }
}

pub(crate) const MAX_VOICES: usize = 14;

/// What the music drops to under a [`Rank::Moment`], as a share of itself.
const DUCK: f32 = 0.45;

#[derive(Resource, Default)]
pub(crate) struct Sfx {
    asked: Vec<Cue>,
    force: Vec<f32>,
    /// Loaded once, so no first cue is late.
    files: Vec<Handle<AudioSource>>,
    /// Asked for, but not until so many seconds from now.
    later: Vec<(Cue, f32)>,
    /// Counts cues played, and so what the next one's small variation is.
    played: u32,
}

impl Sfx {
    pub(crate) fn play(&mut self, cue: Cue) {
        self.play_at(cue, 1.0);
    }

    /// After `secs`: for news that belongs to a moment but should not talk over it.
    pub(crate) fn play_in(&mut self, cue: Cue, secs: f32) {
        self.later.push((cue, secs));
    }

    /// The same cue, softer. The loudest asked for in a frame is the one heard.
    pub(crate) fn play_at(&mut self, cue: Cue, force: f32) {
        match self.asked.iter().position(|c| *c == cue) {
            Some(i) => self.force[i] = self.force[i].max(force),
            None => {
                self.asked.push(cue);
                self.force.push(force);
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn asked(&self) -> &[Cue] {
        &self.asked
    }

    #[cfg(test)]
    pub(crate) fn later(&self) -> Vec<Cue> {
        self.later.iter().map(|(c, _)| *c).collect()
    }
}

/// A cue that is sounding. Bevy despawns it when it ends; [`stop_sfx`] when the fight does.
#[derive(Component)]
pub(crate) struct Voice(pub(crate) Cue);

pub(crate) fn load_sfx(mut sfx: ResMut<Sfx>, assets: Res<AssetServer>) {
    if sfx.files.is_empty() {
        sfx.files = Cue::ALL.iter().map(|c| assets.load(format!("sfx/{}.ogg", c.file()))).collect();
    }
}

#[derive(Component)]
pub(crate) struct Sounding {
    level: f32,
    since: f32,
}

/// What to do about one asked cue, given what is sounding: `(cue, seconds it has sounded)`.
#[derive(PartialEq, Debug)]
enum Verdict {
    Play,
    /// Cut the voice at this index and take its place.
    Instead(usize),
    Skip,
}

fn judge(cue: Cue, sounding: &[(Cue, f32)]) -> Verdict {
    let spec = cue.spec();
    if let Some(i) = sounding.iter().position(|(c, _)| *c == cue) {
        return if sounding[i].1 >= spec.again { Verdict::Instead(i) } else { Verdict::Skip };
    }
    if sounding.len() < MAX_VOICES {
        return Verdict::Play;
    }
    let least = (0..sounding.len())
        .min_by(|&a, &b| {
            let (a, b) = (sounding[a], sounding[b]);
            a.0.spec().rank.cmp(&b.0.spec().rank).then(b.1.total_cmp(&a.1))
        })
        .expect("full");
    if sounding[least].0.spec().rank <= spec.rank { Verdict::Instead(least) } else { Verdict::Skip }
}

/// -1..1, different for every cue played and the same every run.
fn wander(n: u32) -> f32 {
    let mut x = n.wrapping_mul(0x9e37_79b9) ^ 0x5bd1_e995;
    x ^= x >> 15;
    x = x.wrapping_mul(0x85eb_ca6b);
    x ^= x >> 13;
    (x % 2001) as f32 / 1000.0 - 1.0
}

pub(crate) fn play_sfx(
    mut commands: Commands,
    mut sfx: ResMut<Sfx>,
    volumes: Res<Volumes>,
    time: Res<Time>,
    voices: Query<(Entity, &Voice, Option<&Sounding>)>,
) {
    let dt = time.delta_secs();
    for (cue, wait) in std::mem::take(&mut sfx.later) {
        if wait <= dt { sfx.play(cue) } else { sfx.later.push((cue, wait - dt)) }
    }
    if sfx.asked.is_empty() {
        return;
    }
    let now = time.elapsed_secs();
    let mut live: Vec<(Entity, Cue, f32)> =
        voices.iter().map(|(e, v, s)| (e, v.0, s.map_or(0.0, |s| now - s.since))).collect();
    let force = std::mem::take(&mut sfx.force);
    let mut asked: Vec<(Cue, f32)> = std::mem::take(&mut sfx.asked).into_iter().zip(force).collect();
    // A boss winding up says so in its own voice.
    if asked.iter().any(|(c, _)| c.of_a_boss()) || live.iter().any(|v| v.1.of_a_boss()) {
        asked.retain(|(c, _)| *c != Cue::WindUp);
    }
    asked.sort_by_key(|(c, _)| std::cmp::Reverse(c.spec().rank));
    let crowd = crowd(asked.len() + live.iter().filter(|v| v.2 < TOGETHER).count());
    for (cue, force) in asked {
        let Some(file) = sfx.files.get(cue as usize).cloned() else { continue };
        let sounding: Vec<(Cue, f32)> = live.iter().map(|v| (v.1, v.2)).collect();
        match judge(cue, &sounding) {
            Verdict::Skip => continue,
            Verdict::Instead(i) => commands.entity(live.remove(i).0).despawn(),
            Verdict::Play => {}
        }
        sfx.played = sfx.played.wrapping_add(1);
        let (spec, w) = (cue.spec(), wander(sfx.played));
        let level = VOLUME * spec.level * force * crowd * (1.0 - spec.vary * 2.0 * wander(!sfx.played).abs());
        debug!("sfx: {}", cue.file());
        let voice = commands
            .spawn((
                Voice(cue),
                Sounding { level, since: now },
                AudioPlayer(file),
                PlaybackSettings {
                    mode: PlaybackMode::Despawn,
                    volume: Volume::Linear(level * volumes.gain(spec.knob)),
                    speed: 1.0 + spec.vary * w,
                    ..default()
                },
            ))
            .id();
        live.push((voice, cue, 0.0));
    }
}

/// Cues this close together, in seconds, are one event seen from several sides.
const TOGETHER: f32 = 0.15;

/// Each of several cues at once gives a little: a blow, its weight, its crit and the body falling
/// are not four times as loud as one.
fn crowd(asked: usize) -> f32 {
    1.0 / (asked.max(1) as f32).powf(0.46)
}

/// A slider moved while something is sounding is heard on it at once.
pub(crate) fn follow_volumes(volumes: Res<Volumes>, mut voices: Query<(&Voice, &Sounding, &mut AudioSink)>) {
    if !volumes.is_changed() {
        return;
    }
    for (v, s, mut sink) in &mut voices {
        sink.set_volume(Volume::Linear(s.level * volumes.gain(v.0.spec().knob)));
    }
}

pub(crate) fn duck<'a>(voices: impl Iterator<Item = &'a Voice>) -> f32 {
    if voices.into_iter().any(|v| v.0.spec().rank == Rank::Moment) { DUCK } else { 1.0 }
}

/// The fight is over: whatever its boss was doing stops. The tally, a level and the menus
/// carry on, since they begin as the fight ends.
pub(crate) fn stop_sfx(mut commands: Commands, mut sfx: ResMut<Sfx>, voices: Query<(Entity, &Voice)>) {
    let keep: Vec<(Cue, f32)> =
        sfx.asked.iter().copied().zip(sfx.force.iter().copied()).filter(|(c, _)| !c.of_a_boss()).collect();
    (sfx.asked, sfx.force) = keep.into_iter().unzip();
    for (e, v) in &voices {
        if v.0.of_a_boss() {
            commands.entity(e).despawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::audio::Decodable;

    /// The files come from our own encoder, so "it exists" is not "it plays".
    #[test]
    fn every_cue_decodes_and_is_short_audible_and_unclipped() {
        for cue in Cue::ALL {
            let path = format!("{}/assets/sfx/{}.ogg", env!("CARGO_MANIFEST_DIR"), cue.file());
            let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
            assert!(bytes.len() < 40_000, "{path} is {} bytes", bytes.len());
            let samples: Vec<f32> = AudioSource { bytes: bytes.into() }.decoder().collect();
            let secs = samples.len() as f32 / 32_000.0;
            assert!((0.3..4.5).contains(&secs), "{path} runs {secs} s");
            let peak = samples.iter().fold(0.0f32, |a, s| a.max(s.abs()));
            assert!((0.08..0.97).contains(&peak), "{path} peaks at {peak}");
        }
    }
    #[test]
    fn a_long_cue_waits_a_short_one_starts_over() {
        assert_eq!(judge(Cue::Song, &[(Cue::Song, 3.0)]), Verdict::Skip, "a bed stacked on itself");
        assert_eq!(judge(Cue::Victory, &[(Cue::Victory, 1.9)]), Verdict::Skip);
        assert_eq!(judge(Cue::HitSlash, &[(Cue::Heal, 0.1), (Cue::HitSlash, 0.3)]), Verdict::Instead(1));
        assert_eq!(judge(Cue::HitSlash, &[(Cue::HitSlash, 0.02)]), Verdict::Skip, "two at once are one");
    }

    #[test]
    fn a_full_house_gives_up_its_least_important_and_oldest_voice() {
        let mut full: Vec<(Cue, f32)> = Cue::ALL
            .iter()
            .filter(|c| c.spec().rank == Rank::Blow)
            .take(MAX_VOICES)
            .enumerate()
            .map(|(i, c)| (*c, i as f32 * 0.01))
            .collect();
        assert_eq!(full.len(), MAX_VOICES);
        assert_eq!(judge(Cue::HeroDown, &full), Verdict::Instead(MAX_VOICES - 1), "the oldest of equals goes");
        assert_eq!(judge(Cue::StepStone, &full), Verdict::Skip, "a footstep cut a blow short");
        full[3] = (Cue::StepStone, 0.0);
        assert_eq!(judge(Cue::HeroDown, &full), Verdict::Instead(3), "the footstep goes before any blow");
        full.pop();
        assert_eq!(judge(Cue::UiMove, &full), Verdict::Play);
    }

    fn app() -> App {
        let mut app = App::new();
        app.insert_resource(Sfx { files: vec![Handle::default(); Cue::ALL.len()], ..default() })
            .insert_resource(Volumes::default())
            .init_resource::<Time>()
            .add_systems(Update, play_sfx);
        app
    }

    fn sounding(app: &mut App) -> Vec<Cue> {
        app.world_mut().query::<&Voice>().iter(app.world()).map(|v| v.0).collect()
    }

    #[test]
    fn everything_at_once_stays_inside_the_limit_and_keeps_the_moments() {
        let mut app = app();
        for cue in Cue::ALL.iter().filter(|c| !c.of_a_boss()) {
            app.world_mut().resource_mut::<Sfx>().play(*cue);
        }
        app.update();
        let voices = sounding(&mut app);
        assert_eq!(voices.len(), MAX_VOICES);
        for cue in Cue::ALL.iter().filter(|c| c.spec().rank == Rank::Moment) {
            assert!(voices.contains(cue), "{cue:?} was crowded out by {voices:?}");
        }
        assert_eq!(duck(app.world_mut().query::<&Voice>().iter(app.world())), DUCK);
    }

    #[test]
    fn a_fight_ending_stops_its_boss_and_not_its_victory() {
        let mut app = app();
        app.add_systems(PostUpdate, stop_sfx);
        for cue in [Cue::Bubbles, Cue::Victory] {
            app.world_mut().resource_mut::<Sfx>().play(cue);
        }
        app.update();
        app.world_mut().resource_mut::<Sfx>().play(Cue::UiPress);
        app.update();
        let voices = sounding(&mut app);
        assert!(!voices.contains(&Cue::Bubbles) && voices.contains(&Cue::Victory) && voices.contains(&Cue::UiPress));
    }

    #[test]
    fn a_boss_winding_up_is_not_announced_twice() {
        let mut app = app();
        app.world_mut().resource_mut::<Sfx>().play(Cue::WindUp);
        app.world_mut().resource_mut::<Sfx>().play(Cue::BreathIn);
        app.update();
        assert_eq!(sounding(&mut app), vec![Cue::BreathIn]);
    }

    #[test]
    fn a_cue_put_off_waits_its_turn() {
        let mut app = app();
        app.world_mut().resource_mut::<Sfx>().play_in(Cue::Coins, 0.5);
        app.update();
        assert!(sounding(&mut app).is_empty());
        app.world_mut().resource_mut::<Time>().advance_by(std::time::Duration::from_secs_f32(0.6));
        app.update();
        assert_eq!(sounding(&mut app), vec![Cue::Coins]);
    }

    #[test]
    fn repeats_vary_a_little_and_never_much() {
        let far = (0..200).map(wander).fold(0.0f32, |a, w| a.max(w.abs()));
        assert!(far > 0.9 && far <= 1.0, "wander reaches {far}");
        for cue in Cue::ALL {
            let s = cue.spec();
            assert!((0.0..=0.06).contains(&s.vary), "{cue:?} would go out of tune");
            assert!(s.level > 0.1 && s.level * VOLUME < 1.25, "{cue:?} plays at {}", s.level);
        }
        assert!(crowd(1) == 1.0 && crowd(5) < 0.6);
    }

    /// A cue nothing asks for is a file nobody hears. The bosses' are asked for by `boss_words`.
    #[test]
    fn every_cue_is_asked_for_somewhere() {
        let asked = [include_str!("sound.rs"), include_str!("music.rs"), include_str!("inn.rs")]
            .map(|src| &src[..src.find("mod tests").expect("tests")])
            .concat();
        for cue in Cue::ALL.iter().filter(|c| !c.of_a_boss()) {
            assert!(asked.contains(&format!("Cue::{cue:?}")), "nothing plays {cue:?}");
        }
    }
}
