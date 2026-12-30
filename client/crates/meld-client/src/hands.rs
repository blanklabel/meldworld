//! `MELD_SHOT_CHANNEL=<dir>`: play the game from a file. Lines appended to `<dir>/meld-game-hands`
//! are done in order, through the same messages a mouse and keyboard send:
//!
//! `press <words on a button>[#n]`, `hover <words>`, `at <x> <y>`, `click <x> <y>`, `wheel <n>`,
//! `key <name>`, `hold <name> <seconds>` (to walk), `type <text>`, `wait <seconds>`, `shot <name>`,
//! `list` (every button there is), `lint` (text that is cut off, overlaps other text or runs out of its button).
//!
//! What it finds goes to stdout as `HANDS ...`. The player's own cursor is never moved.

use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::mouse::{MouseButtonInput, MouseScrollUnit, MouseWheel};
use bevy::input::touch::TouchPhase;
use bevy::input::ButtonState;
use bevy::picking::pointer::{Location, PointerAction, PointerButton, PointerId, PointerInput};
use bevy::prelude::*;
use bevy::render::view::window::screenshot::save_to_disk;
use bevy::ui::{CalculatedClip, IsDefaultUiCamera, UiGlobalTransform};
use bevy::ui_widgets::Button;
use bevy::camera::RenderTarget;
use bevy::window::PrimaryWindow;
use std::collections::VecDeque;

use crate::offscreen;

/// Frames a press is held, and frames after a step before the next, so a screen it opened exists.
const HOLD: u32 = 3;
const SETTLE: u32 = 6;

pub(crate) struct Hands;

impl Plugin for Hands {
    fn build(&self, app: &mut App) {
        let Ok(dir) = std::env::var("MELD_SHOT_CHANNEL") else { return };
        app.insert_resource(Queue { dir: dir.trim_end_matches('/').to_string(), ..default() })
            .add_systems(First, (work, lend_cursor).chain())
            .add_systems(PostUpdate, return_cursor);
    }
}

#[derive(Resource, Default)]
struct Queue {
    dir: String,
    steps: VecDeque<String>,
    read: usize,
    at: Vec2,
    wait: u32,
    until: f32,
    down: Option<Down>,
    lent: Option<Option<Vec2>>,
}

enum Down {
    Mouse,
    Key(KeyCode, Key),
}

fn key(name: &str) -> Option<(KeyCode, Key)> {
    use KeyCode::*;
    let named = match name {
        "Enter" => (Enter, Key::Enter),
        "Escape" => (Escape, Key::Escape),
        "Tab" => (Tab, Key::Tab),
        "Space" => (Space, Key::Space),
        "Backspace" => (Backspace, Key::Backspace),
        "Up" => (ArrowUp, Key::ArrowUp),
        "Down" => (ArrowDown, Key::ArrowDown),
        "Left" => (ArrowLeft, Key::ArrowLeft),
        "Right" => (ArrowRight, Key::ArrowRight),
        _ => {
            const LETTERS: [KeyCode; 26] = [
                KeyA, KeyB, KeyC, KeyD, KeyE, KeyF, KeyG, KeyH, KeyI, KeyJ, KeyK, KeyL, KeyM, KeyN, KeyO, KeyP, KeyQ,
                KeyR, KeyS, KeyT, KeyU, KeyV, KeyW, KeyX, KeyY, KeyZ,
            ];
            const DIGITS: [KeyCode; 10] =
                [Digit0, Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9];
            let c = name.chars().next()?;
            let code = match c.to_ascii_lowercase() {
                l @ 'a'..='z' => LETTERS[(l as u8 - b'a') as usize],
                d @ '0'..='9' => DIGITS[(d as u8 - b'0') as usize],
                ' ' => Space,
                '-' => Minus,
                '=' => Equal,
                '\'' => Quote,
                '/' | '?' => Slash,
                '.' => Period,
                ':' => Semicolon,
                ',' => Comma,
                '!' => Digit1,
                '_' => Minus,
                _ => return None,
            };
            (code, Key::Character(c.to_string().into()))
        }
    };
    Some(named)
}

type Boxes<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static ComputedNode,
        &'static UiGlobalTransform,
        &'static InheritedVisibility,
        Option<&'static CalculatedClip>,
        Option<&'static Text>,
        Has<Button>,
        Has<ImageNode>,
    ),
>;

