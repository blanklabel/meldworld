//! Battle: the ATB command pages, 3D arena actors + camera, targeting, order queue, hit FX,
//! and per-class kits. A martial hero's ROOT page is the arc around its own body
//! (`battle_radial`) and its health is the ring at its feet (`battle_rings`); what is left
//! here is every page that is a LIST — skills, items, targets, a Psyker's manifestations.
//! Extracted from `main.rs` during the module reorg.

use meld_proto::abilities::{Tell, Told};
use meld_proto::styles::HeroLook;
use meld_proto::tactics::{self, Act, Body, Choice, Field};
use bevy::ui_widgets::Button;
use bevy::picking::hover::Hovered;
use bevy::ui::Pressed;
use std::collections::{HashMap, HashSet};

use bevy::input::mouse::MouseWheel;

use meld_client::glass;
use meld_client::hd2d::{self, CharSprite};
use meld_client::net::{ClientCmd, CombatantView, HitEffect, Net};
use meld_client::poses::Stance;

use crate::elites::Elite;
use crate::tactics_panel::{AutoBattle, TacticsPanel};
use crate::stature::{self, ArtSpan, Reach};
use super::*;

// ---------------------------------------------------------------- battle ---

/// Reset the command window to its root page, clearing any pending target choice.
pub(crate) fn reset_menu(menu: &mut BattleMenu) {
    menu.level = MenuLevel::Root;
    menu.cursor = 0;
    menu.dirty = true;
    menu.pending = None;
    menu.rows.clear();
}

/// **THE KEY YOU WALKED IN ON IS NOT A COMMAND.** Reported from play: walk into a creature
/// holding a direction and the first hero immediately acts on it — south FLEES the fight,
/// east DEFENDS — before you have looked at the screen.
///
/// It is a root page whose keys are the overworld's movement keys. Flee has since come off the
/// arrows entirely (`battle_radial`: an arc has one axis, so ←/→ move a cursor), which retires
/// the worst reading of this — but a held key still commits whatever it is bound to, so the
/// rule stands: require a FRESH press. `reset_all` drops the held/just-pressed state carried
/// across the transition, and
/// because Bevy only re-presses on an actual key-down event, a key still physically held
/// stays silent until it is released and pressed again.
///
/// Deliberately NOT a timer. A grace period either eats a fast player's real first command
/// or lets a slow walk-in through, depending on how long you make it; "let go and press it
/// again" is unambiguous at any speed.
pub(crate) fn swallow_the_key_you_walked_in_on(mut keys: ResMut<ButtonInput<KeyCode>>) {
    keys.reset_all();
}

/// On entering a battle, open the command window on the root page and clear any
/// enemy target left over from a previous fight. (The static `MELD_BATTLE` mock
/// preseeds a target to show the reticle in a screenshot, so leave that one alone.)
pub(crate) fn enter_battle(
    mut menu: ResMut<BattleMenu>,
    mut target: ResMut<BattleTarget>,
    mut bcam: ResMut<BattleCam>,
    mut overlay: ResMut<Overlay>,
) {
    // ⚠️ **A FIGHT CLOSES WHATEVER WAS OPEN.** Walking into a creature with the inventory up
    // left a full-screen panel over the arena, and the one thing that screen wants is for you
    // to look at it — the fight had already started underneath, the grace beat was running,
    // and the only tell was a menu that suddenly would not answer its own keys. Nothing here
    // is a decision the player is part-way through; every one of these panels is re-openable
    // in a keystroke, and none of them survives being unreachable.
    overlay.kind = None;
    reset_menu(&mut menu);
    *bcam = BattleCam::default();
    if !battle_mockup_flag() {
        target.selected = None;
    }
    // `MELD_BATTLE=skills` and `=items` want the pages with tooltips on them.
    // The mock sets it at startup and this reset would undo it.
    let page = match std::env::var("MELD_BATTLE").as_deref() {
        Ok("skills") => Some(MenuLevel::Skills),
        Ok("items") => Some(MenuLevel::Items),
        _ => None,
    };
    if let Some(level) = page {
        menu.level = level;
        menu.dirty = true;
    }
}

/// A 3D combatant in the HD-2D battle arena, keyed by its combatant id.
#[derive(Component)]
pub(crate) struct BattleActor {
    pub(crate) id: String,
    /// The `class:` wire status this actor was last spawned with (empty for an
    /// enemy, which carries none). `sync_battle_actors` diffs this alongside the
    /// id set, so a hero whose class the wire corrects — a snapshot that landed
    /// before `party_fighters` had finished setting it, a hero re-joining after a
    /// flee, or any other path that could hand back a `CombatantView` with a
    /// changed class for the same id — forces a respawn instead of leaving the
    /// old sprite standing under the new name. Comparing only the id SET (the
    /// prior behaviour) could never catch that: the set is unchanged, only its
    /// content is.
    pub(crate) class: String,
    /// This body has fallen and is dissolving out of the arena.
    ///
    /// Held on the ACTOR rather than derived from the combatant's HP, because the two
    /// answer different questions: HP says *is it dead*, and this says *is its body still
    /// on screen*. `sync_battle_actors` needs the second — the roster it rebuilds from is
    /// the living plus whatever is still leaving, so a body that popped out of existence
    /// the frame it died and a corpse that stood there forever are both avoided.
    pub(crate) dying: bool,
}

/// A body that is coming apart ([`crate::deaths`]).
#[derive(Component)]
pub(crate) struct Dissolving;

/// The floating diamond marker over an enemy, carrying the enemy id it belongs to
/// and the resting height above that enemy's head. Hidden until that enemy is the
/// current [`BattleTarget`]; bounces + spins while shown (see [`highlight_target`]).
#[derive(Component)]
pub(crate) struct TargetDiamond {
    id: String,
    base_y: f32,
}

/// **THE ORB IS HOW YOU AIM.** One per combatant, hero and creature alike, floating over its
/// own head and hidden until something is being aimed. While the picker is open every VALID
/// target wears one — dim — and the one under the cursor burns bright, so the choice is read
/// on the bodies rather than off a list beside them.
///
/// ⚠️ **IT CARRIES ITS OWN LIGHT, AND DELIBERATELY NOT A `NightLamp`.** Every other carried
/// light in the arena is night-scaled by `illuminate_players`, which is right for a lantern
/// and wrong for a readout: an orb that says *this is what your blow lands on* cannot be
/// switched off because the sun is up. `highlight_target` is its ONE writer — the same
/// single-writer rule `animate_battle_actors` follows for a battle sprite's emissive, and for
/// the same reason, since two unordered writers to one field is a coin flip per frame.
fn spawn_target_orb(
    p: &mut ChildSpawnerCommands,
    wa: &WorldAssets,
    mats: &mut Assets<StandardMaterial>,
    id: &str,
    base_y: f32,
) {
    // ⚠️ **THE GEM IS A MESH, NOT A BILLBOARD — asked for back by name after #83 swapped it
    // for a PixelLab sprite.** A faceted solid turning in the arena's own light glints facet
    // by facet, which is the whole read of a gem; the flat diamond on a camera-facing quad
    // could only ever be a picture of one, and it presented the identical silhouette from
    // every angle however fast it span. It is also what makes the intent colour work at all:
    // a mesh takes its hue straight off its own material, where a textured quad has to fight
    // the pixels already painted on it.
    //
    // Its own material per body, because orbs are lit APART: the cursor's burns and its
    // neighbours sit dim. One shared handle would make the whole set one lamp.
    let mat = mats.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.35,
        metallic: 0.1,
        // Double-sided, so a facet never drops out as it turns.
        cull_mode: None,
        ..default()
    });
    p.spawn((
        TargetDiamond { id: id.to_string(), base_y },
        PointLight {
            color: Color::WHITE,
            intensity: 0.0,
            range: LAMP_REACH,
            radius: LAMP_RADIUS,
            // Same reasoning as every other light in the arena: a shadowed point light is SIX
            // scene passes a frame, and a pack being aimed at would be several at once.
            shadow_maps_enabled: false,
            ..default()
        },
        Mesh3d(wa.target_gem_mesh.clone()),
        MeshMaterial3d(mat),
        Transform::from_xyz(0.0, base_y, 0.0),
        Visibility::Hidden,
    ));
}

/// The arrow marking whose turn is active — tip pointing down, right above that
/// hero's own head — so the command menu's "who am I ordering right now" has a
/// visible answer in the arena itself. Hidden for every hero but the one
/// `BattleData::active` names. Mirrors [`TargetDiamond`]/[`highlight_target`], but
/// keyed off the command menu's active hero rather than the picked enemy (see
/// [`highlight_active_turn`]).
#[derive(Component)]
pub(crate) struct ActiveTurnArrow {
    id: String,
    base_y: f32,
}

/// A battle sprite billboard (hero or enemy), tagged with its combatant id, its
/// material + base tint (for hit-flash / KO gray), and the world direction it
/// attacks toward (for lunge / recoil). [`animate_battle_actors`] slides *this
/// child* — not the actor root — so the flinch doesn't disturb the walk-cycle logic
/// or the grounded shadow.
#[derive(Component)]
pub(crate) struct SpriteQuad {
    pub(crate) id: String,
    pub(crate) mat: Handle<StandardMaterial>,
    /// The body's own colour. Read by the death burst so a felled creature comes apart in
    /// the colour it was, rather than in one generic ash for the whole bestiary.
    pub(crate) base: Color,
    forward: Vec3,
}

#[cfg(test)]
impl SpriteQuad {
    pub(crate) fn of(id: &str) -> SpriteQuad {
        SpriteQuad { id: id.to_string(), mat: default(), base: Color::WHITE, forward: Vec3::ZERO }
    }
}

/// The enemy the player has singled out — a diamond marker floats over its head in
/// the 3D arena. Set by tapping an enemy sprite ([`battle_click_target`]); while the
/// Target picker is open the picker's cursor drives the marker instead.
#[derive(Resource, Default)]
pub(crate) struct BattleTarget {
    pub(crate) selected: Option<String>,
}

/// A joined ally player's arena edge. Your own party owns the south (placed
/// directly in `sync_battle_actors`); each *other* player's party takes one of these
/// so co-op lineups ring the field instead of stacking.
#[derive(Clone, Copy)]
pub(crate) enum PartyEdge {
    North,
    West,
    East,
}

impl PartyEdge {
    /// World position + world-space facing (toward the centre) for hero `i` of `n`.
    fn slot(self, i: usize, n: usize, stage: &Stage) -> (Vec3, Vec2) {
        // Fan `n` heroes evenly around the edge's midpoint.
        let s = (i as f32 - (n.max(1) as f32 - 1.0) * 0.5) * 2.4;
        match self {
            PartyEdge::North => (Vec3::new(s, 0.0, stage.north), Vec2::new(0.0, 1.0)),
            PartyEdge::West => (Vec3::new(-stage.side, 0.0, stage.middle + s), Vec2::new(1.0, 0.0)),
            PartyEdge::East => (Vec3::new(stage.side, 0.0, stage.middle + s), Vec2::new(-1.0, 0.0)),
        }
    }
}

/// Where everyone stands, and how far back the camera is to see them, by how many parties are
/// in the fight.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Stage {
    /// The front rank of the player's own party; the back rank is `behind` further.
    south: f32,
    behind: f32,
    north: f32,
    side: f32,
    /// The creatures' front rank, or the middle of both ranks when every edge is taken.
    middle: f32,
    centred: bool,
    foe: f32,
    gap: f32,
    camera: f32,
    aim: f32,
}

fn stage_for(parties: usize) -> Stage {
    let duel = Stage {
        south: 2.7,
        behind: 1.0,
        north: -5.8,
        side: 4.8,
        middle: -4.5,
        centred: false,
        foe: 2.5,
        gap: 3.0,
        camera: 1.0,
        aim: 0.4,
    };
    match parties {
        0 | 1 => duel,
        2 | 3 => Stage { middle: -1.4, foe: 1.9, gap: 2.0, camera: if parties == 2 { 1.32 } else { 1.64 }, ..duel },
        _ => Stage {
            south: 5.0,
            behind: 0.7,
            north: -7.6,
            side: 7.0,
            middle: -1.3,
            centred: true,
            foe: 2.2,
            gap: 2.3,
            camera: 2.2,
            aim: -1.6,
        },
    }
}

/// Where a lone party that more than one pack has caught stands: in the middle, a pack on
/// either hand, a third up the room (DG-57) and a fourth behind it (DG-119).
const SURROUNDED: Stage = Stage {
    south: 1.0,
    behind: 1.0,
    north: -4.6,
    side: 7.0,
    middle: 1.4,
    centred: true,
    foe: 2.1,
    gap: 2.3,
    camera: 1.4,
    aim: -2.4,
};

/// The front rank of the pack behind the party, on the camera's side of it.
const AT_THEIR_BACKS: f32 = 5.1;
/// The same stage seen from further off, so the pack nearest the camera is in the picture.
const ALL_ROUND: Stage = Stage { camera: 1.75, aim: -0.4, ..SURROUNDED };

fn stage_of(battle: &BattleData, caught: bool) -> Stage {
    match caught {
        true if packs_round(battle).contains(&3) => ALL_ROUND,
        true => SURROUNDED,
        false => stage_for(parties_in(battle)),
    }
}

/// Which pack a creature came in with. The one that opened the fight is 0.
pub(crate) fn front_of(c: &CombatantView) -> usize {
    c.statuses.iter().find_map(|s| s.strip_prefix("front:")?.parse().ok()).unwrap_or(0)
}

/// The sides of the party with a pack still standing on them.
pub(crate) fn packs_round(battle: &BattleData) -> HashSet<usize> {
    battle.combatants.iter().filter(|c| !c.is_player && c.hp > 0).map(|c| side_of(front_of(c))).collect()
}

fn surrounded(battle: &BattleData) -> bool {
    parties_in(battle) <= 1 && packs_round(battle).len() > 1
}

/// Left, right, up the room, behind, and round again: between the player and the party comes last.
fn side_of(front: usize) -> usize {
    front % 4
}

fn toward_side(side: usize) -> Vec2 {
    match side {
        0 => Vec2::NEG_X,
        1 => Vec2::X,
        2 => Vec2::NEG_Y,
        _ => Vec2::Y,
    }
}

/// Where the `i`-th of `n` bodies in one rank on `side` stands round a party in the middle,
/// and which way it looks.
fn seat_round(side: usize, back: bool, i: usize, n: usize) -> (Vec3, Vec2) {
    let s = &SURROUNDED;
    let deep = if back { s.gap * 0.9 } else { 0.0 };
    let along = (i as f32 - (n.max(1) as f32 - 1.0) * 0.5) * s.gap;
    match side {
        0 => (Vec3::new(-s.side - deep, 0.0, s.middle + along), Vec2::new(1.0, 0.0)),
        1 => (Vec3::new(s.side + deep, 0.0, s.middle + along), Vec2::new(-1.0, 0.0)),
        2 => (Vec3::new(along, 0.0, s.north - deep), Vec2::new(0.0, 1.0)),
        // Closer together than the others: the room's near wall hides what is left of it.
        _ => (Vec3::new(along, 0.0, AT_THEIR_BACKS + deep * 0.9), Vec2::new(0.0, -1.0)),
    }
}

fn parties_in(battle: &BattleData) -> usize {
    let owners: HashSet<&str> =
        battle.combatants.iter().filter(|c| c.is_player).filter_map(|c| c.player_id.as_deref()).collect();
    owners.len()
}

/// Spawn one hero billboard at `root` facing `facing` (idle sprite chosen from that
/// heading, camera-relative). `bust` renders only head→torso (back-row heroes, so
/// they stack tight behind the front) and drops the ground shadow.
pub(crate) fn spawn_hero_actor(
    commands: &mut Commands,
    wa: &WorldAssets,
    mats: &mut Assets<StandardMaterial>,
    rings: &mut Assets<crate::battle_rings::FeetRing>,
    banked: &mut Assets<crate::battle_rings::ResourceRing>,
    digits: Option<&crate::ring_digits::DigitAtlas>,
    battle: &BattleData,
    c: &CombatantView,
    root: Vec3,
    facing: Vec2,
    bust: bool,
) {
    // The battle stages on FLAT ground (the ground shader's `terrain_amp` is 0 outside the
    // Overworld), so actors sit at their designed Y — NOT lifted by `terrain_height`, which
    // (seeded per run) would otherwise bury or float them off the flat stage.
    // The raw wire value (empty if this combatant carries no `class:` status at
    // all — never true for a real hero, but kept distinct from the *render*
    // fallback just below) is what gets stored on `BattleActor` for
    // `sync_battle_actors`'s diff: it has to be the exact same value that
    // function's own `class_of` reads back off `battle.combatants`, or the two
    // sides disagree on a class-less actor (every enemy) and rebuild every frame.
    let class_status =
        c.statuses.iter().find_map(|s| s.strip_prefix("class:")).unwrap_or("");
    let class = if class_status.is_empty() { "explorer" } else { class_status };
    let frames = wa.hero_frames(class, &HeroLook::from_statuses(&c.statuses));
    let base_tint = Color::srgb(1.2, 1.18, 1.08);
    let mat = mats.add(hd2d::sprite_material(base_tint, frames.idle[0].clone()));
    let mut cs = CharSprite::new(frames.clone(), mat.clone(), root);
    cs.facing = facing;
    cs.locked = Some(facing); // a battle hero always faces the monsters
    // …and it is DRAWN facing them too — no pose override. The world→screen lookup
    // resolves a hero squared up on the enemy line to `north`, its own back, which is what
    // a party standing in front of you and looking at the fight looks like.
    //
    // ⚠️ **THE THREE-QUARTER TURN IS RETIRED, AND ITS ARGUMENT WAS REAL BUT LOST.** It
    // posed each hero a notch inward (3/5, north-east / north-west) to trade squareness for
    // legibility: from dead behind, a Hunter and an Explorer are two dark silhouettes, and
    // the battle screen is the one place telling them apart decides what you press. Played,
    // it read as the party twisting away from the creature it was fighting — the row no
    // longer looks like a LINE — and a formation that does not read as a formation costs
    // more than the silhouettes buy. Legibility is the nameplate's job and the arena's
    // layout's; it is not worth turning the party off the enemy for.
    //
    // Which is also why the override cannot simply be re-pointed: on a joined ally's WEST
    // or EAST edge the same `root.x` test turned that party away from the centre as well,
    // so the one rule that has to hold everywhere — you look at what you are fighting — is
    // exactly the one a fixed screen-space frame cannot state. The world facing already
    // says it, in every edge's coordinates at once.
    let forward = Vec3::new(facing.x, 0.0, facing.y); // toward the foes
    let quad = if bust { wa.bust_quad.clone() } else { wa.sprite_quad.clone() };
    commands
        .spawn((
            BattleActor { id: c.id.clone(), class: class_status.to_string(), dying: false },
            Transform::from_translation(root),
            Visibility::default(),
            cs,
        ))
        .with_children(|p| {
            p.spawn((
                SpriteQuad { id: c.id.clone(), mat: mat.clone(), base: base_tint, forward },
                Mesh3d(quad),
                MeshMaterial3d(mat),
                Transform::from_xyz(0.0, 0.72, 0.0),
                hd2d::Billboard,
                hd2d::HeroBillboard,
                // Player-character sprite: self-illuminates at night (battle stays
                // readable in the dark).
                PlayerGlowSprite,
            ));
            // The hero carries a warm lamp at night (driven by `illuminate_players`).
            //
            // ⚠️ EVERY HERO CARRIES THE EXPLORER'S LAMP NOW, not just the Explorer. It used
            // to be the "Predator's Eye" beam for that one class and a soft 16k/8.5 glow for
            // everyone else, so a party without an Explorer fought in the dark and the arena
            // read as unlit — the light was a class privilege rather than a way to see the
            // fight.
            //
            // ⚠️ The old split was defensive, and the defence has to be re-checked rather
            // than assumed away: the comment this replaces warned that a pile of EQUAL
            // lights makes the renderer's light clusters fight over them, which reads as
            // flicker. Four lamps at full strength is exactly that pile. Verified by
            // rendering a night battle with a party holding no Explorer at all; if flicker
            // ever returns, the knob is `LAMP_STRENGTH`, not `LAMP_REACH`.
            let (strength, range, radius) = (LAMP_STRENGTH, LAMP_REACH, LAMP_RADIUS);
            p.spawn((
                NightLamp { strength },
                PointLight {
                    color: Color::srgb(1.0, 0.88, 0.62),
                    intensity: 0.0,
                    range,
                    radius,
                    // Same reasoning as the avatar's lamp: light that passes through the
                    // things it lights reads as a tint. Four of these are lit at once, so
                    // this is the expensive one — and it cost frames: a shadowed point light
                    // is SIX render passes over the whole arena (the displaced ground plane
                    // included), and a night battle carried up to eight of them. Off; the
                    // sun's cascades are the shadow the scene reads.
                    shadow_maps_enabled: false,
                    ..default()
                },
                // ⚠️ AT HEAD HEIGHT, NOT AT THE WAIST. At 1.6 the lamp sat BELOW the
                // faces around it, and inverse-square falloff over a ~2.5-unit sprite left
                // every head markedly darker than the chest under it — the party lit itself
                // from the waist down and read as hooded. `LAMP_HEIGHT` clears the tallest
                // hero so the light arrives from above, the way a carried lantern does.
                Transform::from_xyz(0.0, LAMP_HEIGHT, 0.0),
            ));
            // A bust has no legs to ground, so it skips the contact shadow.
            if !bust {
                p.spawn((
                    Mesh3d(wa.shadow_mesh.clone()),
                    MeshMaterial3d(wa.shadow_mat.clone()),
                    hd2d::ContactShadow,
                    Transform::from_xyz(0.0, 0.02, 0.0)
                        .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2))
                        .with_scale(Vec3::new(1.0, 0.55, 1.0)),
                ));
                // …and its health, on the ground it is standing on.
                crate::battle_rings::spawn_ring(
                    p,
                    wa.ring_liquid_mesh.clone(),
                    rings,
                    digits,
                    c,
                    crate::battle_rings::ring_color(c, battle.ours(&c.id)),
                );
                // …and, for a body that BANKS something, a second hoop inside the first.
                // ⚠️ Spawned through `resource_of` rather than off a class name, so the arena
                // grows a readout for a new resource the day the server sends one — and grows
                // nothing at all for the six classes that bank nothing, which is the common
                // case and must not cost an entity per body.
                if let Some(res) = crate::battle_rings::resource_of(c) {
                    crate::battle_rings::spawn_resource_ring(
                        p,
                        wa.ring_resource_mesh.clone(),
                        banked,
                        &c.id,
                        &res,
                    );
                }
            }
            // The active-turn arrow: hidden until `highlight_active_turn` (below)
            // says this is the hero on the clock.
            //
            // ⚠️ THE Y IS DERIVED, NOT GUESSED. This child's own `Transform` above
            // (`0.0, 0.72, 0.0`) is NOT where the sprite actually ends up —
            // `hd2d::place_billboards` regrounds and rescales every
            // `hd2d::HeroBillboard` from `Look` every frame (see its own doc
            // comment), which is also why a hero never floats the way an
            // ungrounded creature billboard used to. Reading the real geometry
            // back out of the same two constants that drive that system is what
            // keeps this arrow honest if `HERO_SPRITE_SCALE` is ever retuned,
            // instead of a literal that quietly stops matching the sprite under
            // it.
            // The art's own head, by the one rule (`hd2d::sprite_head_y`) — the quad's top
            // edge is a quarter of a canvas above it, and hanging things there is what made
            // the target gem read as detached from the body it marks.
            let hero_top = hd2d::sprite_head_y(hd2d::SPRITE_QUAD_HEIGHT * hd2d::HERO_SPRITE_SCALE);
            // Same clearance the enemy target gem floats above its own head
            // (`marker_y` in `spawn_enemy_actor`).
            let arrow_y = hero_top + 0.35;
            p.spawn((
                ActiveTurnArrow { id: c.id.clone(), base_y: arrow_y },
                Mesh3d(wa.turn_arrow_mesh.clone()),
                MeshMaterial3d(wa.turn_arrow_mat.clone()),
                Transform::from_xyz(0.0, arrow_y, 0.0),
                Visibility::Hidden,
            ));
            // ⚠️ **A HERO IS A TARGET TOO, AND FOR HALF THE MENU IT IS THE ONLY KIND.**
            // The orb was spawned on creatures alone, so the picker had nothing to put on a
            // body when the order was aimed at an ALLY — a heal, a barrier, a potion poured
            // into somebody else. That was survivable while the aiming was a list; with the
            // list gone it would mean the mender's whole kit aims at nothing you can see.
            spawn_target_orb(p, wa, mats, &c.id, arrow_y);
        });
}

/// Spawn one enemy billboard at `root`, `h` world-units tall (shrunk when the party
/// surrounds them), with its hidden target reticle.
/// How much bigger or smaller a pack member draws than a lone creature of its species.
/// The leader is the "one big spider", its minions the "little ones" — the shape the
/// `[encounters]` stat multipliers already assume but nothing drew.
pub(crate) fn pack_scale(statuses: &[String]) -> f32 {
    crate::overworld::pack_scale_for(standing(statuses))
}

/// Half a slime is half as much slime, however many times over.
fn halved_size(statuses: &[String]) -> f32 {
    let times = statuses.iter().find_map(|s| s.strip_prefix(meld_proto::statuses::HALVED_TOKEN)?.parse::<i32>().ok());
    0.5_f32.cbrt().powi(times.unwrap_or(0))
}

/// A pack member's name says which one it is, so two rows of the same species with very
/// different health read as a hierarchy instead of a glitch.
pub(crate) fn pack_label(name: &str, statuses: &[String]) -> String {
    match standing(statuses) {
        Some("elite") => format!("{name} (elite)"),
        Some("leader") => format!("{name} (leader)"),
        Some("minion") => format!("{name} (runt)"),
        _ => name.to_string(),
    }
}

