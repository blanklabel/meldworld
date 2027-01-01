//! The Last City — the persistent hub city: walkable HD-2D plaza, districts, HUD.
//! Extracted from `main.rs` during the module reorg.


use crate::library::{library_view, BestiaryData, PAGES};
use bevy::ui_widgets::Button;
use bevy::picking::hover::Hovered;
use bevy::ui::Pressed;
use meld_client::glass;

use meld_client::hd2d::{self, CharSprite};
use meld_client::net::ClientCmd;

use crate::icons::Art;
use super::*;

// ----------------------------------------------------------------- city ----
// The Last City — the persistent hub city: a walkable HD-2D plaza (CANON D16). You walk
// your avatar between districts (`town`) and interact with the one you're standing in. M0 wires The Shifting Lands (dive) + The Vault-Deep (live `GET /v1/vault`); the
// rest are placed but not yet functional. This closes the extract-or-die loop —
// you always come home here. See docs/proposals/last-city.md.

/// What interacting with a district does.
#[derive(Clone, Copy)]
pub(crate) enum CityAction {
    /// The Shifting Lands: world mode's way out, shown and locked until it ships (DG-16).
    World,
    /// The Vault-Deep: toggle the banked chits/materials/gear panel.
    Vault,
    /// The Vanguard Wall: light it with the live seasonal leaderboard (P1-1).
    Vanguard,
    /// The Apothecary: the one NPC who sells the lowest-tier basics for chits.
    Shop,
    /// The Forge & Alembic: the recipe book, and the anvil (MS-1).
    Craft,
    /// The Drill Yard: pick the party you take down.
    Party,
    /// The Bounty Board: the posted hunts and their rewards (AD-4).
    Hunts,
    /// A delve's mouth: start a dungeon-mode run down the `meld_proto::delves` key it
    /// names (DG-12, DG-21).
    Delve(&'static str),
    /// The Charterhouse: guilds (SOC-2).
    Guild,
    /// The Crystal Tower: what each thing is, and the bestiary (DG-105).
    Library,
}

/// What the buttons at the foot of the town's menu do. The districts above them are the rest.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum CityAct {
    Dive,
    Coop,
    /// The menu, on what each hero wears.
    Gear,
    /// Close the game window outright: the only place that quit lives besides
    /// the Ended screen's Esc.
    Quit,
}

#[derive(Component)]
pub(crate) struct CityActionButton(pub(crate) CityAct);

/// Root UI node that holds the per-district nameplates (small, always-on labels
/// floating above each district — distinct from the interactive travel column:
/// this is passive world signage, not a menu).
#[derive(Component)]
pub(crate) struct DistrictNameplateRoot;
/// One district nameplate (rebuilt each frame).
#[derive(Component)]
pub(crate) struct DistrictNameplate;

/// A walkable district: an anchor on the plaza the avatar can stand in and act on.
pub(crate) struct District {
    pub(crate) label: &'static str,
    /// What it is, in a word or two, for its one line in the menu.
    kind: &'static str,
    /// What you actually do here, in plain words. The names are the city's fiction
    /// (CANON §G) and a fiction does not tell a new player where to sell a rock, so the
    /// two always travel together: on the walk-up prompt and in the
    /// counter's own header.
    purpose: &'static str,
    pub(crate) x: f32,
    pub(crate) z: f32,
    /// Radius the avatar must be within to interact.
    pub(crate) radius: f32,
    pub(crate) action: CityAction,
}

/// Where the bridge out of town is fenced off while world mode is locked: the first ground
/// that is bridge and nothing else.
pub(crate) const WORLD_GATE_Z: f32 = -(meld_proto::coast::CITY_TIP_REACH + 1.0);

/// The city's interactable districts (positions are plaza-local world x/z; the
/// avatar spawns near +z/south and the camera looks north/-z).
pub(crate) const CITY_DISTRICTS: &[District] = &[
    District {
        label: "The Shifting Lands",
        kind: "locked",
        purpose: "world mode: not open yet",
        x: 0.0,
        z: WORLD_GATE_Z + 3.0,
        radius: 5.5,
        action: CityAction::World,
    },
    District {
        label: "The Vault-Deep",
        kind: "storage",
        purpose: "your storage: chits, materials, gear",
        x: -15.4,
        z: -11.6,
        radius: 5.0,
        action: CityAction::Vault,
    },
    District {
        label: "The Market Tiers",
        kind: "shop",
        purpose: "buy supplies, sell what you hauled home",
        x: 14.6,
        z: 4.2,
        radius: 4.5,
        action: CityAction::Shop,
    },
    District {
        label: "The Forge & Alembic",
        kind: "crafting",
        purpose: "craft, repair and re-roll gear",
        x: -14.8,
        z: 4.2,
        radius: 4.0,
        action: CityAction::Craft,
    },
    District {
        label: "The Bounty Board",
        kind: "hunts",
        purpose: "hunts: what to go and do, and what it pays",
        x: 7.6,
        z: -14.6,
        radius: 4.5,
        action: CityAction::Hunts,
    },
    District {
        label: "The Drill Yard",
        kind: "party",
        purpose: "pick the party you take down",
        x: 15.2,
        z: -8.0,
        radius: 5.0,
        action: CityAction::Party,
    },
    District {
        label: "The Vanguard Wall",
        kind: "rankings",
        purpose: "this season's rankings",
        x: -7.6,
        z: -14.2,
        radius: 4.5,
        action: CityAction::Vanguard,
    },
    District {
        label: "The Underfold",
        kind: "deep delve",
        purpose: "ten floors, deeper and harder",
        x: -14.2,
        z: 16.0,
        radius: 4.5,
        action: CityAction::Delve(meld_proto::delves::DEEP),
    },
    District {
        label: "The Sunken Garden",
        kind: "first delve",
        purpose: "the first delve: earn your party here",
        x: 14.2,
        z: 17.8,
        radius: 4.5,
        action: CityAction::Delve(meld_proto::delves::FIRST),
    },
    District {
        label: "The Charterhouse",
        kind: "guilds",
        purpose: "start a guild, or join one",
        x: -18.8,
        z: 10.6,
        radius: 3.0,
        action: CityAction::Guild,
    },
    District {
        label: "The Crystal Tower",
        kind: "library",
        purpose: "what each thing is, and all you have killed",
        x: 20.8,
        z: 13.4,
        radius: 3.0,
        action: CityAction::Library,
    },
];

/// Who stands where, and which way they face. `(npc key, x, z, facing degrees)`.
///
/// The counters are posted at their own districts — the Foundry's smith at the forge,
/// an Open Flower keeper at the alembic, a hobgoblin quartermaster at the Drill Yard —
/// so the crowd EXPLAINS the town rather than decorating it. The rest fill the plaza,
/// because a hub with only shopkeepers in it reads as a menu with scenery.
///
/// This replaces three Kenney GRAVEYARD models — a keeper, a ghost and a SKELETON —
/// that have stood in the friendly hub since someone left them as "a hint of the crowd
/// to come in M1". A skeleton in the safe town was always going to read as a bug.
/// A townsperson who wanders near where they live.
///
/// Movement is all this needs: `hd2d::animate_chars` derives both the walk cycle and the
/// facing from the `Transform` itself, so strolling is just moving the entity and the
/// sprite work is already done. The city sets `CharSprite::facing` at spawn rather than
/// `locked`, so a stroller turns to its heading while the pinned staff keep theirs.
#[derive(Component)]
pub(crate) struct Strolling {
    home: Vec3,
    target: Vec3,
    pause: f32,
    seed: u32,
}

/// How far from home a stroller ranges, and how fast. Small on purpose: these people are
/// meant to read as living in the plaza, not crossing it — and a tight radius is also what
/// keeps them clear of the fountain and the counters without pathfinding around either.
pub(crate) const STROLL_RADIUS: f32 = 3.2;
const STROLL_SPEED: f32 = 1.1;

impl Strolling {
    fn new(home: Vec3, key: &str) -> Self {
        // Seeded off the key so each one keeps its own rhythm rather than the whole plaza
        // stepping off together, and so a given townsperson strolls the same way each run.
        let seed = key.bytes().fold(0x9e3779b9u32, |a, b| {
            a.rotate_left(5) ^ u32::from(b).wrapping_mul(0x85eb_ca6b)
        });
        Self { home, target: home, pause: 0.0, seed }
    }

    fn roll(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.seed >> 8) as f32 / 16_777_216.0
    }
}

/// Walk the plaza's residents between idle spots near their homes.
pub(crate) fn stroll_city_folk(
    time: Res<Time>,
    streets: Option<Res<crate::town::Streets>>,
    mut q: Query<(&mut Transform, &mut Strolling)>,
) {
    let dt = time.delta_secs();
    for (mut tf, mut s) in &mut q {
        if s.pause > 0.0 {
            s.pause -= dt;
            continue;
        }
        let to = s.target - tf.translation;
        let dist = to.length();
        if dist < 0.1 {
            // Arrived: stand a moment, then pick somewhere else nearby. The pause is what
            // makes it read as someone going about their day rather than pacing.
            let angle = s.roll() * std::f32::consts::TAU;
            let reach = STROLL_RADIUS * (0.35 + 0.65 * s.roll());
            let at = s.home + Vec3::new(angle.cos() * reach, 0.0, angle.sin() * reach);
            let way = |p: Vec3| Vec2::new(p.x, p.z);
            if streets.as_ref().is_some_and(|t| !t.0.open_way(way(tf.translation), way(at))) {
                s.pause = 0.2;
                continue;
            }
            // On the ground they will actually be standing on, or the `dist < 0.1` arrival
            // test measures a height gap that walking can never close and they stall.
            s.target = Vec3::new(at.x, ground_at(at.x, at.z), at.z);
            s.pause = 1.5 + s.roll() * 4.0;
        } else {
            tf.translation += to / dist * (STROLL_SPEED * dt).min(dist);
            tf.translation.y = ground_at(tf.translation.x, tf.translation.z);
        }
    }
}

/// The people of the Last City: `(key, x, z, yaw_degrees, strolls)`.
///
/// `strolls` is who has somewhere to be and who does not. Counter staff and the Wall's
/// guards stay put — a smith who wanders off his anvil is a counter the player walks up to
/// and finds empty, and a sentry who strolls is not a sentry. Everyone else lives here, so
/// they move: a plaza of statues reads as a diorama rather than a town.
pub(crate) const CITY_FOLK: &[(&str, f32, f32, f32, bool)] = &[
    // At their counters, facing the plaza a player walks in from.
    ("npc_master_smith", -15.6, 4.0, 20.0, false),
    ("npc_alembic_keeper", -13.2, 3.4, 30.0, false),
    ("npc_broker", 13.2, 3.0, 0.0, false),
    ("npc_apothecary_keeper", 17.2, 2.6, 340.0, false),
    ("npc_vault_clerk", -12.4, -11.8, 30.0, false),
    ("npc_quartermaster", 11.9, -5.6, 0.0, false),
    ("npc_bounty_clerk", 9.7, -14.6, 340.0, false),
    ("npc_innkeeper", 9.6, 9.4, 300.0, false),
    ("npc_soldier_captain", -17.0, 10.0, 0.0, false),
    ("npc_soldier_spear", 3.6, -31.0, 0.0, false),
    ("npc_phoenix_guard_sentry", -3.6, -31.0, 0.0, false),
    ("npc_soldier_sword", 8.6, 12.4, 225.0, true),
    ("npc_townsfolk_human", 6.6, 1.0, 180.0, true),
    ("npc_townsfolk_halfling", -7.2, -2.4, 150.0, true),
    ("npc_townsfolk_dwarf", 11.8, 7.0, 200.0, true),
    ("npc_townsfolk_elf", -8.4, 7.6, 120.0, true),
    ("npc_townsfolk_harefolk", 8.8, -4.6, 300.0, true),
    ("npc_townsfolk_gnome", -5.0, 11.4, 170.0, true),
    ("npc_child", 2.4, 13.8, 200.0, true),
    ("npc_beggar", -9.0, 13.0, 90.0, true),
    ("npc_cartographer", 19.2, 12.5, 0.0, false),
];

/// The city HUD (2D overlay over the walkable scene): identity + live Vault line
/// at the top, a contextual interact prompt at the bottom. Also (re)fetches the
/// Vault and re-arms the dive on every arrival — extract → walk in → see it grow.
pub(crate) fn city_hud(
    mut commands: Commands,
    net: NonSend<NetRes>,
    mut inv: ResMut<InventoryData>,
    mut session: ResMut<Session>,
    mut city: ResMut<CityUi>,
    (mut heat, now): (ResMut<crate::smithy::Work>, Res<Time>),
    mut pick: ResMut<CounterPick>,
    mut unlocks: ResMut<UnlocksRes>,
    mut loadouts: ResMut<LoadoutData>,
    mut board: ResMut<VanguardBoardData>,
) {
    inv.loaded = false;
    net.0.fetch_inventory();
    pick.clear();
    city.notice.clear();
    city.near = None;
    // `MELD_WALL`/`?wall` lights the board on arrival for screenshot frames; a
    // real player toggles it with [E] at the wall.
    city.board_open = crate::flags::wall_preview_flag();
    if city.board_open {
        board.tab = crate::flags::wall_preview_tab();
        board.guilds = crate::flags::wall_preview_guilds();
        net.0.fetch_delve_boards();
    }
    city.craft_open = crate::flags::forge_preview_flag();
    if city.craft_open {
        net.0.fetch_recipes();
    }
    city.hunts_open = crate::flags::hunts_preview_flag();
    if crate::flags::hunts_preview_bounties() {
        city.bounty_tab = true;
        net.0.fetch_bounties();
    }
    //
    // It also stands the ACCOUNT up to four slots and the full roster, client-side, the way
    // `MELD_HEAT` seeds a heat and `MELD_TALLY` seeds a haul: an in-memory account is always
    // a brand-new one, so the only frame this screen could otherwise produce is one hero and
    // one class — which is the size at which nothing about the layout can be judged. The
    // server is untouched and clamps the party at dive time as it always did.
    if crate::flags::yard_preview_flag() {
        city.party_open = true;
        if let Some(key) = crate::flags::yard_focus_preview_flag() {
            city.yard_focus = key;
        }
        unlocks.party_slots = unlocks.party_slots.max(4);
        for key in crate::mocks::party_classes() {
            let owned = format!("class_{key}");
            if !unlocks.owned.iter().any(|k| k == &owned) {
                unlocks.owned.push(owned);
            }
        }
        unlocks.loaded = true;
        // …and it seeds the SAVED PARTIES, for the same reason and the same way. The nav
        // column and every control in it — load, rename, delete — exist only once a party
        // has been saved, and a save cannot succeed here: the account this flag stands up
        // is a fiction the CLIENT holds, so the server (which owns a genuinely new account
        // with one Explorer and one slot) refuses the composition, and the list comes back
        // empty however many times you press Save. So the whole left third of this screen
        // was uncapturable, which is exactly the gap the roster stand-up above exists to
        // close one column over.
        if loadouts.list.is_empty() {
            loadouts.list = crate::mocks::saved_parties();
            loadouts.loaded = true;
        }
    }
    // Screenshot-only: land with a row already picked, so the detail column's description,
    // amount and commit buttons are on screen without a click to make them appear.
    if let Some(row) = crate::flags::pick_preview_flag() {
        pick.pick(row);
    }
    if city.hunts_open {
        net.0.fetch_hunts();
    }
    if crate::flags::heat_preview_flag() {
        *heat = crate::smithy::sample(now.elapsed_secs_f64());
    }
    city.shop_open = crate::flags::shop_preview_flag();
    if city.shop_open {
        // All three halves, as [E] does — the preview flag exists to frame the WHOLE
        // counter, and fetching only the shelf left the Requisition and the Broker
        // missing from every screenshot taken with it.
        net.0.fetch_shop();
        net.0.fetch_gear_shop();
        net.0.fetch_broker();
    }
    session.entered = false;
    session.status.clear();

    commands
        .spawn((
            CityRoot,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::FlexEnd,
                padding: UiRect::all(Val::Px(18.0)),
                ..default()
            },
        ))
        .with_children(|p| {
            // The status line doubles as the Apothecary's shelf and the Vanguard
            // board, so it is a menu: it gets the shared glass rather than bare
            // text washing out against the plaza.
            p.spawn((CityStrip, glass::hud(Val::Auto))).with_children(|panel| {
                panel.spawn((
                    CityStatusText,
                    Text::new(""),
                    TextFont { font_size: FontSize::Px(18.0), ..default() },
                    TextColor(glass::TITLE),
                ));
            });
            // Full-screen overlay that holds per-district nameplates, positioned in
            // screen space by `render_district_nameplates` (mirrors the overworld's
            // `NameplateRoot`). A sibling of the HUD panels, not nested in them, so
            // it can be absolutely positioned edge-to-edge.
            p.spawn((
                DistrictNameplateRoot,
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
            ));
            p.spawn((
                CornerMenu,
                GlobalZIndex(CORNER_MENU_Z),
                Node { position_type: PositionType::Absolute, right: Val::Px(14.0), bottom: Val::Px(14.0), ..default() },
            ))
            .with_children(|corner| {
                corner.spawn((Button, CityActionButton(CityAct::Gear), glass::chip_sized(false, Val::Px(130.0)))).with_children(|b| {
                    crate::icons::spawn_icon(b, None, "ui_bag", 24.0);
                    b.spawn(Node { flex_direction: FlexDirection::Column, ..default() }).with_children(|words| {
                        words.spawn(glass::text("Menu  [G]", 18.0, glass::TITLE));
                        words.spawn(glass::text("Gear, party, look", 14.0, glass::TEXT));
                    });
                });
            });
        });
}

/// The way into the menu, always in the bottom right corner of town (UX-45).
#[derive(Component)]
pub(crate) struct CornerMenu;

/// Over the counters, under the menu itself and the cards that ask something.
const CORNER_MENU_Z: i32 = 60;

/// Only the menu itself, or leaving on a dive, puts the button away.
pub(crate) fn show_corner_menu(session: Res<Session>, overlay: Res<Overlay>, mut corner: Query<&mut Node, With<CornerMenu>>) {
    let want = if overlay.kind.is_some() || session.entered { Display::None } else { Display::Flex };
    for mut node in &mut corner {
        if node.display != want {
            node.display = want;
        }
    }
}

/// Down `delve`, alone, with `conditions` of its conditions on. The server builds the delve
/// before it answers; `screens::descending_ui` covers the wait.
pub(crate) fn set_out(delve: &'static str, conditions: u8, session: &mut Session, net: &NetRes, next: &mut NextState<Screen>) {
    if session.entered {
        return;
    }
    session.entered = true;
    session.coop = false;
    session.delve = Some(delve);
    next.set(Screen::Descending);
    net.0.send(ClientCmd::EnterMaze {
        party: session.party.clone(),
        tutorial: false,
        hub: session.hub.clone(),
        dungeon_mode: true,
        delve: Some(delve.to_string()),
        conditions,
        replay: false,
    });
}

/// Handle taps on the city action buttons — the same effects as the `city_input`
/// keyboard shortcuts, so touch and keyboard stay interchangeable.
#[allow(clippy::too_many_arguments)]
pub(crate) fn city_action_buttons(
    q: Query<&CityActionButton, Added<Pressed>>,
    net: NonSend<NetRes>,
    mut session: ResMut<Session>,
    mut next: ResMut<NextState<Screen>>,
    mut exit: MessageWriter<AppExit>,
    unlocks: Res<crate::UnlocksRes>,
    lobby: Res<LobbyData>,
    mut city: ResMut<CityUi>,
) {
    for btn in &q {
        match btn.0 {
            CityAct::Dive if lobby.in_lobby => next.set(Screen::Lobby),
            CityAct::Dive if crate::garden_first::barred(city.near, &unlocks.owned) => city.garden_card = Some(crate::garden_first::Card::First),
            CityAct::Dive => {
                let delve = delve_to_take(None, &unlocks.owned);
                if !session.entered && crate::conditions::asks(delve, &unlocks.owned) {
                    city.close_counters();
                    city.conditions = true;
                } else {
                    set_out(delve, 0, &mut session, &net, &mut next);
                }
            }
            CityAct::Gear => {}
            CityAct::Coop => {
                session.coop = true;
                next.set(Screen::Lobby);
            }
            CityAct::Quit => {
                exit.write(AppExit::Success);
            }
        }
    }
}

/// The Menu button in the corner, [G], and the gear button under a hero at the Drill Yard.
#[allow(clippy::too_many_arguments)]
pub(crate) fn open_town_gear(
    bar: Query<&CityActionButton, Added<Pressed>>,
    yard: Query<&YardGearButton, Added<Pressed>>,
    keys: Res<ButtonInput<KeyCode>>,
    net: NonSend<NetRes>,
    tutorial: Res<Tutorial>,
    predive: Res<tutorial_predive::TutorialPreDive>,
    mut city: ResMut<CityUi>,
    mut inv: ResMut<InventoryData>,
    mut overlay: ResMut<Overlay>,
    mut menu: ResMut<MainMenu>,
    mut picker: ResMut<EquipPicker>,
    mut sel: ResMut<EquipSelection>,
    mut staged: Local<bool>,
) {
    // The yard and the welcome cards have the keyboard while they are up.
    let carded = tutorial.town_step.is_some() || predive.stage.is_some();
    let pressed = (!carded && bar.iter().any(|b| b.0 == CityAct::Gear))
        || (!carded && !city.party_open && overlay.kind.is_none() && keys.just_pressed(KeyCode::KeyG))
        || (!std::mem::replace(&mut *staged, true) && crate::flags::menu_flag().is_some());
    let Some(member) = yard.iter().next().map(|b| b.0).or(pressed.then_some(0)) else { return };
    city.party_open = false;
    city.close_counters();
    crate::menu::open_gear(member, &mut overlay, &mut menu, &mut picker, &mut sel);
    inv.loaded = false;
    net.0.fetch_inventory();
}

/// **THE GROUND UNDER LAST CITY**, at `(x, z)` in the city's own coordinates.
///
/// Everything in this scene used to be placed at a constant `y`, which was survivable only
/// because the shore stood thirty units past anything authored. It does not now: the bay
/// reaches the waterfront and the span out of town runs over open water, so a constant
/// `y` is a dock, a beached wreck and a walking hero hanging in the air over the slope —
/// the same bug [`crate::world_render::terrain_height`] was written to end for the maze.
///
/// It is that one function's own city answer, not a second copy of it: the ground the shader
/// draws, the ground the scene stands on and the ground the avatar walks are one field or
/// they are three, and three is what put the whole world above every coast once already.
fn ground_at(x: f32, z: f32) -> f32 {
    crate::world_render::city_ground_height(x, z)
}

/// A body in town: its sprite, its shadow, and a lamp if it carries one.
#[allow(clippy::too_many_arguments)]
pub(crate) fn stand_somebody(
    commands: &mut Commands,
    wa: &WorldAssets,
    look: &hd2d::Look,
    mats: &mut Assets<StandardMaterial>,
    frames: &hd2d::CharacterFrames,
    at: Vec3,
    facing: Vec2,
    lamp: Option<f32>,
) -> Entity {
    let mat = mats.add(hd2d::sprite_material(Color::srgb(1.22, 1.19, 1.12), frames.idle[0].clone()));
    let mut sprite = CharSprite::new(frames.clone(), mat.clone(), at);
    sprite.facing = facing;
    commands
        .spawn((CityScene, Transform::from_translation(at), Visibility::default(), sprite))
        .with_children(|p| {
            p.spawn((
                Mesh3d(wa.sprite_quad.clone()),
                MeshMaterial3d(mat.clone()),
                // `look.sprite_y`, not a number of my own: a class sprite is ~90px of
                // art centred on a 184px canvas, so half the quad is transparent and
                // grounding the QUAD leaves the FEET in the air. This constant is the
                // already-tuned offset that puts the art's feet on the floor, and it
                // is what the player avatar beside these people uses — inventing a
                // second one is how the crowd ends up standing at a different height
                // from the hero walking through it.
                // ⚠️ `sprite_scale` TOO, not just `sprite_y`. The hero's quad gets both
                // from `place_billboards`, which queries `HeroBillboard` — a component
                // these do not carry — so leaving the scale at its default 1.0 drew
                // every townsperson at 62% of the player walking past them. The two
                // numbers are ONE setting: `sprite_y` is documented as grounding "the
                // padded sprite at sprite_scale ~= 1.6", so taking the offset without
                // the scale mis-grounds them as well as shrinking them.
                Transform::from_xyz(0.0, look.sprite_y, 0.0)
                    .with_scale(Vec3::splat(look.sprite_scale)),
                hd2d::Billboard,
                // A townsperson carries a lamp after dark, the same way a hero does —
                // literally the same way: `illuminate_players` drives every
                // `PlayerGlowSprite`'s emissive and every `NightLamp`'s intensity off
                // nightfall, and it already runs in every screen. Without it the crowd
                // went black at dusk while the player walked through it lit, which
                // reads as the town emptying rather than as night falling.
                crate::overworld::PlayerGlowSprite,
            ));
            if let Some(strength) = lamp {
                p.spawn((
                    crate::overworld::NightLamp { strength },
                    PointLight {
                        color: Color::srgb(1.0, 0.9, 0.68),
                        intensity: 0.0,
                        range: crate::battle::LAMP_REACH * 0.6,
                        radius: crate::battle::LAMP_RADIUS,
                        shadow_maps_enabled: false,
                        ..default()
                    },
                    Transform::from_xyz(0.0, 1.1, 0.0),
                ));
            }
            p.spawn((
                Mesh3d(wa.shadow_mesh.clone()),
                MeshMaterial3d(wa.shadow_mat.clone()),
                hd2d::ContactShadow,
                // ⚠️ A `Circle` mesh lies in the XY plane, i.e. STANDING UP. Without
                // this rotation it faces the camera and every townsfolk appears to be
                // standing on a bubble. Squashed on Z like every other contact shadow
                // so it reads as lying on the ground under a low sun.
                Transform::from_xyz(0.0, 0.02, 0.0)
                    .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2))
                    .with_scale(Vec3::new(0.85, 0.85 * 0.55, 0.85)),
            ));
        })
        .id()
}

/// Whoever leads the party is who walks about town, in what they wear, from the moment either
/// changes.
pub(crate) fn dress_the_avatar(
    session: Res<Session>,
    wa: Option<Res<WorldAssets>>,
    wardrobe: Res<crate::wardrobe::Wardrobe>,
    mut worn: Local<String>,
    mut avatar: Query<(Ref<CityPlayer>, &mut CharSprite)>,
) {
    let (Some(wa), Ok((player, mut sprite))) = (wa, avatar.single_mut()) else { return };
    let lead = session.party.first().map_or("explorer", String::as_str);
    if player.is_added() || *worn != lead || wardrobe.is_changed() {
        lead.clone_into(&mut worn);
        sprite.frames = wa.hero_frames(lead, &wardrobe.look(0));
    }
}

