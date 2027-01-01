//! The main menu: **three columns that cascade left**, in the manner of the Dragon
//! Quest remakes.
//!
//! Column one is the nav — *Items, Materials, Party, Map, Guide*. Choosing one opens column
//! two to its right; from the Party column, a hero's *Equipment* or *Abilities*
//! button opens column three. The nav never disappears, so a player can always see
//! where they are and step back out one column at a time.
//!
//! Each column is a flat list with exactly one job, which is what lets the deep
//! content — a hero's gear, a hero's abilities — have a whole panel to itself
//! instead of being crammed under a shared header.
//!
//! **Nothing here shows how to unlock anything.** No locked ability rows, no
//! "reach level N", no trigger hints — finding out is the game. Only what a hero
//! actually has is listed. The **Look** page is the one exception: a look is a trophy with no
//! power in it, so it says what there is to win (`wardrobe`).

use bevy::ui_widgets::Button;
use bevy::ui::Pressed;
use meld_client::glass;

use crate::icons::Art;

use super::*;

/// Which nav row is open (column two's content).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum MenuSection {
    Items,
    Equipment,
    Materials,
    Party,
    Tactics,
    Map,
    Quests,
    Guide,
    Look,
    Sound,
}

impl MenuSection {
    /// The rows of the nav.
    pub(crate) const ALL: [MenuSection; 8] = [
        MenuSection::Items,
        MenuSection::Party,
        MenuSection::Tactics,
        MenuSection::Map,
        MenuSection::Quests,
        MenuSection::Guide,
        MenuSection::Look,
        MenuSection::Sound,
    ];

    /// The Party Inventory's own tabs: everything the party holds, on one screen.
    pub(crate) const TABS: [MenuSection; 3] =
        [MenuSection::Items, MenuSection::Equipment, MenuSection::Materials];

    /// The nav row this belongs under.
    pub(crate) fn nav(self) -> MenuSection {
        if Self::TABS.contains(&self) { MenuSection::Items } else { self }
    }

    fn tab_label(self) -> &'static str {
        if self == MenuSection::Items { "Items" } else { self.label() }
    }

    fn mark(self) -> &'static str {
        match self {
            MenuSection::Items | MenuSection::Equipment | MenuSection::Materials => "ui_bag",
            MenuSection::Party => "ui_party",
            MenuSection::Tactics => "sword",
            MenuSection::Map => "ui_map",
            MenuSection::Quests => "ui_skull",
            MenuSection::Guide => "ui_guide",
            MenuSection::Look => "ui_look",
            MenuSection::Sound => "ui_sound",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            MenuSection::Items => "Inventory",
            MenuSection::Equipment => "Equipment",
            MenuSection::Materials => "Materials",
            MenuSection::Party => "Party",
            MenuSection::Tactics => "Tactics",
            MenuSection::Map => "Map",
            MenuSection::Quests => "Quests",
            MenuSection::Guide => "Guide",
            MenuSection::Look => "Look",
            MenuSection::Sound => "Sound",
        }
    }

    /// The account unlock this section waits on, or `None` for the ones everyone has.
    ///
    /// **Quests** is the Den's board, so it appears with the Hunter (CL-1) rather than
    /// sitting there greyed out — nothing in this menu advertises what you have not
    /// earned, which is the rule the whole panel is built on.
    pub(crate) fn requires(self) -> Option<&'static str> {
        match self {
            MenuSection::Quests => Some("class_hunter"),
            _ => None,
        }
    }
}

/// Where the menu was opened, which decides what there is to look at in it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Place {
    Town,
    World,
    Delve,
}

impl Place {
    pub(crate) fn of(screen: &Screen, dungeon: &crate::world_render::DungeonSceneRes) -> Self {
        match screen {
            Screen::City => Place::Town,
            _ if dungeon.active && dungeon.delve => Place::Delve,
            _ => Place::World,
        }
    }
}

/// The nav rows this account can actually see, in order.
pub(crate) fn visible_sections(owned: &[String], place: Place) -> Vec<MenuSection> {
    MenuSection::ALL
        .iter()
        .copied()
        // Town has no map to be on and nothing to raise on it.
        .filter(|s| *s != MenuSection::Map || place != Place::Town)
        .filter(|s| match s.requires() {
            Some(key) => owned.iter().any(|k| k == key),
            None => true,
        })
        .collect()
}

/// The controls, as `(heading, rows)`. This is where they live now: a permanent
/// on-screen control list is noise a player stops reading on the second dive, but it
/// still has to be findable somewhere that is not the README.
const GUIDE: [(&str, &[(&str, &str)]); 3] = [
    (
        "Moving",
        &[
            ("WASD / arrows", "walk"),
            ("drag", "thumbstick"),
            ("tap the ground", "go there"),
        ],
    ),
    (
        "Acting",
        &[
            ("[E] / Interact", "gather, open, descend, extract, join a fight"),
            ("[E] again", "stop channelling"),
            ("[V]", "WATCH a fight nearby without joining it"),
            ("[H]", "the most hurt hero drinks a Bloom Salve"),
            ("[N]", "ask the bench in reach for its boon"),
            ("[C] / [I] / tap yourself", "this menu"),
            ("[P]", "show the party behind you"),
            ("[G]", "in town, your heroes' gear. In a fight, their tactics"),
            ("[T]", "in a fight, auto-battle on or off"),
        ],
    ),
    (
        "In this menu",
        &[
            ("up / down", "move"),
            ("right / Enter", "open"),
            ("[Tab]", "next tab of the inventory"),
            ("left", "back"),
            ("Esc", "close"),
            ("[A]", "the focused hero's abilities"),
            ("[R]", "rename the focused hero"),
        ],
    ),
];

/// Which per-hero pane column three is showing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum MenuPane {
    Equipment,
    Abilities,
    /// "Who drinks it?" — the hero picker the Items column opens once a potion is
    /// chosen. The only third column that hangs off something other than a hero.
    UseOn,
}

/// The cascade's state. Column two always shows `section`, so no window is ever half empty;
/// `in_nav` says the keys are still walking column one. `pane` opens column three for hero
/// `member`, and `cursor` walks the deepest column the keys are in.
#[derive(Resource)]
pub(crate) struct MainMenu {
    pub(crate) section: Option<MenuSection>,
    pub(crate) in_nav: bool,
    pub(crate) member: usize,
    pub(crate) pane: Option<MenuPane>,
    pub(crate) cursor: usize,
    /// Which potion the [`MenuPane::UseOn`] picker is about to spend.
    pub(crate) item_kind: Option<String>,
}

impl Default for MainMenu {
    fn default() -> Self {
        Self { section: Some(MenuSection::Items), in_nav: true, member: 0, pane: None, cursor: 0, item_kind: None }
    }
}

impl MainMenu {
    /// How deep the cascade is open — which column the cursor and Back apply to.
    pub(crate) fn depth(&self) -> u8 {
        match self.pane {
            Some(_) => 2,
            None if self.in_nav || self.section.is_none() => 0,
            None => 1,
        }
    }

    /// Keep to a page this place has: the map of a dive is not there to show in town.
    fn settle(&mut self, sections: &[MenuSection]) {
        if !self.section.is_some_and(|s| sections.contains(&s.nav())) {
            self.open_tab(MenuSection::Items);
            self.in_nav = true;
        }
    }

    pub(crate) fn open_tab(&mut self, tab: MenuSection) {
        self.section = Some(tab);
        self.in_nav = false;
        self.pane = None;
        self.item_kind = None;
        self.cursor = 0;
    }

    /// Step back one column. Returns false from column one, which has nothing behind it.
    pub(crate) fn back(&mut self) -> bool {
        self.cursor = 0;
        if self.pane.is_some() {
            self.pane = None;
            self.item_kind = None;
            true
        } else {
            !std::mem::replace(&mut self.in_nav, true)
        }
    }
}

/// A nav row in column one.
#[derive(Component)]
pub(crate) struct NavButton(pub(crate) MenuSection);

/// A tab across the top of the Party Inventory.
#[derive(Component)]
pub(crate) struct InventoryTabButton(pub(crate) MenuSection);

/// The Map column's "Return to town" row — spends a Town Portal item.
#[derive(Component)]
pub(crate) struct ReturnToTownButton;

/// Tapping this raises a field station of `kind` where you stand (MS-1).
#[derive(Component)]
pub(crate) struct BuildStationButton {
    pub kind: &'static str,
}

/// A "raise a structure" row in the Map column — one component for every function,
/// because there is one primitive (CANON D21/§W3).
#[derive(Component, Clone, Copy)]
pub(crate) struct BuildStructureButton {
    pub function: &'static str,
}

/// A potion row in the Items column — clicking it opens the hero picker.
#[derive(Component)]
pub(crate) struct UseItemButton {
    pub(crate) item_kind: String,
}

/// A hero row in the [`MenuPane::UseOn`] picker: the one who drinks it.
#[derive(Component)]
pub(crate) struct UseOnHeroButton {
    pub(crate) slot: usize,
}

/// Hand the staged item to this hero's pouch, so they can reach it in a fight.
#[derive(Component)]
pub(crate) struct GiveToHeroButton {
    pub(crate) slot: usize,
}

/// Put one of a hero's pouch items back into the Party Inventory.
#[derive(Component)]
pub(crate) struct TakeBackButton {
    pub(crate) slot: usize,
    pub(crate) item_kind: String,
}

/// The potions sitting in the PARTY INVENTORY (not in anyone's pouch).
///
/// The battle screen's [`held_potions`] is the pouch-side twin of this: the two lists
/// are disjoint on purpose, because an item is in exactly one container and which one
/// decides whether a hero can reach it mid-fight.
pub(crate) fn inventory_potions(backpack: &RunBackpack) -> Vec<(String, i32)> {
    backpack
        .items
        .iter()
        .filter(|(kind, qty)| *qty > 0 && meld_proto::consumables::is_consumable(kind))
        .cloned()
        .collect()
}

/// What the Vault holds that a hero could drink or throw on the next dive.
fn vault_potions(inv: &InventoryData) -> Vec<(String, i32)> {
    inv.materials.iter().filter(|(kind, _)| meld_proto::consumables::is_consumable(kind)).cloned().collect()
}

/// The piles on this page that a press packs for the next dive.
fn packable(section: Option<MenuSection>, inv: &InventoryData, place: Place) -> Vec<(String, i32)> {
    match section {
        Some(MenuSection::Materials) => inv.materials.clone(),
        Some(MenuSection::Items) if place == Place::Town => vault_potions(inv),
        _ => Vec::new(),
    }
}

/// Whether a potion does anything OUTSIDE a fight. Barrier/Regen/Evasion/Adrenaline
/// are combat state that would be gone by the next encounter, so the server refuses
/// them out here (`run.use_item`). It gates the **DRINK NOW** rows only — every potion
/// can still be GIVEN to a hero, since a fight-only potion is exactly the kind that
/// needs to be in a pouch. Kept in step with the server's own match.
fn usable_in_field(item_kind: &str) -> bool {
    use meld_proto::consumables::ConsumableEffect as E;
    matches!(
        meld_proto::consumables::consumable(item_kind).map(|c| c.effect),
        Some(E::Heal | E::FullHeal | E::Revive | E::Experience)
    )
}

/// Tapping this asks the SERVER to dress this hero from the spare gear (GR-5).
#[derive(Component, Clone, Copy)]
pub(crate) struct EquipBestButton {
    pub member: usize,
}

/// An Equipment/Abilities button under a hero in the Party column.
#[derive(Component)]
pub(crate) struct PaneButton {
    pub(crate) member: usize,
    pub(crate) pane: MenuPane,
}

/// Marker for the cascade's root, so it can be torn down as one.
#[derive(Component)]
pub(crate) struct MainMenuRoot;

