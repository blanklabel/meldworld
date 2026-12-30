//! The two cards at a delve's mouth. One stops a player at The Underfold's who has not finished The
//! Sunken Garden (DG-115), and offers to take them to the garden's. The other says at the garden's
//! that they have finished it, and offers to play it again from the start (DG-181).

use bevy::ui::Pressed;

use super::*;
use crate::city::{travel_to, CityAction, CITY_DISTRICTS};
use crate::delve_coach::DelveCoach;
use meld_proto::delves::{by_key, first_delve_done, DEEP, FIRST, LAST_STAND_FLOOR};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Card {
    /// The garden comes first.
    First,
    /// It is finished, and can be played again.
    Again,
}

#[derive(Component)]
pub(crate) struct CardRoot;

#[derive(Component, Clone, Copy, PartialEq)]
pub(crate) enum Answer {
    No,
    Yes,
}

fn at_the_mouth_of(at: Option<usize>, key: &str) -> bool {
    at.is_some_and(|i| matches!(CITY_DISTRICTS[i].action, CityAction::Delve(k) if k == key))
}

/// Whether going down at `at` is barred until the garden is finished.
pub(crate) fn barred(at: Option<usize>, owned: &[String]) -> bool {
    at_the_mouth_of(at, DEEP) && !first_delve_done(owned)
}

/// Whether `at` is the garden's mouth, for an account that has finished it.
pub(crate) fn finished(at: Option<usize>, owned: &[String]) -> bool {
    at_the_mouth_of(at, FIRST) && first_delve_done(owned)
}

impl Card {
    fn lines(self) -> [String; 3] {
        let name = |key| by_key(key).map_or(key, |d| d.name);
        let (garden, deep) = (name(FIRST), name(DEEP));
        match self {
            Card::First => [
                format!("Finish {garden} first"),
                format!("{deep} is ten floors, far deeper and harder. You are not ready for it yet."),
                format!("It opens once you reach the last stand on floor {LAST_STAND_FLOOR} of {garden}."),
            ],
            Card::Again => [
                "You've finished the tutorial".into(),
                format!("{garden} is where new players learn the game, and you've been through it. {deep} is next."),
                "You can play it again from the very start: an Explorer in the starting kit, the others met on the way, \
                 and Tansy explaining everything. Your own party and their gear stay here, safe."
                    .into(),
            ],
        }
    }

