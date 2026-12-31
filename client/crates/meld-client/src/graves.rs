//! A dead hero leaves a headstone, and its soul goes up out of it (DG-63).

use meld_proto::styles::HeroLook;

use super::*;

/// Taller than a stone, so one starts wholly underground.
const STONE_DEPTH: f32 = headstone::TALL + 0.1;
const STONE_SECS: f32 = 0.55;
const SOUL_SECS: f32 = 3.2;
const SOUL_CLIMB: f32 = 4.4;
/// The soul, then the wisps it trails: seconds behind it, and how solid.
const SOUL: [(f32, f32); 4] = [(0.0, 0.5), (0.14, 0.22), (0.28, 0.13), (0.42, 0.07)];

/// A dead hero on the walk.
const GHOST: Color = Color::linear_rgba(1.0, 1.0, 1.0, 0.26);

/// The heroes' art again, as mist: a tint alone leaves dark armour dark.
#[derive(Resource, Default)]
pub(crate) struct Shades(HashMap<AssetId<Image>, Handle<Image>>);

impl Shades {
    /// `None` until the art has loaded.
    fn of(&mut self, art: &Handle<Image>, images: &mut Assets<Image>) -> Option<Handle<Image>> {
        if let Some(shade) = self.0.get(&art.id()) {
            return Some(shade.clone());
        }
        let mut shade = images.get(art)?.clone();
        for p in shade.data.as_mut()?.as_chunks_mut::<4>().0 {
            let mist = misted([p[0], p[1], p[2]]);
            p[..3].copy_from_slice(&mist);
        }
        let shade = images.add(shade);
        self.0.insert(art.id(), shade.clone());
        Some(shade)
    }

    /// A ghost hangs in the air, so it has no walk.
    fn hanging(&mut self, art: &hd2d::CharacterFrames, images: &mut Assets<Image>) -> Option<hd2d::CharacterFrames> {
        let idle: Option<Vec<_>> = art.idle.iter().map(|i| self.of(i, images)).collect();
        Some(hd2d::CharacterFrames {
            idle: idle?.try_into().ok()?,
            walk: std::array::from_fn(|_| Vec::new()),
            clips: Default::default(),
            glow: None,
            dyed: None,
            coat: None,
        })
    }
}

fn misted(rgb: [u8; 3]) -> [u8; 3] {
    let [r, g, b] = rgb.map(f32::from);
    let light = 0.45 + 0.55 * (0.3 * r + 0.59 * g + 0.11 * b) / 255.0;
    [0.74, 0.92, 1.0].map(|c| (c * light * 255.0) as u8)
}

/// How long ago each dead hero fell, in seconds.
#[derive(Resource, Default)]
pub(crate) struct Graves {
    battle: String,
    stood: HashSet<String>,
    pub(crate) fell: HashMap<String, f32>,
}

impl Graves {
    fn watch(&mut self, battle: &BattleData, dt: f32) {
        if self.battle != battle.battle_id {
            *self = Graves { battle: battle.battle_id.clone(), ..default() };
        }
        self.fell.values_mut().for_each(|age| *age += dt);
        for c in battle.combatants.iter().filter(|c| c.is_player) {
            if c.hp > 0 {
                self.stood.insert(c.id.clone());
                self.fell.remove(&c.id);
            } else {
                // One who came in dead lost its soul in an earlier fight.
                let age = if self.stood.contains(&c.id) { 0.0 } else { f32::INFINITY };
                self.fell.entry(c.id.clone()).or_insert(age);
            }
        }
    }
}

#[derive(Component)]
pub(crate) struct Grave(String);

#[derive(Component)]
pub(crate) struct Soul {
    behind: f32,
    solid: f32,
    mat: Handle<StandardMaterial>,
}

