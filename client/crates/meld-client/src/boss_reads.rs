//! What a boss is weak to and strong against, beside it in its fight (UX-49). Only a party with a
//! Hunter is sent it. The pictures and words are the ones over it before the fight.

use bevy::prelude::*;
use meld_client::net::Sensed;

use crate::battle::{BattleActor, STATUS_BADGE};
use crate::overworld::{spawn_spots, spot_reads, spot_rows};
use crate::status_row::{shoulder, SHOULDER_GAP};
use crate::world_render::WorldAssets;
use crate::{glass, BattleData};

const MARGIN: f32 = 8.0;
/// Between the rows and the boss's conditions under them.
const GAP: f32 = 6.0;

/// The rows beside one boss.
#[derive(Component)]
pub(crate) struct BossRead {
    who: String,
    key: u64,
}

/// The top left corner of a block `size` across over the conditions placed from `at`, kept on the
/// screen and off the turn bar. A boss stands left of whoever it has with it, so this covers nobody.
fn corner(at: Vec2, size: Vec2, bar: f32) -> Vec2 {
    let foot = at - Vec2::new(SHOULDER_GAP, STATUS_BADGE * 0.5 + GAP);
    (foot - size).max(Vec2::new(MARGIN, bar + MARGIN))
}

pub(crate) fn show_boss_reads(
    mut commands: Commands,
    battle: Res<BattleData>,
    wa: Option<Res<WorldAssets>>,
    cam_q: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    actors: Query<(&BattleActor, &GlobalTransform)>,
    mut drawn: Query<(Entity, &BossRead, &ComputedNode, &mut Node, &mut Visibility)>,
) {
    let read_of = |id: &str| -> Option<&Sensed> {
        let up = battle.combatants.iter().any(|c| c.id == id && c.hp > 0);
        battle.profiles.get(id).filter(|s| up && spot_rows(s) > 0.0)
    };
    let Some((cam, cam_tf)) = cam_q.iter().next() else { return };
    let bar = crate::turn_order::bar_bottom(&battle);
    let place = |id: &str, size: Vec2| {
        let (_, gt) = actors.iter().find(|(a, _)| a.id == id)?;
        let c = battle.view(id)?;
        let at = cam.world_to_viewport(cam_tf, gt.translation() + shoulder(c, cam_tf)).ok()?;
        Some(corner(at, size, bar))
    };
    let mut there: Vec<String> = Vec::new();
    for (e, read, computed, mut node, mut seen) in &mut drawn {
        if read_of(&read.who).map(glass::redraw_key) != Some(read.key) {
            commands.entity(e).despawn();
            continue;
        }
        there.push(read.who.clone());
        // It hangs by its right edge, so it waits a frame to learn how wide it is.
        let size = computed.size() * computed.inverse_scale_factor();
        let Some(at) = place(&read.who, size).filter(|_| size.x > 0.0) else { continue };
        seen.set_if_neq(Visibility::Inherited);
        if (node.left, node.top) != (Val::Px(at.x), Val::Px(at.y)) {
            (node.left, node.top) = (Val::Px(at.x), Val::Px(at.y));
        }
    }
    for id in battle.profiles.keys().filter(|id| !there.contains(id)) {
        let (Some(read), Some(at)) = (read_of(id), place(id, Vec2::ZERO)) else { continue };
        commands
            .spawn((
                BossRead { who: id.clone(), key: glass::redraw_key(read) },
                Pickable::IGNORE,
                Visibility::Hidden,
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(at.x),
                    top: Val::Px(at.y),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::FlexEnd,
                    row_gap: Val::Px(3.0),
                    ..default()
                },
            ))
            .with_children(|c| {
                for row in spot_reads(read) {
                    spawn_spots(c, wa.as_deref(), row);
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rows_sit_over_the_conditions_and_off_the_turn_bar() {
        let (at, size) = (Vec2::new(700.0, 300.0), Vec2::new(190.0, 56.0));
        let top = corner(at, size, 120.0);
        assert!(top.y + size.y < at.y - STATUS_BADGE * 0.5 && top.x + size.x == at.x - SHOULDER_GAP);
        assert_eq!(corner(Vec2::new(100.0, 130.0), size, 120.0), Vec2::new(MARGIN, 120.0 + MARGIN));
    }
}