#[allow(clippy::too_many_arguments)]
fn work(
    mut commands: Commands,
    mut q: ResMut<Queue>,
    time: Res<Time>,
    canvas: Option<Res<offscreen::Canvas>>,
    window: Query<(Entity, &Window), With<PrimaryWindow>>,
    ui: Query<&RenderTarget, With<IsDefaultUiCamera>>,
    boxes: Boxes,
    parents: Query<&ChildOf>,
    children: Query<&Children>,
    mut pointer: MessageWriter<PointerInput>,
    mut mouse: MessageWriter<MouseButtonInput>,
    mut wheel: MessageWriter<MouseWheel>,
    mut keys: MessageWriter<KeyboardInput>,
) {
    let Ok((win, w)) = window.single() else { return };
    let target = ui.iter().next().cloned().unwrap_or_default();
    let Some(target) = target.normalize(Some(win)) else { return };
    let scale = w.scale_factor();
    let touch = |at: Vec2, action| PointerInput::new(PointerId::Mouse, Location { target: target.clone(), position: at }, action);

    if q.wait > 0 {
        q.wait -= 1;
        return;
    }
    if time.elapsed_secs() < q.until {
        return;
    }
    if let Some(down) = q.down.take() {
        match down {
            Down::Mouse => {
                pointer.write(touch(q.at, PointerAction::Release(PointerButton::Primary)));
                mouse.write(MouseButtonInput { button: MouseButton::Left, state: ButtonState::Released, window: win });
            }
            Down::Key(key_code, logical_key) => {
                keys.write(KeyboardInput { key_code, logical_key, state: ButtonState::Released, text: None, repeat: false, window: win });
            }
        }
        q.wait = SETTLE;
        return;
    }
    if q.steps.is_empty() {
        let all = std::fs::read_to_string(format!("{}/meld-game-hands", q.dir)).unwrap_or_default();
        let whole = all.rfind('\n').map_or("", |end| &all[..=end]);
        let new: Vec<String> = whole.lines().skip(q.read).map(str::to_string).collect();
        q.read += new.len();
        q.steps.extend(new);
    }
    let Some(step) = q.steps.pop_front() else { return };
    let (verb, rest) = step.split_once(' ').unwrap_or((&step, ""));

    let words = |of: Entity| {
        let said: Vec<&str> =
            children.iter_descendants(of).filter_map(|c| boxes.get(c).ok()?.5).map(|t| t.0.trim()).filter(|t| !t.is_empty()).collect();
        said.join(" ")
    };
    let rect = |node: &ComputedNode, at: &UiGlobalTransform| Rect::from_center_size(at.translation / scale, node.size() / scale);
    // A full-screen window can report less height than it draws.
    let screen = boxes.iter().map(|b| b.1.size() / scale).fold(w.size(), Vec2::max);
    let seen = |r: Rect, clip: Option<&CalculatedClip>| {
        let shown = clip_rect(clip).map_or(r, |c| r.intersect(Rect { min: c.min / scale, max: c.max / scale }));
        shown.intersect(Rect::from_corners(Vec2::ZERO, screen))
    };
    let buttons = || {
        let mut out: Vec<(String, Rect, Rect)> = boxes
            .iter()
            .filter(|b| b.6 && b.3.get() && b.1.size().min_element() > 0.0)
            .map(|b| (words(b.0), rect(b.1, b.2), seen(rect(b.1, b.2), b.4)))
            .collect();
        out.sort_by(|a, b| (a.1.min.y.round(), a.1.min.x).partial_cmp(&(b.1.min.y.round(), b.1.min.x)).unwrap());
        out
    };
    let pair = |s: &str| {
        let mut n = s.split_whitespace().filter_map(|n| n.parse::<f32>().ok());
        Some(Vec2::new(n.next()?, n.next()?))
    };

    let mut go = None;
    let mut push = false;
    match verb {
        "press" | "hover" => {
            let (label, nth) = rest.rsplit_once('#').and_then(|(l, n)| Some((l, n.parse::<usize>().ok()?))).unwrap_or((rest, 1));
            let want = label.to_lowercase();
            let found = buttons();
            let exact: Vec<_> = found.iter().filter(|b| b.0.to_lowercase() == want).collect();
            let near: Vec<_> = found.iter().filter(|b| b.0.to_lowercase().contains(&want)).collect();
            match if exact.len() >= nth { &exact } else { &near }.get(nth.max(1) - 1) {
                Some((name, _, shown)) if !shown.is_empty() => {
                    println!("HANDS {verb} [{name}] at {:.0},{:.0}", shown.center().x, shown.center().y);
                    go = Some(shown.center());
                    push = verb == "press";
                }
                Some((name, r, _)) => println!("HANDS MISS {verb} [{name}] is out of sight at {r:?}"),
                None => println!("HANDS MISS {verb} no button says [{rest}]"),
            }
        }
        "at" => go = pair(rest),
        "click" => {
            go = pair(rest);
            push = true;
        }
        "wheel" => {
            wheel.write(MouseWheel { unit: MouseScrollUnit::Line, x: 0.0, y: rest.parse().unwrap_or(-1.0), window: win, phase: TouchPhase::Moved });
        }
        "key" | "hold" => match key(if verb == "hold" { rest.split(' ').next().unwrap_or(rest) } else { rest }) {
            Some((key_code, logical_key)) => {
                if verb == "hold" {
                    q.until = time.elapsed_secs() + rest.split_once(' ').and_then(|(_, s)| s.parse().ok()).unwrap_or(1.0);
                }
                keys.write(KeyboardInput { key_code, logical_key: logical_key.clone(), state: ButtonState::Pressed, text: None, repeat: false, window: win });
                q.down = Some(Down::Key(key_code, logical_key));
            }
            None => println!("HANDS MISS no key is called [{rest}]"),
        },
        "type" => {
            for c in rest.chars().rev() {
                q.steps.push_front(format!("key {c}"));
            }
        }
        "wait" => q.until = time.elapsed_secs() + rest.parse().unwrap_or(1.0),
        "shot" => {
            commands.spawn(offscreen::shot(canvas.as_deref())).observe(save_to_disk(format!("{}/{rest}.png", q.dir)));
        }
        "list" => {
            println!("HANDS list {rest}");
            for (name, r, shown) in buttons().into_iter().filter(|b| !b.2.is_empty()) {
                let part = if shown.size().distance(r.size()) > 1.0 { " cut" } else { "" };
                println!("HANDS   [{name}] {:.0},{:.0} {:.0}x{:.0}{part}", r.min.x, r.min.y, r.width(), r.height());
            }
        }
        "lint" => {
            println!("HANDS lint {rest} at {}x{} scale {scale}", w.width(), w.height());
            let lines: Vec<(Entity, &str, Rect, Rect)> = boxes
                .iter()
                .filter(|b| b.3.get() && b.5.is_some_and(|t| !t.0.trim().is_empty()))
                .map(|b| (b.0, b.5.unwrap().0.as_str(), rect(b.1, b.2), seen(rect(b.1, b.2), b.4)))
                .collect();
            for (i, (e, t, r, shown)) in lines.iter().enumerate() {
                if shown.is_empty() {
                    continue;
                }
                if r.width() - shown.width() > 1.0 {
                    println!("HANDS   CUT SIDEWAYS [{t}] {r:?} shows {shown:?}");
                }
                if let Some(b) = parents.iter_ancestors(*e).filter_map(|a| boxes.get(a).ok()).find(|b| b.6 || b.7) {
                    let edge = rect(b.1, b.2);
                    let mut out = (edge.min - r.min).max(r.max - edge.max);
                    // A list taller than its window is one that scrolls.
                    if !b.6 {
                        out.y = 0.0;
                    }
                    let out = out.max_element();
                    if out > 1.0 {
                        println!("HANDS   OUT OF ITS BOX by {out:.0} [{t}] {r:?} box {edge:?}");
                    }
                }
                for (_, other, o, oshown) in &lines[i + 1..] {
                    let over = shown.intersect(*oshown);
                    if over.width() > 2.0 && over.height() > 4.0 {
                        println!("HANDS   OVERLAP [{t}] {r:?} with [{other}] {o:?}");
                    }
                }
            }
            let all = buttons();
            for (i, (a, _, ra)) in all.iter().enumerate() {
                for (b, _, rb) in &all[i + 1..] {
                    let over = ra.intersect(*rb);
                    if over.width() > 2.0 && over.height() > 2.0 {
                        println!("HANDS   BUTTONS OVERLAP [{a}] {ra:?} [{b}] {rb:?}");
                    }
                }
            }
        }
        "" | "down" => {}
        _ => println!("HANDS MISS what is [{step}]"),
    }
    q.wait = SETTLE;
    if let Some(at) = go {
        pointer.write(touch(at, PointerAction::Move { delta: at - q.at }));
        q.at = at;
        if push {
            q.steps.push_front("down".to_string());
        }
    }
    if verb == "down" {
        pointer.write(touch(q.at, PointerAction::Press(PointerButton::Primary)));
        mouse.write(MouseButtonInput { button: MouseButton::Left, state: ButtonState::Pressed, window: win });
        q.down = Some(Down::Mouse);
    }
    if q.down.is_some() {
        q.wait = HOLD;
    }
}