/// The people of the town and the walkable avatar. What they stand on is [`crate::town`].
#[allow(clippy::too_many_arguments)]
pub(crate) fn city_scene(
    mut commands: Commands,
    wa: Option<Res<WorldAssets>>,
    session: Res<Session>,
    look: Res<hd2d::Look>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    let Some(wa) = wa else { return };

    // --- THE CROWD. Same `CharSprite` the player and every creature use, so
    // `animate_chars` drives them with no new system: each faces a fixed way and idles,
    // because a townsfolk that wandered would walk through the counters it is posted at.
    for (key, x, z, yaw, strolls) in CITY_FOLK {
        let Some(frames) = wa.npc_frames(key) else { continue };
        let at = Vec3::new(*x, ground_at(*x, *z), *z);
        // Pinned facing: `animate_chars` turns a character by its movement, and these
        // never move, so without this every one of them would face the same default.
        let r = yaw.to_radians();
        let lamp = Some(crate::battle::LAMP_STRENGTH * 0.45);
        let body = stand_somebody(&mut commands, &wa, &look, &mut mats, &frames, at, Vec2::new(r.sin(), r.cos()), lamp);
        if *strolls {
            commands.entity(body).insert(Strolling::new(at, key));
        }
    }

    // The walkable avatar: the lead hero's sprite, ground-anchored + walk-animated
    // (the same `CharSprite` the overworld uses — `animate_chars` drives it here too).
    let frames = wa.class_frames(session.party.first().map(String::as_str).unwrap_or("explorer"));
    let mat = mats.add(hd2d::sprite_material(
        Color::srgb(1.25, 1.22, 1.12),
        frames.idle[0].clone(),
    ));
    let start = Vec3::new(0.0, ground_at(0.0, 11.0), 11.0);
    commands
        .spawn((
            CityScene,
            CityPlayer,
            Transform::from_translation(start),
            Visibility::default(),
            CharSprite::new(frames.clone(), mat.clone(), start),
        ))
        .with_children(|p| {
            p.spawn((
                Mesh3d(wa.sprite_quad.clone()),
                MeshMaterial3d(mat),
                Transform::from_xyz(0.0, look.sprite_y, 0.0),
                hd2d::Billboard,
                hd2d::HeroBillboard,
                // The hero carries the same lamp in town it carries in the maze and in the
                // arena. It had one in both of those and none here, so walking into Last
                // City after dark put the one character you are looking at into shadow.
                crate::overworld::PlayerGlowSprite,
            ));
            p.spawn((
                crate::overworld::NightLamp { strength: crate::battle::LAMP_STRENGTH },
                PointLight {
                    color: Color::srgb(1.0, 0.93, 0.72),
                    intensity: 0.0,
                    range: crate::battle::LAMP_REACH,
                    radius: crate::battle::LAMP_RADIUS,
                    shadow_maps_enabled: true,
                    ..default()
                },
                Transform::from_xyz(0.0, 1.4, 0.0),
            ));
            p.spawn((
                Mesh3d(wa.shadow_mesh.clone()),
                MeshMaterial3d(wa.shadow_mat.clone()),
                hd2d::ContactShadow,
                Transform::from_xyz(0.0, 0.02, 0.0)
                    .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2))
                    .with_scale(Vec3::new(1.0, 0.55, 1.0)),
            ));
        });

    // Boss preview (`MELD_BOSS=<key>` / `?boss=<key>`): a towering, ground-anchored
    // boss billboard in the plaza for eyeballing the encounter art. Static south
    // facing; grounded like the pylons (scale = h/2.2, centre at h/2).
    if let Some(key) = crate::flags::boss_preview() {
        if let Some(bf) = wa.boss_frames(&key) {
            let h = 5.0;
            let bmat = mats.add(hd2d::sprite_material(
                Color::srgb(1.1, 1.05, 1.0),
                bf.idle[0].clone(),
            ));
            commands
                .spawn((
                    CityScene,
                    Transform::from_xyz(0.0, ground_at(0.0, 3.5), 3.5),
                    Visibility::default(),
                ))
                .with_children(|p| {
                    p.spawn((
                        Mesh3d(wa.sprite_quad.clone()),
                        MeshMaterial3d(bmat),
                        Transform::from_xyz(0.0, h * 0.5, 0.0).with_scale(Vec3::splat(h / 2.2)),
                        hd2d::Billboard,
                    ));
                    p.spawn((
                        Mesh3d(wa.shadow_mesh.clone()),
                        MeshMaterial3d(wa.shadow_mat.clone()),
                        hd2d::ContactShadow,
                        Transform::from_xyz(0.0, 0.02, 0.0)
                            .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2))
                            .with_scale(Vec3::splat(h * 0.45)),
                    ));
                });
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn city_input(
    keys: Res<ButtonInput<KeyCode>>,
    net: NonSend<NetRes>,
    autoplay: Res<Autoplay>,
    city_idle: Res<CityIdle>,
    mut next: ResMut<NextState<Screen>>,
    mut session: ResMut<Session>,
    mut city: ResMut<CityUi>,
    mut overlay: ResMut<Overlay>,
    mut tab: ResMut<OverlayTab>,
    mut inv: ResMut<InventoryData>,
    mut craft: ResMut<CraftData>,
    mut menu: ResMut<MainMenu>,
    tutorial: Res<Tutorial>,
    mut pick: ResMut<CounterPick>,
    // A delve taken from anywhere but its own mouth is the one the account is steered to
    // (DG-21), and that turns on what it owns.
    unlocks: Res<crate::UnlocksRes>,
    (rename, predive, lobby): (Res<HeroRename>, Res<tutorial_predive::TutorialPreDive>, Res<LobbyData>),
) {
    // The welcome tour is modal and has its own keyboard handler (`tutorial::tour_keyboard`).
    if tutorial.town_step.is_some() {
        return;
    }
    // The [T]-dive's own welcome+picker is modal too (a Confirm/Skip button, not
    // hotkeys) — same reasoning as the Drill Yard guard just below.
    if predive.stage.is_some() {
        return;
    }
    // The Drill Yard is modal and full of text fields, so town hotkeys are off while
    // it is open: `T` is a tutorial dive, and it sits in the middle of the alphabet you
    // type a hero's name out of. Autoplay never opens the
    // yard (`prompt_party_if_unset` skips it), so its dive path is untouched.
    if city.party_open || city.garden_card.is_some() || city.conditions || rename.slot.is_some() {
        return;
    }
    // The open inventory owns the keyboard. Its own toggle ([V], or [E] at the chest) still
    // closes it, and every town hotkey below is off.
    if keys.just_pressed(KeyCode::KeyV)
        || (keys.just_pressed(KeyCode::KeyE)
            && city.near.is_some_and(|i| matches!(CITY_DISTRICTS[i].action, CityAction::Vault)))
    {
        if overlay.kind == Some(OverlayKind::Inventory) {
            overlay.kind = None;
        } else {
            pick.clear();
            city.close_counters();
            overlay.kind = Some(OverlayKind::Inventory);
            // The storage chest opens on what is in it.
            menu.open_tab(MenuSection::Materials);
            net.0.fetch_bounties();
            net.0.fetch_hunts();
            *tab = OverlayTab::Items;
            inv.loaded = false;
            net.0.fetch_inventory();
            net.0.fetch_hero_names();
        }
        return;
    }
    // Escape, the picker's back-out and the overlay's own rows belong to `menu_keys`
    // (overlays.rs), which is registered in the City too — so this system simply stops.
    if overlay.kind.is_some() {
        return;
    }
    let at_threshold = city
        .near
        .is_some_and(|i| matches!(CITY_DISTRICTS[i].action, CityAction::World));
    // PG-2's hub chooser is deliberately absent: the registry and the "have you been
    // there" gate exist, but nothing spawns a dive AT a hub's distance yet, so choosing
    // one would only change your starting level. See `form_run`.
    if keys.just_pressed(KeyCode::KeyT) || (keys.just_pressed(KeyCode::KeyE) && at_threshold) {
        city.notice = WORLD_LOCKED.to_string();
        return;
    }
    // Autoplay drives the overworld, and is the one way into world mode while it is locked.
    let world = autoplay.0 && !city_idle.0;
    let at_delve = city.near.and_then(|i| match CITY_DISTRICTS[i].action {
        CityAction::Delve(key) => Some(key),
        _ => None,
    });
    let delve = keys.just_pressed(KeyCode::KeyE) && at_delve.is_some();
    if delve && !world && crate::garden_first::barred(city.near, &unlocks.owned) {
        city.garden_card = Some(crate::garden_first::Card::First);
        return;
    }
    if delve && !world && !lobby.in_lobby && crate::garden_first::finished(city.near, &unlocks.owned) {
        city.garden_card = Some(crate::garden_first::Card::Again);
        return;
    }
    if lobby.in_lobby && (world || delve) && !session.entered {
        if world {
            session.entered = true;
            net.0.send(ClientCmd::LobbyReady { ready: true, party: Some(session.party.clone()) });
        } else {
            next.set(Screen::Lobby);
        }
        return;
    }
    if delve && !world {
        let to = delve_to_take(at_delve, &unlocks.owned);
        if !session.entered && crate::conditions::asks(to, &unlocks.owned) {
            city.conditions = true;
        } else {
            set_out(to, 0, &mut session, &net, &mut next);
        }
        return;
    }
    if world && !session.entered {
        session.entered = true;
        session.coop = false;
        session.delve = None;
        next.set(Screen::Descending);
        if let Some(code) = crate::flags::lobby_flag() {
            net.0.send(ClientCmd::LobbyJoin { code, party: session.party.clone() });
            net.0.send(ClientCmd::LobbyReady { ready: true, party: None });
            return;
        }
        net.0.send(ClientCmd::EnterMaze {
            party: session.party.clone(),
            tutorial: false,
            hub: session.hub.clone(),
            dungeon_mode: false,
            delve: None,
            conditions: 0,
            replay: false,
        });
        return;
    }
    if keys.just_pressed(KeyCode::KeyC) && !city.any_counter_open() {
        // Co-op: open the lobby to create/join a party by code.
        session.coop = true;
        next.set(Screen::Lobby);
        return;
    }
    // NOTE: the storage chest's [V]/[E] toggle is NOT here any more — it runs above the
    // dive, because ENTER in an open chest was diving. See the note there.
    // NOTE: no Drill-Yard branch here. `city_input` returns above the moment the yard is
    // open, so the slot/class/[E] handling that used to sit at this point was unreachable
    // for as long as that early-out has existed. The yard's own systems
    // (`party_panel_buttons`, `yard_rename_input`, `loadout_name_input`) drive it.
    if keys.just_pressed(KeyCode::Escape) {
        pick.clear();
        city.close_counters();
        return;
    }
    // E interacts with whichever other district the avatar is standing in.
    if keys.just_pressed(KeyCode::KeyE) {
        if let Some(i) = city.near {
            toggle_district(i, &mut city, &net, &mut craft, &mut pick);
        }
    }
}

/// Walk the avatar around the plaza with WASD/arrows (camera-relative), softly
/// colliding out of building anchors and clamped to the plaza. Client-local — the
/// city has no server-side simulation (see docs/proposals/last-city.md).
/// The camera-relative planar basis for town walking: `(forward, right)` in world xz,
/// for a camera yaw in DEGREES (at yaw 0 the camera looks toward -z).
///
/// `right` is `fwd` rotated +90° in the xz plane — at yaw 0 that is `(1, 0)` = +x = east,
/// which is where the screen's right edge actually is. It used to be `(fwd.y, -fwd.x)`,
/// the opposite, so A/D **and** the walk-facing derived from the motion vector both came
/// out mirrored in town (`LC-2`). The overworld's own mover has always used this handedness;
/// the two screens agreeing is the whole point of naming it once.
pub(crate) fn planar_basis(yaw_deg: f32) -> (Vec2, Vec2) {
    let yaw = yaw_deg.to_radians();
    let fwd = Vec2::new(-yaw.sin(), -yaw.cos()); // W = into the screen
    (fwd, Vec2::new(-fwd.y, fwd.x))
}

/// Whether a panel has the screen and the keyboard, so the town behind it stands down.
pub(crate) fn panel_open(city: &CityUi, overlay: &Overlay) -> bool {
    city.party_open || city.any_counter_open() || overlay.kind.is_some()
}

/// How far behind the plaza the avatar may walk: up to the Shifting Lands gate.
const CITY_WALK_REACH: f32 = -WORLD_GATE_Z - 1.0;

pub(crate) fn city_move(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    look: Res<hd2d::Look>,
    session: Res<Session>,
    city: Res<CityUi>,
    overlay: Res<Overlay>,
    streets: Option<Res<crate::town::Streets>>,
    mut q: Query<&mut Transform, With<CityPlayer>>,
) {
    let Ok(mut tf) = q.single_mut() else { return };
    if session.entered {
        return; // stepping through the gate — stop walking
    }
    // WASD is also four letters of a hero's name, and the arrows walk a counter's rows.
    if panel_open(&city, &overlay) {
        return;
    }
    let (fwd, right) = planar_basis(look.cam_yaw);
    let mut m = Vec2::ZERO;
    if keys.pressed(KeyCode::KeyW) || keys.pressed(KeyCode::ArrowUp) {
        m += fwd;
    }
    if keys.pressed(KeyCode::KeyS) || keys.pressed(KeyCode::ArrowDown) {
        m -= fwd;
    }
    if keys.pressed(KeyCode::KeyD) || keys.pressed(KeyCode::ArrowRight) {
        m += right;
    }
    if keys.pressed(KeyCode::KeyA) || keys.pressed(KeyCode::ArrowLeft) {
        m -= right;
    }
    if m.length_squared() <= 1e-6 {
        return;
    }
    let step = m.normalize() * 9.0 * time.delta_secs();
    let here = Vec2::new(tf.translation.x, tf.translation.z);
    // ⚠️ THE BOUND USED TO BE A 25-UNIT CIRCLE AROUND THE PLAZA, AND A CIRCLE CANNOT HOLD
    // THIS SHAPE. The town stands on a shelf with a BRIDGE leaving it (see
    // `coast::city_bridge`), so the walkable ground is a broad disc with a long
    // narrow arm — a circle either pens you onto the shelf, in which case the crossing out
    // of town is a backdrop you can never set foot on, or it is wide enough to reach the arm
    // and then also lets you walk out over open water either side of it.
    //
    // The land itself is the bound now: you may walk to the water's edge and no further,
    // which is the same rule the overworld collides against — and it funnels you onto the
    // bridge without a single authored waypoint. SLIDE rather than stop on a refusal (the
    // axes tried separately, exactly as `Arena::apply_move` does it), or walking into the
    // shore at an angle sticks you to it instead of running along it. `city_sea_depth`
    // counts the span's deck as land, so the walk bound follows the crossing by
    // construction rather than by a second copy of where the crossing is.
    let clear = |p: Vec2| streets.as_ref().is_none_or(|s| s.0.clear(p));
    let stuck = !clear(here);
    let walkable = |p: Vec2| {
        meld_proto::coast::city_sea_depth(p.x, p.y) <= 0.0 && p.y >= -CITY_WALK_REACH && (stuck || clear(p))
    };
    let mut pos = here + step;
    if !walkable(pos) {
        pos = Vec2::new(here.x + step.x, here.y);
        if !walkable(pos) {
            pos = Vec2::new(here.x, here.y + step.y);
            if !walkable(pos) {
                return;
            }
        }
    }
    tf.translation.x = pos.x;
    tf.translation.z = pos.y;
    // …and stand on it. The bay reaches the waterfront now, so the walk down to the strand
    // and out along the bridge is a walk over real ground — see `ground_at`.
    tf.translation.y = ground_at(pos.x, pos.y);
}

/// Orbit-follow the avatar with the HD-2D camera (mirrors `hd2d_follow`).
#[allow(clippy::type_complexity)]
/// The framing the town is composed for, remembered the first time it is seen.
///
/// The city and the overworld share ONE `hd2d::Look`, and the overworld lets the player drag
/// the camera around — so you arrive in town at whatever angle you happened to leave the
/// maze at, and, because `city_move` takes its basis from `look.cam_yaw`, WASD points
/// somewhere different every time too. Reported from play as the camera angle always being
/// different on the way back.
///
/// ⚠️ **Captured rather than hardcoded**, so a `LOOK_FILE` survey camera still wins. A
/// constant here would quietly override every `MELD_CITY` screenshot the moment somebody
/// pointed the look file at the plaza — which is the whole reason that file exists.
#[derive(Resource, Clone, Copy)]
pub(crate) struct CityView {
    yaw: f32,
    pitch: f32,
    dist: f32,
}

/// Low and far enough back for the houses behind the square to be in the picture.
pub(crate) const TOWN_PITCH: f32 = 25.0;
const TOWN_DIST: f32 = 31.0;

/// Frame the town the way it was first framed.
///
/// The city is an AUTHORED space — its districts, its coast and its skyline are composed for
/// a view — so arriving at it should look the same every time, the way walking into a room
/// does. Turning the camera WHILE you are there is still yours; it is only the arrival that
/// is fixed, and the next arrival resets it again.
pub(crate) fn city_frame_camera(
    mut commands: Commands,
    mut look: ResMut<hd2d::Look>,
    saved: Option<Res<CityView>>,
) {
    match saved {
        // Seen before: put the camera back where the town is meant to be looked at from.
        Some(v) => {
            look.cam_yaw = v.yaw;
            look.cam_pitch = v.pitch;
            look.cam_dist = v.dist;
        }
        // First arrival IS the composition, whatever set it — the default, or a look file.
        None => {
            let plain = hd2d::Look::default();
            if (look.cam_pitch, look.cam_dist) == (plain.cam_pitch, plain.cam_dist) {
                (look.cam_pitch, look.cam_dist) = (TOWN_PITCH, TOWN_DIST);
            }
            commands.insert_resource(CityView {
                yaw: look.cam_yaw,
                pitch: look.cam_pitch,
                dist: look.cam_dist,
            });
        }
    }
}

pub(crate) fn city_camera(
    look: Res<hd2d::Look>,
    time: Res<Time>,
    players: Query<&Transform, (With<CityPlayer>, Without<Camera3d>)>,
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
    let Ok(p) = players.single() else { return };
    // `1.0 + y`, the same rule `hd2d_follow` uses on the overworld: the avatar has a real
    // elevation in town now (the beach falls to the waterline and the bridge deck stands above
    // it), and a camera pinned to y = 1.0 lets the hero sink out of frame as they walk down
    // to the water.
    let target = Vec3::new(p.translation.x, 1.0 + p.translation.y, p.translation.z);
    if let Ok((mut t, mut proj, bloom, dof, fog)) = cam_q.single_mut() {
        *t = hd2d::camera_transform(&look, target, time.elapsed_secs());
        hd2d::apply_post(
            &look,
            &mut proj,
            bloom.map(|b| b.into_inner()),
            dof.map(|d| d.into_inner()),
            fog.map(|f| f.into_inner()),
        );
    }
}

/// Track which district the avatar is standing in (nearest whose radius contains
/// it), for the contextual interact prompt.
pub(crate) fn city_interact(players: Query<&Transform, With<CityPlayer>>, mut city: ResMut<CityUi>) {
    let Ok(p) = players.single() else {
        city.near = None;
        return;
    };
    let pos = Vec2::new(p.translation.x, p.translation.z);
    let mut best: Option<(usize, f32)> = None;
    for (i, d) in CITY_DISTRICTS.iter().enumerate() {
        let dist = pos.distance(Vec2::new(d.x, d.z));
        if dist <= d.radius && best.is_none_or(|(_, b)| dist < b) {
            best = Some((i, dist));
        }
    }
    let near = best.map(|(i, _)| i);
    if city.shop_open
        && !crate::flags::shop_preview_flag()
        && !near.is_some_and(|i| matches!(CITY_DISTRICTS[i].action, CityAction::Shop))
    {
        city.shop_open = false;
    }
    if city.craft_open
        && !crate::flags::forge_preview_flag()
        && !near.is_some_and(|i| matches!(CITY_DISTRICTS[i].action, CityAction::Craft))
    {
        city.craft_open = false;
    }
    if city.board_open
        && !crate::flags::wall_preview_flag()
        && !near.is_some_and(|i| matches!(CITY_DISTRICTS[i].action, CityAction::Vanguard))
    {
        city.board_open = false;
    }
    if city.hunts_open
        && !crate::flags::hunts_preview_flag()
        && !near.is_some_and(|i| matches!(CITY_DISTRICTS[i].action, CityAction::Hunts))
    {
        city.hunts_open = false;
        city.bounty_tab = false;
    }
    if city.guild_open && !near.is_some_and(|i| matches!(CITY_DISTRICTS[i].action, CityAction::Guild)) {
        city.guild_open = false;
    }
    if city.library_open && !near.is_some_and(|i| matches!(CITY_DISTRICTS[i].action, CityAction::Library)) {
        city.library_open = false;
    }
    city.near = near;
}

pub(crate) fn render_city(
    session: Res<Session>,
    city: Res<CityUi>,
    notice: Res<Notice>,
    time: Res<Time>,
    overlay: Res<Overlay>,
    craft: Res<CraftData>,
    unlocks: Res<UnlocksRes>,
    mut q_status: Query<&mut Text, With<CityStatusText>>,
    mut strip: Query<&mut Node, With<CityStrip>>,
) {
    if let Ok(mut t) = q_status.single_mut() {
        let prompt = if !session.status.is_empty() {
            session.status.clone()
        } else if let Some(i) = city.near {
            let d = &CITY_DISTRICTS[i];
            district_prompt(d, beaten(d, &unlocks.owned))
        } else {
            "[WASD] walk    [E] use what you are standing at".to_string()
        };
        // The counters live in the centred three-column panel now — a shop is a menu, and
        // a menu belongs where the eye already is — so this strip is back to the one thing
        // a strip is good for: the walking-around prompt. The anvil's HEAT stays, because
        // it is a timing bar, and a bar that jumps around under the rows you are reading is
        // worse than one that holds still at the foot of the screen.
        // The server's own words win over the client's guess at them: a counter reply
        // ("the board pays 200c", or why it will not) arrives on `Notice`, and until it
        // reached this strip it was spoken to nobody — town has no other line.
        let spoken = notice
            .live(time.elapsed_secs_f64())
            .map(str::to_string)
            .or_else(|| (!city.notice.is_empty()).then(|| city.notice.clone()))
            .or_else(|| (city.craft_open && !craft.last.is_empty()).then(|| craft.last.clone()))
            .map(|said| capital(&said));
        let prompt = (!panel_open(&city, &overlay)).then_some(prompt);
        let want = spoken.into_iter().chain(prompt).collect::<Vec<_>>().join("\n");
        let show = if want.is_empty() { Display::None } else { Display::Flex };
        for mut node in &mut strip {
            if node.display != show {
                node.display = show;
            }
        }
        if **t != want {
            **t = want;
        }
    }
}

