//! How a creature leaves the arena: its own pixels come loose and go, in a way that fits what it
//! was. Ordinary kinds share a few manners (`KINDS`), and every boss has one of its own (`BOSSES`).
//!
//! Where a chip is depends only on how long ago the body fell, so a death can be held, run backwards
//! or carried across a rebuild of the arena. Lengths are in body heights, and the body stands on 0.

use std::f32::consts::TAU;

use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::render::render_resource::{Extent3d, TextureDimension};

use super::*;
use crate::battle::{BattleActor, Dissolving, SpriteQuad};

/// Most chips one body is cut into. Past it they are cut two or more pixels wide.
const CHIPS: usize = 1600;
const BOSS_CHIPS: usize = 5600;
/// The gray copy of the art: the least light in it, of 255, and how much of its own it keeps.
const GRAY: (f32, f32) = (76.0, 0.7);
/// Half the arc `WorldAssets::sprite_quad` bows its light over.
const FAN: f32 = std::f32::consts::FRAC_PI_6;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Hue {
    Own,
    /// Its own light and dark in another color.
    Ash([f32; 3]),
    /// The same, giving off light and losing this share of it each second.
    Hot([f32; 3], f32),
}

/// Which chips an act is for. Each goes to the first act that will have it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Take {
    All,
    /// This share of them, picked by chance.
    Some(f32),
    /// Of this hue, in degrees round the color wheel.
    Hued(f32, f32),
    /// Lower than this.
    Under(f32),
    Over(f32),
}

