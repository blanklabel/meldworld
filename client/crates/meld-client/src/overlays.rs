//! Overworld overlays: the tabbed inventory/equip/status screen, gear tooltip,
//! loot report, and the level-up (stat-gain) screen.
//! Extracted from `main.rs` during the module reorg.


use bevy::picking::hover::Hovered;
use bevy::ui::Pressed;
use meld_client::glass;
use meld_client::net::{ClientCmd, GearLine};
use meld_proto::enums::Insurance;

use super::*;

// -------------------------------------------------- overworld overlays -----

/// Open/close the inventory (I) and level-up (L) screens; fetch fresh data on
/// open. ESC closes whichever is up.
#[allow(clippy::too_many_arguments)]
pub(crate) fn overlay_input(
    keys: Res<ButtonInput<KeyCode>>,
    net: NonSend<NetRes>,
    mut overlay: ResMut<Overlay>,
    mut tab: ResMut<OverlayTab>,
    mut inv: ResMut<InventoryData>,
    mut picker: ResMut<EquipPicker>,
    roster: Res<PartyRoster>,
    mut rename: ResMut<HeroRename>,
    mut hero_names: ResMut<AccountHeroNames>,
    state: Res<State<Screen>>,
) {
    // While renaming a hero on the party screen, capture text and swallow the
    // other overlay hotkeys (so typing a name doesn't toggle screens).
    //
    // Only while the OVERLAY owns the screen. This system is registered in the City as
    // well as the Overworld, and the City's Drill Yard has its own rename field
    // (`yard_rename_input`): with both live, every letter landed twice ("NNOoOo") and
    // whichever won ENTER decided whether the new name stuck at all.
    if rename.slot.is_some() && overlay.kind != Some(OverlayKind::Inventory) {
        return;
    }
    if let Some(slot) = rename.slot {
        if keys.just_pressed(KeyCode::Escape) {
            rename.slot = None;
            rename.buffer.clear();
            return;
        }
        if keys.just_pressed(KeyCode::Enter) {
            // The same commit the Drill Yard uses — including the local write, which is
            // what makes a rename from TOWN visible at all (see `commit_hero_rename`).
            crate::city::commit_hero_rename(&net, &mut hero_names, slot, &rename.buffer);
            rename.slot = None;
            rename.buffer.clear();
            return;
        }
        if keys.just_pressed(KeyCode::Backspace) {
            rename.buffer.pop();
            return;
        }
        if keys.just_pressed(KeyCode::Space) && rename.buffer.chars().count() < 24 {
            rename.buffer.push(' ');
        }
        // The SAME shift-aware mapping the Drill Yard's field uses, over the same buffer.
        // This read `key_to_code_char`, which is the *code* mapping (`KeyA` -> `'A'`) built
        // for match-a-keystroke work and is uppercase-only: a hero renamed from the menu
        // could only ever be ALL CAPS, and no Shift did anything. One buffer, two fields,
        // two different alphabets.
        let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
        for key in keys.get_just_pressed() {
            if let Some(c) = crate::screens::typed_char(*key, shift) {
                if rename.buffer.chars().count() < 24 {
                    rename.buffer.push(c);
                }
            }
        }
        return;
    }

    // C or I toggles the inventory overlay (also openable by tapping your
    // character — see `overworld_click_menu`). Fresh opens land on Items.
    // Overworld-only: in the City, `C` is already co-op ( `city_input`) and the
    // storage chest opens the same overlay via its own `V`/`E` interact instead.
    if *state.get() == Screen::Overworld
        && (keys.just_pressed(KeyCode::KeyC) || keys.just_pressed(KeyCode::KeyI))
    {
        if overlay.kind == Some(OverlayKind::Inventory) {
            overlay.kind = None;
        } else {
            overlay.kind = Some(OverlayKind::Inventory);
            net.0.fetch_bounties();
        net.0.fetch_hunts();
            *tab = OverlayTab::Items;
            inv.loaded = false;
            net.0.fetch_inventory();
        }
        picker.category = None;
    }
    // The party menu closes itself, a step at a time (`main_menu_input`).
    if keys.just_pressed(KeyCode::Escape) && overlay.kind != Some(OverlayKind::Inventory) {
        overlay.kind = None;
    }
    // On the Status tab, digits 1-4 start renaming that hero slot.
    if overlay.kind == Some(OverlayKind::Inventory) && *tab == OverlayTab::Status {
        let slots = [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4];
        for (i, k) in slots.iter().enumerate() {
            if keys.just_pressed(*k) {
                if let Some(h) = roster.heroes.get(i) {
                    rename.slot = Some(i);
                    rename.buffer = h.name.clone();
                }
            }
        }
    }
}

/// Immediate-mode: draw the open overlay (inventory or level-up) as a centered
/// window over a dimmed overworld. The inventory panel has three vertical
/// tabs — Items (materials), Equip (per-hero gear loadout), Status (per-hero
/// stats) — switched via `OverlayTab`.
pub(crate) fn render_overlay(
    mut commands: Commands,
    overlay: Res<Overlay>,
    tab: Res<OverlayTab>,
    equip_sel: Res<EquipSelection>,
    picker: Res<EquipPicker>,
    cursor: Res<OverlayCursor>,
    inv: Res<InventoryData>,
    run_gear: Res<RunGearData>,
    prog: Res<ProgressData>,
    roster: Res<PartyRoster>,
    rename: Res<HeroRename>,
    hero_names: Res<AccountHeroNames>,
    stats: Res<RunStats>,
    backpack: Res<RunBackpack>,
    wa: Option<Res<WorldAssets>>,
    existing: Query<Entity, With<OverlayRoot>>,
) {
    // Rebuild only when something the overlay shows changed. The gear rows are
    // real buttons; they must persist across frames for click detection, so we
    // must NOT despawn+respawn them every frame.
    if !(overlay.is_changed()
        || tab.is_changed()
        || equip_sel.is_changed()
        || picker.is_changed()
        || cursor.is_changed()
        || inv.is_changed()
        || run_gear.is_changed()
        || prog.is_changed()
        || roster.is_changed()
        || rename.is_changed()
        || hero_names.is_changed()
        || stats.is_changed()
        || backpack.is_changed())
    {
        return;
    }
    for e in &existing {
        commands.entity(e).despawn();
    }
    let Some(kind) = overlay.kind else {
        return;
    };
    // The Inventory overlay is the three-column cascade in `menu.rs` and draws its
    // own panels; rendering here too would stack a second scrim and an empty frame
    // behind it.
    if kind == OverlayKind::Inventory {
        return;
    }
    commands.spawn((OverlayRoot, glass::scrim())).with_children(|root| {
        root.spawn(glass::panel(Val::Px(560.0))).with_children(|p| {
            p.spawn((glass::text("What you have learned", 25.0, glass::TITLE), TextLayout::justify(Justify::Center)));
            if !prog.loaded {
                p.spawn(glass::text("loading...", 14.0, glass::DIM));
            }
            for s in &prog.skills {
                p.spawn(Node { column_gap: Val::Px(12.0), ..default() }).with_children(|row| {
                    row.spawn(glass::text(crate::world_render::title_case(&s.kind.replace('_', " ")), 18.0, glass::TEXT));
                    row.spawn(Node { flex_grow: 1.0, ..default() });
                    row.spawn(glass::text(format!("{} XP", s.xp), 14.0, glass::DIM));
                    row.spawn(glass::text(format!("Lv {}", s.level), 18.0, glass::TITLE));
                });
            }
            p.spawn(glass::divider());
            p.spawn(Node { flex_wrap: FlexWrap::Wrap, column_gap: Val::Px(6.0), row_gap: Val::Px(6.0), ..default() }).with_children(|line| {
                for class in &prog.classes {
                    crate::icons::Art::Class(class.trim_start_matches("class_").to_string()).draw(line, wa.as_deref(), 60.0);
                }
            });
            p.spawn(glass::text("[Esc] close", 14.0, glass::DIM));
        });
    });
}

/// The single combat stat a gear item's own category cares about (main hand →
/// atk, accessory → spd, every protective piece → def — see
/// `meld_world::roll_creature_loot`).
pub(crate) fn gear_slot_stat(g: &GearLine) -> i32 {
    match g.slot.as_str() {
        "main_hand" => g.atk_bonus,
        "accessory" => g.spd_bonus,
        _ => g.def_bonus,
    }
}

/// What putting a piece on would do to its slot's headline stat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GearDelta {
    /// The slot has room, so nothing is given up.
    Free,
    /// Gain (or loss) against the piece it would replace.
    Change(i32),
}

/// What hero `member` (of `class`) really has on in `slot`, by the server's own rule
/// (`without_displaced`): this dive's loot fills the slot first, and the best stored pieces
/// keep whatever room is left. A stored piece keeps its hero while it is set aside, so
/// `equipped_hero_slot` alone does not say it is worn.
pub(crate) fn wearing<'a>(
    slot: &str,
    member: usize,
    class: Option<&str>,
    vault: &'a [GearLine],
    run: &'a [GearLine],
) -> Vec<&'a GearLine> {
    // A broken or wrong-class piece gives this hero nothing, so holds no slot.
    // The starter shield adds nothing, and a class with a two-handed weapon has no hand for it.
    let both_hands = class
        .and_then(meld_proto::equipment::class_from_key)
        .is_some_and(|c| !meld_proto::equipment::has_off_hand(c));
    let on = |pool: &'a [GearLine], slot: &str| -> Vec<&'a GearLine> {
        pool.iter()
            .filter(|w| w.slot == slot && w.equipped_hero_slot == Some(member))
            .filter(|w| !(both_hands && slot == "off_hand" && w.family.is_empty() && gear_slot_stat(w) == 0))
            .filter(|w| gear_block_reason(w, class).is_none())
            .collect()
    };
    let mut worn = on(run, slot);
    if slot == "off_hand" && on(run, "main_hand").into_iter().any(two_handed) {
        return worn;
    }
    let mut banked = on(vault, slot);
    banked.sort_by_key(|g| std::cmp::Reverse((g.atk_bonus + g.def_bonus + g.spd_bonus, g.tier)));
    banked.truncate(meld_proto::equipment::category_capacity(slot).saturating_sub(worn.len()));
    worn.extend(banked);
    worn
}

fn two_handed(g: &GearLine) -> bool {
    meld_proto::equipment::ItemFamily::from_wire(&g.family).is_some_and(|f| f.reserves_off_hand())
}

/// The found pieces hero `member` must put down before the stored piece `g` counts.
pub(crate) fn found_in_the_way(
    g: &GearLine,
    member: usize,
    class: Option<&str>,
    vault: &[GearLine],
    run: &[GearLine],
) -> Vec<String> {
    let worn = wearing(&g.slot, member, class, vault, run);
    if worn.iter().any(|w| w.gear_id == g.gear_id) {
        return Vec::new();
    }
    let full = worn.len() >= meld_proto::equipment::category_capacity(&g.slot);
    run.iter()
        .filter(|w| w.equipped_hero_slot == Some(member))
        .filter(|w| {
            (w.slot == g.slot && full)
                || (g.slot == "off_hand" && w.slot == "main_hand" && two_handed(w))
                || (w.slot == "off_hand" && two_handed(g))
        })
        .map(|w| w.gear_id.clone())
        .collect()
}

