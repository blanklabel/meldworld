//! The co-op group between dives (SOC-1): the card in the corner of town that says who is in
//! it and where they are, and the one that asks you to join somebody else's.
//!
//! Forming up, inviting and starting are on the Co-op screen (`screens::render_lobby`).

use bevy::prelude::*;
use bevy::ui::Pressed;
use bevy::ui_widgets::Button;

use meld_client::glass;
use meld_client::net::{ClientCmd, GroupMember, Invitation, Place};

use crate::city::panel_open;
use crate::{CityRoot, CityUi, HeroRename, LobbyData, NetRes, Overlay, Screen, Session, Tutorial};

/// How long news about the group stays up.
const NEWS_SECS: f64 = 12.0;

impl LobbyData {
    /// Out of the group. What other groups have asked is not theirs to take away.
    pub(crate) fn forget_group(&mut self) {
        self.in_lobby = false;
        self.members.clear();
        self.invited.clear();
        self.code.clear();
        self.host.clear();
        self.seed = None;
        self.delve = None;
        self.conditions = 0;
        self.conditions_open = 0;
        self.my_ready = false;
        self.naming = false;
        self.invite_input.clear();
    }

    pub(crate) fn fresh_news(&self, now: f64) -> Option<&String> {
        self.news.as_ref().filter(|(_, at)| now - at < NEWS_SECS).map(|(n, _)| n)
    }

    pub(crate) fn has_a_seat(&self) -> bool {
        self.members.iter().filter(|m| !m.watching).count() < meld_proto::limits::PARTY_MAX
    }

    /// Why the group cannot start yet. The same rule as the server's `lobby.start`, which
    /// does not wait for anybody who is offline.
    pub(crate) fn waiting_on(&self) -> Option<String> {
        if let Some(m) = self.members.iter().find(|m| m.place == Place::Run) {
            return Some(format!("{} is still on a run.", m.name));
        }
        let mut playing = self.members.iter().filter(|m| m.place != Place::Offline && !m.watching).peekable();
        if playing.peek().is_none() {
            return Some("Someone has to play.".to_string());
        }
        (!playing.all(|m| m.ready)).then(|| "Everyone has to be ready to start.".to_string())
    }
}

/// A member's state in a word, and its colour.
pub(crate) fn standing(m: &GroupMember) -> (&'static str, Color) {
    match (m.place, m.ready) {
        (Place::Offline, _) => ("offline", glass::DIM),
        (Place::Run, _) => ("on a run", glass::TEXT),
        _ if m.watching => ("watching", glass::TEXT),
        (Place::Town, true) => ("ready", glass::GOOD),
        (Place::Town, false) => ("not ready", glass::DIM),
    }
}

#[derive(Component)]
pub(crate) struct GroupCard(u64);

#[derive(Component, Clone, Copy, PartialEq, Debug)]
pub(crate) enum GroupCardAct {
    Open,
    Join,
    Decline,
}

fn spawn_answers(r: &mut ChildSpawnerCommands, yes: &str, no: &str) {
    for (act, words) in [(GroupCardAct::Join, yes), (GroupCardAct::Decline, no)] {
        r.spawn((Button, act, glass::chip(act == GroupCardAct::Join)))
            .with_child(glass::text(words, 14.0, glass::TITLE));
    }
}