/// Which come loose first, over an act's `over` seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Order {
    Any,
    Down,
    Up,
    Outward,
    Inward,
    /// Upright strips, all of one at a time, from the right.
    Cars(f32),
    /// Upright strips in no order.
    Folds(f32),
    /// Level bands, from the top.
    Slabs(f32),
    /// Rings about the middle, from the outside.
    Rings(f32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Floor {
    /// It goes through.
    None,
    /// It bounces, keeping this share of its speed.
    Hard(f32),
    /// It spreads this far.
    Pool(f32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Act {
    take: Take,
    /// Drawn as well as the body, not cut from it.
    extra: bool,
    /// How wide the pieces are that stay together, in pixels of the art.
    piece: f32,
    order: Order,
    from: f32,
    over: f32,
    /// How far the order is broken up, in seconds.
    ragged: f32,
    /// Speeds: away from the middle, up, sideways, outward over the floor, and by chance.
    out: f32,
    up: f32,
    side: f32,
    flat: f32,
    spread: f32,
    /// Sideways, left half to the left and right half to the right.
    part: f32,
    /// Pulls: down, and sideways.
    fall: f32,
    push: f32,
    drag: f32,
    /// Turns a second about the upright line, about the middle (each ring the other way), and of
    /// each piece about itself.
    swirl: f32,
    wheel: f32,
    spin: f32,
    sway: f32,
    /// Where they are drawn to, and in how long.
    gather: Option<(f32, f32, f32)>,
    floor: Floor,
    /// Seconds from coming loose (before it if negative), seconds to spread, and to what.
    hues: &'static [(f32, f32, Hue)],
    live: f32,
    fade: f32,
}

const LOOSE: Act = Act {
    take: Take::All,
    extra: false,
    piece: 1.0,
    order: Order::Any,
    from: 0.0,
    over: 0.2,
    ragged: 0.0,
    out: 0.0,
    up: 0.0,
    side: 0.0,
    flat: 0.0,
    spread: 0.0,
    part: 0.0,
    fall: 0.0,
    push: 0.0,
    drag: 0.0,
    swirl: 0.0,
    wheel: 0.0,
    spin: 0.0,
    sway: 0.0,
    gather: None,
    floor: Floor::Hard(0.25),
    hues: &[],
    live: 0.3,
    fade: 0.3,
};

/// What the body does as a whole while it holds together.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Stir {
    Tremble(f32),
    Swell(f32),
    Rise(f32),
    /// Flatter and wider.
    Slump(f32),
    /// Its top half lifts off the bottom one and shuts on it again.
    Bite(f32),
    /// Off to the right in this many hops, this far, quicker as it goes.
    Bolt(f32, f32),
}

pub(crate) struct Death {
    key: &'static str,
    secs: f32,
    /// From when, for how long.
    stirs: &'static [(f32, f32, Stir)],
    acts: &'static [Act],
    /// When the picture shakes, and how hard.
    jolts: &'static [(f32, f32)],
    /// When it gives off light, for how long, its color and how much.
    lights: &'static [(f32, f32, [f32; 3], f32)],
    /// Seconds on the clock against seconds into the death, for one that does not run straight on.
    clock: &'static [(f32, f32)],
}

const PLAIN: Death = Death { key: "", secs: 1.0, stirs: &[], acts: &[], jolts: &[], lights: &[], clock: &[] };

const FIRE: Hue = Hue::Hot([4.6, 1.05, 0.10], 1.1);
const CHAR: Hue = Hue::Ash([0.30, 0.26, 0.26]);
const GOLD: Hue = Hue::Hot([4.6, 3.2, 1.1], 0.8);
const ARC: Hue = Hue::Hot([1.0, 2.6, 5.0], 1.4);
const BONE: Hue = Hue::Ash([1.25, 1.18, 1.0]);
const DUST: Hue = Hue::Ash([0.86, 0.84, 0.82]);
const RUST: Hue = Hue::Ash([0.74, 0.29, 0.12]);

const TEAR: Death = Death {
    key: "tear",
    acts: &[Act { piece: 4.0, over: 0.2, out: 0.95, up: 1.25, fall: 4.6, spread: 0.45, spin: 0.7, floor: Floor::Hard(0.35), live: 0.5, fade: 0.28, ..LOOSE }],
    ..PLAIN
};
/// It is not dead (DG-200).
const GETS_AWAY: Death = Death {
    key: "gets_away",
    stirs: &[(0.12, 0.88, Stir::Bolt(7.0, 20.0))],
    acts: &[
        Act { take: Take::Some(0.12), extra: true, from: 0.12, over: 0.1, flat: 0.7, up: 0.3, drag: 2.5, hues: &[(0.0, 0.0, DUST)], live: 0.2, fade: 0.3, floor: Floor::None, ..LOOSE },
        Act { from: 0.92, over: 0.0, live: 0.02, fade: 0.06, floor: Floor::None, ..LOOSE },
    ],
    ..PLAIN
};
const CRUMBLE: Death = Death {
    key: "crumble",
    stirs: &[(0.0, 0.2, Stir::Tremble(0.012))],
    acts: &[
        Act { take: Take::Some(0.22), extra: true, order: Order::Down, from: 0.12, over: 0.32, flat: 0.5, up: 0.3, drag: 2.0, hues: &[(0.0, 0.0, DUST)], live: 0.22, fade: 0.3, floor: Floor::None, ..LOOSE },
        Act { piece: 10.0, order: Order::Down, from: 0.08, over: 0.26, ragged: 0.05, flat: 0.45, spread: 0.12, fall: 6.0, spin: 0.35, floor: Floor::Hard(0.22), live: 0.46, fade: 0.14, ..LOOSE },
    ],
    jolts: &[(0.3, 0.3)],
    ..PLAIN
};
const SHATTER: Death = Death {
    key: "shatter",
    acts: &[
        Act { take: Take::Some(0.3), extra: true, over: 0.05, from: 0.12, out: 0.9, up: 0.4, drag: 3.0, sway: 0.03, hues: &[(0.0, 0.0, Hue::Hot([1.6, 2.6, 3.4], 1.6))], live: 0.25, fade: 0.45, floor: Floor::None, ..LOOSE },
        Act { piece: 7.0, order: Order::Outward, from: 0.1, over: 0.06, out: 1.7, up: 0.9, spread: 0.35, fall: 5.5, spin: 0.8, hues: &[(-0.1, 0.08, Hue::Ash([0.95, 1.2, 1.4]))], floor: Floor::Hard(0.35), live: 0.62, fade: 0.2, ..LOOSE },
    ],
    jolts: &[(0.1, 0.3)],
    ..PLAIN
};
const BURST: Death = Death {
    key: "burst",
    stirs: &[(0.0, 0.2, Stir::Swell(0.32)), (0.0, 0.2, Stir::Tremble(0.012))],
    acts: &[Act { piece: 6.0, order: Order::Outward, from: 0.18, over: 0.04, out: 1.35, up: 1.2, spread: 0.5, fall: 8.5, floor: Floor::Pool(0.4), live: 0.58, fade: 0.2, ..LOOSE }],
    ..PLAIN
};
const TO_DUST: Death = Death {
    key: "dust",
    acts: &[Act { order: Order::Down, over: 0.42, ragged: 0.14, side: 0.3, push: 2.4, up: 0.35, spread: 0.2, sway: 0.03, hues: &[(-0.16, 0.12, DUST)], live: 0.2, fade: 0.24, floor: Floor::None, ..LOOSE }],
    ..PLAIN
};
const PETALS: Death = Death {
    key: "petals",
    acts: &[Act { piece: 5.0, order: Order::Outward, over: 0.18, out: 1.4, up: 1.0, spread: 0.45, drag: 2.4, fall: 0.8, sway: 0.09, spin: 0.7, live: 0.5, fade: 0.32, ..LOOSE }],
    ..PLAIN
};
const EMBERS: Death = Death {
    key: "embers",
    acts: &[
        Act { take: Take::Some(0.55), order: Order::Up, over: 0.42, ragged: 0.08, up: 0.95, spread: 0.3, drag: 0.7, sway: 0.07, hues: &[(-0.12, 0.08, FIRE)], live: 0.2, fade: 0.3, floor: Floor::None, ..LOOSE },
        Act { order: Order::Up, over: 0.42, ragged: 0.06, spread: 0.15, fall: 3.4, hues: &[(-0.12, 0.08, FIRE), (0.05, 0.12, CHAR)], live: 0.32, fade: 0.2, floor: Floor::Hard(0.1), ..LOOSE },
    ],
    lights: &[(0.0, 0.8, [1.0, 0.5, 0.15], 0.5)],
    ..PLAIN
};
const SCRAP: Death = Death {
    key: "scrap",
    stirs: &[(0.0, 0.14, Stir::Tremble(0.02))],
    acts: &[
        Act { take: Take::Some(0.14), extra: true, from: 0.12, over: 0.2, out: 2.0, up: 0.9, spread: 0.6, fall: 3.0, hues: &[(0.0, 0.0, Hue::Hot([7.0, 4.0, 1.0], 1.8))], live: 0.22, fade: 0.25, ..LOOSE },
        Act { piece: 8.0, order: Order::Any, from: 0.1, over: 0.12, out: 1.1, up: 1.3, spread: 0.4, fall: 6.5, spin: 0.9, floor: Floor::Hard(0.45), live: 0.6, fade: 0.16, ..LOOSE },
    ],
    jolts: &[(0.1, 0.25)],
    ..PLAIN
};

/// By the start of the art's name.
const KINDS: &[(&str, &Death)] = &[
    ("amber_stag", &TEAR),
    ("arc_phantom", &TO_DUST),
    ("bloat_carrier", &BURST),
    ("bog_ooze", &BURST),
    ("bog_serpent", &TEAR),
    ("bog_stinger", &TEAR),
    ("boiler", &SCRAP),
    ("briarling", &PETALS),
    ("chair", &CRUMBLE),
    ("cinder_imp", &EMBERS),
    ("cog_sentry", &SCRAP),
    ("dune_colossus", &CRUMBLE),
    ("dune_wyrm", &TEAR),
    ("ember_wisp", &EMBERS),
    ("forest_bloom_stalker", &PETALS),
    ("frog_tribesman", &TEAR),
    ("frost_lurker", &SHATTER),
    ("full_one", &BURST),
    ("gilded_hound", &TEAR),
    ("glacier_maw", &SHATTER),
    ("grey_echo", &TO_DUST),
    ("guest", &TEAR),
    ("ice_revenant", &SHATTER),
    ("late_one", &CRUMBLE),
    ("leaf_rook", &PETALS),
    ("learner", &BURST),
    ("magma_golem", &EMBERS),
    ("myconid", &PETALS),
    ("not_a_rabbit", &GETS_AWAY),
    ("odd_rabbit", &GETS_AWAY),
    ("rail_hound", &SCRAP),
    ("rot_grub", &BURST),
    ("sand_shade", &TO_DUST),
    ("shepherd", &BURST),
    ("signalman", &SCRAP),
    ("slimeling", &BURST),
    ("sower", &PETALS),
    ("tall_rabbit", &GETS_AWAY),
    ("white_rabbit", &GETS_AWAY),
    ("spore_midwife", &PETALS),
    ("sporeling", &PETALS),
    ("taken", &PETALS),
    ("thorn_paramour", &PETALS),
    ("thornback_boar", &TEAR),
    ("tinder_wolf", &EMBERS),
    ("triplet", &PETALS),
    ("undone", &TO_DUST),
    ("velvet_lure", &PETALS),
    ("verdant_ooze", &BURST),
    ("waiter", &TEAR),
    ("winder", &SCRAP),
    // What bosses call up (`boss_words::summoned_look`).
    ("headstone", &CRUMBLE),
    ("lamp", &SHATTER),
    ("growth", &PETALS),
    ("roast", &BURST),
    ("goblet", &SHATTER),
    ("sweet", &BURST),
    ("grub", &BURST),
    ("piston", &SCRAP),
    ("pod", &PETALS),
    ("scale", &SHATTER),
    ("shade", &TO_DUST),
];

pub(crate) const BOSSES: &[Death] = &[
    // The dark drains out of it into the floor. Its eyes stay a moment longer.
    Death {
        key: "gloamhound",
        secs: 2.6,
        acts: &[
            Act { take: Take::Hued(340.0, 25.0), from: 1.9, over: 0.1, hues: &[(-1.9, 0.0, Hue::Hot([6.0, 0.5, 0.35], 0.0))], live: 0.25, fade: 0.15, floor: Floor::None, ..LOOSE },
            Act { take: Take::Some(0.3), order: Order::Down, from: 0.1, over: 1.1, up: 0.35, spread: 0.12, drag: 0.7, sway: 0.10, hues: &[(-0.1, 0.1, Hue::Ash([0.35, 0.25, 0.62]))], live: 0.3, fade: 0.6, floor: Floor::None, ..LOOSE },
            Act { order: Order::Up, from: 0.1, over: 1.1, ragged: 0.15, fall: 2.4, hues: &[(-0.1, 0.1, Hue::Ash([0.22, 0.15, 0.40]))], floor: Floor::Pool(0.75), live: 0.5, fade: 0.5, ..LOOSE },
        ],
        ..PLAIN
    },
    // Rust climbs it, then its plates drop off one after another, and the rest is powder.
    Death {
        key: "rustfang",
        secs: 3.4,
        stirs: &[(0.0, 2.1, Stir::Tremble(0.006))],
        acts: &[
            Act { take: Take::Some(0.62), piece: 26.0, order: Order::Slabs(5.0), from: 0.7, over: 1.3, flat: 0.25, fall: 5.5, spin: 0.22, hues: &[(-0.6, 0.4, RUST)], floor: Floor::Hard(0.24), live: 0.75, fade: 0.25, ..LOOSE },
            Act { order: Order::Slabs(5.0), from: 0.95, over: 1.35, ragged: 0.14, spread: 0.2, fall: 3.2, hues: &[(-0.8, 0.5, RUST)], floor: Floor::Pool(0.3), live: 0.5, fade: 0.35, ..LOOSE },
        ],
        jolts: &[(1.05, 0.35), (1.35, 0.35), (1.7, 0.4), (2.0, 0.4), (2.35, 0.65)],
        ..PLAIN
    },
    // She leaves the floor, others come out of her to either side, and all of them waltz up and away.
    Death {
        key: "choirmother",
        secs: 3.6,
        stirs: &[(0.0, 1.0, Stir::Rise(0.28))],
        acts: &[
            Act { take: Take::Some(0.4), extra: true, from: 0.35, over: 0.05, side: 0.75, drag: 1.0, up: 0.08, hues: &[(0.0, 0.0, Hue::Hot([0.9, 1.0, 1.5], 0.25))], live: 1.1, fade: 0.8, floor: Floor::None, ..LOOSE },
            Act { take: Take::Some(0.4), extra: true, from: 0.35, over: 0.05, side: -0.75, drag: 1.0, up: 0.08, hues: &[(0.0, 0.0, Hue::Hot([0.9, 1.0, 1.5], 0.25))], live: 1.1, fade: 0.8, floor: Floor::None, ..LOOSE },
            Act { order: Order::Up, from: 1.0, over: 1.1, ragged: 0.12, swirl: 0.55, part: 0.22, up: 0.42, hues: &[(0.1, 0.5, Hue::Ash([1.1, 1.1, 1.25]))], live: 0.7, fade: 0.55, floor: Floor::None, ..LOOSE },
        ],
        lights: &[(0.3, 2.4, [0.8, 0.85, 1.0], 0.9)],
        ..PLAIN
    },
    // What he guards gets out: it brightens in him three times, then goes off.
    Death {
        key: "pyrewarden",
        secs: 2.8,
        stirs: &[(0.0, 1.2, Stir::Swell(0.16)), (0.0, 1.2, Stir::Tremble(0.014))],
        acts: &[
            Act { take: Take::Some(0.7), extra: true, order: Order::Outward, from: 1.2, over: 0.12, out: 1.9, up: 0.7, spread: 0.5, drag: 1.7, sway: 0.07, hues: &[(0.0, 0.0, Hue::Hot([5.0, 1.2, 0.12], 1.0))], live: 0.5, fade: 0.8, floor: Floor::None, ..LOOSE },
            Act { take: Take::Under(0.06), extra: true, from: 1.2, over: 0.02, flat: 2.6, drag: 1.4, hues: &[(0.0, 0.0, Hue::Hot([4.4, 1.0, 0.10], 1.2))], live: 0.4, fade: 0.4, floor: Floor::None, ..LOOSE },
            Act { piece: 14.0, order: Order::Outward, from: 1.2, over: 0.06, out: 2.2, up: 1.5, fall: 5.0, spin: 1.5, spread: 0.3, hues: &[(-1.1, 0.9, Hue::Hot([3.0, 0.62, 0.05], 0.0)), (0.35, 0.5, CHAR)], floor: Floor::Hard(0.35), live: 0.95, fade: 0.4, ..LOOSE },
        ],
        jolts: &[(0.4, 0.2), (0.8, 0.3), (1.2, 1.0)],
        lights: &[(0.2, 0.35, [1.0, 0.5, 0.2], 0.7), (0.6, 0.35, [1.0, 0.5, 0.2], 1.1), (1.15, 1.1, [1.0, 0.55, 0.2], 3.4)],
        ..PLAIN
    },
    // It goes to bone from the feet up, stands there, and falls in a clatter.
    Death {
        key: "sepulcher",
        secs: 2.8,
        acts: &[
            Act { piece: 11.0, order: Order::Up, from: 1.25, over: 0.4, fall: 7.0, spread: 0.32, spin: 0.7, hues: &[(-1.2, 0.0, BONE)], floor: Floor::Hard(0.45), live: 0.8, fade: 0.25, ..LOOSE },
        ],
        jolts: &[(1.45, 0.3), (1.65, 0.3), (1.85, 0.25)],
        ..PLAIN
    },
    // There was nobody in the vestments: they empty from the middle, then the shell folds down.
    Death {
        key: "hollowbishop",
        secs: 3.0,
        acts: &[
            Act { take: Take::Hued(75.0, 150.0), from: 2.0, over: 0.3, up: 0.5, drag: 0.8, sway: 0.08, hues: &[(-2.0, 0.0, Hue::Hot([0.9, 3.4, 0.7], 0.0))], live: 0.25, fade: 0.4, floor: Floor::None, ..LOOSE },
            Act { take: Take::Some(0.66), order: Order::Outward, from: 0.15, over: 1.2, ragged: 0.1, gather: Some((0.0, 0.5, 0.5)), hues: &[(-0.05, 0.05, Hue::Ash([0.12, 0.10, 0.14]))], live: 0.25, fade: 0.25, floor: Floor::None, ..LOOSE },
            Act { order: Order::Down, from: 1.45, over: 0.6, ragged: 0.05, fall: 1.7, sway: 0.04, hues: &[(0.0, 0.5, DUST)], floor: Floor::Pool(0.18), live: 0.35, fade: 0.45, ..LOOSE },
        ],
        ..PLAIN
    },
    // Its own jaws shut on it twice, and at the second every quill goes.
    Death {
        key: "ironmaw",
        secs: 2.8,
        stirs: &[(0.1, 0.5, Stir::Bite(0.34)), (0.65, 0.5, Stir::Bite(0.42))],
        acts: &[
            Act { take: Take::Hued(170.0, 230.0), piece: 2.0, order: Order::Outward, from: 1.15, over: 0.1, out: 2.6, spread: 0.15, drag: 1.3, hues: &[(-0.05, 0.0, ARC)], live: 0.45, fade: 0.5, floor: Floor::None, ..LOOSE },
            Act { piece: 12.0, order: Order::Down, from: 1.2, over: 0.35, flat: 0.35, fall: 6.0, spin: 0.4, floor: Floor::Hard(0.3), live: 0.85, fade: 0.3, ..LOOSE },
        ],
        jolts: &[(0.6, 0.6), (1.15, 1.0)],
        lights: &[(0.58, 0.25, [0.4, 0.8, 1.0], 0.8), (1.13, 0.8, [0.4, 0.8, 1.0], 2.2)],
        ..PLAIN
    },
    // Light shows in the seam, the two halves of it lean apart, and each comes down in blocks.
    Death {
        key: "weepingcolossus",
        secs: 3.6,
        stirs: &[(0.0, 1.0, Stir::Tremble(0.007))],
        acts: &[
            Act { take: Take::Hued(28.0, 60.0), from: 1.2, over: 0.9, up: 0.55, sway: 0.05, drag: 0.5, hues: &[(-1.2, 0.6, GOLD)], live: 0.6, fade: 0.6, floor: Floor::None, ..LOOSE },
            Act { take: Take::Some(0.35), extra: true, order: Order::Inward, from: 0.9, over: 0.5, ragged: 0.2, up: 1.1, drag: 0.5, gather: Some((0.0, 1.6, 1.4)), hues: &[(0.0, 0.0, GOLD)], live: 0.5, fade: 0.8, floor: Floor::None, ..LOOSE },
            Act { piece: 17.0, order: Order::Slabs(6.0), from: 1.0, over: 1.0, ragged: 0.05, part: 0.42, fall: 4.6, spin: 0.16, floor: Floor::Hard(0.16), live: 1.05, fade: 0.35, ..LOOSE },
        ],
        jolts: &[(1.0, 0.5), (1.6, 0.35), (1.95, 0.4), (2.3, 0.45), (2.6, 0.5)],
        lights: &[(0.4, 2.2, [1.0, 0.8, 0.35], 1.8)],
        ..PLAIN
    },
    // The water comes for it: it runs down into a pool that takes it under, and breath comes up.
    Death {
        key: "miredrowned",
        secs: 3.0,
        stirs: &[(0.25, 2.3, Stir::Rise(-1.0)), (0.25, 2.3, Stir::Slump(0.14))],
        acts: &[
            Act { take: Take::Under(0.36), extra: true, piece: 3.0, from: 0.0, over: 0.6, flat: 0.75, fall: 3.0, drag: 1.3, hues: &[(0.0, 0.0, Hue::Hot([0.35, 1.9, 1.6], 0.0))], live: 1.9, fade: 0.45, floor: Floor::Pool(0.35), ..LOOSE },
            Act { take: Take::Some(0.07), extra: true, piece: 3.0, order: Order::Any, from: 0.6, over: 1.5, up: 0.45, sway: 0.05, hues: &[(0.0, 0.0, Hue::Hot([0.7, 1.7, 1.2], 0.6))], live: 0.35, fade: 0.2, floor: Floor::None, ..LOOSE },
            Act { take: Take::Some(0.45), order: Order::Down, from: 0.3, over: 1.4, ragged: 0.2, fall: 1.8, hues: &[(-0.2, 0.3, Hue::Ash([0.34, 0.62, 0.45]))], floor: Floor::Pool(0.5), live: 0.55, fade: 0.4, ..LOOSE },
            Act { from: 2.55, over: 0.1, fall: 1.0, floor: Floor::None, live: 0.1, fade: 0.2, ..LOOSE },
        ],
        ..PLAIN
    },
    // Its fire all runs out at the mouth, and the rings behind it go cold and drop, from the tail up.
    Death {
        key: "ashenleviathan",
        secs: 3.8,
        stirs: &[(0.0, 1.5, Stir::Tremble(0.02)), (0.1, 0.9, Stir::Swell(0.07)), (1.1, 1.9, Stir::Slump(0.16))],
        acts: &[
            Act { take: Take::Over(0.62), extra: true, piece: 3.0, order: Order::Any, from: 0.1, over: 1.7, up: 1.5, side: 0.5, spread: 0.5, fall: 1.7, drag: 0.4, hues: &[(0.0, 0.0, FIRE)], live: 0.6, fade: 0.5, floor: Floor::Hard(0.2), ..LOOSE },
            Act { piece: 4.0, order: Order::Up, from: 0.9, over: 1.7, ragged: 0.10, up: 0.1, spread: 0.16, fall: 2.6, spin: 0.5, hues: &[(-0.9, 0.3, FIRE), (-0.35, 0.3, Hue::Ash([0.30, 0.27, 0.28]))], floor: Floor::Hard(0.25), live: 0.45, fade: 0.5, ..LOOSE },
        ],
        jolts: &[(1.0, 0.3), (1.5, 0.4), (2.0, 0.45), (2.5, 0.6)],
        lights: &[(0.05, 1.9, [1.0, 0.5, 0.15], 2.0)],
        ..PLAIN
    },
    // He comes undone in roses, from the hands in, and they circle where he stood.
    Death {
        key: "briarlord",
        secs: 2.8,
        acts: &[
            Act { take: Take::Some(0.6), piece: 4.0, order: Order::Inward, from: 0.1, over: 1.1, swirl: 0.32, part: 0.3, up: 0.35, fall: 0.35, sway: 0.09, spin: 0.7, hues: &[(-0.1, 0.1, Hue::Ash([1.9, 0.16, 0.24]))], live: 1.05, fade: 0.5, floor: Floor::Hard(0.0), ..LOOSE },
            Act { piece: 3.0, order: Order::Inward, from: 0.2, over: 1.1, fall: 1.4, sway: 0.10, spin: 0.4, hues: &[(-0.1, 0.1, Hue::Ash([0.24, 0.62, 0.22]))], floor: Floor::Pool(0.4), live: 0.9, fade: 0.5, ..LOOSE },
        ],
        ..PLAIN
    },
    Death {
        key: meld_proto::bosses::BRIAR_RETURNED,
        secs: 4.2,
        stirs: &[(0.0, 1.5, Stir::Tremble(0.009))],
        acts: &[
            Act { take: Take::Some(0.55), order: Order::Down, from: 0.1, over: 1.2, ragged: 0.10, fall: 2.6, spread: 0.08, hues: &[(-0.2, 0.2, Hue::Ash([0.16, 0.14, 0.20]))], floor: Floor::Pool(0.6), live: 0.6, fade: 0.5, ..LOOSE },
            Act { piece: 9.0, order: Order::Down, from: 1.6, over: 0.55, ragged: 0.12, side: 0.12, spread: 0.3, up: 0.15, fall: 6.2, spin: 0.6, hues: &[(-1.6, 1.2, BONE)], floor: Floor::Hard(0.42), live: 1.35, fade: 0.35, ..LOOSE },
        ],
        jolts: &[(1.95, 0.3), (2.15, 0.25), (2.35, 0.35), (2.6, 0.2)],
        ..PLAIN
    },
    // She pulls out: one car after another, faster and faster, and last the lamp.
    Death {
        key: "termina",
        secs: 3.8,
        stirs: &[(0.0, 0.9, Stir::Tremble(0.010))],
        acts: &[
            Act { take: Take::Some(0.05), extra: true, piece: 2.0, order: Order::Cars(7.0), from: 0.8, over: 1.7, up: 0.8, side: -0.7, spread: 0.5, fall: 3.0, hues: &[(0.0, 0.0, Hue::Hot([5.0, 3.0, 0.9], 1.6))], live: 0.25, fade: 0.3, ..LOOSE },
            Act { take: Take::Some(0.10), extra: true, order: Order::Any, from: 0.0, over: 2.4, up: 0.7, spread: 0.25, drag: 0.8, sway: 0.06, hues: &[(0.0, 0.0, Hue::Ash([1.0, 1.0, 1.05]))], live: 0.2, fade: 0.5, floor: Floor::None, ..LOOSE },
            Act { piece: 400.0, order: Order::Cars(7.0), from: 0.8, over: 1.7, push: 5.5, floor: Floor::None, live: 0.95, fade: 0.3, ..LOOSE },
        ],
        jolts: &[(0.8, 0.45), (1.09, 0.35), (1.37, 0.35), (1.65, 0.35), (1.94, 0.35), (2.22, 0.35), (2.5, 0.35)],
        lights: &[(0.1, 0.5, [1.0, 0.85, 0.5], 1.2), (0.75, 2.3, [1.0, 0.75, 0.35], 1.6)],
        ..PLAIN
    },
    // She withers to a husk, and the husk flowers. Nothing of hers is wasted.
    Death {
        key: "nestiph",
        secs: 4.0,
        stirs: &[(0.0, 1.5, Stir::Slump(0.10))],
        acts: &[
            Act { take: Take::Some(0.42), piece: 3.0, order: Order::Up, from: 1.5, over: 0.8, out: 0.35, up: 0.5, drag: 0.9, fall: 0.22, sway: 0.10, spin: 0.3, hues: &[(-1.5, 0.5, Hue::Ash([0.52, 0.38, 0.22])), (-0.15, 0.1, Hue::Ash([1.75, 0.85, 1.25]))], live: 0.8, fade: 0.7, floor: Floor::Hard(0.0), ..LOOSE },
            Act { take: Take::Some(0.45), order: Order::Up, from: 1.7, over: 0.9, up: 0.55, swirl: 0.12, sway: 0.08, hues: &[(-1.6, 0.5, Hue::Ash([0.52, 0.38, 0.22])), (-0.1, 0.1, Hue::Hot([1.0, 3.2, 0.7], 0.45))], live: 0.6, fade: 0.7, floor: Floor::None, ..LOOSE },
            Act { order: Order::Down, from: 1.7, over: 0.7, fall: 2.2, spread: 0.15, hues: &[(-1.6, 0.5, Hue::Ash([0.52, 0.38, 0.22])), (0.5, 0.2, Hue::Ash([0.32, 0.85, 0.26]))], floor: Floor::Pool(0.55), live: 0.9, fade: 0.5, ..LOOSE },
        ],
        lights: &[(1.4, 2.2, [0.55, 1.0, 0.45], 1.5)],
        ..PLAIN
    },
    // One mouthful too many: he fills, and fills, and everything he ate comes back up as gold.
    Death {
        key: "slake",
        secs: 3.8,
        stirs: &[(0.0, 0.4, Stir::Swell(0.12)), (0.5, 0.4, Stir::Swell(0.16)), (1.0, 0.45, Stir::Swell(0.24)), (0.9, 0.6, Stir::Tremble(0.016))],
        acts: &[
            Act { take: Take::Some(0.55), extra: true, piece: 2.0, order: Order::Any, from: 1.5, over: 0.9, out: 0.35, up: 2.6, flat: 0.35, spread: 0.3, fall: 4.4, hues: &[(0.0, 0.0, Hue::Hot([3.4, 2.2, 0.55], 0.35))], floor: Floor::Hard(0.45), live: 1.0, fade: 0.3, ..LOOSE },
            Act { piece: 5.0, order: Order::Outward, from: 1.45, over: 0.08, out: 1.5, up: 1.7, spread: 0.5, fall: 4.4, spin: 0.9, floor: Floor::Hard(0.4), live: 1.5, fade: 0.4, ..LOOSE },
        ],
        jolts: &[(0.4, 0.25), (0.9, 0.35), (1.45, 1.0), (1.9, 0.4)],
        lights: &[(1.4, 1.8, [1.0, 0.8, 0.35], 2.8)],
        ..PLAIN
    },
    // He breaks, and is whole, and breaks, and is whole, and then every hour of it goes to one point.
    Death {
        key: "ometus",
        secs: 4.6,
        acts: &[
            Act { take: Take::Some(0.25), extra: true, from: 0.05, over: 0.1, out: 1.4, drag: 2.2, swirl: 0.10, gather: Some((0.0, 0.55, 2.2)), hues: &[(0.0, 0.0, ARC)], live: 1.6, fade: 0.4, floor: Floor::None, ..LOOSE },
            Act { piece: 15.0, order: Order::Outward, from: 0.05, over: 0.10, out: 1.25, drag: 1.6, spin: 0.30, wheel: 0.06, gather: Some((0.0, 0.55, 2.2)), live: 1.75, fade: 0.35, floor: Floor::None, ..LOOSE },
        ],
        jolts: &[(0.15, 0.8), (1.35, 0.8), (2.4, 0.9), (4.1, 1.0)],
        lights: &[(0.1, 0.6, [0.5, 0.8, 1.0], 2.0), (1.3, 0.6, [0.5, 0.8, 1.0], 2.0), (2.35, 0.6, [0.5, 0.8, 1.0], 2.4), (3.9, 0.7, [0.8, 0.9, 1.0], 4.0)],
        clock: &[(0.0, 0.0), (0.12, 0.05), (0.75, 0.75), (1.25, 0.0), (1.33, 0.05), (1.85, 0.75), (2.25, 0.0), (2.35, 0.05), (4.6, 2.3)],
        ..PLAIN
    },
    // It goes back down the hole it came up, feet first, and the ears are the last of it.
    Death {
        key: "hindmost",
        secs: 4.3,
        stirs: &[(0.0, 1.0, Stir::Tremble(0.020)), (0.2, 2.6, Stir::Slump(0.42))],
        acts: &[
            Act { take: Take::Some(0.12), extra: true, piece: 2.0, order: Order::Any, from: 0.2, over: 2.0, up: 1.4, spread: 0.6, fall: 3.2, hues: &[(0.0, 0.0, Hue::Ash([1.5, 1.4, 1.35]))], live: 0.6, fade: 0.3, ..LOOSE },
            Act { piece: 4.0, order: Order::Up, from: 0.5, over: 2.4, ragged: 0.06, swirl: 0.55, drag: 0.4, gather: Some((0.0, 0.05, 1.1)), hues: &[(-0.1, 0.2, Hue::Ash([0.16, 0.10, 0.24]))], floor: Floor::None, live: 0.8, fade: 0.3, ..LOOSE },
        ],
        jolts: &[(0.2, 0.5), (1.0, 0.4), (1.9, 0.5), (3.0, 0.9)],
        lights: &[(0.1, 1.2, [0.8, 0.2, 0.3], 1.4)],
        ..PLAIN
    },
    // All it took in goes its own way: the colors hop off, and the rest is a puddle.
    Death {
        key: meld_proto::bosses::HIDDEN,
        secs: 4.4,
        stirs: &[(0.0, 0.9, Stir::Tremble(0.012)), (0.0, 2.4, Stir::Slump(0.35))],
        acts: &[
            Act { take: Take::Hued(214.0, 158.0), piece: 24.0, order: Order::Down, from: 0.4, over: 1.6, ragged: 0.35, flat: 0.75, out: 0.35, up: 1.5, spread: 0.35, fall: 4.2, floor: Floor::Hard(0.74), live: 1.7, fade: 0.3, ..LOOSE },
            Act { piece: 2.0, order: Order::Down, from: 0.8, over: 1.9, ragged: 0.2, fall: 1.9, spread: 0.06, floor: Floor::Pool(0.65), live: 0.75, fade: 0.6, ..LOOSE },
        ],
        jolts: &[(0.5, 0.4), (1.4, 0.3), (2.4, 0.5)],
        ..PLAIN
    },
    // It unscrews: its rings turn against each other, let go from the outside, and it all drops.
    Death {
        key: "cogwright",
        secs: 3.0,
        acts: &[
            Act { take: Take::Some(0.16), extra: true, order: Order::Rings(5.0), from: 0.4, over: 1.0, out: 1.3, spread: 0.5, fall: 2.4, hues: &[(0.0, 0.0, ARC)], live: 0.3, fade: 0.35, ..LOOSE },
            Act { piece: 5.0, order: Order::Rings(5.0), from: 0.2, over: 0.8, wheel: 0.42, out: 0.16, up: 0.55, fall: 1.25, floor: Floor::Hard(0.4), live: 1.55, fade: 0.35, ..LOOSE },
        ],
        jolts: &[(0.3, 0.3), (0.52, 0.3), (0.75, 0.3), (0.97, 0.3), (1.8, 0.5)],
        lights: &[(0.25, 1.4, [0.5, 0.75, 1.0], 1.5)],
        ..PLAIN
    },
    // Its cap comes off whole and sails up in spores, and the body goes to milk.
    Death {
        key: "vatmother",
        secs: 3.4,
        stirs: &[(0.0, 0.4, Stir::Slump(0.12))],
        acts: &[
            Act { take: Take::Over(0.70), extra: true, order: Order::Any, from: 0.45, over: 1.3, up: 0.25, spread: 0.35, drag: 0.7, sway: 0.10, hues: &[(0.0, 0.0, Hue::Hot([1.9, 1.5, 0.8], 0.4))], live: 0.4, fade: 0.6, floor: Floor::None, ..LOOSE },
            Act { take: Take::Over(0.74), piece: 400.0, from: 0.4, over: 0.0, up: 0.95, fall: 0.55, side: 0.16, spin: 0.05, floor: Floor::None, live: 2.1, fade: 0.5, ..LOOSE },
            Act { order: Order::Down, from: 0.5, over: 1.2, ragged: 0.12, fall: 2.4, spread: 0.05, hues: &[(0.0, 0.2, Hue::Ash([1.35, 1.3, 1.12]))], floor: Floor::Pool(0.6), live: 0.95, fade: 0.5, ..LOOSE },
        ],
        jolts: &[(0.4, 0.5)],
        ..PLAIN
    },
    // The curtain comes down fold by fold, and is drawn off to both sides.
    Death {
        key: "velvetmaw",
        secs: 2.8,
        acts: &[
            Act { take: Take::Some(0.75), order: Order::Folds(11.0), from: 0.15, over: 1.1, fall: 3.2, sway: 0.03, hues: &[(-0.1, 0.1, Hue::Ash([1.5, 0.10, 0.22]))], floor: Floor::Pool(1.15), live: 1.05, fade: 0.45, ..LOOSE },
            Act { order: Order::Folds(11.0), from: 0.25, over: 1.1, fall: 2.0, sway: 0.05, spread: 0.1, hues: &[(0.0, 0.1, GOLD)], live: 0.3, fade: 0.4, ..LOOSE },
        ],
        ..PLAIN
    },
    // One twin goes, and the other a beat after it.
    Death {
        key: "twingolem",
        secs: 2.6,
        stirs: &[(0.0, 1.0, Stir::Tremble(0.008))],
        acts: &[
            Act { piece: 10.0, order: Order::Cars(2.0), from: 0.15, over: 0.9, ragged: 0.12, part: 0.3, fall: 6.0, spin: 0.3, hues: &[(-0.1, 0.05, Hue::Ash([0.55, 0.85, 0.65]))], floor: Floor::Hard(0.25), live: 1.05, fade: 0.3, ..LOOSE },
        ],
        jolts: &[(0.4, 0.6), (1.3, 0.8)],
        ..PLAIN
    },
];

fn boss_death(key: &str) -> Option<&'static Death> {
    BOSSES.iter().find(|d| d.key == key)
}

fn manner(kind: &str) -> Option<&'static Death> {
    KINDS.iter().find(|(k, _)| kind.strip_prefix(k).is_some_and(|r| r.is_empty() || r.starts_with('_'))).map(|(_, d)| *d)
}