/// `g` against what hero `member` (of `class`) wears in its slot. `None` when it is already
/// theirs.
pub(crate) fn gear_delta(
    g: &GearLine,
    member: usize,
    class: Option<&str>,
    vault: &[GearLine],
    run: &[GearLine],
) -> Option<GearDelta> {
    if g.equipped_hero_slot == Some(member) {
        return None;
    }
    let worn = wearing(&g.slot, member, class, vault, run);
    if worn.len() < meld_proto::equipment::category_capacity(&g.slot) {
        return Some(GearDelta::Free);
    }
    worn.into_iter().map(gear_slot_stat).min().map(|w| GearDelta::Change(gear_slot_stat(g) - w))
}

/// The words and colour for a [`GearDelta`].
pub(crate) fn delta_label(slot: &str, delta: GearDelta) -> (String, Color) {
    let stat = match slot {
        "main_hand" => "atk",
        "accessory" => "spd",
        _ => "def",
    };
    match delta {
        GearDelta::Free => ("slot is empty".to_string(), glass::GOOD),
        GearDelta::Change(n) if n > 0 => (format!("+{n} {stat} vs worn"), glass::GOOD),
        GearDelta::Change(0) => (format!("same {stat} as worn"), glass::DIM),
        GearDelta::Change(n) => (format!("{n} {stat} vs worn"), glass::WARN),
    }
}

/// The hero who gains most by wearing a drop, and what they gain. `None` when nobody in the
/// party can, or somebody already does.
fn best_wearer(
    g: &GearLine,
    heroes: &[meld_client::net::HeroLine],
    vault: &[GearLine],
    run: &[GearLine],
) -> Option<(usize, GearDelta)> {
    if g.equipped_hero_slot.is_some() {
        return None;
    }
    let both_hands = |i: usize, class: &str| wearing("main_hand", i, Some(class), vault, run).into_iter().any(two_handed);
    heroes
        .iter()
        .enumerate()
        .filter(|(_, h)| gear_block_reason(g, Some(&h.class_key)).is_none())
        .filter(|(i, h)| g.slot != "off_hand" || !both_hands(*i, &h.class_key))
        .filter_map(|(i, h)| gear_delta(g, i, Some(&h.class_key), vault, run).map(|d| (i, d)))
        .rev()
        .max_by_key(|(_, d)| match d {
            GearDelta::Free => gear_slot_stat(g),
            GearDelta::Change(n) => *n,
        })
}

/// One piece on the results card.
#[derive(Hash)]
struct Drop {
    name: String,
    insurance: &'static str,
    icon: String,
    words: Option<(String, Said)>,
    offer: Option<Offer>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Said {
    Good,
    Bad,
    Plain,
}

impl Said {
    fn ink(self) -> Color {
        match self {
            Said::Good => glass::GOOD,
            Said::Bad => glass::WARN,
            Said::Plain => glass::DIM,
        }
    }
}

/// Which piece goes on whom when "Equip it now" is pressed.
#[derive(Component, Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Offer {
    gear_id: String,
    hero_slot: usize,
    better: bool,
}

/// What the card says of each piece, and what it offers to do with it. Two drops of one name are
/// two pieces: the newest is told apart from the one before it.
fn drops(report: &LootReport, run: &[GearLine], inv: &InventoryData, heroes: &[meld_client::net::HeroLine]) -> Vec<Drop> {
    let mut taken: Vec<&str> = Vec::new();
    // Unsaid until the Vault loadout is known, rather than calling a filled slot empty.
    let known = (inv.loaded || !inv.gear.is_empty()) && !heroes.is_empty();
    let mut out = Vec::new();
    for (name, ins) in &report.gear {
        let piece = run.iter().rev().find(|g| g.name == *name && !taken.contains(&g.gear_id.as_str()));
        taken.extend(piece.map(|g| g.gear_id.as_str()));
        let (mut words, mut offer) = (None, None);
        if let Some(g) = piece.filter(|_| known) {
            let wearer = g.equipped_hero_slot.and_then(|slot| heroes.get(slot));
            let could = |h: &meld_client::net::HeroLine| gear_block_reason(g, Some(&h.class_key)).is_none();
            if let Some(h) = wearer {
                words = Some((format!("{} is wearing it", h.name), Said::Good));
            } else if let Some((slot, delta)) = best_wearer(g, heroes, &inv.gear, run) {
                let better = matches!(delta, GearDelta::Free) || matches!(delta, GearDelta::Change(n) if n > 0);
                let said = match delta {
                    _ if better => Said::Good,
                    GearDelta::Change(0) => Said::Plain,
                    _ => Said::Bad,
                };
                words = Some((format!("{}: {}", heroes[slot].name, delta_label(&g.slot, delta).0), said));
                offer = report.gate_return.then(|| Offer { gear_id: g.gear_id.clone(), hero_slot: slot, better });
            } else if !heroes.iter().any(could) {
                words = Some(("no one in the party can wear it".to_string(), Said::Plain));
            }
        }
        let icon = piece.map_or("ui_bag".to_string(), |g| crate::icons::gear_kind(&g.slot, &g.family, &g.armor_weight));
        out.push(Drop { name: name.clone(), insurance: ins.label(), icon, words, offer });
    }
    out
}

/// "Equip it now" on the results of a fight, or [E] for the first piece offered.
pub(crate) fn equip_now(
    net: Option<NonSend<NetRes>>,
    keys: Res<ButtonInput<KeyCode>>,
    pressed: Query<&Offer, Added<Pressed>>,
    offers: Query<(&Offer, &OfferNo)>,
    mut report: ResMut<LootReport>,
) {
    let by_key = || offers.iter().find(|(_, n)| n.0 == 0).filter(|_| keys.just_pressed(KeyCode::KeyE)).map(|(o, _)| o);
    let Some(o) = pressed.iter().next().or_else(by_key).filter(|_| report.active) else { return };
    if let Some(net) = net {
        net.0.send(ClientCmd::EquipLoot { gear_id: o.gear_id.clone(), hero_slot: Some(o.hero_slot as i32) });
    }
    // Long enough to read who has it on.
    report.elapsed = LOOT_REPORT_DURATION - 2.0;
}

#[derive(Component)]
pub(crate) struct OfferNo(usize);

/// A floating box near the cursor with an item's full stat breakdown while
/// hovering it in the Equip picker — the row text alone only shows the one
/// stat that slot cares about; this spells out tier/durability/insurance too.
/// Immediate-mode like the overlay itself: rebuilt every frame, cheap since
/// it's at most a handful of text nodes.
#[derive(Component)]
pub(crate) struct GearTooltipRoot;

/// How long a gear row must be held before its detail opens.
///
/// A HOVER is how a mouse asks "what is this"; a phone has no hover at all, so the same
/// question has to be a HOLD. Without it the insurance sentence — the one that says a piece
/// burns when you reach the city — was literally unreachable on touch (`GR-6`), which is the
/// worst possible thing for a warning to be. Short enough not to feel like a wait, long
/// enough that a tap meant to EQUIP does not flash a panel on its way through.
pub(crate) const GEAR_HOLD_SECS: f32 = 0.3;

/// The row currently being held down, and for how long.
#[derive(Resource, Default)]
pub(crate) struct GearHold {
    gear_id: String,
    held: f32,
}

/// Accumulate the hold on whichever gear row is pressed. Releasing, or moving to another
/// row, starts over — a hold is one continuous press on one thing.
pub(crate) fn track_gear_hold(
    time: Res<Time>,
    pressed: Query<&GearButton, With<Pressed>>,
    mut hold: ResMut<GearHold>,
) {
    match pressed.iter().next() {
        Some(g) if g.gear_id == hold.gear_id => hold.held += time.delta_secs(),
        Some(g) => {
            hold.gear_id = g.gear_id.clone();
            hold.held = 0.0;
        }
        None => {
            hold.gear_id.clear();
            hold.held = 0.0;
        }
    }
}

