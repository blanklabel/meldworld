//! Parse an authored `*.dungeon.toml` string into a [`DungeonDef`].
//!
//! Two layers: the `when = "…"` **condition** mini-grammar (a recursive-descent
//! parser), and the **file** itself (serde over TOML for the tables + a
//! hand-written pass over each floor's glyph grid). Fatal shape errors surface
//! here; semantic + solvability checks live in [`crate::validate`].

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::error::DungeonError;
use crate::model::*;
use meld_proto::keepers::Keeper;

// ---------------------------------------------------------------------------
// Condition grammar
// ---------------------------------------------------------------------------

/// Parse a `when` string like `all[L1, not L2]`, `seq[P1,P2,P3]`,
/// `count(2,[a,b,c])`, `has_key(K1)`, `boss_dead(B1)`, or a bare `L1`.
pub fn parse_condition(s: &str) -> Result<Condition, String> {
    let mut p = CondParser { b: s.as_bytes(), i: 0 };
    p.ws();
    let c = p.cond()?;
    p.ws();
    if p.i != p.b.len() {
        return Err(format!("unexpected trailing input at byte {}", p.i));
    }
    Ok(c)
}

struct CondParser<'a> {
    b: &'a [u8],
    i: usize,
}

impl CondParser<'_> {
    fn ws(&mut self) {
        while self.i < self.b.len() && self.b[self.i].is_ascii_whitespace() {
            self.i += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.b.get(self.i).copied()
    }

    fn expect(&mut self, c: u8) -> Result<(), String> {
        self.ws();
        if self.peek() == Some(c) {
            self.i += 1;
            Ok(())
        } else {
            Err(format!("expected {:?} at byte {}", c as char, self.i))
        }
    }

    /// An identifier: `[A-Za-z0-9_]+`.
    fn ident(&mut self) -> Result<String, String> {
        self.ws();
        let start = self.i;
        while let Some(c) = self.peek() {
            if c.is_ascii_alphanumeric() || c == b'_' {
                self.i += 1;
            } else {
                break;
            }
        }
        if self.i == start {
            return Err(format!("expected identifier at byte {}", self.i));
        }
        Ok(String::from_utf8_lossy(&self.b[start..self.i]).into_owned())
    }

    fn number(&mut self) -> Result<usize, String> {
        self.ws();
        let start = self.i;
        while matches!(self.peek(), Some(c) if c.is_ascii_digit()) {
            self.i += 1;
        }
        if self.i == start {
            return Err(format!("expected number at byte {}", self.i));
        }
        String::from_utf8_lossy(&self.b[start..self.i])
            .parse()
            .map_err(|_| "bad number".to_string())
    }

    fn cond(&mut self) -> Result<Condition, String> {
        let word = self.ident()?;
        match word.as_str() {
            "all" => {
                self.expect(b'[')?;
                let cs = self.cond_list()?;
                self.expect(b']')?;
                Ok(Condition::All(cs))
            }
            "any" => {
                self.expect(b'[')?;
                let cs = self.cond_list()?;
                self.expect(b']')?;
                Ok(Condition::Any(cs))
            }
            "seq" => {
                self.expect(b'[')?;
                let ids = self.id_list()?;
                self.expect(b']')?;
                if ids.is_empty() {
                    return Err("seq[] must list at least one id".into());
                }
                Ok(Condition::Seq(ids))
            }
            "count" => {
                self.expect(b'(')?;
                let n = self.number()?;
                self.expect(b',')?;
                self.expect(b'[')?;
                let cs = self.cond_list()?;
                self.expect(b']')?;
                self.expect(b')')?;
                if n > cs.len() {
                    return Err(format!("count({n}, …) needs {n} options but only {} given", cs.len()));
                }
                Ok(Condition::Count(n, cs))
            }
            "not" => Ok(Condition::Not(Box::new(self.cond()?))),
            "has_key" => {
                self.expect(b'(')?;
                let id = self.ident()?;
                self.expect(b')')?;
                Ok(Condition::HasKey(id))
            }
            "boss_dead" => {
                self.expect(b'(')?;
                let id = self.ident()?;
                self.expect(b')')?;
                Ok(Condition::BossDead(id))
            }
            "room_clear" => {
                self.expect(b'(')?;
                let id = self.ident()?;
                self.expect(b')')?;
                Ok(Condition::RoomClear(id))
            }
            other => Ok(Condition::Ref(other.to_string())),
        }
    }

    fn cond_list(&mut self) -> Result<Vec<Condition>, String> {
        let mut out = vec![self.cond()?];
        loop {
            self.ws();
            if self.peek() == Some(b',') {
                self.i += 1;
                out.push(self.cond()?);
            } else {
                break;
            }
        }
        Ok(out)
    }

    fn id_list(&mut self) -> Result<Vec<String>, String> {
        let mut out = vec![self.ident()?];
        loop {
            self.ws();
            if self.peek() == Some(b',') {
                self.i += 1;
                out.push(self.ident()?);
            } else {
                break;
            }
        }
        Ok(out)
    }
}