/// What column two is a list of, so a redraw of the same list stays where it was scrolled to.
#[derive(Component, Clone, Copy, PartialEq)]
pub(crate) struct MainList(MenuSection, Option<&'static str>);

/// Column one, which has room under the nav rows for the guided dive's instruction.
#[derive(Component)]
pub(crate) struct MenuNavColumn;

/// Above the HUD and the guided dive's coaching, below the cards that want an answer.
const MENU_Z: i32 = 500;

/// Shut the menu on leaving the overworld. Nothing that draws or closes it runs on the
/// battle screen, so a menu left open when a creature arrived stayed over the fight with
/// no way out.
pub(crate) fn close_menu(
    mut commands: Commands,
    mut overlay: ResMut<Overlay>,
    mut picker: ResMut<EquipPicker>,
    mut rename: ResMut<HeroRename>,
    roots: Query<Entity, With<MainMenuRoot>>,
) {
    overlay.kind = None;
    picker.category = None;
    // A rename left open swallows every menu key once the menu is gone.
    rename.slot = None;
    rename.buffer.clear();
    for e in &roots {
        commands.entity(e).despawn();
    }
}

/// The hero rows column two's Party pane shows: the live run's roster when there is
/// one, else the account's saved names (browsing from town between dives).
pub(crate) fn party_lines(roster: &PartyRoster, names: &AccountHeroNames) -> Vec<meld_client::net::HeroLine> {
    if !roster.heroes.is_empty() {
        return roster.heroes.clone();
    }
    let class = |i: usize| names.classes.get(i).cloned().unwrap_or_default();
    names.names.iter().enumerate().map(|(i, n)| hero_in_town(n.clone(), class(i), false)).collect()
}

/// A hero between dives. No run, so no stats and no level but the one every dive starts at.
pub(crate) fn hero_in_town(name: String, class_key: String, back_row: bool) -> meld_client::net::HeroLine {
    meld_client::net::HeroLine {
        afflictions: Vec::new(),
        name,
        class_key,
        level: 1,
        str_: 0,
        mnd: 0,
        dex: 0,
        wll: 0,
        max_hp: 0,
        hp: 0,
        xp: 0,
        xp_to_next: 0,
        back_row,
    }
}

/// In town the party is the one picked at the Drill Yard, not the one the last dive took, and
/// the account hears of each class as it is picked: gear is worn against the saved one.
pub(crate) fn keep_town_party(
    net: NonSend<NetRes>,
    session: Res<Session>,
    unlocks: Res<UnlocksRes>,
    time: Res<Time>,
    mut names: ResMut<AccountHeroNames>,
    mut roster: ResMut<PartyRoster>,
    mut ask_again: Local<f32>,
) {
    if !names.loaded {
        *ask_again -= time.delta_secs();
        if *ask_again <= 0.0 {
            *ask_again = 2.0;
            net.0.fetch_hero_names();
        }
    }
    if !names.loaded || !unlocks.loaded {
        return;
    }
    // Nobody has to have picked a party to look at the one they would take.
    let picked = session.party_chosen && !session.party_from_flags;
    let party = &session.party[..session.party.len().min(unlocks.party_slots.max(1) as usize)];
    for (slot, class) in party.iter().enumerate() {
        if picked && names.classes.get(slot) != Some(class) {
            net.0.choose_class(slot, class);
            if names.classes.len() <= slot {
                names.classes.resize(slot + 1, String::new());
            }
            names.classes[slot] = class.clone();
        }
    }
    if let Some(heroes) = town_party(party, &names.names, &roster.heroes) {
        roster.heroes = heroes;
    }
}

/// The party as it stands in town, or `None` where `now` already is it.
fn town_party(
    party: &[String],
    names: &[String],
    now: &[meld_client::net::HeroLine],
) -> Option<Vec<meld_client::net::HeroLine>> {
    let name = |i: usize| {
        names.get(i).filter(|n| !n.is_empty()).cloned().unwrap_or_else(|| format!("Hero {}", i + 1))
    };
    let same = now.len() == party.len()
        && now.iter().enumerate().all(|(i, h)| h.max_hp == 0 && h.class_key == party[i] && h.name == name(i));
    (!same).then(|| {
        let row = |i: usize| now.get(i).is_some_and(|h| h.back_row && h.class_key == party[i]);
        party.iter().enumerate().map(|(i, c)| hero_in_town(name(i), c.clone(), row(i))).collect()
    })
}

/// Open the menu on one hero's equipment.
pub(crate) fn open_gear(member: usize, overlay: &mut Overlay, menu: &mut MainMenu, picker: &mut EquipPicker, sel: &mut EquipSelection) {
    overlay.kind = Some(OverlayKind::Inventory);
    menu.open_tab(MenuSection::Party);
    menu.member = member;
    menu.pane = Some(MenuPane::Equipment);
    sel.hero_slot = member;
    picker.category = None;
}

/// `Explorer - Pioneer`: the class, plus the rank the hero holds in its order. The
/// rank gates nothing; it is there because a career reads better than a number.
fn class_and_rank(class_key: &str, level: i32) -> String {
    let class = class_display(class_key);
    match meld_proto::skills::rank_title(class_key, level) {
        Some(rank) => format!("{class} - {rank}"),
        None => class,
    }
}

/// The Quests column: the Den's standing contracts, then everything already settled.
///
/// Reading only. A contract is paid at the Bounty Board in town, so a finished one says so
/// rather than offering a button that would hand you power in the middle of a run.
fn quest_column(
    col: &mut ChildSpawnerCommands,
    hunts: &HuntBoardData,
    bounties: &BountyData,
    place: Place,
    wa: Option<&WorldAssets>,
) {
    use crate::counter_panel::{heading, pays};
    let taken: Vec<_> = hunts.hunts.iter().filter(|h| h.accepted && !h.claimed).collect();
    heading(col, "Hunts", None, wa);
    if taken.is_empty() {
        col.spawn(glass::text("None taken. The Bounty Board in town has them.", 14.0, glass::DIM));
    }
    for h in taken {
        col.spawn(glass::paper(Val::Percent(100.0))).with_children(|slip| {
            slip.spawn(Node { column_gap: Val::Px(14.0), align_items: AlignItems::Center, ..default() }).with_children(|row| {
                crate::city::quarry(&h.key).draw(row, wa, 64.0);
                row.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(4.0), flex_grow: 1.0, flex_basis: Val::Px(0.0), ..default() }).with_children(|t| {
                    t.spawn(glass::text(h.name.clone(), 18.0, glass::INK));
                    t.spawn(glass::text(h.objective.clone(), 14.0, glass::INK_DIM));
                });
                let (word, ink) = if h.claimable {
                    ("Claim it at the board".to_string(), glass::INK_GOOD)
                } else {
                    (format!("{}/{}", h.progress, h.target), glass::INK)
                };
                row.spawn(glass::text(word, 18.0, ink));
                pays(row, &crate::city::paid_in(h.reward_chits, &h.reward_material, h.reward_material_qty, h.reward_gear), glass::INK, wa);
            });
        });
    }
    // The Den's marks stand in the open world.
    if place == Place::Delve || !bounties.loaded || bounties.rank == 0 {
        return;
    }
    let crown = Art::Item("ui_crown".into());
    heading(col, &format!("Rank {} {}", bounties.rank, bounties.rank_title), Some(&crown), wa);
    if !bounties.notice.is_empty() {
        col.spawn(glass::text(bounties.notice.clone(), 14.0, glass::DIM));
    } else if bounties.active.is_empty() {
        col.spawn(glass::text("Nothing posted for you.", 14.0, glass::DIM));
    }
    for b in &bounties.active {
        let done = b.state == "completed";
        col.spawn(glass::paper(Val::Percent(100.0))).with_children(|slip| {
            slip.spawn(Node { column_gap: Val::Px(14.0), align_items: AlignItems::Center, ..default() }).with_children(|row| {
                Art::Boss(b.boss_kind.clone()).draw(row, wa, 84.0);
                row.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(4.0), flex_grow: 1.0, flex_basis: Val::Px(0.0), ..default() }).with_children(|t| {
                    t.spawn(glass::text(b.mark_name.clone(), 18.0, glass::INK));
                    t.spawn(glass::text(b.where_to_look.clone(), 14.0, glass::INK_DIM));
                    let (state, ink) = if done {
                        ("Felled. Claim it at the board.".to_string(), glass::INK_GOOD)
                    } else {
                        (format!("{}x as strong    {}", format_power(b.power), remaining(b.expires_in_secs)), glass::INK_DIM)
                    };
                    t.spawn(glass::text(state, 14.0, ink));
                });
                row.spawn(Node { flex_direction: FlexDirection::Column, ..default() }).with_children(|p| {
                    pays(p, &crate::city::paid_in(b.reward_chits, &b.reward_material, b.reward_material_qty, b.reward_gear), glass::INK, wa);
                });
            });
        });
    }
    if !bounties.history.is_empty() {
        heading(col, "Settled", None, wa);
    }
    for b in bounties.history.iter().take(12) {
        let tail = if b.state == "claimed" { "paid" } else { "withdrawn" };
        col.spawn(glass::text(format!("{}, {tail}", b.mark_name), 14.0, glass::DIM));
    }
}

/// A power multiplier as a player reads it: one decimal, and no trailing `.0`.
fn format_power(power: f64) -> String {
    let s = format!("{power:.1}");
    s.trim_end_matches(".0").to_string()
}

/// How long a contract has left, in the coarsest unit that is still true.
fn remaining(secs: i64) -> String {
    if secs <= 0 {
        return "withdrawn".to_string();
    }
    let hours = secs / 3600;
    if hours >= 1 {
        format!("{hours}h left")
    } else {
        format!("{}m left", (secs / 60).max(1))
    }
}

