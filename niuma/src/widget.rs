//! The widget model: the only owner of interface state. Headless — events and time go in, a draw list
//! and window-operation requests come out. Layout, colours, sizes and timings are the HTML prototype's
//! (`spike/proto-morph/index.html`: `SPEC`, `ST`, and the GSAP calls).

use crate::motion::{Ease, parse_ease};
use crate::salary::{self, Calendar, Date, DateTime, Holidays, Settings, Snapshot, WorkState};
use crate::scene::{
    Align, Color, Font, Icon, Id, Image, Item, Kind, MINI_HEIGHT, PANEL_HEIGHT, Rect, Scene, TextMeasure, WIDTH,
};
use buttons::{ALPHA, CLOSE, DARK, FG, GEAR, KNOB, Motion, PIN, PLATE, SCALE, TINT, TOGGLE, TURN, X, Y};

mod ask;
mod buttons;
mod eggs;
mod money;
mod overtime;
mod panel;
mod settings;
mod tour;

/// The injected clock. Every method that depends on time takes one; nothing reads the system clock.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Now {
    /// Local wall-clock time: drives salary, the clock text and the once-a-second settle.
    pub wall: DateTime,
    /// Monotonic seconds from any fixed origin, high resolution: drives every animation.
    pub mono: f64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    Mini,
    Panel,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pointer {
    Down,
    Move,
    Up,
    /// The pointer left the window; coordinates are ignored.
    Leave,
}

/// Editing keys for the focused settings field.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    Backspace,
    Delete,
    Left,
    Right,
    Home,
    End,
    SelectAll,
    /// Tab: the next settings field.
    Tab,
    /// Shift+Tab: the previous one.
    BackTab,
    /// Enter: the same as a click on "保存".
    Enter,
    /// Esc: the same as a click on "取消".
    Escape,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TrayCommand {
    /// Menu "显示", a left click on the icon, or a second instance starting.
    Show,
    /// Menu "开机自启" was clicked: flip it.
    ToggleAutoStart,
    /// Menu "退出".
    Exit,
    /// Menu "更新节假日".
    UpdateHolidays,
}

/// What the system did to the session; the Shell passes these on (ticket 31).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SystemEvent {
    Locked,
    Unlocked,
    Suspend,
    Resume,
    Exit,
}

/// Something the Shell must do to the real window or the system. Drained with [`Widget::take_ops`].
#[derive(Clone, PartialEq, Debug)]
pub enum WindowOp {
    /// `Some(h)`: cut the window down to the bottom `h` DIPs of its content (plus the shadow margin) so
    /// clicks above fall through. `None`: remove the region.
    /// Requested with `Some(168)` when the mini view comes to rest, and with `None` before any expansion
    /// starts.
    SetRegion(Option<f32>),
    SetTopmost(bool),
    /// Close button: hide to the tray, keep running.
    Hide,
    Show,
    /// Persist these settings (atomic write). Sent on a valid save, and whenever remembered window
    /// state changes: view, position, pin.
    SaveSettings(Settings),
    /// Write or remove the Run key.
    SetAutoStart(bool),
    /// Start the holiday updater without waiting for it. When it has exited, the Shell answers with
    /// [`Widget::set_holidays`] and [`Widget::update_finished`].
    UpdateHolidays,
    Quit,
}

// ---------- the prototype's SPEC ----------

const INK: Color = Color::hex(0x1E1E1E, 1.0);
const BLACK: Color = Color::hex(0x000000, 1.0);
const MUTED: Color = Color::hex(0x6B6B6B, 1.0);
const WHITE: Color = Color::hex(0xFFFFFF, 1.0);
const GREEN: Color = Color::hex(0x1F4A31, 1.0);
/// The right margin: 20 in from the 360-wide window.
const RIGHT: f32 = 340.0;
const TITLE_HEIGHT: f32 = 56.0;
/// `.stchip` around its text, in em: 0.6 and 0.7 of padding, the 0.45 dot and the 0.4 gap.
const CHIP_CHROME: f32 = 2.15;
/// `#cd` before its time text, in em: the 1.05 icon and the 0.3 gap.
const COUNTDOWN_ICON: f32 = 1.35;

/// One column of `SPEC`: where the shared elements rest in one view.
struct Spec {
    height: f32,
    bg: Color,
    card: Rect,
    card_radius: f32,
    card_bg: Color,
    /// x, centre y, font size.
    chip: (f32, f32, f32),
    coin: Rect,
    /// x, `base`.
    amount: (f32, f32),
    /// Size, colour, margin-right.
    currency: (f32, Color, f32),
    int: (f32, Color),
    dec: (f32, Color),
    bar: Rect,
    track: Color,
    fill: Color,
    /// Right edge, centre y, weight, colour.
    percent: (f32, f32, u16, Color),
    /// Centre y, size, weight, colour. Its x follows the chip (mini) or the right margin (panel).
    countdown: (f32, f32, u16, Color),
}

const MINI: Spec = Spec {
    height: MINI_HEIGHT,
    bg: Color::hex(0xFAF8F7, 1.0),
    card: Rect::new(0.0, 56.0, 360.0, 112.0),
    card_radius: 0.0,
    card_bg: Color::hex(0xFAF8F7, 1.0),
    chip: (20.0, 142.0, 12.0),
    coin: Rect::new(20.0, 79.0, 28.0, 28.0),
    amount: (54.0, 100.0),
    currency: (0.0, INK, 0.0),
    int: (34.0, INK),
    dec: (34.0, INK),
    bar: Rect::new(20.0, 110.0, 320.0, 4.0),
    track: Color::rgba(0, 0, 0, 0.12),
    fill: Color::hex(0x2B2B2B, 1.0),
    percent: (340.0, 101.0, 400, MUTED),
    countdown: (142.0, 13.0, 400, MUTED),
};

const PANEL: Spec = Spec {
    height: PANEL_HEIGHT,
    bg: Color::hex(0xF7F6F3, 1.0),
    card: Rect::new(20.0, 164.0, 320.0, 136.0),
    card_radius: 12.0,
    card_bg: GREEN,
    chip: (20.0, 108.0, 14.0),
    coin: Rect::new(278.0, 180.0, 46.0, 46.0),
    amount: (36.0, 215.0),
    currency: (18.0, WHITE, 4.0),
    int: (40.0, WHITE),
    dec: (28.0, Color::hex(0xECC66E, 1.0)),
    bar: Rect::new(36.0, 262.0, 288.0, 6.0),
    track: Color::rgba(255, 255, 255, 0.2),
    fill: Color::hex(0xF2C46D, 1.0),
    percent: (324.0, 246.0, 700, WHITE),
    countdown: (108.0, 22.0, 500, INK),
};

/// `DUR`: every view change takes this long, on power3.inOut.
const DURATION: f64 = 0.5;
/// Milliseconds per frame while only ambient animations run (`Widget::ambient`): 30 frames a second. The shell
/// counts it in whole vertical blanks, every second one at 60 Hz and every fourth at 120 Hz.
pub const AMBIENT_FRAME: u32 = 33;
/// SPEC `pct.fs`, the same in both views.
const PERCENT_SIZE: f32 = 13.0;
/// How far below the top of a line-height-1 box the baseline lies, in em: where CSS puts Microsoft YaHei
/// UI's (0.5 + (ascent − descent) / 2, with ascent 2080 and descent 521 of 2048). The Renderer places
/// every font's baseline there, so this holds for the numbers' JetBrains Mono too.
const BASELINE: f32 = 0.5 + (2080.0 - 521.0) / 4096.0;
/// How far below SPEC `amt.base` the amount's baseline is, in em of the integer digits. The prototype
/// sets `top: base − int × 0.82` and its digit cells hang the baseline 1em under that top, so the
/// browser draws it 0.18em below `base` (measured: cells start at 182 in the panel, 78 in the mini).
const AMOUNT_DROP: f32 = 0.18;

