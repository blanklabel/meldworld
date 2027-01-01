//! Simple full-screen screens: Join (party builder), co-op Lobby, and the
//! Ended (extract/death) summary.
//! Extracted from `main.rs` during the module reorg.


use crate::phone_keys::PHONE;
use bevy::ui_widgets::Button;
use bevy::ui::Pressed;
use meld_client::glass;

use meld_client::net::{self, ClientCmd};

use super::*;
use crate::server::Server;

// ---------------------------------------------------------------- join -----

/// Picker metadata for a class (client-side; the authoritative stats live in
/// `balance.toml`, but the Join screen is pre-connection so it shows an at-a-glance
/// role + relative 0..5 ratings + kit). Ratings are qualitative, tuned to read the
/// class taxonomy (CLAUDE.md) at a glance, not the exact balance numbers.
pub(crate) struct ClassInfo {
    pub key: &'static str,
    pub name: &'static str,
    pub role: &'static str,
    pub hp: u8,
    pub atk: u8,
    pub spd: u8,
    pub mag: u8,
    pub def: u8,
}

pub(crate) const CLASS_INFO: [ClassInfo; 10] = [
    ClassInfo { key: "explorer", name: "Explorer", role: "The order that maps and anchors the world \u{2014} tempo and stability, not burst.", hp: 4, atk: 3, spd: 3, mag: 2, def: 3 },
    ClassInfo { key: "hunter", name: "Hunter", role: "The guild that disposes of dangerous creatures \u{2014} the martial baseline.", hp: 4, atk: 4, spd: 3, mag: 1, def: 3 },
    ClassInfo { key: "psyker", name: "Psyker", role: "Psychic channeler. Weaves persistent Foci from the back row.", hp: 2, atk: 1, spd: 3, mag: 5, def: 2 },
    ClassInfo { key: "resonant", name: "Resonant", role: "Healer. Innate Regen keeps the party standing.", hp: 3, atk: 2, spd: 3, mag: 4, def: 2 },
    ClassInfo { key: "shifter", name: "Shifter", role: "Rogue skirmisher. Fast, fragile, the only innate dodge.", hp: 2, atk: 4, spd: 5, mag: 1, def: 1 },
    ClassInfo { key: "phoenix_guard", name: "Phoenix Guard", role: "The Last City's anti-undead order \u{2014} a wall that hits the risen hardest.", hp: 5, atk: 3, spd: 1, mag: 1, def: 5 },
    ClassInfo { key: "smithwright", name: "Smithwright", role: "The Foundry's builder \u{2014} raises the field forge, and buys the party time.", hp: 4, atk: 4, spd: 2, mag: 1, def: 4 },
    ClassInfo { key: "keeper", name: "Keeper", role: "Open Flower grower \u{2014} sets up the still, and keeps everyone standing.", hp: 2, atk: 1, spd: 4, mag: 5, def: 2 },
    ClassInfo { key: "iron_hull", name: "Iron Hull Monk", role: "Ascetic of the rusting vessel \u{2014} staggers, roots, and answers a back rank with sound.", hp: 4, atk: 3, spd: 3, mag: 2, def: 3 },
    ClassInfo { key: "rift_knight", name: "Rift Knight", role: "Wall Defense drop-trooper \u{2014} teleports out of reach, then lands on one target.", hp: 3, atk: 5, spd: 3, mag: 1, def: 3 },
];

pub(crate) fn class_info(key: &str) -> &'static ClassInfo {
    CLASS_INFO.iter().find(|c| c.key == key).unwrap_or(&CLASS_INFO[0])
}

/// Which account-login field is being typed into: 0 = username, 1 = password, 2 = server,
/// None = no field (so 1-4 / arrows still drive the class picker).
#[derive(Resource, Default)]
pub(crate) struct LoginFocus(pub Option<u8>);

/// The login screen's looping backdrop. Bevy plays no video, so the source clip is
/// baked into a WebP frame sequence (`assets/loginscreens/`) and stepped here. The
/// clip is a slow push-in, which would jump on a plain loop, so it plays **ping-pong**
/// — forwards, then backwards — and joins itself seamlessly.
///
/// The handles live here only while a screen that shows it is up, so the frame textures are
/// handed back to the GPU afterwards.
#[derive(Resource, Default)]
pub(crate) struct LoginBg {
    frames: Vec<Handle<Image>>,
    idx: usize,
    forward: bool,
    t: f32,
}

impl LoginBg {
    fn load(&mut self, assets: &AssetServer) {
        *self = Self {
            frames: (0..LOGIN_BG_FRAMES)
                .map(|i| assets.load(format!("loginscreens/gears_and_forest/frame{i:03}.webp")))
                .collect(),
            forward: true,
            ..default()
        };
    }
}

const LOGIN_BG_FRAMES: usize = 120;
const LOGIN_BG_FPS: f32 = 12.0;
const LOGIN_BG_ASPECT: f32 = 16.0 / 9.0;

#[derive(Component)]
pub(crate) struct LoginBgImage;

#[derive(Component)]
pub(crate) struct JoinUserField; // clickable username box
#[derive(Component)]
pub(crate) struct JoinPassField; // clickable password box
#[derive(Component)]
pub(crate) struct JoinPlayBtn; // the same as Enter, for a phone
#[derive(Component)]
pub(crate) struct JoinServerField;
#[derive(Component)]
pub(crate) struct JoinServerText;
#[derive(Component)]
pub(crate) struct JoinServerNote;
#[derive(Component)]
pub(crate) struct JoinUserText;
#[derive(Component)]
pub(crate) struct JoinPassText;

/// KeyCode → character for typing an account username/password: lowercase letters
/// (uppercase with Shift), digits, and a couple of safe symbols.
pub(crate) fn typed_char(key: KeyCode, shift: bool) -> Option<char> {
    use KeyCode::*;
    let base = match key {
        KeyA => 'a', KeyB => 'b', KeyC => 'c', KeyD => 'd', KeyE => 'e', KeyF => 'f',
        KeyG => 'g', KeyH => 'h', KeyI => 'i', KeyJ => 'j', KeyK => 'k', KeyL => 'l',
        KeyM => 'm', KeyN => 'n', KeyO => 'o', KeyP => 'p', KeyQ => 'q', KeyR => 'r',
        KeyS => 's', KeyT => 't', KeyU => 'u', KeyV => 'v', KeyW => 'w', KeyX => 'x',
        KeyY => 'y', KeyZ => 'z',
        Digit0 => '0', Digit1 => '1', Digit2 => '2', Digit3 => '3', Digit4 => '4',
        Digit5 => '5', Digit6 => '6', Digit7 => '7', Digit8 => '8', Digit9 => '9',
        Minus if shift => '_',
        Minus => '-', Period => '.',
        _ => return None,
    };
    Some(if shift && base.is_ascii_alphabetic() { base.to_ascii_uppercase() } else { base })
}

/// Whether [`typed_char`] can write it. A phone may not put anything else in a password, or that
/// account could never be signed in to from a computer.
fn is_plain(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')
}

/// One labelled, clickable text field.
fn field_box(
    parent: &mut ChildSpawnerCommands,
    label: &str,
    width: f32,
    field_tag: impl Bundle,
    text_tag: impl Bundle,
) {
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: Val::Px(6.0),
            ..default()
        })
        .with_children(|r| {
            r.spawn((
                Text::new(label.to_string()),
                TextFont { font_size: FontSize::Px(14.0), ..default() },
                TextColor(glass::DIM),
            ));
            r.spawn((
                crate::phone_keys::TypingBox,
                field_tag,
                Node {
                    border_radius: BorderRadius::all(Val::Px(6.0)),
                    width: Val::Px(width),
                    height: Val::Px(30.0),
                    align_items: AlignItems::Center,
                    padding: UiRect::horizontal(Val::Px(8.0)),
                    overflow: Overflow::clip(),
                    ..default()
                },
                glass::Skin::Slot.node(),
            ))
            .with_children(|b| {
                b.spawn((
                    Text::new(String::new()),
                    text_tag,
                    TextFont { font_size: FontSize::Px(15.0), ..default() },
                    TextColor(glass::TEXT),
                ));
            });
        });
}

#[allow(clippy::type_complexity)]
pub(crate) fn join_ui(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut bg: ResMut<LoginBg>,
    mut login: ResMut<LoginFocus>,
    mut session: ResMut<Session>,
    server: Res<Server>,
) {
    bg.load(&assets);

    if session.username.is_empty() {
        session.username = server.last_name().to_string();
    }
    // A field is focused up front, so the first thing a player types lands in the
    // username instead of being swallowed (they should not have to find the click).
    login.0 = Some(u8::from(!session.username.is_empty()));

    commands
        .spawn((
            JoinRoot,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
        ))
        .with_children(|p| {
            backdrop(p, &bg);

            let mut window = p.spawn((glass::panel(Val::Px(600.0)), ZIndex(2)));
            window.entry::<Node>().and_modify(|mut n| n.align_items = AlignItems::Center);
            window.with_children(|p| {
                p.spawn(glass::text("MELDWORLD", 44.0, glass::TITLE));

                // Account login (real, persistent accounts): click a field and type;
                // TAB switches fields. New name → account is created on first login.
                p.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(18.0),
                    ..default()
                })
                .with_children(|row| {
                    field_box(row, "Username", 180.0, JoinUserField, JoinUserText);
                    field_box(row, "Password", 180.0, JoinPassField, JoinPassText);
                });
                field_box(p, "Server", 380.0, JoinServerField, JoinServerText);
                p.spawn((JoinServerNote, glass::text("", 14.0, glass::DIM)));
                p.spawn((Button, JoinPlayBtn, glass::chip(true)))
                    .with_child(glass::text(if PHONE { "Play" } else { "Play  [Enter]" }, 18.0, glass::TITLE));
                p.spawn(glass::text("A new name makes a new account. 8+ characters for the password.", 14.0, glass::DIM));

                // The season's Vanguard Board. The party used to be built here, but this
                // screen runs BEFORE login: it cannot know which classes the account owns,
                // so it could only offer all six and let the server clamp the answer. The
                // party is mustered in town (the Drill Yard), where the unlock set is
                // known. What belongs on a login screen is a reason to log in.
                p.spawn((
                    JoinBoardTitle,
                    glass::text("The Vanguard Wall", 18.0, glass::TITLE),
                    Node { margin: UiRect::top(Val::Px(12.0)), ..default() },
                ));
                p.spawn(glass::paper(Val::Percent(100.0))).with_children(|d| {
                    d.spawn((JoinBoardText, glass::text(BOARD_WAIT, 14.0, glass::INK)));
                });

                p.spawn((
                    StatusText,
                    Text::new(""),
                    TextFont { font_size: FontSize::Px(15.0), ..default() },
                    TextColor(glass::WARN),
                    Node { margin: UiRect::top(Val::Px(8.0)), ..default() },
                ));
            });
        });
}

