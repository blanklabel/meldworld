//! A player and their AI agent (`AX-8`): the invite that brings it into a lobby, watching
//! somebody's whole run, and what the others in a run say.

use bevy::ui::Pressed;

use meld_client::net::ClientCmd;

use super::*;

/// Runs the game's file as an agent's tools instead of as the game.
pub(crate) const AGENT_ARG: &str = "--agent";

const TALK_SECS: f64 = 12.0;
const TALK_LINES: usize = 4;

/// Both notes keep to a column clear of the turn bar, however long the name.
const COLUMN: f32 = 270.0;

#[derive(Resource, Default)]
pub(crate) struct Watching {
    pub(crate) name: Option<String>,
    pub(crate) my_heroes: Vec<meld_client::net::HeroLine>,
    talk: Vec<Said>,
}

#[derive(Clone, PartialEq)]
pub(crate) struct Said {
    who: String,
    text: String,
    until: f64,
}

impl Watching {
    pub(crate) fn farewell(&self, why: &str) -> String {
        let who = self.name.as_deref().unwrap_or("The player");
        match why {
            "died" => format!("{who} fell."),
            "extracted" => format!("{who} made it home."),
            "stopped" => format!("You stopped watching {who}."),
            "left" => format!("{who} left the game."),
            _ => format!("{who} came back to town."),
        }
    }

    pub(crate) fn hear(&mut self, who: String, text: String, now: f64) {
        self.talk.push(Said { who, text, until: now + TALK_SECS });
        let extra = self.talk.len().saturating_sub(TALK_LINES);
        self.talk.drain(..extra);
    }
}

impl LobbyData {
    pub(crate) fn watching(&self, me: &str) -> bool {
        self.members.iter().any(|m| m.id == me && m.watching)
    }

    pub(crate) fn invite_agent(&mut self, watching: bool, now: f64) {
        let text = invite_text(&agent_command(), &crate::flags::server_base(), &self.code, watching);
        self.refused.clear();
        match copy(text) {
            Ok(()) => self.news = Some(("Copied. Paste it to your agent.".to_string(), now)),
            Err(why) => {
                warn!("clipboard: {why}");
                self.refused = "The clipboard would not take it.".to_string();
            }
        }
    }
}

/// Put `text` on the clipboard. A game being played from a file leaves the player's own
/// clipboard alone and writes it beside its captures.
fn copy(text: String) -> Result<(), String> {
    // Held for good: on Linux what was copied goes when the clipboard is dropped.
    static CLIPBOARD: std::sync::Mutex<Option<arboard::Clipboard>> = std::sync::Mutex::new(None);
    if let Ok(dir) = std::env::var("MELD_SHOT_CHANNEL") {
        return std::fs::write(format!("{dir}/meld-game-invite.txt"), text).map_err(|e| e.to_string());
    }
    let mut held = CLIPBOARD.lock().map_err(|e| e.to_string())?;
    if held.is_none() {
        *held = Some(arboard::Clipboard::new().map_err(|e| e.to_string())?);
    }
    held.as_mut().map_or(Ok(()), |c| c.set_text(text)).map_err(|e| e.to_string())
}

/// How to start the agent's tools: this very file, or the source tree's for a build
/// without them.
fn agent_command() -> String {
    if cfg!(feature = "embedded-server") {
        if let Ok(exe) = std::env::current_exe() {
            return format!("\"{}\" {AGENT_ARG}", exe.display());
        }
    }
    let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = here.ancestors().nth(3).unwrap_or(here).join("Cargo.toml");
    format!("cargo run --quiet --manifest-path \"{}\" -p meld-mcp", root.display())
}

fn invite_text(command: &str, server: &str, code: &str, watching: bool) -> String {
    let plan = if watching {
        "I am watching, so the run is yours: explore, and tell me what you are doing and why with say."
    } else {
        "You follow me and fight on your own unless you give other orders."
    };
    format!(
        "Come and play Meldworld with me.\n\n\
         If you have no join_game tool yet, the game is an MCP server on this computer. In Claude Code, add it with this and start a new session:\n\
         claude mcp add meldworld -- {command}\n\
         Any other agent that speaks MCP runs the same command: {command}\n\n\
         Then call join_game with server {server} and code {code}, and pick a name.\n\
         {plan} Keep calling wait with until set to news, answer with say, and change what you are doing with orders."
    )
}

