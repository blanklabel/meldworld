//! Who gives each hero its orders (TX-4), picked the way Dragon Quest does it: every hero has a
//! tactic, and "Follow orders" is the one where the player chooses. One table draws it, in a
//! fight and on the menu's **Tactics** page, and the server keeps it.

use bevy::prelude::*;
use bevy::ui::Pressed;
use bevy::ui_widgets::Button;
use meld_client::glass;
use meld_client::net::ClientCmd;
use meld_proto::tactics::{tactic_about, tactic_name, PartyTactics, Stance, Tactic, TACTICS};

use crate::menu::{MainMenu, MenuSection};
use crate::world_render::WorldAssets;
use crate::{AutoBattleButton, BattleData, LevelUpQueue, LootReport, NetRes};

#[derive(Resource)]
pub(crate) struct AutoBattle {
    pub(crate) party: PartyTactics,
    /// What [T] goes back to.
    before: PartyTactics,
    /// What the server has, once it has said. Nothing is sent before then, or an account's
    /// tactics would be overwritten by a client that has not heard them yet.
    kept: Option<PartyTactics>,
}

impl Default for AutoBattle {
    fn default() -> Self {
        let mut before = PartyTactics::default();
        before.set(None, Some(Stance::Steady));
        let party = if crate::flags::auto_battle_flag() { before } else { PartyTactics::default() };
        AutoBattle { party, before, kept: None }
    }
}

impl AutoBattle {
    fn any(&self) -> bool {
        self.party.heroes.iter().any(Option::is_some)
    }

    /// [T]: everybody follows orders, or goes back to the tactics they had before that.
    fn switch(&mut self) {
        if self.any() {
            self.before = self.party;
            self.party = PartyTactics::default();
        } else {
            self.party = self.before;
        }
    }

    pub(crate) fn told(&mut self, kept: PartyTactics) {
        if !crate::flags::auto_battle_flag() {
            self.kept = Some(kept);
            self.party = kept;
        }
    }
}

/// The table's rows are everyone, then each hero.
pub(crate) fn rows(heroes: usize) -> usize {
    1 + heroes.min(4)
}

/// The tactic a row shows: a hero's own, or what everyone has when they all have the same.
fn on_row(party: &PartyTactics, row: usize, heroes: usize) -> Option<Tactic> {
    match row.checked_sub(1) {
        Some(slot) => Some(party.of(slot)),
        None => {
            let first = party.of(0);
            (0..heroes.min(4)).all(|h| party.of(h) == first).then_some(first)
        }
    }
}

/// Left and right along a row. `false` leaves the key to whoever else wants it.
pub(crate) fn row_keys(keys: &ButtonInput<KeyCode>, auto: &mut ResMut<AutoBattle>, row: usize, heroes: usize) -> bool {
    let by = i32::from(keys.just_pressed(KeyCode::ArrowRight)) - i32::from(keys.just_pressed(KeyCode::ArrowLeft));
    if by == 0 || row >= rows(heroes) {
        return false;
    }
    let len = TACTICS.len() as i32;
    let at = on_row(&auto.party, row, heroes).and_then(|t| TACTICS.iter().position(|o| *o == t));
    let next = at.map_or(0, |at| (at as i32 + by).rem_euclid(len) as usize);
    auto.party.set(row.checked_sub(1), TACTICS[next]);
    true
}

/// The same keys on the menu's page.
pub(crate) fn menu_keys(keys: &ButtonInput<KeyCode>, menu: &MainMenu, auto: &mut ResMut<AutoBattle>, heroes: usize) -> bool {
    menu.section == Some(MenuSection::Tactics) && !menu.in_nav && row_keys(keys, auto, menu.cursor, heroes)
}

#[derive(Component)]
pub(crate) struct Cell {
    row: usize,
    tactic: Tactic,
}

const NAME_W: f32 = 104.0;
const CELL_W: f32 = 70.0;

fn icon(tactic: Tactic) -> &'static str {
    match tactic {
        None => "ui_crown",
        Some(Stance::Steady) => "ui_party",
        Some(Stance::AllOut) => "sword",
        Some(Stance::Careful) => "shield",
        Some(Stance::Save) => "ui_bag",
    }
}