/// Replies are written lower-case so `sound::workshop_cue` can tell them by their first word.
pub(crate) fn capital(said: &str) -> String {
    let mut c = said.chars();
    c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

/// The walk-up line for the district you are standing in: its name, what it is for, and
/// the one key that does it.
///
/// The name alone is scenery to anyone who has not been told what a Drill Yard is.
/// What the Shifting Lands gate, and the old practice-dive key, say while world mode is locked.
pub(crate) const WORLD_LOCKED: &str = "World mode is not open yet. The Sunken Garden [9] and The Underfold [8] are the ways out of town.";

/// The server holds the same rule (`delve_to_enter`); this only keeps the descent screen
/// honest about where you are going.
pub(crate) fn delve_to_take(at: Option<&'static str>, owned: &[String]) -> &'static str {
    if !meld_proto::delves::first_delve_done(owned) {
        return meld_proto::delves::FIRST;
    }
    at.unwrap_or_else(|| meld_proto::delves::steer(owned))
}

/// Whether a DEV/QA flag is holding the town still for a capture, so a brand-new account
/// (which every embedded run is) is not marched down the first delve out of the frame.
fn a_flag_holds_the_town() -> bool {
    use crate::flags::*;
    autoplay_flag()
        || city_idle_flag()
        || shop_preview_flag()
        || forge_preview_flag()
        || heat_preview_flag()
        || tally_preview_flag()
        || wall_preview_flag()
        || hunts_preview_flag()
        || yard_preview_flag()
        || demo_flag()
}

/// Once per launch, and only while there is a single hero to send: after that the player has a
/// party to choose first.
pub(crate) fn send_a_new_account_down_the_first_delve(
    net: NonSend<NetRes>,
    unlocks: Res<crate::UnlocksRes>,
    mut session: ResMut<Session>,
    mut city: ResMut<CityUi>,
    mut next: ResMut<NextState<Screen>>,
    lobby: Res<LobbyData>,
    mut decided: Local<bool>,
) {
    if *decided || !unlocks.loaded {
        return;
    }
    *decided = true;
    if a_flag_holds_the_town()
        || lobby.in_lobby
        || session.entered
        || unlocks.party_slots > 1
        || meld_proto::delves::first_delve_done(&unlocks.owned)
    {
        return;
    }
    // The Drill Yard asks a party-less account to muster one; an account that has not
    // finished the first delve has exactly one hero to muster, so it is not asked.
    city.party_open = false;
    city.notice.clear();
    set_out(meld_proto::delves::FIRST, 0, &mut session, &net, &mut next);
}

pub(crate) fn district_prompt(d: &District, beaten: bool) -> String {
    let key = match d.action {
        CityAction::World => "[E] locked",
        CityAction::Vault => "[E] open",
        CityAction::Shop => "[E] browse",
        CityAction::Craft => "[E] work",
        CityAction::Vanguard | CityAction::Hunts | CityAction::Library => "[E] read",
        CityAction::Party => "[E] muster",
        CityAction::Guild => "[E] go in",
        // **THE LAST THING YOU DO BEFORE DIVING IS CHECK YOUR KIT, so the gate says where
        // it is.** The gear screen is `[G]` from anywhere in town, which is a key
        // you have to already know — and standing at the gate about to leave is exactly the
        // moment a player wants it and the one place nothing mentioned it. Reported from
        // play as there being no way to change gear or fill a bag before departing.
        CityAction::Delve(_) => "[G] gear    [E] descend",
    };
    format!("{} - {}    {key}", d.label, if beaten { "you have beaten it" } else { d.purpose })
}

#[cfg(test)]
/// The Wall with the world open and nothing on it.
pub(crate) fn overworld_board() -> VanguardBoardData {
    VanguardBoardData {
        loaded: true,
        season: 1,
        delves: Some(meld_proto::http::DelveBoardsResponse {
            season: 1,
            world_mode_open: true,
            delves: Vec::new(),
            guilds: Default::default(),
        }),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::{
        planar_basis, CITY_DISTRICTS, CITY_FOLK, CITY_WALK_REACH, STROLL_RADIUS, WORLD_GATE_Z,
    };
    use bevy::math::Vec2;
    use meld_proto::coast::city_sea_depth;

    #[test]
    fn a_list_moves_only_as_far_as_the_row_needs() {
        use super::out_of_view;
        assert_eq!(out_of_view(0.0, 30.0, 300.0), 0.0);
        assert_eq!(out_of_view(100.0, 30.0, 300.0), 0.0);
        assert!(out_of_view(200.0, 30.0, 300.0) > 65.0 && out_of_view(200.0, 30.0, 300.0) < 200.0);
        assert!(out_of_view(-200.0, 30.0, 300.0) < -65.0);
    }

    /// **NOTHING AUTHORED IN THIS TOWN MAY STAND IN THE SEA.**
    ///
    /// The city's shore is a `coast` constant and its contents are three tables here, and
    /// the two have no other relationship — so pulling the water in to where a player can
    /// see it (it stood thirty units past the edge of the picture) is exactly the kind of
    /// change that drowns a market stall, and there is no build error for it.
    #[test]
    fn every_district_and_townsperson_is_on_dry_land() {
        for d in CITY_DISTRICTS {
            // A district is a place you walk INTO, so its whole radius has to be dry.
            for i in 0..16 {
                let a = i as f32 / 16.0 * std::f32::consts::TAU;
                let (x, z) = (d.x + a.cos() * d.radius, d.z + a.sin() * d.radius);
                assert!(
                    city_sea_depth(x, z) < 0.0,
                    "{}'s radius reaches the sea at ({x:.1}, {z:.1})",
                    d.label
                );
            }
        }
        for (key, x, z, _, strolls) in CITY_FOLK {
            // A stroller's whole range, not just where it is posted — they wander.
            let reach = if *strolls { STROLL_RADIUS } else { 0.0 };
            for i in 0..16 {
                let a = i as f32 / 16.0 * std::f32::consts::TAU;
                let (px, pz) = (x + a.cos() * reach, z + a.sin() * reach);
                assert!(
                    city_sea_depth(px, pz) < 0.0,
                    "`{key}` can walk into the sea at ({px:.1}, {pz:.1})"
                );
            }
        }
    }

    /// World mode is locked (DG-16), so nobody walks round its gate and over the bridge.
    #[test]
    fn the_walk_out_of_town_ends_at_the_gate() {
        assert!((WORLD_GATE_Z..WORLD_GATE_Z + 2.0).contains(&-CITY_WALK_REACH), "stopped by nothing you can see");
        for step in 0..CITY_WALK_REACH as i32 {
            assert!(city_sea_depth(0.0, -step as f32) < 0.0, "the walk to the gate is wet at {step}");
        }
    }

    /// A sign error in this basis is invisible in a still frame — it only shows as motion —
    /// so the guard is a test. W walks into the screen and D walks screen-right, which at
    /// yaw 0 is EAST. Getting `right` backwards is `LC-2`: the town walked you the wrong way.
    #[test]
    fn town_walking_is_not_mirrored() {
        let (fwd, right) = planar_basis(0.0);
        assert!((fwd - Vec2::new(0.0, -1.0)).length() < 1e-5, "W at yaw 0 must go -z: {fwd:?}");
        assert!((right - Vec2::new(1.0, 0.0)).length() < 1e-5, "D at yaw 0 must go +x: {right:?}");

        // And at every yaw: orthonormal, and `right` is `fwd` turned the SAME way round
        // (a cross product with a consistent sign), not its mirror.
        for deg in (0..360).step_by(15) {
            let (f, r) = planar_basis(deg as f32);
            assert!((f.length() - 1.0).abs() < 1e-5 && (r.length() - 1.0).abs() < 1e-5);
            assert!(f.dot(r).abs() < 1e-5, "{deg}deg: basis is not orthogonal");
            // xz cross product f x r, same sign at every yaw.
            let cross = f.x * r.y - f.y * r.x;
            assert!((cross - 1.0).abs() < 1e-5, "{deg}deg: handedness flipped ({cross})");
        }
    }


    /// Travel has to leave you where [E] works, or the button is a worse version of walking.
    #[test]
    fn travelling_lands_you_inside_the_district_it_names() {
        for (i, d) in CITY_DISTRICTS.iter().enumerate() {
            let mut city = CityUi::default();
            let mut tf = Transform::from_xyz(0.0, 0.0, 0.0);
            travel_to(i, &mut city, &mut tf);
            assert_eq!(city.near, Some(i), "{} should read as the district you are in", d.label);
            let dist = ((tf.translation.x - d.x).powi(2) + (tf.translation.z - d.z).powi(2)).sqrt();
            assert!(
                dist < d.radius,
                "{} lands {dist:.1} away but its radius is {} - [E] would not fire",
                d.label,
                d.radius
            );
        }
    }

    /// And an out-of-range index is a no-op rather than a teleport to the origin.
    #[test]
    fn travelling_nowhere_moves_nothing() {
        let mut city = CityUi::default();
        let mut tf = Transform::from_xyz(3.0, 0.0, 4.0);
        travel_to(99, &mut city, &mut tf);
        assert_eq!(tf.translation.x, 3.0);
        assert_eq!(tf.translation.z, 4.0);
        assert_eq!(city.near, None);
    }

    /// A district's NAME is the city's fiction; a player still has to be told what the
    /// room is for. Both halves are required, so a new district cannot ship as scenery.
    #[test]
    fn every_district_says_what_it_is_for() {
        for d in CITY_DISTRICTS {
            assert!(!d.label.is_empty(), "a nameless district");
            assert!(!d.purpose.is_empty(), "{} does not say what it is for", d.label);
            // The nav column is one sixth of the window: a paragraph does not fit, and a
            // purpose that wraps to three lines is one nobody reads.
            assert!(
                d.purpose.len() <= 48,
                "{}'s purpose is too long for the column: {:?}",
                d.label,
                d.purpose
            );
            assert!(
                d.purpose.chars().next().is_some_and(|c| c.is_lowercase()),
                "{}'s purpose reads as a phrase under the name, not a title: {:?}",
                d.label,
                d.purpose
            );
        }
    }

    /// DG-16: world mode's entrance stands in town, says it is not open, and is the only
    /// district whose key does nothing but say so. The Underfold is the way out.
    #[test]
    fn the_world_entrance_is_shown_and_locked() {
        let world: Vec<_> =
            CITY_DISTRICTS.iter().filter(|d| matches!(d.action, CityAction::World)).collect();
        assert_eq!(world.len(), 1, "exactly one world-mode entrance");
        let prompt = district_prompt(world[0], false);
        assert!(prompt.contains("world mode") && prompt.contains("not open"), "{prompt}");
        assert!(prompt.contains("[E] locked") && !prompt.contains("ENTER"), "{prompt}");
        assert!(WORLD_LOCKED.contains("The Underfold"), "the lock points at the way out");
        let delve = CITY_DISTRICTS.iter().find(|d| matches!(d.action, CityAction::Delve(_)));
        assert!(delve.is_some_and(|d| district_prompt(d, false).contains("[E] descend")));
    }

    #[test]
    fn every_delve_has_a_mouth_in_town() {
        for want in meld_proto::delves::DELVES {
            let at: Vec<(usize, &District)> = CITY_DISTRICTS
                .iter()
                .enumerate()
                .filter(|(_, d)| matches!(d.action, CityAction::Delve(k) if k == want.key))
                .collect();
            assert_eq!(at.len(), 1, "{} needs exactly one mouth in town", want.key);
            let (i, d) = at[0];
            assert_eq!(d.label, want.name, "the district wears the delve's own name");
            assert_eq!(d.purpose, want.purpose, "and says what the registry says it is for");
            assert!(
                WORLD_LOCKED.contains(&format!("{} [{}]", want.name, i + 1)),
                "the locked gate points at {} by its travel key",
                want.name
            );
        }
    }

    /// DG-21: from the plaza (or the tap Dive button) a brand-new account goes down the
    /// gentle delve, while standing at a mouth goes down THAT delve.
    #[test]
    fn a_new_account_dives_into_the_first_delve() {
        use meld_proto::delves::{DEEP, FIRST, FIRST_DELVE_EARNS};
        assert_eq!(delve_to_take(None, &[]), FIRST);
        assert_eq!(delve_to_take(Some(DEEP), &[]), FIRST, "the first delve is the way in");
        let owned: Vec<String> = FIRST_DELVE_EARNS.iter().map(|k| k.to_string()).collect();
        assert_eq!(delve_to_take(None, &owned), DEEP, "steered on once the first is done");
        assert_eq!(delve_to_take(Some(FIRST), &owned), FIRST, "the mouth you stand at wins");
    }

    #[test]
    fn a_walk_up_prompt_names_the_room_what_it_does_and_one_key() {
        for d in CITY_DISTRICTS {
            let line = district_prompt(d, false);
            assert!(line.contains(d.label), "{line} does not name the district");
            assert!(line.contains(d.purpose), "{line} does not say what it is for");
            assert!(line.contains("[E]"), "{line} offers no key");
        }
    }

    /// Every town panel has to be closable, by BOTH exits.
    ///
    /// The claims board shipped with no way out at all: `Escape` ran a hand-written chain of
    /// `else if`s over the panel flags and `hunts_open` was simply not in it, while travel
    /// lands you inside a district so walking away could not close it either. Both exits go
    /// through `close_counters` now, and this holds that helper against `any_counter_open`
    /// so the two cannot disagree about what "a counter is open" means.
    ///
    /// The flag list below is still written by hand — Rust cannot enumerate struct fields —
    /// so this does not automatically catch a NEW panel. What it does catch is the thing that
    /// actually went wrong: one of the two helpers knowing about a flag the other does not.
    #[test]
    fn every_town_panel_can_be_closed() {
        let panels: [(&str, fn(&mut CityUi)); 8] = [
            ("garden first", |c| c.garden_card = Some(crate::garden_first::Card::First)),
            ("conditions", |c| c.conditions = true),
            ("shop", |c| c.shop_open = true),
            ("craft", |c| c.craft_open = true),
            ("board", |c| c.board_open = true),
            ("hunts", |c| c.hunts_open = true),
            ("guild", |c| c.guild_open = true),
            ("library", |c| c.library_open = true),
        ];
        for (name, open) in panels {
            let mut city = CityUi::default();
            open(&mut city);
            assert!(city.any_counter_open(), "{name} is open but nothing reports it");
            city.close_counters();
            assert!(!city.any_counter_open(), "{name} survived close_counters");
        }
        // …and all at once, since nothing stops two being open together.
        let mut city = CityUi::default();
        for (_, open) in panels {
            open(&mut city);
        }
        city.bounty_tab = true;
        city.close_counters();
        assert!(!city.any_counter_open(), "a counter survived a blanket close");
        assert!(!city.bounty_tab, "the board's side should reset with it");
    }

    /// The board's row order is also its CLAIM order — the digits and the row chips index
    /// straight into the list — so the sort has to happen where the list is built, and
    /// finished work has to come first or a player scrolls past eight rows to find the one
    /// they came home for.
    #[test]
    fn finished_hunts_sit_at_the_top_of_the_board() {
        let hunt = |name: &str, claimable: bool, claimed: bool| crate::net::HuntLine {
            name: name.into(),
            claimable,
            claimed,
            ..Default::default()
        };
        let mut rows = [
            hunt("paid", false, true),
            hunt("working", false, false),
            hunt("done", true, false),
            hunt("working two", false, false),
            hunt("done two", true, false),
        ];
        rows.sort_by_key(|h| h.board_order());
        let order: Vec<&str> = rows.iter().map(|h| h.name.as_str()).collect();
        assert_eq!(
            order,
            vec!["done", "done two", "working", "working two", "paid"],
            "claimable first, then in hand, then paid - stable inside each group"
        );
    }

    /// Every district needs a number a player can press. This caught the first version
    /// advertising [1]-[6] against seven districts — the Vanguard Wall had no key.
    #[test]
    fn every_district_has_a_travel_key() {
        assert!(
            TRAVEL_KEYS.len() >= CITY_DISTRICTS.len(),
            "{} districts but only {} travel keys",
            CITY_DISTRICTS.len(),
            TRAVEL_KEYS.len()
        );
    }


    /// The Drill Yard is the one screen in town with TWO text fields and a save button
    /// sharing one keyboard, so the thing that breaks is the wiring, not the arithmetic.
    /// These run the real systems.
    fn yard_app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_non_send(NetRes(crate::net::start("http://127.0.0.1:1".into())))
            .insert_resource(ButtonInput::<KeyCode>::default())
            .insert_resource(CityUi { party_open: true, ..Default::default() })
            .insert_resource(HeroRename::default())
            .insert_resource(AccountHeroNames {
                names: vec!["Ash".into(), "Bex".into()],
                classes: vec!["explorer".into(), "hunter".into()],
                ..Default::default()
            })
            .insert_resource(Session { party: vec!["explorer".into()], ..Default::default() })
            .insert_resource(UnlocksRes::default())
            .insert_resource(LoadoutData::default())
            .add_systems(
                Update,
                (
                    party_panel_buttons,
                    yard_rename_input,
                    loadout_buttons,
                    loadout_name_input,
                    loadout_name_caret,
                ),
            );
        app
    }

    fn press(app: &mut App, key: KeyCode) {
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(key);
        app.update();
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().clear();
    }

    /// ⚠️ **PRESS AND RELEASE, WHICH [`press`] ABOVE DOES NOT.** `ButtonInput::press` only
    /// records `just_pressed` when the key was not ALREADY down, and `clear()` leaves it
    /// down — so `press(Enter)` twice in one test fires once, and the second commit
    /// silently never happens. That reproduces as "you can only rename one hero", which is
    /// a bug in the harness rather than in the game; anything that taps the same key twice
    /// has to use this.
    fn tap(app: &mut App, key: KeyCode) {
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(key);
        app.update();
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(key);
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().clear();
        app.update();
    }

    fn type_name(app: &mut App, text: &str) {
        for c in text.chars() {
            let key = match c {
                'a' => KeyCode::KeyA,
                'b' => KeyCode::KeyB,
                'c' => KeyCode::KeyC,
                'd' => KeyCode::KeyD,
                _ => unreachable!("extend `type_name` for {c}"),
            };
            tap(app, key);
        }
    }

    #[test]
    fn enter_never_starts_a_delve_and_e_at_a_mouth_does() {
        let mut app = yard_app();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<Screen>()
            .insert_resource(Autoplay(false))
            .insert_resource(CityIdle(false))
            .init_resource::<Overlay>()
            .init_resource::<OverlayTab>()
            .init_resource::<InventoryData>()
            .init_resource::<CraftData>()
            .init_resource::<MainMenu>()
            .init_resource::<Tutorial>()
            .init_resource::<CounterPick>()
            .init_resource::<tutorial_predive::TutorialPreDive>()
            .init_resource::<LobbyData>()
            .add_systems(Update, city_input);
        let mouth = CITY_DISTRICTS.iter().position(|d| {
            matches!(d.action, CityAction::Delve(k) if k == meld_proto::delves::FIRST)
        });
        app.world_mut().insert_resource(CityUi { near: mouth, ..default() });
        tap(&mut app, KeyCode::Enter);
        assert!(!app.world().resource::<Session>().entered, "Enter went down");
        tap(&mut app, KeyCode::KeyE);
        assert!(app.world().resource::<Session>().entered, "[E] at the mouth did not");
    }

    /// DG-63: gear is one press away in town, on the hero it was asked for.
    #[test]
    fn gear_opens_from_the_key_and_from_under_a_hero() {
        let mut app = yard_app();
        app.init_resource::<Overlay>()
            .init_resource::<MainMenu>()
            .init_resource::<EquipPicker>()
            .init_resource::<EquipSelection>()
            .init_resource::<InventoryData>()
            .init_resource::<Tutorial>()
            .init_resource::<tutorial_predive::TutorialPreDive>()
            .add_systems(Update, open_town_gear);
        app.world_mut().resource_mut::<CityUi>().party_open = true;
        press(&mut app, KeyCode::KeyG);
        assert!(app.world().resource::<Overlay>().kind.is_none(), "the yard is typed into");
        app.world_mut().spawn((YardGearButton(2), Pressed));
        app.update();
        let menu = app.world().resource::<MainMenu>();
        assert!((menu.section, menu.member, menu.pane) == (Some(MenuSection::Party), 2, Some(MenuPane::Equipment)));
        assert!(!app.world().resource::<CityUi>().party_open);
        app.world_mut().resource_mut::<Overlay>().kind = None;
        tap(&mut app, KeyCode::KeyG);
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(KeyCode::KeyG);
        tap(&mut app, KeyCode::KeyG);
        assert!(app.world().resource::<Overlay>().kind == Some(OverlayKind::Inventory));
        assert_eq!(app.world().resource::<MainMenu>().member, 0);
    }

    /// UX-45: a counter does not take the way into the menu away, and the menu closes the counter.
    #[test]
    fn the_corner_menu_is_there_at_a_counter() {
        let mut app = yard_app();
        app.init_resource::<Overlay>()
            .init_resource::<MainMenu>()
            .init_resource::<EquipPicker>()
            .init_resource::<EquipSelection>()
            .init_resource::<InventoryData>()
            .init_resource::<Tutorial>()
            .init_resource::<tutorial_predive::TutorialPreDive>()
            .add_systems(Update, (open_town_gear, show_corner_menu).chain());
        let corner = app.world_mut().spawn((CornerMenu, Node::default())).id();
        let shown = |app: &App| app.world().get::<Node>(corner).unwrap().display;
        app.world_mut().resource_mut::<CityUi>().shop_open = true;
        app.update();
        assert_eq!(shown(&app), Display::Flex);
        app.world_mut().spawn((CityActionButton(CityAct::Gear), Pressed));
        app.update();
        assert!(app.world().resource::<Overlay>().kind == Some(OverlayKind::Inventory));
        assert!(!app.world().resource::<CityUi>().any_counter_open());
        assert_eq!(shown(&app), Display::None, "the menu is up, and it has its own way out");
        app.world_mut().resource_mut::<Overlay>().kind = None;
        app.world_mut().resource_mut::<Tutorial>().town_step = Some(0);
        app.world_mut().spawn((CityActionButton(CityAct::Gear), Pressed));
        app.update();
        assert!(app.world().resource::<Overlay>().kind.is_none(), "it opened behind the welcome card");
        assert_eq!(shown(&app), Display::Flex);
    }

    /// **RENAMING TWO HEROES IN A ROW IS ONE GESTURE TWICE**, and each Enter commits the
    /// hero whose card is open — not the one before it. Reported from play as only the
    /// first rename sticking.
    #[test]
    fn every_hero_can_be_renamed_in_turn() {
        let mut app = yard_app();
        app.world_mut().spawn((YardRenameButton(0), Pressed));
        app.update();
        assert_eq!(app.world().resource::<HeroRename>().slot, Some(0));
        type_name(&mut app, "a");
        tap(&mut app, KeyCode::Enter);
        assert!(
            app.world().resource::<HeroRename>().slot.is_none(),
            "Enter has to close the field, or the next click cannot open one"
        );
        app.world_mut().spawn((YardRenameButton(1), Pressed));
        app.update();
        assert_eq!(
            app.world().resource::<HeroRename>().slot,
            Some(1),
            "a committed rename must leave the next hero's rename openable"
        );
        type_name(&mut app, "d");
        tap(&mut app, KeyCode::Enter);
        let names = &app.world().resource::<AccountHeroNames>().names;
        assert_eq!(names[0], "Asha", "the first rename was undone by the second");
        assert_eq!(names[1], "Bexd", "the second rename never landed");
    }

    /// **A RENAME WRITES THE LOCAL COPY, OR IN TOWN IT WRITES NOTHING THE PLAYER SEES.**
    /// The server answers a run-less rename with an empty roster, which is exactly when
    /// the party's names are read from [`AccountHeroNames`] — so a path that only sends the message
    /// watches the card revert. Held on the shared commit, because the menu's own [R] took
    /// the other path for as long as both existed.
    #[test]
    fn a_rename_lands_locally_so_town_can_see_it() {
        let net = NetRes(crate::net::start("http://127.0.0.1:1".into()));
        let mut names = AccountHeroNames {
            names: vec!["Ash".into(), "Bex".into()],
            ..Default::default()
        };
        commit_hero_rename(&net, &mut names, 1, "  Cy  ");
        assert_eq!(names.names[1], "Cy", "the name is trimmed and written where town reads it");
        commit_hero_rename(&net, &mut names, 3, "Dee");
        assert_eq!(names.names[3], "Dee", "a slot past the end grows the list rather than dropping the rename");
        assert_eq!(names.names[2], "", "the slot it grew past is unnamed, not a copy of a neighbour");
        commit_hero_rename(&net, &mut names, 1, "   ");
        assert_eq!(names.names[1], "Cy", "an empty name is refused, never written as a blank card");
    }

    /// **"RENAME" OPENS AN EDIT; ENTER COMMITS IT.** It used to apply whatever happened to
    /// be in the name field at that instant, so the ordinary gesture — click rename, then
    /// type — did nothing at all, and its only complaint went to the town status strip
    /// underneath the yard's own scrim.
    #[test]
    fn renaming_a_saved_party_is_click_type_enter() {
        let mut app = yard_app();
        app.world_mut().resource_mut::<LoadoutData>().list =
            vec![meld_client::net::LoadoutLine { name: "Reapers".into(), classes: vec!["explorer".into()] }];
        app.world_mut().spawn((LoadoutRenameButton("Reapers".into()), Pressed));
        app.update();
        let city = app.world().resource::<CityUi>();
        assert_eq!(city.loadout_rename.as_deref(), Some("Reapers"), "the click must arm the edit");
        assert_eq!(city.loadout_name, "Reapers", "the field starts from the name it HAS");
        type_name(&mut app, "a");
        assert_eq!(app.world().resource::<CityUi>().loadout_name, "Reapersa");
        tap(&mut app, KeyCode::Enter);
        let city = app.world().resource::<CityUi>();
        assert!(city.loadout_rename.is_none(), "Enter commits and closes the edit");
        assert!(city.loadout_name.is_empty(), "a committed field does not keep its contents");
    }

    /// Esc drops the edit and leaves the saved party alone — and, crucially, does NOT then
    /// fall through to the save arm the way an un-armed Enter would.
    #[test]
    fn esc_drops_a_saved_party_rename() {
        let mut app = yard_app();
        app.world_mut().resource_mut::<CityUi>().loadout_rename = Some("Reapers".into());
        app.world_mut().resource_mut::<CityUi>().loadout_name = "Reapersa".into();
        tap(&mut app, KeyCode::Escape);
        let city = app.world().resource::<CityUi>();
        assert!(city.loadout_rename.is_none());
        assert!(city.loadout_name.is_empty());
    }

    /// Closing the yard ends the edit, so reopening it does not point the next Enter at a
    /// party the player is no longer looking at.
    #[test]
    fn leaving_the_yard_ends_a_name_edit() {
        let mut app = yard_app();
        app.add_systems(Update, crate::yard_panel::party_panel);
        app.world_mut().resource_mut::<CityUi>().loadout_rename = Some("Reapers".into());
        app.world_mut().resource_mut::<CityUi>().loadout_name = "Reapersa".into();
        app.update();
        app.world_mut().resource_mut::<CityUi>().party_open = false;
        app.update();
        let city = app.world().resource::<CityUi>();
        assert!(city.loadout_rename.is_none(), "the edit outlived the panel that owns it");
        assert!(city.loadout_name.is_empty());
    }

    /// Open the rename the way the yard actually offers it: the button.
    fn open_rename(app: &mut App) {
        app.world_mut().resource_mut::<HeroRename>().slot = Some(0);
        app.world_mut().resource_mut::<HeroRename>().buffer = "Ash".into();
    }

    #[test]
    fn letters_land_in_the_hero_name_while_it_is_open() {
        let mut app = yard_app();
        open_rename(&mut app);
        for k in [KeyCode::KeyZ, KeyCode::KeyO, KeyCode::KeyE] {
            press(&mut app, k);
        }
        assert_eq!(
            app.world().resource::<HeroRename>().buffer,
            "Ashzoe",
            "each keystroke should land ONCE - two capture systems gave 'NNOoOo'"
        );
    }

    #[test]
    fn a_renamed_hero_keeps_the_name_locally_and_the_field_closes() {
        let mut app = yard_app();
        open_rename(&mut app);
        press(&mut app, KeyCode::KeyX);
        press(&mut app, KeyCode::Enter);
        let names = app.world().resource::<AccountHeroNames>();
        assert_eq!(names.names[0], "Ashx", "the name should stick without a run behind it");
        assert!(app.world().resource::<HeroRename>().slot.is_none(), "field should close");
    }

    /// Every letter has to reach the party-name field, including the "r" that used to
    /// open a rename dialog instead — a party called "Reapers" was untypeable.
    #[test]
    fn letters_name_the_party_when_no_hero_is_being_renamed() {
        let mut app = yard_app();
        for k in [KeyCode::KeyR, KeyCode::KeyE, KeyCode::KeyD] {
            press(&mut app, k);
        }
        assert_eq!(app.world().resource::<CityUi>().loadout_name, "red");
        assert!(
            app.world().resource::<HeroRename>().slot.is_none(),
            "typing a name must not open a rename dialog"
        );
    }

    #[test]
    fn a_class_lands_on_the_hero_that_was_pressed() {
        let mut app = yard_app();
        app.insert_resource(UnlocksRes {
            party_slots: 4,
            owned: vec!["class_explorer".into(), "class_hunter".into()],
            ..Default::default()
        });
        app.world_mut().resource_mut::<Session>().party = vec!["explorer".into(); 4];
        let card = app.world_mut().spawn((PartySlotButton(2), Pressed)).id();
        app.update();
        app.world_mut().entity_mut(card).despawn();
        app.world_mut().spawn((PartyClassButton("hunter"), Pressed));
        app.update();
        let session = app.world().resource::<Session>();
        assert_eq!(session.party, ["explorer", "explorer", "hunter", "explorer"]);
    }

    /// The two fields must not both eat the same keystroke: typing a hero's name should
    /// never also be typing the party's, or one of them is always wrong.
    #[test]
    fn the_two_text_fields_never_share_a_keystroke() {
        let mut app = yard_app();
        open_rename(&mut app);
        for k in [KeyCode::KeyQ, KeyCode::KeyW] {
            press(&mut app, k);
        }
        assert_eq!(app.world().resource::<HeroRename>().buffer, "Ashqw");
        assert_eq!(
            app.world().resource::<CityUi>().loadout_name,
            "",
            "the loadout name must stay empty while a hero is being renamed"
        );
    }

    use super::*;
    use meld_client::net::VanguardLine;

    fn line(rank: i32, name: &str, d: i32) -> VanguardLine {
        VanguardLine { rank, username: name.to_string(), max_distance: d, ..Default::default() }
    }

    #[test]
    fn wall_text_covers_flickering_empty_and_ranked() {
        let mut board = VanguardBoardData::default();
        assert!(wall_view(&board).flat().contains("flickers awake"));

        board = overworld_board();
        board.season = 2;
        let empty = wall_view(&board).flat();
        assert!(empty.contains("Season 2"), "{empty}");
        assert!(empty.contains("No name carved"), "{empty}");

        board.entries = (1..=8).map(|i| line(i, &format!("digger{i}"), 900 - i * 10)).collect();
        board.you = Some(4);
        let lit = wall_view(&board).flat();
        assert!(lit.contains("[1] 1. digger1 |  | d890"), "{lit}");
        // The wall has a column to itself now, so it shows the whole top ten rather than
        // the five that fitted on the city's one status line.
        assert!(lit.contains("[8] 8. digger8"), "{lit}");
        assert!(lit.contains("You are #4"), "{lit}");

        board.you = None;
        assert!(wall_view(&board).flat().contains("uncarved"));
    }
}

/// How a row stands at a counter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Shape {
    /// A line across the shelf: a switch, a name on the Wall.
    #[default]
    Row,
    /// A thing on the shelf: its picture, its name, its price.
    Tile,
    /// A paper pinned to the board.
    Notice,
}

/// One actionable thing at a counter.
///
/// `enabled` is advisory: the SERVER prices and refuses. A greyed row can still be looked at,
/// says what it is short of, and only its commit stands down.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct CounterRow {
    pub(crate) key: String,
    pub(crate) name: String,
    /// Which piece of gear it is, where two may share a name.
    pub(crate) thing: Option<String>,
    /// The one fact worth knowing next to the name: whose it is, what it adds.
    pub(crate) sub: String,
    pub(crate) shape: Shape,
    pub(crate) section: Option<(String, Option<Art>)>,
    pub(crate) art: Option<Art>,
    pub(crate) faces: Vec<Art>,
    /// The class of the hero wearing it.
    pub(crate) whose: Option<String>,
    /// How many of it the player already has, where it can be bought or made.
    pub(crate) have: Option<i32>,
    /// The state it is in, in a word: `on`, `3/8`, `floor 4`.
    pub(crate) tag: String,
    /// The color its name is in, where that says something.
    pub(crate) ink: Option<Color>,
    pub(crate) count: i32,
    pub(crate) enabled: bool,
    pub(crate) current: bool,
    pub(crate) describe: Vec<String>,
    /// The item it is, whose real effect is written over the description.
    pub(crate) supply: Option<&'static str>,
    /// What it is made of: the kind, how many are in the Vault, how many it takes.
    pub(crate) needs: Vec<(String, i32, i32)>,
    pub(crate) pays: Vec<(String, i64)>,
    pub(crate) wear: Option<(i32, i32)>,
    pub(crate) lock: Option<i32>,
    pub(crate) blocked: String,
    /// Chits per one of it. `0` for a row that is not priced (a recipe, a switch).
    pub(crate) unit_price: i64,
    /// Whether more than one can be had at once, and so whether an amount is offered.
    pub(crate) countable: bool,
    /// The most of it that can be had right now: chits for a buy, stock for a sell.
    pub(crate) max_qty: i32,
    /// The word on the button that commits it. Empty for a row there is nothing to do to.
    pub(crate) verb: String,
    /// What this row DOES, named, for a counter whose rows are not all the same kind of
    /// thing. A commit path that re-derived it from the row's position would drift the moment
    /// a row is added or a tier hides one.
    pub(crate) action: Option<&'static str>,
    /// A row that spends nothing and is undone by another press acts ON the press.
    pub(crate) instant: bool,
}

impl CounterRow {
    pub(crate) fn new(key: impl Into<String>, name: impl Into<String>) -> Self {
        Self { key: key.into(), name: name.into(), enabled: true, max_qty: 1, ..default() }
    }
    pub(crate) fn tile(mut self) -> Self {
        self.shape = Shape::Tile;
        self
    }
    pub(crate) fn of(mut self, art: Art) -> Self {
        self.art = Some(art);
        self
    }
    pub(crate) fn item(mut self, kind: impl Into<String>) -> Self {
        let kind = kind.into();
        self.supply = meld_proto::consumables::consumable(&kind).map(|c| c.key);
        self.of(Art::Item(kind))
    }
    pub(crate) fn under(mut self, section: Option<(String, Option<Art>)>) -> Self {
        self.section = section;
        self
    }
    pub(crate) fn worn_by(mut self, class: Option<&str>) -> Self {
        self.whose = class.map(str::to_string);
        self
    }
    /// Says how many of it the player already has.
    pub(crate) fn having(mut self, n: i32) -> Self {
        self.have = Some(n);
        self.sub = if n > 0 { format!("You have {n}") } else { "You have none".into() };
        self
    }
    pub(crate) fn tagged(mut self, tag: impl Into<String>) -> Self {
        self.tag = tag.into();
        self
    }
    pub(crate) fn dim(mut self, why: impl Into<String>) -> Self {
        self.enabled = false;
        self.blocked = why.into();
        self
    }
    pub(crate) fn cursor(mut self, on: bool) -> Self {
        self.current = on;
        self
    }
    /// What it does, in the player's words. One line per sentence.
    pub(crate) fn saying(mut self, lines: Vec<String>) -> Self {
        self.describe = lines;
        self
    }
    /// Priced, and how many of it are within reach.
    pub(crate) fn priced(mut self, unit: i64, max_qty: i32) -> Self {
        self.unit_price = unit;
        self.countable = max_qty > 1;
        self.max_qty = max_qty.max(1);
        self
    }
    /// The verb on its commit button.
    pub(crate) fn committed_by(mut self, verb: &str) -> Self {
        self.verb = verb.into();
        self
    }
    /// What committing it runs, for the counter's own commit arm to resolve.
    fn doing(mut self, action: &'static str) -> Self {
        self.action = Some(action);
        self
    }
    /// Which thing this is, whatever row it is on. An anvil row is renamed by what it makes.
    fn id(&self) -> &str {
        if let Some(thing) = &self.thing {
            return thing;
        }
        self.action.filter(|a| *a != "repair_one").unwrap_or(&self.name)
    }
    /// A switch: the same action, run on the press rather than on a confirm.
    fn flipping(mut self, action: &'static str) -> Self {
        self.instant = true;
        self.doing(action)
    }
}

/// The row the player has PICKED at the open counter, and how many of it they want.
///
/// A counter used to act on the press: a tap or a number key bought, sold or forged on the
/// spot. So nothing could describe what a thing did before you owned it, an amount was
/// always exactly one, and selling had no confirmation at all. Picking and committing are
/// two steps now, and the detail column is where the second one lives.
#[derive(Resource, Default, Clone, PartialEq, Debug)]
pub(crate) struct CounterPick {
    /// Index into the open [`CounterView`]'s rows.
    pub(crate) row: Option<usize>,
    pub(crate) qty: i32,
    /// Which thing that row was. Selling the last of a stack brings the next one up under the
    /// same index, and a second press must not sell that.
    held: Option<String>,
}

impl CounterPick {
    pub(crate) fn clear(&mut self) {
        *self = Self { qty: 1, ..default() };
    }

    /// Pick a row, starting at one of it.
    pub(crate) fn pick(&mut self, row: usize) {
        *self = Self { row: Some(row), qty: 1, held: None };
    }

    /// Nudge the amount, held inside `1..=max`.
    pub(crate) fn nudge(&mut self, by: i32, max: i32) {
        self.qty = (self.qty + by).clamp(1, max.max(1));
    }

    /// Stay on the thing picked as the rows round it change.
    pub(crate) fn follow(&mut self, view: &CounterView) {
        let Some(row) = self.row.filter(|_| !view.rows.is_empty()) else { return };
        let here = view.rows.get(row).map(CounterRow::id);
        match &self.held {
            None => self.held = here.map(str::to_string),
            Some(held) if here != Some(held.as_str()) => {
                self.row = view.rows.iter().position(|r| r.id() == held);
                self.qty = 1;
            }
            Some(_) => {}
        }
        if let Some(r) = self.row.and_then(|i| view.rows.get(i)) {
            self.qty = self.qty.clamp(1, r.max_qty.max(1));
        }
    }

    /// The thing picked is gone, so nothing is in hand until something else is.
    pub(crate) fn emptied(&self) -> bool {
        self.row.is_none() && self.held.is_some()
    }
}

/// A counter: its keeper and sides, its rows, and what the detail says with none in hand.
///
/// Rows as data is what lets each be pressed, pictured and tested. One chip in its nav column:
///
/// ⚠️ **A TAB AND A LEGEND LOOK IDENTICAL AND ARE NOT THE SAME THING.** The column used to
/// be `Vec<(String, bool)>` and `render_counter_panel` spawned every entry as a `Button`,
/// while `counter_click`'s nav arm was gated on `city.shop_open` — so the Forge's three
/// chips ("Recipes", "Anvil", "Bench"), the Wall's season, and the Bounty Board's own
/// **Hunts / Bounties** pair were all pressable and all did nothing. `UX-12` shipped
/// knowing about the Forge's ("legends rather than tabs") and it was survivable only
/// because nothing repainted under the cursor; once a chip LIGHTS when you point at it, a
/// chip that lights and does nothing is a worse lie than a label.
///
/// So a tab NAMES what pressing it does, exactly as [`CounterRow::action`] does, and the
/// panel spawns a button only for a tab that has one. `None` is a caption — the Forge's
/// column headings, the Wall's season, a live "3 to claim" count — and draws as text.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CounterTab {
    pub(crate) label: String,
    /// The side you are on. Exactly one chip per counter reads as current.
    pub(crate) on: bool,
    /// What pressing it turns the counter around to, for `counter_click` to resolve by
    /// name. `None` makes it a legend.
    pub(crate) action: Option<&'static str>,
}

