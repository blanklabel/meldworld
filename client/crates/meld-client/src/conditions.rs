//! The slider of delve conditions (DC-2): on a card at The Underfold's mouth, and in the co-op
//! lobby, where the leader has it. Nobody sees it before they have opened the first one.

use bevy::ecs::system::SystemParam;
use bevy::picking::hover::Hovered;
use bevy::ui::Pressed;

use super::*;
use meld_proto::delve_conditions::{counts, how_to_open, on, open_to, takes_them, CONDITIONS};

const STOP_WIDTH: f32 = 122.0;
const LINK_WIDTH: f32 = 14.0;
pub(crate) const SLIDER_WIDTH: f32 = (STOP_WIDTH + LINK_WIDTH) * CONDITIONS.len() as f32 + STOP_WIDTH;

/// The place on the slider that has this many on.
#[derive(Component, Clone, Copy)]
pub(crate) struct Stop(u8);

#[derive(Component)]
pub(crate) struct CardRoot;

/// `true` sets out.
#[derive(Component, Clone, Copy)]
pub(crate) struct Answer(bool);

#[derive(Resource, Default)]
pub(crate) struct Slider {
    dragging: bool,
    /// The shut stop last pressed, for saying what opens it.
    asked: Option<u8>,
}

/// What the slider shows.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Shown {
    pub on: u8,
    /// The most that can be on: in a group, what everybody playing has open.
    pub open: u8,
    /// What this account has open.
    pub own: u8,
    /// Whether this player may move it.
    pub mine: bool,
}

/// Whether going down `delve` stops at the card first.
pub(crate) fn asks(delve: &str, owned: &[String]) -> bool {
    takes_them(Some(delve)) && open_to(owned) > 0
}

/// The slider for the group in `lobby`, if anybody has a reason to look at it.
pub(crate) fn in_lobby(lobby: &LobbyData, me: &str, owned: &[String]) -> Option<Shown> {
    let own = open_to(owned);
    let there = lobby.in_lobby && takes_them(lobby.delve.as_deref()) && (own > 0 || lobby.conditions_open > 0);
    there.then_some(Shown { on: lobby.conditions, open: lobby.conditions_open, own, mine: lobby.host == me })
}

/// Moves the slider: the arrow keys, a press on a stop, or a drag along them.
#[derive(SystemParam)]
pub(crate) struct Hand<'w, 's> {
    keys: Res<'w, ButtonInput<KeyCode>>,
    mouse: Res<'w, ButtonInput<MouseButton>>,
    pressed: Query<'w, 's, &'static Stop, Added<Pressed>>,
    hovered: Query<'w, 's, (&'static Stop, &'static Hovered)>,
    slider: ResMut<'w, Slider>,
}

impl Hand<'_, '_> {
    /// Where the player has just moved it, if that is anywhere new and open.
    pub(crate) fn moves(&mut self, on: u8, open: u8) -> Option<u8> {
        let mut to = None;
        if self.keys.just_pressed(KeyCode::ArrowLeft) {
            to = on.checked_sub(1);
        } else if self.keys.just_pressed(KeyCode::ArrowRight) {
            to = Some(on + 1).filter(|n| usize::from(*n) <= CONDITIONS.len());
        }
        if let Some(stop) = self.pressed.iter().next() {
            to = Some(stop.0);
            self.slider.dragging = true;
        } else if self.slider.dragging {
            if self.mouse.pressed(MouseButton::Left) {
                to = self.hovered.iter().find(|(_, h)| h.get()).map(|(s, _)| s.0);
            } else {
                self.slider.dragging = false;
            }
        }
        let to = to?;
        let asked = (to > open).then_some(to);
        if self.slider.asked != asked {
            self.slider.asked = asked;
        }
        (to != on && to <= open).then_some(to)
    }
}

