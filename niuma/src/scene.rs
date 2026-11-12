//! The draw list: what the widget model hands to the Renderer for one frame.
//!
//! Coordinates are DIPs in the prototype's frame: origin at the top-left of the *visible* window, which is
//! [`WIDTH`] wide and [`Scene::height`] tall. The prototype's `SPEC` numbers apply as they are. The
//! Renderer anchors that box to the fixed bottom edge and adds the shadow margin; nothing here knows
//! about pixels, DPI or the transparent margin.

pub use kit::scene::{Align, Color, Rect};

mod assets;

#[derive(Clone, PartialEq, Debug)]
pub struct AppLook;

pub type Kind = kit::scene::Kind<AppLook>;
pub type Item = kit::scene::Item<AppLook>;
pub type Scene = kit::scene::Scene<AppLook>;

pub const WIDTH: f32 = 360.0;
pub const MINI_HEIGHT: f32 = 168.0;
pub const PANEL_HEIGHT: f32 = 472.0;
/// Room the window keeps above the full-height box for what floats over it: the question about missed
/// workdays, whose items have negative y. The Renderer draws those outside the window's own shape.
pub const HEAD: f32 = 64.0;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Font {
    /// MiSans, embedded: the fixed interface text. Digits and `. : % ¥` inside such text come out in
    /// JetBrains Mono. Weights 400, 500 and 600; anything bolder draws as 600.
    Ui,
    /// JetBrains Mono NL, embedded: numbers and the symbols and units written with them.
    /// Weights 400 and 500; anything bolder draws as 500.
    Mono,
    /// Microsoft YaHei UI from the system: text the user typed, which can hold any character.
    Typed,
}