pub(crate) fn spawn_enemy_actor(
    commands: &mut Commands,
    wa: &WorldAssets,
    mats: &mut Assets<StandardMaterial>,
    rings: &mut Assets<crate::battle_rings::FeetRing>,
    banked: &mut Assets<crate::battle_rings::ResourceRing>,
    digits: Option<&crate::ring_digits::DigitAtlas>,
    c: &CombatantView,
    (root, facing): (Vec3, Vec2),
    h: f32,
) {
    let forward = Vec3::new(facing.x, 0.0, facing.y);
    // Flat battle stage, matching the heroes (see spawn_hero_actor) — no terrain lift.
    // FS-4 unique boss mechanics: an Elite/Gatekeeper carrying a named boss
    // identity (`boss:<key>` wire status, mirroring hero `class:`) renders as
    // its actual animated sprite set instead of the generic creature
    // billboard, and a bit larger so it visibly reads as a boss — every enemy
    // otherwise renders at the same size in the battle view.
    let boss_key = c.statuses.iter().find_map(|s| s.strip_prefix("boss:"));
    let boss_frames = boss_key.and_then(|k| wa.boss_frames(k));
    let h = boss_key.filter(|_| boss_frames.is_some()).map_or(h, |k| h * 1.5 * stature::size_of(k));
    let summoned = crate::boss_words::summoned_look(wa, &c.name, &c.id);
    let made = [(crate::boss_words::COGWRIGHT, "cogwright"), (crate::boss_words::VATMOTHER, "vatmother"), (crate::boss_words::VELVETMAW, "velvetmaw")].into_iter().find(|m| c.name == m.0).map(|m| m.1);
    let span = boss_key.or(made).map_or_else(ArtSpan::default, stature::span_of);
    let h = h * summoned.as_ref().map_or(1.0, |s| s.2);
    // An ordinary creature with an installed sprite set is animated here too, and a
    // pack's LEADER draws from its own art rather than being a scaled-up copy of the
    // rank and file standing beside it. Only
    // reached when this is not a named boss: a boss overlays a host creature, and its own
    // set has to win over the host species'.
    let kind = crate::echo_fx::kind_of(&c.statuses, crate::overworld::creature_kind(&c.name));
    let mut creature_frames = if boss_frames.is_some() || summoned.is_some() {
        None
    } else {
        wa.creature_frames(&kind, Rank::in_a_fight(&c.statuses), Some(seen_as(&c.statuses, &c.id)))
    };
    let one = creature_frames.is_some().then(|| individual(seen_as(&c.statuses, &c.id)));
    let h = h * one.map_or(1.0, |o| o.size);
    // A pack's leader and its minions are the SAME species at 1.7x and 0.45x HP, so
    // drawing them identically made a 3.8x health gap look broken. Size is the read the
    // balance table already assumes ("one big spider with four little ones").
    let elite = Elite::among(&kind, standing(&c.statuses), meld_proto::elites::twist_of(&c.name));
    let h = match &mut creature_frames {
        Some(frames) if elite.is_some() => h * elite.map_or(1.0, |e| e.dress(&kind, frames)),
        Some(_) => {
            let stands = crate::world_render::drawn_as(&kind, standing(&c.statuses), seen_as(&c.statuses, &c.id));
            h * stature::size_among(&kind, stands)
        }
        None => h * pack_scale(&c.statuses),
    };
    let h = h * halved_size(&c.statuses);
    // PG-2: the same boss met deeper wears a darker palette (`boss_band:<n>`,
    // server-assigned from the level it is met at). Only a named boss has a band,
    // so an ordinary creature keeps the neutral tint.
    let base_tint = crate::world_render::boss_band_tint(
        c.statuses
            .iter()
            .find_map(|s| s.strip_prefix("boss_band:"))
            .and_then(|n| n.parse::<u8>().ok())
            .unwrap_or(0),
    );
    let base_tint = summoned.as_ref().map_or(base_tint, |s| s.1);
    let base_tint = one.map_or(base_tint, |o| o.dye(base_tint));
    let ghost = crate::burial::stone_of(c).is_some();
    let base_tint = if ghost { crate::burial::PALE } else { base_tint };
    let (root, base_tint) = match boss_key {
        Some(meld_proto::bosses::HIDDEN) => {
            let nearer = if root.z < -4.0 { crate::allfather::NEARER } else { 0.0 };
            (root + Vec3::Z * nearer, crate::allfather::TINT)
        }
        _ => (root, base_tint),
    };
    // The gem hovers just above the sprite's HEAD — `ArtSpan::head_y`, not `h`, because a
    // billboard's quad runs a quarter of its own height past the art at each end. At `h` the
    // marker over a boss floated a whole creature above the creature.
    let marker_y = span.head_y(h) + 0.35;
    let mut root_cmds = commands.spawn((
        // Enemies never carry a `class:` status, and never swap sprite sets
        // mid-fight — this stays empty so the set-plus-class diff in
        // `sync_battle_actors` never mistakes an unrelated status change on the
        // SAME enemy for a reason to respawn the whole arena.
        BattleActor { id: c.id.clone(), class: String::new(), dying: false },
        if boss_key == Some(meld_proto::bosses::HIDDEN) { Reach(crate::allfather::HEAD * h) } else { Reach::of(span, h) },
        Transform::from_translation(root),
        Visibility::default(),
    ));
    let elite = elite.filter(|_| creature_frames.is_some());
    if let Some(frames) = boss_frames.or(summoned.map(|s| s.0)).or(creature_frames).as_ref() {
        // Animated boss/creature actor: same CharSprite pattern spawn_hero_actor uses,
        // driven by the same generic `hd2d::animate_chars` system.
        let mut made_of = hd2d::sprite_material(base_tint, frames.idle[0].clone());
        if ghost {
            made_of.alpha_mode = AlphaMode::Blend;
        }
        let mat = mats.add(made_of);
        let mut sprite = CharSprite::new(frames.clone(), mat.clone(), root);
        sprite.facing = facing;
        // The little ones walk a road of their own, and look where it goes.
        sprite.locked = (!crate::allfather::is_little(c)).then_some(facing);
        root_cmds.insert(sprite);
        root_cmds.with_children(|p| {
            let mut body = p.spawn((
                SpriteQuad {
                    id: c.id.clone(),
                    mat: mat.clone(),
                    base: base_tint,
                    forward,
                },
                Mesh3d(wa.sprite_quad.clone()),
                MeshMaterial3d(mat),
                // ⚠️ **GROUNDED THROUGH THE ONE RULE, because `h * 0.5` is not it.** A
                // character billboard draws the WHOLE canvas and the art fills the middle
                // ~50% of it — measured 24.8% of transparent padding below the feet — so
                // centring the quad on half its own height leaves the animal that padding
                // clear of the ground. At h=2.5 that is 0.64 world units of daylight under
                // a boar standing next to its own contact shadow.
                //
                // `ArtSpan::centre` is the same rule the OVERWORLD already came to, and
                // its own note records this exact report — "the piggy is flying through the
                // air" — for creatures out in the world. The battle arena simply never came
                // through it: heroes escape because `place_billboards` rewrites
                // `HeroBillboard`'s y from `Look::sprite_y` every frame, and a creature
                // carries no such marker, so it keeps whatever it was spawned with. One
                // rule, two call sites, and the second one was wrong — the same shape as
                // the wall-collision line and the O(n^2) damage pass before it.
                Transform::from_xyz(0.0, span.centre(h), 0.0)
                    .with_scale(Vec3::splat(h / hd2d::SPRITE_QUAD_HEIGHT)),
                span,
                hd2d::Billboard,
            ));
            if let Some(elite) = elite {
                body.insert(elite);
            }
            if ghost {
                body.insert(bevy::light::NotShadowCaster);
            }
            let burns = frames.glow.filter(|_| elite.is_none());
            if let Some(light) = crate::living_light::body_light(burns, crate::living_light::phase_of(&c.id), h * 0.5) {
                p.spawn(light);
            }
            p.spawn((
                Mesh3d(wa.shadow_mesh.clone()),
                MeshMaterial3d(wa.shadow_mat.clone()),
                hd2d::ContactShadow,
                Transform::from_xyz(0.0, 0.02, 0.0)
                    .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2))
                    .with_scale(Vec3::new(h * 0.42, h * 0.23, 1.0)),
            ));
            // …and its health, on the ground it is standing on. A creature is never MINE, so
            // its ring always wears the foe colour.
            crate::battle_rings::spawn_ring(
                p,
                wa.ring_liquid_mesh.clone(),
                rings,
                digits,
                c,
                crate::battle_rings::ring_color(c, false),
            );
            // Nothing in the engine gives a creature a resource today, so this spawns for
            // none of them — but asking is the same three lines as assuming, and assuming is
            // the hand-written list `resource_of` exists to avoid, one level down.
            if let Some(res) = crate::battle_rings::resource_of(c) {
                crate::battle_rings::spawn_resource_ring(
                    p,
                    wa.ring_resource_mesh.clone(),
                    banked,
                    &c.id,
                    &res,
                );
            }
            // ⚠️ A BOSS LIGHTS ITS OWN GROUND. The party carried every light in the arena,
            // so the far rank was lit only by whatever spilled across it and a named boss
            // arrived as a silhouette — the one creature the whole walk out is pointed at,
            // and you could not see it. A leader gets a dimmer one: it is the pack's
            // elite, and the fight should read at a glance as "that one is in charge".
            //
            // ⚠️ It keys off `boss:` and `pack:leader` because those are the only "this one
            // is special" markers that REACH the battle view. `encounter_class`
            // (elite/gatekeeper) never crosses the wire into a fight, so a true elite that
            // is not leading a pack goes unlit until the server sends it.
            if let Some(strength) = creature_lamp_strength(&c.statuses) {
                p.spawn((
                    NightLamp { strength },
                    PointLight {
                        // Cold and hostile, against the party's warm lanterns, so the two
                        // sides of the arena never read as the same light.
                        color: elite.map_or(Color::srgb(0.75, 0.55, 1.0), |e| e.light()),
                        intensity: 0.0,
                        range: LAMP_REACH * 0.6,
                        radius: LAMP_RADIUS,
                        shadow_maps_enabled: false,
                        ..default()
                    },
                    // ⚠️ CLEAR OF ITS OWN BILLBOARD. At `h * 0.6` this sat barely 0.2 units
                    // from the quad's centre, and a point light that close to a plane blows
                    // it out: the boss lit ITSELF to a near-white silhouette and lost the
                    // art it was promoted to show. The party's lamps hang ~2 units above
                    // their own quads, which is why they light the room and not themselves;
                    // this hangs the same distance over the creature's head.
                    Transform::from_xyz(0.0, h + 1.0, 0.0),
                ));
            }
            spawn_target_orb(p, wa, mats, &c.id, marker_y);
        });
        return;
    }
    // Plain creature: exactly the billboard the overworld uses, resolved by the
    // normalized kind (strips any champion affix like "Swift ") so a mob keeps
    // its sprite crossing from the overworld into the fight.
    let tex = creature_sprite(wa, &c.name);
    let mat = mats.add(hd2d::sprite_material(base_tint, tex));
    root_cmds.with_children(|p| {
        p.spawn((
            SpriteQuad {
                id: c.id.clone(),
                mat: mat.clone(),
                base: base_tint,
                forward,
            },
            Mesh3d(wa.sprite_quad.clone()),
            MeshMaterial3d(mat),
            // Grounded through the one rule, exactly as the animated path above — this is
            // the generic single-png fallback and it floated the same 24.8% of its own
            // height. Two copies of the same wrong arithmetic inside ONE function is the
            // clearest possible argument for the shared helper.
            Transform::from_xyz(0.0, hd2d::grounded_sprite_y(h / hd2d::SPRITE_QUAD_HEIGHT), 0.0)
                .with_scale(Vec3::splat(h / hd2d::SPRITE_QUAD_HEIGHT)),
            hd2d::Billboard,
        ));
        p.spawn((
            Mesh3d(wa.shadow_mesh.clone()),
            MeshMaterial3d(wa.shadow_mat.clone()),
            hd2d::ContactShadow,
            Transform::from_xyz(0.0, 0.02, 0.0)
                .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2))
                .with_scale(Vec3::new(h * 0.42, h * 0.23, 1.0)),
        ));
        // Target marker — a camera-facing selection diamond sprite, hidden until
        // this enemy is the picked target (bobbed by `highlight_target`).
        spawn_target_orb(p, wa, mats, &c.id, marker_y);
    });
}

/// A fallen creature keeps no place in the line: a boss that calls bodies again and again would
/// be pushed off the screen by the ones already broken.
pub(crate) fn in_the_arena(c: &CombatantView, dissolving: &HashSet<&str>) -> bool {
    c.is_player || c.hp > 0 || dissolving.contains(c.id.as_str())
}

/// How far behind its place a hero who joins a fight under way sets off from, or a wolf that was called.
const RUNS_IN_FROM: f32 = 5.0;

/// Reconcile the 3D battle arena with `BattleData`. Your party lines up on the near
/// (south) edge facing in, Octopath-style backs; each **other player's** joined
/// party takes its own edge (north/west/east) so co-op lineups ring the field
/// instead of stacking. Enemies knot in the centre and **shrink when surrounded**,
/// reading as outnumbered. The HP/ATB/command UI frames it.
pub(crate) fn sync_battle_actors(
    mut commands: Commands,
    battle: Res<BattleData>,
    wa: Option<Res<WorldAssets>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut rings: ResMut<Assets<crate::battle_rings::FeetRing>>,
    mut banked: ResMut<Assets<crate::battle_rings::ResourceRing>>,
    digits: Option<Res<crate::ring_digits::DigitAtlas>>,
    (mut bcam, mut stood): (ResMut<BattleCam>, ResMut<crate::arena_turn::Stood>),
    q: Query<(Entity, &BattleActor, &Transform)>,
) {
    let Some(wa) = wa else { return };
    // ⚠️ **AN ACTOR'S PLACE DEPENDS ON HOW MANY THERE ARE, so patching newcomers in around
    // the ones already standing lays out a party that never existed.** Every x below is
    // centred on its own line's COUNT (`i - (n-1)/2`), and the roster arrives over several
    // frames — `battle.started`, then `CombatantsJoined`, then a called-in reinforcement.
    // Skipping an actor that already exists therefore freezes it at the position it was
    // given when the line was shorter: with two heroes the first sits where the middle of a
    // one-hero party was, and the pose — which is chosen by which SIDE of centre the body
    // stands on — can come out mirrored for the same hero from one fight to the next.
    //
    // The roster changes rarely and the arena is a dozen entities, so rebuild the whole
    // thing when the SET changes and do nothing at all when it has not.
    //
    // ⚠️ THE CLASS RIDES ALONG IN THE SAME DIFF, not just the id. An id set alone
    // says "who is here", never "what they last spawned as" — so a hero whose
    // `class:` wire status is corrected after this same id was already on the
    // field (any snapshot that could hand back a changed class for an id already
    // rendered) would keep its stale, wrong-class sprite forever: the set the old
    // check compared never moved. Reported as "the Hunter sometimes shows as the
    // Explorer". Folding class into the same set closes that gap without a
    // second, separately-maintained check that could itself drift out of sync.
    // Empty (not "explorer") when absent — matching the raw value stored on
    // `BattleActor::class` at spawn (see `spawn_hero_actor`/`spawn_enemy_actor`),
    // never the render-time fallback, so an enemy (no `class:` status, ever)
    // reads as equal here instead of "changing" on every single frame.
    fn class_of(c: &CombatantView) -> &str {
        c.statuses.iter().find_map(|s| s.strip_prefix("class:")).unwrap_or("")
    }
    // **A FELLED BODY LEAVES THE ARENA, AND IT TAKES A MOMENT DOING IT.** The set used to
    // be every combatant whatever its HP, so a creature you killed stayed standing for the
    // rest of the fight — the death burst played over a corpse that never left. Dropping
    // the dead outright is the other failure: the body would pop out of existence on the
    // frame it fell, which is the thing the burst exists to stop.
    //
    // So the roster is every hero, the living creatures and whatever is still dissolving, and `deaths::mark_dying`
    // (which runs before this) is what puts a fallen body in the second group. The two halves agree
    // by construction: while a body dissolves both sets hold it, and the frame its actor is
    // despawned both sets lose it.
    let dissolving: HashSet<&str> =
        q.iter().filter(|(_, a, _)| a.dying).map(|(_, a, _)| a.id.as_str()).collect();
    let live: HashSet<(&str, &str)> = battle
        .combatants
        .iter()
        .filter(|c| in_the_arena(c, &dissolving) || growing_back(&battle, c))
        .map(|c| (c.id.as_str(), class_of(c)))
        .collect();
    let have: HashSet<(&str, &str)> =
        q.iter().map(|(_, a, _)| (a.id.as_str(), a.class.as_str())).collect();
    let foes_left = battle.combatants.iter().any(|c| !c.is_player && c.hp > 0);
    let caught = if foes_left { surrounded(&battle) } else { bcam.caught };
    if live == have && (caught == bcam.caught || !dissolving.is_empty()) {
        return;
    }
    let standing = || battle.combatants.iter().filter(|c| !c.is_player && c.hp > 0).map(front_of);
    if bcam.caught && !caught {
        bcam.turn.face_side(standing().min().map_or(2, side_of));
    }
    bcam.caught = caught;
    let turn = bcam.turn;
    let on_a_road = |id: &str| battle.view(id).is_some_and(|c| crate::allfather::is_little(c) || crate::dining::is_dish(c));
    stood.0 = q.iter().filter(|(_, a, _)| !on_a_road(&a.id)).map(|(_, a, t)| (a.id.clone(), t.translation)).collect();
    for (ent, ..) in &q {
        commands.entity(ent).despawn();
    }
    // Split combatants: my heroes, each ally player's heroes (grouped by owner,
    // first-seen order), and the enemies.
    let mut mine: Vec<&CombatantView> = Vec::new();
    let mut ally_order: Vec<String> = Vec::new();
    let mut allies: HashMap<String, Vec<&CombatantView>> = HashMap::new();
    let mut enemies: Vec<&CombatantView> = Vec::new();
    let mut little: Vec<&CombatantView> = Vec::new();
    for c in battle.combatants.iter().filter(|c| in_the_arena(c, &dissolving) || growing_back(&battle, c)) {
        if crate::allfather::is_little(c) || crate::dining::is_dish(c) {
            little.push(c);
        } else if !c.is_player {
            enemies.push(c);
        } else if battle.ours(&c.id) {
            mine.push(c);
        } else {
            let owner = c.player_id.clone().unwrap_or_else(|| c.id.clone());
            if !allies.contains_key(&owner) {
                ally_order.push(owner.clone());
            }
            allies.entry(owner).or_default().push(c);
        }
    }
    let stage = stage_of(&battle, caught);

    // My party fans across the foreground so ALL FOUR read clearly (not two hidden
    // behind two): laid out in party order along a shallow arc facing north, with
    // row:back casters set a little deeper + rendered as head→torso BUSTS so they
    // sit visually behind the front line without their legs cluttering. Shrinking
    // the enemies (below) frees the centre this needs.
    let is_back = |c: &&CombatantView| c.statuses.iter().any(|s| s == "row:back");
    let n = mine.len().max(1) as f32;
    for (i, c) in mine.iter().enumerate() {
        let back = is_back(c);
        // Even spread across x; a small depth offset (and bust crop) sets the rows.
        // Enemies are to the north (−z); the camera is to the south (+z). So the
        // FRONT line belongs at the smaller z (nearer the foe, up-screen) and the
        // protected BACK row at the larger z (nearer the camera, in the foreground)
        // — matching the combat semantics (back row is targeted less / takes less).
        // The up-screen row is the one cropped to a bust so it tucks behind cleanly.
        let x = (i as f32 - (n - 1.0) * 0.5) * 2.7;
        let z = stage.south + if back { stage.behind } else { 0.0 };
        if !stood.0.is_empty() && !stood.0.contains_key(&c.id) {
            stood.0.insert(c.id.clone(), turn.place(Vec3::new(x, 0.0, z + RUNS_IN_FROM)));
        }
        // The server counts every other pack as behind them (`behind_damage_mult`).
        let facing = if caught { toward_side(standing().min().map_or(2, side_of)) } else { Vec2::NEG_Y };
        let (root, facing) = turn.seat((Vec3::new(x, 0.0, z), facing));
        // Full sprites for everyone: the head→torso "bust" crop dropped the legs +
        // shadow, so cropped heroes read as floating torsos ("hovering"). Render
        // the whole body grounded instead.
        spawn_hero_actor(&mut commands, &wa, &mut mats, &mut rings, &mut banked, digits.as_deref(), &battle, c, root, facing, false);
    }
    // Allies fill the remaining edges; a rare 4th+ party reuses the north edge.
    let edges = [PartyEdge::North, PartyEdge::West, PartyEdge::East];
    for (gi, owner) in ally_order.iter().enumerate() {
        let edge = edges[gi.min(edges.len() - 1)];
        let heroes = &allies[owner];
        for (i, c) in heroes.iter().enumerate() {
            let (root, facing) = turn.seat(edge.slot(i, heroes.len(), &stage));
            spawn_hero_actor(&mut commands, &wa, &mut mats, &mut rings, &mut banked, digits.as_deref(), &battle, c, root, facing, false);
        }
    }
    // Enemies cluster in the centre; a solo fight keeps the classic far-line framing,
    // a surrounded one pulls them in tight and shrinks them. Kept modest so they read
    // as foes without dwarfing the party (they used to tower over the heroes).
    // TWO RANKS, from the server's own `row:back` — the same flag the party strip reads
    // for heroes. Laid out as ranks rather than one line for the reason every game that
    // fields packs this size does it: five abreast already spans the screen, and ten in a
    // row would put half the encounter off both edges at a size the world now spawns.
    for c in &enemies {
        let out_of = c.statuses.iter().find_map(|s| s.strip_prefix(meld_proto::statuses::OFF_TOKEN));
        let new = !stood.0.contains_key(&c.id);
        if let Some((of, at)) = out_of.filter(|_| new).and_then(|id| Some((id, stood.0.get(id).copied()?))) {
            let halves = c.statuses.iter().any(|s| s.starts_with(meld_proto::statuses::HALVED_TOKEN));
            let aside = if halves { turn.place(Vec3::X * crate::growing::APART) } else { Vec3::ZERO };
            stood.0.insert(of.to_string(), at - aside);
            stood.0.insert(c.id.clone(), at + aside);
        }
    }
    let mut called: Vec<(String, Vec3)> = Vec::new();
    let joins: HashSet<&str> = enemies
        .iter()
        .filter(|c| !stood.0.contains_key(&c.id) && c.statuses.iter().any(|s| s.starts_with(meld_proto::statuses::CALLED_TOKEN)))
        .map(|c| c.id.as_str())
        .collect();
    let mut runs_in = |c: &CombatantView, seat: Vec3| {
        if joins.contains(c.id.as_str()) {
            called.push((c.id.clone(), seat + seat.try_normalize().unwrap_or(Vec3::NEG_Z) * RUNS_IN_FROM));
        }
    };
    let behind = crate::burial::behind_their_ghosts(&mut enemies);
    let rear: Vec<bool> =
        enemies.iter().map(|c| c.statuses.iter().any(|s| s == "row:back")).collect();
    let (front_n, back_n) =
        (rear.iter().filter(|b| !**b).count(), rear.iter().filter(|b| **b).count());
    let (h, gap) = (stage.foe, stage.gap);
    // In places of their own ([`crate::allfather::walk_them_home`], [`crate::dining::set_the_table`]), so they push nobody along.
    for c in little {
        let at = turn.seat((Vec3::new(0.0, 0.0, stage.middle), Vec2::new(0.0, 1.0)));
        spawn_enemy_actor(&mut commands, &wa, &mut mats, &mut rings, &mut banked, digits.as_deref(), c, at, h);
    }
    if caught {
        for (i, c) in enemies.iter().enumerate() {
            let side = side_of(front_of(c));
            let rank = |j: &usize| rear[*j] == rear[i] && side_of(front_of(enemies[*j])) == side;
            let (n, at) = ((0..enemies.len()).filter(rank).count(), (0..i).filter(rank).count());
            let seat = turn.seat(seat_round(side, rear[i], at, n));
            runs_in(c, seat.0);
            spawn_enemy_actor(&mut commands, &wa, &mut mats, &mut rings, &mut banked, digits.as_deref(), c, seat, h);
            if let Some(stone) = behind.get(&c.id) {
                let at = (seat.0 + turn.place(crate::burial::BEHIND), seat.1);
                spawn_enemy_actor(&mut commands, &wa, &mut mats, &mut rings, &mut banked, digits.as_deref(), stone, at, h);
            }
        }
        stood.0.extend(called);
        return;
    }
    let deep = gap * 0.9;
    let cz = stage.middle + if stage.centred && back_n > 0 { deep * 0.5 } else { 0.0 };
    let (mut fi, mut bi) = (0usize, 0usize);
    for (i, c) in enemies.iter().enumerate() {
        // The back rank sits deeper and is inset half a gap, so it reads as *behind* the
        // front rather than as a second unrelated line.
        let (n, idx, z_off, inset) = if rear[i] {
            bi += 1;
            (back_n, bi - 1, -deep, 0.5)
        } else {
            fi += 1;
            (front_n, fi - 1, 0.0, 0.0)
        };
        let x = (idx as f32 - (n.max(1) as f32 - 1.0) * 0.5 + inset) * gap;
        let seat = turn.seat((Vec3::new(x, 0.0, cz + z_off), Vec2::new(0.0, 1.0)));
        runs_in(c, seat.0);
        spawn_enemy_actor(&mut commands, &wa, &mut mats, &mut rings, &mut banked, digits.as_deref(), c, seat, h);
        if let Some(stone) = behind.get(&c.id) {
            let at = (seat.0 + turn.place(crate::burial::BEHIND), seat.1);
            spawn_enemy_actor(&mut commands, &wa, &mut mats, &mut rings, &mut banked, digits.as_deref(), stone, at, h);
        }
    }
    stood.0.extend(called);
}

/// **WHAT COLOUR AN ORDER IS.** Red strikes, blue is a manifestation or a martial skill,
/// green mends — the same five-colour language the command wheel's wedges wear
/// ([`crate::battle_radial`]'s `INTENT_*`), so the menu teaches it and the arena speaks it.
/// A player who has learned that ATTACK is red has already learned what a red orb over a
/// creature means; nothing has to be explained twice.
pub(crate) fn intent_hue(kind: QueuedKind) -> Color {
    use crate::battle_radial::{INTENT_MEND, INTENT_SKILL, INTENT_STRIKE};
    match kind {
        QueuedKind::Attack => INTENT_STRIKE,
        // An ITEM is always poured into somebody, so it is care whatever it does.
        QueuedKind::Item(_) => INTENT_MEND,
        // Everything else takes its colour from WHO it is aimed at rather than from what it
        // is called: a skill pointed at an ally is care, the identical row pointed at a
        // creature is not. Asking `order_side` is also what keeps this from becoming the
        // hand-written list of ability keys this repo has twice had to delete.
        other => match order_side(other) {
            Some(Side::Ally) => INTENT_MEND,
            _ => INTENT_SKILL,
        },
    }
}

/// Every body an order in flight may legally land on, as arena ids. Empty when nothing is
/// being aimed — which is what hides every orb.
///
/// ⚠️ **IT READS THE PICKER'S OWN ROWS, NOT A FRESH FILTER.** `begin_order` already resolved
/// which side an order takes and which bodies are alive on it; deriving that a second time
/// here is the two-copies-of-one-rule trap, and the copies would differ the moment an order
/// gained a targeting rule (reach, a rank, a phased Rift Knight) that only one of them knew.
pub(crate) fn target_candidates(menu: &BattleMenu) -> Vec<String> {
    if menu.level != MenuLevel::Target {
        return Vec::new();
    }
    menu.rows.iter().map(|(_, v)| v.clone()).collect()
}

/// Which body carries the bright orb this frame: the picker's cursor while an order is being
/// aimed (so the keys move the orb, and the orb IS the picker), otherwise the sticky
/// tap-selected enemy. `None` if that body is gone or dead.
pub(crate) fn highlight_focus(battle: &BattleData, menu: &BattleMenu, target: &BattleTarget) -> Option<String> {
    // ⚠️ **NOT `!c.is_player` ANY MORE.** This filtered to creatures, which was invisible
    // while only creatures had an orb and became a bug the moment heroes got one: aiming a
    // heal put the cursor on an ally and then refused to mark it, so the mender's half of the
    // menu had a picker with nothing lit in it. The picker's rows already carry the side.
    let living = |id: &str| {
        let raising = menu.level == MenuLevel::Target && menu.pending.as_ref().is_some_and(|(_, k)| raises(*k));
        battle.combatants.iter().any(|c| c.id == id && (c.hp > 0 || raising && is_fallen(c)))
    };
    let id = if menu.level == MenuLevel::Target {
        menu.rows.get(menu.cursor).map(|(_, v)| v.clone())
    } else {
        target.selected.clone()
    };
    id.filter(|id| living(id))
}

/// **AIMING HAPPENS IN THE ARENA.** Light an orb over every body the order in flight can
/// legally land on, in that order's own colour, and burn the one under the cursor brightest —
/// so choosing a target is done by looking at the fight rather than at a list of names beside
/// it. Every other orb is dark.
///
/// ⚠️ **THIS REPLACED A MENU, WHICH IS THE POINT.** The Target page was a column of
/// `Bog Stinger  31/48` rows, and every one of those facts is already drawn on the body it
/// belongs to — the name under its own ring, the numbers inside it. The list was a second,
/// worse copy of the arena, printed over the arena.
pub(crate) fn highlight_target(
    time: Res<Time>,
    battle: Res<BattleData>,
    menu: Res<BattleMenu>,
    mut target: ResMut<BattleTarget>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    cam: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    bodies: Query<(&BattleActor, &GlobalTransform)>,
    mut orbs: Query<(
        &TargetDiamond,
        &mut Transform,
        &mut Visibility,
        &MeshMaterial3d<StandardMaterial>,
        &mut PointLight,
    )>,
) {
    let bar = crate::turn_order::bar_bottom(&battle);
    // Drop a stale sticky pick (its enemy died / the battle moved on).
    if let Some(sel) = target.selected.clone() {
        if !battle
            .combatants
            .iter()
            .any(|c| c.id == sel && !c.is_player && c.hp > 0)
        {
            target.selected = None;
        }
    }
    let focus = highlight_focus(&battle, &menu, &target);
    let candidates = target_candidates(&menu);
    // The colour of whatever is being aimed. With nothing pending — the sticky tap-selection,
    // which is a hero saying "that one" before choosing a verb — the orb is a plain strike:
    // tapping a creature is how a martial hero opens, and red is what that becomes.
    let hue = menu
        .pending
        .as_ref()
        .map(|(_, kind)| intent_hue(*kind))
        .unwrap_or(crate::battle_radial::INTENT_STRIKE);
    let lin = hue.to_linear();

    let t = time.elapsed_secs();
    // A slow, gentle bob (≈0.4 Hz) and an unhurried spin.
    let bob = 0.22 * (t * 2.4).sin();
    let spin = Quat::from_rotation_y(t * 1.1);
    // ⚠️ **THE PULSE IS QUANTISED, because writing a material re-uploads its bind group.**
    // A continuous breath on a handful of orbs is a handful of GPU uploads every frame for a
    // change no eye can resolve; eight steps a cycle reads identically and lands a few writes
    // a second (`UI REDRAWS ON CHANGE`, one rule over).
    let breath = ((0.72 + 0.28 * (t * 3.2).sin()) * 8.0).round() / 8.0;

    for (d, mut tf, mut vis, mh, mut light) in &mut orbs {
        let on = focus.as_deref() == Some(d.id.as_str());
        let candidate = !on && candidates.iter().any(|c| c == &d.id);
        *vis = if on || candidate { Visibility::Visible } else { Visibility::Hidden };
        if !(on || candidate) {
            continue;
        }
        let body = bodies.iter().find(|(b, _)| b.id == d.id);
        let (hero, at) = (body.is_some_and(|(b, _)| !b.class.is_empty()), body.map(|(_, gt)| gt.translation()));
        let (hang, forward, near) = cam.single().ok().zip(at).map_or((d.base_y, 0.0, Vec3::Z), |((cam, cam_tf), at)| {
            let (hang, forward) = hang_below(d.base_y, |y| {
                cam.world_to_viewport(cam_tf, at + Vec3::Y * y).is_ok_and(|p| p.y > bar + GEM_ROOM)
            });
            (hang, forward, cam_tf.back().with_y(0.0).normalize_or(Vec3::Z))
        });
        (tf.translation.x, tf.translation.z) = (near.x * forward, near.z * forward);
        // The cursor's orb bobs, spins and sits full size; the others hold still and small, so
        // "these are your options" and "this is the one" are two states and not two brightnesses.
        if on {
            tf.translation.y = hang + bob;
            tf.rotation = spin;
            // Smaller where it would hide a face.
            tf.scale = Vec3::splat(if hero || forward > 0.0 { 0.65 } else { 1.0 });
        } else {
            tf.translation.y = hang;
            tf.rotation = Quat::IDENTITY;
            tf.scale = Vec3::splat(0.45);
        }
        // ⚠️ **ONE OF THEM IS THE CHOICE; THE REST ARE ONLY LEGAL.** A dim gem beside a bright
        // one at similar size reads as "two diamonds going at once" rather than as a cursor
        // among options, which is how the first cut came back. The gap is wide on BOTH axes —
        // under half the size and about a sixth of the light — so the answer is instant.
        let gain = if on { breath } else { 0.16 };
        let want = LinearRgba::rgb(lin.red * gain, lin.green * gain, lin.blue * gain);
        // Read before write: `get_mut` alone flags the material modified and re-uploads it
        // every frame whether or not the glow moved.
        if mats.get(&mh.0).is_some_and(|m| m.emissive != want) {
            if let Some(mut m) = mats.get_mut(&mh.0) {
                m.emissive = want;
                m.base_color = hue;
            }
        }
        // ⚠️ **AND IT THROWS ITS OWN COLOUR ON THE GROUND.** The marker used to light in a warm
        // lantern white, so the one body your order was aimed at was lit no differently from
        // the rank beside it. The light is the order's colour now — the ground under a creature
        // you are about to hit goes red, under an ally you are about to mend goes green — and
        // it is intensity the system owns outright rather than a `NightLamp`, or the whole
        // readout would go out in daylight.
        // Sized against the lamps the party already carries (`LAMP_STRENGTH`), because that
        // is the amount of light this arena is built around — a marker that lights the ground
        // less than a hero's lantern does is a marker nobody sees it throw.
        let intensity = if on { LAMP_STRENGTH * 1.7 * breath } else { LAMP_STRENGTH * 0.28 };
        if light.color != hue {
            light.color = hue;
        }
        if (light.intensity - intensity).abs() > 1.0 {
            light.intensity = intensity;
        }
    }
}

/// Pixels a gem takes up below the point it hangs from the turn bar by.
const GEM_ROOM: f32 = 46.0;

/// How high a gem hangs, and how far in front of its body: over the head, or before the body and
/// clear of the face when the turn bar is in the way.
fn hang_below(over_head: f32, clear: impl Fn(f32) -> bool) -> (f32, f32) {
    let mut y = if clear(over_head) { over_head } else { (over_head * 0.5).max(1.2) };
    while y > 1.2 && !clear(y) {
        y -= 0.15;
    }
    (y, if y < over_head { 0.7 } else { 0.0 })
}

/// Show the active-turn arrow over whichever hero `battle.active` names — the
/// one the command menu is giving orders to — and hide it over every other
/// hero. Mirrors [`highlight_target`]'s pick-one-hide-the-rest shape, minus the
/// spin.
pub(crate) fn highlight_active_turn(
    time: Res<Time>,
    battle: Res<BattleData>,
    report: Res<LootReport>,
    mut arrows: Query<(&ActiveTurnArrow, &mut Transform, &mut Visibility)>,
) {
    // The fight is over the instant its tally (chits/XP/loot) is up, even
    // though `battle.active` still names whoever was on the clock when the
    // last blow landed — the command menu is gone by then, so an arrow still
    // pointing at a hero reads as a leftover, not as "your turn".
    let active = if report.active { None } else { battle.active.as_deref() };
    // A slightly quicker bob than the target diamond's, and the arrow's own
    // rotation is left alone — flipping it stays the spawn-time constant, only
    // its height animates.
    let bob = 0.15 * (time.elapsed_secs() * 3.0).sin();
    for (a, mut tf, mut vis) in &mut arrows {
        let on = active == Some(a.id.as_str());
        *vis = if on { Visibility::Visible } else { Visibility::Hidden };
        if on {
            tf.translation.y = a.base_y + bob;
        }
    }
}

