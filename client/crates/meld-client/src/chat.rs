//! Open, the box takes the keyboard before anything else in the game reads it, so no screen has
//! to know it exists.

use std::collections::{HashSet, VecDeque};

use bevy::input::keyboard::{Key, KeyboardFocusLost, KeyboardInput};
use bevy::input::InputSystems;
use bevy::prelude::*;
use bevy::ui::Pressed;
use bevy::ui_widgets::Button;

use meld_client::glass;
use meld_client::net::{ChatEvent, ClientCmd};
use meld_proto::realtime::chat::{Channel, Line, TEXT_MAX};

use crate::{LobbyData, NetRes, Screen};

/// How long a line stays on screen with the box closed, and how many do.
const LINGER_SECS: f64 = 14.0;
const LINGERING: usize = 5;
/// In a fight they stand beside the button, where the first hero's orders are not.
const LINGERING_IN_A_FIGHT: usize = 2;
/// Past the party's panel, which has the corner on a floor.
const BESIDE_THE_PARTY: f32 = 276.0;
/// Clear of the chat button, however many lines it says are new.
pub(crate) const BESIDE_THE_BUTTON: f32 = BESIDE_THE_PARTY + 160.0;
const KEPT: usize = 200;
/// Low enough that the open box stops short of the town's menu above it.
const LIST_HIGH: f32 = 112.0;
/// Clear of the town's menu, which is the taller neighbour.
const LIST_HIGH_IN_TOWN: f32 = 80.0;
const WIDTH: f32 = 384.0;

const WHISPER: Color = Color::srgb(0.87, 0.68, 0.98);
const GUILD: Color = Color::srgb(0.55, 0.82, 0.95);

struct Said {
    /// `None` for a word from the game rather than from a player.
    line: Option<Line>,
    text: String,
    /// Where the reader was, which is what "nearby" meant when it was said.
    in_town: bool,
    at: f64,
}

#[derive(Resource, Default)]
pub(crate) struct Chat {
    open: bool,
    input: String,
    channel: Option<Channel>,
    /// Whom a whisper goes to, and who whispered last.
    whom: String,
    answer: String,
    lines: VecDeque<Said>,
    unread: usize,
    blocked: Vec<String>,
    /// Whether there is a guild to talk to.
    pub(crate) guilded: bool,
    /// Whose line was pressed, for what can be done about them.
    chosen: Option<String>,
    /// Goes up with every change that needs the box drawn again.
    edition: u64,
    /// Keys pressed into the box that have not come up yet. The one that closed it is still
    /// down, and would be the next thing the game hears.
    down: HashSet<KeyCode>,
}

#[derive(Debug, PartialEq)]
enum Order {
    Say(Channel, Option<String>, String),
    /// Say what comes next there.
    Turn(Channel, String),
    Block(String, bool),
    Note(String),
}

const HELP: &str = "/w name, /r reply, /g group, /o guild, /n nearby, /e everyone, /block name, /unblock name";

impl Chat {
    fn channel(&self, grouped: bool) -> Channel {
        match self.channel {
            Some(Channel::Group) | None if !grouped => Channel::Party,
            Some(Channel::Guild) if !self.guilded => if grouped { Channel::Group } else { Channel::Party },
            None => Channel::Group,
            Some(c) => c,
        }
    }

    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    pub(crate) fn note(&mut self, text: impl Into<String>, at: f64) {
        self.push(Said { line: None, text: text.into(), in_town: true, at });
    }

    fn push(&mut self, said: Said) {
        self.lines.push_back(said);
        while self.lines.len() > KEPT {
            self.lines.pop_front();
        }
        self.edition += 1;
    }

    fn hear(&mut self, line: Line, me: &str, in_town: bool, at: f64) {
        if line.player_id != me {
            if !self.open {
                self.unread += 1;
            }
            if line.channel == Channel::Whisper {
                self.answer = line.username.clone();
            }
        }
        self.push(Said { text: line.text.clone(), line: Some(line), in_town, at });
    }

    fn set_open(&mut self, open: bool) {
        self.open = open;
        self.unread = 0;
        self.chosen = None;
        self.edition += 1;
    }

    fn turn_to(&mut self, channel: Channel, whom: String) {
        self.channel = Some(channel);
        if channel == Channel::Whisper {
            self.whom = whom;
        }
        self.edition += 1;
    }