fn clip_rect(clip: Option<&CalculatedClip>) -> Option<Rect> {
    let Some(rects) = clip?.rects() else { return Some(Rect::EMPTY) };
    rects
        .iter()
        .map(|c| {
            let back = c.world_to_clip_local.inverse();
            Rect::from_corners(back.transform_point2(c.rect.min), back.transform_point2(c.rect.max))
        })
        .reduce(|a, b| a.intersect(b))
}

/// The game reads the cursor off the window too. A window that says its cursor moved makes the
/// system move the real one, so it says so only while the game is looking.
fn lend_cursor(mut q: ResMut<Queue>, mut window: Query<&mut Window, With<PrimaryWindow>>) {
    if q.read == 0 {
        return;
    }
    let Ok(mut w) = window.single_mut() else { return };
    let w = w.bypass_change_detection();
    q.lent = Some(w.physical_cursor_position());
    let at = q.at * w.scale_factor();
    w.set_physical_cursor_position(Some(at.as_dvec2()));
}

fn return_cursor(mut q: ResMut<Queue>, mut window: Query<&mut Window, With<PrimaryWindow>>) {
    if let (Some(was), Ok(mut w)) = (q.lent.take(), window.single_mut()) {
        w.bypass_change_detection().set_physical_cursor_position(was.map(|p| p.as_dvec2()));
    }
}
