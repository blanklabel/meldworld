//! Onboarding: the town welcome tour (shown once in Last City) and the
//! first-dive briefing (shown once on a brand-new account's first real run).
//! Both gate on `Tutorial.loaded` (set once `onboarding.status` lands from the
//! server) so a returning player never sees a one-frame flash of first-timer
//! UI while their real "already seen it" flags are still in flight.

use bevy::ui_widgets::Button;
use bevy::ui::Pressed;
use meld_client::glass;
use meld_client::net::{ClientCmd, Net};

use super::*;

// ------------------------------------------------------------- town tour ---

/// The step that points at the list of districts, and the one that points at the buttons
/// under it. `city::render_travel_column` lights the edge of whichever it is.
pub(crate) const TRAVEL_COLUMN_STEP: u8 = 2;
pub(crate) const TAP_ACTION_BAR_STEP: u8 = 3;

struct TourStep {
    caption: &'static str,
}

const TOUR_STEPS: [TourStep; 6] = [
    // Steps 0-1: the two welcome pages (their own layout, not caption-driven).
    TourStep { caption: "" },
    TourStep { caption: "" },
    TourStep {
        caption: "This is your travel list — tap a district (or press its number) to walk straight to it.",
    },
    TourStep {
        caption: "What needs no walk is down here: Delve, Co-op and Exit. Your gear, party and look are in the Menu, bottom right.",
    },
    // Step 4: the "Tutorial" tip card (its own layout).
    TourStep { caption: "" },
    // Step 5: the "Got it!" card.
    TourStep { caption: "" },
];

/// Marks the tour's centred card (scrim + panel) — despawned/rebuilt each step.
#[derive(Component)]
pub(crate) struct TownTourRoot;
/// The "don't show this tutorial again" toggle, present on both welcome pages
/// (steps 0-1).
#[derive(Component)]
pub(crate) struct TourSkipCheckbox;
/// Advance/finish (label reads "Next", or "Done" on the last).
#[derive(Component)]
pub(crate) struct TourAdvanceBtn;
/// Step back one (hidden on step 0 — nothing to go back to).
#[derive(Component)]
pub(crate) struct TourBackBtn;

/// Immediate-mode despawn/rebuild each changed step. Arms itself the moment
/// the server sync has landed for an account that hasn't seen the tour yet.
/// The two steps that point at the menu draw nothing there themselves.
pub(crate) fn render_town_tour(
    mut commands: Commands,
    mut tutorial: ResMut<Tutorial>,
    city: Res<CityUi>,
    session: Res<Session>,
    unlocks: Res<crate::UnlocksRes>,
    card_q: Query<Entity, With<TownTourRoot>>,
) {
    // AUTOPLAY NEVER SEES THE TOUR. It is a modal card that swallows the dive key, and
    // autoplay cannot press the button that dismisses it — so every autoplay launch sat in
    // the hub forever, which made screenshotting anything past town impossible on the
    // embedded build (an in-memory account is always a fresh one, so the tour always fires).
    // The tour is for a person; autoplay is an instrument — and so is `MELD_YARD`, which
    // asks for the party screen and got this card centred on top of it.
    if crate::flags::autoplay_flag()
        || crate::flags::yard_preview_flag()
        || crate::flags::wall_preview_flag()
        || crate::flags::hunts_preview_flag()
        || crate::flags::city_at_flag().is_some()
    {
        tutorial.town_step = None;
        tutorial.town_seen = true;
    } else if tutorial.loaded
        && !tutorial.town_seen
        && tutorial.town_step.is_none()
        && unlocks.loaded
        && !session.entered
    {
        tutorial.town_step = Some(0);
    }
    let Some(step_idx) = tutorial.town_step else {
        for e in &card_q {
            commands.entity(e).despawn();
        }
        return;
    };
    let step = &TOUR_STEPS[step_idx as usize];
    // Defensive: don't point at the travel column while it's hidden (a
    // shop/craft/board/hunts/party panel open, or a run underway) — wait
    // rather than despawn, so the tour simply resumes once it's visible again.
    if (step_idx == TRAVEL_COLUMN_STEP || step_idx == TAP_ACTION_BAR_STEP)
        && (city.party_open
            || city.shop_open
            || city.craft_open
            || city.board_open
            || city.hunts_open
            || city.guild_open
            || city.library_open
            || session.entered)
    {
        return;
    }
    for e in &card_q {
        commands.entity(e).despawn();
    }

    commands
        .spawn((TownTourRoot, GlobalZIndex(1000), glass::scrim()))
        .with_children(|root| {
            root.spawn(glass::panel_capped(Val::Percent(90.0), Val::Px(440.0)))
                .with_children(|p| match step_idx {
                    0 => spawn_welcome_page(
                        p,
                        Some("Welcome to Meldworld"),
                        "This is your hub — where you'll spend your time between dives, away from the grind for gear and items.",
                        tutorial.skip_checked,
                        0,
                    ),
                    1 => spawn_welcome_page(
                        p,
                        Some("Controls"),
                        "WASD moves you, [E] interacts with a district and goes down a delve, [Enter] accepts. Every control here is also listed in the pause menu — nothing here is hidden.",
                        tutorial.skip_checked,
                        1,
                    ),
                    4 => spawn_tutorial_tip_card(p),
                    5 => spawn_gotit_card(p),
                    _ => spawn_step_card(p, step.caption, step_idx),
                });
        });
}

/// The card's buttons only work in town, so one left up would cover the run with no way to
/// close it. An unfinished tour starts over at the next homecoming.
pub(crate) fn put_the_town_tour_away(
    mut commands: Commands,
    mut tutorial: ResMut<Tutorial>,
    cards: Query<Entity, With<TownTourRoot>>,
) {
    tutorial.town_step = None;
    for e in &cards {
        commands.entity(e).despawn();
    }
}