pub(crate) fn render_gear_tooltip(
    mut commands: Commands,
    windows: Query<&Window>,
    hovered: Query<(&Hovered, Has<Pressed>, &GearButton, &GlobalTransform, &ComputedNode)>,
    hold: Res<GearHold>,
    inv: Res<InventoryData>,
    run_gear: Res<RunGearData>,
    roster: Res<PartyRoster>,
    hero_names: Res<AccountHeroNames>,
    existing: Query<Entity, With<GearTooltipRoot>>,
) {
    for e in &existing {
        commands.entity(e).despawn();
    }
    // A mouse asks by hovering; a finger asks by holding. Hover wins when both are true
    // (a desktop touchscreen reports a hover under the finger), and the two want DIFFERENT
    // anchors: a cursor has somewhere to sit beside, a finger is already covering the row.
    let hover = hovered.iter().find(|(h, pressed, ..)| h.get() && !pressed);
    let holding = (hold.held >= GEAR_HOLD_SECS)
        .then(|| {
            hovered
                .iter()
                .find(|(_, pressed, g, ..)| *pressed && g.gear_id == hold.gear_id)
        })
        .flatten();
    let Some((_, _, g, tf, node)) = hover.or(holding) else {
        return;
    };
    let by_hover = hover.is_some();
    let list = match g.source {
        GearSource::Vault => &inv.gear,
        GearSource::RunLoot => &run_gear.gear,
    };
    let Some(item) = list.iter().find(|it| it.gear_id == g.gear_id) else {
        return;
    };
    let window = windows.iter().next();
    let cursor = window.and_then(|w| w.cursor_position());
    let pos = match (by_hover, cursor) {
        // Beside the cursor, as before.
        (true, Some(c)) => Vec2::new(c.x + 18.0, c.y + 18.0),
        // A HELD row anchors to the row itself, and flips ABOVE it in the lower half of the
        // screen — anchoring under the finger in a list near the bottom puts the panel off
        // the edge, which reads as the hold not having worked.
        _ => {
            let (w, h) = window.map(|w| (w.width(), w.height())).unwrap_or((1280.0, 720.0));
            // `GlobalTransform` on a UI node is its CENTRE in screen space.
            let centre = tf.translation().truncate();
            let size = node.size();
            let below = centre.y + size.y / 2.0 + 8.0;
            let x = (centre.x - size.x / 2.0).clamp(8.0, (w - 268.0).max(8.0));
            if below > h * 0.55 {
                // Above: the panel's own height is unknown before layout, so lift by a
                // generous constant and let the clamp keep it on screen.
                Vec2::new(x, (centre.y - size.y / 2.0 - 200.0).max(8.0))
            } else {
                Vec2::new(x, below)
            }
        }
    };

    let (dim, good) = (glass::DIM, glass::GOOD);
    let stat_label = match item.slot.as_str() {
        "main_hand" => "Attack",
        "accessory" => "Speed",
        _ => "Defense",
    };
    let ins = insurance_of(&item.insurance);
    let ins_label = format!("{} - {}", ins.label(), ins.tooltip());

    let dur = if item.max_durability <= 0 {
        "BROKEN".to_string()
    } else {
        format!("{}/{}", item.max_durability, item.base_max_durability)
    };
    let class_label = if item.class_key.is_empty() {
        "Any class".to_string()
    } else {
        class_display(&item.class_key)
    };
    // Ephemeral gets its own amber line rather than a word buried in a header:
    // a player must never lose an item without having been told it was temporary.
    let ins_color = insurance_color(ins);
    let class_of = |slot: usize| inv.classes.get(slot).map(String::as_str).filter(|c| !c.is_empty());
    let class = class_of(item.equipped_hero_slot.unwrap_or(g.target_hero_slot));
    let mut lines: Vec<(String, Color)> = vec![
        (crate::icons::piece(item, class).0, rarity_color(&item.name)),
        (format!("{} | Tier {}", class_display(&item.slot), item.tier), dim),
        (ins_label, ins_color),
        (format!("Class: {class_label}"), dim),
    ];
    let note = wearable_note(item);
    if !note.is_empty() {
        lines.push((note, dim));
    }
    // AD-1: the affixes ARE the item. One line each, in their own colour, so a
    // drop is read for what it does rather than for its stat number.
    let affix_color = Color::srgb(0.72, 0.86, 1.0);
    for a in &item.affixes {
        lines.push((format!("  {}", a.describe()), affix_color));
    }
    // AD-1 chase tiers: a unique's cost is shown in warning red right under its
    // upside, because a unique is a trade and both halves have to be visible.
    if let Some(u) = meld_proto::uniques::unique(&item.unique_key) {
        lines.push((format!("  {}", u.drawback.describe()), Color::srgb(0.95, 0.45, 0.45)));
        lines.push((format!("  \"{}\"", u.flavour), Color::srgb(0.7, 0.66, 0.58)));
    }
    if let Some(set) = meld_proto::uniques::set(&item.set_key) {
        lines.push((
            format!("  {} set ({} pieces)", set.name, set.pieces_required),
            Color::srgb(0.85, 0.75, 0.95),
        ));
    }
    lines.push((format!("{stat_label}: +{}", gear_slot_stat(item)), good));
    lines.push((format!("Durability: {dur}"), dim));
    if let Some(slot) = item.equipped_hero_slot {
        let who = hero_name_at(&roster, &hero_names, slot).unwrap_or_else(|| format!("Hero {}", slot + 1));
        let on = wearing(&item.slot, slot, class, &inv.gear, &run_gear.gear).iter().any(|w| w.gear_id == item.gear_id);
        lines.push(if on { (format!("Equipped - {who}"), good) } else { (format!("Set aside - {who}"), dim) });
    }

    commands
        .spawn((
            GearTooltipRoot,
            GlobalZIndex(1000),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(pos.x),
                top: Val::Px(pos.y),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(14.0)),
                row_gap: Val::Px(3.0),
                max_width: Val::Px(300.0),
                ..default()
            },
            glass::Skin::Sign.node(),
        ))
        .with_children(|t| {
            for (i, (text, color)) in lines.into_iter().enumerate() {
                t.spawn(glass::text(text, if i == 0 { 18.0 } else { 14.0 }, color));
            }
        });
}

/// Click / hover on the Equip tab picker's gear rows. A press equips the item
/// to the hero the picker was opened for and closes back to the main screen;
/// the server enforces the rules (one per hero+category, not broken), and a
/// rejected change (409) is a silent no-op — the refresh re-shows the truth.
/// `Added<Pressed>` makes each click fire exactly once.
pub(crate) fn gear_click(
    net: NonSend<NetRes>,
    mut picker: ResMut<EquipPicker>,
    mut cursor: ResMut<OverlayCursor>,
    // No `BackgroundColor`: hovering is `glass::repaint_hovered_chips`'s job now, for every
    // chip in the game. This arm used to restore its own idea of the rest colour, so a WORN
    // piece lit gold, hovered blue and came back transparent.
    rows: Query<&GearButton, Added<Pressed>>,
) {
    for g in &rows {
        if !g.gear_id.is_empty() && !g.blocked {
            let target = Some(g.target_hero_slot);
            let put_down = |id: &String| net.0.send(ClientCmd::EquipLoot { gear_id: id.clone(), hero_slot: None });
            g.put_down.iter().for_each(put_down);
            match g.source {
                GearSource::Vault if g.banked_on => {}
                GearSource::Vault => match &g.free_first {
                    // Both hands: put the off-hand away first, rather than
                    // bouncing the player off a 409 (GR-5).
                    Some(off) => net.0.equip_gear_freeing(
                        off.clone(),
                        g.gear_id.clone(),
                        g.target_hero_slot,
                    ),
                    None => net.0.equip_gear(g.gear_id.clone(), target),
                },
                GearSource::RunLoot => {
                    g.free_first.iter().for_each(put_down);
                    net.0.send(ClientCmd::EquipLoot {
                        gear_id: g.gear_id.clone(),
                        hero_slot: target.map(|s| s as i32),
                    });
                }
            }
            picker.category = None;
            cursor.index = 0;
        }
    }
}

/// Click a category row on the Equip tab's main screen: opens the picker
/// screen for that category (nothing equips just by opening it).
pub(crate) fn category_button_click(
    mut picker: ResMut<EquipPicker>,
    mut cursor: ResMut<OverlayCursor>,
    mut menu: ResMut<MainMenu>,
    mut equip_sel: ResMut<EquipSelection>,
    rows: Query<&CategoryButton, Added<Pressed>>,
) {
    for c in &rows {
        // The gear shown beside the party before anyone is opened is pressable too.
        if menu.pane != Some(MenuPane::Equipment) || menu.member != c.member {
            menu.pane = Some(MenuPane::Equipment);
            menu.member = c.member;
            menu.cursor = 0;
        }
        equip_sel.hero_slot = c.member;
        picker.category = Some(c.category);
        cursor.index = 0;
    }
}

/// Click the picker screen's "remove" row: clears the hero's equipped item(s)
/// in that category (Vault and/or run-loot) and closes back to the main screen.
pub(crate) fn picker_unequip_click(
    net: NonSend<NetRes>,
    inv: Res<InventoryData>,
    run_gear: Res<RunGearData>,
    mut picker: ResMut<EquipPicker>,
    mut cursor: ResMut<OverlayCursor>,
    rows: Query<&PickerUnequipButton, Added<Pressed>>,
) {
    for u in &rows {
        unequip_category(&net.0, &inv, &run_gear, u.category, u.member);
        picker.category = None;
        cursor.index = 0;
    }
}

/// Click the picker screen's "back" row: closes it without changing anything.
pub(crate) fn picker_back_click(
    mut picker: ResMut<EquipPicker>,
    mut cursor: ResMut<OverlayCursor>,
    rows: Query<(), (With<PickerBackButton>, Added<Pressed>)>,
) {
    if !rows.is_empty() {
        picker.category = None;
        cursor.index = 0;
    }
}

/// Party-screen front/back-row toggle: clicking a hero's row flips its formation
/// (server persists it + re-sends the roster, which re-renders the button).
pub(crate) fn formation_click(
    net: NonSend<NetRes>,
    rows: Query<&FormationButton, Added<Pressed>>,
) {
    for f in &rows {
        net.0.send(ClientCmd::SetFormation { slot: f.slot, back_row: !f.back_row });
    }
}

/// Click a material's "Withdraw" button on the Items tab: takes 1 unit out of
/// the Vault into the pending-backpack queue (a 409 — not enough left — is a
/// silent no-op; the refresh re-shows the truth).
pub(crate) fn withdraw_click(
    net: NonSend<NetRes>,
    rows: Query<&WithdrawButton, Added<Pressed>>,
) {
    for w in &rows {
        net.0.withdraw_material(w.item_kind.clone(), 1);
    }
}

/// Marker for the loot report banner's root.
#[derive(Component)]
pub(crate) struct LootReportRoot;

/// Seconds the loot report stays up before auto-dismissing.
pub(crate) const LOOT_REPORT_DURATION: f32 = 4.0;
/// The same, while it offers something better than what is worn.
const LOOT_OFFER_DURATION: f32 = 12.0;
const FLOOR_CARD_DURATION: f32 = 8.0;

/// Immediate-mode: a glass banner top-center showing XP/chits/items gained
/// from a battle victory or a treasure chest, auto-dismissing after a few
/// seconds (or immediately on Escape). Drawn again only when what it says changes, or its
/// buttons would never live long enough to be pressed.
/// (Dismissing on any click was considered but dropped: a click here would
/// also fall through to overworld movement/avatar-click handling with no way
/// to consume it.)
/// How rare a piece is. The server says it as the name's first word ("Legendary Frostforged
/// Greatblade"), so this works for both fresh drops and banked Vault gear (FS gear-rarity).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) enum Rarity {
    Common,
    Rare,
    Epic,
    Legendary,
}

impl Rarity {
    pub(crate) fn of(name: &str) -> Rarity {
        match name.split_whitespace().next() {
            Some("Legendary") => Rarity::Legendary,
            Some("Epic") => Rarity::Epic,
            Some("Rare") => Rarity::Rare,
            _ => Rarity::Common,
        }
    }
}

pub(crate) fn rarity_color(name: &str) -> Color {
    match Rarity::of(name) {
        Rarity::Legendary => Color::srgb(1.0, 0.8, 0.3),
        Rarity::Epic => Color::srgb(0.78, 0.5, 1.0),
        Rarity::Rare => Color::srgb(0.45, 0.72, 1.0),
        Rarity::Common => Color::srgb(0.6, 0.95, 0.7),
    }
}

/// The colour an insurance tier is spoken in, wherever it is spoken. Amber for Ephemeral
/// because it is a warning, blue for Insured because it is a reassurance, and the neutral
/// dim for Standard — which is why Standard is usually left unsaid instead of coloured.
pub(crate) fn insurance_color(ins: Insurance) -> Color {
    match ins {
        Insurance::Ephemeral => Color::srgb(0.98, 0.62, 0.35),
        // Insured is worth calling out too — it is the tier that survives a wipe, and a
        // player choosing what to risk should be able to see which is which.
        Insurance::Insured => Color::srgb(0.55, 0.75, 0.98),
        Insurance::Standard => glass::DIM,
    }
}

/// Put the last fight's cards away, and with them the walk out they were holding: closing
/// one under a new fight left the player on the map while the server had them in battle.
/// True when there was something up, so the arena has to be built again.
pub(crate) fn a_new_fight_begins(report: &mut LootReport, lu: &mut LevelUpQueue) -> bool {
    let was_up = report.gate_return || lu.gate_return;
    report.active = false;
    report.gate_return = false;
    lu.gate_return = false;
    lu.pending.clear();
    lu.current = None;
    was_up
}

