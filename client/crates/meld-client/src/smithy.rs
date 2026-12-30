//! Work done by hand, played out: the bellows, the hammer, the quench, and the cracks in a worn
//! piece (DG-147). The server says what each step is and grades it with
//! [`TempoBand::landed`], the same function that draws the answer here.

use super::*;

use bevy::ui::Pressed;
use bevy::ui_widgets::Button;
use meld_proto::realtime::run::{Landed, TempoBand, TempoPart};

use crate::icons::spawn_icon;

const STAGE_W: f32 = 560.0;
const STAGE_H: f32 = 250.0;
const BAR_W: f32 = 500.0;
const PIPE_H: f32 = 220.0;
/// How long a step's answer is on show before the next begins, in seconds.
const BEAT: f64 = 0.45;
const READY: f64 = 0.9;
/// The way of a crack nobody answered.
const NO_WAY: u8 = 4;

const HOT: Color = Color::srgb(1.0, 0.76, 0.24);
const HOTTEST: Color = Color::srgb(1.0, 0.96, 0.74);
const COLD: Color = Color::srgb(0.30, 0.09, 0.07);

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Outcome {
    pub(crate) ok: bool,
    pub(crate) message: String,
    pub(crate) gear_id: String,
    pub(crate) at: f64,
}

/// The work on the anvil, from the server's opening of it to its answer.
#[derive(Resource, Default)]
pub(crate) struct Work {
    pub(crate) job_id: Option<String>,
    pub(crate) service: String,
    pub(crate) piece: String,
    pub(crate) bands: Vec<TempoBand>,
    pub(crate) landed: Vec<Landed>,
    /// When the step under way starts, in client seconds.
    pub(crate) starts: f64,
    /// When the bellows were last taken hold of.
    held: Option<f64>,
    pub(crate) done: Option<Outcome>,
}

impl Work {
    pub(crate) fn begin(&mut self, job_id: String, service: String, piece: String, bands: Vec<TempoBand>, now: f64) {
        *self = Self { job_id: Some(job_id), service, piece, bands, starts: now + READY, ..default() };
    }

    pub(crate) fn open(&self) -> bool {
        self.job_id.is_some() || self.done.is_some()
    }

    fn step(&self) -> Option<&TempoBand> {
        self.job_id.as_ref()?;
        self.bands.get(self.landed.len())
    }

    /// Where this step's marker is along its bar.
    pub(crate) fn at(&self, now: f64) -> f64 {
        let Some(b) = self.step() else { return 0.0 };
        let over = |from: f64| (now - from).max(0.0) * 1000.0 / b.sweep_ms.max(1) as f64;
        match b.part {
            TempoPart::Bellows => self.held.map_or(0.0, over).min(1.0),
            TempoPart::Hammer => 1.0 - (over(self.starts) % 2.0 - 1.0).abs(),
            TempoPart::Quench => (1.0 - over(self.starts)).max(0.0),
            TempoPart::Crack => over(self.starts).min(1.0),
        }
    }

    /// Whether the step under way has run out of bar with nobody answering it.
    fn ran_out(&self, now: f64) -> bool {
        self.step().is_some_and(|b| match b.part {
            TempoPart::Bellows => self.held.is_some() && self.at(now) >= 1.0,
            TempoPart::Hammer => false,
            TempoPart::Quench => now > self.starts && self.at(now) <= 0.0,
            TempoPart::Crack => self.at(now) >= 1.0,
        })
    }

    /// Answer the step under way: what to tell the server.
    fn strike(&mut self, now: f64, way: u8) -> Option<ClientCmd> {
        let (job_id, band, at) = (self.job_id.clone()?, *self.step()?, self.at(now));
        self.landed.push(band.landed(at, way));
        self.held = None;
        self.starts = now + BEAT;
        Some(ClientCmd::Strike { job_id, at, way })
    }
}