/// Hand any just-resolved action clip (queued on `HitFx::act_clip` from
/// `battle.action_resolved`) to the striking hero's `CharSprite`, which plays it once
/// over walk/idle (see `hd2d::animate_chars`). Consumes the queue so each clip fires a
/// single time. The clip swaps the sprite's `base_color_texture`; the lunge/flash in
/// [`animate_battle_actors`] touches `base_color`/`emissive`, so the two compose.
/// **THE LAMP EVERY BATTLE HERO CARRIES AT NIGHT.** Was the Explorer's alone — see the
/// spawn site in `spawn_battle_actor` for why it is everyone's now.
pub(crate) const LAMP_STRENGTH: f32 = 140_000.0;
/// The Explorer's old 34.0 reach, widened by a third: far enough to light the enemy row
/// from the party's side of the arena.
pub(crate) const LAMP_REACH: f32 = 34.0 * crate::overworld::LAMP_REACH_MULT;
/// Source SIZE, not distance — it softens the falloff, and is deliberately unchanged.
pub(crate) const LAMP_RADIUS: f32 = 0.6;
/// How high the carried lamp hangs. Above head height on purpose — see the spawn site.
const LAMP_HEIGHT: f32 = 2.7;

/// What a creature's own light is worth, or `None` for the rank and file.
///
/// Brightness IS the pecking order: a named boss burns hardest, then a gatekeeper, then an
/// elite, then a pack leader — which is the elite of its own group and no more. Every one
/// stays under the party's `LAMP_STRENGTH`, so the arena reads as the party's lanterns
/// pushing INTO the dark rather than as a lit room.
///
/// ⚠️ `enc:elite` / `enc:gatekeeper` did not exist until standing was put on the wire:
/// `Battle::encounter_class` classes the whole encounter and cannot say WHICH creature is
/// the champion, so before that an elite not leading a pack was indistinguishable from a
/// footsoldier here and went unlit.
fn creature_lamp_strength(statuses: &[String]) -> Option<f32> {
    let has = |t: &str| statuses.iter().any(|s| s == t);
    if statuses.iter().any(|s| s.starts_with("boss:")) {
        Some(LAMP_STRENGTH * 0.55)
    } else if has("enc:gatekeeper") {
        Some(LAMP_STRENGTH * 0.45)
    } else if has("enc:elite") {
        Some(LAMP_STRENGTH * 0.3)
    } else if has("pack:leader") {
        Some(LAMP_STRENGTH * 0.2)
    } else {
        None
    }
}

/// The clip every class has: its basic battle attack.
const GENERIC_STRIKE: &str = "attack";

/// The clip a resolved `skill` asks for: what the server says was cast, else what this client
/// last fired (a reinforced Focus is not named on the wire).
pub(crate) fn action_clip<'a>(cast: Option<&'a str>, fired: Option<&'a str>) -> &'a str {
    cast.or(fired.map(|f| f.split_once(':').map_or(f, |(_, focus)| focus))).unwrap_or(GENERIC_STRIKE)
}

/// Is this ability a blow aimed at the enemy — i.e. would a generic attack animation read
/// as the truth? A heal, a ward or a self-buff would not, and gets no stand-in.
fn swings_at_a_foe(skill: &str) -> bool {
    matches!(
        meld_proto::skills::target_of(skill),
        meld_proto::skills::Target::Enemy | meld_proto::skills::Target::AllEnemies
    )
}

/// A Psyker swings for any spell because its held Foci strike on every turn; nobody else may
/// slash the air to hand out a Barrier.
fn clip_for(asked: &str, has: impl Fn(&str) -> bool) -> Option<&str> {
    if let Some(clip) = crate::boss_moves::clip_of(asked).filter(|c| has(c)) {
        return Some(clip);
    }
    let def = meld_proto::skills::skill;
    let parent = |k: &&str| def(k).and_then(|d| d.requires.or(d.upgrades));
    if let Some(own) = std::iter::successors(Some(asked), parent).find(|k| has(k)) {
        return Some(own);
    }
    let class = def(asked).map(|d| d.class);
    if swings_at_a_foe(asked) || class == Some("psyker") {
        return has(GENERIC_STRIKE).then_some(GENERIC_STRIKE);
    }
    meld_proto::skills::SKILLS
        .iter()
        .filter(|s| Some(s.class) == class && !swings_at_a_foe(s.key) && has(s.key))
        .min_by_key(|s| s.unlock)
        .map(|s| s.key)
}

pub(crate) fn drive_battle_action_clips(
    mut hitfx: ResMut<HitFx>,
    feel: Res<BattleFeel>,
    mut q: Query<(&BattleActor, &mut hd2d::CharSprite)>,
) {
    if hitfx.act_clip.is_empty() {
        return;
    }
    // ⚠️ **ONLY THE CLIPS ACTUALLY HANDED TO A SPRITE ARE SPENT.** Clearing the whole map
    // drops the clip of any actor whose entity is not in the query yet — `sync_battle_actors`
    // spawns through `Commands`, so an actor is one frame behind the message that first
    // names it, and a hero joining mid-fight is several. That reads as the hero taking its
    // turn without an animation while its damage lands like everyone else's.
    let mut played: Vec<String> = Vec::new();
    for (ba, mut cs) in &mut q {
        let early = hitfx.moving.get(&ba.id).zip(hitfx.acts.get(&ba.id));
        let early = early.is_some_and(|(step, age)| *age < footwork::strikes_at(*step) * footwork::secs(*step, feel.blink));
        if let Some(clip) = hitfx.act_clip.get(&ba.id).filter(|_| !early) {
            played.push(ba.id.clone());
            if let Some(play) = clip_for(clip, |c| cs.frames.clips.contains_key(c)) {
                cs.action = Some((play.to_string(), 0.0));
            }
        }
    }
    hitfx.act_clip.retain(|actor, _| !played.contains(actor));
}

/// Turn the hero currently AWAITING your command to face the camera (look at you);
/// every other combatant keeps its fighting stance facing the foes. "Awaiting a
/// command" = its ATB gauge is full (`ready`) AND it's the hero the command window is
/// addressing (`active`) — so the moment you issue an order it turns back and acts.
/// Facing is untouched, so the lunge-toward-target motion still works. It also says how
/// each body stands.
pub(crate) fn drive_battle_facing(
    battle: Res<BattleData>,
    hitfx: Res<HitFx>,
    feel: Res<BattleFeel>,
    at: Query<(&BattleActor, &Transform)>,
    mut q: Query<(&BattleActor, &mut hd2d::CharSprite)>,
) {
    let runs = |id: &str| {
        let on = hitfx.moving.get(id).zip(hitfx.acts.get(id));
        on.is_some_and(|(step, age)| footwork::on_the_run(*step, age / footwork::secs(*step, feel.blink)))
    };
    let past = |id: &str| {
        let Some(step) = hitfx.moving.get(id) else { return false };
        let stands = |id: &str| at.iter().find(|(a, _)| a.id == id).map(|(_, tf)| tf.translation);
        let (Some(age), Some(from)) = (hitfx.acts.get(id), stands(id)) else { return false };
        let to: Vec<Vec3> = hitfx.act_target.get(id).into_iter().flatten().filter_map(|t| stands(t)).map(|t| t - from).collect();
        footwork::place(*step, age / footwork::secs(*step, feel.blink), &to, from).behind
    };
    for (ba, mut cs) in &mut q {
        let stance = match battle.view(&ba.id) {
            // A bent copy of each of his pictures reaches the screen a frame late, and he has dozens.
            Some(c) if crate::allfather::is_him(c) => Stance::Stand,
            Some(c) if growing_back(&battle, c) => Stance::Stand,
            Some(c) if c.hp <= 0 || is_fading(c) => Stance::Slump,
            Some(c) if c.statuses.iter().any(|s| s == meld_proto::trials::OPEN_TOKEN) => Stance::Slump,
            Some(c) if meld_proto::trials::open_on(&c.statuses) == Some(meld_proto::trials::Watch::Undying) => Stance::Slump,
            _ if hitfx.last_hurt(&ba.id) < feel.recoil_ttl => Stance::Flinch,
            _ => Stance::Stand,
        };
        if cs.stance != stance {
            cs.stance = stance;
        }
        if runs(&ba.id) {
            cs.still = 0.0;
        }
        let awaiting =
            past(&ba.id) || battle.active.as_deref() == Some(ba.id.as_str()) && battle.ready.contains(&ba.id);
        if cs.face_cam != awaiting {
            cs.face_cam = awaiting;
        }
    }
}

/// How far in a striking body has stepped, `age` seconds into its blow.
fn lunge_at(age: f32, twice: bool, feel: &BattleFeel) -> f32 {
    let step = |age: f32| {
        if (0.0..feel.lunge_ttl).contains(&age) {
            (std::f32::consts::PI * age / feel.lunge_ttl).sin() * feel.lunge_distance
        } else {
            0.0
        }
    };
    step(age).max(if twice { step(age - feel.other_hand) } else { 0.0 })
}

/// Give combat weight: struck sprites flash white + recoil (with a quick shake),
/// attackers lunge in and back, and a downed combatant grays out. Drives each sprite
/// *child* (leaving the actor root — and thus the walk-cycle logic + shadow — alone).
pub(crate) fn animate_battle_actors(
    battle: Res<BattleData>,
    hitfx: Res<HitFx>,
    feel: Res<BattleFeel>,
    (sky, dungeon): (Res<Sky>, Res<crate::world_render::DungeonSceneRes>),
    words: Res<crate::boss_words::BossWords>,
    time: Res<Time>,
    mut lit: Local<f32>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    // Where every combatant is standing, so a lunge can aim at the body it is hitting
    // rather than at the direction its own row happens to face. Disjoint from the sprite
    // query below: an actor ROOT carries `BattleActor`, its billboard child `SpriteQuad`.
    actors: Query<(&BattleActor, &Transform, Option<&CharSprite>), Without<SpriteQuad>>,
    mut q: Query<(Entity, &mut Transform, &SpriteQuad, Has<PlayerGlowSprite>)>,
    (mut cold, mut aloft): (Local<HashMap<Entity, (Vec3, f32)>>, Local<HashSet<Entity>>),
) {
    // Actor id → where it stands, resolved once rather than per sprite.
    let at: std::collections::HashMap<&str, Vec3> =
        actors.iter().map(|(a, tf, _)| (a.id.as_str(), tf.translation)).collect();
    let burns: std::collections::HashMap<&str, &crate::glow::Glow> =
        actors.iter().filter_map(|(a, _, c)| Some((a.id.as_str(), c?.frames.glow?))).collect();
    // The night glow is folded in HERE rather than left to `illuminate_players`, which
    // owns it everywhere else. Both systems wrote `emissive` on the same battle-hero
    // material with no ordering between them, so whichever the scheduler ran second that
    // frame decided whether the hero was lit — and the party flickered for the whole
    // fight. One field, one owner: `illuminate_players` now skips a `SpriteQuad`.
    //
    // ⚠️ AND IT IS THE PLAYER CHARACTERS' GLOW, NOT THE ARENA'S. A hero self-illuminates
    // because it CARRIES a lamp and a co-located point light cannot light the billboard it
    // sits inside; a creature carries nothing, so what lights it is the party's lamps —
    // chiefly the Explorer's, the one with the reach to cross the arena. Handing the same
    // glow to every `SpriteQuad` made every creature emit its own light instead: emissive
    // is added flat across a TEXTURED billboard, so at full dark the enemy row rendered as
    // solid white silhouettes and the Explorer's lantern read as a bug that erased the art.
    // Gated on [`PlayerGlowSprite`], which is exactly "is this a player character".
    let dark = crate::delve_walls::darkness(sky.day, &dungeon, feel.dungeon_dark);
    let song = words.moment().is_some_and(|m| m.kind == crate::boss_words::Kind::Song && m.over.is_none());
    let want = if words.speaker().is_some() { 1.0 } else { 0.0 };
    *lit += (want - *lit) * (1.0 - (-time.delta_secs() * 5.0).exp());
    for (quad, mut tf, s, player) in &mut q {
        let swells = battle.view(&s.id).and_then(|c| heat_of(&c.statuses).or_else(|| courses_of(&c.statuses)));
        let heat = swells.filter(|_| battle.alive(&s.id));
        let grown = battle.view(&s.id).and_then(|c| grown_to(&battle, c));
        if let Some(size) = grown {
            let (scale, y) = *cold.entry(quad).or_insert((tf.scale, tf.translation.y));
            let now = tf.scale.x / scale.x;
            let to = now + (size - now) * (1.0 - (-time.delta_secs() * if size < now { 9.0 } else { 3.0 }).exp());
            if (to - now).abs() > 0.001 {
                tf.scale = scale * to;
                tf.translation.y = y * to;
            }
        }
        if let Some((now, at)) = heat {
            let (scale, y) = *cold.entry(quad).or_insert((tf.scale, tf.translation.y));
            let swell = 1.0 + HEAT_SWELL * heat_fill(now, at);
            if tf.scale != scale * swell {
                tf.scale = scale * swell;
                tf.translation.y = y * swell;
            }
        }
        let wears = |t: &str| battle.view(&s.id).is_some_and(|c| c.statuses.iter().any(|s| s.starts_with(t)));
        let glow = if player {
            LinearRgba::rgb(dark * 1.15, dark * 1.035, dark * 0.805)
        } else if wears(meld_proto::trials::GHOST_TOKEN) {
            crate::burial::ghost_light(time.elapsed_secs(), crate::living_light::phase_of(&s.id))
        } else if wears(meld_proto::trials::KNEELS_TOKEN) {
            crate::burial::candle_light(time.elapsed_secs(), crate::living_light::phase_of(&s.id))
        } else if wears(meld_proto::trials::SUMMONED_TOKEN) {
            // A trial's summoned body stands beyond the lamps.
            let g = dark * feel.boss_glow_trial;
            let c = s.base.to_srgba();
            let g = g / c.red.max(c.green).max(c.blue).max(0.01);
            LinearRgba::rgb(g * c.red * 0.80, g * c.green * 0.95, g * c.blue)
        } else if wears("boss:") {
            let up = if words.speaker() == Some(s.id.as_str()) { (*lit * 32.0).round() / 32.0 } else { 0.0 };
            let g = dark * (feel.boss_glow + (feel.boss_glow_trial - feel.boss_glow) * up);
            LinearRgba::rgb(g, g, g)
        } else if let Some(glow) = burns.get(s.id.as_str()) {
            glow.ember(dark, time.elapsed_secs(), crate::living_light::phase_of(&s.id))
        } else {
            LinearRgba::BLACK
        };
        if battle.view(&s.id).is_some_and(|c| growing_back(&battle, c)) {
            let beat = 0.5 + 0.5 * ((time.elapsed_secs() * 4.0).sin() * 8.0).round() / 8.0;
            let g = 0.10 + 0.35 * beat;
            set_sprite_colors(&mut mats, &s.mat, Color::srgb(0.72, 1.0, 0.62), LinearRgba::rgb(g * 0.55, g, g * 0.35));
            (tf.translation.x, tf.translation.z) = (0.0, 0.0);
            continue;
        }
        // KO: gray the sprite, drop any hit motion — reads as "downed".
        if battle.view(&s.id).map(|c| c.hp <= 0).unwrap_or(false) && hitfx.on_its_way(&s.id).is_none() {
            let c = s.base.to_srgba();
            let lum = 0.3 * c.red + 0.5 * c.green + 0.2 * c.blue;
            // Half the glow: a downed hero still has to be FINDABLE at night, and
            // reading dimmer than the ones still standing is the point.
            set_sprite_colors(
                &mut mats,
                &s.mat,
                Color::srgb(lum * 0.45, lum * 0.45, lum * 0.5),
                LinearRgba::rgb(glow.red * 0.5, glow.green * 0.5, glow.blue * 0.5),
            );
            tf.translation.x = 0.0;
            tf.translation.z = 0.0;
            continue;
        }
        // Freshest damage hit on this sprite, and its own lunge timer.
        let hit_age = hitfx.last_hurt(&s.id);
        let lunge_age = hitfx.acts.get(&s.id).copied().unwrap_or(f32::INFINITY);

        // Recoil: a knockback that eases home over the TTL.
        let recoil = if hit_age < feel.recoil_ttl {
            (1.0 - hit_age / feel.recoil_ttl) * feel.recoil_distance
        } else {
            0.0
        };
        // Lunge: step toward the foe and back (half-sine, peaks mid-window).
        let lunge = lunge_at(lunge_age, hitfx.twice.contains(&s.id), &feel);
        // A brief lateral shake right at the moment of impact.
        let shake = if hit_age < feel.white_ttl {
            (hit_age * feel.shake_hz).sin() * (1.0 - hit_age / feel.white_ttl) * feel.shake_distance
        } else {
            0.0
        };
        // AT THE DEFENDER. `SpriteQuad::forward` is fixed at spawn — the way this hero's
        // whole row faces — so a lunge along it steps generically "toward the enemies"
        // whoever is actually being hit, and in a five-body pack that reads as a twitch
        // rather than as an attack on somebody. Fall back to `forward` when there is no
        // recorded target (a recoil has no aim of its own, and neither does a burst that
        // arrived before its actor was spawned).
        let toward = hitfx
            .act_target
            .get(&s.id)
            .and_then(|t| Some((at.get(s.id.as_str())?, at.get(t.first()?.as_str())?)))
            .map(|(from, to)| *to - *from)
            .filter(|d| d.length_squared() > 1e-4)
            .map(|d| Vec3::new(d.x, 0.0, d.z).normalize_or_zero())
            .filter(|d| *d != Vec3::ZERO)
            .unwrap_or(s.forward);
        let perp = Vec3::new(toward.z, 0.0, -toward.x);
        // The RECOIL still rides `forward`: being knocked back is about which way you are
        // facing, not about who hit you — and the attacker's aim is not a fact the victim's
        // sprite has any access to.
        // Lost in a boss's song, a hero sways to it.
        let spored = wears(meld_proto::statuses::SPORED);
        let sway = if spored || song && wears(meld_proto::trials::MARK_TOKEN) { (time.elapsed_secs() * 2.6).sin() * 0.16 } else { 0.0 };
        let hatching = battle.view(&s.id).and_then(|c| tenths(&c.statuses, meld_proto::statuses::POD_TOKEN));
        let brimming = heat.is_some_and(|(now, at)| now + 1 >= at) || hatching.is_some_and(|t| t >= 8);
        let rattle = if brimming { (time.elapsed_secs() * 47.0).sin() * 0.06 } else { 0.0 };
        let (step, way) = match (hitfx.moving.get(&s.id), at.get(s.id.as_str())) {
            (Some(way), Some(from)) => {
                let on = hitfx.act_target.get(&s.id).into_iter().flatten();
                let to: Vec<Vec3> = on.filter_map(|t| at.get(t.as_str())).map(|t| *t - *from).collect();
                let way = footwork::place(*way, lunge_age / footwork::secs(*way, feel.blink), &to, *from);
                (Vec3::new(way.off.x, 0.0, way.off.z), way)
            }
            _ => (toward * lunge, footwork::HOME),
        };
        let away = !hitfx.moving.contains_key(&s.id) && wears(meld_proto::statuses::PHASED);
        if way.off.y > 0.0 || aloft.contains(&quad) {
            let (scale, y) = *cold.entry(quad).or_insert((tf.scale, tf.translation.y));
            tf.translation.y = y * tf.scale.y / scale.y + way.off.y;
            if way.off.y > 0.0 {
                aloft.insert(quad);
            } else {
                aloft.remove(&quad);
            }
        }
        if player {
            let width = if away { 0.0 } else { way.width };
            let (scale, _) = *cold.entry(quad).or_insert((tf.scale, tf.translation.y));
            let now = scale * Vec3::new(width.max(0.02), 1.0, 1.0);
            if tf.scale != now {
                tf.scale = now;
            }
        }
        let off = step - s.forward * recoil + perp * shake + Vec3::X * (sway + rattle);
        if tf.translation.x != off.x || tf.translation.z != off.z {
            tf.translation.x = off.x;
            tf.translation.z = off.z;
        }

        // RAGE REDDENS. Two sources, and the hotter wins:
        //
        // - a Hunter's banked **Adrenaline** climbing toward its max, so the class that
        //   pays in fury visibly builds it (nothing else carries `adrenaline_max`, so
        //   every other class reads 0 here);
        // - **`frenzied`**, which is the affliction that takes the choice away and swings
        //   on its own. That is the one condition that should look like anger rather than
        //   sickness, and it applies to CREATURES as much as heroes — a pack leader that
        //   has gone berserk is the most important thing on the field to notice.
        //
        // Colour lives here and nowhere else. `battle_fx::react_to_conditions` swells the
        // same sprite but deliberately touches only the transform: two systems writing one
        // material is the flicker the night-glow note above records.
        let rage = battle
            .view(&s.id)
            .map(|c| {
                let max = status_num(&c.statuses, "adrenaline_max:");
                let banked = if max > 0 {
                    status_num(&c.statuses, "adrenaline:") as f32 / max as f32
                } else {
                    0.0
                };
                let frenzied = c.statuses.iter().any(|x| x == "frenzied");
                banked.max(if frenzied { 1.0 } else { 0.0 })
            })
            .unwrap_or(0.0)
            .clamp(0.0, 1.0);
        // White impact flash on the instant of a hit (brighter than base → blooms);
        // otherwise the base tint, warmed toward angry red by the rage fraction.
        let own = battle.view(&s.id).and_then(|c| learned_hue(&c.statuses)).unwrap_or(s.base);
        let own = heat.map_or(own, |(now, at)| lerp_color(own, Color::srgb(2.2, 0.3, 0.15), heat_fill(now, at) * 0.8));
        let own = if spored {
            lerp_color(own, Color::srgb(0.62, 1.35, 0.32), 0.6)
        } else if !battle.alive(&s.id) && grown.is_some() {
            lerp_color(own, Color::srgb(0.34, 0.62, 0.26), 0.75)
        } else {
            own
        };
        let (base, emissive) = if hit_age < feel.white_ttl {
            (
                lerp_color(own, Color::srgb(2.6, 2.6, 2.6), 1.0 - hit_age / feel.white_ttl),
                glow,
            )
        } else {
            (
                lerp_color(own, Color::srgb(1.9, 0.5, 0.35), rage * 0.55),
                LinearRgba::rgb(glow.red + 0.5 * rage, glow.green + 0.04 * rage, glow.blue),
            )
        };
        set_sprite_colors(&mut mats, &s.mat, base, emissive);
    }
}

fn learned_hue(statuses: &[String]) -> Option<Color> {
    use meld_proto::enums::DamageType as D;
    let ty = statuses.iter().find_map(|s| s.strip_prefix(meld_proto::statuses::LEARNED_TOKEN))?;
    let [r, g, b] = match D::from_wire(ty)? {
        D::Slash => [0.80, 0.95, 1.20],
        D::Pierce => [1.25, 1.10, 0.62],
        D::Blunt => [0.95, 0.72, 0.52],
        D::Fire => [1.60, 0.52, 0.22],
        D::Infernal => [1.45, 0.28, 0.30],
        D::Ice => [0.60, 1.15, 1.60],
        D::Water => [0.30, 0.70, 1.50],
        D::Lightning => [1.55, 1.40, 0.35],
        D::Poison => [0.62, 1.40, 0.30],
        D::Earth => [0.75, 0.62, 0.34],
        D::Wind => [0.72, 1.35, 1.05],
        D::Celestial => [1.60, 1.45, 0.95],
        D::Shadow => [0.42, 0.32, 0.62],
        D::Mind => [1.45, 0.50, 1.35],
        D::Ethereal => [1.20, 0.80, 1.45],
        D::None => return None,
    };
    Some(Color::srgb(r, g, b))
}

const HEAT_SWELL: f32 = 0.18;

/// A Boiler's `heat:<now>:<at>`.
fn heat_of(statuses: &[String]) -> Option<(u32, u32)> {
    out_of(statuses, meld_proto::statuses::HEAT_TOKEN)
}

/// How much a Guest has eaten, `courses:<eaten>:<of>`.
fn courses_of(statuses: &[String]) -> Option<(u32, u32)> {
    out_of(statuses, meld_proto::statuses::COURSES_TOKEN)
}

fn out_of(statuses: &[String], token: &str) -> Option<(u32, u32)> {
    let (now, at) = statuses.iter().find_map(|s| s.strip_prefix(token))?.split_once(':')?;
    Some((now.parse().ok()?, at.parse().ok()?))
}

fn heat_fill(now: u32, at: u32) -> f32 {
    (now as f32 / at.max(1) as f32).min(1.0)
}

/// How far along `token` says something is, out of ten.
fn tenths(statuses: &[String], token: &str) -> Option<u32> {
    statuses.iter().find_map(|s| s.strip_prefix(token))?.parse().ok()
}

const TRIPLET: &str = "triplet";

/// Whether a creature that is down will be up again: a Triplet, while another stands.
pub(crate) fn growing_back(battle: &BattleData, c: &CombatantView) -> bool {
    let of = |c: &CombatantView| c.name.eq_ignore_ascii_case(TRIPLET);
    let coming = tenths(&c.statuses, meld_proto::statuses::REGROW_TOKEN).is_some();
    c.hp <= 0 && !c.is_player && (coming || of(c)) && battle.combatants.iter().any(|o| of(o) && o.hp > 0)
}

/// How much of itself a body that is down has grown back.
pub(crate) fn grown_back(battle: &BattleData, c: &CombatantView) -> Option<f32> {
    let up = || tenths(&c.statuses, meld_proto::statuses::REGROW_TOKEN).unwrap_or(0) as f32 / 10.0;
    growing_back(battle, c).then(up)
}

/// The size a body that grows is drawn at: a Triplet on its way back up, or a pod on its way open.
fn grown_to(battle: &BattleData, c: &CombatantView) -> Option<f32> {
    if let Some(size) = crate::gloam::size(battle, c) {
        return Some(size);
    }
    if let Some(t) = tenths(&c.statuses, meld_proto::statuses::POD_TOKEN) {
        return Some(0.55 + 0.06 * t as f32);
    }
    if !c.name.eq_ignore_ascii_case(TRIPLET) {
        return None;
    }
    Some(grown_back(battle, c).map_or(1.0, |up| 0.4 + 0.6 * up))
}

/// Auto-battle's answer to spores: whoever's turn it is wakes a friend who has them.
pub(crate) fn answer_spores(battle: &mut BattleData) {
    let spored = |c: &CombatantView| c.statuses.iter().any(|s| s == meld_proto::statuses::SPORED);
    let asleep: Vec<String> = battle.combatants.iter().filter(|c| c.is_player && c.hp > 0 && spored(c)).map(|c| c.id.clone()).collect();
    for friend in asleep {
        let aimed = |o: &Order| o.target.as_deref() == Some(&friend) && matches!(o.kind, QueuedKind::Attack);
        if battle.queued.iter().any(|(h, o)| battle.alive(h) && aimed(o)) {
            continue;
        }
        let free = battle
            .on_auto()
            .filter_map(|h| battle.view(h))
            .find(|c| c.id != friend && !spored(c) && !c.statuses.iter().any(|s| s == "class:psyker"))
            .map(|c| c.id.clone());
        if let Some(h) = free {
            battle.queued.insert(h, Order { kind: QueuedKind::Attack, target: Some(friend) });
        }
    }
}

/// Auto-battle's answer to a lamp: the lit hero guards.
pub(crate) fn answer_lamps(battle: &mut BattleData) {
    let lit: Vec<String> = battle.on_auto().filter(|h| is_lit(battle, h)).cloned().collect();
    for h in lit {
        battle.queued.insert(h, Order { kind: QueuedKind::Defend, target: None });
    }
}

/// Auto-battle's manners at Slake's table (DG-97): a hero in a chair's grip guards, one who has
/// struck a Waiter leaves him be, and a Guest is sent off before it is done eating.
pub(crate) fn mind_manners(battle: &mut BattleData) {
    use meld_proto::statuses::{HELD, PLATE_TOKEN, SERVED};
    let wears = |c: &CombatantView, t: &str| c.statuses.iter().any(|s| s == t);
    let foes: Vec<(String, bool, bool)> = battle
        .combatants
        .iter()
        .filter(|c| !c.is_player && c.hp > 0)
        .map(|c| (c.id.clone(), c.statuses.iter().any(|s| s.starts_with(PLATE_TOKEN)), courses_of(&c.statuses).is_some()))
        .collect();
    let waiting = foes.iter().any(|f| f.1);
    let guest = foes.iter().find(|f| f.2).map(|f| f.0.clone());
    let heroes: Vec<(String, bool, bool)> =
        battle.on_auto().filter_map(|h| battle.view(h).map(|c| (h.clone(), wears(c, HELD), wears(c, SERVED)))).collect();
    for (h, held, served) in heroes {
        let guard = Order { kind: QueuedKind::Defend, target: None };
        let Some(order) = battle.queued.get(&h).cloned() else { continue };
        let harms = order_side(order.kind) == Some(Side::Enemy);
        let sweeps = matches!(order.kind, QueuedKind::Focus(..))
            || matches!(order.kind, QueuedKind::Skill(k) if meld_proto::skills::target_of(k) == meld_proto::skills::Target::AllEnemies);
        if held {
            battle.queued.insert(h, guard);
        } else if served && waiting && (harms || sweeps) {
            let other = foes.iter().find(|f| f.2).or_else(|| foes.iter().find(|f| !f.1));
            let order = other.map_or(guard, |f| Order { kind: if harms && !sweeps { order.kind } else { QueuedKind::Attack }, target: Some(f.0.clone()) });
            battle.queued.insert(h, order);
        } else if let Some(g) = guest.clone().filter(|_| harms) {
            battle.queued.insert(h, Order { target: Some(g), ..order });
        }
    }
}

fn is_lit(battle: &BattleData, h: &str) -> bool {
    battle.view(h).is_some_and(|c| c.statuses.iter().any(|s| s == meld_proto::statuses::LIT))
}

#[cfg(test)]
mod railway_tests {
    use super::{heat_of, status_effects};

    #[test]
    fn the_machines_of_the_line_read_off_the_wire() {
        assert_eq!(heat_of(&["heat:2:6".to_string()]), Some((2, 6)));
        assert_eq!(heat_of(&[]), None);
        assert!(status_effects(&["heat:0:6".to_string()]).is_empty());
    }
}

#[cfg(test)]
mod garden_tests {
    use super::*;