    /// What was typed, as something to do.
    fn read(&self, typed: &str, now: Channel) -> Option<Order> {
        let typed = typed.trim();
        if typed.is_empty() {
            return None;
        }
        let Some(command) = typed.strip_prefix('/') else {
            let to = (now == Channel::Whisper).then(|| self.whom.clone());
            return Some(Order::Say(now, to, typed.to_string()));
        };
        let (word, rest) = command.split_once(' ').unwrap_or((command, ""));
        let rest = rest.trim();
        let there = |channel: Channel, whom: &str, text: &str| {
            if text.is_empty() {
                Order::Turn(channel, whom.to_string())
            } else {
                Order::Say(channel, (channel == Channel::Whisper).then(|| whom.to_string()), text.to_string())
            }
        };
        Some(match word.to_ascii_lowercase().as_str() {
            "g" | "group" => there(Channel::Group, "", rest),
            "o" | "guild" => there(Channel::Guild, "", rest),
            "n" | "nearby" => there(Channel::Party, "", rest),
            "e" | "everyone" | "all" => there(Channel::World, "", rest),
            "r" | "reply" if self.answer.is_empty() => Order::Note("Nobody has whispered to you yet.".into()),
            "r" | "reply" => there(Channel::Whisper, &self.answer, rest),
            "w" | "whisper" | "block" | "unblock" if rest.is_empty() => Order::Note(format!("Say who: /{word} name")),
            "w" | "whisper" => {
                let (whom, text) = rest.split_once(' ').unwrap_or((rest, ""));
                there(Channel::Whisper, whom, text.trim())
            }
            "block" => Order::Block(rest.to_string(), true),
            "unblock" => Order::Block(rest.to_string(), false),
            _ => Order::Note(HELP.into()),
        })
    }

    /// The channels there are to pick from, in the order [Tab] goes round them.
    fn rooms(&self, grouped: bool) -> Vec<Channel> {
        let mut rooms = Vec::new();
        if grouped {
            rooms.push(Channel::Group);
        }
        if self.guilded {
            rooms.push(Channel::Guild);
        }
        rooms.extend([Channel::Party, Channel::World]);
        if !self.whom.is_empty() {
            rooms.push(Channel::Whisper);
        }
        rooms
    }

    fn room_name(&self, channel: Channel, in_town: bool) -> String {
        match channel {
            Channel::Group => "Group".into(),
            Channel::Guild => "Guild".into(),
            Channel::Party if in_town => "Town".into(),
            Channel::Party => "Delve".into(),
            Channel::World => "Everyone".into(),
            Channel::Whisper => format!("To {}", self.whom),
        }
    }
}

fn ink(channel: Channel) -> Color {
    match channel {
        Channel::Group => glass::GOOD,
        Channel::Guild => GUILD,
        Channel::Party => glass::TEXT,
        Channel::World => glass::EDGE,
        Channel::Whisper => WHISPER,
    }
}

/// Who said it and where, then what they said.
fn heading(said: &Said, me: &str) -> (String, Color) {
    let Some(line) = &said.line else { return (String::new(), glass::DIM) };
    let name = line.tag.as_ref().map_or_else(|| line.username.clone(), |t| format!("[{t}] {}", line.username));
    let who = match (&line.to, line.player_id == me) {
        (Some(to), true) => format!("To {to}"),
        (Some(_), false) => format!("{name} whispers"),
        (None, _) => match line.channel {
            Channel::Group => format!("{name}, group"),
            Channel::Guild => format!("{name}, guild"),
            Channel::World => format!("{name}, everyone"),
            _ if said.in_town => format!("{name}, town"),
            _ => name,
        },
    };
    (format!("{who}:"), ink(line.channel))
}

fn obey(chat: &mut Chat, order: Order, net: &NetRes, at: f64) {
    match order {
        Order::Say(channel, to, text) => net.0.send(ClientCmd::ChatSay { channel, to, text }),
        Order::Turn(channel, whom) => chat.turn_to(channel, whom),
        Order::Block(username, blocked) => net.0.send(ClientCmd::ChatBlock { username, blocked }),
        Order::Note(text) => chat.note(text, at),
    }
}

/// `Session::entered` will not do: a group's run starts without setting it.
fn in_town(screen: &Screen) -> bool {
    matches!(screen, Screen::City | Screen::Lobby)
}