impl CounterTab {
    /// A caption: it says where you are and cannot be pressed.
    fn legend(label: impl Into<String>, on: bool) -> Self {
        Self { label: label.into(), on, action: None }
    }
    /// A real tab: pressing it turns the counter around.
    pub(crate) fn tab(label: impl Into<String>, on: bool, action: &'static str) -> Self {
        Self { label: label.into(), on, action: Some(action) }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct CounterView {
    pub(crate) title: String,
    pub(crate) keeper: &'static str,
    pub(crate) purse: Option<i64>,
    pub(crate) nav: Vec<CounterTab>,
    pub(crate) rows: Vec<CounterRow>,
    pub(crate) detail: Vec<String>,
    pub(crate) says: Vec<String>,
}

impl CounterView {
    /// Which counter this is and which side of it is turned to you.
    pub(crate) fn side(&self) -> Vec<String> {
        let on = self.nav.iter().enumerate().filter(|(_, t)| t.on).map(|(i, _)| i.to_string());
        std::iter::once(self.title.clone()).chain(on).collect()
    }

    /// Everything the panel would draw, as one string. For tests: the panel walks the fields.
    #[cfg(test)]
    pub(crate) fn flat(&self) -> String {
        let mut out = self.title.clone();
        if let Some(chits) = self.purse {
            out.push_str(&format!("\n{chits} chits"));
        }
        for t in &self.nav {
            let legend = if t.action.is_some() { "" } else { " (legend)" };
            out.push_str(&format!("\n{}{}{legend}", if t.on { "> " } else { "  " }, t.label));
        }
        for r in &self.rows {
            if let Some((name, _)) = &r.section {
                out.push_str(&format!("\n== {name}"));
            }
            let key = if r.key.is_empty() { String::new() } else { format!("[{}] ", r.key) };
            let price = if r.unit_price > 0 { format!(" {}c", r.unit_price) } else { String::new() };
            let mut line = format!("\n{}{key}{} | {} | {}{price}", if r.current { "> " } else { "  " }, r.name, r.sub, r.tag);
            if r.count > 1 {
                line.push_str(&format!(" x{}", r.count));
            }
            for (kind, have, need) in &r.needs {
                line.push_str(&format!(" {have}/{need} {}", crate::icons::display_name(kind)));
            }
            if !r.enabled {
                line.push_str(&format!(" (dim: {})", r.blocked));
            }
            out.push_str(&line);
        }
        for l in &self.detail {
            out.push_str(&format!("\n{l}"));
        }
        out
    }
}

/// The Apothecary's counter: the shelf and the Requisition's plain gear on the buy side,
/// the Broker's quotes on the sell side.
pub(crate) fn shop_view(shop: &ShopData, inv: &InventoryData, side: ShopSide) -> CounterView {
    let selling = side != ShopSide::Buy;
    let mut v = CounterView {
        title: if selling { "The Broker".into() } else { shop.vendor.clone() },
        keeper: if selling { "npc_broker" } else { "npc_apothecary_keeper" },
        purse: Some(inv.chits),
        nav: vec![
            CounterTab::tab("Buy", side == ShopSide::Buy, "buy"),
            CounterTab::tab("Sell materials", side == ShopSide::SellMaterials, "sell"),
            CounterTab::tab("Sell gear", side == ShopSide::SellGear, "sell_gear"),
        ],
        ..default()
    };
    if !shop.loaded {
        v.detail = vec!["The Apothecary is unpacking crates...".into()];
        return v;
    }
    if side == ShopSide::SellGear {
        for g in unwanted_gear(inv) {
            let paid = if g.sale_chits > 0 { format!("{} chits", g.sale_chits) } else { "nothing".into() };
            let mut row = gear_row(g, inv).tagged(paid).priced(g.sale_chits, 1).committed_by("Sell");
            if g.sale_chits == 0 {
                row.describe.push("The Broker gives nothing for training gear, but will take it.".into());
            }
            v.rows.push(unless_worn(row, g));
        }
        if v.rows.is_empty() {
            v.detail.push("No gear to spare. What a hero is wearing has to come off first.".into());
        }
        return v;
    }
    if selling {
        v.rows = sellable(shop, inv)
            .iter()
            .enumerate()
            .map(|(i, (kind, price))| {
                let have = held(inv, kind);
                let key = if i < ITEM_ROWS + GEAR_ROWS { (i + 1).to_string() } else { String::new() };
                let mut row = CounterRow::new(key, crate::icons::display_name(kind))
                    .tile()
                    .item(kind)
                    .cursor(i == 0)
                    .saying(vec![material_blurb(kind)])
                    .priced(*price, have.min(SELL_QTY_CAP))
                    .committed_by("Sell");
                row.count = have;
                row
            })
            .collect();
        if v.rows.is_empty() {
            v.detail.push("There is nothing in the Vault it wants.".into());
        }
        return v;
    }
    if shop.items.is_empty() {
        v.detail.push("The Apothecary has nothing on the shelf.".into());
        return v;
    }
    let priced = |row: CounterRow, price: i64| {
        if inv.chits >= price { row } else { row.dim(format!("{} chits short", price - inv.chits)) }
    };
    for (i, s) in shop.items.iter().take(ITEM_ROWS).enumerate() {
        let within = if s.price_chits > 0 { ((inv.chits / s.price_chits) as i32).min(BUY_QTY_CAP) } else { 1 };
        let mut row = CounterRow::new((i + 1).to_string(), s.name.clone())
            .tile()
            .item(s.item_kind.clone())
            .cursor(i == 0)
            .under((i == 0).then(|| ("Supplies".to_string(), None)))
            .saying(vec![s.description.clone()])
            .priced(s.price_chits, within)
            .committed_by("Buy");
        row = row.having(held(inv, &s.item_kind));
        v.rows.push(priced(row, s.price_chits));
    }
    // One shelf per class the account has earned, so all of it is drawn: the number keys run
    // out long before the rows do, and past them a row is for the mouse.
    let mut whose = "";
    for (i, g) in shop.gear.iter().enumerate() {
        let stats: Vec<String> = [("atk", g.atk), ("def", g.def), ("spd", g.spd)]
            .into_iter()
            .filter(|(_, v)| *v > 0)
            .map(|(n, v)| format!("+{v} {n}"))
            .collect();
        let shelf = (g.class_key != whose).then(|| {
            (crate::overworld::class_display(&g.class_key), Some(Art::Class(g.class_key.clone())))
        });
        whose = &g.class_key;
        let key = if i < GEAR_ROWS { (ITEM_ROWS + i + 1).to_string() } else { String::new() };
        let mut row = CounterRow::new(key, g.name.clone())
            .tile()
            .item(crate::icons::held_kind(&g.slot, &g.class_key))
            .under(shelf)
            // One piece at a time: a second copy of the same plain item is not a decision.
            .priced(g.price_chits, 1)
            .committed_by("Buy");
        row.sub = stats.join("   ");
        v.rows.push(priced(row, g.price_chits));
    }
    v
}

fn held(inv: &InventoryData, kind: &str) -> i32 {
    inv.materials.iter().find(|(k, _)| k == kind).map_or(0, |(_, q)| *q)
}

/// The Vanguard Wall as a counter with nothing to press: the season's deepest dives, best
/// first, with the reader's own placement called out (P1-1 — behaviors/endgame-seasons.md).
/// A clear time as minutes and seconds. The board stores milliseconds; nobody reads a fight
/// length in milliseconds.
fn clear_time(ms: i64) -> String {
    let secs = (ms / 1000).max(0);
    match (secs / 60, secs % 60) {
        (0, s) => format!("{s}s"),
        (m, s) => format!("{m}m {s:02}s"),
    }
}

pub(crate) fn wall_view(board: &VanguardBoardData) -> CounterView {
    match &board.delves {
        Some(d) if d.world_mode_open => vanguard_view(board),
        Some(d) => delve_wall_view(d, (!board.guilds).then_some(board.tab)),
        None => CounterView {
            detail: vec!["The Vanguard Wall flickers awake...".into()],
            ..the_wall()
        },
    }
}

fn the_wall() -> CounterView {
    CounterView { title: "The Vanguard Wall".into(), keeper: "npc_soldier_captain", ..default() }
}

/// The nav actions of the delve wall, in tab order.
const DELVE_TABS: [&str; 6] = ["delve0", "delve1", "delve2", "delve3", "delve4", "delve5"];
const GUILD_TAB: &str = "guilds";

fn group_words(n: i32) -> String {
    if n > 1 {
        format!("group of {n}")
    } else {
        "solo".to_string()
    }
}

/// What a delve record is ranked on: how long a clear took, or the floor and when.
pub(crate) fn delve_score(e: &meld_proto::http::DelveEntry, fastest: bool) -> String {
    if fastest {
        clear_time(e.time_ms)
    } else {
        format!("floor {} in {}", e.depth, clear_time(e.time_ms))
    }
}

/// The Still Point is posted only once its last floor is beaten, so it has no deepest floor.
fn only_whole_clears(d: &meld_proto::http::DelveBoards) -> bool {
    d.delve == meld_proto::delves::BELOW.key
}

/// The Wall in dungeon mode (AD-6): each delve's deepest floor and fastest clear.
/// `tab` is `None` when the season's guilds are up.
fn delve_wall_view(boards: &meld_proto::http::DelveBoardsResponse, tab: Option<usize>) -> CounterView {
    let mut v = the_wall();
    let guilds = tab.is_none();
    let tab = tab.unwrap_or(0) % (boards.delves.len() * 2).max(1);
    let Some(delve) = boards.delves.get(tab / 2) else {
        v.detail = vec!["The Wall is dark just now. Leave and come back to read it again.".into()];
        return v;
    };
    v.nav = boards
        .delves
        .iter()
        .zip(DELVE_TABS.chunks(2))
        .enumerate()
        .flat_map(|(i, (d, acts))| {
            let name = CounterTab::legend(d.name.trim_start_matches("The "), false);
            let one = only_whole_clears(d);
            let sides = ["Deepest", "Fastest"].into_iter().zip(acts).enumerate().skip(usize::from(one));
            std::iter::once(name).chain(sides.map(move |(k, (label, act))| {
                CounterTab::tab(label, !guilds && (i * 2 + k == tab || one && i == tab / 2), act)
            }))
        })
        .collect();
    v.nav.push(CounterTab::tab("Guilds", guilds, GUILD_TAB));
    v.nav.push(CounterTab::legend(format!("Season {}", boards.season), false));
    if guilds {
        return guild_standings(v, &boards.guilds);
    }
    let fastest = tab % 2 == 1 || only_whole_clears(delve);
    let standings = if fastest { &delve.fastest } else { &delve.deepest };
    let heading = if fastest { "Fastest clear" } else { "Deepest floor" };
    let score = |e: &meld_proto::http::DelveEntry| delve_score(e, fastest);
    v.detail = vec![format!("{heading}: {}", delve.name)];
    if standings.entries.is_empty() {
        v.detail.push(if fastest {
            format!(
                "Nobody has finished {} this season. Take every floor and walk out of the last one.",
                delve.name
            )
        } else {
            format!("Nobody has cleared a floor of {} this season. Clear one and your name is first.", delve.name)
        });
        return v;
    }
    v.rows = standings
        .entries
        .iter()
        .take(10)
        .map(|e| {
            let party: Vec<String> =
                e.classes.iter().map(|c| crate::overworld::class_display(c)).collect();
            let mut row = CounterRow::new(e.rank.to_string(), format!("{}. {}", e.rank, e.username))
                .tagged(score(e))
                .saying(vec![party.join(", ")]);
            row.sub = format!("{}, {}", score(e), group_words(e.group_size));
            row.faces = e.classes.iter().map(|c| Art::Class(c.clone())).collect();
            row
        })
        .collect();
    v.detail.push(match &standings.you {
        Some(e) => format!("You are #{}: {} ({}).", e.rank, score(e), group_words(e.group_size)),
        None if fastest => "You have not finished it this season.".into(),
        None => "You have not cleared a floor of it this season.".into(),
    });
    v
}

/// The season's guilds by the renown their members earned in it (SOC-7).
fn guild_standings(mut v: CounterView, board: &meld_proto::guilds::Standings) -> CounterView {
    v.detail = vec!["Guilds this season".into()];
    if board.entries.is_empty() {
        v.detail.push("No guild has earned renown this season. Beat a floor and get home, and yours is first.".into());
        return v;
    }
    v.rows = board
        .entries
        .iter()
        .take(10)
        .map(|s| {
            let g = &s.guild;
            let mut says = vec![format!("Led by {}", g.leader), format!("{} of {} members", g.members, g.max_members)];
            if !g.motto.is_empty() {
                says.push(g.motto.clone());
            }
            let mut row = CounterRow::new(s.rank.to_string(), format!("{}. {}", s.rank, g.name))
                .of(Art::Flag(g.flag))
                .tagged(format!("{} renown", s.renown))
                .saying(says);
            row.sub = format!("{}, level {}", g.tag, g.level);
            row
        })
        .collect();
    v.detail.push(match &board.yours {
        Some(s) => format!("{} is #{} with {} renown.", s.guild.name, s.rank, s.renown),
        None => "No guild of yours is here yet. Members earn renown by beating floors and bosses and getting home.".into(),
    });
    v
}

fn vanguard_view(board: &VanguardBoardData) -> CounterView {
    let mut v = the_wall();
    if !board.loaded {
        v.detail = vec!["The Vanguard Wall flickers awake...".into()];
        return v;
    }
    v.nav = vec![
        CounterTab::tab("Deepest", !board.guilds, DELVE_TABS[0]),
        CounterTab::tab("Guilds", board.guilds, GUILD_TAB),
        CounterTab::legend(format!("Season {}", board.season), false),
    ];
    if let Some(d) = board.delves.as_ref().filter(|_| board.guilds) {
        return guild_standings(v, &d.guilds);
    }
    if board.entries.is_empty() {
        v.detail = vec![
            "No name carved yet — the first to walk out and come back deep takes it.".into(),
        ];
        return v;
    }
    v.rows = board
        .entries
        .iter()
        .take(10)
        .map(|e| {
            // Click a name and the detail column reads out the RUN, not just the distance.
            // The endpoint has always sent every one of these; the Wall showed a name and a
            // number, so there was nothing to look at and no reason to press a row.
            let mut describe = vec![
                format!("Reached d{} at run level {}", e.max_distance, e.at_level.max(1)),
                format!("{} fights taken, {} fled", e.fights, e.flees),
            ];
            // Going quietly is a real way to travel (the Pacifist unlock), so a run that
            // touched nothing is worth saying out loud rather than reading as a blank.
            if e.fights == 0 {
                describe.push("Walked it without a single fight.".into());
            }
            if let Some(star) = &e.star {
                describe.push(match e.clear_ms {
                    Some(ms) if ms > 0 => {
                        format!("Felled the end fight ({star}) in {}", clear_time(ms))
                    }
                    _ => format!("Felled the end fight ({star})"),
                });
            }
            CounterRow::new(e.rank.to_string(), format!("{}. {}", e.rank, e.username))
                .tagged(format!("d{}", e.max_distance))
                .saying(describe)
        })
        .collect();
    v.detail = vec![
        match board.you {
            Some(rank) => format!("You are #{rank}."),
            None => "You are uncarved.".into(),
        },
    ];
    v
}

/// The Bounty Board as a counter: every posted hunt, what it wants, how far along you
/// are, and what it pays (AD-4).
///
/// A finished hunt is a row you can press; everything else states its progress. The
/// numbers are all the server's — the panel never computes a reward or a completion.
pub(crate) fn hunts_view(board: &HuntBoardData) -> CounterView {
    // The tabs come before the early returns: a board that is bare or still loading is exactly
    // when you want to look at its other half.
    let mut v = CounterView {
        title: "The Bounty Board".into(),
        keeper: "npc_bounty_clerk",
        nav: vec![
            CounterTab::tab("Hunts", true, "hunts"),
            CounterTab::tab("Bounties", false, "bounties"),
        ],
        ..default()
    };
    if !board.loaded {
        v.detail = vec!["Someone is still pinning the contracts up...".into()];
        return v;
    }
    let claimable = board.hunts.iter().filter(|h| h.claimable).count();
    if claimable > 0 {
        v.nav.push(CounterTab::legend(format!("{claimable} to claim"), false));
    }
    if board.hunts.is_empty() {
        v.detail = vec!["The board is bare.".into()];
    }
    v.rows = board
        .hunts
        .iter()
        .enumerate()
        .map(|(i, h)| {
            let (tag, verb) = if h.claimed {
                ("paid".to_string(), "")
            } else if h.claimable {
                ("CLAIM".to_string(), "Claim")
            } else if !h.accepted {
                (String::new(), "Accept")
            } else {
                (format!("{}/{}", h.progress, h.target), "")
            };
            // Only eight rows have a number key; held world hunts can push past that.
            let key = if i < 8 { (i + 1).to_string() } else { String::new() };
            let mut row = CounterRow::new(key, h.name.clone())
                .of(quarry(&h.key))
                .cursor(i == board.cursor)
                .tagged(tag)
                .saying(vec![h.objective.clone(), h.where_to_look.clone()])
                .committed_by(verb);
            row.shape = Shape::Notice;
            row.pays = paid_in(h.reward_chits, &h.reward_material, h.reward_material_qty, h.reward_gear);
            if h.claimed { row.dim("") } else { row }
        })
        .collect();
    v
}

/// What a hunt is a picture of: the thing to fell, or the place to get to.
pub(crate) fn quarry(hunt: &str) -> Art {
    use meld_proto::hunts::HuntGoal as G;
    let mark = |kind: &str| Art::Item(kind.to_string());
    match meld_proto::hunts::hunt(hunt).map(|h| h.goal) {
        Some(G::Fell { creature, .. }) => Art::Creature(creature.to_string()),
        Some(G::FellClass { .. }) => mark("ui_crown"),
        Some(G::Depth { .. } | G::ClearFloor { .. }) => mark("ui_stairs"),
        Some(G::ExtractFrom { .. } | G::ExtractCleared { .. }) => mark("ui_portal"),
        Some(G::EscapeFloor { .. }) => mark("ui_clock"),
        Some(G::ClearDungeon { .. }) | None => mark("ui_skull"),
    }
}

pub(crate) fn paid_in(chits: i64, material: &str, n: i32, gear: bool) -> Vec<(String, i64)> {
    let mut pays = vec![("chits".to_string(), chits)];
    if n > 0 && !material.is_empty() {
        pays.push((material.to_string(), i64::from(n)));
    }
    if gear {
        pays.push(("main_hand".to_string(), 1));
    }
    pays
}

/// The Den's side of the Bounty Board: the contracts with your name on them (AD-4).
///
/// A felled mark is a row you can press; a standing one states where it is and how long is
/// left. This is the one place a bounty is paid, which is why the menu's Quests column is
/// reading-only.
pub(crate) fn bounty_view(board: &BountyData) -> CounterView {
    let mut v = CounterView {
        title: "The Bounty Board".into(),
        keeper: "npc_bounty_clerk",
        nav: vec![
            CounterTab::tab("Hunts", false, "hunts"),
            CounterTab::tab("Bounties", true, "bounties"),
        ],
        ..default()
    };
    if !board.loaded {
        v.detail = vec!["The Den is checking its ledger...".into()];
        return v;
    }
    if board.rank > 0 {
        v.nav.push(CounterTab::legend(format!("Rank {} {}", board.rank, board.rank_title), false));
        v.nav.push(CounterTab::legend(format!("{} XP to the next", board.rank_xp_to_next), false));
    }
    if board.active.is_empty() {
        v.detail = vec![if board.notice.is_empty() {
            "The Den has nothing posted for you.".into()
        } else {
            board.notice.clone()
        }];
        return v;
    }
    v.rows = board
        .active
        .iter()
        .enumerate()
        .map(|(i, b)| {
            let done = b.state == "completed";
            let mut row = CounterRow::new((i + 1).to_string(), b.mark_name.clone())
                .of(Art::Boss(b.boss_kind.clone()))
                .cursor(i == 0)
                .tagged(if done { "CLAIM" } else { "" })
                .saying(vec![b.where_to_look.clone()])
                .committed_by(if done { "Claim" } else { "" });
            row.shape = Shape::Notice;
            row.pays = paid_in(b.reward_chits, &b.reward_material, b.reward_material_qty, b.reward_gear);
            row
        })
        .collect();
    if !board.notice.is_empty() {
        v.detail.push(board.notice.clone());
    }
    v
}

/// Ask the Den to pay for the contract on `row`, or say why it will not.
fn claim_bounty_row(net: &NetRes, city: &mut CityUi, board: &BountyData, row: usize) {
    let Some(b) = board.active.get(row) else { return };
    if b.state != "completed" {
        city.notice = format!("{} is still standing. {}", b.mark_name, b.where_to_look);
        return;
    }
    net.0.claim_bounty(b.bounty_id.clone());
    city.notice = format!("collecting on {}...", b.mark_name);
}

/// Ask the board to pay for the hunt on `row`, or say why it will not.
///
/// One path for the key and the tap: a row that claims by thumb but not by number is
/// the kind of split nobody notices until it is the reward that went missing.
fn claim_hunt_row(net: &NetRes, city: &mut CityUi, board: &HuntBoardData, row: usize) {
    let Some(h) = board.hunts.get(row) else { return };
    if h.claimed {
        city.notice = format!("{} is already paid.", h.name);
        return;
    }
    // A hunt you have not TAKEN is taken by this press. Every posted hunt used to credit
    // itself from the moment the account existed, so the board was eight jobs somebody had
    // signed you up for and "accept" meant nothing.
    if !h.accepted {
        net.0.accept_hunt(h.key.clone());
        city.notice = format!("Took {}.", h.name);
        return;
    }
    if !h.claimable {
        city.notice = format!("{} - {}/{}. {}.", h.name, h.progress, h.target, h.objective);
        return;
    }
    net.0.claim_hunt(h.key.clone());
    city.notice = format!("claiming {}...", h.name);
}

/// The materials the counter will buy that the player actually holds, richest first.
///
/// Intersecting the Broker's quotes with the Vault is the whole list: a price for
/// something you do not carry is noise, and the most valuable stack is the one you came
/// to sell.
pub(crate) fn sellable(shop: &ShopData, inv: &InventoryData) -> Vec<(String, i64)> {
    let mut rows: Vec<(String, i64)> = inv
        .materials
        .iter()
        .filter(|(_, qty)| *qty > 0)
        .filter_map(|(kind, _)| {
            shop.quotes
                .iter()
                .find(|q| &q.item_kind == kind)
                .map(|q| (kind.clone(), q.price_chits))
        })
        .collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    rows
}

/// The deepest-band material of `class` the Vault holds, or `None`.
///
/// The Forge asks for a material by name, and making the player type one would be
/// absurd — so the panel spends the best thing available, which is also what a smith
/// would reach for.
pub(crate) fn best_stock(
    inv: &InventoryData,
    class: meld_proto::materials::MaterialClass,
) -> Option<String> {
    inv.materials
        .iter()
        .filter(|(kind, qty)| *qty > 0 && meld_proto::materials::is_class(kind, class))
        .filter_map(|(kind, _)| {
            meld_proto::materials::material(kind).map(|m| (m.tier, kind.clone()))
        })
        .max_by_key(|(tier, _)| *tier)
        .map(|(_, kind)| kind)
}

/// Run one of the Forge & Alembic's actions, named by the row that offers it.
///
/// ONE implementation, reached by the key AND by the row's Confirm button. It used to be
/// the keyboard's alone — the `[S]`/`[C]`/`[F]` arms of `city_input` — while the rows those
/// keys are printed on were spawned as buttons that picked and then committed into
/// `craft.recipes`, where an index past the book resolves to nothing. So the anvil and the
/// bench were keyboard-only, silently, and `[F]` is the row that earns the Smithwright.
///
/// Every refusal is the SERVER's: this only refuses what it cannot even address (an empty
/// Vault, no refined stock), and says so on `craft.last` where every other reply lands.
fn run_craft_action(net: &NetRes, craft: &mut CraftData, inv: &InventoryData, action: &str) {
    match action {
        "slot" => craft.slot = (craft.slot + 1) % FORGE_SLOTS.len(),
        "wearer" => craft.wearer = (craft.wearer + 1) % craft.classes.len().max(1),
        "hired" => craft.hired = !craft.hired,
        "quench" => craft.catalyze = !craft.catalyze,
        "bench_next" => {
            if !inv.gear.is_empty() {
                craft.bench = (craft.bench + 1) % inv.gear.len();
            }
        }
        "make" | "forge" => {
            // The deepest refined stock the Vault holds, and the same for a trophy to quench it in.
            match best_stock(inv, meld_proto::materials::MaterialClass::Refined) {
                Some(material) => {
                    let catalyst = craft
                        .catalyze
                        .then(|| best_stock(inv, meld_proto::materials::MaterialClass::Trophy))
                        .flatten();
                    if craft.catalyze && catalyst.is_none() {
                        craft.last = "no trophy in the Vault to quench it in".to_string();
                        return;
                    }
                    let slot = FORGE_SLOTS[craft.slot].to_string();
                    let class_key = for_class(craft).to_string();
                    if action == "forge" {
                        craft.last = format!("forging a {}...", slot.replace('_', " "));
                        net.0.forge(slot, class_key, material, catalyst);
                    } else {
                        net.0.send(ClientCmd::MakeGear { slot, class_key, material, catalyst: catalyst.unwrap_or_default() });
                    }
                }
                None => {
                    craft.last = "the anvil needs refined stock - smelt an ore first".to_string();
                }
            }
        }
        "repair_worn" => {
            craft.last = "mending what you wear...".to_string();
            let now = paid_for(&mendable_and_worn(inv), inv.chits, craft.prices.smith_mend);
            net.0.repair_all(now.iter().map(|g| g.gear_id.clone()).collect());
        }
        "repair" => match bench_gear(craft, inv) {
            Some(g) => mend(net, craft, inv, g),
            None => craft.last = "nothing on the bench".to_string(),
        },
        "reroll" => {
            let piece = bench_gear(craft, inv).map(|g| (g.gear_id.clone(), crate::icons::piece(g, inv.wearer(g)).0));
            match (piece, best_stock(inv, meld_proto::materials::MaterialClass::Refined)) {
                (Some((gear_id, name)), Some(material)) => {
                    craft.last = format!("heating {name}...");
                    net.0.send(ClientCmd::SmithRequest {
                        entity_id: String::new(),
                        gear_id,
                        service: "reroll".into(),
                        material,
                        recipe: String::new(),
                    });
                }
                (None, _) => craft.last = "nothing on the bench".to_string(),
                (_, None) => {
                    craft.last = "a reroll needs refined stock - smelt an ore first".to_string();
                }
            }
        }
        _ => {}
    }
}

/// Who a new piece is for.
fn for_class(craft: &CraftData) -> &'static str {
    craft.classes.get(craft.wearer).or(craft.classes.first()).copied().unwrap_or("explorer")
}

/// Mend `g`: by hand, as a game the server opens, or left to the smith at the smith's price.
fn mend(net: &NetRes, craft: &mut CraftData, inv: &InventoryData, g: &GearLine) {
    if craft.hired {
        craft.last = format!("mending {}...", crate::icons::piece(g, inv.wearer(g)).0);
        net.0.repair_gear(g.gear_id.clone());
        return;
    }
    net.0.send(ClientCmd::SmithRequest {
        entity_id: String::new(),
        gear_id: g.gear_id.clone(),
        service: "repair".into(),
        material: String::new(),
        recipe: String::new(),
    });
}

/// What mending `g` costs and what comes back for it.
fn mending(row: CounterRow, craft: &CraftData, inv: &InventoryData, g: &GearLine) -> CounterRow {
    let gone = i64::from((g.base_max_durability - g.max_durability).max(0));
    let (each, verb, says) = if craft.hired {
        (craft.prices.smith_mend, "Pay the smith", "The smith puts all of it back while you wait.")
    } else {
        (
            craft.prices.own_mend,
            "Mend it yourself",
            "Close each crack as it opens. The quicker you are, the more comes back, and a badly worn piece can come back better than it was.",
        )
    };
    let row = row.committed_by(verb).saying(vec![says.into()]).priced(gone * each, 1);
    if gone == 0 {
        row.dim("Good as new")
    } else if inv.chits < gone * each {
        row.dim("Not enough chits")
    } else {
        row
    }
}

fn recipe_side(v: &mut CounterView, craft: &CraftData, inv: &InventoryData) {
    if craft.recipes.is_empty() {
        v.detail = vec!["No recipes known.".into()];
    }
    for (i, r) in craft.recipes.iter().enumerate() {
        let output = meld_proto::consumables::recipe(&r.recipe)
            .map_or_else(|| r.recipe.clone(), |d| d.output.to_string());
        let what = match meld_proto::consumables::consumable(&output) {
            Some(def) => def.description.to_string(),
            None => material_blurb(&output),
        };
        let mut row = CounterRow::new("", r.name.clone())
            .tile()
            .item(output.clone())
            .cursor(i == craft.cursor)
            .under((i == 0).then(|| ("Recipes".to_string(), None)))
            .saying(vec![what])
            .committed_by(if r.skill == "forging" { "Forge" } else { "Brew" });
        row.count = r.output_quantity;
        row = row.having(held(inv, &output));
        row.needs = r.inputs.iter().map(|(kind, need)| (kind.clone(), held(inv, kind), *need)).collect();
        let short = row.needs.iter().any(|(_, have, need)| have < need);
        v.rows.push(if !r.craftable {
            row.lock = Some(r.required_level);
            row.dim(format!("Needs {} {}", r.skill, r.required_level))
        } else if short {
            row.dim("Short of a material")
        } else {
            row
        });
    }
}

/// The Forge & Alembic: the recipe book, the anvil with the bench under it, mending, and breaking
/// down, a page each. The server owns every gate, so a locked row says the level it wants and an
/// unaffordable one says what it is missing — before a keypress is spent on it.
pub(crate) fn craft_view(craft: &CraftData, inv: &InventoryData) -> CounterView {
    let mut v = CounterView {
        title: "The Forge & Alembic".into(),
        keeper: if craft.side == ForgeSide::Recipes { "npc_alembic_keeper" } else { "npc_master_smith" },
        purse: Some(inv.chits),
        nav: vec![
            CounterTab::tab("Recipes", craft.side == ForgeSide::Recipes, "workshop"),
            CounterTab::tab("Make gear", craft.side == ForgeSide::Gear, "anvil"),
            CounterTab::tab("Repair", craft.side == ForgeSide::Repair, "repair_tab"),
            CounterTab::tab("Break down", craft.side == ForgeSide::BreakDown, "break_down"),
        ],
        ..default()
    };
    if !craft.loaded {
        v.detail = vec!["The Forge & Alembic are warming up...".into()];
        return v;
    }
    match craft.side {
        ForgeSide::Recipes => {
            recipe_side(&mut v, craft, inv);
            return v;
        }
        ForgeSide::Gear => {}
        ForgeSide::Repair => {
            repair_side(&mut v, craft, inv);
            return v;
        }
        ForgeSide::BreakDown => {
            break_down_side(&mut v, inv);
            return v;
        }
    }
    let stock = best_stock(inv, meld_proto::materials::MaterialClass::Refined);
    let trophy = best_stock(inv, meld_proto::materials::MaterialClass::Trophy);
    let slot = FORGE_SLOTS[craft.slot];
    let slot_words = slot.replace('_', " ");
    v.rows.push(
        CounterRow::new("S", format!("Making: {slot_words}"))
            .item(crate::icons::held_kind(slot, for_class(craft)))
            .under(Some(("Anvil".to_string(), Some(Art::Item("hammer".into())))))
            .tagged("change")
            .flipping("slot"),
    );
    let mut whose = CounterRow::new("W", crate::gear_card::for_whom(for_class(craft))).tagged("change").flipping("wearer");
    whose.art = Some(Art::Class(for_class(craft).to_string()));
    v.rows.push(whose);
    // On the NAME, not in a description: a switch acts on the press, so its detail is never
    // drawn and anything written there is text no player can reach.
    let quench = match (craft.catalyze, &trophy) {
        (true, Some(t)) => CounterRow::new("C", format!("Quench in {}", crate::icons::display_name(t))).item(t),
        (true, None) => CounterRow::new("C", "Quench: no trophy in the Vault").item("stag_antler"),
        (false, _) => CounterRow::new("C", "Quench").item("stag_antler"),
    };
    v.rows.push(quench.tagged(if craft.catalyze { "on" } else { "off" }).flipping("quench"));
    let short = match (&stock, craft.catalyze, &trophy) {
        (None, _, _) => "nothing refined - smelt an ore first",
        (Some(_), true, None) => "a quench needs a trophy",
        _ => "",
    };
    let p = craft.prices;
    let made = crate::icons::held_kind(slot, for_class(craft)).to_string();
    let ways = [
        (
            "F",
            "Make it yourself",
            made.as_str(),
            (p.own_stock, p.own_chits),
            vec![
                "Work the bellows, the hammer and the trough with your own hands.".to_string(),
                "Bad work makes a weak piece. Perfect work makes one stronger than any smith sells.".to_string(),
            ],
            "make",
        ),
        (
            "H",
            "Pay the smith",
            made.as_str(),
            (p.smith_stock, p.smith_chits),
            vec!["No work, and no surprises: a plain, sound piece, made while you wait.".to_string()],
            "forge",
        ),
    ];
    for (key, name, art, (metal, chits), says, action) in ways {
        let mut row = CounterRow::new(key, name).item(art).saying(says).committed_by(name).doing(action).priced(chits, 1);
        let had = stock.as_deref().map_or(0, |k| held(inv, k));
        row.needs = stock.iter().map(|k| (k.clone(), had, metal)).collect();
        row.sub = format!("{slot_words} for {}", crate::gear_card::for_whom(for_class(craft)).trim_start_matches("For "));
        v.rows.push(if !short.is_empty() {
            row.dim(short)
        } else if had < metal {
            row.dim("Short of a material")
        } else if inv.chits < chits {
            row.dim("Not enough chits")
        } else {
            row
        });
    }
    let bench = Some(("Bench".to_string(), Some(Art::Npc("npc_master_smith"))));
    let Some(g) = bench_gear(craft, inv) else {
        v.rows.push(CounterRow::new("left/right", "Bench").under(bench).dim("nothing in the Vault to work on"));
        return v;
    };
    let tier = meld_proto::enums::Insurance::from_wire(&g.insurance).map(|i| i.label()).unwrap_or("?");
    let (name, kind) = crate::icons::piece(g, inv.wearer(g));
    let mut piece = CounterRow::new("left/right", format!("{name}, {tier}"))
        .item(kind.clone())
        .worn_by(inv.wearer(g))
        .under(bench)
        .tagged("change")
        .flipping("bench_next");
    piece.wear = Some((g.max_durability, g.base_max_durability));
    v.rows.push(piece);
    let (rerollable, repairable) = bench_services(g);
    if rerollable {
        let row = CounterRow::new("R", "Reroll")
            .item(stock.as_deref().unwrap_or("dune_ingot"))
            .tagged(format!("{} stock", g.reroll_cost))
            .saying(vec!["Another draw on this piece's affixes.".into()])
            .committed_by("Reroll")
            .doing("reroll");
        v.rows.push(if stock.is_some() { row } else { row.dim("nothing refined - smelt an ore first") });
    }
    if repairable {
        let row = CounterRow::new("P", "Mend it").item(kind).worn_by(inv.wearer(g)).doing("repair");
        v.rows.push(mending(row, craft, inv, g));
    }
    if !rerollable && !repairable {
        v.rows.push(CounterRow::new("", "Nothing a smith can do with this").dim("it burns on the way home"));
    }
    v
}

/// Which of the smith's two services a piece can actually take, as `(reroll, repair)`.
///
/// ONE answer, asked by the city counter's rows and by the field forge's strip. Repair
/// buys back the max durability a death chewed off, which only INSURED gear ever loses,
/// and a reroll on ephemeral gear would burn with it on the walk home — so a key certain
/// to be refused is worse than no key at all. The rule had drifted into three copies (the
/// counter's old status line, its rows, and the overworld station), so a tier added to
/// `Insurance` would have had to be remembered at each of them.
pub(crate) fn bench_services(g: &GearLine) -> (bool, bool) {
    let ins = meld_proto::enums::Insurance::from_wire(&g.insurance);
    (
        ins != Some(meld_proto::enums::Insurance::Ephemeral),
        ins == Some(meld_proto::enums::Insurance::Insured),
    )
}

/// **EVERY PIECE THAT CAN TAKE A REPAIR, WITH WHAT IS LEFT OF IT.**
///
/// This is the question a player walks up to a forge holding — *which of my things are worn
/// down* — and the bench could not answer it: one piece at a time, cycled with left/right,
/// mended by a key printed on the side you were already on. Reported from play as not being
/// able to select what to repair.
///
/// Sorted by how much is MISSING rather than by name, because the list exists to be
/// triaged: the piece that has lost the most is the one the chits are for, and a piece at
/// full durability is on the list only so its absence is not mistaken for a bug.
///
/// ⚠️ Picked-then-confirmed like every other row that spends chits, rather than mending on
/// the press. That is the counter's own rule and it is the right one here: a repair's cost
/// scales with the points missing, so the number the player needs is exactly the one the
/// detail column shows between the pick and the Confirm.
fn repair_side(v: &mut CounterView, craft: &CraftData, inv: &InventoryData) {
    let list = repairable_gear(inv);
    if list.is_empty() {
        v.detail = vec!["Nothing in the Vault takes a repair. Only insured gear wears down.".into()];
        return;
    }
    let mut who = CounterRow::new("H", if craft.hired { "The smith does it" } else { "You do it" }).tagged("change").flipping("hired");
    who.art = Some(if craft.hired { Art::Npc("npc_master_smith") } else { Art::Item("hammer".into()) });
    v.rows.push(who);
    let on = mendable_and_worn(inv);
    let now = paid_for(&on, inv.chits, craft.prices.smith_mend);
    let price = |of: &[&GearLine]| of.iter().map(|g| smiths_price(g, craft.prices.smith_mend)).sum::<i64>();
    let some = !now.is_empty() && now.len() < on.len();
    let mut says = vec!["The smith mends everything your heroes are wearing, all at once.".to_string()];
    if !on.is_empty() {
        let s = if on.len() == 1 { "" } else { "s" };
        says.push(format!("{} worn piece{s}: {} chits.", on.len(), price(&on)));
    }
    if some {
        says.push(format!("You have {}, which mends {} of them, the worst first.", inv.chits, now.len()));
    }
    let all = CounterRow::new("A", "Repair all equipped")
        .of(Art::Npc("npc_master_smith"))
        .tagged(if on.is_empty() { String::new() } else { format!("{} chits", price(&on)) })
        .priced(price(if now.is_empty() { &on } else { &now }), 1)
        .saying(says)
        .committed_by(&if some { format!("Repair {} of {}", now.len(), on.len()) } else { "Repair all".into() })
        .doing("repair_worn");
    v.rows.push(match on.iter().map(|g| smiths_price(g, craft.prices.smith_mend)).min() {
        None => all.dim("All of it is good as new"),
        Some(least) if now.is_empty() => all.dim(format!("{} chits short of mending any of it", least - inv.chits)),
        Some(_) => all,
    });
    for (i, g) in list.iter().enumerate() {
        let (name, kind) = crate::icons::piece(g, inv.wearer(g));
        let mut row = CounterRow::new("", name)
            .item(kind)
            .cursor(i == 0)
            .tagged(match g.max_durability {
                ..=0 => "BROKEN".to_string(),
                n if n < g.base_max_durability => format!("{n}/{}", g.base_max_durability),
                _ => String::new(),
            })
            .worn_by(inv.wearer(g))
            .doing("repair_one");
        row.wear = Some((g.max_durability, g.base_max_durability));
        row.thing = Some(g.gear_id.clone());
        if g.tier > 0 {
            row.sub = format!("tier {}", g.tier);
        }
        v.rows.push(mending(row, craft, inv, g));
    }
}

fn smiths_price(g: &GearLine, a_point: i64) -> i64 {
    i64::from((g.base_max_durability - g.max_durability).max(0)) * a_point
}

fn paid_for<'a>(on: &[&'a GearLine], mut chits: i64, a_point: i64) -> Vec<&'a GearLine> {
    on.iter()
        .copied()
        .filter(|g| {
            let price = smiths_price(g, a_point);
            let can = price <= chits;
            if can {
                chits -= price;
            }
            can
        })
        .collect()
}