/// One of the two welcome pages: an optional title, a body line, the skip
/// checkbox (present on both pages), and the Back/Next row.
fn spawn_welcome_page(
    p: &mut ChildSpawnerCommands,
    title: Option<&str>,
    body: &str,
    skip_checked: bool,
    step_idx: u8,
) {
    if let Some(title) = title {
        p.spawn(glass::text(title.to_string(), 20.0, glass::TITLE));
        p.spawn(glass::divider());
    }
    p.spawn(glass::text(body.to_string(), 14.0, glass::TEXT));
    p.spawn(Node {
        flex_direction: FlexDirection::Row,
        align_items: AlignItems::Center,
        column_gap: Val::Px(8.0),
        margin: UiRect::top(Val::Px(4.0)),
        ..default()
    })
    .with_children(|row| {
        row.spawn((Button, TourSkipCheckbox, glass::chip(skip_checked)))
            .with_children(|b| {
                b.spawn(glass::text(if skip_checked { "[x]" } else { "[ ]" }, 13.0, glass::TEXT));
            });
        row.spawn(glass::text("Don't show this tutorial again", 13.0, glass::DIM));
    });
    spawn_nav_row(p, step_idx > 0, "Next");
}

fn spawn_step_card(p: &mut ChildSpawnerCommands, caption: &str, step_idx: u8) {
    p.spawn(glass::text(caption.to_string(), 15.0, glass::TEXT));
    spawn_nav_row(p, step_idx > 0, "Next");
}

fn spawn_tutorial_tip_card(p: &mut ChildSpawnerCommands) {
    p.spawn(glass::text("The way out", 20.0, glass::TITLE));
    p.spawn(glass::divider());
    p.spawn(glass::text(
        "The Sunken Garden [9] is your first delve: short and gentle, and where you earn a second hero, the Hunter and the Resonant. The Underfold [8] goes deeper and harder. The Shifting Lands, through the gate to the north, are not open yet.",
        14.0,
        glass::TEXT,
    ));
    spawn_nav_row(p, true, "Next");
}

fn spawn_gotit_card(p: &mut ChildSpawnerCommands) {
    p.spawn(glass::text("You're all set", 20.0, glass::TITLE));
    p.spawn(glass::divider());
    p.spawn(glass::text(
        "Explore town, then take The Sunken Garden whenever you're ready to delve.",
        14.0,
        glass::TEXT,
    ));
    spawn_nav_row(p, true, "Done");
}

fn spawn_nav_row(p: &mut ChildSpawnerCommands, show_back: bool, onward: &str) {
    p.spawn(Node {
        flex_direction: FlexDirection::Row,
        column_gap: Val::Px(12.0),
        margin: UiRect::top(Val::Px(8.0)),
        justify_content: JustifyContent::FlexEnd,
        ..default()
    })
    .with_children(|row| {
        if show_back {
            row.spawn((Button, TourBackBtn, glass::chip(false)))
                .with_children(|b| {
                    b.spawn(glass::text("Back", 15.0, glass::TEXT));
                });
        }
        row.spawn((Button, TourAdvanceBtn, glass::chip(true)))
            .with_children(|b| {
                b.spawn(glass::text(onward, 15.0, glass::TITLE));
            });
    });
}

/// Checking the skip box (on either welcome page) and advancing finishes the
/// tour immediately rather than stepping forward — the only "skip" path, per
/// the spec (no separate Skip button). Shared by both the mouse and keyboard
/// paths.
fn tour_advance(tutorial: &mut Tutorial, net: &Net) {
    let step = tutorial.town_step.unwrap_or(0);
    let last = step + 1 >= TOUR_STEPS.len() as u8;
    if tutorial.skip_checked || last {
        tutorial.town_step = None;
        tutorial.town_seen = true;
        net.send(ClientCmd::OnboardingTownSeen);
    } else {
        tutorial.town_step = Some(step + 1);
    }
}

fn tour_back(tutorial: &mut Tutorial) {
    let step = tutorial.town_step.unwrap_or(0);
    tutorial.town_step = Some(step.saturating_sub(1));
}

/// Next/Back/Got-it clicks.
pub(crate) fn tour_buttons(
    mut tutorial: ResMut<Tutorial>,
    net: NonSend<NetRes>,
    advance_q: Query<(), (With<TourAdvanceBtn>, Added<Pressed>)>,
    back_q: Query<(), (With<TourBackBtn>, Added<Pressed>)>,
) {
    if !advance_q.is_empty() {
        tour_advance(&mut tutorial, &net.0);
        return;
    }
    if !back_q.is_empty() {
        tour_back(&mut tutorial);
    }
}

/// Keyboard twin of `tour_buttons`: Enter/Space advances (or finishes, matching
/// the button's own rule), Backspace steps back — the same keys/roles
/// `battle.rs`'s command menu uses for its own Enter-selects/Backspace-backs-out.
pub(crate) fn tour_keyboard(
    keys: Res<ButtonInput<KeyCode>>,
    mut tutorial: ResMut<Tutorial>,
    net: NonSend<NetRes>,
) {
    if tutorial.town_step.is_none() {
        return;
    }
    if keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space) {
        tour_advance(&mut tutorial, &net.0);
    } else if keys.just_pressed(KeyCode::Backspace) {
        tour_back(&mut tutorial);
    }
}

/// Toggles the "don't show this tutorial again" checkbox.
pub(crate) fn tour_checkbox_click(
    mut tutorial: ResMut<Tutorial>,
    q: Query<(), (With<TourSkipCheckbox>, Added<Pressed>)>,
) {
    if !q.is_empty() {
        // `render_town_tour` rebuilds every frame regardless, so this flips
        // the checkbox glyph on the very next frame without any extra signal.
        tutorial.skip_checked = !tutorial.skip_checked;
    }
}

// ---------------------------------------------------------- first dive -----

/// Marks the first-dive briefing's card.
#[derive(Component)]
pub(crate) struct FirstRunPopupRoot;
/// Its single dismiss button.
#[derive(Component)]
pub(crate) struct FirstRunDismissBtn;