/// A GSAP ease by its literal name.
fn ease(name: &str) -> Ease {
    // Cannot fail: every caller passes a literal from the GSAP set the motion tests cover.
    #[allow(clippy::expect_used)]
    parse_ease(name).expect("a GSAP ease name")
}

/// `bg` with a share of each colour mixed in, as one solid colour: what a translucent layer over `bg`
/// would look like. Button plates use it so that they stay opaque.
fn tinted(bg: Color, shares: [(Color, f32); 2]) -> Color {
    let channel = |of: fn(&Color) -> f32| {
        shares
            .iter()
            .fold(of(&bg), |sum, (top, share)| sum + (of(top) - of(&bg)) * share)
    };
    Color {
        r: channel(|c| c.r),
        g: channel(|c| c.g),
        b: channel(|c| c.b),
        a: 1.0,
    }
}

/// Makes one item more transparent: its colour's or its image's opacity times `by`. Clips stay.
fn fade(kind: &mut Kind, by: f32) {
    match kind {
        Kind::Fill { color, .. } | Kind::Border { color, .. } | Kind::Text { color, .. } | Kind::Icon { color, .. } => {
            color.a *= by;
        }
        Kind::Image { opacity, .. } => *opacity *= by,
        Kind::PushClip { .. } | Kind::PopClip => {}
    }
}

/// Moves one item: scaled by `by` about `origin`, then shifted. Text scales with it.
fn nudge(kind: &mut Kind, origin: (f32, f32), by: f32, shift: (f32, f32)) {
    let x = |x: f32| origin.0 + (x - origin.0) * by + shift.0;
    let y = |y: f32| origin.1 + (y - origin.1) * by + shift.1;
    let place = |r: &mut Rect| *r = Rect::new(x(r.x), y(r.y), r.w * by, r.h * by);
    match kind {
        Kind::Fill { rect, radius, .. } | Kind::PushClip { rect, radius } => {
            place(rect);
            *radius *= by;
        }
        Kind::Border {
            rect, radius, width, ..
        } => {
            place(rect);
            *radius *= by;
            *width *= by;
        }
        Kind::Icon { rect, .. } | Kind::Image { rect, .. } => place(rect),
        Kind::Text {
            x: left,
            y: top,
            size,
            line_height,
            ..
        } => {
            (*left, *top) = (x(*left), y(*top));
            *size *= by;
            *line_height *= by;
        }
        Kind::PopClip => {}
    }
}

/// Channel by channel between two colours.
fn blend(a: Color, b: Color, e: f32) -> Color {
    Color {
        r: mix(a.r, b.r, e),
        g: mix(a.g, b.g, e),
        b: mix(a.b, b.b, e),
        a: mix(a.a, b.a, e),
    }
}

/// `rect` scaled about its centre. Exact at 1.
fn scaled(rect: Rect, by: f32) -> Rect {
    Rect::new(
        rect.x - rect.w * (by - 1.0) / 2.0,
        rect.y - rect.h * (by - 1.0) / 2.0,
        rect.w * by,
        rect.h * by,
    )
}

/// Exact at both ends: `mix(a, b, 1.0) == b`.
fn mix(a: f32, b: f32, e: f32) -> f32 {
    a * (1.0 - e) + b * e
}

/// A point between the two SPEC columns: 0 = mini, 1 = panel.
#[derive(Clone, Copy)]
struct Blend(f32);

impl Blend {
    fn num(self, f: fn(&Spec) -> f32) -> f32 {
        mix(f(&MINI), f(&PANEL), self.0)
    }
    fn rect(self, f: fn(&Spec) -> Rect) -> Rect {
        let (a, b) = (f(&MINI), f(&PANEL));
        Rect::new(
            mix(a.x, b.x, self.0),
            mix(a.y, b.y, self.0),
            mix(a.w, b.w, self.0),
            mix(a.h, b.h, self.0),
        )
    }
    /// Channel by channel on straight colours, as GSAP does.
    fn color(self, f: fn(&Spec) -> Color) -> Color {
        let (a, b) = (f(&MINI), f(&PANEL));
        Color {
            r: mix(a.r, b.r, self.0),
            g: mix(a.g, b.g, self.0),
            b: mix(a.b, b.b, self.0),
            a: mix(a.a, b.a, self.0),
        }
    }
}

/// Where a view change stands. Each part runs from 0 (mini) to 1 (panel).
#[derive(Clone, Copy, PartialEq)]
struct Pose {
    /// The card and the shared elements.
    shape: f32,
    /// Window height and background. The settings page takes these to the panel's.
    frame: f32,
    /// How much of the settings page is wiped in.
    page: f32,
}

/// The pose `view` rests in. `origin` is the view under the settings page.
fn rest(view: View, origin: View) -> Pose {
    let panel = |view| if view == View::Panel { 1.0 } else { 0.0 };
    match view {
        View::Settings => Pose {
            shape: panel(origin),
            frame: 1.0,
            page: 1.0,
        },
        _ => Pose {
            shape: panel(view),
            frame: panel(view),
            page: 0.0,
        },
    }
}

/// The prototype's `ST`: chip label, chip background, text colour and dot colour. Unpaid work and paid
/// overtime are marks on the snapshot and come before its state.
fn status(language: crate::strings::Language, snapshot: &Snapshot) -> (&'static str, Color, Color, Color) {
    let (text, bg, fg) = match snapshot.state {
        _ if snapshot.unpaid => (
            language.text("chip.unpaid"),
            Color::rgba(185, 56, 50, 0.14),
            overtime::RED,
        ),
        _ if snapshot.overtime => return (language.text("chip.overtime"), GREEN, WHITE, overtime::GOLD),
        WorkState::Working => (language.text("chip.working"), Color::rgba(31, 74, 49, 0.12), GREEN),
        WorkState::LunchBreak => (
            language.text("chip.lunch"),
            Color::rgba(214, 150, 40, 0.18),
            Color::hex(0x8A5A10, 1.0),
        ),
        WorkState::BeforeWork => (language.text("chip.before"), Color::rgba(0, 0, 0, 0.07), MUTED),
        WorkState::AfterWork => (
            language.text("chip.after"),
            Color::rgba(176, 128, 40, 0.16),
            overtime::BROWN,
        ),
        WorkState::DayOff => (
            language.text("chip.off"),
            Color::rgba(70, 95, 130, 0.13),
            Color::hex(0x3F5677, 1.0),
        ),
    };
    (text, bg, fg, fg)
}

/// The ox in the title bar.
const APP_ICON: Rect = Rect::new(20.0, 12.0, 32.0, 32.0);

/// Left edges of the title bar's 17×17 icons (CSS `.ico`, top 19), the same in every view.
const ICON_X: [f32; 3] = [250.0, 280.0, 323.0];

/// A title-bar button: the 27×27 box around its icon, which is also its plate.
fn icon_button(button: usize) -> Rect {
    Rect::new(ICON_X[button] - 5.0, 14.0, 27.0, 27.0)
}

/// The draw list being built.
struct List(Vec<Item>);