// ---------------------------------------------------------------------------
// File format (serde) → DungeonDef
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct RawDungeon {
    name: String,
    biome: String,
    #[serde(default)]
    delve: bool,
    #[serde(default)]
    drawn: bool,
    #[serde(default)]
    below: Option<String>,
    #[serde(default)]
    aside: Option<String>,
    #[serde(default)]
    detour: Option<String>,
    #[serde(default)]
    boss_tiers: Vec<Vec<String>>,
    #[serde(default)]
    boss_hp_percent: BTreeMap<String, u32>,
    #[serde(default)]
    arena: BTreeMap<String, RawArena>,
    #[serde(default)]
    legend: BTreeMap<String, String>,
    #[serde(default, rename = "floor")]
    floors: Vec<RawFloor>,
    #[serde(default)]
    trap: BTreeMap<String, RawTrap>,
    #[serde(default)]
    door: BTreeMap<String, RawWhen>,
    #[serde(default)]
    gate: BTreeMap<String, RawWhen>,
    #[serde(default)]
    mover: BTreeMap<String, RawWhen>,
    #[serde(default)]
    timer: BTreeMap<String, RawTimer>,
    #[serde(default)]
    boss: BTreeMap<String, RawBoss>,
    #[serde(default)]
    spawn: BTreeMap<String, RawSpawn>,
    #[serde(default)]
    teleporter: BTreeMap<String, RawTeleporter>,
    #[serde(default)]
    pedestal: BTreeMap<String, RawPedestal>,
    #[serde(default)]
    chest: BTreeMap<String, RawChest>,
}

#[derive(Deserialize)]
struct RawArena {
    grid: String,
}

#[derive(Deserialize)]
struct RawFloor {
    grid: String,
    /// Unlit: the party sees only what is near them (DG-10).
    #[serde(default)]
    dark: bool,
    #[serde(default)]
    biome: Option<String>,
    #[serde(default)]
    look: Option<String>,
    #[serde(default)]
    levels: Option<[u32; 2]>,
    #[serde(default)]
    chests: Option<usize>,
    #[serde(default)]
    nodes: Option<usize>,
    #[serde(default)]
    traps: Option<usize>,
    #[serde(default)]
    xp_percent: Option<u32>,
    #[serde(default)]
    attack_percent: Option<u32>,
    #[serde(default)]
    health_percent: Option<u32>,
    #[serde(default)]
    joiners_percent: Option<u32>,
    #[serde(default)]
    crowd: Option<usize>,
    #[serde(default)]
    supplies: Vec<String>,
    #[serde(default)]
    shop: bool,
    #[serde(default)]
    continues: bool,
    #[serde(default)]
    beat_boss: bool,
    #[serde(default)]
    time_limit: Option<u32>,
    #[serde(default)]
    reach_level: Option<u32>,
    #[serde(default)]
    survive: Option<u32>,
    #[serde(default)]
    hunt_elites: bool,
    #[serde(default)]
    meet: Option<crate::model::Meeting>,
    #[serde(default)]
    rail: Vec<RawTrack>,
}

/// `line` is where it starts and every corner, as "x,y x,y".
#[derive(Deserialize)]
struct RawTrack {
    name: String,
    line: String,
    #[serde(default)]
    points: Option<String>,
    #[serde(default)]
    straight: Option<String>,
    #[serde(default)]
    thrown: Option<String>,
}

