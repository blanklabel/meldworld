//! Authored-dungeon visualizer (DG-6a).
//!
//! Renders a [`DungeonDef`] to a self-contained top-down **SVG** — every floor as a
//! glyph grid with the walls, entrance, exit, stairs, traps, levers/plates, doors/
//! gates, keys, boss, and treasure marked and labelled — so a designer or agent can
//! *see* what they authored, and eyeball the critical path, without running the
//! game.
//!
//! This is the honest, buildable slice of DG-6: real rendering of exactly the
//! elements the in-game view shows, but from the compiled `DungeonDef` rather than a
//! live server (which needs DG-3b's wire surface, pending SC-3). It doubles as the
//! **reference the Bevy renderer (DG-6b) will match**. Pure: `DungeonDef` → `String`.
//!
//! ```
//! let d = meld_dungeon_content::by_name("verdant_barrow").unwrap();
//! let svg = meld_dungeon_viz::to_svg(d);
//! assert!(svg.starts_with("<svg"));
//! ```

use std::collections::HashMap;
use std::fmt::Write;

use meld_dungeon_content::{DungeonDef, ObjectKind, StairDir};

const CELL: usize = 30;
const MARGIN: usize = 24;
const FLOOR_GAP: usize = 44;
const HEADER: usize = 68;

/// What to draw on top of a cell: a coloured chip + a short glyph + the object id.
struct Marker {
    glyph: &'static str,
    fill: &'static str,
    id: String,
}

/// Render `def` to a standalone SVG document (light + dark friendly via a neutral
/// palette). Floors are stacked top-to-bottom, floor 0 first.
pub fn to_svg(def: &DungeonDef) -> String {
    let markers = collect_markers(def);

    let grid_w = def.grids.iter().map(|g| g.width).max().unwrap_or(0);
    let width = MARGIN * 2 + grid_w * CELL;
    let width = width.max(360);

    // Vertical layout: header, then each floor (label + grid), then a legend.
    let mut body = String::new();
    let mut y = HEADER;
    for (fi, g) in def.grids.iter().enumerate() {
        let _ = write!(
            body,
            r#"<text x="{}" y="{}" class="flabel">Floor {}</text>"#,
            MARGIN,
            y - 8,
            fi
        );
        for cy in 0..g.height {
            for cx in 0..g.width {
                let cell = g.at(cx, cy);
                let px = MARGIN + cx * CELL;
                let py = y + cy * CELL;
                draw_cell(&mut body, cell, px, py);
                if let Some(m) = markers.get(&(fi, cx, cy)) {
                    draw_marker(&mut body, m, px, py);
                }
            }
        }
        y += g.height * CELL + FLOOR_GAP;
    }

    let legend_h = draw_legend(&mut body, MARGIN, y, width - MARGIN * 2);
    let height = y + legend_h + MARGIN;

    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}" font-family="ui-sans-serif, system-ui, sans-serif">