pub(crate) fn render_loot_report(
    mut commands: Commands,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mut report: ResMut<LootReport>,
    mut lu: ResMut<LevelUpQueue>,
    mut next: ResMut<NextState<Screen>>,
    existing: Query<Entity, With<LootReportRoot>>,
    wa: Option<Res<WorldAssets>>,
    run_gear: Res<RunGearData>,
    inv: Res<InventoryData>,
    roster: Res<PartyRoster>,
    autoplay: Option<Res<Autoplay>>,
    over: Query<&Hovered, With<Offer>>,
    mut drawn: Local<u64>,
) {
    let rows = if report.active { drops(&report, &run_gear.gear, &inv, &roster.heroes) } else { Vec::new() };
    if report.active {
        if !over.iter().any(Hovered::get) {
            report.elapsed += time.delta_secs();
        }
        let choosing = !autoplay.is_some_and(|a| a.0) && rows.iter().any(|r| r.offer.as_ref().is_some_and(|o| o.better));
        // Rolls off on its own — a tally you already know the shape of should not
        // ask for a keypress. Space/Enter just hurry it along.
        let stays = match report.floor {
            _ if choosing => LOOT_OFFER_DURATION,
            Some(_) => FLOOR_CARD_DURATION,
            None => LOOT_REPORT_DURATION,
        };
        let dismissed = report.elapsed > stays
            || keys.just_pressed(KeyCode::Escape)
            || keys.just_pressed(KeyCode::Space)
            || keys.just_pressed(KeyCode::Enter);
        if dismissed {
            report.active = false;
            // Dismissing the results is what leaves the battle screen — unless the XP
            // on the card you just read actually LEVELLED somebody, in which case the
            // gate is handed to the stat screens and they walk you out instead. A fight
            // reads `tally → LEVEL UP! → the world`, all of it here, rather than dropping
            // you onto the overworld with the second half still to play over it.
            if std::mem::take(&mut report.gate_return) {
                if lu.current.is_some() || !lu.pending.is_empty() {
                    lu.gate_return = true;
                } else {
                    next.set(Screen::Overworld);
                }
            }
        }
    }
    let key = glass::redraw_key(&(
        report.active,
        (&report.title, &report.floor, report.xp, report.chits, &report.xp_bonuses),
        (&report.items, &report.worn, &rows),
        wa.is_some(),
    ));
    if *drawn == key && existing.is_empty() != report.active {
        return;
    }
    *drawn = key;
    for e in &existing {
        commands.entity(e).despawn();
    }
    if !report.active {
        return;
    }
    commands
        .spawn((
            LootReportRoot,
            // Root UI nodes have no reliable stacking order otherwise (Bevy
            // doesn't guarantee draw order between separate UI roots) — pin
            // this above the level-up screen (95) so a level-up right after a
            // battle never covers the XP/loot you just got from it. The two are
            // SEQUENCED now (the tally hands the walk-out to the stat screens),
            // so they should not overlap at all — the ordering stays as the
            // answer for the frame on which they do.
            GlobalZIndex(100),
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                // Below the overworld HUD's distance/biome/hints text block
                // (~3 lines) so the two don't overlap.
                top: Val::Px(110.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::FlexStart,
                flex_direction: FlexDirection::Column,
                ..default()
            },
        ))
        .with_children(|root| {
            let mut card = root.spawn(glass::panel_capped(Val::Auto, Val::Px(760.0)));
            card.entry::<Node>().and_modify(|mut n| n.align_items = AlignItems::Center);
            card.with_children(|p| {
                p.spawn(glass::text(report.title.clone(), 28.0, glass::TITLE));
                if let Some(floor) = &report.floor {
                    p.spawn((glass::text(floor.quip, 18.0, glass::TEXT), TextLayout::justify(Justify::Center)));
                    score_sheet(p, floor);
                }
                let line = || Node {
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    column_gap: Val::Px(8.0),
                    flex_shrink: 0.0,
                    ..default()
                };
                p.spawn(line()).with_children(|t| {
                    if let Some(xp) = report.xp {
                        t.spawn(glass::text(format!("+{xp} XP"), 18.0, glass::TEXT));
                        t.spawn(Node { width: Val::Px(12.0), ..default() });
                    }
                    if report.floor.is_none() {
                        crate::icons::spawn_icon(t, wa.as_deref(), "chits", 28.0);
                        t.spawn(glass::text(format!("+{}", report.chits), 18.0, glass::TITLE));
                    } else {
                        t.spawn(glass::text("each", 18.0, glass::DIM));
                    }
                });
                // Why it is that number: punching up pays more and farming ground you have
                // outgrown pays less, and neither can be learned from a total.
                if !report.xp_bonuses.is_empty() {
                    p.spawn(line()).with_children(|t| {
                        for (label, pct) in &report.xp_bonuses {
                            t.spawn(glass::text(format!("{label} {pct:+}%"), 14.0, if *pct >= 0 { glass::GOOD } else { glass::WARN }));
                        }
                    });
                }
                p.spawn(Node { flex_wrap: FlexWrap::Wrap, column_gap: Val::Px(6.0), row_gap: Val::Px(6.0), align_items: AlignItems::Stretch, ..line() }).with_children(|haul| {
                    for (kind, qty) in &report.items {
                        haul.spawn(glass::tile(false, HAUL_W)).with_children(|b| {
                            crate::icons::spawn_icon(b, wa.as_deref(), kind, 48.0);
                            b.spawn((
                                glass::text(crate::icons::display_name(kind), 14.0, glass::TEXT),
                                TextLayout::justify(Justify::Center),
                            ));
                            b.spawn(glass::text(format!("x{qty}"), 14.0, glass::TITLE));
                        });
                    }
                });
                let mut offered = 0;
                for (drop, (_, ins)) in rows.iter().zip(&report.gear) {
                    p.spawn(line()).with_children(|row| {
                        crate::icons::spawn_icon(row, wa.as_deref(), &drop.icon, 34.0);
                        row.spawn(glass::text(drop.name.clone(), 18.0, rarity_color(&drop.name)));
                        // The word is on the row (`GR-6`): this is the last thing read before
                        // deciding what to carry back out, and a phone cannot hover.
                        if *ins != Insurance::Standard {
                            row.spawn(glass::text(ins.label(), 14.0, insurance_color(*ins)));
                        }
                        if let Some((words, said)) = &drop.words {
                            row.spawn(glass::text(words.clone(), 14.0, said.ink()));
                        }
                        if let Some(offer) = &drop.offer {
                            row.spawn((Button, offer.clone(), OfferNo(offered), glass::chip(offer.better))).with_children(|b| {
                                b.spawn(glass::text(if offered == 0 { "[E] Equip it now" } else { "Equip it now" }, 14.0, glass::TEXT));
                            });
                            offered += 1;
                        }
                    });
                }
                if report.gear.iter().any(|(_, i)| *i == Insurance::Ephemeral) {
                    p.spawn(glass::text(Insurance::Ephemeral.tooltip(), 14.0, insurance_color(Insurance::Ephemeral)));
                }
                // What it cost. A card that shows only the winnings teaches that dying is free.
                fallen(p, &report.worn, wa.as_deref());
            });
        });
}

const HAUL_W: f32 = 104.0;

/// The grade, big, and beside it what it was given for.
fn score_sheet(p: &mut ChildSpawnerCommands, floor: &FloorCard) {
    let ink = match floor.grade.as_str() {
        "S" => glass::TITLE,
        "A" | "B" => glass::GOOD,
        "C" => glass::TEXT,
        _ => glass::WARN,
    };
    p.spawn(Node { align_items: AlignItems::Center, column_gap: Val::Px(28.0), flex_shrink: 0.0, ..default() }).with_children(|row| {
        row.spawn(glass::text(floor.grade.clone(), 64.0, ink));
        row.spawn(Node { flex_direction: FlexDirection::Column, width: Val::Px(230.0), row_gap: Val::Px(3.0), ..default() }).with_children(|col| {
            for (what, came_to) in &floor.lines {
                col.spawn(Node { justify_content: JustifyContent::SpaceBetween, ..default() }).with_children(|l| {
                    l.spawn(glass::text(*what, 15.0, glass::DIM));
                    l.spawn(glass::text(came_to.clone(), 15.0, glass::TEXT));
                });
            }
        });
    });
}

/// Who fell, what it wore off their kit, and what burned with them.
pub(crate) fn fallen(p: &mut ChildSpawnerCommands, worn: &[(String, i32, Vec<String>)], wa: Option<&WorldAssets>) {
    for (hero, points, burned) in worn {
        p.spawn(Node { align_items: AlignItems::Center, column_gap: Val::Px(8.0), flex_shrink: 0.0, ..default() }).with_children(|row| {
            crate::icons::spawn_icon(row, wa, "ui_skull", 28.0);
            row.spawn(glass::text(format!("{hero} fell: kit worn -{points}"), 18.0, glass::WARN));
        });
        for name in burned {
            p.spawn(glass::text(format!("{name} burned with them"), 14.0, insurance_color(Insurance::Ephemeral)));
        }
    }
}

/// Seconds between each stat line revealing, and the hold before auto-advancing.
pub(crate) const LU_REVEAL_STEP: f32 = 0.34;
pub(crate) const LU_HOLD_AFTER: f32 = 1.6;

