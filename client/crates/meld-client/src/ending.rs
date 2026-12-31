//! The last boss is down and the game is beaten (CANON D28): what a run comes home to instead of
//! the ordinary summary. A stopped clock starts again.

use crate::*;
use std::f32::consts::{PI, TAU};

/// What `EndInfo::outcome` reads after a run that beat the game.
pub(crate) const ENDING: &str = "ending";

/// Seconds the clock stands still, and then the seconds each part takes to come up.
const STOPPED: f32 = 1.6;
const PARTS: [f32; 5] = [2.6, 3.6, 4.6, 5.4, 6.4];
const FACE: f32 = 700.0;
const HOURS: usize = 60;

#[derive(Component)]
pub(crate) struct Hand {
    per_second: f32,
}

#[derive(Component)]
pub(crate) struct Tick(usize);

#[derive(Component)]
pub(crate) struct Part(usize);

#[derive(Resource, Default)]
pub(crate) struct EndingClock {
    t: f32,
    ticked: i32,
}

/// Whether this summary is the ending, which has its own screen.
pub(crate) fn is_the_ending(end: Res<EndInfo>) -> bool {
    end.outcome == ENDING
}

/// The last fight's cards are read before the ending takes the screen.
pub(crate) fn after_the_cards(
    mut end: ResMut<EndInfo>,
    report: Res<LootReport>,
    levels: Res<LevelUpQueue>,
    mut dungeon: ResMut<world_render::DungeonSceneRes>,
    mut next: ResMut<NextState<Screen>>,
) {
    if end.waiting && !report.gate_return && !levels.gate_return {
        end.waiting = false;
        dungeon.leave_delve();
        next.set(Screen::Ended);
    }
}

/// How far part `i` has come up.
fn shown(t: f32, i: usize) -> f32 {
    ((t - PARTS[i]) / 0.9).clamp(0.0, 1.0)
}

pub(crate) fn ending_ui(
    mut commands: Commands,
    end: Res<EndInfo>,
    roster: Res<PartyRoster>,
    worn: Res<crate::wardrobe::Wardrobe>,
    wa: Option<Res<WorldAssets>>,
    mut clock: ResMut<EndingClock>,
) {
    if end.outcome != ENDING {
        return;
    }
    *clock = EndingClock::default();
    let gold = Color::srgb(0.95, 0.76, 0.36);
    commands
        .spawn((
            EndedRoot,
            GlobalZIndex(110),
            BackgroundColor(Color::srgb(0.012, 0.012, 0.022)),
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                row_gap: Val::Px(14.0),
                ..default()
            },
        ))
        .with_children(|p| {
            p.spawn(Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            })
            .with_children(|p| {
                p.spawn(Node { width: Val::Px(FACE), height: Val::Px(FACE), ..default() }).with_children(|face| {
                    for k in 0..HOURS {
                        let hour = k.is_multiple_of(5);
                        let (w, h) = if hour { (6.0, 26.0) } else { (3.0, 12.0) };
                        let turn = k as f32 / HOURS as f32 * TAU;
                        let r = FACE * 0.5 - h * 0.5;
                        let (x, y) = (turn.sin() * r, -turn.cos() * r);
                        face.spawn((
                            Tick(k),
                            Node {
                                position_type: PositionType::Absolute,
                                left: Val::Px(FACE * 0.5 + x - w * 0.5),
                                top: Val::Px(FACE * 0.5 + y - h * 0.5),
                                width: Val::Px(w),
                                height: Val::Px(h),
                                ..default()
                            },
                            UiTransform::from_rotation(Rot2::radians(turn)),
                            BackgroundColor(gold.with_alpha(0.16)),
                        ));
                    }
                    // Only the tips of the hands, so nothing crosses what is written inside.
                    for (long, tip, wide, per_second, ink) in
                        [(0.395, 0.05, 11.0, TAU / 720.0, 0.75), (0.45, 0.06, 5.0, TAU / 60.0, 1.0)]
                    {
                        let shown = tip / (2.0 * long) * 100.0;
                        let long = FACE * long * 2.0;
                        face.spawn((
                            Hand { per_second },
                            Node {
                                position_type: PositionType::Absolute,
                                left: Val::Px(FACE * 0.5 - wide * 0.5),
                                top: Val::Px(FACE * 0.5 - long * 0.5),
                                width: Val::Px(wide),
                                height: Val::Px(long),
                                ..default()
                            },
                            UiTransform::IDENTITY,
                        ))
                        .with_child((
                            Node { width: Val::Percent(100.0), height: Val::Percent(shown), ..default() },
                            BackgroundColor(gold.with_alpha(ink)),
                        ));
                    }
                });
            });
            let part = |i: usize| (Part(i), Visibility::Hidden);
            for (k, boss) in meld_proto::bosses::MAJOR.into_iter().enumerate() {
                let Some(frames) = wa.as_ref().and_then(|w| w.boss_frames(boss)) else { continue };
                let (side, far) = (Val::Vw(if k < 2 { 5.0 } else { 78.0 }), Val::Vh(if k % 2 == 0 { 14.0 } else { 54.0 }));
                p.spawn((
                    part(1),
                    ImageNode::new(frames.idle[0].clone())
                        .with_mode(NodeImageMode::Stretch)
                        .with_color(Color::srgb(0.13, 0.13, 0.19)),
                    Node {
                        position_type: PositionType::Absolute,
                        left: side,
                        top: far,
                        width: Val::Vw(17.0),
                        aspect_ratio: Some(1.0),
                        ..default()
                    },
                ));
            }
            p.spawn(part(0)).insert(glass::text("The clock is moving.", 20.0, glass::TEXT));
            p.spawn(part(1)).insert(glass::text("YOU BEAT THE GAME", 44.0, glass::TITLE));
            p.spawn((
                part(2),
                Node { column_gap: Val::Px(26.0), align_items: AlignItems::FlexEnd, ..default() },
            ))
            .with_children(|row| {
                for (slot, h) in roster.heroes.iter().enumerate() {
                    row.spawn(Node {
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        row_gap: Val::Px(4.0),
                        ..default()
                    })
                    .with_children(|c| {
                        worn.hero(&h.class_key, slot).draw(c, wa.as_deref(), 132.0);
                        c.spawn(glass::text(h.name.clone(), 16.0, glass::TEXT));
                    });
                }
            });
            p.spawn((part(3), Node { column_gap: Val::Px(10.0), align_items: AlignItems::Center, ..default() }))
                .with_children(|t| {
                    for (icon, n) in [("ui_bag", end.banked as i64), ("main_hand", end.gear as i64), ("chits", end.chits)] {
                        if n > 0 {
                            crate::icons::spawn_icon(t, None, icon, 28.0);
                            t.spawn(glass::text(format!("+{n}"), 18.0, glass::TEXT));
                        }
                    }
                });
            p.spawn((part(4), Node { margin: UiRect::top(Val::Px(12.0)), ..default() })).with_children(|row| {
                row.spawn((Button, EndedButton(EndedAct::Continue), glass::chip(true)))
                    .with_child(glass::text("To the city  [Enter]", 18.0, glass::TITLE));
            });
        });
}