/// How many rows the deepest open column has, so the cursor can wrap.
pub(crate) fn column_len(
    menu: &MainMenu,
    roster: &PartyRoster,
    names: &AccountHeroNames,
    inv: &InventoryData,
    backpack: &RunBackpack,
    picker: &EquipPicker,
    run_gear: &RunGearData,
    place: Place,
) -> usize {
    match (menu.section, menu.pane) {
        (Some(MenuSection::Party), Some(MenuPane::Abilities)) => {
            let heroes = party_lines(roster, names);
            heroes
                .get(menu.member)
                .map(|h| {
                    meld_proto::skills::skills_for_class_at(&h.class_key, h.level).len()
                })
                .unwrap_or(0)
        }
        (Some(MenuSection::Party), Some(MenuPane::Equipment)) => match picker.category {
            Some(cat) => {
                let heroes = party_lines(roster, names);
                let class = heroes.get(menu.member).map(|h| h.class_key.as_str()).filter(|c| !c.is_empty());
                crate::gear_card::candidates(inv, run_gear, cat, menu.member, class).len()
            }
            // The six slots plus the "Equip best" row under them.
            None => GEAR_CATEGORIES.len() + 1,
        },
        // The pane lists every hero twice for a field-usable potion (give, then drink)
        // and once for a fight-only one, which has nothing to drink.
        (Some(MenuSection::Items), Some(MenuPane::UseOn)) => {
            let heroes = party_lines(roster, names).len();
            let field = menu.item_kind.as_deref().is_some_and(usable_in_field);
            if field { heroes * 2 } else { heroes }
        }
        (Some(MenuSection::Party), None) => party_lines(roster, names).len(),
        (Some(MenuSection::Tactics), None) => crate::tactics_panel::rows(party_lines(roster, names).len()),
        (Some(MenuSection::Items), None) if place != Place::Town => inventory_potions(backpack).len().max(1),
        (section @ Some(MenuSection::Items | MenuSection::Materials), None) => packable(section, inv, place).len().max(1),
        (Some(MenuSection::Equipment), None) => ledger(&inv.gear, &run_gear.gear).len(),
        (Some(MenuSection::Map), None) => map_rows(backpack, &[], place).len(),
        // Reading only — the cursor has nothing to land on.
        (Some(MenuSection::Guide), None) => 0,
        (Some(MenuSection::Look), None) => crate::wardrobe::rows(party_lines(roster, names).len()),
        (Some(MenuSection::Sound), None) => crate::volume::ROWS,
        // Reading only, both columns: the board is a log, and the reward is taken at the
        // Bounty Board in town rather than from a menu mid-run.
        (Some(MenuSection::Quests), None) => 0,
        (None, _) => 0,
        // Only the Party column opens a third; anything else has nothing deeper.
        (Some(_), Some(_)) => 0,
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_main_menu(
    mut commands: Commands,
    overlay: Res<Overlay>,
    menu: Res<MainMenu>,
    equip_sel: Res<EquipSelection>,
    picker: Res<EquipPicker>,
    inv: Res<InventoryData>,
    run_gear: Res<RunGearData>,
    roster: Res<PartyRoster>,
    hero_names: Res<AccountHeroNames>,
    stats: Res<RunStats>,
    backpack: Res<RunBackpack>,
    // Grouped as one tuple param to stay inside Bevy's 16-param system limit — the same
    // reason `netglue`'s world resources travel together.
    reads: (
        Res<PerksRes>,
        Res<crate::overworld::ExploredMap>,
        Res<Notice>,
        Res<UnlocksRes>,
        Res<BountyData>,
        // Only to age the notice line out. Deliberately NOT in the rebuild guard below:
        // the clock changes every frame, and keying a redraw off it is exactly the
        // rebuild-on-frame cost the guard exists to avoid.
        Res<Time>,
        Res<crate::volume::Volumes>,
        Res<HuntBoardData>,
        Res<State<Screen>>,
        Res<crate::wardrobe::Wardrobe>,
        Res<crate::tactics_panel::AutoBattle>,
    ),
    wa: Option<Res<WorldAssets>>,
    (ground, dungeon, floor_map, rename): (
        Option<Res<crate::minimap::MinimapTiles>>,
        Res<crate::world_render::DungeonSceneRes>,
        Res<crate::floor_map::FloorMap>,
        Res<HeroRename>,
    ),
    existing: Query<Entity, With<MainMenuRoot>>,
    lists: Query<(&MainList, &ScrollPosition)>,
) {
    if !(overlay.is_changed()
        || menu.is_changed()
        || equip_sel.is_changed()
        || picker.is_changed()
        || inv.is_changed()
        || run_gear.is_changed()
        || roster.is_changed()
        || reads.10.is_changed()
        || hero_names.is_changed()
        || stats.is_changed()
        || backpack.is_changed()
        || reads.3.is_changed()
        || reads.4.is_changed()
        || reads.2.is_changed()
        || reads.6.is_changed()
        || reads.7.is_changed()
        || reads.9.is_changed()
        || rename.is_changed()
        || dungeon.is_changed())
    {
        return;
    }
    let (perks, explored, notice, unlocks, bounties, clock) =
        (&*reads.0, &*reads.1, &*reads.2, &*reads.3, &*reads.4, &*reads.5);
    for e in &existing {
        commands.entity(e).despawn();
    }
    if overlay.kind != Some(OverlayKind::Inventory) {
        return;
    }
    let mut heroes = party_lines(&roster, &hero_names);
    if let Some(h) = rename.slot.and_then(|slot| heroes.get_mut(slot)) {
        h.name = format!("{}|", rename.buffer);
    }
    let depth = menu.depth();
    // Whose gear or skills are shown. Until one is opened that is whoever the cursor is on,
    // and it is their gear.
    let member = if depth == 1 { menu.cursor } else { menu.member };
    let place = Place::of(reads.8.get(), &dungeon);
    let pane = menu.pane.or((menu.section == Some(MenuSection::Party)).then_some(MenuPane::Equipment));
    let wa = wa.as_deref();
    let picking = picker.category.filter(|_| depth == 2 && pane == Some(MenuPane::Equipment)).zip(heroes.get(member));
    let on_offer = picking.map_or_else(Vec::new, |(cat, h)| crate::gear_card::candidates(&inv, &run_gear, cat, member, class_of(h)));

    commands
        .spawn((MainMenuRoot, GlobalZIndex(MENU_Z), glass::scrim()))
        .with_children(|root| {
            root.spawn(glass::columns_fixed(Val::Vh(86.0))).with_children(|cols| {
                crate::counter_panel::plaque(cols, "Menu");
                // Column one never goes away, so you can always see where you are and step out.
                cols.spawn((MenuNavColumn, glass::column(glass::COL_NAV))).with_children(|nav| {
                    for s in &visible_sections(&unlocks.owned, place) {
                        let lit = menu.section.map(MenuSection::nav) == Some(*s);
                        nav.spawn((Button, NavButton(*s), glass::row_chip(lit))).with_children(|b| {
                            crate::icons::spawn_icon(b, wa, s.mark(), 28.0);
                            b.spawn(glass::text(s.label(), 18.0, if lit { glass::TITLE } else { glass::TEXT }));
                        });
                    }
                    nav.spawn(Node { flex_grow: 1.0, ..default() });
                    nav.spawn(glass::text("[Esc] close", 14.0, glass::DIM));
                });

                // ---- column two: whatever the nav opened. Its SLOT is spawned either
                // way — an empty column keeps the geometry, so opening a section does not
                // shove the nav sideways under the cursor that just clicked it.
                let Some(section) = menu.section else {
                    cols.spawn(glass::column_empty(glass::COL_MAIN));
                    cols.spawn(glass::column_empty(glass::COL_DETAIL));
                    return;
                };
                // A page that opens nothing beside it gets the whole window.
                let alone = !matches!(section, MenuSection::Party | MenuSection::Map | MenuSection::Items | MenuSection::Equipment);
                let list = MainList(section, picking.map(|(cat, _)| cat));
                let scrolled = lists.iter().find(|(l, _)| **l == list).map_or_else(ScrollPosition::default, |(_, s)| s.clone());
                let width = glass::column(if alone { glass::COL_WIDE } else { glass::COL_MAIN });
                cols.spawn((width, list, crate::city::CounterList, scrolled)).with_children(|col| {
                    if MenuSection::TABS.contains(&section) {
                        col.spawn(Node { column_gap: Val::Px(6.0), flex_shrink: 0.0, ..default() }).with_children(|tabs| {
                            for tab in MenuSection::TABS {
                                let on = tab == section;
                                tabs.spawn((Button, InventoryTabButton(tab), glass::chip(on)))
                                    .with_child(glass::text(tab.tab_label(), 18.0, if on { glass::TITLE } else { glass::TEXT }));
                            }
                        });
                    }
                    match section {
                        MenuSection::Items if place == Place::Town => {
                            packed(col, &inv, wa);
                            pack_from(col, &vault_potions(&inv), (depth == 1).then_some(menu.cursor), &roster, wa);
                        }
                        MenuSection::Items => {
                            let shared = inventory_potions(&backpack);
                            if shared.is_empty() {
                                col.spawn(glass::text("The bag is empty.", 16.0, glass::DIM));
                            }
                            col.spawn(shelf()).with_children(|line| {
                                for (i, (kind, qty)) in shared.iter().enumerate() {
                                    let lit = (depth == 1 && menu.cursor == i) || menu.item_kind.as_deref() == Some(kind.as_str());
                                    let mut t = line.spawn((Button, UseItemButton { item_kind: kind.clone() }, glass::tile(lit, TILE)));
                                    t.with_children(|b| pile(b, kind, *qty, wa));
                                }
                            });
                            // Who is carrying the heals, which is the question to ask before
                            // walking into something: the bag is out of reach in a fight.
                            crate::counter_panel::heading(col, "In a fight they can reach", None, wa);
                            let cap = backpack.pouch_capacity;
                            for (slot, h) in heroes.iter().enumerate() {
                                let pouch = backpack.pouch(slot);
                                col.spawn(Node { align_items: AlignItems::Center, column_gap: Val::Px(8.0), flex_shrink: 0.0, ..default() }).with_children(|row| {
                                    reads.9.hero(&h.class_key, slot).draw(row, wa, 48.0);
                                    row.spawn((Node { width: Val::Px(110.0), ..default() }, glass::text(h.name.clone(), 14.0, glass::TEXT)));
                                    for (kind, qty) in pouch {
                                        let mut held = row.spawn((Button, TakeBackButton { slot, item_kind: kind.clone() }, glass::tile(false, NICHE)));
                                        held.with_children(|b| {
                                            crate::icons::spawn_icon(b, wa, kind, 30.0);
                                            b.spawn(glass::text(qty.to_string(), 14.0, glass::TITLE));
                                        });
                                    }
                                    row.spawn(Node { flex_grow: 1.0, ..default() });
                                    row.spawn(glass::text(format!("{}/{cap}", pouch.len()), 14.0, glass::DIM));
                                });
                            }
                            // A pouch shows pictures, and pressing one takes it back, so say here what they do.
                            let carried: std::collections::BTreeSet<&String> =
                                (0..heroes.len()).flat_map(|slot| backpack.pouch(slot).iter().map(|(kind, _)| kind)).collect();
                            for kind in carried {
                                col.spawn(Node { align_items: AlignItems::Center, column_gap: Val::Px(10.0), flex_shrink: 0.0, ..default() })
                                    .with_children(|row| item_says(row, kind, false, &roster, wa));
                            }
                        }
                        MenuSection::Equipment => {
                            equipment_ledger(col, &inv.gear, &run_gear.gear, &heroes, menu.cursor, &reads.9, wa);
                        }
                        MenuSection::Materials => {
                            col.spawn(glass::tag()).insert(Node {
                                align_self: AlignSelf::FlexStart,
                                align_items: AlignItems::Center,
                                column_gap: Val::Px(6.0),
                                padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
                                flex_shrink: 0.0,
                                ..default()
                            }).with_children(|t| {
                                crate::icons::spawn_icon(t, wa, "chits", 24.0);
                                t.spawn(glass::text(inv.chits.to_string(), 18.0, glass::INK));
                            });
                            packed(col, &inv, wa);
                            pack_from(col, &inv.materials, (depth == 1).then_some(menu.cursor), &roster, wa);
                        }
                        MenuSection::Map if place == Place::Delve => {
                            col.spawn(glass::text(dungeon.floor_name(), 18.0, glass::TITLE));
                            floor_map.draw(col, perks.0.explorer_map > 0);
                        }
                        MenuSection::Map => {
                            // The centre column is the MAP. It used to sit under a stack of
                            // action rows — a portal, two benches and one row per buildable —
                            // and got whatever vertical space was left, which was not enough
                            // to read a route off. The rows it shared with are choices ABOUT
                            // the place, so they belong in the detail column beside it, the
                            // way a hero's equipment sits beside the hero.
                            col.spawn(glass::text(
                                format!("{}    {} out    tier {}", stats.biome, stats.distance, stats.tier),
                                18.0,
                                glass::TEXT,
                            ));
                            // **WHICH WORLD THIS IS** (CANON D19: the overworld is a
                            // *player-seeded* World, and §W5 stores this number instead of a
                            // map because the baseline is a pure function of it). It belongs
                            // on the Map column rather than as a seventh nav row: it is a
                            // fact about the place the map is OF.
                            //
                            // Read off the world, never off what we asked for — a client
                            // showing a requested seed instead of the live one is the bug
                            // `run.started.tutorial` exists to prevent.
                            //
                            // Shown in FULL: it is the name a player says out loud to bring
                            // somebody else here, so a truncated or prettified form would be
                            // a name that does not work.
                            let seed = crate::world_render::world_seed();
                            if seed != 0 {
                                col.spawn(glass::text(format!("World {seed}"), 14.0, glass::DIM));
                            }
                            col.spawn(glass::divider());
                            explored_map(col, perks, explored, ground.as_deref());
                        }
                        MenuSection::Quests => {
                            quest_column(col, &reads.7, bounties, place, wa);
                        }
                        MenuSection::Tactics => {
                            let names: Vec<String> = party_lines(&roster, &hero_names).into_iter().map(|h| h.name).collect();
                            let cursor = (depth == 1).then_some(menu.cursor);
                            crate::tactics_panel::table(col, &reads.10.party, &names, cursor, wa);
                        }
                        MenuSection::Look => {
                            let heroes = party_lines(&roster, &hero_names);
                            crate::wardrobe::look_column(col, &reads.9, &unlocks.owned, &heroes, menu.cursor, depth == 1, wa);
                        }
                        MenuSection::Sound => {
                            let cursor = (depth == 1).then_some(menu.cursor);
                            crate::volume::sound_column(col, &reads.6, cursor);
                        }
                        MenuSection::Guide => {
                            for (heading, rows) in GUIDE {
                                col.spawn(glass::text(heading, 17.0, glass::TITLE));
                                for (key, what) in rows {
                                    // Two cells, not one padded string: a description
                                    // long enough to wrap has to wrap under ITSELF,
                                    // not back under the key column.
                                    col.spawn(Node {
                                        flex_direction: FlexDirection::Row,
                                        column_gap: Val::Px(12.0),
                                        padding: UiRect::left(Val::Px(10.0)),
                                        ..default()
                                    })
                                    .with_children(|row| {
                                        row.spawn((
                                            Node { width: Val::Px(190.0), flex_shrink: 0.0, ..default() },
                                            glass::text(*key, 16.0, glass::TEXT),
                                        ));
                                        row.spawn((
                                            Node { width: Val::Px(260.0), ..default() },
                                            glass::text(*what, 16.0, glass::DIM),
                                        ));
                                    });
                                }
                                col.spawn(glass::divider());
                            }
                            // The one control a player cannot discover by pressing
                            // things, because it deliberately has no key: a Town
                            // Portal is an item, so leaving is a choice on the Map
                            // column rather than a hotkey.
                            col.spawn(glass::text(
                                "Going home is not a key \u{2014} it costs a Town Portal, on the Map column.",
                                15.0,
                                glass::DIM,
                            ));
                        }
                        MenuSection::Party if picking.is_some() => {
                            let (cat, hero) = picking.expect("checked");
                            let who = (member, class_of(hero));
                            let held = (inv.gear.as_slice(), run_gear.gear.as_slice());
                            crate::counter_panel::heading(col, &format!("{}, {}", gear_category_label(cat), hero.name), Some(&reads.9.hero(&hero.class_key, member)), wa);
                            crate::gear_card::shelf(col, &on_offer, menu.cursor, who, held, wa);
                            col.spawn(Node { flex_grow: 1.0, ..default() });
                            col.spawn((Button, PickerBackButton, glass::chip(false))).with_child(glass::text("Back  [Esc]", 18.0, glass::TEXT));
                        }
                        MenuSection::Party => {
                            for (i, h) in heroes.iter().enumerate() {
                                let lit = member == i;
                                col.spawn(glass::inset(lit)).with_children(|cell| {
                                    cell.spawn(Node { column_gap: Val::Px(14.0), align_items: AlignItems::Center, ..default() })
                                        .with_children(|row| hero_card(row, i, h, reads.9.hero(&h.class_key, i), lit, pane.filter(|_| lit), wa));
                                });
                            }
                        }
                    }
                });

                // ---- column three. The Map's own choices live here, beside the map they
                // act on; everything else uses it for a hero's gear or abilities.
                if menu.section == Some(MenuSection::Map) {
                    cols.spawn(glass::column(glass::COL_DETAIL)).with_children(|col| {
                        map_actions(col, &menu, &backpack, &roster, place, wa);
                    });
                    return;
                }
                if menu.section == Some(MenuSection::Equipment) {
                    cols.spawn(glass::column(glass::COL_DETAIL)).with_children(|col| {
                        if let Some((g, found)) = ledger(&inv.gear, &run_gear.gear).get(menu.cursor) {
                            let wearer = g.equipped_hero_slot.and_then(|slot| heroes.get(slot)).and_then(class_of);
                            crate::gear_card::card(col, (*g, *found), crate::gear_card::Beside::Nobody, wearer, wa);
                        }
                    });
                    return;
                }
                if let Some((_, hero)) = picking {
                    cols.spawn(glass::column(glass::COL_DETAIL)).with_children(|col| {
                        let held = (inv.gear.as_slice(), run_gear.gear.as_slice());
                        crate::gear_card::in_hand(col, on_offer.get(menu.cursor), (member, class_of(hero)), held, wa);
                    });
                    return;
                }
                // ---- column three: a hero's gear, or a hero's abilities. Also always a
                // slot, for the same reason.
                let (Some(pane), Some(hero)) = (pane, heroes.get(member)) else {
                    if !alone {
                        cols.spawn(glass::column_empty(glass::COL_DETAIL));
                    }
                    return;
                };
                cols.spawn(glass::column(glass::COL_DETAIL)).with_children(|col| match pane {
                    MenuPane::Abilities => {
                        let face = reads.9.hero(&hero.class_key, member);
                        crate::counter_panel::heading(col, &class_and_rank(&hero.class_key, hero.level), Some(&face), wa);
                        // ONLY what the hero has. What comes later, and what it takes,
                        // is theirs to discover.
                        let owned = meld_proto::skills::skills_for_class_at(
                            &hero.class_key,
                            hero.level,
                        );
                        if hero.max_hp > 0 {
                            col.spawn(glass::text(crate::goal_hud::level_progress_line(hero), 14.0, glass::DIM));
                        }
                        passives(col, &hero.class_key);
                        crate::counter_panel::heading(col, "Skills", None, wa);
                        if owned.is_empty() {
                            col.spawn(glass::text("(none yet)", 16.0, glass::DIM));
                        }
                        for (i, def) in owned.iter().enumerate() {
                            let lit = depth == 2 && menu.cursor == i;
                            col.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(2.0), flex_shrink: 0.0, margin: UiRect::top(Val::Px(6.0)), ..default() }).with_children(|c| {
                                c.spawn(glass::text(def.name, 18.0, if lit { glass::TITLE } else { glass::TEXT }));
                                c.spawn(glass::text(def.description, 14.0, glass::DIM));
                                let fx = roster.effect(def.key);
                                if !fx.is_empty() {
                                    c.spawn(glass::text(crate::city::capital(fx), 14.0, glass::GOOD));
                                }
                            });
                        }
                    }
                    MenuPane::UseOn => {
                        let kind = menu.item_kind.clone().unwrap_or_default();
                        let kind_ref = (!kind.is_empty()).then_some(kind.as_str());
                        let field_usable = usable_in_field(&kind);
                        let def = meld_proto::consumables::consumable(&kind);
                        col.spawn(Node { justify_content: JustifyContent::Center, flex_shrink: 0.0, ..default() }).with_children(|p| {
                            p.spawn(glass::niche(104.0, true)).with_children(|n| crate::icons::spawn_icon(n, wa, &kind, 72.0));
                        });
                        col.spawn((
                            glass::text(crate::icons::display_name(&kind), 18.0, glass::TITLE),
                            TextLayout::justify(Justify::Center),
                        ));
                        if let Some(def) = def {
                            crate::counter_panel::does(col, def.key, &roster);
                            crate::counter_panel::slip(col, &[def.description.to_string()]);
                        }
                        // A revive aims at the FALLEN and every other potion at the
                        // living, so the two lists are disjoint — showing the wrong
                        // half as clickable would only earn a rejection.
                        let reviving = def
                            .map(|c| {
                                c.effect == meld_proto::consumables::ConsumableEffect::Revive
                            })
                            .unwrap_or(false);
                        // GIVE comes first and is offered for EVERY potion, including the
                        // fight-only ones: handing a Bulwark Tonic to whoever will need it
                        // is the whole point of a pouch, and it is the only thing you can
                        // do with a potion that does nothing out here.
                        crate::counter_panel::heading(col, "Give to", None, wa);
                        let cap = backpack.pouch_capacity;
                        for (i, h) in heroes.iter().enumerate() {
                            let pouch = backpack.pouch(i);
                            let carried = pouch.iter().find(|(k, _)| Some(k.as_str()) == kind_ref).map_or(0, |(_, q)| *q);
                            let room = pouch.len() < cap as usize || carried > 0;
                            let lit = depth == 2 && menu.cursor == i;
                            col.spawn((Button, GiveToHeroButton { slot: i }, glass::row_chip(lit))).with_children(|row| {
                                reads.9.hero(&h.class_key, i).draw(row, wa, 36.0);
                                row.spawn(glass::text(h.name.clone(), 18.0, if room { glass::TEXT } else { glass::DIM }));
                                row.spawn(Node { flex_grow: 1.0, ..default() });
                                if carried > 0 {
                                    crate::icons::spawn_icon(row, wa, &kind, 24.0);
                                    row.spawn(glass::text(carried.to_string(), 14.0, glass::TITLE));
                                }
                                row.spawn(glass::text(if room { "" } else { "full" }, 14.0, glass::WARN));
                            });
                        }
                        if field_usable {
                            crate::counter_panel::heading(col, "Drink now", None, wa);
                            for (i, h) in heroes.iter().enumerate() {
                                let down = h.hp <= 0;
                                let full = h.hp >= h.max_hp && h.max_hp > 0;
                                let ok = if reviving { down } else { !down && !full };
                                let lit = depth == 2 && menu.cursor == heroes.len() + i;
                                col.spawn((Button, UseOnHeroButton { slot: i }, glass::row_chip(lit))).with_children(|row| {
                                    reads.9.hero(&h.class_key, i).draw(row, wa, 36.0);
                                    row.spawn(glass::text(h.name.clone(), 18.0, if ok { glass::TEXT } else { glass::DIM }));
                                    row.spawn(Node { flex_grow: 1.0, ..default() });
                                    if let Some(hp) = roster.supply_hp(&kind, h).filter(|_| ok) {
                                        row.spawn(glass::text(format!("+{}", hp.min(h.max_hp - h.hp.max(0))), 14.0, glass::GOOD));
                                    }
                                    crate::counter_panel::bar(row, h.hp, h.max_hp);
                                });
                            }
                        }
                    }
                    MenuPane::Equipment => {
                        equipment_pane(
                            col,
                            member,
                            hero,
                            &inv,
                            &run_gear,
                            depth,
                            menu.cursor,
                            notice.live(clock.elapsed_secs_f64()).filter(|_| place != Place::Town),
                            &reads.9,
                            wa,
                        );
                    }
                });
            });
        });
}