/// Old-school "LEVEL UP!" stat screen: plays one hero at a time, revealing each
/// stat gain line-by-line (the classic scroll), then auto-advances (or [Space]/
/// [Enter] to hurry), and torn down when the queue drains. A card that teaches an ability
/// waits to be read: it never moves on by itself, except for a demo nobody is at.
#[allow(clippy::too_many_arguments)]
pub(crate) fn level_up_screen(
    mut commands: Commands,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mut lu: ResMut<LevelUpQueue>,
    mut next: ResMut<NextState<Screen>>,
    wa: Option<Res<WorldAssets>>,
    report: Res<LootReport>,
    roster: Option<Res<PartyRoster>>,
    autoplay: Option<Res<Autoplay>>,
    existing: Query<Entity, With<LevelUpRoot>>,
    pressed: Query<(), (With<LevelUpOn>, Added<Pressed>)>,
    mut drawn: Local<u64>,
) {
    if lu.current.is_none() && report.active {
        return;
    }
    // Pull the next hero when none is on screen.
    if lu.current.is_none() {
        match lu.pending.pop_front() {
            Some(h) => {
                lu.current = Some(h);
                lu.elapsed = 0.0;
            }
            None => {
                for e in &existing {
                    commands.entity(e).despawn();
                }
                // The queue is empty, so if the loot report handed us the walk back out
                // of the battle screen (`LootReport::gate_return`), this is where it is
                // spent. Released HERE — the one point where nothing is on screen and
                // nothing is waiting — rather than at each of the three places a hero's
                // card ends, two of which are followed by the NEXT hero's card.
                if std::mem::take(&mut lu.gate_return) {
                    next.set(Screen::Overworld);
                }
                return;
            }
        }
    }
    lu.elapsed += time.delta_secs();

    const STAT_LINES: usize = 5; // HP, STR, MND, DEX, WLL
    let h = lu.current.clone().unwrap();
    let learned = meld_proto::skills::learned_between(&h.class_key, h.level_before, h.level);
    let waits = lu.hold || (!learned.is_empty() && !autoplay.is_some_and(|a| a.0));
    let total_lines = STAT_LINES + learned.len();
    let reveal_full_at = LU_REVEAL_STEP * total_lines as f32;
    let hurry = keys.just_pressed(KeyCode::Space)
        || keys.just_pressed(KeyCode::Enter)
        || !pressed.is_empty();
    if hurry {
        if lu.elapsed < reveal_full_at {
            lu.elapsed = reveal_full_at; // reveal everything at once
        } else {
            lu.current = None; // advance to next hero (or finish)
            for e in &existing {
                commands.entity(e).despawn();
            }
            return;
        }
    } else if !waits && lu.elapsed >= reveal_full_at + LU_HOLD_AFTER {
        lu.current = None; // auto-advance
        for e in &existing {
            commands.entity(e).despawn();
        }
        return;
    }

    let reveal = ((lu.elapsed / LU_REVEAL_STEP).floor() as usize + 1).min(total_lines);
    let more = !lu.pending.is_empty();

    // The five stat lines, in classic order.
    let lines: [(&str, (i32, i32)); STAT_LINES] = [
        ("HP", h.max_hp),
        ("STR", h.str_),
        ("MND", h.mnd),
        ("DEX", h.dex),
        ("WLL", h.wll),
    ];

    let numbers: Vec<String> =
        learned.iter().map(|s| roster.as_ref().map_or("", |r| r.effect(s.key)).to_string()).collect();
    // Redrawn only when something on it changed, or the button could never be pressed.
    let key = glass::redraw_key(&(&h.name, h.level, reveal, more, &numbers));
    if key == *drawn && !existing.is_empty() {
        return;
    }
    *drawn = key;
    for e in &existing {
        commands.entity(e).despawn();
    }
    let width = match learned.len() {
        0 => 520.0,
        1 => 640.0,
        _ => 900.0,
    };
    commands
        .spawn((
            LevelUpRoot,
            // ⚠️ **A ROOT WITH NO Z IS A ROOT THE BATTLE HUD DRAWS THROUGH.** Bevy
            // guarantees no order between separate UI roots, and this card is now drawn
            // on the BATTLE screen — where the enemy nameplates and their HP bars are
            // their own roots and were rendering straight over the stat block, cutting a
            // creature's name and health bar through the middle of "HP 52 → 62". On the
            // overworld it had nothing to collide with, which is why it never carried
            // one. Under the loot report (100), for the reason recorded there.
            GlobalZIndex(95),
            glass::scrim(),
        ))
        .with_children(|root| {
            root.spawn(glass::panel_capped(Val::Percent(94.0), Val::Px(width))).with_children(|p| {
                let mid = || TextLayout::justify(Justify::Center);
                p.spawn((glass::text("LEVEL UP!", 28.0, glass::TITLE), mid()));
                p.spawn(Node { align_items: AlignItems::Center, column_gap: Val::Px(20.0), ..default() }).with_children(|card| {
                    card.spawn(Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: Val::Px(6.0), ..default() })
                        .with_children(|who| {
                            who.spawn(glass::niche(168.0, true)).with_children(|n| {
                                crate::icons::Art::Class(h.class_key.clone()).draw(n, wa.as_deref(), 144.0);
                            });
                            who.spawn(glass::text(h.name.clone(), 18.0, glass::TEXT));
                            who.spawn(glass::text(format!("{} {}", class_display(&h.class_key), h.level), 14.0, glass::DIM));
                        });
                    card.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(8.0), flex_grow: 1.0, ..default() }).with_children(|stats| {
                        for (i, (name, (before, after))) in lines.iter().enumerate() {
                            // Every line keeps its place from the first, so nothing slides as
                            // the next one lands.
                            let (words, gained) = if i < reveal {
                                (format!("{before} \u{2192} {after}"), after - before)
                            } else {
                                (String::new(), 0)
                            };
                            stats.spawn(Node { min_height: Val::Px(24.0), ..default() }).with_children(|row| {
                                row.spawn((Node { width: Val::Px(56.0), ..default() }, glass::text(*name, 18.0, glass::DIM)));
                                row.spawn(glass::text(words, 18.0, if gained > 0 { glass::TEXT } else { glass::DIM }));
                                row.spawn(Node { flex_grow: 1.0, ..default() });
                                row.spawn(glass::text(if gained > 0 { format!("+{gained}") } else { String::new() }, 18.0, glass::GOOD));
                            });
                        }
                    });
                });
                if !learned.is_empty() {
                    new_abilities(p, &learned, &numbers, reveal.saturating_sub(STAT_LINES), wa.as_deref());
                }
                p.spawn(Node { justify_content: JustifyContent::Center, flex_shrink: 0.0, ..default() }).with_children(|row| {
                    row.spawn((Button, LevelUpOn, glass::chip(false))).with_children(|b| {
                        b.spawn(glass::text(if more { "[Space] next" } else { "[Space] on" }, 14.0, glass::TEXT));
                    });
                });
            });
        });
}

/// What a level taught: each ability's name, what it does, and its numbers. All of them hold
/// their place from the first, so nothing slides as each one lands.
fn new_abilities(
    p: &mut ChildSpawnerCommands,
    learned: &[&meld_proto::skills::SkillDef],
    numbers: &[String],
    shown: usize,
    wa: Option<&WorldAssets>,
) {
    let when = |on: bool| if on { Visibility::Inherited } else { Visibility::Hidden };
    let heading = if learned.len() == 1 { "New ability" } else { "New abilities" };
    p.spawn((Node { align_items: AlignItems::Center, justify_content: JustifyContent::Center, column_gap: Val::Px(8.0), flex_shrink: 0.0, ..default() }, when(shown > 0)))
        .with_children(|row| {
            crate::icons::spawn_icon(row, wa, "order_skill", 32.0);
            row.spawn(glass::text(heading, 18.0, glass::TITLE));
        });
    p.spawn(Node { flex_wrap: FlexWrap::Wrap, column_gap: Val::Px(20.0), row_gap: Val::Px(12.0), flex_shrink: 0.0, ..default() }).with_children(|grid| {
        for (i, s) in learned.iter().enumerate() {
            let card = Node {
                flex_direction: FlexDirection::Column,
                flex_basis: Val::Px(360.0),
                flex_grow: 1.0,
                min_width: Val::Px(0.0),
                row_gap: Val::Px(2.0),
                ..default()
            };
            grid.spawn((card, when(i < shown))).with_children(|c| {
                c.spawn(Node { column_gap: Val::Px(12.0), align_items: AlignItems::Baseline, flex_wrap: FlexWrap::Wrap, ..default() }).with_children(|top| {
                    top.spawn(glass::text(s.name, 18.0, glass::TEXT));
                    if let Some(old) = s.upgrades.and_then(meld_proto::skills::skill) {
                        top.spawn(glass::text(format!("replaces {}", old.name), 14.0, glass::EDGE));
                    }
                });
                c.spawn(glass::text(s.description, 14.0, glass::DIM));
                if !numbers[i].is_empty() {
                    c.spawn(glass::text(crate::city::capital(&numbers[i]), 14.0, glass::GOOD));
                }
            });
        }
    });
}

/// Parse a gear row's insurance word, tolerating the stored chest colours.
/// Anything unrecognized reads as Ephemeral — the cautious default, since the
/// cost of wrongly believing an item is safe is losing it (GR-6).
fn insurance_of(word: &str) -> Insurance {
    Insurance::from_wire(word).unwrap_or(Insurance::Ephemeral)
}

/// The one-line "who can wear this, and how many hands" note for the detail card
/// (GR-5). Empty when the item carries no restriction.
pub(crate) fn wearable_note(item: &GearLine) -> String {
    use meld_proto::equipment as eq;
    let mut parts: Vec<String> = Vec::new();
    if let Some(f) = eq::ItemFamily::from_wire(&item.family) {
        parts.push(if f.hands() == 2 {
            format!("{} (two-handed)", f.wire())
        } else {
            f.wire().to_string()
        });
    }
    if let Some(w) = eq::ArmorWeight::from_wire(&item.armor_weight) {
        parts.push(format!("{} armor", w.wire()));
    }
    if parts.is_empty() {
        return String::new();
    }
    parts.join(" | ")
}

#[cfg(test)]
mod gear_label_tests {
    use super::*;

    fn line(insurance: &str, family: &str, weight: &str) -> GearLine {
        GearLine {
            gear_id: "g".into(),
            name: "Test".into(),
            slot: "main_hand".into(),
            class_key: String::new(),
            insurance: insurance.into(),
            family: family.into(),
            armor_weight: weight.into(),
            tier: 1,
            equipped_hero_slot: None,
            max_durability: 10,
            base_max_durability: 10,
            atk_bonus: 1,
            def_bonus: 0,
            spd_bonus: 0,
            affixes: Vec::new(),
            unique_key: String::new(),
            set_key: String::new(),
            reroll_cost: 3,
        }
    }

    #[test]
    fn ephemeral_says_what_it_does_in_words() {
        let e = insurance_of("ephemeral");
        assert_eq!(e.label(), "Ephemeral");
        // The copy IS the contract here: a player must never lose an item without
        // having been told it was temporary (proposals/gear-identity.md §2). Pinning the
        // phrase is deliberate — silently losing this sentence is the bug.
        assert!(
            e.tooltip().contains("Burns the moment you reach the city"),
            "the ephemeral tooltip must say it does not come home: {:?}",
            e.tooltip()
        );
        // …and no two tiers may share a promise, or the word stops meaning anything.
        for tier in [Insurance::Ephemeral, Insurance::Insured, Insurance::Standard] {
            assert!(!tier.tooltip().is_empty(), "{tier:?} has no tooltip");
        }
        assert_ne!(Insurance::Ephemeral.tooltip(), Insurance::Insured.tooltip());
        assert_ne!(Insurance::Insured.tooltip(), Insurance::Standard.tooltip());
        // The stored chest colours still parse to the right tier.
        assert_eq!(insurance_of("red"), Insurance::Ephemeral);
        assert_eq!(insurance_of("blue"), Insurance::Insured);
        // An unreadable word is treated as ephemeral: wrongly believing an item is
        // safe costs the player the item.
        assert_eq!(insurance_of("???"), Insurance::Ephemeral);
    }

    #[test]
    fn wearable_note_calls_out_two_handed_and_weight() {
        assert_eq!(wearable_note(&line("insured", "staff", "")), "staff (two-handed)");
        assert_eq!(wearable_note(&line("insured", "dagger", "")), "dagger");
        assert_eq!(wearable_note(&line("insured", "", "heavy")), "heavy armor");
        // A plain stat stick claims nothing.
        assert!(wearable_note(&line("insured", "", "")).is_empty());
    }
}