/// `MELD_HEAT`: one of each step, for a look at them.
pub(crate) fn sample(now: f64) -> Work {
    let band = |part, lo: f64, way| TempoBand { lo, hi: lo + 0.3, best_lo: lo + 0.09, best_hi: lo + 0.21, part, way, sweep_ms: 1600 };
    let mut work = Work::default();
    let crack = |way| TempoBand { lo: 0.0, hi: 1.0, best_lo: 0.0, best_hi: 0.4, ..band(TempoPart::Crack, 0.0, way) };
    let bands = vec![
        band(TempoPart::Bellows, 0.5, 0),
        band(TempoPart::Hammer, 0.2, 0),
        band(TempoPart::Hammer, 0.6, 0),
        band(TempoPart::Quench, 0.25, 0),
        crack(1),
        crack(0),
    ];
    work.begin("preview".into(), "make".into(), "chest".into(), bands, now);
    work
}

/// What the hands did this frame.
#[derive(Default, Clone, Copy)]
struct Hands {
    pressed: bool,
    held: bool,
    way: Option<u8>,
}

fn drive(work: &mut Work, hands: Hands, now: f64) -> Option<ClientCmd> {
    let part = work.step()?.part;
    if now < work.starts {
        return None;
    }
    if work.ran_out(now) {
        return work.strike(now, NO_WAY);
    }
    match part {
        TempoPart::Bellows if hands.pressed && work.held.is_none() => {
            work.held = Some(now);
            None
        }
        TempoPart::Bellows if work.held.is_some() && !hands.held => work.strike(now, 0),
        TempoPart::Hammer | TempoPart::Quench if hands.pressed => work.strike(now, 0),
        TempoPart::Crack => hands.way.and_then(|way| work.strike(now, way)),
        _ => None,
    }
}

#[derive(Component)]
pub(crate) struct SmithyRoot;
/// The whole picture is the button: press anywhere on it to strike or to hold.
#[derive(Component)]
pub(crate) struct StageButton;
#[derive(Component)]
pub(crate) struct WayButton(u8);
#[derive(Component)]
pub(crate) struct LeaveSmithy;
#[derive(Component)]
pub(crate) enum Moving {
    Across,
    Up,
    Shrinking,
}

const WAYS: [([KeyCode; 2], &str); 4] = [
    ([KeyCode::ArrowUp, KeyCode::KeyW], "arrow_up"),
    ([KeyCode::ArrowRight, KeyCode::KeyD], "arrow_right"),
    ([KeyCode::ArrowDown, KeyCode::KeyS], "arrow_down"),
    ([KeyCode::ArrowLeft, KeyCode::KeyA], "arrow_left"),
];

#[allow(clippy::too_many_arguments)]
pub(crate) fn work_the_piece(
    keys: Res<ButtonInput<KeyCode>>,
    net: NonSend<NetRes>,
    time: Res<Time>,
    mut work: ResMut<Work>,
    mut overlay: ResMut<Overlay>,
    stage: Query<Has<Pressed>, With<StageButton>>,
    newly: Query<(), (With<StageButton>, Added<Pressed>)>,
    ways: Query<&WayButton, Added<Pressed>>,
    leave: Query<(), (With<LeaveSmithy>, Added<Pressed>)>,
) {
    if !work.open() {
        if overlay.kind == Some(OverlayKind::Smithy) {
            overlay.kind = None;
        }
        return;
    }
    if overlay.kind != Some(OverlayKind::Smithy) {
        overlay.kind = Some(OverlayKind::Smithy);
    }
    let now = time.elapsed_secs_f64();
    if let Some(done) = &work.done {
        let away = [KeyCode::Space, KeyCode::Enter, KeyCode::Escape];
        if !leave.is_empty() || (now > done.at + BEAT && keys.any_just_pressed(away)) {
            *work = Work::default();
        }
        return;
    }
    let hands = Hands {
        pressed: keys.just_pressed(KeyCode::Space) || !newly.is_empty(),
        held: keys.pressed(KeyCode::Space) || stage.iter().any(|p| p),
        way: WAYS
            .iter()
            .position(|(k, _)| keys.any_just_pressed(*k))
            .map(|i| i as u8)
            .or_else(|| ways.iter().next().map(|w| w.0)),
    };
    if let Some(cmd) = drive(&mut work, hands, now) {
        net.0.send(cmd);
    }
}