<style>
  .bg {{ fill: #f4f1ea; }}
  .wall {{ fill: #2b2f3a; }}
  .floor {{ fill: #e8e4d8; }}
  .grid {{ stroke: #cfc9ba; stroke-width: 0.5; }}
  .title {{ fill: #1c1f26; font-size: 20px; font-weight: 700; }}
  .subtitle {{ fill: #6b6456; font-size: 12px; }}
  .flabel {{ fill: #4a4636; font-size: 13px; font-weight: 600; }}
  .mid {{ fill: #ffffff; font-size: 12px; font-weight: 700; text-anchor: middle; dominant-baseline: central; }}
  .oid {{ fill: #3a3630; font-size: 8px; text-anchor: middle; }}
  .lg {{ fill: #3a3630; font-size: 11px; dominant-baseline: central; }}
</style>
<rect class="bg" x="0" y="0" width="{width}" height="{height}"/>
<text class="title" x="{MARGIN}" y="26">{name}</text>
<text class="subtitle" x="{MARGIN}" y="44">biome: {biome}  ·  {floors} floor(s)  ·  authored dungeon (WG-1)</text>
{body}
</svg>
"##,
        name = esc(&def.name),
        biome = esc(&def.biome),
        floors = def.grids.len(),
    )
}

fn draw_cell(out: &mut String, cell: &meld_dungeon_content::Cell, px: usize, py: usize) {
    use meld_dungeon_content::Tile::*;
    let class = match cell.tile {
        Wall => "wall",
        Floor => "floor",
        Void => return, // void = nothing drawn (negative space)
    };
    let _ = write!(
        out,
        r#"<rect class="{class} grid" x="{px}" y="{py}" width="{CELL}" height="{CELL}"/>"#
    );
}

fn draw_marker(out: &mut String, m: &Marker, px: usize, py: usize) {
    let cx = px + CELL / 2;
    let cy = py + CELL / 2;
    let r = CELL * 36 / 100;
    let _ = write!(
        out,
        r##"<circle cx="{cx}" cy="{cy}" r="{r}" fill="{fill}" stroke="#1c1f26" stroke-width="1"/>"##,
        fill = m.fill
    );
    let _ = write!(out, r#"<text class="mid" x="{cx}" y="{cy}">{}</text>"#, esc(m.glyph));
    let _ = write!(
        out,
        r#"<text class="oid" x="{cx}" y="{ly}">{}</text>"#,
        esc(&m.id),
        ly = py + CELL - 2
    );
}

/// The chip style for each object kind (+ entrance/exit + stair direction).
fn style(kind: &ObjectKind, dir: Option<StairDir>) -> (&'static str, &'static str) {
    match kind {
        ObjectKind::Lever => ("L", "#e08a1e"),
        ObjectKind::Plate { .. } => ("P", "#c8a415"),
        ObjectKind::Key => ("K", "#b8860b"),
        ObjectKind::Pedestal { .. } => ("Pd", "#a1785a"),
        ObjectKind::Trap { .. } => ("T", "#c0392b"),
        ObjectKind::Door { .. } => ("D", "#8a5a2b"),
        ObjectKind::Gate { .. } => ("G", "#6b4423"),
        ObjectKind::Boss { .. } => ("B", "#7b2d8e"),
        // A room's guards (DG-10) — the boss's purple, lighter: the same KIND of thing
        // (a fight holding a door) at ordinary strength.
        ObjectKind::Spawn { .. } => ("M", "#a05fb4"),
        ObjectKind::Chest { .. } => ("$", "#148f77"),
        ObjectKind::Node => ("N", "#4f8f3a"),
        ObjectKind::Vendor(_) => ("V", "#c9a227"),
        // A timer has no cell and is never actually drawn (validation exempts it from
        // being placed) — but `style` matches the model, so it gets a face rather than an
        // `unreachable!()` panic sitting in a rendering path.
        ObjectKind::Timer { .. } => ("⏱", "#5a6a8a"),
        ObjectKind::Mover { .. } => ("↕", "#8a5a2b"),
        ObjectKind::Block => ("■", "#7a6a55"),
        ObjectKind::Teleporter { one_way, .. } => match (dir, one_way) {
            (Some(StairDir::Up), _) => ("◇", "#1f9c9c"),
            (_, true) => ("→", "#1f9c9c"),
            _ => ("◈", "#1f9c9c"),
        },
        ObjectKind::Stray => ("s", "#a05fb4"),
        ObjectKind::Crack => ("c", "#2d6cdf"),
        ObjectKind::Skin { plum } => ("~", if *plum { "#7b2d8e" } else { "#48808a" }),
        ObjectKind::Drip => ("d", "#c0392b"),
        ObjectKind::Lump { red } => ("o", if *red { "#d64650" } else { "#3e76de" }),
        ObjectKind::Twin { .. } => ("II", "#b8932f"),
        ObjectKind::Seal { .. } => ("|", "#b8932f"),
        ObjectKind::Stone => ("v", "#56536b"),
        ObjectKind::Bell => ("b", "#b8932f"),
        ObjectKind::Span => ("-", "#8e8aa8"),
        ObjectKind::Points => ("Y", "#e08a1e"),
        ObjectKind::Buffer => ("]", "#6b4423"),
        ObjectKind::Lamp => ("*", "#c9a227"),
        ObjectKind::Live => ("z", "#c0392b"),
        ObjectKind::Signal => ("i", "#c8a415"),
        ObjectKind::SignalBox => ("I", "#c8a415"),
        ObjectKind::Den => ("n", "#a05fb4"),
        ObjectKind::Cap => ("C", "#9b5a86"),
        ObjectKind::Softbed => ("u", "#b98a5a"),
        ObjectKind::Bed => ("@", "#a8324a"),
        ObjectKind::Heart => ("v", "#a8324a"),
        ObjectKind::Dark => ("#", "#3a2b45"),
        ObjectKind::Glow => ("g", "#3fb08a"),
        ObjectKind::Runner => ("=", "#c0392b"),
        ObjectKind::Censer => ("%", "#b0568f"),
        ObjectKind::Table => ("t", "#148f77"),
        ObjectKind::Platter => ("p", "#c9a227"),
        ObjectKind::Dish => ("f", "#e08a1e"),
        ObjectKind::Seat => ("h", "#8a5a2b"),
        ObjectKind::Seating => ("H", "#8a5a2b"),
        ObjectKind::Burrow => ("O", "#6b4423"),
        ObjectKind::Stair => match dir {
            Some(StairDir::Up) => ("▲", "#2d6cdf"),
            _ => ("▼", "#2d6cdf"),
        },
    }
}

fn collect_markers(def: &DungeonDef) -> HashMap<(usize, usize, usize), Marker> {
    let mut m = HashMap::new();
    for e in &def.entrances {
        m.insert((e.floor, e.x, e.y), Marker { glyph: "IN", fill: "#3aa35a", id: String::new() });
    }
    for e in &def.exits {
        m.insert((e.floor, e.x, e.y), Marker { glyph: "OUT", fill: "#c0392b", id: String::new() });
    }
    for p in &def.placements {
        if let Some(kind) = def.objects.get(&p.id) {
            let (glyph, fill) = style(kind, p.dir);
            m.insert((p.floor, p.x, p.y), Marker { glyph, fill, id: p.id.clone() });
        }
    }
    m
}

/// The full legend of marker kinds, wrapped to the available width. Returns the
/// vertical space it consumed.
/// The legend's rows. Module-scope so `every_marker_kind_is_in_the_legend` can hold it
/// against [`style`] — a hand-written list beside a `match` is a list the next variant
/// gets left off, and a marker with no legend row is a symbol the reader cannot decode.
const ITEMS: [(&str, &str, &str); 55] = [
    ("IN", "#3aa35a", "entrance"),
    ("OUT", "#c0392b", "exit"),
    ("▼", "#2d6cdf", "stairs down"),
    ("▲", "#2d6cdf", "stairs up"),
    ("◈", "#1f9c9c", "teleport pad"),
    ("→", "#1f9c9c", "one-way pad (entry)"),
    ("◇", "#1f9c9c", "pad landing"),
    ("↕", "#8a5a2b", "mover (re-closes)"),
    ("⏱", "#5a6a8a", "timer"),
    ("■", "#7a6a55", "pushable block"),
    ("L", "#e08a1e", "lever"),
    ("P", "#c8a415", "plate"),
    ("K", "#b8860b", "key"),
    ("Pd", "#a1785a", "pedestal"),
    ("T", "#c0392b", "trap"),
    ("D", "#8a5a2b", "door"),
    ("G", "#6b4423", "gate"),
    ("B", "#7b2d8e", "boss"),
    ("M", "#a05fb4", "room guards"),
    ("$", "#148f77", "chest"),
    ("N", "#4f8f3a", "gathering node"),
    ("V", "#c9a227", "shop vendor"),
    ("s", "#a05fb4", "slime that goes home"),
    ("c", "#2d6cdf", "crack it goes to"),
    ("~", "#48808a", "skin (slimes only)"),
    ("~", "#7b2d8e", "plum skin"),
    ("d", "#c0392b", "drip overhead"),
    ("o", "#d64650", "red slime"),
    ("o", "#3e76de", "blue slime"),
    ("II", "#b8932f", "twin plate"),
    ("|", "#b8932f", "seal"),
    ("v", "#56536b", "hanging stone"),
    ("b", "#b8932f", "bell"),
    ("-", "#8e8aa8", "broken bridge"),
    ("Y", "#e08a1e", "points"),
    ("]", "#6b4423", "buffer"),
    ("*", "#c9a227", "track lamp"),
    ("z", "#c0392b", "live plate"),
    ("i", "#c8a415", "signal"),
    ("I", "#c8a415", "signal box"),
    ("n", "#a05fb4", "den"),
    ("C", "#9b5a86", "breathing cap"),
    ("u", "#b98a5a", "soft bed"),
    ("@", "#a8324a", "root bed"),
    ("v", "#a8324a", "root heart"),
    ("#", "#3a2b45", "dark growth"),
    ("g", "#3fb08a", "glowing cap"),
    ("=", "#c0392b", "carpet that rolls"),
    ("%", "#b0568f", "perfume"),
    ("t", "#148f77", "laid table"),
    ("p", "#c9a227", "platter"),
    ("f", "#e08a1e", "dish"),
    ("h", "#8a5a2b", "seat"),
    ("H", "#8a5a2b", "seating plan"),
    ("O", "#6b4423", "rabbit hole"),
];

fn draw_legend(out: &mut String, x: usize, y: usize, w: usize) -> usize {
    let _ = write!(out, r#"<text class="flabel" x="{x}" y="{y}">Legend</text>"#);
    let (mut lx, mut ly) = (x, y + 18);
    for (glyph, fill, label) in ITEMS {
        if lx + 120 > x + w.max(120) {
            lx = x;
            ly += 24;
        }
        let _ = write!(
            out,
            r##"<circle cx="{}" cy="{}" r="8" fill="{fill}" stroke="#1c1f26" stroke-width="1"/><text x="{}" y="{}" style="font-size:9px;font-weight:700;fill:#fff;text-anchor:middle;dominant-baseline:central">{}</text><text class="lg" x="{}" y="{}">{}</text>"##,
            lx + 8, ly, lx + 8, ly, esc(glyph), lx + 22, ly, esc(label)
        );
        lx += 120;
    }
    (ly - y) + 24
}

/// Minimal XML text escaping.
fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every marker the map can DRAW has a legend row explaining it.
    ///
    /// `style` is a match on `ObjectKind` and the legend is a hand-written list beside it
    /// — the pair that drifts. `Spawn` was added to the match and the map immediately drew
    /// an "M" chip nothing anywhere explained. Held by walking the real registry rather
    /// than a second hand-written list.
    #[test]
    fn every_marker_kind_is_in_the_legend() {
        use meld_dungeon_content::{ChestLoot, Condition, ObjectKind::*, StairDir};
        let every: Vec<(meld_dungeon_content::ObjectKind, Option<StairDir>)> = vec![
            (Lever, None),
            (Plate { momentary: true }, None),
            (Key, None),
            (Pedestal { wants: "K1".into() }, None),
            (Trap { kind: "pit".into(), disarmable: false }, None),
            (Door { when: Condition::Ref("x".into()) }, None),
            (Gate { when: Condition::Ref("x".into()) }, None),
            (Boss { sprite: "s".into(), on_enter_spawn: true, hp_percent: None, attack_percent: None, armor_percent: None, wasting: false, unbeatable: false }, None),
            (Spawn { count: 2, cast: None }, None),
            (Chest { when: None, loot: ChestLoot::Rolled, runs: false }, None),
            (Node, None),
            (Vendor(meld_proto::keepers::Keeper::Innkeeper), None),
            (Stair, Some(StairDir::Down)),
            (Stair, Some(StairDir::Up)),
            (Mover { when: Condition::Ref("x".into()) }, None),
            (Timer { ticks: 5, started_by: "L1".into() }, None),
            (Block, None),
            (Teleporter { one_way: false, gulp: false }, Some(StairDir::Down)),
            (Teleporter { one_way: true, gulp: false }, Some(StairDir::Down)),
            (Teleporter { one_way: false, gulp: false }, Some(StairDir::Up)),
            (Stray, None),
            (Crack, Some(StairDir::Down)),
            (Skin { plum: false }, None),
            (Skin { plum: true }, None),
            (Drip, None),
            (Lump { red: true }, None),
            (Lump { red: false }, None),
            (Twin { ring: 1 }, None),
            (Seal { ring: 1 }, None),
            (Stone, None),
            (Bell, None),
            (Span, None),
            (Points, None),
            (Buffer, None),
            (Lamp, None),
            (Live, None),
            (Signal, None),
            (SignalBox, None),
            (Den, None),
            (Cap, None),
            (Softbed, None),
            (Bed, None),
            (Heart, None),
            (Dark, None),
            (Glow, None),
            (Runner, None),
            (Censer, None),
            (Table, None),
            (Platter, None),
            (Dish, None),
            (Seat, None),
            (Seating, None),
            (Burrow, None),
        ];
        // ⚠️ EXHAUSTIVENESS WITNESS. `every` above is itself a hand-written list — the
        // exact shape this test exists to police — so the compiler is made to police it:
        // adding an `ObjectKind` variant fails to compile HERE until it is listed above.
        for (k, _) in &every {
            match k {
                Lever | Plate { .. } | Key | Pedestal { .. } | Trap { .. } | Door { .. }
                | Gate { .. } | Boss { .. } | Spawn { .. } | Chest { .. } | Stair
                | Block | Mover { .. } | Timer { .. } | Teleporter { .. } | Node | Vendor(_) | Stray | Crack | Skin { .. } | Drip | Lump { .. }
                | Twin { .. } | Seal { .. } | Stone | Bell | Span
                | Points | Buffer | Lamp | Live | Signal | SignalBox | Den
                | Cap | Softbed | Bed | Heart | Dark | Glow
                | Runner | Censer | Table | Platter | Dish | Seat | Seating | Burrow => {}
            }
        }
        for want in [
            "Lever", "Plate", "Key", "Pedestal", "Trap", "Door", "Gate", "Boss", "Spawn",
            "Chest", "Node", "Vendor", "Stair", "Teleporter", "Block", "Mover", "Timer", "Stray", "Crack", "Skin", "Drip", "Lump",
            "Twin", "Seal", "Stone", "Bell", "Span",
            "Points", "Buffer", "Lamp", "Live", "Signal", "SignalBox", "Den",
            "Cap", "Softbed", "Bed", "Heart", "Dark", "Glow",
            "Runner", "Censer", "Table", "Platter", "Dish", "Seat", "Seating", "Burrow",
        ] {
            assert!(
                every.iter().any(|(k, _)| format!("{k:?}").starts_with(want)),
                "{want} is an ObjectKind the legend guard never checks"
            );
        }
        for (kind, dir) in &every {
            let (glyph, fill) = style(kind, *dir);
            assert!(
                ITEMS.iter().any(|(g, f, _)| *g == glyph && *f == fill),
                "{kind:?} draws as {glyph:?}/{fill} with no legend row to decode it"
            );
        }
    }

    #[test]
    fn renders_a_valid_svg_for_the_reference_dungeon() {
        let d = meld_dungeon_content::by_name("verdant_barrow").unwrap();
        let svg = to_svg(d);
        assert!(svg.starts_with("<svg"));
        assert!(svg.trim_end().ends_with("</svg>"));
        assert!(svg.contains("verdant_barrow"));
        assert!(svg.contains(">IN<"), "entrance is marked");
        assert!(svg.contains(">OUT<"), "exit is marked");
        assert!(svg.contains("Floor 0") && svg.contains("Floor 1"), "both floors drawn");
    }

    #[test]
    fn every_embedded_dungeon_renders() {
        for d in meld_dungeon_content::all() {
            let svg = to_svg(d);
            assert!(svg.contains(&d.name), "renders {}", d.name);
            assert!(svg.len() > 500);
        }
    }
}