impl List {
    fn push(&mut self, id: Id, kind: Kind) {
        self.0.push(Item { id, kind });
    }
    fn fill(&mut self, id: Id, rect: Rect, radius: f32, color: Color) {
        self.push(id, Kind::Fill { rect, radius, color });
    }
    /// `at`: x and the top of the line box. `face`: size, weight, line height.
    /// CSS `clip-path: inset(0 X% 0 0)` on an element whose box is `rect`: only the left `reveal` of
    /// what `draw` adds is painted. No clip at rest, so resting text keeps its plain path.
    fn wipe(&mut self, id: Id, rect: Rect, reveal: f32, draw: impl FnOnce(&mut List)) {
        if reveal <= 0.0 {
            return;
        }
        if reveal >= 1.0 {
            return draw(self);
        }
        let rect = Rect {
            w: rect.w * reveal,
            ..rect
        };
        self.push(id, Kind::PushClip { rect, radius: 0.0 });
        draw(self);
        self.push(id, Kind::PopClip);
    }
    fn text(&mut self, id: Id, text: &str, at: (f32, f32), align: Align, face: (f32, u16, f32), color: Color) {
        self.text_as(id, Font::Ui, text, at, align, face, color);
    }
    #[allow(clippy::too_many_arguments)] // the fields of one `Kind::Text`
    fn text_as(
        &mut self,
        id: Id,
        font: Font,
        text: &str,
        at: (f32, f32),
        align: Align,
        face: (f32, u16, f32),
        color: Color,
    ) {
        self.push(
            id,
            Kind::Text {
                text: text.to_string(),
                x: at.0,
                y: at.1,
                align,
                font,
                size: face.0,
                weight: face.1,
                line_height: face.2,
                color,
            },
        );
    }
}

pub struct Widget {
    settings: Settings,
    measure: Box<dyn TextMeasure>,
    /// power3.inOut, the curve of every view change.
    ease: Ease,
    view: View,
    /// The view the settings page was opened from and closes to: `Mini` or `Panel`.
    origin: View,
    /// A running view change: its start in monotonic seconds and the pose it started from.
    change: Option<(f64, Pose)>,
    page: Option<settings::Page>,
    /// Cancel and save.
    button_hover: [settings::Hover; 2],
    /// Pin, gear, close and the view toggle.
    motion: [Motion; 4],
    /// True from a button animation's start until the tick that finds them all at rest, so the frame
    /// after that tick still draws the resting look.
    motion_live: bool,
    /// The money and the texts, as of the current wall-clock second.
    snapshot: Snapshot,
    /// The button the pointer went down on.
    pressed: Option<Id>,
    /// Where the pointer is over the window, for the tooltips: x, and y from the window's bottom edge
    /// (negative). That edge is the one that stays put on screen while the view height changes.
    hover: Option<(f32, f32)>,
    /// Monotonic seconds when the chip dot started breathing: the last switch into `Working`.
    breath: f64,
    /// Today's amount as shown, on its way to `snapshot.earned_today`.
    tween: money::Tween,
    today: money::Odometer,
    month: money::Odometer,
    /// The whole yuan last shown: passing the next one flashes the coin.
    whole: f64,
    /// The last coin flash: its start in monotonic seconds, and whether it is the panel's.
    flash: (f64, bool),
    /// Monotonic seconds when the amount tween, the digit rolls and the coin flash have all ended.
    moving_until: f64,
    eggs: eggs::Eggs,
    ask: ask::Ask,
    over: overtime::Over,
    /// The first-run guide, from `start_guide` until its settings page is saved or cancelled.
    guide: Option<tour::Guide>,
    holidays: Holidays,
    /// The holiday updater is running.
    updating: bool,
    /// How the last update ended, and the monotonic second its line stops showing.
    updated: Option<(bool, f64)>,
    ops: Vec<WindowOp>,
}

/// The countdown (`#cd`) as laid out in one pose.
struct Countdown {
    /// None while overtime counts up.
    icon: Option<Icon>,
    time: String,
    /// Left edge of the icon, top of the 1.3em line, font size.
    left: f32,
    top: f32,
    size: f32,
}

/// The settle instant: the start of the wall-clock second `at` is in, so the amount, the countdown and
/// the clock always describe the same moment.
fn whole_second(at: DateTime) -> DateTime {
    DateTime {
        date: at.date,
        secs: at.secs.floor(),
    }
}

impl Widget {
    /// Starts at rest in the view `settings.is_expanded` says, with no animation, and queues the
    /// operations that state needs (`SetTopmost`, and `SetRegion(Some(168))` when mini).
    pub fn new(mut settings: Settings, measure: Box<dyn TextMeasure>, now: Now) -> Widget {
        let view = if settings.is_expanded { View::Panel } else { View::Mini };
        let mut ops = vec![WindowOp::SetTopmost(settings.topmost)];
        // An overtime segment that outlived the program was never stopped: it counts for nothing (R18).
        if salary::discard_overtime(&mut settings) {
            ops.push(WindowOp::SaveSettings(settings.clone()));
        }
        if view == View::Mini {
            ops.push(WindowOp::SetRegion(Some(MINI_HEIGHT)));
        }
        let snapshot = salary::compute(&settings, whole_second(now.wall));
        let earned = snapshot.earned_today;
        let motion = [
            Motion::new(buttons::icon_look(PIN, settings.topmost, false, false), false),
            Motion::new(buttons::icon_look(GEAR, false, false, false), false),
            Motion::new(buttons::icon_look(CLOSE, false, false, false), false),
            Motion::new(buttons::toggle_look(view == View::Panel, false, false), true),
        ];
        let mut widget = Widget {
            settings,
            measure,
            ease: ease("power3.inOut"),
            view,
            origin: view,
            change: None,
            page: None,
            button_hover: [settings::Hover::default(); 2],
            motion,
            motion_live: false,
            snapshot,
            pressed: None,
            hover: None,
            breath: now.mono,
            tween: money::Tween {
                start: now.mono,
                from: earned,
                to: earned,
            },
            today: money::Odometer::new(4),
            month: money::Odometer::new(2),
            whole: earned.floor(),
            flash: (f64::NEG_INFINITY, false),
            moving_until: now.mono,
            eggs: eggs::Eggs::new(),
            ask: ask::Ask::new((view == View::Mini).then_some(MINI_HEIGHT)),
            over: overtime::Over::new(now.wall, snapshot.unpaid),
            guide: None,
            holidays: Holidays::default(),
            updating: false,
            updated: None,
            ops,
        };
        widget.advance(now);
        widget
    }

    /// Advances to `now`. Call it before every [`Widget::scene`] and at least once per wall-clock second.
    /// The first tick in a new wall-clock second settles the money: the shown amount starts a
    /// power1.out 0.9 s tween to the newly computed value. Also finishes due animations and queues
    /// their window operations.
    pub fn tick(&mut self, now: Now) {
        let now = self.enter(now);
        let second = whole_second(now.wall);
        if second != self.snapshot.now {
            let before = self.snapshot;
            self.recompute(second, now);
            self.egg_triggers(&before, now);
            self.over_second(before.now);
        }
        self.advance(now);
        self.egg_tick(now.mono);
        self.finish_change(now);
        self.over_tick(now);
        self.ask_tick(now);
        self.guide_tick(now);
        self.motion_live = self.motion.iter().any(|motion| motion.moving(now.mono));
    }

    /// The snapshot for `at`, and the money on its way to it.
    fn recompute(&mut self, at: DateTime, now: Now) {
        let before = self.snapshot.state;
        // The day changed (or this is the first run): yesterday is booked and missed workdays wait.
        if salary::settle(&mut self.settings, &self.holidays, at) {
            self.save();
        }
        self.snapshot = salary::compute_with(&self.settings, &self.holidays, at);
        if self.snapshot.state == WorkState::Working && before != WorkState::Working {
            self.breath = now.mono;
        }
        self.over_recomputed(now);
        self.settle(now);
    }

    /// Lock, unlock, sleep, wake and exit, as the Shell hears of them.
    pub fn system(&mut self, event: SystemEvent, now: Now) {
        self.over_system(event, now);
    }

    /// The public holidays to lay over the schedule. A new widget has none: the schedule alone decides.
    pub fn set_holidays(&mut self, holidays: Holidays, now: Now) {
        self.holidays = holidays;
        self.guide_holidays(now);
        let now = self.enter(now);
        self.recompute(whole_second(now.wall), now);
        self.advance(now);
    }

