//! Background music, one looping track per screen, and one for having won. The tracks
//! (`assets/music/`) map to the game's contexts by name:
//! `party_screen` → Join/Lobby party building, `town` → The Last City,
//! `overworld` → the open world, `dungeon_*` → a dungeon floor of that biome, `battle` → combat,
//! `boss_*` → a fight against that named boss,
//! `victory` and `victory_boss` → a won fight. A single
//! [`update_music`] system swaps the audio entity only when the desired track actually
//! changes (so Join→Lobby, both party music, doesn't restart the track).

use bevy::audio::{AudioSinkPlayback, PlaybackMode, Volume};
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use meld_proto::bosses::BOSSES;
use meld_proto::delves::BELOW_FROM;
use meld_proto::regions::BIOMES;

use crate::sfx::{Cue, Sfx};
use crate::volume::{Knob, Volumes};
use crate::world_render::DungeonSceneRes;
use crate::{BattleData, LevelUpQueue, LootReport, Screen};

/// Which track a screen wants. Equality drives "should we swap?" in [`update_music`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Track {
    Party,
    Town,
    Overworld,
    /// A dungeon floor, by the biome it is built of or, for one of `OWN`, by its look. A floor
    /// of The Still Point goes by the boss waiting on it.
    Dungeon(&'static str),
    Battle,
    /// The fight against a named boss, by its key.
    Boss(&'static str),
    Victory,
    BossVictory,
}

/// Looks with music of their own, whatever biome they stand in.
const OWN: [&str; 4] = ["drowned_temple", "still_point", "gathering", CHASE];

/// The Rabbit Run's tune is not interrupted by the rabbit's fights.
const CHASE: &str = "rabbit_run";
/// What is played of it once the rabbit has got away so many times, and its beats a minute. They
/// are one tune, less and less right, and one takes over from another on the same beat of it.
const RUNS: [(&str, f32); 5] = [(CHASE, 176.0), ("rabbit_run_1", 184.0), ("rabbit_run_2", 190.0), ("rabbit_run_3", 196.0), ("rabbit_run_4", 112.0)];
const RUN_BEATS: f32 = 128.0;
/// How long the one takes to give way to the next.
const TURNS_OVER: f32 = 2.5;

fn run(track: Track) -> Option<f32> {
    RUNS.iter().find(|(key, _)| track == Track::Dungeon(key)).map(|r| r.1)
}

/// Where in `next` to start so that it goes on from `was`, `played` seconds in.
fn goes_on(was: Track, played: f32, next: Track) -> Option<f32> {
    let (from, to) = (run(was)?, run(next)?);
    Some((played * from / 60.0) % RUN_BEATS * 60.0 / to)
}

/// The Still Point's floors above its own look, in order, by whose they are.
const BELOW: [&str; 3] = ["termina_floor", "nestiph_floor", "slake_floor"];

impl Track {
    /// `number` is the floor's own, from 1.
    fn dungeon(theme: &str, look: &str, number: u32) -> Option<Track> {
        let below = number.checked_sub(BELOW_FROM).and_then(|n| BELOW.get(n as usize));
        if let Some(own) = OWN.iter().find(|l| **l == look).or(below) {
            return Some(Track::Dungeon(own));
        }
        BIOMES.iter().find(|b| **b == theme).map(|b| Track::Dungeon(if *b == "field" { "forest" } else { b }))
    }

    /// The music of a fight, given the named boss in it.
    fn fight(boss: Option<&str>) -> Track {
        BOSSES.iter().find(|(key, _)| Some(*key) == boss).map_or(Track::Battle, |(key, _)| Track::Boss(key))
    }

    fn is_fight(self) -> bool {
        matches!(self, Track::Battle | Track::Boss(_))
    }

    /// Music of a place, which a fight interrupts and does not end.
    fn is_floor(self) -> bool {
        matches!(self, Track::Overworld | Track::Dungeon(_))
    }

    /// For a victory theme, how long its opening runs, into its last held note. The results close
    /// sooner than that, so it follows the party out of the arena.
    fn opening(self) -> Option<f32> {
        match self {
            Track::Victory => Some(6.2),
            Track::BossVictory => Some(13.1),
            _ => None,
        }
    }
}

/// The loaded looping-music handles (one per [`Track`]).
#[derive(Resource)]
pub(crate) struct MusicAssets {
    party: Handle<AudioSource>,
    town: Handle<AudioSource>,
    overworld: Handle<AudioSource>,
    dungeons: HashMap<&'static str, Handle<AudioSource>>,
    battle: Handle<AudioSource>,
    bosses: HashMap<&'static str, Handle<AudioSource>>,
    victory: Handle<AudioSource>,
    boss_victory: Handle<AudioSource>,
}

impl MusicAssets {
    fn handle(&self, t: Track) -> Handle<AudioSource> {
        match t {
            Track::Party => self.party.clone(),
            Track::Town => self.town.clone(),
            Track::Overworld => self.overworld.clone(),
            Track::Dungeon(b) => self.dungeons.get(b).unwrap_or(&self.overworld).clone(),
            Track::Battle => self.battle.clone(),
            Track::Boss(key) => self.bosses.get(key).unwrap_or(&self.battle).clone(),
            Track::Victory => self.victory.clone(),
            Track::BossVictory => self.boss_victory.clone(),
        }
    }
}

/// The currently-playing track + its audio entity (so we can stop it on a swap).
#[derive(Resource, Default)]
pub(crate) struct NowPlaying {
    track: Option<Track>,
    entity: Option<Entity>,
    /// When it began, in seconds.
    since: f32,
    /// The floor's music, paused while a fight is on.
    held: Option<(Track, Entity)>,
}

/// How loud the music is right now: the player's setting, under whatever moment is sounding.
#[derive(Resource)]
pub(crate) struct MusicLevel(f32);

/// The tracks are mastered near full scale, so this is what leaves room over them.
const FULL: f32 = 0.5;

/// The victory theme stands a little over the fight it ends.
const TRIUMPH: f32 = 0.62;

/// How long it takes a victory theme to give way to the floor's music: gone before its march
/// comes in.
const FADE: f32 = 0.75;

/// Marker for the single background-music audio entity.
#[derive(Component)]
pub(crate) struct MusicEntity;

/// A track on its way out.
#[derive(Component)]
pub(crate) struct Fading {
    left: f32,
    over: f32,
    /// How loud it was, as a share of what the player asks for.
    from: f32,
}

pub(crate) fn setup_music(mut commands: Commands, assets: Res<AssetServer>, volumes: Res<Volumes>) {
    commands.insert_resource(MusicAssets {
        party: assets.load("music/party_screen.ogg"),
        town: assets.load("music/town.ogg"),
        overworld: assets.load("music/overworld.ogg"),
        dungeons: BIOMES
            .iter()
            .chain(&OWN)
            .chain(&BELOW)
            .chain(RUNS[1..].iter().map(|(key, _)| key))
            .filter(|b| **b != "field")
            .map(|b| (*b, assets.load(format!("music/dungeon_{b}.ogg"))))
            .collect(),
        battle: assets.load("music/battle.ogg"),
        bosses: BOSSES.iter().map(|(key, _)| (*key, assets.load(format!("music/boss_{}.ogg", meld_proto::bosses::remembered_as(key))))).collect(),
        victory: assets.load("music/victory.ogg"),
        boss_victory: assets.load("music/victory_boss.ogg"),
    });
    commands.init_resource::<NowPlaying>();
    commands.insert_resource(MusicLevel(FULL * volumes.gain(Knob::Music)));
}

/// Pick the track for a screen. Join + Lobby (party building) share the party
/// theme; the result screen keeps the floor's until the loop returns home.
fn track_for(screen: &Screen, dungeon: Option<Track>, fight: Track, playing: Option<Track>) -> Track {
    match screen {
        Screen::Join | Screen::Lobby => Track::Party,
        // The descent keeps the TOWN theme rather than starting the overworld's: the player
        // has not arrived anywhere yet, and swapping tracks twice in two seconds — town, then
        // a stub of overworld, then overworld again once the world lands — is worse than
        // holding one until they are actually through.
        Screen::City | Screen::Descending => Track::Town,
        Screen::Overworld => dungeon.unwrap_or(Track::Overworld),
        Screen::Ended => playing.filter(|t| t.is_floor()).or(dungeon).unwrap_or(Track::Overworld),
        Screen::Battle => fight,
    }
}

/// What should be playing. `won` is the theme of a won fight whose results are still up; `leaving`
/// is the arena about to close, which is a frame after they are.
fn choose(
    screen: &Screen,
    dungeon: Option<Track>,
    fight: Track,
    won: Option<Track>,
    leaving: bool,
    playing: Option<Track>,
    age: f32,
) -> Track {
    let theme = playing.and_then(|t| Some((t, t.opening()?)));
    match (screen, won, theme) {
        (Screen::Battle, Some(won), _) => won,
        (Screen::Battle, None, Some((theme, _))) if leaving => theme,
        (Screen::Overworld, _, Some((theme, opening))) if age < opening => theme,
        _ => track_for(screen, dungeon, fight, playing),
    }
}

/// Swap the looping track whenever the desired one changes. Cheap to run every frame: it only
/// touches the world when `want != NowPlaying.track`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn update_music(
    mut commands: Commands,
    state: Res<State<Screen>>,
    next: Res<NextState<Screen>>,
    battle: Res<BattleData>,
    report: Res<LootReport>,
    levels: Res<LevelUpQueue>,
    scene: Res<DungeonSceneRes>,
    end: Res<crate::EndInfo>,
    time: Res<Time>,
    volumes: Res<Volumes>,
    assets: Option<Res<MusicAssets>>,
    mut sinks: Query<&mut AudioSink>,
    mut now: ResMut<NowPlaying>,
    mut level: ResMut<MusicLevel>,
    mut sfx: ResMut<Sfx>,
) {
    let Some(assets) = assets else { return };
    let won = (report.gate_return || levels.gate_return)
        .then_some(if report.boss { Track::BossVictory } else { Track::Victory });
    let leaving = !matches!(*next, NextState::Unchanged);
    let at = time.elapsed_secs();
    let dungeon = scene.active.then(|| Track::dungeon(&scene.theme, &scene.look, scene.place.0)).flatten();
    let dungeon = dungeon.map(|t| if t == Track::Dungeon(CHASE) { Track::Dungeon(RUNS[(scene.turned as usize).min(RUNS.len() - 1)].0) } else { t });
    let fight = Track::fight(battle.boss());
    let chasing = dungeon.filter(|t| run(*t).is_some() && fight == Track::Battle && !report.boss && scene.goal.as_ref().is_some_and(|g| g.chase.is_some()));
    let (fight, won) = chasing.map_or((fight, won), |t| (t, None));
    let want = choose(state.get(), dungeon, fight, won, leaving, now.track, at - now.since);
    let ended = *state.get() == Screen::Ended && end.outcome == crate::ending::ENDING;
    let want = if ended { Track::Town } else { want };
    if now.track == Some(want) {
        return;
    }
    let mut from = None;
    if let (Some(e), Some(was)) = (now.entity.take(), now.track) {
        if was.opening().is_some() && !want.is_fight() {
            commands.entity(e).remove::<MusicEntity>().insert(Fading { left: FADE, over: FADE, from: TRIUMPH });
        } else if let (Some(_), Ok(sink)) = (goes_on(was, 0.0, want), sinks.get(e)) {
            from = goes_on(was, sink.position().as_secs_f32(), want).map(std::time::Duration::from_secs_f32);
            commands.entity(e).remove::<MusicEntity>().insert(Fading { left: TURNS_OVER, over: TURNS_OVER, from: FULL });
        } else if let (true, true, Ok(sink)) = (want.is_fight(), was.is_floor(), sinks.get(e)) {
            sink.pause();
            commands.entity(e).remove::<MusicEntity>();
            now.held = Some((was, e));
        } else {
            commands.entity(e).despawn();
        }
    }
    if want.opening().is_some() {
        level.0 = TRIUMPH * volumes.gain(Knob::Music);
        if level.0 == 0.0 {
            sfx.play(Cue::Victory);
        }
    }
    let during_a_fight = want.is_fight() || want.opening().is_some();
    let held = if during_a_fight { None } else { now.held.take() };
    now.track = Some(want);
    now.since = at;
    if let Some((track, e)) = held {
        if let (true, Ok(mut sink)) = (track == want, sinks.get_mut(e)) {
            debug!("music: {want:?}, from {:.1} s", sink.position().as_secs_f32());
            sink.set_volume(Volume::Linear(level.0));
            sink.play();
            commands.entity(e).insert(MusicEntity);
            now.entity = Some(e);
            return;
        }
        commands.entity(e).despawn();
    }
    debug!("music: {want:?}");
    let entity = commands
        .spawn((
            AudioPlayer(assets.handle(want)),
            PlaybackSettings {
                mode: PlaybackMode::Loop,
                volume: Volume::Linear(level.0),
                start_position: from,
                ..default()
            },
            MusicEntity,
        ))
        .id();
    now.entity = Some(entity);
}