/// A single static card, modelled on `overlays::unlock_banner`: waits to be
/// dismissed (button or Space/Enter/Escape) rather than timing out. `run_seen`
/// and the C2S ack already happened at arm-time (`netglue.rs`'s `RunStarted`
/// handler), so dismissing here only clears the local "show it" flag.
///
/// Not gated on a screen: a creature can open a fight while the card is still up, and the
/// card must still close over the battle.
pub(crate) fn first_run_popup(
    mut commands: Commands,
    screen: Res<State<Screen>>,
    keys: Res<ButtonInput<KeyCode>>,
    mut tutorial: ResMut<Tutorial>,
    mut in_run: Local<bool>,
    dismiss_q: Query<(), (With<FirstRunDismissBtn>, Added<Pressed>)>,
    wa: Option<Res<crate::world_render::WorldAssets>>,
    root_q: Query<Entity, With<FirstRunPopupRoot>>,
) {
    // Same rule as the town tour above, and the same predicate: autoplay takes no
    // onboarding. Nobody is at the keyboard to dismiss this card, so it sat over a third
    // of every captured frame for the whole demo/screenshot run.
    if crate::flags::autoplay_flag() || crate::flags::yard_preview_flag() {
        tutorial.show_run_popup = false;
    }
    if popup_screen(screen.get()) {
        *in_run = true;
    } else if run_over(screen.get()) && std::mem::take(&mut *in_run) {
        tutorial.show_run_popup = false;
    }
    if !tutorial.show_run_popup {
        for e in &root_q {
            commands.entity(e).despawn();
        }
        return;
    }
    let dismiss = keys.just_pressed(KeyCode::Space)
        || keys.just_pressed(KeyCode::Enter)
        || keys.just_pressed(KeyCode::Escape)
        || !dismiss_q.is_empty();
    if dismiss {
        tutorial.show_run_popup = false;
        for e in &root_q {
            commands.entity(e).despawn();
        }
        return;
    }
    if root_q.is_empty() && popup_screen(screen.get()) {
        commands
            .spawn((FirstRunPopupRoot, GlobalZIndex(1000), glass::scrim()))
            .with_children(|root| {
                root.spawn(glass::panel_capped(Val::Percent(90.0), Val::Px(460.0)))
                    .with_children(|p| {
                        p.spawn(glass::text("Before You Dive", 20.0, glass::TITLE));
                        p.spawn(glass::divider());
                        crate::guide::speak(
                            p,
                            wa.as_deref(),
                            "I'm a gardener of the Open Flower, and I look after what is left of this place. I'll tell you what things are as you come to them.",
                            15.0,
                        );
                        for line in [
                            "It is hard on purpose, and hardest now. You start with a few Bloom Salves to heal with; good gear is what makes it easier.",
                            "Push as deep as you dare — gear and chits are the reward for the fights you win.",
                            "I won't let you die in here: if you all go down, I'll pick you up and tell you what went wrong. Nobody does that in the other delves, where falling loses you what the run found.",
                            "Every run starts fresh at hero level 1. What you loot from monsters is what keeps you alive further down.",
                            "New classes and party slots are earned permanently by playing — they're never lost to a bad run.",
                            "Only what you get home is kept: there is one way home, at the inn under floor 3. No Town Portal works down here.",
                        ] {
                            p.spawn(glass::text(line, 14.0, glass::TEXT));
                        }
                        p.spawn(Node {
                            justify_content: JustifyContent::FlexEnd,
                            margin: UiRect::top(Val::Px(8.0)),
                            ..default()
                        })
                        .with_children(|row| {
                            row.spawn((Button, FirstRunDismissBtn, glass::chip(true)))
                                .with_children(|b| {
                                    b.spawn(glass::text("Let's go", 15.0, glass::TITLE));
                                });
                        });
                    });
            });
    }
}

/// Where the first-run card may stand: wherever the run it belongs to is on screen.
fn popup_screen(screen: &Screen) -> bool {
    matches!(screen, Screen::Overworld | Screen::Battle)
}

/// Back from the run the card belonged to: it goes, unread or not. Asked only on the way
/// out of a run, since `run.started` can land while the city is still on screen.
fn run_over(screen: &Screen) -> bool {
    matches!(screen, Screen::City | Screen::Ended | Screen::Join | Screen::Lobby)
}

#[cfg(test)]
mod first_run_tests {
    use super::*;

    /// A fight that opens under the card must not strand it there, and a run that ends
    /// under it must take it down.
    #[test]
    fn the_first_run_card_outlives_a_fight_but_not_the_run() {
        assert!(popup_screen(&Screen::Overworld));
        assert!(popup_screen(&Screen::Battle), "a pack that reaches you mid-read opens a fight");
        for gone in [Screen::City, Screen::Ended, Screen::Join, Screen::Lobby] {
            assert!(!popup_screen(&gone) && run_over(&gone), "{gone:?} is no place for a dive's card");
        }
        assert!(
            !popup_screen(&Screen::Descending) && !run_over(&Screen::Descending),
            "the run starts under the descent screen: the card waits for it rather than going"
        );
    }

    #[test]
    fn a_new_account_sent_straight_down_leaves_the_town_card_behind() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin));
        app.insert_state(Screen::City);
        app.insert_resource(Tutorial { loaded: true, town_step: Some(1), ..default() });
        app.add_systems(OnExit(Screen::City), put_the_town_tour_away);
        app.world_mut().spawn(TownTourRoot);
        app.world_mut().resource_mut::<NextState<Screen>>().set(Screen::Descending);
        app.update();
        let world = app.world_mut();
        assert_eq!(world.query::<&TownTourRoot>().iter(world).count(), 0);
        let tutorial = world.resource::<Tutorial>();
        assert_eq!(tutorial.town_step, None);
        assert!(!tutorial.town_seen, "nobody read it, so town still owes it");
        assert!(include_str!("main.rs").contains("tutorial::put_the_town_tour_away,"));
    }
}

// ------------------------------------------------------ guided practice dive --
//
// The `[T]` dive's step-by-step walkthrough (`TutorialRun`), layered on top of
// real gameplay rather than static city UI. Unlike the town tour/briefing
// above, this is never persisted — see `TutorialRun`'s own doc comment.

/// The always-present, non-blocking coaching line for the walkthrough — ONE
/// fixed spot on screen (top-centre) across every step, including the Battle
/// screen, so the player never has to re-locate it. No scrim: this must never
/// block clicks on the world/HUD beneath it.
#[derive(Component)]
pub(crate) struct TutorialCaptionRoot;
/// The way past the Equip step for someone who does not want to.
#[derive(Component)]
pub(crate) struct TutorialSkipEquipBtn;