fn death_of(c: &CombatantView) -> &'static Death {
    let status = |of: &str| c.statuses.iter().find_map(|s| s.strip_prefix(of));
    let kind = crate::echo_fx::kind_of(&c.statuses, crate::overworld::creature_kind(&c.name));
    let boss = status("boss:").and_then(boss_death).or_else(|| boss_death(&kind));
    let undead = || (status("faction:") == Some("undead")).then_some(&TO_DUST);
    boss.or_else(|| manner(&kind)).or_else(undead).unwrap_or(&TEAR)
}

fn is_grand(d: &Death) -> bool {
    boss_death(d.key).is_some()
}

/// How long one takes on screen.
fn length(d: &Death, feel: &BattleFeel) -> f32 {
    d.secs * if is_grand(d) { feel.boss_death_pace } else { feel.death_secs }
}

fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ (x >> 16)
}

/// The `n`th chance of this seed, 0 to 1.
fn chance(seed: u32, n: u32) -> f32 {
    hash(seed.wrapping_add(n.wrapping_mul(0x9e37_79b9))) as f32 / u32::MAX as f32
}

fn either(seed: u32, n: u32) -> f32 {
    chance(seed, n) * 2.0 - 1.0
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[derive(Clone, Debug)]
struct Chip {
    act: u8,
    home: Vec2,
    half: Vec2,
    /// Its corner of the art, 0 to 1, and how wide.
    uv: [f32; 4],
    /// The middle of the piece it is part of.
    hub: Vec2,
    seed: u32,
    piece: u32,
    ring: f32,
    /// When it comes loose.
    at: f32,
}

struct Pixels<'a> {
    data: &'a [u8],
    wide: usize,
    high: usize,
}