#[derive(Deserialize)]
struct RawTrap {
    kind: String,
    #[serde(default)]
    disarmable: bool,
}

#[derive(Deserialize)]
struct RawWhen {
    when: String,
}

#[derive(Deserialize)]
struct RawBoss {
    sprite: String,
    #[serde(default)]
    on_enter_spawn: bool,
    #[serde(default)]
    hp_percent: Option<u32>,
    #[serde(default)]
    attack_percent: Option<u32>,
    #[serde(default)]
    armor_percent: Option<u32>,
    #[serde(default)]
    wasting: bool,
    #[serde(default)]
    unbeatable: bool,
}

#[derive(Deserialize)]
struct RawTimer {
    /// How long it runs, in engine ticks.
    ticks: u32,
    /// The emitter whose firing starts the clock.
    started_by: String,
}

#[derive(Deserialize)]
struct RawSpawn {
    /// How many creatures stand here. Defaults to one, so `[spawn.S1]` on its own is a
    /// single guard rather than a parse error.
    #[serde(default = "one")]
    count: u32,
    #[serde(default)]
    cast: Option<String>,
}

#[derive(Deserialize)]
struct RawPedestal {
    /// The `Key` this pedestal is waiting for.
    wants: String,
}

#[derive(Deserialize)]
struct RawTeleporter {
    /// One-way pads are the interesting ones; two-way is the safe default.
    #[serde(default)]
    one_way: bool,
    #[serde(default)]
    gulp: bool,
}

#[derive(Deserialize)]
struct RawChest {
    #[serde(default)]
    runs: bool,
    #[serde(default)]
    when: Option<String>,
    #[serde(default)]
    loot: Option<String>,
    #[serde(default)]
    contents: Vec<RawChestItem>,
}

#[derive(Deserialize)]
struct RawChestItem {
    #[serde(default)]
    item: Option<String>,
    #[serde(default)]
    gear: Option<String>,
    #[serde(default = "one")]
    quantity: u32,
}

fn one() -> u32 {
    1
}

/// One legend entry, resolved from its `"<type> <id> [extra]"` string.
struct LegendEntry {
    kind_tag: KindTag,
    id: Id,
    dir: Option<StairDir>,
    plate_momentary: bool,
    /// For a `*` entry (DG-11): what each cell bearing the glyph becomes. Such a glyph
    /// stamps a new object per cell instead of naming one.
    each: Option<ObjectKind>,
}

enum KindTag {
    Lever,
    Plate,
    Key,
    Pedestal,
    Trap,
    Door,
    Gate,
    Mover,
    Timer,
    Boss,
    Spawn,
    Block,
    Chest,
    Node,
    Vendor(Keeper),
    Stair,
    Teleporter,
    Living,
    Points,
    Buffer,
    SignalBox,
    Heart,
    Table,
    Platter,
    Seating,
}