    /// The updater asked for with [`WindowOp::UpdateHolidays`] has ended. The panel says how for 5 s.
    pub fn update_finished(&mut self, ok: bool, now: Now) {
        self.updating = false;
        self.updated = (self.settings.calendar != Calendar::None).then_some((ok, now.mono + 5.0));
    }

    fn update_holidays(&mut self) {
        if self.settings.calendar != Calendar::None && !self.updating {
            self.updating = true;
            self.ops.push(WindowOp::UpdateHolidays);
        }
    }

    /// True when the holiday data ends less than 30 days ahead of today.
    fn holidays_stale(&self) -> bool {
        let ahead = Date::from_days(self.snapshot.now.date.to_days() + 30);
        self.holidays.last_year().is_some_and(|year| ahead.year > year)
    }

    fn finish_change(&mut self, now: Now) {
        if let Some((start, _)) = self.change
            && now.mono - start >= DURATION
        {
            self.change = None;
            if self.view != View::Settings {
                self.page = None;
            }
            self.sync_region();
        }
    }

    /// Pointer input in scene coordinates (see [`crate::scene`]): DIPs from the top-left of the visible
    /// window. The Shell converts: `y = y_from_content_top - (PANEL_HEIGHT - self.height(now))`.
    /// A button acts on `Up` when both `Down` and `Up` landed on it.
    /// Toggling mini ↔ panel or settings while such a transition is running is ignored.
    pub fn pointer(&mut self, kind: Pointer, x: f32, y: f32, now: Now) {
        let now = self.enter(now);
        self.finish_change(now);
        self.over_clock(now.mono);
        let mut click = None;
        match kind {
            Pointer::Down => {
                self.over_outside(self.hit(x, y, now), x, y, now.mono);
                // The gear ignores a press while a view change runs; the pin and the close button never do.
                self.pressed = self
                    .hit(x, y, now)
                    .filter(|&id| id != Id::Gear || self.change.is_none());
                self.focus_field(x, y, now);
            }
            Pointer::Up => click = self.pressed.take().filter(|&id| self.hit(x, y, now) == Some(id)),
            Pointer::Move => self.hover = Some((x, y - self.height(now))),
            Pointer::Leave => self.hover = None,
        }
        // The release springs back first; a click's state change then starts from there.
        self.feedback(kind, now);
        if let Some(id) = click {
            self.press(id, now);
        }
        self.update_button_hover(now);
    }

    /// Pointer feedback of the animated buttons: each one whose hover or press changed tweens to its new look.
    fn feedback(&mut self, kind: Pointer, now: Now) {
        let point = self.hover.map(|(x, y)| (x, y + self.height(now)));
        let rects = self.buttons(self.pose(now).0, now.mono);
        for (button, ids) in [
            (PIN, [Id::Pin; 2]),
            (GEAR, [Id::Gear; 2]),
            (CLOSE, [Id::Close; 2]),
            (TOGGLE, [Id::ExpandButton, Id::MiniButton]),
        ] {
            let rect = rects[[0, 1, 2, 5][button]].1;
            // The settings page covers the toggle.
            let hover =
                point.is_some_and(|(x, y)| rect.contains(x, y)) && (button != TOGGLE || self.view != View::Settings);
            // A press shows at once, even before the first move over the window.
            let down = self.pressed.is_some_and(|id| ids.contains(&id)) && (hover || kind == Pointer::Down);
            let motion = &mut self.motion[button];
            if (hover, down) == (motion.hover, motion.down) {
                continue;
            }
            let timing = match (down == motion.down, down, hover) {
                (false, true, _) => &buttons::DOWN,
                (false, false, _) => &buttons::UP,
                (true, _, true) => &buttons::ENTER,
                (true, _, false) => &buttons::LEAVE,
            };
            // A press cuts into a running state change; coming and going waits for its end.
            let wait = down == motion.down && motion.changing(now.mono);
            (motion.hover, motion.down) = (hover, down);
            let look = self.look(button);
            if wait {
                self.motion[button].defer(&look, timing);
            } else {
                self.motion[button].settle(&look, timing, now.mono);
            }
            self.motion_live = true;
        }
    }

    /// Where the button's animation is heading: the look of its state under the pointer as it is.
    fn look(&self, button: usize) -> buttons::Look {
        let Motion { hover, down, .. } = self.motion[button];
        match button {
            TOGGLE => buttons::toggle_look(rest(self.view, self.origin).shape == 1.0, hover, down),
            PIN => buttons::icon_look(PIN, self.settings.topmost, hover, down),
            _ => buttons::icon_look(button, self.view == View::Settings, hover, down),
        }
    }

    /// Plays a state change of `button` towards its new look.
    fn start_change(&mut self, button: usize, change: &buttons::Change, mono: f64) {
        let look = self.look(button);
        self.motion[button].change(&look, change, mono);
        self.motion_live = true;
    }

    /// A key on the settings page: Enter saves, Esc cancels, Tab moves between the fields and the rest
    /// edit the focused field. Ignored in the other views and while the page opens or closes.
    pub fn key(&mut self, key: Key, now: Now) {
        let now = self.enter(now);
        if self.view != View::Settings || self.change.is_some() {
            return;
        }
        match key {
            Key::Enter => self.press(Id::SaveButton, now),
            Key::Escape => self.press(Id::CancelButton, now),
            _ => {
                if let Some(page) = &mut self.page {
                    page.key(key);
                    page.retarget(now);
                }
            }
        }
    }

    /// Committed characters (typed, or an IME result) for the focused field; ignored without focus.
    pub fn text(&mut self, text: &str, now: Now) {
        if self.view == View::Settings
            && self.change.is_none()
            && let Some(page) = &mut self.page
        {
            page.text(text);
            page.retarget(now);
        }
    }

    pub fn tray(&mut self, command: TrayCommand, now: Now) {
        match command {
            TrayCommand::Show => {
                self.egg_hidden(false);
                self.ops.push(WindowOp::Show);
            }
            TrayCommand::ToggleAutoStart => {
                self.settings.auto_start = !self.settings.auto_start;
                self.ops.push(WindowOp::SetAutoStart(self.settings.auto_start));
                self.guide_auto_start();
                self.save();
                self.follow_auto_start(now.mono);
            }
            TrayCommand::Exit => self.ops.push(WindowOp::Quit),
            TrayCommand::UpdateHolidays => self.update_holidays(),
        }
    }

    /// Hides the window to the tray, as the close button does.
    pub fn hide(&mut self) {
        self.egg_hidden(true);
        self.over_hidden();
        self.ops.push(WindowOp::Hide);
    }

    /// The Shell reports where the user dropped the window: screen position of the top-left of the
    /// full-height (360×472) content box, in the same units the settings store. The widget keeps both
    /// legacy pairs consistent — `panel_*` is that point, `mini_*` is the mini window's top-left, i.e.
    /// `mini_top = panel_top + 304` — and queues `SaveSettings`.
    pub fn moved(&mut self, left: f64, top: f64, now: Now) {
        let s = &mut self.settings;
        (s.panel_left, s.panel_top, s.mini_left, s.mini_top) =
            (left, top, left, top + f64::from(PANEL_HEIGHT - MINI_HEIGHT));
        self.save();
    }

    /// True where a press should drag the window: the title bar outside its buttons.
    pub fn is_drag_area(&self, x: f32, y: f32, now: Now) -> bool {
        Rect::new(0.0, 0.0, WIDTH, TITLE_HEIGHT).contains(x, y) && self.hit(x, y, now).is_none()
    }