    fn body(id: &str, name: &str, hp: i32, tokens: &[&str]) -> CombatantView {
        CombatantView {
            id: id.into(),
            name: name.into(),
            hp,
            max_hp: 100,
            gauge: 0.0,
            is_player: name == "Hero",
            player_id: (name == "Hero").then(|| "me".into()),
            level: 1,
            statuses: tokens.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn a_triplet_that_is_down_stays_in_the_arena_until_they_all_are() {
        let mut b = BattleData { combatants: vec![body("a", "Triplet", 0, &["regrow:4"]), body("b", "Triplet", 50, &[]), body("c", "Bog Ooze", 0, &[])], ..default() };
        assert!(growing_back(&b, &b.combatants[0]) && !growing_back(&b, &b.combatants[1]) && !growing_back(&b, &b.combatants[2]));
        let small = grown_to(&b, &b.combatants[0]).unwrap();
        assert!(small < 0.7 && grown_to(&b, &b.combatants[1]) == Some(1.0));
        b.combatants[0].statuses = vec!["regrow:8".into()];
        assert!(grown_to(&b, &b.combatants[0]).unwrap() > small);
        b.combatants[1].hp = 0;
        assert!(!growing_back(&b, &b.combatants[0]));
    }

    #[test]
    fn auto_battle_wakes_a_friend_with_the_hero_that_can_soonest_and_only_one() {
        let mut b = BattleData {
            combatants: vec![body("h1", "Hero", 50, &["spored"]), body("h2", "Hero", 50, &[]), body("h3", "Hero", 50, &[]), body("m", "Taken", 90, &[])],
            your_ids: ["h1", "h2", "h3"].map(String::from).to_vec(),
            ..default()
        };
        answer_spores(&mut b);
        assert!(b.queued.is_empty(), "nobody's turn has come");
        b.by_auto.insert("h3".into());
        answer_spores(&mut b);
        answer_spores(&mut b);
        let aimed: Vec<_> = b.queued.iter().map(|(h, o)| (h.as_str(), o.target.as_deref())).collect();
        assert_eq!(aimed, [("h3", Some("h1"))]);
        assert_eq!((taken_ally(&b, "h2"), taken_ally(&b, "h1")), (Some("h1"), None));
    }
}

#[cfg(test)]
mod learner_tests {
    use super::learned_hue;
    use meld_proto::enums::DamageType as D;

    #[test]
    fn a_learner_wears_a_color_of_its_own_for_every_kind_of_damage() {
        let kinds = [
            D::Slash, D::Pierce, D::Blunt, D::Fire, D::Infernal, D::Ice, D::Water, D::Lightning, D::Poison, D::Earth, D::Wind,
            D::Celestial, D::Shadow, D::Mind, D::Ethereal,
        ];
        let worn: Vec<_> = kinds.map(|k| learned_hue(&[format!("{}{}", meld_proto::statuses::LEARNED_TOKEN, k.to_wire())])).into();
        for (i, hue) in worn.iter().enumerate() {
            assert!(hue.is_some(), "{:?}", kinds[i]);
            assert_eq!(worn.iter().position(|h| h == hue), Some(i), "{:?} looks like another", kinds[i]);
        }
        assert_eq!(learned_hue(&[]), None);
    }
}

/// Write a sprite material's colours only when they moved. `get_mut` alone flags the asset
/// modified and the render world rebuilds its bind group — for every actor in the arena,
/// every frame — while the rage tint and the night glow hold still for whole turns.
fn set_sprite_colors(
    mats: &mut Assets<StandardMaterial>,
    handle: &Handle<StandardMaterial>,
    base: Color,
    emissive: LinearRgba,
) {
    if mats.get(handle).is_some_and(|m| m.base_color != base || m.emissive != emissive) {
        if let Some(mut m) = mats.get_mut(handle) {
            m.base_color = base;
            m.emissive = emissive;
        }
    }
}

/// Tap/click an enemy sprite in the arena to target it — the JRPG "point at the
/// monster" instead of scrolling a text list. While the Target picker is open the
/// click fulfils the pending action's target; otherwise it marks the enemy (which
/// starts it shimmering) and, for a hero with a basic Attack, swings at it directly.
/// The hit-test projects each enemy sprite's feet→head to the screen (like
/// [`overworld_click_menu`]), so it matches the billboard you see under any camera.
#[allow(clippy::too_many_arguments)]
pub(crate) fn battle_click_target(
    mouse: Res<ButtonInput<MouseButton>>,
    touches: Res<Touches>,
    windows: Query<&Window>,
    cam_q: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    ui_hit: Query<(&Hovered, Has<Pressed>), With<Button>>,
    actors: Query<(&BattleActor, &GlobalTransform)>,
    backpack: Res<RunBackpack>,
    roster: Res<crate::PartyRoster>,
    mut menu: ResMut<BattleMenu>,
    mut battle: ResMut<BattleData>,
    mut target: ResMut<BattleTarget>,
    mut press: Local<Option<Vec2>>,
    mut tutorial_run: ResMut<TutorialRun>,
) {
    // Gather a click point: a no-drag mouse click (drags orbit the camera) or a tap.
    let mut point = None;
    if let Some(w) = windows.iter().next() {
        if mouse.just_pressed(MouseButton::Left) {
            *press = w.cursor_position();
        }
        if mouse.just_released(MouseButton::Left) {
            if let (Some(p0), Some(p1)) = (*press, w.cursor_position()) {
                if p0.distance(p1) < 6.0 {
                    point = Some(p1);
                }
            }
            *press = None;
        }
    }
    for touch in touches.iter_just_pressed() {
        point = Some(touch.position());
    }
    let Some(p) = point else { return };
    if ui_hit.iter().any(|(h, pressed)| h.get() || pressed) {
        return; // a UI button (the command window) — not the arena
    }
    // The tutorial's paced command-menu explainer swallows this path too — it
    // calls `queue_order` directly, bypassing `begin_order`'s own guard.
    if tutorial_run.battle_intro.is_some() {
        return;
    }
    let Some((cam, cam_tf)) = cam_q.iter().next() else { return };

    // Nearest living enemy sprite under the click.
    let mut best: Option<(f32, String)> = None;
    for (a, gt) in &actors {
        if !clickable(&battle, &menu, &a.id) {
            continue;
        }
        let feet = gt.translation();
        let head = feet + Vec3::Y * 3.4; // enemy sprite height
        if let (Ok(fs), Ok(hs)) = (
            cam.world_to_viewport(cam_tf, feet),
            cam.world_to_viewport(cam_tf, head),
        ) {
            let radius = ((hs - fs).length() * 0.5).max(44.0);
            let d = seg_point_dist(p, fs, hs);
            if d < radius && best.as_ref().is_none_or(|(bd, _)| d < *bd) {
                best = Some((d, a.id.clone()));
            }
        }
    }
    let Some((_, eid)) = best else { return };

    // Aiming a pending action → this tap is the target choice.
    if menu.level == MenuLevel::Target {
        if let Some(idx) = menu.rows.iter().position(|(_, v)| *v == eid) {
            let class = battle.active_class();
            let held = held_potions(&backpack, battle.active_slot());
            select_entry(idx, &mut menu, &mut battle, &class, &held, &roster, &mut tutorial_run);
        }
        return;
    }
    // Otherwise mark it (start it shimmering) and, for a martial hero, attack it.
    if battle.view(&eid).is_some_and(|c| !c.is_player) {
        target.selected = Some(eid.clone());
    }
    if battle.active_class() != "psyker" {
        if let Some(active) = battle.active.clone() {
            queue_order(&mut battle, &active, QueuedKind::Attack, Some(eid), &mut menu, &mut tutorial_run);
        }
    }
}

fn clickable(battle: &BattleData, menu: &BattleMenu, id: &str) -> bool {
    if menu.level == MenuLevel::Target {
        return menu.rows.iter().any(|(_, v)| v == id);
    }
    let waking = battle.active.as_deref().is_some_and(|h| taken_ally(battle, h) == Some(id));
    battle.view(id).is_some_and(|c| c.hp > 0 && !c.is_player) || waking
}

/// Frame the HD-2D battle arena: a fixed 3/4 view of the two rows, with the live
/// `Look` post stack. (Overworld `hd2d_follow` doesn't run here.)
#[allow(clippy::type_complexity)]
/// Battle-camera zoom the player can nudge on top of the automatic co-op fit — 1.0
/// is the auto-framed distance; higher pulls back. Reset each fight (`enter_battle`).
#[derive(Resource)]
pub(crate) struct BattleCam {
    zoom: f32,
    /// Distance and aim now, on their way to the [`Stage`]'s. `None` until the fight is framed.
    at: Option<Vec2>,
    /// Whether the arena is laid out round a party caught in the middle.
    caught: bool,
    pub(crate) turn: crate::arena_turn::Turn,
}
impl Default for BattleCam {
    fn default() -> Self {
        BattleCam { zoom: 1.0, at: None, caught: false, turn: default() }
    }
}

/// Eases the framing to `want`, so a party joining moves the view back rather than cutting it.
fn ease_framing(at: Option<Vec2>, want: Vec2, dt: f32) -> Vec2 {
    at.map_or(want, |at| at.lerp(want, 1.0 - (-3.0 * dt).exp()))
}

/// Mouse-wheel / pinch zoom for the battle camera. It nudges `BattleCam::zoom` on top
/// of the automatic co-op fit, so the framing is auto but adjustable.
pub(crate) fn battle_zoom_input(
    mut bcam: ResMut<BattleCam>,
    mut wheel: MessageReader<MouseWheel>,
    touches: Res<Touches>,
    mut pinch: Local<Option<f32>>,
) {
    for e in wheel.read() {
        bcam.zoom = (bcam.zoom - e.y * 0.06).clamp(0.6, 2.6);
    }
    // Two-finger pinch mirrors the overworld's touch zoom.
    let ts: Vec<_> = touches.iter().collect();
    if ts.len() == 2 {
        let d = ts[0].position().distance(ts[1].position());
        if let Some(prev) = *pinch {
            bcam.zoom = (bcam.zoom - (d - prev) * 0.003).clamp(0.6, 2.6);
        }
        *pinch = Some(d);
    } else {
        *pinch = None;
    }
}

pub(crate) fn battle_view(dist: f32, aim: f32) -> Transform {
    Transform::from_translation(Vec3::new(0.0, 9.4, 12.1) * dist).looking_at(Vec3::new(0.0, 0.9, aim), Vec3::Y)
}

/// Where the camera and both rows of heroes stand for a fight of `parties`; none is a party
/// surrounded.
#[cfg(test)]
pub(crate) fn framing(parties: usize) -> (Transform, [f32; 2]) {
    let s = if parties == 0 { SURROUNDED } else { stage_for(parties) };
    (battle_view(s.camera, s.aim), [s.south, s.south + s.behind])
}

pub(crate) fn battle_camera(
    look: Res<hd2d::Look>,
    battle: Res<BattleData>,
    mut bcam: ResMut<BattleCam>,
    time: Res<Time>,
    feel: Res<BattleFeel>,
    fx: Res<crate::battle_fx::BattleFx>,
    unrest: Res<floor_fall::Unrest>,
    finisher: Res<crate::finisher::Finisher>,
    window: Query<&Window, With<bevy::window::PrimaryWindow>>,
    bodies: Query<(&Transform, &Reach), Without<Camera3d>>,
    mut cam_q: Query<
        (
            &mut Transform,
            &mut Projection,
            Option<&mut bevy::post_process::bloom::Bloom>,
            Option<&mut bevy::post_process::dof::DepthOfField>,
            Option<&mut bevy::pbr::DistanceFog>,
        ),
        With<Camera3d>,
    >,
) {
    let stage = stage_of(&battle, bcam.caught);
    let tops: Vec<Vec3> = bodies.iter().map(|(t, r)| bcam.turn.unplace(t.translation) + Vec3::Y * r.0).collect();
    let bar = window.single().map_or(0.0, |w| crate::turn_order::bar_bottom(&battle) / w.height().max(1.0));
    let want = Vec2::new(stage.camera, stage.aim);
    let want = stature::make_room(want, stage.south + stage.behind, &tops, bar, look.fov.to_radians());
    let at = ease_framing(bcam.at, want, time.delta_secs());
    // Until the creatures are standing there is nothing to glide from.
    bcam.at = (!tops.is_empty()).then_some(at);
    let dist = at.x * bcam.zoom;
    if let Ok((mut t, mut proj, bloom, dof, fog)) = cam_q.single_mut() {
        // Scale the base offset outward to pull back (and up) proportionally, so more
        // of the surround layout fits without changing the viewing angle. The solo
        // base sits a touch closer than before so a lone party fills the frame
        // (there was a lot of empty arena); the auto-fit reclaims the distance for
        // co-op.
        // Flat battle stage (actors are no longer terrain-lifted), so the framing is at a
        // fixed Y — no `terrain_height` offset, which (seeded per run) would frame empty
        // sky or ground.
        // ⚠️ **THE PARTY SITS OFF THE BOTTOM EDGE, AND THE COMMAND WHEEL NEEDS THAT ROOM.**
        // Aiming at z = -1.6 put the creatures near the middle of the frame and the party's
        // feet 20-110px from the bottom — fine while nothing was drawn on the ground around a
        // hero, and impossible once a wheel is, since a ground ring centred on a body has a
        // FRONT and the front had nowhere to go. Aiming nearer the party lifts the whole
        // formation; the extra height and distance keep the creature line in frame.
        *t = bcam.turn.swing(battle_view(dist, at.y));
        finisher.lean_in(&mut t);
        // A HEAVY BLOW MOVES THE WHOLE FRAME. Applied AFTER `looking_at` and to the
        // translation only, so the camera is displaced rather than re-aimed — rotating it
        // swings the whole arena and reads as the world moving, not as an impact.
        // Two axes at different rates so it reads as a jolt instead of a pendulum.
        if fx.shake > 0.0 {
            let s = fx.shake * feel.cam_shake;
            let e = time.elapsed_secs() * feel.cam_shake_hz;
            let right = t.right();
            t.translation += right * (e).sin() * s;
            t.translation.y += (e * 1.7).cos() * s * 0.6;
        }
        t.translation += unrest.jolt(time.elapsed_secs()) * 0.7;
        // Battle gets its own mood: a punchier bloom so hits/markers glow, and a
        // tighter fog that closes the arena in (the walkable field beyond hazes off)
        // — without disturbing the shared overworld look. The fog distances scale
        // with the zoom so a pulled-back raid camera doesn't fog off its own party.
        let mut blook = look.clone();
        blook.bloom = look.bloom + 0.12;
        blook.fog_on = true;
        blook.fog_start = 22.0 * dist;
        blook.fog_end = 58.0 * dist;
        hd2d::apply_post(
            &blook,
            &mut proj,
            bloom.map(|b| b.into_inner()),
            dof.map(|d| d.into_inner()),
            fog.map(|f| f.into_inner()),
        );
    }
    // Sun owned by `apply_sky` (day/night cycle).
}

/// Queue an order (with its chosen target) for `hero`, then hand focus to the next
/// hero that still needs one — preferring a hero whose ATB is already full
/// ([`pick_active`]). The order fires the instant that hero is ready
/// ([`auto_fire_queued`]).
pub(crate) fn queue_order(
    battle: &mut BattleData,
    hero: &str,
    kind: QueuedKind,
    target: Option<String>,
    menu: &mut BattleMenu,
    tutorial_run: &mut TutorialRun,
) {
    if !tutorial_run.lesson.lets(kind) {
        return;
    }
    tutorial_run.lesson.ordered(kind);
    battle.queued.insert(hero.to_string(), Order { kind, target });
    battle.by_auto.remove(hero);
    // No `.or_else(|| Some(hero))`: the hero that just ordered is exactly the one that no
    // longer has anything to do, and holding focus on it kept the panel up for a frame
    // showing a menu that could not be used.
    battle.active = pick_active(battle);
    reset_menu(menu);
    // The guided [T]-dive walkthrough's "what to click" step: the first order
    // submitted, of any kind, is proof the player found the command menu.
    if tutorial_run.step == Some(TutorialStep::Fight) {
        tutorial_run.step = Some(TutorialStep::Dungeon);
    }
}

/// Begin an order for `hero`: self-cast orders queue immediately; aimed orders open the
/// Target picker (auto-picking when only one valid target exists).
pub(crate) fn begin_order(
    battle: &mut BattleData,
    menu: &mut BattleMenu,
    hero: &str,
    kind: QueuedKind,
    tutorial_run: &mut TutorialRun,
) {
    // The tutorial's paced command-menu explainer swallows every order-
    // submission path: this is the funnel every root-menu action dispatches
    // through (`select_entry`'s Attack/Defend/Skill/Item/Hold/Flee arms all
    // call it), so guarding here alone also covers the Target/Revoke pages,
    // which only ever open from inside this function.
    if tutorial_run.battle_intro.is_some() || !tutorial_run.lesson.lets(kind) {
        return;
    }
    match order_side(kind) {
        None => queue_order(battle, hero, kind, None, menu, tutorial_run),
        Some(side) => {
            let targets = aimable(battle, hero, kind, side);
            match targets.len() {
                0 => reset_menu(menu), // nothing valid to hit — abandon the choice
                1 => queue_order(battle, hero, kind, Some(targets[0].1.clone()), menu, tutorial_run),
                _ => {
                    menu.pending = Some((hero.to_string(), kind));
                    let first = default_target(battle, kind)
                        .filter(|_| side == Side::Ally || battle.combatants.iter().any(is_fading))
                        .and_then(|id| targets.iter().position(|(_, t)| *t == id));
                    menu.rows = targets;
                    open_page(menu, MenuLevel::Target);
                    menu.cursor = first.unwrap_or(0);
                }
            }
        }
    }
}

/// Whether `kind` brings somebody back up, so the fallen are who it is for.
fn raises(kind: QueuedKind) -> bool {
    match kind {
        QueuedKind::Item(k) => crate::item_effect(k) == Some(meld_proto::consumables::ConsumableEffect::Revive),
        QueuedKind::Skill(k) => {
            use meld_proto::skills::{skill, Purpose, Target};
            skill(k).is_some_and(|d| d.target == Target::Ally && d.is_for(Purpose::Raise))
        }
        _ => false,
    }
}

fn is_fallen(c: &CombatantView) -> bool {
    c.is_player && c.hp <= 0 && !is_fading(c)
}

/// Who `kind` can be aimed at. The fallen come first for what raises them, and a revive
/// that does nothing else is for nobody else.
pub(crate) fn aimable(battle: &BattleData, hero: &str, kind: QueuedKind, side: Side) -> Vec<(String, String)> {
    let mut rows: Vec<(String, String)> = battle
        .combatants
        .iter()
        .filter(|c| raises(kind) && is_fallen(c))
        .map(|c| (format!("{}  fallen", battle.hero_label(&c.id)), c.id.clone()))
        .collect();
    if !(raises(kind) && matches!(kind, QueuedKind::Item(_))) {
        rows.extend(targets_for(battle, hero, side));
    }
    rows
}

/// Grey out a revive while nobody has fallen: the server would only refuse it.
pub(crate) fn grey_idle(battle: &BattleData, mut rows: Vec<MenuEntry>) -> Vec<MenuEntry> {
    if !battle.combatants.iter().any(is_fallen) {
        for row in &mut rows {
            if matches!(row.action, EntryAction::Item(k) if raises(QueuedKind::Item(k))) {
                row.enabled = false;
            }
        }
    }
    rows
}

/// An enemy's order may also be aimed at an ally a boss's song has taken, since a friend's blow
/// is what wakes them. Last, so the cursor still starts on the enemy.
pub(crate) fn targets_for(battle: &BattleData, hero: &str, side: Side) -> Vec<(String, String)> {
    let mut rows = valid_targets(battle, side);
    let gone = |id: &str| battle.view(id).is_some_and(crate::burial::is_under);
    if rows.iter().any(|(_, id)| !gone(id)) {
        rows.retain(|(_, id)| !gone(id));
    }
    if side == Side::Enemy {
        let taken = taken_ally(battle, hero);
        rows.extend(valid_targets(battle, Side::Ally).into_iter().filter(|(_, id)| taken == Some(id)));
    }
    rows
}

pub(crate) fn taken_ally<'a>(battle: &'a BattleData, hero: &str) -> Option<&'a str> {
    use meld_proto::trials::{open_on, MARK_TOKEN};
    let spored = |c: &&CombatantView| c.is_player && c.hp > 0 && c.id != hero && c.statuses.iter().any(|s| s == meld_proto::statuses::SPORED);
    if let Some(c) = battle.combatants.iter().find(spored) {
        return Some(c.id.as_str());
    }
    battle.combatants.iter().find(|c| !c.is_player && c.hp > 0 && open_on(&c.statuses).is_some_and(|w| w.takes_a_hero()))?;
    let wears = |c: &&CombatantView| c.is_player && c.hp > 0 && c.id != hero && c.statuses.iter().any(|s| s == MARK_TOKEN);
    battle.combatants.iter().find(wears).map(|c| c.id.as_str())
}

/// Living combatants on `side`, as `(label, id)` rows for the Target picker. Allies are
/// every living player combatant — including co-op heroes who joined the battle (they
/// live in `combatants`, not `your_ids`).
pub(crate) fn valid_targets(battle: &BattleData, side: Side) -> Vec<(String, String)> {
    battle
        .combatants
        .iter()
        .filter(|c| c.hp > 0 && (side == Side::Ally) == c.is_player)
        .map(|c| {
            let name = if c.is_player {
                battle.hero_label(&c.id)
            } else {
                pack_label(&c.name, &c.statuses)
            };
            (format!("{}  {}/{}", name, c.hp, c.max_hp), c.id.clone())
        })
        .collect()
}

/// A default target for an order lacking an explicit pick (autoplay, or a queued target
/// that died before firing): first living enemy for offensive orders, most-wounded
/// living ally for supportive ones. `None` when nothing valid remains.
pub(crate) fn default_target(battle: &BattleData, kind: QueuedKind) -> Option<String> {
    if raises(kind) {
        if let Some(c) = battle.combatants.iter().find(|c| is_fallen(c)) {
            return Some(c.id.clone());
        }
    }
    match order_side(kind) {
        Some(Side::Enemy) => battle
            .combatants
            .iter()
            .filter(|c| !c.is_player && c.hp > 0)
            .min_by_key(|c| is_fading(c))
            .map(|c| c.id.clone()),
        Some(Side::Ally) => battle
            .combatants
            .iter()
            .filter(|c| c.is_player && c.hp > 0)
            .min_by(|a, b| {
                let fa = a.hp as f32 / a.max_hp.max(1) as f32;
                let fb = b.hp as f32 / b.max_hp.max(1) as f32;
                is_fading(b).cmp(&is_fading(a)).then(fa.total_cmp(&fb))
            })
            .map(|c| c.id.clone()),
        None => None,
    }
}

fn is_fading(c: &CombatantView) -> bool {
    crate::fading_ms(&c.statuses).is_some()
}

/// An order as the shared tactics read it, or nothing for one they never give.
fn as_choice(order: &Order) -> Option<Choice> {
    let act = match order.kind {
        QueuedKind::Attack => Act::Attack,
        QueuedKind::Defend => Act::Guard,
        QueuedKind::Skill(k) => Act::Skill(k),
        QueuedKind::Item(k) => Act::Item(k),
        QueuedKind::Focus(verb, k) => Act::Focus(verb, k),
        QueuedKind::Hold => Act::Hold,
        QueuedKind::Flee => return None,
    };
    Some(Choice { act, target: order.target.clone() })
}

impl From<Choice> for Order {
    fn from(c: Choice) -> Self {
        let kind = match c.act {
            Act::Attack => QueuedKind::Attack,
            Act::Guard => QueuedKind::Defend,
            Act::Skill(k) => QueuedKind::Skill(k),
            Act::Item(k) => QueuedKind::Item(k),
            Act::Focus(verb, k) => QueuedKind::Focus(verb, k),
            Act::Hold => QueuedKind::Hold,
        };
        Order { kind, target: c.target }
    }
}

/// The fight as the shared tactics read it, with every order already given counted as done.
fn field_of(battle: &BattleData) -> Field {
    let mut field = Field::new(battle.combatants.iter().map(|c| Body {
        id: c.id.clone(),
        hero: c.is_player,
        hp: c.hp,
        max_hp: c.max_hp,
        level: c.level,
        statuses: c.statuses.clone(),
    }));
    let sent = battle.sent.iter().filter(|(h, _)| battle.acting.contains(*h)).map(|(_, o)| o);
    for order in battle.queued.values().chain(sent).filter_map(as_choice) {
        field.expect(&order);
    }
    field
}

/// Auto-battle's orders for heroes whose turn it is, `most` of them at a time and whoever went
/// longest ago first. Nobody is ordered before then: what the last turn did has not come back
/// yet, so the choice would be about the turn before.
pub(crate) fn give_auto_orders(
    battle: &mut BattleData,
    tactic: impl Fn(usize) -> tactics::Tactic,
    most: usize,
    rehearsing: Option<bool>,
    pouch: impl Fn(usize) -> Vec<(String, i32)>,
    cost: impl Fn(&str) -> i32,
) {
    let all = battle.your_ids.len();
    let next = battle.auto_last.map_or(0, |last| last + 1);
    let turn: Vec<(usize, String)> = (0..all)
        .map(|n| (next + n) % all)
        .map(|slot| (slot, battle.your_ids[slot].clone()))
        .filter(|(slot, h)| tactic(*slot).is_some() && battle.alive(h) && commandable(battle, h))
        .take(most)
        .collect();
    battle.auto_last = turn.last().map(|(slot, _)| *slot).or(battle.auto_last);
    let BattleData { by_auto, queued, .. } = battle;
    by_auto.retain(|h| queued.contains_key(h));
    by_auto.extend(turn.iter().map(|(_, h)| h.clone()));
    let mut field = field_of(battle);
    for (slot, h) in turn {
        let order = rehearsing.and_then(|right| crate::trial_feed::rehearsed(battle, &h, right));
        let order = order.unwrap_or_else(|| {
            let stance = tactic(slot).unwrap_or_default();
            let habits = battle.view(&h).map(|v| tactics::habits(&hero_class(v), stance)).unwrap_or_default();
            let choice = field.order(&h, &pouch(slot), &cost, &habits);
            field.expect(&choice);
            choice.into()
        });
        battle.queued.insert(h, order);
    }
    if rehearsing.is_none() {
        answer_lamps(battle);
        answer_spores(battle);
        mind_manners(battle);
    }
}

/// The hero the command panel should focus: a living hero whose gauge is FULL and which
/// has not already locked an order. `None` — and the panel is hidden — whenever nobody is
/// waiting on you.
///
/// ⚠️ **THE MENU ONLY APPEARS WHEN SOMEBODY HAS SOMETHING TO DO.** This used to fall back
/// to "any un-ordered live hero", so the command window was on screen for the whole fight,
/// permanently asking a hero with a quarter-full gauge what it would like to do in six
/// seconds' time. Two things followed from that, both bad: the one piece of information the
/// panel carries — *somebody is waiting on you* — was never news, and the arena spent every
/// fight behind a box that mostly could not be acted on. A turn is an EVENT now; the panel
/// is what announces it.
pub(crate) fn pick_active(battle: &BattleData) -> Option<String> {
    battle
        .your_ids
        .iter()
        .find(|h| asks(battle, h))
        .cloned()
}

/// A living hero who follows the player's orders and is waiting for one.
pub(crate) fn asks(battle: &BattleData, hero: &str) -> bool {
    battle.tactic(hero).is_none() && battle.alive(hero) && commandable(battle, hero)
}

/// Whether this hero can be given an order right now: the server's gauge says it owns a
/// turn ([`BattleData::ready`]), it has not already locked an order in, and it has none in
/// flight. The ONE predicate every path that focuses a hero asks — the panel, TAB, the
/// number keys and a tap on a party cell — so none of them can offer a hero the menu would
/// then refuse to draw.
pub(crate) fn commandable(battle: &BattleData, hero: &str) -> bool {
    battle.ready.contains(hero)
        && !battle.queued.contains_key(hero)
        && !battle.acting.contains(hero)
}

/// The next living, READY, un-ordered hero after the current `active` (wrapping) — the
/// target of TAB / clicking another hero's box, so you can pick WHICH of the heroes
/// currently waiting on you to command first. `None` when nobody else is waiting. A hero
/// that already locked an order is skipped (its action can't be changed until it fires),
/// and so is one whose gauge is still filling — it has nothing to decide yet.
pub(crate) fn next_commandable(battle: &BattleData) -> Option<String> {
    let ids = &battle.your_ids;
    let n = ids.len();
    if n == 0 {
        return None;
    }
    let start = battle
        .active
        .as_ref()
        .and_then(|a| ids.iter().position(|h| h == a))
        .unwrap_or(0);
    // `1..n`, not `1..=n`: the full wrap lands back on the hero we started from, so with one
    // hero waiting TAB "switched" to the hero it was already on and the panel advertised a
    // switch that does nothing.
    (1..n)
        .map(|step| &ids[(start + step) % n])
        .find(|h| asks(battle, h))
        .cloned()
}

/// Send a hero's order to the server, aimed at `target` (the combatant the player
/// chose; already validated/retargeted by [`auto_fire_queued`]).
pub(crate) fn fire_order(net: &Net, battle_id: &str, actor: &str, kind: QueuedKind, target: Option<&str>) {
    if let Some(cmd) = command_for_order(battle_id, actor, kind, target) {
        net.send(cmd);
    }
}

/// The `ClientCmd` [`fire_order`] would send, or `None` if it would build nothing
/// (which drops the order in silence — see the Second Wind comment below). Split
/// out from `fire_order` itself so this can be tested without a live [`Net`]: a
/// kind that returns `None` here for a `target` `needs_a_target` already promised
/// would arrive is an order thrown away forever, not just delayed.
fn command_for_order(
    battle_id: &str,
    actor: &str,
    kind: QueuedKind,
    target: Option<&str>,
) -> Option<ClientCmd> {
    match kind {
        QueuedKind::Attack => target.map(|t| ClientCmd::Attack {
            battle_id: battle_id.to_string(),
            actor: actor.to_string(),
            target: t.to_string(),
        }),
        // A self-cast skill (Second Wind, ...) reaches here with `target: None` by
        // design — `needs_a_target` only guarantees `Some` for a skill the registry
        // actually aims at an enemy/ally (see its own doc comment). `target.map(...)`
        // would silently build NO command at all for the self-cast case (the same
        // shape of bug `needs_a_target` itself was fixed for, one function
        // downstream): the client believed the order had fired and cleared it from
        // `queued`/`ready`, but nothing ever reached the server, so the hero's gauge
        // was never reset and the hero sat frozen until the 15s no-action auto-Defend
        // eventually unstuck it. `unwrap_or("")`, matching `Focus`/`Hold` just below —
        // `resolve_hunter`'s Second Wind/Iron Lung branch never reads `target_id`.
        QueuedKind::Skill(sk) => Some(ClientCmd::Skill {
            battle_id: battle_id.to_string(),
            actor: actor.to_string(),
            target: target.unwrap_or("").to_string(),
            skill_kind: sk.to_string(),
        }),
        QueuedKind::Defend => Some(ClientCmd::Defend {
            battle_id: battle_id.to_string(),
            actor: actor.to_string(),
        }),
        // Items heal the chosen ally (server falls back to the actor for an empty id).
        QueuedKind::Item(it) => Some(ClientCmd::Item {
            battle_id: battle_id.to_string(),
            actor: actor.to_string(),
            item_id: it.to_string(),
            target: target.unwrap_or(actor).to_string(),
        }),
        // Psyker Focus ops ride the Skill action with a `verb:kind` skill_kind; the
        // aimed enemy (for offensive Foci) travels as the target.
        QueuedKind::Focus(verb, kind) => Some(ClientCmd::Skill {
            battle_id: battle_id.to_string(),
            actor: actor.to_string(),
            target: target.unwrap_or("").to_string(),
            skill_kind: format!("{verb}:{kind}"),
        }),
        QueuedKind::Hold => Some(ClientCmd::Skill {
            battle_id: battle_id.to_string(),
            actor: actor.to_string(),
            target: target.unwrap_or("").to_string(),
            skill_kind: "hold".to_string(),
        }),
        QueuedKind::Flee => Some(ClientCmd::Flee {
            battle_id: battle_id.to_string(),
            actor: actor.to_string(),
        }),
    }
}