    fn answers(self) -> [(Answer, &'static str); 2] {
        match self {
            Card::First => [(Answer::No, "Not now [Esc]"), (Answer::Yes, "Take me there [Enter]")],
            Card::Again => [(Answer::No, "Not now [Esc]"), (Answer::Yes, "Play it again [Enter]")],
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn card(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mut city: ResMut<CityUi>,
    pressed: Query<&Answer, Added<Pressed>>,
    root: Query<Entity, With<CardRoot>>,
    mut player: Query<&mut Transform, With<CityPlayer>>,
    mut again: ResMut<PlayItAgain>,
) {
    if let Some(card) = city.garden_card.filter(|_| !root.is_empty()) {
        let key = if keys.just_pressed(KeyCode::Escape) {
            Some(Answer::No)
        } else {
            keys.just_pressed(KeyCode::Enter).then_some(Answer::Yes)
        };
        if let Some(answer) = pressed.iter().next().copied().or(key) {
            city.garden_card = None;
            match (card, answer, player.single_mut()) {
                (Card::Again, Answer::Yes, _) => again.0 = true,
                (Card::First, Answer::Yes, Ok(mut tf)) => {
                    let garden = (0..CITY_DISTRICTS.len()).find(|i| at_the_mouth_of(Some(*i), FIRST));
                    if let Some(i) = garden {
                        travel_to(i, &mut city, &mut tf);
                    }
                }
                _ => {}
            }
        }
    }
    let Some(card) = city.garden_card else {
        for e in &root {
            commands.entity(e).despawn();
        }
        return;
    };
    if !root.is_empty() {
        return;
    }
    let [title, why, how] = card.lines();
    commands.spawn((CardRoot, GlobalZIndex(1000), glass::scrim())).with_children(|root| {
        root.spawn(glass::panel_capped(Val::Percent(90.0), Val::Px(460.0))).with_children(|p| {
            p.spawn(glass::text(title, 22.0, glass::TITLE));
            p.spawn(glass::divider());
            p.spawn(glass::text(why, 15.0, glass::TEXT));
            p.spawn(glass::text(how, 15.0, glass::TEXT));
            p.spawn(Node {
                justify_content: JustifyContent::FlexEnd,
                column_gap: Val::Px(12.0),
                margin: UiRect::top(Val::Px(8.0)),
                ..default()
            })
            .with_children(|row| {
                for (answer, says) in card.answers() {
                    let lit = answer == Answer::Yes;
                    let ink = if lit { glass::TITLE } else { glass::TEXT };
                    row.spawn((Button, answer, glass::chip(lit))).with_child(glass::text(says, 15.0, ink));
                }
            });
        });
    });
}

/// The player has asked for the garden from the start.
#[derive(Resource, Default)]
pub(crate) struct PlayItAgain(bool);

pub(crate) fn play_it_again(
    net: NonSend<NetRes>,
    mut asked: ResMut<PlayItAgain>,
    mut session: ResMut<Session>,
    mut unlocks: ResMut<UnlocksRes>,
    mut coach: ResMut<DelveCoach>,
    mut next: ResMut<NextState<Screen>>,
) {
    if !std::mem::take(&mut asked.0) || session.entered {
        return;
    }
    let party = std::mem::replace(&mut session.party, vec!["explorer".into()]);
    net.0.send(ClientCmd::EnterMaze {
        party: party.clone(),
        tutorial: false,
        hub: session.hub.clone(),
        dungeon_mode: true,
        delve: Some(FIRST.to_string()),
        conditions: 0,
        replay: true,
    });
    unlocks.replaying = Some(party);
    *coach = DelveCoach::afresh();
    session.entered = true;
    session.coop = false;
    session.delve = Some(FIRST);
    next.set(Screen::Descending);
}

/// Back in town, the party that waited there is the player's again.
pub(crate) fn the_replay_is_over(mut session: ResMut<Session>, mut unlocks: ResMut<UnlocksRes>, mut coach: ResMut<DelveCoach>) {
    if let Some(party) = unlocks.replaying.take() {
        session.party = party;
        *coach = DelveCoach::past_teaching();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mouth(key: &str) -> Option<usize> {
        CITY_DISTRICTS.iter().position(|d| matches!(d.action, CityAction::Delve(k) if k == key))
    }

    fn town(card_up: Card, at: &str) -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<PlayItAgain>()
            .insert_resource(CityUi { garden_card: Some(card_up), near: mouth(at), ..default() })
            .add_systems(Update, card);
        app.world_mut().spawn((CityPlayer, Transform::default()));
        app
    }

    #[test]
    fn only_the_deep_mouth_is_barred_and_only_until_the_garden_is_done() {
        assert!(barred(mouth(DEEP), &[]));
        assert!(!barred(mouth(FIRST), &[]) && !barred(None, &[]));
        let done: Vec<String> = meld_proto::delves::FIRST_DELVE_EARNS.iter().map(|k| k.to_string()).collect();
        assert!(!barred(mouth(DEEP), &done));
    }

    #[test]
    fn the_garden_says_it_is_finished_only_once_it_is() {
        let done: Vec<String> = meld_proto::delves::FIRST_DELVE_EARNS.iter().map(|k| k.to_string()).collect();
        assert!(finished(mouth(FIRST), &done));
        assert!(!finished(mouth(FIRST), &[]) && !finished(mouth(DEEP), &done) && !finished(None, &done));
    }

    #[test]
    fn asking_to_play_it_again_is_a_yes_and_nothing_else() {
        for (key, asked) in [(KeyCode::Escape, false), (KeyCode::Enter, true)] {
            let mut app = town(Card::Again, FIRST);
            app.update();
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(key);
            app.update();
            assert_eq!(app.world().resource::<PlayItAgain>().0, asked, "{key:?}");
            assert!(app.world().resource::<CityUi>().garden_card.is_none());
        }
    }

    #[test]
    fn the_party_left_in_town_is_there_when_the_replay_ends() {
        let party: Vec<String> = ["psyker", "keeper", "hunter", "shifter"].map(String::from).to_vec();
        let mut app = App::new();
        app.insert_resource(Session { party: vec!["psyker".into(), "resonant".into()], ..default() })
            .insert_resource(UnlocksRes { replaying: Some(party.clone()), ..default() })
            .init_resource::<DelveCoach>()
            .add_systems(Update, the_replay_is_over);
        app.update();
        assert_eq!(app.world().resource::<Session>().party, party);
        assert!(app.world().resource::<UnlocksRes>().replaying.is_none());
    }

    #[test]
    fn the_card_takes_you_to_the_garden_or_leaves_you_be() {
        for (key, lands) in [(KeyCode::Escape, mouth(DEEP)), (KeyCode::Enter, mouth(FIRST))] {
            let mut app = town(Card::First, DEEP);
            app.update();
            assert_eq!(app.world_mut().query::<&CardRoot>().iter(app.world()).count(), 1);
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(key);
            app.update();
            let city = app.world().resource::<CityUi>();
            assert!(city.garden_card.is_none() && city.near == lands, "{key:?}");
            assert_eq!(app.world_mut().query::<&CardRoot>().iter(app.world()).count(), 0);
        }
    }

    #[test]
    fn it_names_both_delves_and_what_opens_the_second() {
        let all = Card::First.lines().join(" ");
        for said in ["The Sunken Garden", "The Underfold", "floor 6"] {
            assert!(all.contains(said), "{all}");
        }
    }
}
