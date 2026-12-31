//! Where each ability takes the body using it (DG-188). Only how a fight looks: nothing here
//! decides who is hit or how hard, but what a blow does on screen waits for the body to arrive.

use bevy::prelude::*;
use std::f32::consts::PI;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Move {
    /// Where they are, with a small step in for a blow.
    Stand,
    /// Up to whoever it is for, friend or foe, and back.
    Rush,
    /// Through them, out past the far side, and round again.
    Past,
    /// Through the air and down in front of them, or of the middle of them.
    Leap,
    /// Gone, and out behind them.
    Behind,
    /// Back a step, then headlong into them and a little way on.
    Charge,
    /// Along the whole line of them.
    Sweep,
    /// From side to side.
    Weave,
    /// Here, there and back, with nothing in between.
    Flit,
    /// Straight up, and down again.
    Vault,
}

use Move::*;

const MOVES: &[(Move, &[&str])] = &[
    (Rush, &["trailblaze", "field_dressing"]),
    (Past, &["misdirection"]),
    (Stand, &["stable_ground", "safe_passage", "now", "a_world_known", "the_world_entire"]),
    (Weave, &["frenzy"]),
    (Vault, &["apex_predator", "pin_the_prey"]),
    (Stand, &["power_strike", "second_wind", "snare", "crushing_blow", "iron_lung"]),
    (Flit, &["phase_shift"]),
    (
        Stand,
        &[
            "gravity_well", "gravity", "anchor", "shield", "acceleration", "freeze", "brittle", "blackout", "kinetic_aegis",
            "mind_spike", "temporal_anchor", "kinetic_wave", "thermal_flux", "matter_dissolution", "dominate_mind",
            "reality_collapse", "gravity_vortex",
        ],
    ),
    (Rush, &["revitalize", "bloodbond"]),
    (
        Stand,
        &["transfuse", "regen_boon", "ward", "mend_all", "sanctuary", "lifewell", "martyr", "eternal_bloom", "second_life"],
    ),
    (Behind, &["backstab", "assassinate"]),
    (Flit, &["flicker"]),
    (Rush, &["ransack"]),
    (Past, &["steal", "mug"]),
    (Sweep, &["grand_larceny"]),
    (Rush, &["oar_fighter", "swell_step"]),
    (Weave, &["sea_legs"]),
    (Leap, &["kinetic_shock", "resonant_wake"]),
    (Stand, &["structural_rooting", "hull_resonance", "toll_of_the_deep"]),
    (Behind, &["blink_lance", "kinetic_payload", "dimensional_dive", "breach_point"]),
    (Leap, &["grand_cataclysm"]),
    (Stand, &["recall_blade", "blast_gate", "phase_delay"]),
    (Rush, &["silvered_strike", "holy_censure"]),
    (Leap, &["eradication"]),
    (Vault, &["phoenix_ascendant"]),
    (Stand, &["rite_of_rest", "purging_light", "unbroken_vigil", "hallowed_ground"]),
    (Leap, &["hammer_fall"]),
    (Rush, &["tempering_blow"]),
    (Stand, &["quench", "bulwark", "slag_spray", "anvil_chorus", "great_work", "one_true_forge"]),
    (Rush, &["poultice", "vital_draught"]),
    (Stand, &["thornlash", "bloomfield", "root_snare", "thorn_grove", "world_tree", "terras_gift"]),
];

/// The creatures' and bosses' own. One that is not here strikes from where it stands.
const CREATURES: &[(Move, &[&str])] = &[
    (
        Rush,
        &[
            "gore", "shadow_rake", "chit_snatch", "pilfer", "burrow_strike", "crushing_jaws", "fang", "venom_fang", "sting",
            "venom_sting", "gloom_bite", "rust_gnash", "overdrive_maul", "tomb_claw", "crush_bite", "silt_claw", "rot_claw",
            "ash_maw", "infernal_maw",
        ],
    ),
    (Leap, &["shatter_pounce", "umbral_pounce"]),
    (Charge, &["thorn_charge", "antler_rush", "rail_charge"]),
    (Sweep, &["trample"]),
];