#[derive(Component)]
pub(crate) struct WatchingBanner;

#[derive(Component)]
pub(crate) struct StopWatchingButton;

#[derive(Component)]
pub(crate) struct TalkRoot;

pub(crate) fn look_away(
    keys: Res<ButtonInput<KeyCode>>,
    pressed: Query<(), (With<StopWatchingButton>, Added<Pressed>)>,
    watching: Res<Watching>,
    net: NonSend<NetRes>,
) {
    if watching.name.is_some() && (keys.just_pressed(KeyCode::KeyV) || !pressed.is_empty()) {
        net.0.send(ClientCmd::StopWatching);
    }
}

pub(crate) fn render_watching(
    mut commands: Commands,
    watching: Res<Watching>,
    drawn: Query<Entity, With<WatchingBanner>>,
    mut shown: Local<Option<String>>,
) {
    if *shown == watching.name {
        return;
    }
    shown.clone_from(&watching.name);
    for e in &drawn {
        commands.entity(e).despawn();
    }
    let Some(name) = &watching.name else { return };
    commands
        .spawn((
            WatchingBanner,
            GlobalZIndex(80),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(16.0),
                top: Val::Px(16.0),
                max_width: Val::Px(COLUMN),
                flex_wrap: FlexWrap::Wrap,
                align_items: AlignItems::Center,
                column_gap: Val::Px(10.0),
                row_gap: Val::Px(6.0),
                ..default()
            },
        ))
        .with_children(|p| {
            p.spawn(glass::tag()).with_child(glass::text(format!("Watching {name}"), 16.0, glass::INK));
            p.spawn((Button, StopWatchingButton, glass::chip(false))).with_child(glass::text("[V] stop", 16.0, glass::TEXT));
        });
}

pub(crate) fn render_talk(
    mut commands: Commands,
    time: Res<Time>,
    screen: Res<State<Screen>>,
    mut watching: ResMut<Watching>,
    drawn: Query<Entity, With<TalkRoot>>,
    mut shown: Local<(bool, Vec<Said>)>,
) {
    let now = time.elapsed_secs_f64();
    if watching.talk.iter().any(|s| s.until <= now) {
        watching.talk.retain(|s| s.until > now);
    }
    // The town's menu has the top corner, the heroes' health has the bottom one in a run.
    let town = *screen.get() == Screen::City;
    if shown.0 == town && shown.1 == watching.talk {
        return;
    }
    *shown = (town, watching.talk.clone());
    for e in &drawn {
        commands.entity(e).despawn();
    }
    if shown.1.is_empty() {
        return;
    }
    commands
        .spawn((
            TalkRoot,
            GlobalZIndex(80),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(16.0),
                top: if town { Val::Auto } else { Val::Px(110.0) },
                bottom: if town { Val::Px(16.0) } else { Val::Auto },
                max_width: Val::Px(COLUMN),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(6.0),
                ..default()
            },
        ))
        .with_children(|p| {
            for s in &shown.1 {
                p.spawn(glass::hud(Val::Auto)).with_children(|r| {
                    r.spawn(glass::text(s.who.clone(), 14.0, glass::TITLE));
                    r.spawn(glass::text(s.text.clone(), 18.0, glass::TEXT));
                });
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_invite_carries_everything_an_agent_needs() {
        let text = invite_text("\"/Apps/meld world\" --agent", "http://127.0.0.1:5000", "AB12CD", false);
        for needed in ["claude mcp add meldworld -- \"/Apps/meld world\" --agent", "http://127.0.0.1:5000", "AB12CD", "join_game"] {
            assert!(text.contains(needed), "the invite leaves out {needed}:\n{text}");
        }
    }

    #[test]
    fn a_watcher_is_told_how_the_run_really_ended() {
        let w = Watching { name: Some("Ember".to_string()), ..default() };
        assert_eq!(w.farewell("stopped"), "You stopped watching Ember.");
        for why in ["died", "extracted", "abandoned", "left", "finished"] {
            assert!(w.farewell(why).starts_with("Ember "), "{why}: {}", w.farewell(why));
        }
    }

    #[test]
    fn talk_keeps_only_the_last_few_lines() {
        let mut w = Watching::default();
        for i in 0..9 {
            w.hear("Ember".to_string(), i.to_string(), 0.0);
        }
        let kept: Vec<&str> = w.talk.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(kept, ["5", "6", "7", "8"]);
    }
}