/// Parse a `*.dungeon.toml` string into a [`DungeonDef`] (no semantic validation).
pub fn parse_str(src: &str) -> Result<DungeonDef, DungeonError> {
    let raw: RawDungeon = toml::from_str(src).map_err(|e| DungeonError::Toml(e.to_string()))?;

    // 1. Build the object table (type + params) from the typed `[trap.*]` etc.
    //    Legend cross-checks these; param-less objects (lever/key/…) are built
    //    straight from the legend.
    let mut objects: BTreeMap<Id, ObjectKind> = BTreeMap::new();
    for (id, t) in &raw.trap {
        objects.insert(id.clone(), ObjectKind::Trap { kind: t.kind.clone(), disarmable: t.disarmable });
    }
    for (id, d) in &raw.door {
        objects.insert(id.clone(), ObjectKind::Door { when: cond(id, &d.when)? });
    }
    for (id, g) in &raw.gate {
        objects.insert(id.clone(), ObjectKind::Gate { when: cond(id, &g.when)? });
    }
    for (id, m) in &raw.mover {
        objects.insert(id.clone(), ObjectKind::Mover { when: cond(id, &m.when)? });
    }
    for (id, t) in &raw.timer {
        if t.ticks == 0 {
            return Err(DungeonError::BadTable {
                id: id.clone(),
                reason: "a timer of zero ticks has already run out".into(),
            });
        }
        objects.insert(
            id.clone(),
            ObjectKind::Timer { ticks: t.ticks, started_by: t.started_by.clone() },
        );
    }
    for (id, b) in &raw.boss {
        objects.insert(
            id.clone(),
            ObjectKind::Boss {
                sprite: b.sprite.clone(),
                on_enter_spawn: b.on_enter_spawn,
                hp_percent: b.hp_percent,
                attack_percent: b.attack_percent,
                armor_percent: b.armor_percent,
                wasting: b.wasting,
                unbeatable: b.unbeatable,
            },
        );
    }
    for (id, s) in &raw.spawn {
        if s.count == 0 {
            return Err(DungeonError::BadTable {
                id: id.clone(),
                reason: "a spawn of zero creatures is a room that clears itself".into(),
            });
        }
        objects.insert(id.clone(), ObjectKind::Spawn { count: s.count, cast: s.cast.clone() });
    }
    for (id, t) in &raw.teleporter {
        objects.insert(id.clone(), ObjectKind::Teleporter { one_way: t.one_way, gulp: t.gulp });
    }
    for (id, pd) in &raw.pedestal {
        objects.insert(id.clone(), ObjectKind::Pedestal { wants: pd.wants.clone() });
    }
    for (id, c) in &raw.chest {
        let when = match &c.when {
            Some(w) => Some(cond(id, w)?),
            None => None,
        };
        let items: Vec<ChestItem> = c
            .contents
            .iter()
            .map(|i| ChestItem { item: i.item.clone(), gear: i.gear.clone(), quantity: i.quantity })
            .collect();
        let rolled = c.loot.as_deref() == Some("rolled");
        let loot = match (rolled, items.is_empty()) {
            (true, true) => ChestLoot::Rolled,
            (false, false) => ChestLoot::Authored(items),
            (true, false) => ChestLoot::Hybrid(items),
            (false, true) => {
                return Err(DungeonError::BadTable {
                    id: id.clone(),
                    reason: "chest needs loot = \"rolled\" and/or non-empty contents".into(),
                })
            }
        };
        objects.insert(id.clone(), ObjectKind::Chest { when, loot, runs: c.runs });
    }
    if let Some(bad) = c_loot_check(&raw) {
        return Err(bad);
    }

    // 2. Resolve the legend: char → (type, id).
    let mut legend: BTreeMap<char, LegendEntry> = BTreeMap::new();
    for (glyph, spec) in &raw.legend {
        let ch = single_char(glyph)?;
        legend.insert(ch, parse_legend(ch, spec)?);
    }

    // 3. Parse each floor grid into cells + placements, registering param-less
    //    objects and cross-checking param objects against their tables.
    let mut grids: Vec<Grid> = Vec::new();
    let mut placements: Vec<Placement> = Vec::new();
    let mut entrances: Vec<Placement> = Vec::new();
    let mut exits: Vec<Placement> = Vec::new();

    for (fidx, f) in raw.floors.iter().enumerate() {
        let lines = grid_lines(&f.grid, fidx)?;
        let width = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0);
        let height = lines.len();
        let mut cells = Vec::with_capacity(width * height);
        for (y, line) in lines.iter().enumerate() {
            let chars: Vec<char> = line.chars().collect();
            for x in 0..width {
                let ch = chars.get(x).copied().unwrap_or(' ');
                let cell = match ch {
                    '#' => Cell { tile: Tile::Wall, object: None },
                    '.' => Cell { tile: Tile::Floor, object: None },
                    ' ' => Cell { tile: Tile::Void, object: None },
                    '>' => {
                        entrances.push(Placement { id: "@entrance".into(), floor: fidx, x, y, dir: None });
                        Cell { tile: Tile::Floor, object: None }
                    }
                    '<' => {
                        exits.push(Placement { id: "@exit".into(), floor: fidx, x, y, dir: None });
                        Cell { tile: Tile::Floor, object: None }
                    }
                    other => {
                        let e = legend.get(&other).ok_or(DungeonError::UnknownGlyph {
                            glyph: other,
                            floor: fidx,
                            x,
                            y,
                        })?;
                        let id = match &e.each {
                            Some(kind) => {
                                let id = format!("{}_{fidx}_{x}_{y}", e.id);
                                insert_once(&mut objects, &id, kind.clone())?;
                                id
                            }
                            None => {
                                register_object(&mut objects, e)?;
                                e.id.clone()
                            }
                        };
                        placements.push(Placement { id: id.clone(), floor: fidx, x, y, dir: e.dir });
                        Cell { tile: Tile::Floor, object: Some(id) }
                    }
                };
                cells.push(cell);
            }
        }
        grids.push(Grid {
            width,
            height,
            cells,
            dark: f.dark,
            biome: f.biome.clone(),
            look: f.look.clone(),
            aside_of: None,
            levels: f.levels,
            chests: f.chests,
            nodes: f.nodes,
            traps: f.traps,
            xp_percent: f.xp_percent,
            attack_percent: f.attack_percent,
            health_percent: f.health_percent,
            joiners_percent: f.joiners_percent,
            crowd: f.crowd,
            supplies: f.supplies.clone(),
            shop: f.shop,
            continues: f.continues,
            meet: f.meet,
            goals: crate::model::FloorGoals {
                beat_boss: f.beat_boss,
                time_limit: f.time_limit,
                reach_level: f.reach_level,
                survive: f.survive,
                hunt_elites: f.hunt_elites,
            },
            rail: tracks(fidx, &f.rail)?,
        });
    }

    let arenas = raw
        .arena
        .iter()
        .map(|(boss, a)| Ok((boss.clone(), crate::arena::parse(boss, &a.grid)?)))
        .collect::<Result<_, DungeonError>>()?;

    Ok(DungeonDef {
        name: raw.name,
        biome: raw.biome,
        grids,
        objects,
        placements,
        entrances,
        exits,
        delve: raw.delve,
        drawn: raw.drawn,
        boss_tiers: raw.boss_tiers,
        boss_hp_percent: raw.boss_hp_percent,
        arenas,
        below: raw.below,
        aside: raw.aside,
        detour: raw.detour,
        beyond: None,
    })
}