/// What the heroes are wearing that has lost durability.
fn mendable_and_worn(inv: &InventoryData) -> Vec<&GearLine> {
    let worn = |g: &&GearLine| g.equipped_hero_slot.is_some() && g.max_durability < g.base_max_durability;
    repairable_gear(inv).into_iter().filter(worn).collect()
}

/// The gear a player might part with, junk first. What a hero is wearing is left out, unless it
/// is broken: then it is listed, and says why it cannot go yet.
pub(crate) fn unwanted_gear(inv: &InventoryData) -> Vec<&GearLine> {
    let worn = |g: &GearLine| g.equipped_hero_slot.is_some();
    let mut v: Vec<&GearLine> = inv.gear.iter().filter(|g| !worn(g) || g.max_durability <= 0).collect();
    v.sort_by_key(|g| (worn(g), g.max_durability > 0, g.sale_chits, g.name.clone(), g.gear_id.clone()));
    v
}

fn gear_row(g: &GearLine, inv: &InventoryData) -> CounterRow {
    let (name, kind) = crate::icons::piece(g, inv.wearer(g));
    let mut row = CounterRow::new("", name).item(kind).worn_by(inv.wearer(g)).saying(crate::gear_card::in_words(g));
    row.thing = Some(g.gear_id.clone());
    row.wear = Some((g.max_durability, g.base_max_durability));
    row.sub = match (g.max_durability, g.class_key.as_str()) {
        (..=0, _) => "Broken".into(),
        (_, "") => String::new(),
        (_, class) => crate::gear_card::for_whom(class),
    };
    row
}

fn unless_worn(row: CounterRow, g: &GearLine) -> CounterRow {
    if g.equipped_hero_slot.is_some() { row.dim("Somebody is wearing it. Take it off first.") } else { row }
}

fn break_down_side(v: &mut CounterView, inv: &InventoryData) {
    for g in unwanted_gear(inv) {
        let Some((kind, n)) = &g.parts else { continue };
        let mut row = gear_row(g, inv)
            .tagged(format!("{n} {}", crate::icons::display_name(kind)))
            .committed_by("Break it down");
        row.describe.push("It is gone for good, and this is what is left of it:".into());
        row.pays = vec![(kind.clone(), i64::from(*n))];
        v.rows.push(unless_worn(row, g));
    }
    if v.rows.is_empty() {
        v.detail = vec!["Nothing to take apart. What a hero is wearing has to come off first.".into()];
    }
}

/// The Vault pieces a repair can be spent on, worst first.
///
/// ONE answer, asked by the repair side that lists them and by the commit that acts on the
/// row — a second copy would be two orderings, and the piece the player picked would not be
/// the piece that got mended.
pub(crate) fn repairable_gear(inv: &InventoryData) -> Vec<&GearLine> {
    let mut v: Vec<&GearLine> =
        inv.gear.iter().filter(|g| bench_services(g).1).collect();
    v.sort_by_key(|g| g.max_durability - g.base_max_durability);
    v
}

/// The piece the bench cursor sits on, or None when the Vault is empty.
pub(crate) fn bench_gear<'a>(craft: &CraftData, inv: &'a InventoryData) -> Option<&'a GearLine> {
    if inv.gear.is_empty() {
        return None;
    }
    inv.gear.get(craft.bench % inv.gear.len())
}

/// Shelf rows the counter shows: items on `[1]`-`[4]`, plain gear on the keys after.
pub(crate) const ITEM_ROWS: usize = 4;
pub(crate) const GEAR_ROWS: usize = 4;

/// The most the amount stepper will offer, per side. These mirror the server's own limits
/// (`/v1/vendors/apothecary/buy` refuses past 99, `/v1/vendors/broker/sell` past 999), so the
/// counter cannot offer an amount the endpoint would reject.
pub(crate) const BUY_QTY_CAP: i32 = 99;
pub(crate) const SELL_QTY_CAP: i32 = 999;

/// What a material IS, for the detail column on the sell side. The Broker deals only in
/// materials, and the registry knows their class and tier — enough to say whether the thing
/// in your hand is ore, a reagent, refined stock or a trophy, which is what decides whether
/// you will ever want it back.
pub(crate) fn material_blurb(kind: &str) -> String {
    use meld_proto::materials::MaterialClass;
    match meld_proto::materials::material(kind).map(|m| m.class) {
        Some(MaterialClass::Ore) => "Raw ore. Smelts into refined stock for the Forge.".into(),
        Some(MaterialClass::Reagent) => "A reagent. Brews into potions at the alembic.".into(),
        Some(MaterialClass::Refined) => "Refined stock. What the Forge builds gear out of.".into(),
        Some(MaterialClass::Trophy) => {
            "A trophy off something you felled. Catalyses a forge, or brews a stronger dose."
                .into()
        }
        // BD-1 structural stock. The blurb names the STRUCTURE it raises, not the class —
        // "a structural material" tells a player nothing they can act on, while "a palisade"
        // is a decision about what to carry home.
        Some(MaterialClass::Wood) => {
            "Timber. Raises a palisade in the field — and only the wooded bands have any."
                .into()
        }
        Some(MaterialClass::Stone) => {
            "Masonry. What an anchor is built from, and what mends one.".into()
        }
        None => "The Broker will take it.".into(),
    }
}

#[cfg(test)]
mod shop_tests {
    use super::*;

    fn line(kind: &str, name: &str, price: i64) -> meld_client::net::ShopLine {
        meld_client::net::ShopLine {
            item_kind: kind.into(),
            name: name.into(),
            description: "…".into(),
            price_chits: price,
        }
    }

    fn shelf(names: &[&str]) -> CounterView {
        CounterView {
            title: "Broker".into(),
            keeper: "",
            purse: None,
            nav: Vec::new(),
            rows: names.iter().map(|n| CounterRow::new("", n.to_string()).item(n.to_string())).collect(),
            detail: Vec::new(),
            says: vec![],
        }
    }

    /// Selling the last of a stack moves every later row up one, so a second press on the
    /// same index would sell something the player never picked.
    #[test]
    fn the_thing_picked_stays_picked_and_never_becomes_its_neighbour() {
        let mut pick = CounterPick::default();
        pick.pick(1);
        pick.follow(&shelf(&["ash", "bark", "cap"]));
        pick.follow(&shelf(&["bark", "cap"]));
        assert_eq!(pick.row, Some(0), "it moved up a row and the pick went with it");
        pick.follow(&shelf(&["cap"]));
        assert_eq!(pick.row, None);
        assert!(pick.emptied(), "the last of it is sold, so nothing is in hand");
        pick.pick(0);
        pick.follow(&shelf(&["cap"]));
        assert!(!pick.emptied());
    }

    /// Two lines of three with the second one short, as a counter lays its tiles out.
    #[test]
    fn the_arrows_walk_the_tiles_as_they_are_drawn() {
        let rows: Vec<(usize, Vec2)> =
            (0..5).map(|i| (i, Vec2::new((i % 3) as f32 * 100.0, (i / 3) as f32 * 80.0))).collect();
        assert_eq!(step_row(&rows, 0, IVec2::X), 1);
        assert_eq!(step_row(&rows, 0, IVec2::NEG_X), 0);
        assert_eq!(step_row(&rows, 1, IVec2::Y), 4);
        assert_eq!(step_row(&rows, 2, IVec2::Y), 4, "nothing under it, so the nearest below");
        assert_eq!(step_row(&rows, 4, IVec2::NEG_Y), 1);
        assert_eq!(step_row(&rows, 4, IVec2::X), 4);
    }

    /// The Wall showed a name and a distance and nothing else, though the endpoint has always
    /// sent how the run got there. Pressing a name has to be worth doing.
    #[test]
    fn a_wall_row_reads_out_how_that_run_went() {
        let board = VanguardBoardData {
            loaded: true,
            season: 1,
            you: Some(4),
            entries: vec![meld_client::net::VanguardLine {
                rank: 1,
                username: "Ash".into(),
                max_distance: 1200,
                at_level: 94,
                fights: 0,
                flees: 2,
                star: Some("Unburied".into()),
                clear_ms: Some(185_000),
            }],
            delves: Some(meld_proto::http::DelveBoardsResponse {
                season: 1,
                world_mode_open: true,
                delves: Vec::new(),
                guilds: Default::default(),
            }),
            tab: 0,
            guilds: false,
        };
        let v = wall_view(&board);
        let d = v.rows[0].describe.join("\n");
        assert!(d.contains("d1200"), "no distance: {d}");
        assert!(d.contains("run level 94"), "no level: {d}");
        assert!(d.contains("0 fights taken, 2 fled"), "no route: {d}");
        assert!(d.contains("without a single fight"), "a pacifist run should say so: {d}");
        assert!(d.contains("Unburied"), "no end-fight mark: {d}");
        assert!(d.contains("3m 05s"), "a clear time should read as minutes: {d}");
    }

    #[test]
    fn a_clear_time_reads_in_minutes_and_seconds() {
        assert_eq!(clear_time(0), "0s");
        assert_eq!(clear_time(45_000), "45s");
        assert_eq!(clear_time(185_000), "3m 05s");
        assert_eq!(clear_time(-5), "0s");
    }

    /// The server has always sent a description for every shelf line. The counter dropped
    /// it, so a shop was a list of names and prices and the only way to learn what something
    /// did was to buy it.
    #[test]
    fn a_shelf_row_carries_what_the_thing_does() {
        let mut shop = ShopData { loaded: true, ..Default::default() };
        shop.items.push(meld_client::net::ShopLine {
            item_kind: "bloom_salve".into(),
            name: "Bloom Salve".into(),
            description: "Restores a chunk of a hero's health.".into(),
            price_chits: 12,
        });
        let inv = InventoryData { chits: 100, loaded: true, ..Default::default() };
        let v = shop_view(&shop, &inv, ShopSide::Buy);
        let row = &v.rows[0];
        assert!(
            row.describe.iter().any(|l| l.contains("Restores a chunk")),
            "the row does not say what it does: {:?}",
            row.describe
        );
        assert_eq!(row.unit_price, 12);
        assert_eq!(row.verb, "Buy");
    }

    /// An amount is offered up to what the player can actually afford, and never past the
    /// endpoint's own ceiling — the counter must not offer a purchase the server refuses.
    #[test]
    fn the_amount_offered_is_what_you_can_afford() {
        let mut shop = ShopData { loaded: true, ..Default::default() };
        shop.items.push(line("bloom_salve", "Bloom Salve", 10));
        let v = shop_view(&shop, &InventoryData { chits: 35, loaded: true, ..Default::default() }, ShopSide::Buy);
        assert_eq!(v.rows[0].max_qty, 3, "35 chits buys three at 10c");
        assert!(v.rows[0].countable);

        // Rich enough to hit the server's cap.
        let v = shop_view(
            &shop,
            &InventoryData { chits: 100_000, loaded: true, ..Default::default() },
            ShopSide::Buy,
        );
        assert_eq!(v.rows[0].max_qty, BUY_QTY_CAP, "must not offer past what buy accepts");
    }

    /// Selling used to fire on the press, one unit, with no confirmation at all.
    #[test]
    fn a_sell_row_is_countable_up_to_what_you_hold_and_says_sell() {
        let mut shop = ShopData { loaded: true, ..Default::default() };
        shop.quotes.push(meld_client::net::BrokerQuote {
            item_kind: "bog_myrrh".into(),
            name: "Bog Myrrh".into(),
            price_chits: 4,
        });
        let inv = InventoryData {
            loaded: true,
            materials: vec![("bog_myrrh".to_string(), 7)],
            ..Default::default()
        };
        let v = shop_view(&shop, &inv, ShopSide::SellMaterials);
        let row = &v.rows[0];
        assert_eq!(row.verb, "Sell");
        assert_eq!(row.max_qty, 7, "you can sell what you hold");
        assert_eq!(row.unit_price, 4);
        assert_eq!(row.count, 7, "a sell row should show what you have");
    }

    /// The amount is held inside 1..=max however hard the stepper is pressed — a zero or a
    /// negative would be a request the server rejects, and past the max is chits you do not
    /// have.
    #[test]
    fn the_amount_stays_inside_one_and_the_maximum() {
        let mut pick = CounterPick::default();
        pick.pick(2);
        assert_eq!((pick.row, pick.qty), (Some(2), 1), "a fresh pick starts at one");
        pick.nudge(-5, 9);
        assert_eq!(pick.qty, 1, "never below one");
        pick.nudge(100, 9);
        assert_eq!(pick.qty, 9, "never past the maximum");
        pick.clear();
        assert!(pick.row.is_none());
    }

    #[test]
    fn a_locked_world_hangs_the_delve_boards_on_the_wall() {
        use meld_proto::http::{DelveBoards, DelveBoardsResponse, DelveEntry, DelveStandings};
        let entry = |rank: i32, name: &str, group: i32| DelveEntry {
            rank,
            player_id: name.into(),
            username: name.into(),
            depth: 4,
            ticks: 650,
            time_ms: 65_000,
            group_size: group,
            classes: vec!["phoenix_guard".into()],
            achieved_at: 0,
        };
        let delve = |key: &str, name: &str| DelveBoards {
            delve: key.into(),
            name: name.into(),
            deepest: DelveStandings { entries: vec![entry(1, "mara", 2)], you: None },
            fastest: DelveStandings { entries: Vec::new(), you: None },
        };
        let mut board = VanguardBoardData {
            delves: Some(DelveBoardsResponse {
                season: 1,
                world_mode_open: false,
                delves: meld_proto::delves::DELVES
                    .iter()
                    .chain([&meld_proto::delves::BELOW])
                    .map(|d| delve(d.key, d.name))
                    .collect(),
                guilds: Default::default(),
            }),
            ..Default::default()
        };
        let v = wall_view(&board);
        assert_eq!(v.nav.iter().filter(|t| t.action.is_some()).count(), 6);
        for tab in [4, 5] {
            board.tab = tab;
            let v = wall_view(&board);
            assert_eq!(v.nav.iter().filter(|t| t.on).count(), 1);
            assert!(v.detail.iter().any(|l| l.starts_with("Nobody has finished The Still Point")), "{:?}", v.detail);
        }
        board.tab = 0;
        let v = wall_view(&board);
        assert!(v.rows[0].sub.contains("floor 4 in"), "{}", v.rows[0].sub);
        assert!(v.rows[0].sub.contains("group of 2"), "{}", v.rows[0].sub);
        assert!(v.detail.iter().any(|l| l.starts_with("You have not cleared a floor")));
        board.tab = 3;
        let v = wall_view(&board);
        assert!(v.rows.is_empty());
        assert!(v.detail.iter().any(|l| l.starts_with("Nobody has finished The Underfold")), "{:?}", v.detail);

        board.guilds = true;
        let v = wall_view(&board);
        assert!(v.rows.is_empty());
        assert_eq!(v.nav.iter().filter(|t| t.on).map(|t| t.label.as_str()).collect::<Vec<_>>(), ["Guilds"]);
        let stands = |rank: i64, name: &str| meld_proto::guilds::Standing {
            rank,
            renown: 500 - rank,
            guild: meld_proto::guilds::Listing {
                id: name.into(),
                name: name.into(),
                tag: "TAG".into(),
                flag: "aaaaaa".to_string().try_into().unwrap(),
                motto: String::new(),
                joining: Default::default(),
                members: 3,
                max_members: 20,
                level: 2,
                leader: "mara".into(),
            },
        };
        board.delves.as_mut().unwrap().guilds = meld_proto::guilds::Standings {
            entries: vec![stands(1, "Iron Tide")],
            yours: Some(stands(140, "Lantern Company")),
        };
        let v = wall_view(&board);
        assert_eq!((v.rows[0].name.as_str(), v.rows[0].tag.as_str()), ("1. Iron Tide", "499 renown"));
        assert!(v.detail.iter().any(|l| l == "Lantern Company is #140 with 360 renown."), "{:?}", v.detail);
    }

    /// The three-column convention only reads as three columns if all three have something
    /// in them. A counter that leaves nav or detail blank collapses back into "a list of
    /// rows", which is the shape this replaced.
    #[test]
    fn every_counter_fills_all_three_columns() {
        let shop = ShopData {
            loaded: true,
            vendor: "The Apothecary".into(),
            items: vec![line("bloom_salve", "Bloom Salve", 25)],
            ..Default::default()
        };
        let inv = InventoryData { chits: 40, ..Default::default() };
        let craft = CraftData {
            loaded: true,
            recipes: vec![recipe("Bloom Salve", 1, true, &[("bloom_herb", 2)])],
            ..Default::default()
        };
        let board = overworld_board();
        for (name, v) in [
            ("shop/buy", shop_view(&shop, &inv, ShopSide::Buy)),
            ("shop/sell", shop_view(&shop, &inv, ShopSide::SellMaterials)),
            ("forge", craft_view(&craft, &inv)),
            ("wall", wall_view(&board)),
        ] {
            assert!(!v.title.is_empty(), "{name} has no title");
            assert!(!v.nav.is_empty(), "{name} has an empty nav column");
            assert!(
                crate::counter_panel::focus(&v, &CounterPick::default()).is_some() || !v.detail.is_empty(),
                "{name} has an empty detail column"
            );
            // Exactly one nav chip reads as selected, or the column stops saying where
            // you are — which is the other half of its job.
            assert_eq!(
                v.nav.iter().filter(|t| t.on).count(),
                1,
                "{name} nav does not mark exactly one side as current: {:?}",
                v.nav
            );
        }
    }