/// The lines under the slider, and whether each is a warning.
fn notes(s: &Shown, asked: Option<u8>) -> Vec<(String, bool)> {
    let mut lines = Vec::new();
    if !counts(s.on) {
        lines.push(("Not in the game yet: this will be an ordinary run, and it opens nothing.".to_string(), true));
    }
    let shut = asked.filter(|n| *n > s.open).unwrap_or(s.open + 1);
    if let Some(c) = CONDITIONS.get(usize::from(shut) - 1).filter(|_| s.mine) {
        lines.push(if s.own >= shut {
            (format!("{}: not everybody here has opened it.", c.name), asked.is_some())
        } else {
            (format!("{}: {}", c.name, how_to_open(usize::from(shut) - 1)), asked.is_some())
        });
    }
    lines
}

pub(crate) fn draw(p: &mut ChildSpawnerCommands, s: &Shown, slider: &Slider) {
    p.spawn(Node { align_self: AlignSelf::Center, align_items: AlignItems::Stretch, flex_shrink: 0.0, ..default() }).with_children(|row| {
        for n in 0..=CONDITIONS.len() as u8 {
            if n > 0 {
                let ink = if n <= s.on { glass::EDGE } else { glass::EDGE_SOFT };
                let node = Node { width: Val::Px(LINK_WIDTH), height: Val::Px(6.0), align_self: AlignSelf::Center, ..default() };
                row.spawn((node, BackgroundColor(ink)));
            }
            let (name, icon) = match usize::from(n).checked_sub(1) {
                None => ("None", "ui_stairs"),
                Some(i) if n > s.open => (CONDITIONS[i].name, "ui_lock"),
                Some(i) => (CONDITIONS[i].name, CONDITIONS[i].icon),
            };
            let lit = n <= s.on && (n > 0 || s.on == 0);
            let ink = match (n == s.on, n > s.open) {
                (true, _) => glass::TITLE,
                (_, true) => glass::DIM,
                _ => glass::TEXT,
            };
            let mut stop = if s.mine {
                row.spawn((Button, Stop(n), glass::tile(lit, STOP_WIDTH)))
            } else {
                row.spawn((glass::tile_shut(STOP_WIDTH), if lit { glass::Skin::SlotOn.node() } else { glass::Skin::Slot.node() }))
            };
            stop.with_children(|t| {
                crate::icons::spawn_icon(t, None, icon, 48.0);
                t.spawn((glass::text(name, 14.0, ink), TextLayout::justify(Justify::Center)));
            });
        }
    });
    for (line, warn) in notes(s, slider.asked) {
        p.spawn(glass::text(line, 14.0, if warn { glass::WARN } else { glass::DIM }));
    }
}