fn tracks(floor: usize, raw: &[RawTrack]) -> Result<Vec<Track>, DungeonError> {
    let bad = |t: &RawTrack, reason: String| DungeonError::BadTable { id: format!("rail {:?} on floor {floor}", t.name), reason };
    raw.iter()
        .map(|t| {
            let corners: Option<Vec<(usize, usize)>> =
                t.line.split_whitespace().map(|c| c.split_once(',').and_then(|(x, y)| Some((x.parse().ok()?, y.parse().ok()?)))).collect();
            let corners = corners.filter(|c| c.len() > 1).ok_or_else(|| bad(t, "a line is two or more corners, as \"x,y x,y\"".into()))?;
            let mut line = vec![corners[0]];
            for &(x, y) in &corners[1..] {
                let mut at = line[line.len() - 1];
                if (at.0 != x) == (at.1 != y) {
                    return Err(bad(t, format!("it does not run straight to ({x}, {y})")));
                }
                while at != (x, y) {
                    at = ((at.0 as i64 + (x as i64 - at.0 as i64).signum()) as usize, (at.1 as i64 + (y as i64 - at.1 as i64).signum()) as usize);
                    line.push(at);
                }
            }
            let named = |n: &str| raw.iter().position(|o| o.name == n).ok_or_else(|| bad(t, format!("there is no track {n:?}")));
            let points = match (&t.points, &t.straight, &t.thrown) {
                (Some(p), Some(a), Some(b)) => Some((p.clone(), named(a)?, named(b)?)),
                (None, None, None) => None,
                _ => return Err(bad(t, "points, straight and thrown come together".into())),
            };
            Ok(Track { line, points })
        })
        .collect()
}

fn cond(id: &str, s: &str) -> Result<Condition, DungeonError> {
    parse_condition(s).map_err(|e| DungeonError::BadCondition { id: id.to_string(), reason: e })
}