/// Keep `active` on a live, controllable hero and auto-focus the ready one: re-pick
/// whenever the active hero is gone or already has a queued order, so focus follows
/// the ATB. Frozen while the Target picker is open (the pending actor owns the turn),
/// but for who there is to pick.
/// The tactics the party fights by now. Everybody waits for the player while the first fight's
/// explainer is up or a lesson is owed, which hold every order until they have been read.
pub(crate) fn in_force(auto: &AutoBattle, run: &TutorialRun) -> tactics::PartyTactics {
    if run.battle_intro.is_none() && !run.lesson.owed { auto.party } else { Default::default() }
}

pub(crate) fn validate_active(
    auto: Res<AutoBattle>,
    run: Res<TutorialRun>,
    mut battle: ResMut<BattleData>,
    mut menu: ResMut<BattleMenu>,
) {
    let now = in_force(&auto, &run);
    if battle.tactics != now {
        battle.tactics = now;
    }
    if menu.level == MenuLevel::Target {
        let aiming = menu.pending.clone().filter(|(hero, _)| battle.alive(hero) && battle.tactic(hero).is_none());
        // Whoever joined or fell while the player was choosing changes who can be chosen.
        let rows = aiming
            .and_then(|(hero, kind)| Some(aimable(&battle, &hero, kind, order_side(kind)?)))
            .unwrap_or_default();
        if !rows.is_empty() {
            let same = |a: &[(String, String)], b: &[(String, String)]| a.iter().map(|r| &r.1).eq(b.iter().map(|r| &r.1));
            if !same(&rows, &menu.rows) {
                let on = menu.rows.get(menu.cursor).map(|(_, id)| id.clone());
                menu.cursor = rows.iter().position(|(_, id)| Some(id) == on.as_ref()).unwrap_or(0);
                menu.rows = rows;
                menu.dirty = true;
            }
            return;
        }
        reset_menu(&mut menu);
    }
    let prev = battle.active.clone();
    let needs_repick = match &battle.active {
        Some(a) => !(battle.your_ids.contains(a) && asks(&battle, a)),
        None => true,
    };
    let next = if needs_repick { pick_active(&battle) } else { prev.clone() };
    if next != prev {
        battle.active = next;
    }
    // If focus jumped to a different hero (or vanished), drop any half-open sub-page
    // so the panel shows the new hero's root instead of a stale one.
    if battle.active != prev && menu.level != MenuLevel::Root {
        reset_menu(&mut menu);
    }
}

/// The skill an order fires, as [`BattleData::last_skill`] keeps it. A Psyker's cast keeps its
/// `verb:`; a revoke or a hold fires nothing new.
fn fired_skill(kind: QueuedKind) -> Option<String> {
    match kind {
        QueuedKind::Skill(sk) => Some(sk.to_string()),
        QueuedKind::Focus(verb @ ("cast" | "reinforce"), focus) => Some(format!("{verb}:{focus}")),
        _ => None,
    }
}

/// Fire every hero whose gauge is full and who has a queued order, at its chosen
/// target — retargeting to a sensible default if that target died while the gauge filled.
pub(crate) fn auto_fire_queued(net: NonSend<NetRes>, mut battle: ResMut<BattleData>) {
    let battle_id = battle.battle_id.clone();
    let ready_orders: Vec<(String, Order)> = battle
        .your_ids
        .iter()
        .filter(|h| battle.ready.contains(*h))
        .filter_map(|h| battle.queued.get(h).map(|o| (h.clone(), o.clone())))
        .collect();
    for (hero, order) in ready_orders {
        let target = order
            .target
            .filter(|t| battle.alive(t) || raises(order.kind) && battle.view(t).is_some_and(is_fallen))
            // The song may have ended since the blow was ordered.
            .filter(|t| {
                let friend = battle.view(t).is_some_and(|c| c.is_player);
                !(friend && order_side(order.kind) == Some(Side::Enemy)) || taken_ally(&battle, &hero) == Some(t)
            })
            .or_else(|| default_target(&battle, order.kind));
        // ⚠️ **AN ORDER THAT CANNOT BE AIMED IS HELD, NOT SPENT.** `fire_order` builds no
        // command at all for an aimed kind with no target, so clearing `ready`/`queued`
        // regardless threw the order away in silence: that hero simply never swung, and
        // stood there until the 15 s auto-defend spent its turn, while every hero beside
        // it landed a blow. It happens when the combatant list is momentarily behind —
        // the queued target has died and the replacement has not arrived — so holding the
        // order costs one frame and fires it the moment there is something to hit.
        if needs_a_target(order.kind) && target.is_none() {
            continue;
        }
        // Remember the exact skill so the sprite layer can play its clip when the
        // server echoes back the (coarse) resolution.
        match fired_skill(order.kind) {
            Some(sk) => battle.last_skill.insert(hero.clone(), sk),
            None => battle.last_skill.remove(&hero),
        };
        fire_order(&net.0, &battle_id, &hero, order.kind, target.as_deref());
        // The order is gone but the gauge is still full until the server resolves it — so
        // this hero is neither ready nor commandable for the frame or two in between (see
        // `BattleData::acting`).
        battle.acting.insert(hero.clone());
        battle.sent.insert(hero.clone(), Order { kind: order.kind, target });
        battle.ready.remove(&hero);
        battle.queued.remove(&hero);
        battle.by_auto.remove(&hero);
    }
}

/// Whether [`fire_order`] will refuse to build a command for `kind` without a target.
/// Read off the same match `fire_order` uses, so the two cannot disagree about which
/// orders are aimed — a kind that is aimed here and not there is an order held forever,
/// and one that is aimed there and not here is an order dropped forever.
pub(crate) fn needs_a_target(kind: QueuedKind) -> bool {
    match kind {
        QueuedKind::Attack => true,
        // A skill only actually needs a target if the REGISTRY says it's aimed at an
        // enemy or ally (same lookup `order_side` uses) — a self-cast skill (Second
        // Wind, Rite of Rest, ...) fires with `target: None` by design, and blanket-
        // matching every `Skill(_)` here held it in `auto_fire_queued` forever waiting
        // for a target that never arrives, permanently locking the hero out of the
        // command menu (`pick_active`/`next_commandable` skip any hero still queued).
        QueuedKind::Skill(_) => order_side(kind).is_some(),
        _ => false,
    }
}

/// The `&'static str` manifestation kind matching a dynamic `kind` string (from a
/// combatant's parsed foci), or `None` if it isn't a known manifestation.
pub(crate) fn manifest_static(kind: &str) -> Option<&'static str> {
    manifests().into_iter().find(|d| d.key == kind).map(|d| d.key)
}

/// Cast vs reinforce for a Psyker picking `kind`: reinforce if that manifestation is
/// already active on the hero, else cast. Mirrors the server's slot logic so the
/// unified menu "just reinforces" a live Focus.
pub(crate) fn manifest_verb(battle: &BattleData, hero: &str, kind: &str) -> &'static str {
    let active = battle
        .view(hero)
        .map(|v| parse_foci(&v.statuses).1)
        .unwrap_or_default();
    if active.iter().any(|(k, _)| k == kind) {
        "reinforce"
    } else {
        "cast"
    }
}

/// Act on the command row at `index`. Root/list rows come from [`menu_entries`]; the
/// dynamic Target/Revoke pages index into [`BattleMenu::rows`] (with a trailing Back).
/// Order-producing rows route through [`begin_order`], which opens the Target picker
/// when the action needs aiming.
pub(crate) fn select_entry(
    index: usize,
    menu: &mut BattleMenu,
    battle: &mut BattleData,
    class: &str,
    held: &[(String, i32)],
    roster: &crate::PartyRoster,
    tutorial_run: &mut TutorialRun,
) {
    let active = match battle.active.clone() {
        Some(a) => a,
        None => return,
    };

    // Dynamic pages: `menu.rows` then a trailing Back row.
    if matches!(menu.level, MenuLevel::Target | MenuLevel::Revoke) {
        let Some((_, value)) = menu.rows.get(index).cloned() else {
            reset_menu(menu); // the Back row (or out of range)
            return;
        };
        match menu.level {
            MenuLevel::Target => match menu.pending.clone() {
                Some((actor, kind)) => queue_order(battle, &actor, kind, Some(value), menu, tutorial_run),
                None => reset_menu(menu),
            },
            MenuLevel::Revoke => match manifest_static(&value) {
                Some(kind) => {
                    queue_order(battle, &active, QueuedKind::Focus("revoke", kind), None, menu, tutorial_run)
                }
                None => reset_menu(menu),
            },
            _ => unreachable!(),
        }
        return;
    }

    let hero_level = battle.view(&active).map(|c| c.level).unwrap_or(1);
    let spent = spent_tokens(battle, &active);
    // The held Foci are what make an aspect row appear (see `menu_entries`).
    let foci = held_foci(battle, &active);
    let adrenaline =
        battle.view(&active).map(|v| status_num(&v.statuses, "adrenaline:")).unwrap_or(0);
    let entries =
        grey_idle(battle, menu_entries(menu.level, class, hero_level, held, &spent, &foci, roster, adrenaline));
    let Some(entry) = entries.get(index) else {
        return;
    };
    // Greyed out: picking this would only get the hero refused (out of Adrenaline,
    // or a once-per-battle call already spent) — and the refusal never resolves the
    // hero's turn server-side, which is what stalled it for the rest of the fight.
    if !entry.enabled {
        return;
    }
    match entry.action {
        EntryAction::Attack => begin_order(battle, menu, &active, QueuedKind::Attack, tutorial_run),
        EntryAction::Defend => begin_order(battle, menu, &active, QueuedKind::Defend, tutorial_run),
        EntryAction::OpenSkills => open_page(menu, MenuLevel::Skills),
        EntryAction::OpenItems => open_page(menu, MenuLevel::Items),
        EntryAction::Skill(kind) => {
            begin_order(battle, menu, &active, QueuedKind::Skill(kind), tutorial_run)
        }
        EntryAction::Item(id) => begin_order(battle, menu, &active, QueuedKind::Item(id), tutorial_run),
        // Psyker: Focus opens the manifestation list; Revoke lists the live Foci.
        EntryAction::OpenManifest => open_page(menu, MenuLevel::Manifest),
        EntryAction::OpenRevoke => open_revoke_page(menu, battle, &active),
        // Cast, or reinforce if already active; begin_order aims offensive ones.
        EntryAction::Manifest(kind) => {
            let verb = manifest_verb(battle, &active, kind);
            begin_order(battle, menu, &active, QueuedKind::Focus(verb, kind), tutorial_run);
        }
        EntryAction::Hold => begin_order(battle, menu, &active, QueuedKind::Hold, tutorial_run),
        EntryAction::Flee => begin_order(battle, menu, &active, QueuedKind::Flee, tutorial_run),
        EntryAction::Back => reset_menu(menu),
    }
}

/// Build the Revoke page rows from the hero's live Foci and open it (staying at root
/// if there is nothing to revoke).
pub(crate) fn open_revoke_page(menu: &mut BattleMenu, battle: &BattleData, hero: &str) {
    let foci = battle
        .view(hero)
        .map(|v| parse_foci(&v.statuses).1)
        .unwrap_or_default();
    menu.rows = foci
        .iter()
        .filter_map(|(kind, stacks)| {
            manifests()
                .into_iter()
                .find(|d| d.key == kind.as_str())
                .map(|d| (format!("{}  x{stacks}", d.name), d.key.to_string()))
        })
        .collect();
    if menu.rows.is_empty() {
        reset_menu(menu);
    } else {
        open_page(menu, MenuLevel::Revoke);
    }
}

/// Switch the command window to a sub-page.
pub(crate) fn open_page(menu: &mut BattleMenu, level: MenuLevel) {
    menu.level = level;
    menu.cursor = 0;
    menu.dirty = true;
}

/// Number of selectable rows on the current page. Static pages come from
/// [`menu_entries`]; the dynamic Target/Revoke pages are `rows` plus a Back row.
pub(crate) fn page_len(
    menu: &BattleMenu,
    class: &str,
    hero_level: i32,
    held: &[(String, i32)],
    spent: &[String],
    foci: &[String],
) -> usize {
    match menu.level {
        MenuLevel::Target | MenuLevel::Revoke => menu.rows.len() + 1,
        // Row COUNT doesn't depend on affordability (a disabled row is still
        // counted, just inert), so an empty roster/zero adrenaline is fine here.
        level => menu_entries(level, class, hero_level, held, spent, foci, &PartyRoster::default(), 0)
            .len(),
    }
}

/// The Focus kinds a hero is holding right now, off its `focus:<kind>:<stacks>` tokens.
/// An ASPECT is only offered under a parent that is actually held, so both the row list
/// and the row COUNT (cursor wrapping) have to ask the same question.
pub(crate) fn held_foci(battle: &BattleData, hero: &str) -> Vec<String> {
    battle
        .view(hero)
        .map(|v| parse_foci(&v.statuses).1.into_iter().map(|(k, _)| k).collect())
        .unwrap_or_default()
}

/// The potions HERO `slot` is carrying — what the battle Items page may offer.
///
/// Reads that hero's pouch, never the Party Inventory: in a fight a hero can only
/// reach its own kit, so offering the party's stock here would show rows the server
/// then refuses. Who carries the heals is decided on the overworld.
pub(crate) fn held_potions(backpack: &RunBackpack, slot: usize) -> Vec<(String, i32)> {
    backpack
        .pouch(slot)
        .iter()
        .filter(|(kind, qty)| *qty > 0 && meld_proto::consumables::is_consumable(kind))
        .cloned()
        .collect()
}

/// Keyboard control for the command pages. Orders are *queued* for the active hero
/// and fire when its ATB fills. At the martial root ←/→ run the cursor along the arc around
/// that hero and ENTER/SPACE picks it; A/D/I/S/F fire Attack/Defend/Item/Skill/Flee outright.
/// TAB (or clicking another ready hero's box) switches which hero you're commanding;
/// 1-4 jump straight to a hero. In a sub-page ↑/↓ move the highlight, ENTER selects,
/// ESC backs out. A Psyker's root is a short list, navigated like a sub-page.
/// Autoplay queues each hero's class default.
/// Is one of the fight's RESULTS cards up — the tally, or a stat screen it handed off to?
///
/// One predicate rather than two checks, because both cards mean the same thing about
/// input: the fight is over, and nothing behind them may be commanded. The tally alone
/// was enough while it was the only card drawn here — the level-up screen now plays on
/// this screen too, and its own footer says `[Space] next hero`, which is precisely the
/// key `menu_keyboard` reads as ATTACK. So mashing through the stat scroll would queue an
/// order per hero behind it and pop the command window back up between the two cards.
pub(crate) fn results_showing(report: &LootReport, lu: &LevelUpQueue) -> bool {
    report.active || lu.current.is_some() || !lu.pending.is_empty()
}

pub(crate) fn menu_keyboard(
    keys: Res<ButtonInput<KeyCode>>,
    autoplay: Res<Autoplay>,
    (mut auto, panel): (ResMut<AutoBattle>, Res<TacticsPanel>),
    backpack: Res<RunBackpack>,
    report: Res<LootReport>,
    levelup: Res<LevelUpQueue>,
    roster: Res<crate::PartyRoster>,
    mut menu: ResMut<BattleMenu>,
    mut battle: ResMut<BattleData>,
    mut tutorial_run: ResMut<TutorialRun>,
    time: Res<Time>,
) {
    // The fight is already won/lost/fled — a results card is up, so no keyboard
    // shortcut should be able to queue another action behind it (see the matching
    // `show` gate in `rebuild_command_menu`).
    if results_showing(&report, &levelup) {
        return;
    }
    // The Items page offers only what the party is carrying (GR-4).
    let held = held_potions(&backpack, battle.active_slot());
    // The command menu keys off the *active hero's* class — a mixed party is
    // commanded hero by hero.
    let class = battle.active_class();
    // AUTO-BATTLE: every hero with a tactic of their own fights by it (TX-4). It gives one order at a time with a beat between, so that it is no quicker than a person
    // (TX-3). `MELD_AUTOPLAY` plays the same way with no beat.
    let autoplay = autoplay.0 && !crate::flags::auto_battle_flag();
    let tactics = battle.tactics;
    let tactic = |slot: usize| tactics.of(slot).or(autoplay.then_some(tactics::Stance::Steady));
    let waiting = battle.your_ids.iter().enumerate().any(|(slot, h)| tactic(slot).is_some() && battle.alive(h) && commandable(&battle, h));
    if waiting {
        let rehearsing = crate::flags::trials_flag().filter(|_| autoplay);
        let now = time.elapsed();
        if autoplay || now >= battle.auto_from {
            battle.auto_from = now + std::time::Duration::from_millis(tactics::BEAT_MS);
            let most = if autoplay { usize::MAX } else { 1 };
            let cost = |key: &str| roster.adrenaline_cost(key).unwrap_or(0);
            give_auto_orders(&mut battle, tactic, most, rehearsing, |slot| held_potions(&backpack, slot), cost);
        }
    }
    if autoplay {
        return;
    }
    if battle.by_auto.iter().any(|h| battle.tactic(h).is_none()) {
        battle.take_back_auto_orders();
    }
    if panel.open {
        return;
    }

    let digits = [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4];
    // A list on screen has the numbers first.
    if battle.active.is_none() || (menu.level == MenuLevel::Root && class != "psyker") {
        let theirs = (0..battle.your_ids.len().min(4)).find(|i| keys.just_pressed(digits[*i]) && battle.tactics.of(*i).is_some());
        if let Some(slot) = theirs {
            auto.party.set(Some(slot), None);
            return;
        }
    }

    // TAB switches which un-ordered, living hero the panel commands (skipping any
    // that already locked an order — those can't be changed until they act). Works
    // from anywhere and drops back to the root page.
    if keys.just_pressed(KeyCode::Tab) {
        if let Some(next) = next_commandable(&battle) {
            battle.active = Some(next);
            reset_menu(&mut menu);
        }
        return;
    }

    // Nothing to command right now (every hero committed, or none controllable):
    // the panel is hidden, so swallow the keys.
    if battle.active.is_none() {
        return;
    }

    // ESC / Backspace backs out of a sub-page.
    if (keys.just_pressed(KeyCode::Escape) || keys.just_pressed(KeyCode::Backspace))
        && menu.level != MenuLevel::Root
    {
        reset_menu(&mut menu);
        return;
    }

    // Root of a MARTIAL hero: the five verbs arced around that hero's own body
    // (`battle_radial`). ←/→ run the cursor ALONG the arc and Enter picks it; the letters
    // still fire a verb outright. (Indices match `menu_entries`' Root order: 0 Attack,
    // 1 Defend, 2 Item, 3 Skill, 4 Flee.)
    if menu.level == MenuLevel::Root && class != "psyker" {
        // Jump straight to a hero by number (only a commandable one).
        for (i, key) in digits.iter().enumerate() {
            if i < battle.your_ids.len() && keys.just_pressed(*key) {
                let h = battle.your_ids[i].clone();
                if asks(&battle, &h) {
                    battle.active = Some(h);
                    reset_menu(&mut menu);
                }
                return;
            }
        }
        // ⚠️ **FLEE IS NOT ON AN ARROW ANY MORE.** `swallow_the_key_you_walked_in_on` exists
        // because walking into a creature holding south ENDED the fight before the player had
        // looked at the screen. An arc has one axis, so the direction keys move the highlight
        // and the only way to leave a fight is to say so — `F`, or the chip.
        if keys.just_pressed(KeyCode::ArrowLeft) {
            menu.cursor = crate::battle_radial::step_cursor(menu.cursor, -1);
        }
        if keys.just_pressed(KeyCode::ArrowRight) {
            menu.cursor = crate::battle_radial::step_cursor(menu.cursor, 1);
        }
        let pick = if keys.just_pressed(KeyCode::KeyS) {
            Some(3) // Skill
        } else if keys.just_pressed(KeyCode::KeyI) {
            Some(2) // Item
        } else if keys.just_pressed(KeyCode::KeyD) {
            Some(1) // Defend
        } else if keys.just_pressed(KeyCode::KeyF) {
            Some(4) // Flee
        } else if keys.just_pressed(KeyCode::KeyA) {
            Some(0) // Attack
        } else if keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space) {
            Some(menu.cursor) // whatever the arc is pointing at (Attack at rest)
        } else {
            None
        };
        if let Some(i) = pick {
            menu.cursor = i;
            select_entry(i, &mut menu, &mut battle, &class, &held, &roster, &mut tutorial_run);
        }
        return;
    }

    // Sub-page (or a Psyker's list root): ↑/↓ move the highlight, digits jump to a
    // row, ENTER/SPACE selects.
    let hero_level = battle.active_level();
    let spent = battle.active.clone().map(|a| spent_tokens(&battle, &a)).unwrap_or_default();
    let foci = battle.active.clone().map(|a| held_foci(&battle, &a)).unwrap_or_default();
    let n = page_len(&menu, &class, hero_level, &held, &spent, &foci).max(1);
    // ⚠️ **AIMING IS SIDEWAYS, because the things being aimed at stand in a ROW.** Every
    // other sub-page is a vertical list and ↑/↓ is right for it; the Target page is no longer
    // a list at all, it is the arena, and its options are laid out left to right across the
    // field. Both axes move the cursor rather than only the correct one — a player who
    // reaches for ↓ on the page that used to be a list should not find the keys dead.
    let (back, fwd) = if menu.level == MenuLevel::Target {
        (
            keys.just_pressed(KeyCode::ArrowUp) || keys.just_pressed(KeyCode::ArrowLeft),
            keys.just_pressed(KeyCode::ArrowDown) || keys.just_pressed(KeyCode::ArrowRight),
        )
    } else {
        (keys.just_pressed(KeyCode::ArrowUp), keys.just_pressed(KeyCode::ArrowDown))
    };
    if fwd {
        menu.cursor = (menu.cursor + 1) % n;
    }
    if back {
        menu.cursor = (menu.cursor + n - 1) % n;
    }
    for (i, key) in digits.iter().enumerate() {
        if i < n && keys.just_pressed(*key) {
            menu.cursor = i;
            select_entry(i, &mut menu, &mut battle, &class, &held, &roster, &mut tutorial_run);
            return;
        }
    }
    if keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space) {
        select_entry(menu.cursor, &mut menu, &mut battle, &class, &held, &roster, &mut tutorial_run);
    }
}

/// Mouse/touch: pressing a command row queues it for the active hero, and HOVERING one
/// moves the cursor onto it.
///
/// **THE DESCRIPTION FOLLOWS THE CURSOR, SO THE CURSOR HAS TO FOLLOW THE MOUSE.** The panel
/// already draws the registry's prose and the magnitudes the server resolved for whichever
/// row `menu.cursor` is on — and the cursor could only be moved with the arrow keys, so a
/// player reading the menu with a mouse got the description of a row their pointer was
/// nowhere near. Reported from play as having no idea what any ability does.
///
/// ⚠️ It is the SAME cursor rather than a second hover-cursor beside it, which is what keeps
/// the highlight, the tooltip and [Enter] from disagreeing about which row is being asked
/// about. A second piece of state here is the "two hand-written lists" trap one screen over.
pub(crate) fn menu_click(
    backpack: Res<RunBackpack>,
    roster: Res<crate::PartyRoster>,
    mut menu: ResMut<BattleMenu>,
    mut battle: ResMut<BattleData>,
    pressed_rows: Query<&MenuRow, Added<Pressed>>,
    hovered_rows: Query<(&Hovered, &MenuRow), Changed<Hovered>>,
    mut tutorial_run: ResMut<TutorialRun>,
) {
    let pressed = pressed_rows.iter().last().map(|row| row.index);
    let hovered = hovered_rows.iter().filter(|(h, _)| h.get()).last().map(|(_, row)| row.index);
    // A press wins: it carries its own cursor move below, and the pointer is over the row
    // it is pressing anyway.
    if let Some(index) = hovered.filter(|_| pressed.is_none()) {
        if menu.cursor != index {
            menu.cursor = index;
        }
    }
    if let Some(index) = pressed {
        menu.cursor = index;
        let class = battle.active_class();
        let held = held_potions(&backpack, battle.active_slot());
        select_entry(index, &mut menu, &mut battle, &class, &held, &roster, &mut tutorial_run);
    }
}

/// Mouse/touch: tapping a party HUD cell makes that hero the one being commanded —
/// the touch-friendly counterpart to TAB. Only a hero that is actually waiting on you can
/// be picked ([`commandable`]: gauge full, no order locked in), and only from the root page
/// (so it never hijacks a target pick). Switching drops back to the root page for the newly
/// focused hero.
pub(crate) fn party_select_click(
    mut menu: ResMut<BattleMenu>,
    mut battle: ResMut<BattleData>,
    cells: Query<&PartyCellButton, Added<Pressed>>,
) {
    if menu.level != MenuLevel::Root {
        return;
    }
    let mut pick = None;
    for cell in &cells {
        pick = Some(cell.id.clone());
    }
    if let Some(id) = pick {
        if battle.your_ids.contains(&id) && asks(&battle, &id) {
            battle.active = Some(id);
            reset_menu(&mut menu);
        }
    }
}