/// Nothing is left on the anvil by whoever is pulled away from it.
pub(crate) fn put_it_down(mut work: ResMut<Work>, mut overlay: ResMut<Overlay>) {
    *work = Work::default();
    if overlay.kind == Some(OverlayKind::Smithy) {
        overlay.kind = None;
    }
}

fn percent(x: f64) -> Val {
    Val::Percent((x * 100.0) as f32)
}

fn piece_name(piece: &str) -> String {
    crate::icons::display_name(piece).to_lowercase()
}

fn title(work: &Work) -> String {
    let what = piece_name(&work.piece);
    match work.service.as_str() {
        "make" => format!("Making: {what}"),
        "repair" => format!("Mending: {what}"),
        "reroll" => format!("Reworking: {what}"),
        "enhance" => format!("Putting an edge on: {what}"),
        "tonic" => "Mixing a tonic".into(),
        "brew" => format!("Brewing: {what}"),
        _ => what,
    }
}

fn told(part: TempoPart) -> (&'static str, &'static str) {
    match part {
        TempoPart::Bellows => ("Raise the fire", "Hold SPACE. Let go in the yellow."),
        TempoPart::Hammer => ("Hammer it", "Press SPACE in the yellow. The white is best."),
        TempoPart::Quench => ("Quench it", "It is cooling. Press SPACE in the yellow."),
        TempoPart::Crack => ("Close the cracks", "Press the arrow that is lit, as fast as you can."),
    }
}

fn tool(part: TempoPart) -> &'static str {
    match part {
        TempoPart::Bellows => "bellows",
        TempoPart::Hammer => "hammer",
        TempoPart::Quench => "trough",
        TempoPart::Crack => "crack",
    }
}

fn word(landed: Landed) -> (&'static str, Color) {
    match landed {
        Landed::Best => ("PERFECT", HOTTEST),
        Landed::Good => ("GOOD", HOT),
        Landed::Missed => ("MISSED", glass::WARN),
    }
}

fn centred(gap: f32) -> Node {
    Node {
        width: Val::Percent(100.0),
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        column_gap: Val::Px(gap),
        flex_shrink: 0.0,
        ..default()
    }
}

fn block(left: Val, bottom: Val, width: Val, height: Val, color: Color) -> impl Bundle {
    (Node { position_type: PositionType::Absolute, left, bottom, width, height, ..default() }, BackgroundColor(color))
}

fn track(width: f32, height: f32) -> impl Bundle {
    (
        Node { width: Val::Px(width), height: Val::Px(height), border: UiRect::all(Val::Px(4.0)), flex_shrink: 0.0, ..default() },
        BorderColor::all(Color::srgb(0.16, 0.10, 0.11)),
        BackgroundColor(COLD),
    )
}

/// The piece on the anvil, hotter in the hand of somebody who is doing it well.
fn on_the_anvil(stage: &mut ChildSpawnerCommands, work: &Work) {
    let well = work.landed.iter().map(|l| match l {
        Landed::Best => 1.0,
        Landed::Missed => 0.0,
        _ => 0.6,
    });
    let heat = well.sum::<f32>() / work.landed.len().max(1) as f32;
    let glow = Color::srgb(1.0, 0.45 + 0.50 * heat, 0.25 + 0.50 * heat);
    stage.spawn(crate::icons::tinted(&work.piece, 96.0, glow));
}