/// A chest table with neither `loot` nor `contents` is already rejected inline;
/// this catches a stray `contents` item that sets neither `item` nor `gear`.
fn c_loot_check(raw: &RawDungeon) -> Option<DungeonError> {
    for (id, c) in &raw.chest {
        for it in &c.contents {
            if it.item.is_none() && it.gear.is_none() {
                return Some(DungeonError::BadTable {
                    id: id.clone(),
                    reason: "each chest content item must set `item` or `gear`".into(),
                });
            }
        }
    }
    None
}

fn single_char(s: &str) -> Result<char, DungeonError> {
    let mut it = s.chars();
    match (it.next(), it.next()) {
        (Some(c), None) => Ok(c),
        _ => Err(DungeonError::BadLegend {
            glyph: s.chars().next().unwrap_or('?'),
            reason: format!("legend key {s:?} must be exactly one character"),
        }),
    }
}

fn parse_legend(ch: char, spec: &str) -> Result<LegendEntry, DungeonError> {
    let toks: Vec<&str> = spec.split_whitespace().collect();
    let bad = |reason: &str| DungeonError::BadLegend { glyph: ch, reason: reason.to_string() };
    let ty = toks.first().ok_or_else(|| bad("empty legend entry"))?;
    let need_id = || toks.get(1).map(|s| s.to_string()).ok_or_else(|| bad("missing object id"));
    // `spawn * 2`, `chest *`, `node *`, `trap * pit`: one object per cell, all alike. Only the kinds
    // nothing else needs to refer to by name.
    if toks.get(1) == Some(&"*") {
        let (kind_tag, kind) = match *ty {
            "spawn" => {
                let count = match toks.get(2) {
                    Some(n) => n.parse().ok().filter(|n| *n > 0).ok_or_else(|| bad("bad spawn count"))?,
                    None => 1,
                };
                (KindTag::Spawn, ObjectKind::Spawn { count, cast: toks.get(3).map(|c| c.to_string()) })
            }
            "chest" => (KindTag::Chest, ObjectKind::Chest { when: None, loot: ChestLoot::Rolled, runs: false }),
            "node" => (KindTag::Node, ObjectKind::Node),
            "trap" => {
                let kind = toks.get(2).ok_or_else(|| bad("a `*` trap needs its kind"))?.to_string();
                (KindTag::Trap, ObjectKind::Trap { kind, disarmable: true })
            }
            "skin" => (KindTag::Living, ObjectKind::Skin { plum: toks.get(2) == Some(&"plum") }),
            "drip" => (KindTag::Living, ObjectKind::Drip),
            "lump" => (KindTag::Living, ObjectKind::Lump { red: toks.get(2) == Some(&"red") }),
            what @ ("twin" | "seal") => {
                let ring = toks.get(2).and_then(|n| n.parse().ok()).ok_or_else(|| bad("which ring does it open? `twin * 1`"))?;
                (KindTag::Living, if what == "twin" { ObjectKind::Twin { ring } } else { ObjectKind::Seal { ring } })
            }
            "stone" => (KindTag::Living, ObjectKind::Stone),
            "bell" => (KindTag::Living, ObjectKind::Bell),
            "span" => (KindTag::Living, ObjectKind::Span),
            "lamp" => (KindTag::Living, ObjectKind::Lamp),
            "live" => (KindTag::Living, ObjectKind::Live),
            "signal" => (KindTag::Living, ObjectKind::Signal),
            "den" => (KindTag::Living, ObjectKind::Den),
            "cap" => (KindTag::Living, ObjectKind::Cap),
            "softbed" => (KindTag::Living, ObjectKind::Softbed),
            "bed" => (KindTag::Living, ObjectKind::Bed),
            "dark" => (KindTag::Living, ObjectKind::Dark),
            "glow" => (KindTag::Living, ObjectKind::Glow),
            "runner" => (KindTag::Living, ObjectKind::Runner),
            "censer" => (KindTag::Living, ObjectKind::Censer),
            "dish" => (KindTag::Living, ObjectKind::Dish),
            "seat" => (KindTag::Living, ObjectKind::Seat),
            "burrow" => (KindTag::Living, ObjectKind::Burrow),
            // Every square of one wide gate, waiting on the same thing.
            "gate" => {
                let on = toks.get(2).ok_or_else(|| bad("a `*` gate needs what opens it"))?;
                (KindTag::Living, ObjectKind::Gate { when: Condition::Ref(on.to_string()) })
            }
            _ => return Err(bad("only spawn, chest, node, trap, gate, skin, drip, lump, lamp, live, signal, den, cap, softbed, bed, dark, glow, runner, censer, dish, seat, burrow, twin, seal, stone, bell and span can be `*`")),
        };
        return Ok(LegendEntry {
            kind_tag,
            id: ty.to_string(),
            dir: None,
            plate_momentary: true,
            each: Some(kind),
        });
    }
    let (kind_tag, id, dir, plate_momentary) = match *ty {
        "lever" => (KindTag::Lever, need_id()?, None, true),
        "key" => (KindTag::Key, need_id()?, None, true),
        "pedestal" => (KindTag::Pedestal, need_id()?, None, true),
        "trap" => (KindTag::Trap, need_id()?, None, true),
        "door" => (KindTag::Door, need_id()?, None, true),
        "gate" => (KindTag::Gate, need_id()?, None, true),
        "mover" => (KindTag::Mover, need_id()?, None, true),
        "timer" => (KindTag::Timer, need_id()?, None, true),
        "boss" => (KindTag::Boss, need_id()?, None, true),
        "spawn" => (KindTag::Spawn, need_id()?, None, true),
        "block" => (KindTag::Block, need_id()?, None, true),
        "chest" => (KindTag::Chest, need_id()?, None, true),
        "node" => (KindTag::Node, need_id()?, None, true),
        "vendor" => {
            let who = toks.get(2).and_then(|k| Keeper::from_wire(k)).ok_or_else(|| {
                bad("a vendor needs a trade: innkeeper|apothecary|shopkeeper|smith|bounties|trader")
            })?;
            (KindTag::Vendor(who), need_id()?, None, true)
        }
        "points" => (KindTag::Points, need_id()?, None, true),
        "buffer" => (KindTag::Buffer, need_id()?, None, true),
        "signal_box" => (KindTag::SignalBox, need_id()?, None, true),
        "heart" => (KindTag::Heart, need_id()?, None, true),
        "table" => (KindTag::Table, need_id()?, None, true),
        "platter" => (KindTag::Platter, need_id()?, None, true),
        "seating" => (KindTag::Seating, need_id()?, None, true),
        "plate" => {
            let momentary = match toks.get(2).copied() {
                None | Some("momentary") => true,
                Some("latching") => false,
                Some(o) => return Err(bad(&format!("plate flag must be momentary|latching, got {o:?}"))),
            };
            (KindTag::Plate, need_id()?, None, momentary)
        }
        "stair" => {
            let dir = match toks.get(2).copied() {
                Some("down") => StairDir::Down,
                Some("up") => StairDir::Up,
                _ => return Err(bad("stair needs a direction: down|up")),
            };
            (KindTag::Stair, need_id()?, Some(dir), true)
        }
        // `from` / `to` rather than `down` / `up`: a teleporter's two ends are not a
        // direction through the floor stack, and a one-way pad's whole meaning is which
        // end is which.
        "teleporter" => {
            let dir = match toks.get(2).copied() {
                Some("from") => StairDir::Down,
                Some("to") => StairDir::Up,
                _ => return Err(bad("teleporter needs an end: from|to")),
            };
            (KindTag::Teleporter, need_id()?, Some(dir), true)
        }
        o => return Err(bad(&format!("unknown object type {o:?}"))),
    };
    Ok(LegendEntry { kind_tag, id, dir, plate_momentary, each: None })
}