/// The painting behind every screen that has no world to stand over, and the scrim that keeps small text
/// readable over it.
fn backdrop(p: &mut ChildSpawnerCommands, bg: &LoginBg) {
    p.spawn((
        LoginBgImage,
        ImageNode::new(bg.frames[0].clone()).with_color(BG_TINT),
        Node { position_type: PositionType::Absolute, ..default() },
        BackgroundColor(Color::BLACK),
        ZIndex(0),
    ));
    p.spawn((
        Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            ..default()
        },
        BackgroundColor(glass::SCRIM),
        ZIndex(1),
    ));
}

/// How far the backdrop is knocked down before any UI sits on it.
const BG_TINT: Color = Color::srgb(0.62, 0.62, 0.68);

/// Ping-pong the baked frame sequence behind the login panel.
pub(crate) fn login_bg_play(
    time: Res<Time>,
    images: Res<Assets<Image>>,
    mut bg: ResMut<LoginBg>,
    mut q: Query<&mut ImageNode, With<LoginBgImage>>,
) {
    let Ok(mut img) = q.single_mut() else { return };
    if bg.frames.is_empty() {
        return;
    }
    bg.t += time.delta_secs();
    while bg.t >= 1.0 / LOGIN_BG_FPS {
        bg.t -= 1.0 / LOGIN_BG_FPS;
        if bg.forward {
            if bg.idx + 1 >= bg.frames.len() {
                bg.forward = false;
            } else {
                bg.idx += 1;
            }
        } else if bg.idx == 0 {
            bg.forward = true;
        } else {
            bg.idx -= 1;
        }
    }
    // Hold the frame on screen until its successor has actually decoded — the 120
    // loads land over the first moment or two, and swapping to a pending handle
    // draws nothing at all (a black flash) rather than an old frame.
    let frame = bg.frames[bg.idx].clone();
    if img.image != frame && images.contains(&frame) {
        img.image = frame;
    }
}

/// Cover-fit the backdrop to the screen it is on: fill it in both axes and centre the
/// overflow, so the clip never stretches to the screen's aspect. It measures the node behind it,
/// because a full-screen window can report less height than it draws.
pub(crate) fn login_bg_fit(
    screens: Query<&ComputedNode>,
    mut q: Query<(&mut Node, &ChildOf), With<LoginBgImage>>,
) {
    let Ok((mut node, on)) = q.single_mut() else { return };
    let Ok(screen) = screens.get(on.parent()) else { return };
    let (ww, wh) = (screen.size() * screen.inverse_scale_factor()).into();
    if wh <= 0.0 {
        return;
    }
    let (w, h) = if ww / wh > LOGIN_BG_ASPECT {
        (ww, ww / LOGIN_BG_ASPECT)
    } else {
        (wh * LOGIN_BG_ASPECT, wh)
    };
    node.width = Val::Px(w);
    node.height = Val::Px(h);
    node.left = Val::Px((ww - w) * 0.5);
    node.top = Val::Px((wh - h) * 0.5);
}

/// Drop the frame handles on leaving the login screen so their textures are freed.
pub(crate) fn login_bg_unload(mut bg: ResMut<LoginBg>) {
    bg.frames.clear();
}

/// This frame's login keyboard, as plain data.
pub(crate) struct LoginKeys<'a> {
    pub tab: bool,
    pub backspace: bool,
    pub shift: bool,
    pub typed: &'a [KeyCode],
    /// A phone writes letters rather than pressing keys, so all three boxes take what it wrote.
    pub phone: bool,
    /// What the keys wrote on this player's own keyboard, for the server's address: where `:` and
    /// `/` are is different in every country.
    pub written: &'a str,
}

/// The longest an account name or password may be typed to.
const LOGIN_FIELD_MAX: usize = 24;
const SERVER_FIELD_MAX: usize = 80;

/// Apply one frame of the login keyboard to the focused field. Split out of
/// [`join_input`] so the typing rules can be tested without a window.
pub(crate) fn edit_login_field(
    focus: &mut Option<u8>,
    keys: LoginKeys,
    fields: [&mut String; 3],
) {
    // TAB is the keyboard's only way INTO the fields, so it has to work from an
    // unfocused screen too — otherwise the login is unusable without a mouse.
    if keys.tab {
        *focus = Some(focus.map_or(0, |f| (f + 1) % 3));
        return;
    }
    let Some(f) = *focus else { return };
    let max = if f == 2 { SERVER_FIELD_MAX } else { LOGIN_FIELD_MAX };
    let Some(field) = fields.into_iter().nth(usize::from(f)) else { return };
    if keys.backspace {
        field.pop();
        return;
    }
    let typed: String = if f == 2 {
        keys.written.chars().filter(char::is_ascii_graphic).collect()
    } else if keys.phone {
        keys.written.chars().filter(|c| is_plain(*c)).collect()
    } else {
        keys.typed.iter().filter_map(|key| typed_char(*key, keys.shift)).collect()
    };
    for c in typed.chars() {
        if field.chars().count() < max {
            field.push(c);
        }
    }
}

/// Click-to-focus for the login fields. Nothing else ever sets [`LoginFocus`], so
/// without this every keystroke on the login screen is discarded.
#[allow(clippy::type_complexity)]
pub(crate) fn join_field_click(
    user: Query<(), (With<JoinUserField>, Added<Pressed>)>,
    pass: Query<(), (With<JoinPassField>, Added<Pressed>)>,
    server: Query<(), (With<JoinServerField>, Added<Pressed>)>,
    mut login: ResMut<LoginFocus>,
    mut session: ResMut<Session>,
) {
    if user.is_empty() && pass.is_empty() && server.is_empty() {
        return;
    }
    session.status.clear();
    if !user.is_empty() {
        login.0 = Some(0);
    }
    if !pass.is_empty() {
        login.0 = Some(1);
    }
    if !server.is_empty() {
        login.0 = Some(2);
    }
}

/// The season board on the login screen, and its heading.
#[derive(Component)]
pub(crate) struct JoinBoardText;

#[derive(Component)]
pub(crate) struct JoinBoardTitle;

/// The login board's heading and rows, once the fetch behind it has landed: the deepest
/// distance with world mode open, the deep delve's deepest floor while it is locked.
fn join_board_words(board: &VanguardBoardData) -> Option<(&'static str, String)> {
    let delves = board.delves.as_ref()?;
    let (title, empty, rows) = if delves.world_mode_open {
        if !board.loaded {
            return None;
        }
        let rows: Vec<_> = board
            .entries
            .iter()
            .map(|e| (e.rank, &e.username, format!("{} m", e.max_distance)))
            .collect();
        ("The Vanguard \u{2014} deepest of the season", "No one has come back deep enough yet.", rows)
    } else {
        let deep = delves.delves.iter().find(|d| d.delve == meld_proto::delves::DEEP);
        let rows: Vec<(i32, &String, String)> = deep
            .into_iter()
            .flat_map(|d| &d.deepest.entries)
            .map(|e| (e.rank, &e.username, crate::city::delve_score(e, false)))
            .collect();
        let empty = match deep {
            Some(_) => "No floor cleared yet this season. Be the first.",
            None => "The Wall is dark just now.",
        };
        ("The Underfold \u{2014} deepest floor this season", empty, rows)
    };
    if rows.is_empty() {
        return Some((title, empty.to_string()));
    }
    let body = rows
        .iter()
        .take(8)
        .map(|(rank, name, score)| format!("{rank:>2}.  {name:<20}  {score}"))
        .collect::<Vec<_>>()
        .join("\n");
    Some((title, body))
}

/// Fill the login screen's board once the fetch lands.
pub(crate) fn join_board_refresh(
    board: Res<VanguardBoardData>,
    mut title_q: Query<&mut Text, (With<JoinBoardTitle>, Without<JoinBoardText>)>,
    mut body_q: Query<&mut Text, With<JoinBoardText>>,
) {
    let Some((title, body)) = join_board_words(&board) else { return };
    let (Ok(mut t), Ok(mut b)) = (title_q.single_mut(), body_q.single_mut()) else { return };
    **t = title.to_string();
    **b = body;
}

fn plays_as_guest(session: &Session, server: &Server) -> bool {
    server.takes_guests() && session.username.trim().is_empty() && session.password.is_empty()
}

/// Join-screen keyboard. Autoplay auto-connects as a guest. Otherwise: when a login
/// field is focused (click it), typing edits it and TAB switches fields. ENTER logs in
/// with the typed account (creating it on first use). The party is mustered in town and
/// co-op starts there too, so neither is reachable from here.
#[allow(clippy::too_many_arguments)]
pub(crate) fn join_input(
    keys: Res<ButtonInput<KeyCode>>,
    mut pressed: MessageReader<bevy::input::keyboard::KeyboardInput>,
    net: NonSend<NetRes>,
    autoplay: Res<Autoplay>,
    play: Query<(), (With<JoinPlayBtn>, Added<Pressed>)>,
    mut session: ResMut<Session>,
    mut login: ResMut<LoginFocus>,
    mut server: ResMut<Server>,
    mut status_q: Query<&mut Text, With<StatusText>>,
) {
    let go = keys.just_pressed(KeyCode::Enter) || !play.is_empty();
    if !session.connecting && (autoplay.0 || (go && server.base().is_some() && plays_as_guest(&session, &server))) {
        let base = server.guest_base();
        go_to(&mut server, &net, base, "");
        session.connecting = true;
        session.username = std::env::var("MELD_NAME")
            .unwrap_or_else(|_| format!("guest{}", &uuid::Uuid::new_v4().simple().to_string()[..8]));
        session.password = net::guest_password();
        session.status = "connecting...".to_string();
        net.0.send(ClientCmd::Connect {
            username: session.username.clone(),
            password: session.password.clone(),
        });
    }

    if !session.connecting {
        let s = &mut *session;
        let mut address = server.typed.clone();
        let shortcut = keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight, KeyCode::SuperLeft, KeyCode::SuperRight]);
        let written: String = pressed
            .read()
            .filter(|ev| ev.state.is_pressed() && !shortcut)
            .filter_map(|ev| match &ev.logical_key {
                bevy::input::keyboard::Key::Character(c) => Some(c.as_str()),
                _ => None,
            })
            .collect();
        edit_login_field(
            &mut login.0,
            LoginKeys {
                tab: keys.just_pressed(KeyCode::Tab),
                backspace: keys.just_pressed(KeyCode::Backspace),
                shift: keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight),
                typed: &keys.get_just_pressed().copied().collect::<Vec<_>>(),
                phone: PHONE,
                written: &written,
            },
            [&mut s.username, &mut s.password, &mut address],
        );
        if address != server.typed {
            server.typed = address;
        }
        if PHONE && login.0.is_some_and(|f| f < 2) && !written.chars().all(is_plain) {
            session.status = "Only letters, numbers and - _ . can go in here.".to_string();
        }

        // ENTER = log in & play. Co-op is NOT startable here: a lobby wants a party,
        // and the party is assembled in town, so starting one from the login screen
        // means picking teammates before you have picked heroes. The city's [C] is the
        // one way in.
        if go {
            let user = session.username.trim().to_string();
            if server.base().is_none() {
                session.status = "That is not a server address.".to_string();
                login.0 = Some(2);
            } else if user.is_empty() {
                session.status = "Enter a username to log in.".to_string();
            } else if session.password.is_empty() {
                session.status = "Enter a password.".to_string();
                login.0 = Some(1);
            } else {
                session.connecting = true;
                session.coop = false;
                session.status = "logging in...".to_string();
                let password = session.password.clone();
                let base = server.base();
                go_to(&mut server, &net, base, &user);
                net.0.send(ClientCmd::Connect { username: user, password });
            }
        }
    }

    if let Ok(mut t) = status_q.single_mut() {
        **t = session.status.clone();
    }
}