const TILE: f32 = 104.0;
const NICHE: f32 = 52.0;

/// What the next dive already starts with.
fn packed(col: &mut ChildSpawnerCommands, inv: &InventoryData, wa: Option<&WorldAssets>) {
    if inv.pending.is_empty() {
        return;
    }
    crate::counter_panel::heading(col, "Packed for the next dive", None, wa);
    col.spawn(shelf()).with_children(|line| {
        for (kind, n) in &inv.pending {
            line.spawn(glass::tile(false, TILE)).with_children(|b| pile(b, kind, *n, wa));
        }
    });
}

fn pack_from(col: &mut ChildSpawnerCommands, piles: &[(String, i32)], cursor: Option<usize>, roster: &PartyRoster, wa: Option<&WorldAssets>) {
    crate::counter_panel::heading(col, "In the Vault", None, wa);
    let say = if piles.is_empty() { "Nothing here yet." } else { "Press one to pack it." };
    col.spawn(glass::text(say, 14.0, glass::DIM));
    // Pressing one packs it, so what an item does has to be read before that.
    for (i, (kind, n)) in piles.iter().enumerate() {
        if roster.supply(kind).is_none() {
            continue;
        }
        let lit = cursor == Some(i);
        col.spawn((Button, WithdrawButton { item_kind: kind.clone() }, glass::row_chip(lit))).with_children(|row| {
            item_says(row, kind, lit, roster, wa);
            row.spawn(glass::text(format!("x{n}"), 18.0, glass::TITLE));
        });
    }
    col.spawn(shelf()).with_children(|line| {
        for (i, (kind, n)) in piles.iter().enumerate().filter(|(_, (kind, _))| roster.supply(kind).is_none()) {
            let mut t = line.spawn((Button, WithdrawButton { item_kind: kind.clone() }, glass::tile(cursor == Some(i), TILE)));
            t.with_children(|b| pile(b, kind, *n, wa));
        }
    });
}

/// An item's picture, its name and what it really does, along one row.
fn item_says(row: &mut ChildSpawnerCommands, kind: &str, lit: bool, roster: &PartyRoster, wa: Option<&WorldAssets>) {
    crate::icons::spawn_icon(row, wa, kind, 48.0);
    row.spawn(Node { flex_direction: FlexDirection::Column, flex_grow: 1.0, flex_basis: Val::Px(0.0), ..default() }).with_children(|says| {
        says.spawn(glass::text(crate::icons::display_name(kind), 18.0, if lit { glass::TITLE } else { glass::TEXT }));
        if let Some(s) = roster.supply(kind) {
            says.spawn(glass::text(s.effect.clone(), 14.0, glass::GOOD));
        }
    });
}

fn shelf() -> Node {
    Node { flex_wrap: FlexWrap::Wrap, column_gap: Val::Px(6.0), row_gap: Val::Px(6.0), flex_shrink: 0.0, ..default() }
}

fn pile(b: &mut ChildSpawnerCommands, kind: &str, n: i32, wa: Option<&WorldAssets>) {
    crate::icons::spawn_icon(b, wa, kind, 48.0);
    b.spawn((glass::text(crate::icons::display_name(kind), 14.0, glass::TEXT), TextLayout::justify(Justify::Center)));
    b.spawn(glass::text(format!("x{n}"), 14.0, glass::TITLE));
}

/// One of the four: the figure, how they are doing, and what can be opened about them.
fn hero_card(
    row: &mut ChildSpawnerCommands,
    i: usize,
    h: &meld_client::net::HeroLine,
    figure: Art,
    lit: bool,
    open: Option<MenuPane>,
    wa: Option<&WorldAssets>,
) {
    figure.draw(row, wa, 104.0);
    row.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(5.0), flex_grow: 1.0, ..default() }).with_children(|txt| {
        txt.spawn(Node { justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Center, ..default() }).with_children(|t| {
            t.spawn(glass::text(h.name.clone(), 18.0, if lit { glass::TITLE } else { glass::TEXT }));
            // Down, or carrying something that will not wear off: nowhere else says so.
            t.spawn(glass::text(h.condition_label(), 14.0, glass::WARN));
            t.spawn(glass::text(format!("Lv {}", h.level), 18.0, glass::TITLE));
        });
        txt.spawn(glass::text(class_display(&h.class_key), 14.0, glass::DIM));
        if h.max_hp > 0 {
            txt.spawn(Node { align_items: AlignItems::Center, column_gap: Val::Px(8.0), ..default() }).with_children(|b| {
                crate::counter_panel::bar(b, h.hp, h.max_hp);
                b.spawn(glass::text(format!("{}/{}", h.hp, h.max_hp), 14.0, glass::TEXT));
            });
            crate::goal_hud::xp_bar(txt, h, 0);
        }
        txt.spawn(Node { column_gap: Val::Px(5.0), ..default() }).with_children(|btns| {
            btns.spawn((Button, FormationButton { slot: i as i32, back_row: h.back_row }, glass::chip_sized(h.back_row, Val::Px(100.0))))
                .with_child(glass::text(if h.back_row { "Back row" } else { "Front row" }, 14.0, glass::TEXT));
            for (pane, label, mark) in [(MenuPane::Equipment, "Gear", "shield"), (MenuPane::Abilities, "Skills", "ui_guide")] {
                let on = open == Some(pane);
                btns.spawn((Button, PaneButton { member: i, pane }, glass::chip(on))).with_children(|b| {
                    crate::icons::spawn_icon(b, wa, mark, 18.0);
                    b.spawn(glass::text(label, 14.0, if on { glass::TITLE } else { glass::TEXT }));
                });
            }
        });
    });
}

/// What a hero brings just by being in the party, and where it works.
pub(crate) fn passives(col: &mut ChildSpawnerCommands, class: &str) {
    crate::counter_panel::heading(col, "Passives", None, None);
    for p in meld_proto::perks::perks_for_class(class) {
        col.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(2.0), flex_shrink: 0.0, margin: UiRect::top(Val::Px(6.0)), ..default() }).with_children(|c| {
            c.spawn(Node { justify_content: JustifyContent::SpaceBetween, column_gap: Val::Px(8.0), ..default() }).with_children(|line| {
                line.spawn(glass::text(p.name, 18.0, glass::TEXT));
                line.spawn(glass::text(p.venue.label(), 14.0, glass::DIM));
            });
            c.spawn(glass::text(format!("{}.", crate::city::capital(p.text)), 14.0, glass::GOOD));
        });
    }
}