/// Where there is somebody to talk to. A box already open stays open anywhere else: it has the
/// keyboard, and the next letter would otherwise skip a card or leave the game.
fn is_place_for_it(screen: &Screen) -> bool {
    matches!(screen, Screen::City | Screen::Lobby | Screen::Overworld | Screen::Battle)
}

fn hear(
    net: NonSend<NetRes>,
    time: Res<Time>,
    screen: Res<State<Screen>>,
    mut chat: ResMut<Chat>,
) {
    let at = time.elapsed_secs_f64();
    while let Some(ev) = net.0.try_chat() {
        match ev {
            ChatEvent::Line(line) => chat.hear(line, &net.0.account_id(), in_town(screen.get()), at),
            ChatEvent::Refused(why) => chat.note(why, at),
            ChatEvent::Blocked { names, news } => {
                if news {
                    let was = std::mem::take(&mut chat.blocked);
                    for n in names.iter().filter(|n| !was.contains(n)) {
                        chat.note(format!("You won't hear {n} any more. /unblock {n} undoes it."), at);
                    }
                    for n in was.iter().filter(|n| !names.contains(n)) {
                        chat.note(format!("You can hear {n} again."), at);
                    }
                }
                chat.blocked = names;
                chat.chosen = None;
                chat.edition += 1;
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn take_the_keyboard(
    mut pressed: MessageReader<KeyboardInput>,
    mut unfocused: MessageReader<KeyboardFocusLost>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut chat: ResMut<Chat>,
    lobby: Res<LobbyData>,
    house: Res<crate::guild_house::GuildHouse>,
    screen: Res<State<Screen>>,
    net: NonSend<NetRes>,
    time: Res<Time>,
) {
    let may_open = is_place_for_it(screen.get()) && !house.is_writing();
    // A phone lets go of Return in the frame it is pressed, so `down` has forgotten it by the end.
    let was_open = chat.open;
    for ev in pressed.read() {
        if !ev.state.is_pressed() {
            if chat.down.contains(&ev.key_code) {
                chat.down.remove(&ev.key_code);
            }
            continue;
        }
        if !chat.open {
            if may_open && !ev.repeat && matches!(&ev.logical_key, Key::Character(c) if c == "/") {
                chat.set_open(true);
                chat.down.insert(ev.key_code);
                keys.reset_all();
            }
            continue;
        }
        chat.down.insert(ev.key_code);
        match &ev.logical_key {
            Key::Escape => {
                chat.input.clear();
                chat.set_open(false);
            }
            Key::Enter => {
                let typed = std::mem::take(&mut chat.input);
                let now = chat.channel(lobby.in_lobby);
                let order = chat.read(&typed, now);
                // A word about how it works, or a change of room, is not the end of writing.
                let done = matches!(order, None | Some(Order::Say(..) | Order::Block(..)));
                if let Some(order) = order {
                    obey(&mut chat, order, &net, time.elapsed_secs_f64());
                }
                if done {
                    chat.set_open(false);
                }
            }
            Key::Tab => {
                let rooms = chat.rooms(lobby.in_lobby);
                let now = chat.channel(lobby.in_lobby);
                let i = rooms.iter().position(|r| *r == now).unwrap_or(0);
                let whom = chat.whom.clone();
                chat.turn_to(rooms[(i + 1) % rooms.len()], whom);
            }
            Key::Backspace => {
                chat.input.pop();
            }
            Key::Space => type_in(&mut chat, " "),
            Key::Character(c) => type_in(&mut chat, c),
            _ => {}
        }
    }
    if unfocused.read().next().is_some() && !chat.down.is_empty() {
        chat.down.clear();
    }
    if chat.open || was_open {
        keys.reset_all();
    } else {
        for k in &chat.down {
            keys.reset(*k);
        }
    }
}

fn type_in(chat: &mut Chat, typed: &str) {
    for c in typed.chars().filter(|c| !c.is_control()) {
        if chat.input.chars().count() < TEXT_MAX {
            chat.input.push(c);
        }
    }
}

#[derive(Component)]
struct ChatRoot(u64);

#[derive(Component)]
struct ChatTyped;

#[derive(Component)]
struct ChatList;

/// Past the end, which layout brings back to the newest line.
const NEWEST: f32 = 1.0e6;

/// Where a list drawn again starts: where it was being read, or at the newest line if it was there.
fn reading_at(at: f32, hidden: f32) -> f32 {
    if at + 1.0 < hidden { at } else { NEWEST }
}

#[derive(Component, Clone)]
enum ChatAct {
    Open,
    Send,
    Room(Channel),
    Choose(String),
    Whisper(String),
    Block(String),
}

fn click(
    pressed: Query<&ChatAct, Added<Pressed>>,
    net: NonSend<NetRes>,
    lobby: Res<LobbyData>,
    time: Res<Time>,
    mut chat: ResMut<Chat>,
) {
    for act in &pressed {
        match act.clone() {
            ChatAct::Open => chat.set_open(true),
            ChatAct::Send => {
                let typed = std::mem::take(&mut chat.input);
                let now = chat.channel(lobby.in_lobby);
                if let Some(order) = chat.read(&typed, now) {
                    obey(&mut chat, order, &net, time.elapsed_secs_f64());
                }
                chat.set_open(false);
            }
            ChatAct::Room(c) => {
                let whom = chat.whom.clone();
                chat.turn_to(c, whom);
            }
            ChatAct::Choose(who) => {
                chat.chosen = (chat.chosen.as_ref() != Some(&who)).then_some(who);
                chat.edition += 1;
            }
            ChatAct::Whisper(who) => {
                chat.chosen = None;
                chat.turn_to(Channel::Whisper, who);
            }
            ChatAct::Block(who) => obey(&mut chat, Order::Block(who, true), &net, time.elapsed_secs_f64()),
        }
    }
}

fn draw(
    mut commands: Commands,
    chat: Res<Chat>,
    lobby: Res<LobbyData>,
    net: NonSend<NetRes>,
    screen: Res<State<Screen>>,
    time: Res<Time>,
    drawn: Query<(Entity, &ChatRoot)>,
    list: Query<(&ScrollPosition, &ComputedNode), With<ChatList>>,
) {
    let shown = chat.open || is_place_for_it(screen.get());
    let now = time.elapsed_secs_f64();
    let fighting = *screen.get() == Screen::Battle;
    let most = if fighting { LINGERING_IN_A_FIGHT } else { LINGERING };
    let fresh = chat.lines.iter().rev().take(most).take_while(|s| now - s.at < LINGER_SECS).count();
    let channel = chat.channel(lobby.in_lobby);
    let key = glass::redraw_key(&(
        (screen.get(), chat.open, chat.edition, chat.unread),
        if chat.open { 0 } else { fresh },
        (lobby.in_lobby, chat.guilded),
    ));
    if drawn.single().is_ok_and(|(_, was)| was.0 == key) {
        return;
    }
    let from = list.iter().next().map_or(NEWEST, |(at, node)| {
        reading_at(at.0.y, (node.content_size().y - node.size().y) * node.inverse_scale_factor())
    });
    for (e, _) in &drawn {
        commands.entity(e).despawn();
    }
    let me = net.0.account_id();
    let node = Node {
        position_type: PositionType::Absolute,
        left: Val::Px(if *screen.get() == Screen::Overworld { BESIDE_THE_PARTY } else { 12.0 }),
        bottom: Val::Px(12.0),
        width: Val::Px(WIDTH),
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::FlexStart,
        row_gap: Val::Px(6.0),
        ..default()
    };
    if !shown {
        commands.spawn((ChatRoot(key), Node::default()));
        return;
    }
    if !chat.open {
        let button = |p: &mut ChildSpawnerCommands| {
            p.spawn((Button, ChatAct::Open, glass::chip_sized(chat.unread > 0, Val::Px(0.0)))).with_children(|b| {
                let (label, tint) = match chat.unread {
                    0 => ("Chat  /".to_string(), glass::DIM),
                    n => (format!("Chat  /   {n} new"), glass::TITLE),
                };
                b.spawn(glass::text(label, 14.0, tint));
            });
        };
        let said = |p: &mut ChildSpawnerCommands| {
            for said in chat.lines.iter().skip(chat.lines.len() - fresh) {
                p.spawn((
                    Node {
                        width: Val::Px(WIDTH),
                        padding: UiRect::axes(Val::Px(8.0), Val::Px(2.0)),
                        column_gap: Val::Px(6.0),
                        ..default()
                    },
                    BackgroundColor(glass::GLASS_THIN),
                ))
                .with_children(|r| words(r, said, &me));
            }
        };
        if fighting {
            let row = Node { flex_direction: FlexDirection::Row, align_items: AlignItems::FlexEnd, width: Val::Auto, ..node };
            commands.spawn((ChatRoot(key), GlobalZIndex(45), row)).with_children(|p| {
                button(p);
                p.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(2.0), ..default() }).with_children(said);
            });
        } else {
            commands.spawn((ChatRoot(key), GlobalZIndex(45), node)).with_children(|p| {
                said(p);
                button(p);
            });
        }
        return;
    }
    let open = Node { padding: UiRect::all(Val::Px(14.0)), ..node };
    commands.spawn((ChatRoot(key), GlobalZIndex(600), open, glass::Skin::Sign.node())).with_children(|p| {
        p.spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Px(if *screen.get() == Screen::City { LIST_HIGH_IN_TOWN } else { LIST_HIGH }),
                flex_direction: FlexDirection::Column,
                overflow: Overflow::scroll_y(),
                ..default()
            },
            ChatList,
            ScrollPosition(Vec2::new(0.0, from)),
        ))
        .with_children(|list| {
            if chat.lines.is_empty() {
                list.spawn(glass::text("Nobody has said anything yet.", 14.0, glass::DIM));
            }
            for said in &chat.lines {
                let theirs = said.line.as_ref().filter(|l| l.player_id != me);
                let lit = theirs.is_some_and(|l| chat.chosen.as_ref() == Some(&l.username));
                let mut row = list.spawn(glass::slim_row(lit));
                if let Some(l) = theirs {
                    row.insert((Button, ChatAct::Choose(l.username.clone())));
                }
                row.entry::<Node>().and_modify(|mut n| {
                    n.align_items = AlignItems::FlexStart;
                    // A wrapped line also reports its height at one letter wide, and the list
                    // would scroll past its own end into nothing.
                    n.overflow = Overflow::clip();
                });
                row.with_children(|r| words(r, said, &me));
            }
        });
        let chips = || Node { column_gap: Val::Px(6.0), align_items: AlignItems::Center, ..default() };
        if let Some(who) = &chat.chosen {
            p.spawn(chips()).with_children(|r| {
                r.spawn(glass::text(who.clone(), 14.0, glass::TITLE));
                for (act, label) in [(ChatAct::Whisper(who.clone()), "Whisper"), (ChatAct::Block(who.clone()), "Block")] {
                    r.spawn((Button, act, glass::chip_sized(false, Val::Px(0.0))))
                        .with_child(glass::text(label, 14.0, glass::TEXT));
                }
            });
        }
        p.spawn(chips()).with_children(|r| {
            for room in chat.rooms(lobby.in_lobby) {
                r.spawn((Button, ChatAct::Room(room), glass::chip_sized(room == channel, Val::Px(0.0))))
                    .with_child(glass::text(chat.room_name(room, in_town(screen.get())), 14.0, ink(room)));
            }
        });
        p.spawn(Node { width: Val::Percent(100.0), ..chips() }).with_children(|r| {
            r.spawn((
                crate::phone_keys::TypingNow,
                Node {
                    flex_grow: 1.0,
                    flex_basis: Val::Px(0.0),
                    min_height: Val::Px(36.0),
                    align_items: AlignItems::Center,
                    padding: UiRect::axes(Val::Px(12.0), Val::Px(6.0)),
                    ..default()
                },
                glass::Skin::SlotOn.node(),
            ))
            .with_child((ChatTyped, glass::text("", 14.0, glass::TITLE)));
            r.spawn((Button, ChatAct::Send, glass::chip_sized(true, Val::Px(0.0))))
                .with_child(glass::text("Send", 14.0, glass::TITLE));
        });
        p.spawn(glass::text("[Enter] send  [Tab] who hears  [Esc] close  /? more", 14.0, glass::DIM));
    });
}