    /// **A CHIP IS A PROMISE THAT PRESSING IT DOES SOMETHING**, and the nav column was
    /// breaking it on three counters out of four.
    ///
    /// Every entry was spawned as a `Button` while `counter_click` only ever answered for
    /// the shop, so the Forge's three column headings, the Wall's season and the Bounty
    /// Board's own **Hunts / Bounties** pair all lit nothing and did nothing. That was
    /// survivable while no chip repainted under the cursor; with `glass::ChipBase` lighting
    /// every chip in the game, a dead one is a worse lie than a label.
    ///
    /// So: a tab that turns the counter around NAMES its action and the handler resolves it
    /// by name, and everything else is a legend that draws as text. Both halves are checked
    /// here — an action nothing handles is as dead as no action at all.
    #[test]
    fn every_nav_chip_either_turns_the_counter_around_or_is_not_a_chip() {
        let shop = ShopData { loaded: true, vendor: "The Apothecary".into(), ..Default::default() };
        let inv = InventoryData::default();
        let craft = CraftData { loaded: true, ..Default::default() };
        let board = overworld_board();
        // Both boards are checked EMPTY on purpose: an empty board is the frame most
        // likely to drop its nav on an early return, and it is exactly when a player
        // wants to look at the other half.
        let hunts = HuntBoardData { loaded: true, hunts: vec![], ..Default::default() };
        let bounties = BountyData { loaded: true, ..Default::default() };
        // Every action a tab may name, and the arm of `counter_click` that answers it.
        const HANDLED: [&str; 11] =
            ["buy", "sell", "sell_gear", "hunts", "bounties", "workshop", "anvil", "repair_tab", "break_down", DELVE_TABS[0], GUILD_TAB];
        let mending = CraftData { loaded: true, side: ForgeSide::Repair, ..Default::default() };
        for (name, v) in [
            ("shop/buy", shop_view(&shop, &inv, ShopSide::Buy)),
            ("shop/sell", shop_view(&shop, &inv, ShopSide::SellMaterials)),
            ("forge", craft_view(&craft, &inv)),
            // The repair side draws its own nav, and a side reachable only from the other
            // side is exactly the shape that shipped the Den unreachable.
            ("forge/repair", craft_view(&mending, &inv)),
            ("forge/gear", craft_view(&CraftData { side: ForgeSide::Gear, loaded: true, ..Default::default() }, &inv)),
            ("wall", wall_view(&board)),
            ("hunts", hunts_view(&hunts)),
            ("bounties", bounty_view(&bounties)),
        ] {
            for t in &v.nav {
                if let Some(a) = t.action {
                    assert!(
                        HANDLED.contains(&a),
                        "{name}'s '{}' tab names '{a}', which nothing in counter_click answers",
                        t.label
                    );
                }
            }
        }
        // ⚠️ **THE DEN HAD NO DOOR**: the hunts side showed no Bounties chip at all, so
        // the board's other half was reachable only by knowing `[B]`. A counter with two
        // sides names both from either side — which is why the Forge is checked from BOTH
        // of its own sides here and not just from the one it opens on.
        for (name, v) in [
            ("hunts", hunts_view(&hunts)),
            ("bounties", bounty_view(&bounties)),
        ] {
            for want in ["hunts", "bounties"] {
                assert!(
                    v.nav.iter().any(|t| t.action == Some(want)),
                    "{name} cannot be left for the {want} side by mouse"
                );
            }
        }
        for (name, v) in
            [("forge/workshop", craft_view(&craft, &inv)), ("forge/repair", craft_view(&mending, &inv))]
        {
            for want in ["workshop", "repair_tab"] {
                assert!(
                    v.nav.iter().any(|t| t.action == Some(want)),
                    "{name} cannot be left for the {want} side by mouse"
                );
            }
        }
        // …and exactly one of them reads as the side you are on, or the nav stops being
        // able to say where you are.
        assert!(
            craft_view(&craft, &inv).nav.iter().any(|t| t.on && t.action == Some("workshop")),
            "the workshop side does not read as current"
        );
        assert!(
            craft_view(&mending, &inv).nav.iter().any(|t| t.on && t.action == Some("repair_tab")),
            "the repair side does not read as current"
        );
    }

    /// **THE REPAIR SIDE ANSWERS THE QUESTION A PLAYER ARRIVES WITH.** The bench held ONE
    /// piece at a time, cycled with left/right, mended by a key printed on the side you were
    /// already on — so "which of my things are worn down" could only be answered by walking
    /// the whole Vault one keypress at a time. Reported from play as not being able to
    /// select what to repair.
    #[test]
    fn the_repair_side_lists_every_mendable_piece_worst_first() {
        let craft = CraftData { loaded: true, side: ForgeSide::Repair, ..Default::default() };
        let mut inv = InventoryData::default();
        let piece = |name: &str, ins: &str, dur: i32, base: i32| GearLine {
            gear_id: name.into(),
            name: name.into(),
            slot: "chest".into(),
            class_key: String::new(),
            insurance: ins.into(),
            family: String::new(),
            armor_weight: "heavy".into(),
            tier: 1,
            equipped_hero_slot: None,
            max_durability: dur,
            base_max_durability: base,
            atk_bonus: 0,
            def_bonus: 2,
            spd_bonus: 0,
            affixes: Vec::new(),
            unique_key: String::new(),
            set_key: String::new(),
            reroll_cost: 3,
            ..Default::default()
        };
        inv.gear = vec![
            piece("Scuffed", "insured", 38, 40),
            piece("Wrecked", "insured", 0, 40),
            // Neither of these erodes, so neither can be mended — listing them would be
            // offering a service that cannot be bought.
            piece("Plain", "standard", 40, 40),
            piece("Fleeting", "ephemeral", 10, 40),
        ];
        let text = craft_view(&craft, &inv).flat();
        assert!(text.contains("Wrecked"), "the broken piece is missing: {text}");
        assert!(text.contains("Scuffed"), "a worn piece is missing: {text}");
        assert!(!text.contains("Plain"), "standard gear never erodes: {text}");
        assert!(!text.contains("Fleeting"), "ephemeral gear burns on the walk home: {text}");
        // WORST FIRST: the list exists to be triaged, and the piece that has lost the most
        // is the one the chits are for.
        let order = repairable_gear(&inv);
        assert_eq!(order[0].name, "Wrecked", "the most damaged piece was not first");
        // …and the durability is on the row, which is the whole question being asked.
        assert!(text.contains("38/40"), "{text}");
        assert!(text.contains("BROKEN"), "a broken piece did not say so: {text}");
    }

    #[test]
    fn one_row_mends_everything_the_heroes_wear() {
        let mut craft = CraftData { loaded: true, side: ForgeSide::Repair, ..Default::default() };
        craft.prices.smith_mend = 4;
        let mut inv = InventoryData { chits: 100, classes: vec!["hunter".into(), "psyker".into()], ..Default::default() };
        inv.gear = vec![
            GearLine { insurance: "insured".into(), ..spare("a", 30, 0, Some(0)) },
            GearLine { insurance: "insured".into(), ..spare("b", 35, 0, Some(1)) },
            GearLine { insurance: "insured".into(), ..spare("c", 10, 0, None) },
            GearLine { insurance: "insured".into(), ..spare("d", 40, 0, Some(1)) },
        ];
        let all = |craft: &CraftData, inv: &InventoryData| {
            craft_view(craft, inv).rows.into_iter().find(|r| r.action == Some("repair_worn")).expect("the row")
        };
        let row = all(&craft, &inv);
        assert!(row.enabled && row.unit_price == 60, "ten and five points, not the spare one: {row:?}");
        let ids: Vec<&str> = mendable_and_worn(&inv).iter().map(|g| g.gear_id.as_str()).collect();
        assert_eq!(ids, ["a", "b"]);
        let whose = |id: &str| craft_view(&craft, &inv).rows.into_iter().find(|r| r.thing.as_deref() == Some(id)).unwrap().whose;
        assert_eq!((whose("a").as_deref(), whose("c")), (Some("hunter"), None));
        inv.chits = 59;
        let row = all(&craft, &inv);
        assert!(row.enabled && row.unit_price == 40 && row.verb == "Repair 1 of 2", "the worst of them: {row:?}");
        assert!(row.describe.iter().any(|l| l.contains("60 chits")) && row.tag == "60 chits", "the whole bill as well: {row:?}");
        inv.chits = 39;
        assert_eq!((all(&craft, &inv).unit_price, all(&craft, &inv).enabled), (20, true), "the one it can reach");
        inv.chits = 19;
        assert_eq!(all(&craft, &inv).blocked, "1 chits short of mending any of it");
        assert!(all(&craft, &inv).describe.iter().any(|l| l.contains("60 chits")));
        inv.gear.clear();
        inv.gear.push(GearLine { insurance: "insured".into(), ..spare("c", 10, 0, None) });
        assert_eq!(all(&craft, &inv).blocked, "All of it is good as new");
    }

    fn spare(id: &str, dur: i32, chits: i64, worn: Option<usize>) -> GearLine {
        GearLine {
            gear_id: id.into(),
            name: "Rare Ashfall Blade".into(),
            slot: "main_hand".into(),
            class_key: "hunter".into(),
            max_durability: dur,
            base_max_durability: 40,
            atk_bonus: 4,
            sale_chits: chits,
            parts: Some(("dune_ingot".into(), 2)),
            equipped_hero_slot: worn,
            ..Default::default()
        }
    }

    /// DG-139: "I can't sell broken things or even equipment".
    #[test]
    fn gear_nobody_is_wearing_can_be_sold_and_broken_down() {
        let shop = ShopData { loaded: true, ..Default::default() };
        let apart = CraftData { loaded: true, side: ForgeSide::BreakDown, ..Default::default() };
        let kit = GearLine { gear_id: "kit".into(), name: "Novice Vest".into(), sale_chits: 0, parts: None, ..spare("", 100, 0, None) };
        let inv = InventoryData {
            gear: vec![spare("good", 40, 90, None), spare("worn", 40, 90, Some(0)), spare("broken", 0, 22, None), spare("both", 0, 22, Some(1)), kit],
            ..Default::default()
        };
        let named = |v: &CounterView| v.rows.iter().map(|r| (r.thing.clone().unwrap(), r.enabled)).collect::<Vec<_>>();
        let want = |ids: &[(&str, bool)]| ids.iter().map(|(i, on)| (i.to_string(), *on)).collect::<Vec<_>>();
        let sold = shop_view(&shop, &inv, ShopSide::SellGear);
        assert_eq!(named(&sold), want(&[("broken", true), ("kit", true), ("good", true), ("both", false)]));
        assert_eq!(sold.rows[0].unit_price, 22);
        let stripped = craft_view(&apart, &inv);
        assert_eq!(named(&stripped), want(&[("broken", true), ("good", true), ("both", false)]));
        assert_eq!(stripped.rows[0].pays, vec![("dune_ingot".to_string(), 2)]);
    }

    /// Two pieces of one name: the second press after a sale must not sell the other.
    #[test]
    fn selling_one_of_two_alike_leaves_the_other_out_of_hand() {
        let shop = ShopData { loaded: true, ..Default::default() };
        let mut inv = InventoryData { gear: vec![spare("a", 40, 90, None), spare("b", 40, 90, None)], ..Default::default() };
        let mut pick = CounterPick::default();
        pick.pick(0);
        pick.follow(&shop_view(&shop, &inv, ShopSide::SellGear));
        inv.gear.remove(0);
        pick.follow(&shop_view(&shop, &inv, ShopSide::SellGear));
        assert_eq!(pick.row, None);
        assert!(pick.emptied());
    }

    /// Only a counter that PRICES something has an amount to step, which is why
    /// `counter_pick_max` builds two views and not four. The day a board row is sold by
    /// the handful, this fails rather than the stepper silently answering 1.
    #[test]
    fn only_a_priced_counter_has_an_amount_to_step() {
        let board = overworld_board();
        let hunts = HuntBoardData { loaded: true, hunts: vec![], ..Default::default() };
        let bounties = BountyData { loaded: true, ..Default::default() };
        for (name, v) in [
            ("wall", wall_view(&board)),
            ("hunts", hunts_view(&hunts)),
            ("bounties", bounty_view(&bounties)),
        ] {
            for r in &v.rows {
                assert!(
                    !r.countable && r.unit_price == 0,
                    "{name}'s '{}' is priced, so the stepper has to learn about this counter",
                    r.name
                );
            }
        }
    }

    #[test]
    fn the_shelf_prices_every_row_and_flags_what_you_cannot_afford() {
        let mut shop = ShopData::default();
        let mut inv = InventoryData::default();
        assert!(shop_view(&shop, &inv, ShopSide::Buy).flat().contains("unpacking"));

        shop.loaded = true;
        assert!(shop_view(&shop, &inv, ShopSide::Buy).flat().contains("nothing on the shelf"));

        shop.vendor = "The Apothecary".into();
        shop.items = vec![line("bloom_salve", "Bloom Salve", 25), line("town_portal", "Town Portal", 60)];
        inv.chits = 30;
        let text = shop_view(&shop, &inv, ShopSide::Buy).flat();
        assert!(text.contains("The Apothecary"), "{text}");
        assert!(text.contains("[1] Bloom Salve | You have none |  25c"), "{text}");
        // 30 chits buys the salve but not the portal, and the row says so BEFORE the
        // player spends a keypress on it.
        assert!(!text.contains("Bloom Salve |  |  25c (dim"), "{text}");
        assert!(text.contains("Town Portal | You have none |  60c (dim: 30 chits short)"), "{text}");
        assert!(text.contains("30 chits"), "{text}");
    }

    fn recipe(name: &str, level: i32, have: bool, inputs: &[(&str, i32)]) -> meld_client::net::RecipeLine {
        meld_client::net::RecipeLine {
            recipe: name.to_lowercase().replace(' ', "_"),
            name: name.into(),
            skill: "alchemy".into(),
            required_level: level,
            skill_level: if have { level } else { 1 },
            craftable: have,
            output_quantity: 1,
            inputs: inputs.iter().map(|(k, q)| ((*k).to_string(), *q)).collect(),
        }
    }

    // The book has to answer "why can't I make this" on the row itself — a level it
    // wants, or the exact material it is short of — because the alternative is a player
    // pressing ENTER to find out.
    #[test]
    fn the_recipe_book_says_what_each_row_needs() {
        let mut craft = CraftData::default();
        let mut inv = InventoryData::default();
        assert!(craft_view(&craft, &inv).flat().contains("warming up"));

        craft.loaded = true;
        assert!(craft_view(&craft, &inv).flat().contains("No recipes known"));

        craft.recipes = vec![
            recipe("Bloom Salve", 1, true, &[("bloom_herb", 2)]),
            recipe("Quintessence", 9, false, &[("bog_ichor", 1)]),
        ];
        inv.materials = vec![("bloom_herb".to_string(), 1)];
        let text = craft_view(&craft, &inv).flat();
        // Have/need per input is the whole answer to "what am I missing".
        assert!(text.contains("1/2 Bloom Herb"), "{text}");
        assert!(text.contains("Short of a material"), "{text}");
        // A locked row names the level rather than just refusing later.
        assert!(text.contains("Needs alchemy 9"), "{text}");
        // The cursor is visible, and moves.
        assert!(text.contains("> Bloom Salve"), "{text}");
        craft.cursor = 1;
        assert!(craft_view(&craft, &inv).flat().contains("> Quintessence"), "{text}");

        // Enough material and the row stops complaining — and stops being greyed out,
        // which is the part the player actually acts on.
        craft.cursor = 0;
        inv.materials = vec![("bloom_herb".to_string(), 5)];
        let view = craft_view(&craft, &inv);
        assert!(view.flat().contains("5/2 Bloom Herb"), "{}", view.flat());
        let salve = view.rows.iter().find(|r| r.name.starts_with("Bloom Salve")).unwrap();
        assert!(salve.enabled, "a stocked, unlocked recipe is not greyed: {salve:?}");
        assert!(salve.blocked.is_empty(), "{salve:?}");
    }

    // The anvil spends the best refined stock in the Vault rather than making anyone
    // type a material name — and says so, including when there is none.
    #[test]
    fn the_anvil_reaches_for_the_deepest_stock_it_has() {
        use meld_proto::materials::MaterialClass;
        let mut inv = InventoryData::default();
        assert_eq!(best_stock(&inv, MaterialClass::Refined), None);
        inv.materials = vec![
            ("dune_ingot".to_string(), 4),   // tier 1
            ("peat_ingot".to_string(), 2),   // tier 4 — the best
            ("bloom_herb".to_string(), 9),   // not refined at all
            ("cinder_ore".to_string(), 9),   // raw ore, not stock
        ];
        assert_eq!(best_stock(&inv, MaterialClass::Refined).as_deref(), Some("peat_ingot"));
        // A stack of zero is not stock.
        inv.materials = vec![("peat_ingot".to_string(), 0)];
        assert_eq!(best_stock(&inv, MaterialClass::Refined), None);

        let craft = CraftData {
            loaded: true,
            side: ForgeSide::Gear,
            recipes: vec![recipe("Bloom Salve", 1, true, &[("bloom_herb", 2)])],
            ..Default::default()
        };
        let text = craft_view(&craft, &inv).flat();
        assert!(text.contains("nothing refined"), "the anvil should say it is empty: {text}");
        assert!(text.contains("[F] Make it yourself") && text.contains("[H] Pay the smith"), "{text}");
        assert!(text.contains("[S] Making: main hand"), "{text}");
        assert!(text.contains("[C] Quench |  | off"), "{text}");
    }

    // Selling is the same counter turned around: only what you HOLD and it WANTS, the
    // richest stack first (that is the one you came to sell), and it says plainly when
    // there is nothing it will take.
    #[test]
    fn the_counter_turns_around_and_buys_what_you_carried_home() {
        let mut shop = ShopData::default();
        let mut inv = InventoryData::default();
        shop.loaded = true;
        shop.vendor = "The Apothecary".into();
        shop.quotes = vec![
            meld_client::net::BrokerQuote {
                item_kind: "bloom_herb".into(),
                name: "Bloom Herb".into(),
                price_chits: 5,
            },
            meld_client::net::BrokerQuote {
                item_kind: "bog_ichor".into(),
                name: "Bog Ichor".into(),
                price_chits: 66,
            },
        ];

        // Nothing in the Vault → it says so rather than showing an empty list.
        let empty = shop_view(&shop, &inv, ShopSide::SellMaterials).flat();
        assert!(empty.contains("nothing in the Vault it wants"), "{empty}");
        assert!(shop_view(&shop, &inv, ShopSide::SellMaterials).rows.is_empty(), "no rows to press");

        inv.chits = 12;
        inv.materials = vec![
            ("bloom_herb".to_string(), 4),
            ("bog_ichor".to_string(), 2),
            ("mystery_rock".to_string(), 9), // not a material the Broker quotes
        ];
        let text = shop_view(&shop, &inv, ShopSide::SellMaterials).flat();
        assert!(text.contains("The Broker"), "{text}");
        // Richest first, with the stack you hold and the price each.
        assert!(text.contains("[1] Bog Ichor |  |  66c x2"), "{text}");
        assert!(text.contains("[2] Bloom Herb |  |  5c x4"), "{text}");
        // A price for something you do not carry is noise.
        assert!(!text.to_lowercase().contains("mystery"), "{text}");
        // And the way back is on the row.
        assert!(text.contains("  Buy"), "{text}");
        assert!(sellable(&shop, &inv).len() == 2);

        // The buy side advertises the other half too.
        shop.items = vec![line("bloom_salve", "Bloom Salve", 25)];
        assert!(shop_view(&shop, &inv, ShopSide::Buy).flat().contains("  Sell"));
    }

    fn bench_piece(id: &str, name: &str, dur: i32, base: i32) -> GearLine {
        bench_piece_of("insured", 1, id, name, dur, base)
    }

    fn bench_piece_of(
        insurance: &str,
        tier: i32,
        id: &str,
        name: &str,
        dur: i32,
        base: i32,
    ) -> GearLine {
        GearLine {
            gear_id: id.into(),
            name: name.into(),
            slot: "main_hand".into(),
            class_key: String::new(),
            insurance: insurance.into(),
            family: String::new(),
            armor_weight: String::new(),
            affixes: Vec::new(),
            unique_key: String::new(),
            set_key: String::new(),
            tier,
            equipped_hero_slot: None,
            max_durability: dur,
            base_max_durability: base,
            atk_bonus: 4,
            def_bonus: 0,
            spd_bonus: 0,
            reroll_cost: 3 + 2 * tier,
            ..Default::default()
        }
    }

    #[test]
    fn the_bench_names_the_piece_it_would_work_on_and_wraps_around_the_vault() {
        let mut craft = CraftData { loaded: true, side: ForgeSide::Gear, ..Default::default() };
        let mut inv = InventoryData::default();

        // An empty Vault says so, rather than offering services on nothing.
        assert!(craft_view(&craft, &inv).flat().contains("nothing in the Vault"));
        assert!(bench_gear(&craft, &inv).is_none());

        inv.gear = vec![
            bench_piece("g1", "Worn Warblade", 6, 10),
            bench_piece("g2", "Issued Cuirass", 10, 10),
        ];
        let text = craft_view(&craft, &inv).flat();
        // Both services are advertised, and the piece's state is the reason to use them.
        assert!(text.contains("Worn Warblade"), "{text}");
        let bench = craft_view(&craft, &inv).rows.into_iter().find(|r| r.key == "left/right").unwrap();
        assert_eq!(bench.wear, Some((6, 10)));
        assert!(text.contains("[P] Mend it"), "{text}");
        // The reroll names the stock it eats, which is the server's number for THIS
        // piece's tier — a deep item costs more to re-draw than a starter blade.
        assert!(text.contains("[R] Reroll |  | 5 stock"), "{text}");

        // The cursor is taken modulo the Vault, so a stale index left by a smaller
        // Vault (a piece sold, or lost on a death) can never index out of range.
        craft.bench = 1;
        assert_eq!(bench_gear(&craft, &inv).unwrap().name, "Issued Cuirass");
        craft.bench = 6;
        assert_eq!(bench_gear(&craft, &inv).unwrap().name, "Worn Warblade");
    }

    /// EVERY row of the anvil and the bench has to name what it does, because
    /// the commit path resolves an action by NAME rather than by counting rows. Which is
    /// the bug this test exists for: the anvil and the bench were drawn as buttons while
    /// `commit_counter_pick` looked every picked index up in `craft.recipes`, so `[S]`,
    /// `[C]`, `[F]` and the bench all picked, raised a Confirm button and did nothing —
    /// leaving the one row that earns the Smithwright reachable by keyboard alone.
    ///
    /// A dimmed row is exempt: it is telling you why there is nothing to press.
    #[test]
    fn every_actionable_row_at_the_forge_names_its_own_action() {
        let craft = CraftData {
            loaded: true,
            side: ForgeSide::Gear,
            recipes: vec![recipe("Bloom Salve", 1, true, &[("bloom_herb", 2)])],
            ..Default::default()
        };
        for gear in [vec![], vec![bench_piece("g1", "Worn Warblade", 6, 10)]] {
            let inv = InventoryData {
                gear,
                materials: vec![("peat_ingot".to_string(), 9)],
                ..Default::default()
            };
            let view = craft_view(&craft, &inv);
            for (i, r) in view.rows.iter().enumerate() {
                assert!(
                    r.action.is_some() || !r.enabled,
                    "row {i} ({:?}) is pressable and resolves to nothing",
                    r.name
                );
            }
        }
    }

    /// The anvil's two switches and the bench cursor act ON the press: they spend nothing
    /// and another press undoes them, so the pick-then-confirm step that protects a
    /// purchase would just be a second click. Everything that SPENDS keeps the confirm.
    #[test]
    fn the_anvil_flips_on_the_press_and_forges_on_a_confirm() {
        let craft = CraftData {
            loaded: true,
            side: ForgeSide::Gear,
            recipes: vec![recipe("Bloom Salve", 1, true, &[("bloom_herb", 2)])],
            ..Default::default()
        };
        let inv = InventoryData {
            gear: vec![
                bench_piece("g1", "Worn Warblade", 6, 10),
                bench_piece("g2", "Issued Cuirass", 10, 10),
            ],
            materials: vec![("peat_ingot".to_string(), 9)],
            ..Default::default()
        };
        let by_key = |key: &str| -> CounterRow {
            craft_view(&craft, &inv)
                .rows
                .into_iter()
                .find(|r| r.key == key)
                .unwrap_or_else(|| panic!("the forge has no [{key}] row"))
        };
        for key in ["S", "W", "C", "left/right"] {
            assert!(by_key(key).instant, "[{key}] is a switch and should not want a confirm");
        }
        for (key, verb) in [("F", "Make it yourself"), ("H", "Pay the smith"), ("R", "Reroll"), ("P", "Mend it yourself")] {
            let row = by_key(key);
            assert!(!row.instant, "[{key}] spends something and must be confirmed");
            assert_eq!(row.verb, verb, "[{key}] commits under the wrong word");
        }

        // And the switches really do move the state the view is built from.
        let net = NetRes(crate::net::start("http://127.0.0.1:1".into()));
        let mut craft = craft;
        run_craft_action(&net, &mut craft, &inv, "slot");
        assert_eq!(craft.slot, 1, "[S] did not cycle the slot the anvil would make");
        craft.classes = vec!["explorer", "hunter"];
        run_craft_action(&net, &mut craft, &inv, "wearer");
        assert_eq!(for_class(&craft), "hunter");
        run_craft_action(&net, &mut craft, &inv, "quench");
        assert!(craft.catalyze, "[C] did not arm the quench");
        run_craft_action(&net, &mut craft, &inv, "bench_next");
        assert_eq!(bench_gear(&craft, &inv).unwrap().name, "Issued Cuirass");
    }

    /// **A CONTROL THAT CANNOT ACT SAYS SO BEFORE IT IS PRESSED.**
    ///
    /// The anvil row was `enabled` unconditionally, so a fresh account walked up to a
    /// bright `[F] forge from nothing refined` with a live **Forge** button behind it, and
    /// the only way to find out it could not work was to press it and read the refusal in
    /// the detail column. Reported from play as the Forge not working at all. The shop had
    /// this right the whole time — an unaffordable shelf row is dimmed and labelled
    /// `(short)` — and the two counters now answer the same way.
    ///
    /// Still PICKABLE while dim, deliberately: a row you cannot act on is a row you are
    /// still allowed to read, and its description is where the reason lives. Only the
    /// commit stands down (`render_counter_panel`).
    #[test]
    fn the_anvil_is_grey_when_there_is_nothing_on_it() {
        let craft = CraftData { loaded: true, side: ForgeSide::Gear, recipes: vec![], ..Default::default() };
        let by_key = |inv: &InventoryData, key: &str| -> CounterRow {
            craft_view(&craft, inv)
                .rows
                .into_iter()
                .find(|r| r.key == key)
                .unwrap_or_else(|| panic!("the forge has no [{key}] row"))
        };

        // Nothing in the Vault at all: the anvil AND the bench's reroll stand down, and
        // each says which of the two things it is missing.
        let empty = InventoryData {
            gear: vec![bench_piece_of("insured", 2, "g", "Wearing Blade", 8, 12)],
            ..Default::default()
        };
        for key in ["F", "R"] {
            let row = by_key(&empty, key);
            assert!(!row.enabled, "[{key}] reads as live with nothing to work from");
            assert!(row.blocked.contains("smelt an ore"), "[{key}] does not say what would fix it: {}", row.blocked);
            // A dim row is still readable — that is the whole reason it is a row.
            assert!(row.action.is_some(), "[{key}] stopped naming its own action");
        }

        // Refined stock in hand: both come back.
        let stocked = InventoryData {
            gear: vec![bench_piece_of("insured", 2, "g", "Wearing Blade", 8, 12)],
            materials: vec![("peat_ingot".to_string(), 9)],
            ..Default::default()
        };
        for key in ["F", "R"] {
            assert!(by_key(&stocked, key).enabled, "[{key}] stayed grey with stock in the Vault");
        }

        // A quench is armed with no trophy to quench in: the anvil cannot fire, and the
        // fix is a different one, so the row must not say "smelt an ore".
        let armed = CraftData { loaded: true, side: ForgeSide::Gear, catalyze: true, recipes: vec![], ..Default::default() };
        let row = craft_view(&armed, &stocked)
            .rows
            .into_iter()
            .find(|r| r.key == "F")
            .expect("the forge has no [F] row");
        assert!(!row.enabled, "the anvil reads as live with a quench it cannot pour");
        assert!(row.blocked.contains("quench needs a trophy"), "{}", row.blocked);
    }

    // A smith's two services do not apply to every tier, and a key that is certain to
    // be refused is worse than no key at all. Repair buys back max durability, which
    // only INSURED gear ever loses; a reroll on ephemeral gear would burn with it on
    // the walk home. Asked of the ROWS, because the rows are what a player presses —
    // the strip this used to read is the field forge's, one scene over.
    #[test]
    fn the_bench_offers_only_the_service_the_tier_can_take() {
        let craft = CraftData { loaded: true, side: ForgeSide::Gear, recipes: vec![], ..Default::default() };
        let rows = |inv: &InventoryData| -> String { craft_view(&craft, inv).flat() };
        let mut inv = InventoryData {
            gear: vec![bench_piece_of("insured", 2, "g", "Wearing Blade", 8, 12)],
            ..Default::default()
        };
        let insured = rows(&inv);
        assert!(insured.contains("Insured"), "{insured}");
        assert!(insured.contains("[R] Reroll |  | 7 stock"), "{insured}");
        assert!(insured.contains("[P] Mend it"), "{insured}");

        // Standard never degrades, so there is nothing to mend — but it is yours, so
        // it is worth re-drawing.
        inv.gear = vec![bench_piece_of("standard", 0, "g", "Issued Blade", 20, 20)];
        let standard = rows(&inv);
        assert!(standard.contains("[R] Reroll |  | 3 stock"), "{standard}");
        assert!(!standard.contains("[P] Mend it"), "{standard}");

        // Ephemeral burns on the walk home: neither service is worth a chit.
        inv.gear = vec![bench_piece_of("ephemeral", 4, "g", "Cinderglass Edge", 30, 30)];
        let ephemeral = rows(&inv);
        assert!(!ephemeral.contains("[R] Reroll"), "{ephemeral}");
        assert!(!ephemeral.contains("[P] Mend it"), "{ephemeral}");
        assert!(ephemeral.contains("Nothing a smith can do"), "{ephemeral}");

        // And the one rule both surfaces ask, directly: the field forge builds its own
        // strip and must offer the same two services on the same tiers.
        for (insurance, want) in
            [("insured", (true, true)), ("standard", (true, false)), ("ephemeral", (false, false))]
        {
            let g = bench_piece_of(insurance, 1, "g", "Blade", 4, 8);
            assert_eq!(bench_services(&g), want, "{insurance} offers the wrong services");
        }
    }