/// The coaching line for where the walkthrough is. `weapon_class` is the class that can
/// wear the chest's weapon.
fn caption_text(run: &TutorialRun, weapon_class: Option<&str>) -> Option<String> {
    let line = match run.step? {
        TutorialStep::Harvest if !run.harvested => {
            "Walk up to the glowing node and press [E] to gather it."
        }
        TutorialStep::Harvest => "Now open the chest the same way — walk up and press [E].",
        TutorialStep::Equip => {
            let who = weapon_class.map(class_name);
            return Some(format!(
                "Step 1 of 5: put on the chest's {} weapon. Press [C] to open your menu and \
                 follow the arrows.",
                who.as_deref().unwrap_or("new"),
            ));
        }
        TutorialStep::Fight => {
            "A creature is near — when the fight starts, press Attack (or click it) to strike."
        }
        TutorialStep::Dungeon => {
            "Next, the dungeon. Its door is the stone archway glowing violet (the blue one \
             takes you home). Walk up to it and press [E] to descend."
        }
        TutorialStep::Extract => {
            "When you are ready, bring it home: press [C], choose Map, then Return to town."
        }
        TutorialStep::Equipped | TutorialStep::Explain => return None,
    };
    Some(line.to_string())
}

/// `phoenix_guard` → `Phoenix Guard`.
fn class_name(key: &str) -> String {
    key.split('_')
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().chain(c).collect::<String>()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The Equip step becomes the "Equipped!" card the moment a piece of this run's loot is
/// worn. Skip, or a creature getting there first, goes straight on to the fight so the
/// battle explainer still plays.
pub(crate) fn finish_equip_step(
    mut tutorial_run: ResMut<TutorialRun>,
    run_gear: Res<RunGearData>,
    screen: Res<State<Screen>>,
    skip_q: Query<(), (With<TutorialSkipEquipBtn>, Added<Pressed>)>,
) {
    let step = tutorial_run.step;
    if !matches!(step, Some(TutorialStep::Equip | TutorialStep::Equipped)) {
        return;
    }
    if !skip_q.is_empty() || *screen.get() == Screen::Battle {
        tutorial_run.arm_fight();
    } else if step == Some(TutorialStep::Equip)
        && run_gear.gear.iter().any(|g| g.equipped_hero_slot.is_some())
    {
        tutorial_run.step = Some(TutorialStep::Equipped);
    }
}

/// The first fight of a guided dive plays the explainer whenever it comes, and the Fight
/// step is done when a fight is, however it was fought: auto battle gives its orders
/// without a command being pressed.
pub(crate) fn follow_tutorial_fight(
    mut tutorial_run: ResMut<TutorialRun>,
    screen: Res<State<Screen>>,
    mut in_fight: Local<bool>,
) {
    if !tutorial_run.guided || tutorial_run.step.is_none() {
        *in_fight = false;
        return;
    }
    let battling = *screen.get() == Screen::Battle;
    if battling && !*in_fight && !tutorial_run.fought && tutorial_run.battle_intro.is_none() {
        tutorial_run.battle_intro = Some(BattleIntroStep::TurnBar);
    } else if !battling && *in_fight {
        tutorial_run.fought = true;
        tutorial_run.battle_intro = None;
        if tutorial_run.step == Some(TutorialStep::Fight) {
            tutorial_run.step = Some(TutorialStep::Dungeon);
        }
    }
    *in_fight = battling;
}

// ----------------------------------------------------------- guided equipping --

/// Where the player is in putting the chest's weapon on, read off the menu itself so it
/// follows wherever they wander rather than counting their presses.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum EquipStage {
    OpenMenu,
    Party,
    Equipment,
    MainHand,
    Pick,
}

fn equip_stage(open: bool, menu: &MainMenu, picker: &EquipPicker, member: usize) -> EquipStage {
    if !open {
        EquipStage::OpenMenu
    } else if menu.section != Some(MenuSection::Party) {
        EquipStage::Party
    } else if menu.pane != Some(MenuPane::Equipment) || menu.member != member {
        EquipStage::Equipment
    } else if picker.category != Some("main_hand") {
        EquipStage::MainHand
    } else {
        EquipStage::Pick
    }
}

/// The chest's weapon, and the slot of the hero who can wear it.
fn equip_target<'a>(
    run_gear: &'a RunGearData,
    roster: &PartyRoster,
) -> Option<(&'a meld_client::net::GearLine, usize)> {
    let weapon = run_gear.gear.iter().find(|g| g.slot == "main_hand")?;
    let member = roster.heroes.iter().position(|h| h.class_key == weapon.class_key);
    Some((weapon, member.unwrap_or(0)))
}

/// The button the guide is pointing at.
#[derive(Component)]
pub(crate) struct GuideMark;
/// The arrow inside it.
#[derive(Component)]
pub(crate) struct GuideArrow(Entity);
/// The instruction in the menu's first column.
#[derive(Component)]
pub(crate) struct GuideCallout(EquipStage);