/// The table, with `cursor` the row the keys are on.
pub(crate) fn table(col: &mut ChildSpawnerCommands, party: &PartyTactics, names: &[String], cursor: Option<usize>, wa: Option<&WorldAssets>) {
    let line = || Node { align_items: AlignItems::Center, column_gap: Val::Px(2.0), ..default() };
    let cell = |w: f32| Node { width: Val::Px(w), flex_shrink: 0.0, justify_content: JustifyContent::Center, ..default() };
    col.spawn(line()).with_children(|head| {
        head.spawn(cell(NAME_W));
        for t in TACTICS {
            head.spawn(cell(CELL_W)).with_child((glass::text(tactic_name(t), 14.0, glass::DIM), TextLayout::justify(Justify::Center)));
        }
    });
    for (row, name) in std::iter::once("Everyone").chain(names.iter().map(String::as_str)).enumerate().take(rows(names.len())) {
        let now = on_row(party, row, names.len());
        col.spawn(line()).with_children(|r| {
            let ink = if cursor == Some(row) { glass::TITLE } else { glass::TEXT };
            r.spawn(Node { justify_content: JustifyContent::FlexStart, ..cell(NAME_W) }).with_child(glass::text(name, 16.0, ink));
            for t in TACTICS {
                r.spawn(cell(CELL_W)).with_children(|c| {
                    c.spawn((Button, Cell { row, tactic: t }, glass::chip_sized(now == Some(t), Val::Px(CELL_W - 6.0))))
                        .with_children(|c| crate::icons::spawn_icon(c, wa, icon(t), 24.0));
                });
            }
        });
    }
    let about = on_row(party, cursor.unwrap_or(0), names.len()).map_or("Each hero has their own.", tactic_about);
    col.spawn(glass::text(about, 15.0, glass::TEXT));
}

/// The table as it is opened in a fight. Nothing waits for it: the fight goes on.
#[derive(Resource, Default)]
pub(crate) struct TacticsPanel {
    pub(crate) open: bool,
    row: usize,
}

#[derive(Component)]
pub(crate) struct TacticsPanelRoot;

#[derive(Component)]
pub(crate) struct TacticsButton;

/// [G] or its button opens and closes the table in a fight; [T] or its button takes everybody
/// back, or hands them over again.
pub(crate) fn fight_keys(
    keys: Res<ButtonInput<KeyCode>>,
    opened: Query<(), (With<TacticsButton>, Added<Pressed>)>,
    switched: Query<(), (With<AutoBattleButton>, Added<Pressed>)>,
    battle: Res<BattleData>,
    mut panel: ResMut<TacticsPanel>,
    mut auto: ResMut<AutoBattle>,
) {
    if keys.just_pressed(KeyCode::KeyT) || !switched.is_empty() {
        auto.switch();
    }
    if keys.just_pressed(KeyCode::KeyG) || !opened.is_empty() {
        panel.open = !panel.open;
        return;
    }
    if !panel.open {
        return;
    }
    let heroes = battle.your_ids.len();
    if row_keys(&keys, &mut auto, panel.row, heroes) {
        return;
    }
    let by = i32::from(keys.just_pressed(KeyCode::ArrowDown)) - i32::from(keys.just_pressed(KeyCode::ArrowUp));
    if by != 0 {
        panel.row = (panel.row as i32 + by).rem_euclid(rows(heroes) as i32) as usize;
    }
    if [KeyCode::Escape, KeyCode::Enter, KeyCode::Space].iter().any(|k| keys.just_pressed(*k)) {
        panel.open = false;
    }
}

fn cell_click(pressed: Query<&Cell, Added<Pressed>>, mut auto: ResMut<AutoBattle>, mut panel: ResMut<TacticsPanel>, mut menu: ResMut<MainMenu>) {
    for c in &pressed {
        auto.party.set(c.row.checked_sub(1), c.tactic);
        panel.row = c.row;
        if menu.section == Some(MenuSection::Tactics) {
            menu.in_nav = false;
            menu.cursor = c.row;
        }
    }
}

