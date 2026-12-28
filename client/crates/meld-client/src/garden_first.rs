//! The card that stops a player at The Underfold's mouth who has not finished The Sunken
//! Garden (DG-115), and offers to take them to the garden's.

use bevy::ui::Pressed;

use super::*;
use crate::city::{travel_to, CityAction, CITY_DISTRICTS};
use meld_proto::delves::{by_key, DEEP, FIRST, LAST_STAND_FLOOR};

#[derive(Component)]
pub(crate) struct CardRoot;

#[derive(Component, Clone, Copy, PartialEq)]
pub(crate) enum Answer {
    Stay,
    Garden,
}

/// Whether going down at `at` is barred until the garden is finished.
pub(crate) fn barred(at: Option<usize>, owned: &[String]) -> bool {
    let deep = |i: usize| matches!(CITY_DISTRICTS[i].action, CityAction::Delve(k) if k == DEEP);
    at.is_some_and(deep) && !meld_proto::delves::first_delve_done(owned)
}

fn lines() -> [String; 3] {
    let name = |key| by_key(key).map_or(key, |d| d.name);
    let (garden, deep) = (name(FIRST), name(DEEP));
    [
        format!("Finish {garden} first"),
        format!("{deep} is ten floors, far deeper and harder. You are not ready for it yet."),
        format!("It opens once you reach the last stand on floor {LAST_STAND_FLOOR} of {garden}, where your party grows."),
    ]
}

pub(crate) fn card(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mut city: ResMut<CityUi>,
    pressed: Query<&Answer, Added<Pressed>>,
    root: Query<Entity, With<CardRoot>>,
    mut player: Query<&mut Transform, With<CityPlayer>>,
) {
    if city.garden_first && !root.is_empty() {
        let key = if keys.just_pressed(KeyCode::Escape) {
            Some(Answer::Stay)
        } else {
            keys.just_pressed(KeyCode::Enter).then_some(Answer::Garden)
        };
        if let Some(answer) = pressed.iter().next().copied().or(key) {
            city.garden_first = false;
            let garden = CITY_DISTRICTS.iter().position(|d| matches!(d.action, CityAction::Delve(k) if k == FIRST));
            if let (Answer::Garden, Some(i), Ok(mut tf)) = (answer, garden, player.single_mut()) {
                travel_to(i, &mut city, &mut tf);
            }
        }
    }
    if !city.garden_first {
        for e in &root {
            commands.entity(e).despawn();
        }
        return;
    }
    if !root.is_empty() {
        return;
    }
    let [title, why, how] = lines();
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
                for (answer, says, lit) in
                    [(Answer::Stay, "Not now [Esc]", false), (Answer::Garden, "Take me there [Enter]", true)]
                {
                    let ink = if lit { glass::TITLE } else { glass::TEXT };
                    row.spawn((Button, answer, glass::chip(lit))).with_child(glass::text(says, 15.0, ink));
                }
            });
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mouth(key: &str) -> Option<usize> {
        CITY_DISTRICTS.iter().position(|d| matches!(d.action, CityAction::Delve(k) if k == key))
    }

    #[test]
    fn only_the_deep_mouth_is_barred_and_only_until_the_garden_is_done() {
        assert!(barred(mouth(DEEP), &[]));
        assert!(!barred(mouth(FIRST), &[]) && !barred(None, &[]));
        let done: Vec<String> = meld_proto::delves::FIRST_DELVE_EARNS.iter().map(|k| k.to_string()).collect();
        assert!(!barred(mouth(DEEP), &done));
    }

    #[test]
    fn the_card_takes_you_to_the_garden_or_leaves_you_be() {
        for (key, lands) in [(KeyCode::Escape, mouth(DEEP)), (KeyCode::Enter, mouth(FIRST))] {
            let mut app = App::new();
            app.add_plugins(MinimalPlugins)
                .init_resource::<ButtonInput<KeyCode>>()
                .insert_resource(CityUi { garden_first: true, near: mouth(DEEP), ..default() })
                .add_systems(Update, card);
            app.world_mut().spawn((CityPlayer, Transform::default()));
            app.update();
            assert_eq!(app.world_mut().query::<&CardRoot>().iter(app.world()).count(), 1);
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(key);
            app.update();
            let city = app.world().resource::<CityUi>();
            assert!(!city.garden_first && city.near == lands, "{key:?}");
            assert_eq!(app.world_mut().query::<&CardRoot>().iter(app.world()).count(), 0);
        }
    }

    #[test]
    fn it_names_both_delves_and_what_opens_the_second() {
        let all = lines().join(" ");
        for said in ["The Sunken Garden", "The Underfold", "floor 7"] {
            assert!(all.contains(said), "{all}");
        }
    }
}