    #[test]
    fn the_counter_stocks_plain_gear_on_the_keys_after_the_items() {
        let mut shop = ShopData::default();
        let mut inv = InventoryData::default();
        shop.loaded = true;
        shop.vendor = "The Apothecary".into();
        shop.items = vec![line("bloom_salve", "Bloom Salve", 25)];
        shop.gear = vec![meld_client::net::GearShopLine {
            slot: "main_hand".into(),
            class_key: "explorer".into(),
            name: "Issued Warblade".into(),
            price_chits: 220,
            atk: 3,
            def: 0,
            spd: 0,
        }];
        inv.chits = 300;
        let text = shop_view(&shop, &inv, ShopSide::Buy).flat();
        // Items keep [1]-[4]; gear starts on the key after them, so a row's number
        // never moves when the shelf is short.
        assert!(text.contains("[1] Bloom Salve"), "{text}");
        assert!(text.contains("[5] Issued Warblade"), "{text}");
        // Pressing the row buys the piece drawn on it, though only one supply stands before it.
        let row = shop_view(&shop, &inv, ShopSide::Buy).rows.iter().position(|r| r.name == "Issued Warblade").unwrap();
        assert_eq!(gear_on_row(&shop, row).map(|g| g.name.as_str()), Some("Issued Warblade"));
        // What the piece DOES is on the row — a price with no stat is not a decision.
        assert!(text.contains("+3 atk"), "{text}");
        assert!(!text.contains("220c (dim"), "300 chits covers it: {text}");

        // …and when it does not, the row says so before a keypress is spent.
        inv.chits = 10;
        assert!(shop_view(&shop, &inv, ShopSide::Buy).flat().contains("220c (dim: 210 chits short)"));
    }
}

/// Seed the party from what the account last took down, filtered to what it owns.
///
/// The composition is already persisted per hero slot (`heroes.class_key`, GR-7) and
/// already arrives on `/v1/heroes` — it was simply never read back, so every session
/// rebuilt the party from scratch. Reusing it is what lets town skip the picker for a
/// returning player and only prompt someone who has never chosen.
///
/// Filtered because a class can be persisted and later be un-fieldable: a slot that
/// dived as a Hunter on an account that has since been reset to one party slot must
/// not silently re-enter as one — the server would clamp it and the two would disagree.
pub(crate) fn seed_party_from_account(
    hero_names: Res<AccountHeroNames>,
    unlocks: Res<UnlocksRes>,
    mut session: ResMut<Session>,
    mut done: Local<bool>,
) {
    // Runs every frame in town until the async `/v1/heroes` fetch lands, then once.
    if *done || session.party_from_flags {
        return;
    }
    // ⚠️ **BOTH HALVES, OR THE SEED SILENTLY THROWS THE PARTY AWAY.** The roster comes
    // over HTTP and the unlock set over the websocket, so either can land first — and
    // running against an unloaded `UnlocksRes` reads "owns nothing, one slot", which
    // rewrites every saved class to Explorer and truncates the party to a single hero.
    // It fires ONCE, so the wrong answer is the one that sticks for the session.
    if !hero_names.loaded || !unlocks.loaded {
        return;
    }
    *done = true;
    let owned: Vec<String> = if unlocks.owned.is_empty() {
        vec!["explorer".to_string()]
    } else {
        unlocks
            .owned
            .iter()
            .filter_map(|k| k.strip_prefix("class_"))
            .map(str::to_string)
            .collect()
    };
    let slots = (unlocks.party_slots.max(1) as usize).min(4);
    let mut saved: Vec<String> = hero_names
        .classes
        .iter()
        .take(slots)
        .map(|c| {
            if owned.iter().any(|o| o == c) {
                c.clone()
            } else {
                "explorer".to_string()
            }
        })
        .collect();
    // Pad a roster recorded before the account earned its later slots, so the restored
    // party is exactly as wide as the slots it holds — the server normalizes `enter_maze`
    // to that width anyway, and a short one leaves the builder drawing empty cards for
    // heroes the dive is going to field regardless.
    if !saved.is_empty() {
        saved.resize(slots, "explorer".to_string());
    }
    if !saved.is_empty() && saved.iter().any(|c| !c.is_empty()) {
        session.party = saved;
        session.party_chosen = true;
    }
    // Whatever the saved composition turned out to be, the party may never be WIDER than
    // the slots this account has earned. The newcomer default is four classes (a spread,
    // so the builder shows what the game has in it), and nothing trimmed it when no saved
    // composition came back — so a player holding one slot was shown four heroes
    // everywhere the client draws `session.party`: the Vault-Deep's party strip and the
    // overworld entourage both listed people who do not exist. The server clamps the same
    // way on `enter_maze`, so this is the client agreeing with it rather than a new rule.
    if session.party.len() > slots {
        session.party.truncate(slots);
    }
}

/// Open the Drill Yard by itself for anyone who has never picked a party.
///
/// A returning player is NOT re-asked — their composition is already persisted and
/// seeded by [`seed_party_from_account`]. This is only the first trip to town, so the
/// first dive is a team someone chose rather than the newcomer default.
pub(crate) fn prompt_party_if_unset(
    hero_names: Res<AccountHeroNames>,
    unlocks: Res<UnlocksRes>,
    autoplay: Res<Autoplay>,
    session: Res<Session>,
    mut city: ResMut<CityUi>,
    mut asked: Local<bool>,
) {
    // Wait for the roster fetch AND the unlock set, or a brand-new account looks unset
    // and gets asked before the answer has even arrived. Both, because
    // `seed_party_from_account` needs both before it can set `party_chosen` — asking on
    // the roster alone re-prompts a returning player whose unlocks were still in flight.
    // `entered`: the account was sent down the first delve on arrival (DG-21), and there is
    // nothing to muster for a dive that has already started.
    if *asked
        || !hero_names.loaded
        || !unlocks.loaded
        || autoplay.0
        || session.party_from_flags
        || session.entered
    {
        return;
    }
    *asked = true;
    if !session.party_chosen {
        city.party_open = true;
        city.notice = "Muster a party before your run.".to_string();
    }
}

/// The classes this account may actually field, in a stable order.
///
/// Derived from the CL-1 unlock set rather than the full class list, which is the
/// whole reason party selection belongs in town: the Join screen runs BEFORE login,
/// so it cannot know what the account owns and can only offer all six and let the
/// server clamp the answer afterwards.
pub(crate) fn fieldable_classes(unlocks: &UnlocksRes) -> Vec<&'static str> {
    let owned: Vec<&str> =
        unlocks.owned.iter().filter_map(|k| k.strip_prefix("class_")).collect();
    let mut out: Vec<&'static str> =
        party_classes().filter(|c| owned.contains(c)).collect();
    if out.is_empty() {
        out.push("explorer"); // every account owns the Explorer from its first login
    }
    out
}

/// A clickable party slot (index) in the Drill Yard.
#[derive(Component)]
pub(crate) struct PartySlotButton(pub usize);

/// A clickable class chip in the Drill Yard.
#[derive(Component)]
pub(crate) struct PartyClassButton(pub &'static str);

/// Closes the yard.
#[derive(Component)]
pub(crate) struct PartyDoneButton;

/// Load a saved composition into the live party.
#[derive(Component)]
pub(crate) struct LoadoutLoadButton(pub String);

/// Forget a saved composition.
#[derive(Component)]
pub(crate) struct LoadoutDeleteButton(pub String);

/// Rename a saved composition to whatever is in the name field.
///
/// Its own button rather than a rung on Save, because the two are opposite intentions:
/// Save writes the party you are LOOKING AT over a name, Rename leaves the saved party
/// alone and only changes what it is called. Collapsing them would mean correcting a typo
/// overwrote the composition you were trying to keep.
#[derive(Component)]
pub(crate) struct LoadoutRenameButton(pub String);

/// Save the current party under the typed name.
#[derive(Component)]
pub(crate) struct LoadoutSaveButton;

/// The editable name field for the next save.
#[derive(Component)]
pub(crate) struct LoadoutNameText;

/// A slot card's hero name — the editable one, not the class.
#[derive(Component)]
pub(crate) struct PartySlotHeroName(pub usize);

#[derive(Component)]
pub(crate) struct YardRenameButton(pub usize);

#[derive(Component)]
pub(crate) struct YardGearButton(pub usize);

/// The heading over the name field, which says whether the field is naming the next SAVE
/// or renaming a party you already have.
#[derive(Component)]
pub(crate) struct LoadoutNameLabel;

/// Clicks inside the Drill Yard: pick a slot, assign a class, or close.
#[allow(clippy::too_many_arguments)]
pub(crate) fn party_panel_buttons(
    slots_q: Query<&PartySlotButton, Added<Pressed>>,
    slot_hover_q: Query<(&Hovered, &PartySlotButton), Changed<Hovered>>,
    class_q: Query<&PartyClassButton, Added<Pressed>>,
    class_hover_q: Query<(&Hovered, &PartyClassButton), Changed<Hovered>>,
    done_q: Query<(), (With<PartyDoneButton>, Added<Pressed>)>,
    rename_q: Query<&YardRenameButton, Added<Pressed>>,
    unlocks: Res<UnlocksRes>,
    hero_names: Res<AccountHeroNames>,
    mut rename: ResMut<HeroRename>,
    mut session: ResMut<Session>,
    mut city: ResMut<CityUi>,
) {
    // Hovering reads. Pressing a hero says who is being chosen for, and it stays lit; pressing
    // a class answers for that one.
    // `MELD_YARD_FOCUS` pins the detail column for a capture, and a pin the cursor can
    // shove off the moment it crosses a card is not a pin.
    let pinned = crate::flags::yard_focus_preview_flag().is_some();
    for (_, b) in slot_hover_q.iter().filter(|(h, _)| h.get()) {
        if let Some(k) = session.party.get(b.0).filter(|_| !pinned) {
            city.yard_focus = k.clone();
        }
    }
    for (_, b) in class_hover_q.iter().filter(|(h, _)| h.get()) {
        if !pinned {
            city.yard_focus = b.0.to_string();
        }
    }
    for b in &slots_q {
        session.party_cursor = b.0;
        if let Some(k) = session.party.get(b.0).filter(|_| !pinned) {
            city.yard_focus = k.clone();
        }
    }
    let start_rename = |rename: &mut HeroRename, slot: usize| {
        rename.slot = Some(slot);
        rename.buffer = hero_names.names.get(slot).cloned().unwrap_or_default();
    };
    for b in &rename_q {
        if rename.slot.is_none() {
            session.party_cursor = b.0;
            start_rename(&mut rename, b.0);
        }
    }
    // NO bare [R] shortcut here, deliberately. The yard is the one screen in town with
    // a text field in it, and a letter key that also opens a dialog means a party named
    // "Reapers" can never be typed — the R opened a rename instead, and typed an "r"
    // into the name field on the way. The visible Rename button is the way in; the
    // in-dive party screen keeps its [R], where there is no field to type into.
    let slots = (unlocks.party_slots.max(1) as usize).min(4);
    for b in &class_q {
        if session.party.len() < slots {
            session.party.resize(slots, "explorer".to_string());
        }
        session.party.truncate(slots.max(1));
        let slot = session.party_cursor.min(session.party.len().saturating_sub(1));
        session.party[slot] = b.0.to_string();
        session.party_chosen = true;
        session.party_cursor = slot;
        if !pinned {
            city.yard_focus = b.0.to_string();
        }
    }
    if !done_q.is_empty() {
        city.party_open = false;
        session.party_chosen = true;
        city.notice = "Party set.".to_string();
    }
}

/// Type the name for the next save while the Drill Yard is open.
///
/// Only while the yard is open, so the town's WASD/E/C shortcuts are untouched the
/// rest of the time — the panel is the one place in town that swallows letter keys.
pub(crate) fn loadout_name_input(
    keys: Res<ButtonInput<KeyCode>>,
    net: NonSend<NetRes>,
    rename: Res<HeroRename>,
    mut session: ResMut<Session>,
    loadouts: Res<LoadoutData>,
    mut city: ResMut<CityUi>,
) {
    // Two text fields share one keyboard: while a hero is being renamed the letters
    // belong to it, or naming a hero would also name the loadout. And while the class
    // picker is up nothing is being typed at all — letters landing in a field behind a
    // modal is a name the player never sees themselves write.
    if !city.party_open || rename.slot.is_some() {
        return;
    }
    // ENTER COMMITS, because a field you can type into and cannot submit is a field that
    // reads as broken — the same complaint the hero card answered with its own Enter. Which
    // of the two things it commits is `loadout_rename`: editing an existing party's name,
    // or naming the next save. One answer, in the one place that holds the state, rather
    // than each button guessing what the field currently means.
    if keys.just_pressed(KeyCode::Enter) {
        let typed = city.loadout_name.trim().to_string();
        match city.loadout_rename.take() {
            Some(from) if typed.is_empty() || typed == from => {
                // Nothing asked for. Drop the edit rather than sending a no-op the server
                // would refuse — and say so, since the field visibly closing is the only
                // other thing the player sees.
                city.loadout_name.clear();
                city.notice = format!("\"{from}\" keeps its name.");
            }
            Some(from) => {
                city.loadout_name.clear();
                net.0.rename_loadout(from.clone(), typed.clone());
                city.notice = format!("Renamed \"{from}\" to \"{typed}\".");
            }
            None => {
                // The typed name if there is one, else the next free "Party N" — an empty
                // field should still save something rather than refuse.
                let name = if typed.is_empty() {
                    let mut n = 1;
                    while loadouts.list.iter().any(|l| l.name == format!("Party {n}")) {
                        n += 1;
                    }
                    format!("Party {n}")
                } else {
                    typed
                };
                city.loadout_name.clear();
                net.0.save_loadout(name.clone(), session.party.clone());
                city.notice = format!("Saved as \"{name}\".");
            }
        }
        return;
    }
    // Esc drops a rename edit and leaves the saved party alone. It cannot reach the class
    // picker from here (that arm is guarded above on the picker being shut), and the hero
    // rename owns Esc while ITS field is open, so the three never contend for the key.
    if keys.just_pressed(KeyCode::Escape) {
        if city.loadout_rename.is_none() && city.loadout_name.is_empty() {
            city.party_open = false;
            session.party_chosen = true;
        }
        city.loadout_rename = None;
        city.loadout_name.clear();
        return;
    }
    let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    if keys.just_pressed(KeyCode::Backspace) {
        city.loadout_name.pop();
    }
    for key in keys.get_just_pressed() {
        if let Some(c) = crate::screens::typed_char(*key, shift) {
            if city.loadout_name.chars().count() < 24 {
                city.loadout_name.push(c);
            }
        }
    }
}

/// **THE NAME FIELD'S OWN TEXT, EVERY FRAME.** Its own system rather than a write inside
/// the key handler, because a caret has to move on the CLOCK and the key handler only runs
/// when a key is pressed — a caret written there is a still underscore, which is another
/// glyph in the string rather than a cursor.
///
/// One writer, so the two cannot fight over the node: the key handler owns the BUFFER and
/// this owns what is drawn.
pub(crate) fn loadout_name_caret(
    time: Res<Time>,
    city: Res<CityUi>,
    rename: Res<HeroRename>,
    mut q: Query<&mut Text, (With<LoadoutNameText>, Without<PartySlotHeroName>, Without<LoadoutNameLabel>)>,
    mut hero_q: Query<(&PartySlotHeroName, &mut Text), (Without<LoadoutNameText>, Without<LoadoutNameLabel>)>,
    mut label_q: Query<&mut Text, (With<LoadoutNameLabel>, Without<LoadoutNameText>, Without<PartySlotHeroName>)>,
) {
    // What the field is FOR, above the field. A rename edit and a fresh save look
    // identical otherwise — same box, same caret — and the difference is which party the
    // next Enter changes.
    if let Ok(mut t) = label_q.single_mut() {
        let want = match &city.loadout_rename {
            Some(from) => format!("Rename \"{from}\""),
            None => "Name this party".to_string(),
        };
        if **t != want {
            **t = want;
        }
    }
    // The hero card being renamed shows the buffer you are typing INTO IT, rather than a
    // field elsewhere on the screen collecting letters for it.
    for (tag, mut t) in &mut hero_q {
        if rename.slot != Some(tag.0) {
            continue;
        }
        // An emptied buffer keeps an ellipsis under the caret: a text node with no glyphs
        // in it has no HEIGHT either, so the line — and the card around it — collapses and
        // springs back in time with the blink. Same bug the name field had.
        let body = if rename.buffer.is_empty() { "\u{2026}" } else { rename.buffer.as_str() };
        let want = format!("{body}{}", glass::caret(time.elapsed_secs(), true));
        if **t != want {
            **t = want;
        }
    }
    let Ok(mut t) = q.single_mut() else { return };
    // Focus follows the same rule the keyboard does: while a hero is being renamed the
    // letters belong to it, so this field is not the one being typed into and must not
    // claim a cursor.
    let focused = city.party_open && rename.slot.is_none();
    let body = city.loadout_name.clone();
    let want = format!("{body}{}", glass::caret(time.elapsed_secs(), focused));
    if **t != want {
        **t = want;
    }
}

/// Clicks on the saved-loadout rows: load one into the live party, delete one, or
/// save the current party under the typed name.
pub(crate) fn loadout_buttons(
    load_q: Query<&LoadoutLoadButton, Added<Pressed>>,
    del_q: Query<&LoadoutDeleteButton, Added<Pressed>>,
    ren_q: Query<&LoadoutRenameButton, Added<Pressed>>,
    save_q: Query<(), (With<LoadoutSaveButton>, Added<Pressed>)>,
    net: NonSend<NetRes>,
    loadouts: Res<LoadoutData>,
    unlocks: Res<UnlocksRes>,
    mut session: ResMut<Session>,
    mut city: ResMut<CityUi>,
) {
    for b in &load_q {
        if let Some(l) = loadouts.list.iter().find(|l| l.name == b.0) {
            // The SERVER applies it — it re-clamps the classes and re-equips the gear
            // it captured, skipping anything since broken, sold or lost. This local
            // copy is only so the panel reads right before the refresh lands; the
            // authoritative answer is whatever the server did.
            net.0.apply_loadout(l.name.clone());
            let owned = fieldable_classes(&unlocks);
            let slots = (unlocks.party_slots.max(1) as usize).min(4);
            let party: Vec<String> = l
                .classes
                .iter()
                .take(slots)
                .map(|c| {
                    if owned.iter().any(|o| o == c) {
                        c.clone()
                    } else {
                        "explorer".to_string()
                    }
                })
                .collect();
            if !party.is_empty() {
                city.yard_focus = party[0].clone();
                session.party = party;
                session.party_chosen = true;
                session.party_cursor = 0;
                city.notice = format!("Loaded \"{}\".", l.name);
            }
        }
    }
    for b in &del_q {
        // A rename edit open on the row that just went has nothing left to land on,
        // and leaving it armed would point the next Enter at a party that is gone.
        if city.loadout_rename.as_deref() == Some(b.0.as_str()) {
            city.loadout_rename = None;
            city.loadout_name.clear();
        }
        net.0.delete_loadout(b.0.clone());
        city.notice = format!("Deleted \"{}\".", b.0);
    }
    // ⚠️ **RENAME OPENS AN EDIT; IT DOES NOT SUBMIT ONE.** It used to take whatever
    // happened to be in the name field and apply it on the spot, which made the button
    // read as broken in the ordinary case: you click "rename", the field is empty, and the
    // only thing that happens is a line of text in the TOWN STATUS STRIP — which the yard's
    // own scrim is drawn over. A button whose entire response to a click is invisible is a
    // button that does not work, whatever the code did.
    //
    // So it is the same gesture the hero beside it uses: click, the field fills with the
    // name it HAS and takes the cursor, type, Enter. `loadout_name_input` commits it —
    // one place that knows whether this field is naming a new save or editing an old one,
    // because "what does Enter do here" cannot be answered twice.
    for b in &ren_q {
        city.loadout_rename = Some(b.0.clone());
        city.loadout_name = b.0.clone();
        city.notice.clear();
    }
    for _ in &save_q {
        // The typed name if there is one, else the next free "Party N" — an empty
        // field should still save something rather than refuse.
        let typed = city.loadout_name.trim().to_string();
        let name = if typed.is_empty() {
            let mut n = 1;
            while loadouts.list.iter().any(|l| l.name == format!("Party {n}")) {
                n += 1;
            }
            format!("Party {n}")
        } else {
            typed
        };
        city.loadout_name.clear();
        city.loadout_rename = None;
        net.0.save_loadout(name.clone(), session.party.clone());
        city.notice = format!("Saved as \"{name}\".");
    }
}

/// Send a hero rename **and write the local copy**, for every screen that offers one.
///
/// ⚠️ **THE LOCAL WRITE IS NOT AN OPTIMISATION; IN TOWN IT IS THE ONLY THING THAT LANDS.**
/// A rename with no run behind it is answered with an EMPTY roster — there is no party to
/// describe yet — and the names fall back to [`AccountHeroNames`] exactly then, so a
/// path that only sends the message watches the card snap straight back to the old name.
/// The Drill Yard did this and the menu's own [R] did not, which is why the same action
/// stuck in one place and did nothing in the other. One function, so a third screen that
/// offers a rename cannot get half of it.
///
/// The server applies the same trim and the same 24-character cap, so the copy written here
/// and the one stored agree. An empty name is refused rather than sent, since the server
/// rejects it and a blank card is not what the player asked for.
pub(crate) fn commit_hero_rename(
    net: &NetRes,
    hero_names: &mut AccountHeroNames,
    slot: usize,
    buffer: &str,
) {
    let name: String = buffer.trim().chars().take(24).collect();
    if name.is_empty() {
        return;
    }
    if hero_names.names.len() <= slot {
        hero_names.names.resize(slot + 1, String::new());
    }
    hero_names.names[slot] = name.clone();
    net.0.send(ClientCmd::RenameHero { slot: slot as i32, name });
}

/// Type a hero's name in the Drill Yard. Reuses the same [`HeroRename`] buffer and
/// the same `run.rename_hero` message the in-dive party screen uses, so a name set
/// here and a name set there are one thing.
pub(crate) fn yard_rename_input(
    keys: Res<ButtonInput<KeyCode>>,
    net: NonSend<NetRes>,
    city: Res<CityUi>,
    mut hero_names: ResMut<AccountHeroNames>,
    mut rename: ResMut<HeroRename>,
) {
    if !city.party_open {
        return;
    }
    let Some(slot) = rename.slot else { return };
    if keys.just_pressed(KeyCode::Escape) {
        rename.slot = None;
        rename.buffer.clear();
        return;
    }
    if keys.just_pressed(KeyCode::Enter) {
        commit_hero_rename(&net, &mut hero_names, slot, &rename.buffer);
        rename.slot = None;
        rename.buffer.clear();
        return;
    }
    if keys.just_pressed(KeyCode::Backspace) {
        rename.buffer.pop();
        return;
    }
    let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    if keys.just_pressed(KeyCode::Space) && rename.buffer.chars().count() < 24 {
        rename.buffer.push(' ');
    }
    for key in keys.get_just_pressed() {
        if let Some(c) = crate::screens::typed_char(*key, shift) {
            if rename.buffer.chars().count() < 24 {
                rename.buffer.push(c);
            }
        }
    }
}

/// The number keys that travel, one per district in order. A module const rather than a
/// local so a test can hold it against `CITY_DISTRICTS` — the column advertises these keys,
/// and a district past the end of the list would silently have none. (It already did: this
/// started as `[1]-[6]` against seven districts.)
pub(crate) const TRAVEL_KEYS: [KeyCode; 11] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
    KeyCode::Digit7,
    KeyCode::Digit8,
    KeyCode::Digit9,
    KeyCode::Digit0,
    KeyCode::Minus,
];

/// What the key that goes to district `i` has printed on it.
fn travel_key(i: usize) -> &'static str {
    ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "-"].get(i).copied().unwrap_or("")
}

/// The line at the foot of the town.
#[derive(Component)]
pub(crate) struct CityStrip;

/// A district chip in the town's travel column: click it to go there and open it.
#[derive(Component, Clone, Copy)]
pub(crate) struct TravelButton(pub usize);

/// Marker for the travel column, rebuilt each frame.
#[derive(Component)]
pub(crate) struct TravelColumn;

const MENU_WIDE: f32 = 300.0;

/// The town's one menu: what you have, a line for each district, and what needs no walk.
pub(crate) fn render_travel_column(
    mut commands: Commands,
    city: Res<CityUi>,
    session: Res<Session>,
    tutorial: Res<Tutorial>,
    inv: Res<InventoryData>,
    overlay: Res<Overlay>,
    unlocks: Res<UnlocksRes>,
    old: Query<Entity, With<TravelColumn>>,
    root_q: Query<Entity, With<CityRoot>>,
) {
    // Rebuild on change, not on frame — see `battle::render_enemy_panel`.
    if !(old.is_empty() || city.is_changed() || session.is_changed() || tutorial.is_changed() || inv.is_changed() || overlay.is_changed() || unlocks.is_changed()) {
        return;
    }
    for e in &old {
        commands.entity(e).despawn();
    }
    // The Drill Yard is modal (it swallows letters for the name fields), a dive is
    // underway, or a counter is open and holding the same left third for its own nav — and
    // `travel_keys` already stands down for all three, so the column has to as well or it
    // advertises numbers that do nothing.
    if panel_open(&city, &overlay) || session.entered {
        return;
    }
    let shown = |step: u8| tutorial.town_step == Some(step);
    let edge = |lit: bool| BorderColor::all(if lit { glass::ACTIVE_EDGE } else { Color::NONE });
    let list = |lit: bool| {
        (
            Node { flex_direction: FlexDirection::Column, border: UiRect::all(Val::Px(2.0)), ..default() },
            edge(lit),
        )
    };
    let Ok(root) = root_q.single() else { return };
    commands.entity(root).with_children(|p| {
        p.spawn((
            TravelColumn,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(12.0),
                top: Val::Px(12.0),
                width: Val::Px(MENU_WIDE),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(4.0),
                padding: UiRect::all(Val::Px(14.0)),
                ..default()
            },
            glass::Skin::Sign.node(),
        ))
        .with_children(|col| {
            col.spawn(Node {
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                padding: UiRect::axes(Val::Px(8.0), Val::Px(2.0)),
                ..default()
            })
            .with_children(|head| {
                head.spawn(glass::text("The Last City", 18.0, glass::TITLE));
                head.spawn(glass::tag()).with_children(|t| {
                    crate::icons::spawn_icon(t, None, "chits", 18.0);
                    t.spawn(glass::text(if inv.loaded { inv.chits.to_string() } else { "...".into() }, 14.0, glass::INK));
                });
            });
            col.spawn(list(shown(crate::tutorial::TRAVEL_COLUMN_STEP))).with_children(|rows| {
                for (i, d) in CITY_DISTRICTS.iter().enumerate() {
                    let here = city.near == Some(i);
                    rows.spawn((Button, TravelButton(i), glass::slim_row(here))).with_children(|b| {
                        crate::icons::spawn_icon(b, None, district_mark(d), 24.0);
                        let name = d.label.trim_start_matches("The ");
                        b.spawn(glass::text(name, 14.0, if here { glass::TITLE } else { glass::TEXT }));
                        b.spawn(Node { flex_grow: 1.0, ..default() });
                        if beaten(d, &unlocks.owned) {
                            crate::icons::spawn_icon(b, None, "ui_done", 18.0);
                            b.spawn(glass::text("beaten", 14.0, glass::GOOD));
                        } else {
                            b.spawn(glass::text(d.kind, 14.0, glass::DIM));
                        }
                        b.spawn(glass::text(travel_key(i), 14.0, glass::DIM));
                    });
                }
            });
            col.spawn(glass::divider());
            let lit = shown(crate::tutorial::TAP_ACTION_BAR_STEP);
            col.spawn(list(lit)).with_children(|foot| {
                for (act, name, key) in [
                    (CityAct::Dive, "Delve", ""),
                    (CityAct::Coop, "Co-op", "C"),
                    (CityAct::Quit, "Exit game", ""),
                ] {
                    foot.spawn((Button, CityActionButton(act), glass::slim_row(false))).with_children(|b| {
                        b.spawn(glass::text(name, 14.0, glass::TITLE));
                        b.spawn(Node { flex_grow: 1.0, ..default() });
                        b.spawn(glass::text(key, 14.0, glass::DIM));
                    });
                }
            });
        });
    });
}

/// The Sunken Garden, for an account that has finished it.
fn beaten(d: &District, owned: &[String]) -> bool {
    matches!(d.action, CityAction::Delve(meld_proto::delves::FIRST)) && meld_proto::delves::first_delve_done(owned)
}

fn district_mark(d: &District) -> &'static str {
    match d.action {
        CityAction::World => "ui_lock",
        CityAction::Vault => "ui_bag",
        CityAction::Shop => "mending_draught",
        CityAction::Craft => "hammer",
        CityAction::Vanguard => "ui_crown",
        CityAction::Hunts => "ui_skull",
        CityAction::Party => "ui_party",
        CityAction::Guild => "ui_crown",
        CityAction::Library => "ui_guide",
        CityAction::Delve(_) => "ui_stairs",
    }
}

/// The name of each district over its door. Not a menu, so it stays while you walk about.
pub(crate) fn render_district_nameplates(
    mut commands: Commands,
    city: Res<CityUi>,
    overlay: Res<Overlay>,
    windows: Query<&Window>,
    cam_q: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    root_q: Query<Entity, With<DistrictNameplateRoot>>,
    old: Query<Entity, With<DistrictNameplate>>,
    cam_moved: Query<(), (With<Camera3d>, Changed<GlobalTransform>)>,
) {
    // Rebuild on change, not on frame — see `battle::render_enemy_panel`. The plates are
    // projected, so the camera moving is a change.
    if !(old.is_empty() || city.is_changed() || overlay.is_changed() || !cam_moved.is_empty()) {
        return;
    }
    for e in &old {
        commands.entity(e).despawn();
    }
    // These are their own UI root, so Bevy would draw them through an open panel.
    if panel_open(&city, &overlay) {
        return;
    }
    let (Ok((cam, cam_tf)), Ok(root), Ok(window)) = (cam_q.single(), root_q.single(), windows.single()) else { return };
    const WIDE: f32 = 340.0;
    commands.entity(root).with_children(|p| {
        for (i, d) in CITY_DISTRICTS.iter().enumerate() {
            // The line at the foot of the screen has the one you are in.
            if city.near == Some(i) {
                continue;
            }
            let anchor = Vec3::new(d.x, ground_at(d.x, d.z) + 3.2, d.z);
            let Ok(s) = cam.world_to_viewport(cam_tf, anchor) else {
                continue; // behind the camera or otherwise unprojectable
            };
            let under_menu = s.x < MENU_WIDE + 80.0 && s.y < 460.0;
            if under_menu || s.y < 0.0 || s.x > window.width() || s.y > window.height() {
                continue;
            }
            p.spawn((
                DistrictNameplate,
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(s.x - WIDE * 0.5),
                    top: Val::Px(s.y),
                    width: Val::Px(WIDE),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    ..default()
                },
            ))
            .with_children(|lines| {
                let board = Node { padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)), ..default() };
                lines
                    .spawn((board, glass::Skin::Button.node()))
                    .with_child(glass::text(d.label, 14.0, glass::TEXT));
            });
        }
    });
}