/// Rebuild the floating command panel. It's shown ONLY while a hero needs orders
/// (`battle.active` is set) — once every ready hero has locked an action the panel
/// vanishes, so it never just sits on screen or covers the fight. It draws every page that is
/// a LIST: a Psyker's root, and Skill/Item/Target/Revoke for everybody. A martial hero's root
/// is the arc around its own body and is drawn by `battle_radial`, which this stands down for.
/// The panel is rebuilt only when its signature (shown? · which hero · which page)
/// changes, so a button's `Pressed`/`Hovered` survives across frames within one state.
pub(crate) fn rebuild_command_menu(
    mut commands: Commands,
    battle: Res<BattleData>,
    backpack: Res<RunBackpack>,
    report: Res<LootReport>,
    levelup: Res<LevelUpQueue>,
    mut menu: ResMut<BattleMenu>,
    roster: Res<crate::PartyRoster>,
    existing: Query<Entity, With<CommandWindow>>,
    tutorial_run: Res<TutorialRun>,
) {
    // The fight is over the moment a results card is up — hidden here rather than left
    // to decay naturally, since `battle.active` isn't cleared until the NEXT battle
    // starts and would otherwise keep Attack/Flee live and clickable on top of the
    // summary. Hiding the WINDOW is also what stops `menu_click`: with no rows spawned
    // there is no button to press, so the click path needs no guard of its own.
    // ⚠️ **AND THE TARGET PAGE DRAWS NOTHING AT ALL.** Aiming is done on the bodies now
    // (`highlight_target`): every legal target wears an orb in the order's own colour and the
    // cursor's one burns brightest. The panel it replaces was a column of
    // `Bog Stinger  31/48` rows — a second, worse copy of facts already written on the
    // creature itself, printed on top of the creature itself.
    let show = battle.active.is_some()
        && !results_showing(&report, &levelup)
        && menu.level != MenuLevel::Target;
    let level = menu.level;
    let active_id = battle.active.clone().unwrap_or_default();
    let sig = format!(
        "{show}|{active_id}|{level:?}|{}|{:?}|{:?}",
        menu.rows.len(),
        tutorial_run.step,
        tutorial_run.battle_intro
    );
    if !menu.dirty && sig == menu.sig {
        return;
    }
    menu.dirty = false;
    menu.sig = sig;
    for e in &existing {
        commands.entity(e).despawn();
    }
    // Hidden: nothing to command right now. Leave the screen clear.
    if !show {
        return;
    }
    // ONE OF THE TWO DRAWS THE PAGE. A martial hero's root is the arc around its own body
    // (`battle_radial`), so the panel stands down rather than answering the same question a
    // second time in a second place.
    if crate::battle_radial::radial_root(&battle, &menu) {
        return;
    }
    let class = battle.active_class();
    let is_psyker = class == "psyker";
    let hero_level = battle.active_level();
    let spent = spent_tokens(&battle, &active_id);
    let foci = held_foci(&battle, &active_id);
    let commanding = battle.hero_label(&active_id);
    let can_switch = next_commandable(&battle).is_some();
    // Hunter only: current banked Adrenaline, checked against `roster`'s per-skill
    // costs so a row the hero can't currently afford greys out (see `menu_entries`).
    let active_adrenaline =
        battle.view(&active_id).map(|v| status_num(&v.statuses, "adrenaline:")).unwrap_or(0);

    let gold = Color::srgb(1.0, 0.85, 0.45);

    // Row label + enabled state + Adrenaline cost (if any) for the list renderer:
    // the dynamic Target/Revoke pages draw from `menu.rows` (+ a Back row, always
    // enabled, never costed); every other page comes from `menu_entries`, whose
    // `enabled` says whether picking this row would only get the hero refused (see
    // `select_entry`'s matching guard) and whose `adrenaline_cost` — when > 0 — is
    // shown as a right-aligned "N AP" badge so the cost to build toward reads at a
    // glance instead of only living in the tooltip below.
    let rows: Vec<(String, bool, Option<i32>)> = match level {
        MenuLevel::Target | MenuLevel::Revoke => menu
            .rows
            .iter()
            .map(|(l, _)| l.clone())
            .chain(std::iter::once("Back".to_string()))
            .map(|l| (l, true, None))
            .collect(),
        _ => grey_idle(&battle, menu_entries(
            level,
            &class,
            hero_level,
            &held_potions(&backpack, battle.active_slot()),
            &spent,
            &foci,
            &roster,
            active_adrenaline,
        ))
            .into_iter()
            .map(|e| (e.label, e.enabled, e.adrenaline_cost.filter(|c| *c > 0)))
            .collect(),
    };
    // The selected row's tooltip. An ability nobody can read is an ability nobody
    // presses, so the description rides under the list — from the shared registry,
    // which is also what the server gates on.
    // The registry's prose, then the numbers the server resolved from balance. "Spends
    // Adrenaline" is not a decision; "40 of 100 Adrenaline (25 per Attack)" is.
    let (tooltip, magnitudes): (String, String) = match level {
        MenuLevel::Target | MenuLevel::Revoke => (String::new(), String::new()),
        _ => menu_entries(
            level,
            &class,
            hero_level,
            &held_potions(&backpack, battle.active_slot()),
            &spent,
            &foci,
            &roster,
            active_adrenaline,
        )
            .get(menu.cursor)
            .map(|e| {
                let numbers = match e.action {
                    EntryAction::Item(kind) => roster.supply_effect(kind).to_string(),
                    _ => roster.effect(e.action.skill_key().unwrap_or_default()).to_string(),
                };
                (e.tooltip.clone(), numbers)
            })
            .unwrap_or_default(),
    };

    // A single glass panel (header + body) centred above the party HUD row (which
    // sits at bottom:10, height 92 → top ≈ 102). Anchoring the panel at bottom:112
    // keeps a clear gap so the controls never overlap the hero boxes.
    commands
        .spawn((
            CommandWindow,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                right: Val::Px(0.0),
                bottom: Val::Px(112.0),
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::Center,
                ..default()
            },
        ))
        .with_children(|w| {
            w.spawn((
                Node {
                    border_radius: BorderRadius::all(Val::Px(12.0)),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(6.0),
                    padding: UiRect::axes(Val::Px(14.0), Val::Px(10.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    ..default()
                },
                BorderColor::all(glass::EDGE_SOFT),
                BackgroundColor(glass::GLASS_THIN),
            ))
            .with_children(|panel| {
                // Header: who you're commanding (+ a Tab hint when another ready hero
                // is waiting). Keeps the multi-ready case legible.
                panel
                    .spawn(Node {
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(8.0),
                        margin: UiRect::bottom(Val::Px(2.0)),
                        ..default()
                    })
                    .with_children(|h| {
                        h.spawn((
                            Text::new(commanding),
                            TextFont { font_size: FontSize::Px(15.0), ..default() },
                            TextColor(gold),
                        ));
                        if can_switch {
                            h.spawn((
                                Text::new("[Tab] switch".to_string()),
                                TextFont { font_size: FontSize::Px(12.0), ..default() },
                                TextColor(Color::srgb(0.6, 0.66, 0.8)),
                            ));
                        }
                    });

                // A Psyker's held Foci, spelled out. The party HUD shows them as
                // two-letter tags in slot order, which is fine once you know the
                // class and unreadable before then — this is the hero you are
                // actually commanding, so it gets full names, stack counts, and what
                // each one is doing every turn.
                if is_psyker {
                    let held: Vec<(String, u8)> = battle
                        .view(&active_id)
                        .map(|v| parse_foci(&v.statuses).1)
                        .unwrap_or_default();
                    let line = if held.is_empty() {
                        "Holding nothing — a Focus fires every turn you keep it".to_string()
                    } else {
                        held.iter()
                            .map(|(k, st)| {
                                let name = meld_proto::skills::pretty_skill(k);
                                if *st > 1 {
                                    format!("{name} x{st}")
                                } else {
                                    name
                                }
                            })
                            .collect::<Vec<_>>()
                            .join(" · ")
                    };
                    panel.spawn((
                        Text::new(line),
                        TextFont { font_size: FontSize::Px(12.0), ..default() },
                        TextColor(Color::srgb(0.78, 0.62, 1.0)),
                    ));
                    if !held.is_empty() {
                        panel.spawn((
                            Text::new("each fires again every turn it is held".to_string()),
                            TextFont { font_size: FontSize::Px(10.0), ..default() },
                            TextColor(glass::DIM),
                        ));
                    }
                }
                {
                    let header: &str = match level {
                        MenuLevel::Root => "ACTIONS", // Psyker root list
                        MenuLevel::Skills => "SKILL",
                        MenuLevel::Items => "ITEM",
                        MenuLevel::Manifest => "FOCUS",
                        MenuLevel::Revoke => "REVOKE",
                        MenuLevel::Target => "TARGET",
                    };
                    panel
                        .spawn(Node {
                            width: Val::Px(230.0),
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(2.0),
                            ..default()
                        })
                        .with_children(|list| {
                            list.spawn((
                                Text::new(header),
                                TextFont { font_size: FontSize::Px(13.0), ..default() },
                                TextColor(Color::srgb(0.95, 0.85, 0.5)),
                                Node {
                                    margin: UiRect::bottom(Val::Px(4.0)),
                                    ..default()
                                },
                            ));
                            for (i, (label, row_enabled, cost)) in rows.iter().enumerate() {
                                // Greyed out AND non-interactive: a skill the hero can't
                                // currently afford (or a spent once-per-battle call) has
                                // no `Button`, so it is never `Pickable` and never
                                // pressed — clicking it is structurally impossible, and
                                // `select_entry` refuses it too (keyboard Enter/digits).
                                let row_enabled = *row_enabled;
                                let text_color =
                                    if row_enabled { Color::srgb(0.9, 0.93, 1.0) } else { glass::DIM };
                                let mut row = list.spawn((
                                    MenuRow { index: i },
                                    Node {
                                        border_radius: BorderRadius::all(Val::Px(3.0)),
                                        width: Val::Percent(100.0),
                                        flex_direction: FlexDirection::Row,
                                        align_items: AlignItems::Center,
                                        justify_content: JustifyContent::SpaceBetween,
                                        padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
                                        ..default()
                                    },
                                    BackgroundColor(Color::NONE),
                                ));
                                if row_enabled {
                                    row.insert(Button);
                                }
                                row.with_children(|r| {
                                    r.spawn((
                                        Text::new(label.clone()),
                                        TextFont { font_size: FontSize::Px(18.0), ..default() },
                                        TextColor(text_color),
                                    ));
                                    // The Adrenaline cost, right-aligned by `SpaceBetween`
                                    // (the row's only other child) — "N AP" so the amount
                                    // to build toward reads without opening the tooltip.
                                    if let Some(cost) = cost {
                                        r.spawn((
                                            Text::new(format!("{cost} AP")),
                                            TextFont { font_size: FontSize::Px(14.0), ..default() },
                                            TextColor(if row_enabled { glass::DIM } else { text_color }),
                                        ));
                                    }
                                });
                            }
                            if !tooltip.is_empty() {
                                list.spawn((
                                    Text::new(tooltip.clone()),
                                    TextFont { font_size: FontSize::Px(12.0), ..default() },
                                    TextColor(glass::DIM),
                                    Node {
                                        margin: UiRect::top(Val::Px(6.0)),
                                        max_width: Val::Px(230.0),
                                        ..default()
                                    },
                                ));
                            }
                            // The magnitudes get their own gold line: run into the prose
                            // at the same weight they read as one long sentence, and the
                            // number — the part that decides between two rows — is what
                            // gets skipped.
                            if !magnitudes.is_empty() {
                                list.spawn((
                                    Text::new(magnitudes.clone()),
                                    TextFont { font_size: FontSize::Px(12.0), ..default() },
                                    TextColor(glass::TITLE),
                                    Node {
                                        margin: UiRect::top(Val::Px(3.0)),
                                        max_width: Val::Px(230.0),
                                        ..default()
                                    },
                                ));
                            }
                        });
                }
            });
        });
}

/// Marks the tutorial's paced command-menu explainer card (Attack → Defend →
/// Skill → Flee, one at a time, on the tutorial's first fight).
#[derive(Component)]
pub(crate) struct BattleIntroRoot;
#[derive(Component)]
pub(crate) struct BattleIntroNextBtn;
#[derive(Component)]
pub(crate) struct BattleIntroSkipBtn;

const BATTLE_INTRO_SEQUENCE: [BattleIntroStep; 9] = [
    BattleIntroStep::TurnBar,
    BattleIntroStep::Rings,
    BattleIntroStep::Attack,
    BattleIntroStep::Defend,
    BattleIntroStep::Item,
    BattleIntroStep::Skill,
    BattleIntroStep::Flee,
    BattleIntroStep::Aim,
    BattleIntroStep::Auto,
];

impl BattleIntroStep {
    /// The orders are explained on the wheel, which is only up on a hero's own turn, so the
    /// fight runs from the health rings until one comes round.
    pub(crate) fn can_be_shown(self, battle: &BattleData) -> bool {
        matches!(self, Self::TurnBar | Self::Rings) || battle.active.is_some()
    }
}

fn battle_intro_text(step: BattleIntroStep) -> &'static str {
    match step {
        BattleIntroStep::TurnBar => {
            "The bar across the top is who acts next. Icons slide right as they charge (foes \
             above the line, your party below) and act when they reach GO. This fight waits \
             while you read. Others won't, unless I stop them."
        }
        BattleIntroStep::Rings => {
            "The ring at each fighter's feet is its health: green is what is left, red is what \
             has been lost."
        }
        BattleIntroStep::Attack => {
            "Attack — always available, no cost. Your basic hit. Orders sit on the wheel at your \
             hero's feet: arrows and Enter, or click."
        }
        BattleIntroStep::Defend => {
            "Defend — braces: halves the next hit, and your next turn comes round sooner."
        }
        BattleIntroStep::Item => {
            "Item — drinks or throws something this hero carries. A Bloom Salve heals. What is \
             gone is gone, so save them for when you need them."
        }
        BattleIntroStep::Skill => "Skill — spends your class's own resource for a stronger move.",
        BattleIntroStep::Flee => "Flee — pulls your whole party out of the fight together.",
        BattleIntroStep::Aim => {
            "With more than one foe you pick the target in the arena: arrows move the marker, \
             Enter strikes, Esc backs out."
        }
        BattleIntroStep::Auto => {
            "Press T for auto-battle: your heroes fight on their own until you press T again. Press G \
             to choose how each of them fights."
        }
    }
}

/// The first tutorial battle's paced, one-at-a-time walkthrough of the command
/// menu. A small card only — no scrim, so the tile `rebuild_command_menu`
/// highlights (per `TutorialRun.battle_intro`) stays visible underneath.
pub(crate) fn battle_intro_card(
    mut commands: Commands,
    tutorial_run: Res<TutorialRun>,
    battle: Res<BattleData>,
    wa: Option<Res<WorldAssets>>,
    root_q: Query<Entity, With<BattleIntroRoot>>,
) {
    let Some(step) = tutorial_run.battle_intro.filter(|s| s.can_be_shown(&battle)) else {
        for e in &root_q {
            commands.entity(e).despawn();
        }
        return;
    };
    for e in &root_q {
        commands.entity(e).despawn();
    }
    let at = BATTLE_INTRO_SEQUENCE.iter().position(|s| *s == step).unwrap_or(0);
    let is_last = at + 1 == BATTLE_INTRO_SEQUENCE.len();
    commands
        .spawn((
            BattleIntroRoot,
            GlobalZIndex(900),
            Node {
                position_type: PositionType::Absolute,
                // Below the charging line, which owns the top of the battle screen: this
                // card explains the command menu and would otherwise sit on top of the one
                // readout that says why the menu just appeared.
                top: Val::Px(112.0),
                // At the side: the middle is the foe it is about.
                left: Val::Px(24.0),
                right: Val::Px(0.0),
                align_items: AlignItems::Center,
                ..default()
            },
        ))
        .with_children(|root| {
            root.spawn(glass::panel_capped(Val::Percent(70.0), Val::Px(460.0)))
                .with_children(|p| {
                    p.spawn(glass::text(
                        format!("Your First Fight   {} / {}", at + 1, BATTLE_INTRO_SEQUENCE.len()),
                        12.0,
                        glass::DIM,
                    ));
                    crate::guide::speak(p, wa.as_deref(), battle_intro_text(step), 15.0);
                    p.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        column_gap: Val::Px(12.0),
                        justify_content: JustifyContent::FlexEnd,
                        margin: UiRect::top(Val::Px(6.0)),
                        ..default()
                    })
                    .with_children(|row| {
                        row.spawn((Button, BattleIntroSkipBtn, glass::chip(false)))
                            .with_children(|b| {
                                b.spawn(glass::text("Skip", 14.0, glass::TEXT));
                            });
                        row.spawn((Button, BattleIntroNextBtn, glass::chip(true)))
                            .with_children(|b| {
                                b.spawn(glass::text(
                                    if is_last { "Got it" } else { "Next" },
                                    14.0,
                                    glass::TITLE,
                                ));
                            });
                    });
                });
        });
}

fn battle_intro_advance(tutorial_run: &mut TutorialRun) {
    let Some(step) = tutorial_run.battle_intro else { return };
    let next = BATTLE_INTRO_SEQUENCE.iter().position(|s| *s == step).map(|i| i + 1);
    tutorial_run.battle_intro = next.and_then(|i| BATTLE_INTRO_SEQUENCE.get(i).copied());
}

/// Next/Skip clicks.
pub(crate) fn battle_intro_buttons(
    mut tutorial_run: ResMut<TutorialRun>,
    next_q: Query<(), (With<BattleIntroNextBtn>, Added<Pressed>)>,
    skip_q: Query<(), (With<BattleIntroSkipBtn>, Added<Pressed>)>,
) {
    if !skip_q.is_empty() {
        tutorial_run.battle_intro = None;
        return;
    }
    if !next_q.is_empty() {
        battle_intro_advance(&mut tutorial_run);
    }
}

/// Keyboard twin: Enter/Space advances (or finishes, on the last step),
/// Escape skips straight to normal battle input.
pub(crate) fn battle_intro_keyboard(
    keys: Res<ButtonInput<KeyCode>>,
    battle: Res<BattleData>,
    mut tutorial_run: ResMut<TutorialRun>,
) {
    if !tutorial_run.battle_intro.is_some_and(|s| s.can_be_shown(&battle)) {
        return;
    }
    if keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space) {
        battle_intro_advance(&mut tutorial_run);
    } else if keys.just_pressed(KeyCode::Escape) {
        tutorial_run.battle_intro = None;
    }
}

/// Highlight the cursor tile/row (and hover). Cross tiles keep a dark base so
/// they read as buttons; list rows fall back to transparent.
pub(crate) fn style_command_menu(
    menu: Res<BattleMenu>,
    // The arc around the acting hero styles itself (`battle_radial::style_radial`): its chips
    // stand over the fight rather than inside a panel, so they may never fall to transparent.
    mut rows: Query<
        (&MenuRow, &Hovered, Has<Pressed>, &mut BackgroundColor),
        Without<crate::battle_radial::RadialChip>,
    >,
) {
    // Cross tiles keep a faint glass base so they read as buttons; list rows are
    // transparent until hovered/selected.
    let base = if menu.level == MenuLevel::Root {
        glass::GLASS_THIN
    } else {
        Color::NONE
    };
    for (row, hovered, pressed, mut bg) in &mut rows {
        let selected = row.index == menu.cursor;
        *bg = BackgroundColor(if pressed || selected {
            glass::ACTIVE // translucent gold selection
        } else if hovered.get() {
            Color::srgba(0.5, 0.6, 0.9, 0.25)
        } else {
            base
        });
    }
}

/// Linear blend from `a` to `b` by `t` (0→a, 1→b), in sRGB — for quick UI fades.
pub(crate) fn lerp_color(a: Color, b: Color, t: f32) -> Color {
    let (a, b, t) = (a.to_srgba(), b.to_srgba(), t.clamp(0.0, 1.0));
    Color::srgb(
        a.red + (b.red - a.red) * t,
        a.green + (b.green - a.green) * t,
        a.blue + (b.blue - a.blue) * t,
    )
}

/// Immediate-mode enemy HUD: a compact name + HP bar floated in screen space
/// **under each enemy's 3D sprite** (projected from the arena each frame), so the
/// health reads on the creature itself instead of a detached row of chips. The bar
/// flashes white when the enemy is struck and its name goes gold while it's the
/// current target (matching the sprite's shimmer).
#[allow(clippy::too_many_arguments)]
/// Marker for the spectator banner's root.
#[derive(Component)]
pub(crate) struct WatchBanner;

/// Look away from a watched fight (`SOC-3`). [V] toggles (the same key that opened it) and
/// [Esc] backs out, because backing out of a screen is [Esc] everywhere else in this
/// client.
///
/// The client never leaves optimistically: it asks, and the server's `battle.watch_ended`
/// is what takes the screen down. A stop the server refused would otherwise strand a
/// half-left battle screen with a live feed still pouring into it.
pub(crate) fn watch_keyboard(
    keys: Res<ButtonInput<KeyCode>>,
    battle: Res<BattleData>,
    watching: Res<crate::spectate::Watching>,
    net: NonSend<crate::NetRes>,
) {
    if !battle.spectating || watching.name.is_some() {
        return;
    }
    if keys.just_pressed(KeyCode::KeyV) || keys.just_pressed(KeyCode::Escape) {
        net.0.send(crate::net::ClientCmd::StopWatching);
    }
}

/// The banner over a WATCHED fight (`SOC-3`), and the key that leaves it.
///
/// Everything else on the battle screen already degrades correctly for a watcher — the
/// command menu, the party strip and the hero keys all key off `your_ids`, which is empty
/// — so what is missing is not a suppression but a STATEMENT: without it a spectator sees
/// a fight, no menu, and no way out, which reads as the game having hung. Immediate-mode:
/// a pure display with nothing to preserve across frames.
pub(crate) fn render_watch_banner(
    mut commands: Commands,
    battle: Res<BattleData>,
    watching: Res<crate::spectate::Watching>,
    existing: Query<Entity, With<WatchBanner>>,
) {
    let theirs = battle.spectating && watching.name.is_none();
    if !battle.is_changed() && (existing.is_empty() == !theirs) {
        return; // drawn state already matches — see `render_enemy_panel`
    }
    for e in &existing {
        commands.entity(e).despawn();
    }
    if !theirs {
        return;
    }
    commands
        .spawn((
            WatchBanner,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                // UNDER the charging line, which owns the top of the battle screen now — a
                // watcher wants to read who goes next as much as a fighter does.
                top: Val::Px(112.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(3.0),
                ..default()
            },
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    border_radius: BorderRadius::all(Val::Px(8.0)),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(2.0),
                    padding: UiRect::axes(Val::Px(18.0), Val::Px(7.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    ..default()
                },
                BackgroundColor(glass::GLASS_THIN),
                BorderColor::all(glass::EDGE_SOFT),
            ))
            .with_children(|p| {
                p.spawn(glass::text("WATCHING".to_string(), 20.0, glass::DIM));
                p.spawn(glass::text(
                    "not your fight - [V] or [Esc] to look away".to_string(),
                    14.0,
                    glass::DIM,
                ));
            });
        });
}

/// **THE NUMBER GOES IN THE BAR.** Every living combatant's HP is written INTO the stroke of
/// its own feet ring, a glyph at a time along the arc nearest the camera, so the digits and
/// the bar describing them are one object lying on one piece of ground.
///
/// ⚠️ **ONE SYSTEM FOR BOTH SIDES.** Heroes and creatures had separate readouts in separate
/// places, which is how a party of four and a pack of five ended up with nine bars around the
/// edges of a fight happening in the middle. Everything with a body gets the same label at
/// the same spot relative to its own feet.
pub(crate) fn render_ring_labels(
    mut commands: Commands,
    battle: Res<BattleData>,
    hitfx: Res<HitFx>,
    feel: Res<BattleFeel>,
    menu: Res<BattleMenu>,
    target: Res<BattleTarget>,
    cam_q: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    actors: Query<(&BattleActor, &GlobalTransform)>,
    rings: Query<(&battle_rings::CombatantRing, &GlobalTransform)>,
    existing: Query<Entity, With<BattleScene>>,
    cam_moved: Query<(), (With<Camera3d>, Changed<GlobalTransform>)>,
    actors_moved: Query<(), (With<BattleActor>, Changed<GlobalTransform>)>,
    rings_moved: Query<(), (With<battle_rings::CombatantRing>, Changed<GlobalTransform>)>,
) {
    // REBUILD ON CHANGE, NOT ON FRAME — see the note this replaced: everything drawn here is
    // read from these inputs, so when none of them moved, last frame's nodes are exactly
    // right and tearing them down re-runs layout and glyph shaping for nothing.
    if !(existing.is_empty()
        || battle.is_changed()
        || hitfx.is_changed()
        || feel.is_changed()
        || menu.is_changed()
        || target.is_changed()
        || !cam_moved.is_empty()
        || !actors_moved.is_empty()
        || !rings_moved.is_empty())
    {
        return;
    }
    for e in &existing {
        commands.entity(e).despawn();
    }
    let Some((cam, cam_tf)) = cam_q.iter().next() else { return };
    let focus = highlight_focus(&battle, &menu, &target);
    commands
        .spawn((
            BattleScene,
            Node { width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() },
        ))
        .with_children(|p| {
            for c in battle.combatants.iter().filter(|c| c.hp > 0) {
                let Some((_, gt)) = actors.iter().find(|(a, _)| a.id == c.id) else { continue };
                // THE NUMBER IS WRITTEN INTO THE RING, ALONG ITS OWN CURVE. A pill hanging
                // under the body is a second object to read; digits lying in the stroke are
                // part of the bar they are describing, and they foreshorten with the ground
                // exactly as the ring does.
                //
                // ⚠️ **ANCHORED ON THE RING, NOT ON THE ACTOR.** The ring follows the body's
                // lunge (`ring_follows_body`) and the actor ROOT does not move at all, so
                // projecting from the root writes the number where the bar used to be for the
                // whole of every swing. The ring's own `GlobalTransform` is the one place
                // that already knows where it ended up.
                let base = rings
                    .iter()
                    .find(|(r, _)| r.id == c.id)
                    .map(|(_, rt)| rt.translation())
                    .unwrap_or_else(|| gt.translation());
                let centre = Vec3::new(base.x, base.y + RING_TEXT_LIFT, base.z);
                let Some(front) = (cam_tf.translation() - centre).with_y(0.0).try_normalize()
                else {
                    continue;
                };
                // The tube's own surface as the camera sees it — its centre-line pushed one
                // minor radius straight AT the viewer, outward and upward together in
                // proportions that change with the pitch.
                //
                // ⚠️ **THIS IS ALL THAT IS LEFT OF AIMING TEXT AT A TUBE, AND IT ONLY SIZES A
                // NAME NOW.** It used to place the HP digits, through three failed attempts —
                // a constant height, a bigger constant, then this — because the offset is a
                // DIRECTION rather than a height and nothing shorter is correct at every
                // camera angle. The digits are decals printed onto the tube itself
                // (`ring_digits`), so none of this decides where they land any more; the arc's
                // projected scale is kept only to size the name plate in proportion to the
                // ring it is standing in.
                let to_cam = (cam_tf.translation() - centre).normalize_or_zero();
                let reach = battle_rings::RING_MINOR * 1.15;
                let surface_out = to_cam.with_y(0.0).length() * reach;
                let surface_up = to_cam.y * reach;
                let band = centre + Vec3::Y * surface_up;
                let radius = battle_rings::TEXT_RADIUS + surface_out;
                let project = |theta: f32| {
                    let dir = Quat::from_rotation_y(theta) * front;
                    cam.world_to_viewport(cam_tf, band + dir * radius)
                        .ok()
                        .map(|v| Vec2::new(v.x, v.y))
                };
                let Some(px_per_rad) = battle_rings::arc_scale(project) else { continue };
                // Sized off the ring's own on-screen size, so a creature at the back of the
                // arena gets a number in proportion to the bar it is written on instead of a
                // fixed one that swallows it.
                // ⚠️ **AND BIG ENOUGH TO BE THE READOUT.** The ceiling was 21px, which on a
                // body near the camera left the number smaller than the tube carrying it — a
                // health bar whose number is the faintest thing on it.
                let fs = (px_per_rad * 0.205).clamp(11.0, 26.0);
                let is_target = focus.as_deref() == Some(c.id.as_str());
                let mine = battle.ours(&c.id);
                let commanding_name = battle.hero_label(&c.id);
                // WHOSE BODY THIS IS, INSIDE THE CIRCLE — **ONLY WHILE IT IS THE ONE BEING
                // POINTED AT.** The ring's interior belongs to exactly one fighter and sits
                // where the eye already is, which is why the name goes there rather than on a
                // plate over the head. But a name on EVERY body is nine labels around a fight
                // happening in the middle — the same crowding the old HUD row was, drawn one
                // layer down. A name answers "which one is this", and that question is only
                // ever live for the body you are choosing.
                // ⚠️ **AND NOT TWICE.** The wheel's caption already names the hero being
                // commanded, so drawing it in that hero's circle as well is the same word in
                // two places a hand's width apart. The circle names the body you are POINTING
                // AT, which is the one question the caption does not answer.
                let named = is_target && battle.active.as_deref() != Some(c.id.as_str());
                // ⚠️ **BEHIND THE FEET, NOT IN FRONT OF THEM.** Three things want the
                // front-bottom of the same body — the HP digits on the band, the command
                // wheel's near wedge, and this — and on screen they stack into one unreadable
                // pile. The inside-back of the circle is the only part of that disc nothing
                // else claims, and a UI plate draws over the sprite standing in it anyway.
                let name_at = named
                    .then(|| {
                        cam.world_to_viewport(
                            cam_tf,
                            centre - front * (battle_rings::TEXT_RADIUS * 0.44),
                        )
                        .ok()
                    })
                    .flatten();
                if let Some(name_at) = name_at {
                    let nfs = (fs * 0.9).max(12.0);
                    let w = nfs * 0.62 * (commanding_name.chars().count() as f32) + 10.0;
                    p.spawn((
                        Node {
                            border_radius: BorderRadius::all(Val::Px(nfs * 0.45)),
                            position_type: PositionType::Absolute,
                            left: Val::Px(name_at.x - w * 0.5),
                            top: Val::Px(name_at.y - nfs * 0.7),
                            width: Val::Px(w),
                            justify_content: JustifyContent::Center,
                            padding: UiRect::axes(Val::Px(4.0), Val::Px(0.0)),
                            ..default()
                        },
                        // A plate, because the inside of the ring is bare ground: the name is
                        // the one thing here NOT painted on the stroke, so it carries its own.
                        BackgroundColor(Color::srgba(0.03, 0.04, 0.07, 0.86)),
                    ))
                    .with_children(|n| {
                        n.spawn((
                            Text::new(commanding_name.clone()),
                            TextFont { font_size: FontSize::Px(nfs), ..default() },
                            TextColor(battle_rings::ring_color(c, mine).mix(&Color::WHITE, 0.5)),
                        ));
                    });
                }
                // ⚠️ **THE DIGITS ARE NOT DRAWN HERE ANY MORE.** They were two passes of
                // screen-space glyphs — a dark one a fifth larger behind a light one — laid
                // along the ring's PROJECTED arc, which meant every property the number should
                // have had for free was a calculation that could be wrong, and this whole
                // system had to be torn down and rebuilt whenever the camera or any body
                // moved. They are `ForwardDecal`s printed onto the tube itself now
                // (`ring_digits`), so they take the curve from the tube and hold still in the
                // world. What is left here is the NAME plate, which is the one thing in this
                // readout that is deliberately not painted on the stroke.
            }
        });
}

/// How far above the ground the digits are written — the ring's own height, so the number and
/// the stroke it is written on foreshorten together instead of one floating over the other.
/// Kept only for the name plate inside the circle; the DIGITS derive their own offset from the
/// camera (see `render_ring_labels`).
const RING_TEXT_LIFT: f32 = 0.031;

/// Full-screen, non-interactive layer holding the icons of [`crate::status_row`].
#[derive(Component)]
pub(crate) struct StatusIconLayer;

/// The `spent:<skill>` tokens a combatant carries — which once-per-battle calls it has
/// already made this fight.
pub(crate) fn spent_tokens(battle: &BattleData, id: &str) -> Vec<String> {
    battle
        .view(id)
        .map(|c| {
            c.statuses.iter().filter_map(|s| s.strip_prefix("spent:").map(String::from)).collect()
        })
        .unwrap_or_default()
}

/// The visible status effects on a combatant, in a stable display order, each as
/// (nerdfont glyph, colour, label). Class resources (adrenaline / focus) and the
/// row/faction/class/attribute tokens are intentionally excluded — those show in the
/// HUD cells, not as an aura over the sprite.
/// What a condition looks like. The palette is deliberately NAMED after things rather than
/// built out of saturated primaries — mustard, blue sage, rosemary, steel — so several tints
/// can sit on one screen without any of them shouting.
///
/// The pattern is the split: **afflictions** are warm-to-sour (poison purple, marked mustard,
/// rage red) with slow the one cool exception, and **boons** are the cool herb/metal end
/// (barrier steel blue, regen rosemary). So a glance at a hero's cell says "something is being
/// done TO them" or "something is helping them" before you read a single word.
pub(crate) fn condition_tint(statuses: &[String]) -> Option<(Color, &'static str)> {
    let has = |n: &str| statuses.iter().any(|s| s == n);
    let num = |p: &str| {
        statuses.iter().find_map(|s| s.strip_prefix(p).and_then(|n| n.parse::<i32>().ok()))
    };
    // A boss lying open is the thing to act on, whatever else it wears.
    if has(meld_proto::trials::OPEN_TOKEN) {
        return Some((Color::srgb(1.0, 0.86, 0.35), "open")); // bright gold
    }
    // Afflictions first: what is being done to you outranks what is helping you. A wasting
    // leads them all, because only a teammate can answer it.
    if has("wasting") {
        return Some((Color::srgb(0.55, 0.16, 0.36), "wasting")); // bruise
    }
    if has("poison") || has("burn") {
        return Some((Color::srgb(0.42, 0.22, 0.55), "poison")); // purple
    }
    if has("marked") {
        return Some((Color::srgb(0.72, 0.58, 0.16), "marked")); // mustard
    }
    if is_slowed(statuses) {
        return Some((Color::srgb(0.36, 0.48, 0.52), "slow")); // blue sage
    }
    if has("rage") || has("frenzied") {
        return Some((Color::srgb(0.62, 0.18, 0.16), "rage")); // red
    }
    // Then the boons.
    if num("barrier:").is_some_and(|n| n > 0) {
        return Some((Color::srgb(0.27, 0.42, 0.58), "barrier")); // steel blue
    }
    if num("regen:").is_some_and(|n| n > 0) {
        return Some((Color::srgb(0.35, 0.52, 0.35), "regen")); // rosemary green
    }
    None
}