/// Seconds the clock has been running, moving a tooth at a time.
fn run_for(t: f32) -> f32 {
    let t = (t - STOPPED).max(0.0);
    let into = (t.fract() * 6.0).min(1.0);
    t.floor() + into * into * (3.0 - 2.0 * into) - 1.0
}

pub(crate) fn run_the_clock(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mut clock: ResMut<EndingClock>,
    mut sfx: ResMut<crate::sfx::Sfx>,
    mut hands: Query<(&Hand, &mut UiTransform)>,
    mut ticks: Query<(&Tick, &mut BackgroundColor)>,
    mut parts: Query<(&Part, &mut Visibility)>,
) {
    clock.t += time.delta_secs();
    if keys.any_just_pressed([KeyCode::Space, KeyCode::Escape]) {
        clock.t = clock.t.max(PARTS[4]);
    }
    let ran = run_for(clock.t).max(0.0);
    let beat = (clock.t - STOPPED).floor() as i32;
    if beat > clock.ticked && beat < 12 {
        clock.ticked = beat;
        sfx.play(crate::sfx::Cue::Tick);
    }
    for (hand, mut at) in &mut hands {
        let turn = -PI / 15.0 * hand.per_second / (TAU / 60.0) + ran * hand.per_second;
        at.rotation = Rot2::radians(turn);
    }
    for (tick, mut ink) in &mut ticks {
        let lit = tick.0 < ran as usize + 1 && clock.t > STOPPED;
        ink.0.set_alpha(if lit { 0.85 } else { 0.16 });
    }
    for (part, mut vis) in &mut parts {
        let want = if shown(clock.t, part.0) > 0.0 { Visibility::Inherited } else { Visibility::Hidden };
        vis.set_if_neq(want);
    }
}

/// The way on is offered once it has been drawn.
pub(crate) fn may_leave(t: &EndingClock) -> bool {
    shown(t.t, 4) > 0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_stands_still_and_then_never_goes_back() {
        assert!(run_for(0.0) <= 0.0 && run_for(STOPPED) <= 0.0);
        let at: Vec<f32> = (0..400).map(|i| run_for(STOPPED + i as f32 * 0.05)).collect();
        assert!(at.windows(2).all(|w| w[1] >= w[0] - 1e-4));
        assert!(*at.last().unwrap() > 15.0);
        assert!(PARTS.windows(2).all(|w| w[0] < w[1]) && PARTS[0] > STOPPED);
    }
}