/// Register (or cross-check) an object from a legend entry. Param-less kinds are
/// built here; param kinds (trap/door/gate/boss/chest) must already exist from a
/// table — a missing table is an error.
fn register_object(objects: &mut BTreeMap<Id, ObjectKind>, e: &LegendEntry) -> Result<(), DungeonError> {
    let needs_table = |what: &str| DungeonError::BadTable {
        id: e.id.clone(),
        reason: format!("legend declares {what} {:?} but there is no [{what}.{}] table", e.id, e.id),
    };
    match e.kind_tag {
        KindTag::Living => unreachable!("each is its own object"),
        KindTag::Lever => insert_once(objects, &e.id, ObjectKind::Lever),
        KindTag::Plate => insert_once(objects, &e.id, ObjectKind::Plate { momentary: e.plate_momentary }),
        KindTag::Key => insert_once(objects, &e.id, ObjectKind::Key),
        KindTag::Pedestal => require(
            objects,
            &e.id,
            |k| matches!(k, ObjectKind::Pedestal { .. }),
            needs_table("pedestal"),
        ),
        KindTag::Stair => insert_once(objects, &e.id, ObjectKind::Stair),
        KindTag::Block => insert_once(objects, &e.id, ObjectKind::Block),
        KindTag::Node => insert_once(objects, &e.id, ObjectKind::Node),
        KindTag::Vendor(who) => insert_once(objects, &e.id, ObjectKind::Vendor(who)),
        KindTag::Points => insert_once(objects, &e.id, ObjectKind::Points),
        KindTag::Buffer => insert_once(objects, &e.id, ObjectKind::Buffer),
        KindTag::SignalBox => insert_once(objects, &e.id, ObjectKind::SignalBox),
        KindTag::Heart => insert_once(objects, &e.id, ObjectKind::Heart),
        KindTag::Table => insert_once(objects, &e.id, ObjectKind::Table),
        KindTag::Platter => insert_once(objects, &e.id, ObjectKind::Platter),
        KindTag::Seating => insert_once(objects, &e.id, ObjectKind::Seating),
        KindTag::Teleporter => require(
            objects,
            &e.id,
            |k| matches!(k, ObjectKind::Teleporter { .. }),
            needs_table("teleporter"),
        ),
        KindTag::Trap => require(objects, &e.id, |k| matches!(k, ObjectKind::Trap { .. }), needs_table("trap")),
        KindTag::Door => require(objects, &e.id, |k| matches!(k, ObjectKind::Door { .. }), needs_table("door")),
        KindTag::Gate => require(objects, &e.id, |k| matches!(k, ObjectKind::Gate { .. }), needs_table("gate")),
        KindTag::Mover => require(objects, &e.id, |k| matches!(k, ObjectKind::Mover { .. }), needs_table("mover")),
        KindTag::Timer => require(objects, &e.id, |k| matches!(k, ObjectKind::Timer { .. }), needs_table("timer")),
        KindTag::Boss => require(objects, &e.id, |k| matches!(k, ObjectKind::Boss { .. }), needs_table("boss")),
        KindTag::Spawn => require(objects, &e.id, |k| matches!(k, ObjectKind::Spawn { .. }), needs_table("spawn")),
        KindTag::Chest => require(objects, &e.id, |k| matches!(k, ObjectKind::Chest { .. }), needs_table("chest")),
    }
}