/// A rim of the condition's colour around a combatant's own sprite, keyed by which
/// condition put it there so a change of state rebuilds it.
#[derive(Component)]
pub(crate) struct ConditionRim(&'static str);

/// Paint the condition onto the FIGHTER, not just its readout.
///
/// The cell and the nameplate already take the tint, and in play that was missed entirely
/// — the eye is on the arena, not on the party strip. So the sprite wears its own
/// condition: a copy of it, a little larger and a hair behind, in the condition's colour.
/// Same trick as the overworld's reach rim, and note the same trap — emissive on a
/// TEXTURED billboard floods the whole quad, so this is an unlit alpha-blended overlay
/// with depth-write off rather than anything glowing.
pub(crate) fn update_condition_rims(
    mut commands: Commands,
    time: Res<Time>,
    battle: Res<BattleData>,
    wa: Option<Res<WorldAssets>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    quads: Query<(Entity, &SpriteQuad, Option<&Children>, &ChildOf)>,
    rims: Query<(&ConditionRim, &MeshMaterial3d<StandardMaterial>)>,
    // ⚠️ **THE RIM'S POSE IS NOT THIS SYSTEM'S TO SET.** The texture cloned below is the
    // frame the body happened to be on when the condition landed, and the body keeps
    // walking and turning afterwards — so the rim is handed to `CharSprite` and
    // `hd2d::animate_chars` writes it in the same breath as the base frame. Setting it
    // here instead is a system in a different tuple with no ordering against that one,
    // which is the judder `CharSprite::rim` records.
    mut chars: Query<&mut hd2d::CharSprite>,
) {
    let Some(wa) = wa else { return };
    // Slower and gentler than the reach rim, and it never drops out: a condition is a
    // state you are IN, so it should sit there breathing rather than blink for attention.
    let phase = (time.elapsed_secs() * std::f32::consts::TAU / 2.6).sin();
    // Quantised: the rim material below is then written a few times a second, not every frame.
    let alpha = ((0.46 + 0.22 * phase) * 64.0).round() / 64.0;

    for (quad, sq, kids, parent) in &quads {
        let want = battle
            .combatants
            .iter()
            .find(|c| c.id == sq.id)
            .filter(|c| c.hp > 0)
            .and_then(|c| condition_tint(&c.statuses));
        let mine: Vec<Entity> = kids
            .map(|k| k.iter().filter(|e| rims.get(*e).is_ok()).collect())
            .unwrap_or_default();
        match want {
            Some((colour, key)) => {
                let held = mine.iter().find(|e| {
                    rims.get(**e).is_ok_and(|(r, _)| r.0 == key)
                });
                if let Some(held) = held.copied() {
                    for e in mine.into_iter().filter(|e| *e != held) {
                        commands.entity(e).despawn();
                    }
                    if let Ok((_, mm)) = rims.get(held) {
                        let want = colour.with_alpha(alpha);
                        if mats.get(&mm.0).is_some_and(|m| m.base_color != want) {
                            if let Some(mut m) = mats.get_mut(&mm.0) {
                                m.base_color = want;
                            }
                        }
                    }
                    continue;
                }
                for e in mine {
                    commands.entity(e).despawn();
                }
                let Some(tex) = mats.get(&sq.mat).and_then(|m| m.base_color_texture.clone()) else {
                    continue;
                };
                let rim = mats.add(StandardMaterial {
                    base_color: colour.with_alpha(alpha),
                    base_color_texture: Some(tex),
                    unlit: true,
                    alpha_mode: AlphaMode::Blend,
                    depth_bias: -1.0,
                    double_sided: true,
                    cull_mode: None,
                    ..default()
                });
                if let Ok(mut cs) = chars.get_mut(parent.parent()) {
                    cs.rim = Some(rim.clone());
                }
                commands.entity(quad).with_children(|p| {
                    p.spawn((
                        ConditionRim(key),
                        Mesh3d(wa.sprite_quad.clone()),
                        MeshMaterial3d(rim),
                        // Local to the sprite quad, so it inherits the billboard's facing
                        // and size and only has to say "a bit bigger, a bit behind".
                        Transform::from_xyz(0.0, 0.0, -0.03).with_scale(Vec3::splat(1.10)),
                    ));
                });
            }
            None => {
                for e in mine {
                    commands.entity(e).despawn();
                }
                // Cleared with the rim itself: a handle left behind is a material this
                // body keeps repainting every frame for a silhouette nobody draws.
                if let Ok(mut cs) = chars.get_mut(parent.parent()) {
                    if cs.rim.is_some() {
                        cs.rim = None;
                    }
                }
            }
        }
    }
}

/// The statuses that actually drag the ATB gauge — the server's own list (`web`/`chill`/
/// `bind`), so the snail and the tint agree with what the engine is doing.
pub(crate) fn is_slowed(statuses: &[String]) -> bool {
    statuses.iter().any(|s| matches!(s.as_str(), "web" | "chill" | "bind" | "snared"))
}

/// How wide and tall a badge is, in logical px: two to each of its own pixels.
pub(crate) const STATUS_BADGE: f32 = crate::icons::BADGE * 2.0;
/// How far above a body's feet its badges ride.
pub(crate) const BADGES_UP: f32 = 2.55;

/// What a body is under: each one's picture on the item sheet, and what it is called.
pub(crate) fn status_effects(statuses: &[String]) -> Vec<(&'static str, &'static str)> {
    let has = |name: &str| statuses.iter().any(|s| s == name);
    let num = |p: &str| {
        statuses
            .iter()
            .find_map(|s| s.strip_prefix(p).and_then(|n| n.parse::<i32>().ok()))
            .unwrap_or(0)
    };
    let mut v = Vec::new();
    if has(meld_proto::statuses::AGAIN) {
        v.push(("ail_again", "Echoed"));
    }
    if statuses.iter().any(|s| s.starts_with(meld_proto::statuses::LATE_TOKEN)) {
        v.push(("ail_late", "Struck late"));
    }
    if has(meld_proto::statuses::UNDOES) {
        v.push(("ail_undoes", "Mends once"));
    }
    if has(meld_proto::statuses::FORESEEN) {
        v.push(("ail_foreseen", "Has seen you"));
    }
    if has(meld_proto::statuses::LIT) {
        v.push(("ail_lit", "Lit"));
    }
    if heat_of(statuses).is_some_and(|(now, _)| now > 0) {
        v.push(("ail_heat", "Hot"));
    }
    if has(meld_proto::statuses::WOUND_UP) {
        v.push(("ail_wound_up", "Wound up"));
    }
    if has(meld_proto::statuses::SPORED) {
        v.push(("ail_spored", "Spores"));
    }
    if has(meld_proto::statuses::IN_BLOOM) {
        v.push(("ail_in_bloom", "In bloom"));
    }
    if has(meld_proto::statuses::HELD) {
        v.push(("ail_held", "Held"));
    }
    if statuses.iter().any(|s| s.starts_with(meld_proto::statuses::PLATE_TOKEN)) {
        v.push(("ail_plate", "Waiting"));
    }
    if has(meld_proto::statuses::SERVED) {
        v.push(("ail_served", "Served"));
    }
    if courses_of(statuses).is_some_and(|(now, _)| now > 0) {
        v.push(("ail_courses", "Well fed"));
    }
    if has(meld_proto::statuses::GREEDY) {
        v.push(("ail_greedy", "Greedy"));
    }
    // Debuffs first (the ones you most need to notice), then buffs.
    // A blazed target takes more from EVERY ally, so it has to be visible on the creature
    // — the whole value of the Explorer's opener is the party knowing where to swing.
    if has(meld_proto::trials::OPEN_TOKEN) {
        v.push(("ail_open", "Lies open"));
    }
    if has("marked") {
        v.push(("ail_blazed", "Blazed"));
    }
    if has(meld_proto::statuses::HUNTED) {
        v.push(("ail_hunted", "Marked"));
    }
    if has("row:back") && has(meld_proto::statuses::SURROUNDED) {
        v.push(("ail_no_cover", "No cover"));
    }
    // A distracted creature is missing on purpose. If that is invisible the player reads a
    // string of misses as luck rather than as the Explorer's doing.
    if has("distracted") {
        v.push(("ail_distracted", "Distracted"));
    }
    if has("hasted") {
        v.push(("ail_haste", "Haste"));
    }
    // GUARDING. It halves the next blow AND fills the gauge faster until this fighter's own
    // next turn, and a tempo effect nothing draws is a tempo effect nobody believes in.
    if has("braced") {
        v.push(("ail_braced", "Braced"));
    }
    if has("steadied") {
        v.push(("ail_steadied", "Steadied"));
    }
    // A creature that webbed or chilled you SLOWED you, and nothing said so — the gauge
    // just crawled. A snail is the one icon everybody already reads as "slowed".
    if is_slowed(statuses) {
        v.push(("ail_slowed", "Slowed"));
    }
    if has("paralyzed") {
        v.push(("ail_paralyzed", "Paralyzed"));
    }
    if has("frenzied") {
        v.push(("ail_frenzied", "Frenzied"));
    }
    if has("confused") {
        v.push(("ail_confused", "Confused"));
    }
    if has("dread") {
        v.push(("ail_dread", "Dread"));
    }
    if has("blinded") {
        v.push(("ail_blinded", "Blinded"));
    }
    if has("wasting") {
        v.push(("ail_wasting", "Wasting"));
    }
    if has("poison") {
        v.push(("ail_poison", "Poison"));
    }
    if has("burn") {
        v.push(("ail_burn", "Burn"));
    }
    if num("barrier:") > 0 {
        v.push(("ail_barrier", "Plates"));
    }
    if num("regen:") > 0 {
        v.push(("ail_regen", "Regen"));
    }
    if num("evasion:") > 0 {
        v.push(("ail_evasion", "Evasion"));
    }
    v
}

/// Start a fading flash for any hero whose ATB just filled (rising edge into
/// `ready`) and age out the running ones — the "your turn is up" pop that
/// [`party_cell`] renders on the ATB bar. Frozen in the static mockup.
pub(crate) fn advance_atb_flash(
    time: Res<Time>,
    battle: Res<BattleData>,
    feel: Res<BattleFeel>,
    mut flash: ResMut<AtbFlash>,
) {
    if battle_mockup_flag() {
        return;
    }
    let dt = time.delta_secs();
    // Age existing flashes and drop the expired — touching the resource only when there is
    // one, so its change flag means "a flash moved" to the party window reading it.
    if !flash.age.is_empty() {
        flash.age.retain(|_, a| {
            *a += dt;
            *a < feel.atb_flash_ttl
        });
    }
    // Newly-ready heroes (weren't ready last frame) get a fresh flash.
    if flash.prev != battle.ready {
        for id in battle.ready.iter() {
            if !flash.prev.contains(id) {
                flash.age.insert(id.clone(), 0.0);
            }
        }
        flash.prev = battle.ready.clone();
    }
}

/// Age floating hit numbers; drop the expired. Frozen in the static mockup so
/// the seeded feedback stays on screen.
pub(crate) fn advance_hit_fx(time: Res<Time>, feel: Res<BattleFeel>, run: Res<TutorialRun>, mut hitfx: ResMut<HitFx>) {
    if battle_mockup_flag() {
        return;
    }
    // Read-only when nothing is live: a `&mut` deref marks the resource changed whether or
    // not anything moved, and the panels below rebuild when it does.
    if hitfx.items.is_empty() && hitfx.callouts.is_empty() && hitfx.acts.is_empty() {
        return;
    }
    let dt = time.delta_secs();
    for h in &mut hitfx.items {
        h.age += dt;
    }
    hitfx.items.retain(|h| h.age < feel.hit_ttl);
    for c in &mut hitfx.callouts {
        c.age += run.lesson.pass(dt);
    }
    hitfx.callouts.retain(|c| c.age < c.ttl);
    let HitFx { acts, twice, moving, .. } = &mut *hitfx;
    acts.retain(|who, a| {
        *a += dt;
        *a < if let Some(step) = moving.get(who) { footwork::secs(*step, feel.blink) } else { feel.lunge_ttl + if twice.contains(who) { feel.other_hand } else { 0.0 } }
    });
    moving.retain(|who, _| acts.contains_key(who));
    twice.retain(|who| acts.contains_key(who));
    // The aim dies with the lunge it belongs to, or the next swing inherits the last
    // one's direction until it happens to be overwritten.
    let lunging: Vec<String> = hitfx.acts.keys().cloned().collect();
    hitfx.act_target.retain(|actor, _| lunging.contains(actor));
}

/// Immediate-mode overlay: draw each floating number, rising and fading, anchored over
/// the combatant it landed on — its own sprite in the arena, projected the way
/// [`render_enemy_panel`] hangs the HP bars.
///
/// It used to anchor by *identity*: `monster_combatant` (which is only ever
/// `enemies.first()`) drew top-centre and everything else fell through a
/// `your_ids.position(…).unwrap_or(0)`. So every enemy past the first — and every joined
/// ally — printed its damage over hero slot 0's cell. Packs are standard now and an
/// all-enemy ability resolves four or five at once, so a Purging Light sprayed the whole
/// sweep onto the first hero. Anchoring to the actor removes the class of bug rather
/// than the instance.
pub(crate) fn render_hit_fx(
    mut commands: Commands,
    hitfx: Res<HitFx>,
    battle: Res<BattleData>,
    feel: Res<BattleFeel>,
    windows: Query<&Window>,
    cam_q: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    actors: Query<(&BattleActor, &GlobalTransform, Option<&Reach>)>,
    heads: Query<&TargetDiamond>,
    existing: Query<Entity, With<HitFxRoot>>,
    cam_moved: Query<(), (With<Camera3d>, Changed<GlobalTransform>)>,
    rows: Res<crate::status_row::StatusRows>,
    words: Res<crate::boss_words::BossWords>,
    reads: Query<(&ComputedNode, &UiGlobalTransform), With<crate::boss_reads::BossRead>>,
) {
    // Rebuild on change, not on frame — see `render_enemy_panel`. `HitFx` changes every
    // frame WHILE a number is in the air (it ages), which is exactly when this must redraw.
    if !(existing.is_empty()
        || hitfx.is_changed()
        || battle.is_changed()
        || feel.is_changed()
        || !cam_moved.is_empty())
    {
        return;
    }
    for e in &existing {
        commands.entity(e).despawn();
    }
    let Some(win) = windows.iter().next() else {
        return;
    };
    let (w, h) = (win.width(), win.height());
    commands
        .spawn((
            HitFxRoot,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                position_type: PositionType::Absolute,
                ..default()
            },
        ))
        .with_children(|p| {
            let cam = cam_q.iter().next();
            let bar = crate::turn_order::bar_bottom(&battle);
            for hit in hitfx.items.iter().filter(|h| h.age >= 0.0) {
                let over_actor = cam.and_then(|(cam, cam_tf)| {
                    let (_, gt, _) = actors.iter().find(|(a, ..)| a.id == hit.target)?;
                    let head = gt.translation() + Vec3::Y * feel.number_height;
                    let at = cam.world_to_viewport(cam_tf, head).ok()?;
                    Some((at.x, at.y, cam.world_to_viewport(cam_tf, gt.translation()).ok()?.y))
                });
                // No actor yet (or it is behind the camera) — fall back to the hero's own
                // cell, and only for a hero we actually field. Printing someone else's
                // number on slot 0 is what this system is being fixed for.
                let hero = battle.view(&hit.target).is_some_and(|c| c.is_player);
                let Some((x, y0, foot)) = over_actor.or_else(|| {
                    let idx = battle.your_ids.iter().position(|id| id == &hit.target)?;
                    Some(((idx as f32 + 0.5) / 4.0 * w, h - 150.0, h))
                }) else {
                    continue;
                };
                let rise = hit.age * feel.number_rise;
                let alpha = (1.0 - hit.age / feel.hit_ttl).clamp(0.0, 1.0);
                // WEAK! hits pop bigger and judder side-to-side (the spec's
                // screen-shaking flourish, scoped to the number itself).
                let shake = if hit.scale > 1.0 {
                    (hit.age * 60.0).sin() * feel.number_shake * alpha
                } else {
                    0.0
                };
                // Simultaneous hits on one target share an anchor exactly, so stack them
                // and alternate the side — an all-enemy sweep otherwise overstrikes into
                // an unreadable smear at a single point.
                let sway = if hit.stack % 2 == 1 { feel.stack_step } else { 0.0 };
                let size = feel.number_size * hit.scale;
                let wide = hit.text.len() as f32 * size * 0.6;
                let mut left = x - wide * 0.5 + shake + sway;
                let line = words.area();
                // A teammate across the ring is above the line, not below it.
                let below = line.filter(|a| hero && foot > a.center().y);
                let across = line.filter(|a| left <= a.max.x && left + wide >= a.min.x);
                let (roof, floor) = match (below, across) {
                    (Some(a), _) => {
                        left = left.max(x - STATUS_BADGE * 0.6);
                        (a.max.y, h)
                    }
                    (None, Some(a)) => (bar, a.min.y),
                    (None, None) => (bar, h),
                };
                // A creature's never sink to where they would read as a hero's.
                let floor = if hero { floor } else { floor.min(foot + size * 2.0) };
                let (y, over) = number_start(y0, hit.stack, (roof, floor), feel.number_rise * feel.hit_ttl, feel.stack_step, size * 1.2);
                left = (left + over * size * 6.6).min(w - wide - 8.0).max(8.0);
                p.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(left),
                        top: Val::Px(y - rise),
                        ..default()
                    },
                    Text::new(hit.text.clone()),
                    TextFont {
                        font_size: FontSize::Px(size),
                        ..default()
                    },
                    TextColor(hit.color.with_alpha(alpha)),
                    TextShadow { offset: Vec2::splat(2.0), color: Color::BLACK.with_alpha(alpha * 0.8) },
                ));
            }

            // Monster ability shout bubbles (spec §3/§6): a channeling
            // telegraph flashes for its whole window; an instant callout fades.
            // Whatever `threats` draws on the floor needs no words, but one for the whole party
            // keeps its shout.
            let drawn = |who: &str| battle.view(who).is_some_and(|c| Told::read(&c.statuses).is_some_and(|t| t.tell != Tell::Jaws));
            let shown = |c: &&Callout| {
                c.flashing
                    && battle.windups.iter().any(|w| w.who == c.combatant_id && (w.target.is_some() || drawn(&w.who)))
            };
            let mut said: Vec<Rect> = battle
                .combatants
                .iter()
                .filter(|c| !c.is_player && c.hp > 0)
                .filter_map(|c| rows.rect(&c.id))
                .chain(reads.iter().map(|(n, tf)| {
                    let scale = n.inverse_scale_factor();
                    Rect::from_center_size(tf.translation * scale, n.size() * scale)
                }))
                .collect();
            for c in hitfx.callouts.iter().filter(|c| !c.text.is_empty() && !shown(c)) {
                let alpha = if c.flashing {
                    // Flash between bright and dim while channeling.
                    0.55 + 0.45 * (c.age * 9.0).sin().abs()
                } else {
                    (1.0 - c.age / c.ttl).clamp(0.0, 1.0)
                };
                let size = Vec2::new(c.text.chars().count() as f32 * SHOUT_SIZE * 0.6 + 24.0, SHOUT_SIZE * 1.2 + 12.0);
                let head = cam.and_then(|(cam, cam_tf)| {
                    let (_, gt, _) = actors.iter().find(|(a, ..)| a.id == c.combatant_id)?;
                    let up = heads.iter().find(|d| d.id == c.combatant_id).map_or(2.55, |d| d.base_y);
                    cam.world_to_viewport(cam_tf, gt.translation() + Vec3::Y * up).ok()
                });
                let head = head.unwrap_or(Vec2::new(w * 0.5, bar));
                let at = shout_at(head, size, bar + 6.0, w, &said);
                said.push(Rect::from_corners(at, at + size));
                p.spawn((
                    Node {
                        border_radius: BorderRadius::all(Val::Px(6.0)),
                        position_type: PositionType::Absolute,
                        left: Val::Px(at.x),
                        top: Val::Px(at.y),
                        padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
                        border: UiRect::all(Val::Px(2.0)),
                        ..default()
                    },
                    // The cue fades out, so the shared glass carries the fade.
                    BackgroundColor(glass::GLASS.with_alpha(glass::GLASS.alpha() * alpha)),
                    BorderColor::all(Color::srgba(1.0, 0.9, 0.4, alpha)),
                ))
                .with_children(|b| {
                    b.spawn((
                        Text::new(c.text.clone()),
                        TextFont { font_size: FontSize::Px(SHOUT_SIZE), ..default() },
                        TextColor(Color::srgba(1.0, 0.92, 0.55, alpha)),
                    ));
                });
            }

            // ⚠️ **AUTO-BATTLE IS ONE CONTROL, IN ONE PLACE.** A passive top-right readout
            // lived here for as long as the toggle was buried in a panel that came and went
            // with a hero's turn — it was the only way to make the feature discoverable. The
            // toggle is its own corner chip now (`tactics_panel::draw_in_the_fight`), up the
            // whole fight, so this second copy was the same state stated twice in two corners,
            // which is how they end up disagreeing.
        });
}

const SHOUT_SIZE: f32 = 20.0;

/// Where a shout's box goes: over the head of whoever said it, beside it where the turn bar
/// leaves no room, and over any box it would cover, or under it where that is no room either.
fn shout_at(head: Vec2, size: Vec2, roof: f32, wide: f32, said: &[Rect]) -> Vec2 {
    let over = head - Vec2::new(size.x * 0.5, size.y + 4.0);
    let mut at = if over.y >= roof { over } else { Vec2::new(head.x + 64.0, roof) };
    at.x = at.x.min(wide - size.x - 8.0).max(8.0);
    let covers = |at: Vec2| said.iter().find(|r| !r.intersect(Rect::from_corners(at, at + size)).is_empty());
    let mut up = at;
    while let Some(r) = covers(up) {
        up.y = r.min.y - size.y - 4.0;
    }
    if up.y >= roof {
        return up;
    }
    while let Some(r) = covers(at) {
        at.y = r.max.y + 4.0;
    }
    at
}

/// Start height keeping the whole climb between `roof` and `floor`, and columns to shift over.
fn number_start(head: f32, stack: u8, (roof, floor): (f32, f32), climb: f32, step: f32, tall: f32) -> (f32, f32) {
    let top = roof + climb;
    let first = head.min(floor - tall).max(top);
    let up = ((first - top) / step).floor();
    let down = ((floor - tall - first) / step).floor().max(0.0);
    let lines = up + down + 1.0;
    let k = f32::from(stack);
    let (row, col) = (k % lines, (k / lines).floor() % 5.0);
    let y = if row <= up { first - row * step } else { first + (row - up) * step };
    let side = if col % 2.0 == 1.0 { 1.0 } else { -1.0 };
    (y, (col / 2.0).ceil() * side)
}

/// Turn a resolved effect into a floating number (skips zero/no-op effects).
/// `show_elements` is the Hunter's threat-sense gate (spec §6): only a party whose
/// Hunter has unlocked it reads WEAK!/RESIST!/IMMUNE!/ABSORB! — everyone else sees
/// plain numbers (an immune hit still shows its 0). Reading what a creature is made of
/// is the same trade as reading its level and its gauge.
pub(crate) fn push_hit_fx(hitfx: &mut HitFx, e: &HitEffect, show_elements: bool, wait: f32) {
    let modifier = if show_elements { e.modifier.as_deref() } else { None };
    let mut scale = 1.0;
    let (text, color) = match e.kind.to_lowercase().as_str() {
        "damage" => {
            let n = e.amount.unwrap_or(0);
            match modifier {
                // Immunity shows the word instead of a number (spec §6).
                Some("immune") => ("IMMUNE!".to_string(), Color::srgb(0.75, 0.75, 0.8)),
                Some("weak") => {
                    scale = 1.45; // big, screen-shaking hit text
                    (format!("-{n}  WEAK!"), Color::srgb(1.0, 0.55, 0.15))
                }
                Some("resist") => (format!("-{n}  RESIST!"), Color::srgb(0.62, 0.62, 0.68)),
                _ => {
                    if n == 0 {
                        return;
                    }
                    if e.crit {
                        // Crits pop in gold with a "CRIT!" flourish.
                        (format!("-{n}  CRIT!"), Color::srgb(1.0, 0.85, 0.3))
                    } else {
                        (format!("-{n}"), Color::srgb(1.0, 0.5, 0.4))
                    }
                }
            }
        }
        "heal" => {
            let n = e.amount.unwrap_or(0);
            if n == 0 {
                return;
            }
            match modifier {
                // Absorption heals pop green with the flourish (spec §6).
                Some("absorb") => (format!("+{n}  ABSORB!"), Color::srgb(0.4, 1.0, 0.55)),
                _ => (format!("+{n}"), Color::srgb(0.5, 1.0, 0.6)),
            }
        }
        "ko" => ("KO!".to_string(), Color::srgb(1.0, 0.35, 0.35)),
        // The two things a blow can set off that are worth a word of their own. A FLINCH
        // deliberately gets none: it happens several times a round and the turn-order bar
        // already shows it — the icon visibly loses ground — while the WEAK!/CRIT! text on
        // the same blow has already said why.
        "status_applied" => match e.status.as_deref() {
            Some("surge") => {
                scale = 1.45;
                ("BLAZE!".to_string(), glass::TITLE)
            }
            Some(meld_proto::statuses::BLOCKED) => ("BLOCKED".to_string(), Color::srgb(0.80, 0.74, 0.66)),
            Some(meld_proto::statuses::THROUGH) => ("THROUGH THE PLATES!".to_string(), Color::srgb(0.80, 0.62, 1.0)),
            Some(meld_proto::statuses::FROM_BEHIND) => ("IN THE BACK!".to_string(), Color::srgb(0.55, 0.95, 1.0)),
            Some("counter") => ("COUNTER!".to_string(), Color::srgb(0.65, 0.85, 1.0)),
            Some(meld_proto::statuses::FADING) => ("FADING".to_string(), Color::srgb(1.0, 0.35, 0.35)),
            Some(meld_proto::statuses::SAVED) => ("SAVED".to_string(), Color::srgb(0.5, 1.0, 0.6)),
            _ => return,
        },
        _ => return,
    };
    let stack = hitfx.items.iter().filter(|h| h.target == e.target).count().min(255) as u8;
    hitfx.items.push(Hit {
        target: e.target.clone(),
        text,
        color,
        age: -wait,
        scale,
        stack,
    });
}

#[cfg(test)]
mod number_tests {
    use super::*;

    #[test]
    fn two_blades_step_in_twice() {
        let feel = BattleFeel::default();
        let peaks = |twice| {
            let at: Vec<f32> = (0..200).map(|i| lunge_at(i as f32 * 0.005, twice, &feel)).collect();
            at.windows(3).filter(|w| w[1] > w[0] && w[1] >= w[2]).count()
        };
        assert_eq!((peaks(false), peaks(true)), (1, 2));
        assert_eq!(lunge_at(f32::INFINITY, true, &feel), 0.0);
    }

    #[test]
    fn the_second_blade_has_not_hurt_anybody_until_it_lands() {
        let e = HitEffect {
            target: "m".into(),
            kind: "damage".into(),
            amount: Some(5),
            hp_after: 1,
            crit: false,
            modifier: None,
            status: None,
        };
        let mut fx = HitFx::default();
        push_hit_fx(&mut fx, &e, false, 0.2);
        assert_eq!(fx.last_hurt("m"), f32::INFINITY);
        fx.items[0].age += 0.2;
        assert_eq!(fx.last_hurt("m"), 0.0);
    }

    const CLIMB: f32 = 46.0;
    const STEP: f32 = 30.0;
    const TALL: f32 = 45.0;

    fn start(head: f32, stack: u8, within: (f32, f32)) -> (f32, f32) {
        number_start(head, stack, within, CLIMB, STEP, TALL)
    }

    #[test]
    fn a_number_never_climbs_past_what_is_over_it() {
        for head in (0..800).step_by(5).map(|y| y as f32) {
            for stack in 0..12 {
                assert!(start(head, stack, (100.0, 700.0)).0 - CLIMB >= 100.0, "{head} {stack}");
            }
        }
        assert_eq!(start(400.0, 1, (100.0, 700.0)), (370.0, 0.0), "one with room was moved");
    }

    #[test]
    fn a_boss_s_number_stops_short_of_its_words() {
        for stack in 0..6 {
            assert!(start(90.0, stack, (100.0, 300.0)).0 + TALL <= 300.0);
        }
    }

    #[test]
    fn numbers_landing_together_stay_apart() {
        for (head, floor) in [90.0, 160.0, 230.0, 400.0].into_iter().flat_map(|h| [(h, 900.0), (h, 250.0), (h, 150.0)]) {
            let at: Vec<_> = (0..5).map(|k| start(head, k, (100.0, floor))).collect();
            for (i, a) in at.iter().enumerate() {
                assert!(at[..i].iter().all(|b| a.1 != b.1 || (a.0 - b.0).abs() >= STEP), "from {head} over {floor}: {at:?}");
            }
        }
    }
}

#[cfg(test)]
mod pack_tests {
    use super::*;


    /// **EVERY CREATURE BILLBOARD IN THE ARENA IS GROUNDED THROUGH THE ONE RULE.**
    ///
    /// `hd2d::grounded_sprite_y` exists because a character billboard draws its WHOLE
    /// canvas and the art fills only the middle ~50%: centring the quad on half its own
    /// height leaves the animal that bottom padding clear of the ground. The maths is
    /// already held by `a_sprite_is_grounded_at_any_scale` — what that test cannot see is
    /// whether a CALL SITE bothers to ask, and the battle arena did not. Two copies of
    /// `h * 0.5` inside one function put every creature 0.64 units above its own contact
    /// shadow, reported as creatures floating in battles.
    ///
    /// Heroes hid it: `place_billboards` rewrites `HeroBillboard`'s y from `Look::sprite_y`
    /// every frame, so only the un-marked billboards — creatures, bosses — kept the value
    /// they were spawned with. A source read is the only thing that catches the NEXT
    /// call site, which is the same reason `the_kind_numbers_match_the_shader` reads WGSL.
    #[test]
    fn every_creature_billboard_is_grounded_through_the_helper() {
        let src = include_str!("battle.rs");
        // Split so the needle does not appear literally in this file and match THIS line —
        // a source-reading test that finds itself reports a violation it just wrote.
        let needle = concat!("with_scale(Vec3::splat(h ", "/");
        let mut sized = 0;
        for (n, line) in src.lines().enumerate() {
            // A billboard scaled to its own height — the shape only a creature/boss uses.
            if !line.contains(needle) {
                continue;
            }
            sized += 1;
            // Its centre comes from the shared helper, in the same Transform expression.
            let near = src.lines().skip(n.saturating_sub(2)).take(3).collect::<String>();
            assert!(
                near.contains("grounded_sprite_y") || near.contains("span.centre(h)"),
                "line {} scales a billboard to its own height without grounding it through \
                 `hd2d::grounded_sprite_y` — that is the arithmetic that had every creature \
                 floating over its own shadow:\n  {}",
                n + 1,
                line.trim()
            );
        }
        assert!(
            sized >= 2,
            "expected the animated and fallback creature billboards to both be found; got \
             {sized}. If the spawn was restructured, re-point this guard rather than \
             deleting it."
        );
    }

    /// The condition palette: afflictions read warm-to-sour, boons read cool herb/metal, and
    /// an affliction outranks a boon — "something is being done to me" is the more urgent news.
    #[test]
    fn conditions_repaint_the_cell_and_afflictions_win() {
        let t = |toks: &[&str]| {
            condition_tint(&toks.iter().map(|s| s.to_string()).collect::<Vec<_>>()).map(|(_, n)| n)
        };
        assert_eq!(t(&[]), None, "a clean hero keeps the neutral glass");
        assert_eq!(t(&["poison"]), Some("poison"));
        assert_eq!(t(&["poison", "wasting"]), Some("wasting"), "only a teammate answers it");
        assert_eq!(t(&["marked"]), Some("marked"));
        assert_eq!(t(&["web"]), Some("slow"), "web/chill/bind all read as slow");
        assert_eq!(t(&["chill"]), Some("slow"));
        assert_eq!(t(&["bind"]), Some("slow"));
        assert_eq!(t(&["barrier:8"]), Some("barrier"));
        assert_eq!(t(&["regen:3"]), Some("regen"));
        // A poisoned hero who also has a Barrier still reads as poisoned.
        assert_eq!(t(&["barrier:8", "poison"]), Some("poison"));
        // And a zero-valued boon is not a boon.
        assert_eq!(t(&["barrier:0"]), None);
    }

    /// Anything the engine slows gets the snail, because the gauge crawling with no icon was
    /// indistinguishable from the gauge being slow.
    #[test]
    fn a_slowed_creature_wears_a_snail() {
        for tok in ["web", "chill", "bind"] {
            let icons = status_effects(&[tok.to_string()]);
            assert!(
                icons.iter().any(|(_, label)| *label == "Slowed"),
                "{tok} should show the snail: {icons:?}"
            );
        }
        assert!(
            !status_effects(&["poison".to_string()])
                .iter()
                .any(|(_, l)| *l == "Slowed"),
            "poison is not a slow"
        );
    }

    #[test]
    fn only_a_back_row_that_lost_its_cover_says_so() {
        let shown = |toks: &[&str]| {
            let toks: Vec<String> = toks.iter().map(|t| t.to_string()).collect();
            status_effects(&toks).iter().any(|(_, label)| *label == "No cover")
        };
        assert!(shown(&["row:back", "surrounded"]));
        assert!(!shown(&["surrounded"]) && !shown(&["row:back"]));
    }