/// The Map column's CHOICES: go home, raise a bench, raise a structure — one per row, in
/// the detail column beside the map.
///
/// Split out of the centre column when the map moved into it. Every row here spends
/// something you are carrying, which is why none of them is a hotkey: the primary way out of
/// a dive belongs somewhere a player can find it.
/// **One row of the Map column, as data.** What it does, what it says, and whether it is
/// live — decided without a `Commands` in sight.
///
/// The repo already does this for the town counters (`CounterView`): rows as data is what
/// lets each be its own tappable chip. Here it buys something else as well — the row logic
/// becomes TESTABLE. It needed to be: the build rows asked for ORE on every structure for a
/// whole release, and nothing could catch it because the decision lived inside a
/// `with_children` closure that only a running game exercises.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum MapRowKind {
    ReturnToTown,
    /// A field bench (MS-1). Class-gated: a forge is a Smithwright's, a still a Keeper's.
    Station(&'static str),
    /// A player-built structure (BD-2). **Not** class-gated — see
    /// `raising_a_structure_is_not_locked_behind_a_profession_class`.
    Structure(&'static str),
}

#[derive(Debug, Clone)]
pub(crate) struct MapRow {
    pub(crate) kind: MapRowKind,
    pub(crate) label: String,
    /// Live (bright) vs unavailable (dim). The button is spawned either way — a row you
    /// cannot use still has to say WHY, which is the whole point of the label.
    pub(crate) live: bool,
    /// A second line under the row, where the registry has one.
    pub(crate) detail: Option<&'static str>,
}

/// Every row the Map column shows, in order, for this backpack and party.
///
/// Takes the party's CLASS KEYS rather than the whole roster: the only question it asks of
/// the party is "is there a Smithwright / a Keeper in it", and narrowing the argument to
/// that is what lets it be tested without constructing twenty fields of hero.
pub(crate) fn map_rows(backpack: &RunBackpack, party_classes: &[&str], place: Place) -> Vec<MapRow> {
    let mut rows = Vec::new();

    let portals = backpack.count("town_portal");
    rows.push(MapRow {
        kind: MapRowKind::ReturnToTown,
        label: if portals > 0 {
            format!("Return to town   ({portals})")
        } else {
            "Return to town   (none held)".to_string()
        },
        live: portals > 0,
        detail: None,
    });

    // A forge is a Smithwright's bench and a still is a Keeper's, so the row says who is
    // MISSING rather than offering work nobody in this party can do.
    for kind in ["smith", "alembic"] {
        let what = if kind == "smith" {
            ("smith station", "ore", "Smithwright", "smithwright")
        } else {
            ("Keeper's still", "reagents", "Keeper", "keeper")
        };
        let have_builder = party_classes.contains(&what.3);
        let stock = carried_for(backpack, kind);
        let (label, live) = if !have_builder {
            (format!("Set up a {}   (needs a {} in the party)", what.0, what.2), false)
        } else {
            match stock {
                Some((k, qty)) => (format!("Set up a {}   ({qty} {k})", what.0), true),
                None => (format!("Set up a {}   (no {} carried)", what.0, what.1), false),
            }
        };
        rows.push(MapRow { kind: MapRowKind::Station(kind), label, live, detail: None });
    }

    // The structures, from the REGISTRY rather than a list here: a new function is a row in
    // `meld_proto::structures`, and a hand-written list is a list a function gets left off.
    for def in meld_proto::structures::STRUCTURES.iter().filter(|_| place == Place::World) {
        let (label, tint) = build_row(def, backpack);
        rows.push(MapRow {
            kind: MapRowKind::Structure(def.key),
            label,
            live: tint == glass::TEXT,
            detail: Some(def.description),
        });
    }
    rows
}

fn map_actions(
    col: &mut ChildSpawnerCommands,
    menu: &MainMenu,
    backpack: &RunBackpack,
    roster: &PartyRoster,
    place: Place,
    wa: Option<&WorldAssets>,
) {
    crate::counter_panel::heading(col, "Here", None, wa);
    // Rendering only: every decision above, in `map_rows`.
    let classes: Vec<&str> = roster.heroes.iter().map(|h| h.class_key.as_str()).collect();
    for (i, row) in map_rows(backpack, &classes, place).into_iter().enumerate() {
        let focused = menu.depth() == 1 && menu.cursor == i;
        let tint = if row.live { glass::TEXT } else { glass::DIM };
        let mark = match row.kind {
            MapRowKind::ReturnToTown => "town_portal",
            MapRowKind::Station("alembic") => "mending_draught",
            MapRowKind::Station(_) => "hammer",
            MapRowKind::Structure(_) => "shield",
        };
        let mut ent = col.spawn((Button, glass::row_chip(focused)));
        match row.kind {
            MapRowKind::ReturnToTown => {
                ent.insert(ReturnToTownButton);
            }
            MapRowKind::Station(kind) => {
                ent.insert(BuildStationButton { kind });
            }
            MapRowKind::Structure(function) => {
                ent.insert(BuildStructureButton { function });
            }
        }
        ent.with_children(|r| {
            crate::icons::spawn_icon(r, wa, mark, 28.0);
            r.spawn(glass::text(row.label, 14.0, tint));
        });
        if let Some(d) = row.detail {
            col.spawn(glass::text(d, 14.0, glass::DIM));
        }
    }
}

/// The Map column's map: everywhere this dive has been, and the landmarks it saw on
/// the way. It is the EXPLORER's — the order whose creed is "a world known" carries
/// the map, so without one in the party the column keeps its readouts and says why
/// there is nothing to look at.
fn explored_map(
    col: &mut ChildSpawnerCommands,
    perks: &PerksRes,
    explored: &crate::overworld::ExploredMap,
    ground: Option<&crate::minimap::MinimapTiles>,
) {
    use crate::overworld::{landmark_color, map_bounds, map_to_px, MAP_CELL};

    if perks.0.explorer_map == 0 {
        col.spawn(glass::text(
            "No map. An Explorer in the party keeps one.",
            16.0,
            glass::DIM,
        ));
        return;
    }
    if !explored.walked {
        col.spawn(glass::text("Nothing walked yet.", 16.0, glass::DIM));
        return;
    }
    const W: f32 = 460.0;
    const H: f32 = 260.0;
    let bounds = map_bounds(explored);
    // One cell's footprint in pixels, floored to a visible minimum: early in a dive
    // the walked rectangle is tiny and the scale enormous, and late in a dive it is
    // the other way round — a fixed dot size would be a smear at one end and
    // invisible at the other.
    let step = {
        let (sx, sy) = (bounds.2 - bounds.0, bounds.3 - bounds.1);
        let scale = (W / sx.max(MAP_CELL)).min(H / sy.max(MAP_CELL));
        (MAP_CELL * scale).clamp(2.0, 14.0)
    };
    let plot = |p: &mut ChildSpawnerCommands, x: f32, y: f32, size: f32, color: Color| {
        let (px, py) = map_to_px(x, y, bounds, W, H);
        p.spawn((
            Node {
                border_radius: BorderRadius::all(Val::Px(size / 2.0)),
                position_type: PositionType::Absolute,
                left: Val::Px(px - size / 2.0),
                top: Val::Px(py - size / 2.0),
                width: Val::Px(size),
                height: Val::Px(size),
                ..default()
            },
            BackgroundColor(color),
        ));
    };
    col.spawn((
        Node {
            width: Val::Px(W),
            height: Val::Px(H),
            position_type: PositionType::Relative,
            overflow: Overflow::clip(),
            ..default()
        },
        BackgroundColor(Color::srgba(0.05, 0.08, 0.12, 0.55)),
    ))
    .with_children(|panel| {
        // The GROUND, under everything: biome, coast, water and terrace height, drawn by
        // `minimap::repaint` into its own texture through its own camera. It covers the
        // whole panel at the same scale `map_to_px` fits the walk to, so a tile and the
        // dot on top of it name the same place.
        if let Some(g) = ground {
            panel.spawn((
                ImageNode::new(g.image.clone()),
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(0.0),
                    top: Val::Px(0.0),
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
            ));
        }
        for (cx, cy) in &explored.visited {
            let (x, y) = (*cx as f32 * MAP_CELL, *cy as f32 * MAP_CELL);
            // Walked ground is a light WASH now rather than the map itself — the terrain
            // beneath it is the picture, and this only says "you have been here".
            plot(panel, x, y, step, Color::srgba(0.75, 0.88, 1.0, 0.16));
        }
        for ((cx, cy), what) in &explored.seen {
            let (x, y) = (*cx as f32 * MAP_CELL, *cy as f32 * MAP_CELL);
            if *what == crate::overworld::Landmark::Entrance {
                // Held wholly inside the panel: a door at the edge of the walked ground
                // would otherwise be cut in half.
                let wide = (step * 2.4).clamp(12.0, 18.0);
                let (px, py) = map_to_px(x, y, bounds, W, H);
                let (px, py) = (px.clamp(wide, W - wide), py.clamp(wide, H - wide));
                crate::overworld::spawn_entrance_icon(panel, px, py, wide);
            } else {
                plot(panel, x, y, (step * 1.6).max(5.0), landmark_color(*what));
            }
        }
        let (hx, hy) = explored.here;
        plot(panel, hx, hy, (step * 1.8).max(7.0), Color::WHITE);
    });
    col.spawn(glass::text(map_legend(perks, explored), 15.0, glass::DIM));
}

/// What the map is showing, in words: how much ground it covers and which landmark
/// classes this party's perks let it plot at all.
pub(crate) fn map_legend(
    perks: &PerksRes,
    explored: &crate::overworld::ExploredMap,
) -> String {
    let mut plots = vec!["portal"];
    if perks.0.explorer_map >= 2 {
        plots.push("chests");
    }
    if perks.0.explorer_map >= 3 {
        plots.push("nodes");
    }
    // A Shifter's, or one a practice dive has already put on the map.
    let door_seen =
        explored.seen.values().any(|l| *l == crate::overworld::Landmark::Entrance);
    if perks.0.shifter_dungeon_radius > 0.0 || door_seen {
        plots.push("doors");
    }
    format!(
        "{} cells walked, {} landmark(s) - plots {}",
        explored.visited.len(),
        explored.seen.len(),
        plots.join(", ")
    )
}

fn class_of(h: &meld_client::net::HeroLine) -> Option<&str> {
    (!h.class_key.is_empty()).then_some(h.class_key.as_str())
}

/// Column three's Equipment body: the hero with the six slots round them.
#[allow(clippy::too_many_arguments)]
fn equipment_pane(
    col: &mut ChildSpawnerCommands,
    member: usize,
    hero: &meld_client::net::HeroLine,
    inv: &InventoryData,
    run_gear: &RunGearData,
    depth: u8,
    cursor: usize,
    notice: Option<&str>,
    looks: &crate::wardrobe::Wardrobe,
    wa: Option<&WorldAssets>,
) {
    let class = class_of(hero);
    {
        let slot = |side: &mut ChildSpawnerCommands, i: usize| {
            let cat = GEAR_CATEGORIES[i];
            let mut worn = crate::overlays::wearing(cat, member, class, &inv.gear, &run_gear.gear);
            if worn.is_empty() {
                // Broken, so it does nothing, but it is still what is on them.
                worn.extend(category_gear(&inv.gear, cat, member, class).into_iter().find(|g| g.equipped_hero_slot == Some(member) && g.max_durability <= 0));
            }
            let lit = depth == 2 && cursor == i;
            side.spawn((Button, CategoryButton { category: cat, member }, glass::tile(lit, SLOT_W))).with_children(|b| {
                let line = |b: &mut ChildSpawnerCommands, name: &str, tint| {
                    b.spawn((glass::text(name, 14.0, tint), TextLayout::justify(Justify::Center)));
                };
                let same = (cat == "off_hand" && worn.is_empty())
                    .then(|| crate::overlays::in_both_hands(member, class, &inv.gear, &run_gear.gear))
                    .flatten();
                if let Some(g) = same {
                    let (name, kind) = crate::icons::piece(g, class);
                    b.spawn(crate::icons::tinted(&kind, 48.0, Color::srgba(1.0, 1.0, 1.0, 0.4)));
                    line(b, &name, rarity_color(&g.name).with_alpha(0.55));
                } else if worn.is_empty() {
                    crate::icons::spawn_ghost(b, cat, 48.0);
                    line(b, gear_category_label(cat), glass::DIM);
                }
                b.spawn(Node::default()).with_children(|icons| {
                    let size = if worn.len() > 1 { 40.0 } else { 48.0 };
                    for g in &worn {
                        crate::icons::spawn_icon(icons, wa, &crate::icons::piece(g, class).1, size);
                    }
                });
                for g in &worn {
                    line(b, &crate::icons::piece(g, class).0, if g.max_durability <= 0 { glass::WARN } else { rarity_color(&g.name) });
                }
            });
        };
        let side = || Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(6.0), flex_shrink: 0.0, ..default() };
        col.spawn(Node { justify_content: JustifyContent::SpaceBetween, flex_shrink: 0.0, ..default() }).with_children(|doll| {
            doll.spawn(side()).with_children(|s| (0..3).for_each(|i| slot(s, i)));
            doll.spawn(Node { align_items: AlignItems::Center, row_gap: Val::Px(6.0), ..side() }).with_children(|mid| {
                looks.hero(&hero.class_key, member).draw(mid, wa, 120.0);
                mid.spawn(glass::text(hero.name.clone(), 18.0, glass::TITLE));
                if hero.max_hp > 0 {
                    for (name, n) in [("STR", hero.str_), ("MND", hero.mnd), ("DEX", hero.dex), ("WLL", hero.wll)] {
                        mid.spawn(glass::text(format!("{name} {n}"), 14.0, glass::DIM));
                    }
                }
            });
            doll.spawn(side()).with_children(|s| (3..GEAR_CATEGORIES.len()).for_each(|i| slot(s, i)));
        });
        let lit = depth == 2 && cursor == GEAR_CATEGORIES.len();
        col.spawn((Button, EquipBestButton { member }, glass::chip_sized(lit, Val::Percent(100.0))))
            .with_child(glass::text("Equip best  [B]", 18.0, glass::TITLE));
        // Whatever the last Vault write said, beside the press: in a dive it otherwise only
        // reaches the HUD behind this window. Town has a line of its own under the menu.
        if let Some(text) = notice {
            col.spawn(glass::text(text, 14.0, glass::TEXT));
        }
    }
}