#[cfg(test)]
mod equip_ux_tests {
    use super::*;

    fn item(name: &str, slot: &str, family: &str, weight: &str) -> GearLine {
        GearLine {
            gear_id: name.into(),
            name: name.into(),
            slot: slot.into(),
            class_key: String::new(),
            insurance: "insured".into(),
            family: family.into(),
            armor_weight: weight.into(),
            tier: 2,
            equipped_hero_slot: None,
            max_durability: 40,
            base_max_durability: 40,
            atk_bonus: 3,
            def_bonus: 3,
            spd_bonus: 0,
            affixes: Vec::new(),
            unique_key: String::new(),
            set_key: String::new(),
            reroll_cost: 3,
        }
    }

    #[test]
    fn blocked_rows_state_the_rule_in_the_player_s_words() {
        let spear = item("Warpike", "main_hand", "spear", "");
        let plate = item("Battleplate", "chest", "", "heavy");
        assert_eq!(gear_block_reason(&spear, Some("resonant")).as_deref(), Some("cannot wield"));
        assert_eq!(gear_block_reason(&plate, Some("psyker")).as_deref(), Some("too heavy"));
        // Legal kit is not labelled.
        assert!(gear_block_reason(&spear, Some("explorer")).is_none());
        assert!(gear_block_reason(&plate, Some("phoenix_guard")).is_none());
        // An unknown class never blocks: the server would allow it, so the UI must
        // not claim otherwise.
        assert!(gear_block_reason(&spear, None).is_none());
        assert!(gear_block_reason(&spear, Some("")).is_none());
    }

    /// **A BROKEN PIECE IS DIM AND SAYS WHY BEFORE IT IS PRESSED.** The server refuses one
    /// outright, so a bright pressable row for a piece at zero durability is a control whose
    /// only way of telling you it cannot work is to do nothing when you click it.
    #[test]
    fn a_broken_piece_reads_as_broken_on_every_row_it_appears_in() {
        let mut spear = item("Warpike", "main_hand", "spear", "");
        spear.max_durability = 0;
        let reason = gear_block_reason(&spear, Some("explorer"));
        assert!(
            reason.as_deref().is_some_and(|r| r.contains("broken")),
            "a broken piece did not say so: {reason:?}"
        );
        // ⚠️ It is a fact about the PIECE, not about the hero, so it holds where the class
        // rules give up entirely — an unknown class blocks nothing else and must still block
        // this, or the one row the player can act on is the one row that stays bright.
        assert!(
            gear_block_reason(&spear, None).as_deref().is_some_and(|r| r.contains("broken")),
            "a broken piece read as wearable once the class was unknown"
        );
        // …and an intact piece is untouched by any of it.
        let whole = item("Warpike", "main_hand", "spear", "");
        assert!(gear_block_reason(&whole, Some("explorer")).is_none());
    }

    #[test]
    fn a_two_hander_names_the_off_hand_it_displaces() {
        let mut shield = item("Targe", "off_hand", "shield", "");
        shield.equipped_hero_slot = Some(1);
        let spear = item("Warpike", "main_hand", "spear", "");
        let sword = item("Warblade", "main_hand", "sword", "");
        let gear = vec![shield.clone()];
        // Two-handed + a filled off-hand → free it first.
        assert_eq!(off_hand_in_the_way(&gear, &spear, 1).as_deref(), Some("Targe"));
        // One-handed displaces nothing, and neither does another hero's off-hand.
        assert!(off_hand_in_the_way(&gear, &sword, 1).is_none());
        assert!(off_hand_in_the_way(&gear, &spear, 0).is_none());
        // Nothing in the way at all.
        assert!(off_hand_in_the_way(&[], &spear, 1).is_none());
    }
}

/// CL-1 unlock banner, in the same shape as the level-up screen: one at a time,
/// centred, dismissed with [Space]/[Enter]. Frosted glass rather than the level-up
/// screen's solid panel — a banner should let you see the world it just changed.
///
/// It WAITS to be dismissed rather than timing out. This is the rarest screen in
/// the game and usually the game teaching you something — the Resonant arrives on
/// the wipe that explains why you wanted a healer — and a banner that fades on its
/// own over a live overworld is the one a player blinks and misses.
pub(crate) fn unlock_banner(
    mut commands: Commands,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mut un: ResMut<UnlocksRes>,
    wa: Option<Res<crate::world_render::WorldAssets>>,
    joining: Option<Res<crate::joining::Joining>>,
    existing: Query<Entity, With<UnlockBannerRoot>>,
) {
    if un.current.is_none() {
        if joining.is_some_and(|j| j.0.is_some()) {
            return;
        }
        match un.pending.pop_front() {
            Some(u) => {
                un.current = Some(u);
                un.elapsed = 0.0;
            }
            None => {
                for e in &existing {
                    commands.entity(e).despawn();
                }
                return;
            }
        }
    }
    un.elapsed += time.delta_secs();
    let dismiss = keys.just_pressed(KeyCode::Space)
        || keys.just_pressed(KeyCode::Enter)
        || keys.just_pressed(KeyCode::Escape);
    if dismiss {
        un.current = None;
        for e in &existing {
            commands.entity(e).despawn();
        }
        return;
    }

    let u = un.current.clone().unwrap();
    let more = un.pending.len();
    let headline = meld_proto::unlocks::unlock(&u.key).map_or(u.name.clone(), |d| d.headline().to_string());
    for e in &existing {
        commands.entity(e).despawn();
    }
    let (title, art) = match (&u.class_key, u.kind.as_str()) {
        (Some(class), _) => ("Class unlocked", crate::icons::Art::Class(class.clone())),
        (None, "party_slot") => ("Party slot unlocked", crate::icons::Art::Item("ui_party".into())),
        (None, "style") => ("A new look", crate::icons::Art::Item("ui_look".into())),
        (None, "delve") => ("A way down opens", crate::icons::Art::Item("ui_stairs".into())),
        (None, _) => ("Unlocked", crate::icons::Art::Item("ui_crown".into())),
    };
    commands
        .spawn((
            UnlockBannerRoot,
            // ⚠️ **THE HAUL AND THE UNLOCK ARRIVE TOGETHER, AND BOTH USED TO SIT DEAD
            // CENTRE.** `glass::scrim()` centres its child, and the extraction tally
            // (`OverlayRoot`) is a scrim too — so killing the elite that unlocks the Hunter
            // and walking home drew the unlock panel straight over the tally, with the two
            // texts interleaved and neither readable. Reported from play.
            //
            // The unlock sits LOW and the tally keeps the middle, so the pair reads top to
            // bottom: what you carried out, then what it earned you. Anchored rather than
            // conditional on the tally being up — a banner whose position depends on what
            // else happens to be on screen is one that jumps, and this one is dismissed with
            // [Space] while the tally is still rolling off behind it.
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                align_items: AlignItems::Center,
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::FlexEnd,
                padding: UiRect::bottom(Val::Percent(8.0)),
                ..default()
            },
            BackgroundColor(glass::SCRIM),
        ))
        .with_children(|root| {
            root.spawn(glass::panel_row(Val::Px(620.0))).with_children(|p| {
                p.spawn(glass::niche(152.0, true)).with_children(|n| art.draw(n, wa.as_deref(), 128.0));
                p.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(8.0), flex_grow: 1.0, flex_basis: Val::Px(0.0), ..default() })
                    .with_children(|col| {
                        col.spawn(glass::text(title, 14.0, glass::DIM));
                        col.spawn(glass::text(headline, 28.0, glass::TITLE));
                        col.spawn(glass::text(u.banner.clone(), 14.0, glass::TEXT));
                        let next = if more > 0 { format!("[Space] next, {more} more") } else { "[Space] on".to_string() };
                        col.spawn(glass::text(next, 14.0, glass::DIM));
                    });
            });
        });
}

/// The locked half of the roster: what this account has yet to earn, and how. A
/// player should see the party they're working toward, not just a shorter list.
pub(crate) fn locked_roster_lines(owned: &[String]) -> Vec<(String, String)> {
    use meld_proto::unlocks::UnlockKind;
    let deep = meld_proto::delves::first_delve_done(owned);
    meld_proto::unlocks::UNLOCKS
        .iter()
        .filter(|u| !owned.iter().any(|o| o == u.key) && !u.is_secret() && u.kind != UnlockKind::Style)
        .filter(|u| u.kind != UnlockKind::Delve || !deep)
        // `how_to_earn`, NOT `trigger_text`: an unlock behind a prerequisite the account
        // does not hold yet has to name it, or the row describes a condition you can meet
        // over and over with nothing to show for it.
        .map(|u| (u.name.to_string(), meld_proto::unlocks::how_to_earn(u, owned)))
        .collect()
}

/// P1-3: a new player cannot tell a good drop from a bad one by "+3" alone.
#[cfg(test)]
mod gear_delta_tests {
    use super::*;

    fn piece(id: &str, slot: &str, atk: i32, spd: i32, worn: Option<usize>) -> GearLine {
        GearLine {
            gear_id: id.into(),
            name: id.into(),
            slot: slot.into(),
            class_key: String::new(),
            insurance: "standard".into(),
            family: String::new(),
            armor_weight: String::new(),
            tier: 1,
            equipped_hero_slot: worn,
            max_durability: 20,
            base_max_durability: 20,
            atk_bonus: atk,
            def_bonus: 0,
            spd_bonus: spd,
            affixes: Vec::new(),
            unique_key: String::new(),
            set_key: String::new(),
            reroll_cost: 0,
        }
    }

    #[test]
    fn a_weapon_is_measured_against_the_one_this_hero_wears() {
        let vault = [piece("blade", "main_hand", 1, 0, Some(0))];
        let new = piece("new", "main_hand", 3, 0, None);
        assert_eq!(gear_delta(&new, 0, None, &vault, &[]), Some(GearDelta::Change(2)));
        // Somebody else's blade is not this hero's.
        assert_eq!(gear_delta(&new, 1, None, &vault, &[]), Some(GearDelta::Free));
        // This dive's loot takes the Vault piece's place.
        let run = [piece("found", "main_hand", 5, 0, Some(0))];
        assert_eq!(gear_delta(&new, 0, None, &vault, &run), Some(GearDelta::Change(-2)));
        assert_eq!(gear_delta(&run[0], 0, None, &vault, &run), None, "it is what they wear");
    }