    /// The frame for `now`. A pure read: the same `now` twice gives equal scenes.
    pub fn scene(&self, now: Now) -> Scene {
        let (pose, weights) = self.pose(now);
        let frame = Blend(pose.frame);
        let height = frame.num(|s| s.height);
        let buttons = self.buttons(pose, now.mono);
        let mut list = List(Vec::new());

        list.fill(
            Id::Background,
            Rect::new(0.0, 0.0, WIDTH, height),
            0.0,
            frame.color(|s| s.bg),
        );
        // Variant B: `gTop` stays under the title bar and the card slides over it; `gBot` hangs from the
        // card's bottom edge and leaves over the window's. The mini card covers the first and pushes the
        // second out entirely.
        let under_title = list.0.len();
        if pose.shape > 0.0 {
            self.panel_groups(&mut list, Blend(pose.shape).rect(|s| s.card).bottom(), now.mono);
        }
        self.shared(&mut list, pose, weights, now, self.inner_wipe(now));
        // One bottom-anchored button for both views. It takes the other view's identity along with the
        // shared text weights at d/2. The settings page paints over it along with the rest of the view.
        let id = if weights.height == MINI_HEIGHT {
            Id::ExpandButton
        } else {
            Id::MiniButton
        };
        self.toggle(&mut list, id, buttons[5].1, frame.color(|s| s.bg), now.mono);
        self.coin(&mut list, Blend(pose.shape).rect(|s| s.coin), now.mono);
        let shape = Blend(pose.shape);
        self.falling_coins(
            &mut list,
            shape.rect(|s| s.card),
            shape.num(|s| s.card_radius),
            now.mono,
        );
        // Anger shakes everything under the title bar.
        let shake = self.anger(now.mono).2;
        if shake != 0.0 {
            for item in &mut list.0[under_title..] {
                nudge(&mut item.kind, (0.0, 0.0), 1.0, (shake, 0.0));
            }
        }
        self.title_bar(&mut list, frame.color(|s| s.bg), now.mono);
        self.guide_dim(&mut list.0, now.mono);
        self.guide_fx(&mut list, buttons[5].1, now.mono);
        if pose.page > 0.0 {
            self.settings_page(&mut list, pose, now.mono, &buttons);
        }
        self.tooltip(&mut list, pose);
        self.ask(&mut list, now);
        self.over(&mut list, now);
        self.guide_card(&mut list, now);
        Scene { height, items: list.0 }
    }

    /// The card and what morphs with it: chip, amount, progress bar, percent, countdown. `inner` is how
    /// much of the card's own texts is wiped in.
    fn shared(&self, list: &mut List, pose: Pose, weights: &Spec, now: Now, inner: f32) {
        let shape = Blend(pose.shape);
        let width = |text: &str, font: Font, size: f32, weight: u16| self.measure.width(text, font, size, weight);
        let card = shape.rect(|s| s.card);
        // Unpaid work: the panel's card goes dark, the mini view keeps its colour. The content is the new
        // state's from the first moment and fades in; the amount twitches now and then.
        let unpaid = self.snapshot.unpaid;
        let (anger, content, _, fit) = self.anger(now.mono);
        let angry = |mini: Color, panel: Color| blend(mini, panel, pose.shape);
        let ink = |normal: Color, mini: Color, panel: Color| if unpaid { angry(mini, panel) } else { normal };
        let grey = Color::hex(0x9A9A9A, 1.0);
        list.fill(
            Id::Card,
            card,
            shape.num(|s| s.card_radius),
            blend(shape.color(|s| s.card_bg), angry(MINI.card_bg, overtime::DARK), anger),
        );
        let from = list.0.len();
        if unpaid {
            self.unpaid_figures(list, card, inner);
        } else {
            self.card_texts(list, card, inner);
        }
        list.0[from..].iter_mut().for_each(|item| fade(&mut item.kind, content));

        // Status chip (`.stchip`): every measure is in em of its font size.
        let (status_text, chip_bg, chip_fg, chip_dot) = status(self.settings.language, &self.snapshot);
        let (chip, em) = self.chip(pose, now.mono);
        list.fill(Id::Chip, chip, em * 0.875, chip_bg);
        // The breath: opacity 1 → 0.3 → 1 on sine.inOut yoyo, 1 s each way, which is exactly this cosine.
        let breath = if self.snapshot.state == WorkState::Working {
            0.65 + 0.35 * (std::f64::consts::PI * (now.mono - self.breath)).cos() as f32
        } else {
            1.0
        };
        list.fill(
            Id::ChipDot,
            Rect::new(chip.x + em * 0.6, chip.y + em * 0.65, em * 0.45, em * 0.45),
            em * 0.225,
            Color {
                a: chip_dot.a * breath,
                ..chip_dot
            },
        );
        list.text(
            Id::Chip,
            status_text,
            (chip.x + em * 1.45, chip.y + em * 0.375),
            Align::Left,
            (em, 700, em),
            chip_fg,
        );

        // Amount (`#amt`): "¥", integer digits, "." and decimals on one baseline, each digit in a cell.
        let from = list.0.len();
        let (int, dec) = self.today.positions(now.mono);
        // shortcut: the mini view's two unpaid lines need the room of the last two decimals; the amount
        // stands still there anyway. Lay the lines out elsewhere if all four must show.
        let dec = if unpaid && weights.height == MINI_HEIGHT {
            &dec[..2.min(dec.len())]
        } else {
            &dec[..]
        };
        let baseline = shape.num(|s| s.amount.1) + shape.num(|s| s.int.0) * AMOUNT_DROP;
        let mut x = shape.num(|s| s.amount.0);
        let size = shape.num(|s| s.currency.0);
        list.text_as(
            Id::AmountCurrency,
            Font::Mono,
            "¥",
            (x, baseline - size * BASELINE),
            Align::Left,
            (size, 700, size),
            ink(shape.color(|s| s.currency.1), grey, Color::rgba(255, 255, 255, 0.55)),
        );
        x += width("¥", Font::Mono, size, 700) + shape.num(|s| s.currency.2);
        x = self.cells(
            list,
            Id::AmountInt,
            &int,
            x,
            baseline,
            shape.num(|s| s.int.0),
            ink(shape.color(|s| s.int.1), grey, Color::rgba(255, 255, 255, 0.55)),
        );
        let (size, color) = (
            shape.num(|s| s.dec.0),
            ink(shape.color(|s| s.dec.1), grey, Color::rgba(255, 255, 255, 0.3)),
        );
        list.text_as(
            Id::AmountDec,
            Font::Mono,
            ".",
            (x, baseline - size * BASELINE),
            Align::Left,
            (size, 700, size),
            color,
        );
        self.cells(
            list,
            Id::AmountDec,
            dec,
            x + width(".", Font::Mono, size, 700),
            baseline,
            size,
            color,
        );

        if fit != 0.0 {
            for item in &mut list.0[from..] {
                nudge(&mut item.kind, (0.0, 0.0), 1.0, (fit, 0.0));
            }
        }

        // Progress bar: CSS shrinks the 3px radius to half the height of the 4px mini bar.
        let bar = shape.rect(|s| s.bar);
        let radius = (bar.h / 2.0).min(3.0);
        let (progress, countdown) = self
            .guide_progress(now.mono)
            .unwrap_or((self.snapshot.progress, self.snapshot.countdown_secs));
        // Paid overtime adds a second piece after a gap of 2, as wide as its share of the hours.
        let extra = self.segment().filter(|_| !unpaid).map(|(secs, _)| secs / 3600.0);
        let day = match extra {
            Some(hours) => (bar.w - 2.0) * (self.snapshot.total_hours / (self.snapshot.total_hours + hours)) as f32,
            None => bar.w,
        };
        let done = day * progress as f32;
        // The dark card has no bar; the mini view keeps it.
        let seen = |color: Color| Color {
            a: color.a * if unpaid { 1.0 - pose.shape } else { 1.0 },
            ..color
        };
        list.fill(
            Id::Bar,
            Rect::new(bar.x, bar.y, day, bar.h),
            radius,
            seen(shape.color(|s| s.track)),
        );
        list.fill(
            Id::BarFill,
            Rect::new(bar.x, bar.y, done, bar.h),
            radius.min(done / 2.0),
            seen(shape.color(|s| s.fill)),
        );
        if extra.is_some() {
            list.fill(
                Id::BarFill,
                Rect::new(bar.x + day + 2.0, bar.y, bar.w - day - 2.0, bar.h),
                radius.min((bar.w - day - 2.0) / 2.0),
                blend(Color::hex(0xC8962E, 1.0), WHITE, pose.shape),
            );
        }
        // `textTarget`: SPEC y is the centre of a 1.3em line. Overtime puts what it made there instead of
        // the percentage; unpaid work, in the mini view, what it gave away.
        let top = shape.num(|s| s.percent.1) - PERCENT_SIZE * 0.65;
        if unpaid {
            self.unpaid_lines(list, 1.0 - pose.shape);
        } else {
            let (percent, weight, color) = match extra {
                Some(_) => (
                    format!("+¥{:.2}", self.overtime_extra()),
                    700,
                    blend(overtime::BROWN, overtime::GOLD, pose.shape),
                ),
                None => (
                    format!("{:.1}%", progress * 100.0),
                    weights.percent.2,
                    shape.color(|s| s.percent.3),
                ),
            };
            list.text_as(
                Id::Percent,
                Font::Mono,
                &percent,
                (shape.num(|s| s.percent.0), top),
                Align::Right,
                (PERCENT_SIZE, weight, PERCENT_SIZE * 1.3),
                color,
            );
        }
        list.0[from..].iter_mut().for_each(|item| fade(&mut item.kind, content));

        let from = list.0.len();
        if let Some(Countdown {
            icon,
            time,
            left,
            top,
            size,
        }) = self.countdown(pose, countdown)
        {
            let color = match icon {
                Some(_) => shape.color(|s| s.countdown.3),
                None if unpaid => overtime::RED,
                None => overtime::BROWN,
            };
            if let Some(icon) = icon {
                list.push(
                    Id::Countdown,
                    Kind::Icon {
                        icon,
                        rect: Rect::new(left, top + size * 0.125, size * 1.05, size * 1.05),
                        color,
                        rotation: 0.0,
                    },
                );
            }
            let (x, align) = if pose.shape == 1.0 {
                (RIGHT, Align::Right)
            } else {
                (
                    left + if icon.is_some() { size * COUNTDOWN_ICON } else { 0.0 },
                    Align::Left,
                )
            };
            list.text_as(
                Id::Countdown,
                Font::Mono,
                &time,
                (x, top),
                align,
                (size, weights.countdown.2, size * 1.3),
                color,
            );
        }
        // Unpaid, the mini view says how long instead of counting.
        if unpaid {
            list.0[from..]
                .iter_mut()
                .for_each(|item| fade(&mut item.kind, pose.shape));
        }
        if unpaid && pose.shape < 1.0 {
            let text = format!(
                "{} {}",
                self.settings.language.text("angry.today"),
                self.duration(self.snapshot.unpaid_secs_today)
            );
            list.text(
                Id::Unpaid,
                &text,
                (self.after_chip(), MINI.chip.1 - 13.0 * 0.65),
                Align::Left,
                (13.0, 400, 13.0 * 1.3),
                Color {
                    a: 1.0 - pose.shape,
                    ..MUTED
                },
            );
        }
    }

