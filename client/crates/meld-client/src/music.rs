//! Background music, one looping track per screen, and one for having won. The tracks
//! (`assets/music/`) map to the game's contexts by name:
//! `party_screen` → Join/Lobby party building, `town` → The Last City,
//! `overworld` → the dive, `battle` → combat, `victory` → a won fight. A single
//! [`update_music`] system swaps the audio entity only when the desired track actually
//! changes (so Join→Lobby, both party music, doesn't restart the track).

use bevy::audio::{AudioSinkPlayback, PlaybackMode, Volume};
use bevy::prelude::*;

use crate::sfx::{Cue, Sfx};
use crate::volume::{Knob, Volumes};
use crate::{LevelUpQueue, LootReport, Screen};

/// Which track a screen wants. Equality drives "should we swap?" in [`update_music`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Track {
    Party,
    Town,
    Overworld,
    Battle,
    Victory,
}

/// The loaded looping-music handles (one per [`Track`]).
#[derive(Resource)]
pub(crate) struct MusicAssets {
    party: Handle<AudioSource>,
    town: Handle<AudioSource>,
    overworld: Handle<AudioSource>,
    battle: Handle<AudioSource>,
    victory: Handle<AudioSource>,
}

impl MusicAssets {
    fn handle(&self, t: Track) -> Handle<AudioSource> {
        match t {
            Track::Party => self.party.clone(),
            Track::Town => self.town.clone(),
            Track::Overworld => self.overworld.clone(),
            Track::Battle => self.battle.clone(),
            Track::Victory => self.victory.clone(),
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
}

/// How loud the music is right now: the player's setting, under whatever moment is sounding.
#[derive(Resource)]
pub(crate) struct MusicLevel(f32);

/// The tracks are mastered near full scale, so this is what leaves room over them.
const FULL: f32 = 0.5;

/// The victory theme stands a little over the fight it ends.
const TRIUMPH: f32 = 0.62;

/// How long the victory theme's opening runs, into its last held note. The results close sooner
/// than that, so it follows the party out of the arena.
const FANFARE: f32 = 6.2;

/// How long it takes the victory theme to give way to the floor's music: gone before its march
/// comes in at 6.96.
const FADE: f32 = 0.75;

/// Marker for the single background-music audio entity.
#[derive(Component)]
pub(crate) struct MusicEntity;

/// A track on its way out, with the seconds it has left.
#[derive(Component)]
pub(crate) struct Fading(f32);

pub(crate) fn setup_music(mut commands: Commands, assets: Res<AssetServer>, volumes: Res<Volumes>) {
    commands.insert_resource(MusicAssets {
        party: assets.load("music/party_screen.mp3"),
        town: assets.load("music/town.mp3"),
        overworld: assets.load("music/overworld.mp3"),
        battle: assets.load("music/battle.mp3"),
        victory: assets.load("music/victory.ogg"),
    });
    commands.init_resource::<NowPlaying>();
    commands.insert_resource(MusicLevel(FULL * volumes.gain(Knob::Music)));
}

/// Pick the track for a screen. Join + Lobby (party building) share the party
/// theme; the result screen keeps the overworld theme until the loop returns home.
fn track_for(screen: &Screen) -> Track {
    match screen {
        Screen::Join | Screen::Lobby => Track::Party,
        // The descent keeps the TOWN theme rather than starting the overworld's: the player
        // has not arrived anywhere yet, and swapping tracks twice in two seconds — town, then
        // a stub of overworld, then overworld again once the world lands — is worse than
        // holding one until they are actually through.
        Screen::City | Screen::Descending => Track::Town,
        Screen::Overworld | Screen::Ended => Track::Overworld,
        Screen::Battle => Track::Battle,
    }
}

/// What should be playing. `won` is a won fight's results still up; `leaving` is the arena about
/// to close, which is a frame after they are.
fn choose(screen: &Screen, won: bool, leaving: bool, playing: Option<Track>, age: f32) -> Track {
    let theme = playing == Some(Track::Victory);
    match screen {
        Screen::Battle if won || (theme && leaving) => Track::Victory,
        Screen::Overworld if theme && age < FANFARE => Track::Victory,
        _ => track_for(screen),
    }
}

/// Swap the looping track whenever the desired one changes. Cheap to run every frame: it only
/// touches the world when `want != NowPlaying.track`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn update_music(
    mut commands: Commands,
    state: Res<State<Screen>>,
    next: Res<NextState<Screen>>,
    report: Res<LootReport>,
    levels: Res<LevelUpQueue>,
    time: Res<Time>,
    volumes: Res<Volumes>,
    assets: Option<Res<MusicAssets>>,
    mut now: ResMut<NowPlaying>,
    mut level: ResMut<MusicLevel>,
    mut sfx: ResMut<Sfx>,
) {
    let Some(assets) = assets else { return };
    let won = report.gate_return || levels.gate_return;
    let leaving = !matches!(*next, NextState::Unchanged);
    let at = time.elapsed_secs();
    let want = choose(state.get(), won, leaving, now.track, at - now.since);
    if now.track == Some(want) {
        return;
    }
    if let Some(e) = now.entity.take() {
        if now.track == Some(Track::Victory) && want != Track::Battle {
            commands.entity(e).remove::<MusicEntity>().insert(Fading(FADE));
        } else {
            commands.entity(e).despawn();
        }
    }
    if want == Track::Victory {
        level.0 = TRIUMPH * volumes.gain(Knob::Music);
        if level.0 == 0.0 {
            sfx.play(Cue::Victory);
        }
    }
    debug!("music: {want:?}");
    let entity = commands
        .spawn((
            AudioPlayer(assets.handle(want)),
            PlaybackSettings {
                mode: PlaybackMode::Loop,
                volume: Volume::Linear(level.0),
                ..default()
            },
            MusicEntity,
        ))
        .id();
    *now = NowPlaying { track: Some(want), entity: Some(entity), since: at };
}

pub(crate) fn fade_out(
    mut commands: Commands,
    time: Res<Time>,
    volumes: Res<Volumes>,
    mut tracks: Query<(Entity, &mut Fading, Option<&mut AudioSink>)>,
) {
    for (e, mut left, sink) in &mut tracks {
        left.0 -= time.delta_secs();
        if left.0 <= 0.0 {
            commands.entity(e).despawn();
        } else if let Some(mut sink) = sink {
            sink.set_volume(Volume::Linear(TRIUMPH * volumes.gain(Knob::Music) * left.0 / FADE));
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
        Some(Track::Victory) => TRIUMPH,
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

    const WON: Option<Track> = Some(Track::Victory);

    #[test]
    fn a_win_takes_over_from_the_fight_and_holds_while_its_results_are_up() {
        assert_eq!(choose(&Screen::Battle, false, false, Some(Track::Battle), 40.0), Track::Battle);
        assert_eq!(choose(&Screen::Battle, true, false, Some(Track::Battle), 40.0), Track::Victory);
        assert_eq!(choose(&Screen::Battle, true, false, WON, 60.0), Track::Victory);
    }

    #[test]
    fn the_fight_does_not_come_back_for_the_frame_between_the_results_and_the_door() {
        assert_eq!(choose(&Screen::Battle, false, true, WON, 4.0), Track::Victory);
        assert_eq!(choose(&Screen::Battle, false, true, WON, 60.0), Track::Victory);
    }

    #[test]
    fn the_fanfare_finishes_on_the_way_out_and_then_the_floor_has_its_music_back() {
        assert_eq!(choose(&Screen::Overworld, false, false, WON, 4.0), Track::Victory);
        assert_eq!(choose(&Screen::Overworld, false, false, WON, FANFARE), Track::Overworld);
        assert_eq!(choose(&Screen::Overworld, false, false, Some(Track::Overworld), 1.0), Track::Overworld);
        assert_eq!(choose(&Screen::City, false, false, WON, 1.0), Track::Town);
    }

    #[test]
    fn a_new_fight_cuts_the_last_ones_fanfare() {
        assert_eq!(choose(&Screen::Battle, false, false, WON, 2.0), Track::Battle);
    }

    #[test]
    fn the_victory_theme_decodes_whole_and_unclipped() {
        let bytes = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/music/victory.ogg")).unwrap();
        let samples: Vec<f32> = AudioSource { bytes: bytes.into() }.decoder().collect();
        let secs = samples.len() as f32 / 2.0 / 32_000.0;
        assert!((34.7..34.9).contains(&secs), "it runs {secs} s");
        let peak = samples.iter().fold(0.0f32, |a, s| a.max(s.abs()));
        assert!((0.5..0.99).contains(&peak), "it peaks at {peak}");
        let loud = |from: f32, to: f32| {
            let part = &samples[(from * 64_000.0) as usize..(to * 64_000.0) as usize];
            (part.iter().map(|s| s * s).sum::<f32>() / part.len() as f32).sqrt()
        };
        assert!(loud(0.0, 0.25) > 0.05, "it is late");
        const { assert!(FANFARE + FADE < 6.96, "the march starts and is cut off") };
        assert!(loud(5.3, 6.0) > 0.1, "its last note is not where `FANFARE` waits for it");
    }
}
