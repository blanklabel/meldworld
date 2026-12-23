//! The Last City — the persistent hub city: walkable HD-2D plaza, districts, HUD.
//! Extracted from `main.rs` during the module reorg.


use bevy::ui_widgets::Button;
use bevy::picking::hover::Hovered;
use bevy::ui::Pressed;
use meld_client::glass;
use bevy::gltf::GltfAssetLabel;

use meld_client::hd2d::{self, CharSprite};
use meld_client::net::ClientCmd;

use super::*;

// ----------------------------------------------------------------- city ----
// The Last City — the persistent hub city: a walkable HD-2D plaza (CANON D16). You walk
// your avatar between districts built from Kenney CC0 kits (fantasy-town / graveyard
// / pirate — see assets/ATTRIBUTIONS.md) and interact with the one you're standing
// in. M0 wires The Threshold (dive) + The Vault-Deep (live `GET /v1/vault`); the
// rest are placed but not yet functional. This closes the extract-or-die loop —
// you always come home here. See docs/proposals/last-city.md.

/// What interacting with a district does.
#[derive(Clone, Copy)]
pub(crate) enum CityAction {
    /// The Threshold: world mode's way out, shown and locked until it ships (DG-16).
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
}

/// A city action reachable by an on-screen (touch) button — always available, so a
/// player can dive / open the Vault / go co-op with a tap instead of walking to the
/// matching district and pressing a key. The keyboard paths (`city_input`) still work.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum CityAct {
    Dive,
    Vault,
    Coop,
    /// The Drill Yard: open party management.
    Party,
    /// What each hero wears.
    Gear,
    /// Close the game window outright — the only place that quit lives besides
    /// the Ended screen's Esc, since the hub has no "walk to the exit" district.
    Quit,
}

/// Marks a tappable on-screen city action button.
#[derive(Component)]
pub(crate) struct CityActionButton(pub(crate) CityAct);

/// The tap-action bar's own container — carries an invisible border by default,
/// brightened by `highlight_tap_action_bar` while the town tour is pointing at
/// it (`tutorial::TAP_ACTION_BAR_STEP`), so the highlight always bounds
/// exactly the real, currently-rendered bar rather than a guessed box.
#[derive(Component)]
pub(crate) struct TapActionBar;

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
    label: &'static str,
    /// What you actually do here, in plain words. The names are the city's fiction
    /// (CANON §G) and a fiction does not tell a new player where to sell a rock, so the
    /// two always travel together: the nav chip, the walk-up prompt and the counter's
    /// own header all carry this.
    purpose: &'static str,
    x: f32,
    z: f32,
    /// Radius the avatar must be within to interact.
    radius: f32,
    action: CityAction,
}

/// Where the bridge out of town is fenced off while world mode is locked: the first ground
/// that is bridge and nothing else.
const WORLD_GATE_Z: f32 = -(meld_proto::coast::CITY_TIP_REACH + 1.0);

/// The city's interactable districts (positions are plaza-local world x/z; the
/// avatar spawns near +z/south and the camera looks north/-z).
pub(crate) const CITY_DISTRICTS: &[District] = &[
    District {
        label: "The Threshold",
        purpose: "world mode: not open yet",
        x: 0.0,
        z: WORLD_GATE_Z + 3.0,
        radius: 5.5,
        action: CityAction::World,
    },
    District {
        label: "The Vault-Deep",
        purpose: "your storage: chits, materials, gear",
        x: -13.0,
        z: -5.0,
        radius: 5.0,
        action: CityAction::Vault,
    },
    District {
        label: "The Market Tiers",
        purpose: "buy supplies, sell what you hauled home",
        x: 13.0,
        z: 0.0,
        radius: 6.0,
        action: CityAction::Shop,
    },
    District {
        label: "The Forge & Alembic",
        purpose: "craft, repair and re-roll gear",
        x: -10.0,
        z: 9.0,
        radius: 5.0,
        action: CityAction::Craft,
    },
    District {
        label: "The Bounty Board",
        purpose: "hunts: what to go and do, and what it pays",
        x: 8.0,
        z: -12.0,
        radius: 4.5,
        action: CityAction::Hunts,
    },
    District {
        label: "The Drill Yard",
        purpose: "pick the party you take down",
        x: 15.0,
        z: -13.0,
        radius: 5.0,
        action: CityAction::Party,
    },
    District {
        label: "The Vanguard Wall",
        purpose: "this season's rankings",
        x: -15.0,
        z: -14.0,
        radius: 5.0,
        action: CityAction::Vanguard,
    },
    District {
        label: "The Underfold",
        purpose: "ten floors, deeper and harder",
        x: -16.0,
        z: 3.0,
        radius: 4.5,
        action: CityAction::Delve(meld_proto::delves::DEEP),
    },
    District {
        label: "The Sunken Garden",
        purpose: "the first delve: earn your party here",
        x: 15.0,
        z: 11.0,
        radius: 4.5,
        action: CityAction::Delve(meld_proto::delves::FIRST),
    },
];