/// The two buttons in the corner of a fight, and the table above them while it is open.
pub(crate) fn draw_in_the_fight(
    mut commands: Commands,
    auto: Res<AutoBattle>,
    mut panel: ResMut<TacticsPanel>,
    report: Res<LootReport>,
    levelup: Res<LevelUpQueue>,
    battle: Res<BattleData>,
    existing: Query<Entity, With<TacticsPanelRoot>>,
    mut last: Local<Option<(PartyTactics, Option<usize>, Vec<String>)>>,
    wa: Option<Res<WorldAssets>>,
) {
    let shown = !battle.spectating && !crate::battle::results_showing(&report, &levelup);
    if panel.open && !shown {
        panel.open = false;
    }
    let names: Vec<String> = battle.your_ids.iter().map(|h| battle.hero_label(h)).collect();
    let want = shown.then(|| (auto.party, panel.open.then_some(panel.row), names));
    if want == *last && want.is_some() == !existing.is_empty() {
        return;
    }
    for e in &existing {
        commands.entity(e).despawn();
    }
    last.clone_from(&want);
    let Some((party, open, names)) = want else { return };
    let corner = Node {
        position_type: PositionType::Absolute,
        right: Val::Px(14.0),
        bottom: Val::Px(14.0),
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::FlexEnd,
        row_gap: Val::Px(8.0),
        ..default()
    };
    commands.spawn((TacticsPanelRoot, GlobalZIndex(60), corner)).with_children(|c| {
        if let Some(row) = open {
            c.spawn(glass::panel(Val::Auto)).with_children(|p| table(p, &party, &names, Some(row), wa.as_deref()));
        }
        c.spawn(Node { column_gap: Val::Px(8.0), ..default() }).with_children(|b| {
            b.spawn((Button, TacticsButton, glass::chip(open.is_some())))
                .with_child(glass::text("Tactics [G]", 15.0, glass::TEXT));
            let by_self = (0..names.len()).filter(|h| party.of(*h).is_some()).count();
            let label = match by_self {
                0 => "Auto-battle: off [T]".to_string(),
                n if n == names.len() => "Auto-battle: on [T]".to_string(),
                n => format!("Auto-battle: {n} of {} [T]", names.len()),
            };
            b.spawn((Button, AutoBattleButton, glass::chip(by_self > 0)))
                .with_child(glass::text(label, 15.0, if by_self > 0 { glass::GOOD } else { glass::TEXT }));
        });
    });
}

fn keep(mut auto: ResMut<AutoBattle>, net: NonSend<NetRes>) {
    if auto.kept.is_some_and(|k| k != auto.party) {
        net.0.send(ClientCmd::SetTactics(auto.party));
        auto.kept = Some(auto.party);
    }
}

pub(crate) struct TacticsPlugin;

impl Plugin for TacticsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<AutoBattle>().init_resource::<TacticsPanel>()
            .add_systems(Update, (cell_click, keep).chain())
            .add_systems(OnExit(crate::Screen::Battle), |mut panel: ResMut<TacticsPanel>| *panel = default());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_OUT: Tactic = Some(Stance::AllOut);
    const STEADY: Tactic = Some(Stance::Steady);

    #[test]
    fn t_takes_everybody_back_and_then_hands_them_over_as_they_were() {
        let mut auto = AutoBattle::default();
        auto.switch();
        assert_eq!(auto.party.heroes, [STEADY; 4], "the first time, everybody is steady");
        auto.party.set(Some(1), None);
        auto.party.set(Some(2), ALL_OUT);
        auto.switch();
        assert!(!auto.any());
        auto.switch();
        assert_eq!(auto.party.heroes, [STEADY, None, ALL_OUT, STEADY]);
    }

    #[test]
    fn the_arrows_change_one_hero_or_everybody() {
        #[derive(Resource)]
        struct Row(usize);
        let mut app = App::new();
        app.init_resource::<AutoBattle>().init_resource::<ButtonInput<KeyCode>>().insert_resource(Row(2));
        app.add_systems(Update, |keys: Res<ButtonInput<KeyCode>>, mut auto: ResMut<AutoBattle>, row: Res<Row>| {
            row_keys(&keys, &mut auto, row.0, 3);
        });
        let mut press = |key: KeyCode, row: usize| {
            app.insert_resource(Row(row));
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.reset_all();
            keys.press(key);
            app.update();
            app.world().resource::<AutoBattle>().party.heroes
        };
        assert_eq!(press(KeyCode::ArrowRight, 2), [None, STEADY, None, None]);
        assert_eq!(press(KeyCode::ArrowDown, 2), [None, STEADY, None, None]);
        assert_eq!(press(KeyCode::ArrowRight, 0), [None; 4], "a mixed party starts from the first tactic");
        assert_eq!(press(KeyCode::ArrowRight, 0), [STEADY; 4]);
        assert_eq!(press(KeyCode::ArrowLeft, 0), [None; 4]);
        assert_eq!(press(KeyCode::ArrowRight, 4), [None; 4], "there is no fourth hero");
    }

    #[test]
    fn what_the_account_kept_replaces_what_the_game_started_with() {
        let mut auto = AutoBattle::default();
        let kept = PartyTactics { heroes: [ALL_OUT, None, None, None] };
        auto.told(kept);
        assert_eq!((auto.party, auto.kept), (kept, Some(kept)));
    }

    #[test]
    fn every_tactic_has_its_own_picture() {
        for (i, t) in TACTICS.iter().enumerate() {
            assert!(!crate::icons::filled(icon(*t)).is_empty());
            assert!(TACTICS[..i].iter().all(|o| icon(*o) != icon(*t)));
        }
    }
}
