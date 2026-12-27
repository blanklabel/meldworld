//! The floor plan shown in place of the corner map inside a delve (DG-11): walls,
//! doors, stairs and ways out, filled in as the party walks the floor.
//!
//! The server sends the stretch of floor round the party, so this is drawn from the same
//! snapshot the world is. What has been walked near is remembered here, per floor, along
//! with the walls, stairs and doors that stood there.

use std::collections::{HashMap, HashSet};

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use meld_client::glass;
use meld_client::net::EntityKind;

use crate::overworld::{spawn_compass_label, COMPASS_LABEL_SIZE, MINIMAP_BORDER};

/// Cells within this many of the party are mapped for good.
const SIGHT: i32 = 8;
/// Within this many cells the snapshot is sure to hold everything, so a remembered door that
/// is missing from it has been opened. Under the server's `delve_view_tiles`.
const SURE: i32 = 16;
/// The most room the plan itself may take, in screen pixels.
const MOST: Vec2 = Vec2::new(310.0, 220.0);
/// Room left at each side of the plan for the compass letters.
const SIDE: f32 = 18.0;

type Cell = (i32, i32);

/// What stands on a cell of the plan.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Mark {
    Wall,
    Door,
    Stairs,
    Exit,
    Chest,
    Node,
    Foe,
    Boss,
}

impl Mark {
    fn colour(self) -> [u8; 4] {
        match self {
            Mark::Wall => [168, 176, 192, 255],
            Mark::Door => [224, 140, 56, 255],
            Mark::Stairs => [217, 140, 255, 255],
            Mark::Exit => [102, 217, 255, 255],
            Mark::Chest => [255, 209, 77, 255],
            Mark::Node => [128, 242, 128, 255],
            Mark::Foe | Mark::Boss => [255, 102, 89, 255],
        }
    }

    /// Stays where it is, so is remembered once seen.
    fn is_fixed(self) -> bool {
        matches!(self, Mark::Wall | Mark::Door | Mark::Stairs | Mark::Exit)
    }

    /// Drawn as a cross rather than one cell, so it can be picked out.
    fn is_large(self) -> bool {
        matches!(self, Mark::Stairs | Mark::Exit | Mark::Boss)
    }
}

const GROUND: Color = Color::srgba(0.03, 0.04, 0.07, 0.94);
const FLOOR: [u8; 4] = [58, 66, 82, 255];
const PARTY: [u8; 4] = [255, 255, 255, 255];

#[derive(Resource, Default)]
pub(crate) struct FloorMap {
    /// Mapped cells by floor, so a floor walked back into is still drawn.
    seen: HashMap<u32, HashSet<Cell>>,
    /// What stood on the mapped cells that does not move, by floor: the snapshot no longer
    /// carries it once the party is far from it.
    memory: HashMap<u32, HashMap<Cell, Mark>>,
    size: (u32, u32),
    drawn: Vec<u8>,
    image: Handle<Image>,
}

#[derive(Component)]
pub(crate) struct FloorMapRoot;

/// How tall the panel stands for a floor `rows` deep, so the line under it can sit
/// clear of it.
pub(crate) fn panel_height(cols: u32, rows: u32) -> f32 {
    rows as f32 * cell_px(cols, rows) + (SIDE + MINIMAP_BORDER) * 2.0
}

/// Screen pixels per cell. The picture is one texture pixel per cell, so a whole
/// number here keeps every wall the same thickness.
fn cell_px(cols: u32, rows: u32) -> f32 {
    (MOST.x / cols.max(1) as f32).min(MOST.y / rows.max(1) as f32).floor().max(2.0)
}