fn strip(stage: &mut ChildSpawnerCommands, b: &TempoBand, wa: Option<&WorldAssets>) {
    stage.spawn(Node { width: Val::Px(BAR_W), height: Val::Px(56.0), ..default() }).with_children(|air| {
        air.spawn((
            Moving::Across,
            Node { position_type: PositionType::Absolute, left: Val::Px(0.0), bottom: Val::Px(0.0), margin: UiRect::left(Val::Px(-24.0)), ..default() },
        ))
        .with_children(|h| spawn_icon(h, wa, "hammer", 48.0));
    });
    stage.spawn(track(BAR_W, 44.0)).with_children(|bar| {
        bar.spawn(block(percent(b.lo), Val::Px(0.0), percent(b.hi - b.lo), Val::Percent(100.0), HOT));
        bar.spawn(block(percent(b.best_lo), Val::Px(0.0), percent(b.best_hi - b.best_lo), Val::Percent(100.0), HOTTEST));
        bar.spawn((Moving::Across, block(Val::Px(0.0), Val::Px(-6.0), Val::Px(6.0), Val::Px(48.0), glass::TEXT)));
    });
}

fn pipe(stage: &mut ChildSpawnerCommands, b: &TempoBand, wa: Option<&WorldAssets>) {
    let row = Node { align_items: AlignItems::Center, column_gap: Val::Px(36.0), ..default() };
    stage.spawn(row).with_children(|r| {
        spawn_icon(r, wa, tool(b.part), 144.0);
        r.spawn(track(56.0, PIPE_H)).with_children(|bar| {
            bar.spawn((Moving::Up, block(Val::Px(0.0), Val::Px(0.0), Val::Percent(100.0), Val::Px(0.0), Color::srgb(0.86, 0.32, 0.12))));
            let half = |c: Color| c.with_alpha(0.62);
            bar.spawn(block(Val::Px(0.0), percent(b.lo), Val::Percent(100.0), percent(b.hi - b.lo), half(HOT)));
            bar.spawn(block(Val::Px(0.0), percent(b.best_lo), Val::Percent(100.0), percent(b.best_hi - b.best_lo), half(HOTTEST)));
        });
    });
}

fn cracks(stage: &mut ChildSpawnerCommands, b: &TempoBand, piece: &str, wa: Option<&WorldAssets>, live: bool) {
    let arrow = |p: &mut ChildSpawnerCommands, way: u8| {
        let lit = live && way == b.way;
        p.spawn((Button, WayButton(way), glass::niche(60.0, lit))).with_children(|n| {
            n.spawn(crate::icons::tinted(WAYS[way as usize].1, 48.0, if lit { HOTTEST } else { Color::srgb(0.42, 0.36, 0.36) }));
        });
    };
    let column = Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: Val::Px(6.0), ..default() };
    stage.spawn(column).with_children(|c| {
        arrow(c, 0);
        c.spawn(Node { align_items: AlignItems::Center, column_gap: Val::Px(12.0), ..default() }).with_children(|r| {
            arrow(r, 3);
            r.spawn(glass::niche(84.0, false)).with_children(|n| spawn_icon(n, wa, piece, 72.0));
            arrow(r, 1);
        });
        arrow(c, 2);
        c.spawn(track(BAR_W * 0.6, 18.0)).with_children(|bar| {
            bar.spawn((Moving::Shrinking, block(Val::Px(0.0), Val::Px(0.0), Val::Percent(100.0), Val::Percent(100.0), HOT)));
        });
    });
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_the_work(
    mut commands: Commands,
    work: Res<Work>,
    time: Res<Time>,
    inv: Res<InventoryData>,
    wa: Option<Res<WorldAssets>>,
    old: Query<Entity, With<SmithyRoot>>,
    mut drawn: Local<Option<(usize, bool, bool, u64)>>,
) {
    let now = time.elapsed_secs_f64();
    let live = now >= work.starts;
    let made = work.done.as_ref().and_then(|d| inv.gear.iter().find(|g| g.gear_id == d.gear_id));
    let key = work.open().then(|| {
        let words = glass::redraw_key(&(
            work.job_id.as_ref(),
            work.done.as_ref().map(|d| &d.message),
            made.map(|g| (&g.name, g.max_durability)),
            wa.is_some(),
        ));
        (work.landed.len(), live, work.done.is_some(), words)
    });
    if *drawn == key {
        return;
    }
    *drawn = key;
    for e in &old {
        commands.entity(e).despawn();
    }
    if !work.open() {
        return;
    }
    let wa = wa.as_deref();
    commands.spawn((SmithyRoot, glass::scrim(), GlobalZIndex(80))).with_children(|root| {
        root.spawn(glass::panel(Val::Px(STAGE_W + 60.0))).with_children(|p| {
            if let Some(done) = &work.done {
                answer(p, done, made, &work, wa);
                return;
            }
            p.spawn(centred(12.0)).with_children(|r| {
                r.spawn(glass::niche(56.0, true)).with_children(|n| spawn_icon(n, wa, &work.piece, 42.0));
                r.spawn(glass::text(title(&work), 25.0, glass::TITLE));
            });
            pips(p, &work, wa);
            let last = work.landed.last().copied();
            let shown = if live { work.step() } else { work.bands.get(work.landed.len().saturating_sub(1)) };
            let next = work.step().or(shown);
            let (head, how) = next.map_or(("", ""), |b| told(b.part));
            let (head, color) = match last.filter(|_| !live || work.step().is_none()) {
                Some(l) => word(l),
                None => (head, glass::TEXT),
            };
            p.spawn((glass::text(head, 25.0, color), TextLayout::justify(Justify::Center)));
            p.spawn((
                Button,
                StageButton,
                Node {
                    height: Val::Px(STAGE_H),
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    flex_shrink: 0.0,
                    ..default()
                },
                glass::Skin::Slot.node(),
            ))
            .with_children(|stage| match work.step() {
                Some(b) => match b.part {
                    TempoPart::Hammer => {
                        on_the_anvil(stage, &work);
                        strip(stage, b, wa);
                    }
                    TempoPart::Crack => cracks(stage, b, &work.piece, wa, live),
                    TempoPart::Bellows | TempoPart::Quench => pipe(stage, b, wa),
                },
                None => spawn_icon(stage, wa, &work.piece, 144.0),
            });
            p.spawn((glass::text(how, 18.0, glass::TEXT), TextLayout::justify(Justify::Center)));
        });
    });
}