    #[test]
    fn a_gem_and_a_shout_keep_clear_of_the_turn_bar() {
        assert_eq!(hang_below(2.0, |_| true), (2.0, 0.0));
        let (y, forward) = hang_below(4.0, |y| y < 2.5);
        assert!(y == 2.0 && forward > 0.0, "over its face");
        assert!(hang_below(4.0, |y| y < 1.5).0 < 1.5);
        let size = Vec2::new(120.0, 30.0);
        let free = shout_at(Vec2::new(400.0, 300.0), size, 90.0, 900.0, &[]);
        assert_eq!(free, Vec2::new(340.0, 266.0), "over the head");
        let tight = shout_at(Vec2::new(400.0, 60.0), size, 90.0, 900.0, &[]);
        assert!(tight.y >= 90.0 && tight.x > 400.0, "beside it, not across its face");
        let second = shout_at(Vec2::new(410.0, 300.0), size, 90.0, 900.0, &[Rect::from_corners(free, free + size)]);
        assert!(second.y + size.y <= free.y, "on top of the first");
        let third = shout_at(Vec2::new(400.0, 60.0), size, 90.0, 900.0, &[Rect::from_corners(tight, tight + size)]);
        assert!(third.y >= tight.y + size.y, "no room above, so below");
    }

    #[test]
    fn every_condition_has_a_picture_of_its_own() {
        let all = [
            "web", "marked", "distracted", "hasted", "poison", "wasting", "burn", "barrier:5", "regen:3", "evasion:20",
            "row:back", "surrounded", "braced", "steadied", "lit", "heat:1:3", "wound_up",
            "spored", "in_bloom",
            "again", "late:3/12", "undoes", "foreseen", "hunted",
        ];
        let shown = status_effects(&all.map(str::to_string));
        assert_eq!(shown.len(), 23, "{shown:?}");
        let mut seen = Vec::new();
        for (kind, label) in shown {
            let pixels = crate::icons::pixels(kind);
            assert!(!seen.contains(&pixels), "{label} looks like another one");
            seen.push(pixels);
        }
    }

    /// A leader and its minions are the same species at 1.7x and 0.45x HP, so the only
    /// thing telling them apart on screen is size and the name. Both come from the
    /// `pack:` status the server now sends.
    #[test]
    fn a_pack_leader_draws_bigger_than_its_runts_and_says_which_it_is() {
        let leader = vec!["faction:fungal".to_string(), "pack:leader".to_string()];
        let minion = vec!["faction:fungal".to_string(), "pack:minion".to_string()];
        let lone: Vec<String> = vec!["faction:fungal".to_string()];

        assert!(pack_scale(&leader) > pack_scale(&lone));
        assert!(pack_scale(&minion) < pack_scale(&lone));
        assert_eq!(pack_scale(&lone), 1.0, "a lone creature is the reference size");

        let elite = vec!["enc:elite".to_string(), "pack:leader".to_string()];
        assert!(pack_scale(&elite) > pack_scale(&leader));
        assert_eq!(pack_label("myconid brute", &elite), "myconid brute (elite)");
        assert_eq!(Rank::in_a_fight(&elite), Rank::on_the_map(Some("elite")));
        assert!(Elite::among("myconid", standing(&elite), None).is_some());
        assert_eq!(Elite::among("myconid", standing(&leader), None), None);
        assert_eq!(pack_label("myconid brute", &leader), "myconid brute (leader)");
        assert_eq!(pack_label("myconid brute", &minion), "myconid brute (runt)");
        assert_eq!(
            pack_label("myconid brute", &lone),
            "myconid brute",
            "a creature not in a pack gets no mark"
        );
    }
}

#[cfg(test)]
mod watch_banner_tests {
    /// ⚠️ ONLY A BOSS OR A LEADER LIGHTS ITSELF — the rank and file stay dark, or the
    /// arena becomes a lit room and the party's lanterns stop meaning anything. Reads the
    /// same wire statuses the sprite choice does, so a creature cannot be drawn as a boss
    /// and lit as a nobody.
    #[test]
    fn a_boss_lights_its_own_ground_and_a_footsoldier_does_not() {
        let boss = vec!["boss:ironmaw".to_string()];
        let leader = vec!["pack:leader".to_string()];
        let minion = vec!["pack:minion".to_string()];
        let plain: Vec<String> = vec![];
        let gate = vec!["enc:gatekeeper".to_string()];
        let elite = vec!["enc:elite".to_string()];
        let b = creature_lamp_strength(&boss).expect("a named boss carries a light");
        let g = creature_lamp_strength(&gate).expect("a gatekeeper carries a light");
        let e = creature_lamp_strength(&elite).expect("an elite carries a light");
        let l = creature_lamp_strength(&leader).expect("a pack leader carries a light");
        // Brightness is the pecking order, and it must stay strictly ordered.
        assert!(b > g && g > e && e > l, "pecking order broken: {b} {g} {e} {l}");
        assert!(creature_lamp_strength(&minion).is_none(), "a minion is rank and file");
        assert!(creature_lamp_strength(&plain).is_none(), "a plain creature is unlit");
        assert!(b > l, "a named boss must out-burn the leader of a pack: {b} vs {l}");
        // And neither may out-shine the party, whose lanterns are the reason the arena is
        // visible at all.
        assert!(b < LAMP_STRENGTH, "a boss must not out-light the party: {b}");
    }

    /// ⚠️ A CLASS WITH NO ABILITY ART MUST STILL READ AS DOING SOMETHING, AND THE
    /// STAND-IN MUST NOT LIE. Measured when this landed: 74 of the registry's 92
    /// abilities had no clip, so the fallback is the common case rather than the edge —
    /// but a swing may only stand in for a blow. This reads the registry rather than a
    /// list, so an ability added later is classified the day it lands.
    #[test]
    fn a_swing_stands_in_for_a_blow_and_never_for_a_kindness() {
        use meld_proto::skills;
        for def in skills::SKILLS {
            let is_blow = matches!(def.target, skills::Target::Enemy | skills::Target::AllEnemies);
            assert_eq!(
                swings_at_a_foe(def.key),
                is_blow,
                "{} targets {:?}",
                def.key,
                def.target
            );
        }
        // The two that matter most, spelled out: a Hunter's unanimated capstone gets the
        // swing, and the Resonant's heal is left alone rather than miming an attack.
        assert!(swings_at_a_foe("pin_the_prey"));
        assert!(!swings_at_a_foe("transfuse"));
    }

    use super::*;

    /// The banner is the only thing on the battle screen that says a watcher is watching
    /// (`SOC-3`). Everything else already degrades right — the command menu, the party
    /// strip and the hero keys all key off `your_ids`, which is empty for a spectator — so
    /// without it they see a fight, no menu, and no way out, which reads as a hang.
    ///
    /// A real-system test rather than a screenshot: spectating is a transient state that
    /// autoplay cannot be steered into, and the memory of chasing transient UI with
    /// screenshots is a long one.
    #[test]
    fn the_banner_says_watching_only_while_watching() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.init_resource::<BattleData>();
        app.init_resource::<crate::spectate::Watching>();
        app.add_systems(Update, render_watch_banner);

        // In a fight of our own: nothing. The banner must not appear over a real battle.
        app.update();
        let mut q = app.world_mut().query_filtered::<Entity, With<WatchBanner>>();
        assert_eq!(q.iter(app.world()).count(), 0, "a fighter was told they were watching");

        app.world_mut().resource_mut::<BattleData>().spectating = true;
        app.update();
        let mut q = app.world_mut().query_filtered::<Entity, With<WatchBanner>>();
        assert_eq!(q.iter(app.world()).count(), 1, "a watcher was told nothing");

        // And it comes down the instant the feed closes, rather than lingering over the
        // overworld or over the next fight.
        app.world_mut().resource_mut::<BattleData>().spectating = false;
        app.update();
        let mut q = app.world_mut().query_filtered::<Entity, With<WatchBanner>>();
        assert_eq!(q.iter(app.world()).count(), 0, "the banner outlived the feed");

        app.world_mut().resource_mut::<crate::spectate::Watching>().name = Some("Ember".to_string());
        app.world_mut().resource_mut::<BattleData>().spectating = true;
        app.update();
        let mut q = app.world_mut().query_filtered::<Entity, With<WatchBanner>>();
        assert_eq!(q.iter(app.world()).count(), 0, "told twice");
    }

    /// A watcher owns no combatant, so the whole command surface has to fall silent on its
    /// own — this pins the property the banner depends on rather than a second suppression
    /// path that could drift from it.
    #[test]
    fn a_watcher_has_no_hero_to_command() {
        let battle = BattleData { spectating: true, your_ids: Vec::new(), ..Default::default() };
        assert!(battle.active.is_none(), "a watcher was handed an active hero");
        assert!(battle.your_ids.is_empty());
    }
}

// ------------------------------------------------------- the opening card ---

/// How a fight opened, held just long enough to say so.
///
/// **AN OPENING IS THE ONE THING A FIGHT DOES BEFORE YOU CAN ACT, SO IT HAS TO BE
/// ANNOUNCED LIKE ONE.** An ambush costs the party a whole round and a surprise hands
/// it one — the biggest swing in the game that the player did not choose in the moment —
/// and the first cut of `CR-15` reported it as a head-height [`Callout`] over hero slot
/// 0, the same bubble a poison tick uses. That is exactly the wrong loudness: the tell
/// sat in the corner of the arena, at the one instant the eye is everywhere at once
/// because the battle screen has just arrived. A pop-up card, centre-frame, over the
/// beat `[battle] open_grace_ms` already holds still for.
///
/// Deliberately NOT a [`glass::scrim`]: the whole purpose of the grace beat is that you
/// read what is in front of you, and a modal dim over the arena would spend that beat
/// hiding the formation you are being told to worry about.
#[derive(Resource, Default)]
pub(crate) struct BattleOpening {
    /// `"ambush"`, `"surprise"`, or `"rolled"` for the ordinary bell.
    ///
    /// ⚠️ **THE ORDINARY OPENING USED TO SAY NOTHING**, on the reasoning that nothing had
    /// happened to the party — everyone simply rolled. Played, that reads as a fault:
    /// `open_grace_ms` holds the whole arena still for two seconds and, with no card, the
    /// screen just sits there and then snaps into motion. Reported as *"the whole screen is
    /// frozen and then it suddenly flickers and starts"*. The beat is real and deliberate;
    /// it needed something in it saying so.
    pub(crate) kind: Option<&'static str>,
    pub(crate) age: f32,
}

impl BattleOpening {
    /// Raise the card for a `battle.started`'s `opening` word. An unknown word — a
    /// future arm, or an older server — says nothing rather than guessing.
    pub(crate) fn raise(&mut self, opening: &str) {
        self.kind = match opening {
            "ambush" => Some("ambush"),
            "surprise" => Some("surprise"),
            meld_proto::statuses::RESCUED => Some(meld_proto::statuses::RESCUED),
            // Anything else is the ordinary bell. An unknown word from a future arm or an
            // older server lands here too, which is the right failure: a fight that opens
            // some way this client has never heard of still gets a card saying it started.
            _ => Some("rolled"),
        };
        self.age = 0.0;
    }

    /// One word and its colour. The turn-order bar above it already shows who goes first.
    pub(crate) fn card(&self) -> Option<(&'static str, Color)> {
        match self.kind? {
            "ambush" => Some(("AMBUSHED!", Color::srgb(1.0, 0.36, 0.3))),
            "surprise" => Some(("SURPRISE!", Color::srgb(0.62, 0.98, 0.55))),
            "rolled" => Some(("FIGHT!", glass::TITLE)),
            meld_proto::statuses::RESCUED => Some(("TANSY PICKS YOU UP!", Color::srgb(0.62, 0.98, 0.55))),
            _ => None,
        }
    }
}

/// Marker for the opening card's root.
#[derive(Component)]
pub(crate) struct OpeningCardRoot;

/// Clear the card between fights. Every fight opens SOME way, so a stale `kind` would
/// re-announce the last fight's ambush over this fight's bell — and the card is raised
/// from `battle.started`, which arrives before `OnEnter(Screen::Battle)` runs.
pub(crate) fn reset_battle_opening(mut open: ResMut<BattleOpening>) {
    open.kind = None;
    open.age = 0.0;
}

/// Immediate-mode: the centred AMBUSHED!/SURPRISE! card, punched in at the bell and
/// faded out over `feel.opening_ttl`.
///
/// Rebuilt every frame while it lives, like every other card here — it carries no
/// button and no state, so there is nothing to preserve across frames, and the punch
/// (an overshoot on the headline's size, easing back) is then free.
pub(crate) fn render_opening_card(
    mut commands: Commands,
    time: Res<Time>,
    feel: Res<crate::feel::BattleFeel>,
    mut open: ResMut<BattleOpening>,
    existing: Query<Entity, With<OpeningCardRoot>>,
) {
    for e in &existing {
        commands.entity(e).despawn();
    }
    let Some((head, col)) = open.card() else { return };
    let ttl = feel.opening_ttl.max(0.01);
    open.age += time.delta_secs();
    if open.age >= ttl {
        open.kind = None;
        return;
    }
    let t = (open.age / ttl).clamp(0.0, 1.0);
    // Punch: the headline overshoots its size and eases back over the first fifth of the
    // card's life, then holds. A card that simply appears at its final size has no beat,
    // and this is a beat the player is being asked to stop and read.
    let punch = 1.0 + 0.45 * (1.0 - (t / 0.2).clamp(0.0, 1.0)).powi(2);
    // …and it fades over the last third rather than blinking out, so the arena comes
    // back rather than the card being replaced by a hole.
    let alpha = ((1.0 - t) / 0.34).clamp(0.0, 1.0);
    let fade = |c: Color| c.with_alpha(alpha);
    commands
        .spawn((
            OpeningCardRoot,
            // Root UI nodes have no reliable draw order between separate roots, and the
            // battle HUD's own panels are roots. Above them, below the loot report (100)
            // — a fight cannot be opening and ending at once, but the ordering should say
            // which one wins if it ever does.
            GlobalZIndex(90),
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                // BELOW THE PACK, above the command window — the empty band of ground
                // between the enemy nameplates and the menu. Measured by rendering it:
                // at a third of the way down (the first cut) the card sat squarely over
                // the creatures and their HP bars, hiding the formation the grace beat
                // exists for you to READ. Which is also why this is not a `glass::scrim`.
                top: Val::Percent(52.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::FlexStart,
                flex_direction: FlexDirection::Column,
                ..default()
            },
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    border_radius: BorderRadius::all(Val::Px(10.0)),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(6.0),
                    padding: UiRect::axes(Val::Px(34.0), Val::Px(18.0)),
                    border: UiRect::all(Val::Px(2.0)),
                    ..default()
                },
                BackgroundColor(fade(Color::srgba(0.05, 0.06, 0.1, 0.82))),
                BorderColor::all(fade(col)),
            ))
            .with_children(|p| {
                p.spawn((
                    Text::new(head),
                    TextFont { font_size: FontSize::Px(38.0 * punch), ..default() },
                    TextColor(fade(col)),
                ));
            });
        });
}

#[cfg(test)]
mod opening_card_tests {
    use super::*;

    fn card_lines(kind: &str, feel: crate::feel::BattleFeel) -> Vec<String> {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        let mut open = BattleOpening::default();
        open.raise(kind);
        app.insert_resource(open);
        app.insert_resource(feel);
        app.add_systems(Update, render_opening_card);
        app.update();
        let mut q = app.world_mut().query::<&Text>();
        q.iter(app.world()).map(|t| t.0.clone()).collect()
    }

    #[test]
    fn the_opening_card_is_one_word() {
        for (kind, head) in [("ambush", "AMBUSHED!"), ("surprise", "SURPRISE!"), ("rolled", "FIGHT!")] {
            assert_eq!(card_lines(kind, crate::feel::BattleFeel::default()), vec![head.to_string()]);
        }
    }

    /// ⚠️ **EVERY OPENING DRAWS A CARD NOW, AND THIS TEST USED TO ASSERT THE OPPOSITE.**
    /// It read: *"an ordinary opening draws NOTHING. Every fight opens some way, so a card
    /// on the rolled case is a card on every fight in the game — which is a card nobody
    /// reads, and the two that matter go with it."*
    ///
    /// That argument is real and it lost to play. `open_grace_ms` holds the entire arena
    /// still for two seconds, and with nothing in that beat the fight reads as *"the whole
    /// screen is frozen and then it suddenly flickers and starts"* — a deliberate pause
    /// indistinguishable from a hang. The beat needs something in it SAYING it is a beat.
    ///
    /// The wallpaper risk is answered by loudness rather than by silence: AMBUSHED! and
    /// SURPRISE! are alarm-coloured (red and green) because they cost or bought you a
    /// round, while FIGHT! wears the ordinary title gold. An unknown word lands on the ordinary card too — a fight that opened some way
    /// this client has never heard of still started.
    #[test]
    fn every_opening_fills_the_beat_it_is_held_for() {
        for word in ["rolled", "", "something_added_later"] {
            let lines = card_lines(word, crate::feel::BattleFeel::default());
            assert!(
                lines.iter().any(|l| l.contains("FIGHT!")),
                "`{word}` left the grace beat empty: {lines:?}"
            );
        }
    }

    /// It clears itself. The card is raised from `battle.started` and torn down by a
    /// marker despawn on the way out, so a `kind` that outlived its own TTL would sit
    /// over the whole fight — and `reset_battle_opening` only covers leaving the arena.
    #[test]
    fn the_card_does_not_outlive_its_own_welcome() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        let mut open = BattleOpening::default();
        open.raise("ambush");
        app.insert_resource(open);
        // A tenth of a second of life, so a handful of frames is comfortably past it.
        app.insert_resource(crate::feel::BattleFeel {
            opening_ttl: 0.1,
            ..crate::feel::BattleFeel::default()
        });
        app.add_systems(Update, render_opening_card);
        for _ in 0..20 {
            std::thread::sleep(std::time::Duration::from_millis(10));
            app.update();
        }
        assert!(
            app.world().resource::<BattleOpening>().kind.is_none(),
            "the opening card was still up long after its TTL"
        );
        let mut q = app.world_mut().query::<&OpeningCardRoot>();
        assert_eq!(q.iter(app.world()).count(), 0, "the card's node outlived its state");
    }

    /// And a fresh fight is not told about the last one's. `battle.started` raises the
    /// card BEFORE `OnEnter(Screen::Battle)` runs, so the reset belongs on the way OUT —
    /// which is what this pins.
    #[test]
    fn the_next_fight_does_not_inherit_this_ones_ambush() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        let mut open = BattleOpening::default();
        open.raise("ambush");
        open.age = 0.4;
        app.insert_resource(open);
        app.add_systems(Update, reset_battle_opening);
        app.update();
        let open = app.world().resource::<BattleOpening>();
        assert!(open.kind.is_none(), "the ambush survived the fight it happened in");
        assert_eq!(open.age, 0.0, "the next fight's card would start part-way through");
    }

    /// The pop-up must sit ABOVE the battle HUD and BELOW the tally, or the one card that
    /// exists to be read at the bell is drawn behind a panel. Bevy gives separate UI roots
    /// no reliable order, so this is an explicit `GlobalZIndex` and worth pinning: the
    /// numbers are in two files.
    #[test]
    fn the_card_is_ordered_between_the_hud_and_the_tally() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        let mut open = BattleOpening::default();
        open.raise("surprise");
        app.insert_resource(open);
        app.insert_resource(crate::feel::BattleFeel::default());
        app.add_systems(Update, render_opening_card);
        app.update();
        let mut q = app.world_mut().query::<(&OpeningCardRoot, &GlobalZIndex)>();
        let z = q.iter(app.world()).map(|(_, z)| z.0).next().expect("no card root");
        assert!(z > 0, "the card is not lifted above the battle HUD's own roots");
        assert!(
            z < 100,
            "the card would cover the loot report, which is drawn at 100 (`overlays.rs`)"
        );
    }
}

#[cfg(test)]
mod stage_tests {
    use super::*;
    use crate::delve_arena::{BACK, FRONT, HALF};

    #[test]
    fn four_parties_stand_all_round_the_creatures() {
        let s = stage_for(4);
        assert!(((s.south + s.north) * 0.5 - s.middle).abs() < 0.05, "the creatures are not midway");
        let reach = [s.south - s.middle, s.middle - s.north, s.side];
        assert!(reach.iter().all(|r| (r - reach[0]).abs() < 1.0), "{reach:?}");
        assert!(s.south > stage_for(3).south && s.camera > stage_for(3).camera);
    }

    #[test]
    fn the_view_glides_back_when_a_party_joins() {
        let (near, far) = (Vec2::new(1.0, 0.4), Vec2::new(2.2, -1.6));
        assert_eq!(ease_framing(None, near, 0.016), near, "a fight must not open mid-glide");
        let first = ease_framing(Some(near), far, 0.016);
        assert!(first.x > near.x && first.x < 1.2, "{first}");
        let settled = (0..200).fold(near, |at, _| ease_framing(Some(at), far, 0.016));
        assert!(settled.distance(far) < 0.01, "{settled}");
    }

    #[test]
    fn two_packs_close_on_a_party_from_both_sides() {
        let (left, right) = (seat_round(0, false, 0, 1), seat_round(1, false, 0, 1));
        assert!(left.0.x < -4.05 && right.0.x > 4.05, "a pack stands among the heroes");
        assert_eq!((left.1.x, right.1.x), (1.0, -1.0), "they do not look at the party");
        let third = seat_round(2, false, 0, 1);
        assert!(third.0.z < SURROUNDED.south - 3.0 && third.1.y > 0.0);
        let fourth = seat_round(3, false, 0, 1);
        assert!(fourth.0.z > SURROUNDED.south + SURROUNDED.behind + 3.0 && fourth.1.y < 0.0);
        let body = |id: &str, hp, front: &str| CombatantView {
            id: id.into(),
            name: id.into(),
            hp,
            max_hp: 40,
            gauge: 0.0,
            is_player: false,
            player_id: None,
            level: 1,
            statuses: vec![front.into()],
        };
        let caught = |foes: Vec<CombatantView>| surrounded(&BattleData { combatants: foes, ..default() });
        assert!(caught(vec![body("a", 9, "front:0"), body("b", 9, "front:1")]));
        assert!(!caught(vec![body("a", 0, "front:0"), body("b", 9, "front:1")]), "one side of them is clear");
        assert!(!caught(vec![body("a", 9, "front:1"), body("b", 9, "front:1")]), "they all came from one side");
        let round = |n: usize| {
            let foes = (0..n).map(|f| body(&f.to_string(), 9, &format!("front:{f}"))).collect();
            BattleData { combatants: foes, ..default() }
        };
        assert_eq!(packs_round(&round(4)).len(), 4, "two packs share a side");
        assert!(stage_of(&round(4), true).camera > stage_of(&round(3), true).camera, "the nearest pack is off the picture");
        let mut seats: Vec<Vec3> = Vec::new();
        for (front, back, i) in (0..4).flat_map(|f| [false, true].into_iter().flat_map(move |b| (0..3).map(move |i| (f, b, i)))) {
            let at = seat_round(front, back, i, 3).0;
            assert!(seats.iter().all(|s| s.distance(at) > 1.8), "two bodies on one spot");
            const RING: f32 = 0.95;
            assert!(at.x.abs() <= HALF as f32 && at.z >= BACK as f32 && at.z + RING <= FRONT as f32, "{at}");
            seats.push(at);
        }
    }

    #[test]
    fn everyone_stands_inside_the_room() {
        // The outer edge of the command wheel round whoever is choosing.
        const WHEEL: f32 = 2.05;
        for parties in 1..=4 {
            let s = stage_for(parties);
            assert!(s.south + s.behind + WHEEL <= FRONT as f32, "{parties}");
            assert!(s.north - 1.0 >= BACK as f32 && s.side + 1.0 <= HALF as f32, "{parties}");
        }
    }
}

#[cfg(test)]
mod action_clip_tests {
    use super::*;

    fn psyker(asked: &str) -> Option<&str> {
        let own = ["attack", "gravity_well", "kinetic_aegis", "mind_spike", "temporal_anchor"];
        clip_for(asked, |c| own.contains(&c))
    }

    #[test]
    fn a_psyker_spell_plays_its_own_clip() {
        for key in ["gravity_well", "kinetic_aegis", "mind_spike", "temporal_anchor"] {
            for verb in ["cast", "reinforce"] {
                let fired = fired_skill(QueuedKind::Focus(verb, key));
                assert_eq!(psyker(action_clip(None, fired.as_deref())), Some(key), "{verb}");
            }
        }
    }

    #[test]
    fn an_aspect_borrows_the_spell_it_deepens() {
        assert_eq!(psyker("anchor"), Some("gravity_well"));
        assert_eq!(psyker("shield"), Some("kinetic_aegis"));
        assert_eq!(psyker("acceleration"), Some("temporal_anchor"));
    }

    #[test]
    fn no_psyker_spell_leaves_the_body_standing_still() {
        for s in meld_proto::skills::SKILLS.iter().filter(|s| s.class == "psyker") {
            assert!(psyker(s.key).is_some(), "{}", s.key);
        }
    }

    #[test]
    fn a_turn_with_no_new_spell_does_not_replay_the_last_one() {
        for kind in [QueuedKind::Hold, QueuedKind::Focus("revoke", "mind_spike"), QueuedKind::Attack] {
            assert_eq!(action_clip(None, fired_skill(kind).as_deref()), GENERIC_STRIKE);
        }
    }

    #[test]
    fn what_the_server_says_was_cast_wins() {
        assert_eq!(action_clip(Some("mind_spike"), Some("cast:gravity_well")), "mind_spike");
    }

    #[test]
    fn another_class_never_swings_to_help_a_friend() {
        assert_eq!(clip_for("mend_all", |c| c == GENERIC_STRIKE), None);
    }

    fn drawn(s: &'static meld_proto::skills::SkillDef) -> Option<&'static str> {
        let art = crate::world_render::class_clips(s.class);
        clip_for(s.key, |c| art.iter().any(|(name, ..)| *name == c))
    }

    #[test]
    fn an_upgrade_plays_the_ability_it_replaces() {
        let clip = |key| drawn(meld_proto::skills::skill(key).unwrap());
        assert_eq!(clip("crushing_blow"), Some("power_strike"));
        assert_eq!(clip("apex_predator"), Some("frenzy"));
        assert_eq!(clip("assassinate"), Some("backstab"));
    }

    #[test]
    fn help_moves_the_body_in_every_class() {
        let helps = |s: &&meld_proto::skills::SkillDef| !swings_at_a_foe(s.key) && s.class != "psyker";
        for s in meld_proto::skills::SKILLS.iter().filter(helps) {
            let clip = drawn(s);
            assert!(clip.is_some_and(|c| c != GENERIC_STRIKE), "{} plays {clip:?}", s.key);
        }
    }
}

#[cfg(test)]
mod battle_pose_tests {
    use crate::hd2d::{dir_index, DIRS};
    use bevy::prelude::*;

    /// A battle hero is LOCKED facing the fight and drawn through the world→screen
    /// mapping with no pose override, so every edge a party can stand on resolves to the
    /// pose that looks AT the centre of the arena — your own party from behind, a joined
    /// ally in profile.
    ///
    /// ⚠️ **THIS REPLACES A TEST OF THE RETIRED THREE-QUARTER OVERRIDE**, which asserted a
    /// pair of literal screen-space indices (3/5) chosen off `root.x`. That is the shape of
    /// assertion that could not see its own bug: `root.x` is a SOUTH-edge idea, so a joined
    /// ally on the west or east edge got a pose picked for somebody else's line, and the
    /// test agreed because it only ever asked about the south. The rule is the heading, and
    /// the heading is already in the world facing — so this asks the mapping, not a table.
    #[test]
    fn every_party_edge_is_drawn_looking_at_the_fight() {
        // Ground-projected camera forward for `Vec3::new(0.0, 8.6, 11.2)` looking at the
        // arena, and the screen-right that goes with it.
        let (fwd, right) = (Vec2::new(0.0, -1.0), Vec2::new(1.0, 0.0));
        // The four edges' world facings: your own party (south, looking north) and the
        // three a joined ally can take, each looking at the centre.
        for (edge, facing, want) in [
            ("south", Vec2::new(0.0, -1.0), "north"),
            ("north", Vec2::new(0.0, 1.0), "south"),
            ("west", Vec2::new(1.0, 0.0), "east"),
            ("east", Vec2::new(-1.0, 0.0), "west"),
        ] {
            let toward_cam = -facing.dot(fwd);
            let screen_right = facing.dot(right);
            assert_eq!(
                DIRS[dir_index(Vec2::new(screen_right, toward_cam))],
                want,
                "a hero on the {edge} edge is drawn turned away from the arena it is facing"
            );
        }
    }
}

#[cfg(test)]
mod simultaneous_turn_tests {
    use super::*;

    /// Every hero that acts must be able to animate. `fire_order` builds no command at
    /// all for an aimed order with no target, so the set of kinds that need one has to be
    /// the same on both sides: a kind `needs_a_target` misses is an order thrown away in
    /// silence, and one it over-claims is an order that never fires.
    #[test]
    fn the_aimed_orders_are_the_ones_that_need_aiming() {
        for kind in [QueuedKind::Attack, QueuedKind::Skill("power_strike")] {
            assert!(needs_a_target(kind), "{kind:?} builds no command without a target");
        }
        for kind in [QueuedKind::Defend, QueuedKind::Flee, QueuedKind::Hold] {
            assert!(!needs_a_target(kind), "{kind:?} is not aimed and must still fire");
        }
    }

    /// A self-cast `Skill` (the registry says `Target::Caster`) must NOT be treated as
    /// aimed: `order_side`/`begin_order`/`queue_order` already queue it with
    /// `target: None` by design (see `Order`'s own doc comment), so if `needs_a_target`
    /// disagreed, `auto_fire_queued` would hold the order forever waiting for a target
    /// that a self-cast skill never receives — and a held order permanently excludes
    /// its hero from `pick_active`/`next_commandable`, locking the whole character out
    /// of the command menu for the rest of the fight. This was a real regression:
    /// Second Wind (Hunter, unlock 5) reproduced it exactly.
    #[test]
    fn a_self_cast_skill_is_not_aimed_and_must_still_fire() {
        for key in ["second_wind", "iron_lung", "rite_of_rest"] {
            assert!(
                !needs_a_target(QueuedKind::Skill(key)),
                "{key} is self-cast (Target::Caster) and must fire with no target"
            );
        }
    }

    /// `needs_a_target` alone isn't enough — `fire_order` (via `command_for_order`)
    /// must actually agree and build a real command. This was a real regression, one
    /// function downstream of the fix above: `needs_a_target` correctly stopped
    /// holding Second Wind's order forever, but `command_for_order`'s `Skill` arm
    /// still used `target.map(...)` (drop-on-`None`) instead of `unwrap_or("")` (like
    /// `Focus`/`Hold`), so the order the client believed had "fired" built no
    /// `ClientCmd` at all and never reached the server — the hero's gauge was never
    /// reset, and it sat frozen until the server's 15s no-action auto-Defend timeout
    /// eventually forced a turn, reading as "stuck for about two turns."
    #[test]
    fn a_self_cast_skill_actually_builds_a_command_with_no_target() {
        for key in ["second_wind", "iron_lung", "rite_of_rest"] {
            assert!(
                command_for_order("b1", "hero1", QueuedKind::Skill(key), None).is_some(),
                "{key} must build a real command even with target: None, or the order \
                 is silently dropped and the hero's gauge never resets"
            );
        }
    }
}