impl Pixels<'_> {
    fn at(&self, x: usize, y: usize) -> [u8; 4] {
        let i = (y * self.wide + x) * 4;
        [self.data[i], self.data[i + 1], self.data[i + 2], self.data[i + 3]]
    }
}

/// `(hue in degrees, how colored, how light)`
fn hsv([r, g, b]: [f32; 3]) -> (f32, f32, f32) {
    let c = Color::srgb(r, g, b);
    let h = Hsva::from(c);
    (h.hue, h.saturation, h.value)
}

impl Take {
    fn has(self, home: Vec2, rgb: [f32; 3], seed: u32) -> bool {
        let (hue, sat, val) = hsv(rgb);
        match self {
            Take::All => true,
            Take::Some(share) => chance(seed, 90) < share,
            Take::Hued(lo, hi) => {
                let within = if lo <= hi { (lo..=hi).contains(&hue) } else { hue >= lo || hue <= hi };
                within && sat > 0.42 && val > 0.45
            }
            Take::Under(y) => home.y < y,
            Take::Over(y) => home.y > y,
        }
    }
}

impl Order {
    /// When a piece's turn comes, 0 to 1.
    fn turn(self, hub: Vec2, half_wide: f32, seed: u32) -> f32 {
        let across = ((hub.x / half_wide.max(0.01)) * 0.5 + 0.5).clamp(0.0, 1.0);
        let high = hub.y.clamp(0.0, 1.0);
        let far = (Vec2::new(hub.x, hub.y - 0.5).length() / 0.62).clamp(0.0, 1.0);
        let step = |t: f32, n: f32| (t * n).floor().min(n - 1.0) / (n - 1.0).max(1.0);
        match self {
            Order::Any => chance(seed, 1),
            Order::Down => 1.0 - high,
            Order::Up => high,
            Order::Outward => far,
            Order::Inward => 1.0 - far,
            Order::Cars(n) => step(1.0 - across, n),
            Order::Folds(n) => chance(step(across, n).to_bits(), 7),
            Order::Slabs(n) => step(1.0 - high, n),
            Order::Rings(n) => step(1.0 - far, n),
        }
    }
}