pub(crate) fn of(ability: &str) -> Move {
    MOVES.iter().chain(CREATURES).find(|(_, keys)| keys.contains(&ability)).map_or(Stand, |(m, _)| *m)
}

/// When a blow lands, as a share of the whole move. The same for every one of them.
pub(crate) const LANDS: f32 = 0.36;
/// When a body that vanishes is out the other side, and when it is gone from there again.
pub(crate) const OUT_AT: f32 = 0.10;
const GONE_AT: f32 = 0.80;
/// When a body that travels starts back, and is home.
const LEAVES: f32 = 0.52;
const HOME_AT: f32 = 0.94;

/// How long a move takes, when most take `blink`.
pub(crate) fn secs(step: Move, blink: f32) -> f32 {
    blink * if step == Charge { 1.6 } else { 1.0 }
}

/// When a charge has gone back as far as it goes.
const DRAWN_BACK: f32 = 0.12;

/// When a body starts to strike, as a share of its move.
pub(crate) fn strikes_at(step: Move) -> f32 {
    if step == Charge { LANDS - 0.06 } else { OUT_AT }
}

pub(crate) fn on_the_run(step: Move, u: f32) -> bool {
    step == Charge && ((0.0..LANDS).contains(&u) || (LEAVES..HOME_AT).contains(&u))
}

/// How near it stops, and how far past its target a body comes out and to the side, where a big
/// body does not hide it.
const NEAR: f32 = 1.25;
const BEHIND: (f32, f32) = (1.0, 1.9);

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Place {
    /// From where it stands. `y` is off the ground.
    pub off: Vec3,
    /// How much of its width shows, for one that vanishes.
    pub width: f32,
    /// Past its target, and so turned round to face them.
    pub behind: bool,
}

pub(crate) const HOME: Place = Place { off: Vec3::ZERO, width: 1.0, behind: false };

fn span(u: f32, from: f32, to: f32) -> f32 {
    ((u - from) / (to - from)).clamp(0.0, 1.0)
}

fn ease(x: f32) -> f32 {
    x * x * (3.0 - 2.0 * x)
}

/// Up and down once between `from` and `to`.
fn hump(u: f32, from: f32, to: f32) -> f32 {
    (PI * span(u, from, to)).sin().max(0.0)
}

/// Out by the time a blow lands, and home again.
fn there(u: f32) -> f32 {
    ease(span(u, 0.02, LANDS - 0.05)) * (1.0 - ease(span(u, LEAVES, HOME_AT)))
}