impl FloorMap {
    /// The same plan, as large as the menu's map page has room for.
    pub(crate) fn draw(&self, page: &mut ChildSpawnerCommands, has_map: bool) {
        const TALLEST: f32 = 460.0;
        if !has_map {
            page.spawn(glass::text("No map. An Explorer in the party keeps one.", 16.0, glass::DIM));
            return;
        }
        if self.size.0 == 0 {
            return;
        }
        let aspect = self.size.0 as f32 / self.size.1.max(1) as f32;
        page.spawn((
            Node {
                align_self: AlignSelf::Center,
                width: Val::Percent(100.0),
                max_width: Val::Px(TALLEST * aspect + 2.0 * SIDE),
                padding: UiRect::all(Val::Px(SIDE)),
                flex_shrink: 0.0,
                border_radius: BorderRadius::all(Val::Px(6.0)),
                ..default()
            },
            BackgroundColor(GROUND),
        ))
        .with_child((
            ImageNode { image_mode: NodeImageMode::Stretch, ..ImageNode::new(self.image.clone()) },
            Node { width: Val::Percent(100.0), aspect_ratio: Some(aspect), ..default() },
        ));
    }
}

fn inside(size: Cell, (x, y): Cell) -> bool {
    x >= 0 && y >= 0 && x < size.0 && y < size.1
}

fn cross((x, y): Cell) -> [Cell; 5] {
    [(x, y), (x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)]
}

fn reveal(seen: &mut HashSet<Cell>, size: Cell, party: Cell) {
    for dy in -SIGHT..=SIGHT {
        for dx in -SIGHT..=SIGHT {
            let cell = (party.0 + dx, party.1 + dy);
            if dx * dx + dy * dy <= SIGHT * SIGHT && inside(size, cell) {
                seen.insert(cell);
            }
        }
    }
}

/// The floor the party could walk to, among the cells mapped. A map file's blank space is
/// not floor and is not sent as wall either, so what the walls shut off is what tells them
/// apart.
fn walkable(size: Cell, marks: &HashMap<Cell, Mark>, seen: &HashSet<Cell>, party: Cell) -> HashSet<Cell> {
    let mut open = HashSet::new();
    let mut queue = vec![party];
    while let Some(cell) = queue.pop() {
        if !inside(size, cell)
            || !seen.contains(&cell)
            || marks.get(&cell) == Some(&Mark::Wall)
            || !open.insert(cell)
        {
            continue;
        }
        queue.extend(cross(cell));
    }
    open
}

/// The plan as RGBA, one pixel per cell, clear where nothing has been mapped.
fn paint(size: Cell, marks: &HashMap<Cell, Mark>, seen: &HashSet<Cell>, party: Cell) -> Vec<u8> {
    let open = walkable(size, marks, seen, party);
    let mut out = vec![0u8; (size.0.max(0) * size.1.max(0)) as usize * 4];
    let mut put = |cell: Cell, colour: [u8; 4]| {
        if inside(size, cell) {
            let at = (cell.0 + cell.1 * size.0) as usize * 4;
            out[at..at + 4].copy_from_slice(&colour);
        }
    };
    for &cell in seen {
        if let Some(mark) = marks.get(&cell) {
            put(cell, mark.colour());
        } else if open.contains(&cell) {
            put(cell, FLOOR);
        }
    }
    // Over the ground, so a neighbouring floor cell cannot paint out an arm.
    for (&cell, mark) in marks {
        if mark.is_large() && seen.contains(&cell) {
            cross(cell).into_iter().for_each(|c| put(c, mark.colour()));
        }
    }
    cross(party).into_iter().for_each(|c| put(c, PARTY));
    out
}