/// Which piece `(x, y)` is part of, and the middle of it: the nearest of a scatter of points one
/// piece apart.
fn piece_of(x: f32, y: f32, wide: f32, salt: u32) -> (u32, Vec2) {
    let cell = Vec2::new((x / wide).floor(), (y / wide).floor());
    let mut best = (f32::INFINITY, 0, Vec2::ZERO);
    for dy in -1..=1 {
        for dx in -1..=1 {
            let c = cell + Vec2::new(dx as f32, dy as f32);
            let seed = hash((c.x as i32 as u32).wrapping_mul(0x1f1f_1f1f) ^ (c.y as i32 as u32).wrapping_mul(0x6b43_a9b5) ^ salt);
            let hub = (c + Vec2::new(chance(seed, 2), chance(seed, 3))) * wide;
            let far = hub.distance_squared(Vec2::new(x, y));
            if far < best.0 {
                best = (far, seed, hub);
            }
        }
    }
    (best.1, best.2)
}

/// The art's own frame against the body's: pixels in, body heights out, with 0 at the floor.
struct Frame {
    /// Body heights to a pixel.
    unit: f32,
    middle: f32,
    /// The pixel row of the floor.
    floor: f32,
    half_wide: f32,
}

impl Frame {
    /// `floor` is how far the floor is below the top of the canvas, as a share of it.
    fn of(px: &Pixels, floor: f32) -> Option<Frame> {
        let (mut lo, mut hi) = ((usize::MAX, usize::MAX), (0, 0));
        for y in 0..px.high {
            for x in 0..px.wide {
                if px.at(x, y)[3] >= 128 {
                    lo = (lo.0.min(x), lo.1.min(y));
                    hi = (hi.0.max(x + 1), hi.1.max(y + 1));
                }
            }
        }
        (hi.0 > 0).then(|| {
            let unit = 1.0 / (hi.1 - lo.1) as f32;
            Frame {
                unit,
                middle: (lo.0 + hi.0) as f32 * 0.5,
                floor: floor * px.high as f32,
                half_wide: (hi.0 - lo.0) as f32 * 0.5 * unit,
            }
        })
    }

    fn to_body(&self, p: Vec2) -> Vec2 {
        Vec2::new((p.x - self.middle) * self.unit, (self.floor - p.y) * self.unit)
    }
}