/// The invitation as a line of the Co-op screen, where letters go into the code box and so
/// cannot answer it.
pub(crate) fn spawn_invitation(r: &mut ChildSpawnerCommands, i: &Invitation) {
    r.spawn(glass::text(format!("{} wants you in their group", i.from), 18.0, glass::TITLE));
    spawn_answers(r, "Join", "No");
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_group_card(
    mut commands: Commands,
    time: Res<Time>,
    lobby: Res<LobbyData>,
    session: Res<Session>,
    city: Res<CityUi>,
    overlay: Res<Overlay>,
    drawn: Query<(Entity, &GroupCard)>,
    root: Query<Entity, With<CityRoot>>,
) {
    let news = lobby.fresh_news(time.elapsed_secs_f64());
    let hidden = session.entered || panel_open(&city, &overlay);
    let asking = lobby.invitations.first();
    let empty = asking.is_none() && !lobby.in_lobby && news.is_none();
    let key = glass::redraw_key(&(hidden || empty, asking, &lobby.members, &lobby.host, news));
    if drawn.single().is_ok_and(|(_, was)| was.0 == key) {
        return;
    }
    for (e, _) in &drawn {
        commands.entity(e).despawn();
    }
    let Ok(root) = root.single() else { return };
    if hidden || empty {
        return;
    }
    commands.entity(root).with_children(|p| {
        p.spawn((
            GroupCard(key),
            Node {
                position_type: PositionType::Absolute,
                right: Val::Px(12.0),
                top: Val::Px(12.0),
                width: Val::Px(300.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(6.0),
                padding: UiRect::all(Val::Px(14.0)),
                ..default()
            },
            glass::Skin::Sign.node(),
        ))
        .with_children(|c| {
            if let Some(i) = asking {
                c.spawn(glass::text(format!("{} wants you in their group", i.from), 18.0, glass::TITLE));
                let others: Vec<&str> = i.members.iter().filter(|m| **m != i.from).map(String::as_str).collect();
                if !others.is_empty() {
                    c.spawn(glass::text(format!("With {}", others.join(", ")), 14.0, glass::TEXT));
                }
                c.spawn(Node { column_gap: Val::Px(8.0), ..default() })
                    .with_children(|r| spawn_answers(r, "Join  [Y]", "No  [N]"));
            } else if lobby.in_lobby {
                c.spawn((Button, GroupCardAct::Open, glass::slim_row(false))).with_children(|r| {
                    r.spawn(glass::text("Your group", 18.0, glass::TITLE));
                    r.spawn(Node { flex_grow: 1.0, ..default() });
                    r.spawn(glass::text("C", 14.0, glass::DIM));
                });
                for m in &lobby.members {
                    c.spawn(Node { align_items: AlignItems::Center, column_gap: Val::Px(8.0), ..default() })
                        .with_children(|r| {
                            let art = if m.id == lobby.host { "ui_crown" } else { "ui_party" };
                            crate::icons::spawn_icon(r, None, art, 24.0);
                            let me = m.id == session.player_id;
                            r.spawn(glass::text(m.name.clone(), 14.0, if me { glass::TITLE } else { glass::TEXT }));
                            r.spawn(Node { flex_grow: 1.0, ..default() });
                            let (word, ink) = standing(m);
                            r.spawn(glass::text(word, 14.0, ink));
                        });
                }
            }
            if let Some(news) = news {
                c.spawn(glass::text(news.clone(), 14.0, glass::TEXT));
            }
        });
    });
}

fn act(what: GroupCardAct, net: &NetRes, session: &Session, lobby: &mut LobbyData, next: &mut NextState<Screen>) {
    if what == GroupCardAct::Open {
        next.set(Screen::Lobby);
        return;
    }
    if lobby.invitations.is_empty() {
        return;
    }
    let code = lobby.invitations.remove(0).code;
    if what == GroupCardAct::Join {
        net.0.send(ClientCmd::LobbyJoin { code, party: session.party.clone() });
        next.set_if_different(Screen::Lobby);
    } else {
        net.0.send(ClientCmd::LobbyDecline { code });
    }
}

pub(crate) fn group_card_click(
    pressed: Query<&GroupCardAct, Added<Pressed>>,
    net: NonSend<NetRes>,
    session: Res<Session>,
    mut lobby: ResMut<LobbyData>,
    mut next: ResMut<NextState<Screen>>,
) {
    for what in &pressed {
        act(*what, &net, &session, &mut lobby, &mut next);
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn answer_an_invitation(
    keys: Res<ButtonInput<KeyCode>>,
    net: NonSend<NetRes>,
    session: Res<Session>,
    city: Res<CityUi>,
    overlay: Res<Overlay>,
    rename: Res<HeroRename>,
    tutorial: Res<Tutorial>,
    mut lobby: ResMut<LobbyData>,
    mut next: ResMut<NextState<Screen>>,
) {
    // Wherever the card is not on screen, or a name is being typed, these are just letters.
    if lobby.invitations.is_empty()
        || session.entered
        || panel_open(&city, &overlay)
        || rename.slot.is_some()
        || tutorial.town_step.is_some()
    {
        return;
    }
    if keys.just_pressed(KeyCode::KeyY) {
        act(GroupCardAct::Join, &net, &session, &mut lobby, &mut next);
    } else if keys.just_pressed(KeyCode::KeyN) {
        act(GroupCardAct::Decline, &net, &session, &mut lobby, &mut next);
    }
}

/// A group outlives its dives, so the party it was joined with goes stale at the Drill Yard.
/// Send the new one as soon as it is mustered.
pub(crate) fn bring_who_was_mustered(
    net: NonSend<NetRes>,
    session: Res<Session>,
    lobby: Res<LobbyData>,
    mut sent: Local<Vec<String>>,
) {
    if !lobby.in_lobby {
        sent.clone_from(&session.party);
    } else if *sent != session.party && !session.entered {
        sent.clone_from(&session.party);
        net.0.send(ClientCmd::LobbyReady { ready: lobby.my_ready, party: Some(session.party.clone()) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn member(name: &str, ready: bool, place: Place) -> GroupMember {
        GroupMember { id: name.into(), name: name.into(), ready, watching: false, place }
    }

    #[test]
    fn a_group_waits_for_whoever_is_on_a_run_and_not_for_whoever_is_offline() {
        let mut g = LobbyData { members: vec![member("a", true, Place::Town)], ..default() };
        assert_eq!(g.waiting_on(), None);
        g.members.push(member("b", false, Place::Offline));
        assert_eq!(g.waiting_on(), None);
        g.members.push(member("c", false, Place::Town));
        assert!(g.waiting_on().unwrap().contains("ready"));
        g.members.push(member("d", false, Place::Run));
        assert_eq!(g.waiting_on().unwrap(), "d is still on a run.");
        assert!(!g.has_a_seat());
    }

    #[test]
    fn a_watcher_is_not_waited_for_and_takes_no_seat() {
        let watcher = |name: &str| GroupMember { watching: true, ..member(name, false, Place::Town) };
        let mut g = LobbyData { members: vec![watcher("a")], ..default() };
        assert_eq!(g.waiting_on().unwrap(), "Someone has to play.");
        g.members.push(member("b", true, Place::Town));
        assert_eq!(g.waiting_on(), None);
        g.members.extend(["c", "d"].map(|n| member(n, true, Place::Town)));
        assert!(g.has_a_seat());
        assert_eq!(standing(&g.members[0]).0, "watching");
    }

    #[test]
    fn leaving_a_group_keeps_what_others_have_asked() {
        let mut g = LobbyData { in_lobby: true, my_ready: true, code: "AB".into(), ..default() };
        g.invitations.push(meld_client::net::Invitation { code: "CD".into(), from: "x".into(), members: vec![] });
        g.forget_group();
        assert!(!g.in_lobby && !g.my_ready && g.code.is_empty());
        assert_eq!(g.invitations.len(), 1);
    }
}