/// The pictures of what is on, for a run that is under way.
pub(crate) fn pictures(p: &mut ChildSpawnerCommands, n: u8, side: f32) {
    for c in on(n) {
        crate::icons::spawn_icon(p, None, c.icon, side);
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn card(
    mut commands: Commands,
    mut hand: Hand,
    net: NonSend<NetRes>,
    unlocks: Res<UnlocksRes>,
    mut city: ResMut<CityUi>,
    mut session: ResMut<Session>,
    mut next: ResMut<NextState<Screen>>,
    answers: Query<&Answer, Added<Pressed>>,
    root: Query<Entity, With<CardRoot>>,
    mut drawn: Local<Option<(Shown, Option<u8>)>>,
) {
    let own = open_to(&unlocks.owned);
    if city.conditions && !root.is_empty() {
        let on = session.conditions.min(own);
        if let Some(to) = hand.moves(on, own) {
            session.conditions = to;
        }
        let key = if hand.keys.just_pressed(KeyCode::Escape) {
            Some(false)
        } else {
            hand.keys.just_pressed(KeyCode::Enter).then_some(true)
        };
        if let Some(go) = answers.iter().next().map(|a| a.0).or(key) {
            city.conditions = false;
            if go {
                session.conditions = session.conditions.min(own);
                let conditions = session.conditions;
                crate::city::set_out(meld_proto::delve_conditions::DELVE, conditions, &mut session, &net, &mut next);
            }
        }
    }
    if !city.conditions {
        for e in &root {
            commands.entity(e).despawn();
        }
        if drawn.is_some() {
            *drawn = None;
            *hand.slider = Slider::default();
        }
        return;
    }
    let shown = Shown { on: session.conditions.min(own), open: own, own, mine: true };
    let want = Some((shown, hand.slider.asked));
    if *drawn == want && !root.is_empty() {
        return;
    }
    *drawn = want;
    for e in &root {
        commands.entity(e).despawn();
    }
    commands.spawn((CardRoot, GlobalZIndex(1000), glass::scrim())).with_children(|root| {
        root.spawn(glass::panel_capped(Val::Px(SLIDER_WIDTH + 60.0), Val::Percent(98.0))).with_children(|p| {
            let name = meld_proto::delves::by_key(meld_proto::delve_conditions::DELVE).map_or("", |d| d.name);
            p.spawn(glass::text(name, 28.0, glass::TITLE));
            p.spawn(glass::text("How hard do you want it? Each one adds to those before it.", 14.0, glass::TEXT));
            // Room for all of it from the start, so the slider does not move under the cursor.
            p.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(8.0), min_height: Val::Px(190.0), ..default() })
                .with_children(|p| draw(p, &shown, &hand.slider));
            p.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(6.0), min_height: Val::Px(126.0), ..default() }).with_children(|p| {
                for c in on(shown.on) {
                    p.spawn(Node { align_items: AlignItems::Center, column_gap: Val::Px(10.0), ..default() }).with_children(|r| {
                        crate::icons::spawn_icon(r, None, c.icon, 24.0);
                        r.spawn(glass::text(c.says, 14.0, glass::TEXT));
                    });
                }
            });
            p.spawn(Node { justify_content: JustifyContent::FlexEnd, column_gap: Val::Px(12.0), ..default() }).with_children(|row| {
                for (go, says) in [(false, "Not now [Esc]"), (true, "Go down [Enter]")] {
                    let ink = if go { glass::TITLE } else { glass::TEXT };
                    row.spawn((Button, Answer(go), glass::chip(go))).with_child(glass::text(says, 18.0, ink));
                }
            });
        });
    });
}