/// Where a body is, `u` of the way through `step`. `to` is where each of those it is for stands,
/// from where it does, the first of them first; `home` is where it stands in the arena.
pub(crate) fn place(step: Move, u: f32, to: &[Vec3], home: Vec3) -> Place {
    if !(0.0..1.0).contains(&u) {
        return HOME;
    }
    let flat = |v: Vec3| Vec3::new(v.x, 0.0, v.z);
    let first = to.first().map_or(Vec3::ZERO, |v| flat(*v));
    let at = |off: Vec3| Place { off, ..HOME };
    let toward = flat(first).normalize_or_zero();
    let aside = Vec3::new(toward.z, 0.0, -toward.x);
    let stop = |v: Vec3| v - v.normalize_or_zero() * NEAR.min(v.length() * 0.5);
    let across = if toward == Vec3::ZERO { Vec3::X } else { aside };
    match step {
        Stand => HOME,
        Weave => at(across * (1.1 * (4.0 * PI * u).sin() * (1.0 - span(u, 0.8, 1.0)))),
        Vault => at(Vec3::Y * 1.7 * hump(u, 0.05, 2.0 * LANDS - 0.05)),
        Flit => {
            let [a, b, c, d] = [0.08, 0.36, 0.64, 0.72];
            let side = if u < a || u >= c { 0.0 } else if u < b { 1.4 } else { -1.4 };
            let open = |from: f32, to: f32| span(u, from, from + 0.06).min(1.0 - span(u, to - 0.06, to));
            let width = if u < a {
                1.0 - span(u, 0.0, a)
            } else if u < b {
                open(a, b)
            } else if u < c {
                open(b, c)
            } else {
                span(u, c, d)
            };
            Place { off: across * side, width, behind: false }
        }
        _ if first.length_squared() < 0.01 => HOME,
        Rush => at(stop(first) * there(u) + toward * 0.35 * hump(u, LANDS - 0.08, LANDS + 0.08)),
        Charge => {
            let back = ease(span(u, 0.0, DRAWN_BACK));
            let run = span(u, DRAWN_BACK, LANDS).powi(2);
            let on = 0.7 * ease(span(u, LANDS, LANDS + 0.08));
            let hit = first - toward * 0.6_f32.min(first.length() * 0.5);
            let out = (toward * -0.9 * back).lerp(hit, run) + toward * on;
            at(out * (1.0 - ease(span(u, LEAVES, HOME_AT))))
        }
        Leap => {
            let mid = stop(to.iter().map(|v| flat(*v)).sum::<Vec3>() / to.len() as f32);
            let along = span(u, 0.04, LANDS) - span(u, LEAVES + 0.04, HOME_AT);
            at(mid * along + Vec3::Y * (1.8 * hump(u, 0.04, LANDS) + 0.6 * hump(u, LEAVES + 0.04, HOME_AT)))
        }
        Past => {
            let (out, back) = (ease(span(u, 0.02, 0.50)), ease(span(u, 0.54, HOME_AT)));
            let far = 1.0 + 1.2 / first.length();
            let along = far * (out - back);
            let round = 1.2 * ((PI * out).sin() - (PI * back).sin());
            Place { behind: along > 1.0, ..at(first * along + aside * round) }
        }
        Sweep => {
            let mut line: Vec<Vec3> = to.iter().map(|v| flat(*v)).collect();
            line.sort_by(|a, b| a.dot(aside).total_cmp(&b.dot(aside)));
            if line.len() == 1 {
                line = vec![first - aside * 1.6, first + aside * 1.6];
            }
            let line: Vec<Vec3> = line.iter().map(|v| stop(*v)).collect();
            let along = span(u, 0.20, 0.60) * (line.len() - 1) as f32;
            let i = (along as usize).min(line.len() - 2);
            let on = line[i].lerp(line[i + 1], along - i as f32);
            at(on * ease(span(u, 0.0, 0.20)) * (1.0 - ease(span(u, 0.62, HOME_AT))))
        }
        Behind => {
            if u < OUT_AT {
                return Place { width: 1.0 - span(u, 0.0, OUT_AT), ..HOME };
            }
            if u >= GONE_AT {
                return Place { width: span(u, GONE_AT + 0.08, 1.0), ..HOME };
            }
            let side = if home.x + first.x > 1.0 { -BEHIND.1 } else { BEHIND.1 };
            let beside = Vec3::X * side + toward * BEHIND.0;
            let stab = hump(u, OUT_AT + 0.08, 2.0 * LANDS - OUT_AT - 0.08);
            let width = span(u, OUT_AT, OUT_AT + 0.08).min(1.0 - span(u, GONE_AT - 0.10, GONE_AT));
            Place { off: first + beside * (1.0 - 0.45 * stab), width, behind: true }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Move; 10] = [Stand, Rush, Past, Leap, Behind, Charge, Sweep, Weave, Flit, Vault];
    const FOES: [Vec3; 3] = [Vec3::new(0.5, 0.0, -6.0), Vec3::new(3.2, 0.0, -6.0), Vec3::new(-2.2, 0.0, -6.5)];

    #[test]
    fn every_hero_ability_has_been_given_its_move() {
        for s in meld_proto::skills::SKILLS {
            let n = MOVES.iter().flat_map(|(_, keys)| *keys).filter(|k| **k == s.key).count();
            assert_eq!(n, 1, "{}", s.key);
        }
        for key in MOVES.iter().flat_map(|(_, keys)| *keys) {
            assert!(meld_proto::skills::skill(key).is_some(), "{key} is nobody's");
        }
        assert_eq!((of("backstab"), of("assassinate"), of("blink_lance")), (Behind, Behind, Behind));
    }

    #[test]
    fn every_creature_ability_here_is_one_a_creature_has() {
        let list = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../server/crates/meld-world/src/abilities.rs");
        let list = std::fs::read_to_string(list).unwrap();
        for key in CREATURES.iter().flat_map(|(_, keys)| *keys) {
            assert!(list.contains(&format!("\"{key}\"")), "no creature has {key}");
        }
        assert!(CREATURES.iter().all(|(m, _)| !matches!(m, Behind | Flit)), "only a hero's width closes");
    }

    /// Nobody is seen to jump from one spot to another: only a body that has closed up may.
    #[test]
    fn everybody_leaves_from_home_and_gets_back_to_it() {
        for m in ALL {
            let steps: Vec<Place> = (0..=2000).map(|i| place(m, i as f32 / 2000.0, &FOES, Vec3::ZERO)).collect();
            assert!(steps[0].off.length() < 0.05 && steps[2000] == HOME, "{m:?}");
            for (i, w) in steps.windows(2).enumerate() {
                let gone = w[0].width < 0.05 && w[1].width < 0.05;
                assert!(gone || w[0].off.distance(w[1].off) < 0.12, "{m:?} jumps at {i}: {w:?}");
            }
            assert!(steps.iter().all(|p| p.off.y >= 0.0 && p.off.is_finite()), "{m:?}");
        }
    }

    #[test]
    fn a_body_is_at_whoever_it_is_for_when_the_blow_lands() {
        for m in [Rush, Past, Behind, Charge] {
            let p = place(m, LANDS, &FOES[..1], Vec3::ZERO);
            assert!(p.off.distance(FOES[0]) < 1.7 && p.width > 0.95, "{m:?} {p:?}");
        }
        assert!(place(Leap, LANDS, &FOES[..1], Vec3::ZERO).off.y < 0.01);
        let p = place(Behind, LANDS, &FOES[..1], Vec3::ZERO);
        assert!(p.behind && p.off.z < FOES[0].z, "{p:?}");
    }

    /// Asked for from play: a boar that winds up a charge should be seen to run at who it hits.
    #[test]
    fn a_charge_goes_back_first_and_then_into_whoever_it_is_for() {
        let z = |u: f32| place(Charge, u, &FOES[..1], Vec3::ZERO).off.z;
        assert!(z(DRAWN_BACK) > 0.7, "it goes straight in");
        assert!(z(LANDS) - FOES[0].z < 0.7 && z(LANDS + 0.09) < FOES[0].z + 0.01, "it stops short of them");
        assert!(on_the_run(Charge, 0.2) && !on_the_run(Charge, 0.45) && !on_the_run(Rush, 0.2));
        assert!(secs(Charge, 1.0) > secs(Rush, 1.0));
        for key in ["thorn_charge", "antler_rush"] {
            assert_eq!(of(key), Charge, "{key}");
        }
    }

    #[test]
    fn a_sweep_passes_every_one_of_them() {
        for foe in FOES {
            let near = (0..=500).map(|i| place(Sweep, i as f32 / 500.0, &FOES, Vec3::ZERO).off.distance(foe)).fold(9.0, f32::min);
            assert!(near < NEAR + 0.1, "{foe} was missed by {near}");
        }
    }

    #[test]
    fn with_nobody_to_go_to_they_stay() {
        for m in [Rush, Past, Leap, Behind, Charge, Sweep] {
            assert_eq!(place(m, LANDS, &[], Vec3::ZERO), HOME);
            assert_eq!(place(m, LANDS, &[Vec3::ZERO], Vec3::ZERO), HOME);
        }
    }
}