/// Static city props: `(model path under assets/models, x, z, yaw°, scale)`. The
/// GLBs are Kenney CC0 kits; scales are eyeballed to a ~1-unit grid.
pub(crate) const CITY_PROPS: &[(&str, f32, f32, f32, f32)] = &[
    // The Threshold — a great archway on the bridge to the world, barred from side to side.
    // Each half of it stands off to one side of where it is put, hence the two depths.
    ("fantasy-town/wall-arch-top", 2.5, WORLD_GATE_Z + 2.25, 90.0, 5.0),
    ("fantasy-town/wall-arch-top", -2.5, WORLD_GATE_Z - 2.25, 270.0, 5.0),
    ("graveyard/iron-fence", -9.1, WORLD_GATE_Z, 0.0, 2.6),
    ("graveyard/iron-fence", -6.5, WORLD_GATE_Z, 0.0, 2.6),
    ("graveyard/iron-fence", -3.9, WORLD_GATE_Z, 0.0, 2.6),
    ("graveyard/iron-fence", -1.3, WORLD_GATE_Z, 0.0, 2.6),
    ("graveyard/iron-fence", 1.3, WORLD_GATE_Z, 0.0, 2.6),
    ("graveyard/iron-fence", 3.9, WORLD_GATE_Z, 0.0, 2.6),
    ("graveyard/iron-fence", 6.5, WORLD_GATE_Z, 0.0, 2.6),
    ("graveyard/iron-fence", 9.1, WORLD_GATE_Z, 0.0, 2.6),
    // The Vault-Deep — a large crypt strongroom + a hoard chest (west).
    ("graveyard/crypt-large", -13.0, -5.0, 90.0, 2.6),
    ("graveyard/crypt-large-roof", -13.0, -5.0, 90.0, 2.6),
    ("pirate/chest", -13.0, -1.0, 0.0, 1.4),
    // The Market Tiers — a row of stalls + a cart (east).
    ("fantasy-town/stall-red", 13.0, -2.0, 180.0, 1.7),
    ("fantasy-town/stall-green", 13.0, 1.5, 180.0, 1.7),
    ("fantasy-town/stall", 15.5, -0.2, 180.0, 1.7),
    ("fantasy-town/cart", 10.5, 2.0, 90.0, 1.5),
    // The Forge & Alembic — a crypt workshop + a fire-basket (southwest).
    ("graveyard/crypt-b", -10.0, 10.0, 0.0, 2.4),
    ("graveyard/fire-basket", -10.0, 7.0, 0.0, 1.6),
    ("pirate/barrel", -8.0, 8.5, 0.0, 1.2),
    // The Bounty Board — a small crypt + a banner (northeast).
    ("graveyard/crypt-a", 8.0, -13.0, 180.0, 2.2),
    ("fantasy-town/banner-red", 8.0, -10.0, 0.0, 1.8),
    // The Drill Yard — blades + crates behind a fence (far east-north).
    ("fantasy-town/blade", 15.0, -12.0, 0.0, 1.4),
    ("pirate/crate", 16.5, -14.0, 0.0, 1.2),
    ("graveyard/iron-fence", 13.0, -13.0, 90.0, 1.5),
    // The Underfold — a crypt mouth with a fire at its door (west).
    ("graveyard/crypt-small", -16.0, 3.0, 90.0, 2.4),
    ("graveyard/crypt-small-roof", -16.0, 3.0, 90.0, 2.4),
    ("graveyard/fire-basket", -13.0, 5.5, 0.0, 1.4),
    ("fantasy-town/hedge-large-gate", 15.0, 12.5, 0.0, 1.6),
    ("fantasy-town/stairs-stone", 15.0, 10.5, 180.0, 1.4),
    ("fantasy-town/hedge-large", 12.4, 12.5, 0.0, 1.6),
    ("fantasy-town/hedge-large", 17.6, 12.5, 0.0, 1.6),
    ("fantasy-town/tree-high-round", 18.5, 14.0, 0.0, 1.5),
    ("fantasy-town/tree", 11.8, 14.2, 0.0, 1.4),
    // The Vanguard Wall — carved gravestones + candles (northwest).
    ("graveyard/gravestone-cross-large", -15.0, -14.0, 180.0, 2.0),
    ("graveyard/gravestone-wide", -16.8, -13.0, 180.0, 1.6),
    ("graveyard/gravestone-round", -13.3, -15.0, 180.0, 1.6),
    ("graveyard/candle-multiple", -15.0, -12.0, 0.0, 1.6),
    // The Commons — central fountain ringed by lanterns.
    ("fantasy-town/fountain-round", 0.0, 0.0, 0.0, 2.2),
    ("fantasy-town/lantern", 4.5, 3.5, 0.0, 1.6),
    ("fantasy-town/lantern", -4.5, 3.5, 0.0, 1.6),
    ("fantasy-town/lantern", 4.5, -3.5, 0.0, 1.6),
    ("fantasy-town/lantern", -4.5, -3.5, 0.0, 1.6),
    // Salvage the last city is welded from — a beached wreck + a dock (far corner).
    ("pirate/ship-wreck", 21.0, -19.0, 210.0, 2.2),
    ("pirate/structure-platform-dock", 19.0, -10.0, 0.0, 1.6),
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

/// How far out from the plaza the town is PAVED, and how far inside the beach ramp the
/// paving stops. `CITY_TIP_REACH` is 34 and `BEACH_BLEND` 14, so a dry margin of 9 keeps
/// every tile on ground that is flat to within a hand's width — a flat quad laid across
/// the ramp itself would stair-step down the strand.
/// The fountain's basin, as a wall. `fantasy-town/fountain-round` at scale 2.2 is about
/// this wide, and it stands at the origin — the one prop in the plaza every walk crosses.
const FOUNTAIN_RADIUS: f32 = 2.7;

const PAVED_REACH: f32 = 24.0;
const PAVED_DRY_MARGIN: f32 = 9.0;

/// `(x, z, half-width)` of each garden left unpaved. South of the plaza, clear of every
/// district anchor and of where the avatar arrives.
const CITY_GARDENS: &[(f32, f32, f32)] = &[(-5.5, 16.5, 4.0), (7.5, 13.0, 3.5)];

/// How far from home a stroller ranges, and how fast. Small on purpose: these people are
/// meant to read as living in the plaza, not crossing it — and a tight radius is also what
/// keeps them clear of the fountain and the counters without pathfinding around either.
const STROLL_RADIUS: f32 = 3.2;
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
pub(crate) fn stroll_city_folk(time: Res<Time>, mut q: Query<(&mut Transform, &mut Strolling)>) {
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
    ("npc_master_smith", 11.5, -8.0, 200.0, false),
    ("npc_alembic_keeper", 13.5, -6.0, 210.0, false),
    ("npc_broker", -11.0, -7.5, 150.0, false),
    ("npc_apothecary_keeper", -12.5, -5.5, 160.0, false),
    ("npc_vault_clerk", -8.0, 11.0, 180.0, false),
    ("npc_quartermaster", 8.5, 10.5, 190.0, false),
    ("npc_bounty_clerk", 0.5, -13.0, 0.0, false),
    ("npc_innkeeper", -5.0, -9.5, 20.0, false),
    // The Wall is guarded; the plaza is lived in.
    ("npc_soldier_spear", 3.2, 13.5, 0.0, false),
    ("npc_phoenix_guard_sentry", -3.4, 13.5, 0.0, false),
    ("npc_soldier_sword", 6.5, 6.5, 225.0, true),
    ("npc_townsfolk_human", 2.5, 4.0, 180.0, true),
    ("npc_townsfolk_halfling", -3.0, -1.0, 150.0, true),
    ("npc_townsfolk_dwarf", 6.0, 2.0, 200.0, true),
    ("npc_townsfolk_elf", -6.5, 3.5, 120.0, true),
    ("npc_townsfolk_harefolk", 4.0, -4.5, 300.0, true),
    ("npc_townsfolk_gnome", -1.5, 6.5, 170.0, true),
    ("npc_child", 1.2, 5.2, 200.0, true),
    ("npc_beggar", -7.5, -2.0, 90.0, true),
    ("npc_cartographer", 7.5, -2.5, 250.0, true),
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
    mut heat: ResMut<crate::overworld::HeatUi>,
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
    // `MELD_YARD` opens the party screen on arrival, and `MELD_YARD_PICK=<slot>` opens that
    // hero's class picker with it — the picker is a click deep, and a capture is one frame.
    //
    // It also stands the ACCOUNT up to four slots and the full roster, client-side, the way
    // `MELD_HEAT` seeds a heat and `MELD_TALLY` seeds a haul: an in-memory account is always
    // a brand-new one, so the only frame this screen could otherwise produce is one hero and
    // one class — which is the size at which nothing about the layout can be judged. The
    // server is untouched and clamps the party at dive time as it always did.
    if crate::flags::yard_preview_flag() {
        city.party_open = true;
        city.yard_picker = crate::flags::yard_pick_preview_flag();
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
        // A plausible heat, laid out the way the server would for a mid-tier piece:
        // three blows, bands in different places, so the bar can be read at a glance.
        *heat = crate::overworld::HeatUi {
            job_id: Some("preview".into()),
            service: "reroll".into(),
            strikes: 3,
            sweep_ms: 1600,
            bands: vec![(0.18, 0.40), (0.55, 0.72), (0.30, 0.48)],
            struck: 0,
            opened_at: 0.0,
        };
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

    let amber = Color::srgb(0.96, 0.78, 0.45);
    let teal = Color::srgb(0.55, 0.85, 0.9);

    commands
        .spawn((
            CityRoot,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::SpaceBetween,
                padding: UiRect::all(Val::Px(18.0)),
                ..default()
            },
        ))
        .with_children(|p| {
            p.spawn(glass::hud(Val::Auto))
            .with_children(|t| {
                t.spawn((
                    Text::new("THE LAST CITY"),
                    TextFont { font_size: FontSize::Px(34.0), ..default() },
                    TextColor(amber),
                ));
                t.spawn((
                    CityVaultText,
                    Text::new("The Vault-Deep is being tallied..."),
                    TextFont { font_size: FontSize::Px(16.0), ..default() },
                    TextColor(teal),
                ));
            });
            // The status line doubles as the Apothecary's shelf and the Vanguard
            // board, so it is a menu: it gets the shared glass rather than bare
            // text washing out against the plaza.
            p.spawn(glass::hud(Val::Auto)).with_children(|panel| {
                panel.spawn((
                    CityStatusText,
                    Text::new(""),
                    TextFont { font_size: FontSize::Px(18.0), ..default() },
                    TextColor(glass::TITLE),
                ));
                // The anvil's heat is struck here too, so the bar lives in the same
                // panel the bench reads out of.
                crate::overworld::spawn_heat_bar(panel);
            });
            // Always-available tap actions (bottom-right). Mirror the keyboard: Dive
            // (Enter), Vault (V), Co-op (C) — so the hub is fully click/tap driven
            // without having to walk to each district first.
            p.spawn((
                TapActionBar,
                Node {
                    border_radius: BorderRadius::all(Val::Px(10.0)),
                    position_type: PositionType::Absolute,
                    right: Val::Px(16.0),
                    bottom: Val::Px(16.0),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(8.0),
                    align_items: AlignItems::FlexEnd,
                    padding: UiRect::all(Val::Px(6.0)),
                    border: UiRect::all(Val::Px(2.0)),
                    ..default()
                },
                // Invisible until the tour highlights it (see `TapActionBar`).
                BorderColor::all(Color::NONE),
            ))
            .with_children(|bar| {
                for (act, label) in [
                    (CityAct::Party, "Party"),
                    (CityAct::Gear, "Gear"),
                    (CityAct::Dive, "Delve"),
                    (CityAct::Vault, "Vault"),
                    (CityAct::Coop, "Co-op"),
                    (CityAct::Quit, "Exit Game"),
                ] {
                    city_button(bar, act, label);
                }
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
        });
}

/// Spawn one always-available city action button into the tap bar.
fn city_button(parent: &mut ChildSpawnerCommands, act: CityAct, label: &str) {
    parent
        .spawn((
            Button,
            CityActionButton(act),
            Node {
                border_radius: BorderRadius::all(Val::Px(8.0)),
                width: Val::Px(150.0),
                padding: UiRect::axes(Val::Px(14.0), Val::Px(11.0)),
                justify_content: JustifyContent::Center,
                border: UiRect::all(Val::Px(1.5)),
                ..default()
            },
            BorderColor::all(glass::EDGE),
            BackgroundColor(glass::ACTIVE),
        ))
        .with_children(|b| {
            b.spawn((
                Text::new(label.to_string()),
                TextFont { font_size: FontSize::Px(16.0), ..default() },
                TextColor(Color::srgb(0.98, 0.9, 0.68)),
            ));
        });
}

/// Brightens the tap-action bar's own border while the town tour is pointing at
/// it, and clears it otherwise — mutated in place every frame (like
/// `battle::style_command_menu`) rather than despawned/respawned, since the bar
/// itself is spawned once in `city_hud`, not rebuilt per frame.
pub(crate) fn highlight_tap_action_bar(
    tutorial: Res<Tutorial>,
    mut bar: Query<&mut BorderColor, With<TapActionBar>>,
) {
    let Ok(mut border) = bar.single_mut() else { return };
    *border = BorderColor::all(
        if tutorial.town_step == Some(crate::tutorial::TAP_ACTION_BAR_STEP) {
            glass::ACTIVE_EDGE
        } else {
            Color::NONE
        },
    );
}

/// Handle taps on the city action buttons — the same effects as the `city_input`
/// keyboard shortcuts, so touch and keyboard stay interchangeable.
#[allow(clippy::too_many_arguments)]
pub(crate) fn city_action_buttons(
    q: Query<&CityActionButton, Added<Pressed>>,
    net: NonSend<NetRes>,
    mut session: ResMut<Session>,
    mut city: ResMut<CityUi>,
    mut overlay: ResMut<Overlay>,
    mut tab: ResMut<OverlayTab>,
    mut inv: ResMut<InventoryData>,
    mut next: ResMut<NextState<Screen>>,
    mut exit: MessageWriter<AppExit>,
    unlocks: Res<crate::UnlocksRes>,
) {
    for btn in &q {
        match btn.0 {
            CityAct::Dive => {
                if !session.entered {
                    session.entered = true;
                    session.coop = false;
                    // The world is built between here and `run.started`; cover the wait with
                    // a screen that says so. See `screens::descending_ui`.
                    next.set(Screen::Descending);
                    net.0.send(ClientCmd::EnterMaze {
                        party: session.party.clone(),
                        tutorial: false,
                        hub: session.hub.clone(),
                        dungeon_mode: true,
                        delve: Some(delve_to_take(None, &unlocks.owned).to_string()),
                    });
                }
            }
            CityAct::Party => {
                city.party_open = !city.party_open;
                if city.party_open {
                    city.notice.clear();
                    net.0.fetch_hero_names();
                    net.0.fetch_loadouts();
                }
            }
            CityAct::Gear => {}
            CityAct::Vault => {
                if overlay.kind == Some(OverlayKind::Inventory) {
                    overlay.kind = None;
                } else {
                    overlay.kind = Some(OverlayKind::Inventory);
                    net.0.fetch_bounties();
                    *tab = OverlayTab::Items;
                    inv.loaded = false;
                    net.0.fetch_inventory();
                    net.0.fetch_hero_names();
                }
            }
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

/// The Gear button, [G], and the gear button under a hero at the Drill Yard.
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
    let free = !city.party_open && tutorial.town_step.is_none() && predive.stage.is_none();
    let pressed = bar.iter().any(|b| b.0 == CityAct::Gear)
        || (free && overlay.kind.is_none() && keys.just_pressed(KeyCode::KeyG))
        || (!std::mem::replace(&mut *staged, true) && crate::flags::menu_flag().is_some());
    let Some(member) = yard.iter().next().map(|b| b.0).or(pressed.then_some(0)) else { return };
    city.party_open = false;
    city.yard_picker = None;
    crate::menu::open_gear(member, &mut overlay, &mut menu, &mut picker, &mut sel);
    inv.loaded = false;
    net.0.fetch_inventory();
}

/// Spawn the walkable 3D city: a plaza floor, the Kenney-kit buildings/props from
/// [`CITY_PROPS`], and the player avatar (reusing the overworld HD-2D avatar).
#[allow(clippy::too_many_arguments)]
/// A flat road quad (XZ plane, centred at origin) of `len`×`width`, UV-tiled so the
/// cobblestone texture repeats (~2.5 world units per tile) instead of stretching.
fn road_mesh(len: f32, width: f32) -> Mesh {
    use bevy::mesh::{Indices, PrimitiveTopology};
    use bevy::asset::RenderAssetUsages;
    let (hl, hw) = (len * 0.5, width * 0.5);
    let tile = 2.5;
    let (u, v) = (len / tile, width / tile);
    let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    m.insert_attribute(
        Mesh::ATTRIBUTE_POSITION,
        vec![[-hl, 0.0, -hw], [hl, 0.0, -hw], [hl, 0.0, hw], [-hl, 0.0, hw]],
    );
    m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; 4]);
    m.insert_attribute(
        Mesh::ATTRIBUTE_UV_0,
        vec![[0.0, 0.0], [u, 0.0], [u, v], [0.0, v]],
    );
    // Wind so the +Y (up) face is front-facing — the reverse order would put the
    // visible face downward and get it back-face-culled from the overhead camera.
    m.insert_indices(Indices::U32(vec![0, 2, 1, 0, 3, 2]));
    m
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

/// A magitech street light: its point light breathes over time (see [`pulse_magitech`]).
#[derive(Component)]
pub(crate) struct MagitechLight {
    phase: f32,
    base: f32,
}

/// **HOW MUCH LIGHT A MONOLITH THROWS, AND HOW FAR.** Sized against the hero's own carried
/// lamp rather than picked: a fixed street light that a passer-by out-shines is a prop.
const MONOLITH_LIGHT: f32 = crate::battle::LAMP_STRENGTH * 0.8;
const MONOLITH_REACH: f32 = crate::battle::LAMP_REACH * 0.85;

/// How much brighter a monolith burns at midnight than at noon. It never goes OUT — the
/// crystal is lit in daylight too, which is what makes it read as magitech rather than as
/// a lamp post — so this is a lift on top of its base rather than the whole intensity.
const MONOLITH_NIGHT_LIFT: f32 = 1.6;

/// Gently pulse the magitech lamps so the hub feels alive (a slow energy breathing).
pub(crate) fn pulse_magitech(
    time: Res<Time>,
    sky: Res<crate::Sky>,
    mut q: Query<(&MagitechLight, &mut PointLight)>,
) {
    let t = time.elapsed_secs();
    // Night lifts them, the same fact `illuminate_players` reads for a carried lamp — one
    // source for "how dark is it", so the crowd's lamps and the street's monoliths come up
    // together instead of on two schedules.
    let night = (1.0 - sky.day).clamp(0.0, 1.0);
    let lift = 1.0 + night * (MONOLITH_NIGHT_LIFT - 1.0);
    for (m, mut light) in &mut q {
        light.intensity = m.base * lift * (0.82 + 0.18 * (t * 2.0 + m.phase).sin());
    }
}

pub(crate) fn city_scene(
    mut commands: Commands,
    assets: Res<AssetServer>,
    wa: Option<Res<WorldAssets>>,
    session: Res<Session>,
    look: Res<hd2d::Look>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    let Some(wa) = wa else { return };

    // --- STREETS: a cobblestone plaza around the fountain + radial spokes out to
    // each district, laid flat on the grass (y just above 0 to avoid z-fighting). ---
    let street_mat = mats.add(StandardMaterial {
        base_color: Color::srgb(0.8, 0.8, 0.84),
        base_color_texture: Some(crate::world_render::load_tiled(&assets, "ground/tile_street.png")),
        perceptual_roughness: 0.95,
        ..default()
    });
    // --- THE SEA. Last City stands on a spit, so water on both flanks and ahead past the
    // tip. Orientation: The Threshold sits at -z ("leave town"), so -z is the way to the
    // maze (world east) and +z runs out to the tip; the flanks are ±x.
    //
    // ⚠️ THERE ARE NO WATER PLANES HERE ANY MORE, AND THAT IS THE FIX.
    //
    // The city's sea used to be three hand-placed quads sitting at y=0.05 — a hair
    // ABOVE the lawn, because the plaza is flat and there was nothing for water to sit
    // IN. That is precisely the "two hand-placed shorelines drift" failure
    // `meld_proto::coast` exists to prevent, and it had already drifted: the city's sea
    // silently missed every fix the world's sea got (the fresnel glaze, the per-biome
    // depth tint, the swell), because they were never the same water.
    //
    // The ground shader draws it now, from the city's own spit handed down
    // `sea_anim.yz` — so the plaza dips into a real bay, the waves reach its shore, and
    // any future change to how water looks lands in both scenes by construction.
    //
    // What made this possible was a one-word fix elsewhere: `terrain_amp` flattens the
    // LAND, not the sea. It used to scale the whole height expression, so at the City's
    // amp of 0 the sea level was multiplied to zero along with the hills.

    // --- THE TOWN IS PAVED, AND THE PAVING IS ITS OWN GEOMETRY. ---
    //
    // The ground SHADER draws forest grass under Last City: its city branch has no world
    // region to ask, so it falls through to `biome_color(0)`. That made the hub a meadow
    // with a cobbled square in the middle of it — and it is the one surface in the game
    // that must not move, because a Meld repaints the world's cells and the town is the
    // place you come back to. Laying the floor as static meshes settles both halves at
    // once: it is stone because it is the street tile, and it cannot change because
    // nothing derives it.
    //
    // A grid rather than one slab: the shelf ramps down to the waterline over
    // `BEACH_BLEND`, and a single flat quad across that either floats at the shore or
    // buries the plaza. Each tile stands on its own `ground_at`, the same rule every prop
    // and every townsperson here already follows.
    //
    // The STRAND is deliberately left bare. Paving stops well inside the ramp, so the
    // waterfront is sand and the wreck and the dock are standing on a beach rather than
    // on a road that runs into the sea.
    let tile = 4.0_f32;
    let paving = meshes.add(road_mesh(tile, tile));
    let mut x = -PAVED_REACH;
    while x <= PAVED_REACH {
        let mut z = -PAVED_REACH;
        while z <= PAVED_REACH {
            if meld_proto::coast::city_sea_depth(x, z) <= -PAVED_DRY_MARGIN
                && !CITY_GARDENS.iter().any(|(gx, gz, r)| (x - gx).hypot(z - gz) < *r)
            {
                commands.spawn((
                    CityScene,
                    Mesh3d(paving.clone()),
                    MeshMaterial3d(street_mat.clone()),
                    Transform::from_xyz(x, ground_at(x, z) + 0.02, z),
                ));
            }
            z += tile;
        }
        x += tile;
    }
    // …and the gardens, which are the whole reason the paving is a set of tiles that can
    // be left out rather than a slab. Two of them: a hub of nothing but stone reads as a
    // car park, and two is enough to say the city grows things without pretending the
    // Foundry's plaza is a park.
    let garden_mat = mats.add(StandardMaterial {
        base_color: Color::srgb(0.82, 0.9, 0.78),
        base_color_texture: Some(crate::world_render::load_tiled(&assets, "ground/grass_flowers0.png")),
        perceptual_roughness: 0.97,
        ..default()
    });
    for (gx, gz, r) in CITY_GARDENS {
        commands.spawn((
            CityScene,
            Mesh3d(meshes.add(road_mesh(r * 2.0, r * 2.0))),
            MeshMaterial3d(garden_mat.clone()),
            Transform::from_xyz(*gx, ground_at(*gx, *gz) + 0.03, *gz),
        ));
        for k in 0..4 {
            let a = std::f32::consts::TAU * (k as f32) / 4.0 + 0.4;
            let (hx, hz) = (gx + a.cos() * (r - 0.9), gz + a.sin() * (r - 0.9));
            commands.spawn((
                CityScene,
                WorldAssetRoot(
                    assets.load(GltfAssetLabel::Scene(0).from_asset("models/fantasy-town/hedge.glb")),
                ),
                Transform::from_xyz(hx, ground_at(hx, hz), hz)
                    .with_rotation(Quat::from_rotation_y(a))
                    .with_scale(Vec3::splat(1.3)),
            ));
        }
    }

    // Buildings + district props (Kenney CC0 kits). The old fountain-ring lanterns are
    // skipped here — replaced by the glowing magitech lamps spawned below.
    for (path, x, z, yaw, scale) in CITY_PROPS {
        if *path == "fantasy-town/lantern" {
            continue;
        }
        commands.spawn((
            CityScene,
            WorldAssetRoot(
                assets.load(GltfAssetLabel::Scene(0).from_asset(format!("models/{path}.glb"))),
            ),
            Transform::from_xyz(*x, ground_at(*x, *z), *z)
                .with_rotation(Quat::from_rotation_y(yaw.to_radians()))
                .with_scale(Vec3::splat(*scale)),
        ));
    }

    // --- THE CROWD. Same `CharSprite` the player and every creature use, so
    // `animate_chars` drives them with no new system: each faces a fixed way and idles,
    // because a townsfolk that wandered would walk through the counters it is posted at.
    for (key, x, z, yaw, strolls) in CITY_FOLK {
        let Some(frames) = wa.npc_frames(key) else { continue };
        let at = Vec3::new(*x, ground_at(*x, *z), *z);
        let mat = mats.add(hd2d::sprite_material(
            Color::srgb(1.22, 1.19, 1.12),
            frames.idle[0].clone(),
        ));
        let mut sprite = CharSprite::new(frames.clone(), mat.clone(), at);
        // Pinned facing: `animate_chars` turns a character by its movement, and these
        // never move, so without this every one of them would face the same default.
        let r = yaw.to_radians();
        sprite.facing = Vec2::new(r.sin(), r.cos());
        let mut folk = commands.spawn((
            CityScene,
            Transform::from_translation(at),
            Visibility::default(),
            sprite,
        ));
        if *strolls {
            folk.insert(Strolling::new(at, key));
        }
        folk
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
                p.spawn((
                    crate::overworld::NightLamp { strength: crate::battle::LAMP_STRENGTH * 0.45 },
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
            });
    }

    // --- MAGITECH LIGHTS: glowing cyan energy lamps (a bespoke sprite that blooms via
    // an HDR emissive), each with a real point light so they illuminate day or night.
    // Four ring the fountain (where the old lanterns were) + a pair down each spoke. ---
    let lamp_tex = assets.load("props/decor_magitech_pylon.png");
    let mut lamp_spots: Vec<Vec2> = vec![
        Vec2::new(4.5, 3.5),
        Vec2::new(-4.5, 3.5),
        Vec2::new(4.5, -3.5),
        Vec2::new(-4.5, -3.5),
    ];
    for d in CITY_DISTRICTS {
        let dir = Vec2::new(d.x, d.z);
        let len = dir.length();
        // Only line the longest streets, so the plaza doesn't fill with lamps.
        if len < 15.0 {
            continue;
        }
        let n = dir / len;
        // A lamp partway along the spoke, offset to the side so it lines the street.
        let side = Vec2::new(-n.y, n.x) * 2.2;
        lamp_spots.push(n * (len * 0.55) + side);
    }
    for (i, s) in lamp_spots.iter().enumerate() {
        let h = 2.4;
        let lmat = mats.add(StandardMaterial {
            base_color: Color::srgb(0.7, 0.72, 0.78),
            base_color_texture: Some(lamp_tex.clone()),
            // Emissive is TEXTURED by the same sprite, so only its bright cyan crystal
            // core glows/blooms — the dark metal body stays dark and keeps its detail
            // (a flat emissive washed the whole pylon into a featureless cyan blob).
            emissive_texture: Some(lamp_tex.clone()),
            emissive: LinearRgba::rgb(0.8, 1.2, 1.5),
            perceptual_roughness: 0.9,
            double_sided: true,
            cull_mode: None,
            alpha_mode: AlphaMode::Mask(0.5),
            ..default()
        });
        commands
            .spawn((
                CityScene,
                Transform::from_xyz(s.x, ground_at(s.x, s.y), s.y),
                Visibility::default(),
            ))
            .with_children(|p| {
                p.spawn((
                    Mesh3d(wa.sprite_quad.clone()),
                    MeshMaterial3d(lmat),
                    Transform::from_xyz(0.0, h * 0.5, 0.0).with_scale(Vec3::splat(h / 2.2)),
                    hd2d::Billboard,
                ));
                p.spawn((
                    MagitechLight { phase: i as f32 * 1.7, base: MONOLITH_LIGHT },
                    PointLight {
                        color: Color::srgb(0.35, 0.85, 1.15),
                        intensity: MONOLITH_LIGHT,
                        range: MONOLITH_REACH,
                        radius: 0.5,
                        // ⚠️⚠️ **NO SHADOW MAPS ON THE MONOLITHS — THEY MADE THE TOWN
                        // UNPLAYABLE, AND THE REASON IS MEASURED, NOT GUESSED.** `#379` turned
                        // on the plaza four (`i < 4`) to make the street read as lit rather than
                        // tinted. A shadow-mapped point light is SIX full scene passes — one per
                        // cube face — and every sprite casts (`#349`), so each face writes all
                        // ~9,200 town entities. Four of them, plus the hero's lamp, is ~30 extra
                        // passes per frame. A Chrome trace of the town on an i5-10300H/RTX 3050
                        // laptop put the frame at ~107 ms ON AC POWER (~200 ms on battery), of
                        // which ~36 ms was `write_binned_instance_buffers<Shadow>` alone, with
                        // the GPU sitting at `Idle` 210 MHz — the CPU could not feed it.
                        // Reported from play as five-minute loads and a town that was
                        // unplayable.
                        //
                        // `#351` — the change that gave the carried lamps their shadows, and was
                        // confirmed good in play — put the rule in writing: shadows on the lights
                        // the player moves with, and **"city district lights: off — static, and
                        // the town is not what this is for"**. This restores that line. If the
                        // plaza ever needs a real shadow again, ONE light near the player, gated
                        // to night like the carried lamps (`illuminate_players`), is the budget.
                        shadow_maps_enabled: false,
                        ..default()
                    },
                    Transform::from_xyz(0.0, h * 0.78, 0.0),
                ));
            });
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
    shop: Res<ShopData>,
    mut craft: ResMut<CraftData>,
    // The two boards travel as one param: this system is at Bevy's 16-param ceiling, and
    // the Bounty Board's own two sides are the natural pair to group.
    mut boards: (ResMut<HuntBoardData>, Res<BountyData>, ResMut<VanguardBoardData>),
    mut shop_selling: ResMut<ShopSelling>,
    // Grouped for the same reason as `boards` above: this system is already at
    // Bevy's 16-param ceiling.
    // No `UnlocksRes` here any more: its only reader was the unreachable Drill-Yard branch
    // this system returns above (see the note further down). `pick` rides this tuple because
    // the system is at Bevy's 16-param ceiling.
    // `roster` rides here for the same reason `pick` does: the Requisition dresses the hero
    // it just bought for, so the commit has to know who is on the roster.
    // `unlocks` rides here too: a delve taken from anywhere but its own mouth is the one
    // the account is steered to (DG-21), and that turns on what it owns.
    (tutorial, mut pick, roster, unlocks): (
        Res<Tutorial>,
        ResMut<CounterPick>,
        Res<crate::PartyRoster>,
        Res<crate::UnlocksRes>,
    ),
    predive: Res<tutorial_predive::TutorialPreDive>,
) {
    let (hunts, bounties) = (&mut boards.0, &boards.1);
    // The welcome tour has its own keyboard handler (`tutorial::tour_keyboard`)
    // reading the same Enter/Space keys to advance its steps — without this
    // guard, pressing Enter to step the tour would ALSO fire a dive here.
    if tutorial.town_step.is_some() {
        return;
    }
    // The [T]-dive's own welcome+picker is modal too (a Confirm/Skip button, not
    // hotkeys) — same reasoning as the Drill Yard guard just below.
    if predive.stage.is_some() {
        return;
    }
    // The Drill Yard is modal and full of text fields, so town hotkeys are off while
    // it is open: `T` is a tutorial dive and `Enter` is a dive, and both sit in the
    // middle of the alphabet you type a hero's name out of. Autoplay never opens the
    // yard (`prompt_party_if_unset` skips it), so its dive path is untouched.
    if city.party_open {
        return;
    }
    // ⚠️ **THE OPEN INVENTORY OWNS THE KEYBOARD, AND ITS OWN TOGGLE IS THE WAY OUT.**
    // This block used to sit BELOW the dive, which made ENTER inside the storage chest a
    // dive: the overlay's own ENTER (equip a row, commit a rename) fell through to the
    // `dive` read a few lines down and dropped the player into a descent out of the middle
    // of their inventory. Reported from play. Handled here, above the dive, so [V] (and [E]
    // at the chest) can still close it, and every town hotkey below — ENTER/E dive, [C]
    // co-op, [T] tutorial dive, the counter's digits — is off while it is open, the same
    // way the Drill Yard and the tour take the keyboard above.
    if keys.just_pressed(KeyCode::KeyV)
        || (keys.just_pressed(KeyCode::KeyE)
            && city.near.is_some_and(|i| matches!(CITY_DISTRICTS[i].action, CityAction::Vault)))
    {
        if overlay.kind == Some(OverlayKind::Inventory) {
            overlay.kind = None;
        } else {
            overlay.kind = Some(OverlayKind::Inventory);
            net.0.fetch_bounties();
            *tab = OverlayTab::Items;
            inv.loaded = false;
            net.0.fetch_inventory();
            net.0.fetch_hero_names();
        }
        return;
    }
    // Escape, the picker's back-out and the overlay's own rows belong to `menu_keys`
    // (overlays.rs), which is registered in the City too — so this system simply stops.
    if overlay.kind == Some(OverlayKind::Inventory) {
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
    let delve = keys.just_pressed(KeyCode::Enter)
        || (keys.just_pressed(KeyCode::KeyE) && at_delve.is_some());
    if delve
        && !world
        && at_delve == Some(meld_proto::delves::DEEP)
        && !meld_proto::delves::first_delve_done(&unlocks.owned)
    {
        city.notice = DEEP_DELVE_LOCKED.to_string();
        return;
    }
    if (world || delve) && !session.entered {
        session.entered = true;
        session.coop = false;
        next.set(Screen::Descending);
        if let Some(code) = crate::flags::lobby_flag().filter(|_| world) {
            net.0.send(ClientCmd::LobbyJoin { code, party: session.party.clone() });
            net.0.send(ClientCmd::LobbyReady { ready: true });
            return;
        }
        net.0.send(ClientCmd::EnterMaze {
            party: session.party.clone(),
            tutorial: false,
            hub: session.hub.clone(),
            dungeon_mode: !world,
            delve: (!world).then(|| delve_to_take(at_delve, &unlocks.owned).to_string()),
        });
        return;
    }
    if keys.just_pressed(KeyCode::KeyC) {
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
    // Esc closes whatever town screen is open — the counter, the bench or the board —
    // the same way walking away already does (`city_interact`), so there's always a
    // key that gets you out without having to find the district's own toggle again.
    // A pick is the newest thing on screen, so it's dropped first rather than falling
    // through to close the counter underneath it.
    //
    // Then ONE call, not a chain of `else if`s over each flag. The chain is how the claims
    // board ended up with no way out at all: it was the one panel nobody added to it, and
    // travel lands you inside a district so there was nothing to walk out of either. The
    // Leave chip already routed through `close_counters`; this is the other exit joining it,
    // so a new panel cannot be closable by mouse and stuck by key.
    if keys.just_pressed(KeyCode::Escape) {
        if pick.row.is_some() {
            pick.clear();
        } else {
            city.close_counters();
        }
        return;
    }
    // While the counter is open, [1]-[4] buy an item and [5]-[8] buy a piece of plain
    // gear. The server prices and refuses; the client only names the row.
    if city.shop_open {
        const KEYS: [KeyCode; 8] = [
            KeyCode::Digit1,
            KeyCode::Digit2,
            KeyCode::Digit3,
            KeyCode::Digit4,
            KeyCode::Digit5,
            KeyCode::Digit6,
            KeyCode::Digit7,
            KeyCode::Digit8,
        ];
        // [B] turns the counter around. Buying and selling are the same errand from
        // opposite sides, so they share one button and one set of number keys rather
        // than doubling the key space.
        if keys.just_pressed(KeyCode::KeyB) {
            shop_selling.0 = !shop_selling.0;
            return;
        }
        // A number PICKS its row, exactly as a tap does — the amount and the commit live in
        // the detail column for both. Left/right nudge the amount, ENTER commits, ESC drops
        // the pick (handled with the other Escapes above).
        for (i, key) in KEYS.iter().enumerate() {
            if !keys.just_pressed(*key) {
                continue;
            }
            pick.pick(i);
            return;
        }
        if pick.row.is_some() {
            let dir = i32::from(keys.just_pressed(KeyCode::ArrowRight))
                - i32::from(keys.just_pressed(KeyCode::ArrowLeft));
            if dir != 0 {
                let max = counter_pick_max(&city, &shop, &inv, &craft, &shop_selling, &pick);
                pick.nudge(dir, max);
                return;
            }
            if keys.just_pressed(KeyCode::Enter) {
                commit_counter_pick(
                    &net,
                    &mut city,
                    &shop,
                    &inv,
                    &mut craft,
                    hunts,
                    &shop_selling,
                    &mut pick,
                    &roster,
                );
                return;
            }
        }
    }
    // The Vanguard Wall: [B] turns it to the next delve board (AD-6).
    if city.board_open && keys.just_pressed(KeyCode::KeyB) {
        let n = boards.2.delves.as_ref().map_or(0, |d| d.delves.len() * 2);
        if n > 0 {
            boards.2.tab = (boards.2.tab + 1) % n;
            pick.clear();
        }
        return;
    }
    // The Bounty Board: ↑/↓ walk the hunts, [1]-[8] (or ENTER on the row) claim one, and
    // [B] turns the board around to the Den's own contracts.
    if city.hunts_open {
        if keys.just_pressed(KeyCode::KeyB) {
            city.bounty_tab = !city.bounty_tab;
            if city.bounty_tab {
                net.0.fetch_bounties();
            }
            return;
        }
        if city.bounty_tab {
            const BOUNTY_KEYS: [KeyCode; 8] = [
                KeyCode::Digit1,
                KeyCode::Digit2,
                KeyCode::Digit3,
                KeyCode::Digit4,
                KeyCode::Digit5,
                KeyCode::Digit6,
                KeyCode::Digit7,
                KeyCode::Digit8,
            ];
            for (i, key) in BOUNTY_KEYS.iter().enumerate() {
                if keys.just_pressed(*key) && i < bounties.active.len() {
                    claim_bounty_row(&net, &mut city, bounties, i);
                    return;
                }
            }
            return;
        }
        let n = hunts.hunts.len();
        if n > 0 && keys.just_pressed(KeyCode::ArrowDown) {
            hunts.cursor = (hunts.cursor + 1) % n;
            return;
        }
        if n > 0 && keys.just_pressed(KeyCode::ArrowUp) {
            hunts.cursor = (hunts.cursor + n - 1) % n;
            return;
        }
        if keys.just_pressed(KeyCode::Enter) {
            claim_hunt_row(&net, &mut city, hunts, hunts.cursor);
            return;
        }
        const HUNT_KEYS: [KeyCode; 8] = [
            KeyCode::Digit1,
            KeyCode::Digit2,
            KeyCode::Digit3,
            KeyCode::Digit4,
            KeyCode::Digit5,
            KeyCode::Digit6,
            KeyCode::Digit7,
            KeyCode::Digit8,
        ];
        for (i, key) in HUNT_KEYS.iter().enumerate() {
            if keys.just_pressed(*key) && i < n {
                hunts.cursor = i;
                claim_hunt_row(&net, &mut city, hunts, i);
                return;
            }
        }
    }
    // The Forge & Alembic: ↑/↓ walk the recipe book, ENTER runs the highlighted recipe,
    // [S] cycles which slot the anvil would make, [C] arms a trophy quench, [F] forges.
    // Every refusal comes back from the server in its own words.
    if city.craft_open {
        let n = craft.recipes.len();
        if n > 0 && keys.just_pressed(KeyCode::ArrowDown) {
            craft.cursor = (craft.cursor + 1) % n;
            return;
        }
        if n > 0 && keys.just_pressed(KeyCode::ArrowUp) {
            craft.cursor = (craft.cursor + n - 1) % n;
            return;
        }
        if keys.just_pressed(KeyCode::Enter) {
            if let Some(r) = craft.recipes.get(craft.cursor) {
                net.0.craft(r.recipe.clone());
                craft.last = format!("working {}...", r.name);
            }
            return;
        }
        if keys.just_pressed(KeyCode::KeyS) {
            run_craft_action(&net, &mut craft, &inv, "slot");
            return;
        }
        if keys.just_pressed(KeyCode::KeyC) {
            run_craft_action(&net, &mut craft, &inv, "quench");
            return;
        }
        // Left/right walk the bench; [R] and [P] are the smith's two services on
        // whatever is on it. Both go over HTTP against the Vault, so the reply comes
        // back through the same `craft.last` line every other refusal uses.
        let bench_n = inv.gear.len();
        if bench_n > 0 && keys.just_pressed(KeyCode::ArrowRight) {
            craft.bench = (craft.bench + 1) % bench_n;
            return;
        }
        if bench_n > 0 && keys.just_pressed(KeyCode::ArrowLeft) {
            craft.bench = (craft.bench + bench_n - 1) % bench_n;
            return;
        }
        if keys.just_pressed(KeyCode::KeyP) {
            run_craft_action(&net, &mut craft, &inv, "repair");
            return;
        }
        if keys.just_pressed(KeyCode::KeyR) {
            run_craft_action(&net, &mut craft, &inv, "reroll");
            return;
        }
        if keys.just_pressed(KeyCode::KeyF) {
            run_craft_action(&net, &mut craft, &inv, "forge");
            return;
        }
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

/// How far behind the plaza the avatar may walk: up to the Threshold's fence.
const CITY_WALK_REACH: f32 = -WORLD_GATE_Z - 1.0;

pub(crate) fn city_move(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    look: Res<hd2d::Look>,
    session: Res<Session>,
    city: Res<CityUi>,
    mut q: Query<&mut Transform, With<CityPlayer>>,
) {
    let Ok(mut tf) = q.single_mut() else { return };
    if session.entered {
        return; // stepping through The Threshold — stop walking
    }
    // WASD is also four letters of a hero's name, so the yard holds you still.
    if city.party_open {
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
    let walkable = |p: Vec2| {
        meld_proto::coast::city_sea_depth(p.x, p.y) <= 0.0 && p.y >= -CITY_WALK_REACH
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
    // Soft-collide out of each building anchor, and out of the fountain — which is a
    // stone basin the size of a room and the only prop in the plaza a player is
    // guaranteed to walk at, since it is what the whole square is arranged around.
    let solid = CITY_DISTRICTS
        .iter()
        .map(|d| (Vec2::new(d.x, d.z), 2.4))
        .chain(std::iter::once((Vec2::ZERO, FOUNTAIN_RADIUS)));
    for (c, block) in solid {
        let off = pos - c;
        if off.length() < block && off.length() > 1e-4 {
            pos = c + off.normalize() * block;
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
        None => commands.insert_resource(CityView {
            yaw: look.cam_yaw,
            pitch: look.cam_pitch,
            dist: look.cam_dist,
        }),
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
    city.near = near;
}

pub(crate) fn render_city(
    inv: Res<InventoryData>,
    session: Res<Session>,
    city: Res<CityUi>,
    heat: Res<crate::overworld::HeatUi>,
    notice: Res<Notice>,
    time: Res<Time>,
    mut q_vault: Query<&mut Text, (With<CityVaultText>, Without<CityStatusText>)>,
    mut q_status: Query<&mut Text, With<CityStatusText>>,
) {
    if let Ok(mut t) = q_vault.single_mut() {
        // Compare before writing: an unconditional assignment re-shapes the text every frame.
        let want = city_vault_text(&inv);
        if **t != want {
            **t = want;
        }
    }
    if let Ok(mut t) = q_status.single_mut() {
        let prompt = if !session.status.is_empty() {
            session.status.clone()
        } else if let Some(i) = city.near {
            let d = &CITY_DISTRICTS[i];
            district_prompt(d)
        } else {
            "WASD move    [E] enter a district    [ENTER] delve    [G] gear    [V] storage chest    [C] co-op"
                .to_string()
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
            .or_else(|| (!city.notice.is_empty()).then(|| city.notice.clone()));
        let want = match crate::overworld::heat_line(&heat, time.elapsed_secs_f64()) {
            Some(bar) => format!("{bar}\n{prompt}"),
            None => match spoken {
                Some(line) => format!("{line}\n{prompt}"),
                None => prompt,
            },
        };
        if **t != want {
            **t = want;
        }
    }
}

/// The walk-up line for the district you are standing in: its name, what it is for, and
/// the one key that does it.
///
/// The name alone is scenery to anyone who has not been told what a Drill Yard is.
/// What the Threshold, and the old practice-dive key, say while world mode is locked.
pub(crate) const WORLD_LOCKED: &str = "World mode is not open yet. The Sunken Garden [9] and The Underfold [8] are the ways out of town.";

/// The server holds the same rule (`delve_to_enter`); this only keeps the descent screen
/// honest about where you are going.
pub(crate) fn delve_to_take(at: Option<&'static str>, owned: &[String]) -> &'static str {
    if !meld_proto::delves::first_delve_done(owned) {
        return meld_proto::delves::FIRST;
    }
    at.unwrap_or_else(|| meld_proto::delves::steer(owned))
}

pub(crate) const DEEP_DELVE_LOCKED: &str =
    "The Underfold opens once you have finished The Sunken Garden [9].";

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

/// Once per launch: a player who comes home part-way, to field the Hunter it just earned,
/// is left in town to do so.
pub(crate) fn send_a_new_account_down_the_first_delve(
    net: NonSend<NetRes>,
    unlocks: Res<crate::UnlocksRes>,
    mut session: ResMut<Session>,
    mut city: ResMut<CityUi>,
    mut next: ResMut<NextState<Screen>>,
    mut decided: Local<bool>,
) {
    if *decided || !unlocks.loaded {
        return;
    }
    *decided = true;
    if a_flag_holds_the_town()
        || session.entered
        || meld_proto::delves::first_delve_done(&unlocks.owned)
    {
        return;
    }
    // The Drill Yard asks a party-less account to muster one; an account that has not
    // finished the first delve has exactly one hero to muster, so it is not asked.
    city.party_open = false;
    city.notice.clear();
    session.entered = true;
    session.coop = false;
    next.set(Screen::Descending);
    net.0.send(ClientCmd::EnterMaze {
        party: session.party.clone(),
        tutorial: false,
        hub: session.hub.clone(),
        dungeon_mode: true,
        delve: Some(meld_proto::delves::FIRST.to_string()),
    });
}

pub(crate) fn district_prompt(d: &District) -> String {
    let key = match d.action {
        CityAction::World => "[E] locked",
        CityAction::Vault => "[E] open",
        CityAction::Shop => "[E] browse",
        CityAction::Craft => "[E] work",
        CityAction::Vanguard | CityAction::Hunts => "[E] read",
        CityAction::Party => "[E] muster",
        // **THE LAST THING YOU DO BEFORE DIVING IS CHECK YOUR KIT, so the gate says where
        // it is.** The gear screen is `[G]` from anywhere in town, which is a key
        // you have to already know — and standing at the gate about to leave is exactly the
        // moment a player wants it and the one place nothing mentioned it. Reported from
        // play as there being no way to change gear or fill a bag before departing.
        CityAction::Delve(_) => "[G] gear    [E]/[ENTER] descend",
    };
    format!("{} - {}    {key}", d.label, d.purpose)
}

/// Compose the Vault-Deep's ambient one-line summary from the live `GET
/// /v1/vault` data (the full material/gear/withdraw view lives in the tabbed
/// inventory overlay now — `V`/`E` opens that instead of expanding this text).
pub(crate) fn city_vault_text(inv: &InventoryData) -> String {
    if !inv.loaded {
        return "The Vault-Deep is being tallied...".to_string();
    }
    let mat_count: i32 = inv.materials.iter().map(|(_, n)| *n).sum();
    // ⚠️ **THE BANNER COUNTS WHAT IS ON THE SHELF, NOT WHAT THE VAULT HAS EVER HELD.**
    // `inv.gear` is every row the account owns, EQUIPPED PIECES INCLUDED — so a party in
    // full kit read as dozens of pieces "in the Vault" while the stash itself might be
    // empty. Beside chits and materials, which are both quantities you can spend right now,
    // a number you cannot act on is the wrong number: this line answers "what is here for me
    // to use", so a piece someone is wearing is not it.
    let spare_gear = inv.gear.iter().filter(|g| g.equipped_hero_slot.is_none()).count();
    format!(
        "The Vault-Deep:  {} chits    {} materials    {} gear     [V] open",
        inv.chits, mat_count, spare_gear
    )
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
        }),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::{
        planar_basis, CITY_DISTRICTS, CITY_FOLK, CITY_PROPS, CITY_WALK_REACH, STROLL_RADIUS, WORLD_GATE_Z,
    };
    use bevy::math::Vec2;
    use meld_proto::coast::city_sea_depth;

    /// **NOTHING AUTHORED IN THIS TOWN MAY STAND IN THE SEA.**
    ///
    /// The city's shore is a `coast` constant and its contents are three tables here, and
    /// the two have no other relationship — so pulling the water in to where a player can
    /// see it (it stood thirty units past the edge of the picture) is exactly the kind of
    /// change that drowns a market stall, and there is no build error for it. A prop MAY
    /// stand on the strand: a beached wreck and a dock want to be at the waterline, and
    /// `ground_at` puts them there. What none of them may do is stand in the water.
    #[test]
    fn every_district_prop_and_townsperson_is_on_dry_land() {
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
        for (path, x, z, _, _) in CITY_PROPS {
            assert!(city_sea_depth(*x, *z) < 0.0, "`{path}` stands in the sea at ({x}, {z})");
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
    fn the_gate_bars_the_whole_bridge() {
        let fence: Vec<f32> = CITY_PROPS
            .iter()
            .filter(|p| p.0 == "graveyard/iron-fence" && p.2 == WORLD_GATE_Z)
            .map(|p| p.1)
            .collect();
        let bridge = meld_proto::coast::CITY_SPAN_HALF_WIDTH * (1.0 - 0.5 * meld_proto::terrain::BRIDGE_PARAPET_SHARE);
        for x in (-600..=600).map(|i| i as f32 * 0.1).filter(|x| x.abs() <= bridge) {
            let gap = fence.iter().map(|f| (f - x).abs()).fold(f32::INFINITY, f32::min);
            assert!(gap <= 1.5, "a way round the fence at x = {x}");
        }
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
        let prompt = district_prompt(world[0]);
        assert!(prompt.contains("world mode") && prompt.contains("not open"), "{prompt}");
        assert!(prompt.contains("[E] locked") && !prompt.contains("ENTER"), "{prompt}");
        assert!(WORLD_LOCKED.contains("The Underfold"), "the lock points at the way out");
        let delve = CITY_DISTRICTS.iter().find(|d| matches!(d.action, CityAction::Delve(_)));
        assert!(delve.is_some_and(|d| district_prompt(d).contains("[ENTER]")), "ENTER delves");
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
                "the Threshold's lock points at {} by its travel key",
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
        assert!(DEEP_DELVE_LOCKED.contains("The Sunken Garden [9]"));
    }

    #[test]
    fn a_walk_up_prompt_names_the_room_what_it_does_and_one_key() {
        for d in CITY_DISTRICTS {
            let line = district_prompt(d);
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
        let panels: [(&str, fn(&mut CityUi)); 4] = [
            ("shop", |c| c.shop_open = true),
            ("craft", |c| c.craft_open = true),
            ("board", |c| c.board_open = true),
            ("hunts", |c| c.hunts_open = true),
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
    /// `hero_name_at` reads [`AccountHeroNames`] — so a path that only sends the message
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
        app.add_systems(Update, party_panel);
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

    /// Clicking a hero opens the picker FOR THAT HERO, and the class you then choose
    /// dresses that hero. The old panel took the class first and applied it to whichever
    /// slot the cursor had been left on, so a click on a class re-dressed somebody you
    /// were not looking at.
    #[test]
    fn a_class_lands_on_the_hero_whose_card_opened_the_picker() {
        let mut app = yard_app();
        app.insert_resource(UnlocksRes {
            party_slots: 4,
            owned: vec!["class_explorer".into(), "class_hunter".into()],
            ..Default::default()
        });
        app.world_mut().resource_mut::<Session>().party =
            vec!["explorer".into(), "explorer".into(), "explorer".into(), "explorer".into()];
        let card = app.world_mut().spawn((PartySlotButton(2), Pressed)).id();
        app.update();
        assert_eq!(
            app.world().resource::<CityUi>().yard_picker,
            Some(2),
            "clicking a hero card should open the picker for that hero"
        );
        app.world_mut().entity_mut(card).despawn();
        app.world_mut().spawn((PartyClassButton("hunter"), Pressed));
        app.update();
        let session = app.world().resource::<Session>();
        assert_eq!(session.party[2], "hunter", "the class landed on the wrong hero");
        assert_eq!(session.party[0], "explorer", "it dressed a hero nobody clicked");
        assert!(
            app.world().resource::<CityUi>().yard_picker.is_none(),
            "answering the question should close the dialog"
        );
    }

    /// Esc backs out of the picker without changing the party, and only when no hero
    /// is being renamed, since Esc belongs to the rename buffer while one is open.
    #[test]
    fn esc_closes_the_picker_and_leaves_the_party_alone() {
        let mut app = yard_app();
        app.world_mut().resource_mut::<CityUi>().yard_picker = Some(1);
        press(&mut app, KeyCode::Escape);
        assert!(app.world().resource::<CityUi>().yard_picker.is_none());
    }

    /// The party name field swallows letters, but not from behind the picker: a name the
    /// player never saw themselves type is a name they did not mean to save.
    #[test]
    fn the_name_field_stands_down_while_the_picker_is_open() {
        let mut app = yard_app();
        app.world_mut().resource_mut::<CityUi>().yard_picker = Some(0);
        for k in [KeyCode::KeyA, KeyCode::KeyB] {
            press(&mut app, k);
        }
        assert_eq!(app.world().resource::<CityUi>().loadout_name, "");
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
        assert!(lit.contains("[1] digger1 — d890"), "{lit}");
        // The wall has a column to itself now, so it shows the whole top ten rather than
        // the five that fitted on the city's one status line.
        assert!(lit.contains("[8] digger8"), "{lit}");
        assert!(lit.contains("You are #4"), "{lit}");

        board.you = None;
        assert!(wall_view(&board).flat().contains("uncarved"));
    }
}

/// The Apothecary's shelf as the city's one status line can carry it: name, price,
/// and what the player can currently afford (EC-2). Buying is `[1]`-`[4]`.
/// One actionable line on a counter: the key that runs it and the line itself.
///
/// `enabled` is advisory — the SERVER prices and refuses. A greyed row still says what it
/// would cost, because "you cannot afford this" is a decision and "nothing happened when I
/// pressed 5" is a bug report.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CounterRow {
    pub(crate) key: String,
    pub(crate) label: String,
    pub(crate) enabled: bool,
    pub(crate) current: bool,
    /// The item kind this row is about, so the panel can put its icon in front of the
    /// words — its own sprite where we drew one, else a glyph for its type. `None` for a
    /// row that is a switch rather than a thing (the anvil's quench, a leaderboard entry).
    pub(crate) icon: Option<String>,
    /// What this row IS, for the detail column once it is picked: what the thing does, what
    /// a recipe needs, what the Broker is paying for.
    ///
    /// Every counter used to act on the press — a tap bought, sold or forged immediately —
    /// so the only way to find out what something did was to own it. A price with no
    /// description is not a decision.
    pub(crate) describe: Vec<String>,
    /// Chits per one of it. `0` for a row that is not priced (a recipe, a switch).
    pub(crate) unit_price: i64,
    /// Whether more than one can be had at once, and so whether the detail column offers
    /// an amount. A recipe makes one batch; a potion is bought by the handful.
    pub(crate) countable: bool,
    /// The most of it that can be had right now — chits for a buy, stock for a sell.
    pub(crate) max_qty: i32,
    /// The word on the button that commits it: `"Buy"`, `"Sell"`, `"Forge"`.
    pub(crate) verb: String,
    /// What this row DOES, named, for a counter whose rows are not all the same kind of
    /// thing. The Forge's `main` column is a recipe book with the anvil and the bench as
    /// rows beside it, and a commit path that re-derived their positions would drift the
    /// moment a row is added or a tier hides one.
    ///
    /// That is not hypothetical: it is exactly how the anvil shipped **unclickable**.
    /// `commit_counter_pick` looked every picked index up in `craft.recipes`, so the four
    /// rows past the end of the book — including `[F] forge from`, the one row that earns
    /// the Smithwright — picked, raised a Confirm button, and silently did nothing.
    pub(crate) action: Option<&'static str>,
    /// A row that spends nothing and is undone by another press acts ON the press. The
    /// pick-then-confirm two-step exists so a mis-tap cannot spend chits or materials
    /// unread; a switch has nothing to read and nothing to spend, so confirming one is
    /// two clicks for no decision.
    pub(crate) instant: bool,
}

impl CounterRow {
    fn new(key: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            enabled: true,
            current: false,
            icon: None,
            describe: Vec::new(),
            unit_price: 0,
            countable: false,
            max_qty: 1,
            verb: "Confirm".into(),
            action: None,
            instant: false,
        }
    }
    fn of(mut self, kind: impl Into<String>) -> Self {
        self.icon = Some(kind.into());
        self
    }
    fn dim(mut self) -> Self {
        self.enabled = false;
        self
    }
    fn cursor(mut self, on: bool) -> Self {
        self.current = on;
        self
    }
    /// What it does, in the player's words. One line per sentence.
    fn saying(mut self, lines: Vec<String>) -> Self {
        self.describe = lines;
        self
    }
    /// Priced, and how many of it are within reach.
    fn priced(mut self, unit: i64, max_qty: i32) -> Self {
        self.unit_price = unit;
        self.countable = max_qty > 1;
        self.max_qty = max_qty.max(1);
        self
    }
    /// The verb on its commit button.
    fn committed_by(mut self, verb: &str) -> Self {
        self.verb = verb.into();
        self
    }
    /// What committing it runs, for the counter's own commit arm to resolve.
    fn doing(mut self, action: &'static str) -> Self {
        self.action = Some(action);
        self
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
#[derive(Resource, Default)]
pub(crate) struct CounterPick {
    /// Index into the open [`CounterView`]'s rows.
    pub(crate) row: Option<usize>,
    pub(crate) qty: i32,
}

impl CounterPick {
    pub(crate) fn clear(&mut self) {
        self.row = None;
        self.qty = 1;
    }

    /// Pick a row, starting at one of it.
    pub(crate) fn pick(&mut self, row: usize) {
        self.row = Some(row);
        self.qty = 1;
    }

    /// Nudge the amount, held inside `1..=max`.
    pub(crate) fn nudge(&mut self, by: i32, max: i32) {
        self.qty = (self.qty + by).clamp(1, max.max(1));
    }
}

/// A counter as the three-column convention sees it: **nav | rows | detail**.
///
/// A view rather than a string, because a string can only be poured into one text node —
/// which is what made the counters read as scenery along the bottom of the screen instead
/// of as the menus they are. Rows as data is what lets each one be its own tappable chip
/// and gives the detail column something to say about the one under the cursor.
/// One chip in a counter's nav column.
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
    fn tab(label: impl Into<String>, on: bool, action: &'static str) -> Self {
        Self { label: label.into(), on, action: Some(action) }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct CounterView {
    pub(crate) title: String,
    /// What this counter is for, in plain words, under its name. A player who walked in
    /// on the strength of a chip should not have to press a row to find out what the
    /// room does.
    pub(crate) subtitle: String,
    pub(crate) nav: Vec<CounterTab>,
    pub(crate) rows: Vec<CounterRow>,
    pub(crate) detail: Vec<String>,
    pub(crate) footer: Vec<String>,
}

impl CounterView {
    /// Everything the panel would draw, as one string. For tests — the panel itself walks
    /// the fields.
    #[cfg(test)]
    pub(crate) fn flat(&self) -> String {
        let mut out = self.title.clone();
        if !self.subtitle.is_empty() {
            out.push_str(&format!("\n{}", self.subtitle));
        }
        for t in &self.nav {
            out.push_str(&format!(
                "\n{}{}{}",
                if t.on { "> " } else { "  " },
                t.label,
                if t.action.is_some() { "" } else { " (legend)" }
            ));
        }
        for r in &self.rows {
            out.push_str(&format!(
                "\n{}{}{}{}",
                if r.current { "> " } else { "  " },
                if r.key.is_empty() { String::new() } else { format!("[{}] ", r.key) },
                r.label,
                if r.enabled { "" } else { " (locked)" }
            ));
        }
        for l in self.detail.iter().chain(self.footer.iter()) {
            out.push_str(&format!("\n{l}"));
        }
        out
    }
}

/// The Apothecary's counter: the shelf and the Requisition's plain gear on the buy side,
/// the Broker's quotes on the sell side.
pub(crate) fn shop_view(shop: &ShopData, inv: &InventoryData, selling: bool) -> CounterView {
    let mut v = CounterView {
        title: if selling { "The Broker".into() } else { shop.vendor.clone() },
        subtitle: if selling {
            "sell what you will never use".into()
        } else {
            "supplies and plain gear, for chits".into()
        },
        nav: vec![
            CounterTab::tab("Buy", !selling, "buy"),
            CounterTab::tab("Sell", selling, "sell"),
        ],
        footer: vec![format!(
            "{}   [E]/[ESC] leave",
            if selling { "[B] buy instead" } else { "[B] sell" }
        )],
        ..default()
    };
    if !shop.loaded {
        v.detail = vec!["The Apothecary is unpacking crates...".into()];
        return v;
    }
    v.detail.push(format!("{} chits", inv.chits));
    let held = |kind: &str| -> i32 {
        inv.materials.iter().find(|(k, _)| k == kind).map_or(0, |(_, q)| *q)
    };
    if selling {
        let rows = sellable(shop, inv);
        if rows.is_empty() {
            v.detail.push("There is nothing in the Vault it wants.".into());
            return v;
        }
        v.detail.push(
            "The Broker pays a floor, not a living — this is the answer to \"I will never \
             use this\"."
                .into(),
        );
        v.rows = rows
            .iter()
            .take(ITEM_ROWS + GEAR_ROWS)
            .enumerate()
            .map(|(i, (kind, price))| {
                let have = held(kind);
                CounterRow::new(
                    (i + 1).to_string(),
                    format!(
                        "{} x{have} @{price}c",
                        crate::icons::display_name(kind)
                    ),
                )
                .of(kind)
                .saying(vec![
                    material_blurb(kind),
                    format!("You hold {have}. The Broker pays {price}c each."),
                ])
                // Selling used to fire on the press, one unit, with no confirmation: a
                // mis-tap sold something and the only tell was the notice line.
                .priced(*price, have.min(SELL_QTY_CAP))
                .committed_by("Sell")
            })
            .collect();
        return v;
    }
    if shop.items.is_empty() {
        v.detail.push("The Apothecary has nothing on the shelf.".into());
        return v;
    }
    // Mark what the player cannot afford, so a price is a decision rather than a
    // rejection they discover by pressing a key.
    let afford = |price: i64| if inv.chits >= price { "" } else { " (short)" };
    for (i, s) in shop.items.iter().take(ITEM_ROWS).enumerate() {
        // The server has always SENT the description; the counter simply never showed it, so
        // every shelf read as a price list of names.
        let affordable = if s.price_chits > 0 {
            ((inv.chits / s.price_chits) as i32).min(BUY_QTY_CAP)
        } else {
            1
        };
        let row = CounterRow::new(
            (i + 1).to_string(),
            format!("{} {}c{}", s.name, s.price_chits, afford(s.price_chits)),
        )
        .of(s.item_kind.clone())
        .saying(vec![s.description.clone()])
        .priced(s.price_chits, affordable)
        .committed_by("Buy");
        v.rows.push(if inv.chits >= s.price_chits { row } else { row.dim() });
    }
    // The Requisition's plain gear shares the counter, on the keys after the items:
    // "spend chits so the next dive is easier" is one errand, not two.
    // **EVERY PIECE THE COUNTER STOCKS, not the first four.** The Requisition stocks one
    // shelf per class the account has EARNED, so a player with four classes unlocked has
    // far more than `GEAR_ROWS` on offer and the rest were simply not drawn — a shop that
    // silently hides most of its stock is the catalogue problem from the other direction.
    // The numeric key runs out long before the rows do; past it the row is mouse-only,
    // which is what every long list in this game already is.
    for (i, g) in shop.gear.iter().enumerate() {
        let stat = [("atk", g.atk), ("def", g.def), ("spd", g.spd)]
            .into_iter()
            .find(|(_, v)| *v > 0)
            .map(|(n, v)| format!(" +{v} {n}"))
            .unwrap_or_default();
        let stats = [("atk", g.atk), ("def", g.def), ("spd", g.spd)]
            .into_iter()
            .filter(|(_, v)| *v > 0)
            .map(|(n, v)| format!("+{v} {n}"))
            .collect::<Vec<_>>()
            .join("  ");
        // WHO CAN USE IT, on the row rather than only in the detail. With one shelf per
        // unlocked class the same slot appears several times over, so the class is the
        // only thing separating two rows that are otherwise the same words and the same
        // price — and a player cannot pick between them by reading the detail of one.
        let who = crate::overworld::class_display(&g.class_key);
        let key = if i < GEAR_ROWS { (ITEM_ROWS + i + 1).to_string() } else { String::new() };
        let row = CounterRow::new(
            key,
            format!("{}{}  {who}  {}c{}", g.name, stat, g.price_chits, afford(g.price_chits)),
        )
        .of(g.slot.clone())
        .saying(vec![
            format!("Plain {} for a {who}. No affixes.", g.slot.replace('_', " ")),
            if stats.is_empty() { "No bonuses.".into() } else { stats },
            "Bought straight onto that class's hero when you have one.".into(),
        ])
        // One piece at a time: a second copy of the same plain item is not a decision.
        .priced(g.price_chits, 1)
        .committed_by("Buy");
        v.rows.push(if inv.chits >= g.price_chits { row } else { row.dim() });
    }
    if !shop.gear.is_empty() {
        v.detail.push(format!(
            "Rows {}-{} are the Requisition: plain gear, no affixes, so the next run starts \
             dressed.",
            ITEM_ROWS + 1,
            ITEM_ROWS + shop.gear.len().min(GEAR_ROWS)
        ));
    }
    v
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
        Some(d) => delve_wall_view(d, board.tab),
        None => CounterView {
            title: "The Vanguard Wall".into(),
            footer: vec!["[E]/[ESC] leave".into()],
            detail: vec!["The Vanguard Wall flickers awake...".into()],
            ..default()
        },
    }
}

/// The nav actions of the delve wall, in tab order.
const DELVE_TABS: [&str; 4] = ["delve0", "delve1", "delve2", "delve3"];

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

/// The Wall in dungeon mode (AD-6): each delve's deepest floor and fastest clear.
fn delve_wall_view(boards: &meld_proto::http::DelveBoardsResponse, tab: usize) -> CounterView {
    let mut v = CounterView {
        title: "The Vanguard Wall".into(),
        subtitle: "the delves' best this season".into(),
        footer: vec!["[B] next board   [E]/[ESC] leave".into()],
        ..default()
    };
    let tab = tab % (boards.delves.len() * 2).max(1);
    let Some(delve) = boards.delves.get(tab / 2) else {
        v.footer = vec!["[E]/[ESC] leave".into()];
        v.detail = vec!["The Wall is dark just now. Leave and come back to read it again.".into()];
        return v;
    };
    v.nav = boards
        .delves
        .iter()
        .flat_map(|d| {
            let name = d.name.trim_start_matches("The ");
            [format!("{name}: depth"), format!("{name}: speed")]
        })
        .zip(DELVE_TABS)
        .enumerate()
        .map(|(i, (label, action))| CounterTab::tab(label, i == tab, action))
        .collect();
    v.nav.push(CounterTab::legend(format!("Season {}", boards.season), false));
    let fastest = tab % 2 == 1;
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
            let mut describe = vec![format!("{}: {}", e.username, score(e))];
            describe.push(if e.group_size > 1 {
                format!("Went down as a group of {}", e.group_size)
            } else {
                "Went down solo".to_string()
            });
            if !party.is_empty() {
                describe.push(format!("Party: {}", party.join(", ")));
            }
            CounterRow::new(
                e.rank.to_string(),
                format!("{} - {} ({})", e.username, score(e), group_words(e.group_size)),
            )
            .saying(describe)
            .committed_by("Close")
        })
        .collect();
    v.detail.push(match &standings.you {
        Some(e) => format!("You are #{}: {} ({}).", e.rank, score(e), group_words(e.group_size)),
        None if fastest => "You have not finished it this season.".into(),
        None => "You have not cleared a floor of it this season.".into(),
    });
    v.detail.push("Press a name to see their party.".into());
    v
}

fn vanguard_view(board: &VanguardBoardData) -> CounterView {
    let mut v = CounterView {
        title: "The Vanguard Wall".into(),
        subtitle: "who got deepest this season".into(),
        footer: vec!["[E]/[ESC] leave".into()],
        ..default()
    };
    if !board.loaded {
        v.detail = vec!["The Vanguard Wall flickers awake...".into()];
        return v;
    }
    v.nav = vec![CounterTab::legend(format!("Season {}", board.season), true)];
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
            CounterRow::new(e.rank.to_string(), format!("{} — d{}", e.username, e.max_distance))
                .saying(describe)
                // Reading only: there is nothing to do to somebody else's posting.
                .committed_by("Close")
        })
        .collect();
    v.detail = vec![
        match board.you {
            Some(rank) => format!("You are #{rank}."),
            None => "You are uncarved.".into(),
        },
        "Press a name to read how that run went.".into(),
    ];
    v
}

/// The Bounty Board as a counter: every posted hunt, what it wants, how far along you
/// are, and what it pays (AD-4).
///
/// A finished hunt is a row you can press; everything else states its progress. The
/// numbers are all the server's — the panel never computes a reward or a completion.
pub(crate) fn hunts_view(board: &HuntBoardData) -> CounterView {
    // ⚠️ **THE DEN HAD NO DOOR.** This side used to show `Hunts` and a claim count and no
    // `Bounties` chip at all, so the only way to reach the board's other half was `[B]` —
    // a key printed in the footer of the side you were already on. A counter with two
    // sides names both of them.
    //
    // ABOVE the early returns, deliberately: a board that is bare or still loading is
    // exactly when you want to look at the other half, and a nav built after them would
    // leave those two frames with no way across but a key nobody was told about.
    let mut v = CounterView {
        title: "The Bounty Board".into(),
        subtitle: "go and do these; claim the reward here".into(),
        footer: vec!["[1]-[8] claim   [E]/[ESC] leave".into()],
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
    v.nav.push(CounterTab::legend(
        if claimable > 0 { format!("{claimable} to claim") } else { "nothing to claim".into() },
        false,
    ));
    if board.hunts.is_empty() {
        v.detail = vec!["The board is bare.".into()];
        return v;
    }
    if board.hunts.iter().any(|h| h.reward_gear) {
        v.footer.insert(0, "* also pays a piece of gear".into());
    }
    v.rows = board
        .hunts
        .iter()
        .enumerate()
        .map(|(i, h)| {
            let state = if h.claimed {
                " - paid".to_string()
            } else if h.claimable {
                " - CLAIM".to_string()
            } else if !h.accepted {
                " - not taken".to_string()
            } else {
                format!(" {}/{}", h.progress, h.target)
            };
            let mark = if h.reward_gear { " *" } else { "" };
            let mut describe = vec![h.objective.clone()];
            if !h.where_to_look.is_empty() {
                describe.push(h.where_to_look.clone());
            }
            let mut reward = format!("Pays {}c", h.reward_chits);
            if h.reward_material_qty > 0 && !h.reward_material.is_empty() {
                reward.push_str(&format!(
                    ", {} {}",
                    h.reward_material_qty,
                    crate::icons::display_name(&h.reward_material)
                ));
            }
            if h.reward_gear {
                reward.push_str(" and a piece of gear");
            }
            describe.push(reward);
            describe.push(if h.claimed {
                "Already paid.".to_string()
            } else if !h.accepted {
                "You have not taken this one - nothing you do counts toward it yet."
                    .to_string()
            } else {
                format!("Taken. {}/{}", h.progress, h.target)
            });
            describe.push(h.blurb.clone());
            // Only eight rows have a number key; held world hunts can push past that.
            let key = if i < 8 { (i + 1).to_string() } else { String::new() };
            let row = CounterRow::new(key, format!("{}{mark}{state}", h.name))
                .cursor(i == board.cursor)
                .saying(describe)
                .committed_by(if h.claimed {
                    "Paid"
                } else if h.claimable {
                    "Claim"
                } else if !h.accepted {
                    "Accept"
                } else {
                    "Close"
                });
            if h.claimed {
                row.dim()
            } else {
                row
            }
        })
        .collect();
    if let Some(h) = board.hunts.get(board.cursor) {
        let mut reward = format!("Pays {}c", h.reward_chits);
        if h.reward_material_qty > 0 && !h.reward_material.is_empty() {
            reward.push_str(&format!(
                ", {} {}",
                h.reward_material_qty,
                crate::icons::display_name(&h.reward_material)
            ));
        }
        // The piece is the reason to work a deep hunt, so it is on the row's own line
        // rather than buried at the end of the price.
        if h.reward_gear {
            reward.push_str(" and a piece of gear");
        }
        v.detail = vec![h.objective.clone(), reward];
        if !h.where_to_look.is_empty() {
            v.detail.push(h.where_to_look.clone());
        }
        v.detail.push(h.blurb.clone());
    }
    v
}

/// The Den's side of the Bounty Board: the contracts with your name on them (AD-4).
///
/// A felled mark is a row you can press; a standing one states where it is and how long is
/// left. This is the one place a bounty is paid, which is why the menu's Quests column is
/// reading-only.
pub(crate) fn bounty_view(board: &BountyData) -> CounterView {
    let mut v = CounterView {
        title: "The Bounty Board".into(),
        subtitle: "the Den's contracts, with your name on them".into(),
        footer: vec!["[1]-[8] claim   [B] posted hunts   [E]/[ESC] leave".into()],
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
    let ready = board.active.iter().filter(|b| b.state == "completed").count();
    v.nav.push(CounterTab::legend(
        if ready > 0 {
            format!("{ready} to claim")
        } else {
            format!("rank {} - {}", board.rank, board.rank_title)
        },
        false,
    ));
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
            let row = CounterRow::new(
                (i + 1).to_string(),
                format!("{}{}", b.mark_name, if done { " - CLAIM" } else { "" }),
            );
            if done {
                row
            } else {
                row.dim()
            }
        })
        .collect();
    let head = board.active.first();
    if let Some(b) = head {
        v.detail = vec![
            b.where_to_look.clone(),
            format!("Pays {}c and {} rank XP", b.reward_chits, b.reward_rank_xp),
        ];
    }
    if !board.notice.is_empty() {
        v.detail.push(board.notice.clone());
    }
    v.detail.push(format!(
        "Hunter rank {} - {}. {} XP to the next.",
        board.rank, board.rank_title, board.rank_xp_to_next
    ));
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
        city.notice = format!("took {}.", h.name);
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
        "quench" => craft.catalyze = !craft.catalyze,
        "bench_next" => {
            if !inv.gear.is_empty() {
                craft.bench = (craft.bench + 1) % inv.gear.len();
            }
        }
        "forge" => {
            // The anvil takes REFINED stock, so pick the best the Vault holds rather
            // than making the player name it; same for the trophy if a quench is armed.
            match best_stock(inv, meld_proto::materials::MaterialClass::Refined) {
                Some(material) => {
                    let catalyst = craft
                        .catalyze
                        .then(|| best_stock(inv, meld_proto::materials::MaterialClass::Trophy))
                        .flatten();
                    if craft.catalyze && catalyst.is_none() {
                        craft.last = "no trophy in the Vault to quench it in".to_string();
                    } else {
                        let slot = FORGE_SLOTS[craft.slot];
                        craft.last = format!("forging a {slot}...");
                        net.0.forge(slot.to_string(), material, catalyst);
                    }
                }
                None => {
                    craft.last = "the anvil needs refined stock - smelt an ore first".to_string();
                }
            }
        }
        // Both services go over the REALTIME channel rather than straight to HTTP,
        // because smithing is a heat now: the server answers with a bar to strike and
        // grades the blows. The HTTP endpoints stay for API callers.
        "repair" => match bench_gear(craft, inv) {
            Some(g) => {
                craft.last = format!("heating {}...", g.name);
                net.0.send(ClientCmd::SmithRequest {
                    entity_id: String::new(),
                    gear_id: g.gear_id.clone(),
                    service: "repair".into(),
                    material: String::new(),
                    recipe: String::new(),
                });
            }
            None => craft.last = "nothing on the bench".to_string(),
        },
        "reroll" => {
            let piece = bench_gear(craft, inv).map(|g| (g.gear_id.clone(), g.name.clone()));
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

/// The Forge & Alembic: the recipe book with the cursor on one row, then the anvil and the
/// bench as rows of their own. The server owns every gate, so a locked row says the level it
/// wants and an unaffordable one says what it is missing — before a keypress is spent on it.
///
/// The whole book fits in `main` now rather than a five-row window, because a column has
/// height where a status line had none.
pub(crate) fn craft_view(craft: &CraftData, inv: &InventoryData) -> CounterView {
    let mut v = CounterView {
        title: "The Forge & Alembic".into(),
        subtitle: "brew, smelt, forge, mend".into(),
        // Legends, not tabs: all three sections are in `main` at once, so there is nothing
        // to turn around to. `UX-12` left these spawned as dead buttons.
        // The two SIDES are real tabs; the workbench headings beside them stay legends,
        // because all three of those sections are in `main` at once and there is nothing to
        // turn around to (`UX-12` left them spawned as dead buttons).
        nav: vec![
            CounterTab::tab("Workshop", !craft.repair_tab, "workshop"),
            CounterTab::tab("Repair", craft.repair_tab, "repair_tab"),
            CounterTab::legend("Recipes  up/down", false),
            CounterTab::legend("Anvil  S C F", false),
            CounterTab::legend("Bench  left/right R", false),
        ],
        footer: vec!["ENTER craft   [E]/[ESC] leave".into()],
        ..default()
    };
    if !craft.loaded {
        v.detail = vec!["The Forge & Alembic are warming up...".into()];
        return v;
    }
    if craft.repair_tab {
        repair_side(&mut v, craft, inv);
        return v;
    }
    let held = |kind: &str| -> i32 {
        inv.materials.iter().find(|(k, _)| k == kind).map_or(0, |(_, q)| *q)
    };
    if craft.recipes.is_empty() {
        v.detail = vec!["No recipes known.".into()];
    }
    for (i, r) in craft.recipes.iter().enumerate() {
        let short = r.inputs.iter().any(|(kind, need)| held(kind) < *need);
        let gate = if !r.craftable {
            format!("  (needs {} {})", r.skill, r.required_level)
        } else if short {
            "  (short)".to_string()
        } else {
            String::new()
        };
        let output = meld_proto::consumables::recipe(&r.recipe)
            .map_or_else(|| r.recipe.clone(), |d| d.output.to_string());
        // What the thing you are about to MAKE does. A recipe row named its inputs and its
        // skill and never once said what came out of it, so the book read as a list of costs.
        let mut describe = vec![format!("Makes {} x{}.", crate::icons::display_name(&output), r.output_quantity)];
        if let Some(def) = meld_proto::consumables::consumable(&output) {
            describe.push(def.description.to_string());
        }
        describe.push(format!("{} line.", r.skill));
        for (kind, need) in &r.inputs {
            describe.push(format!(
                "  {}/{need} {}",
                held(kind),
                crate::icons::display_name(kind)
            ));
        }
        if !r.craftable {
            describe.push(format!("Locked until {} {}.", r.skill, r.required_level));
        } else if short {
            describe.push("You are short of a material.".into());
        }
        let row = CounterRow::new(
            String::new(),
            format!("{} x{}{gate}", r.name, r.output_quantity),
        )
        .cursor(i == craft.cursor)
        .of(output)
        .saying(describe)
        // One batch at a time, and a confirm in front of it: forging used to fire on the
        // press and spend the materials before the player had read the row.
        .committed_by(if r.skill == "forging" { "Forge" } else { "Brew" });
        v.rows.push(if r.craftable && !short { row } else { row.dim() });
    }
    let stock = best_stock(inv, meld_proto::materials::MaterialClass::Refined);
    let trophy = best_stock(inv, meld_proto::materials::MaterialClass::Trophy);
    let anvil = stock.as_deref().unwrap_or("nothing refined");
    let quench = if craft.catalyze { "on" } else { "off" };
    v.rows.push(
        CounterRow::new("S", format!("slot: {}", FORGE_SLOTS[craft.slot])).flipping("slot"),
    );
    // On the LABEL, not in a description: a switch acts on the press, so its detail column
    // is never drawn and anything written there would be text no player can reach.
    v.rows.push(
        CounterRow::new(
            "C",
            match (craft.catalyze, &trophy) {
                (true, Some(t)) => {
                    format!("quench: on - {}", crate::icons::display_name(t))
                }
                (true, None) => "quench: on - no trophy in the Vault".to_string(),
                (false, _) => format!("quench: {quench}"),
            },
        )
        .flipping("quench"),
    );
    // ⚠️ **THE ANVIL USED TO READ AS LIVE WITH NOTHING ON IT.** The row was always
    // `enabled`, so an empty Vault got a bright `[F] forge from nothing refined` and a
    // Forge button, and the only way to learn it could not work was to press it and read
    // the refusal. That is the shop's `(short)` rule applied one counter over: a cost you
    // cannot meet is a DECISION, and a control that cannot act must say so before it is
    // pressed. The refusal in `run_craft_action` stays — it is what answers the keyboard,
    // which has no greying to protect it — and the server still prices everything.
    let short = match (&stock, craft.catalyze, &trophy) {
        (None, _, _) => Some("the anvil needs refined stock - smelt an ore first"),
        (Some(_), true, None) => Some("a quench needs a trophy - take the quench off, or fell something"),
        _ => None,
    };
    let forge = CounterRow::new(
        "F",
        match short {
            Some(_) => format!("forge from {anvil}   (short)"),
            None => format!("forge from {anvil}"),
        },
    )
    .of(anvil)
    // No magnitudes: the costs are `[forge]` tunables and the client has no
    // balance.toml, so the server prices it and answers in its own words.
    .saying({
        let mut lines = vec![
            format!("Forge a {} from refined stock.", FORGE_SLOTS[craft.slot]),
            format!("The anvil would take {anvil}."),
            "Spends stock and chits; the Forging skill sets the tier.".into(),
        ];
        if let Some(why) = short {
            lines.push(why.to_string());
        }
        lines
    })
    .committed_by("Forge")
    .doing("forge");
    v.rows.push(if short.is_some() { forge.dim() } else { forge });
    // The bench is a ROW PER SERVICE, not one line advertising four keys. It read as a
    // status line because it WAS one, lifted from the field forge's strip — where the
    // player has no rows to tap — and pasted into a column, which left the smith's two
    // services reachable by keyboard alone.
    match bench_gear(craft, inv) {
        None => v.rows
            .push(CounterRow::new("left/right", "bench: nothing in the Vault to work on").dim()),
        Some(g) => {
            let ins = meld_proto::enums::Insurance::from_wire(&g.insurance);
            v.rows.push(
                CounterRow::new(
                    "left/right",
                    format!(
                        "bench: {} T{} {}  ({}/{} dur, {} affix)",
                        g.name,
                        g.tier,
                        ins.map(|i| i.label()).unwrap_or("?"),
                        g.max_durability,
                        g.base_max_durability,
                        g.affixes.len(),
                    ),
                )
                // Keyed by SLOT like every other gear row: the icon table answers for a
                // kind, and a piece's rolled NAME is not one.
                .of(g.slot.clone())
                .flipping("bench_next"),
            );
            let (rerollable, repairable) = bench_services(g);
            if rerollable {
                // Same rule as the anvil: a reroll with no refined stock in the Vault is
                // refused by `run_craft_action` before it ever reaches the wire, so the row
                // says so instead of looking live and then apologising.
                let have = stock.is_some();
                let row = CounterRow::new(
                    "R",
                    match have {
                        true => format!("reroll ({} stock)", g.reroll_cost),
                        false => format!("reroll ({} stock)   (short)", g.reroll_cost),
                    },
                )
                .saying({
                    let mut lines = vec![
                        "Another draw on this piece's affixes.".into(),
                        format!("Spends {} refined stock.", g.reroll_cost),
                    ];
                    if !have {
                        lines.push("Nothing refined in the Vault - smelt an ore first.".into());
                    }
                    lines
                })
                .committed_by("Reroll")
                .doing("reroll");
                v.rows.push(if have { row } else { row.dim() });
            }
            if repairable {
                v.rows.push(
                    CounterRow::new("P", "repair".to_string())
                        .saying(vec!["Buy back the durability a death chewed off.".into()])
                        .committed_by("Repair")
                        .doing("repair"),
                );
            }
            if !rerollable && !repairable {
                v.rows.push(CounterRow::new("", "nothing a smith can do with this").dim());
            }
        }
    }
    // The detail column belongs to whatever the cursor is on: which materials, how many of
    // each are already in the Vault, and what comes out. "1/2 dune_iron" is the whole
    // answer to "why is this row greyed out", and it needs room a status line never had.
    match craft.recipes.get(craft.cursor) {
        Some(r) => {
            v.detail.push(r.name.clone());
            v.detail.push(format!("Makes {} — {} line", r.output_quantity, r.skill));
            for (kind, need) in &r.inputs {
                v.detail.push(format!(
                    "  {}/{need} {}",
                    held(kind),
                    crate::icons::display_name(kind)
                ));
            }
            if !r.craftable {
                v.detail.push(format!("Locked until {} {}.", r.skill, r.required_level));
            }
        }
        None => v.detail.push(format!("{} chits", inv.chits)),
    }
    if !craft.last.is_empty() {
        v.detail.push(craft.last.clone());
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
    let pieces = repairable_gear(inv);
    if pieces.is_empty() {
        v.rows.push(
            CounterRow::new("", "nothing in the Vault takes a repair").dim(),
        );
        v.detail = vec![
            "A repair buys back the max durability a hero's death chews off.".into(),
            "Only INSURED gear erodes, so only insured gear can be mended.".into(),
        ];
        return;
    }
    for g in &pieces {
        let missing = (g.base_max_durability - g.max_durability).max(0);
        let row = CounterRow::new(
            "",
            format!(
                "{}  {}/{} dur{}",
                g.name,
                g.max_durability.max(0),
                g.base_max_durability,
                if g.max_durability <= 0 { "   BROKEN" } else { "" },
            ),
        )
        .of(g.slot.clone())
        .saying(vec![
            format!("Tier {} {}.", g.tier, g.slot.replace('_', " ")),
            format!("{missing} points of max durability missing."),
            if g.max_durability <= 0 {
                "Broken: it cannot be worn until it is mended.".into()
            } else {
                "Mending buys back what a death chewed off.".into()
            },
        ])
        .committed_by("Repair")
        .doing("repair_one");
        // Nothing to buy back is not a refusal worth hiding — the row stays readable and
        // only the commit stands down, the same as every other short row on this counter.
        v.rows.push(if missing > 0 { row } else { row.dim() });
    }
    if v.detail.is_empty() {
        v.detail = vec![format!("{} piece(s) a smith can mend.", pieces.len())];
    }
    let _ = craft;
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
            }),
            tab: 0,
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
        let v = shop_view(&shop, &inv, false);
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
        let v = shop_view(&shop, &InventoryData { chits: 35, loaded: true, ..Default::default() }, false);
        assert_eq!(v.rows[0].max_qty, 3, "35 chits buys three at 10c");
        assert!(v.rows[0].countable);

        // Rich enough to hit the server's cap.
        let v = shop_view(
            &shop,
            &InventoryData { chits: 100_000, loaded: true, ..Default::default() },
            false,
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
        let v = shop_view(&shop, &inv, true);
        let row = &v.rows[0];
        assert_eq!(row.verb, "Sell");
        assert_eq!(row.max_qty, 7, "you can sell what you hold");
        assert_eq!(row.unit_price, 4);
        assert!(
            row.describe.iter().any(|l| l.contains("You hold 7")),
            "a sell row should say what you have: {:?}",
            row.describe
        );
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
                delves: vec![delve("sunken_garden", "The Sunken Garden"), delve("underfold", "The Underfold")],
            }),
            ..Default::default()
        };
        let v = wall_view(&board);
        assert_eq!(v.nav.iter().filter(|t| t.action.is_some()).count(), 4);
        assert!(v.rows[0].label.contains("mara - floor 4 in"), "{}", v.rows[0].label);
        assert!(v.rows[0].label.ends_with("(group of 2)"), "{}", v.rows[0].label);
        assert!(v.detail.iter().any(|l| l.starts_with("You have not cleared a floor")));
        board.tab = 3;
        let v = wall_view(&board);
        assert!(v.rows.is_empty());
        assert!(v.detail.iter().any(|l| l.starts_with("Nobody has finished The Underfold")), "{:?}", v.detail);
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
            ("shop/buy", shop_view(&shop, &inv, false)),
            ("shop/sell", shop_view(&shop, &inv, true)),
            ("forge", craft_view(&craft, &inv)),
            ("wall", wall_view(&board)),
        ] {
            assert!(!v.title.is_empty(), "{name} has no title");
            assert!(!v.nav.is_empty(), "{name} has an empty nav column");
            assert!(!v.detail.is_empty(), "{name} has an empty detail column");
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
        const HANDLED: [&str; 6] =
            ["buy", "sell", "hunts", "bounties", "workshop", "repair_tab"];
        let mending = CraftData { loaded: true, repair_tab: true, ..Default::default() };
        for (name, v) in [
            ("shop/buy", shop_view(&shop, &inv, false)),
            ("shop/sell", shop_view(&shop, &inv, true)),
            ("forge", craft_view(&craft, &inv)),
            // The repair side draws its own nav, and a side reachable only from the other
            // side is exactly the shape that shipped the Den unreachable.
            ("forge/repair", craft_view(&mending, &inv)),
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
        // The Wall has nothing to turn around to, so it carries no chips at all.
        assert!(
            wall_view(&board).nav.iter().all(|t| t.action.is_none()),
            "the wall has a pressable nav chip and nowhere for it to go"
        );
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
        let craft = CraftData { loaded: true, repair_tab: true, ..Default::default() };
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
        assert!(text.contains("0/40") && text.contains("38/40"), "{text}");
        assert!(text.contains("BROKEN"), "a broken piece did not say so: {text}");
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
                    r.label
                );
            }
        }
    }

    #[test]
    fn the_shelf_prices_every_row_and_flags_what_you_cannot_afford() {
        let mut shop = ShopData::default();
        let mut inv = InventoryData::default();
        assert!(shop_view(&shop, &inv, false).flat().contains("unpacking"));

        shop.loaded = true;
        assert!(shop_view(&shop, &inv, false).flat().contains("nothing on the shelf"));

        shop.vendor = "The Apothecary".into();
        shop.items = vec![line("bloom_salve", "Bloom Salve", 25), line("town_portal", "Town Portal", 60)];
        inv.chits = 30;
        let text = shop_view(&shop, &inv, false).flat();
        assert!(text.contains("The Apothecary"), "{text}");
        assert!(text.contains("[1] Bloom Salve 25c"), "{text}");
        // 30 chits buys the salve but not the portal, and the row says so BEFORE the
        // player spends a keypress on it.
        assert!(!text.contains("Bloom Salve 25c (short)"), "{text}");
        assert!(text.contains("Town Portal 60c (short)"), "{text}");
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
        assert!(text.contains("(short)"), "{text}");
        // A locked row names the level rather than just refusing later.
        assert!(text.contains("needs alchemy 9"), "{text}");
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
        let salve = view.rows.iter().find(|r| r.label.starts_with("Bloom Salve")).unwrap();
        assert!(salve.enabled, "a stocked, unlocked recipe is not greyed: {salve:?}");
        assert!(!salve.label.contains("(short)"), "{salve:?}");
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
            recipes: vec![recipe("Bloom Salve", 1, true, &[("bloom_herb", 2)])],
            ..Default::default()
        };
        let text = craft_view(&craft, &inv).flat();
        assert!(text.contains("nothing refined"), "the anvil should say it is empty: {text}");
        assert!(text.contains("[F] forge from"), "{text}");
        assert!(text.contains("[S] slot: main_hand"), "{text}");
        assert!(text.contains("[C] quench: off"), "{text}");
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
        let empty = shop_view(&shop, &inv, true).flat();
        assert!(empty.contains("nothing in the Vault it wants"), "{empty}");
        assert!(shop_view(&shop, &inv, true).rows.is_empty(), "no rows to press");

        inv.chits = 12;
        inv.materials = vec![
            ("bloom_herb".to_string(), 4),
            ("bog_ichor".to_string(), 2),
            ("mystery_rock".to_string(), 9), // not a material the Broker quotes
        ];
        let text = shop_view(&shop, &inv, true).flat();
        assert!(text.contains("The Broker"), "{text}");
        // Richest first, with the stack you hold and the price each.
        assert!(text.contains("[1] Bog Ichor x2 @66c"), "{text}");
        assert!(text.contains("[2] Bloom Herb x4 @5c"), "{text}");
        // A price for something you do not carry is noise.
        assert!(!text.to_lowercase().contains("mystery"), "{text}");
        // And the way back is on the row.
        assert!(text.contains("[B] buy instead"), "{text}");
        assert!(sellable(&shop, &inv).len() == 2);

        // The buy side advertises the other half too.
        shop.items = vec![line("bloom_salve", "Bloom Salve", 25)];
        assert!(shop_view(&shop, &inv, false).flat().contains("[B] sell"));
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
        }
    }

    #[test]
    fn the_bench_names_the_piece_it_would_work_on_and_wraps_around_the_vault() {
        let mut craft = CraftData { loaded: true, ..Default::default() };
        craft.recipes = vec![recipe("Bloom Salve", 1, true, &[("bloom_herb", 2)])];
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
        assert!(text.contains("6/10 dur"), "{text}");
        assert!(text.contains("[R] reroll"), "{text}");
        assert!(text.contains("[P] repair"), "{text}");
        // The reroll names the stock it eats, which is the server's number for THIS
        // piece's tier — a deep item costs more to re-draw than a starter blade.
        assert!(text.contains("[R] reroll (5 stock)"), "{text}");

        // The cursor is taken modulo the Vault, so a stale index left by a smaller
        // Vault (a piece sold, or lost on a death) can never index out of range.
        craft.bench = 1;
        assert_eq!(bench_gear(&craft, &inv).unwrap().name, "Issued Cuirass");
        craft.bench = 6;
        assert_eq!(bench_gear(&craft, &inv).unwrap().name, "Worn Warblade");
    }

    /// EVERY row the Forge draws past its recipe book has to name what it does, because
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
            for (i, r) in view.rows.iter().enumerate().skip(craft.recipes.len()) {
                assert!(
                    r.action.is_some() || !r.enabled,
                    "row {i} ({:?}) is pressable and resolves to nothing",
                    r.label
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
        for key in ["S", "C", "left/right"] {
            assert!(by_key(key).instant, "[{key}] is a switch and should not want a confirm");
        }
        for (key, verb) in [("F", "Forge"), ("R", "Reroll"), ("P", "Repair")] {
            let row = by_key(key);
            assert!(!row.instant, "[{key}] spends something and must be confirmed");
            assert_eq!(row.verb, verb, "[{key}] commits under the wrong word");
        }

        // And the switches really do move the state the view is built from.
        let net = NetRes(crate::net::start("http://127.0.0.1:1".into()));
        let mut craft = craft;
        run_craft_action(&net, &mut craft, &inv, "slot");
        assert_eq!(craft.slot, 1, "[S] did not cycle the slot the anvil would make");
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
        let craft = CraftData { loaded: true, recipes: vec![], ..Default::default() };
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
            assert!(row.label.contains("(short)"), "[{key}] is grey and will not say why: {}", row.label);
            assert!(
                row.describe.iter().any(|l| l.contains("smelt an ore")),
                "[{key}] does not say what would fix it: {:?}",
                row.describe
            );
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
        let armed = CraftData { loaded: true, catalyze: true, recipes: vec![], ..Default::default() };
        let row = craft_view(&armed, &stocked)
            .rows
            .into_iter()
            .find(|r| r.key == "F")
            .expect("the forge has no [F] row");
        assert!(!row.enabled, "the anvil reads as live with a quench it cannot pour");
        assert!(
            row.describe.iter().any(|l| l.contains("quench needs a trophy")),
            "{:?}",
            row.describe
        );
    }

    // A smith's two services do not apply to every tier, and a key that is certain to
    // be refused is worse than no key at all. Repair buys back max durability, which
    // only INSURED gear ever loses; a reroll on ephemeral gear would burn with it on
    // the walk home. Asked of the ROWS, because the rows are what a player presses —
    // the strip this used to read is the field forge's, one scene over.
    #[test]
    fn the_bench_offers_only_the_service_the_tier_can_take() {
        let craft = CraftData { loaded: true, recipes: vec![], ..Default::default() };
        let rows = |inv: &InventoryData| -> String { craft_view(&craft, inv).flat() };
        let mut inv = InventoryData {
            gear: vec![bench_piece_of("insured", 2, "g", "Wearing Blade", 8, 12)],
            ..Default::default()
        };
        let insured = rows(&inv);
        assert!(insured.contains("Insured"), "{insured}");
        assert!(insured.contains("[R] reroll (7 stock)"), "{insured}");
        assert!(insured.contains("[P] repair"), "{insured}");

        // Standard never degrades, so there is nothing to mend — but it is yours, so
        // it is worth re-drawing.
        inv.gear = vec![bench_piece_of("standard", 0, "g", "Issued Blade", 20, 20)];
        let standard = rows(&inv);
        assert!(standard.contains("[R] reroll (3 stock)"), "{standard}");
        assert!(!standard.contains("[P] repair"), "{standard}");

        // Ephemeral burns on the walk home: neither service is worth a chit.
        inv.gear = vec![bench_piece_of("ephemeral", 4, "g", "Cinderglass Edge", 30, 30)];
        let ephemeral = rows(&inv);
        assert!(!ephemeral.contains("[R] reroll"), "{ephemeral}");
        assert!(!ephemeral.contains("[P] repair"), "{ephemeral}");
        assert!(ephemeral.contains("nothing a smith can do"), "{ephemeral}");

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
        let text = shop_view(&shop, &inv, false).flat();
        // Items keep [1]-[4]; gear starts on the key after them, so a row's number
        // never moves when the shelf is short.
        assert!(text.contains("[1] Bloom Salve"), "{text}");
        assert!(text.contains("[5] Issued Warblade"), "{text}");
        // What the piece DOES is on the row — a price with no stat is not a decision.
        assert!(text.contains("+3 atk"), "{text}");
        assert!(text.contains("Requisition"), "{text}");
        assert!(!text.contains("Warblade +3 atk 220c (short)"), "300 chits covers it: {text}");

        // …and when it does not, the row says so before a keypress is spent.
        inv.chits = 10;
        assert!(shop_view(&shop, &inv, false).flat().contains("220c (short)"));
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


/// Marks the Drill Yard panel root, so it can be despawned when the yard closes.
#[derive(Component)]
pub(crate) struct PartyPanelRoot;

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

/// The label inside a slot button (kept in sync by [`party_panel_refresh`]).
#[derive(Component)]
pub(crate) struct PartySlotLabel(pub usize);

/// The portrait on a party slot card.
#[derive(Component)]
pub(crate) struct PartySlotSprite(pub usize);

/// A slot card's hero name — the editable one, not the class.
#[derive(Component)]
pub(crate) struct PartySlotHeroName(pub usize);

/// The portrait on a palette class card.
#[derive(Component)]
pub(crate) struct PartyClassSprite(pub &'static str);

/// The detail panel's parts, filled from [`CityUi::yard_focus`].
#[derive(Component)]
pub(crate) struct YardDetailSprite;
#[derive(Component)]
pub(crate) struct YardDetailName;
#[derive(Component)]
pub(crate) struct YardDetailRole;
#[derive(Component)]
pub(crate) struct YardDetailKit;

/// One segment of one 0..5 stat bar in the detail panel.
#[derive(Component)]
pub(crate) struct YardStatFill {
    pub stat: u8,
    pub seg: u8,
}

/// Click to start renaming the hero in this slot. It carries the slot rather than acting
/// on the cursor: with the class palette behind a modal, "click the hero then click
/// Rename" would mean opening the picker and cancelling out of it to rename anybody.
#[derive(Component)]
pub(crate) struct YardRenameButton(pub usize);

#[derive(Component)]
pub(crate) struct YardGearButton(pub usize);

/// The party column's status line — what to do, or what the rename you are in the middle
/// of expects next.
#[derive(Component)]
pub(crate) struct YardRenameText;

/// The heading over the name field, which says whether the field is naming the next SAVE
/// or renaming a party you already have.
#[derive(Component)]
pub(crate) struct LoadoutNameLabel;

/// Marks the class picker's root, so it can be despawned when the picker closes.
#[derive(Component)]
pub(crate) struct PartyPickerRoot;

/// Dismiss the class picker without choosing.
#[derive(Component)]
pub(crate) struct PartyPickerCancel;

/// One framed card: a portrait over a label, optionally with a second line under it.
/// Shared by the four party slots and the class palette, so a hero you have and a
/// class you could field are literally the same object at two sizes.
#[allow(clippy::too_many_arguments)]
fn yard_card(
    parent: &mut ChildSpawnerCommands,
    sprite: Handle<Image>,
    label: &str,
    sub: &str,
    w: f32,
    tags: impl Bundle,
    sprite_tag: impl Bundle,
    label_tag: impl Bundle,
    sub_tag: impl Bundle,
) {
    parent
        .spawn((
            Button,
            tags,
            Node {
                border_radius: BorderRadius::all(Val::Px(10.0)),
                width: Val::Px(w),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: Val::Px(3.0),
                padding: UiRect::all(Val::Px(8.0)),
                border: UiRect::all(Val::Px(2.0)),
                ..default()
            },
            BorderColor::all(glass::EDGE),
            BackgroundColor(glass::GLASS_DEEP),
        ))
        .with_children(|c| {
            c.spawn((
                ImageNode::new(sprite),
                sprite_tag,
                Node { width: Val::Px(w * 0.86), height: Val::Px(w * 0.86), ..default() },
            ));
            c.spawn((
                Text::new(label.to_string()),
                label_tag,
                TextFont { font_size: FontSize::Px(17.0), ..default() },
                TextColor(Color::srgb(0.92, 0.94, 1.0)),
            ));
            c.spawn((
                Text::new(sub.to_string()),
                sub_tag,
                TextFont { font_size: FontSize::Px(13.0), ..default() },
                TextColor(Color::srgb(0.6, 0.65, 0.8)),
            ));
        });
}

/// Build (or tear down) the Drill Yard's party panel as `city.party_open` flips.
///
/// Spawned rather than drawn into the shared HUD line so the slots and classes are
/// real buttons — mustering a party is pointing at heroes, not memorising [1]-[4].
///
/// **THE PARTY IS THE MAIN COLUMN, AND THE ROSTER IS A DIALOG.** The first cut put the
/// four heroes in the 1/6 nav and the whole class palette in `main`, which had it exactly
/// backwards: the thing this screen is *about* is the party you are taking down, and it
/// was the smallest thing on it — four 38px portraits in a sixth of the window — while
/// ten classes you are not currently choosing between took half. Now `main` holds four
/// big cards and picking a class is a modal you open by clicking the hero it is for, so
/// the palette costs nothing until you actually want it. The saved parties move into the
/// nav, which is what a nav is for everywhere else in this game: a list you scroll.
#[allow(clippy::too_many_arguments)]
pub(crate) fn party_panel(
    mut commands: Commands,
    mut city: ResMut<CityUi>,
    unlocks: Res<UnlocksRes>,
    session: Res<Session>,
    hero_names: Res<AccountHeroNames>,
    wa: Option<Res<WorldAssets>>,
    loadouts: Res<LoadoutData>,
    existing: Query<Entity, With<PartyPanelRoot>>,
    mut was_open: Local<bool>,
    mut shown: Local<(usize, usize, i64)>,
) {
    // Rebuild when the yard opens/closes OR when the saved list changes, so a save or
    // delete is reflected without closing and reopening the panel.
    //
    // The unlock set is in that signature too, because the panel can OPEN before it
    // has arrived: `prompt_party_if_unset` fires as soon as the hero roster loads,
    // and a palette built a moment earlier would offer the Explorer alone and keep
    // offering it for as long as the panel stayed up — a player looking straight at
    // a class they own and cannot pick.
    // Keyed on the NAMES rather than the count, because the two edits that do not change
    // the count are exactly the two that looked broken: saving over an existing name, and
    // renaming one. Both left `len()` identical, so the panel never rebuilt and the player
    // watched a list that had already changed underneath them do nothing.
    let names: i64 = loadouts.list.iter().fold(0i64, |acc, l| {
        // Order-sensitive so a re-ordered list rebuilds too (the server returns
        // newest-touched first, so a save bumps a row up).
        l.name.bytes().fold(acc.rotate_left(7), |h, c| h.wrapping_mul(31) ^ i64::from(c))
    });
    let sig = (loadouts.list.len(), unlocks.owned.len(), unlocks.party_slots as i64 ^ names);
    if city.party_open == *was_open && (!city.party_open || sig == *shown) {
        return;
    }
    // Opening or closing the yard ends any name edit in progress, HERE rather than at the
    // five places that write `party_open`: the panel owns the field, so a new way in or out
    // of the yard cannot leave a rename armed at a party the player is no longer looking
    // at. Same rule the picker's own panel states one system down.
    if city.party_open != *was_open {
        city.loadout_rename = None;
        city.loadout_name.clear();
    }
    *was_open = city.party_open;
    *shown = sig;
    for e in &existing {
        commands.entity(e).despawn();
    }
    if !city.party_open {
        return;
    }
    let slots = (unlocks.party_slots.max(1) as usize).min(4);
    let sprite = |key: &str| -> Handle<Image> {
        wa.as_ref().map(|w| w.class_portrait(key)).unwrap_or_default()
    };
    let focus = class_info(if city.yard_focus.is_empty() {
        session.party.first().map(|s| s.as_str()).unwrap_or("explorer")
    } else {
        city.yard_focus.as_str()
    });
    // ⚠️ **THE THREE-COLUMN CONVENTION, BECAUSE THIS PANEL WAS CONTENT-SIZED.** Every
    // element sat in one centred auto-width column, so the whole screen re-measured every
    // time the detail text changed — and the detail text changes on hover. Picking a class
    // moved the classes. `glass::columns()` is fixed fractions of the WINDOW, and every
    // column's slot is spawned whether or not it has anything in it, so nothing here can
    // shift sideways again.
    //
    // nav = the parties you have saved, a list you scroll.
    // main = the party you are taking down, four cards you can actually see.
    // detail = what the class you are looking at IS.
    commands
        .spawn((
            PartyPanelRoot,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                row_gap: Val::Px(10.0),
                ..default()
            },
            BackgroundColor(glass::SCRIM),
        ))
        .with_children(|p| {
            p.spawn((
                Text::new("THE DRILL YARD"),
                TextFont { font_size: FontSize::Px(30.0), ..default() },
                TextColor(glass::TITLE),
            ));
            // FIXED HEIGHT, because the detail column describes whatever the cursor is on
            // and the row was as tall as its tallest column: every hover re-measured the row,
            // and a vertically-centred row moves EVERY column when it does — including the
            // cards you are pointing at. Reported as the party bouncing around as you
            // highlight it. Each column scrolls its own overflow instead.
            p.spawn(glass::columns_fixed(Val::Vh(76.0))).with_children(|cols| {
                // ── NAV: the parties you have already mustered. A loadout is a thing you
                // pick off a list, which is what the nav column is everywhere else.
                cols.spawn(glass::column(glass::COL_NAV)).with_children(|nav| {
                    nav.spawn(glass::text("SAVED PARTIES", 13.0, glass::DIM));
                    if loadouts.list.is_empty() {
                        nav.spawn(glass::text(
                            "none yet \u{2014} muster one and save it",
                            12.0,
                            Color::srgb(0.45, 0.48, 0.58),
                        ));
                    }
                    for l in &loadouts.list {
                        nav.spawn((
                            Button,
                            LoadoutLoadButton(l.name.clone()),
                            glass::row_chip(false),
                        ))
                        .with_children(|b| {
                            b.spawn(Node {
                                flex_direction: FlexDirection::Column,
                                row_gap: Val::Px(1.0),
                                ..default()
                            })
                            .with_children(|t| {
                                t.spawn(glass::text(l.name.clone(), 14.0, glass::TEXT));
                                let comp = l
                                    .classes
                                    .iter()
                                    .map(|c| class_info(c).name)
                                    .collect::<Vec<_>>()
                                    .join(" / ");
                                t.spawn(glass::text(comp, 11.0, glass::DIM));
                            });
                        });
                        nav.spawn(Node {
                            flex_direction: FlexDirection::Row,
                            column_gap: Val::Px(6.0),
                            margin: UiRect::bottom(Val::Px(4.0)),
                            ..default()
                        })
                        .with_children(|row| {
                            row.spawn((
                                Button,
                                LoadoutRenameButton(l.name.clone()),
                                glass::chip_sized(false, Val::Px(74.0)),
                            ))
                            .with_children(|b| {
                                b.spawn(glass::text("rename", 12.0, Color::srgb(0.78, 0.82, 0.95)));
                            });
                            // Forgetting a saved party is the one irreversible thing on
                            // this screen, so it lights RED rather than blue.
                            row.spawn((
                                Button,
                                LoadoutDeleteButton(l.name.clone()),
                                glass::chip_sized_warn(false, Val::Px(34.0)),
                            ))
                            .with_children(|b| {
                                b.spawn(glass::text("x", 13.0, Color::srgb(0.9, 0.6, 0.6)));
                            });
                        });
                    }
                    nav.spawn(glass::divider());
                    // The field does two jobs and has to say which one, or "rename" and
                    // "Save this party" are two buttons pointed at one anonymous box.
                    nav.spawn((
                        Text::new("NAME"),
                        LoadoutNameLabel,
                        TextFont { font_size: FontSize::Px(12.0), ..default() },
                        TextColor(glass::DIM),
                    ));
                    // A real FIELD: the focused edge every other typable box in the game
                    // has, and the caret below blinks in it.
                    //
                    // ⚠️ **ITS HEIGHT IS FIXED, AND THAT IS THE WHOLE BUG.** The caret is
                    // "|" for half a cycle and "" for the other half, so an EMPTY field's
                    // text node had no glyphs at all every other half-second — it collapsed
                    // to zero height, the box shut around it, and the whole panel re-flowed
                    // underneath. Reported as the name box opening and closing in time with
                    // the cursor. A field is a fixed shape whatever is (or is not) in it.
                    nav.spawn((
                        Node {
                            border_radius: BorderRadius::all(Val::Px(5.0)),
                            width: Val::Percent(100.0),
                            height: Val::Px(30.0),
                            align_items: AlignItems::Center,
                            padding: UiRect::axes(Val::Px(8.0), Val::Px(0.0)),
                            border: UiRect::all(Val::Px(1.0)),
                            ..default()
                        },
                        BorderColor::all(glass::EDGE),
                        BackgroundColor(glass::GLASS_DEEP),
                    ))
                    .with_children(|f| {
                        f.spawn((
                            Text::new(String::new()),
                            LoadoutNameText,
                            TextFont { font_size: FontSize::Px(13.0), ..default() },
                            TextColor(glass::TEXT),
                        ));
                    });
                    nav.spawn((Button, LoadoutSaveButton, glass::row_chip(false))).with_children(
                        |b| {
                            b.spawn(glass::text("Save this party", 13.0, glass::TEXT));
                        },
                    );
                });

                // ── MAIN: the party itself, big enough to read. A locked slot is DRAWN
                // rather than omitted, so the roster you are working toward is legible
                // instead of a list that stops short.
                cols.spawn(glass::column(glass::COL_MAIN)).with_children(|main| {
                    main.spawn(glass::text("YOUR PARTY", 13.0, glass::DIM));
                    main.spawn((
                        Text::new("Click a hero to choose their class.".to_string()),
                        YardRenameText,
                        TextFont { font_size: FontSize::Px(12.0), ..default() },
                        TextColor(glass::DIM),
                    ));
                    main.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        column_gap: Val::Px(10.0),
                        row_gap: Val::Px(10.0),
                        flex_wrap: FlexWrap::Wrap,
                        justify_content: JustifyContent::Center,
                        margin: UiRect::top(Val::Px(6.0)),
                        ..default()
                    })
                    .with_children(|row| {
                        for i in 0..4 {
                            if i >= slots {
                                yard_locked_card(row, i);
                                continue;
                            }
                            let cls =
                                session.party.get(i).cloned().unwrap_or_else(|| "explorer".into());
                            let name = hero_names
                                .names
                                .get(i)
                                .cloned()
                                .filter(|n| !n.is_empty())
                                .unwrap_or_else(|| format!("Hero {}", i + 1));
                            row.spawn(Node {
                                flex_direction: FlexDirection::Column,
                                align_items: AlignItems::Center,
                                row_gap: Val::Px(5.0),
                                ..default()
                            })
                            .with_children(|cell| {
                                yard_card(
                                    cell,
                                    sprite(&cls),
                                    &name,
                                    class_info(&cls).name,
                                    SLOT_CARD_W,
                                    PartySlotButton(i),
                                    PartySlotSprite(i),
                                    PartySlotHeroName(i),
                                    PartySlotLabel(i),
                                );
                                cell.spawn((
                                    Button,
                                    YardGearButton(i),
                                    glass::chip_sized(false, Val::Px(SLOT_CARD_W)),
                                ))
                                .with_children(|b| {
                                    b.spawn(glass::text("gear", 12.0, glass::TEXT));
                                });
                                cell.spawn((
                                    Button,
                                    YardRenameButton(i),
                                    glass::chip_sized(false, Val::Px(SLOT_CARD_W)),
                                ))
                                .with_children(|b| {
                                    b.spawn(glass::text("rename", 12.0, glass::DIM));
                                });
                            });
                        }
                    });
                    main.spawn(glass::text(
                        format!("{slots} of 4 slots earned"),
                        12.0,
                        glass::DIM,
                    ));
                    main.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        justify_content: JustifyContent::Center,
                        margin: UiRect::top(Val::Px(8.0)),
                        ..default()
                    })
                    .with_children(|row| {
                        row.spawn((Button, PartyDoneButton, glass::chip_sized(true, Val::Px(140.0))))
                            .with_children(|b| {
                                b.spawn(glass::text("Done", 16.0, glass::TITLE));
                            });
                    });
                });

                // ── DETAIL: what a class actually IS, at the moment you are deciding
                // whether to field it. On the far right, where every other cascade screen
                // in the game puts the thing it is describing.
                cols.spawn(glass::column(glass::COL_DETAIL)).with_children(|d| {
                    d.spawn((
                        ImageNode::new(sprite(focus.key)),
                        YardDetailSprite,
                        Node {
                            width: Val::Px(112.0),
                            height: Val::Px(112.0),
                            align_self: AlignSelf::Center,
                            ..default()
                        },
                    ));
                    d.spawn((
                        Text::new(focus.name.to_string()),
                        YardDetailName,
                        TextFont { font_size: FontSize::Px(24.0), ..default() },
                        TextColor(glass::TITLE),
                    ));
                    // Three lines of room, held whether the role needs them or not: the
                    // roles run one to three lines and everything under this — the stat
                    // bars, the kit — slid up and down with the sentence above them. The
                    // longest authored role is 85 characters, which is two lines in this
                    // column, so the third is headroom rather than a clip waiting to happen.
                    d.spawn((
                        Text::new(focus.role.to_string()),
                        YardDetailRole,
                        TextFont { font_size: FontSize::Px(14.0), ..default() },
                        TextColor(Color::srgb(0.78, 0.82, 0.95)),
                        Node { height: Val::Px(DETAIL_ROLE_LINES * 18.0), ..default() },
                    ));
                    d.spawn(Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(4.0),
                        margin: UiRect::top(Val::Px(4.0)),
                        ..default()
                    })
                    .with_children(|stats| {
                        for (si, name) in ["HP", "ATK", "SPD", "MAG", "DEF"].iter().enumerate() {
                            stats
                                .spawn(Node {
                                    flex_direction: FlexDirection::Row,
                                    align_items: AlignItems::Center,
                                    column_gap: Val::Px(6.0),
                                    ..default()
                                })
                                .with_children(|r| {
                                    r.spawn((
                                        Text::new(name.to_string()),
                                        TextFont { font_size: FontSize::Px(12.0), ..default() },
                                        TextColor(glass::DIM),
                                        Node { width: Val::Px(34.0), ..default() },
                                    ));
                                    for seg in 0..5u8 {
                                        r.spawn((
                                            YardStatFill { stat: si as u8, seg },
                                            Node {
                                                border_radius: BorderRadius::all(Val::Px(2.0)),
                                                width: Val::Px(18.0),
                                                height: Val::Px(9.0),
                                                ..default()
                                            },
                                            BackgroundColor(glass::CHIP_OFF),
                                        ));
                                    }
                                });
                        }
                    });
                    d.spawn((
                        Text::new(crate::screens::kit_text(focus)),
                        YardDetailKit,
                        TextFont { font_size: FontSize::Px(13.0), ..default() },
                        TextColor(Color::srgb(0.7, 0.85, 0.7)),
                        Node { margin: UiRect::top(Val::Px(6.0)), ..default() },
                    ));
                });
            });
        });
}

/// Lines of room the detail column keeps for a class's role, whatever that class's role
/// actually needs. See the note at its spawn.
const DETAIL_ROLE_LINES: f32 = 3.0;

/// How wide a hero card is in the party column. Four of them plus their gaps fit inside
/// half the window at the reference 1280, and `FlexWrap::Wrap` folds them 2x2 below that
/// rather than crushing the art.
const SLOT_CARD_W: f32 = 148.0;

/// **THE CLASS PICKER, WHICH IS ONLY ON SCREEN WHILE YOU ARE PICKING.** Its own root and
/// its own system, keyed off `CityUi::yard_picker`, so the party panel underneath is not
/// rebuilt to open or close it — rebuilding on a click is what re-measured the whole
/// screen and moved the thing you had just clicked.
pub(crate) fn party_picker_panel(
    mut commands: Commands,
    city: Res<CityUi>,
    unlocks: Res<UnlocksRes>,
    hero_names: Res<AccountHeroNames>,
    wa: Option<Res<WorldAssets>>,
    existing: Query<Entity, With<PartyPickerRoot>>,
    mut shown: Local<Option<usize>>,
) {
    // A closed yard has no picker over it, however the yard was closed — the flag is
    // owned by the panel, not by every exit remembering to clear it.
    let want = if city.party_open { city.yard_picker } else { None };
    if want == *shown {
        return;
    }
    *shown = want;
    for e in &existing {
        commands.entity(e).despawn();
    }
    let Some(slot) = want else { return };
    let pool = fieldable_classes(&unlocks);
    let sprite = |key: &str| -> Handle<Image> {
        wa.as_ref().map(|w| w.class_portrait(key)).unwrap_or_default()
    };
    let hero = hero_names
        .names
        .get(slot)
        .cloned()
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| format!("Hero {}", slot + 1));
    commands
        .spawn((
            PartyPickerRoot,
            // It covers the nav and the party, and DELIBERATELY NOT the detail column:
            // the one thing you want while choosing a class is the description of the
            // class you are pointing at, and a full-screen modal dims exactly that. So the
            // dialog takes the two columns whose question it is answering and leaves the
            // answer visible beside it.
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(glass::COL_NAV + glass::COL_MAIN),
                height: Val::Percent(100.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                padding: UiRect::all(Val::Px(14.0)),
                ..default()
            },
            BackgroundColor(glass::SCRIM),
            // Over the party panel it is answering a question about, rather than
            // wherever Bevy happens to order two UI roots.
            GlobalZIndex(60),
        ))
        .with_children(|p| {
            p.spawn(glass::panel_capped(Val::Percent(100.0), Val::Px(760.0))).with_children(|c| {
                c.spawn(glass::text(format!("A CLASS FOR {}", hero.to_uppercase()), 20.0, glass::TITLE));
                c.spawn(glass::text(
                    "Every class this account has earned. Hover to read one on the right.",
                    12.0,
                    glass::DIM,
                ));
                c.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(10.0),
                    row_gap: Val::Px(10.0),
                    flex_wrap: FlexWrap::Wrap,
                    justify_content: JustifyContent::Center,
                    margin: UiRect::top(Val::Px(8.0)),
                    ..default()
                })
                .with_children(|row| {
                    for key in &pool {
                        let ci = class_info(key);
                        yard_card(
                            row,
                            sprite(key),
                            ci.name,
                            "",
                            120.0,
                            PartyClassButton(key),
                            PartyClassSprite(key),
                            (),
                            (),
                        );
                    }
                });
                c.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::Center,
                    margin: UiRect::top(Val::Px(10.0)),
                    ..default()
                })
                .with_children(|row| {
                    row.spawn((
                        Button,
                        PartyPickerCancel,
                        glass::chip_sized(false, Val::Px(140.0)),
                    ))
                    .with_children(|b| {
                        b.spawn(glass::text("Cancel  [Esc]", 13.0, glass::TEXT));
                    });
                });
            });
        });
}

/// A slot the account has not earned yet, drawn at the same size as a hero card so the
/// party reads as four places rather than as a list that stops short.
fn yard_locked_card(parent: &mut ChildSpawnerCommands, i: usize) {
    parent
        .spawn((
            Node {
                border_radius: BorderRadius::all(Val::Px(10.0)),
                width: Val::Px(SLOT_CARD_W),
                height: Val::Px(SLOT_CARD_W + 34.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                row_gap: Val::Px(4.0),
                border: UiRect::all(Val::Px(2.0)),
                ..default()
            },
            BorderColor::all(glass::EDGE_SOFT),
            BackgroundColor(glass::GLASS_THIN),
        ))
        .with_children(|c| {
            c.spawn(glass::text(format!("Slot {}", i + 1), 15.0, Color::srgb(0.5, 0.54, 0.66)));
            c.spawn(glass::text("locked", 12.0, Color::srgb(0.45, 0.48, 0.58)));
        });
}

/// Clicks inside the Drill Yard: pick a slot, assign a class, or close.
#[allow(clippy::too_many_arguments)]
pub(crate) fn party_panel_buttons(
    slots_q: Query<&PartySlotButton, Added<Pressed>>,
    slot_hover_q: Query<(&Hovered, &PartySlotButton), Changed<Hovered>>,
    class_q: Query<&PartyClassButton, Added<Pressed>>,
    class_hover_q: Query<(&Hovered, &PartyClassButton), Changed<Hovered>>,
    done_q: Query<(), (With<PartyDoneButton>, Added<Pressed>)>,
    rename_q: Query<&YardRenameButton, Added<Pressed>>,
    cancel_q: Query<(), (With<PartyPickerCancel>, Added<Pressed>)>,
    keys: Res<ButtonInput<KeyCode>>,
    unlocks: Res<UnlocksRes>,
    hero_names: Res<AccountHeroNames>,
    mut rename: ResMut<HeroRename>,
    mut session: ResMut<Session>,
    mut city: ResMut<CityUi>,
) {
    // Hovering reads, CLICKING ASKS: a hero card is the way into the class picker, because
    // "who is this for" is the question the palette is answering and clicking the hero is
    // the only gesture that carries the answer with it. The old panel took the class first
    // and applied it to whichever slot the cursor had been left on, which is how a click on
    // a class quietly re-dressed a hero you were not looking at.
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
        if rename.slot.is_none() {
            city.yard_picker = Some(b.0);
        }
    }
    let start_rename = |rename: &mut HeroRename, slot: usize| {
        rename.slot = Some(slot);
        rename.buffer = hero_names.names.get(slot).cloned().unwrap_or_default();
    };
    for b in &rename_q {
        if rename.slot.is_none() {
            // A rename and the picker want the same click and the same keyboard, so
            // starting one closes the other.
            city.yard_picker = None;
            session.party_cursor = b.0;
            start_rename(&mut rename, b.0);
        }
    }
    if !cancel_q.is_empty() {
        city.yard_picker = None;
    }
    // Esc backs out of the picker. Guarded on a rename NOT being open, because Esc there
    // drops the name you are typing and `yard_rename_input` owns that key.
    if city.yard_picker.is_some()
        && rename.slot.is_none()
        && keys.just_pressed(KeyCode::Escape)
    {
        city.yard_picker = None;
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
        // The slot the picker was OPENED for, never a cursor that may have drifted since.
        let slot = city
            .yard_picker
            .unwrap_or(session.party_cursor)
            .min(session.party.len().saturating_sub(1));
        session.party[slot] = b.0.to_string();
        session.party_chosen = true;
        session.party_cursor = slot;
        if !pinned {
            city.yard_focus = b.0.to_string();
        }
        // Answered, so the dialog goes. Leaving it up to pick a second class for the same
        // hero would make every choice provisional and the last click the one that counts.
        city.yard_picker = None;
    }
    if !done_q.is_empty() {
        city.party_open = false;
        city.yard_picker = None;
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
    session: Res<Session>,
    loadouts: Res<LoadoutData>,
    mut city: ResMut<CityUi>,
) {
    // Two text fields share one keyboard: while a hero is being renamed the letters
    // belong to it, or naming a hero would also name the loadout. And while the class
    // picker is up nothing is being typed at all — letters landing in a field behind a
    // modal is a name the player never sees themselves write.
    if !city.party_open || rename.slot.is_some() || city.yard_picker.is_some() {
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
    if keys.just_pressed(KeyCode::Escape) && city.loadout_rename.is_some() {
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
            Some(from) => format!("RENAMING \"{from}\"\nEnter to keep, Esc to drop"),
            None => "NAME\nEnter saves this party".to_string(),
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
    let focused = city.party_open && rename.slot.is_none() && city.yard_picker.is_none();
    let body = if city.loadout_name.is_empty() && !focused {
        "type a name\u{2026}".to_string()
    } else {
        city.loadout_name.clone()
    };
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

/// Keep the slot labels and the selected-slot highlight honest as clicks land.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub(crate) fn party_panel_refresh(
    session: Res<Session>,
    city: Res<CityUi>,
    rename: Res<HeroRename>,
    hero_names: Res<AccountHeroNames>,
    wa: Option<Res<WorldAssets>>,
    mut labels: Query<(&PartySlotLabel, &mut Text), (Without<PartySlotHeroName>, Without<YardDetailName>, Without<YardDetailRole>, Without<YardDetailKit>, Without<YardRenameText>)>,
    mut hero_name_q: Query<(&PartySlotHeroName, &mut Text), (Without<PartySlotLabel>, Without<YardDetailName>, Without<YardDetailRole>, Without<YardDetailKit>, Without<YardRenameText>)>,
    mut slot_sprites: Query<(&PartySlotSprite, &mut ImageNode), (Without<PartyClassSprite>, Without<YardDetailSprite>)>,
    mut class_sprites: Query<(&PartyClassSprite, &mut ImageNode), (Without<PartySlotSprite>, Without<YardDetailSprite>)>,
    mut slot_borders: Query<(&PartySlotButton, &mut BorderColor, &mut BackgroundColor)>,
    mut det_sprite: Query<&mut ImageNode, (With<YardDetailSprite>, Without<PartySlotSprite>, Without<PartyClassSprite>)>,
    mut det_name: Query<&mut Text, (With<YardDetailName>, Without<PartySlotLabel>, Without<PartySlotHeroName>, Without<YardDetailRole>, Without<YardDetailKit>, Without<YardRenameText>)>,
    mut det_role: Query<&mut Text, (With<YardDetailRole>, Without<PartySlotLabel>, Without<PartySlotHeroName>, Without<YardDetailName>, Without<YardDetailKit>, Without<YardRenameText>)>,
    mut det_kit: Query<&mut Text, (With<YardDetailKit>, Without<PartySlotLabel>, Without<PartySlotHeroName>, Without<YardDetailName>, Without<YardDetailRole>, Without<YardRenameText>)>,
    mut rename_text: Query<&mut Text, (With<YardRenameText>, Without<PartySlotLabel>, Without<PartySlotHeroName>, Without<YardDetailName>, Without<YardDetailRole>, Without<YardDetailKit>)>,
    mut stat_fills: Query<(&YardStatFill, &mut BackgroundColor), Without<PartySlotButton>>,
) {
    for (tag, mut t) in &mut labels {
        let cls = session.party.get(tag.0).cloned().unwrap_or_else(|| "explorer".into());
        let want = class_info(&cls).name.to_string();
        if **t != want {
            **t = want;
        }
    }
    // While typing, the card shows the buffer with a caret — you are editing the hero
    // in front of you, not filling in a form somewhere else on screen.
    for (tag, mut t) in &mut hero_name_q {
        // The slot BEING renamed belongs to `loadout_name_caret`, which owns every field
        // with a cursor in it. This system is at Bevy's 16-param ceiling and cannot take a
        // clock, and a caret written by something that only runs on a keypress is a still
        // underscore rather than a cursor.
        if rename.slot == Some(tag.0) {
            continue;
        }
        let want = hero_names
            .names
            .get(tag.0)
            .cloned()
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| format!("Hero {}", tag.0 + 1));
        if **t != want {
            **t = want;
        }
    }
    // The cursor is a WASH as well as an edge: a nav row is the same chip a menu row is,
    // and selection has to say "selected" the one way it says it everywhere else. Repainted
    // in place rather than by rebuilding the panel — rebuilding on the cursor is what
    // re-measured the whole screen every click.
    for (tag, mut bc, mut fill) in &mut slot_borders {
        let on = tag.0 == session.party_cursor;
        let want = if on { glass::EDGE } else { glass::EDGE_SOFT };
        if bc.top != want {
            *bc = BorderColor::all(want);
        }
        let want_fill = if on { glass::CHIP_ON } else { glass::CHIP_OFF };
        if fill.0 != want_fill {
            *fill = BackgroundColor(want_fill);
        }
    }
    if let Ok(mut t) = rename_text.single_mut() {
        let want = if rename.slot.is_some() {
            "Typing a name \u{2014} Enter to keep, Esc to drop".to_string()
        } else {
            "Click a hero to choose their class.".to_string()
        };
        if **t != want {
            **t = want;
        }
    }

    // Sprites re-assign every frame rather than once at spawn: the panel can open
    // before the class art has finished loading, and a card that stayed blank until
    // it was rebuilt is the bug that reads as "the portraits don't work".
    let Some(wa) = wa else { return };
    let img = |key: &str| wa.class_portrait(key);
    for (tag, mut node) in &mut slot_sprites {
        if let Some(k) = session.party.get(tag.0) {
            node.image = img(k);
        }
    }
    for (tag, mut node) in &mut class_sprites {
        node.image = img(tag.0);
    }

    let focus = class_info(if city.yard_focus.is_empty() {
        session.party.first().map(|s| s.as_str()).unwrap_or("explorer")
    } else {
        city.yard_focus.as_str()
    });
    if let Ok(mut n) = det_sprite.single_mut() {
        n.image = img(focus.key);
    }
    if let Ok(mut t) = det_name.single_mut() {
        if **t != focus.name {
            **t = focus.name.to_string();
        }
    }
    if let Ok(mut t) = det_role.single_mut() {
        if **t != focus.role {
            **t = focus.role.to_string();
        }
    }
    if let Ok(mut t) = det_kit.single_mut() {
        let want = crate::screens::kit_text(focus);
        if **t != want {
            **t = want;
        }
    }
    let vals = [focus.hp, focus.atk, focus.spd, focus.mag, focus.def];
    let cols = [
        Color::srgb(0.4, 0.75, 0.45),
        Color::srgb(0.9, 0.5, 0.4),
        Color::srgb(0.5, 0.8, 0.9),
        Color::srgb(0.7, 0.55, 1.0),
        Color::srgb(0.6, 0.65, 0.85),
    ];
    for (f, mut bg) in &mut stat_fills {
        let on = f.seg < vals[f.stat as usize];
        let want =
            if on { cols[f.stat as usize] } else { Color::srgb(0.2, 0.22, 0.3) };
        if bg.0 != want {
            bg.0 = want;
        }
    }
}

/// Send a hero rename **and write the local copy**, for every screen that offers one.
///
/// ⚠️ **THE LOCAL WRITE IS NOT AN OPTIMISATION; IN TOWN IT IS THE ONLY THING THAT LANDS.**
/// A rename with no run behind it is answered with an EMPTY roster — there is no party to
/// describe yet — and `hero_name_at` falls back to [`AccountHeroNames`] exactly then, so a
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
pub(crate) const TRAVEL_KEYS: [KeyCode; 9] = [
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

/// A district chip in the town's travel column: click it to go there and open it.
#[derive(Component, Clone, Copy)]
pub(crate) struct TravelButton(pub usize);

/// Marker for the travel column, rebuilt each frame.
#[derive(Component)]
pub(crate) struct TravelColumn;

/// The town's nav: one chip per district, in the same 1/6 column the menu's nav uses.
///
/// Town used to be walk-only — every counter meant crossing the plaza to stand in a radius
/// and press [E], and nothing on screen said where the shops were. This is the "button to
/// quickly go to them", and it inherits the three-column convention rather than inventing
/// another panel shape.
pub(crate) fn render_travel_column(
    mut commands: Commands,
    city: Res<CityUi>,
    session: Res<Session>,
    tutorial: Res<Tutorial>,
    old: Query<Entity, With<TravelColumn>>,
    root_q: Query<Entity, With<CityRoot>>,
) {
    // Rebuild on change, not on frame — see `battle::render_enemy_panel`.
    if !(old.is_empty() || city.is_changed() || session.is_changed() || tutorial.is_changed()) {
        return;
    }
    for e in &old {
        commands.entity(e).despawn();
    }
    // The Drill Yard is modal (it swallows letters for the name fields), a dive is
    // underway, or a counter is open and holding the same left third for its own nav — and
    // `travel_keys` already stands down for all three, so the column has to as well or it
    // advertises numbers that do nothing.
    if city.party_open
        || city.any_counter_open()
        || session.entered
    {
        return;
    }
    // The town tour highlights this column by brightening/thickening ITS OWN
    // border rather than drawing an approximated overlay box on top — since
    // this whole node is rebuilt fresh every frame anyway, the highlight is
    // guaranteed to bound exactly what's actually rendered, however many
    // districts the list holds.
    let highlighted = tutorial.town_step == Some(crate::tutorial::TRAVEL_COLUMN_STEP);
    let Ok(root) = root_q.single() else { return };
    commands.entity(root).with_children(|p| {
        p.spawn((
            TravelColumn,
            Node {
                border_radius: BorderRadius::all(Val::Px(10.0)),
                position_type: PositionType::Absolute,
                left: Val::Px(18.0),
                top: Val::Px(90.0),
                width: Val::Percent(glass::COL_NAV),
                min_width: Val::Px(172.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(6.0),
                padding: UiRect::all(Val::Px(14.0)),
                border: UiRect::all(Val::Px(if highlighted { 3.0 } else { 1.0 })),
                ..default()
            },
            BackgroundColor(glass::GLASS),
            BorderColor::all(if highlighted { glass::ACTIVE_EDGE } else { glass::EDGE }),
        ))
        .with_children(|col| {
            col.spawn(glass::text("THE LAST CITY", 19.0, glass::TITLE));
            col.spawn(glass::divider());
            for (i, d) in CITY_DISTRICTS.iter().enumerate() {
                // The one you are standing in reads as selected, so the column doubles as
                // "where am I" — the same job the menu's nav does.
                let here = city.near == Some(i);
                col.spawn((Button, TravelButton(i), glass::row_chip(here)))
                    .with_children(|b| {
                        b.spawn(Node {
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(2.0),
                            ..default()
                        })
                        .with_children(|lines| {
                            lines.spawn(glass::text(
                                format!("{}  {}", i + 1, d.label),
                                16.0,
                                if here { glass::TITLE } else { glass::TEXT },
                            ));
                            lines.spawn(glass::text(d.purpose, 13.0, glass::DIM));
                        });
                    });
            }
            col.spawn(glass::text(
                format!("[1]-[{}] go   [E] use", CITY_DISTRICTS.len()),
                13.0,
                glass::DIM,
            ));
        });
    });
}

/// A small, quiet nameplate floating above each district's world position — passive
/// signage, not a menu: unlike [`render_travel_column`] this never hides (it isn't
/// interactive and doesn't compete for the same screen space as a counter), so
/// walking past always tells you what you're looking at. Rebuilt every frame from
/// each district's fixed anchor, projected to screen space the same way
/// `overworld::update_mob_nameplates` floats a plate over a mob's head.
pub(crate) fn render_district_nameplates(
    mut commands: Commands,
    city: Res<CityUi>,
    cam_q: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    root_q: Query<Entity, With<DistrictNameplateRoot>>,
    old: Query<Entity, With<DistrictNameplate>>,
    cam_moved: Query<(), (With<Camera3d>, Changed<GlobalTransform>)>,
) {
    // Rebuild on change, not on frame — see `battle::render_enemy_panel`. The plates are
    // projected, so the camera moving is a change.
    if !(old.is_empty() || city.is_changed() || !cam_moved.is_empty()) {
        return;
    }
    for e in &old {
        commands.entity(e).despawn();
    }
    // A plate is a label on the WORLD, and a modal panel is not the world: these are their
    // own UI root, so Bevy drew "The Forge & Alembic" straight through the Drill Yard's nav
    // column. The travel column already stands down for exactly this — a plate is the same
    // decision one layer out.
    if city.party_open || city.any_counter_open() {
        return;
    }
    let Ok((cam, cam_tf)) = cam_q.single() else { return };
    let Ok(root) = root_q.single() else { return };
    commands.entity(root).with_children(|p| {
        for d in CITY_DISTRICTS {
            // A fixed height above the district's ground anchor — a little higher
            // than a mob's head-height plate since a district is a structure, not
            // a creature.
            let anchor = Vec3::new(d.x, ground_at(d.x, d.z) + 3.0, d.z);
            let Ok(s) = cam.world_to_viewport(cam_tf, anchor) else {
                continue; // behind the camera or otherwise unprojectable
            };
            p.spawn((
                DistrictNameplate,
                Node {
                    border_radius: BorderRadius::all(Val::Px(6.0)),
                    position_type: PositionType::Absolute,
                    left: Val::Px(s.x),
                    top: Val::Px(s.y),
                    padding: UiRect::axes(Val::Px(8.0), Val::Px(3.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    ..default()
                },
                BackgroundColor(glass::GLASS_THIN),
                BorderColor::all(glass::EDGE_SOFT),
            ))
            .with_children(|b| {
                // Name over purpose, the same pairing the nav chip and the walk-up prompt
                // use: a plate that reads "The Drill Yard" and stops has told a new player
                // the one thing they already knew — that it is called something.
                b.spawn(Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(1.0),
                    ..default()
                })
                .with_children(|lines| {
                    lines.spawn(glass::text(d.label, 12.0, glass::TEXT));
                    lines.spawn(glass::text(d.purpose, 10.0, glass::DIM));
                });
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
    if city.party_open
        || city.any_counter_open()
        || session.entered
    {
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

/// Drop the pick without doing anything.
#[derive(Component, Clone, Copy)]
pub(crate) struct CounterCancelButton;

/// The counter's way OUT, at the foot of its nav column.
///
/// Spawned by [`render_counter_panel`] for every counter rather than by each `*_view`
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
) -> Option<CounterView> {
    if city.craft_open {
        Some(craft_view(craft, inv))
    } else if city.shop_open {
        Some(shop_view(shop, inv, selling.0))
    } else if city.board_open {
        Some(wall_view(board))
    } else if city.hunts_open {
        Some(if city.bounty_tab { bounty_view(bounties) } else { hunts_view(hunts) })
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
    idx: usize,
) -> Option<&'static str> {
    open_counter_view(city, shop, inv, craft, board, hunts, bounties, selling)?
        .nav
        .get(idx)
        .and_then(|t| t.action)
}

/// Draw whichever counter is open as **nav | main | detail**, centred.
///
/// A shop is a menu, so it gets the menu treatment: the same three columns at the same
/// 1/6, 1/2, 1/3 as everything else, in the middle of the screen where the player is
/// already looking. Poured into the city's bottom status strip it was a wall of text
/// running off both edges, and it read as scenery rather than as something to use.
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
    pick: Res<CounterPick>,
    wa: Option<Res<WorldAssets>>,
    old: Query<Entity, With<CounterPanel>>,
    root_q: Query<Entity, With<CityRoot>>,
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
        || pick.is_changed())
    {
        return;
    }
    for e in &old {
        commands.entity(e).despawn();
    }
    if session.entered || city.party_open {
        return;
    }
    let Some(view) =
        open_counter_view(&city, &shop, &inv, &craft, &board, &hunts, &bounties, &shop_selling)
    else {
        return;
    };
    let Ok(root) = root_q.single() else { return };
    commands.entity(root).with_children(|p| {
        p.spawn((
            CounterPanel,
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(90.0),
                left: Val::Px(0.0),
                width: Val::Vw(100.0),
                ..default()
            },
        ))
        .with_children(|scrim| {
            scrim.spawn(glass::columns()).with_children(|cols| {
                cols.spawn(glass::column(glass::COL_NAV)).with_children(|nav| {
                    nav.spawn(glass::text(view.title.clone(), 19.0, glass::TITLE));
                    if !view.subtitle.is_empty() {
                        nav.spawn(glass::text(view.subtitle.clone(), 12.0, glass::DIM));
                    }
                    nav.spawn(glass::divider());
                    for (i, t) in view.nav.iter().enumerate() {
                        let tint = if t.on { glass::TITLE } else { glass::TEXT };
                        // A LEGEND is text. Spawning it as a chip made it light under the
                        // cursor and promise something it has no way to do.
                        let Some(_) = t.action else {
                            nav.spawn(glass::text(t.label.clone(), 15.0, glass::DIM));
                            continue;
                        };
                        nav.spawn((Button, CounterNavButton(i), glass::row_chip(t.on)))
                            .with_children(|b| {
                                b.spawn(glass::text(t.label.clone(), 15.0, tint));
                            });
                    }
                    nav.spawn(glass::divider());
                    nav.spawn((Button, CounterCloseButton, glass::row_chip(false)))
                        .with_children(|b| {
                            b.spawn(glass::text("Leave  [Esc]".to_string(), 15.0, glass::TEXT));
                        });
                });
                cols.spawn(glass::column(glass::COL_MAIN)).with_children(|main| {
                    for (i, r) in view.rows.iter().enumerate() {
                        // Every row is its own chip, so the counter is as usable by thumb as
                        // by number key — the same rule the over-head prompts follow.
                        main.spawn((Button, CounterRowButton(i), glass::row_chip(r.current)))
                            .with_children(|b| {
                                if let Some(kind) = &r.icon {
                                    crate::icons::spawn_icon(b, wa.as_deref(), kind, 22.0);
                                }
                                let label = if r.key.is_empty() {
                                    r.label.clone()
                                } else {
                                    format!("[{}]  {}", r.key, r.label)
                                };
                                b.spawn(glass::text(
                                    label,
                                    16.0,
                                    if !r.enabled {
                                        glass::DIM
                                    } else if r.current {
                                        glass::TITLE
                                    } else {
                                        glass::TEXT
                                    },
                                ));
                            });
                    }
                    for line in &view.footer {
                        main.spawn(glass::text(line.clone(), 13.0, glass::DIM));
                    }
                });
                if view.detail.is_empty() {
                    cols.spawn(glass::column_empty(glass::COL_DETAIL));
                } else {
                    cols.spawn(glass::column(glass::COL_DETAIL)).with_children(|d| {
                        // A PICKED row owns the detail column: what it is, how many, and the
                        // two buttons that commit or back out. Nothing at a counter acts on
                        // the press any more, so this column is the whole second step.
                        // A row you cannot afford is still a row you are allowed to READ.
                        // Filtering the pick by `enabled` meant a broke player could not find
                        // out what anything did — which is the whole complaint this column
                        // exists to answer. Only the COMMIT stands down.
                        let picked = pick.row.and_then(|i| view.rows.get(i));
                        if let Some(row) = picked {
                            d.spawn(glass::text(row.label.clone(), 17.0, glass::TITLE));
                            for line in &row.describe {
                                d.spawn(glass::text(line.clone(), 14.0, glass::TEXT));
                            }
                            d.spawn(glass::divider());
                            if row.countable && row.enabled {
                                d.spawn(Node {
                                    flex_direction: FlexDirection::Row,
                                    align_items: AlignItems::Center,
                                    column_gap: Val::Px(8.0),
                                    ..default()
                                })
                                .with_children(|qty| {
                                    qty.spawn((Button, CounterQtyButton(-1), glass::chip(false)))
                                        .with_children(|b| {
                                            b.spawn(glass::text("-".to_string(), 17.0, glass::TEXT));
                                        });
                                    qty.spawn(glass::text(
                                        format!("{}", pick.qty),
                                        17.0,
                                        glass::TITLE,
                                    ));
                                    qty.spawn((Button, CounterQtyButton(1), glass::chip(false)))
                                        .with_children(|b| {
                                            b.spawn(glass::text("+".to_string(), 17.0, glass::TEXT));
                                        });
                                    qty.spawn(glass::text(
                                        format!("of {}", row.max_qty),
                                        13.0,
                                        glass::DIM,
                                    ));
                                });
                            }
                            if row.unit_price > 0 {
                                d.spawn(glass::text(
                                    format!(
                                        "{}c each - {}c for {}",
                                        row.unit_price,
                                        row.unit_price * pick.qty as i64,
                                        pick.qty
                                    ),
                                    14.0,
                                    glass::TEXT,
                                ));
                            }
                            d.spawn(Node {
                                flex_direction: FlexDirection::Row,
                                column_gap: Val::Px(8.0),
                                ..default()
                            })
                            .with_children(|act| {
                                if row.enabled {
                                    act.spawn((Button, CounterCommitButton, glass::chip(true)))
                                        .with_children(|b| {
                                            b.spawn(glass::text(
                                                row.verb.clone(),
                                                16.0,
                                                glass::TITLE,
                                            ));
                                        });
                                } else {
                                    // No button at all rather than a dead one: a chip in this
                                    // UI is a promise that pressing it does something.
                                    act.spawn(glass::text(
                                        "Out of reach for now.".to_string(),
                                        14.0,
                                        glass::DIM,
                                    ));
                                }
                                act.spawn((Button, CounterCancelButton, glass::chip(false)))
                                    .with_children(|b| {
                                        b.spawn(glass::text(
                                            if row.enabled { "Cancel" } else { "Back" }.to_string(),
                                            16.0,
                                            glass::TEXT,
                                        ));
                                    });
                            });
                            return;
                        }
                        for (i, line) in view.detail.iter().enumerate() {
                            let (size, colour) =
                                if i == 0 { (17.0, glass::TITLE) } else { (14.0, glass::TEXT) };
                            d.spawn(glass::text(line.clone(), size, colour));
                        }
                    });
                }
            });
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
    // The six chip queries travel as ONE param: this system is at Bevy's 16-param ceiling,
    // the same reason `city_input` above groups its boards.
    chips: (
        Query<&CounterRowButton, Added<Pressed>>,
        Query<&CounterNavButton, Added<Pressed>>,
        Query<&CounterCloseButton, Added<Pressed>>,
        Query<&CounterQtyButton, Added<Pressed>>,
        Query<&CounterCommitButton, Added<Pressed>>,
        Query<&CounterCancelButton, Added<Pressed>>,
    ),
    mut pick: ResMut<CounterPick>,
    roster: Res<crate::PartyRoster>,
) {
    let (rows, navs, closes, qtys, commits, cancels) =
        (&chips.0, &chips.1, &chips.2, &chips.3, &chips.4, &chips.5);
    let (mut rows, mut navs, mut closes, mut qtys, mut commits, mut cancels) =
        (rows.iter(), navs.iter(), closes.iter(), qtys.iter(), commits.iter(), cancels.iter());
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
            &city, &shop, &inv, &craft, &board, &hunts, &bounties, &shop_selling, btn.0,
        );
        match action {
            Some("buy") => shop_selling.0 = false,
            Some("sell") => shop_selling.0 = true,
            Some("workshop") => craft.repair_tab = false,
            Some("repair_tab") => craft.repair_tab = true,
            Some("hunts") => city.bounty_tab = false,
            Some(tab) if DELVE_TABS.contains(&tab) => {
                board.tab = DELVE_TABS.iter().position(|t| *t == tab).unwrap_or(0);
            }
            Some("bounties") => {
                city.bounty_tab = true;
                // The Den is fetched on demand, exactly as `[B]` does it.
                net.0.fetch_bounties();
            }
            _ => return,
        }
        // The two sides hold different things on the same row numbers, so a pick made on
        // one side must not survive the flip.
        pick.clear();
        return;
    }
    if cancels.next().is_some() {
        pick.clear();
        return;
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
                pick.clear();
                return;
            }
        }
        // A row PICKS. Every counter used to act on the press — buying, selling and forging
        // all fired on the tap — so nothing could tell you what a thing did before you owned
        // it, and a mis-tap spent chits or materials with no way back. The detail column
        // holds the second step.
        pick.pick(btn.0);
        // Keep each counter's own cursor on the picked row, since the detail those panels
        // build for themselves (a hunt's objective, a recipe's inputs) reads from it.
        if city.craft_open && btn.0 < craft.recipes.len() {
            craft.cursor = btn.0;
        }
        if city.hunts_open && btn.0 < hunts.hunts.len() {
            hunts.cursor = btn.0;
        }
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

/// Do the thing the picked row says, for the amount chosen, then drop the pick.
///
/// ONE place, so the mouse and the keyboard commit identically — a row that buys something
/// different by thumb than by key is the sort of thing nobody notices until a player buys the
/// wrong gear.
#[allow(clippy::too_many_arguments)]
fn commit_counter_pick(
    net: &NetRes,
    city: &mut CityUi,
    shop: &ShopData,
    inv: &InventoryData,
    craft: &mut CraftData,
    hunts: &HuntBoardData,
    selling: &ShopSelling,
    pick: &mut CounterPick,
    roster: &crate::PartyRoster,
) {
    let Some(idx) = pick.row else { return };
    let qty = pick.qty.max(1);
    if city.craft_open {
        if let Some(r) = craft.recipes.get(idx).filter(|_| !craft.repair_tab) {
            if r.craftable {
                net.0.craft(r.recipe.clone());
                craft.last = format!("working {}...", r.name);
            }
            pick.clear();
            return;
        }
        // The REPAIR side's rows are the repairable pieces themselves, in `repairable_gear`
        // order — the same call the view listed them with, so the piece picked and the
        // piece mended cannot be two different things.
        if craft.repair_tab {
            if let Some(g) = repairable_gear(inv).get(idx) {
                if g.base_max_durability > g.max_durability {
                    craft.last = format!("heating {}...", g.name);
                    net.0.send(ClientCmd::SmithRequest {
                        entity_id: String::new(),
                        gear_id: g.gear_id.clone(),
                        service: "repair".into(),
                        material: String::new(),
                        recipe: String::new(),
                    });
                }
            }
            pick.clear();
            return;
        }
        // Past the book stand the anvil and the bench, and each of those rows NAMES what
        // it does — a tier that hides a service must not shift what a click on the row
        // above it means. This arm used to be the recipe lookup alone, so every one of
        // them picked, raised a Confirm button and then quietly cleared the pick.
        let action = craft_view(craft, inv).rows.get(idx).and_then(|r| r.action);
        if let Some(action) = action {
            run_craft_action(net, craft, inv, action);
        }
        pick.clear();
        return;
    }
    if city.hunts_open {
        claim_hunt_row(net, city, hunts, idx);
        pick.clear();
        return;
    }
    if city.shop_open {
        if selling.0 {
            if let Some((kind, price)) = sellable(shop, inv).get(idx) {
                net.0.sell_material(kind.clone(), qty);
                city.notice = format!("sold {qty} {kind} for {}c", price * qty as i64);
            }
        } else if idx < ITEM_ROWS {
            if let Some(line) = shop.items.get(idx) {
                net.0.buy_item(line.item_kind.clone(), qty);
                city.notice = format!("bought {qty} x {}", line.name);
            }
        } else if let Some(g) = shop.gear.get(idx - ITEM_ROWS) {
            // ONE STEP: if a hero of that class is on the roster, the piece goes straight
            // onto them. The server does the equipping and re-checks every rule, so a
            // refusal there simply leaves the piece in the Vault rather than lying here.
            let wearer = roster
                .heroes
                .iter()
                .position(|h| h.class_key == g.class_key);
            net.0.buy_gear(g.slot.clone(), g.class_key.clone(), wearer);
            city.notice = match wearer {
                Some(i) => format!(
                    "bought {} and equipped it on {}",
                    g.name,
                    roster.heroes[i].name
                ),
                None => format!("bought {} - no {} in the party, so it waits in the Vault",
                    g.name,
                    crate::overworld::class_display(&g.class_key)),
            };
        }
    }
    pick.clear();
}


#[cfg(test)]
mod town_floor_tests {
    use super::*;

    /// Every garden has to be somewhere a player can actually reach and stand: on the dry
    /// shelf, inside the paved area it is cut out of, and clear of the district anchors —
    /// which are soft-collided, so a garden overlapping one is a flowerbed you are pushed
    /// out of before you arrive.
    #[test]
    fn a_garden_is_on_dry_land_and_out_of_everybodys_way() {
        for (gx, gz, r) in CITY_GARDENS {
            assert!(
                meld_proto::coast::city_sea_depth(*gx, *gz) <= -PAVED_DRY_MARGIN,
                "the garden at ({gx}, {gz}) is on the strand or in the sea"
            );
            assert!(
                gx.abs() + r <= PAVED_REACH && gz.abs() + r <= PAVED_REACH,
                "the garden at ({gx}, {gz}) reaches past the paving it is cut out of"
            );
            for d in CITY_DISTRICTS {
                let gap = (gx - d.x).hypot(gz - d.z);
                assert!(
                    gap > r + 2.4,
                    "the garden at ({gx}, {gz}) overlaps {} ({gap:.1} apart)",
                    d.label
                );
            }
        }
    }

    /// The fountain is a wall now, so it must not be a wall the player starts inside of —
    /// the soft-collide pushes outward from the centre, and a spawn AT the centre has no
    /// direction to be pushed in.
    #[test]
    fn the_fountain_does_not_swallow_the_arrival() {
        let spawn = Vec2::new(0.0, 11.0);
        assert!(
            spawn.length() > FOUNTAIN_RADIUS,
            "the avatar arrives inside the fountain basin"
        );
        for (gx, gz, r) in CITY_GARDENS {
            assert!(
                Vec2::new(*gx, *gz).length() > FOUNTAIN_RADIUS + r,
                "the garden at ({gx}, {gz}) is planted in the fountain"
            );
        }
    }
}