    /// The status chip in `pose`, popped and bounced as of `mono`, and its font size.
    fn chip(&self, pose: Pose, mono: f64) -> (Rect, f32) {
        let shape = Blend(pose.shape);
        let text = status(self.settings.language, &self.snapshot).0;
        let em = shape.num(|s| s.chip.2);
        let chip = Rect::new(
            shape.num(|s| s.chip.0),
            shape.num(|s| s.chip.1) - em * 0.875,
            em * CHIP_CHROME + self.measure.width(text, Font::Ui, em, 700),
            em * 1.75,
        );
        // It pops about its centre when work ends; everything inside is in em, so it scales along.
        let pop = self.over_chip(self.chip_pop(mono), mono);
        (scaled(chip, pop), em * pop)
    }

    /// 8 after the mini view's chip: where its countdown starts.
    fn after_chip(&self) -> f32 {
        let text = status(self.settings.language, &self.snapshot).0;
        MINI.chip.0 + MINI.chip.2 * CHIP_CHROME + self.measure.width(text, Font::Ui, MINI.chip.2, 700) + 8.0
    }

    /// Countdown (`#cd`): icon 1.05em, gap 0.3em, time. Nothing to count down to after work or on a day
    /// off; a running overtime segment counts up from its start instead, without an icon.
    fn countdown(&self, pose: Pose, seconds: f64) -> Option<Countdown> {
        let up = self.segment().map(|(secs, _)| secs);
        let icon = match self.snapshot.state {
            _ if up.is_some() => None,
            WorkState::BeforeWork => Some(Icon::ClockIn),
            WorkState::Working | WorkState::LunchBreak => Some(Icon::ClockOut),
            WorkState::AfterWork | WorkState::DayOff => return None,
        };
        let shape = Blend(pose.shape);
        let seconds = up.unwrap_or(seconds).round() as u64;
        let time = format!(
            "{}{:02}:{:02}:{:02}",
            if up.is_some() { "+" } else { "" },
            seconds / 3600,
            seconds % 3600 / 60,
            seconds % 60
        );
        let size = shape.num(|s| s.countdown.1);
        // Its left edge moves between "8 after the mini chip" and "right-aligned at 340 in the panel".
        let lead = if icon.is_some() { COUNTDOWN_ICON } else { 0.0 };
        let in_panel = RIGHT
            - PANEL.countdown.1 * lead
            - self
                .measure
                .width(&time, Font::Mono, PANEL.countdown.1, PANEL.countdown.2);
        Some(Countdown {
            icon,
            left: mix(self.after_chip(), in_panel, pose.shape),
            top: shape.num(|s| s.countdown.0) - size * 0.65,
            time,
            size,
        })
    }

    /// Odometer digits in tabular `.cell`s from `x` on `baseline`, one clip per cell; returns the x after
    /// the last. `strips` are strip positions: a whole number shows that digit, and between two the
    /// lower digit leaves over the top of the cell while the next comes up from below.
    #[allow(clippy::too_many_arguments)] // one text run's position and face
    fn cells(
        &self,
        list: &mut List,
        id: Id,
        strips: &[f64],
        mut x: f32,
        baseline: f32,
        size: f32,
        color: Color,
    ) -> f32 {
        // Tabular figures: every digit is as wide as "0", so a changing amount never shifts sideways.
        let digit_width = self.measure.width("0", Font::Mono, size, 700);
        for position in strips {
            // `.cell`: 1.2em tall, reaching 0.2em below the baseline.
            let cell = Rect::new(x, baseline - size, digit_width, size * 1.2);
            list.push(
                id,
                Kind::PushClip {
                    rect: cell,
                    radius: 0.0,
                },
            );
            let passed = (position - position.floor()) as f32;
            for step in 0..if passed > 0.0 { 2 } else { 1 } {
                let digit = char::from_digit(((position.floor() + f64::from(step)) % 10.0) as u32, 10).unwrap_or('0');
                list.text_as(
                    id,
                    Font::Mono,
                    digit.encode_utf8(&mut [0; 4]),
                    (x + digit_width / 2.0, cell.y + (step as f32 - passed) * cell.h),
                    Align::Center,
                    (size, 700, cell.h),
                    color,
                );
            }
            list.push(id, Kind::PopClip);
            x += digit_width;
        }
        x
    }