const SLOT_W: f32 = 104.0;

/// Every piece the party holds, slot by slot with what is worn first, and whether it was found
/// on this dive.
fn ledger<'a>(vault: &'a [GearLine], run_loot: &'a [GearLine]) -> Vec<(&'a GearLine, bool)> {
    let mut all: Vec<_> = vault.iter().map(|g| (g, false)).chain(run_loot.iter().map(|g| (g, true))).collect();
    let slot = |g: &GearLine| GEAR_CATEGORIES.iter().position(|c| *c == g.slot).unwrap_or(GEAR_CATEGORIES.len());
    all.sort_by(|(a, _), (b, _)| {
        (slot(a), a.equipped_hero_slot.is_none(), &a.name).cmp(&(slot(b), b.equipped_hero_slot.is_none(), &b.name))
    });
    all
}

/// Everything the party holds, in one place. Pressing a piece says what it does; putting it on
/// is a decision about one hero, so that stays with the hero.
fn equipment_ledger(
    col: &mut ChildSpawnerCommands,
    vault: &[GearLine],
    run_loot: &[GearLine],
    heroes: &[meld_client::net::HeroLine],
    cursor: usize,
    looks: &crate::wardrobe::Wardrobe,
    wa: Option<&WorldAssets>,
) {
    let all = ledger(vault, run_loot);
    if all.is_empty() {
        col.spawn(glass::text("No equipment yet.", 16.0, glass::DIM));
    }
    for (at, &(g, this_dive)) in all.iter().enumerate() {
        if at == 0 || all[at - 1].0.slot != g.slot {
            crate::counter_panel::heading(col, gear_category_label(&g.slot), None, wa);
        }
        let broken = g.max_durability <= 0;
        let wearer = g.equipped_hero_slot.and_then(|slot| Some((slot, heroes.get(slot)?)));
        let (name, kind) = crate::icons::piece(g, wearer.map(|(_, h)| h.class_key.as_str()));
        let mut row = col.spawn((Button, crate::gear_card::GearRow { gear_id: g.gear_id.clone(), at }, glass::row_chip(at == cursor)));
        if at == cursor {
            row.insert(crate::city::CurrentRow);
        }
        row.with_children(|b| {
            crate::icons::spawn_icon(b, wa, &kind, 30.0);
            b.spawn((
                Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), ..default() },
                glass::text(name, 14.0, if broken || g.away { glass::DIM } else { rarity_color(&g.name) }),
            ));
            if this_dive {
                b.spawn(glass::text("this dive", 14.0, glass::WARN));
            } else if g.away {
                b.spawn(glass::text("in the Vault", 14.0, glass::DIM));
            }
            let on = |slot: usize, h: &meld_client::net::HeroLine| {
                let worn = crate::overlays::wearing(&g.slot, slot, Some(&h.class_key), vault, run_loot);
                broken || worn.iter().any(|w| w.gear_id == g.gear_id)
            };
            if let Some((slot, h)) = wearer.filter(|(slot, h)| on(*slot, h)) {
                looks.hero(&h.class_key, slot).draw(b, wa, 32.0);
            }
            if broken {
                b.spawn(glass::text("BROKEN", 14.0, glass::WARN));
            } else {
                crate::counter_panel::bar(b, g.max_durability, g.base_max_durability);
            }
        });
    }
}

/// A gear category's display name.
fn gear_category_label(cat: &str) -> &'static str {
    match cat {
        "main_hand" => "Main hand",
        "off_hand" => "Off hand",
        "head" => "Head",
        "chest" => "Chest",
        "legs" => "Legs",
        _ => "Accessory",
    }
}

/// [`main_menu_input`], which each screen adds for itself, so nothing can be ordered against it
/// by name.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct MenuKeys;

/// Keyboard for the cascade: Up/Down walk the deepest open column, Right/Enter step
/// into it, Left steps back out one column and Esc closes the menu.
pub(crate) fn main_menu_input(
    keys: Res<ButtonInput<KeyCode>>,
    mut overlay: ResMut<Overlay>,
    mut menu: ResMut<MainMenu>,
    mut picker: ResMut<EquipPicker>,
    mut equip_sel: ResMut<EquipSelection>,
    roster: Res<PartyRoster>,
    hero_names: Res<AccountHeroNames>,
    inv: Res<InventoryData>,
    backpack: Res<RunBackpack>,
    unlocks: Res<UnlocksRes>,
    mut rename: ResMut<HeroRename>,
    net: NonSend<NetRes>,
    mut notice: ResMut<Notice>,
    clock: Res<Time>,
    (mut volumes, mut worn, mut auto): (ResMut<crate::volume::Volumes>, ResMut<crate::wardrobe::Wardrobe>, ResMut<crate::tactics_panel::AutoBattle>),
    (screen, dungeon, run_gear): (Res<State<Screen>>, Res<crate::world_render::DungeonSceneRes>, Res<RunGearData>),
) {
    // The key that finished a rename this frame was for the name, not for the menu.
    if overlay.kind != Some(OverlayKind::Inventory) || rename.slot.is_some() || rename.is_changed() {
        return;
    }
    let place = Place::of(screen.get(), &dungeon);
    let sections = visible_sections(&unlocks.owned, place);
    if !menu.section.is_some_and(|s| sections.contains(&s.nav())) {
        menu.settle(&sections);
    }
    if crate::volume::sound_keys(&keys, &menu, &mut volumes) {
        return;
    }
    if crate::tactics_panel::menu_keys(&keys, &menu, &mut auto, party_lines(&roster, &hero_names).len()) {
        return;
    }
    if let Some(change) = crate::wardrobe::look_keys(&keys, &menu, &worn, &unlocks.owned, party_lines(&roster, &hero_names).len()) {
        change.make(&mut worn, &unlocks.owned, &net);
        return;
    }
    let len =
        column_len(&menu, &roster, &hero_names, &inv, &backpack, &picker, &run_gear, place).max(1);
    if keys.just_pressed(KeyCode::Tab) {
        if let Some(at) = MenuSection::TABS.iter().position(|t| Some(*t) == menu.section) {
            menu.open_tab(MenuSection::TABS[(at + 1) % MenuSection::TABS.len()]);
            return;
        }
    }
    let step = match (keys.just_pressed(KeyCode::ArrowDown), keys.just_pressed(KeyCode::ArrowUp)) {
        (true, _) => 1,
        (_, true) => -1,
        _ => 0,
    };
    let along = |at: usize, len: usize| (at as i32 + step).rem_euclid(len.max(1) as i32) as usize;
    if step != 0 && menu.depth() == 0 {
        let at = sections.iter().position(|s| menu.section.map(MenuSection::nav) == Some(*s)).unwrap_or(0);
        menu.open_tab(sections[along(at, sections.len())]);
        menu.in_nav = true;
    } else if step != 0 {
        menu.cursor = along(menu.cursor, len);
    }
    let left_sound = matches!(menu.section, Some(MenuSection::Sound | MenuSection::Tactics)) && keys.just_pressed(KeyCode::Backspace);
    if keys.just_pressed(KeyCode::Escape) || keys.just_pressed(KeyCode::ArrowLeft) || left_sound {
        // A category picker is a step of its own: close it before the column.
        if picker.category.is_some() {
            picker.close(&mut menu);
        } else if keys.just_pressed(KeyCode::Escape) && menu.pane != Some(MenuPane::UseOn) {
            overlay.kind = None;
        } else {
            menu.back();
        }
        return;
    }
    if keys.just_pressed(KeyCode::Enter)
        || keys.just_pressed(KeyCode::ArrowRight)
        || keys.just_pressed(KeyCode::Space)
    {
        match menu.depth() {
            0 => {
                menu.in_nav = false;
                menu.cursor = 0;
            }
            1 if menu.section == Some(MenuSection::Map) => {
                let classes: Vec<&str> = roster.heroes.iter().map(|h| h.class_key.as_str()).collect();
                let rows = map_rows(&backpack, &classes, place);
                let Some(row) = rows.get(menu.cursor).filter(|r| r.live) else { return };
                net.0.send(match row.kind {
                    MapRowKind::ReturnToTown => ClientCmd::TownPortal,
                    MapRowKind::Station(kind) => ClientCmd::BuildStation { kind: kind.into() },
                    MapRowKind::Structure(function) => ClientCmd::BuildStructure { function: function.into() },
                });
                overlay.kind = None;
            }
            1 if !packable(menu.section, &inv, place).is_empty() => {
                if let Some((kind, _)) = packable(menu.section, &inv, place).get(menu.cursor) {
                    net.0.withdraw_material(kind.clone(), 1);
                }
            }
            1 if menu.section == Some(MenuSection::Items) => {
                let held = inventory_potions(&backpack);
                if let Some((kind, _)) = held.get(menu.cursor) {
                    menu.item_kind = Some(kind.clone());
                    menu.pane = Some(MenuPane::UseOn);
                    menu.cursor = 0;
                }
            }
            2 if menu.pane == Some(MenuPane::UseOn) => {
                // The pane is GIVE rows then DRINK rows, so the cursor's half decides
                // which it is — the same split the renderer lays out.
                let heroes = roster.heroes.len().max(1);
                let kind = menu.item_kind.clone();
                match (kind, menu.cursor < heroes) {
                    (Some(kind), true) => {
                        net.0.send(ClientCmd::MoveItem {
                            item_kind: kind,
                            hero_slot: menu.cursor as i32,
                            to_pouch: true,
                        });
                        menu.cursor = 0;
                    }
                    (Some(kind), false) => {
                        net.0.send(ClientCmd::UseItem {
                            item_kind: kind,
                            hero_slot: (menu.cursor - heroes) as i32,
                        });
                        menu.pane = None;
                        menu.item_kind = None;
                        menu.cursor = 0;
                    }
                    (None, _) => {
                        menu.pane = None;
                        menu.cursor = 0;
                    }
                }
            }
            1 if menu.section == Some(MenuSection::Party) => {
                // Stepping into a hero opens its gear; Abilities is a click or a
                // second press away.
                menu.member = menu.cursor;
                equip_sel.hero_slot = menu.cursor;
                menu.pane = Some(MenuPane::Equipment);
                menu.cursor = 0;
            }
            2 if menu.pane == Some(MenuPane::Equipment) && picker.category.is_none() => {
                match GEAR_CATEGORIES.get(menu.cursor).copied() {
                    Some(cat) => picker.open(cat, &mut menu),
                    // The row under the six slots: ask the server to dress this hero.
                    None => net.0.equip_best(menu.member),
                }
            }
            _ => {}
        }
    }
    // [R] renames the focused hero: typing is handled by `hero_rename_input`, which
    // owns the buffer.
    if keys.just_pressed(KeyCode::KeyR)
        && menu.section == Some(MenuSection::Party)
        && menu.depth() == 1
    {
        rename.slot = Some(menu.cursor);
        rename.buffer.clear();
    }
    // [B] dresses the focused hero from the spare gear, from anywhere in its Equipment
    // pane — the row is there to be found, the key is there once you know it.
    if keys.just_pressed(KeyCode::KeyB)
        && menu.pane == Some(MenuPane::Equipment)
        && picker.category.is_none()
    {
        net.0.equip_best(menu.member);
        // The key and the row are one control, so they have to answer alike — see
        // `equip_best_click`.
        notice.say("Dressing this hero from the spare gear...", clock.elapsed_secs_f64());
    }
    // [A] jumps straight to the focused hero's abilities — the thing a player opens
    // the menu to read.
    if keys.just_pressed(KeyCode::KeyA) && menu.section == Some(MenuSection::Party) {
        menu.member = if menu.depth() == 1 { menu.cursor } else { menu.member };
        menu.pane = Some(MenuPane::Abilities);
        menu.cursor = 0;
    }
}

/// The deepest stack of the stock this station is built from, as `(kind, quantity)`: ore
/// for a smith's forge, reagents for a Keeper's still. Deepest first, so someone who
/// hauled good stock out of a deep section is not left spending it last.
pub(crate) fn carried_for(backpack: &RunBackpack, station: &str) -> Option<(String, i32)> {
    let class = if station == "alembic" {
        meld_proto::materials::MaterialClass::Reagent
    } else {
        meld_proto::materials::MaterialClass::Ore
    };
    carried_of_class(backpack, class)
}