/// Light up the one button that moves the player on, and say what it is. Everything it
/// adds lives inside the menu, so it can never cover something the player needs.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn guide_equip(
    mut commands: Commands,
    tutorial_run: Res<TutorialRun>,
    overlay: Res<Overlay>,
    menu: Res<MainMenu>,
    picker: Res<EquipPicker>,
    run_gear: Res<RunGearData>,
    roster: Res<PartyRoster>,
    time: Res<Time>,
    buttons: (
        Query<(Entity, &NavButton)>,
        Query<(Entity, &PaneButton)>,
        Query<(Entity, &CategoryButton)>,
        Query<Entity, With<PickerBackButton>>,
        Query<(Entity, &GearButton)>,
        Query<(Entity, &crate::gear_card::GearRow)>,
    ),
    mut marked: Query<(Entity, &mut Outline), With<GuideMark>>,
    arrows: Query<(Entity, &GuideArrow)>,
    column: Query<Entity, With<MenuNavColumn>>,
    callouts: Query<(Entity, &GuideCallout)>,
) {
    let guiding = (tutorial_run.step == Some(TutorialStep::Equip))
        .then(|| equip_target(&run_gear, &roster))
        .flatten()
        .map(|(weapon, member)| {
            let open = overlay.kind == Some(OverlayKind::Inventory);
            (weapon, member, equip_stage(open, &menu, &picker, member))
        });
    let (nav, panes, categories, back, gear, rows) = &buttons;
    let target = guiding.and_then(|(weapon, member, stage)| match stage {
        EquipStage::OpenMenu => None,
        EquipStage::Party => nav.iter().find(|(_, b)| b.0 == MenuSection::Party).map(|(e, _)| e),
        EquipStage::Equipment => panes
            .iter()
            .find(|(_, b)| b.member == member && b.pane == MenuPane::Equipment)
            .map(|(e, _)| e),
        // Another slot's list is open: the way on is back out of it.
        EquipStage::MainHand if picker.category.is_some() => back.iter().next(),
        EquipStage::MainHand => {
            categories.iter().find(|(_, b)| b.category == "main_hand").map(|(e, _)| e)
        }
        EquipStage::Pick => {
            let put_on = gear.iter().find(|(_, b)| b.gear_id == weapon.gear_id).map(|(e, _)| e);
            put_on.or_else(|| rows.iter().find(|(_, r)| r.gear_id == weapon.gear_id).map(|(e, _)| e))
        }
    });

    let pulse = 0.5 + 0.5 * (time.elapsed_secs() * 5.0).sin();
    let glow = Color::srgba(1.0, 0.85, 0.2, 0.45 + 0.55 * pulse);
    for (e, mut outline) in &mut marked {
        if Some(e) == target {
            outline.color = glow;
        } else {
            commands.entity(e).remove::<(GuideMark, Outline)>();
        }
    }
    for (arrow, of) in &arrows {
        if Some(of.0) != target {
            commands.entity(arrow).despawn();
        }
    }
    if let Some(t) = target.filter(|t| !marked.contains(*t)) {
        commands
            .entity(t)
            .insert((GuideMark, Outline::new(Val::Px(3.0), Val::Px(2.0), glow)))
            .with_child((
                GuideArrow(t),
                Node { margin: UiRect::left(Val::Px(8.0)), ..default() },
                glass::text("\u{25C0}", 18.0, glass::TITLE),
            ));
    }

    // With the menu shut the caption does the talking.
    let wanted = guiding
        .map(|(weapon, _, stage)| (stage, weapon))
        .filter(|(stage, _)| *stage != EquipStage::OpenMenu)
        .zip(column.iter().next());
    for (callout, shown) in &callouts {
        if wanted.map(|((stage, _), _)| stage) != Some(shown.0) {
            commands.entity(callout).despawn();
        }
    }
    let Some(((stage, weapon), column)) = wanted else {
        return;
    };
    if callouts.iter().any(|(_, shown)| shown.0 == stage) {
        return;
    }
    let line = match stage {
        EquipStage::OpenMenu => return,
        EquipStage::Party => "Click Party.".to_string(),
        EquipStage::Equipment => {
            format!("Click Equipment under your {}.", class_name(&weapon.class_key))
        }
        EquipStage::MainHand if picker.category.is_some() => "Click Back.".to_string(),
        EquipStage::MainHand => "Click Main hand.".to_string(),
        EquipStage::Pick => format!("Click {}, then Put on.", weapon.name),
    };
    let number = stage as u8 + 1;
    commands.entity(column).with_children(|col| {
        col.spawn((
            GuideCallout(stage),
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(6.0),
                margin: UiRect::top(Val::Px(10.0)),
                ..default()
            },
        ))
        .with_children(|p| {
            p.spawn(glass::text(format!("Guided Dive - step {number} of 5"), 13.0, glass::DIM));
            p.spawn(glass::text(line, 17.0, glass::TITLE));
            p.spawn((Button, TutorialSkipEquipBtn, glass::chip(false)))
                .with_children(|b| {
                    b.spawn(glass::text("Skip", 13.0, glass::TEXT));
                });
        });
    });
}

/// Marks the "Equipped!" card.
#[derive(Component)]
pub(crate) struct EquippedCardRoot;
/// Its single button.
#[derive(Component)]
pub(crate) struct EquippedContinueBtn;

/// Says the weapon is on, over the menu where it was just put on. Dismissing it closes
/// that menu and sends the player on to the fight.
#[allow(clippy::too_many_arguments)]
pub(crate) fn equipped_card(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mut tutorial_run: ResMut<TutorialRun>,
    mut overlay: ResMut<Overlay>,
    mut picker: ResMut<EquipPicker>,
    run_gear: Res<RunGearData>,
    roster: Res<PartyRoster>,
    dismiss_q: Query<(), (With<EquippedContinueBtn>, Added<Pressed>)>,
    root_q: Query<Entity, With<EquippedCardRoot>>,
) {
    if tutorial_run.step != Some(TutorialStep::Equipped) {
        for e in &root_q {
            commands.entity(e).despawn();
        }
        return;
    }
    let dismiss = keys.just_pressed(KeyCode::Space)
        || keys.just_pressed(KeyCode::Enter)
        || keys.just_pressed(KeyCode::Escape)
        || !dismiss_q.is_empty();
    if dismiss {
        overlay.kind = None;
        picker.category = None;
        tutorial_run.arm_fight();
        for e in &root_q {
            commands.entity(e).despawn();
        }
        return;
    }
    if !root_q.is_empty() {
        return;
    }
    let Some((item, slot)) =
        run_gear.gear.iter().find_map(|g| g.equipped_hero_slot.map(|slot| (g, slot)))
    else {
        return;
    };
    let hero = roster.heroes.get(slot).map_or("your hero", |h| h.name.as_str());
    let line = format!("{} is now on {hero}: +{} atk.", item.name, item.atk_bonus);
    commands
        .spawn((EquippedCardRoot, GlobalZIndex(1000), glass::scrim()))
        .with_children(|root| {
            root.spawn(glass::panel_capped(Val::Percent(90.0), Val::Px(440.0)))
                // Solid: it sits over the menu's own text, which showed through the glass.
                .insert(BackgroundColor(Color::srgb(0.03, 0.045, 0.11)))
                .with_children(|p| {
                    p.spawn(glass::text("Equipped!", 22.0, glass::GOOD));
                    p.spawn(glass::divider());
                    p.spawn(glass::text(line, 15.0, glass::TEXT));
                    p.spawn(glass::text(
                        "Gear you find is worn the same way. Now head for that creature.",
                        14.0,
                        glass::TEXT,
                    ));
                    p.spawn(Node {
                        justify_content: JustifyContent::FlexEnd,
                        margin: UiRect::top(Val::Px(8.0)),
                        ..default()
                    })
                    .with_children(|row| {
                        row.spawn((Button, EquippedContinueBtn, glass::chip(true)))
                            .with_children(|b| {
                                b.spawn(glass::text("Continue", 15.0, glass::TITLE));
                            });
                    });
                });
        });
}