/// Insert a param-less object, tolerating the stair's second endpoint (same id,
/// already inserted by the first) but rejecting a genuine id collision.
fn insert_once(objects: &mut BTreeMap<Id, ObjectKind>, id: &str, kind: ObjectKind) -> Result<(), DungeonError> {
    match objects.get(id) {
        None => {
            objects.insert(id.to_string(), kind);
            Ok(())
        }
        Some(existing) if *existing == kind => Ok(()), // stair up/down share one id+kind
        Some(_) => Err(DungeonError::BadTable {
            id: id.to_string(),
            reason: format!("id {id:?} is used by two different objects"),
        }),
    }
}

fn require(
    objects: &BTreeMap<Id, ObjectKind>,
    id: &str,
    ok: impl Fn(&ObjectKind) -> bool,
    err: DungeonError,
) -> Result<(), DungeonError> {
    match objects.get(id) {
        Some(k) if ok(k) => Ok(()),
        _ => Err(err),
    }
}

/// Trim leading/trailing blank lines from a `"""…"""` grid block.
fn grid_lines(grid: &str, floor: usize) -> Result<Vec<&str>, DungeonError> {
    let raw: Vec<&str> = grid.lines().collect();
    let start = raw.iter().position(|l| !l.trim().is_empty());
    let (Some(start), Some(end)) = (start, raw.iter().rposition(|l| !l.trim().is_empty())) else {
        return Err(DungeonError::EmptyFloor { floor });
    };
    Ok(raw[start..=end].to_vec())
}