    /// Title bar (`.title`), above everything that moves, with the pin, the gear and the close button.
    fn title_bar(&self, list: &mut List, bg: Color, mono: f64) {
        list.fill(Id::TitleBar, Rect::new(0.0, 0.0, WIDTH, TITLE_HEIGHT), 0.0, bg);
        list.fill(
            Id::TitleBar,
            Rect::new(0.0, TITLE_HEIGHT - 1.0, WIDTH, 1.0),
            0.0,
            Color::rgba(0, 0, 0, 0.08),
        );
        list.push(
            Id::AppIcon,
            Kind::Image {
                image: Image::AppIcon,
                rect: APP_ICON,
                opacity: 1.0,
            },
        );
        list.text(
            Id::AppName,
            self.settings.language.text("app.name"),
            (62.0, 16.0),
            Align::Left,
            (17.0, 700, 17.0 * 1.3),
            INK,
        );
        for (button, id, icon) in [
            (PIN, Id::Pin, Icon::Pin),
            (GEAR, Id::Gear, Icon::Gear),
            (CLOSE, Id::Close, Icon::Close),
        ] {
            let motion = &self.motion[button];
            let look = motion.values(mono);
            // The plate rests invisible: the window's own colour.
            let shade = tinted(bg, [(BLACK, look[DARK]), (GREEN, look[TINT])]);
            if shade != bg {
                list.fill(id, scaled(icon_button(button), look[PLATE]), 8.0 * look[PLATE], shade);
            }
            let rect = scaled(Rect::new(ICON_X[button], 19.0, 17.0, 17.0), look[SCALE]);
            let rect = Rect {
                x: rect.x + look[X],
                y: rect.y + look[Y],
                ..rect
            };
            let color = Color {
                a: look[ALPHA],
                ..tinted(INK, [(GREEN, look[FG]), (GREEN, 0.0)])
            };
            // Pinned is the filled pin. During a change the old icon stays until the swap.
            let filled = button == PIN && self.settings.topmost == motion.swapped(mono);
            list.push(
                id,
                Kind::Icon {
                    icon: if filled { Icon::PinFilled } else { icon },
                    rect,
                    color,
                    rotation: look[TURN],
                },
            );
            if button == GEAR {
                // The knobs of the three sliders, in the icon's 16-unit box: a ring, filled with whatever
                // colour lies behind the icon so that it hides the line under it.
                let unit = rect.w / 16.0;
                for (knob, (x, y)) in [(5.0, 4.0), (11.0, 8.0), (6.5, 12.0)].into_iter().enumerate() {
                    let (x, y) = (rect.x + (x + look[KNOB + knob]) * unit, rect.y + y * unit);
                    let disc = |radius: f32| {
                        let radius = radius * unit;
                        (Rect::new(x - radius, y - radius, 2.0 * radius, 2.0 * radius), radius)
                    };
                    let (inner, radius) = disc(1.6);
                    list.fill(id, inner, radius, shade);
                    let (outer, radius) = disc(2.35);
                    list.push(
                        id,
                        Kind::Border {
                            rect: outer,
                            radius,
                            color,
                            width: 1.5 * unit,
                        },
                    );
                }
            }
        }
        list.fill(
            Id::TitleSeparator,
            Rect::new(306.0, 19.0, 1.0, 18.0),
            0.0,
            Color::rgba(0, 0, 0, 0.15),
        );
    }

    /// Same as `self.scene(now).height`, without building the scene.
    pub fn height(&self, now: Now) -> f32 {
        Blend(self.pose(now).0.frame).num(|s| s.height)
    }

    /// True while anything is still moving at `now`, so the Shell should keep producing frames.
    /// False means the picture will not change until the next wall-clock second or the next event.
    pub fn animating(&self, now: Now) -> bool {
        // The amount tween, the digit rolls and the coin flash end by the clock: the frame at or after
        // `moving_until` draws them at rest.
        // Cleared by the tick that reaches the end, so the frame after that tick still draws the resting view.
        // The chip dot breathes for as long as the money runs.
        self.change.is_some()
            || self.settings_moving(now.mono)
            || self.motion_live
            || self.snapshot.state == WorkState::Working
            || now.mono < self.moving_until
            || self.eggs.live
            || self.ask.live
            || self.over.live
            || self.guide_live()
    }

    /// True while nothing the pointer started and no easter egg is moving: only the chip dot's breath and the money (the
    /// amount tween, the digit rolls, the coin flash), which the Shell draws at a lower frame rate.
    pub fn ambient(&self, now: Now) -> bool {
        self.change.is_none()
            && !self.settings_moving(now.mono)
            && !self.motion_live
            && !self.eggs.live
            && !self.ask.live
            && !self.over.live
            && !self.guide_live()
            && self.animating(now)
    }

    /// The view at rest, or the one being animated towards.
    pub fn view(&self) -> View {
        self.view
    }

    /// Current settings: the saved ones, never the unsaved edits on the settings page.
    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Returns and clears the queued operations, oldest first.
    pub fn take_ops(&mut self) -> Vec<WindowOp> {
        std::mem::take(&mut self.ops)
    }

    /// The pose at `now`, and the SPEC column whose font weights apply: the prototype switches the
    /// weights half-way through (`.set(…, d / 2)`).
    fn pose(&self, now: Now) -> (Pose, &'static Spec) {
        let to = rest(self.view, self.origin);
        let (pose, weights) = match self.change {
            Some((start, from)) => {
                let progress = ((now.mono - start) / DURATION).clamp(0.0, 1.0);
                let e = self.ease.at(progress) as f32;
                (
                    Pose {
                        shape: mix(from.shape, to.shape, e),
                        frame: mix(from.frame, to.frame, e),
                        page: mix(from.page, to.page, e),
                    },
                    if progress < 0.5 { from } else { to },
                )
            }
            None => (to, to),
        };
        (pose, if weights.shape == 1.0 { &PANEL } else { &MINI })
    }

    /// How much of the card's own texts (`#speed`, `#hDone`, `#hTotal`) their clips show at `now`, from 0
    /// (wiped out) to 1: the prototype's `clipPath` tweens between `inset(0 100% 0 0)` and `inset(0 0% 0 0)`.
    /// They leave in the first half on power2.in and arrive in the second half on power2.out.
    fn inner_wipe(&self, now: Now) -> f32 {
        let to = rest(self.view, self.origin);
        let Some((start, from)) = self.change else {
            return to.shape;
        };
        if from.shape == to.shape {
            return to.shape;
        }
        let half = DURATION * 0.5;
        // One tween's eased ratio; `at` in seconds.
        let run = |name, at: f64| ease(name).at(((now.mono - start - at) / half).clamp(0.0, 1.0)) as f32;
        if to.shape == 1.0 {
            run("power2.out", half)
        } else {
            1.0 - run("power2.in", 0.0)
        }
    }

    /// Every button's box in `pose`, and whether it is there to be pressed.
    /// Order: pin, gear, close, save, cancel, expand, mini, then the settings controls.
    fn buttons(&self, pose: Pose, mono: f64) -> Vec<(Id, Rect, bool)> {
        let toggle = Rect::new(256.0, Blend(pose.frame).num(|s| s.height) - 40.0, 84.0, 28.0);
        let mut buttons = vec![
            (Id::Pin, icon_button(PIN), true),
            (Id::Gear, icon_button(GEAR), true),
            (Id::Close, icon_button(CLOSE), true),
            (Id::SaveButton, self.settings_action(true, mono), pose.page == 1.0),
            (Id::CancelButton, self.settings_action(false, mono), pose.page == 1.0),
            (Id::ExpandButton, toggle, pose == rest(View::Mini, View::Mini)),
            (Id::MiniButton, toggle, pose == rest(View::Panel, View::Panel)),
            (
                Id::WishName,
                self.wish_prompt(),
                pose == rest(View::Panel, View::Panel) && self.wish_unset(),
            ),
        ];
        buttons.extend(self.settings_controls(pose, mono));
        // Last: the callers above index the fixed ones.
        if let Some((rect, _, _, true)) = self.holiday_line(mono) {
            buttons.push((Id::HolidayLine, rect, pose == rest(View::Panel, View::Panel)));
        }
        buttons.extend(self.ask_buttons(mono));
        // The chip opens the day's actions, in the mini view and the panel.
        buttons.push((
            Id::Chip,
            self.chip(pose, mono).0,
            pose.page == 0.0 && self.guide.is_none(),
        ));
        buttons.extend(self.over_buttons(mono));
        buttons.extend(self.guide_buttons(mono));
        buttons
    }