/// Where the guided dive's own always-on pieces sit: over the world, under the menu.
pub(crate) const COACHING_Z: i32 = 50;

pub(crate) fn render_tutorial_caption(
    mut commands: Commands,
    tutorial_run: Res<TutorialRun>,
    run_gear: Res<RunGearData>,
    perks: Res<PerksRes>,
    card_q: Query<Entity, With<TutorialCaptionRoot>>,
    mut shown: Local<Option<(String, bool)>>,
) {
    let weapon = run_gear.gear.iter().find(|g| g.slot == "main_hand");
    let caption = caption_text(&tutorial_run, weapon.map(|g| g.class_key.as_str()));
    let seeking = tutorial_run.step == Some(TutorialStep::Dungeon);
    // No Explorer, no map, so no word about one.
    let mapped = seeking && perks.0.explorer_map >= 1;
    // Rebuilt only when what it says changes: a button despawned every frame cannot be
    // pressed.
    let key = caption.clone().map(|c| (c, mapped));
    if *shown == key && card_q.is_empty() == caption.is_none() {
        return;
    }
    *shown = key;
    for e in &card_q {
        commands.entity(e).despawn();
    }
    let Some(caption) = caption else {
        return;
    };
    let skippable = tutorial_run.step == Some(TutorialStep::Equip);
    commands
        .spawn((
            TutorialCaptionRoot,
            GlobalZIndex(COACHING_Z),
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(12.0),
                left: Val::Px(0.0),
                right: Val::Px(0.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
        ))
        .with_children(|root| {
            root.spawn(glass::panel_capped(Val::Percent(70.0), Val::Px(420.0)))
                .with_children(|p| {
                    p.spawn(glass::text("Guided Dive", 12.0, glass::DIM));
                    p.spawn(glass::text(caption, 15.0, glass::TEXT));
                    if seeking {
                        door_picture(p, mapped);
                    }
                    if skippable {
                        p.spawn((Button, TutorialSkipEquipBtn, glass::chip(false)))
                            .with_children(|b| {
                                b.spawn(glass::text("Skip", 13.0, glass::TEXT));
                            });
                    }
                });
        });
}

/// What to look for: the door as it stands in the world, and its mark on the map.
fn door_picture(p: &mut ChildSpawnerCommands, mapped: bool) {
    p.spawn(Node {
        flex_direction: FlexDirection::Row,
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        column_gap: Val::Px(14.0),
        ..default()
    })
    .with_children(|row| {
        crate::portal_fx::badge(row, crate::portal_fx::Way::Delve, 64.0);
        if mapped {
            row.spawn(Node { width: Val::Px(16.0), height: Val::Px(19.0), ..default() })
                .with_children(|slot| {
                    crate::overworld::spawn_entrance_icon(slot, 8.0, 9.5, 16.0);
                });
            row.spawn(glass::text("on your minimap", 14.0, glass::DIM));
        }
    });
}

/// Marks the merged "What is a Dungeon?" / completion card.
#[derive(Component)]
pub(crate) struct TutorialExplainRoot;
/// Dismiss-and-continue: the dive carries on with no further walkthrough UI.
#[derive(Component)]
pub(crate) struct TutorialKeepGoingBtn;
/// Dismiss and channel a Town Portal back to Last City.
#[derive(Component)]
pub(crate) struct TutorialGoTownBtn;

/// Fires the dungeon-entry explanation the instant the client's dungeon
/// re-skin flips on (`DungeonSceneRes.active` false→true) while the
/// walkthrough is waiting on the Dungeon step. Tracked via a local edge
/// rather than `DungeonSceneRes.dirty`, which `world_render::manage_dungeon_scene`
/// consumes — reading it here would race against that system's own ordering.
///
/// This card doubles as the walkthrough's completion screen: dismissing it via
/// "Keep going" or "Go back to town" IS finishing the tutorial — there is no
/// separate "you have completed the tutorial" card stacked after it.
pub(crate) fn dungeon_explain_card(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    net: NonSend<NetRes>,
    mut tutorial_run: ResMut<TutorialRun>,
    scene: Res<crate::world_render::DungeonSceneRes>,
    mut was_active: Local<bool>,
    keep_q: Query<(), (With<TutorialKeepGoingBtn>, Added<Pressed>)>,
    town_q: Query<(), (With<TutorialGoTownBtn>, Added<Pressed>)>,
    root_q: Query<Entity, With<TutorialExplainRoot>>,
) {
    let just_entered = scene.active && !*was_active;
    *was_active = scene.active;
    if just_entered && tutorial_run.step == Some(TutorialStep::Dungeon) {
        tutorial_run.step = Some(TutorialStep::Explain);
    }
    if tutorial_run.step != Some(TutorialStep::Explain) {
        for e in &root_q {
            commands.entity(e).despawn();
        }
        return;
    }
    // Enter/Space/Escape all map to the safe, non-destructive default (Keep
    // going) — Go back to town costs a Town Portal and ends the tutorial, so
    // it requires an explicit click.
    let keep = keys.just_pressed(KeyCode::Space)
        || keys.just_pressed(KeyCode::Enter)
        || keys.just_pressed(KeyCode::Escape)
        || !keep_q.is_empty();
    let go_town = !town_q.is_empty();
    if keep || go_town {
        if go_town {
            net.0.send(ClientCmd::TownPortal);
            tutorial_run.step = None;
        } else {
            tutorial_run.step = Some(TutorialStep::Extract);
        }
        for e in &root_q {
            commands.entity(e).despawn();
        }
        return;
    }
    if root_q.is_empty() {
        commands
            .spawn((TutorialExplainRoot, GlobalZIndex(1000), glass::scrim()))
            .with_children(|root| {
                root.spawn(glass::panel_capped(Val::Percent(90.0), Val::Px(460.0)))
                    .with_children(|p| {
                        p.spawn(glass::text("What is a Dungeon?", 20.0, glass::TITLE));
                        p.spawn(glass::divider());
                        for line in [
                            "A dungeon is a hand-built space reached only through entrances like the one you just walked through — not the open, procedural overworld you've been exploring.",
                            "Its floors are fixed, authored layouts rather than generated fresh, so the same dungeon plays out the same way every time you find its door.",
                            "Normally no Town Portal works inside: stepping through an entrance is a committed trip, and the way out is the dungeon's own exit. This practice dive lets you leave from here.",
                        ] {
                            p.spawn(glass::text(line, 14.0, glass::TEXT));
                        }
                        p.spawn(glass::divider());
                        p.spawn(glass::text(
                            "Last step: get home. Only what you carry back is kept.",
                            15.0,
                            glass::DIM,
                        ));
                        p.spawn(Node {
                            flex_direction: FlexDirection::Row,
                            column_gap: Val::Px(12.0),
                            justify_content: JustifyContent::FlexEnd,
                            margin: UiRect::top(Val::Px(8.0)),
                            ..default()
                        })
                        .with_children(|row| {
                            row.spawn((Button, TutorialKeepGoingBtn, glass::chip(false)))
                                .with_children(|b| {
                                    b.spawn(glass::text("Keep going", 15.0, glass::TEXT));
                                });
                            row.spawn((Button, TutorialGoTownBtn, glass::chip(true)))
                                .with_children(|b| {
                                    b.spawn(glass::text("Go back to town", 15.0, glass::TITLE));
                                });
                        });
                    });
            });
    }
}

/// Marks the "What's in a Chest?" card.
#[derive(Component)]
pub(crate) struct ChestExplainRoot;
/// Its single dismiss button.
#[derive(Component)]
pub(crate) struct ChestExplainDismissBtn;

/// Shown the first (and, on this tutorial's fixed corridor, only) time the
/// starter chest is opened — additive to the existing "TREASURE!" loot toast
/// (`ChestOpened`'s handler in `netglue.rs`), not a replacement for it: that
/// toast is the actual receipt, this is context layered on top.
pub(crate) fn chest_explain_card(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mut tutorial_run: ResMut<TutorialRun>,
    dismiss_q: Query<(), (With<ChestExplainDismissBtn>, Added<Pressed>)>,
    root_q: Query<Entity, With<ChestExplainRoot>>,
) {
    if !tutorial_run.chest_explain {
        for e in &root_q {
            commands.entity(e).despawn();
        }
        return;
    }
    let dismiss = keys.just_pressed(KeyCode::Space)
        || keys.just_pressed(KeyCode::Enter)
        || keys.just_pressed(KeyCode::Escape)
        || !dismiss_q.is_empty();
    if dismiss {
        tutorial_run.chest_explain = false;
        for e in &root_q {
            commands.entity(e).despawn();
        }
        return;
    }
    if root_q.is_empty() {
        commands
            .spawn((ChestExplainRoot, GlobalZIndex(1000), glass::scrim()))
            .with_children(|root| {
                root.spawn(glass::panel_capped(Val::Percent(90.0), Val::Px(440.0)))
                    .with_children(|p| {
                        p.spawn(glass::text("What's in a Chest?", 20.0, glass::TITLE));
                        p.spawn(glass::divider());
                        for line in [
                            "Chests hold chits and materials, and sometimes gear — the same loot a monster kill can drop. This one has a weapon in it: you will put it on next.",
                            "Once opened, a chest is spent — it won't refill, so what you see is what you get.",
                        ] {
                            p.spawn(glass::text(line, 14.0, glass::TEXT));
                        }
                        p.spawn(Node {
                            justify_content: JustifyContent::FlexEnd,
                            margin: UiRect::top(Val::Px(8.0)),
                            ..default()
                        })
                        .with_children(|row| {
                            row.spawn((Button, ChestExplainDismissBtn, glass::chip(true)))
                                .with_children(|b| {
                                    b.spawn(glass::text("Got it", 15.0, glass::TITLE));
                                });
                        });
                    });
            });
    }
}

/// Marks the always-on "Exit Tutorial" button.
#[derive(Component)]
pub(crate) struct ExitTutorialRoot;
#[derive(Component)]
pub(crate) struct ExitTutorialBtn;

/// A small, fixed corner button, visible any time the guided walkthrough is
/// active in the Overworld (this system's own `.run_if(in_state(Screen::
/// Overworld))` registration already excludes Battle, satisfying "not while
/// fighting" with no extra state needed) — lets the player abandon the
/// tutorial dive at any other time.
pub(crate) fn render_exit_tutorial_button(
    mut commands: Commands,
    tutorial_run: Res<TutorialRun>,
    root_q: Query<Entity, With<ExitTutorialRoot>>,
) {
    if tutorial_run.step.is_none() {
        for e in &root_q {
            commands.entity(e).despawn();
        }
        return;
    }
    if root_q.is_empty() {
        commands
            .spawn((
                ExitTutorialRoot,
                GlobalZIndex(COACHING_Z),
                Node {
                    position_type: PositionType::Absolute,
                    top: Val::Px(12.0),
                    // Top left: the minimap has the other corner.
                    left: Val::Px(12.0),
                    ..default()
                },
            ))
            .with_children(|p| {
                p.spawn((Button, ExitTutorialBtn, glass::chip(false)))
                    .with_children(|b| {
                        b.spawn(glass::text("Exit Tutorial", 13.0, glass::TEXT));
                    });
            });
    }
}

/// Clicking Exit Tutorial channels the same Town Portal the walkthrough's own
/// "Go back to town" buttons use — guaranteed to succeed now that a tutorial
/// dive always starts with one (see `game.rs`'s `starting_tp` fix).
pub(crate) fn exit_tutorial_click(
    net: NonSend<NetRes>,
    mut tutorial_run: ResMut<TutorialRun>,
    backpack: Res<RunBackpack>,
    q: Query<(), (With<ExitTutorialBtn>, Added<Pressed>)>,
) {
    if !q.is_empty() && backpack.count("town_portal") > 0 {
        net.0.send(ClientCmd::TownPortal);
        tutorial_run.step = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(screen: Screen, worn: Option<usize>) -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin));
        app.init_state::<Screen>();
        app.insert_state(screen);
        app.insert_resource(TutorialRun { step: Some(TutorialStep::Equip), ..default() });
        app.insert_resource(RunGearData {
            gear: vec![meld_client::net::GearLine {
                gear_id: "g".into(),
                name: "Blade".into(),
                slot: "main_hand".into(),
                class_key: "phoenix_guard".into(),
                insurance: "standard".into(),
                family: String::new(),
                armor_weight: String::new(),
                tier: 0,
                equipped_hero_slot: worn,
                max_durability: 20,
                base_max_durability: 20,
                atk_bonus: 3,
                def_bonus: 0,
                spd_bonus: 0,
                affixes: Vec::new(),
                unique_key: String::new(),
                set_key: String::new(),
                reroll_cost: 0,
                ..Default::default()
            }],
        });
        app.add_systems(Update, finish_equip_step);
        app.update();
        app
    }

    fn step(app: &App) -> Option<TutorialStep> {
        app.world().resource::<TutorialRun>().step
    }

    #[test]
    fn the_equip_step_waits_until_the_weapon_is_on() {
        assert_eq!(step(&app(Screen::Overworld, None)), Some(TutorialStep::Equip));
        assert_eq!(step(&app(Screen::Overworld, Some(0))), Some(TutorialStep::Equipped));
    }

    #[test]
    fn the_guide_follows_the_menu_one_button_at_a_time() {
        let mut menu = MainMenu::default();
        let mut picker = EquipPicker::default();
        let at = |open, menu: &MainMenu, picker: &EquipPicker| equip_stage(open, menu, picker, 1);
        assert_eq!(at(false, &menu, &picker), EquipStage::OpenMenu);
        assert_eq!(at(true, &menu, &picker), EquipStage::Party);
        menu.section = Some(MenuSection::Party);
        assert_eq!(at(true, &menu, &picker), EquipStage::Equipment);
        // Somebody else's equipment is not the one.
        menu.pane = Some(MenuPane::Equipment);
        assert_eq!(at(true, &menu, &picker), EquipStage::Equipment);
        menu.member = 1;
        assert_eq!(at(true, &menu, &picker), EquipStage::MainHand);
        picker.category = Some("head");
        assert_eq!(at(true, &menu, &picker), EquipStage::MainHand);
        picker.category = Some("main_hand");
        assert_eq!(at(true, &menu, &picker), EquipStage::Pick);
    }

    #[test]
    fn the_guide_marks_the_next_button_and_lets_go_of_the_last() {
        let mut app = app(Screen::Overworld, None);
        app.insert_resource(Overlay { kind: Some(OverlayKind::Inventory) });
        app.init_resource::<MainMenu>();
        app.init_resource::<EquipPicker>();
        app.init_resource::<PartyRoster>();
        let party = app.world_mut().spawn(NavButton(MenuSection::Party)).id();
        let equipment =
            app.world_mut().spawn(PaneButton { member: 0, pane: MenuPane::Equipment }).id();
        app.add_systems(PostUpdate, guide_equip);
        app.update();
        let marked = |app: &App, e| app.world().get::<GuideMark>(e).is_some();
        assert!(marked(&app, party) && !marked(&app, equipment));
        app.world_mut().resource_mut::<MainMenu>().section = Some(MenuSection::Party);
        app.update();
        assert!(!marked(&app, party) && marked(&app, equipment));
    }

    #[test]
    fn leaving_the_overworld_shuts_the_menu() {
        let mut app = App::new();
        app.insert_resource(Overlay { kind: Some(OverlayKind::Inventory) });
        app.insert_resource(EquipPicker { category: Some("main_hand") });
        app.init_resource::<HeroRename>();
        let root = app.world_mut().spawn(crate::menu::MainMenuRoot).id();
        app.add_systems(Update, crate::menu::close_menu);
        app.update();
        assert!(app.world().resource::<Overlay>().kind.is_none());
        assert!(app.world().resource::<EquipPicker>().category.is_none());
        assert!(app.world().get_entity(root).is_err(), "the menu is still drawn");
    }

    /// Plays one fight through with nobody pressing a command, as auto battle does.
    fn fight_through(step: TutorialStep) -> (App, Option<BattleIntroStep>) {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin));
        app.init_state::<Screen>();
        app.insert_state(Screen::Overworld);
        app.insert_resource(TutorialRun { step: Some(step), guided: true, ..default() });
        app.add_systems(Update, follow_tutorial_fight);
        app.world_mut().resource_mut::<NextState<Screen>>().set(Screen::Battle);
        app.update();
        let explained = app.world().resource::<TutorialRun>().battle_intro;
        app.world_mut().resource_mut::<NextState<Screen>>().set(Screen::Overworld);
        app.update();
        (app, explained)
    }

    #[test]
    fn a_fight_nobody_commanded_still_finishes_the_fight_step() {
        let (app, _) = fight_through(TutorialStep::Fight);
        let run = app.world().resource::<TutorialRun>();
        assert_eq!(run.step, Some(TutorialStep::Dungeon));
        assert_eq!(run.battle_intro, None);
    }

    /// The creature can get there while the player is still gathering. The explainer plays
    /// then, and the walkthrough does not ask for that fight again.
    #[test]
    fn an_early_fight_is_explained_and_counts() {
        let (mut app, explained) = fight_through(TutorialStep::Harvest);
        assert_eq!(explained, Some(BattleIntroStep::TurnBar));
        let mut run = app.world_mut().resource_mut::<TutorialRun>();
        assert_eq!(run.step, Some(TutorialStep::Harvest), "gathering is still to do");
        run.arm_fight();
        assert_eq!(run.step, Some(TutorialStep::Dungeon));
        assert_eq!(run.battle_intro, None);
    }

    /// Walking into the creature first must still play the battle explainer.
    #[test]
    fn a_fight_ends_the_equip_step_and_arms_the_explainer() {
        let app = app(Screen::Battle, None);
        let run = app.world().resource::<TutorialRun>();
        assert_eq!(run.step, Some(TutorialStep::Fight));
        assert_eq!(run.battle_intro, Some(BattleIntroStep::TurnBar));
    }

    #[test]
    fn the_equip_line_names_the_class_that_can_wear_it() {
        let run = TutorialRun { step: Some(TutorialStep::Equip), ..default() };
        let line = caption_text(&run, Some("phoenix_guard")).unwrap();
        assert!(line.contains("Phoenix Guard weapon. Press [C]"), "{line}");
    }
}