/// Text width in DIPs. Both the Renderer's implementation and the drawing use tabular figures
/// (OpenType `tnum`) for all text, so digits never shift sideways.
pub trait TextMeasure {
    fn width(&self, text: &str, font: Font, size: f32, weight: u16) -> f32;
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Image {
    /// 32 DIP in the title bar.
    AppIcon,
    Coin,
    /// The coin of the unpaid state: grey, and tilted 18° in the picture itself.
    CoinGrey,
}

/// Line icons from the prototype, drawn as 1.5-DIP round-capped strokes in a 16×16 box scaled to the
/// item's rect. The application owns the path data (copied from the prototype's inline SVG).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Icon {
    Pin,
    /// The pinned pin: the outline with its head closed and filled.
    PinFilled,
    /// The three slider lines only. The widget draws the knobs over them as circles, so they can slide.
    Gear,
    Close,
    Expand,
    Collapse,
    /// Countdown to the end of work: door with an outward arrow.
    ClockOut,
    /// Countdown to the start of work: briefcase.
    ClockIn,
    /// Lunch bowl on the timeline.
    Lunch,
    Gift,
    /// The wish's finish flag (filled, 14×15).
    Flag,
    Info,
    Hourly,
    DailyFull,
    /// Chevrons on the overtime card: back to the answers, and open the pay tiers.
    Back,
    Down,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Field {
    MonthlySalary,
    PayDays,
    /// 本月已出勤: the attended days of this month so far (ticket 21).
    AttendedDays,
    WorkStart,
    WorkEnd,
    LunchStart,
    LunchEnd,
    GoalName,
    GoalAmount,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Toggle {
    Lunch,
    AlternateWeeks,
    AutoStart,
}

/// Which logical element an item belongs to. One element is usually several items (a button is a
/// fill, a border, an icon and a text, all with the same id); tell them apart by [`Kind`].
/// Element names follow the prototype's ids where it has them.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Id {
    /// Window background fill, the first item.
    Background,
    /// Title-bar fill and its bottom hairline.
    TitleBar,
    AppIcon,
    AppName,
    Pin,
    Gear,
    TitleSeparator,
    Close,

    // Shared by mini and panel: these move, they never disappear.
    Card,
    /// Status chip: background fill and its text. The dot is separate.
    Chip,
    ChipDot,
    Coin,
    CoinShine,
    CoinRing,
    /// The "¥" in front of the amount (zero-sized in the mini view, where the coin stands in for it).
    AmountCurrency,
    /// Integer digits of today's amount. One clip per digit cell, left to right; inside each cell one
    /// text per visible digit (two while the cell rolls).
    AmountInt,
    /// The "." and the four decimal digits, same structure as `AmountInt`.
    AmountDec,
    /// Progress track.
    Bar,
    BarFill,
    Percent,
    /// Countdown icon and time text. Absent after work and on a day off.
    Countdown,

    ExpandButton,
    /// The question about missed workdays, above the window: its card, shadow and texts. Absent with
    /// nothing to ask.
    Ask,
    /// Its stepper (only with several days) and its two answers.
    AskLess,
    AskMore,
    AskNo,
    AskYes,
    /// The overtime card above the window (ticket 31): "still working?", tomorrow's make-up day, or the
    /// actions a click on the status chip offers. Its shadow, plate, lead text and timer line.
    Over,
    /// What can be clicked on it, left to right in the row it shows.
    OverButton(u8),
    /// The unpaid state's figures: three in the panel's card, two lines and a label in the mini view.
    Unpaid,
    /// The first-run guide's card above the window: shadow, plate, its line and the five dots (ticket 21).
    Guide,
    /// "跳过" on that card.
    GuideSkip,
    /// What a stop of the guide draws over the view: floating amounts, ripples.
    GuideFx,
    /// The small coins that fall through the card when work ends, inside one clip to the card; absent
    /// otherwise.
    EggCoin,

    // Panel only, inside the card.
    Speed,
    HoursDone,
    HoursTotal,

    // Panel only, above the card.
    Date,
    /// After the date: the reminder before a holiday, or the state of the holiday data (ticket 25).
    HolidayLine,
    Clock,
    TimelineTrack,
    TimelineDone,
    TimelineLunch,
    TimelineLunchIcon,
    TimelineTicks,
    TimelineNow,
    TimelineStart,
    TimelineEnd,
    /// The one line that replaces the timeline on a day off.
    RestText,

    // Panel only, below the card.
    WishIcon,
    WishName,
    WishTarget,
    WishTrack,
    WishFill,
    /// The finish flag. It pops when the wish is reached.
    WishFlag,
    /// The gold dots that fly out of the flag when the wish is reached; absent otherwise.
    WishSpark,
    /// Remaining working time, or the reached state.
    WishRemaining,
    Divider,
    MonthLabel,
    MonthInfo,
    /// "¥" plus the month total with two decimals, digit cells as in `AmountInt`.
    MonthTotal,
    HourlyIcon,
    HourlyValue,
    FooterSeparator,
    DailyIcon,
    DailyValue,
    MiniButton,

    // Settings page.
    SettingsPage,
    /// Row label and row hairline, 0–7 top to bottom: 月薪, 计薪天数, 上下班, 午休, 工作日, 大小周, 心愿, 开机自启.
    SettingsRow(u8),
    /// Why the last save was refused: one line beside the buttons, absent when nothing is wrong.
    SettingsError,
    /// Field box, its text, unit suffix, caret and selection.
    Field(Field),
    Toggle(Toggle),
    /// 0 = Monday … 6 = Sunday, the order shown on screen.
    WeekdayChip(u8),
    /// The calendar's three choices: 0 = China, 1 = Japan, 2 = none.
    CalendarChip(u8),
    /// The language's three choices: 0 = 中文, 1 = 日本語, 2 = English.
    LanguageChip(u8),
    /// "保存"; during the first-run guide's first three steps it reads "下一步".
    SaveButton,
    CancelButton,
    /// The first-run guide on the settings page: the lit step's heading and its live preview.
    SettingsGuide,

    Tooltip,
}

impl Id {
    /// True for what floats above the window instead of lying in its box.
    pub fn floats(self) -> bool {
        matches!(
            self,
            Id::Ask
                | Id::AskLess
                | Id::AskMore
                | Id::AskNo
                | Id::AskYes
                | Id::Guide
                | Id::GuideSkip
                | Id::Over
                | Id::OverButton(_)
        )
    }
}