    /// The view toggle (the prototype's `.btn`): a bordered plate, and on it one layer per view with that
    /// view's icon and label centred. The layers trade places by rolling inside the plate.
    fn toggle(&self, list: &mut List, id: Id, rect: Rect, bg: Color, mono: f64) {
        let look = self.motion[TOGGLE].values(mono);
        let plate = scaled(rect, look[buttons::T_PLATE]);
        // Opaque, so the sliding lower group never shows through.
        list.fill(
            id,
            plate,
            8.0 * look[buttons::T_PLATE],
            tinted(bg, [(WHITE, look[buttons::T_WHITE]), (BLACK, look[buttons::T_DARK])]),
        );
        list.push(
            id,
            Kind::Border {
                rect: plate,
                radius: 8.0 * look[buttons::T_PLATE],
                color: if self.guide_toggle() {
                    GREEN
                } else {
                    tinted(bg, [(BLACK, look[buttons::T_BORDER]), (BLACK, 0.0)])
                },
                width: 1.0,
            },
        );
        // A fixed clip inside the border: a clip that changed would cost a full redraw.
        list.push(
            id,
            Kind::PushClip {
                rect: Rect::new(rect.x + 1.0, rect.y + 1.0, rect.w - 2.0, rect.h - 2.0),
                radius: 0.0,
            },
        );
        let (centre_x, centre_y) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
        for (label, icon, layer, turn) in [
            (
                self.settings.language.text("btn.expand"),
                Icon::Expand,
                buttons::M_LAYER,
                buttons::M_TURN,
            ),
            (
                self.settings.language.text("btn.collapse"),
                Icon::Collapse,
                buttons::P_LAYER,
                buttons::P_TURN,
            ),
        ] {
            let [alpha, offset, scale] = [look[layer], look[layer + 1], look[layer + 2]];
            if alpha <= 0.0 {
                continue;
            }
            // The layer scales about the plate's centre, inside the plate's own scale. Exact at rest.
            let by = look[buttons::T_PLATE] * scale;
            let at = |x: f32, y: f32| {
                (
                    x + (x - centre_x) * (by - 1.0),
                    y + (y - centre_y) * (by - 1.0) + offset * look[buttons::T_PLATE],
                )
            };
            let color = Color { a: alpha, ..INK };
            let left = rect.x + (rect.w - (14.0 + 6.0 + self.measure.width(label, Font::Ui, 12.0, 400))) / 2.0;
            let (x, y) = at(left, rect.y + (rect.h - 14.0) / 2.0);
            list.push(
                id,
                Kind::Icon {
                    icon,
                    rect: Rect::new(x, y, 14.0 * by, 14.0 * by),
                    color,
                    rotation: look[turn],
                },
            );
            list.text(
                id,
                label,
                at(left + 20.0, rect.y),
                Align::Left,
                (12.0 * by, 400, rect.h * by),
                color,
            );
        }
        list.push(id, Kind::PopClip);
    }

    /// The button under the point, if one is there to be pressed.
    fn hit(&self, x: f32, y: f32, now: Now) -> Option<Id> {
        self.buttons(self.pose(now).0, now.mono)
            .into_iter()
            .find(|(_, rect, on)| *on && rect.contains(x, y))
            .map(|(id, ..)| id)
            .filter(|&id| self.guide_allows(id))
    }

    fn press(&mut self, id: Id, now: Now) {
        match (id, self.view) {
            (Id::Pin, _) => {
                self.settings.topmost = !self.settings.topmost;
                self.ops.push(WindowOp::SetTopmost(self.settings.topmost));
                self.save();
                let change = if self.settings.topmost {
                    &buttons::PIN_ON
                } else {
                    &buttons::PIN_OFF
                };
                self.start_change(PIN, change, now.mono);
            }
            (Id::Close, _) => self.hide(),
            (Id::AskLess | Id::AskMore | Id::AskNo | Id::AskYes, _) => self.ask_press(id, now),
            (Id::Chip | Id::OverButton(_), _) => self.over_press(id, now),
            (Id::GuideSkip, _) => self.guide_setup(now),
            (Id::ExpandButton, View::Mini) => {
                self.go(View::Panel, now);
                self.guide_expanded(now);
            }
            (Id::MiniButton, View::Panel) => self.go(View::Mini, now),
            (Id::SaveButton, View::Settings) => {
                // The guide's first three steps only move on; its last one saves like any other.
                if self.change.is_none() && self.step_accepted(now) && self.save_page(now) {
                    self.go(self.origin, now);
                }
            }
            (Id::Toggle(_) | Id::WeekdayChip(_) | Id::CalendarChip(_) | Id::LanguageChip(_), View::Settings) => {
                if self.change.is_none() {
                    self.toggle_setting(id, now.mono);
                    if let Some(page) = &mut self.page {
                        page.retarget(now);
                    }
                }
            }
            (Id::HolidayLine, View::Panel) => self.update_holidays(),
            // Cancelling the guide keeps the defaults, and writes them: the guide never comes back.
            (Id::CancelButton, View::Settings) if self.guide.is_some() => {
                if self.change.is_none() {
                    self.guide_done();
                    self.save();
                    self.go(self.origin, now);
                }
            }
            (Id::Gear | Id::CancelButton, View::Settings) => self.go(self.origin, now),
            (Id::Gear, _) => self.go(View::Settings, now),
            // "给自己画个饼": the settings page, ready for the name of the wish.
            (Id::WishName, View::Panel) => {
                self.go(View::Settings, now);
                if let (View::Settings, Some(page)) = (self.view, &mut self.page) {
                    page.focus_on(crate::scene::Field::GoalName);
                }
            }
            _ => {}
        }
    }

    /// Starts the change to `view`, unless one is running (the prototype's `busy`).
    fn go(&mut self, view: View, now: Now) {
        if self.change.is_some() {
            return;
        }
        let from = rest(self.view, self.origin);
        if view == View::Settings {
            self.origin = self.view;
            self.page = Some(settings::Page::new(self.settings.clone(), now.mono));
        }
        let (button, change) = match (view, self.view) {
            (View::Settings, _) => (GEAR, &buttons::GEAR_ON),
            (_, View::Settings) => (GEAR, &buttons::GEAR_OFF),
            (View::Panel, _) => (TOGGLE, &buttons::TO_PANEL),
            (View::Mini, _) => (TOGGLE, &buttons::TO_MINI),
        };
        self.view = view;
        self.change = Some((now.mono, from));
        self.start_change(button, change, now.mono);
        // Leaving the mini view always grows the window: the cut-away top has to be back first.
        self.sync_region();
        if view != View::Settings && self.settings.is_expanded != (view == View::Panel) {
            self.settings.is_expanded = view == View::Panel;
            self.save();
        }
    }

    fn save(&mut self) {
        // Nothing is written while the guide runs: the sample is not the user's, and a guide that was
        // not finished has to start again.
        if self.guide.is_some() {
            return;
        }
        self.ops.push(WindowOp::SaveSettings(self.settings.clone()));
    }
}