fn words(r: &mut ChildSpawnerCommands, said: &Said, me: &str) {
    let (who, tint) = heading(said, me);
    if let Some(flag) = said.line.as_ref().and_then(|l| l.flag) {
        r.spawn(crate::guild_flags::flag(flag, 1.0));
    }
    if !who.is_empty() {
        r.spawn((Node { flex_shrink: 0.0, ..default() }, glass::text(who, 14.0, tint)));
    }
    let tint = if said.line.is_some() { glass::TEXT } else { glass::DIM };
    r.spawn((
        Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), min_width: Val::Px(0.0), ..default() },
        TextLayout { linebreak: bevy::text::LineBreak::WordOrCharacter, ..default() },
        glass::text(said.text.clone(), 14.0, tint),
    ));
}

/// What is being typed is written in place: the list above it keeps where it was scrolled to.
fn draw_typed(chat: Res<Chat>, time: Res<Time>, mut typed: Query<&mut Text, With<ChatTyped>>) {
    for mut t in &mut typed {
        t.set_if_neq(Text(format!("{}{}", chat.input, glass::caret(time.elapsed_secs(), true))));
    }
}

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<Chat>()
        .add_systems(PreUpdate, take_the_keyboard.after(InputSystems))
        .add_systems(Update, (hear, click, draw, draw_typed).chain())
        // Whoever signs in next was not there for any of it.
        .add_systems(OnEnter(Screen::Join), |mut chat: ResMut<Chat>| *chat = Chat::default());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(from: &str, channel: Channel, text: &str) -> Line {
        Line { player_id: from.into(), username: from.into(), text: text.into(), channel, to: None, tag: None, flag: None, ts: 0 }
    }

    #[test]
    fn what_is_typed_says_where_it_goes() {
        let mut c = Chat { answer: "cleo".into(), whom: "bert".into(), ..default() };
        let say = |ch, to: Option<&str>, t: &str| Some(Order::Say(ch, to.map(String::from), t.into()));
        assert_eq!(c.read("  hello / all ", Channel::Party), say(Channel::Party, None, "hello / all"));
        assert_eq!(c.read("hello", Channel::Whisper), say(Channel::Whisper, Some("bert"), "hello"));
        assert_eq!(c.read("/w dan see you", Channel::Party), say(Channel::Whisper, Some("dan"), "see you"));
        assert_eq!(c.read("/r yes", Channel::Party), say(Channel::Whisper, Some("cleo"), "yes"));
        assert_eq!(c.read("/G go", Channel::Party), say(Channel::Group, None, "go"));
        assert_eq!(c.read("/w dan", Channel::Party), Some(Order::Turn(Channel::Whisper, "dan".into())));
        assert_eq!(c.read("/unblock dan", Channel::Party), Some(Order::Block("dan".into(), false)));
        assert_eq!(c.read("   ", Channel::Party), None);
        for unclear in ["/block", "/w", "/dance", "/"] {
            assert!(matches!(c.read(unclear, Channel::World), Some(Order::Note(_))), "{unclear} was said aloud");
        }
        c.answer.clear();
        assert!(matches!(c.read("/r yes", Channel::Party), Some(Order::Note(_))));
    }

    #[test]
    fn a_group_is_who_you_talk_to_while_you_have_one() {
        let mut c = Chat::default();
        assert_eq!((c.channel(true), c.channel(false)), (Channel::Group, Channel::Party));
        c.turn_to(Channel::Group, String::new());
        assert_eq!(c.channel(false), Channel::Party, "talking to a group that is gone");
        c.turn_to(Channel::World, String::new());
        assert_eq!(c.channel(true), Channel::World);
        assert!(!c.rooms(false).contains(&Channel::Group));
        c.turn_to(Channel::Guild, String::new());
        assert_eq!((c.channel(true), c.channel(false)), (Channel::Group, Channel::Party), "no guild to talk to");
        c.guilded = true;
        assert_eq!(c.channel(false), Channel::Guild);
        assert!(c.rooms(false).contains(&Channel::Guild));
    }

    #[test]
    fn only_what_others_said_while_it_was_closed_is_unread() {
        let mut c = Chat::default();
        c.hear(line("me", Channel::Party, "a"), "me", true, 0.0);
        c.hear(line("bert", Channel::Party, "b"), "me", true, 0.0);
        assert_eq!(c.unread, 1);
        c.set_open(true);
        c.hear(line("bert", Channel::Party, "c"), "me", true, 0.0);
        assert_eq!(c.unread, 0);
        for _ in 0..KEPT * 2 {
            c.hear(line("bert", Channel::Party, "d"), "me", true, 0.0);
        }
        assert_eq!(c.lines.len(), KEPT);
    }

    fn typing() -> App {
        let mut app = App::new();
        app.add_message::<KeyboardInput>()
            .add_message::<KeyboardFocusLost>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<Key>>()
            .init_resource::<Chat>()
            .init_resource::<LobbyData>()
            .init_resource::<crate::guild_house::GuildHouse>()
            .insert_resource(State::new(Screen::City))
            .init_resource::<Time>()
            .insert_non_send(NetRes(meld_client::net::start(String::new())))
            .add_systems(PreUpdate, (bevy::input::keyboard::keyboard_input_system, take_the_keyboard).chain());
        app
    }

    fn key(app: &mut App, key_code: KeyCode, logical_key: Key, down: bool, repeat: bool) {
        let state = if down { bevy::input::ButtonState::Pressed } else { bevy::input::ButtonState::Released };
        app.world_mut().write_message(KeyboardInput {
            key_code,
            logical_key,
            state,
            text: None,
            repeat,
            window: Entity::PLACEHOLDER,
        });
        app.update();
    }

    /// Every key in the game is read from `ButtonInput`, so this is the whole promise.
    #[test]
    fn nothing_typed_into_the_box_reaches_the_game() {
        let mut app = typing();
        let ch = |c: &str| Key::Character(c.into());
        let silent = |app: &App, after: &str| {
            let keys = app.world().resource::<ButtonInput<KeyCode>>();
            assert_eq!(keys.get_pressed().count() + keys.get_just_pressed().count(), 0, "the game heard {after}");
        };
        key(&mut app, KeyCode::KeyW, ch("w"), true, false);
        assert!(app.world().resource::<ButtonInput<KeyCode>>().pressed(KeyCode::KeyW));
        key(&mut app, KeyCode::Slash, ch("/"), true, false);
        silent(&app, "the key that opened it, or the step being taken");
        for (code, c) in [(KeyCode::KeyE, "e"), (KeyCode::KeyT, "T")] {
            key(&mut app, code, ch(c), true, false);
            silent(&app, c);
        }
        assert_eq!(app.world().resource::<Chat>().input, "eT");
        key(&mut app, KeyCode::Enter, Key::Enter, true, false);
        assert!(!app.world().resource::<Chat>().open);
        silent(&app, "the Enter that sent it");
        key(&mut app, KeyCode::Enter, Key::Enter, true, true);
        silent(&app, "that Enter, held down");
        key(&mut app, KeyCode::Enter, Key::Enter, false, false);
        key(&mut app, KeyCode::Enter, Key::Enter, true, false);
        assert!(app.world().resource::<ButtonInput<KeyCode>>().just_pressed(KeyCode::Enter));
    }

    #[test]
    fn a_phones_return_which_is_up_again_at_once_does_not_reach_the_game_either() {
        let mut app = typing();
        app.world_mut().resource_mut::<Chat>().set_open(true);
        app.world_mut().write_message(KeyboardInput {
            key_code: KeyCode::Enter,
            logical_key: Key::Enter,
            state: bevy::input::ButtonState::Pressed,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
        key(&mut app, KeyCode::Enter, Key::Enter, false, false);
        assert!(!app.world().resource::<Chat>().open);
        assert!(!app.world().resource::<ButtonInput<KeyCode>>().just_pressed(KeyCode::Enter));
    }

    #[test]
    fn a_run_ending_mid_word_does_not_hand_the_keyboard_back() {
        let mut app = typing();
        let slash = || Key::Character("/".into());
        key(&mut app, KeyCode::Slash, slash(), true, false);
        app.insert_resource(State::new(Screen::Ended));
        key(&mut app, KeyCode::Space, Key::Space, true, false);
        assert!(!app.world().resource::<ButtonInput<KeyCode>>().just_pressed(KeyCode::Space));
        key(&mut app, KeyCode::Escape, Key::Escape, true, false);
        assert!(!app.world().resource::<ButtonInput<KeyCode>>().just_pressed(KeyCode::Escape));
        key(&mut app, KeyCode::Slash, slash(), false, false);
        key(&mut app, KeyCode::Slash, slash(), true, false);
        assert!(!app.world().resource::<Chat>().open, "there is no chat to open there");
    }

    #[test]
    fn a_stroke_in_a_motto_is_not_the_chat() {
        let mut app = typing();
        app.insert_resource(crate::guild_house::GuildHouse::writing_a_motto());
        key(&mut app, KeyCode::Slash, Key::Character("/".into()), true, false);
        assert!(!app.world().resource::<Chat>().open);
    }

    #[test]
    fn a_new_line_does_not_move_somebody_reading_back() {
        assert_eq!(reading_at(120.0, 400.0), 120.0);
        for (at, hidden) in [(400.0, 400.0), (NEWEST, 400.0), (0.0, -30.0)] {
            assert_eq!(reading_at(at, hidden), NEWEST);
        }
    }
}