fn picture(size: (u32, u32), data: Vec<u8>) -> Image {
    let mut image = Image::new(
        Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::nearest();
    image
}

/// The last delve's plan says nothing about the next one's.
pub(crate) fn forget(mut map: ResMut<FloorMap>) {
    map.seen.clear();
    map.memory.clear();
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn update(
    mut commands: Commands,
    perks: Res<crate::PerksRes>,
    world: Res<crate::Overworld>,
    session: Res<crate::Session>,
    scene: Res<crate::world_render::DungeonSceneRes>,
    mut map: ResMut<FloorMap>,
    mut images: ResMut<Assets<Image>>,
    root: Query<Entity, With<FloorMapRoot>>,
    mut drawn_from: Local<u64>,
) {
    let delving = scene.active && scene.delve;
    if !delving || perks.0.explorer_map == 0 {
        if !delving {
            map.seen.clear();
            map.memory.clear();
        }
        for e in &root {
            commands.entity(e).despawn();
        }
        return;
    }
    // Everything on the plan comes from the snapshot, so it is worked out once per
    // snapshot and not once per frame (DG-40).
    if !root.is_empty() && *drawn_from == world.seq && !scene.is_changed() && !perks.is_changed() {
        return;
    }
    *drawn_from = world.seq;
    let size = (scene.width, scene.height);
    let Some(me) = world.entities.get(&session.player_id) else { return };
    let party = (me.x.floor() as i32, me.y.floor() as i32);
    // Until this floor's own walls have arrived, the snapshot is still the last one's.
    let walls = format!("dwall-{}-", scene.floor);
    if size.0 == 0 || size.1 == 0 || !world.entities.keys().any(|id| id.starts_with(&walls)) {
        return;
    }

    let tier = perks.0.explorer_map;
    let mut marks: HashMap<Cell, Mark> = HashMap::new();
    for (id, e) in &world.entities {
        let mark = match e.kind {
            EntityKind::Obstacle if id.starts_with(&walls) => Mark::Wall,
            EntityKind::Obstacle if id.starts_with("ddoor-") => Mark::Door,
            EntityKind::Stair => Mark::Stairs,
            EntityKind::Portal if crate::overworld::is_walked_out_of(id) => Mark::Exit,
            EntityKind::Chest if tier >= 2 => Mark::Chest,
            EntityKind::Resource if tier >= 3 => Mark::Node,
            EntityKind::Monster if id.starts_with("dboss-") => Mark::Boss,
            EntityKind::Monster => Mark::Foe,
            _ => continue,
        };
        marks.insert((e.x.floor() as i32, e.y.floor() as i32), mark);
    }

    let cells = (size.0 as i32, size.1 as i32);
    let FloorMap { seen, memory, .. } = &mut *map;
    let seen = seen.entry(scene.floor).or_default();
    // The server's fog says what the group has actually seen (DG-20), round corners and
    // all; a circle round the party is the fallback for a snapshot without it.
    match world.fog.as_ref().filter(|f| f.floor == scene.floor) {
        Some(fog) => seen.extend(
            (fog.y0..fog.y0 + fog.h)
                .flat_map(|y| (fog.x0..fog.x0 + fog.w).map(move |x| (x, y)))
                .filter(|&(x, y)| fog.at(x, y) >= 1)
                .map(|(x, y)| (x as i32, y as i32)),
        ),
        None => reveal(seen, cells, party),
    }
    let memory = memory.entry(scene.floor).or_default();
    for (&cell, &mark) in &marks {
        if mark.is_fixed() && seen.contains(&cell) {
            memory.insert(cell, mark);
        }
    }
    // A door the snapshot should hold and does not has been opened.
    memory.retain(|&(x, y), mark| {
        *mark != Mark::Door
            || marks.get(&(x, y)) == Some(&Mark::Door)
            || (x - party.0).abs() > SURE
            || (y - party.1).abs() > SURE
    });
    let mut known = memory.clone();
    known.extend(marks.iter().filter(|(_, m)| !m.is_fixed()).map(|(&c, &m)| (c, m)));
    let drawn = paint(cells, &known, seen, party);

    if map.size != size {
        map.size = size;
        map.image = images.add(picture(size, drawn.clone()));
        map.drawn = drawn;
        // Rebuilt next frame at the new size.
        for e in &root {
            commands.entity(e).despawn();
        }
        return;
    }
    if map.drawn != drawn {
        if let Some(mut image) = images.get_mut(&map.image) {
            image.data = Some(drawn.clone());
        }
        map.drawn = drawn;
    }
    if !root.is_empty() {
        return;
    }

    let px = cell_px(size.0, size.1);
    let (w, h) = (size.0 as f32 * px, size.1 as f32 * px);
    let inner = Vec2::new(w, h) + Vec2::splat(SIDE * 2.0);
    commands
        .spawn((
            FloorMapRoot,
            // Cleared with the rest of the walking HUD when a fight takes the screen.
            crate::OverworldRoot,
            Node {
                border_radius: BorderRadius::all(Val::Px(6.0)),
                position_type: PositionType::Absolute,
                right: Val::Px(14.0),
                top: Val::Px(14.0),
                width: Val::Px(inner.x + MINIMAP_BORDER * 2.0),
                height: Val::Px(panel_height(size.0, size.1)),
                border: UiRect::all(Val::Px(MINIMAP_BORDER)),
                ..default()
            },
            BorderColor::all(glass::EDGE_SOFT),
            BackgroundColor(GROUND),
        ))
        .with_children(|p| {
            p.spawn((
                ImageNode {
                    image_mode: NodeImageMode::Stretch,
                    ..ImageNode::new(map.image.clone())
                },
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(SIDE),
                    top: Val::Px(SIDE),
                    width: Val::Px(w),
                    height: Val::Px(h),
                    ..default()
                },
            ));
            let mid = inner / 2.0 - Vec2::splat(COMPASS_LABEL_SIZE / 2.0);
            let inset = 2.0;
            spawn_compass_label(p, "N", Some(mid.x), Some(inset), None, None);
            spawn_compass_label(p, "S", Some(mid.x), None, None, Some(inset));
            spawn_compass_label(p, "W", Some(inset), Some(mid.y), None, None);
            spawn_compass_label(p, "E", None, Some(mid.y), Some(inset), None);
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 9x5 floor: a walled room on the left, blank space to the right of it.
    fn room() -> HashMap<Cell, Mark> {
        let mut marks = HashMap::new();
        for x in 0..5 {
            marks.insert((x, 0), Mark::Wall);
            marks.insert((x, 4), Mark::Wall);
        }
        for y in 0..5 {
            marks.insert((0, y), Mark::Wall);
            marks.insert((4, y), Mark::Wall);
        }
        marks
    }

    fn at(plan: &[u8], width: i32, (x, y): Cell) -> [u8; 4] {
        let i = (x + y * width) as usize * 4;
        [plan[i], plan[i + 1], plan[i + 2], plan[i + 3]]
    }

    #[test]
    fn only_what_has_been_walked_near_is_drawn() {
        let mut seen = HashSet::new();
        reveal(&mut seen, (40, 5), (2, 2));
        assert!(seen.contains(&(2 + SIGHT, 2)));
        assert!(!seen.contains(&(3 + SIGHT, 2)));
        let plan = paint((40, 5), &room(), &HashSet::new(), (2, 2));
        assert_eq!(at(&plan, 40, (0, 0)), [0, 0, 0, 0], "a wall nobody has seen");
    }

    #[test]
    fn blank_space_past_the_walls_is_not_drawn_as_floor() {
        let mut seen = HashSet::new();
        reveal(&mut seen, (9, 5), (2, 2));
        let plan = paint((9, 5), &room(), &seen, (2, 2));
        assert_eq!(at(&plan, 9, (4, 2)), Mark::Wall.colour());
        assert_eq!(at(&plan, 9, (1, 1)), FLOOR);
        assert_eq!(at(&plan, 9, (2, 2)), PARTY);
        assert_eq!(at(&plan, 9, (6, 2)), [0, 0, 0, 0], "outside the walls");
    }

    #[test]
    fn floor_is_only_drawn_where_the_party_has_been_near() {
        // Walls the party has left far behind are remembered, so the flood of open floor
        // stops at them; a cell nobody has seen is never drawn.
        let mut marks = room();
        marks.insert((4, 2), Mark::Wall);
        let mut seen = HashSet::new();
        reveal(&mut seen, (40, 5), (2, 2));
        let plan = paint((40, 5), &marks, &seen, (2, 2));
        assert_eq!(at(&plan, 40, (20, 2)), [0, 0, 0, 0], "beyond the wall and the sight");
    }

    #[test]
    fn a_door_shows_and_the_floor_behind_it_is_mapped() {
        let mut marks = room();
        marks.insert((4, 2), Mark::Door);
        for x in 5..9 {
            marks.insert((x, 1), Mark::Wall);
            marks.insert((x, 3), Mark::Wall);
        }
        marks.insert((8, 2), Mark::Wall);
        let mut seen = HashSet::new();
        reveal(&mut seen, (9, 5), (2, 2));
        let plan = paint((9, 5), &marks, &seen, (2, 2));
        assert_eq!(at(&plan, 9, (4, 2)), Mark::Door.colour());
        assert_eq!(at(&plan, 9, (6, 2)), FLOOR);
    }
}