fn pips(p: &mut ChildSpawnerCommands, work: &Work, wa: Option<&WorldAssets>) {
    p.spawn(centred(4.0)).with_children(|row| {
        for (i, b) in work.bands.iter().enumerate() {
            row.spawn(glass::niche(38.0, i == work.landed.len())).with_children(|n| match work.landed.get(i) {
                Some(Landed::Missed) => {
                    n.spawn(crate::icons::tinted(tool(b.part), 24.0, Color::srgb(0.34, 0.24, 0.24)));
                }
                Some(l) => {
                    n.spawn(crate::icons::tinted("ui_done", 24.0, if *l == Landed::Best { HOTTEST } else { Color::srgb(0.8, 0.6, 0.3) }));
                }
                None => spawn_icon(n, wa, tool(b.part), 24.0),
            });
        }
    });
}

fn answer(p: &mut ChildSpawnerCommands, done: &Outcome, made: Option<&GearLine>, work: &Work, wa: Option<&WorldAssets>) {
    if !work.bands.is_empty() {
        pips(p, work, wa);
    }
    match made.filter(|_| done.ok) {
        Some(g) => {
            let class = (!g.class_key.is_empty()).then_some(g.class_key.as_str());
            crate::gear_card::card(p, (g, false), crate::gear_card::Beside::Nobody, class, wa);
        }
        None => {
            p.spawn(centred(0.0)).with_children(|r| {
                r.spawn(glass::niche(120.0, done.ok)).with_children(|n| spawn_icon(n, wa, &work.piece, 96.0));
            });
        }
    }
    let ink = if done.ok { glass::GOOD } else { glass::WARN };
    p.spawn((glass::text(crate::city::capital(&done.message), 18.0, ink), TextLayout::justify(Justify::Center)));
    p.spawn((Button, LeaveSmithy, glass::row_chip(true))).with_children(|b| {
        b.spawn(Node { flex_grow: 1.0, ..default() });
        b.spawn(glass::text("Done", 20.0, glass::TITLE));
        b.spawn(Node { flex_grow: 1.0, ..default() });
    });
}