pub(crate) fn fade_out(
    mut commands: Commands,
    time: Res<Time>,
    volumes: Res<Volumes>,
    mut tracks: Query<(Entity, &mut Fading, Option<&mut AudioSink>)>,
) {
    for (e, mut left, sink) in &mut tracks {
        left.left -= time.delta_secs();
        if left.left <= 0.0 {
            commands.entity(e).despawn();
        } else if let Some(mut sink) = sink {
            sink.set_volume(Volume::Linear(left.from * volumes.gain(Knob::Music) * left.left / left.over));
        }
    }
}

pub(crate) fn follow_volumes(
    time: Res<Time>,
    volumes: Res<Volumes>,
    voices: Query<&crate::sfx::Voice>,
    now: Option<Res<NowPlaying>>,
    level: Option<ResMut<MusicLevel>>,
    mut sinks: Query<&mut AudioSink, With<MusicEntity>>,
) {
    let Some(mut level) = level else { return };
    // The theme and a level-up are in one key and are the same news, so neither steps back.
    let share = match now.and_then(|n| n.track) {
        Some(t) if t.opening().is_some() => TRIUMPH,
        _ => FULL * crate::sfx::duck(voices.iter()),
    };
    let want = share * volumes.gain(Knob::Music);
    if (want - level.0).abs() < 0.002 {
        return;
    }
    let rate = if want < level.0 { 12.0 } else { 1.8 };
    let next = level.0 + (want - level.0) * (1.0 - (-rate * time.delta_secs()).exp());
    level.0 = if (want - next).abs() < 0.002 { want } else { next };
    for mut sink in &mut sinks {
        sink.set_volume(Volume::Linear(level.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::audio::Decodable;
    use meld_proto::looks::LOOKS;

    /// Each theme, and where its march comes in.
    const THEMES: [(Track, &str, f32); 2] = [(Track::Victory, "victory", 6.96), (Track::BossVictory, "victory_boss", 13.91)];

    fn decoded(file: &str) -> Vec<f32> {
        let bytes = std::fs::read(format!("{}/assets/music/{file}.ogg", env!("CARGO_MANIFEST_DIR"))).unwrap();
        AudioSource { bytes: bytes.into() }.decoder().collect()
    }

    /// The game repeats a file from its last sample to its first, so anything the encoder leaves
    /// after the last bar is a gap in the beat every time round.
    #[test]
    fn every_track_runs_from_its_last_bar_straight_into_its_first() {
        let bars = |beats: f32, bpm: f32| beats * 60.0 / bpm;
        let tracks = [
            ("battle", 44_100, 39.159),
            ("overworld", 44_100, bars(64.0, 140.0)),
            ("town", 44_100, bars(32.0, 80.0)),
            ("party_screen", 44_100, bars(344.0, 120.0)),
            ("dungeon_forest", 32_000, bars(80.0, 100.0)),
            ("dungeon_desert", 32_000, bars(80.0, 96.0)),
            ("dungeon_ashfall", 32_000, bars(64.0, 84.0)),
            ("dungeon_tundra", 32_000, bars(64.0, 68.0)),
            ("dungeon_mire", 32_000, bars(80.0, 100.0)),
            ("dungeon_amber_wood", 32_000, bars(96.0, 116.0)),
            ("dungeon_seized_engine", 32_000, bars(98.0, 126.0)),
            ("dungeon_nestiphian_cradle", 32_000, bars(64.0, 76.0)),
            ("dungeon_hearth_plains", 32_000, bars(64.0, 72.0)),
            ("dungeon_seraphic_oubliette", 32_000, bars(64.0, 66.0)),
            ("dungeon_drowned_temple", 32_000, bars(72.0, 84.0)),
            ("dungeon_still_point", 32_000, bars(80.0, 50.0)),
            ("dungeon_termina_floor", 32_000, bars(128.0, 96.0)),
            ("dungeon_nestiph_floor", 32_000, bars(162.0, 138.0)),
            ("dungeon_slake_floor", 32_000, bars(180.0, 150.0)),
            ("dungeon_gathering", 32_000, bars(112.0, 84.0)),
            ("dungeon_rabbit_run", 32_000, bars(RUN_BEATS, RUNS[0].1)),
            ("dungeon_rabbit_run_1", 32_000, bars(RUN_BEATS, RUNS[1].1)),
            ("dungeon_rabbit_run_2", 32_000, bars(RUN_BEATS, RUNS[2].1)),
            ("dungeon_rabbit_run_3", 32_000, bars(RUN_BEATS, RUNS[3].1)),
            ("dungeon_rabbit_run_4", 32_000, bars(RUN_BEATS, RUNS[4].1)),
            ("boss_hindmost", 32_000, bars(160.0, 152.0)),
            ("boss_allfather", 32_000, bars(320.0, 152.0)),
            ("boss_termina", 32_000, bars(192.0, 144.0)),
            ("boss_nestiph", 32_000, bars(297.0, 216.0)),
            ("boss_slake", 32_000, bars(280.0, 208.0)),
            ("boss_ometus", 32_000, bars(748.0, 252.0)),
            ("boss_gloamhound", 32_000, bars(192.0, 190.0)),
            ("boss_rustfang", 32_000, bars(96.0, 100.0)),
            ("boss_choirmother", 32_000, bars(144.0, 150.0)),
            ("boss_pyrewarden", 32_000, bars(192.0, 210.0)),
            ("boss_sepulcher", 32_000, bars(96.0, 96.0)),
            ("boss_hollowbishop", 32_000, bars(128.0, 120.0)),
            ("boss_ironmaw", 32_000, bars(128.0, 126.0)),
            ("boss_weepingcolossus", 32_000, 56.0),
            ("boss_miredrowned", 32_000, bars(144.0, 160.0)),
            ("boss_ashenleviathan", 32_000, bars(192.0, 150.0)),
            ("boss_briarlord", 32_000, bars(128.0, 132.0)),
            ("victory", 32_000, bars(80.0, 138.0)),
            ("victory_boss", 32_000, bars(96.0, 138.0)),
        ];
        let floors = LOOKS.iter().flat_map(|l| l.biomes.iter().map(|b| (*b, l.key)));
        for (b, look) in BIOMES.map(|b| (b, "")).into_iter().chain(floors) {
            let Some(Track::Dungeon(b)) = Track::dungeon(b, look, 1) else { panic!("{b} has no music") };
            assert!(tracks.iter().any(|(file, ..)| *file == format!("dungeon_{b}")), "{b}'s music is not held to its length");
        }
        for b in BELOW {
            assert!(tracks.iter().any(|(file, ..)| *file == format!("dungeon_{b}")), "{b}'s music is not held to its length");
        }
        for (key, _) in BOSSES {
            assert!(tracks.iter().any(|(file, ..)| *file == format!("boss_{}", meld_proto::bosses::remembered_as(key))), "{key} has no fight music");
        }
        std::thread::scope(|s| {
            for (file, rate, secs) in tracks {
                s.spawn(move || {
                    let samples = decoded(file);
                    let runs = samples.len() as f32 / 2.0 / rate as f32;
                    assert!((runs - secs).abs() < 0.001, "{file} runs {runs} s of {secs}");
                    let near = rate / 10 * 2;
                    let seam = [&samples[samples.len() - near..], &samples[..near]].concat();
                    let quietest = seam
                        .chunks_exact(rate / 100 * 2)
                        .map(|c| (c.iter().map(|s| s * s).sum::<f32>() / c.len() as f32).sqrt())
                        .fold(1.0f32, f32::min);
                    assert!(quietest > 0.01, "{file} drops to {quietest} where it loops");
                });
            }
        });
    }

    #[test]
    fn the_chase_goes_on_from_the_beat_it_was_on() {
        let [first, .., last] = RUNS.map(|(key, _)| Track::Dungeon(key));
        assert_eq!(RUNS.len(), meld_proto::looks::TURNS.len());
        let beat = |secs: f32, bpm: f32| secs * bpm / 60.0;
        let at = goes_on(first, 20.0, last).unwrap();
        assert!((beat(at, RUNS[4].1) - beat(20.0, RUNS[0].1)).abs() < 0.01);
        assert!(goes_on(first, 1_000.0, last).unwrap() < RUN_BEATS * 60.0 / RUNS[4].1, "however often it has been round");
        assert_eq!(goes_on(Track::Overworld, 5.0, first), None);
    }

    #[test]
    fn a_win_takes_over_from_the_fight_and_holds_while_its_results_are_up() {
        assert_eq!(choose(&Screen::Battle, None, Track::Battle, None, false, Some(Track::Battle), 40.0), Track::Battle);
        for (theme, ..) in THEMES {
            assert_eq!(choose(&Screen::Battle, None, Track::Battle, Some(theme), false, Some(Track::Battle), 40.0), theme);
            assert_eq!(choose(&Screen::Battle, None, Track::Battle, Some(theme), false, Some(theme), 60.0), theme);
        }
    }

    #[test]
    fn the_fight_does_not_come_back_for_the_frame_between_the_results_and_the_door() {
        for (theme, ..) in THEMES {
            assert_eq!(choose(&Screen::Battle, None, Track::Battle, None, true, Some(theme), 4.0), theme);
            assert_eq!(choose(&Screen::Battle, None, Track::Battle, None, true, Some(theme), 60.0), theme);
        }
    }

    #[test]
    fn the_fanfare_finishes_on_the_way_out_and_then_the_floor_has_its_music_back() {
        for (theme, ..) in THEMES {
            let opening = theme.opening().unwrap();
            assert_eq!(choose(&Screen::Overworld, None, Track::Battle, None, false, Some(theme), opening - 0.1), theme);
            assert_eq!(choose(&Screen::Overworld, None, Track::Battle, None, false, Some(theme), opening), Track::Overworld);
            assert_eq!(choose(&Screen::City, None, Track::Battle, None, false, Some(theme), 1.0), Track::Town);
        }
        assert_eq!(choose(&Screen::Overworld, None, Track::Battle, None, false, Some(Track::Overworld), 1.0), Track::Overworld);
    }

    #[test]
    fn a_dungeon_floor_plays_its_own_music_and_the_open_world_does_not() {
        let mire = Track::dungeon("mire", "swamp", 1);
        assert_eq!(mire, Some(Track::Dungeon("mire")));
        assert_eq!(Track::dungeon("field", "", 1), Track::dungeon("forest", "overgrown_ruin", 1));
        assert_eq!(Track::dungeon("nowhere", "", 0), None);
        for biome in ["forest", "mire"] {
            assert_eq!(Track::dungeon(biome, "drowned_temple", 1), Some(Track::Dungeon("drowned_temple")));
        }
        assert!(OWN.iter().all(|own| LOOKS.iter().any(|l| l.key == *own)));
        let at = |screen, dungeon, playing| choose(&screen, dungeon, Track::Battle, None, false, playing, 1.0);
        assert_eq!(at(Screen::Overworld, mire, None), Track::Dungeon("mire"));
        assert_eq!(at(Screen::Overworld, None, mire), Track::Overworld);
        assert_eq!(at(Screen::Battle, mire, mire), Track::Battle);
        assert_eq!(at(Screen::City, mire, mire), Track::Town);
        assert_eq!(at(Screen::Ended, None, mire), Track::Dungeon("mire"), "the results keep the floor they were earned on");
        assert_eq!(at(Screen::Ended, None, Some(Track::Battle)), Track::Overworld);
    }

    #[test]
    fn a_floor_of_the_still_point_plays_for_the_boss_on_it_and_no_floor_above_does() {
        let floors = [("seized_engine", "machine_works"), ("nestiphian_cradle", "bone_hive"), ("hearth_plains", "velvet_hall")];
        for (n, (biome, look)) in floors.into_iter().enumerate() {
            assert_eq!(Track::dungeon(biome, look, BELOW_FROM + n as u32), Some(Track::Dungeon(BELOW[n])));
            assert!(BELOW[n].starts_with(meld_proto::bosses::MAJOR[n]));
            assert_eq!(Track::dungeon(biome, look, BELOW_FROM - 1), Some(Track::Dungeon(biome)));
        }
        for number in [BELOW_FROM + 2, BELOW_FROM + 3] {
            let last = Track::dungeon("seraphic_oubliette", "still_point", number);
            assert_eq!(last, Some(Track::Dungeon("still_point")), "the shop before Ometus counts as Slake's floor");
        }
    }

    #[test]
    fn a_new_fight_cuts_the_last_ones_fanfare() {
        for (theme, ..) in THEMES {
            assert_eq!(choose(&Screen::Battle, None, Track::Battle, None, false, Some(theme), 2.0), Track::Battle);
        }
    }

    #[test]
    fn the_victory_themes_decode_whole_and_unclipped() {
        for (theme, file, march) in THEMES {
            let samples = decoded(file);
            let secs = samples.len() as f32 / 2.0 / 32_000.0;
            let whole = march + 64.0 * 60.0 / 138.0;
            assert!((secs - whole).abs() < 0.1, "{file} runs {secs} s of {whole}");
            let peak = samples.iter().fold(0.0f32, |a, s| a.max(s.abs()));
            assert!((0.5..0.99).contains(&peak), "{file} peaks at {peak}");
            let loud = |from: f32, to: f32| {
                let part = &samples[(from * 64_000.0) as usize..(to * 64_000.0) as usize];
                (part.iter().map(|s| s * s).sum::<f32>() / part.len() as f32).sqrt()
            };
            assert!(loud(0.0, 0.25) > 0.05, "{file} is late");
            let opening = theme.opening().unwrap();
            assert!(opening + FADE < march, "{file}'s march starts and is cut off");
            assert!(loud(opening - 0.9, opening - 0.2) > 0.1, "{file} has no last note where `opening` waits for it");
        }
    }

    fn fight_with(is_player: bool, statuses: &[&str]) -> BattleData {
        let body = |status: &&str| crate::CombatantView {
            id: "m".into(),
            name: "M".into(),
            hp: 0,
            max_hp: 60,
            gauge: 0.0,
            is_player,
            player_id: None,
            level: 5,
            statuses: vec!["class:hunter".into(), status.to_string()],
        };
        BattleData { combatants: statuses.iter().map(body).collect(), ..default() }
    }

    #[test]
    fn only_a_fight_against_a_named_boss_earns_the_bigger_theme() {
        assert_eq!(fight_with(false, &["boss:ironmaw"]).boss(), Some("ironmaw"), "a boss counts once it is down");
        assert_eq!(fight_with(false, &["pack:leader"]).boss(), None);
        assert_eq!(fight_with(false, &["boss_band:2"]).boss(), None);
        assert_eq!(fight_with(true, &["boss:ironmaw"]).boss(), None);
    }

    #[test]
    fn a_named_boss_fights_to_its_own_music_and_nothing_else_does() {
        for (key, _) in BOSSES {
            let status = format!("boss:{key}");
            let foes = fight_with(false, &["pack:minion", &status]);
            let fight = Track::fight(foes.boss());
            assert_eq!(fight, Track::Boss(key));
            assert_eq!(choose(&Screen::Battle, None, fight, None, false, None, 1.0), fight);
            assert_eq!(choose(&Screen::Battle, None, fight, Some(Track::BossVictory), false, Some(fight), 40.0), Track::BossVictory);
            assert_eq!(choose(&Screen::Overworld, None, fight, None, false, Some(fight), 40.0), Track::Overworld);
        }
        assert_eq!(Track::fight(fight_with(false, &["pack:leader"]).boss()), Track::Battle);
        assert_eq!(Track::fight(Some("somebody_new")), Track::Battle);
    }

    #[test]
    fn several_bosses_at_once_keep_one_theme_to_the_end() {
        let mut peers = fight_with(false, &["boss:ironmaw", "boss:sepulcher", "boss:pyrewarden"]);
        peers.combatants[2].hp = 60;
        assert_eq!(Track::fight(peers.boss()), Track::Boss("ironmaw"));
    }
}