/// Walk the avatar to a district and open it. Clicking the chip and pressing its number are
/// the same path, so they can never disagree.
/// Open (or close) whatever the district at `i` offers — the shelf, the recipe book, the
/// Wall, the board, the yard.
///
/// ONE place, because there are now two ways in: pressing [E] while standing in a district,
/// and clicking its travel chip a second time. A player who arrived by clicking a chip has
/// no reason to know about [E] at all, and the district they are standing in is the one the
/// chip already put them in.
pub(crate) fn toggle_district(
    i: usize,
    city: &mut CityUi,
    net: &NetRes,
    craft: &mut CraftData,
    pick: &mut CounterPick,
) {
    // Opening or closing ANY counter drops whatever was picked at the last one: the pick is a
    // row INDEX, and row 3 of the shelf is not row 3 of the recipe book.
    pick.clear();
    match CITY_DISTRICTS[i].action {
        // Diving and the Vault are handled by their own callers (a dive changes screen; the
        // Vault opens the shared inventory overlay).
        CityAction::World | CityAction::Vault | CityAction::Delve(_) => {}
        CityAction::Party => {
            city.party_open = true;
            city.notice.clear();
            net.0.fetch_hero_names();
            net.0.fetch_loadouts();
        }
        CityAction::Guild => {
            city.guild_open = !city.guild_open;
            city.notice.clear();
        }
        CityAction::Library => {
            city.library_open = !city.library_open;
            if city.library_open {
                city.notice.clear();
                net.0.fetch_bestiary();
            }
        }
        CityAction::Shop => {
            city.shop_open = !city.shop_open;
            if city.shop_open {
                city.notice.clear();
                net.0.fetch_shop();
                // Every half of the counter: the Apothecary's basics, the Requisition's
                // plain gear, and what the Broker pays for what you carried home.
                net.0.fetch_gear_shop();
                net.0.fetch_broker();
            }
        }
        CityAction::Craft => {
            city.craft_open = !city.craft_open;
            if city.craft_open {
                city.notice.clear();
                craft.last.clear();
                net.0.fetch_recipes();
            }
        }
        CityAction::Vanguard => {
            city.board_open = !city.board_open;
            if city.board_open {
                city.notice.clear();
                net.0.fetch_delve_boards();
            }
        }
        CityAction::Hunts => {
            city.hunts_open = !city.hunts_open;
            if city.hunts_open {
                city.notice.clear();
                net.0.fetch_hunts();
                net.0.fetch_bounties();
            }
        }
    }
}

pub(crate) fn travel_to(
    i: usize,
    city: &mut CityUi,
    tf: &mut Transform,
) {
    let Some(d) = CITY_DISTRICTS.get(i) else { return };
    // Stand just inside the district's radius, facing in — close enough that the existing
    // proximity check lights it up and [E] works exactly as if you had walked.
    tf.translation.x = d.x;
    tf.translation.z = d.z + (d.radius * 0.5);
    // Standing ON it, like every other placement in this scene — see `ground_at`. Travel is
    // the one way into a district that skips `city_move`, so it is the one that would leave
    // the hero at whatever height they teleported away from.
    tf.translation.y = ground_at(tf.translation.x, tf.translation.z);
    city.near = Some(i);
}

/// Clicks on the travel column.
pub(crate) fn travel_click(
    q: Query<&TravelButton, Added<Pressed>>,
    net: NonSend<NetRes>,
    mut city: ResMut<CityUi>,
    mut craft: ResMut<CraftData>,
    mut pick: ResMut<CounterPick>,
    unlocks: Res<crate::UnlocksRes>,
    mut player: Query<&mut Transform, With<CityPlayer>>,
) {
    let Ok(mut tf) = player.single_mut() else { return };
    for btn in &q {
        // Click a district you are ALREADY standing in and it opens — so a second click on
        // the same chip is what a double-click means, with no timer to guess at. Travel used
        // to land you inside the radius and then wait for an [E] the player had never been
        // told about; a chip that takes you to a shop and does not open it is a door you
        // have to knock on twice for no reason.
        if city.near == Some(btn.0) {
            if crate::garden_first::barred(city.near, &unlocks.owned) {
                city.garden_card = Some(crate::garden_first::Card::First);
                continue;
            }
            toggle_district(btn.0, &mut city, &net, &mut craft, &mut pick);
            continue;
        }
        travel_to(btn.0, &mut city, &mut tf);
    }
}

/// [1]-[6] travel to a district — the keyboard twin of the column.
pub(crate) fn travel_keys(
    keys: Res<ButtonInput<KeyCode>>,
    mut city: ResMut<CityUi>,
    session: Res<Session>,
    overlay: Res<Overlay>,
    mut player: Query<&mut Transform, With<CityPlayer>>,
    mut landed: Local<bool>,
) {
    if !*landed {
        if let Ok(mut tf) = player.single_mut() {
            *landed = true;
            if let Some(i) = crate::flags::city_at_flag().filter(|i| *i < CITY_DISTRICTS.len()) {
                travel_to(i, &mut city, &mut tf);
            }
        }
    }
    // While a counter is open the number keys buy things, and the yard types names.
    if panel_open(&city, &overlay) || session.entered {
        return;
    }
    let Ok(mut tf) = player.single_mut() else { return };
    for (i, k) in TRAVEL_KEYS.iter().enumerate() {
        if keys.just_pressed(*k) {
            travel_to(i, &mut city, &mut tf);
            return;
        }
    }
}

/// A counter's rows, which scroll once they outrun the window.
#[derive(Component)]
pub(crate) struct CounterList;

/// The row the keys are on.
#[derive(Component)]
pub(crate) struct CurrentRow;

/// Walking the rows with the keys brings the one they are on into view.
pub(crate) fn keep_row_in_view(
    mut list: Query<(&ComputedNode, &UiGlobalTransform, &mut ScrollPosition), With<CounterList>>,
    row: Query<(AnyOf<(&CounterRowButton, &crate::gear_card::GearRow)>, &ComputedNode, &UiGlobalTransform), With<CurrentRow>>,
    mut last: Local<Option<usize>>,
) {
    let (Ok((frame, at, mut scroll)), Ok((index, chip, chip_at))) = (list.single_mut(), row.single()) else {
        *last = None;
        return;
    };
    let index = index.0.map(|b| b.0).or(index.1.map(|r| r.at));
    if *last == index || chip.size().y <= 0.0 || frame.size().y <= 0.0 {
        return;
    }
    *last = index;
    let by = out_of_view(chip_at.translation.y - at.translation.y, chip.size().y, frame.size().y) * chip.inverse_scale_factor();
    if by != 0.0 {
        scroll.0.y = (scroll.0.y + by).max(0.0);
    }
}

/// How far a list must move for a row whose middle is `off` its own to sit wholly inside it.
fn out_of_view(off: f32, row: f32, frame: f32) -> f32 {
    let room = ((frame - row) * 0.5 - row * 0.6).max(0.0);
    off - off.clamp(-room, room)
}

/// Marker for the counter panel, rebuilt each frame.
#[derive(Component)]
pub(crate) struct CounterPanel;

/// A row chip on the counter: pressing it does whatever its key does.
#[derive(Component, Clone, Copy)]
pub(crate) struct CounterRowButton(pub usize);

/// A nav chip on the counter, by its index in [`CounterView::nav`].
///
/// It used to carry nothing — "the shop's Buy/Sell sides are the only two, and they are
/// each other's only alternative, so the chip that was pressed does not matter yet" — and
/// the handler simply flipped `shop_selling`. That was true of the shop alone: the Bounty
/// Board has a real Hunts/Bounties pair and got a dead chip out of the same code. The
/// index is resolved against the rebuilt view, so a tab's meaning comes from the tab.
#[derive(Component, Clone, Copy)]
pub(crate) struct CounterNavButton(pub usize);

/// Nudge the amount on the picked row: `-1` or `+1`.
#[derive(Component, Clone, Copy)]
pub(crate) struct CounterQtyButton(pub i32);

/// Commit the picked row — buy, sell or forge it, for the amount chosen.
#[derive(Component, Clone, Copy)]
pub(crate) struct CounterCommitButton;

/// The counter's way OUT, at the foot of its nav column.
///
/// Spawned by `counter_panel::draw` for every counter rather than by each `*_view`
/// builder, because a per-builder list is a list the next counter gets left off — which is
/// exactly how the claims screen shipped with no exit at all. A player who arrived by
/// clicking a travel chip has no reason to know that [Esc] is the way back, and travel
/// lands you INSIDE the district radius, so walking away does not close it either.
#[derive(Component, Clone, Copy)]
pub(crate) struct CounterCloseButton;

/// Whichever counter is open, built. `None` when none is.
///
/// ONE builder, asked by the panel that draws it, by the stepper that bounds the amount,
/// and by the nav handler that resolves a pressed tab — because three copies of "which
/// view is this" is three chances to answer for a counter the player is not standing at.
/// Same argument as `run_craft_action` being the single implementation behind the key and
/// the button.
#[allow(clippy::too_many_arguments)]
pub(crate) fn open_counter_view(
    city: &CityUi,
    shop: &ShopData,
    inv: &InventoryData,
    craft: &CraftData,
    board: &VanguardBoardData,
    hunts: &HuntBoardData,
    bounties: &BountyData,
    selling: &ShopSelling,
    bestiary: &BestiaryData,
) -> Option<CounterView> {
    if city.craft_open {
        Some(craft_view(craft, inv))
    } else if city.shop_open {
        Some(shop_view(shop, inv, selling.0))
    } else if city.board_open {
        Some(wall_view(board))
    } else if city.hunts_open {
        Some(if city.bounty_tab { bounty_view(bounties) } else { hunts_view(hunts) })
    } else if city.library_open {
        Some(library_view(city.library_page, bestiary))
    } else {
        None
    }
}

/// What the nav chip at `idx` would do, on whatever counter is open.
#[allow(clippy::too_many_arguments)]
fn counter_nav_action(
    city: &CityUi,
    shop: &ShopData,
    inv: &InventoryData,
    craft: &CraftData,
    board: &VanguardBoardData,
    hunts: &HuntBoardData,
    bounties: &BountyData,
    selling: &ShopSelling,
    bestiary: &BestiaryData,
    idx: usize,
) -> Option<&'static str> {
    open_counter_view(city, shop, inv, craft, board, hunts, bounties, selling, bestiary)?
        .nav
        .get(idx)
        .and_then(|t| t.action)
}

pub(crate) fn render_counter_panel(
    mut commands: Commands,
    city: Res<CityUi>,
    session: Res<Session>,
    inv: Res<InventoryData>,
    shop: Res<ShopData>,
    shop_selling: Res<ShopSelling>,
    craft: Res<CraftData>,
    board: Res<VanguardBoardData>,
    hunts: Res<HuntBoardData>,
    bounties: Res<BountyData>,
    bestiary: Res<BestiaryData>,
    mut pick: ResMut<CounterPick>,
    wa: Option<Res<WorldAssets>>,
    (old, lists, roster): (Query<Entity, With<CounterPanel>>, Query<&ScrollPosition, With<CounterList>>, Res<PartyRoster>),
    root_q: Query<Entity, With<CityRoot>>,
    mut shown: Local<Vec<String>>,
) {
    // Rebuild on change, not on frame — see `battle::render_enemy_panel`.
    if !(old.is_empty()
        || city.is_changed()
        || session.is_changed()
        || inv.is_changed()
        || shop.is_changed()
        || shop_selling.is_changed()
        || craft.is_changed()
        || board.is_changed()
        || hunts.is_changed()
        || bounties.is_changed()
        || bestiary.is_changed()
        || pick.is_changed())
    {
        return;
    }
    let mut scrolled = lists.iter().next().cloned().unwrap_or_default();
    for e in &old {
        commands.entity(e).despawn();
    }
    if session.entered || city.party_open {
        return;
    }
    let Some(view) =
        open_counter_view(&city, &shop, &inv, &craft, &board, &hunts, &bounties, &shop_selling, &bestiary)
    else {
        return;
    };
    pick.bypass_change_detection().follow(&view);
    let side = view.side();
    if *shown != side {
        scrolled = ScrollPosition::default();
        *shown = side;
    }
    let Ok(root) = root_q.single() else { return };
    commands.entity(root).with_children(|p| {
        p.spawn((CounterPanel, crate::counter_panel::stage())).with_children(|stage| {
            crate::counter_panel::draw(stage, &view, &pick, scrolled, &roster, wa.as_deref());
        });
    });
}

/// A tap on a counter row, or on a nav chip — the mouse twin of the counter's keys.
///
/// Deliberately the same dispatch the keys use rather than a second path: a row that buys
/// something different by thumb than by key is the sort of thing nobody notices until a
/// player buys the wrong gear.
#[allow(clippy::too_many_arguments)]
pub(crate) fn counter_click(
    net: NonSend<NetRes>,
    mut city: ResMut<CityUi>,
    inv: Res<InventoryData>,
    shop: Res<ShopData>,
    mut shop_selling: ResMut<ShopSelling>,
    mut craft: ResMut<CraftData>,
    mut hunts: ResMut<HuntBoardData>,
    mut board: ResMut<VanguardBoardData>,
    bounties: Res<BountyData>,
    bestiary: Res<BestiaryData>,
    // The chip queries travel as ONE param: this system is at Bevy's 16-param ceiling,
    // the same reason `city_input` above groups its boards.
    chips: (
        Query<&CounterRowButton, Added<Pressed>>,
        Query<&CounterNavButton, Added<Pressed>>,
        Query<&CounterCloseButton, Added<Pressed>>,
        Query<&CounterQtyButton, Added<Pressed>>,
        Query<&CounterCommitButton, Added<Pressed>>,
    ),
    mut pick: ResMut<CounterPick>,
    roster: Res<crate::PartyRoster>,
) {
    let (rows, navs, closes, qtys, commits) = (&chips.0, &chips.1, &chips.2, &chips.3, &chips.4);
    let (mut rows, mut navs, mut closes, mut qtys, mut commits) =
        (rows.iter(), navs.iter(), closes.iter(), qtys.iter(), commits.iter());
    if closes.next().is_some() {
        pick.clear();
        city.close_counters();
        return;
    }
    if let Some(btn) = navs.next() {
        // Resolved by NAME off the view the chip was drawn from, the way a row's action is
        // — never by "the shop is open, so flip it", which is what left the Bounty Board's
        // own pair inert.
        let action = counter_nav_action(
            &city, &shop, &inv, &craft, &board, &hunts, &bounties, &shop_selling, &bestiary, btn.0,
        );
        if let Some(action) = action {
            turn_counter(action, &net, &mut city, &mut shop_selling, &mut craft, &mut board, &mut pick);
        }
        return;
    }
    // The detail side also shows the row the keys are on, so its buttons act on that one.
    if !chips.3.is_empty() || !chips.4.is_empty() {
        if let Some(v) = open_counter_view(&city, &shop, &inv, &craft, &board, &hunts, &bounties, &shop_selling, &bestiary) {
            hold_what_is_shown(&mut pick, &v);
        }
    }
    if let Some(btn) = qtys.next() {
        let max = counter_pick_max(&city, &shop, &inv, &craft, &shop_selling, &pick);
        pick.nudge(btn.0, max);
        return;
    }
    if commits.next().is_some() {
        commit_counter_pick(
            &net,
            &mut city,
            &shop,
            &inv,
            &mut craft,
            &hunts,
            &bounties,
            &shop_selling,
            &mut pick,
            &roster,
        );
        return;
    }
    if let Some(btn) = rows.next() {
        // A SWITCH is the exception: the anvil's slot, its quench and which piece is on the
        // bench cost nothing and are undone by another press, so confirming one would be two
        // clicks for no decision.
        if city.craft_open {
            let flip = craft_view(&craft, &inv)
                .rows
                .get(btn.0)
                .filter(|r| r.instant)
                .and_then(|r| r.action);
            if let Some(action) = flip {
                run_craft_action(&net, &mut craft, &inv, action);
                pick.pick(btn.0);
                return;
            }
        }
        // A row PICKS. Every counter used to act on the press — buying, selling and forging
        // all fired on the tap — so nothing could tell you what a thing did before you owned
        // it, and a mis-tap spent chits or materials with no way back. The detail column
        // holds the second step.
        pick.pick(btn.0);
        remember_row(btn.0, &city, &mut craft, &mut hunts);
    }
}

/// Each counter opens on the row it was last left on.
fn remember_row(row: usize, city: &CityUi, craft: &mut CraftData, hunts: &mut HuntBoardData) {
    if city.craft_open && craft.side == ForgeSide::Recipes && row < craft.recipes.len() {
        craft.cursor = row;
    }
    if city.hunts_open && !city.bounty_tab && row < hunts.hunts.len() {
        hunts.cursor = row;
    }
}

/// Make the row on show the one picked, so a button or a key acts on what is being looked at.
fn hold_what_is_shown(pick: &mut CounterPick, view: &CounterView) {
    pick.follow(view);
    if pick.row.is_none() {
        if let Some(i) = crate::counter_panel::focus(view, pick) {
            pick.pick(i);
            pick.follow(view);
        }
    }
}

/// Turn the counter to another of its sides. The two hold different things on the same rows,
/// and what was said about one is not news on the other.
fn turn_counter(
    action: &str,
    net: &NetRes,
    city: &mut CityUi,
    selling: &mut ShopSelling,
    craft: &mut CraftData,
    board: &mut VanguardBoardData,
    pick: &mut CounterPick,
) {
    match action {
        "buy" => selling.0 = ShopSide::Buy,
        "sell" => selling.0 = ShopSide::SellMaterials,
        "sell_gear" => selling.0 = ShopSide::SellGear,
        "workshop" => craft.side = ForgeSide::Recipes,
        "anvil" => craft.side = ForgeSide::Gear,
        "repair_tab" => craft.side = ForgeSide::Repair,
        "break_down" => craft.side = ForgeSide::BreakDown,
        "hunts" => city.bounty_tab = false,
        "bounties" => {
            city.bounty_tab = true;
            net.0.fetch_bounties();
        }
        GUILD_TAB => board.guilds = true,
        page if PAGES.iter().any(|(_, act)| *act == page) => {
            city.library_page = PAGES.iter().position(|(_, act)| *act == page).unwrap_or(0);
        }
        tab => match DELVE_TABS.iter().position(|t| *t == tab) {
            Some(i) => {
                board.tab = i;
                board.guilds = false;
            }
            None => return,
        },
    }
    pick.clear();
    city.notice.clear();
    craft.last.clear();
}

/// Where an arrow goes from the row at `from`, on the shelf as it is laid out: along the line,
/// or to the nearest on the next line that way.
pub(crate) fn step_row(rows: &[(usize, Vec2)], from: usize, by: IVec2) -> usize {
    const SAME_LINE: f32 = 6.0;
    let Some(&(_, here)) = rows.iter().find(|(i, _)| *i == from) else { return from };
    if by.x != 0 {
        let next = from.saturating_add_signed(by.x as isize);
        return if rows.iter().any(|(i, _)| *i == next) { next } else { from };
    }
    let down = |p: Vec2| (p.y - here.y) * by.y as f32;
    let line = rows.iter().map(|(_, p)| down(*p)).filter(|d| *d > SAME_LINE).fold(f32::MAX, f32::min);
    rows.iter()
        .filter(|(_, p)| (down(*p) - line).abs() <= SAME_LINE)
        .min_by(|(_, a), (_, b)| (a.x - here.x).abs().total_cmp(&(b.x - here.x).abs()))
        .map_or(from, |(i, _)| *i)
}

/// The arrow pressed this frame, as a step across and down.
pub(crate) fn arrow(keys: &ButtonInput<KeyCode>) -> Option<IVec2> {
    [
        (KeyCode::ArrowLeft, IVec2::NEG_X),
        (KeyCode::ArrowRight, IVec2::X),
        (KeyCode::ArrowUp, IVec2::NEG_Y),
        (KeyCode::ArrowDown, IVec2::Y),
    ]
    .into_iter()
    .find_map(|(key, by)| keys.just_pressed(key).then_some(by))
}

const DIGITS: [KeyCode; 9] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
    KeyCode::Digit7,
    KeyCode::Digit8,
    KeyCode::Digit9,
];

/// The keys at any counter: the arrows walk the shelf, a number picks its row, `-` and `+`
/// change the amount, [Tab] and [B] turn it to its next side, and Enter is the button.
#[allow(clippy::too_many_arguments)]
pub(crate) fn counter_keys(
    keys: Res<ButtonInput<KeyCode>>,
    net: NonSend<NetRes>,
    mut city: ResMut<CityUi>,
    (inv, shop, bounties, bestiary, roster): (
        Res<InventoryData>,
        Res<ShopData>,
        Res<BountyData>,
        Res<BestiaryData>,
        Res<crate::PartyRoster>,
    ),
    mut selling: ResMut<ShopSelling>,
    mut craft: ResMut<CraftData>,
    mut hunts: ResMut<HuntBoardData>,
    mut board: ResMut<VanguardBoardData>,
    mut pick: ResMut<CounterPick>,
    (overlay, session, tutorial): (Res<Overlay>, Res<Session>, Res<Tutorial>),
    rows: Query<(&CounterRowButton, &UiGlobalTransform)>,
) {
    if keys.get_just_pressed().next().is_none()
        || overlay.kind.is_some()
        || session.entered
        || tutorial.town_step.is_some()
    {
        return;
    }
    let Some(view) = open_counter_view(&city, &shop, &inv, &craft, &board, &hunts, &bounties, &selling, &bestiary) else { return };
    if keys.just_pressed(KeyCode::Tab) || keys.just_pressed(KeyCode::KeyB) {
        let tabs: Vec<&CounterTab> = view.nav.iter().filter(|t| t.action.is_some()).collect();
        let on = tabs.iter().position(|t| t.on).unwrap_or(0);
        if let Some(action) = tabs.get((on + 1) % tabs.len().max(1)).and_then(|t| t.action) {
            turn_counter(action, &net, &mut city, &mut selling, &mut craft, &mut board, &mut pick);
        }
        return;
    }
    let digit = DIGITS.iter().position(|k| keys.just_pressed(*k)).map(|i| (i + 1).to_string());
    let to = match (digit, arrow(&keys)) {
        (Some(d), _) => view.rows.iter().position(|r| r.key == d),
        (None, Some(by)) => {
            let at: Vec<(usize, Vec2)> = rows.iter().map(|(b, t)| (b.0, t.translation)).collect();
            match crate::counter_panel::focus(&view, &pick) {
                Some(from) => Some(step_row(&at, from, by)),
                None => (!view.rows.is_empty()).then_some(0),
            }
        }
        _ => None,
    };
    if let Some(row) = to {
        if pick.row != Some(row) {
            pick.pick(row);
        }
        remember_row(row, &city, &mut craft, &mut hunts);
        return;
    }
    if city.craft_open && matches!(craft.side, ForgeSide::Gear | ForgeSide::Repair) {
        let named = [
            (KeyCode::KeyS, "slot"),
            (KeyCode::KeyW, "wearer"),
            (KeyCode::KeyC, "quench"),
            (KeyCode::KeyF, "make"),
            (KeyCode::KeyH, if craft.side == ForgeSide::Repair { "hired" } else { "forge" }),
            (KeyCode::KeyR, "reroll"),
            (KeyCode::KeyP, "repair"),
            (KeyCode::KeyA, "repair_worn"),
        ];
        if let Some((_, action)) = named.into_iter().find(|(k, _)| keys.just_pressed(*k)) {
            if view.rows.iter().any(|r| r.enabled && r.action == Some(action)) {
                run_craft_action(&net, &mut craft, &inv, action);
            }
            return;
        }
    }
    let by = i32::from(keys.just_pressed(KeyCode::Equal) || keys.just_pressed(KeyCode::NumpadAdd))
        - i32::from(keys.just_pressed(KeyCode::Minus) || keys.just_pressed(KeyCode::NumpadSubtract));
    if by == 0 && !keys.just_pressed(KeyCode::Enter) {
        return;
    }
    hold_what_is_shown(&mut pick, &view);
    let Some(row) = pick.row.and_then(|i| view.rows.get(i)) else { return };
    if by != 0 {
        pick.nudge(by, row.max_qty);
    } else if let Some(action) = row.action.filter(|_| row.instant) {
        run_craft_action(&net, &mut craft, &inv, action);
    } else if row.enabled && !row.verb.is_empty() {
        commit_counter_pick(
            &net, &mut city, &shop, &inv, &mut craft, &hunts, &bounties, &selling, &mut pick, &roster,
        );
    }
}

/// The most of the picked row that can be had right now — asked of the view, so the stepper
/// and the rows can never disagree about the ceiling.
fn counter_pick_max(
    city: &CityUi,
    shop: &ShopData,
    inv: &InventoryData,
    craft: &CraftData,
    selling: &ShopSelling,
    pick: &CounterPick,
) -> i32 {
    // Only two counters SELL anything by the handful. The Wall and the board hand out
    // one thing per row and never call `CounterRow::priced`, so building their views to
    // ask for a ceiling would mean plumbing two more resources through `city_input` for an
    // answer that is always 1. `only_a_priced_counter_has_an_amount_to_step` holds that,
    // so the day a board row becomes countable this stops being true loudly.
    let view = if city.craft_open {
        craft_view(craft, inv)
    } else if city.shop_open {
        shop_view(shop, inv, selling.0)
    } else {
        return 1;
    };
    pick.row.and_then(|i| view.rows.get(i)).map_or(1, |r| r.max_qty)
}

/// The piece of gear on this row of the shelf, which starts after however many supplies there
/// are rather than after a fixed four.
fn gear_on_row(shop: &ShopData, row: usize) -> Option<&meld_client::net::GearShopLine> {
    shop.gear.get(row.checked_sub(shop.items.len().min(ITEM_ROWS))?)
}

/// Do the thing the picked row says, for the amount chosen. The mouse and the keys both come
/// here, and the pick stays, so what was just bought is still the thing being looked at.
#[allow(clippy::too_many_arguments)]
fn commit_counter_pick(
    net: &NetRes,
    city: &mut CityUi,
    shop: &ShopData,
    inv: &InventoryData,
    craft: &mut CraftData,
    hunts: &HuntBoardData,
    bounties: &BountyData,
    selling: &ShopSelling,
    pick: &mut CounterPick,
    roster: &crate::PartyRoster,
) {
    let Some(idx) = pick.row else { return };
    let qty = std::mem::replace(&mut pick.qty, 1).max(1);
    if city.craft_open {
        if let Some(r) = craft.recipes.get(idx).filter(|_| craft.side == ForgeSide::Recipes) {
            if r.craftable {
                net.0.craft(r.recipe.clone());
                craft.last = format!("working {}...", r.name);
            }
            return;
        }
        if craft.side == ForgeSide::BreakDown {
            if let Some(gear_id) = craft_view(craft, inv).rows.get(idx).and_then(|r| r.thing.clone()) {
                net.0.break_down_gear(gear_id);
            }
            return;
        }
        if craft.side == ForgeSide::Repair {
            let row = craft_view(craft, inv).rows.into_iter().nth(idx).unwrap_or_default();
            if row.action == Some("repair_worn") {
                run_craft_action(net, craft, inv, "repair_worn");
                return;
            }
            let picked = row.thing;
            if let Some(g) = inv.gear.iter().find(|g| Some(&g.gear_id) == picked.as_ref()) {
                mend(net, craft, inv, g);
            }
            return;
        }
        // Each row of the anvil and the bench NAMES what it does: a tier that hides a service
        // must not shift what a click on the row above it means.
        let action = craft_view(craft, inv).rows.get(idx).and_then(|r| r.action);
        if let Some(action) = action {
            run_craft_action(net, craft, inv, action);
        }
        return;
    }
    if city.hunts_open {
        if city.bounty_tab {
            claim_bounty_row(net, city, bounties, idx);
        } else {
            claim_hunt_row(net, city, hunts, idx);
        }
        return;
    }
    if city.shop_open {
        if selling.0 == ShopSide::SellGear {
            let rows = shop_view(shop, inv, selling.0).rows;
            if let Some((row, gear_id)) = rows.get(idx).and_then(|r| Some((r, r.thing.clone()?))) {
                net.0.sell_gear(gear_id);
                city.notice = format!("Sold {} for {} chits", row.name, row.unit_price);
            }
        } else if selling.0 == ShopSide::SellMaterials {
            if let Some((kind, price)) = sellable(shop, inv).get(idx) {
                net.0.sell_material(kind.clone(), qty);
                city.notice = format!("Sold {qty} {} for {} chits", crate::icons::display_name(kind), price * i64::from(qty));
            }
        } else if let Some(line) = shop.items.iter().take(ITEM_ROWS).nth(idx) {
            net.0.buy_item(line.item_kind.clone(), qty);
            city.notice = format!("Bought {qty} {}", line.name);
        } else if let Some(g) = gear_on_row(shop, idx) {
            // ONE STEP: if a hero of that class is on the roster, the piece goes straight
            // onto them. The server does the equipping and re-checks every rule, so a
            // refusal there simply leaves the piece in the Vault rather than lying here.
            let wearer = roster
                .heroes
                .iter()
                .position(|h| h.class_key == g.class_key);
            net.0.buy_gear(g.slot.clone(), g.class_key.clone(), wearer);
            city.notice = match wearer {
                Some(i) => format!("Bought {}. {} is wearing it.", g.name, roster.heroes[i].name),
                None => format!("Bought {}. It waits in the Vault.", g.name),
            };
        }
    }
}