pub(crate) fn move_the_marks(work: Res<Work>, time: Res<Time>, mut marks: Query<(&Moving, &mut Node)>) {
    let now = time.elapsed_secs_f64();
    if work.step().is_none() {
        return;
    }
    let at = work.at(now.max(work.starts));
    for (m, mut node) in &mut marks {
        match m {
            Moving::Across => node.left = percent(at),
            Moving::Up => node.height = percent(at),
            Moving::Shrinking => node.width = percent(1.0 - at),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn band(part: TempoPart, way: u8) -> TempoBand {
        TempoBand { lo: 0.4, hi: 0.8, best_lo: 0.5, best_hi: 0.7, part, way, sweep_ms: 1000 }
    }

    fn work(bands: &[TempoBand]) -> Work {
        let mut w = Work::default();
        w.begin("j".into(), "make".into(), "chest".into(), bands.to_vec(), 0.0);
        w.starts = 0.0;
        w
    }

    const PRESS: Hands = Hands { pressed: true, held: true, way: None };
    const HOLD: Hands = Hands { pressed: false, held: true, way: None };
    const REST: Hands = Hands { pressed: false, held: false, way: None };

    #[test]
    fn the_bellows_rise_while_held_and_count_where_they_are_let_go() {
        let mut w = work(&[band(TempoPart::Bellows, 0)]);
        assert!(drive(&mut w, REST, 5.0).is_none(), "nobody has touched them");
        assert!(drive(&mut w, PRESS, 5.0).is_none());
        assert!(drive(&mut w, HOLD, 5.3).is_none());
        assert!((w.at(5.6) - 0.6).abs() < 1e-6);
        assert!(matches!(drive(&mut w, REST, 5.6), Some(ClientCmd::Strike { .. })));
        assert_eq!(w.landed, [Landed::Best]);
        let mut w = work(&[band(TempoPart::Bellows, 0)]);
        drive(&mut w, PRESS, 5.0);
        drive(&mut w, HOLD, 6.1);
        assert_eq!(w.landed, [Landed::Missed], "held until it burned");
    }

    #[test]
    fn the_hammer_swings_to_and_fro_and_waits_for_the_blow() {
        let mut w = work(&[band(TempoPart::Hammer, 0), band(TempoPart::Hammer, 0)]);
        assert!((w.at(0.25) - 0.25).abs() < 1e-6 && (w.at(1.75) - 0.25).abs() < 1e-6 && (w.at(2.25) - 0.25).abs() < 1e-6);
        assert!(drive(&mut w, REST, 9.0).is_none(), "it swings until it is struck");
        drive(&mut w, PRESS, 1.55);
        assert_eq!(w.landed, [Landed::Good]);
        assert!(drive(&mut w, PRESS, 1.6).is_none(), "one press is one blow");
    }

    #[test]
    fn a_quench_falls_once_and_a_crack_wants_its_own_way_in_time() {
        let mut w = work(&[band(TempoPart::Quench, 0), band(TempoPart::Crack, 2), band(TempoPart::Crack, 1), band(TempoPart::Crack, 1)]);
        drive(&mut w, PRESS, 0.4);
        w.starts = 1.0;
        drive(&mut w, Hands { way: Some(2), ..REST }, 1.6);
        w.starts = 2.0;
        drive(&mut w, Hands { way: Some(3), ..REST }, 2.6);
        w.starts = 3.0;
        drive(&mut w, REST, 4.1);
        assert_eq!(w.landed, [Landed::Best, Landed::Best, Landed::Missed, Landed::Missed]);
        assert!(w.step().is_none());
        let mut w = work(&[band(TempoPart::Quench, 0)]);
        drive(&mut w, REST, 1.2);
        assert_eq!(w.landed, [Landed::Missed], "it went cold in their hands");
    }
}