    /// Every hero starts in a full stored set, so a page that shows the stored piece first
    /// never shows anything found on a dive.
    #[test]
    fn a_found_piece_is_what_a_hero_wears_and_the_stored_one_is_set_aside() {
        let names = |slot, vault: &[GearLine], run: &[GearLine]| -> Vec<String> {
            wearing(slot, 0, None, vault, run).iter().map(|g| g.name.clone()).collect()
        };
        let vault = [piece("novice", "main_hand", 1, 0, Some(0)), piece("shield", "off_hand", 0, 0, Some(0))];
        assert_eq!(names("main_hand", &vault, &[]), ["novice"]);
        let mut found = [piece("found", "main_hand", 5, 0, Some(0))];
        assert_eq!(names("main_hand", &vault, &found), ["found"]);
        assert_eq!(names("off_hand", &vault, &found), ["shield"]);
        assert!(wearing("off_hand", 0, Some("resonant"), &vault, &[]).is_empty(), "a staff takes both hands");
        assert_eq!(found_in_the_way(&vault[0], 0, None, &vault, &found), ["found"], "going back to it puts the found one down");
        found[0].family = "staff".into();
        assert!(names("off_hand", &vault, &found).is_empty(), "both hands are on the staff");
        assert_eq!(found_in_the_way(&vault[1], 0, None, &vault, &found), ["found"]);
    }

    #[test]
    fn both_accessories_show_and_a_found_one_takes_the_weaker_ones_place() {
        let vault = [piece("charm", "accessory", 0, 1, Some(0)), piece("band", "accessory", 0, 3, Some(0))];
        let worn = |run: &[GearLine]| -> Vec<String> {
            wearing("accessory", 0, None, &vault, run).iter().map(|g| g.name.clone()).collect()
        };
        assert_eq!(worn(&[]), ["band", "charm"]);
        assert_eq!(worn(&[piece("loop", "accessory", 0, 2, Some(0))]), ["loop", "band"]);
    }

    #[test]
    fn a_second_accessory_replaces_nothing_and_a_third_replaces_the_weaker() {
        let one = [piece("charm", "accessory", 0, 1, Some(0))];
        let ring = piece("ring", "accessory", 0, 2, None);
        assert_eq!(gear_delta(&ring, 0, None, &one, &[]), Some(GearDelta::Free));
        let two = [one[0].clone(), piece("band", "accessory", 0, 3, Some(0))];
        assert_eq!(gear_delta(&ring, 0, None, &two, &[]), Some(GearDelta::Change(1)));
        // One found and one banked fill both slots; the weaker of the pair makes room.
        let found = [piece("loop", "accessory", 0, 4, Some(0))];
        assert_eq!(gear_delta(&ring, 0, None, &one, &found), Some(GearDelta::Change(1)));
    }
}

/// GR-2: the report card has to carry the COST as well as the haul. A fight that took a
/// hero down bills that hero's kit, and the card is the only place the player is standing
/// when it happens — the Vault is a dive away.
#[cfg(test)]
mod report_cost_tests {
    use super::*;

    pub(super) fn card_lines(report: LootReport) -> Vec<String> {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin));
        app.init_state::<Screen>();
        app.insert_resource(report);
        app.init_resource::<ButtonInput<KeyCode>>();
        // The card hands the walk out of the battle screen to the stat screens now, so
        // it reads their queue.
        app.init_resource::<LevelUpQueue>();
        app.init_resource::<RunGearData>();
        app.init_resource::<InventoryData>();
        app.init_resource::<PartyRoster>();
        app.add_systems(Update, render_loot_report);
        app.update();
        let mut q = app.world_mut().query::<&Text>();
        q.iter(app.world()).map(|t| t.0.clone()).collect()
    }

    #[test]
    fn a_fight_that_cost_you_a_hero_says_so_on_the_card() {
        let lines = card_lines(LootReport {
            active: true,
            xp_base: 0,
            xp_bonuses: Vec::new(),
            title: "VICTORY".to_string(),
            xp: Some(120),
            chits: 4,
            items: vec![],
            gear: vec![],
            worn: vec![("Kestrel".to_string(), 30, Vec::new())],
            elapsed: 0.0,
            gate_return: false,
            boss: false,
            floor: None,
        });
        assert!(
            lines.iter().any(|l| l.contains("Kestrel") && l.contains("30") && l.is_ascii()),
            "a victory that cost a hero its kit said nothing about it: {lines:?}"
        );
    }

    /// The card is one long-lived resource, so raising it has to wipe the last one: a
    /// chest opened after a costly fight was inheriting that fight's durability line and
    /// billing the player twice for one death, in a place they could not connect it to.
    #[test]
    fn raising_a_card_never_inherits_the_last_ones_bill() {
        let mut card = LootReport {
            active: true,
            xp_base: 0,
            xp_bonuses: Vec::new(),
            title: "VICTORY".to_string(),
            xp: Some(120),
            chits: 9,
            items: vec![],
            gear: vec![],
            worn: vec![("Kestrel".to_string(), 30, Vec::new())],
            elapsed: 4.0,
            gate_return: true,
            boss: false,
            floor: None,
        };
        card.raise("TREASURE!", None, 12, vec![], vec![]);
        assert!(card.worn.is_empty(), "the chest inherited the last fight's bill");
        assert_eq!(card.elapsed, 0.0, "the new card started part-way through its life");
        assert!(!card.gate_return, "a chest must not gate the walk back to the overworld");
    }

    /// And stays quiet when nothing fell — a warning line on every clean win is a warning
    /// line the player stops reading.
    #[test]
    fn a_clean_win_carries_no_warning() {
        let lines = card_lines(LootReport {
            active: true,
            xp_base: 0,
            xp_bonuses: Vec::new(),
            title: "VICTORY".to_string(),
            xp: Some(120),
            chits: 4,
            items: vec![],
            gear: vec![],
            worn: vec![],
            elapsed: 0.0,
            gate_return: false,
            boss: false,
            floor: None,
        });
        assert!(
            !lines.iter().any(|l| l.contains("kit worn")),
            "a fight nobody fell in reported a bill: {lines:?}"
        );
    }
}

/// **A FIGHT FINISHES ON ITS OWN SCREEN.** The tally already drew over the arena; the
/// stat screens it earned did not — they were registered on Overworld/City/Ended and
/// explicitly despawned on the way INTO a fight, so a victory read `tally → the world →
/// LEVEL UP! over a world you are already walking around in`. The gate is handed from
/// one card to the other, and these hold the hand-off from both ends.
#[cfg(test)]
mod the_fight_finishes_on_its_own_screen {
    use super::*;

    fn hero(name: &str) -> meld_client::net::HeroLevelUpLine {
        meld_client::net::HeroLevelUpLine {
            name: name.to_string(),
            class_key: "explorer".to_string(),
            level_before: 3,
            level: 4,
            max_hp: (40, 46),
            str_: (10, 11),
            mnd: (8, 8),
            dex: (9, 10),
            wll: (7, 8),
        }
    }

    fn victory(gate: bool) -> LootReport {
        LootReport {
            active: true,
            xp_base: 0,
            xp_bonuses: Vec::new(),
            title: "VICTORY".to_string(),
            xp: Some(120),
            chits: 4,
            items: vec![],
            gear: vec![],
            worn: vec![],
            // Already past its life, so the first frame dismisses it.
            elapsed: LOOT_REPORT_DURATION + 1.0,
            gate_return: gate,
            boss: false,
            floor: None,
        }
    }

    /// The tally, already put away.
    fn read() -> LootReport {
        LootReport { active: false, ..victory(false) }
    }