/// How far out of the ground a stone is: 0 buried, 1 standing.
fn risen(age: f32) -> f32 {
    let t = (age / STONE_SECS).clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// Where a soul is `age` seconds after the death, how it is stretched, and how solid it is.
fn soul_at(age: f32) -> (Vec3, Vec2, f32) {
    let t = (age / SOUL_SECS).clamp(0.0, 1.0);
    let sway = (age * 3.1).sin() * 0.3 * t;
    let solid = (t / 0.06).min(1.0) * (1.0 - ((t - 0.45) / 0.55).clamp(0.0, 1.0));
    (Vec3::new(sway, SOUL_CLIMB * t.powf(1.5), 0.0), Vec2::new(1.0 - 0.45 * t, 1.0 + 0.3 * t), solid)
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn tend_graves(
    mut commands: Commands,
    time: Res<Time>,
    battle: Res<BattleData>,
    look: Res<hd2d::Look>,
    wa: Option<Res<WorldAssets>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut stones: Local<Option<(Handle<Mesh>, Vec<Handle<StandardMaterial>>)>>,
    mut graves: ResMut<Graves>,
    (mut shades, mut images): (ResMut<Shades>, ResMut<Assets<Image>>),
    mut mats: ResMut<Assets<StandardMaterial>>,
    actors: Query<(&BattleActor, &Transform), Without<Grave>>,
    mut bodies: Query<(&SpriteQuad, &mut Visibility), With<hd2d::HeroBillboard>>,
    mut placed: Query<(Entity, &Grave, Option<&Soul>, &mut Transform), Without<BattleActor>>,
) {
    graves.watch(&battle, time.delta_secs());
    let Some(wa) = wa else { return };
    for (body, mut seen) in &mut bodies {
        let want = if graves.fell.contains_key(&body.id) { Visibility::Hidden } else { Visibility::Inherited };
        seen.set_if_neq(want);
    }
    let mut has_stone: HashSet<String> = HashSet::new();
    let mut has_soul: HashSet<String> = HashSet::new();
    for (e, grave, soul, mut tf) in &mut placed {
        let root = actors.iter().find(|(a, _)| a.id == grave.0).map(|(_, t)| t.translation);
        let (Some(&age), Some(root)) = (graves.fell.get(&grave.0), root) else {
            commands.entity(e).despawn();
            continue;
        };
        let Some(soul) = soul else {
            has_stone.insert(grave.0.clone());
            let at = root - Vec3::Y * STONE_DEPTH * (1.0 - risen(age));
            if tf.translation != at {
                tf.translation = at;
            }
            continue;
        };
        if age - soul.behind > SOUL_SECS {
            commands.entity(e).despawn();
            continue;
        }
        has_soul.insert(grave.0.clone());
        let (off, stretch, solid) = soul_at((age - soul.behind).max(0.0));
        tf.translation = root + off + Vec3::Y * look.sprite_y;
        tf.scale = Vec3::new(stretch.x, stretch.y, 1.0) * look.sprite_scale;
        if let Some(mut m) = mats.get_mut(&soul.mat) {
            m.base_color = m.base_color.with_alpha(solid * soul.solid);
        }
    }
    for (id, &age) in &graves.fell {
        let Some((_, root)) = actors.iter().find(|(a, _)| a.id == *id) else { continue };
        if !has_stone.contains(id) {
            let pick = id.bytes().fold(0usize, |h, b| h.wrapping_mul(31).wrapping_add(b.into()));
            let (slab, faces) = stones.get_or_insert_with(|| {
                let face = |kind| StandardMaterial {
                    base_color_texture: Some(images.add(headstone::picture(kind))),
                    perceptual_roughness: 1.0,
                    reflectance: 0.1,
                    ..default()
                };
                (meshes.add(headstone::mesh()), (0..headstone::KINDS).map(face).map(|m| mats.add(m)).collect())
            });
            commands.spawn((
                Grave(id.clone()),
                Mesh3d(slab.clone()),
                MeshMaterial3d(faces[pick % faces.len()].clone()),
                Transform::from_translation(root.translation - Vec3::Y * STONE_DEPTH * (1.0 - risen(age)))
                    .with_rotation(Quat::from_rotation_y((pick % 7) as f32 * 0.07 - 0.21)),
            ));
        }
        if has_soul.contains(id) || age > SOUL_SECS {
            continue;
        }
        let Some((body, _)) = bodies.iter().find(|(b, _)| b.id == *id) else { continue };
        let drawn = mats.get(&body.mat).and_then(|m| m.base_color_texture.clone());
        let Some(shade) = drawn.and_then(|art| shades.of(&art, &mut images)) else { continue };
        for (behind, solid) in SOUL {
            let mat = mats.add(StandardMaterial {
                base_color: Color::linear_rgba(1.3, 1.3, 1.3, 0.0),
                base_color_texture: Some(shade.clone()),
                unlit: true,
                alpha_mode: AlphaMode::Blend,
                double_sided: true,
                cull_mode: None,
                ..default()
            });
            commands.spawn((
                Grave(id.clone()),
                Soul { behind, solid, mat: mat.clone() },
                Mesh3d(wa.sprite_quad.clone()),
                MeshMaterial3d(mat),
                Transform::from_translation(root.translation).with_scale(Vec3::splat(look.sprite_scale)),
                hd2d::Billboard,
                bevy::light::NotShadowCaster,
                hd2d::NoShadowEver,
            ));
        }
    }
}

/// Who walks in each place of the line, the leader first: the living, then the dead.
fn marching_order(heroes: &[meld_client::net::HeroLine]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..heroes.len()).collect();
    order.sort_by_key(|&i| heroes[i].fallen());
    order
}

/// Who a figure in the line is drawn as.
#[derive(Component, Clone, PartialEq)]
pub(crate) struct Walks {
    class: String,
    look: HeroLook,
    ghost: bool,
    tint: Color,
}

/// Where a ghost drifts about its place in the line at `t` seconds.
fn drift(t: f32, slot: usize) -> Vec3 {
    let t = t + slot as f32 * 2.1;
    Vec3::new((t * 0.9).sin() * 0.6, 0.75 + (t * 1.7).sin() * 0.22, (t * 0.63).cos() * 0.45)
}

/// On the walk, a dead hero is a faint ghost at the back of the line until it is raised.
/// Another player is one figure, whoever is at the front of their own line.
#[allow(clippy::type_complexity)]
pub(crate) fn haunt_the_line(
    mut commands: Commands,
    time: Res<Time>,
    session: Res<Session>,
    world: Res<crate::Overworld>,
    (roster, worn): (Res<PartyRoster>, Res<crate::wardrobe::Wardrobe>),
    look: Res<hd2d::Look>,
    wa: Option<Res<WorldAssets>>,
    (mut shades, mut images): (ResMut<Shades>, ResMut<Assets<Image>>),
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut line: Query<
        (Entity, Option<&PartyFollower>, Option<&WorldEntity>, &mut hd2d::CharSprite, Option<&Walks>, &Children),
        Or<(With<PartyFollower>, With<WorldEntity>)>,
    >,
    mut bodies: Query<&mut Transform, With<hd2d::HeroBillboard>>,
    mut carried: Query<&mut Visibility, Without<hd2d::HeroBillboard>>,
) {
    let Some(wa) = wa else { return };
    let order = marching_order(&roster.heroes);
    for (e, follower, entity, mut figure, was, kids) in &mut line {
        let slot = match (follower, entity) {
            (Some(f), _) => f.slot,
            (None, Some(we)) if we.0 == session.player_id => 0,
            (None, Some(we)) => {
                let who = world.entities.get(&we.0).and_then(|e| e.player.as_ref());
                if let Some(who) = who.filter(|w| was.is_none_or(|was| (&was.class, &was.look) != (&w.class, &w.look))) {
                    figure.frames = wa.hero_frames(&who.class, &who.look);
                    commands.entity(e).insert(Walks { class: who.class.clone(), look: who.look.clone(), ghost: false, tint: Color::WHITE });
                }
                continue;
            }
            _ => continue,
        };
        let Some((i, hero)) = order.get(slot).map(|&i| (i, &roster.heroes[i])) else { continue };
        let tint = was.map(|w| w.tint).or_else(|| mats.get(&figure.mat).map(|m| m.base_color)).unwrap_or(Color::WHITE);
        let want = Walks { class: hero.class_key.clone(), look: worn.look(i), ghost: hero.fallen(), tint };
        let at = if want.ghost { drift(time.elapsed_secs(), slot) } else { Vec3::ZERO };
        if want.ghost || was.is_some_and(|w| w.ghost) {
            for kid in kids {
                if let Ok(mut tf) = bodies.get_mut(*kid) {
                    tf.translation = at + Vec3::Y * look.sprite_y;
                }
            }
        }
        if was == Some(&want) {
            continue;
        }
        let art = wa.class_frames(&want.class);
        figure.frames = if want.ghost {
            let Some(shade) = shades.hanging(art, &mut images) else { continue };
            shade
        } else {
            wa.hero_frames(&want.class, &want.look)
        };
        if let Some(mut m) = mats.get_mut(&figure.mat) {
            m.unlit = want.ghost;
            m.alpha_mode = if want.ghost { AlphaMode::Blend } else { AlphaMode::Mask(0.5) };
            m.base_color = if want.ghost { GHOST } else { tint };
        }
        for kid in kids {
            if let Ok(mut seen) = carried.get_mut(*kid) {
                *seen = if want.ghost { Visibility::Hidden } else { Visibility::Inherited };
            }
        }
        commands.entity(e).insert(want);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fight(id: &str, hp: i32) -> BattleData {
        let hero = CombatantView {
            id: "h1".into(),
            name: "Ada".into(),
            hp,
            max_hp: 40,
            gauge: 0.0,
            is_player: true,
            player_id: None,
            level: 1,
            statuses: Vec::new(),
        };
        BattleData { battle_id: id.into(), combatants: vec![hero], ..default() }
    }

    #[test]
    fn a_soul_leaves_once_and_only_for_a_death_that_was_seen() {
        let mut g = Graves::default();
        g.watch(&fight("a", 40), 0.1);
        assert!(g.fell.is_empty());
        g.watch(&fight("a", 0), 0.1);
        assert_eq!(g.fell["h1"], 0.0);
        g.watch(&fight("a", 0), 0.5);
        assert_eq!(g.fell["h1"], 0.5);
        g.watch(&fight("a", 9), 0.1);
        assert!(g.fell.is_empty(), "raised, and still under a stone");
        g.watch(&fight("a", 0), 0.1);
        assert_eq!(g.fell["h1"], 0.0, "a second death is a death");
        g.watch(&fight("b", 0), 0.1);
        assert!(g.fell["h1"] > SOUL_SECS, "it died in an earlier fight");
    }

    #[test]
    fn the_stone_comes_up_and_the_soul_goes_up_and_out() {
        assert_eq!(risen(0.0), 0.0);
        assert_eq!(risen(f32::INFINITY), 1.0);
        let steps: Vec<_> = (0..=20).map(|i| soul_at(SOUL_SECS * i as f32 / 20.0)).collect();
        assert!(steps.windows(2).all(|w| w[1].0.y > w[0].0.y), "it only climbs");
        assert_eq!(steps[20].2, 0.0, "it is gone before it is taken away");
        assert!(steps[5].2 > 0.9);
    }

    #[test]
    fn a_ghost_is_pale_whatever_the_hero_wore() {
        for dark in [[0, 0, 0], [20, 24, 60], [90, 10, 10]] {
            let [r, g, b] = misted(dark);
            assert!(r > 75 && r < g && g < b, "{dark:?}");
        }
    }

    #[test]
    fn the_dead_walk_behind_the_living() {
        let hero = |name: &str, hp| meld_client::net::HeroLine { hp, ..crate::menu::hero_in_town(name.into(), "hunter".into(), false) };
        let line: Vec<_> = [("a", 0), ("b", 9), ("c", 0), ("d", 9)]
            .into_iter()
            .map(|(n, hp)| meld_client::net::HeroLine { max_hp: 40, ..hero(n, hp) })
            .collect();
        assert_eq!(marching_order(&line), [1, 3, 0, 2]);
    }
}