/// The deepest carried stack of one material class, as `(kind, quantity)`.
///
/// ⚠️ THE BUILD MENU USED TO ASK FOR ORE, WHATEVER IT WAS OFFERING TO BUILD. It called
/// `carried_for(.., "smith")` for every structure in the registry, which was true only while
/// everything was built out of ore — and BD-1 ended that. Afterwards the menu was wrong in
/// BOTH directions: a player carrying six stone saw "Raise an Anchor (no ore carried)",
/// greyed out, on a build the server would have accepted; and a player carrying ore saw it
/// lit up and got refused. Ask the REGISTRY what a structure is made of
/// (`StructureDef::material`), the way the server does.
pub(crate) fn carried_of_class(
    backpack: &RunBackpack,
    class: meld_proto::materials::MaterialClass,
) -> Option<(String, i32)> {
    backpack
        .items
        .iter()
        .filter(|(kind, qty)| *qty > 0 && meld_proto::materials::is_class(kind, class))
        .max_by_key(|(kind, _)| {
            meld_proto::materials::material(kind).map(|m| m.tier).unwrap_or(0)
        })
        .map(|(kind, qty)| (kind.clone(), *qty))
}

/// One build row's label and tint: what it raises, and what you are carrying toward it.
///
/// Pulled out of the UI closure so it can be TESTED. The bug it was written to close is not
/// hypothetical — the row used to ask `carried_for(.., "smith")`, i.e. ORE, for every
/// structure in the registry, which was true only while everything was built out of ore.
/// After BD-1 it was wrong in both directions at once, and nothing could catch that because
/// the logic lived inside a `with_children` closure that only a running game exercises.
/// "a Wall" but "an Anchor". A registry of nouns will keep growing and someone will add an
/// Inn, an Outpost, an Alembic — so this is one function rather than a hand-written article
/// on each row.
fn article_for(name: &str) -> &'static str {
    match name.chars().next().map(|c| c.to_ascii_lowercase()) {
        Some('a' | 'e' | 'i' | 'o' | 'u') => "an",
        _ => "a",
    }
}

pub(crate) fn build_row(
    def: &meld_proto::structures::StructureDef,
    backpack: &RunBackpack,
) -> (String, Color) {
    match carried_of_class(backpack, def.material) {
        Some((kind, qty)) => (
            format!("Raise {} {}   ({qty} {kind})", article_for(def.name), def.name),
            glass::TEXT,
        ),
        // Name the material it WANTS. "No ore carried" on a timber palisade sent a player
        // looking for entirely the wrong thing.
        None => (
            format!(
                "Raise {} {}   (no {} carried)",
                article_for(def.name),
                def.name,
                def.material.wire()
            ),
            glass::DIM,
        ),
    }
}

/// Tapping the Map column's "Set up a smith station" row raises one — the touch twin of
/// pressing Enter on it.
pub(crate) fn build_station_click(
    rows: Query<&BuildStationButton, Added<Pressed>>,
    mut overlay: ResMut<Overlay>,
    backpack: Res<RunBackpack>,
    net: NonSend<NetRes>,
) {
    for btn in &rows {
        if carried_for(&backpack, btn.kind).is_some() {
            net.0.send(ClientCmd::BuildStation { kind: btn.kind.into() });
            overlay.kind = None;
        }
    }
}

/// Tapping a "Raise a …" row builds it where you stand — the touch twin of pressing
/// Enter on it. One handler for every function; the registry decides what the rows are.
pub(crate) fn build_structure_click(
    rows: Query<&BuildStructureButton, Added<Pressed>>,
    mut overlay: ResMut<Overlay>,
    backpack: Res<RunBackpack>,
    mut build: ResMut<crate::builder::BuildMode>,
) {
    for btn in &rows {
        // ⚠️ THIS GATE ASKED FOR ORE, AND THAT IS WHY NOTHING WAS CLICKABLE. The row's
        // LABEL was fixed to ask the registry and this handler was not — so a player
        // carrying eight timber saw "Raise a Wall (8 Heartoak Log)" lit up, clicked it, and
        // nothing happened at all. One rule in two places, in the same file as the comment
        // warning about it.
        //
        // The affordability question belongs to `map_rows` (which decides `live`), so ask
        // the same question the same way: the structure's OWN material.
        let Some(def) = meld_proto::structures::structure(btn.function) else {
            continue;
        };
        if carried_of_class(&backpack, def.material).is_some() {
            // BD-9: clicking a row ARMS the tool rather than dropping a structure at your
            // feet. You then aim it, turn it with `R`, and drag to lay a run — which is what
            // "click and stretch" needs, and what a single click-to-place could never be.
            build.arm(btn.function);
            overlay.kind = None;
        }
    }
}

/// Tapping the Map column's "Return to town" row spends a Town Portal — the same
/// explicit action as pressing Enter on it, for touch.
pub(crate) fn return_to_town_click(
    rows: Query<(), (With<ReturnToTownButton>, Added<Pressed>)>,
    mut overlay: ResMut<Overlay>,
    backpack: Res<RunBackpack>,
    net: NonSend<NetRes>,
) {
    if !rows.is_empty() && backpack.count("town_portal") > 0 {
        net.0.send(ClientCmd::TownPortal);
        overlay.kind = None;
    }
}

/// Clicks in the Items column: a potion opens the hero picker, a hero drinks it.
/// The server decides whether it lands — this only avoids offering the obviously
/// hopeless (a fight-only potion, a full hero, a revive on someone standing).
pub(crate) fn use_item_click(
    potions: Query<&UseItemButton, Added<Pressed>>,
    targets: Query<&UseOnHeroButton, Added<Pressed>>,
    gives: Query<&GiveToHeroButton, Added<Pressed>>,
    takes: Query<&TakeBackButton, Added<Pressed>>,
    mut menu: ResMut<MainMenu>,
    net: NonSend<NetRes>,
) {
    for btn in &potions {
        // Staging is NOT gated on `usable_in_field` any more: a fight-only potion still
        // has to be handed to a hero, and refusing to open the pane for it made exactly
        // the potions that need a pouch the ones you could not put in one.
        menu.in_nav = false;
        menu.item_kind = Some(btn.item_kind.clone());
        menu.pane = Some(MenuPane::UseOn);
        menu.cursor = 0;
    }
    for btn in &gives {
        let Some(kind) = menu.item_kind.clone() else { continue };
        net.0.send(ClientCmd::MoveItem {
            item_kind: kind,
            hero_slot: btn.slot as i32,
            to_pouch: true,
        });
        // The pane stays OPEN so handing out three salves is three clicks rather than
        // three trips back through the inventory list.
        menu.cursor = 0;
    }
    for btn in &takes {
        net.0.send(ClientCmd::MoveItem {
            item_kind: btn.item_kind.clone(),
            hero_slot: btn.slot as i32,
            to_pouch: false,
        });
    }
    for btn in &targets {
        let Some(kind) = menu.item_kind.clone() else { continue };
        net.0.send(ClientCmd::UseItem { item_kind: kind, hero_slot: btn.slot as i32 });
        menu.pane = None;
        menu.item_kind = None;
        menu.cursor = 0;
    }
}

/// Clicks on the nav rows and the per-hero Equipment/Abilities buttons. The gear
/// rows themselves are handled by the equip flow's own click systems.
/// Tapping the Equipment pane's "Equip best" row — the touch twin of [B].
///
/// **THE PRESS ANSWERS BEFORE THE SERVER DOES.** Dressing a hero is a round-trip — the
/// server owns every legality rule and does the picking — so between the click and the
/// reply there is nothing on screen that changed, and when the reply is *"nothing spare
/// beats what this hero already wears"* there is nothing on screen that changed afterwards
/// either. Reported from play as not being able to tell whether Equip best had been
/// clicked: a control whose most common outcome is invisible is indistinguishable from a
/// dead one, which is `UX-17`'s rule about pressing something and learning nothing.
///
/// So the click says so itself, immediately and locally, and the server's own words
/// overwrite it a moment later through the same notice line.
pub(crate) fn equip_best_click(
    rows: Query<&EquipBestButton, Added<Pressed>>,
    net: NonSend<NetRes>,
    mut notice: ResMut<Notice>,
    clock: Res<Time>,
) {
    for btn in &rows {
        net.0.equip_best(btn.member);
        notice.say("Dressing this hero from the spare gear...", clock.elapsed_secs_f64());
    }
}