fn cut(px: &Pixels, frame: &Frame, death: &Death, most: usize) -> Vec<Chip> {
    let blocks = |n: usize| {
        let mut all = Vec::new();
        for by in (0..px.high).step_by(n) {
            for bx in (0..px.wide).step_by(n) {
                let (mut sum, mut count) = ([0.0f32; 3], 0.0f32);
                for y in by..(by + n).min(px.high) {
                    for x in bx..(bx + n).min(px.wide) {
                        let p = px.at(x, y);
                        if p[3] >= 128 {
                            (0..3).for_each(|i| sum[i] += f32::from(p[i]) / 255.0);
                            count += 1.0;
                        }
                    }
                }
                if count > 0.0 {
                    all.push((bx, by, sum.map(|c| c / count)));
                }
            }
        }
        all
    };
    let mut n = 1;
    let mut all = blocks(n);
    while all.len() > most {
        n += 1;
        all = blocks(n);
    }
    let mut chips = Vec::with_capacity(all.len());
    for (bx, by, rgb) in all {
        let mid = Vec2::new(bx as f32 + n as f32 * 0.5, by as f32 + n as f32 * 0.5);
        let home = frame.to_body(mid);
        let seed = hash((bx as u32) << 16 | by as u32);
        let mut taken = false;
        for (i, act) in death.acts.iter().enumerate() {
            // A piece is taken whole, or it leaves holes behind it.
            let (piece, hub) = if act.piece > n as f32 {
                piece_of(mid.x, mid.y, act.piece, i as u32)
            } else {
                (seed ^ i as u32, mid)
            };
            let picked = if matches!(act.take, Take::Some(_)) { hash(piece ^ 0x51ed) } else { seed };
            if (taken && !act.extra) || !act.take.has(home, rgb, picked) {
                continue;
            }
            taken |= !act.extra;
            let hub = if act.piece >= 100.0 { home } else { frame.to_body(hub) };
            let far = (Vec2::new(hub.x, hub.y - 0.5).length() / 0.62).clamp(0.0, 0.999);
            chips.push(Chip {
                act: i as u8,
                home,
                half: Vec2::splat(n as f32 * 0.5 * frame.unit),
                uv: [
                    bx as f32 / px.wide as f32,
                    by as f32 / px.high as f32,
                    n as f32 / px.wide as f32,
                    n as f32 / px.high as f32,
                ],
                hub,
                seed,
                piece: if act.piece >= 100.0 { i as u32 } else { piece },
                ring: (far * 5.0).floor(),
                at: act.from + act.over * act.order.turn(hub, frame.half_wide, piece) + act.ragged * chance(piece, 4),
            });
        }
    }
    chips
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Placed {
    at: Vec3,
    /// Against what it was cut at, across and up.
    size: Vec2,
    turn: f32,
    hue: Hue,
    /// Seconds since it took that hue.
    worn: f32,
}

impl Death {
    /// Where a part of the body is before it comes loose, and its size.
    fn stirred(&self, home: Vec2, t: f32) -> (Vec2, Vec2) {
        let (mut p, mut size) = (home, Vec2::ONE);
        for &(from, secs, stir) in self.stirs {
            let u = ((t - from) / secs).clamp(0.0, 1.0);
            match stir {
                Stir::Tremble(far) if u > 0.0 && u < 1.0 => {
                    p.x += far * (t * 83.0).sin().signum() * (0.4 + 0.6 * u);
                }
                Stir::Tremble(_) => {}
                Stir::Swell(by) => size *= 1.0 + by * smooth(u),
                Stir::Rise(by) => p.y += by * smooth(u),
                Stir::Slump(by) => size *= Vec2::new(1.0 + by * 0.7 * smooth(u), 1.0 - by * smooth(u)),
                Stir::Bolt(hops, far) => {
                    let gone = u.powf(1.5);
                    p.x += far * gone;
                    p.y += 0.34 * (gone * hops * std::f32::consts::PI).sin().abs();
                }
                Stir::Bite(gap) => {
                    // Slow to open and quick to shut.
                    let open = if u < 0.7 { smooth(u / 0.7) } else { 1.0 - ((u - 0.7) / 0.3).powi(2) };
                    p.y += if home.y > 0.5 { gap * open } else { -gap * 0.12 * open };
                }
            }
        }
        (p * size, size)
    }

    /// Where a chip is `t` seconds in, or nothing once it is gone (or not there yet).
    fn place(&self, c: &Chip, t: f32) -> Option<Placed> {
        let act = &self.acts[c.act as usize];
        let a = t - c.at;
        let mut hue = (Hue::Own, 0.0);
        for (i, &(from, over, h)) in act.hues.iter().enumerate() {
            let since = a - from - over * chance(c.seed, 20 + i as u32);
            if since >= 0.0 {
                hue = (h, since);
            }
        }
                if a < 0.0 {
            let (at, size) = self.stirred(c.home, t);
            return (!act.extra).then_some(Placed { at: at.extend(0.0), size, turn: 0.0, hue: hue.0, worn: hue.1 });
        }
        let left = act.live * (0.75 + 0.25 * chance(c.seed, 5)) + act.fade - a;
        if left <= 0.0 {
            return None;
        }
        let (from, mut size) = self.stirred(c.home, c.at);
        let (hub, _) = self.stirred(c.hub, c.at);
        let r = |n: u32| either(c.piece, n);
        let middle = Vec2::new(0.0, 0.5);
        // Faster the further out it was, so the middle of it is not left empty.
        let away = (hub - middle) * 1.8 + Vec2::from_angle(chance(c.piece, 6) * TAU) * 0.15;
        let round = Vec2::from_angle(chance(c.piece, 7) * TAU);
        let mut v = Vec3::new(act.side, act.up * (0.75 + 0.25 * r(8)), 0.0);
        v += (away * act.out * (0.65 + 0.35 * chance(c.piece, 9))).extend(0.0);
        v += Vec3::new(round.x, 0.0, round.y) * act.flat * (0.5 + 0.5 * chance(c.piece, 10));
        v += Vec3::new(r(11), r(12), r(13)) * act.spread;
        v.x += act.part * if hub.x < 0.0 { -1.0 } else { 1.0 };
        // A little depth, or a heap is a line.
        v.z += (act.out + act.fall * 0.06) * 0.35 * r(14);

        let run = |a: f32| if act.drag > 0.0 { (1.0 - (-act.drag * a).exp()) / act.drag } else { a };
        // The lowest point of a piece has to come to rest and not its middle.
        let deep = (c.home - c.hub).length().max(c.half.y);
        let rest = (deep * 0.5).min(hub.y.max(0.0));
        let mut fly = a;
        let mut high = hub.y + v.y * run(a) - 0.5 * act.fall * a * a;
        let mut since_down = None;
        if act.floor != Floor::None && act.fall > 0.0 {
            let (up, drop) = (v.y, hub.y - rest);
            let down = (up + (up * up + 2.0 * act.fall * drop.max(0.0)).sqrt()) / act.fall;
            if act.drag == 0.0 && a >= down || act.drag > 0.0 && high <= rest {
                since_down = Some(if act.drag > 0.0 { a * 0.4 } else { a - down });
                fly = if act.drag > 0.0 { a } else { down + (a - down).min(0.5) * 0.35 };
                high = rest;
                if let (Floor::Hard(keep), true) = (act.floor, act.drag == 0.0) {
                    let (mut speed, mut left) = ((act.fall * down - up) * keep, a - down);
                    fly = down + (a - down).min(0.6 + keep) * (0.3 + keep * 0.7);
                    while speed > 0.12 {
                        let hop = 2.0 * speed / act.fall;
                        if left < hop {
                            high = rest + speed * left - 0.5 * act.fall * left * left;
                            break;
                        }
                        left -= hop;
                        speed *= keep;
                    }
                }
            }
        }
        let mut p = Vec3::new(hub.x + v.x * run(fly) + 0.5 * act.push * a * a, high, v.z * run(fly));
        if act.sway > 0.0 && since_down.is_none() {
            p.x += act.sway * (a * (3.0 + 2.0 * chance(c.piece, 15)) + chance(c.piece, 16) * TAU).sin() * (a * 3.0).min(1.0);
        }
        if let (Floor::Pool(wide), Some(b)) = (act.floor, since_down) {
            let far = wide * (1.0 - (-2.6 * b).exp()) * chance(c.piece, 17).sqrt();
            p += Vec3::new(round.x, 0.0, round.y * 0.7) * far;
            size *= Vec2::new(1.5, 1.0).lerp(Vec2::ONE, (-9.0 * b).exp());
        }
        let mut turn = act.spin * r(18) * TAU * fly;
        if act.wheel != 0.0 {
            let by = act.wheel * TAU * (a.min(1.4) * a.min(1.4)) * if c.ring as i32 % 2 == 0 { 1.0 } else { -1.0 };
            let arm = Vec2::from_angle(by).rotate(hub - middle) - (hub - middle);
            let share = if since_down.is_some() { 0.0 } else { 1.0 };
            p += arm.extend(0.0) * share;
            turn += by * share;
        }
        let mut off = from - hub;
        if let Some((x, y, secs)) = act.gather {
            let u = (a / secs).clamp(0.0, 1.0).powi(4);
            p = p.lerp(Vec3::new(x, y, 0.0), u);
            off *= 1.0 - u;
        }
        p += Vec2::from_angle(turn).rotate(off).extend(0.0);
        if act.swirl != 0.0 {
            let (sin, cos) = (act.swirl * TAU * a).sin_cos();
            (p.x, p.z) = (p.x * cos - p.z * sin, p.x * sin + p.z * cos);
        }
        if act.floor != Floor::None {
            p.y = p.y.max(c.half.y * 0.5);
        }
        Some(Placed { at: p, size: size * smooth(left / act.fade.max(0.01)), turn, hue: hue.0, worn: hue.1 })
    }

    /// The clock on the wall to seconds into the death.
    fn when(&self, t: f32) -> f32 {
        let Some(i) = self.clock.windows(2).position(|w| t < w[1].0) else {
            return self.clock.last().map_or(t, |last| last.1 + t - last.0);
        };
        let ((t0, a), (t1, b)) = (self.clock[i], self.clock[i + 1]);
        a + (b - a) * ((t - t0) / (t1 - t0)).clamp(0.0, 1.0)
    }

    fn light(&self, t: f32) -> Option<(Vec3, f32)> {
        let mut sum = (Vec3::ZERO, 0.0);
        for &(at, secs, rgb, much) in self.lights {
            let u = (t - at) / secs;
            if (0.0..1.0).contains(&u) {
                let now = much * (u / 0.12).min(1.0) * (1.0 - u);
                sum = (sum.0 + Vec3::from(rgb) * now, sum.1 + now);
            }
        }
        (sum.1 > 0.0).then(|| (sum.0 / sum.1, sum.1))
    }
}

/// The body's art over a gray copy of it, so a chip can take any color without losing its shading.
fn two_ways(art: &Image, burnt_out: bool) -> Option<Image> {
    let data = art.data.as_ref()?;
    let size = art.texture_descriptor.size;
    if data.len() != (size.width * size.height * 4) as usize {
        return None;
    }
    let mut both = data.clone();
    for p in data.as_chunks::<4>().0 {
        let [r, g, b] = [p[0], p[1], p[2]].map(f32::from);
        let gray = if burnt_out { 0.0 } else { GRAY.0 + GRAY.1 * (0.3 * r + 0.59 * g + 0.11 * b) };
        both.extend([gray as u8, gray as u8, gray as u8, p[3]]);
    }
    let size = Extent3d { height: size.height * 2, ..size };
    let mut made = Image::new(size, TextureDimension::D2, both, art.texture_descriptor.format, RenderAssetUsages::RENDER_WORLD);
    made.sampler = art.sampler.clone();
    Some(made)
}

struct Going {
    death: &'static Death,
    age: f32,
    remains: Option<Remains>,
    /// How far `jolts` have been felt.
    shaken: f32,
}

struct Remains {
    chips: Vec<Chip>,
    lit: Handle<Mesh>,
    hot: Handle<Mesh>,
    lamp: Entity,
    /// Frames they have been drawn for.
    shown: u32,
    /// World units to a body height.
    tall: f32,
    /// The slant a billboard's normals fan out by, against how far across the art a chip is.
    wide: f32,
}

/// Every creature that has fallen in this fight, and how long ago.
#[derive(Resource, Default)]
pub(crate) struct Deaths {
    battle: String,
    stood: HashSet<String>,
    going: HashMap<String, Going>,
    held: Option<f32>,
}

impl Deaths {
    /// `lands` is how long until the blow that felled a body reaches it.
    fn watch(&mut self, battle: &BattleData, dt: f32, lands: impl Fn(&str) -> f32) {
        if self.battle != battle.battle_id {
            *self = Deaths { battle: battle.battle_id.clone(), held: self.held, ..default() };
        }
        for g in self.going.values_mut() {
            g.age = self.held.unwrap_or(g.age + dt);
        }
        for c in battle.combatants.iter().filter(|c| !c.is_player) {
            if c.hp > 0 {
                self.stood.insert(c.id.clone());
                self.going.remove(&c.id);
            } else if crate::battle::growing_back(battle, c) {
                self.going.remove(&c.id);
            } else if self.stood.contains(&c.id) {
                let new = || Going { death: death_of(c), age: self.held.unwrap_or_else(|| -lands(&c.id)), remains: None, shaken: 0.0 };
                self.going.entry(c.id.clone()).or_insert_with(new);
            }
        }
    }

    /// The boss whose fall ended the fight, from the moment the blow lands. `None` while anything
    /// else stands, when something fell after it, or with nobody left to have won.
    pub(crate) fn last_blow(&self, battle: &BattleData) -> Option<String> {
        let up = |players: bool| battle.combatants.iter().any(|c| c.is_player == players && (c.hp > 0 || crate::battle::growing_back(battle, c)));
        if self.battle != battle.battle_id || up(false) || !up(true) {
            return None;
        }
        let last = self.going.values().map(|g| g.age).fold(f32::MAX, f32::min);
        self.going.iter().find(|(_, g)| is_grand(g.death) && g.age >= 0.0 && g.age <= last).map(|(id, _)| id.clone())
    }

    /// The moment `MELD_DEATH` holds a death at.
    pub(crate) fn held(&self) -> Option<f32> {
        self.held
    }

    fn still_going(&self, id: &str, feel: &BattleFeel) -> bool {
        self.going.get(id).is_some_and(|g| g.age < length(g.death, feel))
    }
}

/// Whether nothing is dying, so that the results may be shown.
pub(crate) fn all_at_rest(deaths: Res<Deaths>, feel: Res<BattleFeel>) -> bool {
    deaths.going.values().all(|g| g.age >= length(g.death, &feel) + feel.death_rest)
}

#[derive(Component)]
pub(crate) struct DeathPart(String);

/// Before [`sync_battle_actors`], or the arena is rebuilt without a body on the frame it falls.
pub(crate) fn mark_dying(
    mut commands: Commands,
    time: Res<Time>,
    battle: Res<BattleData>,
    feel: Res<BattleFeel>,
    hitfx: Res<crate::HitFx>,
    mut deaths: ResMut<Deaths>,
    mut actors: Query<(Entity, &mut BattleActor, Has<Dissolving>)>,
) {
    deaths.watch(&battle, time.delta_secs(), |id| hitfx.on_its_way(id).unwrap_or(0.0));
    for (e, mut actor, marked) in &mut actors {
        if deaths.still_going(&actor.id, &feel) {
            if !marked {
                actor.dying = true;
                commands.entity(e).insert(Dissolving);
            }
        } else if marked {
            commands.entity(e).despawn();
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn come_apart(
    mut commands: Commands,
    feel: Res<BattleFeel>,
    mut deaths: ResMut<Deaths>,
    mut fx: ResMut<crate::battle_fx::BattleFx>,
    (mut images, mut meshes, mut mats): (ResMut<Assets<Image>>, ResMut<Assets<Mesh>>, ResMut<Assets<StandardMaterial>>),
    mut actors: Query<(&BattleActor, &Transform, &Children, &mut Visibility), With<Dissolving>>,
    mut bodies: Query<(&SpriteQuad, &Transform, &mut Visibility), Without<BattleActor>>,
    mut lamps: Query<&mut PointLight, With<DeathPart>>,
    parts: Query<(Entity, &DeathPart)>,
) {
    for (e, part) in &parts {
        if !deaths.still_going(&part.0, &feel) {
            commands.entity(e).despawn();
        }
    }
    let deaths = &mut *deaths;
    for (actor, root, kids, mut seen) in &mut actors {
        let Some(going) = deaths.going.get_mut(&actor.id).filter(|g| g.age >= 0.0) else { continue };
        let Some(body) = kids.iter().find(|k| bodies.contains(*k)) else { continue };
        let Ok((quad, tf, mut shown)) = bodies.get_mut(body) else { continue };
        if going.remains.is_none() {
            going.remains = remains(&mut commands, going.death, quad, *root, *tf, &mut images, &mut meshes, &mut mats, &actor.id);
        }
        // The body stays until its pieces are certain to have reached the screen.
        if let Some(remains) = &mut going.remains {
            remains.shown += 1;
            if remains.shown > 2 {
                shown.set_if_neq(Visibility::Hidden);
            }
        }
        // Its lights and what is on the floor under it go once there is little left standing.
        if going.age > length(going.death, &feel) * 0.4 {
            seen.set_if_neq(Visibility::Hidden);
        }
    }
    for going in deaths.going.values_mut() {
        let Some(remains) = &going.remains else { continue };
        let clock = going.age * going.death.secs / length(going.death, &feel);
        if clock >= going.death.secs {
            going.remains = None;
            continue;
        }
        for &(at, hard) in going.death.jolts {
            if going.shaken <= at && clock > at {
                fx.shake = fx.shake.max(hard * feel.death_shake);
            }
        }
        going.shaken = clock;
        if let Ok(mut lamp) = lamps.get_mut(remains.lamp) {
            let (rgb, much) = going.death.light(clock).unwrap_or((Vec3::ONE, 0.0));
            let want = much * feel.death_light;
            if lamp.intensity != want {
                lamp.color = Color::linear_rgb(rgb.x, rgb.y, rgb.z);
                lamp.intensity = want;
            }
        }
        let white = (1.0 - going.age / feel.white_ttl).clamp(0.0, 1.0);
        let [lit, hot] = draw(going.death, remains, going.death.when(clock), 1.0 + 1.6 * white);
        for (mesh, to) in [(lit, &remains.lit), (hot, &remains.hot)] {
            if let Some(mut m) = meshes.get_mut(to) {
                mesh.fill(&mut m);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn remains(
    commands: &mut Commands,
    death: &'static Death,
    quad: &SpriteQuad,
    root: Transform,
    tf: Transform,
    images: &mut Assets<Image>,
    meshes: &mut Assets<Mesh>,
    mats: &mut Assets<StandardMaterial>,
    id: &str,
) -> Option<Remains> {
    let was = mats.get(&quad.mat)?;
    let drawn = was.base_color_texture.clone()?;
    let art = images.get(&drawn)?;
    let canvas = hd2d::SPRITE_QUAD_HEIGHT * tf.scale.y * root.scale.y;
    let size = art.texture_descriptor.size;
    let px = Pixels { data: art.data.as_ref()?, wide: size.width as usize, high: size.height as usize };
    if px.data.len() != px.wide * px.high * 4 {
        return None;
    }
    let frame = Frame::of(&px, 0.5 + tf.translation.y * root.scale.y / canvas)?;
    let chips = cut(&px, &frame, death, if is_grand(death) { BOSS_CHIPS } else { CHIPS });
    let tall = canvas / (px.high as f32 * frame.unit);
    let wide = px.wide as f32 * frame.unit * 0.5;
    let aside = (frame.middle / px.wide as f32 - 0.5) * canvas;

    let both = two_ways(art, false)?;
    let burning = was.emissive_texture.clone().filter(|e| *e != drawn).and_then(|e| two_ways(images.get(&e)?, true));
    let both = images.add(both);
    let glow = burning.map_or_else(|| both.clone(), |b| images.add(b));
    let lit_mat = StandardMaterial {
        base_color: quad.base,
        base_color_texture: Some(both.clone()),
        emissive_texture: Some(glow),
        ..was.clone()
    };
    let hot_mat = hot_material(both);

    let at = Vec3::new(root.translation.x + tf.translation.x, root.translation.y, root.translation.z + tf.translation.z);
    let place = Transform::from_translation(at + tf.rotation * Vec3::X * aside).with_rotation(tf.rotation);
    let (lit, hot) = (meshes.add(blank_mesh(chips.len())), meshes.add(blank_mesh(chips.len())));
    let part = || (DeathPart(id.to_string()), place, hd2d::Billboard, NoFrustumCulling);
    commands.spawn((part(), Mesh3d(lit.clone()), MeshMaterial3d(mats.add(lit_mat))));
    commands.spawn((part(), Mesh3d(hot.clone()), MeshMaterial3d(mats.add(hot_mat)), NotShadowCaster, hd2d::NoShadowEver));
    let lamp = commands
        .spawn((
            DeathPart(id.to_string()),
            PointLight { intensity: 0.0, range: 14.0, shadow_maps_enabled: false, ..default() },
            Transform::from_translation(at + Vec3::new(0.0, tall * 0.7, 0.35)),
        ))
        .id();
    Some(Remains { chips, lit, hot, lamp, shown: 0, tall, wide })
}

pub(crate) fn blank_mesh(chips: usize) -> Mesh {
    let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    Drawn::with_room(chips).fill(&mut m);
    m.insert_indices(Indices::U32((0..chips as u32).flat_map(|i| [0, 1, 2, 2, 1, 3].map(|c| i * 4 + c)).collect()));
    m
}

pub(crate) fn hot_material(art: Handle<Image>) -> StandardMaterial {
    StandardMaterial { unlit: true, ..hd2d::sprite_material(Color::WHITE, art) }
}

struct Drawn {
    at: Vec<[f32; 3]>,
    slant: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    rgb: Vec<[f32; 4]>,
}

impl Drawn {
    fn with_room(chips: usize) -> Drawn {
        let n = chips * 4;
        Drawn { at: vec![[0.0; 3]; n], slant: vec![[0.0, 1.0, 0.0]; n], uv: vec![[0.0; 2]; n], rgb: vec![[1.0; 4]; n] }
    }

    fn fill(self, mesh: &mut Mesh) {
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, self.at);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, self.slant);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, self.uv);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, self.rgb);
    }
}

/// What catches the light, then what gives it off. A chip that is in neither is a point.
fn draw(death: &Death, body: &Remains, t: f32, bright: f32) -> [Drawn; 2] {
    let mut out = [Drawn::with_room(body.chips.len()), Drawn::with_room(body.chips.len())];
    for (i, c) in body.chips.iter().enumerate() {
        let Some(p) = death.place(c, t) else { continue };
        let (into, gray, rgb) = match p.hue {
            Hue::Own => (0, 0.0, [bright; 3]),
            Hue::Ash(rgb) => (0, 0.5, rgb.map(|c| c * bright)),
            Hue::Hot(rgb, cools) => (1, 0.5, rgb.map(|c| c * (-cools * p.worn).exp().max(0.12))),
        };
        let d = &mut out[into];
        // Over its own edge by a hair, so there is no seam between two that are side by side.
        let (sin, cos) = p.turn.sin_cos();
        let half = c.half * p.size * 1.01;
        let slant = hd2d::fan_normal(c.home.x / body.wide * FAN);
        for (k, (sx, sy)) in [(-1.0, 1.0), (-1.0, -1.0), (1.0, 1.0), (1.0, -1.0)].into_iter().enumerate() {
            let (x, y) = (sx * half.x, sy * half.y);
            let corner = p.at + Vec3::new(x * cos - y * sin, x * sin + y * cos, 0.0);
            let v = i * 4 + k;
            d.at[v] = (corner * body.tall).to_array();
            d.slant[v] = slant;
            d.uv[v] = [
                c.uv[0] + if sx > 0.0 { c.uv[2] } else { 0.0 },
                (c.uv[1] + if sy < 0.0 { c.uv[3] } else { 0.0 }) * 0.5 + gray,
            ];
            d.rgb[v] = [rgb[0], rgb[1], rgb[2], 1.0];
        }
    }
    out
}

pub(crate) fn forget_deaths(mut deaths: ResMut<Deaths>) {
    *deaths = Deaths::default();
}

/// `MELD_DEATH`: the mockup's foes are what it names, and die over and over.
pub(crate) fn mock_deaths(
    time: Res<Time>,
    feel: Res<BattleFeel>,
    mut battle: ResMut<BattleData>,
    mut deaths: ResMut<Deaths>,
    mut report: ResMut<LootReport>,
    mut hitfx: ResMut<HitFx>,
    mut asked: Local<String>,
    mut clock: Local<f32>,
    mut turn: Local<usize>,
) {
    const STANDS: f32 = 1.0;
    if !battle_mockup_flag() {
        return;
    }
    let Some(ask) = crate::flags::death_flag() else { return };
    let (who, held) = ask.split_once('@').map_or((ask.as_str(), None), |(w, t)| (w, t.parse::<f32>().ok()));
    let (who, ends) = who.strip_suffix('!').map_or((who, false), |w| (w, true));
    let every: Vec<&str> = BOSSES.iter().map(|d| d.key).chain(KINDS.iter().map(|k| k.0)).collect();
    let who: Vec<&str> = if who == "all" { vec![every[*turn % every.len()]] } else { who.split(',').collect() };
    let cast = who.join(",");
    if *asked != cast {
        *asked = cast;
        *clock = 0.0;
        battle.combatants.retain(|c| c.is_player);
        for (i, kind) in who.iter().enumerate() {
            let boss = boss_death(kind).is_some();
            battle.combatants.push(CombatantView {
                id: format!("dying{i}"),
                name: if boss { "Dune Colossus".into() } else { kind.to_string() },
                hp: 30,
                max_hp: 30,
                gauge: 0.4,
                is_player: false,
                player_id: None,
                level: 1,
                statuses: if boss { vec![format!("boss:{kind}")] } else { vec![] },
            });
        }
    }
    let was = *clock;
    *clock += time.delta_secs();
    deaths.held = held;
    hitfx.callouts.clear();
    let longest = battle.combatants.iter().filter(|c| !c.is_player).map(|c| length(death_of(c), &feel)).fold(0.0, f32::max);
    let falls = *clock >= STANDS;
    for c in battle.combatants.iter_mut().filter(|c| !c.is_player) {
        c.hp = if falls { 0 } else { 30 };
    }
    if ends && falls && was < STANDS {
        let found = ("Legendary Frostforged Greatblade".to_string(), meld_proto::enums::Insurance::Standard);
        report.raise("VICTORY", Some(120), 14, Vec::new(), vec![found]);
    }
    if held.is_none() && *clock > STANDS + longest + feel.death_rest + 1.0 {
        *clock = 0.0;
        *turn += 1;
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    fn foe(id: &str, name: &str, hp: i32, statuses: &[&str]) -> CombatantView {
        CombatantView {
            id: id.into(),
            name: name.into(),
            hp,
            max_hp: 30,
            gauge: 0.0,
            is_player: false,
            player_id: None,
            level: 1,
            statuses: statuses.iter().map(|s| s.to_string()).collect(),
        }
    }

    fn fight(who: &[CombatantView]) -> BattleData {
        BattleData { battle_id: "b".into(), combatants: who.to_vec(), ..default() }
    }

    /// Every pixel a different color, so every kind of `Take` has something to take.
    fn art() -> (Vec<u8>, usize) {
        let wide = 48;
        let mut data = vec![0u8; wide * wide * 4];
        for y in 6..42 {
            for x in 10..38 {
                let c = Color::hsv(((x * 31 + y * 17) % 360) as f32, ((x + y) % 5) as f32 / 4.0, 0.3 + 0.7 * ((x * y) % 7) as f32 / 6.0).to_srgba();
                let i = (y * wide + x) * 4;
                data[i..i + 4].copy_from_slice(&[(c.red * 255.0) as u8, (c.green * 255.0) as u8, (c.blue * 255.0) as u8, 255]);
            }
        }
        (data, wide)
    }

    fn chips(d: &Death) -> Vec<Chip> {
        let (data, wide) = art();
        let px = Pixels { data: &data, wide, high: wide };
        cut(&px, &Frame::of(&px, 42.0 / 48.0).unwrap(), d, CHIPS)
    }

    fn all() -> impl Iterator<Item = &'static Death> {
        BOSSES.iter().chain(KINDS.iter().map(|k| k.1))
    }

    #[test]
    fn every_boss_dies_in_its_own_way() {
        let wanted = meld_proto::bosses::keys()
            .chain(meld_proto::bosses::LIEUTENANTS.iter().map(|l| l.0))
            .chain(meld_proto::bosses::DUNGEON_SPRITES.iter().copied());
        for key in wanted {
            assert!(boss_death(key).is_some(), "{key} has no death of its own");
        }
        for (i, a) in BOSSES.iter().enumerate() {
            assert!((2.0..=5.0).contains(&a.secs), "{} takes {} s", a.key, a.secs);
            for b in &BOSSES[i + 1..] {
                assert!(a.key != b.key, "{} is written twice", a.key);
                assert!(a.acts != b.acts, "{} dies the way {} does", a.key, b.key);
            }
            assert!(KINDS.iter().all(|k| k.1.acts != a.acts), "{} dies like an ordinary creature", a.key);
        }
    }

    #[test]
    fn every_creature_there_is_art_for_has_a_manner() {
        for (kind, _) in crate::world_render::CREATURE_CHARS {
            assert!(manner(kind).is_some() || boss_death(kind).is_some(), "{kind} is in no row of KINDS");
        }
        for (i, (k, _)) in KINDS.iter().enumerate() {
            assert!(KINDS[i + 1..].iter().all(|o| o.0 != *k), "{k} is there twice");
        }
    }

    #[test]
    fn a_body_starts_whole_and_ends_as_nothing() {
        for d in all() {
            let chips = chips(d);
            let body: Vec<_> = chips.iter().filter(|c| !d.acts[c.act as usize].extra).collect();
            assert_eq!(body.len(), 28 * 36, "{}: a pixel is missing or there twice", d.key);
            for c in body {
                let p = d.place(c, d.when(0.0)).unwrap_or_else(|| panic!("{}: a hole at the start", d.key));
                let far = p.at.truncate().distance(c.home);
                assert!(p.size == Vec2::ONE && far < 0.05, "{}: a pixel is {far} from where it was drawn", d.key);
            }
            for c in &chips {
                assert!(d.place(c, d.when(d.secs)).is_none(), "{}: act {} is still there at the end", d.key, c.act);
            }
        }
    }

    #[test]
    fn it_can_be_seen_to_the_end() {
        for d in all() {
            let chips = chips(d);
            let seen = |t: f32| chips.iter().filter(|c| d.place(c, d.when(t)).is_some()).count();
            assert!(seen(d.secs * 0.75) * 12 > chips.len(), "{}: over by three quarters", d.key);
        }
    }

    #[test]
    fn nothing_flies_off_or_goes_under_a_hard_floor() {
        for d in all().filter(|d| d.key != GETS_AWAY.key) {
            for c in &chips(d) {
                let act = &d.acts[c.act as usize];
                for i in 0..60 {
                    let Some(p) = d.place(c, d.secs * i as f32 / 60.0) else { continue };
                    assert!(p.at.is_finite() && p.at.length() < 8.0, "{}: act {} at {}", d.key, c.act, p.at);
                    if act.floor != Floor::None && d.secs * i as f32 / 60.0 > c.at {
                        assert!(p.at.y >= 0.0, "{}: act {} is under the floor", d.key, c.act);
                    }
                }
            }
        }
    }

    #[test]
    fn only_a_creature_that_dies_here_dies() {
        let mut deaths = Deaths::default();
        let ooze = |hp| foe("a", "Bog Ooze", hp, &[]);
        deaths.watch(&fight(&[ooze(9), foe("late", "Bog Ooze", 0, &[])]), 0.1, |_| 0.0);
        assert!(deaths.going.is_empty(), "one that came in dead died again");
        deaths.watch(&fight(&[foe("a", "Bog Ooze", 4, &["fading:3000:5"])]), 0.1, |_| 0.0);
        assert!(deaths.going.is_empty(), "one that may yet be saved is dead");
        deaths.watch(&fight(&[ooze(0)]), 0.1, |_| 0.0);
        deaths.watch(&fight(&[ooze(0)]), 0.1, |_| 0.0);
        assert_eq!(deaths.going["a"].age, 0.1, "a second look started it again");
        deaths.watch(&fight(&[ooze(7)]), 0.1, |_| 0.0);
        assert!(deaths.going.is_empty(), "it was raised and went on dying");
        deaths.watch(&fight(&[ooze(0)]), 0.1, |_| 0.3);
        assert_eq!(deaths.going["a"].age, -0.3, "it came apart before the blow got there");
        assert!(deaths.still_going("a", &BattleFeel::default()), "or was gone from the arena");
        deaths.watch(&fight(&[ooze(7)]), 0.1, |_| 0.0);
        // One of three that grow back while another stands.
        let three = |hp| [foe("t1", "Triplet", hp, &[]), foe("t2", "Triplet", 5, &[])];
        deaths.watch(&fight(&three(5)), 0.1, |_| 0.0);
        deaths.watch(&fight(&three(0)), 0.1, |_| 0.0);
        assert!(deaths.going.is_empty(), "one that grows back came apart");
        let him = |hp| {
            let mut c = foe("me", "Knight", hp, &[]);
            c.is_player = true;
            c
        };
        deaths.watch(&fight(&[him(9)]), 0.1, |_| 0.0);
        deaths.watch(&fight(&[him(0)]), 0.1, |_| 0.0);
        assert!(deaths.going.is_empty(), "heroes have headstones");
        // Another fight.
        deaths.watch(&fight(&[ooze(5)]), 0.1, |_| 0.0);
        deaths.watch(&fight(&[ooze(0)]), 0.1, |_| 0.0);
        deaths.watch(&BattleData { battle_id: "next".into(), ..fight(&[ooze(5)]) }, 0.1, |_| 0.0);
        assert!(deaths.going.is_empty(), "it died into the next fight");
    }

    #[test]
    fn who_dies_how() {
        let key = |name: &str, st: &[&str]| death_of(&foe("a", name, 0, st)).key;
        assert_eq!(key("Swift dune_colossus", &[]), "crumble");
        assert_eq!(key("Dune Colossus", &["boss:sepulcher"]), "sepulcher");
        assert_eq!(key("Cogwright", &[]), "cogwright");
        assert_eq!(key("Somebody New", &["faction:undead"]), "dust");
        assert_eq!(key("Somebody New", &[]), "tear");
        assert_eq!(key("Grey Echo", &["wears:hunter"]), "dust");
    }

    #[test]
    fn only_a_boss_whose_fall_ends_the_fight_is_the_last_blow() {
        let hero = |hp: i32| CombatantView { is_player: true, ..foe("h", "Hunter", hp, &[]) };
        let boss = |hp: i32| foe("b", "Dune Colossus", hp, &["boss:sepulcher"]);
        let small = |hp: i32| foe("s", "Bog Ooze", hp, &[]);
        let after = |steps: &[Vec<CombatantView>]| {
            let mut deaths = Deaths::default();
            for who in steps {
                deaths.watch(&fight(who), 0.1, |_| 0.0);
            }
            deaths.last_blow(&fight(steps.last().unwrap()))
        };
        let up = || vec![hero(9), boss(9), small(9)];
        assert_eq!(after(&[up(), vec![hero(9), boss(0), small(9)]]), None, "its escort still stands");
        assert_eq!(after(&[up(), vec![hero(9), boss(9), small(0)], vec![hero(9), boss(0), small(0)]]).as_deref(), Some("b"));
        assert_eq!(after(&[up(), vec![hero(9), boss(0), small(9)], vec![hero(9), boss(0), small(0)]]), None, "the escort fell last");
        assert_eq!(after(&[up(), vec![hero(0), boss(0), small(0)]]), None, "nobody was left to win");
        assert_eq!(after(&[vec![hero(9), small(9)], vec![hero(9), small(0)]]), None, "it was no boss");
        let mut deaths = Deaths::default();
        deaths.watch(&fight(&[hero(9), boss(9)]), 0.1, |_| 0.4);
        deaths.watch(&fight(&[hero(9), boss(0)]), 0.1, |_| 0.4);
        assert_eq!(deaths.last_blow(&fight(&[hero(9), boss(0)])), None, "the blow has not landed");
    }

    /// The arena is laid out from whoever is up or marked as dying. A death that came in between the
    /// marking and the laying out took the body away with nothing left to come apart.
    #[test]
    fn the_fallen_are_marked_after_the_news_and_before_the_arena_is_laid_out() {
        let order = "(deaths::mock_deaths, deaths::mark_dying).chain().after(pump_net).before(sync_battle_actors)";
        assert!(include_str!("main.rs").contains(order));
    }

    #[test]
    fn a_death_runs_on_through_a_new_arena_and_holds_the_results() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<crate::HitFx>()
            .insert_resource(BattleFeel::default())
            .insert_resource(fight(&[foe("a", "Bog Ooze", 5, &[])]))
            .init_resource::<Deaths>()
            .add_systems(Update, mark_dying);
        let actor = || BattleActor { id: "a".into(), class: String::new(), dying: false };
        let first = app.world_mut().spawn(actor()).id();
        app.update();
        app.world_mut().resource_mut::<BattleData>().combatants[0].hp = 0;
        app.update();
        assert!(app.world().get::<BattleActor>(first).unwrap().dying);
        app.world_mut().despawn(first);
        let second = app.world_mut().spawn(actor()).id();
        app.world_mut().resource_mut::<Deaths>().going.get_mut("a").unwrap().age = 0.6;
        app.update();
        assert!(app.world().get::<BattleActor>(second).unwrap().dying, "the new body stood there whole");
        let going = |app: &App| app.world().resource::<Deaths>().going["a"].age;
        assert!(going(&app) >= 0.6, "it began again");
        assert!(!app.world_mut().run_system_once(all_at_rest).unwrap(), "the results came up over it");
        app.world_mut().resource_mut::<Deaths>().going.get_mut("a").unwrap().age = 9.0;
        app.update();
        assert!(app.world().get_entity(second).is_err(), "it is still standing there");
        assert!(app.world_mut().run_system_once(all_at_rest).unwrap());
        app.world_mut().run_system_once(forget_deaths).unwrap();
        assert!(app.world().resource::<Deaths>().going.is_empty());
    }
}