fn go_to(server: &mut Server, net: &NetRes, base: Option<String>, name: &str) {
    if let Some(base) = base {
        net.0.use_server(base);
        server.remember(name);
    }
}

/// Once the player is done with the Server box, show that server's board in place of the last one's.
pub(crate) fn join_server(
    server: Res<Server>,
    login: Res<LoginFocus>,
    session: Res<Session>,
    net: NonSend<NetRes>,
    mut board: ResMut<VanguardBoardData>,
    mut body_q: Query<&mut Text, With<JoinBoardText>>,
) {
    if login.0 == Some(2) || session.connecting {
        return;
    }
    let Some(base) = server.base().filter(|b| *b != net.0.base()) else { return };
    net.0.use_server(base);
    *board = VanguardBoardData::default();
    if let Ok(mut t) = body_q.single_mut() {
        **t = BOARD_WAIT.to_string();
    }
    net.0.fetch_delve_boards();
}

const BOARD_WAIT: &str = "reading the board...";

/// Render the account login fields: username as typed, password masked, a caret on
/// the focused field, and brass round it.
#[allow(clippy::type_complexity)]
pub(crate) fn join_login_refresh(
    time: Res<Time>,
    session: Res<Session>,
    login: Res<LoginFocus>,
    server: Res<Server>,
    phone: Res<crate::phone_keys::PhoneKeys>,
    mut user_text: Query<&mut Text, (With<JoinUserText>, Without<JoinPassText>, Without<JoinServerText>)>,
    mut pass_text: Query<&mut Text, (With<JoinPassText>, Without<JoinUserText>, Without<JoinServerText>)>,
    mut server_text: Query<(&mut Text, &mut TextColor), (With<JoinServerText>, Without<JoinServerNote>)>,
    mut note: Query<(&mut Text, &mut TextColor), (With<JoinServerNote>, Without<JoinUserText>, Without<JoinPassText>)>,
    mut boxes: Query<
        (&mut ImageNode, Has<JoinPassField>, Has<JoinServerField>),
        Or<(With<JoinUserField>, With<JoinPassField>, With<JoinServerField>)>,
    >,
) {
    // One caret for every typable box in the game (`glass::caret`), so a field that can be
    // typed into is recognisable as one wherever you meet it.
    let now = time.elapsed_secs();
    if let Ok(mut t) = user_text.single_mut() {
        **t = format!("{}{}", session.username, glass::caret(now, login.0 == Some(0)));
    }
    if let Ok(mut t) = pass_text.single_mut() {
        let masked: String = "\u{2022}".repeat(session.password.chars().count());
        **t = format!("{masked}{}", glass::caret(now, login.0 == Some(1)));
    }
    if let Ok((mut t, mut color)) = server_text.single_mut() {
        let typing = login.0 == Some(2);
        let blank = server.typed.is_empty() && !typing;
        **t = if blank { if PHONE { "this phone" } else { "this computer" }.to_string() } else { format!("{}{}", server.typed, glass::caret(now, typing)) };
        color.0 = if blank { glass::DIM } else { glass::TEXT };
    }
    if let Ok((mut t, mut color)) = note.single_mut() {
        // The panel's last line is under a phone's keyboard, so what it says is said here.
        let hidden = phone.up && !session.status.is_empty();
        let (words, warning) = if hidden { (session.status.as_str(), true) } else { server.note() };
        **t = words.to_string();
        color.0 = if warning { glass::WARN } else { glass::DIM };
    }
    for (mut skin, password, server) in &mut boxes {
        let typing = login.0 == Some(if server { 2 } else { u8::from(password) });
        let want = if typing { glass::Skin::SlotOn } else { glass::Skin::Slot }.node();
        if skin.image != want.image {
            *skin = want;
        }
    }
}

// ---------------------------------------------------------------- lobby ----

/// Marker for the descent screen's root, so `despawn::<DescendRoot>` clears it.
#[derive(Component)]
pub(crate) struct DescendRoot;

/// The live line — how long the wait has taken.
#[derive(Component)]
pub(crate) struct DescendStatus;

/// The pass the server says it is on, in a few words.
#[derive(Component)]
pub(crate) struct DescendPass;

/// One clause on what that pass actually does — the little detail that turns a step name
/// into something worth reading.
#[derive(Component)]
pub(crate) struct DescendDetail;

/// The filled part of the honest progress bar (a section count, never a timer).
#[derive(Component)]
pub(crate) struct DescendFill;

/// **WHAT THE SERVER SAID IT WAS DOING, LAST.** Fed by `run.generating` (see
/// `wr::Generating`), read by `render_descending`.
///
/// Every field is the server's own answer, so an empty `step` means the honest thing:
/// nothing has told us anything. That is a real case and not a bug — a **re-dive into a
/// world that already exists** generates nothing at all (the server builds one world per
/// instance), and a **restored** world is replayed from its seed in one un-narrated call. The
/// screen falls back to naming what a world is MADE of in those cases, rather than inventing
/// a pass nobody ran.
#[derive(Resource, Default)]
pub(crate) struct Descent {
    pub(crate) step: String,
    pub(crate) index: u32,
    pub(crate) total: u32,
    pub(crate) biome: Option<String>,
    pub(crate) attempt: u32,
}

/// What a pass is called, and one clause on what it is doing — the whole point of the
/// screen. Both halves are true of the code that reports them (`meld_world::GenStage`); a
/// step this does not know is named plainly rather than dressed up, because a wrong
/// explanation is worse than none.
fn pass_words(d: &Descent) -> (String, &'static str) {
    match d.step.as_str() {
        "maze" => (
            "the maze is decided".into(),
            "which walls stand, and where the passes through them are left",
        ),
        "section" => {
            let where_ = match d.biome.as_deref() {
                Some(b) if !b.is_empty() => format!("the {} is laid down", biome_words(b)),
                _ => "the ground is laid down".into(),
            };
            (where_, "its ranges raised, its rivers walked downhill, its wildlife placed")
        }
        "bend" => (
            "the corridor is bent into an arc".into(),
            "so the world fans out around the hub in every direction but west",
        ),
        "route" => (
            "the way out is walked".into(),
            "end to end, so a route through is guaranteed before you set foot on it",
        ),
        "restart" => (
            "the route did not hold".into(),
            "this world is discarded, and another is drawn from scratch",
        ),
        // A world §W5 persisted is rebuilt, not loaded: the generator runs in full and then
        // these two passes put back what players changed. Both carry their own count, so
        // they drive the bar exactly as sections do.
        "stream" => (
            "the frontier is walked back out".into(),
            "as far as anyone had reached, because a world remembers how far it got",
        ),
        "shift" => (
            "the Shifts are replayed".into(),
            "every turn of the weather this world has already lived through, in order",
        ),
        // ⚠️ **NOTHING HAS SPOKEN YET, AND THIS ARM MUST NOT SAY WHAT THE SUBTITLE SAYS.**
        // It used to read "the world is being drawn" — verbatim the static line above it, at
        // a smaller size, so the screen's whole silent state was one sentence printed twice
        // and an empty bar. That is what the wait looked like for every re-dive into a
        // persisted seed until the restore path started narrating, and it is still what the
        // first instant of any dive looks like.
        "" => (
            "the way is opening".into(),
            "a world already drawn is entered without a word — only a new one has passes to name",
        ),
        other => (other.to_string(), "the world is being drawn"),
    }
}

/// How full the honest bar is, 0-100.
///
/// ANY pass that carries a count drives it — sections, and a restore's streamed frontier and
/// replayed Shifts. This keyed on the literal `"section"`, which was right while that was the
/// only counted pass and would silently have left the two LONGEST passes in the game at zero.
/// The passes with no count of their own are pinned to the ends they sit at — the maze before
/// any ground, the bend and the route walk after all of it — which is a fact about the order,
/// not a guess about the clock.
///
/// Extracted from the render system purely so the rule can be held by test; a bar that is a
/// lie is the one thing `WG-12` set out not to ship.
fn descent_fill_pct(d: &Descent) -> f32 {
    if d.total > 0 {
        100.0 * d.index as f32 / d.total as f32
    } else if matches!(d.step.as_str(), "bend" | "route") {
        100.0
    } else {
        0.0
    }
}

/// "amber_wood" → "Amber Wood". `title_case` alone leaves the underscore in, and a biome
/// with one in its key is the only kind this screen ever gets wrong.
fn biome_words(key: &str) -> String {
    key.split('_')
        .map(crate::world_render::title_case)
        .collect::<Vec<_>>()
        .join(" ")
}

/// The name of where a dive is going.
fn bound_for(delve: Option<&str>) -> &'static str {
    delve.and_then(meld_proto::delves::by_key).map_or("The Shifting Lands", |d| d.name)
}