pub(crate) fn main_menu_click(
    nav: Query<&NavButton, Added<Pressed>>,
    tabs: Query<&InventoryTabButton, Added<Pressed>>,
    panes: Query<&PaneButton, Added<Pressed>>,
    mut menu: ResMut<MainMenu>,
    mut picker: ResMut<EquipPicker>,
    mut equip_sel: ResMut<EquipSelection>,
) {
    for NavButton(section) in &nav {
        menu.open_tab(*section);
        picker.category = None;
    }
    for InventoryTabButton(tab) in &tabs {
        menu.open_tab(*tab);
        picker.category = None;
    }
    for btn in &panes {
        menu.in_nav = false;
        menu.member = btn.member;
        equip_sel.hero_slot = btn.member;
        menu.pane = Some(btn.pane);
        menu.cursor = 0;
        picker.category = None;
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn town_shows_the_party_picked_and_not_the_one_last_taken_down() {
        let two = |a: &str, b: &str| [a.to_string(), b.to_string()];
        let mut last = super::hero_in_town("Ada".into(), "explorer".into(), true);
        (last.level, last.max_hp, last.hp) = (14, 90, 0);
        let names = two("Ada", "");
        let now = super::town_party(&two("explorer", "hunter"), &names, &[last]).expect("a new party");
        let who: Vec<_> = now.iter().map(|h| (h.name.as_str(), h.class_key.as_str(), h.level)).collect();
        assert_eq!(who, [("Ada", "explorer", 1), ("Hero 2", "hunter", 1)]);
        assert!(now[0].back_row && !now[0].fallen(), "nobody is dead in town");
        assert!(super::town_party(&two("explorer", "hunter"), &names, &now).is_none());
        let swapped = super::town_party(&two("psyker", "hunter"), &names, &now).expect("a class was changed");
        assert_eq!(swapped[0].class_key, "psyker");
    }

    #[test]
    fn the_map_offers_only_what_can_be_done_where_you_are() {
        use super::{map_rows, visible_sections, MapRowKind, MenuSection, Place};
        let owned = ["class_hunter".to_string()];
        assert!(!visible_sections(&owned, Place::Town).contains(&MenuSection::Map));
        let structures = |place| {
            map_rows(&crate::RunBackpack::default(), &[], place)
                .iter()
                .filter(|r| !matches!(r.kind, MapRowKind::ReturnToTown | MapRowKind::Station(_)))
                .count()
        };
        assert!(visible_sections(&owned, Place::Delve).contains(&MenuSection::Map));
        assert_eq!(structures(Place::Delve), 0, "nothing can be raised in a delve");
        assert!(structures(Place::World) > 0);
    }

    /// GR-5's free-the-off-hand-first rule reaches the rows the player actually clicks.
    /// It was computed by a helper whose only caller was its own unit test, while the
    /// live menu hardcoded `free_first: None` — so picking up a two-hander with a shield
    /// on took a 409 instead of putting the shield away.
    #[test]
    fn a_two_hander_row_knows_which_off_hand_it_displaces() {
        let piece = |id: &str, slot: &str, family: &str, worn: Option<usize>| GearLine {
            gear_id: id.into(),
            name: id.into(),
            slot: slot.into(),
            class_key: String::new(),
            insurance: "insured".into(),
            family: family.into(),
            armor_weight: String::new(),
            tier: 1,
            equipped_hero_slot: worn,
            max_durability: 20,
            base_max_durability: 20,
            atk_bonus: 2,
            def_bonus: 2,
            spd_bonus: 0,
            affixes: Vec::new(),
            unique_key: String::new(),
            set_key: String::new(),
            reroll_cost: 3,
            ..Default::default()
        };
        let shield = piece("shield-1", "off_hand", "shield", Some(1));
        let spear = piece("spear-1", "main_hand", "spear", None);
        let sword = piece("sword-1", "main_hand", "sword", None);
        let pool = vec![shield.clone()];

        assert_eq!(
            off_hand_in_the_way(&pool, &spear, 1).as_deref(),
            Some("shield-1"),
            "a two-hander must name the off-hand it displaces"
        );
        assert!(off_hand_in_the_way(&pool, &sword, 1).is_none(), "one-handers displace nothing");
        assert!(
            off_hand_in_the_way(&pool, &spear, 0).is_none(),
            "another hero's off-hand is not in the way"
        );
    }

    use super::*;

    #[test]
    fn the_cascade_closes_one_column_at_a_time() {
        let mut m = MainMenu {
            section: Some(MenuSection::Party),
            in_nav: false,
            member: 2,
            pane: Some(MenuPane::Abilities),
            cursor: 4,
            item_kind: None,
        };
        assert_eq!(m.depth(), 2);
        assert!(m.back());
        assert_eq!(m.depth(), 1, "Back should close the third column, not both");
        assert_eq!(m.cursor, 0, "the cursor belongs to the column, not the menu");
        assert_eq!(m.member, 2, "stepping back must not forget which hero");
        assert!(m.back());
        assert_eq!(m.depth(), 0);
        // Nothing left to close: the caller shuts the whole menu.
        assert!(!m.back());
    }

    #[test]
    fn a_rank_rides_beside_the_class_and_a_class_without_an_order_shows_none() {
        assert_eq!(class_and_rank("phoenix_guard", 1), "Phoenix Guard - Initiate");
        assert_eq!(class_and_rank("phoenix_guard", 255), "Phoenix Guard - Apotheosis");
        // The Resonant has no order, so it is just a class — no empty separator.
        assert_eq!(class_and_rank("resonant", 40), class_display("resonant"));
    }

    #[test]
    fn every_section_is_reachable_from_the_nav() {
        // The nav renders `ALL` and opening a row indexes into it, so a variant
        // missing from `ALL` is a column no player can ever reach.
        for s in [
            MenuSection::Items,
            MenuSection::Equipment,
            MenuSection::Materials,
            MenuSection::Party,
            MenuSection::Tactics,
            MenuSection::Map,
            MenuSection::Guide,
            MenuSection::Look,
            MenuSection::Sound,
        ] {
            assert!(MenuSection::ALL.contains(&s.nav()), "{s:?} is off the nav");
            assert!(!s.label().is_empty());
        }
    }

    #[test]
    fn the_party_inventory_holds_items_equipment_and_materials_as_tabs() {
        let mut app = App::new();
        app.insert_resource(MainMenu { section: Some(MenuSection::Items), cursor: 2, ..default() });
        app.init_resource::<EquipPicker>();
        app.init_resource::<EquipSelection>();
        app.add_systems(Update, main_menu_click);
        for tab in [MenuSection::Equipment, MenuSection::Materials, MenuSection::Items] {
            assert!(!MenuSection::ALL.contains(&tab) || tab == MenuSection::Items);
            app.world_mut().spawn((InventoryTabButton(tab), Pressed));
            app.update();
            let menu = app.world().resource::<MainMenu>();
            assert_eq!((menu.section, menu.cursor), (Some(tab), 0));
        }
    }

    #[test]
    fn the_guide_names_a_key_and_what_it_does_on_every_row() {
        assert!(!GUIDE.is_empty());
        for (heading, rows) in GUIDE {
            assert!(!heading.is_empty());
            assert!(!rows.is_empty(), "{heading} lists nothing");
            for (key, what) in rows {
                assert!(!key.is_empty() && !what.is_empty(), "{heading} has a half-row");
            }
        }
    }

    /// The Den's board appears when the Den does. Nothing in this menu advertises what
    /// has not been earned, so a locked Quests row would break the panel's own rule.
    #[test]
    fn quests_appears_with_the_hunter_and_not_before() {
        let none: Vec<String> = Vec::new();
        assert!(!visible_sections(&none, Place::World).contains(&MenuSection::Quests));
        assert_eq!(visible_sections(&none, Place::World).len(), MenuSection::ALL.len() - 1);

        let owned = vec!["class_explorer".to_string(), "class_hunter".to_string()];
        let with = visible_sections(&owned, Place::World);
        assert!(with.contains(&MenuSection::Quests));
        assert_eq!(with.len(), MenuSection::ALL.len());
        // Order is the nav's own order either way, so a row never moves under the cursor.
        assert_eq!(with, MenuSection::ALL.to_vec());
        let expected: Vec<MenuSection> =
            MenuSection::ALL.iter().copied().filter(|s| *s != MenuSection::Quests).collect();
        assert_eq!(visible_sections(&none, Place::World), expected);
    }

    #[test]
    fn the_guide_column_is_reading_only() {
        // Nothing to select, so `column_len` is 0 — the cursor arithmetic in
        // `main_menu_input` divides by it, and only its `.max(1)` keeps that safe.
        let menu = MainMenu { section: Some(MenuSection::Guide), ..default() };
        let len = column_len(
            &menu,
            &PartyRoster::default(),
            &AccountHeroNames::default(),
            &InventoryData::default(),
            &RunBackpack::default(),
            &EquipPicker::default(),
            &RunGearData::default(),
            Place::World,
        );
        assert_eq!(len, 0);
        assert_eq!(len.max(1), 1, "the guard the cursor relies on");
    }
}

#[cfg(test)]
mod build_row_tests {
    use super::*;

    fn bag(items: &[(&str, i32)]) -> RunBackpack {
        RunBackpack {
            items: items.iter().map(|(k, q)| ((*k).to_string(), *q)).collect(),
            ..Default::default()
        }
    }

    /// **Each row asks about its OWN material.** A bag of masonry lights up the anchor and
    /// dims the palisade, and a bag of timber does the opposite. The old code asked for ore
    /// on every row, so after BD-1 it was wrong in BOTH directions: stone in the bag showed
    /// "no ore carried" on a build the server would have accepted, and ore in the bag lit up
    /// a row the server would refuse.
    #[test]
    fn a_build_row_asks_for_the_material_it_is_made_of() {
        let stone_only = bag(&[("river_granite", 9)]);
        let wood_only = bag(&[("heartoak_log", 9)]);
        for def in meld_proto::structures::STRUCTURES {
            let (with_stone, tint_stone) = build_row(def, &stone_only);
            let (with_wood, tint_wood) = build_row(def, &wood_only);
            match def.material {
                meld_proto::materials::MaterialClass::Stone => {
                    assert!(with_stone.contains("river_granite"), "{}: {with_stone}", def.key);
                    assert_eq!(tint_stone, glass::TEXT, "{} should be live on stone", def.key);
                    assert!(with_wood.contains("no stone carried"), "{}: {with_wood}", def.key);
                    assert_eq!(tint_wood, glass::DIM, "{} should be dim on wood", def.key);
                }
                meld_proto::materials::MaterialClass::Wood => {
                    assert!(with_wood.contains("heartoak_log"), "{}: {with_wood}", def.key);
                    assert_eq!(tint_wood, glass::TEXT, "{} should be live on wood", def.key);
                    assert!(with_stone.contains("no wood carried"), "{}: {with_stone}", def.key);
                    assert_eq!(tint_stone, glass::DIM, "{} should be dim on stone", def.key);
                }
                other => panic!("{} is built from {other:?}, which is not structural", def.key),
            }
        }
    }

    /// ORE never pays for a building any more, and the row must say so. This is the exact
    /// regression: `carried_for(.., "smith")` would have found this bag and lit every row.
    #[test]
    fn a_bag_of_ore_does_not_light_up_a_single_build_row() {
        let ore = bag(&[("heartoak_bark", 40), ("dune_iron", 40)]);
        for def in meld_proto::structures::STRUCTURES {
            let (label, tint) = build_row(def, &ore);
            assert_eq!(tint, glass::DIM, "{} lit up for a bag of ore: {label}", def.key);
            assert!(label.contains("carried"), "{}: {label}", def.key);
        }
    }

    /// The DEEPEST stack is what a row reports, matching what the server will actually
    /// spend (`building::affordable_kind`). A menu naming the shallow stock while the
    /// server spends the deep stock is a menu that lies about your bag.
    #[test]
    fn a_row_names_the_stock_the_server_will_spend() {
        let both = bag(&[("heartoak_log", 9), ("bog_root_timber", 9)]);
        let wall = meld_proto::structures::structure("wall").unwrap();
        let (label, _) = build_row(wall, &both);
        assert!(label.contains("bog_root_timber"), "should name the deeper stock: {label}");
    }
}

#[cfg(test)]
mod map_row_tests {
    use super::*;

    /// The gear beside the party belongs to whoever the cursor is on, so pressing a slot has
    /// to open that hero and not the one opened last.
    #[test]
    fn a_slot_pressed_beside_the_party_opens_the_hero_it_belongs_to() {
        let mut app = App::new();
        app.init_resource::<EquipPicker>()
            .init_resource::<MainMenu>()
            .init_resource::<EquipSelection>()
            .add_systems(Update, crate::overlays::category_button_click);
        app.world_mut().spawn((CategoryButton { category: "head", member: 2 }, Pressed));
        app.update();
        let menu = app.world().resource::<MainMenu>();
        assert_eq!((menu.member, menu.pane), (2, Some(MenuPane::Equipment)));
        assert_eq!(app.world().resource::<EquipSelection>().hero_slot, 2);
        assert_eq!(app.world().resource::<EquipPicker>().category, Some("head"));
    }


    fn bag(items: &[(&str, i32)]) -> RunBackpack {
        RunBackpack {
            items: items.iter().map(|(k, q)| ((*k).to_string(), *q)).collect(),
            ..Default::default()
        }
    }

    fn row<'a>(rows: &'a [MapRow], kind: &MapRowKind) -> &'a MapRow {
        rows.iter().find(|r| &r.kind == kind).expect("that row should exist")
    }

    /// **BUILDING IS NOT LOCKED BEHIND A PROFESSION CLASS, AND STATIONS ARE.** The two sit
    /// next to each other in the same column, so it is an easy thing to be wrong about in
    /// either direction — and the server agrees with this: `building::raise` has no class
    /// check, while the station path maps `"smith" => CharacterClass::Smithwright`.
    ///
    /// It is deliberate rather than an oversight. An anchor is the co-op permanence verb —
    /// it is specifically exempt from the no-build-near-player rule so a party can plant one
    /// together, and anyone may repair one. Gating it on a class would mean a party without
    /// a Smithwright could not hold ground at all.
    #[test]
    fn raising_a_structure_is_not_locked_behind_a_profession_class() {
        // A party with NO Smithwright and NO Keeper, carrying both structural materials.
        let rows = map_rows(
            &bag(&[("heartoak_log", 9), ("river_granite", 9)]),
            &(["explorer", "psyker", "resonant", "hunter"]), Place::World);
        for def in meld_proto::structures::STRUCTURES {
            let r = row(&rows, &MapRowKind::Structure(def.key));
            assert!(
                r.live,
                "`{}` is dim for a party with no crafter, but the server would allow it: {}",
                def.key, r.label
            );
        }
        // …while the benches say who is missing.
        for (kind, who) in [("smith", "Smithwright"), ("alembic", "Keeper")] {
            let r = row(&rows, &MapRowKind::Station(kind));
            assert!(!r.live, "the {kind} bench should be dim with no {who}: {}", r.label);
            assert!(r.label.contains(who), "it should name the class it needs: {}", r.label);
        }
    }

    /// With the right crafter AND the right stock, the bench lights up — so the test above
    /// is proving a GATE rather than a row that is simply always dim.
    #[test]
    fn a_bench_lights_up_for_the_crafter_who_owns_it() {
        let rows = map_rows(
            &bag(&[("heartoak_bark", 9), ("bloom_herb", 9)]),
            &(["smithwright", "keeper"]), Place::World);
        assert!(row(&rows, &MapRowKind::Station("smith")).live, "a Smithwright with ore");
        assert!(row(&rows, &MapRowKind::Station("alembic")).live, "a Keeper with reagents");
    }

    /// Every structure in the registry gets a row, and each is lit only by ITS OWN material.
    /// This is the regression that shipped: the rows all asked for ore.
    #[test]
    fn each_structure_row_is_lit_only_by_its_own_material() {
        let crafters = ["explorer"];
        for def in meld_proto::structures::STRUCTURES {
            let own = meld_proto::materials::MATERIALS
                .iter()
                .find(|m| m.class == def.material)
                .expect("its material exists")
                .key;
            let other = meld_proto::materials::MATERIALS
                .iter()
                .find(|m| m.class.is_structural() && m.class != def.material)
                .expect("the other structural class exists")
                .key;

            let with_own = map_rows(&bag(&[(own, 9)]), &crafters, Place::World);
            assert!(row(&with_own, &MapRowKind::Structure(def.key)).live, "{} on {own}", def.key);

            let with_other = map_rows(&bag(&[(other, 9)]), &crafters, Place::World);
            assert!(
                !row(&with_other, &MapRowKind::Structure(def.key)).live,
                "{} lit up on {other}, which cannot pay for it",
                def.key
            );

            // And ore pays for NOTHING structural any more.
            let with_ore = map_rows(&bag(&[("heartoak_bark", 40)]), &crafters, Place::World);
            assert!(
                !row(&with_ore, &MapRowKind::Structure(def.key)).live,
                "{} lit up for a bag of ore",
                def.key
            );
        }
    }

    /// Going home needs the ITEM, and the row says so when you have none — the primary way
    /// out of a dive must be findable, including when you cannot use it.
    #[test]
    fn the_way_home_is_dim_without_a_portal() {
        let rows = map_rows(&bag(&[]), &(["explorer"]), Place::World);
        let r = row(&rows, &MapRowKind::ReturnToTown);
        assert!(!r.live);
        assert!(r.label.contains("none held"), "{}", r.label);
        let rows = map_rows(&bag(&[("town_portal", 2)]), &(["explorer"]), Place::World);
        assert!(row(&rows, &MapRowKind::ReturnToTown).live);
    }

    /// The column's rows and the cursor must agree about how many there are. `map_actions`
    /// indexes the cursor by row position, so a row added anywhere but the end used to shift
    /// what every key below it pressed.
    #[test]
    fn the_column_has_a_row_for_everything_it_can_do() {
        let rows = map_rows(&bag(&[]), &(["explorer"]), Place::World);
        assert_eq!(rows.len(), 1 + 2 + meld_proto::structures::STRUCTURES.len());
    }
}