    /// An app sitting in `Screen::Battle` with both cards' state loaded. The caller adds
    /// whichever of the two systems it is asserting about — they are deliberately run
    /// apart, because each end of the hand-off has to hold on its own.
    fn arena(report: LootReport, lu: LevelUpQueue) -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin));
        app.init_state::<Screen>();
        app.insert_state(Screen::Battle);
        app.insert_resource(report);
        app.insert_resource(lu);
        app.init_resource::<ButtonInput<KeyCode>>();
        app.init_resource::<RunGearData>();
        app.init_resource::<InventoryData>();
        app.init_resource::<PartyRoster>();
        app
    }

    fn found(id: &str, name: &str, atk: i32) -> GearLine {
        GearLine { gear_id: id.into(), name: name.into(), slot: "main_hand".into(), atk_bonus: atk, max_durability: 100, ..default() }
    }

    fn with_drops(names: &[&str], run: Vec<GearLine>) -> App {
        let gear = names.iter().map(|n| (n.to_string(), Insurance::Standard)).collect();
        let mut app = arena(LootReport { elapsed: 0.0, gear, ..victory(true) }, LevelUpQueue::default());
        let hero = |name: &str| meld_client::net::HeroLine { name: name.into(), class_key: "explorer".into(), ..default() };
        app.world_mut().resource_mut::<PartyRoster>().heroes = vec![hero("Ada"), hero("Bram")];
        app.world_mut().resource_mut::<InventoryData>().loaded = true;
        app.world_mut().resource_mut::<RunGearData>().gear = run;
        app.add_systems(Update, (equip_now, render_loot_report).chain());
        app.update();
        app
    }

    fn offers(app: &mut App) -> Vec<Offer> {
        app.world_mut().query::<&Offer>().iter(app.world()).cloned().collect()
    }

    #[test]
    fn a_fight_s_drop_can_be_put_on_from_the_card() {
        let mut app = with_drops(&["Blade"], vec![found("g1", "Blade", 3)]);
        assert_eq!(offers(&mut app), [Offer { gear_id: "g1".into(), hero_slot: 0, better: true }]);
        let button = app.world_mut().query_filtered::<Entity, With<Offer>>().single(app.world()).unwrap();
        app.update();
        assert!(app.world().get_entity(button).is_ok(), "a button redrawn every frame is never pressed");
        app.world_mut().resource_mut::<LootReport>().elapsed = LOOT_REPORT_DURATION + 1.0;
        app.update();
        assert!(app.world().resource::<LootReport>().active, "it waits for an answer");
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::KeyE);
        app.update();
        app.world_mut().resource_mut::<RunGearData>().gear[0].equipped_hero_slot = Some(0);
        app.update();
        assert!(offers(&mut app).is_empty());
        assert!(said(&mut app).iter().any(|l| l == "Ada is wearing it"));
        app.world_mut().resource_mut::<LootReport>().elapsed = LOOT_REPORT_DURATION + 1.0;
        app.update();
        assert!(!app.world().resource::<LootReport>().active);
    }

    #[test]
    fn a_floor_beaten_shows_its_grade_what_it_was_for_and_something_silly() {
        let sheet = meld_proto::realtime::run::FloorBeaten {
            floor: 3,
            grade: "B".into(),
            points: 61,
            xp: 240,
            dealt: 1520,
            taken: 310,
            secs: 245,
            packs: 20,
            beaten: 9,
            falls: 1,
            traps_sprung: 2,
            traps_disarmed: 4,
            close: false,
            quick: false,
            clean: false,
        };
        let floor = Some(FloorCard::of(&sheet, "Down is the new up."));
        let lines = report_cost_tests::card_lines(LootReport { floor, xp: Some(240), elapsed: 0.0, ..victory(false) });
        for want in ["B", "Down is the new up.", "9 of 20", "1520", "310", "4:05", "Traps set off", "Traps disarmed", "+240 XP"] {
            assert!(lines.iter().any(|l| l == want), "{want} is not on {lines:?}");
        }
    }

    #[test]
    fn two_drops_of_one_name_are_two_offers() {
        let mut app = with_drops(&["Blade", "Blade"], vec![found("g1", "Blade", 3), found("g2", "Blade", 3)]);
        let mut ids: Vec<String> = offers(&mut app).into_iter().map(|o| o.gear_id).collect();
        ids.sort();
        assert_eq!(ids, ["g1", "g2"]);
        assert_eq!(said(&mut app).iter().filter(|l| l.starts_with("[E]")).count(), 1);
    }

    #[test]
    fn nothing_is_offered_for_a_hand_a_big_weapon_has_taken() {
        let mut spear = found("spear", "Spear", 5);
        (spear.family, spear.equipped_hero_slot) = ("spear".into(), Some(0));
        let shield = GearLine { slot: "off_hand".into(), def_bonus: 2, ..found("s", "Shield", 0) };
        let mut app = with_drops(&["Shield"], vec![spear, shield]);
        assert_eq!(offers(&mut app).iter().map(|o| o.hero_slot).collect::<Vec<_>>(), [1]);
    }

    /// The tally times out, somebody levelled — so the walk out is handed on rather than
    /// spent, and we are still in the fight.
    #[test]
    fn the_tally_hands_the_walk_out_to_the_stat_screens() {
        let lu = LevelUpQueue { pending: [hero("Kestrel")].into(), ..default() };
        let mut app = arena(victory(true), lu);
        app.add_systems(Update, render_loot_report);
        app.update();
        assert!(
            app.world().resource::<LevelUpQueue>().gate_return,
            "the tally spent the gate itself and left the level-up to play over the world"
        );
        assert_eq!(
            app.world().resource::<State<Screen>>().get(),
            &Screen::Battle,
            "the tally walked out while a stat screen was still queued"
        );
    }

    /// And with nothing to level it still walks you out itself — the hand-off must not
    /// become a way to get stuck on the battle screen after every ordinary win.
    #[test]
    fn a_win_that_levelled_nobody_walks_you_out_itself() {
        let mut app = arena(victory(true), LevelUpQueue::default());
        app.add_systems(Update, render_loot_report);
        app.update();
        app.update(); // let the queued transition apply
        assert_eq!(
            app.world().resource::<State<Screen>>().get(),
            &Screen::Overworld,
            "an ordinary victory left the player stranded on the battle screen"
        );
    }

    /// The other end: the last stat screen draining is what leaves the arena.
    #[test]
    fn the_last_stat_screen_is_what_walks_you_out() {
        let lu = LevelUpQueue { gate_return: true, ..default() };
        let mut app = arena(read(), lu);
        app.add_systems(Update, level_up_screen);
        app.update();
        app.update();
        assert_eq!(
            app.world().resource::<State<Screen>>().get(),
            &Screen::Overworld,
            "the stat screens took the gate and never spent it"
        );
        assert!(
            !app.world().resource::<LevelUpQueue>().gate_return,
            "the gate was left armed, so the next drained queue would eject the player again"
        );
    }

    #[test]
    fn closing_an_old_card_never_walks_you_out_of_a_new_fight() {
        let queue = || LevelUpQueue { pending: [hero("Kestrel")].into(), ..default() };
        for (tally, handed_on) in [(true, false), (false, true)] {
            let mut app = arena(victory(tally), LevelUpQueue { gate_return: handed_on, ..queue() });
            app.add_systems(Update, (render_loot_report, level_up_screen).chain());
            app.world_mut().resource_scope(|w, mut report: Mut<LootReport>| {
                assert!(a_new_fight_begins(&mut report, &mut w.resource_mut::<LevelUpQueue>()));
            });
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Space);
            for _ in 0..4 {
                app.update();
            }
            assert_eq!(app.world().resource::<State<Screen>>().get(), &Screen::Battle);
        }
    }

    fn said(app: &mut App) -> Vec<String> {
        app.world_mut().query::<&Text>().iter(app.world()).map(|t| t.0.clone()).collect()
    }

    fn a_card(class: &str, before: i32, level: i32) -> App {
        let mut line = hero("Kestrel");
        (line.class_key, line.level_before, line.level) = (class.into(), before, level);
        let mut app = arena(read(), LevelUpQueue { pending: [line].into(), ..default() });
        let numbers = &mut app.world_mut().resource_mut::<PartyRoster>().ability_effects;
        numbers.extend(meld_proto::skills::SKILLS.iter().map(|s| (s.key.to_string(), format!("numbers of {}", s.key))));
        app.add_systems(Update, level_up_screen);
        app.update();
        app
    }

    fn later(app: &mut App, elapsed: f32) -> bool {
        app.world_mut().resource_mut::<LevelUpQueue>().elapsed = elapsed;
        app.update();
        app.world().resource::<LevelUpQueue>().current.is_some()
    }

    #[test]
    fn a_new_ability_is_shown_with_what_it_does() {
        for s in meld_proto::skills::SKILLS.iter().filter(|s| s.unlock > 1) {
            let mut app = a_card(s.class, s.unlock - 1, s.unlock);
            let words = said(&mut app);
            let number = format!("Numbers of {}", s.key);
            for want in [s.name, s.description, number.as_str()] {
                assert!(!want.is_empty() && words.iter().any(|w| w == want), "{}: no {want:?} in {words:?}", s.key);
            }
            let old = s.upgrades.and_then(meld_proto::skills::skill).map(|o| format!("replaces {}", o.name));
            assert!(old.is_none_or(|o| words.contains(&o)), "{} never says what it replaces", s.key);
        }
    }

    #[test]
    fn several_levels_at_once_show_every_ability_on_the_way() {
        let words = said(&mut a_card("explorer", 4, 20));
        for name in ["New abilities", "Field Dressing", "Misdirection", "Stable Ground"] {
            assert!(words.iter().any(|w| w == name), "no {name:?} in {words:?}");
        }
    }

    #[test]
    fn a_card_that_teaches_waits_to_be_read_and_any_other_moves_on() {
        let mut app = a_card("explorer", 4, 5);
        assert!(later(&mut app, 600.0), "it left before anybody read it");
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Space);
        assert!(later(&mut app, 0.0), "the first press only finishes the reveal");
        app.update();
        assert!(app.world().resource::<LevelUpQueue>().current.is_none(), "the second did not close it");

        let mut plain = a_card("explorer", 5, 6);
        assert!(!said(&mut plain).iter().any(|w| w.starts_with("New abilit")));
        assert!(!later(&mut plain, 600.0), "a card with nothing new to read stayed up");

        let mut demo = a_card("explorer", 4, 5);
        demo.insert_resource(Autoplay(true));
        assert!(!later(&mut demo, 600.0), "a demo stopped at a card nobody will press");
    }

    /// A level-up reached outside a fight — an XP mote on the road — must not teleport
    /// anyone: only a gate handed over by a tally moves the screen.
    #[test]
    fn a_stat_screen_waits_for_the_tally_in_front_of_it() {
        let up = LootReport { elapsed: 0.0, ..victory(true) };
        let mut app = arena(up, LevelUpQueue { pending: [hero("Kestrel")].into(), ..default() });
        app.add_systems(Update, level_up_screen);
        app.update();
        assert!(app.world().resource::<LevelUpQueue>().current.is_none(), "it played out behind the tally");
        app.world_mut().resource_mut::<LootReport>().active = false;
        app.update();
        assert!(app.world().resource::<LevelUpQueue>().current.is_some());
    }

    #[test]
    fn a_stat_screen_nobody_gated_moves_nothing() {
        let mut app = arena(read(), LevelUpQueue::default());
        app.add_systems(Update, level_up_screen);
        app.update();
        app.update();
        assert_eq!(
            app.world().resource::<State<Screen>>().get(),
            &Screen::Battle,
            "an ungated stat screen changed the screen out from under the player"
        );
    }

    /// ⚠️ **AND THE COMMAND MENU CAME BACK BETWEEN THE TWO CARDS.** It is hidden while
    /// the tally is up (`rebuild_command_menu`'s `show`) — and the tally now goes DOWN
    /// before the stat screens play, so Attack/Flee reappeared under them, clickable. The
    /// stat screen's own footer reads `[Space] next hero`, and Space is what
    /// `menu_keyboard` takes as ATTACK: mashing through the scroll would have queued an
    /// order per hero into a fight that was already over. Both now ask one predicate.
    #[test]
    fn nothing_is_commandable_behind_a_results_card() {
        let quiet = read();
        assert!(
            crate::battle::results_showing(
                &quiet,
                &LevelUpQueue { pending: [hero("Kestrel")].into(), ..default() }
            ),
            "the command menu was live under the stat screen"
        );
        assert!(
            crate::battle::results_showing(&victory(true), &LevelUpQueue::default()),
            "the tally stopped hiding the menu"
        );
        assert!(
            !crate::battle::results_showing(&quiet, &LevelUpQueue::default()),
            "a fight with no card up refused to take orders"
        );
    }

    /// ⚠️ Drawing it on the battle screen put it among the arena's OTHER UI roots, and
    /// Bevy orders separate roots arbitrarily — measured by rendering it, the enemy
    /// nameplates and their HP bars came out straight through the middle of the stat
    /// block. So the card needs an explicit `GlobalZIndex`, and it has to stay under the
    /// tally's (100). Nothing else in the client would notice if this went away.
    #[test]
    fn the_stat_screen_is_not_drawn_through_by_the_arena() {
        let mut app = arena(read(), LevelUpQueue { pending: [hero("Kestrel")].into(), ..default() });
        app.add_systems(Update, level_up_screen);
        app.update();
        let mut q = app.world_mut().query::<(&LevelUpRoot, &GlobalZIndex)>();
        let z = q.iter(app.world()).map(|(_, z)| z.0).next().expect("no level-up root");
        assert!(z > 0, "the stat block sits among the battle HUD's roots with no order");
        assert!(z < 100, "the stat block would cover the tally, which is drawn at 100");
    }

    /// And the card actually DRAWS in a fight, which is the half a gate hand-off cannot
    /// prove: the run condition is what was wrong, and it is what this asserts.
    #[test]
    fn the_stat_screen_draws_on_the_battle_screen() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin));
        app.insert_resource(read());
        app.init_state::<Screen>();
        app.insert_state(Screen::Battle);
        app.init_resource::<ButtonInput<KeyCode>>();
        app.init_resource::<crate::UnlocksRes>();
        app.insert_resource(LevelUpQueue { pending: [hero("Kestrel")].into(), ..default() });
        app.add_plugins(crate::announce_plugin);
        app.update();
        let mut q = app.world_mut().query::<&Text>();
        let lines: Vec<String> = q.iter(app.world()).map(|t| t.0.clone()).collect();
        assert!(
            lines.iter().any(|l| l.contains("Kestrel")),
            "the level-up earned by a fight did not draw on the fight's own screen: {lines:?}"
        );
    }
}