/// **THE WORLD IS BEING MADE, AND THE PLAYER SHOULD SEE THAT.**
///
/// Between the dive and `run.started` the server builds an entire world: the maze is decided,
/// its ranges raised, its rivers walked downhill, its guaranteed route routed. That is the most
/// expensive thing this game does. The player used to wait through it in the city, looking at a
/// one-line status string in the bottom strip — *"stepping through the gate…"* — which
/// does not read as work happening. It reads as a hang.
///
/// ⚠️ **THE READOUT IS HONEST, WHICH IS THE WHOLE POINT — AND NOW IT CAN AFFORD TO SAY MORE.**
/// This comment used to explain why the screen showed nothing but an elapsed clock: the client
/// had no idea how far along generation was, because the server sent nothing until it was
/// finished, and a bar that fills on a timer is a lie that gets found out the first time a
/// world takes twice as long.
///
/// The server tells us now (`run.generating` — see `Descent`), so the pass name, the clause
/// under it and the bar are all the server's own answers about work it has actually done. The
/// clock stays, because it is the one thing that is true even when nothing has spoken: a
/// re-dive into a live world generates nothing at all, and a restored world is replayed in one
/// un-narrated call.
///
/// **Reported at 3.4-4.2 s in release for the initial chain**, and several times that when the
/// route does not hold — this is not a flash the player never sees.
pub(crate) fn descending_ui(mut commands: Commands, session: Res<crate::Session>, mut descent: ResMut<Descent>) {
    // A previous dive's last pass is not this one's first. Forget it, or a re-dive opens on
    // "the way out is walked" for a world nobody is drawing.
    *descent = match crate::flags::descend_stage_flag() {
        // `MELD_DESCEND=<step>` stages one pass for a screenshot. Every COUNTED pass gets a
        // count — a section, and a restore's streamed frontier and replayed Shifts — since a
        // part-filled bar with a number beside it is the frame the layout has to survive.
        // A section gets a country too.
        Some(step) => {
            let counted = matches!(step.as_str(), "section" | "stream" | "shift");
            Descent {
                index: if counted { 3 } else { 0 },
                total: if counted { 8 } else { 0 },
                biome: (step == "section").then(|| "amber_wood".to_string()),
                attempt: if step == "restart" { 2 } else { 1 },
                step,
            }
        }
        None => Descent::default(),
    };
    commands
        .spawn((
            DescendRoot,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                row_gap: Val::Px(18.0),
                ..default()
            },
            BackgroundColor(Color::srgb(0.045, 0.03, 0.045)),
        ))
        .with_children(|p| {
            p.spawn(glass::text(bound_for(session.delve), 44.0, glass::TITLE));
            if meld_proto::delve_conditions::takes_them(session.delve) && session.conditions > 0 {
                p.spawn(Node { column_gap: Val::Px(12.0), ..default() }).with_children(|r| crate::conditions::pictures(r, session.conditions, 48.0));
            }
            // The pass the server is on, and one clause on what that pass does. Not invented
            // steps: `meld_world::GenStage` reports the real ones, in the order they run.
            p.spawn((
                DescendPass,
                glass::text("", 18.0, glass::TEXT),
            ));
            p.spawn((
                DescendDetail,
                glass::text("", 14.0, glass::DIM),
            ));
            // The bar. Fixed width so it never resizes the column as the fill moves, and it
            // stays in place (empty) when nothing has told us a count — a bar that appears
            // and disappears reads as a glitch, where an empty one reads as "not yet".
            p.spawn((
                Node {
                    width: Val::Px(420.0),
                    height: Val::Px(28.0),
                    padding: UiRect::all(Val::Px(8.0)),
                    ..default()
                },
                glass::Skin::Slot.node(),
            ))
            .with_children(|bar| {
                bar.spawn((
                    DescendFill,
                    Node { width: Val::Percent(0.0), height: Val::Percent(100.0), ..default() },
                    BackgroundColor(glass::EDGE),
                ));
            });
            p.spawn((
                DescendStatus,
                glass::text("", 14.0, glass::DIM),
            ));
        });
}

/// Ticks the descent readout: the pass the server is on, what that pass does, an honest bar,
/// and a moving ellipsis + elapsed seconds so the screen is visibly alive even when nothing
/// has spoken.
pub(crate) fn render_descending(
    time: Res<Time>,
    descent: Res<Descent>,
    mut started: Local<f32>,
    mut status: Query<&mut Text, With<DescendStatus>>,
    mut pass: Query<&mut Text, (With<DescendPass>, Without<DescendStatus>)>,
    mut detail: Query<
        &mut Text,
        (With<DescendDetail>, Without<DescendStatus>, Without<DescendPass>),
    >,
    mut fill: Query<&mut Node, With<DescendFill>>,
) {
    let Ok(mut t) = status.single_mut() else {
        // Not on this screen: forget the clock so the next descent starts from zero.
        *started = 0.0;
        return;
    };
    let now = time.elapsed_secs();
    if *started <= 0.0 {
        *started = now;
    }
    let secs = (now - *started).max(0.0);
    let dots = ".".repeat(1 + ((secs * 2.0) as usize % 3));
    // ⚠️ The number appears only after a couple of seconds. A counter that starts at 0.0s on a
    // world that arrives in 200 ms is noise flashing past; one that appears when the wait
    // becomes noticeable is the screen answering the question the player has just started
    // asking.
    **t = if secs < 2.0 {
        format!("stepping through{dots}")
    } else {
        format!("stepping through{dots}    {secs:.0}s")
    };

    let (name, clause) = pass_words(&descent);
    if let Ok(mut p) = pass.single_mut() {
        // The section count rides the pass line rather than the bar, because a bar with no
        // number on it cannot say whether it is stuck. An attempt past the first is named
        // too: a re-draw is otherwise indistinguishable from the first one hanging.
        let count = if descent.total > 0 {
            format!("      {} of {}", descent.index, descent.total)
        } else {
            String::new()
        };
        let again = if descent.attempt > 1 {
            format!("      attempt {}", descent.attempt)
        } else {
            String::new()
        };
        **p = format!("{name}{count}{again}");
    }
    if let Ok(mut d) = detail.single_mut() {
        **d = clause.to_string();
    }
    if let Ok(mut f) = fill.single_mut() {
        f.width = Val::Percent(descent_fill_pct(&descent));
    }
}

pub(crate) fn lobby_ui(
    mut commands: Commands,
    mut worlds: ResMut<WorldListData>,
    assets: Res<AssetServer>,
    mut bg: ResMut<LoginBg>,
) {
    bg.load(&assets);
    // SC-9 — re-ask each time the screen opens. `asked` exists to stop a per-frame
    // request storm, not to cache the list for the session: occupancy is the whole point
    // of the browser, and a world list frozen at whatever it was the first time you
    // looked is worse than no list, because it reads as current.
    worlds.asked = false;
    commands
        .spawn((
            LobbyRoot,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                row_gap: Val::Px(14.0),
                ..default()
            },
        ))
        .with_children(|p| {
            backdrop(p, &bg);
            p.spawn((glass::panel(Val::Px(720.0)), ZIndex(2))).with_children(|p| {
            p.spawn((glass::text("Co-op", 28.0, glass::TITLE), TextLayout::justify(Justify::Center)));
            p.spawn((LobbyBody, Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(8.0), ..default() }));
            // Tap actions. Which are visible depends on lobby state (`render_lobby`
            // toggles them): Create before you're in a lobby; Ready/Start/Leave once
            // you are. Typing/joining by CODE stays on the keyboard (text entry).
            p.spawn(Node {
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                column_gap: Val::Px(12.0),
                row_gap: Val::Px(8.0),
                margin: UiRect::top(Val::Px(8.0)),
                ..default()
            })
            .with_children(|row| {
                for (act, label) in [
                    (LobbyAct::Create, "Start a group"),
                    (LobbyAct::Ready, "Ready"),
                    (LobbyAct::Watch, "Just watch"),
                    (LobbyAct::InviteAgent, "Invite your agent"),
                    (LobbyAct::Start, "Start"),
                    (LobbyAct::Leave, "Leave group"),
                    (LobbyAct::Back, "Back to town"),
                ] {
                    lobby_button(row, act, label);
                }
            });
            });
        });
}

/// A tap action in the co-op lobby (mirrors the keyboard, except code entry).
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum LobbyAct {
    Create,
    Join,
    Ready,
    Watch,
    InviteAgent,
    Start,
    Leave,
    /// Out of the screen. The group, if there is one, stays.
    Back,
}

/// Marks a tappable lobby button; `render_lobby` shows/hides it per lobby state.
#[derive(Component)]
pub(crate) struct LobbyButton(pub(crate) LobbyAct);

/// Spawn one lobby button (starts hidden; `render_lobby` reveals the relevant ones).
fn lobby_button(parent: &mut ChildSpawnerCommands, act: LobbyAct, label: &str) {
    let mut button = parent.spawn((Button, LobbyButton(act), glass::chip_sized(false, Val::Px(120.0))));
    button.entry::<Node>().and_modify(|mut n| n.display = Display::None);
    button.with_child(glass::text(label, 18.0, glass::TEXT));
}

