//! Cues from `client/scripts/make_sfx.py`, levelled alike so one volume fits. [`Sfx::play`] never
//! stacks a cue on itself, so a looping bed just asks every frame.

use bevy::audio::{PlaybackMode, Volume};
use bevy::prelude::*;

/// Music is 0.5 of near-full-scale files; cues are mastered lower.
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
    CrackWide = "crack_wide",
    StoneSettle = "stone_settle",
}

#[derive(Resource, Default)]
pub(crate) struct Sfx {
    asked: Vec<Cue>,
    /// Loaded on the first fight, so a boss's first cue is not late.
    files: Vec<Handle<AudioSource>>,
}

impl Sfx {
    pub(crate) fn play(&mut self, cue: Cue) {
        if !self.asked.contains(&cue) {
            self.asked.push(cue);
        }
    }

    #[cfg(test)]
    pub(crate) fn asked(&self) -> &[Cue] {
        &self.asked
    }
}

#[derive(Component)]
pub(crate) struct Voice(pub(crate) Cue);

pub(crate) fn load_sfx(mut sfx: ResMut<Sfx>, assets: Res<AssetServer>) {
    if sfx.files.is_empty() {
        sfx.files = Cue::ALL.iter().map(|c| assets.load(format!("sfx/{}.ogg", c.file()))).collect();
    }
}

pub(crate) fn play_sfx(mut commands: Commands, mut sfx: ResMut<Sfx>, voices: Query<&Voice>) {
    if sfx.asked.is_empty() {
        return;
    }
    for cue in std::mem::take(&mut sfx.asked) {
        if voices.iter().any(|v| v.0 == cue) {
            continue;
        }
        let Some(file) = sfx.files.get(cue as usize) else { continue };
        debug!("sfx: {}", cue.file());
        commands.spawn((
            Voice(cue),
            AudioPlayer(file.clone()),
            PlaybackSettings {
                mode: PlaybackMode::Despawn,
                volume: Volume::Linear(if crate::flags::muted_flag() { 0.0 } else { VOLUME }),
                ..default()
            },
        ));
    }
}

pub(crate) fn stop_sfx(mut commands: Commands, mut sfx: ResMut<Sfx>, voices: Query<Entity, With<Voice>>) {
    sfx.asked.clear();
    for e in &voices {
        commands.entity(e).despawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::audio::Decodable;

    /// From our own encoder, so "exists" is not "plays".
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
}