/// The leader's hand on the lobby's slider. The server's answer is what moves it.
pub(crate) fn lobby_slider(
    mut hand: Hand,
    net: NonSend<NetRes>,
    unlocks: Res<UnlocksRes>,
    mut session: ResMut<Session>,
    lobby: Res<LobbyData>,
) {
    if lobby.naming {
        return;
    }
    let Some(shown) = in_lobby(&lobby, &session.player_id, &unlocks.owned).filter(|s| s.mine) else { return };
    if let Some(conditions) = hand.moves(shown.on, shown.open) {
        session.conditions = conditions;
        net.0.send(ClientCmd::LobbyConditions { conditions });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use meld_proto::delves::{DEEP, FIRST, FIRST_DELVE_EARNS};

    fn opened(n: usize) -> Vec<String> {
        let garden = FIRST_DELVE_EARNS.iter().copied();
        garden.chain(CONDITIONS[..n].iter().map(|c| c.key)).map(String::from).collect()
    }

    fn at_the_mouth(open: usize, last: u8) -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin))
            .init_state::<Screen>()
            .insert_non_send(NetRes(crate::net::start("http://127.0.0.1:1".into())))
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<Slider>()
            .insert_resource(UnlocksRes { owned: opened(open), ..default() })
            .insert_resource(Session { conditions: last, ..default() })
            .insert_resource(CityUi { conditions: true, ..default() })
            .add_systems(Update, card);
        app.update();
        app
    }

    fn tap(app: &mut App, key: KeyCode) {
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(key);
        app.update();
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.release(key);
        keys.clear();
    }

    fn stop(app: &mut App, n: u8) -> Entity {
        let world = app.world_mut();
        world.query::<(Entity, &Stop)>().iter(world).find(|(_, s)| s.0 == n).expect("on the slider").0
    }

    fn cards(app: &mut App) -> usize {
        let world = app.world_mut();
        world.query::<&CardRoot>().iter(world).count()
    }

    #[test]
    fn nobody_is_asked_before_the_first_is_open_or_at_the_garden() {
        assert!(!asks(DEEP, &opened(0)));
        assert!(asks(DEEP, &opened(1)));
        assert!(!asks(FIRST, &opened(4)));
    }

    #[test]
    fn the_keys_move_it_no_further_than_is_open_and_enter_goes_down_with_that_many() {
        let mut app = at_the_mouth(2, 0);
        for want in [1, 2, 2, 2] {
            tap(&mut app, KeyCode::ArrowRight);
            assert_eq!(app.world().resource::<Session>().conditions, want);
        }
        assert_eq!(app.world().resource::<Slider>().asked, Some(3), "a shut stop says what opens it");
        tap(&mut app, KeyCode::ArrowLeft);
        assert_eq!(cards(&mut app), 1);
        tap(&mut app, KeyCode::Enter);
        let session = app.world().resource::<Session>();
        assert!(session.entered && session.conditions == 1 && session.delve == Some(DEEP));
        assert_eq!(cards(&mut app), 0);
    }

    #[test]
    fn escape_stays_in_town_and_keeps_what_was_chosen() {
        let mut app = at_the_mouth(3, 3);
        tap(&mut app, KeyCode::Escape);
        let session = app.world().resource::<Session>();
        assert!(!session.entered && session.conditions == 3);
        assert!(!app.world().resource::<CityUi>().conditions);
        assert_eq!(cards(&mut app), 0);
    }

    #[test]
    fn a_press_goes_straight_to_a_stop_and_a_drag_follows_the_cursor() {
        let mut app = at_the_mouth(3, 0);
        let on = |app: &App| app.world().resource::<Session>().conditions;
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Left);
        let e = stop(&mut app, 2);
        app.world_mut().entity_mut(e).insert(Pressed);
        app.update();
        assert_eq!(on(&app), 2);
        for (over, want) in [(3, 3), (4, 3), (1, 1)] {
            app.update();
            let e = stop(&mut app, over);
            app.world_mut().entity_mut(e).insert(Hovered(true));
            app.update();
            assert_eq!(on(&app), want, "dragged over {over}");
            if let Ok(mut e) = app.world_mut().get_entity_mut(e) {
                e.insert(Hovered(false));
            }
        }
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().release(MouseButton::Left);
        app.update();
        let e = stop(&mut app, 3);
        app.world_mut().entity_mut(e).insert(Hovered(true));
        app.update();
        assert_eq!(on(&app), 1, "let go");
    }

    #[test]
    fn a_shut_stop_names_what_opens_it_or_that_somebody_is_behind() {
        let s = Shown { on: 0, open: 1, own: 1, mine: true };
        assert_eq!(notes(&s, None), [(format!("{}: {}", CONDITIONS[1].name, how_to_open(1)), false)]);
        assert_eq!(notes(&s, Some(4)), [(format!("{}: {}", CONDITIONS[3].name, how_to_open(3)), true)]);
        let behind = Shown { own: 2, ..s };
        assert!(notes(&behind, None)[0].0.contains("not everybody here"));
        assert!(notes(&Shown { open: 4, own: 4, ..s }, None).is_empty());
        assert!(notes(&Shown { mine: false, ..s }, None).is_empty());
    }

    #[test]
    fn a_group_shows_it_to_everybody_and_only_the_leader_moves_it() {
        let lobby = |open, delve: &str| LobbyData {
            in_lobby: true,
            host: "a".into(),
            delve: Some(delve.into()),
            conditions_open: open,
            ..default()
        };
        assert!(in_lobby(&lobby(2, DEEP), "a", &opened(4)).is_some_and(|s| s.mine && s.open == 2));
        assert!(in_lobby(&lobby(2, DEEP), "b", &opened(2)).is_some_and(|s| !s.mine));
        assert!(in_lobby(&lobby(0, DEEP), "a", &opened(1)).is_some(), "the leader sees why it is shut");
        assert!(in_lobby(&lobby(0, DEEP), "b", &opened(0)).is_none());
        assert!(in_lobby(&lobby(0, FIRST), "a", &opened(4)).is_none());
    }
}