/// Map a just-pressed key to a lobby-code character (A–Z, 0–9).
pub(crate) fn key_to_code_char(key: KeyCode) -> Option<char> {
    use KeyCode::*;
    let c = match key {
        KeyA => 'A', KeyB => 'B', KeyC => 'C', KeyD => 'D', KeyE => 'E', KeyF => 'F',
        KeyG => 'G', KeyH => 'H', KeyI => 'I', KeyJ => 'J', KeyK => 'K', KeyL => 'L',
        KeyM => 'M', KeyN => 'N', KeyO => 'O', KeyP => 'P', KeyQ => 'Q', KeyR => 'R',
        KeyS => 'S', KeyT => 'T', KeyU => 'U', KeyV => 'V', KeyW => 'W', KeyX => 'X',
        KeyY => 'Y', KeyZ => 'Z',
        Digit0 => '0', Digit1 => '1', Digit2 => '2', Digit3 => '3', Digit4 => '4',
        Digit5 => '5', Digit6 => '6', Digit7 => '7', Digit8 => '8', Digit9 => '9',
        _ => return None,
    };
    Some(c)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn lobby_input(
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    net: NonSend<NetRes>,
    session: Res<Session>,
    mut lobby: ResMut<LobbyData>,
    mut worlds: ResMut<WorldListData>,
    mut next: ResMut<NextState<Screen>>,
    unlocks: Res<crate::UnlocksRes>,
) {
    // SC-9 — ask for the world list once on arrival. Once, not per frame: a browser that
    // refires on every redraw is a request storm against an endpoint whose answer changes
    // on a human timescale.
    if !worlds.asked {
        worlds.asked = true;
        net.0.fetch_worlds();
    }
    if !lobby.in_lobby {
        // ⚠️ **ESC GETS YOU OUT BEFORE YOU HAVE JOINED ANYTHING, TOO.** Escape used to be
        // handled only in the in-lobby branch below, and this one early-`return`s — so a
        // player who opened co-op by mistake and had not yet typed a code had no way back
        // at all. Reported from play: "there is no way to leave the lobby for co-op… you
        // should hit esc to leave if you didn't mean to be there."
        //
        // No `LobbyLeave` sent: there is nothing to leave yet, and telling the server you
        // left a lobby you were never in is a message that means nothing.
        if keys.just_pressed(KeyCode::Escape) {
            back_to_town(&mut lobby, &mut next);
            return;
        }
        if !lobby.refused.is_empty() && keys.get_just_pressed().next().is_some() {
            lobby.refused.clear();
        }
        // **TWO FIELDS, BECAUSE THEY ARE OPPOSITE ACTIONS** (SC-3). A CODE joins somebody
        // else's group; a SEED names the world your own group is going to. Collapsing
        // them onto one line would mean guessing which a player meant from what they
        // typed — and an all-digit join code is a perfectly ordinary join code.
        if keys.just_pressed(KeyCode::Tab) {
            lobby.editing_seed = !lobby.editing_seed;
            return;
        }
        // Not in a lobby yet: create one, or type a code and join.
        if keys.just_pressed(KeyCode::Enter) {
            // ENTER with no code = create; with a code = join. A seed only means anything
            // on the create side: a joiner is going wherever the host already named, and
            // the server tells them where that is on `lobby.state`.
            if lobby.code_input.is_empty() {
                net.0.send(ClientCmd::LobbyCreate {
                    party: session.party.clone(),
                    seed: lobby.seed_input.parse::<u64>().ok(),
                    dungeon_mode: true,
                    delve: Some(meld_proto::delves::steer(&unlocks.owned).to_string()),
                    conditions: session.conditions,
                });
            } else {
                net.0.send(ClientCmd::LobbyJoin {
                    code: lobby.code_input.clone(),
                    party: session.party.clone(),
                });
            }
            return;
        }
        if keys.just_pressed(KeyCode::Backspace) {
            if lobby.editing_seed {
                lobby.seed_input.pop();
            } else {
                lobby.code_input.pop();
            }
        }
        // **Picking a world off the browser** (`SC-9`) — the whole reason the list is on
        // screen. It fills the World field rather than diving immediately: you still
        // choose your party and still press ENTER, so a mis-key costs a keystroke rather
        // than a dive. Checked BEFORE the character-entry loop below, or the digit would
        // be typed into whichever field has focus instead of selecting a world.
        if !worlds.worlds.is_empty() {
            for (i, w) in worlds.worlds.iter().take(9).enumerate() {
                let key = match i {
                    0 => KeyCode::Digit1,
                    1 => KeyCode::Digit2,
                    2 => KeyCode::Digit3,
                    3 => KeyCode::Digit4,
                    4 => KeyCode::Digit5,
                    5 => KeyCode::Digit6,
                    6 => KeyCode::Digit7,
                    7 => KeyCode::Digit8,
                    _ => KeyCode::Digit9,
                };
                if keys.just_pressed(key) {
                    lobby.seed_input = w.seed.to_string();
                    // Focus follows the pick, so the next keystroke edits what you chose.
                    lobby.editing_seed = true;
                    return;
                }
            }
        }
        for key in keys.get_just_pressed() {
            if lobby.editing_seed {
                // Digits only: a seed is a number, and `u64::MAX` is 20 digits.
                if lobby.seed_input.len() < 20 {
                    if let Some(c) = key_to_code_char(*key).filter(char::is_ascii_digit) {
                        lobby.seed_input.push(c);
                    }
                }
            } else if lobby.code_input.len() < 6 {
                if let Some(c) = key_to_code_char(*key) {
                    lobby.code_input.push(c);
                }
            }
        }
        return;
    }

    if !lobby.refused.is_empty() && keys.get_just_pressed().next().is_some() {
        lobby.refused.clear();
    }
    // The invite line owns the keyboard while it is open: a name has an R in it.
    if lobby.naming {
        let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
        if keys.just_pressed(KeyCode::Escape) {
            lobby.naming = false;
            lobby.invite_input.clear();
        } else if keys.just_pressed(KeyCode::Enter) {
            send_invite(&net, &mut lobby);
        } else if keys.just_pressed(KeyCode::Backspace) {
            lobby.invite_input.pop();
        } else {
            for c in keys.get_just_pressed().filter_map(|k| typed_char(*k, shift)) {
                if lobby.invite_input.len() < meld_proto::limits::USERNAME_MAX {
                    lobby.invite_input.push(c);
                }
            }
        }
        return;
    }
    if keys.just_pressed(KeyCode::KeyI) && lobby.has_a_seat() {
        lobby.naming = true;
        return;
    }
    let watching = lobby.watching(&session.player_id);
    if keys.just_pressed(KeyCode::KeyW) {
        net.0.send(ClientCmd::LobbyWatch { watching: !watching });
    }
    if keys.just_pressed(KeyCode::KeyA) {
        lobby.invite_agent(&net.0.base(), watching, time.elapsed_secs_f64());
    }
    if keys.just_pressed(KeyCode::KeyR) && !watching {
        let want = !lobby.my_ready;
        lobby.my_ready = want;
        net.0.send(ClientCmd::LobbyReady { ready: want, party: Some(session.party.clone()) });
    }
    if keys.just_pressed(KeyCode::Enter) && lobby.host == session.player_id {
        net.0.send(ClientCmd::LobbyStart);
    }
    if keys.just_pressed(KeyCode::Escape) {
        back_to_town(&mut lobby, &mut next);
    }
}

fn send_invite(net: &NetRes, lobby: &mut LobbyData) {
    let name = std::mem::take(&mut lobby.invite_input).trim().to_string();
    lobby.naming = false;
    if !name.is_empty() {
        net.0.send(ClientCmd::LobbyInvite { username: name });
    }
}

/// Off the screen, with whatever group there is left standing.
fn back_to_town(lobby: &mut LobbyData, next: &mut NextState<Screen>) {
    lobby.code_input.clear();
    lobby.seed_input.clear();
    lobby.editing_seed = false;
    lobby.naming = false;
    lobby.invite_input.clear();
    lobby.refused.clear();
    next.set(Screen::City);
}

/// Drop every trace of the lobby and go back to the city.
///
/// ⚠️ **`my_ready` is the one that was being left behind.** Both exits cleared `in_lobby`
/// and `code_input` and neither cleared the ready flag, so it survived leaving: join a
/// second lobby and the client believed you had already readied up, showed Ready as
/// toggled, and the next `[R]` sent `ready: false` — un-readying you in a lobby you had
/// never readied in. Shared by the key and the button so a third exit cannot forget again.
fn leave_lobby_state(lobby: &mut LobbyData, next: &mut NextState<Screen>) {
    lobby.forget_group();
    back_to_town(lobby, next);
}

#[allow(clippy::type_complexity)]
/// Which lobby buttons apply right now: Create before you are in one, Ready once in,
/// Start only for the host — and **BACK IN BOTH STATES**.
///
/// That last one is the way out of the SCREEN rather than out of a group, which is what a
/// player who opened co-op by mistake reaches for, before they have joined anything. It is
/// pulled out of the render loop so `a_player_can_always_leave_the_lobby_screen` can hold
/// it: the rule was a one-line arm inside a `for` over `Node`s, where nothing could reach
/// it, and it had already been wrong once.
pub(crate) fn lobby_button_visible(act: LobbyAct, in_lobby: bool, host_is_me: bool, watching: bool) -> bool {
    match act {
        LobbyAct::Create | LobbyAct::Join => !in_lobby,
        LobbyAct::Ready => in_lobby && !watching,
        LobbyAct::Watch | LobbyAct::InviteAgent | LobbyAct::Leave => in_lobby,
        LobbyAct::Back => true,
        LobbyAct::Start => in_lobby && host_is_me,
    }
}

/// What a lobby is forming up to do, in the words the town uses for it.
pub(crate) fn mode_line(dungeon: bool, delve: Option<&str>) -> String {
    if dungeon {
        let name = delve.and_then(meld_proto::delves::by_key).map_or("a delve", |d| d.name);
        format!("Down {name}")
    } else {
        "a world dive".to_string()
    }
}

/// Press one of the two boxes to type in it. `true` is the world's.
#[derive(Component)]
pub(crate) struct LobbyField(bool);

#[derive(Component)]
pub(crate) struct LobbyWorld(u64);

/// Put this player out of the group.
#[derive(Component)]
pub(crate) struct LobbyKick(String);

/// Hand this player the group.
#[derive(Component)]
pub(crate) struct LobbyLead(String);

/// The invite line: the box to type a name in, or (`true`) the button that sends it.
#[derive(Component)]
pub(crate) struct LobbyInvite(bool);

pub(crate) fn render_lobby(
    mut commands: Commands,
    time: Res<Time>,
    lobby: Res<LobbyData>,
    worlds: Res<WorldListData>,
    session: Res<Session>,
    unlocks: Res<crate::UnlocksRes>,
    slider: Res<crate::conditions::Slider>,
    body: Query<(Entity, Option<&Children>), With<LobbyBody>>,
    mut btns: Query<(&LobbyButton, &mut Node, &Children)>,
    mut inks: Query<(&mut Text, &mut TextColor)>,
) {
    let host_is_me = lobby.host == session.player_id;
    let waiting = lobby.waiting_on();
    let everyone = waiting.is_none();
    let watching = lobby.watching(&session.player_id);
    for (btn, mut node, label) in &mut btns {
        if btn.0 == LobbyAct::Start {
            let ink = if everyone { glass::TITLE } else { glass::DIM };
            for word in label {
                if let Ok((_, mut c)) = inks.get_mut(*word) {
                    c.set_if_neq(TextColor(ink));
                }
            }
        }
        if btn.0 == LobbyAct::Watch {
            let want = if watching { "Play instead" } else { "Just watch" };
            for word in label {
                if let Ok((mut t, _)) = inks.get_mut(*word) {
                    t.set_if_neq(Text::new(want));
                }
            }
        }
        let show = if lobby_button_visible(btn.0, lobby.in_lobby, host_is_me, watching) { Display::Flex } else { Display::None };
        if node.display != show {
            node.display = show;
        }
    }
    let Ok((body, drawn)) = body.single() else { return };
    if drawn.is_some() && !lobby.is_changed() && !worlds.is_changed() && !unlocks.is_changed() && !slider.is_changed() {
        return;
    }
    commands.entity(body).despawn_children().with_children(|p| {
        let line = || Node { align_items: AlignItems::Center, column_gap: Val::Px(10.0), ..default() };
        let refusal = |p: &mut ChildSpawnerCommands| {
            if !lobby.refused.is_empty() {
                p.spawn(glass::text(lobby.refused.clone(), 18.0, glass::WARN));
            }
        };
        if lobby.in_lobby {
            p.spawn(line()).with_children(|r| {
                r.spawn(glass::text("Code", 18.0, glass::DIM));
                r.spawn(glass::tag()).with_child(glass::text(lobby.code.clone(), 28.0, glass::INK));
                r.spawn(Node { flex_grow: 1.0, ..default() });
                r.spawn(glass::text(mode_line(lobby.dungeon_mode, lobby.delve.as_deref()), 18.0, glass::TEXT));
            });
            // The server's answer, never the host's own input: a joiner typed no world and
            // still has to see which one they are agreeing to.
            if let Some(seed) = lobby.seed {
                p.spawn(glass::text(format!("World {seed}"), 14.0, glass::DIM));
            }
            if let Some(shown) = crate::conditions::in_lobby(&lobby, &session.player_id, &unlocks.owned) {
                crate::conditions::draw(p, &shown, &slider);
            }
            for m in &lobby.members {
                let me = m.id == session.player_id;
                p.spawn(glass::row_chip(false)).with_children(|r| {
                    crate::icons::spawn_icon(r, None, if m.id == lobby.host { "ui_crown" } else { "ui_party" }, 28.0);
                    r.spawn(glass::text(m.name.clone(), 18.0, if me { glass::TITLE } else { glass::TEXT }));
                    r.spawn(Node { flex_grow: 1.0, ..default() });
                    if m.ready {
                        crate::icons::spawn_icon(r, None, "ui_done", 24.0);
                    }
                    let (word, ink) = crate::group::standing(m);
                    r.spawn(glass::text(word, 14.0, ink));
                    if host_is_me && !me {
                        if m.place != net::Place::Offline {
                            r.spawn((Button, LobbyLead(m.id.clone()), glass::chip_sized(false, Val::Px(0.0))))
                                .with_child(glass::text("Make leader", 14.0, glass::TEXT));
                        }
                        r.spawn((Button, LobbyKick(m.id.clone()), glass::chip_sized_warn(false, Val::Px(0.0))))
                            .with_child(glass::text("Remove", 14.0, glass::TEXT));
                    }
                });
            }
            for name in &lobby.invited {
                p.spawn(glass::row_chip(false)).with_children(|r| {
                    crate::icons::spawn_icon(r, None, "ui_party", 28.0);
                    r.spawn(glass::text(name.clone(), 18.0, glass::DIM));
                    r.spawn(Node { flex_grow: 1.0, ..default() });
                    r.spawn(glass::text("asked", 14.0, glass::DIM));
                });
            }
            if lobby.has_a_seat() {
                p.spawn(line()).with_children(|r| {
                    r.spawn(glass::text("Invite", 18.0, glass::TEXT));
                    let skin = if lobby.naming { glass::Skin::SlotOn } else { glass::Skin::Slot };
                    r.spawn((
                        crate::phone_keys::TypingBox,
                        LobbyInvite(false),
                        Node { width: Val::Px(300.0), height: Val::Px(40.0), align_items: AlignItems::Center, padding: UiRect::horizontal(Val::Px(12.0)), ..default() },
                        skin.node(),
                    ))
                    .with_children(|b| {
                        let (words, ink) = if lobby.naming {
                            (format!("{}_", lobby.invite_input), glass::TITLE)
                        } else {
                            ("a player's name".to_string(), glass::DIM)
                        };
                        b.spawn(glass::text(words, 18.0, ink));
                    });
                    let typed = !lobby.invite_input.is_empty();
                    r.spawn((Button, LobbyInvite(true), glass::chip(typed)))
                        .with_child(glass::text("Ask", 18.0, if typed { glass::TITLE } else { glass::DIM }));
                });
            }
            let next = match (lobby.naming, host_is_me, waiting) {
                (true, ..) => "[Enter] ask    [Esc] cancel".to_string(),
                (_, true, None) => "[Enter] start    [I] invite    [A] invite your agent    [W] watch or play    [Esc] back".to_string(),
                (_, true, Some(why)) => format!("[R] ready    [I] invite    [A] invite your agent    [W] watch or play    [Esc] back\n{why}"),
                (_, false, _) => "[R] ready    [I] invite    [A] invite your agent    [W] watch or play    [Esc] back\nThe leader starts it.".to_string(),
            };
            p.spawn(glass::text(next, 14.0, glass::DIM));
            if let Some(news) = lobby.fresh_news(time.elapsed_secs_f64()) {
                p.spawn(glass::text(news.clone(), 18.0, glass::TEXT));
            }
            refusal(p);
            return;
        }
        if let Some(i) = lobby.invitations.first() {
            p.spawn(line()).with_children(|r| crate::group::spawn_invitation(r, i));
        }
        // Two boxes because they are opposite actions: a code joins somebody else's group,
        // a world names where your own is going.
        for (seed, name, typed, empty) in
            [(false, "Friend's code", &lobby.code_input, ""), (true, "World", &lobby.seed_input, "a new one")]
        {
            let typing = lobby.editing_seed == seed;
            p.spawn(line()).with_children(|r| {
                r.spawn((Node { width: Val::Px(150.0), ..default() }, glass::text(name, 18.0, glass::TEXT)));
                let skin = if typing { glass::Skin::SlotOn } else { glass::Skin::Slot };
                r.spawn((
                    crate::phone_keys::TypingBox,
                    LobbyField(seed),
                    Node { width: Val::Px(260.0), height: Val::Px(40.0), align_items: AlignItems::Center, padding: UiRect::horizontal(Val::Px(12.0)), ..default() },
                    skin.node(),
                ))
                .with_children(|b| {
                    let caret = if typing { "_" } else { "" };
                    let (words, ink) = if typed.is_empty() && !typing { (empty.to_string(), glass::DIM) } else { (format!("{typed}{caret}"), glass::TITLE) };
                    b.spawn(glass::text(words, 18.0, ink));
                });
                if !seed {
                    r.spawn((Button, LobbyButton(LobbyAct::Join), glass::chip(!typed.is_empty())))
                        .with_child(glass::text("Join", 18.0, if typed.is_empty() { glass::DIM } else { glass::TITLE }));
                }
            });
        }
        // How busy each world is, so nobody has to be told a seed to find the others.
        for (i, w) in worlds.worlds.iter().take(9).enumerate() {
            let who = match (w.live, w.players) {
                (false, _) => "asleep".to_string(),
                (true, 0) => "empty".to_string(),
                (true, 1) => "1 diver".to_string(),
                (true, n) => format!("{n} divers"),
            };
            let who = if w.queued > 0 { format!("{who}, {} waiting", w.queued) } else { who };
            p.spawn((Button, LobbyWorld(w.seed), glass::row_chip(lobby.seed_input == w.seed.to_string()))).with_children(|r| {
                r.spawn(glass::text((i + 1).to_string(), 14.0, glass::DIM));
                r.spawn(glass::text(format!("World {}", w.seed), 14.0, glass::TEXT));
                r.spawn(Node { flex_grow: 1.0, ..default() });
                r.spawn(glass::text(who, 14.0, glass::DIM));
            });
        }
        p.spawn(line()).with_children(|r| {
            crate::icons::spawn_icon(r, None, "ui_stairs", 24.0);
            r.spawn(glass::text(mode_line(true, Some(meld_proto::delves::steer(&unlocks.owned))), 18.0, glass::TEXT));
        });
        refusal(p);
        p.spawn(glass::text("[Tab] other box    [Enter] go    [Esc] back", 14.0, glass::DIM));
    });
}

/// Tap handler for the lobby buttons — same effects as [`lobby_input`] (except code
/// entry, which stays on the keyboard).
#[allow(clippy::too_many_arguments)]
pub(crate) fn lobby_buttons(
    time: Res<Time>,
    q: Query<&LobbyButton, Added<Pressed>>,
    fields: Query<&LobbyField, Added<Pressed>>,
    (kicks, leads): (Query<&LobbyKick, Added<Pressed>>, Query<&LobbyLead, Added<Pressed>>),
    invites: Query<&LobbyInvite, Added<Pressed>>,
    picked: Query<&LobbyWorld, Added<Pressed>>,
    net: NonSend<NetRes>,
    session: Res<Session>,
    mut lobby: ResMut<LobbyData>,
    mut next: ResMut<NextState<Screen>>,
    unlocks: Res<crate::UnlocksRes>,
) {
    for f in &fields {
        lobby.editing_seed = f.0;
    }
    for k in &kicks {
        net.0.send(ClientCmd::LobbyKick { player_id: k.0.clone() });
    }
    for l in &leads {
        net.0.send(ClientCmd::LobbyLead { player_id: l.0.clone() });
    }
    for send in &invites {
        if send.0 {
            send_invite(&net, &mut lobby);
        } else {
            lobby.naming = true;
        }
    }
    for w in &picked {
        lobby.seed_input = w.0.to_string();
        lobby.editing_seed = true;
    }
    for btn in &q {
        match btn.0 {
            LobbyAct::Join => {
                if !lobby.code_input.is_empty() {
                    net.0.send(ClientCmd::LobbyJoin { code: lobby.code_input.clone(), party: session.party.clone() });
                }
            }
            LobbyAct::Create => {
                net.0.send(ClientCmd::LobbyCreate {
                    party: session.party.clone(),
                    seed: lobby.seed_input.parse::<u64>().ok(),
                    dungeon_mode: true,
                    delve: Some(meld_proto::delves::steer(&unlocks.owned).to_string()),
                    conditions: session.conditions,
                });
            }
            LobbyAct::Ready => {
                let want = !lobby.my_ready;
                lobby.my_ready = want;
                net.0.send(ClientCmd::LobbyReady { ready: want, party: Some(session.party.clone()) });
            }
            LobbyAct::Watch => {
                let watching = !lobby.watching(&session.player_id);
                net.0.send(ClientCmd::LobbyWatch { watching });
            }
            LobbyAct::InviteAgent => {
                let watching = lobby.watching(&session.player_id);
                lobby.invite_agent(&net.0.base(), watching, time.elapsed_secs_f64());
            }
            LobbyAct::Start => {
                if lobby.host == session.player_id {
                    net.0.send(ClientCmd::LobbyStart);
                }
            }
            LobbyAct::Leave => {
                net.0.send(ClientCmd::LobbyLeave);
                leave_lobby_state(&mut lobby, &mut next);
            }
            LobbyAct::Back => back_to_town(&mut lobby, &mut next),
        }
    }
}

// ----------------------------------------------------------------- ended ---

pub(crate) fn ended_ui(mut commands: Commands, end: Res<EndInfo>, assets: Res<AssetServer>, mut bg: ResMut<LoginBg>) {
    if end.outcome == ending::ENDING {
        return;
    }
    bg.load(&assets);
    // The last stand is a fall, but what was carried still went home.
    let home = matches!(end.outcome.as_str(), "victory" | "extracted" | "last_stand");
    let (title, color, art) = match end.outcome.as_str() {
        "victory" => ("Victory", glass::GOOD, "ui_crown"),
        "extracted" => ("You made it home", glass::GOOD, "ui_portal"),
        "defeat" | "died" => ("You fell", glass::WARN, "ui_skull"),
        "last_stand" => ("You fell, as everyone does", glass::TITLE, "ui_skull"),
        // WG-4: walked back west across the border into Last City (run abandoned).
        "abandoned" => ("Back in the Last City", glass::TEXT, "ui_portal"),
        _ => ("The run is over", glass::TEXT, "ui_portal"),
    };
    commands
        .spawn((
            EndedRoot,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
        ))
        .with_children(|p| {
            backdrop(p, &bg);
            let mut card = p.spawn((glass::panel_capped(Val::Auto, Val::Px(760.0)), ZIndex(2)));
            card.entry::<Node>().and_modify(|mut n| {
                n.align_items = AlignItems::Center;
                n.min_width = Val::Px(520.0);
            });
            card.with_children(|p| {
                crate::icons::spawn_icon(p, None, art, 72.0);
                p.spawn(glass::text(title, 28.0, color));
                let line = || Node { align_items: AlignItems::Center, column_gap: Val::Px(8.0), ..default() };
                p.spawn(line()).with_children(|t| {
                    if home && end.banked > 0 {
                        crate::icons::spawn_icon(t, None, "ui_bag", 28.0);
                        t.spawn(glass::text(format!("+{}", end.banked), 18.0, glass::TEXT));
                    }
                    if home && end.gear > 0 {
                        crate::icons::spawn_icon(t, None, "main_hand", 28.0);
                        t.spawn(glass::text(format!("+{}", end.gear), 18.0, glass::TEXT));
                    }
                    if end.chits > 0 {
                        let (sign, ink) = if home { ("+", glass::TITLE) } else { ("-", glass::WARN) };
                        crate::icons::spawn_icon(t, None, "chits", 28.0);
                        t.spawn(glass::text(format!("{sign}{}", end.chits), 18.0, ink));
                    }
                });
                // A guided dive says what getting home just did: the one lesson a new player
                // cannot learn from a count.
                if end.guided && end.outcome == "extracted" {
                    for line in guided_haul_lines(&end.haul) {
                        p.spawn(glass::text(line, 14.0, glass::TEXT));
                    }
                }
                crate::overlays::fallen(p, &end.worn, None);
                if !end.worn.is_empty() {
                    p.spawn(glass::text("The Forge can mend it.", 14.0, glass::DIM));
                }
                p.spawn((crate::delve_coach::WhatNextSlot, Node::default()));
                p.spawn(Node { column_gap: Val::Px(14.0), margin: UiRect::top(Val::Px(10.0)), ..default() }).with_children(|row| {
                    for (act, label, main) in [
                        (EndedAct::Continue, "To the city  [Enter]", true),
                        (EndedAct::Quit, "Quit  [Esc]", false),
                    ] {
                        row.spawn((Button, EndedButton(act), glass::chip(main)))
                            .with_child(glass::text(label, 18.0, if main { glass::TITLE } else { glass::TEXT }));
                    }
                });
            });
        });
}

/// What a guided dive's extraction screen adds under the headline.
fn guided_haul_lines(haul: &[(String, i32)]) -> Vec<String> {
    const SHOWN: usize = 8;
    let mut lines = vec!["That was an extraction: what you carried is in your Vault.".to_string()];
    lines.extend(haul.iter().take(SHOWN).map(|(kind, qty)| {
        format!("   {} x{qty}", crate::icons::display_name(kind))
    }));
    if haul.len() > SHOWN {
        lines.push(format!("   ...and {} more", haul.len() - SHOWN));
    }
    lines.push(
        "Open the storage chest in town to see it. Die before getting home and it is lost."
            .to_string(),
    );
    lines
}

/// A tap action on the run-summary screen (mirrors ENTER / ESC).
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum EndedAct {
    Continue,
    Quit,
}

/// Marks a tappable button on the Ended screen.
#[derive(Component)]
pub(crate) struct EndedButton(pub(crate) EndedAct);

/// How long the summary ignores a key after the last unlock card over it has gone: the same keys
/// put those away, and one press too many would leave before what Tansy says there is read.
const UNCOVERED_SECS: f32 = 1.5;

#[allow(clippy::too_many_arguments)]
pub(crate) fn ended_input(
    time: Res<Time>,
    mut uncovered: Local<Option<f32>>,
    keys: Res<ButtonInput<KeyCode>>,
    unlocks: Res<UnlocksRes>,
    end: Res<EndInfo>,
    clock: Res<ending::EndingClock>,
    mut session: ResMut<Session>,
    mut next: ResMut<NextState<Screen>>,
    mut exit: MessageWriter<AppExit>,
) {
    if end.outcome == ending::ENDING {
        if ending::may_leave(&clock) && keys.just_pressed(KeyCode::Enter) {
            session.channeling = false;
            session.status.clear();
            next.set(Screen::City);
        }
        return;
    }
    // An unlock banner over the summary takes the key.
    if unlocks.current.is_some() || !unlocks.pending.is_empty() {
        *uncovered = Some(0.0);
        return;
    }
    if let Some(age) = uncovered.as_mut() {
        *age += time.delta_secs();
        if *age < UNCOVERED_SECS {
            return;
        }
        *uncovered = None;
    }
    // Return to the hub — banked loot (or, on death, your insured blue gear) is
    // waiting there. `city_ui` re-fetches the Vault and re-arms the next dive.
    if keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space) {
        session.channeling = false;
        session.status.clear();
        next.set(Screen::City);
        return;
    }
    if keys.just_pressed(KeyCode::Escape) {
        exit.write(AppExit::Success);
    }
}

/// Tap handler for the Ended screen buttons — same effects as [`ended_input`].
pub(crate) fn ended_buttons(
    q: Query<&EndedButton, Added<Pressed>>,
    unlocks: Res<UnlocksRes>,
    mut session: ResMut<Session>,
    mut next: ResMut<NextState<Screen>>,
    mut exit: MessageWriter<AppExit>,
) {
    if unlocks.current.is_some() || !unlocks.pending.is_empty() {
        return;
    }
    for btn in &q {
        match btn.0 {
            EndedAct::Continue => {
                session.channeling = false;
                session.status.clear();
                next.set(Screen::City);
            }
            EndedAct::Quit => {
                exit.write(AppExit::Success);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_name_with_no_password_is_a_mistake_and_not_a_guest() {
        let server = Server::inside_for_tests();
        let mut session = Session::default();
        assert!(plays_as_guest(&session, &server));
        session.username = "someone".into();
        assert!(!plays_as_guest(&session, &server));
    }

    #[test]
    fn the_server_box_takes_what_the_keyboard_wrote_and_the_others_do_not() {
        let (mut u, mut s) = (String::new(), String::new());
        for at in [0, 2] {
            let colon_on_a_german_keyboard = LoginKeys { shift: true, written: ": é", ..keys(&[KeyCode::Period]) };
            edit_login_field(&mut Some(at), colon_on_a_german_keyboard, [&mut u, &mut String::new(), &mut s]);
        }
        assert_eq!((u.as_str(), s.as_str()), (".", ":"));
    }

    #[test]
    fn a_phone_writes_into_every_box_and_a_password_only_what_a_computer_can_type_too() {
        let (mut u, mut p, mut s) = (String::new(), String::new(), String::new());
        for (at, written) in [(0, "Ember_1"), (1, "Pass!word é9"), (2, "play.example:80")] {
            edit_login_field(&mut Some(at), LoginKeys { phone: true, written, ..keys(&[]) }, [&mut u, &mut p, &mut s]);
        }
        assert_eq!((u.as_str(), p.as_str(), s.as_str()), ("Ember_1", "Password9", "play.example:80"));
    }

    #[test]
    fn a_key_that_put_an_unlock_card_away_does_not_leave_the_summary_under_it() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin))
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_millis(250)))
            .init_state::<Screen>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<UnlocksRes>()
            .init_resource::<EndInfo>()
            .init_resource::<ending::EndingClock>()
            .init_resource::<Session>()
            .add_message::<AppExit>()
            .add_systems(Update, ended_input.run_if(in_state(Screen::Ended)));
        app.world_mut().resource_mut::<NextState<Screen>>().set(Screen::Ended);
        app.world_mut().resource_mut::<UnlocksRes>().pending.push_back(net::UnlockLine {
            key: "delve_underfold".into(),
            name: "The Underfold".into(),
            kind: "delve".into(),
            class_key: None,
            slot: None,
            trigger_text: String::new(),
            banner: String::new(),
        });
        app.update();
        app.world_mut().resource_mut::<UnlocksRes>().pending.clear();
        let press = |app: &mut App| {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.reset_all();
            keys.press(KeyCode::Space);
            app.update();
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().reset_all();
            app.update();
            app.world().resource::<State<Screen>>().get().clone()
        };
        assert!(press(&mut app) == Screen::Ended, "one press too many");
        for _ in 0..8 {
            app.update();
        }
        assert!(press(&mut app) == Screen::City, "and then it leaves as ever");
    }

    #[test]
    fn the_wait_is_named_after_where_you_are_going() {
        for d in meld_proto::delves::DELVES {
            assert_eq!(super::bound_for(Some(d.key)), d.name);
        }
        assert_eq!(super::bound_for(None), crate::city::CITY_DISTRICTS[0].label);
    }

    /// **EVERY PASS THE SERVER CAN REPORT HAS WORDS ON THIS SIDE.** `pass_words` falls back
    /// to printing the bare key, so a step nobody wrote a line for does not fail — it just
    /// puts `section` on screen where a sentence should be, which is this repo's oldest
    /// failure mode (a token the client never renders). `wr::Generating::STEPS` is the one
    /// list both sides read; the server `debug_assert`s against it too.
    #[test]
    fn every_generation_pass_has_words_for_the_player() {
        for step in meld_proto::realtime::run::Generating::STEPS {
            let d = Descent { step: step.to_string(), ..Descent::default() };
            let (name, clause) = pass_words(&d);
            assert_ne!(name, step, "the `{step}` pass renders as its own wire key");
            assert!(
                name.len() > step.len() && clause.len() > 20,
                "the `{step}` pass has no readable line: {name:?} / {clause:?}"
            );
        }
    }

    /// **THE SILENT STATE MUST NOT ECHO THE LINE ABOVE IT.** Before the server has said
    /// anything the screen shows its static subtitle *and* `pass_words("")`, stacked — and
    /// those two were the same sentence at two sizes, with an empty bar under them. It read
    /// as a half-built screen rather than as a wait, and until the restore path started
    /// narrating it was the ONLY thing a re-dive into a persisted seed ever showed.
    #[test]
    fn the_wordless_state_does_not_repeat_the_subtitle() {
        let (name, clause) = pass_words(&Descent::default());
        let subtitle = "The world is being drawn.";
        let same = |a: &str| a.trim_end_matches('.').eq_ignore_ascii_case(subtitle.trim_end_matches('.'));
        assert!(!same(&name), "the silent state prints the subtitle back at the player: {name:?}");
        assert!(!same(clause), "the silent state's clause is the subtitle: {clause:?}");
    }

    /// Every pass that carries a count fills the bar, and the two a RESTORE adds are the
    /// longest ones in the game — keying the fill on the literal `"section"` left them at
    /// zero for the whole wait they exist to measure.
    #[test]
    fn every_counted_pass_can_fill_the_bar() {
        for step in ["section", "stream", "shift"] {
            let d = Descent { step: step.to_string(), index: 3, total: 8, ..Descent::default() };
            assert!(
                descent_fill_pct(&d) > 0.0,
                "the `{step}` pass carries a count and still cannot move the bar"
            );
        }
    }

    /// A section names the ground it laid, and an underscored key is the only kind the screen
    /// could get wrong — `title_case` alone leaves "amber_wood" in the sentence.
    #[test]
    fn a_section_names_the_country_it_just_made() {
        let d = Descent {
            step: "section".into(),
            index: 3,
            total: 8,
            biome: Some("amber_wood".into()),
            attempt: 1,
        };
        assert_eq!(pass_words(&d).0, "the Amber Wood is laid down");
    }

    /// World mode is locked, so the overworld's distances are a board nobody can get onto.
    #[test]
    fn a_locked_world_shows_the_underfolds_floors_on_the_login_screen() {
        use meld_proto::http::{DelveBoards, DelveBoardsResponse, DelveEntry, DelveStandings};
        let board_with = |entries: Vec<DelveEntry>| VanguardBoardData {
            delves: Some(DelveBoardsResponse {
                season: 1,
                world_mode_open: false,
                delves: vec![DelveBoards {
                    delve: meld_proto::delves::DEEP.into(),
                    name: "The Underfold".into(),
                    deepest: DelveStandings { entries, you: None },
                    fastest: DelveStandings { entries: Vec::new(), you: None },
                }],
                guilds: Default::default(),
            }),
            ..Default::default()
        };
        assert_eq!(join_board_words(&VanguardBoardData::default()), None);
        let (title, body) = join_board_words(&board_with(Vec::new())).unwrap();
        assert!(title.contains("Underfold"), "{title}");
        assert_eq!(body, "No floor cleared yet this season. Be the first.");
        let (_, body) = join_board_words(&board_with(vec![DelveEntry {
            rank: 1,
            player_id: "p".into(),
            username: "mara".into(),
            depth: 4,
            ticks: 650,
            time_ms: 65_000,
            group_size: 1,
            classes: Vec::new(),
            achieved_at: 0,
        }]))
        .unwrap();
        assert_eq!(body, " 1.  mara                  floor 4 in 1m 05s");
    }

    use super::*;

    /// **A PLAYER CAN ALWAYS LEAVE THE LOBBY SCREEN.** Leave was gated on `in_lobby`, so
    /// opening Co-op and changing your mind before creating or joining left exactly one
    /// button on screen (Create). Fixed in `#374`; held here, because the rule lived as a
    /// one-line arm inside a `for` over `Node`s where no test could reach it.
    #[test]
    fn a_player_can_always_leave_the_lobby_screen() {
        for in_lobby in [false, true] {
            for host_is_me in [false, true] {
                assert!(
                    lobby_button_visible(LobbyAct::Back, in_lobby, host_is_me, false),
                    "no way out at in_lobby={in_lobby} host={host_is_me}"
                );
            }
        }
    }

    /// The rest of the rule, so widening Leave did not quietly widen everything.
    #[test]
    fn the_other_lobby_buttons_still_follow_the_state() {
        assert!(lobby_button_visible(LobbyAct::Create, false, false, false));
        assert!(!lobby_button_visible(LobbyAct::Create, true, false, false));
        assert!(!lobby_button_visible(LobbyAct::Ready, false, false, false));
        assert!(lobby_button_visible(LobbyAct::Ready, true, false, false));
        assert!(!lobby_button_visible(LobbyAct::Ready, true, false, true));
        assert!(lobby_button_visible(LobbyAct::Watch, true, false, true));
        assert!(lobby_button_visible(LobbyAct::Leave, true, false, false));
        assert!(!lobby_button_visible(LobbyAct::Leave, false, false, false));
        // Start is the host's alone, and only once there is a lobby to start.
        assert!(lobby_button_visible(LobbyAct::Start, true, true, false));
        assert!(!lobby_button_visible(LobbyAct::Start, true, false, false));
        assert!(!lobby_button_visible(LobbyAct::Start, false, true, false));
    }

    /// **LEAVING FORGETS YOU WERE READY.** `my_ready` survived both exits, so the next
    /// lobby you joined thought you had already readied up — and the next `[R]` sent
    /// `ready: false`, un-readying you in a lobby you had never readied in.
    #[test]
    fn leaving_a_lobby_clears_the_ready_flag() {
        let mut lobby = LobbyData {
            in_lobby: true,
            my_ready: true,
            code_input: "ABC123".into(),
            ..Default::default()
        };
        let mut next = NextState::<Screen>::default();
        leave_lobby_state(&mut lobby, &mut next);
        assert!(!lobby.my_ready, "a stale ready flag follows you into the next lobby");
        assert!(!lobby.in_lobby);
        assert!(lobby.code_input.is_empty());
    }

    fn keys(typed: &[KeyCode]) -> LoginKeys<'_> {
        LoginKeys { tab: false, backspace: false, shift: false, typed, phone: false, written: "" }
    }

    #[test]
    fn tab_reaches_the_fields_from_an_unfocused_screen() {
        let mut focus = None;
        let (mut u, mut p) = (String::new(), String::new());
        edit_login_field(&mut focus, LoginKeys { tab: true, ..keys(&[]) }, [&mut u, &mut p, &mut String::new()]);
        assert_eq!(focus, Some(0), "TAB with nothing focused must land on the username");
        edit_login_field(&mut focus, LoginKeys { tab: true, ..keys(&[]) }, [&mut u, &mut p, &mut String::new()]);
        assert_eq!(focus, Some(1), "TAB again crosses to the password");
        edit_login_field(&mut focus, LoginKeys { tab: true, ..keys(&[]) }, [&mut u, &mut p, &mut String::new()]);
        assert_eq!(focus, Some(2), "then to the server");
        edit_login_field(&mut focus, LoginKeys { tab: true, ..keys(&[]) }, [&mut u, &mut p, &mut String::new()]);
        assert_eq!(focus, Some(0), "and back round");
    }

    #[test]
    fn typing_lands_in_the_focused_field_only() {
        let mut focus = Some(0);
        let (mut u, mut p) = (String::new(), String::new());
        edit_login_field(&mut focus, keys(&[KeyCode::KeyA, KeyCode::KeyB]), [&mut u, &mut p, &mut String::new()]);
        assert_eq!((u.as_str(), p.as_str()), ("ab", ""));

        focus = Some(1);
        edit_login_field(&mut focus, keys(&[KeyCode::Digit7]), [&mut u, &mut p, &mut String::new()]);
        assert_eq!((u.as_str(), p.as_str()), ("ab", "7"));
    }

    #[test]
    fn shift_uppercases_and_backspace_deletes_one() {
        let mut focus = Some(0);
        let (mut u, mut p) = (String::new(), String::new());
        edit_login_field(
            &mut focus,
            LoginKeys { shift: true, ..keys(&[KeyCode::KeyD]) },
            [&mut u, &mut p, &mut String::new()],
        );
        edit_login_field(&mut focus, keys(&[KeyCode::KeyO]), [&mut u, &mut p, &mut String::new()]);
        assert_eq!(u, "Do");
        edit_login_field(&mut focus, LoginKeys { backspace: true, ..keys(&[]) }, [&mut u, &mut p, &mut String::new()]);
        assert_eq!(u, "D");
        assert!(p.is_empty(), "backspace must not reach across fields");
    }

    #[test]
    fn a_field_stops_growing_at_its_cap() {
        let mut focus = Some(0);
        let (mut u, mut p) = ("x".repeat(LOGIN_FIELD_MAX), String::new());
        edit_login_field(&mut focus, keys(&[KeyCode::KeyA]), [&mut u, &mut p, &mut String::new()]);
        assert_eq!(u.chars().count(), LOGIN_FIELD_MAX);
    }

    #[test]
    fn an_unfocused_screen_swallows_typing() {
        let mut focus = None;
        let (mut u, mut p) = (String::new(), String::new());
        edit_login_field(&mut focus, keys(&[KeyCode::KeyA]), [&mut u, &mut p, &mut String::new()]);
        assert!(u.is_empty() && p.is_empty());
        assert_eq!(focus, None, "which is why join_ui focuses a field up front");
    }
}
